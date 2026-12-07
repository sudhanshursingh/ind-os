//! Shared Native Location Service (`B2`)
//!
//! Coordinates SM7150 Modem QMI LOC (`0x0010`), A-GPS/Wi-Fi assist state, per-app
//! permission gating, and honest fix reporting (never fabricates coordinates).

#![forbid(unsafe_code)]

use crate::sync::Spinlock;
use crate::ui::location::{
    LocationAppId, LocationError, LocationFixSample, LocationFixState, LocationHardwareStatus,
    LocationMode, LocationProviderKind, LocationState,
};

#[derive(Debug, Clone, Copy)]
struct LocationHwRuntime {
    hw_status: LocationHardwareStatus,
    latest_hw_fix: Option<LocationFixSample>,
    fix_requests: u32,
}

impl LocationHwRuntime {
    const fn new() -> Self {
        Self {
            hw_status: LocationHardwareStatus::unprobed(),
            latest_hw_fix: None,
            fix_requests: 0,
        }
    }
}

static LOCATION_SVC: Spinlock<LocationHwRuntime> = Spinlock::new(LocationHwRuntime::new());

pub fn update_hardware_probe(
    qmi_loc_online: bool,
    qmi_loc_registered: bool,
    modem_pil_ready: bool,
    wifi_assist_ready: bool,
    hw_fix: Option<LocationFixSample>,
) -> LocationHardwareStatus {
    let mut g = LOCATION_SVC.lock();
    if !qmi_loc_online && !wifi_assist_ready {
        g.latest_hw_fix = None;
    } else if let Some(fix) = hw_fix {
        if fix.valid {
            g.latest_hw_fix = Some(fix);
        }
    }
    let active_provider = if qmi_loc_online && (wifi_assist_ready || modem_pil_ready) {
        LocationProviderKind::AssistedGnss
    } else if qmi_loc_online {
        LocationProviderKind::GnssQmiLoc
    } else if wifi_assist_ready {
        LocationProviderKind::NetworkWifiCell
    } else {
        LocationProviderKind::None
    };

    let has_valid_fix = g.latest_hw_fix.as_ref().is_some_and(|f| f.valid);
    let fix_state = if has_valid_fix {
        LocationFixState::Valid
    } else if qmi_loc_online {
        LocationFixState::Searching
    } else {
        LocationFixState::HardwareUnavailable
    };

    let status_summary = if has_valid_fix {
        "GPS location fix available"
    } else if qmi_loc_online {
        "Searching for GPS satellites"
    } else if wifi_assist_ready {
        "Waiting for GPS; Wi-Fi assist ready"
    } else if modem_pil_ready {
        "Modem active; awaiting location service"
    } else {
        "Location service unavailable"
    };

    g.hw_status = LocationHardwareStatus {
        qmi_loc_online,
        qmi_loc_registered,
        modem_pil_ready,
        wifi_assist_ready,
        active_provider,
        fix_state,
        status_summary,
    };
    g.hw_status
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> LocationHardwareStatus {
    let _ = crate::hal::platform::hanoip_wireless::poll_modem_qmi_step();
    let ws = crate::hal::platform::hanoip_wireless::wireless_snapshot();
    let loc_rep = crate::hal::platform::hanoip_wireless::location_qmi_snapshot();
    let hw_fix = loc_rep.last_fix.map(|f| LocationFixSample {
        valid: f.valid,
        lat_e6: f.lat_e6,
        lon_e6: f.lon_e6,
        alt_m_tenths: f.alt_m_tenths,
        accuracy_m: f.hor_unc_m,
        satellites_used: f.satellites_used,
        provider: if ws.wifi_ready {
            LocationProviderKind::AssistedGnss
        } else {
            LocationProviderKind::GnssQmiLoc
        },
        timestamp_sec: f.timestamp_sec,
    });
    update_hardware_probe(
        loc_rep.service_online,
        loc_rep.events_registered,
        ws.tz_pas_modem_ok && ws.glink_ipcrtr_open,
        ws.wifi_ready,
        hw_fix,
    )
}

pub fn hardware_status() -> LocationHardwareStatus {
    LOCATION_SVC.lock().hw_status
}

/// Requests a foreground/background location fix for `app`, enforcing consent, permission,
/// provider availability, and honest error reporting.
pub fn request_fix_for_app(
    state: &mut LocationState,
    app: LocationAppId,
    foreground: bool,
    timestamp_sec: i64,
) -> Result<LocationFixSample, LocationError> {
    state.evaluate_access(app, foreground, timestamp_sec)?;

    let mut g = LOCATION_SVC.lock();
    g.fix_requests = g.fix_requests.saturating_add(1);

    let mode_supports_gnss = matches!(
        state.mode,
        LocationMode::DeviceGnssOnly | LocationMode::HighAccuracy
    );
    let mode_supports_net = matches!(
        state.mode,
        LocationMode::HighAccuracy | LocationMode::NetworkAssisted
    );

    let provider_ready = (mode_supports_gnss && g.hw_status.qmi_loc_online)
        || (mode_supports_net && g.hw_status.wifi_assist_ready);
    if !provider_ready {
        state.record_audit(app, false, foreground, timestamp_sec, "Provider unavailable");
        state.last_error = Some(LocationError::HardwareProviderUnavailable.label());
        return Err(LocationError::HardwareProviderUnavailable);
    }

    if let Some(fix) = g.latest_hw_fix {
        if fix.valid {
            state.last_fix = fix;
            state.last_error = None;
            state.record_audit(app, true, foreground, timestamp_sec, "Delivered verified fix");
            return Ok(fix);
        }
    }

    state.record_audit(app, true, foreground, timestamp_sec, "Searching GNSS fix");
    state.last_error = Some(LocationError::NoFixYet.label());
    Err(LocationError::NoFixYet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_service_never_fabricates_fix_when_hardware_unavailable() {
        let _ = update_hardware_probe(false, false, false, false, None);
        let mut st = LocationState::new();
        st.enabled = true;
        st.mode = LocationMode::HighAccuracy;
        st.set_app_permission(LocationAppId::Diagnostics, true);

        let err = request_fix_for_app(&mut st, LocationAppId::Diagnostics, true, 500).unwrap_err();
        assert_eq!(err, LocationError::HardwareProviderUnavailable);
        assert!(!st.last_fix.valid);
    }

    #[test]
    fn location_service_delivers_verified_qmi_fix_when_authorized() {
        let sample = LocationFixSample {
            valid: true,
            lat_e6: 12_971_600,
            lon_e6: 77_594_600,
            alt_m_tenths: 9200,
            accuracy_m: 8,
            satellites_used: 9,
            provider: LocationProviderKind::GnssQmiLoc,
            timestamp_sec: 1700000123,
        };
        let _ = update_hardware_probe(true, true, true, false, Some(sample));
        let mut st = LocationState::new();
        st.enabled = true;
        st.set_app_permission(LocationAppId::Camera, true);

        let got = request_fix_for_app(&mut st, LocationAppId::Camera, true, 1000).unwrap();
        assert_eq!(got.lat_e6, 12_971_600);
        assert_eq!(got.lon_e6, 77_594_600);
        assert_eq!(got.satellites_used, 9);
    }
}

//! Shared Battery and Power Status Service (`A1`)
//!
//! Collects honest hardware telemetry from `hanoip_pmic` + `battery_hanoip`,
//! publishes a shared `BatteryStatusSnapshot` for Status Bar, Quick Settings,
//! Settings -> Battery, Power Options, About Device, and Developer Diagnostics,
//! and coordinates deduplicated low / critical battery notifications.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;
use crate::ui::battery::{build_battery_snapshot, BatteryAlertLevel, BatteryStatusSnapshot};

#[cfg(not(test))]
use crate::hal::platform::{battery_hanoip, hanoip_pmic};

struct BatteryServiceInner {
    snapshot: BatteryStatusSnapshot,
    last_notified_alert: BatteryAlertLevel,
    refresh_count: u32,
}

impl BatteryServiceInner {
    const fn new() -> Self {
        Self {
            snapshot: BatteryStatusSnapshot::unavailable(),
            last_notified_alert: BatteryAlertLevel::Normal,
            refresh_count: 0,
        }
    }
}

static BATTERY_SVC: Spinlock<BatteryServiceInner> = Spinlock::new(BatteryServiceInner::new());

/// Updates battery telemetry from pure inputs (used by both kernel PMIC polling and host tests).
pub fn update_from_readings(
    pmic_probed: bool,
    vadc_writable: bool,
    vbat_mv: Option<u32>,
    vbus_mv: Option<u32>,
    soc_pct: Option<u8>,
    temp_deci_c: Option<i16>,
    usb_present: bool,
    chgr_status_1: u8,
    apsd_raw: u8,
    typec_misc: u8,
    batif_rt_sts: u8,
    qg_status1: u8,
) -> (BatteryStatusSnapshot, Option<BatteryAlertLevel>) {
    let mut inner = BATTERY_SVC.lock();
    inner.refresh_count = inner.refresh_count.saturating_add(1);
    let snap = build_battery_snapshot(
        pmic_probed,
        vadc_writable,
        vbat_mv,
        vbus_mv,
        soc_pct,
        temp_deci_c,
        usb_present,
        chgr_status_1,
        apsd_raw,
        typec_misc,
        batif_rt_sts,
        qg_status1,
        inner.refresh_count,
    );

    let mut emit_alert = None;
    if snap.telemetry_valid {
        match snap.alert_level {
            BatteryAlertLevel::Critical if inner.last_notified_alert != BatteryAlertLevel::Critical => {
                inner.last_notified_alert = BatteryAlertLevel::Critical;
                emit_alert = Some(BatteryAlertLevel::Critical);
            }
            BatteryAlertLevel::Low if inner.last_notified_alert == BatteryAlertLevel::Normal => {
                inner.last_notified_alert = BatteryAlertLevel::Low;
                emit_alert = Some(BatteryAlertLevel::Low);
            }
            BatteryAlertLevel::Normal => {
                // Reset hysteresis only once SoC recovers >= 20% or charging starts.
                let soc_ok = snap.soc_pct.is_some_and(|p| p >= 20) || snap.charging_state.is_charging();
                if soc_ok {
                    inner.last_notified_alert = BatteryAlertLevel::Normal;
                }
            }
            _ => {}
        }
    }
    inner.snapshot = snap;
    (snap, emit_alert)
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> (BatteryStatusSnapshot, Option<BatteryAlertLevel>) {
    let pmic = hanoip_pmic::report();
    let ext = if pmic.initialized {
        battery_hanoip::poll_battery_extras()
    } else {
        battery_hanoip::BatteryHardwareExtras::empty()
    };
    update_from_readings(
        pmic.initialized,
        pmic.vadc_ee_writable,
        pmic.vbat_mv,
        pmic.vbus_mv,
        pmic.battery_soc_pct,
        ext.batt_therm_deci_c,
        pmic.usb_plugin,
        pmic.chgr_status_1,
        ext.apsd_result,
        pmic.typec_misc_status,
        ext.batif_rt_sts,
        ext.qg_status1,
    )
}

#[cfg(test)]
pub fn refresh_from_hardware() -> (BatteryStatusSnapshot, Option<BatteryAlertLevel>) {
    let inner = BATTERY_SVC.lock();
    (inner.snapshot, None)
}

pub fn snapshot() -> BatteryStatusSnapshot {
    BATTERY_SVC.lock().snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_service_alert_hysteresis_fires_once_per_threshold() {
        let _ = update_from_readings(true, true, Some(4000), None, Some(60), Some(250), false, 7, 0, 0, 0, 1);
        let (_, e1) = update_from_readings(true, true, Some(3450), None, Some(15), Some(250), false, 7, 0, 0, 0, 1);
        assert_eq!(e1, Some(BatteryAlertLevel::Low));
        let (_, e2) = update_from_readings(true, true, Some(3440), None, Some(14), Some(250), false, 7, 0, 0, 0, 1);
        assert_eq!(e2, None);
        let (_, e3) = update_from_readings(true, true, Some(3310), None, Some(5), Some(250), false, 7, 0, 0, 0, 1);
        assert_eq!(e3, Some(BatteryAlertLevel::Critical));
        // Plug in -> resets hysteresis
        let (_, e4) = update_from_readings(true, true, Some(3500), Some(5000), Some(6), Some(250), true, 2, 1 << 3, 0, 0, 1);
        assert_eq!(e4, None);
    }
}

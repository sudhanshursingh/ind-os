//! Native Location Services Policy, Providers, Privacy Consents & State (`B2`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Enforces explicit user master opt-in + visible per-app Location permissions (no silent
//! background tracking) and persists configuration in IndFS (`loc.db`).

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};

pub const LOC_BLOCK_BYTES: usize = 4096;
pub const LOC_MAGIC: [u8; 4] = *b"ILOC";
pub const LOC_FORMAT_VER: u32 = 1;
pub const MAX_LOC_AUDIT_LOG: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationMode {
    Off = 0,
    DeviceGnssOnly = 1,
    HighAccuracy = 2,
    NetworkAssisted = 3,
}

impl LocationMode {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::DeviceGnssOnly,
            2 => Self::HighAccuracy,
            3 => Self::NetworkAssisted,
            _ => Self::Off,
        }
    }

    pub const fn next_active(self) -> Self {
        match self {
            Self::HighAccuracy => Self::DeviceGnssOnly,
            Self::DeviceGnssOnly => Self::NetworkAssisted,
            Self::NetworkAssisted | Self::Off => Self::HighAccuracy,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::DeviceGnssOnly => "GPS Only",
            Self::HighAccuracy => "High Accuracy (GNSS + Wi-Fi/Cell)",
            Self::NetworkAssisted => "Network / Wi-Fi Assisted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationProviderKind {
    None = 0,
    GnssQmiLoc = 1,
    AssistedGnss = 2,
    NetworkWifiCell = 3,
}

impl LocationProviderKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "No Active Provider",
            Self::GnssQmiLoc => "Device GPS",
            Self::AssistedGnss => "A-GPS (GPS + Wi-Fi)",
            Self::NetworkWifiCell => "Wi-Fi / Cell Assisted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationAppId {
    Camera = 0,
    Clock = 1,
    Messages = 2,
    IndStore = 3,
    Diagnostics = 4,
}

impl LocationAppId {
    pub const ALL: [Self; 5] = [
        Self::Camera,
        Self::Clock,
        Self::Messages,
        Self::IndStore,
        Self::Diagnostics,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Camera => "Camera (Photo Geotags)",
            Self::Clock => "Clock (Timezone / Sun)",
            Self::Messages => "Messages (Share Pin)",
            Self::IndStore => "Ind Store (Regional Catalog)",
            Self::Diagnostics => "Diagnostics (GNSS Probe)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Camera => "Camera",
            Self::Clock => "Clock",
            Self::Messages => "Messages",
            Self::IndStore => "Ind Store",
            Self::Diagnostics => "Diag",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationFixState {
    Disabled,
    HardwareUnavailable,
    PermissionDenied,
    Searching,
    Valid,
}

impl LocationFixState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Location Disabled",
            Self::HardwareUnavailable => "GNSS/Network Provider Unavailable",
            Self::PermissionDenied => "App Permission Revoked",
            Self::Searching => "Acquiring Location",
            Self::Valid => "Verified Fix Active",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationError {
    MasterSwitchOff,
    AppPermissionDenied,
    HardwareProviderUnavailable,
    BackgroundTrackingBlocked,
    NoFixYet,
}

impl LocationError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MasterSwitchOff => "Location master switch is off",
            Self::AppPermissionDenied => "Location permission denied for app",
            Self::HardwareProviderUnavailable => "Location provider unavailable",
            Self::BackgroundTrackingBlocked => "Silent background location blocked by policy",
            Self::NoFixYet => "Waiting for valid GNSS position report",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocationFixSample {
    pub valid: bool,
    pub lat_e6: i32,
    pub lon_e6: i32,
    pub alt_m_tenths: i32,
    pub accuracy_m: u16,
    pub satellites_used: u8,
    pub provider: LocationProviderKind,
    pub timestamp_sec: i64,
}

impl LocationFixSample {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            lat_e6: 0,
            lon_e6: 0,
            alt_m_tenths: 0,
            accuracy_m: 0,
            satellites_used: 0,
            provider: LocationProviderKind::None,
            timestamp_sec: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocationHardwareStatus {
    pub qmi_loc_online: bool,
    pub qmi_loc_registered: bool,
    pub modem_pil_ready: bool,
    pub wifi_assist_ready: bool,
    pub active_provider: LocationProviderKind,
    pub fix_state: LocationFixState,
    pub status_summary: &'static str,
}

impl LocationHardwareStatus {
    pub const fn unprobed() -> Self {
        Self {
            qmi_loc_online: false,
            qmi_loc_registered: false,
            modem_pil_ready: false,
            wifi_assist_ready: false,
            active_provider: LocationProviderKind::None,
            fix_state: LocationFixState::HardwareUnavailable,
            status_summary: "Location services unavailable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocationAuditEntry {
    pub active: bool,
    pub app: LocationAppId,
    pub allowed: bool,
    pub foreground: bool,
    pub timestamp_sec: i64,
    pub outcome: &'static str,
}

impl LocationAuditEntry {
    pub const fn empty() -> Self {
        Self {
            active: false,
            app: LocationAppId::Diagnostics,
            allowed: false,
            foreground: false,
            timestamp_sec: 0,
            outcome: "",
        }
    }
}

pub struct LocationState {
    pub enabled: bool,
    pub mode: LocationMode,
    pub background_access_allowed: bool,
    pub app_allowed: [bool; 5],
    pub active_access_app: Option<LocationAppId>,
    pub last_fix: LocationFixSample,
    pub last_error: Option<&'static str>,
    pub access_requests: u32,
    pub denied_requests: u32,
    pub audit_ring: [LocationAuditEntry; MAX_LOC_AUDIT_LOG],
    pub audit_head: usize,
    pub saved_crc32c: u32,
}

impl LocationState {
    pub const fn new() -> Self {
        Self {
            enabled: false,
            mode: LocationMode::HighAccuracy,
            background_access_allowed: false,
            app_allowed: [false; 5],
            active_access_app: None,
            last_fix: LocationFixSample::empty(),
            last_error: None,
            access_requests: 0,
            denied_requests: 0,
            audit_ring: [LocationAuditEntry::empty(); MAX_LOC_AUDIT_LOG],
            audit_head: 0,
            saved_crc32c: 0,
        }
    }

    pub const fn is_app_allowed(&self, app: LocationAppId) -> bool {
        self.app_allowed[app as usize]
    }

    pub fn granted_app_count(&self) -> usize {
        self.app_allowed.iter().filter(|&&v| v).count()
    }

    pub fn set_app_permission(&mut self, app: LocationAppId, allowed: bool) {
        self.app_allowed[app as usize] = allowed;
        if !allowed && self.active_access_app == Some(app) {
            self.active_access_app = None;
        }
    }

    pub fn toggle_master(&mut self) -> bool {
        self.enabled = !self.enabled;
        if self.enabled && self.mode == LocationMode::Off {
            self.mode = LocationMode::HighAccuracy;
        }
        if !self.enabled {
            self.active_access_app = None;
            self.last_error = None;
        }
        self.enabled
    }

    pub fn cycle_mode(&mut self) {
        self.mode = self.mode.next_active();
        if !self.enabled {
            self.enabled = true;
        }
    }

    pub fn record_audit(
        &mut self,
        app: LocationAppId,
        allowed: bool,
        foreground: bool,
        timestamp_sec: i64,
        outcome: &'static str,
    ) {
        self.access_requests = self.access_requests.saturating_add(1);
        if !allowed {
            self.denied_requests = self.denied_requests.saturating_add(1);
        }
        self.audit_ring[self.audit_head] = LocationAuditEntry {
            active: true,
            app,
            allowed,
            foreground,
            timestamp_sec,
            outcome,
        };
        self.audit_head = (self.audit_head + 1) % MAX_LOC_AUDIT_LOG;
    }

    pub fn evaluate_access(
        &mut self,
        app: LocationAppId,
        foreground: bool,
        timestamp_sec: i64,
    ) -> Result<(), LocationError> {
        if !self.enabled || self.mode == LocationMode::Off {
            self.record_audit(app, false, foreground, timestamp_sec, "Blocked: master off");
            self.last_error = Some(LocationError::MasterSwitchOff.label());
            return Err(LocationError::MasterSwitchOff);
        }
        if !foreground && !self.background_access_allowed {
            self.record_audit(app, false, foreground, timestamp_sec, "Blocked: silent background");
            self.last_error = Some(LocationError::BackgroundTrackingBlocked.label());
            return Err(LocationError::BackgroundTrackingBlocked);
        }
        if !self.is_app_allowed(app) {
            self.record_audit(app, false, foreground, timestamp_sec, "Blocked: app denied");
            self.last_error = Some(LocationError::AppPermissionDenied.label());
            return Err(LocationError::AppPermissionDenied);
        }
        self.active_access_app = Some(app);
        Ok(())
    }

    pub fn latest_audit(&self) -> Option<&LocationAuditEntry> {
        let prev = if self.audit_head == 0 {
            MAX_LOC_AUDIT_LOG - 1
        } else {
            self.audit_head - 1
        };
        let e = &self.audit_ring[prev];
        if e.active { Some(e) } else { None }
    }

    pub fn serialize_block(&mut self, out: &mut [u8; LOC_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        out[p] = self.enabled as u8;
        out[p + 1] = self.mode.code();
        out[p + 2] = self.background_access_allowed as u8;
        let mut mask = 0u8;
        for i in 0..5 {
            if self.app_allowed[i] {
                mask |= 1u8 << i;
            }
        }
        out[p + 3] = mask;
        out[p + 4] = self.last_fix.valid as u8;
        out[p + 8..p + 12].copy_from_slice(&self.last_fix.lat_e6.to_le_bytes());
        out[p + 12..p + 16].copy_from_slice(&self.last_fix.lon_e6.to_le_bytes());
        out[p + 16..p + 20].copy_from_slice(&self.last_fix.alt_m_tenths.to_le_bytes());
        out[p + 20..p + 22].copy_from_slice(&self.last_fix.accuracy_m.to_le_bytes());
        out[p + 22] = self.last_fix.satellites_used;
        out[p + 24..p + 32].copy_from_slice(&self.last_fix.timestamp_sec.to_le_bytes());
        let _ = seal_ui_block(LOC_MAGIC, LOC_FORMAT_VER, 32, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; LOC_BLOCK_BYTES]) -> Result<(), &'static str> {
        let p = verify_ui_block(LOC_MAGIC, LOC_FORMAT_VER, blk)
            .ok_or("loc_crc_or_magic_mismatch")?;
        if p.len() < 32 {
            return Err("loc_truncated");
        }
        self.enabled = p[0] != 0;
        self.mode = LocationMode::from_code(p[1]);
        self.background_access_allowed = p[2] != 0;
        let mask = p[3];
        for i in 0..5 {
            self.app_allowed[i] = (mask & (1u8 << i)) != 0;
        }
        self.active_access_app = None;
        self.last_error = None;
        Ok(())
    }
}

/// Formats microdegrees (e.g. `28_613900`) into ASCII `"28.6139"`.
pub fn format_microdeg(val_e6: i32, out: &mut [u8; 16]) -> &str {
    let neg = val_e6 < 0;
    let abs = val_e6.unsigned_abs();
    let whole = abs / 1_000_000;
    let frac = (abs % 1_000_000) / 100; // 4 decimals
    let mut pos = 0usize;
    if neg {
        out[pos] = b'-';
        pos += 1;
    }
    let mut tmp = [0u8; 4];
    let mut d = 0usize;
    let mut n = whole;
    if n == 0 {
        tmp[0] = b'0';
        d = 1;
    } else {
        while n > 0 && d < tmp.len() {
            tmp[d] = b'0' + ((n % 10) as u8);
            n /= 10;
            d += 1;
        }
    }
    while d > 0 {
        d -= 1;
        out[pos] = tmp[d];
        pos += 1;
    }
    out[pos] = b'.';
    pos += 1;
    let divs = [1000u32, 100, 10, 1];
    for &dv in &divs {
        out[pos] = b'0' + (((frac / dv) % 10) as u8);
        pos += 1;
    }
    core::str::from_utf8(&out[..pos]).unwrap_or("0.0000")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_background_tracking_and_revoked_apps_are_blocked() {
        let mut loc = LocationState::new();
        assert_eq!(
            loc.evaluate_access(LocationAppId::Camera, true, 100),
            Err(LocationError::MasterSwitchOff)
        );
        loc.toggle_master();
        assert_eq!(
            loc.evaluate_access(LocationAppId::Camera, false, 101),
            Err(LocationError::BackgroundTrackingBlocked)
        );
        assert_eq!(
            loc.evaluate_access(LocationAppId::Camera, true, 102),
            Err(LocationError::AppPermissionDenied)
        );
        loc.set_app_permission(LocationAppId::Camera, true);
        assert_eq!(loc.evaluate_access(LocationAppId::Camera, true, 103), Ok(()));
    }

    #[test]
    fn location_state_block_persists_permissions_and_rejects_tamper() {
        let mut loc = LocationState::new();
        loc.enabled = true;
        loc.mode = LocationMode::DeviceGnssOnly;
        loc.set_app_permission(LocationAppId::Camera, true);
        loc.set_app_permission(LocationAppId::Diagnostics, true);

        let mut blk = [0u8; LOC_BLOCK_BYTES];
        loc.serialize_block(&mut blk);

        let mut restored = LocationState::new();
        restored.deserialize_block(&blk).expect("valid loc.db block");
        assert!(restored.enabled);
        assert_eq!(restored.mode, LocationMode::DeviceGnssOnly);
        assert!(restored.is_app_allowed(LocationAppId::Camera));
        assert!(restored.is_app_allowed(LocationAppId::Diagnostics));
        assert!(!restored.is_app_allowed(LocationAppId::Messages));

        blk[UI_BLOCK_HDR_LEN + 2] ^= 0x55;
        assert!(restored.deserialize_block(&blk).is_err());
    }

    #[test]
    fn format_microdeg_renders_signed_coordinates_without_floats() {
        let mut buf = [0u8; 16];
        assert_eq!(format_microdeg(28_613_900, &mut buf), "28.6139");
        assert_eq!(format_microdeg(-77_209_000, &mut buf), "-77.2090");
    }
}

//! Ind OS Native Connectivity State Machines — Wi-Fi (`SP-86`) & `netcfg.db` Codec
//!
//! Governing Standards:
//! - `SP-86` / `REQ-HW-109` / `REQ-NET-101` (`INV-WIFI-001..003`)
//! - `INV-COMP-002` (Zero heap allocation), `#![forbid(unsafe_code)]`, `CRC32C` 4 KiB IndFS block codec
//! - Honest hardware posture: zero simulated AP scan lists or fake DHCP connectivity without real driver readiness.

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, NOTES_BLOCK_BYTES, UI_BLOCK_HDR_LEN};

pub const NETCFG_BLOCK_BYTES: usize = NOTES_BLOCK_BYTES;
pub const MAX_WIFI_PROFILES: usize = 8;
pub const WIFI_SSID_CAP: usize = 32;
pub const WIFI_PSK_CAP: usize = 32;
pub const WIFI_STATE_TIMEOUT_MS: u64 = 5_000;

const NETCFG_MAGIC: [u8; 4] = *b"INCF";
const NETCFG_VERSION: u32 = 1;
const NETCFG_HDR_BYTES: usize = 16;
// Per slot (72 B): id(4) + flags(1) + sec(1) + ssid_len(1) + psk_len(1) + ssid(32) + psk(32) = 72 B
const WIFI_SLOT_BYTES: usize = 72;
// 16 + 8 * 72 = 592 B (bytes 600..3072 reserved for Sprint 11 BT paired devices inside same 4 KiB block)

pub fn format_mac_colon<'a>(mac: &[u8; 6], out: &'a mut [u8; 17]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut i = 0usize;
    while i < 6 {
        let base = i * 3;
        let b = mac[i];
        out[base] = HEX[(b >> 4) as usize];
        out[base + 1] = HEX[(b & 0x0F) as usize];
        if i < 5 {
            out[base + 2] = b':';
        }
        i += 1;
    }
    core::str::from_utf8(out).unwrap_or("00:00:00:00:00:00")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiSecurityKind {
    Open = 0,
    Wpa2Psk = 1,
    Wpa3Sae = 2,
}

impl WifiSecurityKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Wpa2Psk => "WPA2-PSK",
            Self::Wpa3Sae => "WPA3-SAE",
        }
    }

    pub const fn requires_psk(self) -> bool {
        !matches!(self, Self::Open)
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Wpa2Psk => Self::Wpa3Sae,
            Self::Wpa3Sae => Self::Open,
            Self::Open => Self::Wpa2Psk,
        }
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            0 => Self::Open,
            2 => Self::Wpa3Sae,
            _ => Self::Wpa2Psk,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiRadioPhase {
    Disabled,
    HardwareUnavailable,
    Enabling,
    Scanning,
    Authenticating,
    DhcpWait,
    Connected,
    ErrorTimeout,
}

impl WifiRadioPhase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Off",
            Self::HardwareUnavailable => "HW Pending",
            Self::Enabling => "Enabling...",
            Self::Scanning => "Scanning...",
            Self::Authenticating => "Authenticating...",
            Self::DhcpWait => "DHCP Wait...",
            Self::Connected => "Connected",
            Self::ErrorTimeout => "Timed Out",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiEditorField {
    Ssid,
    Psk,
}

impl WifiEditorField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ssid => "Network Name (SSID)",
            Self::Psk => "Passphrase (8-32 chars)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiView {
    Overview,
    AddProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiError {
    EmptySsid,
    WeakPsk,
    StoreFull,
    NotFound,
    HardwareDriverPending,
    ScanTimeout,
    CorruptData,
}

impl WifiError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptySsid => "Network SSID is required",
            Self::WeakPsk => "WPA2/WPA3 passphrase needs >= 8 chars",
            Self::StoreFull => "Saved networks full (max 8)",
            Self::NotFound => "Saved network not found",
            Self::HardwareDriverPending => "WCN3990 / ICNSS driver pending",
            Self::ScanTimeout => "Wi-Fi operation timed out",
            Self::CorruptData => "Corrupt netcfg CRC32C",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiProfile {
    pub id: u32,
    pub active: bool,
    pub auto_connect: bool,
    pub security: WifiSecurityKind,
    pub ssid: [u8; WIFI_SSID_CAP],
    pub ssid_len: u8,
    pub psk: [u8; WIFI_PSK_CAP],
    pub psk_len: u8,
}

impl WifiProfile {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            auto_connect: true,
            security: WifiSecurityKind::Wpa2Psk,
            ssid: [0; WIFI_SSID_CAP],
            ssid_len: 0,
            psk: [0; WIFI_PSK_CAP],
            psk_len: 0,
        }
    }

    pub fn ssid_str(&self) -> &str {
        core::str::from_utf8(&self.ssid[..(self.ssid_len as usize).min(WIFI_SSID_CAP)]).unwrap_or("")
    }

    pub fn psk_str(&self) -> &str {
        core::str::from_utf8(&self.psk[..(self.psk_len as usize).min(WIFI_PSK_CAP)]).unwrap_or("")
    }

    pub fn shred_zero(&mut self) {
        self.id = 0;
        self.active = false;
        self.auto_connect = false;
        self.security = WifiSecurityKind::Open;
        self.ssid.fill(0);
        self.ssid_len = 0;
        self.psk.fill(0);
        self.psk_len = 0;
    }
}

fn copy_ascii_clean(src: &str, dst: &mut [u8]) -> u8 {
    dst.fill(0);
    let mut len = 0usize;
    for &b in src.trim().as_bytes() {
        if len >= dst.len() {
            break;
        }
        if (0x20..=0x7E).contains(&b) {
            dst[len] = b;
            len += 1;
        }
    }
    len as u8
}

pub struct WifiConfigState {
    pub desired_enabled: bool,
    pub phase: WifiRadioPhase,
    pub phase_since_ms: u64,
    pub profiles: [WifiProfile; MAX_WIFI_PROFILES],
    pub next_id: u32,
    pub selected_profile_id: Option<u32>,
    pub scan_attempts: u32,
    pub last_scan_ap_count: usize,
    pub view: WifiView,
    pub draft_ssid: [u8; WIFI_SSID_CAP],
    pub draft_ssid_len: u8,
    pub draft_psk: [u8; WIFI_PSK_CAP],
    pub draft_psk_len: u8,
    pub draft_security: WifiSecurityKind,
    pub draft_auto_connect: bool,
    pub active_field: WifiEditorField,
    pub last_error: Option<&'static str>,
    pub last_notice: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl WifiConfigState {
    pub const fn new() -> Self {
        Self {
            desired_enabled: false,
            phase: WifiRadioPhase::Disabled,
            phase_since_ms: 0,
            profiles: [WifiProfile::empty(); MAX_WIFI_PROFILES],
            next_id: 1,
            selected_profile_id: None,
            scan_attempts: 0,
            last_scan_ap_count: 0,
            view: WifiView::Overview,
            draft_ssid: [0; WIFI_SSID_CAP],
            draft_ssid_len: 0,
            draft_psk: [0; WIFI_PSK_CAP],
            draft_psk_len: 0,
            draft_security: WifiSecurityKind::Wpa2Psk,
            draft_auto_connect: true,
            active_field: WifiEditorField::Ssid,
            last_error: None,
            last_notice: None,
            saved_crc32c: 0,
        }
    }

    pub fn active_profile_count(&self) -> usize {
        self.profiles.iter().filter(|p| p.active).count()
    }

    pub fn find_profile(&self, id: u32) -> Option<&WifiProfile> {
        self.profiles.iter().find(|p| p.active && p.id == id)
    }

    pub fn draft_field_str(&self, f: WifiEditorField) -> &str {
        let (b, l) = match f {
            WifiEditorField::Ssid => (&self.draft_ssid[..], self.draft_ssid_len as usize),
            WifiEditorField::Psk => (&self.draft_psk[..], self.draft_psk_len as usize),
        };
        core::str::from_utf8(&b[..l.min(b.len())]).unwrap_or("")
    }

    pub fn begin_add_profile(&mut self) {
        self.draft_ssid.fill(0);
        self.draft_ssid_len = 0;
        self.draft_psk.fill(0);
        self.draft_psk_len = 0;
        self.draft_security = WifiSecurityKind::Wpa2Psk;
        self.draft_auto_connect = true;
        self.active_field = WifiEditorField::Ssid;
        self.last_error = None;
        self.view = WifiView::AddProfile;
    }

    pub fn draft_push_byte(&mut self, ch: u8) {
        if !(0x20..=0x7E).contains(&ch) {
            return;
        }
        let (buf, len): (&mut [u8], &mut u8) = match self.active_field {
            WifiEditorField::Ssid => (&mut self.draft_ssid, &mut self.draft_ssid_len),
            WifiEditorField::Psk => (&mut self.draft_psk, &mut self.draft_psk_len),
        };
        let n = *len as usize;
        if n < buf.len() {
            buf[n] = ch;
            *len = (n + 1) as u8;
            self.last_error = None;
        }
    }

    pub fn draft_backspace(&mut self) {
        let (buf, len): (&mut [u8], &mut u8) = match self.active_field {
            WifiEditorField::Ssid => (&mut self.draft_ssid, &mut self.draft_ssid_len),
            WifiEditorField::Psk => (&mut self.draft_psk, &mut self.draft_psk_len),
        };
        if *len > 0 {
            let n = (*len as usize) - 1;
            buf[n] = 0;
            *len = n as u8;
        }
    }

    pub fn draft_clear_field(&mut self) {
        match self.active_field {
            WifiEditorField::Ssid => {
                self.draft_ssid.fill(0);
                self.draft_ssid_len = 0;
            }
            WifiEditorField::Psk => {
                self.draft_psk.fill(0);
                self.draft_psk_len = 0;
            }
        }
    }

    pub fn save_profile(
        &mut self,
        ssid: &str,
        psk: &str,
        security: WifiSecurityKind,
        auto_connect: bool,
    ) -> Result<u32, WifiError> {
        let ssid_trim = ssid.trim();
        if ssid_trim.is_empty() {
            self.last_error = Some(WifiError::EmptySsid.label());
            return Err(WifiError::EmptySsid);
        }
        let psk_trim = psk.trim();
        if security.requires_psk() && psk_trim.len() < 8 {
            self.last_error = Some(WifiError::WeakPsk.label());
            return Err(WifiError::WeakPsk);
        }

        if let Some(existing) = self
            .profiles
            .iter_mut()
            .find(|p| p.active && p.ssid_str() == ssid_trim)
        {
            existing.security = security;
            existing.auto_connect = auto_connect;
            if security.requires_psk() {
                existing.psk_len = copy_ascii_clean(psk_trim, &mut existing.psk);
            } else {
                existing.psk.fill(0);
                existing.psk_len = 0;
            }
            self.last_error = None;
            self.last_notice = Some("Updated saved network");
            return Ok(existing.id);
        }

        let Some(slot) = self.profiles.iter().position(|p| !p.active) else {
            self.last_error = Some(WifiError::StoreFull.label());
            return Err(WifiError::StoreFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mut prof = WifiProfile::empty();
        prof.id = id;
        prof.active = true;
        prof.auto_connect = auto_connect;
        prof.security = security;
        prof.ssid_len = copy_ascii_clean(ssid_trim, &mut prof.ssid);
        if security.requires_psk() {
            prof.psk_len = copy_ascii_clean(psk_trim, &mut prof.psk);
        }
        self.profiles[slot] = prof;
        self.last_error = None;
        self.last_notice = Some("Saved Wi-Fi profile");
        Ok(id)
    }

    pub fn commit_draft(&mut self) -> Result<u32, WifiError> {
        let mut sb = [0u8; WIFI_SSID_CAP];
        let mut pb = [0u8; WIFI_PSK_CAP];
        let sl = (self.draft_ssid_len as usize).min(WIFI_SSID_CAP);
        let pl = (self.draft_psk_len as usize).min(WIFI_PSK_CAP);
        sb[..sl].copy_from_slice(&self.draft_ssid[..sl]);
        pb[..pl].copy_from_slice(&self.draft_psk[..pl]);
        let ssid = core::str::from_utf8(&sb[..sl]).unwrap_or("");
        let psk = core::str::from_utf8(&pb[..pl]).unwrap_or("");
        let id = self.save_profile(ssid, psk, self.draft_security, self.draft_auto_connect)?;
        self.draft_psk.fill(0);
        self.draft_psk_len = 0;
        self.view = WifiView::Overview;
        Ok(id)
    }

    pub fn delete_profile(&mut self, id: u32) -> Result<(), WifiError> {
        let Some(prof) = self.profiles.iter_mut().find(|p| p.active && p.id == id) else {
            self.last_error = Some(WifiError::NotFound.label());
            return Err(WifiError::NotFound);
        };
        prof.shred_zero();
        if self.selected_profile_id == Some(id) {
            self.selected_profile_id = None;
        }
        self.last_error = None;
        self.last_notice = Some("Forgot Wi-Fi profile");
        Ok(())
    }

    /// Toggles desired Wi-Fi state while enforcing strict hardware honesty (`INV-WIFI-001`).
    pub fn request_toggle(&mut self, hw_driver_ready: bool, now_ms: u64) -> WifiRadioPhase {
        self.desired_enabled = !self.desired_enabled;
        self.phase_since_ms = now_ms;
        if !self.desired_enabled {
            self.phase = WifiRadioPhase::Disabled;
            self.last_scan_ap_count = 0;
            self.last_error = None;
            self.last_notice = Some("Wi-Fi preference off");
            return self.phase;
        }
        if !hw_driver_ready {
            self.phase = WifiRadioPhase::HardwareUnavailable;
            self.last_scan_ap_count = 0;
            self.last_error = Some(WifiError::HardwareDriverPending.label());
            self.last_notice = Some("Wi-Fi enabled pref saved (WCN3990 FW pending)");
        } else {
            self.phase = WifiRadioPhase::Enabling;
            self.last_error = None;
            self.last_notice = Some("Initializing WCN3990 radio");
        }
        self.phase
    }

    /// Requests real hardware Wi-Fi scan; never returns simulated APs (`INV-WIFI-002`).
    pub fn trigger_scan(&mut self, hw_driver_ready: bool, now_ms: u64) -> Result<(), WifiError> {
        self.scan_attempts = self.scan_attempts.saturating_add(1);
        self.phase_since_ms = now_ms;
        self.last_scan_ap_count = 0;
        if !hw_driver_ready {
            self.phase = WifiRadioPhase::HardwareUnavailable;
            self.last_error = Some("Scan failed: icnss@18800000 QMI FW pending");
            self.last_notice = None;
            return Err(WifiError::HardwareDriverPending);
        }
        self.desired_enabled = true;
        self.phase = WifiRadioPhase::Scanning;
        self.last_error = None;
        self.last_notice = Some("Scanning 2.4/5 GHz channels...");
        Ok(())
    }

    pub fn attempt_connect(&mut self, id: u32, hw_driver_ready: bool, now_ms: u64) -> Result<(), WifiError> {
        if self.find_profile(id).is_none() {
            self.last_error = Some(WifiError::NotFound.label());
            return Err(WifiError::NotFound);
        }
        self.selected_profile_id = Some(id);
        self.desired_enabled = true;
        self.phase_since_ms = now_ms;
        if !hw_driver_ready {
            self.phase = WifiRadioPhase::HardwareUnavailable;
            self.last_error = Some("Connect failed: WCN3990 QMI/CE driver pending");
            self.last_notice = None;
            return Err(WifiError::HardwareDriverPending);
        }
        self.phase = WifiRadioPhase::Authenticating;
        self.last_error = None;
        self.last_notice = Some("Authenticating with AP...");
        Ok(())
    }

    /// Enforces bounded state timeouts (`INV-WIFI-003`) so state machines never hang silently.
    pub fn tick(&mut self, hw_driver_ready: bool, now_ms: u64) {
        let transient = matches!(
            self.phase,
            WifiRadioPhase::Enabling
                | WifiRadioPhase::Scanning
                | WifiRadioPhase::Authenticating
                | WifiRadioPhase::DhcpWait
        );
        if !transient {
            return;
        }
        if !hw_driver_ready {
            self.phase = WifiRadioPhase::HardwareUnavailable;
            self.last_error = Some(WifiError::HardwareDriverPending.label());
            return;
        }
        if now_ms.saturating_sub(self.phase_since_ms) >= WIFI_STATE_TIMEOUT_MS {
            self.phase = WifiRadioPhase::ErrorTimeout;
            self.last_error = Some(WifiError::ScanTimeout.label());
        }
    }

    pub fn serialize_block(&mut self, out: &mut [u8; NETCFG_BLOCK_BYTES]) -> usize {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        out[p] = u8::from(self.desired_enabled);
        out[p + 1] = 0; // reserved BT desired_enabled in Sprint 11
        out[p + 2..p + 6].copy_from_slice(&self.next_id.to_le_bytes());

        let mut i = 0usize;
        while i < MAX_WIFI_PROFILES {
            let prof = &self.profiles[i];
            let base = p + NETCFG_HDR_BYTES + i * WIFI_SLOT_BYTES;
            out[base..base + 4].copy_from_slice(&prof.id.to_le_bytes());
            out[base + 4] = u8::from(prof.active) | (u8::from(prof.auto_connect) << 1);
            out[base + 5] = prof.security as u8;
            out[base + 6] = prof.ssid_len;
            out[base + 7] = prof.psk_len;
            out[base + 8..base + 40].copy_from_slice(&prof.ssid);
            out[base + 40..base + 72].copy_from_slice(&prof.psk);
            i += 1;
        }

        let payload_len = NETCFG_HDR_BYTES + MAX_WIFI_PROFILES * WIFI_SLOT_BYTES;
        let total = seal_ui_block(NETCFG_MAGIC, NETCFG_VERSION, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        total
    }

    pub fn deserialize_block(&mut self, blk: &[u8; NETCFG_BLOCK_BYTES]) -> Result<usize, WifiError> {
        let Some(payload) = verify_ui_block(NETCFG_MAGIC, NETCFG_VERSION, blk) else {
            return Err(WifiError::CorruptData);
        };
        let expected = NETCFG_HDR_BYTES + MAX_WIFI_PROFILES * WIFI_SLOT_BYTES;
        if payload.len() < expected {
            return Err(WifiError::CorruptData);
        }
        self.desired_enabled = payload[0] != 0;
        let next_id = u32::from_le_bytes([payload[2], payload[3], payload[4], payload[5]]);
        self.next_id = next_id.max(1);
        let mut loaded = 0usize;
        let mut i = 0usize;
        while i < MAX_WIFI_PROFILES {
            let base = NETCFG_HDR_BYTES + i * WIFI_SLOT_BYTES;
            let flags = payload[base + 4];
            let active = (flags & 1) != 0;
            let mut prof = WifiProfile::empty();
            if active {
                prof.id = u32::from_le_bytes([
                    payload[base],
                    payload[base + 1],
                    payload[base + 2],
                    payload[base + 3],
                ]);
                prof.active = true;
                prof.auto_connect = (flags & 2) != 0;
                prof.security = WifiSecurityKind::from_code(payload[base + 5]);
                prof.ssid_len = payload[base + 6].min(WIFI_SSID_CAP as u8);
                prof.psk_len = payload[base + 7].min(WIFI_PSK_CAP as u8);
                prof.ssid.copy_from_slice(&payload[base + 8..base + 40]);
                prof.psk.copy_from_slice(&payload[base + 40..base + 72]);
                loaded += 1;
            }
            self.profiles[i] = prof;
            i += 1;
        }
        self.phase = if self.desired_enabled {
            WifiRadioPhase::HardwareUnavailable
        } else {
            WifiRadioPhase::Disabled
        };
        self.saved_crc32c = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
        Ok(loaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sp86_wifi_validation_honest_scan_timeout_and_crc_roundtrip() {
        let mut st = WifiConfigState::new();
        assert_eq!(st.save_profile("", "secret123", WifiSecurityKind::Wpa2Psk, true), Err(WifiError::EmptySsid));
        assert_eq!(st.save_profile("Corp", "short", WifiSecurityKind::Wpa2Psk, true), Err(WifiError::WeakPsk));

        let id1 = st.save_profile("IndOS-Lab", "quantum-732g", WifiSecurityKind::Wpa2Psk, true).unwrap();
        let id2 = st.save_profile("Guest-Open", "ignoredpsk", WifiSecurityKind::Open, false).unwrap();
        assert_eq!(st.active_profile_count(), 2);
        assert_eq!(st.find_profile(id2).unwrap().psk_str(), "");

        // Hardware unavailable: toggle/scan/connect NEVER fabricate APs or Connected state
        assert_eq!(st.request_toggle(false, 100), WifiRadioPhase::HardwareUnavailable);
        assert_eq!(st.trigger_scan(false, 200), Err(WifiError::HardwareDriverPending));
        assert_eq!(st.last_scan_ap_count, 0);
        assert_eq!(st.attempt_connect(id1, false, 300), Err(WifiError::HardwareDriverPending));
        assert_ne!(st.phase, WifiRadioPhase::Connected);

        // Simulated ready state still enforces bounded timeouts
        assert_eq!(st.trigger_scan(true, 1000), Ok(()));
        assert_eq!(st.phase, WifiRadioPhase::Scanning);
        st.tick(true, 1000 + WIFI_STATE_TIMEOUT_MS);
        assert_eq!(st.phase, WifiRadioPhase::ErrorTimeout);

        // IndFS CRC32C block roundtrip & tamper rejection
        let mut blk = [0u8; NETCFG_BLOCK_BYTES];
        st.serialize_block(&mut blk);
        let mut rt = WifiConfigState::new();
        assert_eq!(rt.deserialize_block(&blk).unwrap(), 2);
        assert!(rt.desired_enabled);
        assert_eq!(rt.find_profile(id1).unwrap().ssid_str(), "IndOS-Lab");

        let mut bad = blk;
        bad[UI_BLOCK_HDR_LEN + NETCFG_HDR_BYTES + 12] ^= 0x55;
        assert_eq!(rt.deserialize_block(&bad), Err(WifiError::CorruptData));

        // Forget zeroes PSK bytes cleanly
        st.delete_profile(id1).unwrap();
        assert!(st.profiles[0].psk.iter().all(|&b| b == 0));

        let mut mb = [0u8; 17];
        assert_eq!(format_mac_colon(&[0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD], &mut mb), "C8:58:95:AA:B2:CD");
    }
}

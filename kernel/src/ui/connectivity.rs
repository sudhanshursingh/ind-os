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

pub const MAX_BT_PAIRED: usize = 8;
pub const BT_NAME_CAP: usize = 24;
pub const BT_HCI_TIMEOUT_MS: u64 = 5_000;

pub const H4_PKT_CMD: u8 = 0x01;
pub const H4_PKT_EVT: u8 = 0x04;
pub const HCI_EVT_COMMAND_COMPLETE: u8 = 0x0E;
pub const HCI_EVT_COMMAND_STATUS: u8 = 0x0F;
pub const HCI_EVT_HARDWARE_ERROR: u8 = 0x10;

pub const HCI_OPCODE_RESET: u16 = 0x0C03;
pub const HCI_OPCODE_READ_BD_ADDR: u16 = 0x1009;
pub const HCI_OPCODE_LE_SET_SCAN_PARAMS: u16 = 0x200B;
pub const HCI_OPCODE_LE_SET_SCAN_ENABLE: u16 = 0x200C;

const NETCFG_MAGIC: [u8; 4] = *b"INCF";
const NETCFG_VERSION: u32 = 1;
const NETCFG_HDR_BYTES: usize = 16;
const WIFI_SLOT_BYTES: usize = 72;
const NETCFG_WIFI_LEN: usize = NETCFG_HDR_BYTES + MAX_WIFI_PROFILES * WIFI_SLOT_BYTES; // 592 B
// BT slot (40 B): id(4) + flags(1) + class(1) + name_len(1) + link_present(1) + addr(6) + name(24) + rsv(2)
const BT_SLOT_BYTES: usize = 40;
const NETCFG_BT_LEN: usize = MAX_BT_PAIRED * BT_SLOT_BYTES; // 320 B
const NETCFG_FULL_LEN: usize = NETCFG_WIFI_LEN + NETCFG_BT_LEN; // 912 B <= 4080 B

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
    Ready,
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
            Self::HardwareUnavailable => "Disconnected",
            Self::Enabling => "Starting",
            Self::Ready => "Ready",
            Self::Scanning => "Scanning",
            Self::Authenticating => "Connecting",
            Self::DhcpWait => "Connecting",
            Self::Connected => "Connected",
            Self::ErrorTimeout => "Connection failed",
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
            Self::HardwareDriverPending => "Wi-Fi driver unavailable",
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

pub const MAX_WIFI_SCAN_RESULTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiScanResultEntry {
    pub active: bool,
    pub ssid: [u8; WIFI_SSID_CAP],
    pub ssid_len: u8,
    pub bssid: [u8; 6],
    pub rssi_dbm: i8,
    pub channel: u8,
    pub security: WifiSecurityKind,
}

impl WifiScanResultEntry {
    pub const fn empty() -> Self {
        Self {
            active: false,
            ssid: [0; WIFI_SSID_CAP],
            ssid_len: 0,
            bssid: [0; 6],
            rssi_dbm: 0,
            channel: 0,
            security: WifiSecurityKind::Open,
        }
    }

    pub fn ssid_str(&self) -> &str {
        let n = (self.ssid_len as usize).min(self.ssid.len());
        core::str::from_utf8(&self.ssid[..n]).unwrap_or("")
    }
}

pub struct WifiConfigState {
    pub desired_enabled: bool,
    pub phase: WifiRadioPhase,
    pub phase_since_ms: u64,
    pub profiles: [WifiProfile; MAX_WIFI_PROFILES],
    pub scan_results: [WifiScanResultEntry; MAX_WIFI_SCAN_RESULTS],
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
            scan_results: [WifiScanResultEntry::empty(); MAX_WIFI_SCAN_RESULTS],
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

    pub fn begin_add_profile_with(&mut self, ssid: &str, security: WifiSecurityKind) {
        self.begin_add_profile();
        self.draft_ssid_len = copy_ascii_clean(ssid.trim(), &mut self.draft_ssid);
        self.draft_security = security;
        self.active_field = if security.requires_psk() && self.draft_ssid_len > 0 {
            WifiEditorField::Psk
        } else {
            WifiEditorField::Ssid
        };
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
            self.last_notice = Some("Wi-Fi saved; waiting for radio");
        } else {
            self.phase = WifiRadioPhase::Enabling;
            self.last_error = None;
            self.last_notice = Some("Starting Wi-Fi");
        }
        self.phase
    }

    /// Requests real hardware Wi-Fi scan; never returns simulated APs (`INV-WIFI-002`).
    pub fn trigger_scan(&mut self, hw_driver_ready: bool, now_ms: u64) -> Result<(), WifiError> {
        self.scan_attempts = self.scan_attempts.saturating_add(1);
        self.phase_since_ms = now_ms;
        self.clear_scan_results();
        if !hw_driver_ready {
            self.phase = WifiRadioPhase::HardwareUnavailable;
            self.last_error = Some("Unable to scan Wi-Fi right now");
            self.last_notice = None;
            return Err(WifiError::HardwareDriverPending);
        }
        self.desired_enabled = true;
        self.phase = WifiRadioPhase::Scanning;
        self.last_error = None;
        self.last_notice = Some("Scanning for Wi-Fi networks...");
        Ok(())
    }

    pub fn clear_scan_results(&mut self) {
        self.scan_results = [WifiScanResultEntry::empty(); MAX_WIFI_SCAN_RESULTS];
        self.last_scan_ap_count = 0;
    }

    pub fn set_real_scan_results(&mut self, entries: &[WifiScanResultEntry]) {
        self.clear_scan_results();
        let mut count = 0usize;
        for &e in entries {
            if !e.active || count >= MAX_WIFI_SCAN_RESULTS {
                continue;
            }
            self.scan_results[count] = e;
            count += 1;
        }
        self.last_scan_ap_count = count;
        self.phase = WifiRadioPhase::Ready;
        self.last_error = None;
        self.last_notice = Some(if count > 0 {
            "Wi-Fi scan complete"
        } else {
            "No Wi-Fi networks found"
        });
    }

    pub fn fail_scan_with_hw_error(&mut self, reason: &'static str) {
        self.clear_scan_results();
        self.phase = WifiRadioPhase::HardwareUnavailable;
        self.last_error = Some(reason);
        self.last_notice = None;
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
            self.last_error = Some("Unable to connect right now");
            self.last_notice = None;
            return Err(WifiError::HardwareDriverPending);
        }
        self.phase = WifiRadioPhase::Authenticating;
        self.last_error = None;
        self.last_notice = Some("Connecting to Wi-Fi...");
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
        self.write_to_payload(&mut out[p..p + NETCFG_WIFI_LEN]);
        let total = seal_ui_block(NETCFG_MAGIC, NETCFG_VERSION, NETCFG_WIFI_LEN, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        total
    }

    pub fn deserialize_block(&mut self, blk: &[u8; NETCFG_BLOCK_BYTES]) -> Result<usize, WifiError> {
        let Some(payload) = verify_ui_block(NETCFG_MAGIC, NETCFG_VERSION, blk) else {
            return Err(WifiError::CorruptData);
        };
        if payload.len() < NETCFG_WIFI_LEN {
            return Err(WifiError::CorruptData);
        }
        let loaded = self.read_from_payload(payload);
        self.saved_crc32c = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
        Ok(loaded)
    }

    pub fn write_to_payload(&self, payload: &mut [u8]) {
        payload[0] = u8::from(self.desired_enabled);
        payload[2..6].copy_from_slice(&self.next_id.to_le_bytes());
        let mut i = 0usize;
        while i < MAX_WIFI_PROFILES {
            let prof = &self.profiles[i];
            let base = NETCFG_HDR_BYTES + i * WIFI_SLOT_BYTES;
            payload[base..base + 4].copy_from_slice(&prof.id.to_le_bytes());
            payload[base + 4] = u8::from(prof.active) | (u8::from(prof.auto_connect) << 1);
            payload[base + 5] = prof.security as u8;
            payload[base + 6] = prof.ssid_len;
            payload[base + 7] = prof.psk_len;
            payload[base + 8..base + 40].copy_from_slice(&prof.ssid);
            payload[base + 40..base + 72].copy_from_slice(&prof.psk);
            i += 1;
        }
    }

    fn read_from_payload(&mut self, payload: &[u8]) -> usize {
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
        loaded
    }
}

/// Real H4 + HCI command encoder (`SP-87` / `INV-BT-001`): `[0x01, op_lo, op_hi, len, params...]`.
pub fn encode_hci_command(opcode: u16, params: &[u8], out: &mut [u8]) -> Option<usize> {
    if params.len() > 255 || out.len() < 4 + params.len() {
        return None;
    }
    out[0] = H4_PKT_CMD;
    out[1..3].copy_from_slice(&opcode.to_le_bytes());
    out[3] = params.len() as u8;
    if !params.is_empty() {
        out[4..4 + params.len()].copy_from_slice(params);
    }
    Some(4 + params.len())
}

pub fn encode_hci_reset(out: &mut [u8; 4]) -> usize {
    encode_hci_command(HCI_OPCODE_RESET, &[], out).unwrap_or(0)
}

pub fn encode_hci_le_set_scan_enable(enable: bool, filter_dup: bool, out: &mut [u8; 6]) -> usize {
    let params = [u8::from(enable), u8::from(filter_dup)];
    encode_hci_command(HCI_OPCODE_LE_SET_SCAN_ENABLE, &params, out).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HciEvent {
    CommandComplete {
        num_pkts: u8,
        opcode: u16,
        status: u8,
    },
    CommandStatus {
        status: u8,
        num_pkts: u8,
        opcode: u16,
    },
    HardwareError(u8),
}

/// Bounds-checked Bluetooth H4/HCI event frame decoder (`INV-BT-002`).
pub fn decode_h4_event(frame: &[u8]) -> Result<HciEvent, BtError> {
    if frame.len() < 3 || frame[0] != H4_PKT_EVT {
        return Err(BtError::InvalidHciFrame);
    }
    let evt_code = frame[1];
    let plen = frame[2] as usize;
    if frame.len() < 3 + plen {
        return Err(BtError::InvalidHciFrame);
    }
    let body = &frame[3..3 + plen];
    match evt_code {
        HCI_EVT_COMMAND_COMPLETE => {
            if body.len() < 4 {
                return Err(BtError::InvalidHciFrame);
            }
            Ok(HciEvent::CommandComplete {
                num_pkts: body[0],
                opcode: u16::from_le_bytes([body[1], body[2]]),
                status: body[3],
            })
        }
        HCI_EVT_COMMAND_STATUS => {
            if body.len() < 4 {
                return Err(BtError::InvalidHciFrame);
            }
            Ok(HciEvent::CommandStatus {
                status: body[0],
                num_pkts: body[1],
                opcode: u16::from_le_bytes([body[2], body[3]]),
            })
        }
        HCI_EVT_HARDWARE_ERROR => {
            if body.is_empty() {
                return Err(BtError::InvalidHciFrame);
            }
            Ok(HciEvent::HardwareError(body[0]))
        }
        _ => Err(BtError::InvalidHciFrame),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtDeviceClass {
    Audio = 0,
    Keyboard = 1,
    Wearable = 2,
    Peripheral = 3,
    Phone = 4,
}

impl BtDeviceClass {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Keyboard => "Keyboard",
            Self::Wearable => "Wearable",
            Self::Peripheral => "Device",
            Self::Phone => "Phone",
        }
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            0 => Self::Audio,
            1 => Self::Keyboard,
            2 => Self::Wearable,
            4 => Self::Phone,
            _ => Self::Peripheral,
        }
    }
}

pub const MAX_BT_PICKER_FILES: usize = 6;
pub const MAX_BT_TRANSFER_HISTORY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtSettingsView {
    Main,
    FilePicker,
    Transfer,
    Diagnostics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferDirection {
    Send,
    Receive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferKindTag {
    Image,
    Video,
    Pdf,
    Document,
    Audio,
    File,
}

impl BtTransferKindTag {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Image => "IMG",
            Self::Video => "VID",
            Self::Pdf => "PDF",
            Self::Document => "DOC",
            Self::Audio => "AUD",
            Self::File => "FILE",
        }
    }

    pub fn from_filename(name: &str) -> Self {
        let b = name.as_bytes();
        let dot = b.iter().rposition(|&c| c == b'.');
        let ext = match dot {
            Some(i) if i + 1 < b.len() => &b[i + 1..],
            _ => return Self::File,
        };
        let eq = |target: &[u8]| -> bool {
            if ext.len() != target.len() {
                return false;
            }
            let mut k = 0;
            while k < ext.len() {
                if ext[k].to_ascii_lowercase() != target[k] {
                    return false;
                }
                k += 1;
            }
            true
        };
        if eq(b"qoi") || eq(b"bmp") || eq(b"jpg") || eq(b"jpeg") || eq(b"png") || eq(b"gif") || eq(b"webp") {
            Self::Image
        } else if eq(b"mp4") || eq(b"mkv") || eq(b"mov") || eq(b"webm") {
            Self::Video
        } else if eq(b"pdf") {
            Self::Pdf
        } else if eq(b"txt") || eq(b"md") || eq(b"doc") || eq(b"docx") || eq(b"csv") {
            Self::Document
        } else if eq(b"mp3") || eq(b"wav") || eq(b"ogg") || eq(b"flac") || eq(b"aac") {
            Self::Audio
        } else {
            Self::File
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferUiPhase {
    Idle,
    Negotiating,
    Sending,
    AwaitingPeerConfirm,
    IncomingOffer,
    Receiving,
    Completed,
    Failed,
    Cancelled,
}

impl BtTransferUiPhase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Negotiating => "Connecting File Share...",
            Self::Sending => "Sending file...",
            Self::AwaitingPeerConfirm => "Waiting for confirmation...",
            Self::IncomingOffer => "Incoming file request",
            Self::Receiving => "Receiving file...",
            Self::Completed => "Transfer complete",
            Self::Failed => "Transfer failed",
            Self::Cancelled => "Transfer cancelled",
        }
    }

    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Negotiating
                | Self::Sending
                | Self::AwaitingPeerConfirm
                | Self::IncomingOffer
                | Self::Receiving
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferOutcome {
    Sent,
    Received,
    Declined,
    Failed,
    Cancelled,
}

impl BtTransferOutcome {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sent => "Sent",
            Self::Received => "Received",
            Self::Declined => "Declined",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtPickableFileEntry {
    pub active: bool,
    pub name: [u8; 24],
    pub name_len: u8,
    pub size_bytes: u64,
    pub kind: BtTransferKindTag,
}

impl BtPickableFileEntry {
    pub const fn empty() -> Self {
        Self {
            active: false,
            name: [0; 24],
            name_len: 0,
            size_bytes: 0,
            kind: BtTransferKindTag::File,
        }
    }

    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name[..(self.name_len as usize).min(24)]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtTransferRecord {
    pub active: bool,
    pub direction: BtTransferDirection,
    pub peer_name: [u8; BT_NAME_CAP],
    pub peer_name_len: u8,
    pub filename: [u8; 24],
    pub filename_len: u8,
    pub kind: BtTransferKindTag,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub outcome: Option<BtTransferOutcome>,
    pub status_msg: &'static str,
}

impl BtTransferRecord {
    pub const fn empty() -> Self {
        Self {
            active: false,
            direction: BtTransferDirection::Send,
            peer_name: [0; BT_NAME_CAP],
            peer_name_len: 0,
            filename: [0; 24],
            filename_len: 0,
            kind: BtTransferKindTag::File,
            bytes_done: 0,
            total_bytes: 0,
            outcome: None,
            status_msg: "",
        }
    }

    pub fn peer_str(&self) -> &str {
        core::str::from_utf8(&self.peer_name[..(self.peer_name_len as usize).min(BT_NAME_CAP)]).unwrap_or("Phone")
    }

    pub fn filename_str(&self) -> &str {
        core::str::from_utf8(&self.filename[..(self.filename_len as usize).min(24)]).unwrap_or("")
    }

    pub fn percent_u8(&self) -> u8 {
        if self.total_bytes == 0 {
            return if self.outcome == Some(BtTransferOutcome::Sent) || self.outcome == Some(BtTransferOutcome::Received) {
                100
            } else {
                0
            };
        }
        ((self.bytes_done.saturating_mul(100)) / self.total_bytes).min(100) as u8
    }
}

pub fn format_bytes_compact<'a>(bytes: u64, out: &'a mut [u8; 20]) -> &'a str {
    let mut pos = 0usize;
    let push_u64 = |mut v: u64, buf: &mut [u8], p: &mut usize| {
        if v == 0 {
            if *p < buf.len() {
                buf[*p] = b'0';
                *p += 1;
            }
            return;
        }
        let mut tmp = [0u8; 20];
        let mut n = 0usize;
        while v > 0 && n < tmp.len() {
            tmp[n] = b'0' + (v % 10) as u8;
            v /= 10;
            n += 1;
        }
        while n > 0 && *p < buf.len() {
            n -= 1;
            buf[*p] = tmp[n];
            *p += 1;
        }
    };
    let push_s = |s: &[u8], buf: &mut [u8], p: &mut usize| {
        for &c in s {
            if *p < buf.len() {
                buf[*p] = c;
                *p += 1;
            }
        }
    };
    if bytes < 1024 {
        push_u64(bytes, out, &mut pos);
        push_s(b" B", out, &mut pos);
    } else if bytes < 1024 * 1024 {
        let kb = bytes / 1024;
        push_u64(kb.max(1), out, &mut pos);
        push_s(b" KB", out, &mut pos);
    } else {
        let mb_tenths = (bytes.saturating_mul(10)) / (1024 * 1024);
        push_u64(mb_tenths / 10, out, &mut pos);
        push_s(b".", out, &mut pos);
        push_u64(mb_tenths % 10, out, &mut pos);
        push_s(b" MB", out, &mut pos);
    }
    core::str::from_utf8(&out[..pos]).unwrap_or("0 B")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtRadioPhase {
    Disabled,
    HardwareUnavailable,
    HciResetting,
    Ready,
    Scanning,
    Pairing,
    Connected,
    ErrorTimeout,
}

impl BtRadioPhase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Off",
            Self::HardwareUnavailable => "Disconnected",
            Self::HciResetting => "Starting",
            Self::Ready => "Ready",
            Self::Scanning => "Discovering",
            Self::Pairing => "Pairing",
            Self::Connected => "Connected",
            Self::ErrorTimeout => "Connection failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtError {
    EmptyName,
    StoreFull,
    NotFound,
    HardwareDriverPending,
    InvalidHciFrame,
    HciTimeout,
    CorruptData,
}

impl BtError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyName => "Device name required",
            Self::StoreFull => "Paired devices full (max 8)",
            Self::NotFound => "Paired device not found",
            Self::HardwareDriverPending => "Bluetooth driver unavailable",
            Self::InvalidHciFrame => "Invalid H4/HCI packet",
            Self::HciTimeout => "HCI command timed out",
            Self::CorruptData => "Corrupt netcfg CRC32C",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtPairedDevice {
    pub id: u32,
    pub active: bool,
    pub auto_connect: bool,
    pub is_ble: bool,
    pub class: BtDeviceClass,
    pub link_key_present: bool,
    pub addr: [u8; 6],
    pub name: [u8; BT_NAME_CAP],
    pub name_len: u8,
}

impl BtPairedDevice {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            auto_connect: false,
            is_ble: true,
            class: BtDeviceClass::Peripheral,
            link_key_present: false,
            addr: [0; 6],
            name: [0; BT_NAME_CAP],
            name_len: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name[..(self.name_len as usize).min(BT_NAME_CAP)]).unwrap_or("")
    }

    pub fn shred_zero(&mut self) {
        self.id = 0;
        self.active = false;
        self.auto_connect = false;
        self.is_ble = false;
        self.class = BtDeviceClass::Peripheral;
        self.link_key_present = false;
        self.addr.fill(0);
        self.name.fill(0);
        self.name_len = 0;
    }
}

pub const MAX_BT_SCAN_RESULTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtScanResultEntry {
    pub active: bool,
    pub addr: [u8; 6],
    pub name: [u8; BT_NAME_CAP],
    pub name_len: u8,
    pub rssi_dbm: i8,
    pub is_ble: bool,
    pub class: BtDeviceClass,
}

impl BtScanResultEntry {
    pub const fn empty() -> Self {
        Self {
            active: false,
            addr: [0; 6],
            name: [0; BT_NAME_CAP],
            name_len: 0,
            rssi_dbm: 0,
            is_ble: true,
            class: BtDeviceClass::Peripheral,
        }
    }

    pub fn name_str(&self) -> &str {
        let n = (self.name_len as usize).min(self.name.len());
        core::str::from_utf8(&self.name[..n]).unwrap_or("")
    }
}

pub struct BtConfigState {
    pub desired_enabled: bool,
    pub discoverable: bool,
    pub phase: BtRadioPhase,
    pub phase_since_ms: u64,
    pub devices: [BtPairedDevice; MAX_BT_PAIRED],
    pub scan_results: [BtScanResultEntry; MAX_BT_SCAN_RESULTS],
    pub next_id: u32,
    pub selected_device_id: Option<u32>,
    pub scan_attempts: u32,
    pub last_scan_count: usize,
    pub hci_codec_verified: bool,
    pub last_error: Option<&'static str>,
    pub last_notice: Option<&'static str>,
    pub saved_crc32c: u32,
    pub view: BtSettingsView,
    pub transfer_phase: BtTransferUiPhase,
    pub active_transfer: BtTransferRecord,
    pub picker_files: [BtPickableFileEntry; MAX_BT_PICKER_FILES],
    pub picker_count: usize,
    pub history: [BtTransferRecord; MAX_BT_TRANSFER_HISTORY],
    pub history_count: usize,
}

impl BtConfigState {
    pub const fn new() -> Self {
        Self {
            desired_enabled: false,
            discoverable: false,
            phase: BtRadioPhase::Disabled,
            phase_since_ms: 0,
            devices: [BtPairedDevice::empty(); MAX_BT_PAIRED],
            scan_results: [BtScanResultEntry::empty(); MAX_BT_SCAN_RESULTS],
            next_id: 1,
            selected_device_id: None,
            scan_attempts: 0,
            last_scan_count: 0,
            hci_codec_verified: false,
            last_error: None,
            last_notice: None,
            saved_crc32c: 0,
            view: BtSettingsView::Main,
            transfer_phase: BtTransferUiPhase::Idle,
            active_transfer: BtTransferRecord::empty(),
            picker_files: [BtPickableFileEntry::empty(); MAX_BT_PICKER_FILES],
            picker_count: 0,
            history: [BtTransferRecord::empty(); MAX_BT_TRANSFER_HISTORY],
            history_count: 0,
        }
    }

    pub fn paired_count(&self) -> usize {
        self.devices.iter().filter(|d| d.active).count()
    }

    pub fn find_device(&self, id: u32) -> Option<&BtPairedDevice> {
        self.devices.iter().find(|d| d.active && d.id == id)
    }

    pub fn connected_device(&self) -> Option<&BtPairedDevice> {
        if self.phase != BtRadioPhase::Connected {
            return None;
        }
        self.selected_device_id.and_then(|id| self.find_device(id))
    }

    pub fn refresh_picker_files(&mut self, entries: &[([u8; 24], u8, u64)]) {
        self.picker_files = [BtPickableFileEntry::empty(); MAX_BT_PICKER_FILES];
        let mut cnt = 0usize;
        for &(name, name_len, size_bytes) in entries {
            if cnt >= MAX_BT_PICKER_FILES || name_len == 0 {
                continue;
            }
            let nstr = core::str::from_utf8(&name[..(name_len as usize).min(24)]).unwrap_or("");
            if nstr.ends_with(".db")
                || nstr.starts_with('~')
                || nstr == "diag_boot.log"
                || nstr == "kpan"
                || size_bytes == 0
            {
                continue;
            }
            self.picker_files[cnt] = BtPickableFileEntry {
                active: true,
                name,
                name_len,
                size_bytes,
                kind: BtTransferKindTag::from_filename(nstr),
            };
            cnt += 1;
        }
        self.picker_count = cnt;
    }

    pub fn begin_outgoing_transfer_ui(
        &mut self,
        peer_name: &str,
        filename: &str,
        total_bytes: u64,
        kind: BtTransferKindTag,
    ) {
        let mut rec = BtTransferRecord::empty();
        rec.active = true;
        rec.direction = BtTransferDirection::Send;
        rec.peer_name_len = copy_ascii_clean(peer_name, &mut rec.peer_name);
        let fb = filename.as_bytes();
        let fl = fb.len().min(rec.filename.len());
        rec.filename[..fl].copy_from_slice(&fb[..fl]);
        rec.filename_len = fl as u8;
        rec.kind = kind;
        rec.bytes_done = 0;
        rec.total_bytes = total_bytes;
        rec.status_msg = "Connecting OPP file transfer...";
        self.active_transfer = rec;
        self.transfer_phase = BtTransferUiPhase::Negotiating;
        self.view = BtSettingsView::Transfer;
        self.last_error = None;
        self.last_notice = Some("Starting file transfer...");
    }

    pub fn present_incoming_offer_ui(
        &mut self,
        peer_name: &str,
        filename: &str,
        total_bytes: u64,
        kind: BtTransferKindTag,
    ) {
        let mut rec = BtTransferRecord::empty();
        rec.active = true;
        rec.direction = BtTransferDirection::Receive;
        rec.peer_name_len = copy_ascii_clean(peer_name, &mut rec.peer_name);
        let fb = filename.as_bytes();
        let fl = fb.len().min(rec.filename.len());
        rec.filename[..fl].copy_from_slice(&fb[..fl]);
        rec.filename_len = fl as u8;
        rec.kind = kind;
        rec.bytes_done = 0;
        rec.total_bytes = total_bytes;
        rec.status_msg = "Accept incoming file?";
        self.active_transfer = rec;
        self.transfer_phase = BtTransferUiPhase::IncomingOffer;
        self.last_error = None;
        self.last_notice = Some("Incoming Bluetooth file");
    }

    pub fn update_transfer_progress_ui(
        &mut self,
        phase: BtTransferUiPhase,
        bytes_done: u64,
        total_bytes: u64,
        status_msg: &'static str,
    ) {
        self.transfer_phase = phase;
        self.active_transfer.bytes_done = bytes_done;
        if total_bytes > 0 {
            self.active_transfer.total_bytes = total_bytes;
        }
        self.active_transfer.status_msg = status_msg;
        if phase == BtTransferUiPhase::Failed {
            self.last_error = Some(status_msg);
        } else {
            self.last_notice = Some(status_msg);
        }
    }

    pub fn finish_transfer_ui(&mut self, outcome: BtTransferOutcome, status_msg: &'static str) {
        self.active_transfer.outcome = Some(outcome);
        self.active_transfer.status_msg = status_msg;
        self.transfer_phase = match outcome {
            BtTransferOutcome::Sent | BtTransferOutcome::Received => BtTransferUiPhase::Completed,
            BtTransferOutcome::Cancelled => BtTransferUiPhase::Cancelled,
            BtTransferOutcome::Declined | BtTransferOutcome::Failed => BtTransferUiPhase::Failed,
        };
        if matches!(outcome, BtTransferOutcome::Sent | BtTransferOutcome::Received) {
            self.active_transfer.bytes_done = self.active_transfer.total_bytes;
            self.last_error = None;
            self.last_notice = Some(status_msg);
        } else if outcome == BtTransferOutcome::Cancelled {
            self.last_error = None;
            self.last_notice = Some(status_msg);
        } else {
            self.last_error = Some(status_msg);
        }
        // Shift history newest-first
        let mut i = MAX_BT_TRANSFER_HISTORY - 1;
        while i > 0 {
            self.history[i] = self.history[i - 1];
            i -= 1;
        }
        self.history[0] = self.active_transfer;
        self.history_count = (self.history_count + 1).min(MAX_BT_TRANSFER_HISTORY);
    }

    pub fn add_paired_record(
        &mut self,
        name: &str,
        addr: [u8; 6],
        class: BtDeviceClass,
        auto_connect: bool,
    ) -> Result<u32, BtError> {
        self.add_paired_record_with_type(name, addr, class, auto_connect, true)
    }

    pub fn add_paired_record_with_type(
        &mut self,
        name: &str,
        addr: [u8; 6],
        class: BtDeviceClass,
        auto_connect: bool,
        is_ble: bool,
    ) -> Result<u32, BtError> {
        let trim = name.trim();
        if trim.is_empty() {
            return Err(BtError::EmptyName);
        }
        if let Some(existing) = self.devices.iter_mut().find(|d| d.active && d.addr == addr) {
            existing.name_len = copy_ascii_clean(trim, &mut existing.name);
            existing.class = class;
            existing.auto_connect = auto_connect;
            existing.is_ble = is_ble;
            return Ok(existing.id);
        }
        let Some(slot) = self.devices.iter().position(|d| !d.active) else {
            return Err(BtError::StoreFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mut dev = BtPairedDevice::empty();
        dev.id = id;
        dev.active = true;
        dev.auto_connect = auto_connect;
        dev.class = class;
        dev.is_ble = is_ble;
        dev.link_key_present = false;
        dev.addr = addr;
        dev.name_len = copy_ascii_clean(trim, &mut dev.name);
        self.devices[slot] = dev;
        Ok(id)
    }

    pub fn unpair_device(&mut self, id: u32) -> Result<(), BtError> {
        let Some(dev) = self.devices.iter_mut().find(|d| d.active && d.id == id) else {
            self.last_error = Some(BtError::NotFound.label());
            return Err(BtError::NotFound);
        };
        dev.shred_zero();
        if self.selected_device_id == Some(id) {
            self.selected_device_id = None;
        }
        self.last_error = None;
        self.last_notice = Some("Unpaired & wiped device record");
        Ok(())
    }

    pub fn request_toggle(&mut self, hw_driver_ready: bool, now_ms: u64) -> BtRadioPhase {
        self.desired_enabled = !self.desired_enabled;
        self.phase_since_ms = now_ms;
        if !self.desired_enabled {
            self.phase = BtRadioPhase::Disabled;
            self.last_scan_count = 0;
            self.discoverable = false;
            self.last_error = None;
            self.last_notice = Some("Bluetooth preference off");
            return self.phase;
        }
        if !hw_driver_ready {
            self.phase = BtRadioPhase::HardwareUnavailable;
            self.last_scan_count = 0;
            self.last_error = Some(BtError::HardwareDriverPending.label());
            self.last_notice = Some("Bluetooth saved; waiting for radio");
        } else {
            self.phase = BtRadioPhase::HciResetting;
            self.last_error = None;
            self.last_notice = Some("Starting Bluetooth");
        }
        self.phase
    }

    pub fn trigger_scan(&mut self, hw_driver_ready: bool, now_ms: u64) -> Result<(), BtError> {
        self.scan_attempts = self.scan_attempts.saturating_add(1);
        self.phase_since_ms = now_ms;
        self.clear_scan_results();
        if !hw_driver_ready {
            self.phase = BtRadioPhase::HardwareUnavailable;
            self.last_error = Some("Unable to scan for Bluetooth devices");
            self.last_notice = None;
            return Err(BtError::HardwareDriverPending);
        }
        self.desired_enabled = true;
        self.phase = BtRadioPhase::Scanning;
        self.last_error = None;
        self.last_notice = Some("Scanning for nearby devices...");
        Ok(())
    }

    pub fn clear_scan_results(&mut self) {
        self.scan_results = [BtScanResultEntry::empty(); MAX_BT_SCAN_RESULTS];
        self.last_scan_count = 0;
    }

    pub fn set_real_scan_results(&mut self, entries: &[BtScanResultEntry]) {
        self.clear_scan_results();
        let mut count = 0usize;
        for &e in entries {
            if !e.active || count >= MAX_BT_SCAN_RESULTS {
                continue;
            }
            self.scan_results[count] = e;
            count += 1;
        }
        self.last_scan_count = count;
        self.phase = BtRadioPhase::Ready;
        self.last_error = None;
        self.last_notice = Some(if count > 0 {
            "Bluetooth scan complete"
        } else {
            "No Bluetooth devices found"
        });
    }

    pub fn fail_scan_with_hw_error(&mut self, reason: &'static str) {
        self.clear_scan_results();
        self.phase = BtRadioPhase::HardwareUnavailable;
        self.last_error = Some(reason);
        self.last_notice = None;
    }

    pub fn attempt_connect(&mut self, id: u32, hw_driver_ready: bool, now_ms: u64) -> Result<(), BtError> {
        if self.find_device(id).is_none() {
            self.last_error = Some(BtError::NotFound.label());
            return Err(BtError::NotFound);
        }
        self.selected_device_id = Some(id);
        self.desired_enabled = true;
        self.phase_since_ms = now_ms;
        if !hw_driver_ready {
            self.phase = BtRadioPhase::HardwareUnavailable;
            self.last_error = Some("Unable to connect right now");
            self.last_notice = None;
            return Err(BtError::HardwareDriverPending);
        }
        self.phase = BtRadioPhase::Pairing;
        self.last_error = None;
        self.last_notice = Some("Connecting to device...");
        Ok(())
    }

    pub fn run_hci_codec_self_test(&mut self) -> bool {
        let mut rst = [0u8; 4];
        let r_len = encode_hci_reset(&mut rst);
        let mut scan = [0u8; 6];
        let s_len = encode_hci_le_set_scan_enable(true, true, &mut scan);
        let ok_evt = decode_h4_event(&[0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]);
        let passed = r_len == 4
            && rst == [0x01, 0x03, 0x0C, 0x00]
            && s_len == 6
            && scan == [0x01, 0x0C, 0x20, 0x02, 0x01, 0x01]
            && ok_evt
                == Ok(HciEvent::CommandComplete {
                    num_pkts: 1,
                    opcode: HCI_OPCODE_RESET,
                    status: 0,
                });
        self.hci_codec_verified = passed;
        self.last_error = None;
        self.last_notice = Some(if passed {
            "H4/HCI codec OK (0x0C03 / 0x200C verified)"
        } else {
            "H4/HCI codec check failed"
        });
        passed
    }

    pub fn tick(&mut self, hw_driver_ready: bool, now_ms: u64) {
        let transient = matches!(
            self.phase,
            BtRadioPhase::HciResetting | BtRadioPhase::Scanning | BtRadioPhase::Pairing
        );
        if !transient {
            return;
        }
        if !hw_driver_ready {
            self.phase = BtRadioPhase::HardwareUnavailable;
            self.last_error = Some(BtError::HardwareDriverPending.label());
            return;
        }
        if now_ms.saturating_sub(self.phase_since_ms) >= BT_HCI_TIMEOUT_MS {
            self.phase = BtRadioPhase::ErrorTimeout;
            self.last_error = Some(BtError::HciTimeout.label());
        }
    }

    fn write_to_payload(&self, payload: &mut [u8]) {
        payload[1] = u8::from(self.desired_enabled);
        payload[6..10].copy_from_slice(&self.next_id.to_le_bytes());
        payload[10] = u8::from(self.discoverable);
        let mut i = 0usize;
        while i < MAX_BT_PAIRED {
            let d = &self.devices[i];
            let base = NETCFG_WIFI_LEN + i * BT_SLOT_BYTES;
            payload[base..base + 4].copy_from_slice(&d.id.to_le_bytes());
            payload[base + 4] = u8::from(d.active)
                | (u8::from(d.auto_connect) << 1)
                | (u8::from(!d.is_ble) << 2);
            payload[base + 5] = d.class as u8;
            payload[base + 6] = d.name_len;
            payload[base + 7] = u8::from(d.link_key_present);
            payload[base + 8..base + 14].copy_from_slice(&d.addr);
            payload[base + 14..base + 38].copy_from_slice(&d.name);
            i += 1;
        }
    }

    fn read_from_payload(&mut self, payload: &[u8]) -> usize {
        if payload.len() < NETCFG_FULL_LEN {
            return 0;
        }
        self.desired_enabled = payload[1] != 0;
        self.next_id = u32::from_le_bytes([payload[6], payload[7], payload[8], payload[9]]).max(1);
        self.discoverable = payload[10] != 0;
        let mut loaded = 0usize;
        let mut i = 0usize;
        while i < MAX_BT_PAIRED {
            let base = NETCFG_WIFI_LEN + i * BT_SLOT_BYTES;
            let flags = payload[base + 4];
            let mut d = BtPairedDevice::empty();
            if (flags & 1) != 0 {
                d.id = u32::from_le_bytes([
                    payload[base],
                    payload[base + 1],
                    payload[base + 2],
                    payload[base + 3],
                ]);
                d.active = true;
                d.auto_connect = (flags & 2) != 0;
                d.is_ble = (flags & 4) == 0;
                d.class = BtDeviceClass::from_code(payload[base + 5]);
                d.name_len = payload[base + 6].min(BT_NAME_CAP as u8);
                d.link_key_present = payload[base + 7] != 0;
                d.addr.copy_from_slice(&payload[base + 8..base + 14]);
                d.name.copy_from_slice(&payload[base + 14..base + 38]);
                loaded += 1;
            }
            self.devices[i] = d;
            i += 1;
        }
        self.phase = if self.desired_enabled {
            BtRadioPhase::HardwareUnavailable
        } else {
            BtRadioPhase::Disabled
        };
        loaded
    }
}

/// Atomically seals both Wi-Fi (`SP-86`) and Bluetooth (`SP-87`) configuration into `"netcfg.db"`.
pub fn serialize_netcfg_block(
    wifi: &mut WifiConfigState,
    bt: &mut BtConfigState,
    out: &mut [u8; NETCFG_BLOCK_BYTES],
) -> usize {
    out.fill(0);
    let p = UI_BLOCK_HDR_LEN;
    wifi.write_to_payload(&mut out[p..p + NETCFG_FULL_LEN]);
    bt.write_to_payload(&mut out[p..p + NETCFG_FULL_LEN]);
    let total = seal_ui_block(NETCFG_MAGIC, NETCFG_VERSION, NETCFG_FULL_LEN, out);
    let crc = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
    wifi.saved_crc32c = crc;
    bt.saved_crc32c = crc;
    total
}

/// Verifies `CRC32C` and restores both Wi-Fi and Bluetooth state from `"netcfg.db"`.
pub fn deserialize_netcfg_block(
    wifi: &mut WifiConfigState,
    bt: &mut BtConfigState,
    blk: &[u8; NETCFG_BLOCK_BYTES],
) -> Result<(usize, usize), WifiError> {
    let Some(payload) = verify_ui_block(NETCFG_MAGIC, NETCFG_VERSION, blk) else {
        return Err(WifiError::CorruptData);
    };
    if payload.len() < NETCFG_WIFI_LEN {
        return Err(WifiError::CorruptData);
    }
    let wifi_cnt = wifi.read_from_payload(payload);
    let bt_cnt = bt.read_from_payload(payload);
    let crc = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
    wifi.saved_crc32c = crc;
    bt.saved_crc32c = crc;
    Ok((wifi_cnt, bt_cnt))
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

    #[test]
    fn sp87_bt_hci_codec_honesty_timeout_shred_and_combined_netcfg() {
        let mut bt = BtConfigState::new();
        assert!(bt.run_hci_codec_self_test());
        assert!(bt.hci_codec_verified);

        assert_eq!(
            decode_h4_event(&[0x04, 0x0F, 0x04, 0x00, 0x01, 0x0C, 0x20]),
            Ok(HciEvent::CommandStatus {
                status: 0,
                num_pkts: 1,
                opcode: HCI_OPCODE_LE_SET_SCAN_ENABLE,
            })
        );
        assert_eq!(decode_h4_event(&[0x04, 0x0E, 0x02]), Err(BtError::InvalidHciFrame));

        assert_eq!(bt.request_toggle(false, 100), BtRadioPhase::HardwareUnavailable);
        assert_eq!(bt.trigger_scan(false, 200), Err(BtError::HardwareDriverPending));
        assert_eq!(bt.last_scan_count, 0);

        let did = bt
            .add_paired_record("IndOS Buds", [0xAA, 0xBB, 0xCC, 0x11, 0x22, 0x33], BtDeviceClass::Audio, true)
            .unwrap();
        assert_eq!(bt.attempt_connect(did, false, 300), Err(BtError::HardwareDriverPending));

        assert_eq!(bt.trigger_scan(true, 1000), Ok(()));
        bt.tick(true, 1000 + BT_HCI_TIMEOUT_MS);
        assert_eq!(bt.phase, BtRadioPhase::ErrorTimeout);

        let mut wifi = WifiConfigState::new();
        wifi.save_profile("IndOS-Lab", "quantum-732g", WifiSecurityKind::Wpa2Psk, true).unwrap();
        let mut blk = [0u8; NETCFG_BLOCK_BYTES];
        serialize_netcfg_block(&mut wifi, &mut bt, &mut blk);

        let mut w2 = WifiConfigState::new();
        let mut b2 = BtConfigState::new();
        assert_eq!(deserialize_netcfg_block(&mut w2, &mut b2, &blk).unwrap(), (1, 1));
        assert!(b2.desired_enabled);
        assert_eq!(b2.find_device(did).unwrap().name_str(), "IndOS Buds");

        bt.unpair_device(did).unwrap();
        assert!(bt.devices[0].addr.iter().all(|&b| b == 0));
    }

    #[test]
    fn wifi_bt_real_scan_results_and_honest_failure_clearing() {
        let mut wifi = WifiConfigState::new();
        assert_eq!(wifi.last_scan_ap_count, 0);
        assert!(wifi.scan_results.iter().all(|e| !e.active));

        let mut ap = WifiScanResultEntry::empty();
        ap.active = true;
        ap.ssid[..8].copy_from_slice(b"RealLab5");
        ap.ssid_len = 8;
        ap.channel = 36;
        ap.rssi_dbm = -52;
        ap.security = WifiSecurityKind::Wpa3Sae;
        wifi.set_real_scan_results(&[ap]);
        assert_eq!(wifi.last_scan_ap_count, 1);
        assert_eq!(wifi.scan_results[0].ssid_str(), "RealLab5");

        wifi.fail_scan_with_hw_error("EAGAIN: Awaiting Modem MSA PD / icnss_qmi server");
        assert_eq!(wifi.last_scan_ap_count, 0);
        assert!(!wifi.scan_results[0].active);
        assert_eq!(wifi.phase, WifiRadioPhase::HardwareUnavailable);

        let mut bt = BtConfigState::new();
        let mut dev = BtScanResultEntry::empty();
        dev.active = true;
        dev.addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        dev.name[..7].copy_from_slice(b"RealKbd");
        dev.name_len = 7;
        dev.rssi_dbm = -60;
        bt.set_real_scan_results(&[dev]);
        assert_eq!(bt.last_scan_count, 1);
        assert_eq!(bt.scan_results[0].name_str(), "RealKbd");

        bt.fail_scan_with_hw_error("ETIMEDOUT: WCN3990 silent on SE3 HSUART (VREG/EN off)");
        assert_eq!(bt.last_scan_count, 0);
        assert!(!bt.scan_results[0].active);
        assert_eq!(bt.phase, BtRadioPhase::HardwareUnavailable);
    }
}

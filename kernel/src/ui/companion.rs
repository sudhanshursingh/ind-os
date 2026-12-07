#![forbid(unsafe_code)]

//! On-device Privacy-First Behavior Learner & Ind OS Living Companion core.
//!
//! Design & Privacy Contracts:
//! - Learning is strictly opt-in (`enabled = false` at clean boot until explicitly granted).
//! - Zero cloud uploads, zero passwords, zero message contents, zero advertising signals.
//! - Every learned preference is locally inspectable, pausable, and wipeable (`clear_all`).
//! - Companion exposes real Ind OS capabilities & AIS posture honestly, with a clean extension
//!   point for the on-device neural runtime when local model weights are mounted.

use super::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};

pub const LEARN_TRACKED_APPS: usize = 12;
pub const LEARN_BLOCK_MAGIC: [u8; 4] = *b"INLR";
pub const LEARN_BLOCK_BYTES: usize = 4096;

/// Tracked consumer app slots mapped cleanly without storing sensitive payload text.
pub const LEARN_APP_LABELS: [&str; LEARN_TRACKED_APPS] = [
    "Phone",
    "Messages",
    "Camera",
    "Music",
    "Ind Store",
    "Calculator",
    "Clock",
    "Calendar",
    "Contacts",
    "Notes",
    "Settings",
    "Activity",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TimeOfDaySlot {
    Dawn = 0,
    Day = 1,
    Evening = 2,
    Night = 3,
}

impl TimeOfDaySlot {
    pub const fn from_hour(hour: u8) -> Self {
        match hour % 24 {
            5..=10 => Self::Dawn,
            11..=16 => Self::Day,
            17..=21 => Self::Evening,
            _ => Self::Night,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dawn => "Morning",
            Self::Day => "Afternoon",
            Self::Evening => "Evening",
            Self::Night => "Night",
        }
    }
}

/// Local opt-in preference & activity histogram (`learning_enabled` defaults `false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BehaviorLearnerState {
    pub enabled: bool,
    pub paused: bool,
    pub total_events: u32,
    pub app_opens: [u16; LEARN_TRACKED_APPS],
    pub time_buckets: [u16; 4],
    pub media_plays: u16,
    pub theme_changes: u16,
    pub shortcut_taps: u16,
    pub last_event_summary: &'static str,
}

impl BehaviorLearnerState {
    pub const fn new() -> Self {
        Self {
            enabled: false,
            paused: false,
            total_events: 0,
            app_opens: [0; LEARN_TRACKED_APPS],
            time_buckets: [0; 4],
            media_plays: 0,
            theme_changes: 0,
            shortcut_taps: 0,
            last_event_summary: "Learning is off until you opt in",
        }
    }

    pub const fn is_collecting(&self) -> bool {
        self.enabled && !self.paused
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if on {
            self.paused = false;
            self.last_event_summary = "On-device learning enabled (local only)";
        } else {
            self.last_event_summary = "On-device learning disabled";
        }
    }

    pub fn toggle_paused(&mut self) {
        if !self.enabled {
            self.set_enabled(true);
            return;
        }
        self.paused = !self.paused;
        self.last_event_summary = if self.paused {
            "Learning paused by user"
        } else {
            "Learning resumed locally"
        };
    }

    /// Completely resets all collected counts while leaving opt-in disabled safely.
    pub fn clear_all(&mut self) {
        self.total_events = 0;
        self.app_opens = [0; LEARN_TRACKED_APPS];
        self.time_buckets = [0; 4];
        self.media_plays = 0;
        self.theme_changes = 0;
        self.shortcut_taps = 0;
        self.last_event_summary = "All learned preferences cleared";
    }

    fn bump_time_bucket(&mut self, hour: u8) {
        let idx = TimeOfDaySlot::from_hour(hour) as usize;
        self.time_buckets[idx] = self.time_buckets[idx].saturating_add(1);
        self.total_events = self.total_events.saturating_add(1);
    }

    pub fn record_app_open(&mut self, app_idx: usize, hour: u8) {
        if !self.is_collecting() || app_idx >= LEARN_TRACKED_APPS {
            return;
        }
        self.app_opens[app_idx] = self.app_opens[app_idx].saturating_add(1);
        self.bump_time_bucket(hour);
        self.last_event_summary = LEARN_APP_LABELS[app_idx];
    }

    pub fn record_media_play(&mut self, hour: u8) {
        if !self.is_collecting() {
            return;
        }
        self.media_plays = self.media_plays.saturating_add(1);
        self.bump_time_bucket(hour);
        self.last_event_summary = "Music playback interaction";
    }

    pub fn record_theme_change(&mut self, hour: u8) {
        if !self.is_collecting() {
            return;
        }
        self.theme_changes = self.theme_changes.saturating_add(1);
        self.bump_time_bucket(hour);
        self.last_event_summary = "Appearance theme preference";
    }

    pub fn record_shortcut_tap(&mut self, hour: u8) {
        if !self.is_collecting() {
            return;
        }
        self.shortcut_taps = self.shortcut_taps.saturating_add(1);
        self.bump_time_bucket(hour);
        self.last_event_summary = "Quick control shortcut";
    }

    /// Returns indices into `LEARN_APP_LABELS` ordered by descending open frequency.
    /// Falls back cleanly to sensible daily defaults (`[0, 1, 2, 3]`) if no events recorded yet.
    pub fn top_app_indices(&self) -> [usize; 4] {
        if !self.enabled || self.total_events == 0 {
            return [0, 1, 2, 3]; // Phone, Messages, Camera, Music
        }
        let mut order: [usize; LEARN_TRACKED_APPS] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        let mut i = 0usize;
        while i < LEARN_TRACKED_APPS {
            let mut best = i;
            let mut j = i + 1;
            while j < LEARN_TRACKED_APPS {
                if self.app_opens[order[j]] > self.app_opens[order[best]] {
                    best = j;
                }
                j += 1;
            }
            if best != i {
                order.swap(i, best);
            }
            i += 1;
        }
        [order[0], order[1], order[2], order[3]]
    }

    pub fn dominant_period(&self) -> TimeOfDaySlot {
        let mut best_i = 0usize;
        let mut i = 1usize;
        while i < 4 {
            if self.time_buckets[i] > self.time_buckets[best_i] {
                best_i = i;
            }
            i += 1;
        }
        match best_i {
            0 => TimeOfDaySlot::Dawn,
            1 => TimeOfDaySlot::Day,
            2 => TimeOfDaySlot::Evening,
            _ => TimeOfDaySlot::Night,
        }
    }

    /// Serializes learned local state into a 4 KiB CRC32C-verified storage block (`learn.db`).
    pub fn serialize_block(&self, out: &mut [u8; LEARN_BLOCK_BYTES]) {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        out[p] = if self.enabled { 1 } else { 0 };
        out[p + 1] = if self.paused { 1 } else { 0 };
        out[p + 4..p + 8].copy_from_slice(&self.total_events.to_le_bytes());
        out[p + 8..p + 10].copy_from_slice(&self.media_plays.to_le_bytes());
        out[p + 10..p + 12].copy_from_slice(&self.theme_changes.to_le_bytes());
        out[p + 12..p + 14].copy_from_slice(&self.shortcut_taps.to_le_bytes());
        for (i, &c) in self.app_opens.iter().enumerate() {
            let off = p + 16 + i * 2;
            out[off..off + 2].copy_from_slice(&c.to_le_bytes());
        }
        for (i, &b) in self.time_buckets.iter().enumerate() {
            let off = p + 40 + i * 2;
            out[off..off + 2].copy_from_slice(&b.to_le_bytes());
        }
        let _ = seal_ui_block(LEARN_BLOCK_MAGIC, 1, 48, out);
    }

    pub fn deserialize_block(&mut self, buf: &[u8; LEARN_BLOCK_BYTES]) -> bool {
        let Some(p) = verify_ui_block(LEARN_BLOCK_MAGIC, 1, buf) else {
            return false;
        };
        if p.len() < 48 {
            return false;
        }
        self.enabled = p[0] != 0;
        self.paused = p[1] != 0;
        self.total_events = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
        self.media_plays = u16::from_le_bytes([p[8], p[9]]);
        self.theme_changes = u16::from_le_bytes([p[10], p[11]]);
        self.shortcut_taps = u16::from_le_bytes([p[12], p[13]]);
        for i in 0..LEARN_TRACKED_APPS {
            let off = 16 + i * 2;
            self.app_opens[i] = u16::from_le_bytes([p[off], p[off + 1]]);
        }
        for i in 0..4 {
            let off = 40 + i * 2;
            self.time_buckets[i] = u16::from_le_bytes([p[off], p[off + 1]]);
        }
        self.last_event_summary = if !self.enabled {
            "Learning is off until you opt in"
        } else if self.paused {
            "Learning paused by user"
        } else {
            "Loaded local preferences"
        };
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionIntent {
    None,
    BatteryStatus,
    ConnectivityStatus,
    OpenCamera,
    OpenMusic,
    OpenStore,
    OpenPhone,
    OpenCalculator,
    OpenAlarms,
    OpenMessages,
    OpenSettings,
    OpenActivityLog,
    ToggleWifi,
    ToggleBluetooth,
    BrightnessUp,
    BrightnessDown,
    ToggleSilent,
    StartTimer5m,
    PrivacyReport,
    HelpCapabilities,
}

pub const COMPANION_QUERY_CAP: usize = 64;
pub const COMPANION_RESP_CAP: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompanionState {
    pub query: [u8; COMPANION_QUERY_CAP],
    pub query_len: usize,
    pub keyboard_open: bool,
    pub last_intent: CompanionIntent,
    pub response_title: &'static str,
    pub response_detail: [u8; COMPANION_RESP_CAP],
    pub response_len: usize,
    pub follow_up_app_idx: Option<usize>,
    /// Honest extension-point flag: true only when local NPU/LLM model runtime is mounted.
    pub local_model_loaded: bool,
}

impl CompanionState {
    pub const fn new() -> Self {
        let mut detail = [0u8; COMPANION_RESP_CAP];
        let init = b"Ask for settings, battery, alarms, apps, or local privacy controls.";
        let mut i = 0usize;
        while i < init.len() {
            detail[i] = init[i];
            i += 1;
        }
        Self {
            query: [0u8; COMPANION_QUERY_CAP],
            query_len: 0,
            keyboard_open: false,
            last_intent: CompanionIntent::None,
            response_title: "Ready on this device",
            response_detail: detail,
            response_len: init.len(),
            follow_up_app_idx: None,
            local_model_loaded: false,
        }
    }

    pub fn set_response_text(
        &mut self,
        title: &'static str,
        detail: &str,
        follow_up_app_idx: Option<usize>,
    ) {
        self.response_title = title;
        let bytes = detail.as_bytes();
        let cap = if bytes.len() < COMPANION_RESP_CAP {
            bytes.len()
        } else {
            COMPANION_RESP_CAP
        };
        let mut i = 0usize;
        while i < cap {
            self.response_detail[i] = bytes[i];
            i += 1;
        }
        while i < COMPANION_RESP_CAP {
            self.response_detail[i] = 0;
            i += 1;
        }
        self.response_len = cap;
        self.follow_up_app_idx = follow_up_app_idx;
    }

    pub fn query_str(&self) -> &str {
        core::str::from_utf8(&self.query[..self.query_len]).unwrap_or("")
    }

    pub fn response_detail_str(&self) -> &str {
        core::str::from_utf8(&self.response_detail[..self.response_len]).unwrap_or("")
    }

    pub fn push_char(&mut self, ch: u8) {
        if self.query_len < COMPANION_QUERY_CAP && (0x20..=0x7E).contains(&ch) {
            self.query[self.query_len] = ch;
            self.query_len += 1;
        }
    }

    pub fn pop_char(&mut self) {
        if self.query_len > 0 {
            self.query_len -= 1;
            self.query[self.query_len] = 0;
        }
    }

    pub fn clear_query(&mut self) {
        self.query = [0u8; COMPANION_QUERY_CAP];
        self.query_len = 0;
    }

    pub fn set_query_preset(&mut self, text: &str) {
        self.clear_query();
        for &b in text.as_bytes() {
            self.push_char(b);
        }
    }

    /// Deterministic local intent resolver (case-insensitive substring match, zero heap).
    pub fn classify_query(raw: &str) -> CompanionIntent {
        let mut low = [0u8; COMPANION_QUERY_CAP];
        let mut n = 0usize;
        for &b in raw.as_bytes() {
            if n < low.len() {
                low[n] = b.to_ascii_lowercase();
                n += 1;
            }
        }
        let s = core::str::from_utf8(&low[..n]).unwrap_or("");
        if s.trim().is_empty() {
            return CompanionIntent::HelpCapabilities;
        }
        if s.contains("battery") || s.contains("power") || s.contains("charge") {
            return CompanionIntent::BatteryStatus;
        }
        if s.contains("toggle wi") || (s.contains("wifi") && (s.contains("turn") || s.contains("toggle"))) {
            return CompanionIntent::ToggleWifi;
        }
        if s.contains("toggle blue") || (s.contains("bluetooth") && (s.contains("turn") || s.contains("toggle"))) {
            return CompanionIntent::ToggleBluetooth;
        }
        if s.contains("wifi") || s.contains("wi-fi") || s.contains("bluetooth") || s.contains("network") {
            return CompanionIntent::ConnectivityStatus;
        }
        if s.contains("brighter") || s.contains("brightness up") || s.contains("increase brightness") {
            return CompanionIntent::BrightnessUp;
        }
        if s.contains("dim") || s.contains("brightness down") || s.contains("darker") {
            return CompanionIntent::BrightnessDown;
        }
        if s.contains("silent") || s.contains("mute") || s.contains("quiet") {
            return CompanionIntent::ToggleSilent;
        }
        if s.contains("timer") {
            return CompanionIntent::StartTimer5m;
        }
        if s.contains("alarm") || s.contains("clock") || s.contains("wake") {
            return CompanionIntent::OpenAlarms;
        }
        if s.contains("camera") || s.contains("photo") {
            return CompanionIntent::OpenCamera;
        }
        if s.contains("music") || s.contains("song") || s.contains("play") || s.contains("audio") {
            return CompanionIntent::OpenMusic;
        }
        if s.contains("store") || s.contains("app") || s.contains("install") {
            return CompanionIntent::OpenStore;
        }
        if s.contains("phone") || s.contains("call") || s.contains("dial") {
            return CompanionIntent::OpenPhone;
        }
        if s.contains("calc") || s.contains("math") || s.contains("convert") {
            return CompanionIntent::OpenCalculator;
        }
        if s.contains("message") || s.contains("sms") || s.contains("text") {
            return CompanionIntent::OpenMessages;
        }
        if s.contains("privacy") || s.contains("learn") || s.contains("data") || s.contains("ais") {
            return CompanionIntent::PrivacyReport;
        }
        if s.contains("why") || s.contains("audit") || s.contains("activity") {
            return CompanionIntent::OpenActivityLog;
        }
        if s.contains("setting") || s.contains("theme") || s.contains("display") {
            return CompanionIntent::OpenSettings;
        }
        CompanionIntent::HelpCapabilities
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learner_opt_in_is_off_by_default_and_clears_cleanly() {
        let mut l = BehaviorLearnerState::new();
        assert!(!l.enabled);
        // Should not collect while disabled
        l.record_app_open(3, 18);
        l.record_media_play(18);
        assert_eq!(l.total_events, 0);

        // Opt in -> collects & ranks accurately
        l.set_enabled(true);
        l.record_app_open(3, 19); // Music
        l.record_app_open(3, 20);
        l.record_app_open(5, 19); // Calculator
        assert_eq!(l.total_events, 3);
        let top = l.top_app_indices();
        assert_eq!(top[0], 3); // Music first
        assert_eq!(top[1], 5); // Calculator second
        assert_eq!(l.dominant_period(), TimeOfDaySlot::Evening);

        // Clear wipes counts completely
        l.clear_all();
        assert_eq!(l.total_events, 0);
        assert_eq!(l.app_opens, [0; LEARN_TRACKED_APPS]);
    }

    #[test]
    fn learner_block_roundtrip_crc32c() {
        let mut l = BehaviorLearnerState::new();
        l.set_enabled(true);
        l.record_app_open(2, 9);
        l.record_theme_change(9);
        let mut block = [0u8; LEARN_BLOCK_BYTES];
        l.serialize_block(&mut block);

        let mut restored = BehaviorLearnerState::new();
        assert!(restored.deserialize_block(&block));
        assert!(restored.enabled);
        assert_eq!(restored.app_opens[2], 1);
        assert_eq!(restored.theme_changes, 1);

        // Tamper bit flips CRC fail
        block[32] ^= 0x55;
        assert!(!restored.deserialize_block(&block));
    }

    #[test]
    fn companion_classifies_real_system_intents() {
        assert_eq!(CompanionState::classify_query("Check battery health"), CompanionIntent::BatteryStatus);
        assert_eq!(CompanionState::classify_query("Open Camera"), CompanionIntent::OpenCamera);
        assert_eq!(CompanionState::classify_query("Make screen brighter"), CompanionIntent::BrightnessUp);
        assert_eq!(CompanionState::classify_query("Set 5 min timer"), CompanionIntent::StartTimer5m);
        assert_eq!(CompanionState::classify_query("Privacy and AIS status"), CompanionIntent::PrivacyReport);
    }
}

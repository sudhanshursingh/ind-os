//! Authoritative Integrity-Checked Settings & Consent Store (`UX-03`)
//!
//! Bible Alignment (`Version 1.1.0.0`):
//! - `REQ-USE-206` / `INV-STR-001..002`: Single authoritative settings store with FNV-1a
//!   checksums, explicit capability gating (`CAP_STORE_READ`, `CAP_STORE_WRITE`,
//!   `CAP_STORE_ADMIN`, `CAP_CONSENT_ADMIN`), and honest RAM-only persistence posture
//!   (`INV-UFS-JRN-003` blocks UFS writes during RAM boot).
//! - `REQ-UX-302`: Consent grants and instant revocation in <= 2 taps inside Settings.

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block};
use crate::ui::clock::TimezoneId;
use crate::ui::tokens::{LocaleId, TextScale, ThemeId, ThemePalette};

pub const SETTINGS_BLOCK_BYTES: usize = 4096;
const SETTINGS_MAGIC: [u8; 4] = *b"ISET";
const SETTINGS_FORMAT_VERSION: u32 = 1;

pub const CAP_STORE_READ: u64 = 1 << 0;
pub const CAP_STORE_WRITE: u64 = 1 << 1;
pub const CAP_STORE_ADMIN: u64 = 1 << 2;
pub const CAP_CONSENT_ADMIN: u64 = 1 << 3;
pub const STORE_ALL_CAPS: u64 =
    CAP_STORE_READ | CAP_STORE_WRITE | CAP_STORE_ADMIN | CAP_CONSENT_ADMIN;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellReticleMode {
    Always,
    PressOrKey,
}

impl ShellReticleMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Always => Self::PressOrKey,
            Self::PressOrKey => Self::Always,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "Always On",
            Self::PressOrKey => "Active Touch",
        }
    }
}

/// Target display & compositor refresh rate profile (`60 / 90 / 120 Hz` on Moto G60 ILI7807S).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRefreshRate {
    Auto,
    Hz120,
    Hz90,
    Hz60,
}

impl DisplayRefreshRate {
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Hz120,
            Self::Hz120 => Self::Hz90,
            Self::Hz90 => Self::Hz60,
            Self::Hz60 => Self::Auto,
        }
    }

    pub const fn to_code(self) -> u8 {
        match self {
            Self::Auto => 0,
            Self::Hz120 => 1,
            Self::Hz90 => 2,
            Self::Hz60 => 3,
        }
    }

    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Auto,
            1 => Self::Hz120,
            2 => Self::Hz90,
            3 => Self::Hz60,
            _ => Self::Hz120,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Up to 120 Hz)",
            Self::Hz120 => "120 Hz Smooth",
            Self::Hz90 => "90 Hz Balanced",
            Self::Hz60 => "60 Hz Standard",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto 120Hz",
            Self::Hz120 => "120 Hz",
            Self::Hz90 => "90 Hz",
            Self::Hz60 => "60 Hz",
        }
    }

    pub const fn banner(self) -> &'static str {
        match self {
            Self::Auto => "Refresh rate: Auto (up to 120 Hz)",
            Self::Hz120 => "Refresh rate: 120 Hz Smooth",
            Self::Hz90 => "Refresh rate: 90 Hz Balanced",
            Self::Hz60 => "Refresh rate: 60 Hz Standard",
        }
    }

    /// Resolves effective compositor target Hz given probed hardware panel Hz (`0` if unknown).
    pub const fn effective_hz(self, detected_hw_hz: u16) -> u16 {
        match self {
            Self::Auto => {
                if detected_hw_hz == 60 || detected_hw_hz == 90 || detected_hw_hz == 120 {
                    detected_hw_hz
                } else {
                    120
                }
            }
            Self::Hz120 => 120,
            Self::Hz90 => 90,
            Self::Hz60 => 60,
        }
    }

    pub const fn frame_interval_ms(self, detected_hw_hz: u16) -> u64 {
        crate::ui::motion::interval_ms_for_hz(self.effective_hz(detected_hw_hz))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Root,
    Network,
    Bluetooth,
    Audio,
    Battery,
    Screenshots,
    Location,
    Appearance,
    Navigation,
    Privacy,
    Accessibility,
    System,
}

impl SettingsCategory {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Root => "Settings",
            Self::Network => "Wi-Fi & Network",
            Self::Bluetooth => "Bluetooth",
            Self::Audio => "Sound & Audio",
            Self::Battery => "Battery & Power",
            Self::Screenshots => "Screenshots & Capture",
            Self::Location => "Location",
            Self::Appearance => "Appearance & Display",
            Self::Navigation => "Navigation & Touch",
            Self::Privacy => "Privacy & Consents",
            Self::Accessibility => "Accessibility",
            Self::System => "System & Storage",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Root => "Preferences, connectivity, audio & device",
            Self::Network => "Manage Wi-Fi networks & preferences",
            Self::Bluetooth => "Manage paired Bluetooth devices",
            Self::Audio => "Volume, sound mode & audio output",
            Self::Battery => "Battery level, charging & power status",
            Self::Screenshots => "Format, save path & screenshot gallery",
            Self::Location => "Location services & app access",
            Self::Appearance => "Theme, refresh rate, typography & contrast",
            Self::Navigation => "Motion timing, touch ring & studio canvas",
            Self::Privacy => "Instant capability consent control (RAM session)",
            Self::Accessibility => "Legibility, contrast, motion & pointer aids",
            Self::System => "Language, checksum verification & persistence posture",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStreamKind {
    Media,
    Ring,
    Alarm,
}

impl AudioStreamKind {
    pub const ALL: [Self; 3] = [Self::Media, Self::Ring, Self::Alarm];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Media => "Media",
            Self::Ring => "Ring",
            Self::Alarm => "Alarm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundMode {
    Sound = 0,
    Silent = 1,
    VibrateOnly = 2,
}

impl SoundMode {
    pub const ALL: [Self; 3] = [Self::Sound, Self::Silent, Self::VibrateOnly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sound => "Sound",
            Self::Silent => "Silent",
            Self::VibrateOnly => "Vibrate",
        }
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::Silent,
            2 => Self::VibrateOnly,
            _ => Self::Sound,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioOutputRoute {
    Speaker = 0,
    Earpiece = 1,
    WiredHeadset = 2,
    BluetoothA2dp = 3,
}

impl AudioOutputRoute {
    pub const ALL: [Self; 4] = [
        Self::Speaker,
        Self::Earpiece,
        Self::WiredHeadset,
        Self::BluetoothA2dp,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Speaker => "Speaker",
            Self::Earpiece => "Earpiece",
            Self::WiredHeadset => "Headset",
            Self::BluetoothA2dp => "BT Audio",
        }
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::Earpiece,
            2 => Self::WiredHeadset,
            3 => Self::BluetoothA2dp,
            _ => Self::Speaker,
        }
    }
}

/// Canonical LPASS / SoundWire PCM ring configuration (`SP-91..94` / `INV-PCM-001..003`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPcmRingSpec {
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub period_frames: u16,
    pub period_count: u8,
}

impl AudioPcmRingSpec {
    pub const CANONICAL_48K: Self = Self {
        sample_rate_hz: 48_000,
        channels: 2,
        bits_per_sample: 16,
        period_frames: 960,
        period_count: 4,
    };

    pub const fn frame_bytes(self) -> usize {
        (self.channels as usize) * ((self.bits_per_sample as usize) / 8)
    }

    pub const fn ring_bytes(self) -> usize {
        self.frame_bytes() * (self.period_frames as usize) * (self.period_count as usize)
    }

    pub const fn is_valid(self) -> bool {
        self.sample_rate_hz >= 8_000
            && (self.channels == 1 || self.channels == 2)
            && (self.bits_per_sample == 16 || self.bits_per_sample == 24)
            && self.period_frames >= 64
            && self.period_count >= 2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistencePosture {
    RamOnlyGuarded,
    IndFsPersistent,
}

impl PersistencePosture {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::RamOnlyGuarded => "RAM-Only",
            Self::IndFsPersistent => "Persistent",
        }
    }

    pub const fn detail_label(self) -> &'static str {
        match self {
            Self::RamOnlyGuarded => "Session Only (Read-Only Storage)",
            Self::IndFsPersistent => "Persistent IndFS Storage",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentScope {
    TouchInput = 0,
    DisplayOverlay = 1,
    AisAdvisory = 2,
    DevDiagnostics = 3,
}

impl ConsentScope {
    pub const ALL: [ConsentScope; 4] = [
        ConsentScope::TouchInput,
        ConsentScope::DisplayOverlay,
        ConsentScope::AisAdvisory,
        ConsentScope::DevDiagnostics,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TouchInput => "Capacitive Touch Input",
            Self::DisplayOverlay => "System Overlay & Reticle",
            Self::AisAdvisory => "AIS Proactive Advisory",
            Self::DevDiagnostics => "Developer Telemetry View",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsentRecord {
    pub scope: ConsentScope,
    pub granted: bool,
    pub last_changed_sec: u32,
    pub change_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    MissingReadCapability,
    MissingWriteCapability,
    MissingAdminCapability,
    MissingConsentCapability,
    IntegrityCorrupted,
    HardwareDriverPending,
}

const fn fnv_mix_u64(mut hash: u64, val: u64) -> u64 {
    let mut i = 0;
    while i < 8 {
        let b = ((val >> (i * 8)) & 0xFF) as u64;
        hash ^= b;
        hash = hash.wrapping_mul(FNV_PRIME);
        i += 1;
    }
    hash
}

const fn theme_code(t: ThemeId) -> u64 {
    match t {
        ThemeId::DaylightCrisp => 1,
        ThemeId::MidnightZero => 2,
        ThemeId::OledObsidian => 3,
        ThemeId::AmberNight => 4,
    }
}

const fn scale_code(s: TextScale) -> u64 {
    match s {
        TextScale::Standard => 1,
        TextScale::Large => 2,
        TextScale::ExtraLarge => 3,
    }
}

const fn locale_code(l: LocaleId) -> u64 {
    match l {
        LocaleId::English => 1,
        LocaleId::Hindi => 2,
        LocaleId::Tamil => 3,
    }
}

const fn reticle_code(r: ShellReticleMode) -> u64 {
    match r {
        ShellReticleMode::Always => 1,
        ShellReticleMode::PressOrKey => 2,
    }
}

const fn theme_from_code(c: u8) -> Option<ThemeId> {
    match c {
        1 => Some(ThemeId::DaylightCrisp),
        2 => Some(ThemeId::MidnightZero),
        3 => Some(ThemeId::OledObsidian),
        4 => Some(ThemeId::AmberNight),
        _ => None,
    }
}

const fn scale_from_code(c: u8) -> Option<TextScale> {
    match c {
        1 => Some(TextScale::Standard),
        2 => Some(TextScale::Large),
        3 => Some(TextScale::ExtraLarge),
        _ => None,
    }
}

const fn locale_from_code(c: u8) -> Option<LocaleId> {
    match c {
        1 => Some(LocaleId::English),
        2 => Some(LocaleId::Hindi),
        3 => Some(LocaleId::Tamil),
        _ => None,
    }
}

const fn reticle_from_code(c: u8) -> Option<ShellReticleMode> {
    match c {
        1 => Some(ShellReticleMode::Always),
        2 => Some(ShellReticleMode::PressOrKey),
        _ => None,
    }
}

/// Authoritative OS-wide preference & consent store with FNV-1a tamper detection (`INV-STR-001/002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemSettingsStore {
    theme: ThemeId,
    text_scale: TextScale,
    locale: LocaleId,
    reticle_mode: ShellReticleMode,
    reduced_motion: bool,
    high_contrast: bool,
    magnifier_percent: u16,
    switch_scan_enabled: bool,
    timezone: TimezoneId,
    clock_24h: bool,
    silent_mode: bool,
    volume_percent: u8,
    ring_volume_percent: u8,
    alarm_volume_percent: u8,
    sound_mode: SoundMode,
    audio_route: AudioOutputRoute,
    brightness_percent: u8,
    refresh_rate: DisplayRefreshRate,
    consents: [ConsentRecord; 4],
    revision: u32,
    integrity_checksum: u64,
    persistence_posture: PersistencePosture,
}

impl SystemSettingsStore {
    const fn default_consents() -> [ConsentRecord; 4] {
        [
            ConsentRecord {
                scope: ConsentScope::TouchInput,
                granted: true,
                last_changed_sec: 0,
                change_count: 0,
            },
            ConsentRecord {
                scope: ConsentScope::DisplayOverlay,
                granted: true,
                last_changed_sec: 0,
                change_count: 0,
            },
            ConsentRecord {
                scope: ConsentScope::AisAdvisory,
                granted: true,
                last_changed_sec: 0,
                change_count: 0,
            },
            ConsentRecord {
                scope: ConsentScope::DevDiagnostics,
                granted: true,
                last_changed_sec: 0,
                change_count: 0,
            },
        ]
    }

    pub const fn new() -> Self {
        let mut s = Self {
            theme: ThemeId::MidnightZero,
            text_scale: TextScale::Standard,
            locale: LocaleId::English,
            reticle_mode: ShellReticleMode::PressOrKey,
            reduced_motion: false,
            high_contrast: false,
            magnifier_percent: 100,
            switch_scan_enabled: false,
            timezone: TimezoneId::Ist,
            clock_24h: true,
            silent_mode: false,
            volume_percent: 70,
            ring_volume_percent: 80,
            alarm_volume_percent: 85,
            sound_mode: SoundMode::Sound,
            audio_route: AudioOutputRoute::Speaker,
            brightness_percent: 80,
            refresh_rate: DisplayRefreshRate::Hz120,
            consents: Self::default_consents(),
            revision: 1,
            integrity_checksum: 0,
            persistence_posture: PersistencePosture::RamOnlyGuarded,
        };
        s.integrity_checksum = s.compute_checksum();
        s
    }

    pub const fn compute_checksum_with_tiers(
        &self,
        include_media: bool,
        include_audio_ext: bool,
        include_display_ext: bool,
    ) -> u64 {
        let mut h = FNV_OFFSET_BASIS;
        h = fnv_mix_u64(h, 0x494E_444F_535F_5354); // "INDOS_ST"
        h = fnv_mix_u64(h, theme_code(self.theme));
        h = fnv_mix_u64(h, scale_code(self.text_scale));
        h = fnv_mix_u64(h, locale_code(self.locale));
        h = fnv_mix_u64(h, reticle_code(self.reticle_mode));
        h = fnv_mix_u64(h, self.reduced_motion as u64);
        h = fnv_mix_u64(h, self.high_contrast as u64);
        h = fnv_mix_u64(h, self.magnifier_percent as u64);
        h = fnv_mix_u64(h, self.switch_scan_enabled as u64);
        h = fnv_mix_u64(h, self.timezone.id_num());
        h = fnv_mix_u64(h, self.clock_24h as u64);
        if include_media {
            h = fnv_mix_u64(h, self.silent_mode as u64);
            h = fnv_mix_u64(h, self.volume_percent as u64);
            h = fnv_mix_u64(h, self.brightness_percent as u64);
        }
        if include_audio_ext {
            h = fnv_mix_u64(h, self.ring_volume_percent as u64);
            h = fnv_mix_u64(h, self.alarm_volume_percent as u64);
            h = fnv_mix_u64(h, self.sound_mode as u64);
            h = fnv_mix_u64(h, self.audio_route as u64);
        }
        if include_display_ext {
            h = fnv_mix_u64(h, self.refresh_rate.to_code() as u64);
        }
        h = fnv_mix_u64(h, self.revision as u64);
        let mut i = 0;
        while i < 4 {
            let c = self.consents[i];
            h = fnv_mix_u64(h, c.scope as u64);
            h = fnv_mix_u64(h, c.granted as u64);
            h = fnv_mix_u64(h, c.last_changed_sec as u64);
            h = fnv_mix_u64(h, c.change_count as u64);
            i += 1;
        }
        h
    }

    pub const fn compute_checksum(&self) -> u64 {
        self.compute_checksum_with_tiers(true, true, true)
    }

    pub const fn verify_integrity(&self) -> bool {
        self.compute_checksum() == self.integrity_checksum
    }

    pub const fn silent_mode(&self) -> bool {
        self.silent_mode
    }

    pub const fn sound_mode(&self) -> SoundMode {
        self.sound_mode
    }

    pub const fn audio_route(&self) -> AudioOutputRoute {
        self.audio_route
    }

    pub const fn volume_percent(&self) -> u8 {
        self.volume_percent
    }

    pub const fn stream_volume(&self, kind: AudioStreamKind) -> u8 {
        match kind {
            AudioStreamKind::Media => self.volume_percent,
            AudioStreamKind::Ring => self.ring_volume_percent,
            AudioStreamKind::Alarm => self.alarm_volume_percent,
        }
    }

    pub const fn brightness_percent(&self) -> u8 {
        self.brightness_percent
    }

    pub const fn refresh_rate(&self) -> DisplayRefreshRate {
        self.refresh_rate
    }

    pub const fn checksum(&self) -> u64 {
        self.integrity_checksum
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    pub const fn persistence_posture(&self) -> PersistencePosture {
        self.persistence_posture
    }

    pub fn set_persistence_posture(&mut self, posture: PersistencePosture) {
        self.persistence_posture = posture;
    }

    pub const fn theme(&self) -> ThemeId {
        self.theme
    }

    pub const fn text_scale(&self) -> TextScale {
        self.text_scale
    }

    pub const fn locale(&self) -> LocaleId {
        self.locale
    }

    pub const fn reticle_mode(&self) -> ShellReticleMode {
        self.reticle_mode
    }

    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub const fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    pub const fn magnifier_percent(&self) -> u16 {
        self.magnifier_percent
    }

    pub const fn timezone(&self) -> TimezoneId {
        self.timezone
    }

    pub const fn clock_24h(&self) -> bool {
        self.clock_24h
    }

    pub const fn switch_scan_enabled(&self) -> bool {
        self.switch_scan_enabled
    }

    pub const fn is_consent_granted(&self, scope: ConsentScope) -> bool {
        self.consents[scope as usize].granted
    }

    pub fn granted_consent_count(&self) -> usize {
        self.consents.iter().filter(|c| c.granted).count()
    }

    pub fn effective_palette(&self) -> ThemePalette {
        let mut pal = self.theme.palette();
        if self.high_contrast {
            // Preserve primary-vs-secondary hierarchy and positive well elevation
            // while boosting structural borders and disabled legibility.
            match self.theme {
                ThemeId::DaylightCrisp => {
                    pal.text1 = 0xFF1E_293B;
                    pal.surface_alt = 0xFFD9_E4F2;
                    pal.border_subtle = 0xFF08_0D1A;
                    pal.border_focus = 0xFF1D_4ED8;
                    pal.disabled_fg = 0xFF33_4155;
                }
                ThemeId::AmberNight => {
                    pal.text1 = 0xFFF3_E3C3;
                    pal.surface_alt = 0xFF35_2B1E;
                    pal.border_subtle = 0xFFFB_BF24;
                    pal.border_focus = 0xFFFF_F4E0;
                    pal.disabled_fg = 0xFFD2_BE98;
                }
                ThemeId::OledObsidian => {
                    pal.text1 = 0xFFE2_E8F0;
                    pal.surface_alt = 0xFF18_233D;
                    pal.border_subtle = 0xFF93_C5FD;
                    pal.border_focus = 0xFF22_D3EE;
                    pal.disabled_fg = 0xFFCB_D5E1;
                }
                ThemeId::MidnightZero => {
                    pal.text1 = 0xFFE2_E8F0;
                    pal.surface_alt = 0xFF1C_2947;
                    pal.border_subtle = 0xFF93_C5FD;
                    pal.border_focus = 0xFF22_D3EE;
                    pal.disabled_fg = 0xFFCB_D5E1;
                }
            }
        }
        pal
    }

    pub fn read_theme(&self, caps: u64) -> Result<ThemeId, StoreError> {
        if (caps & CAP_STORE_READ) == 0 {
            return Err(StoreError::MissingReadCapability);
        }
        if !self.verify_integrity() {
            return Err(StoreError::IntegrityCorrupted);
        }
        Ok(self.theme)
    }

    fn begin_write(&self, caps: u64, req_cap: u64) -> Result<(), StoreError> {
        if (caps & req_cap) == 0 {
            return Err(match req_cap {
                CAP_STORE_ADMIN => StoreError::MissingAdminCapability,
                CAP_CONSENT_ADMIN => StoreError::MissingConsentCapability,
                _ => StoreError::MissingWriteCapability,
            });
        }
        if !self.verify_integrity() {
            return Err(StoreError::IntegrityCorrupted);
        }
        Ok(())
    }

    fn commit(&mut self) {
        self.revision = self.revision.saturating_add(1);
        self.integrity_checksum = self.compute_checksum();
    }

    pub fn set_theme(&mut self, caps: u64, theme: ThemeId) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.theme = theme;
        self.commit();
        Ok(())
    }

    pub fn set_text_scale(&mut self, caps: u64, scale: TextScale) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.text_scale = scale;
        self.commit();
        Ok(())
    }

    pub fn set_locale(&mut self, caps: u64, locale: LocaleId) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.locale = locale;
        self.commit();
        Ok(())
    }

    pub fn set_reticle_mode(&mut self, caps: u64, mode: ShellReticleMode) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.reticle_mode = mode;
        self.commit();
        Ok(())
    }

    pub fn set_reduced_motion(&mut self, caps: u64, reduced: bool) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.reduced_motion = reduced;
        self.commit();
        Ok(())
    }

    pub fn set_high_contrast(&mut self, caps: u64, enabled: bool) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.high_contrast = enabled;
        self.commit();
        Ok(())
    }

    pub fn set_magnifier_percent(&mut self, caps: u64, pct: u16) -> Result<u16, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        let clamped = pct.clamp(100, 400);
        self.magnifier_percent = clamped;
        self.commit();
        Ok(clamped)
    }

    pub fn set_switch_scan(&mut self, caps: u64, enabled: bool) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.switch_scan_enabled = enabled;
        self.commit();
        Ok(())
    }

    pub fn set_timezone(&mut self, caps: u64, tz: TimezoneId) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.timezone = tz;
        self.commit();
        Ok(())
    }

    pub fn set_clock_24h(&mut self, caps: u64, is_24h: bool) -> Result<(), StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.clock_24h = is_24h;
        self.commit();
        Ok(())
    }

    pub fn toggle_silent_mode(&mut self, caps: u64) -> Result<bool, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.silent_mode = !self.silent_mode;
        self.sound_mode = if self.silent_mode {
            SoundMode::Silent
        } else {
            SoundMode::Sound
        };
        let cur = self.silent_mode;
        self.commit();
        Ok(cur)
    }

    pub fn set_sound_mode(
        &mut self,
        caps: u64,
        mode: SoundMode,
        haptics_hw_ready: bool,
    ) -> Result<SoundMode, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        if mode == SoundMode::VibrateOnly && !haptics_hw_ready {
            return Err(StoreError::HardwareDriverPending);
        }
        self.sound_mode = mode;
        self.silent_mode = matches!(mode, SoundMode::Silent);
        self.commit();
        Ok(mode)
    }

    pub fn set_volume_percent(&mut self, caps: u64, pct: u8) -> Result<u8, StoreError> {
        self.set_stream_volume(caps, AudioStreamKind::Media, pct)
    }

    pub fn adjust_volume_percent(&mut self, caps: u64, delta: i16) -> Result<u8, StoreError> {
        self.adjust_stream_volume(caps, AudioStreamKind::Media, delta)
    }

    pub fn set_stream_volume(
        &mut self,
        caps: u64,
        kind: AudioStreamKind,
        pct: u8,
    ) -> Result<u8, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        let clamped = pct.min(100);
        match kind {
            AudioStreamKind::Media => {
                self.volume_percent = clamped;
                if clamped == 0 {
                    self.silent_mode = true;
                    self.sound_mode = SoundMode::Silent;
                }
            }
            AudioStreamKind::Ring => {
                self.ring_volume_percent = clamped;
                if clamped == 0 {
                    self.silent_mode = true;
                    self.sound_mode = SoundMode::Silent;
                } else if self.sound_mode == SoundMode::Silent {
                    self.silent_mode = false;
                    self.sound_mode = SoundMode::Sound;
                }
            }
            AudioStreamKind::Alarm => {
                self.alarm_volume_percent = clamped;
            }
        }
        self.commit();
        Ok(clamped)
    }

    pub fn adjust_stream_volume(
        &mut self,
        caps: u64,
        kind: AudioStreamKind,
        delta: i16,
    ) -> Result<u8, StoreError> {
        let cur = self.stream_volume(kind);
        let next = (cur as i16 + delta).clamp(0, 100) as u8;
        self.set_stream_volume(caps, kind, next)
    }

    pub const fn route_available(
        route: AudioOutputRoute,
        audio_hw_ready: bool,
        bt_hw_ready: bool,
    ) -> bool {
        match route {
            AudioOutputRoute::Speaker
            | AudioOutputRoute::Earpiece
            | AudioOutputRoute::WiredHeadset => audio_hw_ready,
            AudioOutputRoute::BluetoothA2dp => audio_hw_ready && bt_hw_ready,
        }
    }

    pub fn select_audio_route(
        &mut self,
        caps: u64,
        route: AudioOutputRoute,
        audio_hw_ready: bool,
        bt_hw_ready: bool,
    ) -> Result<AudioOutputRoute, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        if !Self::route_available(route, audio_hw_ready, bt_hw_ready) {
            return Err(StoreError::HardwareDriverPending);
        }
        self.audio_route = route;
        self.commit();
        Ok(route)
    }

    pub fn set_brightness_percent(&mut self, caps: u64, pct: u8) -> Result<u8, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        let clamped = pct.clamp(10, 100);
        self.brightness_percent = clamped;
        self.commit();
        Ok(clamped)
    }

    pub fn adjust_brightness_percent(&mut self, caps: u64, delta: i16) -> Result<u8, StoreError> {
        let next = (self.brightness_percent as i16 + delta).clamp(10, 100) as u8;
        self.set_brightness_percent(caps, next)
    }

    pub fn set_refresh_rate(
        &mut self,
        caps: u64,
        rate: DisplayRefreshRate,
    ) -> Result<DisplayRefreshRate, StoreError> {
        self.begin_write(caps, CAP_STORE_WRITE)?;
        self.refresh_rate = rate;
        self.commit();
        Ok(rate)
    }

    pub fn toggle_consent(
        &mut self,
        caps: u64,
        scope: ConsentScope,
        timestamp_sec: u32,
    ) -> Result<bool, StoreError> {
        let next_val = !self.consents[scope as usize].granted;
        self.set_consent(caps, scope, next_val, timestamp_sec)?;
        Ok(next_val)
    }

    pub fn set_consent(
        &mut self,
        caps: u64,
        scope: ConsentScope,
        granted: bool,
        timestamp_sec: u32,
    ) -> Result<bool, StoreError> {
        self.begin_write(caps, CAP_CONSENT_ADMIN)?;
        let idx = scope as usize;
        if self.consents[idx].granted != granted {
            self.consents[idx].granted = granted;
            self.consents[idx].last_changed_sec = timestamp_sec;
            self.consents[idx].change_count = self.consents[idx].change_count.saturating_add(1);
            self.commit();
        }
        Ok(granted)
    }

    pub fn restore_defaults(&mut self, caps: u64) -> Result<u32, StoreError> {
        self.restore_defaults_preserving_ais_kill(caps, false, 0)
    }

    /// Restores UI defaults while optionally preserving a revoked `AisAdvisory` Kill Switch state (`HIGH-03`).
    pub fn restore_defaults_preserving_ais_kill(
        &mut self,
        caps: u64,
        preserve_ais_kill: bool,
        timestamp_sec: u32,
    ) -> Result<u32, StoreError> {
        if (caps & CAP_STORE_ADMIN) == 0 {
            return Err(StoreError::MissingAdminCapability);
        }
        let next_rev = self.revision.saturating_add(1);
        let kept_posture = self.persistence_posture;
        *self = Self::new();
        self.persistence_posture = kept_posture;
        self.revision = next_rev;
        if preserve_ais_kill {
            let idx = ConsentScope::AisAdvisory as usize;
            self.consents[idx].granted = false;
            self.consents[idx].last_changed_sec = timestamp_sec;
            self.consents[idx].change_count = 1;
        }
        self.integrity_checksum = self.compute_checksum();
        Ok(self.revision)
    }

    /// Serializes settings & consent records into a CRC32C-sealed 4 KiB IndFS block (`ISET`).
    pub fn serialize_block(&self, out: &mut [u8; SETTINGS_BLOCK_BYTES]) -> usize {
        out.fill(0);
        let mut pos = crate::ui::app_runtime::UI_BLOCK_HDR_LEN;
        out[pos..pos + 4].copy_from_slice(&self.revision.to_le_bytes());
        pos += 4;
        out[pos] = theme_code(self.theme) as u8;
        out[pos + 1] = scale_code(self.text_scale) as u8;
        out[pos + 2] = locale_code(self.locale) as u8;
        out[pos + 3] = reticle_code(self.reticle_mode) as u8;
        out[pos + 4] = self.reduced_motion as u8;
        out[pos + 5] = self.high_contrast as u8;
        out[pos + 6] = self.switch_scan_enabled as u8;
        out[pos + 7] = self.clock_24h as u8;
        out[pos + 8..pos + 10].copy_from_slice(&self.magnifier_percent.to_le_bytes());
        out[pos + 10] = self.timezone.id_num() as u8;
        out[pos + 11] = self.silent_mode as u8;
        pos += 12;
        for c in self.consents.iter() {
            out[pos] = c.scope as u8;
            out[pos + 1] = c.granted as u8;
            out[pos + 2..pos + 6].copy_from_slice(&c.last_changed_sec.to_le_bytes());
            out[pos + 6..pos + 10].copy_from_slice(&c.change_count.to_le_bytes());
            pos += 10;
        }
        out[pos..pos + 8].copy_from_slice(&self.integrity_checksum.to_le_bytes());
        out[pos + 8] = self.volume_percent;
        out[pos + 9] = self.brightness_percent;
        out[pos + 10] = self.ring_volume_percent;
        out[pos + 11] = self.alarm_volume_percent;
        out[pos + 12] = self.sound_mode as u8;
        out[pos + 13] = self.audio_route as u8;
        out[pos + 14] = self.refresh_rate.to_code();
        pos += 15;
        seal_ui_block(
            SETTINGS_MAGIC,
            SETTINGS_FORMAT_VERSION,
            pos - crate::ui::app_runtime::UI_BLOCK_HDR_LEN,
            out,
        )
    }

    /// Validates CRC32C + internal FNV-1a checksum and atomically restores settings from block.
    pub fn deserialize_block(
        &mut self,
        block: &[u8; SETTINGS_BLOCK_BYTES],
    ) -> Result<u32, StoreError> {
        let p = verify_ui_block(SETTINGS_MAGIC, SETTINGS_FORMAT_VERSION, block)
            .ok_or(StoreError::IntegrityCorrupted)?;
        // 4 (rev) + 12 (flags/enums/magnifier/tz/silent) + 4*10 (consents) + 8 (fnv1a) [+ 2 (media, bright) + 4 (ring, alarm, mode, route)]
        if p.len() < 64 {
            return Err(StoreError::IntegrityCorrupted);
        }
        let has_media_ext = p.len() >= 66;
        let has_audio_ext = p.len() >= 70;
        let has_display_ext = p.len() >= 71;
        let rev = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        let theme = theme_from_code(p[4]).ok_or(StoreError::IntegrityCorrupted)?;
        let scale = scale_from_code(p[5]).ok_or(StoreError::IntegrityCorrupted)?;
        let locale = locale_from_code(p[6]).ok_or(StoreError::IntegrityCorrupted)?;
        let reticle = reticle_from_code(p[7]).ok_or(StoreError::IntegrityCorrupted)?;
        let reduced_motion = p[8] != 0;
        let high_contrast = p[9] != 0;
        let switch_scan_enabled = p[10] != 0;
        let clock_24h = p[11] != 0;
        let magnifier_percent = u16::from_le_bytes([p[12], p[13]]).clamp(100, 400);
        let timezone = TimezoneId::from_id_num(p[14] as u64);
        let silent_mode = has_media_ext && p[15] != 0;

        let mut consents = Self::default_consents();
        let mut off = 16usize;
        for (idx, c) in consents.iter_mut().enumerate() {
            if (p[off] as usize) != idx {
                return Err(StoreError::IntegrityCorrupted);
            }
            c.granted = p[off + 1] != 0;
            c.last_changed_sec = u32::from_le_bytes([p[off + 2], p[off + 3], p[off + 4], p[off + 5]]);
            c.change_count = u32::from_le_bytes([p[off + 6], p[off + 7], p[off + 8], p[off + 9]]);
            off += 10;
        }
        let stored_fnv = u64::from_le_bytes([
            p[off], p[off + 1], p[off + 2], p[off + 3], p[off + 4], p[off + 5], p[off + 6],
            p[off + 7],
        ]);
        let volume_percent = if has_media_ext { p[off + 8].min(100) } else { 70 };
        let brightness_percent = if has_media_ext { p[off + 9].clamp(10, 100) } else { 80 };
        let ring_volume_percent = if has_audio_ext { p[off + 10].min(100) } else { 80 };
        let alarm_volume_percent = if has_audio_ext { p[off + 11].min(100) } else { 85 };
        let sound_mode = if has_audio_ext {
            SoundMode::from_code(p[off + 12])
        } else if silent_mode {
            SoundMode::Silent
        } else {
            SoundMode::Sound
        };
        let audio_route = if has_audio_ext {
            AudioOutputRoute::from_code(p[off + 13])
        } else {
            AudioOutputRoute::Speaker
        };
        let refresh_rate = if has_display_ext {
            DisplayRefreshRate::from_code(p[off + 14])
        } else {
            DisplayRefreshRate::Hz120
        };
        let mut candidate = Self {
            theme,
            text_scale: scale,
            locale,
            reticle_mode: reticle,
            reduced_motion,
            high_contrast,
            magnifier_percent,
            switch_scan_enabled,
            timezone,
            clock_24h,
            silent_mode,
            volume_percent,
            ring_volume_percent,
            alarm_volume_percent,
            sound_mode,
            audio_route,
            brightness_percent,
            refresh_rate,
            consents,
            revision: rev,
            integrity_checksum: stored_fnv,
            persistence_posture: self.persistence_posture,
        };
        if candidate.compute_checksum_with_tiers(has_media_ext, has_audio_ext, has_display_ext)
            != stored_fnv
        {
            return Err(StoreError::IntegrityCorrupted);
        }
        candidate.integrity_checksum = candidate.compute_checksum();
        *self = candidate;
        Ok(rev)
    }

    /// Deliberately desynchronizes payload vs checksum to validate tamper checks (`INV-STR-001`).
    pub fn simulate_tamper_for_test(&mut self) {
        self.high_contrast = !self.high_contrast;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_str_001_002_integrity_capabilities_and_recovery() {
        let mut store = SystemSettingsStore::new();
        assert!(store.verify_integrity());
        assert_eq!(store.theme(), ThemeId::MidnightZero);
        assert_eq!(store.timezone(), crate::ui::clock::TimezoneId::Ist);
        assert!(store.clock_24h());
        assert_eq!(
            store.set_timezone(CAP_STORE_READ, crate::ui::clock::TimezoneId::Utc),
            Err(StoreError::MissingWriteCapability)
        );
        store
            .set_timezone(STORE_ALL_CAPS, crate::ui::clock::TimezoneId::Utc)
            .unwrap();
        store.set_clock_24h(STORE_ALL_CAPS, false).unwrap();
        assert_eq!(store.timezone(), crate::ui::clock::TimezoneId::Utc);
        assert!(!store.clock_24h());

        assert_eq!(store.read_theme(0), Err(StoreError::MissingReadCapability));
        assert_eq!(
            store.set_theme(CAP_STORE_READ, ThemeId::DaylightCrisp),
            Err(StoreError::MissingWriteCapability)
        );

        store.set_theme(STORE_ALL_CAPS, ThemeId::DaylightCrisp).unwrap();
        assert_eq!(store.read_theme(CAP_STORE_READ).unwrap(), ThemeId::DaylightCrisp);

        assert_eq!(
            store.toggle_consent(CAP_STORE_WRITE, ConsentScope::AisAdvisory, 10),
            Err(StoreError::MissingConsentCapability)
        );
        let granted = store
            .toggle_consent(STORE_ALL_CAPS, ConsentScope::AisAdvisory, 12)
            .unwrap();
        assert!(!granted);
        assert!(!store.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(store.verify_integrity());

        // Tamper detection must halt reads & writes until explicit admin recovery
        store.simulate_tamper_for_test();
        assert!(!store.verify_integrity());
        assert_eq!(store.read_theme(CAP_STORE_READ), Err(StoreError::IntegrityCorrupted));
        assert_eq!(
            store.set_high_contrast(STORE_ALL_CAPS, false),
            Err(StoreError::IntegrityCorrupted)
        );

        assert_eq!(store.restore_defaults(0), Err(StoreError::MissingAdminCapability));
        let rev = store.restore_defaults(CAP_STORE_ADMIN).unwrap();
        assert!(rev > 2);
        assert!(store.verify_integrity());
        assert_eq!(store.theme(), ThemeId::MidnightZero);
        assert_eq!(store.timezone(), crate::ui::clock::TimezoneId::Ist);
        assert!(store.clock_24h());
        assert!(store.is_consent_granted(ConsentScope::AisAdvisory));
    }

    #[test]
    fn settings_block_serialization_and_tamper_rejection() {
        let mut src = SystemSettingsStore::new();
        src.set_persistence_posture(PersistencePosture::IndFsPersistent);
        src.set_theme(STORE_ALL_CAPS, ThemeId::DaylightCrisp).unwrap();
        src.set_locale(STORE_ALL_CAPS, LocaleId::Hindi).unwrap();
        src.set_timezone(STORE_ALL_CAPS, crate::ui::clock::TimezoneId::Utc).unwrap();
        src.set_clock_24h(STORE_ALL_CAPS, false).unwrap();
        src.toggle_silent_mode(STORE_ALL_CAPS).unwrap();
        src.set_volume_percent(STORE_ALL_CAPS, 40).unwrap();
        assert_eq!(src.adjust_brightness_percent(STORE_ALL_CAPS, -100).unwrap(), 10);
        assert_eq!(src.adjust_brightness_percent(STORE_ALL_CAPS, 45).unwrap(), 55);
        src.toggle_consent(STORE_ALL_CAPS, ConsentScope::AisAdvisory, 44).unwrap();

        let mut blk = [0u8; SETTINGS_BLOCK_BYTES];
        src.serialize_block(&mut blk);

        let mut dst = SystemSettingsStore::new();
        let rev = dst.deserialize_block(&blk).unwrap();
        assert_eq!(rev, src.revision());
        assert_eq!(dst.theme(), ThemeId::DaylightCrisp);
        assert_eq!(dst.locale(), LocaleId::Hindi);
        assert_eq!(dst.timezone(), crate::ui::clock::TimezoneId::Utc);
        assert!(!dst.clock_24h());
        assert!(dst.silent_mode());
        assert_eq!(dst.volume_percent(), 40);
        assert_eq!(dst.brightness_percent(), 55);
        assert!(!dst.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(dst.verify_integrity());

        // Single bit flip in serialized block must fail CRC32C check atomically.
        blk[24] ^= 0x1;
        assert_eq!(dst.deserialize_block(&blk), Err(StoreError::IntegrityCorrupted));
        assert_eq!(dst.theme(), ThemeId::DaylightCrisp);
    }

    #[test]
    fn sp91_audio_sound_modes_streams_routes_haptics_gate_and_persistence() {
        let mut st = SystemSettingsStore::new();
        assert_eq!(st.sound_mode(), SoundMode::Sound);
        assert_eq!(st.stream_volume(AudioStreamKind::Ring), 80);
        assert_eq!(st.stream_volume(AudioStreamKind::Alarm), 85);

        // Haptics hardware pending MUST reject VibrateOnly mode
        assert_eq!(
            st.set_sound_mode(STORE_ALL_CAPS, SoundMode::VibrateOnly, false),
            Err(StoreError::HardwareDriverPending)
        );
        assert_eq!(st.sound_mode(), SoundMode::Sound);

        // Sound/Silent toggle stays synchronized
        assert_eq!(st.set_sound_mode(STORE_ALL_CAPS, SoundMode::Silent, false), Ok(SoundMode::Silent));
        assert!(st.silent_mode());
        assert_eq!(st.adjust_stream_volume(STORE_ALL_CAPS, AudioStreamKind::Ring, -30), Ok(50));
        assert!(!st.silent_mode());
        assert_eq!(st.adjust_stream_volume(STORE_ALL_CAPS, AudioStreamKind::Alarm, 25), Ok(100));

        // Output route requires genuine subsystem readiness
        assert_eq!(
            st.select_audio_route(STORE_ALL_CAPS, AudioOutputRoute::WiredHeadset, false, false),
            Err(StoreError::HardwareDriverPending)
        );
        assert_eq!(
            st.select_audio_route(STORE_ALL_CAPS, AudioOutputRoute::BluetoothA2dp, true, false),
            Err(StoreError::HardwareDriverPending)
        );
        assert_eq!(
            st.select_audio_route(STORE_ALL_CAPS, AudioOutputRoute::BluetoothA2dp, true, true),
            Ok(AudioOutputRoute::BluetoothA2dp)
        );

        let spec = AudioPcmRingSpec::CANONICAL_48K;
        assert!(spec.is_valid());
        assert_eq!(spec.frame_bytes(), 4);
        assert_eq!(spec.ring_bytes(), 15_360);

        let mut blk = [0u8; SETTINGS_BLOCK_BYTES];
        st.serialize_block(&mut blk);
        let mut restored = SystemSettingsStore::new();
        restored.deserialize_block(&blk).unwrap();
        assert_eq!(restored.stream_volume(AudioStreamKind::Ring), 50);
        assert_eq!(restored.stream_volume(AudioStreamKind::Alarm), 100);
        assert_eq!(restored.audio_route(), AudioOutputRoute::BluetoothA2dp);

        // Display refresh rate defaults to 120 Hz Smooth and persists across serialize/deserialize
        assert_eq!(restored.refresh_rate(), DisplayRefreshRate::Hz120);
        assert_eq!(restored.refresh_rate().effective_hz(60), 120);
        assert_eq!(restored.refresh_rate().frame_interval_ms(60), 8);
        assert_eq!(restored.set_refresh_rate(STORE_ALL_CAPS, DisplayRefreshRate::Hz60), Ok(DisplayRefreshRate::Hz60));
        assert_eq!(restored.refresh_rate().frame_interval_ms(120), 16);
        assert_eq!(restored.set_refresh_rate(STORE_ALL_CAPS, DisplayRefreshRate::Auto), Ok(DisplayRefreshRate::Auto));
        assert_eq!(restored.refresh_rate().effective_hz(120), 120);
        restored.serialize_block(&mut blk);
        let mut r2 = SystemSettingsStore::new();
        r2.deserialize_block(&blk).unwrap();
        assert_eq!(r2.refresh_rate(), DisplayRefreshRate::Auto);
    }
}

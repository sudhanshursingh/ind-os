//! Authoritative Integrity-Checked Settings & Consent Store (`UX-03`)
//!
//! Bible Alignment (`Version 1.1.0.0`):
//! - `REQ-USE-206` / `INV-STR-001..002`: Single authoritative settings store with FNV-1a
//!   checksums, explicit capability gating (`CAP_STORE_READ`, `CAP_STORE_WRITE`,
//!   `CAP_STORE_ADMIN`, `CAP_CONSENT_ADMIN`), and honest RAM-only persistence posture
//!   (`INV-UFS-JRN-003` blocks UFS writes during RAM boot).
//! - `REQ-UX-302`: Consent grants and instant revocation in <= 2 taps inside Settings.

use crate::ui::clock::TimezoneId;
use crate::ui::tokens::{LocaleId, TextScale, ThemeId, ThemePalette};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Root,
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
            Self::Appearance => "Appearance & Display",
            Self::Navigation => "Navigation & Touch",
            Self::Privacy => "Privacy & Consents",
            Self::Accessibility => "Accessibility",
            Self::System => "System & Storage",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Root => "Preferences, privacy, accessibility & device",
            Self::Appearance => "Theme, typography size & display contrast",
            Self::Navigation => "Motion timing, touch ring & studio canvas",
            Self::Privacy => "Instant capability consent control (RAM session)",
            Self::Accessibility => "Legibility, contrast, motion & pointer aids",
            Self::System => "Language, checksum verification & persistence posture",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistencePosture {
    RamOnlyGuarded,
}

impl PersistencePosture {
    pub const fn short_label(self) -> &'static str {
        "RAM-Only"
    }

    pub const fn detail_label(self) -> &'static str {
        "RAM Session (UFS Write-Locked: INV-UFS-JRN-003)"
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
        ThemeId::LightCrisp => 1,
        ThemeId::IndigoDark => 2,
        ThemeId::OledBlack => 3,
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
    consents: [ConsentRecord; 4],
    revision: u32,
    integrity_checksum: u64,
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
            theme: ThemeId::LightCrisp,
            text_scale: TextScale::Standard,
            locale: LocaleId::English,
            reticle_mode: ShellReticleMode::PressOrKey,
            reduced_motion: false,
            high_contrast: false,
            magnifier_percent: 100,
            switch_scan_enabled: false,
            timezone: TimezoneId::Ist,
            clock_24h: true,
            consents: Self::default_consents(),
            revision: 1,
            integrity_checksum: 0,
        };
        s.integrity_checksum = s.compute_checksum();
        s
    }

    pub const fn compute_checksum(&self) -> u64 {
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

    pub const fn verify_integrity(&self) -> bool {
        self.compute_checksum() == self.integrity_checksum
    }

    pub const fn checksum(&self) -> u64 {
        self.integrity_checksum
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    pub const fn persistence_posture(&self) -> PersistencePosture {
        PersistencePosture::RamOnlyGuarded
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
            pal.text1 = pal.text0;
            pal.surface_alt = pal.shadow_lip;
            if self.theme == ThemeId::LightCrisp {
                pal.border_subtle = 0xFF2B_2860;
                pal.border_focus = 0xFF1A_1466;
                pal.disabled_fg = 0xFF4D_4F5C;
            } else {
                pal.border_subtle = 0xFFDC_D8FF;
                pal.border_focus = 0xFFFF_FFFF;
                pal.disabled_fg = 0xFFB0_B5C8;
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
        *self = Self::new();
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
        assert_eq!(store.theme(), ThemeId::LightCrisp);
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
            store.set_theme(CAP_STORE_READ, ThemeId::IndigoDark),
            Err(StoreError::MissingWriteCapability)
        );

        store.set_theme(STORE_ALL_CAPS, ThemeId::IndigoDark).unwrap();
        assert_eq!(store.read_theme(CAP_STORE_READ).unwrap(), ThemeId::IndigoDark);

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
        assert_eq!(store.theme(), ThemeId::LightCrisp);
        assert_eq!(store.timezone(), crate::ui::clock::TimezoneId::Ist);
        assert!(store.clock_24h());
        assert!(store.is_consent_granted(ConsentScope::AisAdvisory));
    }
}

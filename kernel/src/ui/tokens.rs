//! Normative & Visual Design Tokens for Ind OS ("From Zero to Infinity" Official Brand Theme)
//!
//! Zero Midnight (`MidnightZero`) is the official permanent default consumer presentation,
//! directly extending the finalized Act 1-5 Boot Identity across all OS surfaces:
//! - Deep midnight navy canvas (`#080D1A`), elevated midnight slate cards (`#0F172A`)
//! - Luminous origin cyan (`#22D3EE`) & electric blue (`#2563EB`) primary brand actions
//! - Smooth spectrum accents: emerald (`#10B981`), warm orange (`#F97316`), infinity gold (`#FBBF24`)
//! - Coordinated Crisp Daylight, OLED Obsidian, and Amber Night alternate themes

pub const HANOIP_WIDTH: usize = 1080;
pub const HANOIP_HEIGHT: usize = 2460;

// Three-zone hardware layout (`1080x2460`, matches physical 103px punch-hole/corner decor)
pub const STATUS_BAR_H: usize = 104;
pub const NAV_BAR_H: usize = 128;
pub const MAIN_CANVAS_Y: usize = STATUS_BAR_H;
pub const MAIN_CANVAS_H: usize = HANOIP_HEIGHT - STATUS_BAR_H - NAV_BAR_H;
pub const NAV_BAR_Y: usize = HANOIP_HEIGHT - NAV_BAR_H; // 2332 px

// Shared Fullscreen Viewport Geometry Contract (imported by all shell/app renderers)
pub const VIEWPORT_TOP_Y: usize = MAIN_CANVAS_Y; // 104 px
pub const VIEWPORT_BOTTOM_Y: usize = NAV_BAR_Y; // 2332 px
pub const VIEWPORT_SAFE_BOTTOM_Y: usize = NAV_BAR_Y - 16; // 2316 px
pub const VIEWPORT_FOOTER_H: usize = 56;
pub const VIEWPORT_FOOTER_Y: usize = VIEWPORT_SAFE_BOTTOM_Y - VIEWPORT_FOOTER_H; // 2260 px
pub const VIEWPORT_BODY_BOTTOM_Y: usize = VIEWPORT_FOOTER_Y - 16; // 2244 px

#[inline]
pub const fn viewport_span_h(top_y: usize) -> usize {
    VIEWPORT_BODY_BOTTOM_Y.saturating_sub(top_y)
}

// Center front-camera punch-hole zone on Moto G60 (`hanoip`)
pub const PUNCH_HOLE_X0: usize = 460;
pub const PUNCH_HOLE_X1: usize = 620;

// Generous consumer spacing tokens (`TOK-SPACE-U = 4px`)
pub const SPACE_U: usize = 4;
pub const SCREEN_MARGIN_X: usize = 36;
pub const GUTTER_PX: usize = 16;
pub const CARD_GAP_PX: usize = 20;
pub const CONTENT_W: usize = HANOIP_WIDTH - (SCREEN_MARGIN_X * 2); // 1008 px
pub const BENTO_UNIT_H: usize = 240;

// Corner radii (`TOK-RADIUS-*`)
pub const RADIUS_S: usize = 12;
pub const RADIUS_M: usize = 20;
pub const RADIUS_L: usize = 28;
pub const RADIUS_XL: usize = 36;

// Touch target minimums (never smaller than 64px height)
pub const TOUCH_TARGET_MIN_H: usize = 64;
pub const PRIMARY_BUTTON_MIN_H: usize = 96;
pub const ROW_ITEM_MIN_H: usize = 104;

// Motion timing (`DEF-UX-001`)
pub const TOK_MOTION_DURATION_MS: u32 = 220;

// Official Ind OS Boot Identity Brand Tokens (`CR-UX-002`)
pub const BRAND_TOK_BG: u32 = 0xFF08_0D1A;
pub const BRAND_TOK_SURFACE: u32 = 0xFF0F_172A;
pub const BRAND_TOK_SURFACE_ALT: u32 = 0xFF16_2038;
pub const BRAND_TOK_CYAN: u32 = 0xFF22_D3EE;
pub const BRAND_TOK_BLUE: u32 = 0xFF25_63EB;
pub const BRAND_TOK_EMERALD: u32 = 0xFF10_B981;
pub const BRAND_TOK_ORANGE: u32 = 0xFFF9_7316;
pub const BRAND_TOK_GOLD: u32 = 0xFFFB_BF24;
pub const BRAND_TOK_ALERT: u32 = 0xFFF4_3F5E;
pub const BRAND_TOK_TEXT_0: u32 = 0xFFFF_FFFF;
pub const BRAND_TOK_TEXT_1: u32 = 0xFF94_A3B8;

// Bible Appendix A base references retained for legacy/CR cross-check alignment
pub const APPENDIX_BASE_0: u32 = BRAND_TOK_BG;
pub const APPENDIX_BASE_1: u32 = BRAND_TOK_SURFACE;
pub const APPENDIX_ACCENT: u32 = BRAND_TOK_BLUE;
pub const APPENDIX_OK: u32 = BRAND_TOK_EMERALD;
pub const APPENDIX_ALERT: u32 = BRAND_TOK_ALERT;
pub const APPENDIX_TEXT_0: u32 = BRAND_TOK_TEXT_0;
pub const APPENDIX_TEXT_1: u32 = BRAND_TOK_TEXT_1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    MidnightZero,
    DaylightCrisp,
    OledObsidian,
    AmberNight,
}

impl ThemeId {
    pub const fn next(self) -> Self {
        match self {
            Self::MidnightZero => Self::DaylightCrisp,
            Self::DaylightCrisp => Self::OledObsidian,
            Self::OledObsidian => Self::AmberNight,
            Self::AmberNight => Self::MidnightZero,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::MidnightZero => "Midnight",
            Self::DaylightCrisp => "Daylight",
            Self::OledObsidian => "OLED",
            Self::AmberNight => "Amber",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MidnightZero => "Zero Midnight",
            Self::DaylightCrisp => "Crisp Daylight",
            Self::OledObsidian => "OLED Obsidian",
            Self::AmberNight => "Amber Night",
        }
    }

    pub const fn palette(self) -> ThemePalette {
        match self {
            Self::MidnightZero => ThemePalette {
                base0: BRAND_TOK_BG,             // #080D1A deep midnight canvas
                base1: BRAND_TOK_SURFACE,        // #0F172A elevated slate card
                surface_alt: BRAND_TOK_SURFACE_ALT, // #162038 keycap / well / chip surface
                shadow_lip: 0xFF05_0912,         // Subtle deep border inset
                border_subtle: 0xFF1E_2D4A,      // 1px architectural slate hairline
                border_focus: BRAND_TOK_CYAN,    // #22D3EE luminous cyan focus ring
                accent: BRAND_TOK_BLUE,          // #2563EB electric blue primary CTA
                accent_soft: 0xFF15_284D,        // ~16% electric blue tint over #080D1A
                cyan: BRAND_TOK_CYAN,            // #22D3EE Zero origin cyan accent
                saffron: BRAND_TOK_ORANGE,       // #F97316 warm infinity orange
                saffron_soft: 0xFF2D_1D14,       // Warm amber-orange dark wash
                gold: BRAND_TOK_GOLD,            // #FBBF24 warm infinity gold
                on_accent: BRAND_TOK_TEXT_0,
                on_accent_sub: 0xFFEF_F6FF,      // #EFF6FF (4.75:1 AA on #2563EB)
                ok: BRAND_TOK_EMERALD,           // #10B981 emerald/teal turn
                warn: BRAND_TOK_GOLD,            // #FBBF24 gold advisory
                alert: BRAND_TOK_ALERT,          // #F43F5E crisp high-contrast coral-red
                text0: BRAND_TOK_TEXT_0,         // #FFFFFF
                text1: BRAND_TOK_TEXT_1,         // #94A3B8
                disabled_fg: 0xFF47_5569,
                disabled_bg: 0xFF0B_1220,
                status_bar_bg: BRAND_TOK_BG,     // #080D1A seamless boot continuity
                nav_bar_bg: BRAND_TOK_BG,        // #080D1A seamless bottom gesture bar
                wallpaper_arc: 0xFF0C_152B,      // Hero Clock & Privacy surface wash
            },
            Self::DaylightCrisp => ThemePalette {
                base0: 0xFFF4_F7FB,              // Clean cool-ice canvas
                base1: 0xFFFF_FFFF,              // Pure elevated card
                surface_alt: 0xFFE6_EEF8,        // Soft ice-slate well
                shadow_lip: 0xFFD9_E3F0,
                border_subtle: 0xFFCB_D8E8,      // Crisp cool divider
                border_focus: BRAND_TOK_BLUE,
                accent: BRAND_TOK_BLUE,          // #2563EB electric blue CTA
                accent_soft: 0xFFDB_EAFE,        // Soft ice-blue selection wash
                cyan: 0xFF08_91B2,               // High-contrast daylight cyan-teal
                saffron: 0xFFEA_580C,            // Rich orange secondary accent
                saffron_soft: 0xFFFF_EDD5,       // Soft warm peach-amber tint
                gold: 0xFFD9_7706,
                on_accent: 0xFFFF_FFFF,
                on_accent_sub: 0xFFEF_F6FF,      // #EFF6FF (4.75:1 AA on #2563EB)
                ok: 0xFF05_9669,
                warn: 0xFFD9_7706,
                alert: 0xFFE1_1D48,
                text0: BRAND_TOK_BG,             // #080D1A midnight ink on light
                text1: 0xFF47_5569,              // Slate secondary text (>6.5:1)
                disabled_fg: 0xFF94_A3B8,
                disabled_bg: 0xFFE2_E8F0,
                status_bar_bg: 0xFFF4_F7FB,
                nav_bar_bg: 0xFFF4_F7FB,
                wallpaper_arc: 0xFFEB_F2FC,
            },
            Self::OledObsidian => ThemePalette {
                base0: 0xFF00_0000,              // True OLED black
                base1: 0xFF0A_0F1D,              // Subtle midnight obsidian card
                surface_alt: 0xFF11_1A30,
                shadow_lip: 0xFF04_060C,
                border_subtle: 0xFF1C_2A45,
                border_focus: BRAND_TOK_CYAN,
                accent: BRAND_TOK_BLUE,
                accent_soft: 0xFF12_2347,
                cyan: BRAND_TOK_CYAN,
                saffron: BRAND_TOK_ORANGE,
                saffron_soft: 0xFF28_180E,
                gold: BRAND_TOK_GOLD,
                on_accent: 0xFFFF_FFFF,
                on_accent_sub: 0xFFEF_F6FF,      // #EFF6FF (4.75:1 AA on #2563EB)
                ok: 0xFF34_D399,
                warn: BRAND_TOK_GOLD,
                alert: 0xFFFB_7185,
                text0: 0xFFFF_FFFF,
                text1: 0xFFA1_AFC4,
                disabled_fg: 0xFF52_6075,
                disabled_bg: 0xFF07_0B14,
                status_bar_bg: 0xFF00_0000,
                nav_bar_bg: 0xFF00_0000,
                wallpaper_arc: 0xFF07_0C18,
            },
            Self::AmberNight => ThemePalette {
                base0: 0xFF12_0F0A,
                base1: 0xFF1D_1710,
                surface_alt: 0xFF29_2117,
                shadow_lip: 0xFF0B_0906,
                border_subtle: 0xFF3E_3223,
                border_focus: BRAND_TOK_GOLD,
                accent: 0xFFD9_7706,
                accent_soft: 0xFF36_240E,
                cyan: 0xFFFBBF24,
                saffron: BRAND_TOK_ORANGE,
                saffron_soft: 0xFF38_2010,
                gold: BRAND_TOK_GOLD,
                on_accent: 0xFF12_0F0A,          // Dark warm ink (6.00:1 AA on #D97706)
                on_accent_sub: 0xFF29_2117,      // Warm ink secondary (4.98:1 AA on #D97706)
                ok: 0xFF34_D399,
                warn: BRAND_TOK_GOLD,
                alert: 0xFFFB_7185,
                text0: 0xFFFF_F4E0,
                text1: 0xFFD2_BE98,
                disabled_fg: 0xFF7C_6E58,
                disabled_bg: 0xFF17_130D,
                status_bar_bg: 0xFF12_0F0A,
                nav_bar_bg: 0xFF12_0F0A,
                wallpaper_arc: 0xFF18_130C,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub base0: u32,
    pub base1: u32,
    pub surface_alt: u32,
    pub shadow_lip: u32,
    pub border_subtle: u32,
    pub border_focus: u32,
    pub accent: u32,
    pub accent_soft: u32,
    pub cyan: u32,
    pub saffron: u32,
    pub saffron_soft: u32,
    pub gold: u32,
    pub on_accent: u32,
    pub on_accent_sub: u32,
    pub ok: u32,
    pub warn: u32,
    pub alert: u32,
    pub text0: u32,
    pub text1: u32,
    pub disabled_fg: u32,
    pub disabled_bg: u32,
    pub status_bar_bg: u32,
    pub nav_bar_bg: u32,
    pub wallpaper_arc: u32,
}

#[inline]
const fn lerp_rgb_const(a: u32, b: u32, t_pct: u32) -> u32 {
    let t = if t_pct > 100 { 100 } else { t_pct };
    let inv = 100 - t;
    let ar = (a >> 16) & 0xFF;
    let ag = (a >> 8) & 0xFF;
    let ab = a & 0xFF;
    let br = (b >> 16) & 0xFF;
    let bg = (b >> 8) & 0xFF;
    let bb = b & 0xFF;
    let r = (ar * inv + br * t) / 100;
    let g = (ag * inv + bg * t) / 100;
    let bl = (ab * inv + bb * t) / 100;
    0xFF00_0000 | (r << 16) | (g << 8) | bl
}

impl ThemePalette {
    /// Returns true for light-surface themes (`DaylightCrisp`).
    #[inline]
    pub const fn is_light(&self) -> bool {
        ((self.base0 >> 8) & 0xFF) > 0xA0
    }

    /// Secondary elevated surface layer subtly lifted above `base1`.
    #[inline]
    pub const fn surface_elevated(&self) -> u32 {
        if self.is_light() {
            lerp_rgb_const(self.base1, self.base0, 35)
        } else {
            lerp_rgb_const(self.base1, self.surface_alt, 55)
        }
    }

    /// Translucent-feel glass overlay surface tint.
    #[inline]
    pub const fn surface_glass(&self) -> u32 {
        if self.is_light() {
            lerp_rgb_const(self.base1, self.accent_soft, 32)
        } else {
            lerp_rgb_const(self.surface_alt, self.accent_soft, 28)
        }
    }

    /// Fine 1px structural divider color for cards, lists, and sections.
    #[inline]
    pub const fn hairline(&self) -> u32 {
        lerp_rgb_const(self.border_subtle, self.base1, 45)
    }

    /// Rich indigo/electric bloom accent used sparingly for hero lighting.
    #[inline]
    pub const fn accent_glow(&self) -> u32 {
        lerp_rgb_const(self.accent, self.cyan, 28)
    }

    /// Soft cyan surface tint without becoming a harsh neon box.
    #[inline]
    pub const fn cyan_soft(&self) -> u32 {
        if self.is_light() {
            lerp_rgb_const(self.base1, self.cyan, 14)
        } else {
            lerp_rgb_const(self.base1, self.cyan, 18)
        }
    }

    /// Deep atmospheric base for dynamic media & player cards.
    #[inline]
    pub const fn media_surface(&self) -> u32 {
        if self.is_light() {
            lerp_rgb_const(self.accent_soft, self.base1, 40)
        } else {
            lerp_rgb_const(self.base1, self.accent_soft, 48)
        }
    }

    /// Highlight stop for dynamic media artwork & visualizer peaks.
    #[inline]
    pub const fn media_highlight(&self) -> u32 {
        lerp_rgb_const(self.accent, self.saffron, 24)
    }

    /// Subtle tertiary metadata/timestamp text keeping accessible readability.
    #[inline]
    pub const fn text_tertiary(&self) -> u32 {
        lerp_rgb_const(self.text1, self.base0, if self.is_light() { 18 } else { 24 })
    }

    /// Semantic soft surfaces for Success, Warning, and Error states.
    #[inline]
    pub const fn success_soft(&self) -> u32 {
        lerp_rgb_const(self.base1, self.ok, if self.is_light() { 14 } else { 18 })
    }

    #[inline]
    pub const fn warn_soft(&self) -> u32 {
        lerp_rgb_const(self.base1, self.warn, if self.is_light() { 16 } else { 20 })
    }

    #[inline]
    pub const fn alert_soft(&self) -> u32 {
        lerp_rgb_const(self.base1, self.alert, if self.is_light() { 14 } else { 20 })
    }

    /// Dim scrim backdrop for bottom sheets, modals, and camera overlays.
    #[inline]
    pub const fn scrim_heavy(&self) -> u32 {
        if self.is_light() {
            0xFF0E_1729
        } else {
            0xFF03_060E
        }
    }

    /// Time-of-day ambient gradient stops `(top_bg, mid_glow, orb_accent)` for Home & Lock Screen.
    /// Keeps MidnightZero deep midnight-indigo, AmberNight warm, DaylightCrisp bright, and OLED true-black safe.
    #[inline]
    pub const fn ambient_header_stops(&self, hour: u8) -> (u32, u32, u32) {
        if self.is_light() {
            let glow = match hour {
                5..=9 => lerp_rgb_const(self.base0, self.saffron, 14),
                10..=16 => lerp_rgb_const(self.base0, self.cyan, 12),
                17..=20 => lerp_rgb_const(self.base0, self.accent, 14),
                _ => lerp_rgb_const(self.base0, self.accent_soft, 28),
            };
            let orb = match hour {
                5..=9 => lerp_rgb_const(self.saffron_soft, self.gold, 28),
                10..=16 => lerp_rgb_const(self.accent_soft, self.cyan, 22),
                17..=20 => lerp_rgb_const(self.accent_soft, self.saffron, 24),
                _ => self.accent_soft,
            };
            return (glow, self.base0, orb);
        }
        // Dark / OLED / Amber palettes: rich indigo-electric sky by time of day
        let is_oled = self.base0 == 0xFF00_0000;
        let strength = if is_oled { 22 } else { 36 };
        let (phase_tint, orb_tint) = match hour {
            5..=9 => (
                lerp_rgb_const(self.accent_soft, self.saffron, 34),
                lerp_rgb_const(self.saffron, self.gold, 30),
            ),
            10..=16 => (
                lerp_rgb_const(self.accent_soft, self.cyan, 24),
                lerp_rgb_const(self.accent, self.cyan, 42),
            ),
            17..=20 => (
                lerp_rgb_const(self.accent_soft, self.saffron, 26),
                lerp_rgb_const(self.accent, self.saffron, 32),
            ),
            _ => (
                self.accent_soft,
                lerp_rgb_const(self.accent, self.cyan, 25),
            ),
        };
        let top = lerp_rgb_const(self.base0, phase_tint, strength);
        let orb = lerp_rgb_const(self.base0, orb_tint, if is_oled { 28 } else { 42 });
        (top, self.base0, orb)
    }

    /// Subtle animated ~20 s ambient sky response driven by `phase_permille` (`0..=1000`).
    #[inline]
    pub const fn ambient_header_stops_animated(&self, hour: u8, phase_permille: u32) -> (u32, u32, u32) {
        let (base_top, base_bot, base_orb) = self.ambient_header_stops(hour);
        let p = if phase_permille > 1000 { 1000 } else { phase_permille };
        // Triangle wave 0..=100..=0 (`t_pct` 0..=24%)
        let tri = if p <= 500 { (p * 24) / 500 } else { ((1000 - p) * 24) / 500 };
        let top = lerp_rgb_const(base_top, base_orb, tri);
        let orb = lerp_rgb_const(base_orb, self.cyan, tri / 2);
        (top, base_bot, orb)
    }
}

/// Editorial spacing & radius design tokens for consistent visual rhythm.
pub const SPACE_XS: usize = 8;
pub const SPACE_S: usize = 14;
pub const SPACE_M: usize = 20;
pub const SPACE_L: usize = 28;
pub const SPACE_XL: usize = 36;

pub const RADIUS_XS: usize = 10;

/// Standard interactive motion timing targets (ms).
pub const MOTION_BUTTON_MS: u64 = 130;
pub const MOTION_TAB_MS: u64 = 190;
pub const MOTION_SCREEN_MS: u64 = 220;
pub const MOTION_SHEET_MS: u64 = 260;
pub const MOTION_HUD_HOLD_MS: u64 = 1600;
pub const MOTION_TOAST_MS: u64 = 240;

/// Semantic typography scale built atop Ind OS built-in AA proportional + hero digit fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypographyRole {
    HeroClock,
    CalcResult,
    ScreenHeading,
    SectionHeading,
    Body,
    Secondary,
    Label,
    Numeric,
    MusicMeta,
    StatusIndicator,
}

impl TypographyRole {
    /// Returns the proportional AA scale factor (`draw_string_aa`), scaled for `TextScale`.
    #[inline]
    pub const fn text_scale_factor(self, ts: TextScale) -> usize {
        match self {
            Self::HeroClock => 6,
            Self::CalcResult => 5,
            Self::ScreenHeading => match ts {
                TextScale::Standard => 4,
                TextScale::Large | TextScale::ExtraLarge => 4,
            },
            Self::SectionHeading => ts.heading_scale(),
            Self::Body => ts.body_scale(),
            Self::Secondary => ts.caption_scale(),
            Self::Label | Self::MusicMeta => ts.caption_scale(),
            Self::Numeric => ts.heading_scale(),
            Self::StatusIndicator => 2,
        }
    }

    /// Suggested vertical rhythm step (px) below a line of this role.
    #[inline]
    pub const fn line_step_px(self, ts: TextScale) -> usize {
        match self {
            Self::HeroClock => 140,
            Self::CalcResult => 104,
            Self::ScreenHeading => 56,
            Self::SectionHeading => 42,
            Self::Body => match ts {
                TextScale::Standard => 32,
                TextScale::Large => 40,
                TextScale::ExtraLarge => 48,
            },
            Self::Secondary | Self::Label | Self::MusicMeta => match ts {
                TextScale::ExtraLarge => 38,
                _ => 30,
            },
            Self::Numeric => 42,
            Self::StatusIndicator => 28,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextScale {
    Standard,
    Large,
    ExtraLarge,
}

impl TextScale {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Standard => Self::Large,
            Self::Large => Self::ExtraLarge,
            Self::ExtraLarge => Self::Standard,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Large => "Large",
            Self::ExtraLarge => "Extra Large",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Standard => "Std",
            Self::Large => "Large",
            Self::ExtraLarge => "XL",
        }
    }

    pub const fn body_scale(self) -> usize {
        match self {
            Self::Standard => 2,
            Self::Large => 3,
            Self::ExtraLarge => 4,
        }
    }

    pub const fn caption_scale(self) -> usize {
        match self {
            Self::Standard | Self::Large => 2,
            Self::ExtraLarge => 3,
        }
    }

    pub const fn heading_scale(self) -> usize {
        match self {
            Self::Standard => 3,
            Self::Large | Self::ExtraLarge => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleId {
    English,
    Hindi,
    Tamil,
}

impl LocaleId {
    pub const fn next(self) -> Self {
        match self {
            Self::English => Self::Hindi,
            Self::Hindi => Self::Tamil,
            Self::Tamil => Self::English,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::Hindi => "HI",
            Self::Tamil => "TA",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Hindi => "हिन्दी",
            Self::Tamil => "தமிழ்",
        }
    }
}

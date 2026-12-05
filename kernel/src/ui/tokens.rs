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

// Three-zone hardware layout (`1080x2460`)
pub const STATUS_BAR_H: usize = 64;
pub const NAV_BAR_H: usize = 128;
pub const MAIN_CANVAS_Y: usize = STATUS_BAR_H;
pub const MAIN_CANVAS_H: usize = HANOIP_HEIGHT - STATUS_BAR_H - NAV_BAR_H;
pub const NAV_BAR_Y: usize = HANOIP_HEIGHT - NAV_BAR_H; // 2332 px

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

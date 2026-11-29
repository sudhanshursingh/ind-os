//! Normative & Visual Design Tokens for Ind OS (`UX-01` -> Sprint 4 Cobalt & Warm Ivory Refresh)
//!
//! Warm Ivory Light (`LightCrisp`) is the default consumer presentation:
//! - Warm linen-ivory canvas (`#F7F4EC`), crisp elevated white cards (`#FFFFFF`)
//! - Sophisticated cobalt-indigo primary (`#2844C4`), delicate cobalt mist selection (`#E7EDFD`)
//! - Restrained ochre-saffron secondary accents (`#C46E1C`), whisper surface lips (`#E1DCD0`)
//! - Coordinated Indigo Dark, OLED Black, and Amber Night palettes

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

// Bible Appendix A dark tokens retained for Dark Theme alignment
pub const APPENDIX_BASE_0: u32 = 0xFF0E_0F14;
pub const APPENDIX_BASE_1: u32 = 0xFF16_181F;
pub const APPENDIX_ACCENT: u32 = 0xFF7C_6CFF;
pub const APPENDIX_OK: u32 = 0xFF4C_D9A6;
pub const APPENDIX_ALERT: u32 = 0xFFFF_6B6B;
pub const APPENDIX_TEXT_0: u32 = 0xFFF2_F3F7;
pub const APPENDIX_TEXT_1: u32 = 0xFF9B_A0AE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    LightCrisp,
    IndigoDark,
    OledBlack,
    AmberNight,
}

impl ThemeId {
    pub const fn next(self) -> Self {
        match self {
            Self::LightCrisp => Self::IndigoDark,
            Self::IndigoDark => Self::OledBlack,
            Self::OledBlack => Self::AmberNight,
            Self::AmberNight => Self::LightCrisp,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::LightCrisp => "Ivory",
            Self::IndigoDark => "Dark",
            Self::OledBlack => "OLED",
            Self::AmberNight => "Amber",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LightCrisp => "Warm Ivory Light",
            Self::IndigoDark => "Indigo Night Dark",
            Self::OledBlack => "OLED Pure Black",
            Self::AmberNight => "Amber Evening Care",
        }
    }

    pub const fn palette(self) -> ThemePalette {
        match self {
            Self::LightCrisp => ThemePalette {
                base0: 0xFFF7_F4EC,         // Warm linen-ivory consumer canvas
                base1: 0xFFFF_FFFF,         // Pure elevated card surface
                surface_alt: 0xFFEC_E8DE,   // Soft warm stone surface
                shadow_lip: 0xFFE1_DCD0,    // Whisper 2px elevation lip
                border_subtle: 0xFFE5_E0D5, // Quiet hairline divider
                border_focus: 0xFF1B_34A2,  // Deep cobalt active/focus
                accent: 0xFF28_44C4,        // Primary brand cobalt-indigo
                accent_soft: 0xFFE7_EDFD,   // Delicate cobalt mist wash
                saffron: 0xFFC4_6E1C,       // Restrained burnished ochre-saffron
                saffron_soft: 0xFFFA_F0E2,  // Soft parchment-amber tint
                on_accent: 0xFFFF_FFFF,
                ok: 0xFF16_7D58,
                warn: 0xFFB8_6B0A,
                alert: 0xFFC9_3838,
                text0: 0xFF15_1824,         // Crisp ink charcoal
                text1: 0xFF5D_6273,         // Calm slate graphite secondary text
                disabled_fg: 0xFF9C_9FA8,
                disabled_bg: 0xFFE9_E5DB,
                status_bar_bg: 0xFFF7_F4EC, // Seamless top canvas blend
                nav_bar_bg: 0xFFF7_F4EC,    // Seamless bottom gesture zone
                wallpaper_arc: 0xFFEF_EBE1, // Subtle architectural warm paper tone
            },
            Self::IndigoDark => ThemePalette {
                base0: 0xFF0F_1118,         // Refined deep navy-charcoal
                base1: 0xFF1A_1D28,         // Tonal lifted surface (not crude invert)
                surface_alt: 0xFF23_2736,   // Subtle secondary card
                shadow_lip: 0xFF0A_0C11,    // Crisp dark lip
                border_subtle: 0xFF2A_2F40, // Quiet slate hairline
                border_focus: 0xFF8C_7EFF,
                accent: APPENDIX_ACCENT,    // #7C6CFF luminous indigo
                accent_soft: 0xFF26_2247,   // Deep violet wash
                saffron: 0xFFF2_A33A,       // Warm evening saffron
                saffron_soft: 0xFF33_2615,
                on_accent: 0xFFFF_FFFF,
                ok: APPENDIX_OK,
                warn: 0xFFF2_B84B,
                alert: APPENDIX_ALERT,
                text0: APPENDIX_TEXT_0,
                text1: APPENDIX_TEXT_1,
                disabled_fg: 0xFF64_697A,
                disabled_bg: 0xFF15_1822,
                status_bar_bg: 0xFF0F_1118,
                nav_bar_bg: 0xFF0F_1118,
                wallpaper_arc: 0xFF16_1924,
            },
            Self::OledBlack => ThemePalette {
                base0: 0xFF00_0000,
                base1: 0xFF12_141C,
                surface_alt: 0xFF1A_1E2A,
                shadow_lip: 0xFF08_090D,
                border_subtle: 0xFF25_2A38,
                border_focus: 0xFF8F_82FF,
                accent: 0xFF85_77FF,
                accent_soft: 0xFF21_1D40,
                saffron: 0xFFF5_AA42,
                saffron_soft: 0xFF2D_2112,
                on_accent: 0xFFFF_FFFF,
                ok: 0xFF4C_D9A6,
                warn: 0xFFFF_C857,
                alert: 0xFFFF_7575,
                text0: 0xFFFF_FFFF,
                text1: 0xFFA6_ACBE,
                disabled_fg: 0xFF5D_6272,
                disabled_bg: 0xFF0B_0D12,
                status_bar_bg: 0xFF00_0000,
                nav_bar_bg: 0xFF00_0000,
                wallpaper_arc: 0xFF0D_0F16,
            },
            Self::AmberNight => ThemePalette {
                base0: 0xFF14_110C,
                base1: 0xFF20_1B14,
                surface_alt: 0xFF2A_231A,
                shadow_lip: 0xFF0D_0A07,
                border_subtle: 0xFF3E_3427,
                border_focus: 0xFFFF_B02E,
                accent: 0xFFE8_9A24,
                accent_soft: 0xFF3A_2A14,
                saffron: 0xFFFF_B84D,
                saffron_soft: 0xFF36_2712,
                on_accent: 0xFF14_110C,
                ok: 0xFF66_DF9A,
                warn: 0xFFFF_C966,
                alert: 0xFFFF_7766,
                text0: 0xFFFF_F3DE,
                text1: 0xFFD2_BE98,
                disabled_fg: 0xFF7C_6E58,
                disabled_bg: 0xFF19_150F,
                status_bar_bg: 0xFF14_110C,
                nav_bar_bg: 0xFF14_110C,
                wallpaper_arc: 0xFF1C_1710,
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
    pub saffron: u32,
    pub saffron_soft: u32,
    pub on_accent: u32,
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

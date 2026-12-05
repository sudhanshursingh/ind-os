//! Ind OS Official Five-Act Boot Animation State Machine ("Project: From Zero to Infinity")
//!
//! Aligns userspace UX state modeling with the kernel's permanent boot identity (`kernel/src/ui/boot_animation.rs`):
//! - INV-ANIM-001: Deterministic Five-Act timeline totaling 4,800 ms (~30 FPS target cadence)
//! - INV-ANIM-002: Zero dynamic heap allocation in rendering / state evaluation
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in userspace

pub const TOTAL_BOOT_DURATION_MS: u32 = 4800;
pub const ACT1_ZERO_END_MS: u32 = 700;
pub const ACT2_AWAKENING_END_MS: u32 = 1450;
pub const ACT3_CREATION_END_MS: u32 = 3050;
pub const ACT4_INFINITY_END_MS: u32 = 3900;
pub const ACT5_ARRIVAL_END_MS: u32 = 4800;

pub const COLOR_BOOT_BG: u32 = 0xFF08_0D1A;
pub const COLOR_BRAND_CYAN: u32 = 0xFF22_D3EE;
pub const COLOR_BRAND_BLUE: u32 = 0xFF25_63EB;
pub const COLOR_BRAND_TEAL: u32 = 0xFF10_B981;
pub const COLOR_BRAND_ORANGE: u32 = 0xFFF9_7316;
pub const COLOR_BRAND_GOLD: u32 = 0xFFFB_BF24;
pub const COLOR_WORDMARK_WHITE: u32 = 0xFFFF_FFFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootAct {
    ZeroOrigin,        // 0.00s -> 0.70s
    Awakening,         // 0.70s -> 1.45s
    Creation,          // 1.45s -> 3.05s
    InfinityExpansion, // 3.05s -> 3.90s
    Arrival,           // 3.90s -> 4.80s
    Complete,          // >= 4.80s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroOriginTransform {
    pub dot_cx: i32,
    pub dot_cy: i32,
    pub dot_radius_half_px: u32,
    pub reveal_permille: u32,
    pub pulse_permille: u32,
    pub wordmark_alpha_permille: u32,
}

pub struct BootAnimationEngine {
    current_time_ms: u32,
}

impl BootAnimationEngine {
    pub const fn new() -> Self {
        Self { current_time_ms: 0 }
    }

    pub fn set_time(&mut self, ms: u32) {
        self.current_time_ms = ms;
    }

    pub const fn current_act(&self) -> BootAct {
        if self.current_time_ms < ACT1_ZERO_END_MS {
            BootAct::ZeroOrigin
        } else if self.current_time_ms < ACT2_AWAKENING_END_MS {
            BootAct::Awakening
        } else if self.current_time_ms < ACT3_CREATION_END_MS {
            BootAct::Creation
        } else if self.current_time_ms < ACT4_INFINITY_END_MS {
            BootAct::InfinityExpansion
        } else if self.current_time_ms < ACT5_ARRIVAL_END_MS {
            BootAct::Arrival
        } else {
            BootAct::Complete
        }
    }

    /// Computes normalized progress `[0..1000]` (permille) within the active boot act.
    pub const fn act_progress_permille(&self) -> u32 {
        match self.current_act() {
            BootAct::ZeroOrigin => (self.current_time_ms * 1000) / ACT1_ZERO_END_MS,
            BootAct::Awakening => {
                ((self.current_time_ms - ACT1_ZERO_END_MS) * 1000)
                    / (ACT2_AWAKENING_END_MS - ACT1_ZERO_END_MS)
            }
            BootAct::Creation => {
                ((self.current_time_ms - ACT2_AWAKENING_END_MS) * 1000)
                    / (ACT3_CREATION_END_MS - ACT2_AWAKENING_END_MS)
            }
            BootAct::InfinityExpansion => {
                ((self.current_time_ms - ACT3_CREATION_END_MS) * 1000)
                    / (ACT4_INFINITY_END_MS - ACT3_CREATION_END_MS)
            }
            BootAct::Arrival => {
                ((self.current_time_ms - ACT4_INFINITY_END_MS) * 1000)
                    / (ACT5_ARRIVAL_END_MS - ACT4_INFINITY_END_MS)
            }
            BootAct::Complete => 1000,
        }
    }

    /// Computes logo origin-dot coordinates (`1080x2460` layout), stroke reveal, highlight pulse,
    /// and `"Ind OS"` wordmark alpha at the current timestamp.
    pub const fn state_transform(&self) -> ZeroOriginTransform {
        // Logo centered on 1080x2460: origin (300, 950), 'i' dot anchor at (400, 1023)
        const DOT_TARGET_X: i32 = 400;
        const DOT_TARGET_Y: i32 = 1023;
        let p = self.act_progress_permille();
        match self.current_act() {
            BootAct::ZeroOrigin => ZeroOriginTransform {
                dot_cx: 540,
                dot_cy: 1230,
                dot_radius_half_px: 26 + ((p * 6) / 1000),
                reveal_permille: 0,
                pulse_permille: 0,
                wordmark_alpha_permille: 0,
            },
            BootAct::Awakening => {
                let move_p = if p >= 733 { 1000 } else { (p * 1000) / 733 };
                let cx = 540 - (((540 - DOT_TARGET_X) * move_p as i32) / 1000);
                let cy = 1230 - (((1230 - DOT_TARGET_Y) * move_p as i32) / 1000);
                let r_half = 32 + ((61 * move_p) / 1000); // 16.0px -> 46.5px
                ZeroOriginTransform {
                    dot_cx: cx,
                    dot_cy: cy,
                    dot_radius_half_px: r_half,
                    reveal_permille: 0,
                    pulse_permille: 0,
                    wordmark_alpha_permille: 0,
                }
            }
            BootAct::Creation => ZeroOriginTransform {
                dot_cx: DOT_TARGET_X,
                dot_cy: DOT_TARGET_Y,
                dot_radius_half_px: 93,
                reveal_permille: p,
                pulse_permille: 0,
                wordmark_alpha_permille: 0,
            },
            BootAct::InfinityExpansion => ZeroOriginTransform {
                dot_cx: DOT_TARGET_X,
                dot_cy: DOT_TARGET_Y,
                dot_radius_half_px: 93,
                reveal_permille: 1000,
                pulse_permille: p,
                wordmark_alpha_permille: 0,
            },
            BootAct::Arrival => {
                let wm = if p >= 420 { 1000 } else { (p * 1000) / 420 };
                ZeroOriginTransform {
                    dot_cx: DOT_TARGET_X,
                    dot_cy: DOT_TARGET_Y,
                    dot_radius_half_px: 93,
                    reveal_permille: 1000,
                    pulse_permille: 0,
                    wordmark_alpha_permille: wm,
                }
            }
            BootAct::Complete => ZeroOriginTransform {
                dot_cx: DOT_TARGET_X,
                dot_cy: DOT_TARGET_Y,
                dot_radius_half_px: 93,
                reveal_permille: 1000,
                pulse_permille: 0,
                wordmark_alpha_permille: 1000,
            },
        }
    }

    pub const fn is_complete(&self) -> bool {
        self.current_time_ms >= TOTAL_BOOT_DURATION_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_act_state_progression() {
        let mut eng = BootAnimationEngine::new();
        assert_eq!(eng.current_act(), BootAct::ZeroOrigin);
        assert_eq!(eng.state_transform().dot_cx, 540);
        assert_eq!(eng.state_transform().dot_cy, 1230);

        eng.set_time(1250);
        assert_eq!(eng.current_act(), BootAct::Awakening);
        assert_eq!(eng.state_transform().dot_cx, 400);
        assert_eq!(eng.state_transform().dot_cy, 1023);
        assert_eq!(eng.state_transform().wordmark_alpha_permille, 0);

        eng.set_time(2250);
        assert_eq!(eng.current_act(), BootAct::Creation);
        assert_eq!(eng.state_transform().reveal_permille, 500);

        eng.set_time(3475);
        assert_eq!(eng.current_act(), BootAct::InfinityExpansion);
        assert_eq!(eng.state_transform().pulse_permille, 500);

        eng.set_time(4300);
        assert_eq!(eng.current_act(), BootAct::Arrival);
        assert_eq!(eng.state_transform().wordmark_alpha_permille, 1000);

        eng.set_time(4800);
        assert!(eng.is_complete());
        assert_eq!(eng.current_act(), BootAct::Complete);
    }
}

//! Ind OS Five-Act Cold Boot Animation Engine ("Project: From Zero to Infinity")
//!
//! Zero-heap, zero-`unsafe`, deterministic 30 FPS framebuffer animation engine:
//! - Act 1 (0..700 ms): Zero — dark #080D1A field with centered circular cyan-blue dot
//! - Act 2 (700..1450 ms): Awakening — smooth upward travel with light trail to 'i' dot anchor + pause
//! - Act 3 (1450..3050 ms): Creation — continuous parametric stroke reveal of the unified ribbon
//! - Act 4 (3050..3900 ms): Infinity — subtle traveling highlight pulse across the completed ribbon
//! - Act 5 (3900..4800 ms): Arrival — crisp white "Ind OS" wordmark fade-in & clean hold before Shell

use crate::ui::components::{mix_rgb, PixelSurface};
use crate::ui::logo::{
    draw_indos_logo_native, draw_indos_wordmark, BRAND_BG_BOOT, BRAND_BLUE, BRAND_CYAN,
    BRAND_WORDMARK_WHITE,
};
use crate::ui::logo_data::{
    LOGO_DOT_CX, LOGO_DOT_CY, LOGO_HEIGHT, LOGO_WIDTH, WORDMARK_HEIGHT, WORDMARK_WIDTH,
};

pub const TOTAL_BOOT_ANIM_MS: u32 = 4800;
pub const ACT1_ZERO_END_MS: u32 = 700;
pub const ACT2_AWAKENING_END_MS: u32 = 1450;
pub const ACT3_CREATION_END_MS: u32 = 3050;
pub const ACT4_INFINITY_END_MS: u32 = 3900;
pub const ACT5_ARRIVAL_END_MS: u32 = 4800;
pub const BOOT_FRAME_INTERVAL_MS: u32 = 33; // ~30 FPS

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootAct {
    ZeroOrigin,        // 0..700 ms
    Awakening,         // 700..1450 ms
    Creation,          // 1450..3050 ms
    InfinityExpansion, // 3050..3900 ms
    Arrival,           // 3900..4800 ms
    Complete,          // >= 4800 ms
}

impl BootAct {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ZeroOrigin => "ACT 1: ZERO — THE BEGINNING",
            Self::Awakening => "ACT 2: THE AWAKENING",
            Self::Creation => "ACT 3: THE CREATION",
            Self::InfinityExpansion => "ACT 4: INFINITY — THE EXPANSION",
            Self::Arrival => "ACT 5: THE ARRIVAL",
            Self::Complete => "BOOT COMPLETE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DotKeyframe {
    pub cx: usize,
    pub cy: usize,
    pub radius_half_px: usize, // e.g. 24 = 12.0 px, 93 = 46.5 px
    pub opacity_permille: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct BootAnimationState {
    pub elapsed_ms: u32,
    pub settled_logo_drawn: bool,
    pub act2_cleared: bool,
}

impl BootAnimationState {
    pub const fn new() -> Self {
        Self {
            elapsed_ms: 0,
            settled_logo_drawn: false,
            act2_cleared: false,
        }
    }

    pub fn set_elapsed(&mut self, ms: u32) {
        self.elapsed_ms = ms;
    }

    pub const fn act(&self) -> BootAct {
        if self.elapsed_ms < ACT1_ZERO_END_MS {
            BootAct::ZeroOrigin
        } else if self.elapsed_ms < ACT2_AWAKENING_END_MS {
            BootAct::Awakening
        } else if self.elapsed_ms < ACT3_CREATION_END_MS {
            BootAct::Creation
        } else if self.elapsed_ms < ACT4_INFINITY_END_MS {
            BootAct::InfinityExpansion
        } else if self.elapsed_ms < ACT5_ARRIVAL_END_MS {
            BootAct::Arrival
        } else {
            BootAct::Complete
        }
    }

    pub const fn is_complete(&self) -> bool {
        self.elapsed_ms >= TOTAL_BOOT_ANIM_MS
    }

    /// Normalized `[0..1000]` progress within the current act.
    pub const fn act_progress_permille(&self) -> u32 {
        match self.act() {
            BootAct::ZeroOrigin => (self.elapsed_ms * 1000) / ACT1_ZERO_END_MS,
            BootAct::Awakening => {
                ((self.elapsed_ms - ACT1_ZERO_END_MS) * 1000)
                    / (ACT2_AWAKENING_END_MS - ACT1_ZERO_END_MS)
            }
            BootAct::Creation => {
                ((self.elapsed_ms - ACT2_AWAKENING_END_MS) * 1000)
                    / (ACT3_CREATION_END_MS - ACT2_AWAKENING_END_MS)
            }
            BootAct::InfinityExpansion => {
                ((self.elapsed_ms - ACT3_CREATION_END_MS) * 1000)
                    / (ACT4_INFINITY_END_MS - ACT3_CREATION_END_MS)
            }
            BootAct::Arrival => {
                ((self.elapsed_ms - ACT4_INFINITY_END_MS) * 1000)
                    / (ACT5_ARRIVAL_END_MS - ACT4_INFINITY_END_MS)
            }
            BootAct::Complete => 1000,
        }
    }

    /// Computes exact eased dot keyframe on a `w x h` display panel.
    pub fn dot_keyframe(&self, w: usize, h: usize) -> DotKeyframe {
        let logo_ox = w.saturating_sub(LOGO_WIDTH) / 2;
        let logo_oy = logo_origin_y(h);
        let start_x = w / 2;
        let start_y = h / 2;
        let end_x = logo_ox + LOGO_DOT_CX;
        let end_y = logo_oy + LOGO_DOT_CY;

        match self.act() {
            BootAct::ZeroOrigin => {
                let p = self.act_progress_permille();
                let op = if p < 320 { (p * 1000) / 320 } else { 1000 };
                DotKeyframe {
                    cx: start_x,
                    cy: start_y,
                    radius_half_px: 26, // 13.0 px
                    opacity_permille: op,
                }
            }
            BootAct::Awakening => {
                // Travel during first 73% (550 ms), pause intentionally for final 27% (200 ms)
                let p = self.act_progress_permille();
                let move_p = if p >= 733 { 1000 } else { (p * 1000) / 733 };
                let eased = ease_in_out_cubic_permille(move_p);
                let cx = interp_usize(start_x, end_x, eased);
                let cy = interp_usize(start_y, end_y, eased);
                let r_half = interp_usize(26, 93, eased); // 13.0 px -> 46.5 px
                DotKeyframe {
                    cx,
                    cy,
                    radius_half_px: r_half,
                    opacity_permille: 1000,
                }
            }
            _ => DotKeyframe {
                cx: end_x,
                cy: end_y,
                radius_half_px: 93,
                opacity_permille: 1000,
            },
        }
    }
}

#[inline]
pub const fn logo_origin_y(h: usize) -> usize {
    // Place the 380px logo + 64px wordmark cleanly centered slightly above optical center
    h.saturating_sub(LOGO_HEIGHT + 110) / 2
}

/// Smooth integer cubic ease-in-out `[0..1000] -> [0..1000]`.
#[inline]
pub const fn ease_in_out_cubic_permille(t: u32) -> u32 {
    let tc = if t > 1000 { 1000 } else { t } as u64;
    if tc < 500 {
        ((4 * tc * tc * tc) / 1_000_000) as u32
    } else {
        let f = 1000 - tc;
        (1000 - ((4 * f * f * f) / 1_000_000)) as u32
    }
}

/// Smooth integer ease-out cubic `[0..1000] -> [0..1000]`.
#[inline]
pub const fn ease_out_cubic_permille(t: u32) -> u32 {
    let tc = if t > 1000 { 1000 } else { t } as u64;
    let inv = 1000 - tc;
    (1000 - ((inv * inv * inv) / 1_000_000)) as u32
}

#[inline]
const fn interp_usize(a: usize, b: usize, t_permille: u32) -> usize {
    if b >= a {
        a + ((b - a) * t_permille as usize) / 1000
    } else {
        a - ((a - b) * t_permille as usize) / 1000
    }
}

/// Integer square root for exact subpixel circle AA without floating-point unit dependency.
#[inline]
const fn isqrt_u64(n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut y = (x + 1) >> 1;
    while y < x {
        x = y;
        y = (x + n / x) >> 1;
    }
    x
}

/// Single-pass anti-aliased glowing cyan-blue Zero dot + optional trailing points inside dirty rect.
fn render_dot_region<S: PixelSurface + ?Sized>(
    surf: &mut S,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
    dots: &[DotKeyframe],
) {
    let sw = surf.width();
    let sh = surf.height();
    if rx >= sw || ry >= sh || rw == 0 || rh == 0 {
        return;
    }
    let draw_w = rw.min(sw - rx).min(560);
    let draw_h = rh.min(sh - ry);
    let mut row_buf = [BRAND_BG_BOOT; 560];

    for dy in 0..draw_h {
        let py = ry + dy;
        row_buf[..draw_w].fill(BRAND_BG_BOOT);
        for dx in 0..draw_w {
            let px = rx + dx;
            let mut accum = BRAND_BG_BOOT;

            for (idx, d) in dots.iter().enumerate() {
                if d.opacity_permille == 0 {
                    continue;
                }
                let dist_x = (px as isize - d.cx as isize).abs() as u64;
                let dist_y = (py as isize - d.cy as isize).abs() as u64;
                let r_core = (d.radius_half_px as u64) / 2;
                let halo_pad = if idx + 1 == dots.len() { 14 } else { 6 };
                let r_halo = r_core + halo_pad;
                if dist_x > r_halo + 1 || dist_y > r_halo + 1 {
                    continue;
                }
                let dist_sq_4 = (dist_x * dist_x + dist_y * dist_y) * 4;
                let r_h_sq_4 = r_halo * r_halo * 4;
                if dist_sq_4 >= r_h_sq_4 {
                    continue;
                }
                let dist_half = isqrt_u64(dist_sq_4); // distance in 0.5px units
                let r_half = d.radius_half_px as u64;
                let col_t = (dx * 255) / draw_w.max(1);
                let base_col = mix_rgb(BRAND_BLUE, BRAND_CYAN, (col_t as u32).min(255));

                let alpha = if dist_half <= r_half.saturating_sub(1) {
                    // Subtle internal radial cyan->blue gradient matching official dot
                    let inner_col = mix_rgb(
                        0xFF67_E8F9,
                        BRAND_BLUE,
                        (((px + r_core as usize).saturating_sub(d.cx)) * 255
                            / (r_core as usize * 2).max(1)) as u32,
                    );
                    let a = (255 * d.opacity_permille) / 1000;
                    accum = if a >= 253 {
                        inner_col
                    } else {
                        mix_rgb(inner_col, accum, a)
                    };
                    continue;
                } else if dist_half <= r_half + 1 {
                    // Anti-aliased boundary rim
                    let frac = r_half + 2 - dist_half;
                    ((frac * 120) * d.opacity_permille as u64) / 1000
                } else {
                    // Soft subtle halo around dot
                    let rem = (r_halo * 2).saturating_sub(dist_half);
                    let span = (halo_pad * 2).max(1);
                    let glow = (rem * rem * 68) / (span * span);
                    (glow * d.opacity_permille as u64) / 1000
                };
                if alpha > 0 {
                    accum = mix_rgb(base_col, accum, (alpha as u32).min(255));
                }
            }
            row_buf[dx] = accum;
        }
        surf.blit_row(rx, py, &row_buf[..draw_w]);
    }
}

/// Immediately paints the Act 1 initial state (`#080D1A` + centered Zero dot) for early boot.
pub fn render_early_zero_splash<S: PixelSurface + ?Sized>(surf: &mut S) {
    let w = surf.width();
    let h = surf.height();
    surf.fill_rect(0, 0, w, h, BRAND_BG_BOOT);
    let dot = DotKeyframe {
        cx: w / 2,
        cy: h / 2,
        radius_half_px: 26,
        opacity_permille: 1000,
    };
    let rx = dot.cx.saturating_sub(40);
    let ry = dot.cy.saturating_sub(40);
    render_dot_region(surf, rx, ry, 80, 80, &[dot]);
}

/// Renders one frame of the Five-Act boot animation with bounded dirty-region updates.
pub fn render_boot_frame<S: PixelSurface + ?Sized>(
    surf: &mut S,
    state: &mut BootAnimationState,
    full_clear: bool,
) {
    let w = surf.width();
    let h = surf.height();
    let logo_ox = w.saturating_sub(LOGO_WIDTH) / 2;
    let logo_oy = logo_origin_y(h);

    if full_clear {
        surf.fill_rect(0, 0, w, h, BRAND_BG_BOOT);
        state.settled_logo_drawn = false;
        state.act2_cleared = false;
    }

    match state.act() {
        BootAct::ZeroOrigin => {
            let dot = state.dot_keyframe(w, h);
            let rx = dot.cx.saturating_sub(42);
            let ry = dot.cy.saturating_sub(42);
            render_dot_region(surf, rx, ry, 84, 84, &[dot]);
        }
        BootAct::Awakening => {
            let p = state.act_progress_permille();
            let move_p = if p >= 733 { 1000 } else { (p * 1000) / 733 };
            let start_x = w / 2;
            let start_y = h / 2;
            let end_x = logo_ox + LOGO_DOT_CX;
            let end_y = logo_oy + LOGO_DOT_CY;

            // Compute subtle fading light trail behind moving dot
            let mut dots = [DotKeyframe {
                cx: start_x,
                cy: start_y,
                radius_half_px: 14,
                opacity_permille: 0,
            }; 7];
            let trail_fade = if p > 733 {
                1000u32.saturating_sub(((p - 733) * 1000) / 140)
            } else {
                1000
            };
            for i in 0..6 {
                let lag = (6 - i) as u32 * 45;
                let tp = move_p.saturating_sub(lag);
                let te = ease_in_out_cubic_permille(tp);
                let op = ((i as u32 + 1) * 55 * trail_fade) / 1000;
                dots[i] = DotKeyframe {
                    cx: interp_usize(start_x, end_x, te),
                    cy: interp_usize(start_y, end_y, te),
                    radius_half_px: 12 + i * 5,
                    opacity_permille: op,
                };
            }
            dots[6] = state.dot_keyframe(w, h);

            let min_x = start_x.min(end_x).saturating_sub(70);
            let max_x = start_x.max(end_x).saturating_add(70).min(w);
            let min_y = start_y.min(end_y).saturating_sub(70);
            let max_y = start_y.max(end_y).saturating_add(70).min(h);
            render_dot_region(surf, min_x, min_y, max_x - min_x, max_y - min_y, &dots);
        }
        BootAct::Creation => {
            if !state.act2_cleared {
                // Ensure any residual Act 2 trail below the dot anchor is cleanly cleared once
                let start_y = h / 2;
                let clear_y0 = logo_oy + LOGO_HEIGHT / 2;
                let clear_y1 = (start_y + 70).min(h);
                if clear_y1 > clear_y0 {
                    let min_x = (w / 2).min(logo_ox).saturating_sub(70);
                    let max_x = (w / 2).max(logo_ox + LOGO_WIDTH).saturating_add(70).min(w);
                    surf.fill_rect(min_x, clear_y0, max_x - min_x, clear_y1 - clear_y0, BRAND_BG_BOOT);
                }
                state.act2_cleared = true;
            }
            let p = ease_out_cubic_permille(state.act_progress_permille());
            let reveal_step = (p * 272) / 1000;
            draw_indos_logo_native(
                surf,
                logo_ox,
                logo_oy,
                BRAND_BG_BOOT,
                1000,
                Some(reveal_step),
                None,
                None,
            );
        }
        BootAct::InfinityExpansion => {
            let p = ease_in_out_cubic_permille(state.act_progress_permille());
            let pulse_center = ((p * 256) / 1000) as i32;
            draw_indos_logo_native(
                surf,
                logo_ox,
                logo_oy,
                BRAND_BG_BOOT,
                1000,
                None,
                Some(pulse_center),
                None,
            );
        }
        BootAct::Arrival | BootAct::Complete => {
            if !state.settled_logo_drawn {
                draw_indos_logo_native(surf, logo_ox, logo_oy, BRAND_BG_BOOT, 1000, None, None, None);
                state.settled_logo_drawn = true;
            }
            let p = if state.act() == BootAct::Complete {
                1000
            } else {
                let ap = state.act_progress_permille();
                if ap >= 420 {
                    1000
                } else {
                    ease_out_cubic_permille((ap * 1000) / 420)
                }
            };
            let wm_y = logo_oy + LOGO_HEIGHT + 28;
            let cx = w / 2;
            if cx >= WORDMARK_WIDTH / 2 && wm_y + WORDMARK_HEIGHT <= h {
                draw_indos_wordmark(surf, cx, wm_y, BRAND_WORDMARK_WHITE, BRAND_BG_BOOT, p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROI_X0: usize = 290;
    const ROI_W: usize = 500;
    const WM_ROI_Y0: usize = 1360;
    const WM_ROI_H: usize = 120;
    const DOT_ROI_X0: usize = 490;
    const DOT_ROI_Y0: usize = 1180;
    const DOT_ROI_SIZE: usize = 100;

    struct BoundsTrackingSurface {
        w: usize,
        h: usize,
        oob: usize,
        center_pixels: [u32; DOT_ROI_SIZE * DOT_ROI_SIZE],
        wm_pixels: [u32; ROI_W * WM_ROI_H],
    }

    impl PixelSurface for BoundsTrackingSurface {
        fn width(&self) -> usize {
            self.w
        }
        fn height(&self) -> usize {
            self.h
        }
        fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
            if x >= self.w || y >= self.h || x.saturating_add(w) > self.w || y.saturating_add(h) > self.h {
                self.oob += 1;
                return;
            }
            let x1 = x + w;
            let y1 = y + h;
            let cx0 = x.max(DOT_ROI_X0);
            let cx1 = x1.min(DOT_ROI_X0 + DOT_ROI_SIZE);
            let cy0 = y.max(DOT_ROI_Y0);
            let cy1 = y1.min(DOT_ROI_Y0 + DOT_ROI_SIZE);
            if cx0 < cx1 && cy0 < cy1 {
                for r in cy0..cy1 {
                    let off = (r - DOT_ROI_Y0) * DOT_ROI_SIZE + (cx0 - DOT_ROI_X0);
                    self.center_pixels[off..off + (cx1 - cx0)].fill(color);
                }
            }
            let wx0 = x.max(ROI_X0);
            let wx1 = x1.min(ROI_X0 + ROI_W);
            let wy0 = y.max(WM_ROI_Y0);
            let wy1 = y1.min(WM_ROI_Y0 + WM_ROI_H);
            if wx0 < wx1 && wy0 < wy1 {
                for r in wy0..wy1 {
                    let off = (r - WM_ROI_Y0) * ROI_W + (wx0 - ROI_X0);
                    self.wm_pixels[off..off + (wx1 - wx0)].fill(color);
                }
            }
        }
        fn blit_row(&mut self, x: usize, y: usize, row: &[u32]) {
            if y >= self.h || x.saturating_add(row.len()) > self.w {
                self.oob += 1;
                return;
            }
            let x1 = x + row.len();
            if y >= DOT_ROI_Y0 && y < DOT_ROI_Y0 + DOT_ROI_SIZE {
                let cx0 = x.max(DOT_ROI_X0);
                let cx1 = x1.min(DOT_ROI_X0 + DOT_ROI_SIZE);
                if cx0 < cx1 {
                    let dst = (y - DOT_ROI_Y0) * DOT_ROI_SIZE + (cx0 - DOT_ROI_X0);
                    self.center_pixels[dst..dst + (cx1 - cx0)]
                        .copy_from_slice(&row[(cx0 - x)..(cx1 - x)]);
                }
            }
            if y >= WM_ROI_Y0 && y < WM_ROI_Y0 + WM_ROI_H {
                let wx0 = x.max(ROI_X0);
                let wx1 = x1.min(ROI_X0 + ROI_W);
                if wx0 < wx1 {
                    let dst = (y - WM_ROI_Y0) * ROI_W + (wx0 - ROI_X0);
                    self.wm_pixels[dst..dst + (wx1 - wx0)]
                        .copy_from_slice(&row[(wx0 - x)..(wx1 - x)]);
                }
            }
        }
        fn draw_char(&mut self, _x: usize, _y: usize, _c: u8, _color: u32, _scale: usize) {}
    }

    #[test]
    fn five_acts_timeline_and_bounds_on_1080x2460() {
        let mut s = BoundsTrackingSurface {
            w: 1080,
            h: 2460,
            oob: 0,
            center_pixels: [0u32; DOT_ROI_SIZE * DOT_ROI_SIZE],
            wm_pixels: [0u32; ROI_W * WM_ROI_H],
        };
        let mut anim = BootAnimationState::new();
        for &(ms, expected) in &[
            (0u32, BootAct::ZeroOrigin),
            (350, BootAct::ZeroOrigin),
            (699, BootAct::ZeroOrigin),
            (700, BootAct::Awakening),
            (1449, BootAct::Awakening),
            (1450, BootAct::Creation),
            (3049, BootAct::Creation),
            (3050, BootAct::InfinityExpansion),
            (3899, BootAct::InfinityExpansion),
            (3900, BootAct::Arrival),
            (4799, BootAct::Arrival),
            (4800, BootAct::Complete),
        ] {
            anim.set_elapsed(ms);
            assert_eq!(anim.act(), expected);
            render_boot_frame(&mut s, &mut anim, ms == 0);
            assert_eq!(s.oob, 0, "OOB write at {} ms", ms);
            if ms == 350 {
                let dot_lit = s
                    .center_pixels
                    .iter()
                    .filter(|&&p| p != BRAND_BG_BOOT)
                    .count();
                assert!(dot_lit > 100, "Act 1 Zero dot missing: {}", dot_lit);
            }
        }
        assert!(anim.is_complete());
        let wm_y = logo_origin_y(2460) + LOGO_HEIGHT + 28;
        assert!(wm_y >= WM_ROI_Y0 && wm_y + WORDMARK_HEIGHT <= WM_ROI_Y0 + WM_ROI_H);
        let row0 = wm_y - WM_ROI_Y0;
        let row1 = row0 + WORDMARK_HEIGHT;
        let wm_lit = s.wm_pixels[row0 * ROI_W..row1 * ROI_W]
            .iter()
            .filter(|&&p| p != BRAND_BG_BOOT)
            .count();
        assert!(wm_lit > 1200, "wordmark not drawn on 1080x2460: {}", wm_lit);
    }
}

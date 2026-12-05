//! Official Ind OS Symbol & Wordmark Renderer (`From Zero to Infinity`)
//!
//! Renders the single authoritative 480x380 official logo geometry across all Ind OS
//! surfaces (Boot Screen, Status Bar, About Ind OS, App Launcher, Settings, Lock Screen)
//! in full-color or flat monochrome, with zero heap allocation and zero `unsafe` code.

use crate::ui::components::{mix_rgb, PixelSurface};
use crate::ui::logo_data::{
    LOGO_HEIGHT, LOGO_PIXELS_META, LOGO_PIXELS_RGBA, LOGO_ROW_SPAN_BOUNDS, LOGO_SPANS, LOGO_WIDTH,
    WORDMARK_ALPHA, WORDMARK_HEIGHT, WORDMARK_SPANS, WORDMARK_WIDTH,
};

pub const BRAND_BG_BOOT: u32 = 0xFF08_0D1A;
pub const BRAND_WORDMARK_WHITE: u32 = 0xFFFF_FFFF;
pub const BRAND_CYAN: u32 = 0xFF22_D3EE;
pub const BRAND_BLUE: u32 = 0xFF25_63EB;
pub const BRAND_TEAL: u32 = 0xFF10_B981;
pub const BRAND_ORANGE: u32 = 0xFFF9_7316;
pub const BRAND_GOLD: u32 = 0xFFFB_BF24;

#[inline]
pub const fn lerp_u32(a: u32, b: u32, t: u32, max_t: u32) -> u32 {
    if max_t == 0 {
        return b;
    }
    let tc = if t > max_t { max_t } else { t };
    a + ((b.saturating_sub(a)) * tc) / max_t
}

#[inline]
const fn boost_rgb(rgb: u32, boost_255: u32, highlight_rgb: u32) -> u32 {
    if boost_255 == 0 {
        return rgb;
    }
    mix_rgb(highlight_rgb, rgb, boost_255)
}

/// Samples the official 480x380 logo at `(sx, sy)` (`O(<= 4)` span lookup).
/// Returns `(argb, arc_t, mono_keep_factor_0_to_3)`.
#[inline]
fn sample_logo_pixel(sx: usize, sy: usize) -> (u32, u8, u8) {
    if sx >= LOGO_WIDTH || sy >= LOGO_HEIGHT {
        return (0, 0, 0);
    }
    let (s0, s1) = LOGO_ROW_SPAN_BOUNDS[sy];
    let mut idx = s0 as usize;
    let end = s1 as usize;
    while idx < end {
        let sp = LOGO_SPANS[idx];
        let x0 = sp.x as usize;
        let len = sp.len as usize;
        if sx >= x0 && sx < x0 + len {
            let p_idx = sp.offset as usize + (sx - x0);
            let meta = LOGO_PIXELS_META[p_idx];
            let arc_t = meta & 0x3F;
            let mono_keep = (meta >> 6) & 0x03;
            return (LOGO_PIXELS_RGBA[p_idx], arc_t, mono_keep);
        }
        if sx < x0 {
            break;
        }
        idx += 1;
    }
    (0, 0, 0)
}

/// Renders the full 480x380 official Ind OS symbol onto `surf` at `(ox, oy)` in a single pass
/// per scanline (zero flicker, zero framebuffer reads, bounded stack row buffer).
///
/// - `dot_alpha_permille`: `0..=1000` opacity multiplier for the Zero dot (`arc_t == 0`).
/// - `reveal_step`: `None` draws the complete symbol; `Some(step_256)` progressively reveals
///   the continuous ribbon (`step_256 ∈ 0..=272`, where `256` maps to `arc_t = 64` with a
///   4-arc-unit soft leading feather).
/// - `pulse_center_256`: optional Act 4 traveling highlight wave center (`0..=256`).
/// - `mono_color`: `None` for official multi-stop gradient; `Some(ink)` for flat monochrome.
pub fn draw_indos_logo_native<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ox: usize,
    oy: usize,
    bg: u32,
    dot_alpha_permille: u32,
    reveal_step: Option<u32>,
    pulse_center_256: Option<i32>,
    mono_color: Option<u32>,
) {
    let sw = surf.width();
    let sh = surf.height();
    if ox >= sw || oy >= sh {
        return;
    }
    let draw_w = LOGO_WIDTH.min(sw - ox);
    let draw_h = LOGO_HEIGHT.min(sh - oy);

    // Pre-expand row spans into a single write-only scanline row buffer
    let mut row_buf = [bg; LOGO_WIDTH];
    let mut active_rows = [false; LOGO_HEIGHT];
    for sp in LOGO_SPANS.iter() {
        let ry = sp.y as usize;
        if ry < draw_h {
            active_rows[ry] = true;
        }
    }

    for ry in 0..draw_h {
        let dy = oy + ry;
        if !active_rows[ry] {
            surf.fill_rect(ox, dy, draw_w, 1, bg);
            continue;
        }
        row_buf[..draw_w].fill(bg);
        let (s0, s1) = LOGO_ROW_SPAN_BOUNDS[ry];
        for sp_idx in (s0 as usize)..(s1 as usize) {
            let sp = LOGO_SPANS[sp_idx];
            let sx_start = sp.x as usize;
            if sx_start >= draw_w {
                continue;
            }
            let len = (sp.len as usize).min(draw_w - sx_start);
            let p_base = sp.offset as usize;
            for k in 0..len {
                let p_idx = p_base + k;
                let argb = LOGO_PIXELS_RGBA[p_idx];
                let raw_alpha = (argb >> 24) & 0xFF;
                if raw_alpha == 0 {
                    continue;
                }
                let meta = LOGO_PIXELS_META[p_idx];
                let arc_t = (meta & 0x3F) as u32;
                let mono_keep = ((meta >> 6) & 0x03) as u32;

                let mut eff_alpha = raw_alpha;
                if arc_t == 0 {
                    eff_alpha = (eff_alpha * dot_alpha_permille.min(1000)) / 1000;
                } else if let Some(rev) = reveal_step {
                    // Map arc_t (1..=63) into fixed-point * 4 (4..=252) for smooth soft-edge reveal
                    let arc_fp = arc_t * 4;
                    if rev <= arc_fp.saturating_sub(16) {
                        eff_alpha = 0;
                    } else if rev < arc_fp {
                        let diff = rev.saturating_sub(arc_fp.saturating_sub(16));
                        eff_alpha = (eff_alpha * diff) / 16;
                    }
                }
                if eff_alpha == 0 {
                    continue;
                }

                let mut fg_rgb = if let Some(ink) = mono_color {
                    eff_alpha = (eff_alpha * mono_keep) / 3;
                    if eff_alpha == 0 {
                        continue;
                    }
                    ink
                } else {
                    argb | 0xFF00_0000
                };

                if mono_color.is_none() {
                    if let Some(pc) = pulse_center_256 {
                        if arc_t > 0 {
                            let arc_256 = (arc_t as i32) * 4;
                            let dist = (arc_256 - pc).abs();
                            let half_w = 34i32;
                            if dist < half_w {
                                // Smooth quadratic bell curve peak ~76/255 (~30% luminous crest)
                                let norm = half_w - dist;
                                let boost = ((norm * norm * 80) / (half_w * half_w)) as u32;
                                fg_rgb = boost_rgb(fg_rgb, boost, 0xFFE0_F2FE);
                            }
                        }
                    }
                }

                row_buf[sx_start + k] = if eff_alpha >= 253 {
                    fg_rgb
                } else {
                    mix_rgb(fg_rgb, bg, eff_alpha)
                };
            }
        }
        surf.blit_row(ox, dy, &row_buf[..draw_w]);
    }
}

/// Scales the single authoritative official Ind OS logo cleanly into `(x, y, target_w, target_h)`
/// using 2x2 area supersampling so Status Bar (`24px`), About Ind OS (`132px`), Launcher, and
/// Settings share the exact same silhouette in color or flat monochrome.
pub fn draw_indos_logo_scaled<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    target_w: usize,
    target_h: usize,
    bg: u32,
    mono_color: Option<u32>,
) {
    let sw = surf.width();
    let sh = surf.height();
    if target_w == 0 || target_h == 0 || x >= sw || y >= sh {
        return;
    }
    if target_w == LOGO_WIDTH && target_h == LOGO_HEIGHT {
        draw_indos_logo_native(surf, x, y, bg, 1000, None, None, mono_color);
        return;
    }

    let draw_w = target_w.min(sw - x).min(LOGO_WIDTH);
    let draw_h = target_h.min(sh - y);
    let mut row_buf = [bg; LOGO_WIDTH];

    for dy in 0..draw_h {
        let sy_q0 = (dy * LOGO_HEIGHT * 4) / target_h;
        let sy0 = (sy_q0 / 4).min(LOGO_HEIGHT - 1);
        let sy1 = ((sy_q0 + 2) / 4).min(LOGO_HEIGHT - 1);

        let mut any_ink = false;
        for dx in 0..draw_w {
            let sx_q0 = (dx * LOGO_WIDTH * 4) / target_w;
            let sx0 = (sx_q0 / 4).min(LOGO_WIDTH - 1);
            let sx1 = ((sx_q0 + 2) / 4).min(LOGO_WIDTH - 1);

            let samples = [
                sample_logo_pixel(sx0, sy0),
                sample_logo_pixel(sx1, sy0),
                sample_logo_pixel(sx0, sy1),
                sample_logo_pixel(sx1, sy1),
            ];

            let mut sum_a = 0u32;
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;

            for &(argb, _arc_t, mono_keep) in samples.iter() {
                let mut a = (argb >> 24) & 0xFF;
                if mono_color.is_some() {
                    a = (a * (mono_keep as u32)) / 3;
                }
                if a > 0 {
                    sum_a += a;
                    sum_r += ((argb >> 16) & 0xFF) * a;
                    sum_g += ((argb >> 8) & 0xFF) * a;
                    sum_b += (argb & 0xFF) * a;
                }
            }

            let avg_a = sum_a / 4;
            if avg_a < 2 {
                row_buf[dx] = bg;
            } else {
                any_ink = true;
                let fg_rgb = if let Some(ink) = mono_color {
                    ink
                } else {
                    let r = (sum_r / sum_a).min(255);
                    let g = (sum_g / sum_a).min(255);
                    let b = (sum_b / sum_a).min(255);
                    0xFF00_0000 | (r << 16) | (g << 8) | b
                };
                row_buf[dx] = if avg_a >= 253 {
                    fg_rgb
                } else {
                    mix_rgb(fg_rgb, bg, avg_a)
                };
            }
        }
        if any_ink {
            surf.blit_row(x, y + dy, &row_buf[..draw_w]);
        }
    }
}

/// Renders the official `"Ind OS"` wordmark (`280x64`) centered horizontally at `cx` and `y`,
/// with `alpha_permille` (`0..=1000`) fade support and write-only contiguous row blitting.
pub fn draw_indos_wordmark<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    y: usize,
    color: u32,
    bg: u32,
    alpha_permille: u32,
) {
    let sw = surf.width();
    let sh = surf.height();
    let ox = cx.saturating_sub(WORDMARK_WIDTH / 2);
    if ox >= sw || y >= sh {
        return;
    }
    let draw_w = WORDMARK_WIDTH.min(sw - ox);
    let draw_h = WORDMARK_HEIGHT.min(sh - y);
    let a_pm = alpha_permille.min(1000);

    let mut row_buf = [bg; WORDMARK_WIDTH];
    let mut sp_idx = 0usize;

    for ry in 0..draw_h {
        let mut has_row = false;
        while sp_idx < WORDMARK_SPANS.len() && (WORDMARK_SPANS[sp_idx].y as usize) < ry {
            sp_idx += 1;
        }
        let mut cursor = sp_idx;
        if cursor < WORDMARK_SPANS.len() && (WORDMARK_SPANS[cursor].y as usize) == ry {
            has_row = true;
            row_buf[..draw_w].fill(bg);
            while cursor < WORDMARK_SPANS.len() && (WORDMARK_SPANS[cursor].y as usize) == ry {
                let sp = WORDMARK_SPANS[cursor];
                let sx = sp.x as usize;
                if sx < draw_w {
                    let len = (sp.len as usize).min(draw_w - sx);
                    let off = sp.offset as usize;
                    for k in 0..len {
                        let a = ((WORDMARK_ALPHA[off + k] as u32) * a_pm) / 1000;
                        if a > 0 {
                            row_buf[sx + k] = if a >= 253 {
                                color
                            } else {
                                mix_rgb(color, bg, a)
                            };
                        }
                    }
                }
                cursor += 1;
            }
            sp_idx = cursor;
        }
        if has_row {
            surf.blit_row(ox, y + ry, &row_buf[..draw_w]);
        } else {
            surf.fill_rect(ox, y + ry, draw_w, 1, bg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct LogoMetricsSurface {
        w: usize,
        h: usize,
        bg: u32,
        non_bg: usize,
        oob: usize,
    }

    impl LogoMetricsSurface {
        fn new(w: usize, h: usize, bg: u32) -> Self {
            Self {
                w,
                h,
                bg,
                non_bg: 0,
                oob: 0,
            }
        }
    }

    impl PixelSurface for LogoMetricsSurface {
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
            if color != self.bg {
                self.non_bg = self.non_bg.saturating_add(w.saturating_mul(h));
            }
        }
        fn blit_row(&mut self, x: usize, y: usize, row: &[u32]) {
            if y >= self.h || x.saturating_add(row.len()) > self.w {
                self.oob += 1;
                return;
            }
            for &px in row {
                if px != self.bg {
                    self.non_bg += 1;
                }
            }
        }
        fn draw_char(&mut self, _x: usize, _y: usize, _c: u8, _color: u32, _scale: usize) {}
    }

    #[test]
    fn official_logo_native_and_mono_and_scaled_render_within_bounds() {
        let mut s = LogoMetricsSurface::new(500, 420, BRAND_BG_BOOT);
        draw_indos_logo_native(&mut s, 10, 10, BRAND_BG_BOOT, 1000, None, None, None);
        assert_eq!(s.oob, 0);
        let color_pixels = s.non_bg;
        assert!(color_pixels > 60_000, "native logo rendered too few pixels: {}", color_pixels);

        let mut sm = LogoMetricsSurface::new(500, 420, 0xFFFF_FFFF);
        draw_indos_logo_native(&mut sm, 10, 10, 0xFFFF_FFFF, 1000, None, None, Some(0xFF08_0D1A));
        assert_eq!(sm.oob, 0);
        let mono_pixels = sm.non_bg;
        assert!(mono_pixels > 55_000 && mono_pixels < color_pixels, "mono cutout must reduce solid area cleanly: {} vs {}", mono_pixels, color_pixels);

        let mut ss = LogoMetricsSurface::new(160, 140, 0xFF16_181F);
        draw_indos_logo_scaled(&mut ss, 14, 18, 132, 104, 0xFF16_181F, None);
        assert_eq!(ss.oob, 0);
        assert!(ss.non_bg > 4_000, "scaled logo too sparse: {}", ss.non_bg);

        let mut sw = LogoMetricsSurface::new(320, 100, BRAND_BG_BOOT);
        draw_indos_wordmark(&mut sw, 160, 16, BRAND_WORDMARK_WHITE, BRAND_BG_BOOT, 1000);
        assert_eq!(sw.oob, 0);
        assert!(sw.non_bg > 1_200, "wordmark rendered too few pixels: {}", sw.non_bg);
    }

    #[test]
    fn act3_progressive_reveal_is_monotonic() {
        let mut counts = [0usize; 5];
        for (i, &rev) in [0u32, 64, 128, 200, 272].iter().enumerate() {
            let mut s = LogoMetricsSurface::new(500, 400, BRAND_BG_BOOT);
            draw_indos_logo_native(&mut s, 10, 10, BRAND_BG_BOOT, 1000, Some(rev), None, None);
            assert_eq!(s.oob, 0);
            counts[i] = s.non_bg;
        }
        for w in counts.windows(2) {
            assert!(w[1] > w[0], "reveal must increase monotonically: {:?}", counts);
        }
    }
}

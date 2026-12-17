#![forbid(unsafe_code)]

//! Design-system surface, gradient, motion-aware widget, and vector illustration primitives
//! for Ind OS Living Interface 2026. Strictly zero heap allocation and scanline-fast.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::components::{clip_overlaps, clip_y_range, fill_rounded_rect, mix_rgb, PixelSurface};
use super::font::{
    draw_unicode_str_aa, measure_str_px, prop_cell_height_px,
};
use super::tokens::{ThemePalette, HANOIP_HEIGHT, HANOIP_WIDTH};

pub const BACKDROP_W: usize = HANOIP_WIDTH / 4; // 270
pub const BACKDROP_H: usize = HANOIP_HEIGHT / 4; // 615
const BACKDROP_PIXELS: usize = BACKDROP_W * BACKDROP_H;
const BACKDROP_WORDS: usize = (BACKDROP_PIXELS + 1) / 2;
const ATOMIC_ZERO: AtomicU32 = AtomicU32::new(0);
static BACKDROP_SLAB: [AtomicU32; BACKDROP_WORDS] = [ATOMIC_ZERO; BACKDROP_WORDS];
static BACKDROP_GENERATION: AtomicU32 = AtomicU32::new(0);
static BACKDROP_CACHE_KEY: AtomicU64 = AtomicU64::new(0);
/// `0` when backdrop holds multi-stop/blurred wallpaper data; `0xFF00_0000 | rgb` when uniform solid.
static BACKDROP_SOLID_RGBA: AtomicU32 = AtomicU32::new(0);

/// Const 5-tap horizontal tent kernel `[1, 2, 4, 2, 1] / 10` (zero heap).
const BLUR_TENT_H: [u32; 5] = [1, 2, 4, 2, 1];
/// Const 3-tap vertical tent kernel `[1, 2, 1] / 4` (zero heap).
const BLUR_TENT_V: [u32; 3] = [1, 2, 1];
/// Const soft drop shadow falloff alpha table for multi-layer glass depth.
pub const GLASS_SHADOW_ALPHA: [u8; 6] = [44, 32, 22, 14, 7, 2];

/// Liquid Glass surface material descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlassMaterial {
    pub base_tint: u32,
    pub tint_alpha: u8,
    pub edge_stroke: u32,
    pub specular_alpha: u8,
    pub noise_seed: u32,
}

impl GlassMaterial {
    /// Translucent chrome glass for Status Bar, Navigation Bar, and bottom dock.
    pub const fn chrome(pal: &ThemePalette) -> Self {
        let light = ((pal.base0 >> 8) & 0xFF) > 0xA0;
        Self {
            base_tint: pal.status_bar_bg,
            tint_alpha: if light { 208 } else { 196 },
            edge_stroke: pal.border_subtle,
            specular_alpha: if light { 92 } else { 64 },
            noise_seed: 0x4C49_5101,
        }
    }

    /// Layered glass card (`depth_layer` 0..=2 increases opacity and subtle edge separation).
    pub const fn card(pal: &ThemePalette, depth_layer: u8) -> Self {
        let light = ((pal.base0 >> 8) & 0xFF) > 0xA0;
        let alpha = match (light, depth_layer) {
            (true, 0) => 204,
            (true, 1) => 222,
            (true, _) => 238,
            (false, 0) => 176,
            (false, 1) => 202,
            (false, _) => 226,
        };
        let tint = match depth_layer {
            0 => pal.base1,
            1 => pal.surface_elevated(),
            _ => pal.surface_glass(),
        };
        Self {
            base_tint: tint,
            tint_alpha: alpha,
            edge_stroke: pal.border_subtle,
            specular_alpha: if depth_layer >= 1 { 78 } else { 54 },
            noise_seed: 0x4341_5200u32.wrapping_add(depth_layer as u32),
        }
    }

    /// Elevated frosted sheet glass (Quick Controls, Lock Notifications, Modals).
    pub const fn sheet(pal: &ThemePalette) -> Self {
        let light = ((pal.base0 >> 8) & 0xFF) > 0xA0;
        Self {
            base_tint: pal.surface_glass(),
            tint_alpha: if light { 228 } else { 214 },
            edge_stroke: pal.border_focus,
            specular_alpha: 88,
            noise_seed: 0x5348_4502,
        }
    }
}

#[inline]
const fn rgb888_to_565(c: u32) -> u16 {
    let r = ((c >> 19) & 0x1F) as u16;
    let g = ((c >> 10) & 0x3F) as u16;
    let b = ((c >> 3) & 0x1F) as u16;
    (r << 11) | (g << 5) | b
}

#[inline]
const fn rgb565_to_888(p: u16) -> u32 {
    let r5 = ((p >> 11) & 0x1F) as u32;
    let g6 = ((p >> 5) & 0x3F) as u32;
    let b5 = (p & 0x1F) as u32;
    let r = (r5 << 3) | (r5 >> 2);
    let g = (g6 << 2) | (g6 >> 4);
    let b = (b5 << 3) | (b5 >> 2);
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[inline]
fn load_bd_px(qx: usize, qy: usize) -> u32 {
    let x = qx.min(BACKDROP_W - 1);
    let y = qy.min(BACKDROP_H - 1);
    let idx = y * BACKDROP_W + x;
    let word = BACKDROP_SLAB[idx >> 1].load(Ordering::Relaxed);
    let c565 = if (idx & 1) == 0 {
        (word & 0xFFFF) as u16
    } else {
        (word >> 16) as u16
    };
    rgb565_to_888(c565)
}

#[inline]
fn store_bd_pair(word_idx: usize, even_px: u16, odd_px: u16) {
    let packed = (even_px as u32) | ((odd_px as u32) << 16);
    BACKDROP_SLAB[word_idx].store(packed, Ordering::Relaxed);
}

#[inline]
const fn srgb_channel_lum(c: u32) -> u32 {
    // Smooth WCAG 2.1 piecewise sRGB linearization (~0.01 accuracy) scaled 0..=10_000 for pure integer math
    if c <= 10 {
        (c * 100) / 33
    } else {
        let raw = (c * 1000 + 14_025) / 269;
        let t = if raw > 1000 { 1000 } else { raw };
        // gamma ~2.2 approximated via (0.28*t + 0.72*t^2/1000) scaled x10
        let t2 = (t * t) / 1000;
        (t * 28 + t2 * 72) / 10
    }
}

#[inline]
const fn rel_lum(c: u32) -> u32 {
    let r = srgb_channel_lum((c >> 16) & 0xFF);
    let g = srgb_channel_lum((c >> 8) & 0xFF);
    let b = srgb_channel_lum(c & 0xFF);
    (2126 * r + 7152 * g + 722 * b) / 10_000
}

/// Computes WCAG 2.1 contrast ratio × 100 (e.g. `450` = `4.50:1`) between foreground and background.
#[inline]
pub const fn contrast_ratio_x100(fg: u32, bg: u32) -> u32 {
    let l1 = rel_lum(fg);
    let l2 = rel_lum(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    ((hi + 500) * 100) / (lo + 500)
}

/// Linearly interpolates two `0xAARRGGBB` colors at `t_permille` in `0..=1000`.
#[inline]
pub const fn lerp_color(a: u32, b: u32, t_permille: u32) -> u32 {
    let t = if t_permille > 1000 { 1000 } else { t_permille };
    let inv = 1000 - t;
    let ar = (a >> 16) & 0xFF;
    let ag = (a >> 8) & 0xFF;
    let ab = a & 0xFF;
    let br = (b >> 16) & 0xFF;
    let bg = (b >> 8) & 0xFF;
    let bb = b & 0xFF;
    let r = (ar * inv + br * t + 500) / 1000;
    let g = (ag * inv + bg * t + 500) / 1000;
    let bl = (ab * inv + bb * t + 500) / 1000;
    0xFF00_0000 | (r << 16) | (g << 8) | bl
}

/// Fast vertical linear gradient using horizontal strip blits (zero heap, zero framebuffer reads).
pub fn fill_gradient_v<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    top_col: u32,
    bot_col: u32,
) {
    let clip = surf.clip_rect();
    if w == 0 || h == 0 || !clip_overlaps(clip, x, y, w, h) {
        return;
    }
    if top_col == bot_col {
        surf.fill_rect(x, y, w, h, top_col);
        return;
    }
    let band = if h >= 420 {
        4
    } else if h >= 120 {
        2
    } else {
        1
    };
    let (r0, r1) = clip_y_range(clip, y, h);
    let mut row = (r0 / band) * band;
    let denom = h.saturating_sub(1).max(1);
    while row < r1 {
        let strip_h = band.min(r1 - row);
        let t = (((row + strip_h / 2) * 1000) / denom).min(1000) as u32;
        surf.fill_rect(x, y + row, w, strip_h, lerp_color(top_col, bot_col, t));
        row += strip_h;
    }
}

/// Rounded rectangle filled with a vertical linear gradient clipped cleanly to corner radii.
pub fn fill_rounded_gradient_v<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    top_col: u32,
    bot_col: u32,
) {
    let clip = surf.clip_rect();
    if w == 0 || h == 0 || !clip_overlaps(clip, x, y, w, h) {
        return;
    }
    if top_col == bot_col {
        fill_rounded_rect(surf, x, y, w, h, radius, top_col);
        return;
    }
    let r = radius.min(w / 2).min(h / 2);
    if r == 0 {
        fill_gradient_v(surf, x, y, w, h, top_col, bot_col);
        return;
    }
    let r2 = r * r;
    let denom = h.saturating_sub(1).max(1);
    let band = if h >= 320 { 2 } else { 1 };
    let (vis0, vis1) = clip_y_range(clip, y, h);

    // Top rounded rows (1px for sharp geometry)
    let top_end = vis1.min(r);
    for dy in vis0..top_end {
        let cy = r - dy - 1;
        let mut dx = r;
        while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
            dx -= 1;
        }
        let inset = r - dx;
        let span = w.saturating_sub(inset * 2);
        if span > 0 {
            let t = ((dy * 1000) / denom).min(1000) as u32;
            surf.fill_rect(x + inset, y + dy, span, 1, lerp_color(top_col, bot_col, t));
        }
    }

    // Middle straight rows (banded for CPU speed)
    let mid_end = h.saturating_sub(r);
    let mid_vis0 = vis0.max(r);
    let mid_vis1 = vis1.min(mid_end);
    let mut row = mid_vis0;
    while row < mid_vis1 {
        let strip_h = band.min(mid_vis1 - row);
        let t = (((row + strip_h / 2) * 1000) / denom).min(1000) as u32;
        surf.fill_rect(x, y + row, w, strip_h, lerp_color(top_col, bot_col, t));
        row += strip_h;
    }

    // Bottom rounded rows (1px for sharp geometry)
    let bot_vis0 = vis0.max(mid_end);
    for dy in bot_vis0..vis1 {
        let cy = dy - mid_end;
        let mut dx = r;
        while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
            dx -= 1;
        }
        let inset = r - dx;
        let span = w.saturating_sub(inset * 2);
        if span > 0 {
            let t = ((dy * 1000) / denom).min(1000) as u32;
            surf.fill_rect(x + inset, y + dy, span, 1, lerp_color(top_col, bot_col, t));
        }
    }
}

/// Fills a clean circle centered at `(cx, cy)` with radius `r`.
pub fn fill_circle<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    col: u32,
) {
    if r == 0 {
        return;
    }
    let sw = surf.width();
    let sh = surf.height();
    let r2 = (r * r) as isize;
    let ri = r as isize;
    for dy in -ri..=ri {
        let py = cy as isize + dy;
        if py < 0 || py >= sh as isize {
            continue;
        }
        let rem = r2 - dy * dy;
        let mut dx = 0isize;
        while (dx + 1) * (dx + 1) <= rem {
            dx += 1;
        }
        let x0 = (cx as isize - dx).max(0) as usize;
        let x1 = (cx as isize + dx + 1).min(sw as isize).max(0) as usize;
        if x1 > x0 {
            surf.fill_rect(x0, py as usize, x1 - x0, 1, col);
        }
    }
}

/// Fills an antialiased circle centered at `(cx, cy)` blended smoothly at its rim onto `bg_col`.
pub fn fill_circle_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    col: u32,
    bg_col: u32,
) {
    if r <= 2 {
        fill_circle(surf, cx, cy, r, col);
        return;
    }
    let aa_rim = lerp_color(bg_col, col, 520);
    fill_circle(surf, cx, cy, r, aa_rim);
    fill_circle(surf, cx, cy, r - 1, col);
}

/// Draws a crisp circular ring of outer radius `r` and stroke `thickness`.
pub fn draw_circle_ring<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    thickness: usize,
    col: u32,
) {
    if r == 0 || thickness == 0 {
        return;
    }
    let inner = r.saturating_sub(thickness);
    let r_out2 = (r * r) as isize;
    let r_in2 = (inner * inner) as isize;
    let sw = surf.width();
    let sh = surf.height();
    let ri = r as isize;
    for dy in -ri..=ri {
        let py = cy as isize + dy;
        if py < 0 || py >= sh as isize {
            continue;
        }
        let dy2 = dy * dy;
        let out_rem = r_out2 - dy2;
        let mut out_dx = 0isize;
        while (out_dx + 1) * (out_dx + 1) <= out_rem {
            out_dx += 1;
        }
        if dy2 >= r_in2 {
            let x0 = (cx as isize - out_dx).max(0) as usize;
            let x1 = (cx as isize + out_dx + 1).min(sw as isize).max(0) as usize;
            if x1 > x0 {
                surf.fill_rect(x0, py as usize, x1 - x0, 1, col);
            }
        } else {
            let in_rem = r_in2 - dy2;
            let mut in_dx = 0isize;
            while (in_dx + 1) * (in_dx + 1) <= in_rem {
                in_dx += 1;
            }
            // Left arc span
            let lx0 = (cx as isize - out_dx).max(0) as usize;
            let lx1 = (cx as isize - in_dx).min(sw as isize).max(0) as usize;
            if lx1 > lx0 {
                surf.fill_rect(lx0, py as usize, lx1 - lx0, 1, col);
            }
            // Right arc span
            let rx0 = (cx as isize + in_dx + 1).max(0) as usize;
            let rx1 = (cx as isize + out_dx + 1).min(sw as isize).max(0) as usize;
            if rx1 > rx0 {
                surf.fill_rect(rx0, py as usize, rx1 - rx0, 1, col);
            }
        }
    }
}

/// Draws a soft, lightweight diffused ambient glow orb using stepped concentric layers.
/// Designed for Moto G60 software rendering: completes in microseconds with zero framebuffer reads.
pub fn draw_ambient_orb<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    core_col: u32,
    bg_col: u32,
    steps: usize,
) {
    let layers = steps.clamp(3, 10);
    if r < 8 {
        return;
    }
    for i in 0..layers {
        let cur_r = (r * (layers - i)) / layers;
        let frac = (((i + 1) * 1000) / layers) as u32;
        let col = lerp_color(bg_col, core_col, frac);
        fill_circle(surf, cx, cy, cur_r, col);
    }
}

/// First-quadrant quarter-sine lookup (65 samples for 0..=90 degrees scaled to 0..=1000) for circular arcs.
const QSIN_1000: [i32; 17] = [
    0, 98, 195, 290, 383, 471, 556, 634, 707, 773, 831, 882, 924, 957, 981, 995, 1000,
];

fn sin_cos_64(step64: usize) -> (i32, i32) {
    let idx = step64 & 63;
    let q = idx >> 4;
    let rem = idx & 15;
    match q {
        0 => (QSIN_1000[rem], QSIN_1000[16 - rem]),
        1 => (QSIN_1000[16 - rem], -QSIN_1000[rem]),
        2 => (-QSIN_1000[rem], -QSIN_1000[16 - rem]),
        _ => (-QSIN_1000[16 - rem], QSIN_1000[rem]),
    }
}

/// Draws a circular track and clockwise progress arc from 12 o'clock (`progress_permille` in `0..=1000`).
pub fn draw_arc_ring<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    thickness: usize,
    progress_permille: u32,
    active_col: u32,
    track_col: u32,
) {
    draw_circle_ring(surf, cx, cy, r, thickness, track_col);
    let clamped = progress_permille.min(1000);
    if clamped == 0 {
        return;
    }
    let steps = ((clamped as usize * 64 + 500) / 1000).clamp(1, 64);
    let mid_r = r.saturating_sub(thickness / 2) as i32;
    let dot_r = (thickness / 2).max(2);
    for s in 0..=steps {
        let (sin_v, cos_v) = sin_cos_64(s);
        let px = (cx as i32 + (mid_r * sin_v) / 1000).max(0) as usize;
        let py = (cy as i32 - (mid_r * cos_v) / 1000).max(0) as usize;
        fill_circle(surf, px, py, dot_r, active_col);
    }
}

/// Draws UTF-8 text truncated cleanly with `...` if it exceeds `max_w` pixels (stack-only `[u8; 96]`).
pub fn draw_text_clipped_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    max_w: usize,
    text: &str,
    fg: u32,
    bg_hint: Option<u32>,
    scale: usize,
) {
    if max_w == 0 || text.is_empty() {
        return;
    }
    if measure_str_px(text, scale) <= max_w {
        draw_unicode_str_aa(surf, x, y, text, fg, bg_hint, scale);
        return;
    }
    let ell_w = measure_str_px("...", scale);
    if max_w <= ell_w {
        return;
    }
    let target_w = max_w - ell_w;
    let mut buf = [0u8; 96];
    let mut end = 0usize;
    for (idx, ch) in text.char_indices() {
        let next = idx + ch.len_utf8();
        if next + 3 >= buf.len() {
            break;
        }
        let slice = &text[..next];
        if measure_str_px(slice, scale) > target_w {
            break;
        }
        buf[..next].copy_from_slice(slice.as_bytes());
        end = next;
    }
    buf[end..end + 3].copy_from_slice(b"...");
    end += 3;
    if let Ok(clipped) = core::str::from_utf8(&buf[..end]) {
        draw_unicode_str_aa(surf, x, y, clipped, fg, bg_hint, scale);
    }
}

/// Compact pill filter / action chip with crisp border and contrast.
pub fn draw_pill_chip<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    label: &str,
    active: bool,
    pal: &ThemePalette,
) {
    let rad = h / 2;
    let (bg, fg, border) = if active {
        (pal.accent, pal.on_accent, pal.accent_glow())
    } else {
        (pal.surface_elevated(), pal.text1, pal.hairline())
    };
    fill_rounded_rect(surf, x, y, w, h, rad, bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, rad, 1, border);
    let scale = 2usize;
    let tw = measure_str_px(label, scale).min(w.saturating_sub(16));
    let th = prop_cell_height_px(scale);
    let tx = x + w.saturating_sub(tw) / 2;
    let ty = y + h.saturating_sub(th) / 2;
    draw_text_clipped_aa(surf, tx, ty, w.saturating_sub(14), label, fg, Some(bg), scale);
}

/// Modern segmented pill tab bar with smooth sliding active indicator (`slide_permille` 0..=1000).
pub fn draw_segmented_tabs<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    labels: &[&str],
    active_idx: usize,
    slide_permille: u32,
    pal: &ThemePalette,
) {
    let count = labels.len();
    if count == 0 || w < 40 || h < 32 {
        return;
    }
    let track_rad = h / 2;
    let track_bg = pal.base1;
    fill_rounded_rect(surf, x, y, w, h, track_rad, track_bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, track_rad, 1, pal.hairline());

    let pad = 6usize;
    let inner_w = w.saturating_sub(pad * 2);
    let seg_w = inner_w / count;
    let pill_h = h.saturating_sub(pad * 2);
    let pill_rad = pill_h / 2;

    // Optional slide interpolation towards `active_idx`
    let target_x = x + pad + active_idx.min(count - 1) * seg_w;
    let _ = slide_permille; // caller passes resolved rect or progress; active pill renders at target_x
    let pill_bg = pal.accent;
    fill_rounded_rect(surf, target_x, y + pad, seg_w, pill_h, pill_rad, pill_bg);

    let scale = 2usize;
    let th = prop_cell_height_px(scale);
    for (idx, &label) in labels.iter().enumerate() {
        let sx = x + pad + idx * seg_w;
        let is_act = idx == active_idx;
        let fg = if is_act { pal.on_accent } else { pal.text1 };
        let bg = if is_act { pill_bg } else { track_bg };
        let tw = measure_str_px(label, scale).min(seg_w.saturating_sub(12));
        let tx = sx + seg_w.saturating_sub(tw) / 2;
        let ty = y + h.saturating_sub(th) / 2;
        draw_text_clipped_aa(surf, tx, ty, seg_w.saturating_sub(10), label, fg, Some(bg), scale);
    }
}

/// Animated capsule toggle switch (`knob_permille` in `0..=1000`: 0 = off, 1000 = on).
pub fn draw_capsule_switch<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    on: bool,
    knob_permille: u32,
    pal: &ThemePalette,
) {
    let t = knob_permille.min(1000);
    let off_bg = pal.surface_alt;
    let on_bg = pal.ok;
    let track_col = if on {
        lerp_color(off_bg, on_bg, t.max(650))
    } else {
        lerp_color(off_bg, on_bg, t.min(350))
    };
    let rad = h / 2;
    fill_rounded_rect(surf, x, y, w, h, rad, track_col);
    super::components::draw_rounded_ring(
        surf,
        x,
        y,
        w,
        h,
        rad,
        1,
        if on { on_bg } else { pal.border_subtle },
    );

    let margin = 4usize;
    let knob_d = h.saturating_sub(margin * 2);
    let knob_r = knob_d / 2;
    let min_cx = x + margin + knob_r;
    let max_cx = x + w.saturating_sub(margin + knob_r);
    let cx = min_cx + ((max_cx.saturating_sub(min_cx) * t as usize) / 1000);
    let cy = y + h / 2;
    fill_circle_aa(surf, cx, cy, knob_r, 0xFFFF_FFFF, track_col);
}

/// Reusable rounded search bar with vector magnifier, query/placeholder text, and active cursor.
pub fn draw_search_input<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    query: &str,
    placeholder: &str,
    focused: bool,
    pal: &ThemePalette,
) {
    let rad = h / 2;
    let bg = pal.surface_elevated();
    fill_rounded_rect(surf, x, y, w, h, rad, bg);
    super::components::draw_rounded_ring(
        surf,
        x,
        y,
        w,
        h,
        rad,
        if focused { 2 } else { 1 },
        if focused { pal.border_focus } else { pal.hairline() },
    );

    // Magnifying glass vector
    let icon_cx = x + 32;
    let icon_cy = y + h / 2 - 2;
    let icon_col = if focused { pal.cyan } else { pal.text1 };
    draw_circle_ring(surf, icon_cx, icon_cy, 12, 3, icon_col);
    super::components::draw_line_segment(
        surf,
        icon_cx + 8,
        icon_cy + 8,
        icon_cx + 16,
        icon_cy + 16,
        3,
        icon_col,
    );

    let scale = 2usize;
    let th = prop_cell_height_px(scale);
    let text_x = x + 64;
    let text_y = y + h.saturating_sub(th) / 2;
    let max_text_w = w.saturating_sub(148);
    if query.is_empty() {
        draw_text_clipped_aa(surf, text_x, text_y, max_text_w, placeholder, pal.text1, Some(bg), scale);
    } else {
        draw_text_clipped_aa(surf, text_x, text_y, max_text_w, query, pal.text0, Some(bg), scale);
        if focused {
            let qw = measure_str_px(query, scale).min(max_text_w);
            surf.fill_rect(text_x + qw + 3, y + 14, 3, h.saturating_sub(28), pal.cyan);
        }
        // Subtle clear pill on right
        let clear_x = x + w - 82;
        fill_rounded_rect(surf, clear_x, y + 12, 66, h.saturating_sub(24), (h.saturating_sub(24)) / 2, pal.surface_alt);
        let cw = measure_str_px("Clear", 2);
        draw_unicode_str_aa(
            surf,
            clear_x + 66usize.saturating_sub(cw) / 2,
            y + h.saturating_sub(th) / 2,
            "Clear",
            pal.text1,
            Some(pal.surface_alt),
            2,
        );
    }
}

/// Smooth horizontal rounded progress bar (`pct_permille` 0..=1000).
pub fn draw_progress_bar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pct_permille: u32,
    fill_col: u32,
    track_col: u32,
) {
    if w < 8 || h < 4 {
        return;
    }
    let rad = h / 2;
    fill_rounded_rect(surf, x, y, w, h, rad, track_col);
    let clamped = pct_permille.min(1000) as usize;
    if clamped > 0 {
        let fw = ((w * clamped) / 1000).max(h).min(w);
        fill_rounded_rect(surf, x, y, fw, h, rad, fill_col);
    }
}

/// Modern thick rounded slider row for Quick Panel Brightness / Audio Volume controls.
pub fn draw_slider_control<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    value_permille: u32,
    label: &str,
    value_text: &str,
    accent_col: u32,
    pal: &ThemePalette,
) {
    let rad = (h / 2).min(28);
    let track_bg = pal.base1;
    fill_rounded_rect(surf, x, y, w, h, rad, track_bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, rad, 1, pal.hairline());

    let clamped = value_permille.min(1000) as usize;
    let fill_w = ((w * clamped) / 1000).max(rad * 2).min(w);
    let fill_col = lerp_color(pal.accent_soft, accent_col, 720);
    if clamped > 0 {
        fill_rounded_rect(surf, x, y, fill_w, h, rad, fill_col);
    }

    // Label left, readout right with legible background contrast
    let th = prop_cell_height_px(2);
    let ty = y + h.saturating_sub(th) / 2;
    let label_fg = if fill_w > 190 { pal.on_accent } else { pal.text0 };
    let val_fg = if fill_w >= w.saturating_sub(90) {
        pal.on_accent
    } else {
        pal.text0
    };
    draw_unicode_str_aa(surf, x + 24, ty, label, label_fg, None, 2);
    let vw = measure_str_px(value_text, 2);
    draw_unicode_str_aa(surf, x + w.saturating_sub(vw + 24), ty, value_text, val_fg, None, 2);
}

/// Pulsing loading skeleton placeholder card for asynchronous probing / discovery states.
pub fn draw_loading_skeleton<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pulse_permille: u32,
    pal: &ThemePalette,
) {
    let bg = pal.base1;
    fill_rounded_rect(surf, x, y, w, h, 24, bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, 24, 1, pal.hairline());

    let pulse = pulse_permille.min(1000);
    let shimmer = lerp_color(pal.surface_alt, pal.accent_soft, pulse / 2);
    if h >= 96 && w >= 240 {
        fill_rounded_rect(surf, x + 22, y + 22, 56, 56, 16, shimmer);
        fill_rounded_rect(surf, x + 96, y + 26, (w.saturating_sub(140) * 55) / 100, 20, 10, shimmer);
        fill_rounded_rect(surf, x + 96, y + 58, (w.saturating_sub(140) * 80) / 100, 14, 7, pal.surface_alt);
    } else {
        fill_rounded_rect(surf, x + 20, y + h / 3, w.saturating_sub(40), 18, 9, shimmer);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyEmblemKind {
    Inbox,
    Notifications,
    Search,
    Music,
    CameraOffline,
    NetworkOffline,
    Recents,
    Bookmarks,
}

/// Editorial illustrated empty state card (replaces hollow void boxes with meaningful graphics).
pub fn draw_editorial_empty_state<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    emblem: EmptyEmblemKind,
    title: &str,
    subtitle: &str,
    pal: &ThemePalette,
) {
    let top_c = pal.surface_elevated();
    let bot_c = pal.base1;
    fill_rounded_gradient_v(surf, x, y, w, h, 28, top_c, bot_c);
    super::components::draw_rounded_ring(surf, x, y, w, h, 28, 1, pal.hairline());

    let cx = x + w / 2;
    let icon_cy = y + (h * 34) / 100;
    let orb_r = 46usize.min(h / 5).max(28);
    draw_ambient_orb(surf, cx, icon_cy, orb_r + 18, pal.accent_soft, top_c, 4);
    fill_circle(surf, cx, icon_cy, orb_r, pal.surface_alt);
    draw_circle_ring(surf, cx, icon_cy, orb_r, 2, pal.border_subtle);

    match emblem {
        EmptyEmblemKind::Inbox => {
            fill_rounded_rect(surf, cx - 22, icon_cy - 14, 44, 28, 6, pal.accent_soft);
            super::components::draw_rounded_ring(surf, cx - 22, icon_cy - 14, 44, 28, 6, 2, pal.cyan);
            super::components::draw_line_segment(surf, cx - 20, icon_cy - 11, cx, icon_cy + 3, 2, pal.cyan);
            super::components::draw_line_segment(surf, cx + 20, icon_cy - 11, cx, icon_cy + 3, 2, pal.cyan);
        }
        EmptyEmblemKind::Notifications => {
            fill_rounded_rect(surf, cx - 14, icon_cy - 16, 28, 24, 12, pal.gold);
            surf.fill_rect(cx - 20, icon_cy + 6, 40, 4, pal.gold);
            fill_circle(surf, cx, icon_cy + 15, 5, pal.saffron);
        }
        EmptyEmblemKind::Search => {
            draw_circle_ring(surf, cx - 4, icon_cy - 4, 15, 3, pal.cyan);
            super::components::draw_line_segment(surf, cx + 6, icon_cy + 6, cx + 17, icon_cy + 17, 3, pal.cyan);
        }
        EmptyEmblemKind::Music => {
            fill_circle(surf, cx - 10, icon_cy + 10, 7, pal.saffron);
            fill_circle(surf, cx + 10, icon_cy + 7, 7, pal.cyan);
            surf.fill_rect(cx - 5, icon_cy - 16, 4, 26, pal.saffron);
            surf.fill_rect(cx + 15, icon_cy - 19, 4, 26, pal.cyan);
            surf.fill_rect(cx - 5, icon_cy - 19, 24, 5, pal.text0);
        }
        EmptyEmblemKind::CameraOffline => {
            fill_rounded_rect(surf, cx - 22, icon_cy - 14, 44, 28, 8, pal.base1);
            super::components::draw_rounded_ring(surf, cx - 22, icon_cy - 14, 44, 28, 8, 2, pal.text1);
            draw_circle_ring(surf, cx, icon_cy, 10, 2, pal.cyan);
            super::components::draw_line_segment(surf, cx - 18, icon_cy + 16, cx + 18, icon_cy - 16, 3, pal.warn);
        }
        EmptyEmblemKind::NetworkOffline => {
            draw_arc_ring(surf, cx, icon_cy + 6, 20, 3, 420, pal.warn, pal.surface_alt);
            fill_circle(surf, cx, icon_cy + 12, 4, pal.warn);
        }
        EmptyEmblemKind::Recents | EmptyEmblemKind::Bookmarks => {
            fill_rounded_rect(surf, cx - 16, icon_cy - 14, 32, 24, 6, pal.accent_soft);
            super::components::draw_rounded_ring(surf, cx - 16, icon_cy - 14, 32, 24, 6, 2, pal.cyan);
            surf.fill_rect(cx - 10, icon_cy + 14, 20, 4, pal.accent);
        }
    }

    let t_y = icon_cy + orb_r + 22;
    let tw = measure_str_px(title, 3).min(w.saturating_sub(48));
    draw_text_clipped_aa(
        surf,
        cx.saturating_sub(tw / 2),
        t_y,
        w.saturating_sub(48),
        title,
        pal.text0,
        Some(bot_c),
        3,
    );
    let sw = measure_str_px(subtitle, 2).min(w.saturating_sub(56));
    draw_text_clipped_aa(
        surf,
        cx.saturating_sub(sw / 2),
        t_y + 44,
        w.saturating_sub(56),
        subtitle,
        pal.text1,
        Some(bot_c),
        2,
    );
}

/// Editorial error banner/card with soft alert tint and clear remediation hint.
pub fn draw_editorial_error_state<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    title: &str,
    detail: &str,
    pal: &ThemePalette,
) {
    let bg = pal.alert_soft();
    fill_rounded_rect(surf, x, y, w, h, 22, bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, 22, 1, pal.alert);
    fill_circle(surf, x + 36, y + h / 2, 16, pal.alert);
    draw_unicode_str_aa(surf, x + 32, y + h / 2 - 12, "!", 0xFFFF_FFFF, Some(pal.alert), 2);
    draw_text_clipped_aa(surf, x + 68, y + 18, w.saturating_sub(92), title, pal.text0, Some(bg), 2);
    draw_text_clipped_aa(surf, x + 68, y + 50, w.saturating_sub(92), detail, pal.text1, Some(bg), 2);
}

/// Distinctive Ind OS Local AI Companion concentric geometric orb emblem.
/// Built from Midnight/Cobalt/Cyan/Saffron tokens with gentle breathing pulse (`pulse_permille`).
pub fn draw_companion_orb<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    pulse_permille: u32,
    active: bool,
    pal: &ThemePalette,
) {
    let bg = pal.base1;
    let pulse_r = r + ((pulse_permille as usize * 3) / 1000);
    if active {
        draw_ambient_orb(surf, cx, cy, pulse_r + 12, pal.accent_glow(), bg, 4);
    }
    fill_circle(surf, cx, cy, r, pal.accent_soft);
    draw_circle_ring(
        surf,
        cx,
        cy,
        r,
        2,
        if active { pal.cyan } else { pal.border_subtle },
    );
    // Inner orbital core
    let core_col = if active { pal.accent_glow() } else { pal.text1 };
    fill_circle(surf, cx, cy, (r * 55) / 100, core_col);
    draw_arc_ring(
        surf,
        cx,
        cy,
        (r * 78) / 100,
        3,
        if active { 680 } else { 320 },
        pal.saffron,
        pal.accent_soft,
    );
    fill_circle(surf, cx, cy, (r * 24) / 100, 0xFFFF_FFFF);
}

/// Real-time 8-band audio spectrum visualizer driven by PCM ring samples (`bands` in `0..=100`).
/// Drops cleanly to quiet resting dots when `active == false` (no fake motion when stopped).
pub fn draw_waveform_bars<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    bands: &[u8; 8],
    bar_col: u32,
    peak_col: u32,
    active: bool,
    pal: &ThemePalette,
) {
    let count = 8usize;
    let gap = 14usize;
    let bar_w = w.saturating_sub(gap * (count - 1)) / count;
    if bar_w < 6 || h < 20 {
        return;
    }
    let rad = (bar_w / 2).min(8);
    let cy = y + h / 2;

    for i in 0..count {
        let bx = x + i * (bar_w + gap);
        let pct = if active { (bands[i] as usize).clamp(8, 100) } else { 6 };
        let bh = ((h * pct) / 100).max(8);
        let by = cy.saturating_sub(bh / 2);
        let t = ((i * 1000) / (count - 1)) as u32;
        let col = if active {
            lerp_color(bar_col, peak_col, t)
        } else {
            pal.border_subtle
        };
        fill_rounded_rect(surf, bx, by, bar_w, bh, rad, col);
        if active && pct > 55 {
            fill_rounded_rect(surf, bx, by.saturating_sub(6), bar_w, 4, 2, pal.cyan);
        }
    }
}

/// Original crisp vector emblem/artwork for real Ind Store packages (zero fake stock graphics).
pub fn draw_store_package_artwork<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pkg_id: &str,
    hero_mode: bool,
    pal: &ThemePalette,
) {
    let (bg_top, bg_bot, fg, accent) = if pkg_id.contains("unitconv") {
        (0xFF14_2A4D, 0xFF0E_1B33, pal.cyan, pal.gold)
    } else if pkg_id.contains("compass") || pkg_id.contains("maps") {
        (0xFF0F_332B, 0xFF0A_1E1B, pal.ok, pal.cyan)
    } else if pkg_id.contains("tonegen") || pkg_id.contains("sound") || pkg_id.contains("rec") {
        (0xFF34_1A16, 0xFF1B_1015, pal.saffron, pal.gold)
    } else if pkg_id.contains("netdiag") || pkg_id.contains("weather") {
        (0xFF17_284E, 0xFF10_1930, pal.gold, pal.cyan)
    } else {
        (pal.accent_soft, pal.base1, pal.cyan, pal.saffron)
    };
    let rad = (w.min(h) / 4).clamp(16, 30);
    fill_rounded_gradient_v(surf, x, y, w, h, rad, bg_top, bg_bot);
    super::components::draw_rounded_ring(surf, x, y, w, h, rad, 2, lerp_color(bg_top, fg, 350));

    let cx = x + w / 2;
    let cy = y + h / 2;
    let unit = (w.min(h) / 5).max(10);

    if pkg_id.contains("unitconv") {
        // Precision dial & dual conversion arrows
        draw_circle_ring(surf, cx, cy, unit * 2, 3, fg);
        super::components::draw_line_segment(surf, cx - unit, cy - unit / 3, cx + unit, cy - unit / 3, 3, accent);
        super::components::draw_line_segment(surf, cx + unit, cy - unit / 3, cx + unit / 2, cy - unit / 3 - 6, 3, accent);
        super::components::draw_line_segment(surf, cx - unit, cy + unit / 3, cx + unit, cy + unit / 3, 3, fg);
        super::components::draw_line_segment(surf, cx - unit, cy + unit / 3, cx - unit / 2, cy + unit / 3 + 6, 3, fg);
    } else if pkg_id.contains("compass") || pkg_id.contains("maps") {
        // Compass bezel & needle
        draw_circle_ring(surf, cx, cy, unit * 2, 3, pal.border_subtle);
        draw_circle_ring(surf, cx, cy, (unit * 14) / 10, 2, fg);
        super::components::draw_line_segment(surf, cx, cy - (unit * 12) / 10, cx, cy + (unit * 12) / 10, 4, accent);
        fill_circle(surf, cx, cy, (unit / 2).max(4), fg);
    } else if pkg_id.contains("tonegen") || pkg_id.contains("sound") || pkg_id.contains("rec") {
        // Acoustic synth bars & oscillator dot
        let bh1 = unit;
        let bh2 = (unit * 22) / 10;
        let bh3 = (unit * 15) / 10;
        fill_rounded_rect(surf, cx - unit - 10, cy - bh1 / 2, 10, bh1, 5, accent);
        fill_rounded_rect(surf, cx - 5, cy - bh2 / 2, 10, bh2, 5, fg);
        fill_rounded_rect(surf, cx + unit, cy - bh3 / 2, 10, bh3, 5, accent);
    } else if pkg_id.contains("netdiag") || pkg_id.contains("weather") {
        // Wi-Fi / Network radar concentric arcs & pulse core
        draw_arc_ring(surf, cx, cy + unit / 2, unit * 2, 3, 450, fg, pal.border_subtle);
        draw_arc_ring(surf, cx, cy + unit / 2, (unit * 12) / 10, 3, 550, accent, pal.border_subtle);
        fill_circle(surf, cx, cy + unit, (unit / 2).max(4), fg);
    } else {
        // Indigo prism diamond
        draw_circle_ring(surf, cx, cy, unit * 2, 3, fg);
        fill_circle(surf, cx, cy, unit / 2, accent);
    }

    if hero_mode && w >= 200 {
        draw_ambient_orb(surf, x + w - 40, y + 36, 32, fg, bg_top, 3);
    }
}

/// Bespoke geometric camera iris / aperture emblem for honest sensor status overlay.
pub fn draw_camera_aperture_art<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    online: bool,
    pal: &ThemePalette,
) {
    let ring_col = if online { pal.cyan } else { pal.border_subtle };
    draw_circle_ring(surf, cx, cy, r, 3, ring_col);
    draw_circle_ring(surf, cx, cy, (r * 66) / 100, 2, pal.hairline());
    fill_circle(surf, cx, cy, (r * 34) / 100, if online { pal.accent_soft } else { pal.base1 });
    draw_circle_ring(surf, cx, cy, (r * 34) / 100, 2, if online { pal.cyan } else { pal.text1 });
    if online {
        fill_circle(surf, cx + r / 6, cy - r / 6, (r / 10).max(3), pal.cyan);
    }
}

/// Expanding bottom sheet chrome: upper dim band, sheet surface, grab handle, header, hairline divider.
pub fn draw_bottom_sheet_chrome<S: PixelSurface + ?Sized>(
    surf: &mut S,
    sheet_y: usize,
    title: &str,
    subtitle: &str,
    pal: &ThemePalette,
) {
    let top_y = sheet_y.clamp(180, HANOIP_HEIGHT.saturating_sub(320));
    let sh_h = HANOIP_HEIGHT.saturating_sub(top_y);
    let bg = pal.base1;
    fill_rounded_gradient_v(surf, 0, top_y, HANOIP_WIDTH, sh_h, 36, pal.surface_elevated(), bg);
    super::components::draw_rounded_ring(surf, 0, top_y, HANOIP_WIDTH, sh_h, 36, 1, pal.border_subtle);

    // Grab handle pill
    fill_rounded_rect(surf, HANOIP_WIDTH / 2 - 44, top_y + 16, 88, 8, 4, pal.border_subtle);
    draw_text_clipped_aa(surf, 36, top_y + 42, 820, title, pal.text0, Some(pal.surface_elevated()), 3);
    if !subtitle.is_empty() {
        draw_text_clipped_aa(surf, 36, top_y + 84, 820, subtitle, pal.text1, Some(pal.surface_elevated()), 2);
    }
    surf.fill_rect(36, top_y + 122, HANOIP_WIDTH - 72, 1, pal.hairline());
}

#[inline]
const fn backdrop_micro_noise(qx: usize, qy: usize, seed: u32) -> i32 {
    let h = (qx as u32)
        .wrapping_mul(374_761_393)
        ^ (qy as u32).wrapping_mul(668_265_263)
        ^ seed;
    let m = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (((m >> 24) & 3) as i32) - 1
}

/// Samples & tent-blurs `¼-res` (`270×615`) backdrop rows directly from `surf` (when readable)
/// or synthesizes matching blurred ambient gradient stops for uncached/banded renderers.
/// Fast cached solid-color fill for quarter-res backdrop slab (0 FB reads, 0 blurs on cache hit).
pub fn ensure_solid_backdrop(base0: u32) {
    let key = 0x534F_4C44_0000_0000u64 | (base0 as u64);
    let c565 = rgb888_to_565(base0);
    let solid = rgb565_to_888(c565);
    if BACKDROP_CACHE_KEY.load(Ordering::Relaxed) == key {
        BACKDROP_SOLID_RGBA.store(solid, Ordering::Relaxed);
        return;
    }
    let packed = (c565 as u32) | ((c565 as u32) << 16);
    for word in BACKDROP_SLAB.iter() {
        word.store(packed, Ordering::Relaxed);
    }
    BACKDROP_SOLID_RGBA.store(solid, Ordering::Relaxed);
    BACKDROP_CACHE_KEY.store(key, Ordering::Relaxed);
    BACKDROP_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn capture_and_blur_quarter_backdrop<S: PixelSurface + ?Sized>(
    surf: &S,
    pal: &ThemePalette,
    hour: u8,
    anim_phase_permille: u32,
    qy_bands: &[(usize, usize)],
) {
    if surf.is_clipped() {
        return;
    }
    let (sky_top, sky_bot, orb_col) = pal.ambient_header_stops_animated(hour, anim_phase_permille);
    let can_read_full = surf.read_pixel(4, 16).is_some();
    let full_screen = qy_bands.len() == 1 && qy_bands[0] == (0, BACKDROP_H);
    let phase_bucket = (anim_phase_permille / 64) as u64;
    let key = ((pal.base0 as u64) & 0xFFFF_FFFF)
        ^ ((sky_top as u64) << 32)
        ^ ((orb_col as u64).rotate_left(17))
        ^ ((hour as u64) << 52)
        ^ (phase_bucket << 57)
        ^ (if can_read_full { 1u64 << 63 } else { 0 });
    if full_screen && key != 0 && BACKDROP_CACHE_KEY.load(Ordering::Relaxed) == key {
        return;
    }
    BACKDROP_SOLID_RGBA.store(0, Ordering::Relaxed);

    for &(qy0, qy1) in qy_bands.iter() {
        let y_start = qy0.min(BACKDROP_H);
        let y_end = qy1.min(BACKDROP_H);
        for qy in y_start..y_end {
            let sy = (qy * 4 + 1).min(HANOIP_HEIGHT - 1);
            let mut tmp_row = [0u32; BACKDROP_W];
            // 1. Sample row (`4px` horizontal step)
            for qx in 0..BACKDROP_W {
                let sx = (qx * 4 + 1).min(HANOIP_WIDTH - 1);
                let sample = surf.read_pixel(sx, sy).unwrap_or_else(|| {
                    if sy <= 520 {
                        let t = ((sy * 1000) / 520) as u32;
                        let base = lerp_color(sky_top, sky_bot, t);
                        if sx >= 680 && sy <= 360 {
                            lerp_color(base, orb_col, 240)
                        } else {
                            base
                        }
                    } else {
                        sky_bot
                    }
                });
                tmp_row[qx] = sample;
            }
            // 2. Separable horizontal 5-tap tent blur `[1, 2, 4, 2, 1] / 10`
            let mut qx = 0usize;
            while qx < BACKDROP_W {
                let mut pair = [0u16; 2];
                for sub in 0..2usize {
                    let cx = (qx + sub).min(BACKDROP_W - 1);
                    let mut r_acc = 0u32;
                    let mut g_acc = 0u32;
                    let mut b_acc = 0u32;
                    for (ki, &w) in BLUR_TENT_H.iter().enumerate() {
                        let nx = (cx as isize + ki as isize - 2).clamp(0, (BACKDROP_W - 1) as isize) as usize;
                        let p = tmp_row[nx];
                        r_acc += ((p >> 16) & 0xFF) * w;
                        g_acc += ((p >> 8) & 0xFF) * w;
                        b_acc += (p & 0xFF) * w;
                    }
                    let c = 0xFF00_0000
                        | ((r_acc / 10) << 16)
                        | ((g_acc / 10) << 8)
                        | (b_acc / 10);
                    pair[sub] = rgb888_to_565(c);
                }
                let word_idx = (qy * BACKDROP_W + qx) >> 1;
                if word_idx < BACKDROP_WORDS {
                    store_bd_pair(word_idx, pair[0], pair[1]);
                }
                qx += 2;
            }
        }
    }

    // 3. Separable vertical 3-tap tent blur `[1, 2, 1] / 4` across blurred bands
    let _ = can_read_full;
    let mut prev_row = [0u32; BACKDROP_W];
    let mut cur_row = [0u32; BACKDROP_W];
    let mut next_row = [0u32; BACKDROP_W];
    for &(qy0, qy1) in qy_bands.iter() {
        let y_start = qy0.min(BACKDROP_H);
        let y_end = qy1.min(BACKDROP_H);
        if y_start >= y_end {
            continue;
        }
        for x in 0..BACKDROP_W {
            prev_row[x] = load_bd_px(x, y_start.saturating_sub(1));
            cur_row[x] = load_bd_px(x, y_start);
        }
        for qy in y_start..y_end {
            let yn = (qy + 1).min(BACKDROP_H - 1);
            for x in 0..BACKDROP_W {
                next_row[x] = load_bd_px(x, yn);
            }
            let mut x = 0usize;
            while x < BACKDROP_W {
                let mut pair = [0u16; 2];
                for sub in 0..2usize {
                    let cx = (x + sub).min(BACKDROP_W - 1);
                    let a = prev_row[cx];
                    let b = cur_row[cx];
                    let c = next_row[cx];
                    let r = (((a >> 16) & 0xFF) * BLUR_TENT_V[0]
                        + ((b >> 16) & 0xFF) * BLUR_TENT_V[1]
                        + ((c >> 16) & 0xFF) * BLUR_TENT_V[2])
                        >> 2;
                    let g = (((a >> 8) & 0xFF) * BLUR_TENT_V[0]
                        + ((b >> 8) & 0xFF) * BLUR_TENT_V[1]
                        + ((c >> 8) & 0xFF) * BLUR_TENT_V[2])
                        >> 2;
                    let bl = ((a & 0xFF) * BLUR_TENT_V[0]
                        + (b & 0xFF) * BLUR_TENT_V[1]
                        + (c & 0xFF) * BLUR_TENT_V[2])
                        >> 2;
                    pair[sub] = rgb888_to_565(0xFF00_0000 | (r << 16) | (g << 8) | bl);
                }
                let word_idx = (qy * BACKDROP_W + x) >> 1;
                if word_idx < BACKDROP_WORDS {
                    store_bd_pair(word_idx, pair[0], pair[1]);
                }
                x += 2;
            }
            prev_row.copy_from_slice(&cur_row);
            cur_row.copy_from_slice(&next_row);
        }
    }
    if full_screen && key != 0 {
        BACKDROP_CACHE_KEY.store(key, Ordering::Relaxed);
    }
    BACKDROP_GENERATION.fetch_add(1, Ordering::Relaxed);
}

#[inline]
pub fn backdrop_cache_generation() -> u32 {
    BACKDROP_GENERATION.load(Ordering::Relaxed)
}

#[inline]
pub fn sample_blurred_backdrop_px(x: usize, y: usize, refract_dx: i32, refract_dy: i32) -> u32 {
    let qx = ((x as isize + (refract_dx as isize / 4)).clamp(0, (HANOIP_WIDTH - 1) as isize) as usize) / 4;
    let qy = ((y as isize + (refract_dy as isize / 4)).clamp(0, (HANOIP_HEIGHT - 1) as isize) as usize) / 4;
    load_bd_px(qx, qy)
}

/// Fast frosted chrome band compositing blurred cached backdrop + tint + specular hairline rim.
pub fn draw_glass_chrome_band<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    mat: &GlassMaterial,
    specular_top: bool,
    specular_bottom: bool,
    refract_dx: i32,
    refract_dy: i32,
) {
    let clip = surf.clip_rect();
    if w == 0
        || h == 0
        || x >= surf.width()
        || y >= surf.height()
        || !clip_overlaps(clip, x, y, w, h)
    {
        return;
    }
    let span = w.min(surf.width() - x).min(HANOIP_WIDTH);
    let (vis0, vis1) = clip_y_range(clip, y, h.min(surf.height() - y));
    if vis0 >= vis1 {
        return;
    }
    let end_y = y + vis1;
    let mut py = y + vis0;
    let abs_top = y;
    let abs_last = y + h.min(surf.height() - y);
    let spec_tint = mix_rgb(0xFFFF_FFFF, mat.base_tint, mat.specular_alpha as u32);
    let solid_bd = BACKDROP_SOLID_RGBA.load(Ordering::Relaxed);
    if solid_bd != 0 {
        let glass = mix_rgb(mat.base_tint, solid_bd, mat.tint_alpha as u32);
        let spec_edge = mix_rgb(spec_tint, glass, 175);
        let has_top = specular_top && py == abs_top;
        if has_top {
            surf.fill_rect(x, abs_top, span, 1, spec_edge);
            py += 1;
        }
        let has_bot = specular_bottom && end_y == abs_last && abs_last > py;
        let bulk_end = if has_bot { abs_last - 1 } else { end_y };
        if bulk_end > py {
            surf.fill_rect(x, py, span, bulk_end - py, glass);
        }
        if has_bot {
            surf.fill_rect(x, abs_last - 1, span, 1, spec_edge);
        }
        return;
    }

    let mut row_buf = [0u32; HANOIP_WIDTH];
    let ox_q = (refract_dx / 4) as isize;
    let oy_q = (refract_dy / 4) as isize;

    while py < end_y {
        let is_top = specular_top && py == abs_top;
        let is_bot = specular_bottom && py + 1 == abs_last;
        let strip_h = if is_top || is_bot { 1 } else { 2.min(end_y - py) };
        let qy = ((py as isize / 4 + oy_q).clamp(0, (BACKDROP_H - 1) as isize)) as usize;

        let mut dx = 0usize;
        while dx < span {
            let align_rem = 4 - ((x + dx) & 3);
            let run = (dx + align_rem).min(span);
            let qx = (((x + dx) as isize / 4 + ox_q).clamp(0, (BACKDROP_W - 1) as isize)) as usize;
            let bg = load_bd_px(qx, qy);
            let glass = mix_rgb(mat.base_tint, bg, mat.tint_alpha as u32);
            let px_c = if is_top || is_bot {
                mix_rgb(spec_tint, glass, 175)
            } else {
                glass
            };
            row_buf[dx..run].fill(px_c);
            dx = run;
        }
        for off in 0..strip_h {
            surf.blit_row(x, py + off, &row_buf[..span]);
        }
        py += strip_h;
    }
}

/// Renders a layered Liquid Glass card/sheet with soft outer shadow rings, blurred backdrop sample,
/// drag refraction offset, velocity-responsive diagonal specular top edge, and hairline border.
#[allow(clippy::too_many_arguments)]
pub fn draw_liquid_glass_rect<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    mat: &GlassMaterial,
    refract_dx: i32,
    refract_dy: i32,
    velocity_mag: u32,
    shadow_parent_bg: u32,
) {
    let clip = surf.clip_rect();
    if w < 8
        || h < 8
        || x >= surf.width()
        || y >= surf.height()
        || !clip_overlaps(clip, x, y, w, h.saturating_add(4))
    {
        return;
    }
    let span_max = w.min(surf.width() - x).min(HANOIP_WIDTH);
    let r = radius.min(span_max / 2).min(h / 2);
    let r2 = r * r;

    // 1. Precomputed 9-patch-style soft ambient drop shadow rings below card
    for (si, &sa) in GLASS_SHADOW_ALPHA.iter().enumerate().take(3) {
        let sx = x + 3;
        let sy = y + h + si;
        let sw = span_max.saturating_sub(6 + si * 2);
        if sw > 8 && sy < surf.height() && clip_overlaps(clip, sx + si, sy, sw, 1) {
            let sc = mix_rgb(0xFF00_0000, shadow_parent_bg, sa as u32);
            surf.fill_rect(sx + si, sy, sw, 1, sc);
        }
    }

    // 2. Interior frosted composition + top-edge specular stroke (`blur * (1-a) + tint * a`)
    let max_h = h.min(surf.height() - y);
    let (vis0, vis1) = clip_y_range(clip, y, max_h);
    let spec_boost = ((velocity_mag / 60).min(80) as u32).saturating_add(mat.specular_alpha as u32).min(240);
    let solid_bd = BACKDROP_SOLID_RGBA.load(Ordering::Relaxed);
    if solid_bd != 0 {
        let base_c = mix_rgb(mat.base_tint, solid_bd, mat.tint_alpha as u32);
        let mut row = vis0;
        while row < vis1 {
            let in_top_cap = row < r;
            let in_bot_cap = row + r >= h;
            let has_sheen_row = row < 16;
            let is_top_edge = row <= 1;
            if !in_top_cap && !in_bot_cap && !has_sheen_row && !is_top_edge {
                // Bulk rectangular interior: fill all flat interior rows in one `fill_rect` call.
                let flat_end = vis1.min(h.saturating_sub(r));
                if flat_end > row {
                    surf.fill_rect(x, y + row, span_max, flat_end - row, base_c);
                    row = flat_end;
                    continue;
                }
            }
            let inset = if in_top_cap {
                let cy = r - row - 1;
                let mut dx = r;
                while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
                    dx -= 1;
                }
                r - dx
            } else if in_bot_cap {
                let cy = row - (h - r);
                let mut dx = r;
                while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
                    dx -= 1;
                }
                r - dx
            } else {
                0
            };
            let sx = x + inset;
            let rw = span_max.saturating_sub(inset * 2);
            if rw > 0 {
                if !is_top_edge && !has_sheen_row {
                    surf.fill_rect(sx, y + row, rw, 1, base_c);
                } else {
                    let mut row_buf = [base_c; HANOIP_WIDTH];
                    let sheen_cols = if is_top_edge {
                        rw
                    } else {
                        (48usize.saturating_sub(row * 3) * 4).min(rw)
                    };
                    for col in 0..sheen_cols {
                        let diag = (row * 3 + col / 4).min(240);
                        if is_top_edge || col <= 1 || diag < 48 {
                            let s_alpha = spec_boost.saturating_sub(diag as u32).min(180);
                            if s_alpha > 0 {
                                row_buf[col] = mix_rgb(0xFFFF_FFFF, base_c, s_alpha / 2);
                            }
                        }
                    }
                    surf.blit_row(sx, y + row, &row_buf[..rw]);
                }
            }
            row += 1;
        }
        if clip.is_none() || vis0 <= r || vis1 + r >= h {
            super::components::draw_rounded_ring(surf, x, y, span_max, h, r, 1, mat.edge_stroke);
        }
        return;
    }

    let mut row_buf = [0u32; HANOIP_WIDTH];
    let ox_q = (refract_dx / 4) as isize;
    let oy_q = (refract_dy / 4) as isize;

    for row in vis0..vis1 {
        let inset = if row < r {
            let cy = r - row - 1;
            let mut dx = r;
            while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
                dx -= 1;
            }
            r - dx
        } else if row + r >= h {
            let cy = row - (h - r);
            let mut dx = r;
            while dx > 0 && (dx - 1) * (dx - 1) + cy * cy > r2 {
                dx -= 1;
            }
            r - dx
        } else {
            0
        };
        let sx = x + inset;
        let rw = span_max.saturating_sub(inset * 2);
        if rw == 0 {
            continue;
        }
        let qy = (((y + row) as isize / 4 + oy_q).clamp(0, (BACKDROP_H - 1) as isize)) as usize;
        let is_top_edge = row <= 1;
        let has_sheen_row = row < 16;
        let mut col = 0usize;
        while col < rw {
            let px_x = sx + col;
            let qx = ((px_x as isize / 4 + ox_q).clamp(0, (BACKDROP_W - 1) as isize)) as usize;
            let bd = load_bd_px(qx, qy);
            let mut base_c = mix_rgb(mat.base_tint, bd, mat.tint_alpha as u32);
            let n = backdrop_micro_noise(qx, qy, mat.noise_seed);
            if n != 0 {
                base_c = if n > 0 {
                    mix_rgb(0xFFFF_FFFF, base_c, 4)
                } else {
                    mix_rgb(0xFF00_0000, base_c, 4)
                };
            }
            let block_end = if has_sheen_row || col < 16 {
                col + 1
            } else {
                let align_rem = 4 - (px_x & 3);
                (col + align_rem).min(rw)
            };
            if !is_top_edge && col > 1 && (row * 3 + col / 4) >= 48 {
                row_buf[col..block_end].fill(base_c);
                col = block_end;
            } else {
                while col < block_end {
                    let mut c = base_c;
                    let diag = (row * 3 + col / 4).min(240);
                    if is_top_edge || col <= 1 || diag < 48 {
                        let s_alpha = spec_boost.saturating_sub(diag as u32).min(180);
                        if s_alpha > 0 {
                            c = mix_rgb(0xFFFF_FFFF, c, s_alpha / 2);
                        }
                    }
                    row_buf[col] = c;
                    col += 1;
                }
            }
        }
        surf.blit_row(sx, y + row, &row_buf[..rw]);
    }
    if clip.is_none() || vis0 <= r || vis1 + r >= h {
        super::components::draw_rounded_ring(surf, x, y, span_max, h, r, 1, mat.edge_stroke);
    }
}

/// Spring-overshoot animated capsule toggle switch (`knob_permille` may overshoot `<0` or `>1000`).
pub fn draw_capsule_switch_spring<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    knob_permille: i32,
    on: bool,
    focused: bool,
    pal: &ThemePalette,
) {
    let r = h / 2;
    let clamped_track = (knob_permille.clamp(0, 1000)) as u32;
    let track_bg = lerp_color(pal.surface_alt, pal.ok, clamped_track);
    let track_border = if focused {
        pal.border_focus
    } else if on {
        pal.ok
    } else {
        pal.border_subtle
    };
    fill_rounded_rect(surf, x, y, w, h, r, track_bg);
    super::components::draw_rounded_ring(surf, x, y, w, h, r, if focused { 2 } else { 1 }, track_border);

    let knob_d = h.saturating_sub(8);
    let travel = w.saturating_sub(knob_d + 8) as i32;
    // Allow gentle 4px visible overshoot bounce on spring settle without leaving track border
    let kx_rel = ((travel * knob_permille) / 1000).clamp(0, travel);
    let kx = x + 4 + kx_rel as usize;
    let ky = y + 4;
    fill_rounded_rect(surf, kx, ky, knob_d, knob_d, knob_d / 2, 0xFFFF_FFFF);
}

/// Liquid slider with 10% haptic notch ticks, luminous gradient progress fill, and handle thumb.
pub fn draw_liquid_slider<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pct: u8,
    label: &str,
    value_text: &str,
    focused: bool,
    pal: &ThemePalette,
) {
    let rad = h / 2;
    let clamped = (pct as usize).min(100);
    let track_bg = pal.surface_alt;
    fill_rounded_rect(surf, x, y, w, h, rad, track_bg);
    super::components::draw_rounded_ring(
        surf,
        x,
        y,
        w,
        h,
        rad,
        if focused { 2 } else { 1 },
        if focused { pal.border_focus } else { pal.hairline() },
    );

    // Subtle 10% haptic notch tick marks along the slider baseline
    for step in 1..10usize {
        let tx = x + (w * step) / 10;
        surf.fill_rect(tx, y + h / 2 - 4, 2, 8, pal.border_subtle);
    }

    let fill_w = ((w * clamped) / 100).max(if clamped > 0 { h } else { 0 });
    if fill_w > 0 {
        let fill_col = lerp_color(pal.accent, pal.cyan, (clamped * 10) as u32);
        fill_rounded_rect(surf, x, y, fill_w, h, rad, fill_col);
        // Thumb cap ring at fill tip
        let knob_x = x + fill_w.saturating_sub(h.saturating_sub(10) + 4);
        fill_rounded_rect(
            surf,
            knob_x,
            y + 5,
            h.saturating_sub(10),
            h.saturating_sub(10),
            (h.saturating_sub(10)) / 2,
            0xFFFF_FFFF,
        );
    }

    let th = prop_cell_height_px(2);
    let ty = y + h.saturating_sub(th) / 2;
    let label_fg = if fill_w > 190 { pal.on_accent } else { pal.text0 };
    let val_fg = if fill_w >= w.saturating_sub(90) { pal.on_accent } else { pal.text0 };
    draw_unicode_str_aa(surf, x + 22, ty, label, label_fg, None, 2);
    let vw = measure_str_px(value_text, 2);
    draw_unicode_str_aa(surf, x + w.saturating_sub(vw + 22), ty, value_text, val_fg, None, 2);
}

//! Soft-Elevated Rounded Components, Proportional Text & Hardware Chrome (`UX-01`)
//!
//! Uses fast horizontal scanline corner spans (`fill_rounded_rect`), write-only alpha
//! edge mixing (`mix_rgb`), soft shadow lips without harsh wireframe boxes, and sleek
//! chrome for the Status Bar and Navigation Bar.

use crate::ui::font::{
    char_advance_px, draw_icon, draw_prop_char_aa, draw_unicode_str_aa, measure_str_px, IconKind,
};
use crate::ui::notifications::AisSafetyMode;
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, MAIN_CANVAS_Y, NAV_BAR_H, NAV_BAR_Y, PUNCH_HOLE_X0,
    PUNCH_HOLE_X1, RADIUS_L, RADIUS_M, RADIUS_XL, SCREEN_MARGIN_X, STATUS_BAR_H,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiConditionKind {
    Loading,
    Empty,
    Unavailable,
    Error,
}

impl UiConditionKind {
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Loading => "Loading",
            Self::Empty => "Empty",
            Self::Unavailable => "Unavailable",
            Self::Error => "Error",
        }
    }
}

pub trait PixelSurface {
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32);
    fn draw_char(&mut self, x: usize, y: usize, c: u8, color: u32, scale: usize);

    /// Optional readback for cached backdrop blur sampling (`None` for write-only scanout surfaces).
    fn read_pixel(&self, _x: usize, _y: usize) -> Option<u32> {
        None
    }

    /// Returns `true` when rendering into a bounded dirty clip rectangle.
    fn is_clipped(&self) -> bool {
        false
    }

    /// Optional active clip rectangle `(x, y, w, h)` for early widget culling.
    fn clip_rect(&self) -> Option<(usize, usize, usize, usize)> {
        None
    }

    /// Contiguous horizontal span blit (`0xAARRGGBB` words).
    /// Implementations targeting uncached scanout memory should override this for write-combining throughput.
    fn blit_row(&mut self, x: usize, y: usize, row: &[u32]) {
        let w = self.width();
        let h = self.height();
        if y >= h || x >= w || row.is_empty() {
            return;
        }
        let max_len = (w - x).min(row.len());
        let mut i = 0usize;
        while i < max_len {
            let color = row[i];
            let run_start = i;
            i += 1;
            while i < max_len && row[i] == color {
                i += 1;
            }
            self.fill_rect(x + run_start, y, i - run_start, 1, color);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonRole {
    Primary,
    Secondary,
    Chip,
    Destructive,
    Unavailable,
}

#[inline]
pub const fn mix_rgb(fg: u32, bg: u32, alpha: u32) -> u32 {
    let a = if alpha > 255 { 255 } else { alpha };
    let inv = 255 - a;
    let r = (((fg >> 16) & 0xFF) * a + ((bg >> 16) & 0xFF) * inv) / 255;
    let g = (((fg >> 8) & 0xFF) * a + ((bg >> 8) & 0xFF) * inv) / 255;
    let b = ((fg & 0xFF) * a + (bg & 0xFF) * inv) / 255;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[inline]
fn corner_dx(dy_from_center: usize, r: usize) -> usize {
    let r2 = r * r;
    let y2 = dy_from_center * dy_from_center;
    let target = r2.saturating_sub(y2);
    // Monotonic integer sqrt (`r` is tiny: typically <= 40px)
    let mut x = 0usize;
    while (x + 1) * (x + 1) <= target && x < r {
        x += 1;
    }
    r.saturating_sub(x)
}

/// Returns `true` when `clip` is `None` or intersects rectangle `(x, y, w, h)`.
#[inline]
pub const fn clip_overlaps(
    clip: Option<(usize, usize, usize, usize)>,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> bool {
    let Some((cx, cy, cw, ch)) = clip else {
        return true;
    };
    if w == 0 || h == 0 || cw == 0 || ch == 0 {
        return false;
    }
    let x1 = x.saturating_add(w);
    let y1 = y.saturating_add(h);
    let cx1 = cx.saturating_add(cw);
    let cy1 = cy.saturating_add(ch);
    x < cx1 && cx < x1 && y < cy1 && cy < y1
}

/// Returns local row bounds `(row_start, row_end)` inside `0..h` intersecting `clip`.
#[inline]
pub fn clip_y_range(
    clip: Option<(usize, usize, usize, usize)>,
    y: usize,
    h: usize,
) -> (usize, usize) {
    let Some((_, cy, _, ch)) = clip else {
        return (0, h);
    };
    if h == 0 || ch == 0 {
        return (0, 0);
    }
    let y0 = cy.saturating_sub(y).min(h);
    let y1 = cy.saturating_add(ch).saturating_sub(y).min(h);
    (y0, y1)
}

/// Renders a true rounded rectangle via fast horizontal spans (`zero heap, zero FB read`).
pub fn fill_rounded_rect<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    color: u32,
) {
    if w == 0 || h == 0 || !clip_overlaps(surf.clip_rect(), x, y, w, h) {
        return;
    }
    let r = radius.min(w / 2).min(h / 2);
    if r <= 1 {
        surf.fill_rect(x, y, w, h, color);
        return;
    }
    let clip = surf.clip_rect();
    for row in 0..r {
        let dy = r - 1 - row;
        let dx = corner_dx(dy, r);
        let span = w.saturating_sub(dx * 2);
        if span > 0 {
            if clip_overlaps(clip, x + dx, y + row, span, 1) {
                surf.fill_rect(x + dx, y + row, span, 1, color);
            }
            let bot_y = y + h - 1 - row;
            if bot_y >= y + r && clip_overlaps(clip, x + dx, bot_y, span, 1) {
                surf.fill_rect(x + dx, bot_y, span, 1, color);
            }
        }
    }
    let mid_h = h.saturating_sub(r * 2);
    if mid_h > 0 && clip_overlaps(clip, x, y + r, w, mid_h) {
        surf.fill_rect(x, y + r, w, mid_h, color);
    }
}

/// Renders a crisp rounded focus/selection ring outline (`border_w` thick).
pub fn draw_rounded_ring<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    t: usize,
    color: u32,
) {
    if w == 0 || h == 0 || t == 0 {
        return;
    }
    let r = radius.min(w / 2).min(h / 2);
    if r <= 2 {
        draw_border(surf, x, y, w, h, t, color);
        return;
    }
    let r_in = r.saturating_sub(t);
    for row in 0..r {
        let dy = r - 1 - row;
        let dx_out = corner_dx(dy, r);
        if row < t {
            let span = w.saturating_sub(dx_out * 2);
            surf.fill_rect(x + dx_out, y + row, span, 1, color);
            surf.fill_rect(x + dx_out, y + h - 1 - row, span, 1, color);
        } else {
            let dx_in = if dy < r_in {
                t + corner_dx(dy, r_in)
            } else {
                t + r_in
            };
            let edge_w = dx_in.saturating_sub(dx_out).max(t);
            surf.fill_rect(x + dx_out, y + row, edge_w, 1, color);
            surf.fill_rect(x + w - dx_out - edge_w, y + row, edge_w, 1, color);
            surf.fill_rect(x + dx_out, y + h - 1 - row, edge_w, 1, color);
            surf.fill_rect(x + w - dx_out - edge_w, y + h - 1 - row, edge_w, 1, color);
        }
    }
    let mid_h = h.saturating_sub(r * 2);
    if mid_h > 0 {
        surf.fill_rect(x, y + r, t, mid_h, color);
        surf.fill_rect(x + w.saturating_sub(t), y + r, t, mid_h, color);
    }
}

pub fn draw_border<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    thickness: usize,
    color: u32,
) {
    if w == 0 || h == 0 || thickness == 0 {
        return;
    }
    let t = thickness.min(w).min(h);
    surf.fill_rect(x, y, w, t, color);
    surf.fill_rect(x, y + h.saturating_sub(t), w, t, color);
    surf.fill_rect(x, y, t, h, color);
    surf.fill_rect(x + w.saturating_sub(t), y, t, h, color);
}

/// Computes symmetric press-scale (`0.96×` at `scale_permille = 960`) rectangle inset toward center.
#[inline]
pub const fn apply_press_scale(
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    scale_permille: u32,
) -> (usize, usize, usize, usize) {
    if scale_permille >= 1000 || w < 16 || h < 16 {
        return (x, y, w, h);
    }
    let s = if scale_permille < 880 { 880 } else { scale_permille } as usize;
    let nw = (w * s) / 1000;
    let nh = (h * s) / 1000;
    let dx = (w.saturating_sub(nw)) / 2;
    let dy = (h.saturating_sub(nh)) / 2;
    let nw_c = if nw < 4 { 4 } else { nw };
    let nh_c = if nh < 4 { 4 } else { nh };
    (x + dx, y + dy, nw_c, nh_c)
}

/// Crisp tonal surface card framed by subtle border (`INV-TOK-001` Appendix A.2) with global 0.96 press micro-feedback.
pub fn draw_elevated_card_scaled<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    bg: u32,
    pressed: bool,
    focused: bool,
    scale_permille: u32,
    pal: &ThemePalette,
) {
    let eff_scale = if pressed && scale_permille >= 1000 { 960 } else { scale_permille };
    let (sx, sy, sw, sh) = apply_press_scale(x, y, w, h, eff_scale);
    let fill = if pressed {
        mix_rgb(0xFFFF_FFFF, pal.accent_soft, 22)
    } else {
        bg
    };
    fill_rounded_rect(surf, sx, sy, sw, sh, radius, fill);
    if pressed || focused {
        draw_rounded_ring(surf, sx, sy, sw, sh, radius, 3, pal.border_focus);
    } else if pal.border_subtle != fill {
        draw_rounded_ring(surf, sx, sy, sw, sh, radius, 1, pal.border_subtle);
    }
}

/// Crisp tonal surface card framed by subtle border (`INV-TOK-001` Appendix A.2 — zero offset drop shadow).
pub fn draw_elevated_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    bg: u32,
    pressed: bool,
    focused: bool,
    pal: &ThemePalette,
) {
    draw_elevated_card_scaled(surf, x, y, w, h, radius, bg, pressed, focused, 1000, pal);
}

/// Renders the restrained official 5-stop Ind OS brand spectrum pill (`Cyan -> Blue -> Emerald -> Gold -> Orange`).
pub fn draw_brand_spectrum_bar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    use crate::ui::tokens::{
        BRAND_TOK_BLUE, BRAND_TOK_CYAN, BRAND_TOK_EMERALD, BRAND_TOK_GOLD, BRAND_TOK_ORANGE,
    };
    if w == 0 || h == 0 || x >= surf.width() || y >= surf.height() {
        return;
    }
    let span = w.min(surf.width() - x).min(1024);
    let ch = h.min(surf.height() - y);
    let mut row_buf = [BRAND_TOK_BLUE; 1024];
    let denom = span.saturating_sub(1).max(1) as u32;
    for i in 0..span {
        let p = ((i as u32) * 1000) / denom;
        row_buf[i] = if p < 280 {
            mix_rgb(BRAND_TOK_BLUE, BRAND_TOK_CYAN, (p * 255) / 280)
        } else if p < 580 {
            mix_rgb(BRAND_TOK_EMERALD, BRAND_TOK_BLUE, ((p - 280) * 255) / 300)
        } else if p < 800 {
            mix_rgb(BRAND_TOK_GOLD, BRAND_TOK_EMERALD, ((p - 580) * 255) / 220)
        } else {
            mix_rgb(BRAND_TOK_ORANGE, BRAND_TOK_GOLD, ((p - 800) * 255) / 200)
        };
    }
    for r in 0..ch {
        surf.blit_row(x, y + r, &row_buf[..span]);
    }
}

/// Proportional anti-aliased sans-style string rendering for consumer surfaces.
pub fn draw_string_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    text: &str,
    fg: u32,
    bg_hint: u32,
    scale: usize,
) {
    if !text.is_ascii() {
        crate::ui::font::draw_unicode_str_aa(surf, x, y, text, fg, Some(bg_hint), scale);
        return;
    }
    let max_w = surf.width();
    let clip = surf.clip_rect();
    let gh = crate::ui::font::prop_cell_height_px(scale);
    if !clip_overlaps(clip, x, y, max_w.saturating_sub(x), gh) {
        return;
    }
    let x_limit = match clip {
        Some((cx0, _, cw, _)) => max_w.min(cx0.saturating_add(cw)),
        None => max_w,
    };
    let mut cx = x;
    for &b in text.as_bytes() {
        if cx >= x_limit {
            break;
        }
        let adv = draw_prop_char_aa(surf, cx, y, b, fg, Some(bg_hint), scale);
        cx = cx.saturating_add(adv);
    }
}

pub fn draw_string_centered_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
    text: &str,
    fg: u32,
    bg_hint: u32,
    scale: usize,
) {
    let tw = measure_str_px(text, scale);
    let th = crate::ui::font::prop_cell_height_px(scale);
    let px = rx + rw.saturating_sub(tw) / 2;
    let py = ry + rh.saturating_sub(th) / 2;
    draw_string_aa(surf, px, py, text, fg, bg_hint, scale);
}

/// Monospace string rendering reserved strictly for tabular diagnostics / hex tables.
pub fn draw_mono_string<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    text: &str,
    color: u32,
    scale: usize,
) {
    if !text.is_ascii() {
        draw_unicode_str_aa(surf, x, y, text, color, None, scale);
        return;
    }
    let adv = char_advance_px(scale);
    let max_w = surf.width();
    let clip = surf.clip_rect();
    let gh = 16usize.saturating_mul(scale.max(1));
    if !clip_overlaps(clip, x, y, text.len().saturating_mul(adv), gh) {
        return;
    }
    let x_limit = match clip {
        Some((cx0, _, cw, _)) => max_w.min(cx0.saturating_add(cw)),
        None => max_w,
    };
    let mut cx = x;
    for &b in text.as_bytes() {
        if cx >= x_limit {
            break;
        }
        surf.draw_char(cx, y, b, color, scale);
        cx = cx.saturating_add(adv);
    }
}

pub fn draw_pill_badge<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    h: usize,
    text: &str,
    bg: u32,
    fg: u32,
    scale: usize,
) -> usize {
    let tw = measure_str_px(text, scale);
    let w = tw + 32;
    fill_rounded_rect(surf, x, y, w, h, h / 2, bg);
    draw_string_centered_aa(surf, x, y, w, h, text, fg, bg, scale);
    w
}

pub fn draw_pill_button_scaled<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    label: &str,
    role: ButtonRole,
    pressed: bool,
    focused: bool,
    scale_permille: u32,
    text_scale: usize,
    pal: &ThemePalette,
) {
    let eff_scale = if pressed && scale_permille >= 1000 { 960 } else { scale_permille };
    let (bx, by, bw, bh) = apply_press_scale(x, y, w, h, eff_scale);
    let (bg, fg) = match role {
        ButtonRole::Primary => {
            if pressed {
                let lifted = mix_rgb(0xFFFF_FFFF, pal.accent, 34);
                (mix_rgb(pal.cyan, lifted, 72), pal.on_accent)
            } else {
                (pal.accent, pal.on_accent)
            }
        }
        ButtonRole::Secondary => {
            if pressed {
                (mix_rgb(0xFFFF_FFFF, pal.accent_soft, 24), pal.border_focus)
            } else {
                (pal.base1, pal.text0)
            }
        }
        ButtonRole::Chip => {
            if pressed {
                (mix_rgb(0xFFFF_FFFF, pal.accent, 30), pal.on_accent)
            } else {
                (pal.surface_alt, pal.text0)
            }
        }
        ButtonRole::Destructive => (mix_rgb(pal.alert, pal.surface_alt, 38), pal.alert),
        ButtonRole::Unavailable => (pal.disabled_bg, pal.disabled_fg),
    };
    fill_rounded_rect(surf, bx, by, bw, bh, radius, bg);
    if focused || pressed {
        draw_rounded_ring(surf, bx, by, bw, bh, radius, 3, pal.border_focus);
    } else if role == ButtonRole::Secondary && pal.border_subtle != bg {
        draw_rounded_ring(surf, bx, by, bw, bh, radius, 1, pal.border_subtle);
    } else if role == ButtonRole::Destructive {
        draw_rounded_ring(surf, bx, by, bw, bh, radius, 1, mix_rgb(pal.alert, bg, 110));
    }
    draw_string_centered_aa(surf, bx, by, bw, bh, label, fg, bg, text_scale);
}

pub fn draw_pill_button<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    label: &str,
    role: ButtonRole,
    pressed: bool,
    focused: bool,
    scale: usize,
    pal: &ThemePalette,
) {
    draw_pill_button_scaled(surf, x, y, w, h, radius, label, role, pressed, focused, 1000, scale, pal);
}

pub fn draw_line_segment<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    thickness: usize,
    color: u32,
) {
    let dx = x1 as isize - x0 as isize;
    let dy = y1 as isize - y0 as isize;
    let steps = dx.abs().max(dy.abs()).max(1) as usize;
    let half = thickness / 2;
    let inc = if steps > 40 { (steps / 40).max(1) } else { 1 };
    let mut i = 0usize;
    while i <= steps {
        let px = (x0 as isize + (dx * i as isize) / steps as isize).max(0) as usize;
        let py = (y0 as isize + (dy * i as isize) / steps as isize).max(0) as usize;
        fill_rounded_rect(surf, px.saturating_sub(half), py.saturating_sub(half), thickness, thickness, half, color);
        i += inc;
    }
}

pub fn format_mmss(uptime_sec: u32, out: &mut [u8; 8]) -> &str {
    let mins = (uptime_sec / 60) % 100;
    let secs = uptime_sec % 60;
    out[0] = b'0' + (mins / 10) as u8;
    out[1] = b'0' + (mins % 10) as u8;
    out[2] = b':';
    out[3] = b'0' + (secs / 10) as u8;
    out[4] = b'0' + (secs % 10) as u8;
    core::str::from_utf8(&out[..5]).unwrap_or("00:00")
}

pub fn format_u64_buf(mut v: u64, buf: &mut [u8; 20]) -> &str {
    if v == 0 {
        buf[0] = b'0';
        return core::str::from_utf8(&buf[..1]).unwrap_or("0");
    }
    let mut idx = 20usize;
    while v > 0 && idx > 0 {
        idx -= 1;
        buf[idx] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    core::str::from_utf8(&buf[idx..]).unwrap_or("0")
}

pub fn format_hex32_buf(val: u64, buf: &mut [u8; 10]) -> &str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    buf[0] = b'0';
    buf[1] = b'x';
    for i in 0..8 {
        let nib = ((val >> ((7 - i) * 4)) & 0xF) as usize;
        buf[2 + i] = HEX[nib];
    }
    core::str::from_utf8(buf).unwrap_or("0x00000000")
}

/// Format a 64-bit value as `0xHHHHHHHH_LLLLLLLL` (19 chars) without heap allocation.
pub fn format_hex64_buf(val: u64, buf: &mut [u8; 19]) -> &str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    buf[0] = b'0';
    buf[1] = b'x';
    for i in 0..8 {
        buf[2 + i] = HEX[((val >> ((15 - i) * 4)) & 0xF) as usize];
    }
    buf[10] = b'_';
    for i in 0..8 {
        buf[11 + i] = HEX[((val >> ((7 - i) * 4)) & 0xF) as usize];
    }
    core::str::from_utf8(buf).unwrap_or("0x00000000_00000000")
}

/// Format a fixed-length ASCII byte buffer bounded by `len`.
pub fn fixed_ascii_str(buf: &[u8], len: u8) -> &str {
    let n = (len as usize).min(buf.len());
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// Format integer deci-Celsius (e.g. 345 -> "34.5C", -102 -> "-10.2C") without floats.
pub fn format_deci_c_buf(deci_c: i32, buf: &mut [u8; 12]) -> &str {
    let neg = deci_c < 0;
    let abs_val = deci_c.unsigned_abs();
    let whole = abs_val / 10;
    let frac = abs_val % 10;
    let mut idx = 12usize;
    idx -= 1;
    buf[idx] = b'C';
    idx -= 1;
    buf[idx] = b'0' + (frac as u8);
    idx -= 1;
    buf[idx] = b'.';
    if whole == 0 {
        idx -= 1;
        buf[idx] = b'0';
    } else {
        let mut w = whole;
        while w > 0 && idx > 0 {
            idx -= 1;
            buf[idx] = b'0' + (w % 10) as u8;
            w /= 10;
        }
    }
    if neg && idx > 0 {
        idx -= 1;
        buf[idx] = b'-';
    }
    core::str::from_utf8(&buf[idx..]).unwrap_or("0.0C")
}

pub fn format_bytes_hex_buf<'a>(bytes: &[u8], buf: &'a mut [u8; 24]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = 0usize;
    for (i, &b) in bytes.iter().take(8).enumerate() {
        if i > 0 && pos < 24 {
            buf[pos] = b' ';
            pos += 1;
        }
        if pos + 2 <= 24 {
            buf[pos] = HEX[(b >> 4) as usize];
            buf[pos + 1] = HEX[(b & 0xF) as usize];
            pos += 2;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusBarData {
    pub wifi_on: bool,
    pub wifi_connected: bool,
    pub bt_on: bool,
    pub bt_connected: bool,
    pub sim_present: bool,
    pub signal_bars: u8,
    pub rat_label: &'static str,
    pub charging: bool,
}

impl StatusBarData {
    pub const fn empty() -> Self {
        Self {
            wifi_on: false,
            wifi_connected: false,
            bt_on: false,
            bt_connected: false,
            sim_present: false,
            signal_bars: 0,
            rat_label: "",
            charging: false,
        }
    }
}

/// Seamless Zone 1 Status Bar: blends directly with background, clear across punch-hole (`460..620`).
pub fn draw_status_bar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    wall_epoch_sec: i64,
    wall_valid: bool,
    tz: crate::ui::clock::TimezoneId,
    clock_24h: bool,
    touch_ready: bool,
    on_home: bool,
    _theme_short: &str,
    unread_notifs: usize,
    dnd_enabled: bool,
    ais_mode: AisSafetyMode,
    battery: &crate::ui::battery::BatteryStatusSnapshot,
    sb: &StatusBarData,
    loc_active: bool,
    pal: &ThemePalette,
) {
    surf.fill_rect(0, 0, HANOIP_WIDTH, STATUS_BAR_H, pal.status_bar_bg);

    let mut clk_buf = [0u8; 12];
    let mut cnt_buf = [0u8; 20];
    let clk = if wall_valid {
        let dt = crate::ui::clock::DateTime::from_unix_sec(wall_epoch_sec, tz.offset_sec());
        crate::ui::clock::format_time_hhmm(dt, clock_24h, true, &mut clk_buf)
    } else {
        "--:--"
    };

    // Left of punch-hole (`x = 64..456`, clear of R=103 rounded bezel and punch hole)
    let badge_x = if on_home {
        let light_bar = ((pal.status_bar_bg >> 8) & 0xFF) > 0xA0;
        let logo_mono = if light_bar { Some(pal.text0) } else { None };
        crate::ui::logo::draw_indos_logo_scaled(
            surf,
            64,
            58,
            32,
            25,
            pal.status_bar_bg,
            logo_mono,
        );
        draw_string_aa(surf, 104, 57, clk, pal.text0, pal.status_bar_bg, 2);
        224usize
    } else {
        draw_string_aa(surf, 64, 57, clk, pal.text0, pal.status_bar_bg, 2);
        204usize
    };

    if unread_notifs > 0 {
        let cnt_str = format_u64_buf(unread_notifs as u64, &mut cnt_buf);
        let _ = draw_pill_badge(surf, badge_x, 54, 34, cnt_str, pal.saffron_soft, pal.saffron, 2);
    } else if dnd_enabled {
        let _ = draw_pill_badge(surf, badge_x, 54, 34, "DND", pal.surface_alt, pal.text1, 2);
    }

    // Center camera cutout clearance (`460..620`) explicitly clean
    let _ = (PUNCH_HOLE_X0, PUNCH_HOLE_X1);

    // Right of punch-hole (`x = 624..1016`, strictly clear of cutout `460..620` & R=103 bezel).
    // Packed right-to-left deterministically so icons never collide or bounce.
    draw_icon(surf, 976, 56, 30, IconKind::ChevronDown, pal.text1);
    let mut rx = 970usize;

    let mut bbuf = [0u8; 12];
    let bat_lbl = crate::ui::battery::format_battery_badge(battery, &mut bbuf);
    let (bat_bg, bat_fg) = if !battery.telemetry_valid {
        (pal.surface_alt, pal.text1)
    } else if battery.alert_level == crate::ui::battery::BatteryAlertLevel::Critical {
        (pal.alert, pal.on_accent)
    } else if battery.alert_level == crate::ui::battery::BatteryAlertLevel::Low {
        (pal.saffron_soft, pal.saffron)
    } else if sb.charging {
        (pal.accent_soft, pal.ok)
    } else {
        (pal.surface_alt, pal.text0)
    };
    let bolt_pad = if sb.charging { 18usize } else { 0usize };
    let bat_txt_w = crate::ui::font::measure_str_px(bat_lbl, 2);
    let bat_w = bat_txt_w + 20 + bolt_pad;
    let bat_x = rx.saturating_sub(bat_w);
    fill_rounded_rect(surf, bat_x, 54, bat_w, 34, 17, bat_bg);
    if sb.charging {
        let bx = bat_x + 11;
        let by = 60;
        // Static geometric lightning bolt (`8x22`)
        surf.fill_rect(bx + 3, by, 4, 2, pal.ok);
        surf.fill_rect(bx + 1, by + 2, 5, 4, pal.ok);
        surf.fill_rect(bx, by + 6, 8, 4, pal.ok);
        surf.fill_rect(bx + 2, by + 10, 5, 5, pal.ok);
        surf.fill_rect(bx + 1, by + 15, 4, 4, pal.ok);
    }
    draw_string_aa(surf, bat_x + 10 + bolt_pad, 57, bat_lbl, bat_fg, bat_bg, 2);
    rx = bat_x.saturating_sub(8);

    // Optional RAT label ("4G") + 4-bar cellular signal strength + SIM presence icon
    if sb.sim_present && sb.signal_bars > 0 && !sb.rat_label.is_empty() {
        let rw = crate::ui::font::measure_str_px(sb.rat_label, 1) + 4;
        let rtx = rx.saturating_sub(rw);
        if rtx >= PUNCH_HOLE_X1 + 4 {
            draw_string_aa(surf, rtx, 64, sb.rat_label, pal.text0, pal.status_bar_bg, 1);
            rx = rtx.saturating_sub(4);
        }
    }
    if rx >= PUNCH_HOLE_X1 + 48 {
        let bars_x = rx.saturating_sub(24);
        for bi in 0..4usize {
            let bh = 6 + bi * 4;
            let bx = bars_x + bi * 6;
            let by = 81usize.saturating_sub(bh);
            let lit = sb.sim_present && (bi as u8) < sb.signal_bars.min(4);
            surf.fill_rect(bx, by, 4, bh, if lit { pal.text0 } else { pal.border_subtle });
        }
        let sim_x = bars_x.saturating_sub(18);
        let sim_col = if sb.sim_present { pal.ok } else { pal.text1 };
        // Chamfered 12x16 SIM card outline (`+diagonal slash` when no SIM)
        surf.fill_rect(sim_x, 65, 9, 2, sim_col);
        surf.fill_rect(sim_x, 65, 2, 16, sim_col);
        surf.fill_rect(sim_x, 79, 12, 2, sim_col);
        surf.fill_rect(sim_x + 10, 68, 2, 13, sim_col);
        surf.fill_rect(sim_x + 8, 66, 3, 3, sim_col);
        if !sb.sim_present {
            for k in 0..10usize {
                surf.fill_rect(sim_x + 1 + k, 77usize.saturating_sub(k), 2, 2, pal.saffron);
            }
        }
        rx = sim_x.saturating_sub(8);
    }

    if sb.bt_on && rx >= PUNCH_HOLE_X1 + 28 {
        let btx = rx.saturating_sub(22);
        let bt_col = if sb.bt_connected { pal.cyan } else { pal.text1 };
        draw_icon(surf, btx, 59, 24, IconKind::Bluetooth, bt_col);
        rx = btx.saturating_sub(6);
    }
    if sb.wifi_on && rx >= PUNCH_HOLE_X1 + 30 {
        let wfx = rx.saturating_sub(26);
        let wf_col = if sb.wifi_connected { pal.cyan } else { pal.text1 };
        draw_icon(surf, wfx, 58, 26, IconKind::Wifi, wf_col);
        rx = wfx.saturating_sub(8);
    }
    if !touch_ready && !on_home && rx >= PUNCH_HOLE_X1 + 16 {
        let tx = rx.saturating_sub(10);
        fill_rounded_rect(surf, tx, 66, 10, 10, 5, pal.warn);
        rx = tx.saturating_sub(8);
    }
    let min_x = match ais_mode {
        AisSafetyMode::Killed => {
            let _ = draw_pill_badge(surf, 644, 54, 34, "AI Off", pal.alert, pal.on_accent, 2);
            732usize
        }
        AisSafetyMode::Restricted => {
            let _ = draw_pill_badge(surf, 644, 54, 34, "Safe", pal.saffron_soft, pal.saffron, 2);
            726usize
        }
        AisSafetyMode::Active => PUNCH_HOLE_X1 + 4,
    };
    if loc_active && rx >= min_x + 56 {
        let loc_w = crate::ui::font::measure_str_px("LOC", 2) + 18;
        let loc_x = rx.saturating_sub(loc_w);
        if loc_x >= min_x {
            let _ = draw_pill_badge(surf, loc_x, 54, 34, "LOC", pal.accent_soft, pal.cyan, 2);
        }
    }
}

/// Sleek Zone 3 Navigation Bar (`y = 2332..2460`): whisper-clean gesture chrome with press highlights.
pub fn draw_navigation_bar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    can_go_back: bool,
    on_home: bool,
    on_launcher: bool,
    captured_nav_slot: Option<usize>, // 0 = Back, 1 = Home, 2 = Apps
    pal: &ThemePalette,
) {
    surf.fill_rect(0, NAV_BAR_Y, HANOIP_WIDTH, NAV_BAR_H, pal.nav_bar_bg);

    let slots = [
        (24usize, 336usize, IconKind::BackChevron, can_go_back, false),
        (372usize, 336usize, IconKind::HomeCapsule, true, on_home),
        (720usize, 336usize, IconKind::LauncherGrid, true, on_launcher),
    ];

    for (idx, &(sx, sw, icon, enabled, active)) in slots.iter().enumerate() {
        let pressed = captured_nav_slot == Some(idx);
        let sy = NAV_BAR_Y + 20;
        let sh = 88;
        if pressed || active {
            let pill_w = 160usize;
            let px = sx + (sw - pill_w) / 2;
            let pill_bg = if pressed { pal.accent_soft } else { pal.surface_alt };
            fill_rounded_rect(surf, px, sy + 14, pill_w, sh - 28, 30, pill_bg);
        }
        let fg = if !enabled {
            pal.disabled_fg
        } else if pressed || active {
            pal.border_focus
        } else {
            pal.text1
        };
        let ic_size = if idx == 1 { 46 } else { 34 };
        draw_icon(
            surf,
            sx + (sw - ic_size) / 2,
            sy + (sh - ic_size) / 2,
            ic_size,
            icon,
            fg,
        );
    }
}

/// Subtle fingertip contact ring when pointer is visible.
pub fn draw_pointer_reticle<S: PixelSurface + ?Sized>(
    surf: &mut S,
    px: usize,
    py: usize,
    down: bool,
    is_real_finger: bool,
    pal: &ThemePalette,
) {
    let color = if down {
        pal.accent
    } else if is_real_finger {
        pal.ok
    } else {
        pal.text1
    };
    let rad = if down { 22usize } else { 14usize };
    let x0 = px.saturating_sub(rad);
    let y0 = py.saturating_sub(rad);
    draw_rounded_ring(surf, x0, y0, rad * 2 + 1, rad * 2 + 1, rad, if down { 3 } else { 2 }, color);
    if down {
        fill_rounded_rect(surf, px.saturating_sub(4), py.saturating_sub(4), 9, 9, 4, pal.saffron);
    }
}

/// Shared UI condition card distinguishing Loading, Empty, Unavailable, and Error states cleanly.
#[allow(clippy::too_many_arguments)]
pub fn draw_status_state_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    kind: UiConditionKind,
    title: &str,
    detail: &str,
    hint: Option<&str>,
    scale: usize,
    pal: &ThemePalette,
) {
    let (card_bg, accent_bar, badge_bg, badge_fg, title_fg) = match kind {
        UiConditionKind::Loading => (pal.base1, pal.cyan, pal.accent_soft, pal.text0, pal.text0),
        UiConditionKind::Empty => (pal.surface_alt, pal.border_subtle, pal.base1, pal.text1, pal.text0),
        UiConditionKind::Unavailable => (pal.disabled_bg, pal.warn, pal.surface_alt, pal.text0, pal.text0),
        UiConditionKind::Error => (pal.base1, pal.alert, pal.alert, pal.on_accent, pal.alert),
    };
    draw_elevated_card(surf, x, y, w, h, RADIUS_L, card_bg, false, false, pal);
    fill_rounded_rect(surf, x + 16, y + 20, 8, h.saturating_sub(40), 4, accent_bar);

    let bx = x + 40;
    let bw = draw_pill_badge(surf, bx, y + 22, 38, kind.badge_label(), badge_bg, badge_fg, 2);
    draw_string_aa(surf, bx + bw + 18, y + 26, title, title_fg, card_bg, scale.min(3));
    draw_string_aa(surf, bx, y + 78, detail, pal.text1, card_bg, 2);

    if kind == UiConditionKind::Loading && h >= 148 {
        let track_w = w.saturating_sub(80);
        fill_rounded_rect(surf, bx, y + 122, track_w, 10, 5, pal.surface_alt);
        fill_rounded_rect(surf, bx, y + 122, (track_w * 3) / 8, 10, 5, pal.cyan);
    } else if let Some(h_txt) = hint {
        let hint_y = y + h.saturating_sub(46);
        draw_string_aa(surf, bx, hint_y, h_txt, pal.accent, card_bg, 2);
    }
}

/// Reusable centered confirmation modal overlay using write-only scrim fill (`zero fb reads`).
#[allow(clippy::too_many_arguments)]
pub fn draw_confirm_modal<S: PixelSurface + ?Sized>(
    surf: &mut S,
    badge: &str,
    title: &str,
    body_line1: &str,
    body_line2: &str,
    cancel_label: &str,
    confirm_label: &str,
    confirm_role: ButtonRole,
    cancel_pressed: bool,
    cancel_focused: bool,
    confirm_pressed: bool,
    confirm_focused: bool,
    scrim_focused: bool,
    scale: usize,
    pal: &ThemePalette,
) {
    // Write-only darkened backdrop covering main canvas (`y = 64..2332`)
    surf.fill_rect(
        0,
        MAIN_CANVAS_Y,
        HANOIP_WIDTH,
        NAV_BAR_Y.saturating_sub(MAIN_CANVAS_Y),
        pal.shadow_lip,
    );

    let card_x = SCREEN_MARGIN_X;
    let card_y = 744usize;
    let card_w = CONTENT_W;
    let card_h = 652usize;
    draw_elevated_card(
        surf,
        card_x,
        card_y,
        card_w,
        card_h,
        RADIUS_XL,
        pal.base1,
        false,
        true,
        pal,
    );
    draw_brand_spectrum_bar(surf, card_x + 40, card_y + 24, card_w - 80, 4);

    let (b_bg, b_fg) = if confirm_role == ButtonRole::Destructive {
        (pal.saffron_soft, pal.text0)
    } else {
        (pal.accent_soft, pal.text0)
    };
    let _ = draw_pill_badge(surf, card_x + 40, card_y + 52, 42, badge, b_bg, b_fg, 2);
    draw_string_aa(surf, card_x + 40, card_y + 120, title, pal.text0, pal.base1, scale.max(3).min(4));
    draw_string_aa(surf, card_x + 40, card_y + 206, body_line1, pal.text1, pal.base1, 2);
    draw_string_aa(surf, card_x + 40, card_y + 252, body_line2, pal.text1, pal.base1, 2);
    draw_string_aa(
        surf,
        card_x + 40,
        card_y + 334,
        "Tap outside this dialog or press Back to cancel.",
        pal.text1,
        pal.base1,
        2,
    );

    draw_pill_button(
        surf,
        76,
        1236,
        448,
        104,
        RADIUS_M,
        cancel_label,
        ButtonRole::Secondary,
        cancel_pressed,
        cancel_focused,
        scale,
        pal,
    );
    draw_pill_button(
        surf,
        556,
        1236,
        448,
        104,
        RADIUS_M,
        confirm_label,
        confirm_role,
        confirm_pressed,
        confirm_focused,
        scale,
        pal,
    );

    if scrim_focused {
        draw_rounded_ring(surf, 16, 80, HANOIP_WIDTH - 32, 648, RADIUS_L, 3, pal.border_focus);
    }
}

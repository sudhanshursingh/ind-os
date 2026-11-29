//! Soft-Elevated Rounded Components, Proportional Text & Hardware Chrome (`UX-01`)
//!
//! Uses fast horizontal scanline corner spans (`fill_rounded_rect`), write-only alpha
//! edge mixing (`mix_rgb`), soft shadow lips without harsh wireframe boxes, and sleek
//! chrome for the Status Bar and Navigation Bar.

use crate::ui::font::{
    char_advance_px, draw_icon, draw_prop_char_aa, measure_str_px, IconKind,
};
use crate::ui::notifications::AisSafetyMode;
use crate::ui::tokens::{
    ThemePalette, HANOIP_WIDTH, NAV_BAR_H, NAV_BAR_Y, PUNCH_HOLE_X0, PUNCH_HOLE_X1,
    SCREEN_MARGIN_X, STATUS_BAR_H,
};

pub trait PixelSurface {
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32);
    fn draw_char(&mut self, x: usize, y: usize, c: u8, color: u32, scale: usize);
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
    if w == 0 || h == 0 {
        return;
    }
    let r = radius.min(w / 2).min(h / 2);
    if r <= 1 {
        surf.fill_rect(x, y, w, h, color);
        return;
    }
    for row in 0..r {
        let dy = r - 1 - row;
        let dx = corner_dx(dy, r);
        let span = w.saturating_sub(dx * 2);
        if span > 0 {
            surf.fill_rect(x + dx, y + row, span, 1, color);
            let bot_y = y + h - 1 - row;
            if bot_y >= y + r {
                surf.fill_rect(x + dx, bot_y, span, 1, color);
            }
        }
    }
    let mid_h = h.saturating_sub(r * 2);
    if mid_h > 0 {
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

/// Soft borderless elevated surface card (with optional gentle bottom ambient lip and press/focus highlight).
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
    let fill = if pressed { pal.accent_soft } else { bg };
    if !pressed {
        fill_rounded_rect(surf, x + 2, y + 3, w.saturating_sub(4), h, radius, pal.shadow_lip);
    }
    fill_rounded_rect(surf, x, y, w, h, radius, fill);
    if pressed || focused {
        draw_rounded_ring(surf, x, y, w, h, radius, 3, pal.border_focus);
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
    let mut cx = x;
    for &b in text.as_bytes() {
        if cx >= max_w {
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
    let th = 12 * scale;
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
    let adv = char_advance_px(scale);
    let max_w = surf.width();
    let mut cx = x;
    for &b in text.as_bytes() {
        if cx >= max_w {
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
    let (bg, fg) = match role {
        ButtonRole::Primary => {
            if pressed {
                (pal.border_focus, pal.on_accent)
            } else {
                (pal.accent, pal.on_accent)
            }
        }
        ButtonRole::Secondary => {
            if pressed {
                (pal.accent_soft, pal.accent)
            } else {
                (pal.base1, pal.text0)
            }
        }
        ButtonRole::Chip => {
            if pressed {
                (pal.accent, pal.on_accent)
            } else {
                (pal.surface_alt, pal.text0)
            }
        }
        ButtonRole::Destructive => (pal.surface_alt, pal.alert),
        ButtonRole::Unavailable => (pal.disabled_bg, pal.disabled_fg),
    };
    if role == ButtonRole::Secondary && !pressed {
        fill_rounded_rect(surf, x + 2, y + 3, w.saturating_sub(4), h, radius, pal.shadow_lip);
    }
    fill_rounded_rect(surf, x, y, w, h, radius, bg);
    if focused {
        draw_rounded_ring(surf, x, y, w, h, radius, 3, pal.border_focus);
    }
    draw_string_centered_aa(surf, x, y, w, h, label, fg, bg, scale);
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

/// Seamless Zone 1 Status Bar: blends directly with background, clear across punch-hole (`460..620`).
pub fn draw_status_bar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    wall_epoch_sec: i64,
    wall_valid: bool,
    tz: crate::ui::clock::TimezoneId,
    clock_24h: bool,
    touch_ready: bool,
    on_home: bool,
    theme_short: &str,
    unread_notifs: usize,
    dnd_enabled: bool,
    ais_mode: AisSafetyMode,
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

    // Left of punch-hole (`x = 36..440`): refined Ind OS signature mark on Home, crisp time in apps
    let badge_x = if on_home {
        fill_rounded_rect(surf, SCREEN_MARGIN_X, 24, 14, 14, 7, pal.accent);
        draw_string_aa(surf, SCREEN_MARGIN_X + 24, 18, "Ind OS", pal.text0, pal.status_bar_bg, 2);
        180usize
    } else {
        draw_string_aa(surf, SCREEN_MARGIN_X, 18, clk, pal.text0, pal.status_bar_bg, 2);
        196usize
    };

    if unread_notifs > 0 {
        let cnt_str = format_u64_buf(unread_notifs as u64, &mut cnt_buf);
        let _ = draw_pill_badge(surf, badge_x, 15, 34, cnt_str, pal.saffron_soft, pal.saffron, 2);
    } else if dnd_enabled {
        let _ = draw_pill_badge(surf, badge_x, 15, 34, "DND", pal.surface_alt, pal.text1, 2);
    }

    // Center camera cutout clearance (`460..620`) explicitly clean
    let _ = (PUNCH_HOLE_X0, PUNCH_HOLE_X1);

    // Right of punch-hole (`x = 640..1044`): clear consumer indicators + pull chevron
    match ais_mode {
        AisSafetyMode::Killed => {
            let _ = draw_pill_badge(surf, 650, 15, 34, "AI Off", pal.alert, pal.on_accent, 2);
        }
        AisSafetyMode::Restricted => {
            let _ = draw_pill_badge(surf, 646, 15, 34, "Safe", pal.saffron_soft, pal.saffron, 2);
        }
        AisSafetyMode::Active => {
            if !touch_ready && !on_home {
                fill_rounded_rect(surf, 760, 26, 10, 10, 5, pal.warn);
            }
        }
    }
    let th_w = measure_str_px(theme_short, 2);
    let th_x = 976usize.saturating_sub(th_w);
    draw_string_aa(surf, th_x, 18, theme_short, pal.text1, pal.status_bar_bg, 2);
    draw_icon(surf, 996, 16, 32, IconKind::ChevronDown, pal.text1);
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
            pal.accent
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

//! Ind OS Physical Hardware Display Engine for Motorola Moto G60 (hanoip / SM7150)
//!
//! Provides direct-to-framebuffer rendering on the 1080x2460 120Hz Tianma panel.
//! Zero fake demo strings, zero simulated apps, zero fake sensor values.
//! Displays 100% genuine hardware telemetry and memory statistics.

pub const HANOIP_SPLASH_FB_PRIMARY: usize = 0x9c00_0000;
pub const HANOIP_SPLASH_FB_SECONDARY: usize = 0x9d00_0000;
pub const HANOIP_PANEL_WIDTH: usize = 1080;
pub const HANOIP_PANEL_HEIGHT: usize = 2460;

// Color Tokens
pub const TOK_COLOR_BASE_0: u32 = 0xFF0E_0F14;        // Background
pub const TOK_COLOR_BASE_1: u32 = 0xFF16_181F;        // Raised Card Surface
pub const TOK_COLOR_GLASS_BG: u32 = 0xFF1B_1D28;      // Glass Panel Fill
pub const TOK_COLOR_GLASS_BORDER: u32 = 0xFF2E_3346;  // Glass Panel Border
pub const TOK_COLOR_ACCENT: u32 = 0xFF7C_6CFF;        // Indigo Accent (#7C6CFF)
pub const TOK_COLOR_ALERT: u32 = 0xFFFF_6B6B;         // Red Alert (#FF6B6B)
pub const TOK_COLOR_OK: u32 = 0xFF4C_D9A6;            // Green OK (#4CD9A6)
pub const TOK_COLOR_TEXT_0: u32 = 0xFFF2_F3F7;        // Primary White Text
pub const TOK_COLOR_TEXT_1: u32 = 0xFF9B_A0AE;        // Secondary Muted Text

/// Minimal 8x16 ASCII bitmap font table
static FONT_8X16_MINIMAL: [u8; 16 * 56] = [
    // 0: ' ' (32)
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    // 1: '-' (45)
    0,0,0,0,0,0,0,0x3c,0x3c,0,0,0,0,0,0,0,
    // 2: '.' (46)
    0,0,0,0,0,0,0,0,0,0,0,0x18,0x18,0,0,0,
    // 3: '/' (47)
    0,0,0x02,0x06,0x0c,0x18,0x30,0x60,0xc0,0x80,0,0,0,0,0,0,
    // 4..13: '0'..'9' (48..57)
    0,0,0x3c,0x66,0x6e,0x76,0x66,0x66,0x66,0x3c,0,0,0,0,0,0, // 0
    0,0,0x18,0x38,0x18,0x18,0x18,0x18,0x18,0x7e,0,0,0,0,0,0, // 1
    0,0,0x3c,0x66,0x06,0x0c,0x18,0x30,0x60,0x7e,0,0,0,0,0,0, // 2
    0,0,0x3c,0x66,0x06,0x1c,0x06,0x06,0x66,0x3c,0,0,0,0,0,0, // 3
    0,0,0x0c,0x1c,0x3c,0x6c,0xcc,0xfe,0x0c,0x0c,0,0,0,0,0,0, // 4
    0,0,0x7e,0x60,0x60,0x7c,0x06,0x06,0x66,0x3c,0,0,0,0,0,0, // 5
    0,0,0x3c,0x66,0x60,0x7c,0x66,0x66,0x66,0x3c,0,0,0,0,0,0, // 6
    0,0,0x7e,0x06,0x0c,0x18,0x30,0x30,0x30,0x30,0,0,0,0,0,0, // 7
    0,0,0x3c,0x66,0x66,0x3c,0x66,0x66,0x66,0x3c,0,0,0,0,0,0, // 8
    0,0,0x3c,0x66,0x66,0x66,0x3e,0x06,0x66,0x3c,0,0,0,0,0,0, // 9
    // 14: ':' (58)
    0,0,0,0x18,0x18,0,0,0x18,0x18,0,0,0,0,0,0,0,
    // 15: '=' (61)
    0,0,0,0,0x7e,0,0x7e,0,0,0,0,0,0,0,0,0,
    // 16..41: 'A'..'Z' (65..90)
    0,0,0x18,0x3c,0x66,0x66,0x7e,0x66,0x66,0x66,0,0,0,0,0,0, // A
    0,0,0x7c,0x66,0x66,0x7c,0x66,0x66,0x66,0x7c,0,0,0,0,0,0, // B
    0,0,0x3c,0x66,0x60,0x60,0x60,0x60,0x66,0x3c,0,0,0,0,0,0, // C
    0,0,0x78,0x6c,0x66,0x66,0x66,0x66,0x6c,0x78,0,0,0,0,0,0, // D
    0,0,0x7e,0x60,0x60,0x7c,0x60,0x60,0x60,0x7e,0,0,0,0,0,0, // E
    0,0,0x7e,0x60,0x60,0x7c,0x60,0x60,0x60,0x60,0,0,0,0,0,0, // F
    0,0,0x3c,0x66,0x60,0x6e,0x66,0x66,0x66,0x3a,0,0,0,0,0,0, // G
    0,0,0x66,0x66,0x66,0x7e,0x66,0x66,0x66,0x66,0,0,0,0,0,0, // H
    0,0,0x3c,0x18,0x18,0x18,0x18,0x18,0x18,0x3c,0,0,0,0,0,0, // I
    0,0,0x0e,0x06,0x06,0x06,0x06,0x66,0x66,0x3c,0,0,0,0,0,0, // J
    0,0,0x66,0x6c,0x78,0x70,0x78,0x6c,0x66,0x66,0,0,0,0,0,0, // K
    0,0,0x60,0x60,0x60,0x60,0x60,0x60,0x60,0x7e,0,0,0,0,0,0, // L
    0,0,0x63,0x77,0x7f,0x6b,0x63,0x63,0x63,0x63,0,0,0,0,0,0, // M
    0,0,0x66,0x76,0x7e,0x7e,0x6e,0x66,0x66,0x66,0,0,0,0,0,0, // N
    0,0,0x3c,0x66,0x66,0x66,0x66,0x66,0x66,0x3c,0,0,0,0,0,0, // O
    0,0,0x7c,0x66,0x66,0x7c,0x60,0x60,0x60,0x60,0,0,0,0,0,0, // P
    0,0,0x3c,0x66,0x66,0x66,0x66,0x6e,0x3c,0x0e,0,0,0,0,0,0, // Q
    0,0,0x7c,0x66,0x66,0x7c,0x78,0x6c,0x66,0x66,0,0,0,0,0,0, // R
    0,0,0x3c,0x66,0x60,0x3c,0x06,0x06,0x66,0x3c,0,0,0,0,0,0, // S
    0,0,0x7e,0x18,0x18,0x18,0x18,0x18,0x18,0x18,0,0,0,0,0,0, // T
    0,0,0x66,0x66,0x66,0x66,0x66,0x66,0x66,0x3c,0,0,0,0,0,0, // U
    0,0,0x66,0x66,0x66,0x66,0x66,0x3c,0x18,0x18,0,0,0,0,0,0, // V
    0,0,0x63,0x63,0x63,0x6b,0x7f,0x77,0x63,0x63,0,0,0,0,0,0, // W
    0,0,0x66,0x66,0x3c,0x18,0x18,0x3c,0x66,0x66,0,0,0,0,0,0, // X
    0,0,0x66,0x66,0x66,0x3c,0x18,0x18,0x18,0x18,0,0,0,0,0,0, // Y
    0,0,0x7e,0x06,0x0c,0x18,0x30,0x60,0x60,0x7e,0,0,0,0,0,0, // Z
    // 42: '[' (91)
    0,0,0x3c,0x30,0x30,0x30,0x30,0x30,0x30,0x3c,0,0,0,0,0,0,
    // 43: ']' (93)
    0,0,0x3c,0x0c,0x0c,0x0c,0x0c,0x0c,0x0c,0x3c,0,0,0,0,0,0,
    // 44: '>' (62)
    0,0,0x60,0x30,0x18,0x0c,0x18,0x30,0x60,0,0,0,0,0,0,0,
    // 45: '<' (60)
    0,0,0x06,0x0c,0x18,0x30,0x18,0x0c,0x06,0,0,0,0,0,0,0,
    // 46: '_' (95)
    0,0,0,0,0,0,0,0,0,0,0,0,0,0x7e,0x7e,0,
    // 47: '%' (37)
    0,0,0x62,0x64,0x08,0x10,0x20,0x4c,0x46,0,0,0,0,0,0,0,
    // 48: '+' (43)
    0,0,0,0x18,0x18,0x7e,0x7e,0x18,0x18,0,0,0,0,0,0,0,
    // 49: '#' (35)
    0,0,0x24,0x24,0x7e,0x24,0x7e,0x24,0x24,0,0,0,0,0,0,0,
    // 50: '(' (40)
    0,0,0x0c,0x18,0x30,0x30,0x30,0x30,0x30,0x18,0x0c,0,0,0,0,0,
    // 51: ')' (41)
    0,0,0x30,0x18,0x0c,0x0c,0x0c,0x0c,0x0c,0x18,0x30,0,0,0,0,0,
    // 52: ',' (44)
    0,0,0,0,0,0,0,0,0,0,0,0x18,0x18,0x08,0x10,0,
    // 53: '!' (33)
    0,0,0x18,0x18,0x18,0x18,0x18,0x18,0,0x18,0x18,0,0,0,0,0,
    // 54: '?' (63)
    0,0,0x3c,0x66,0x06,0x0c,0x18,0x18,0,0x18,0x18,0,0,0,0,0,
    // 55: '*' (42)
    0,0,0,0x66,0x3c,0xff,0x3c,0x66,0,0,0,0,0,0,0,0,
];

#[cfg(test)]
use super::touch_controller_core::{get_simulated_input_count, record_simulated_touch_event, SIMULATED_TOUCH_ID};
#[cfg(not(test))]
use super::touch_controller_core::{record_capacitive_touch_event, KernelTouchControllerHarness};
use super::touch_controller_core::{
    focus_center, get_event_source_counts, get_key_levels, hit_test_target_index,
    screen_targets, AppScreen, KernelTouchAction, KernelTouchPoint, PointerEvent, PointerKind,
    PointerSource, UiTouchAction, CAPACITIVE_TOUCH_ID, K58_EVENT_LONG_TAP_ID,
    K58_EVENT_SHORT_NEXT_ID,
};
const CAPACITIVE_POLL_TAG_ID: u32 = 0x11;

pub struct HardwareScreenPainter {
    fb_base: *mut u32,
    width: usize,
    height: usize,
    clip: Option<(usize, usize, usize, usize)>,
    zoom_percent: u16,
    view_ox: usize,
    view_oy: usize,
    readable: bool,
    #[cfg(test)]
    pub writes: usize,
    #[cfg(test)]
    pub oob_attempts: usize,
}

impl HardwareScreenPainter {
    #[cfg(not(test))]
    pub fn new(fb_base: usize) -> Self {
        Self {
            fb_base: crate::mm::page_table::phys_to_kernel_ptr::<u32>(fb_base),
            width: HANOIP_PANEL_WIDTH,
            height: HANOIP_PANEL_HEIGHT,
            clip: None,
            zoom_percent: 100,
            view_ox: 0,
            view_oy: 0,
            readable: false,
        }
    }

    /// Construct a painter over a cached Normal-WB shadow composition buffer in kernel RAM.
    #[cfg(not(test))]
    pub unsafe fn from_raw_ptr(fb_ptr: *mut u32) -> Self {
        Self {
            fb_base: fb_ptr,
            width: HANOIP_PANEL_WIDTH,
            height: HANOIP_PANEL_HEIGHT,
            clip: None,
            zoom_percent: 100,
            view_ox: 0,
            view_oy: 0,
            readable: true,
        }
    }

    #[cfg(test)]
    pub unsafe fn from_host_buffer(buf: &mut [u32], width: usize, height: usize) -> Self {
        assert!(buf.len() >= width.saturating_mul(height));
        Self {
            fb_base: buf.as_mut_ptr(),
            width,
            height,
            clip: None,
            zoom_percent: 100,
            view_ox: 0,
            view_oy: 0,
            readable: true,
            writes: 0,
            oob_attempts: 0,
        }
    }

    pub fn set_clip(&mut self, clip: Option<(usize, usize, usize, usize)>) {
        self.clip = clip;
    }

    pub fn set_viewport(&mut self, zoom_percent: u16, origin_x: u32, origin_y: u32) {
        self.zoom_percent = zoom_percent.clamp(100, 400);
        self.view_ox = origin_x as usize;
        self.view_oy = origin_y as usize;
    }

    pub unsafe fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        if w == 0 || h == 0 {
            return;
        }
        let (mut sx, mut sy, mut x_end, mut y_end) = if self.zoom_percent <= 100 {
            if x >= self.width || y >= self.height {
                #[cfg(test)]
                {
                    self.oob_attempts = self.oob_attempts.saturating_add(1);
                }
                return;
            }
            (
                x,
                y,
                core::cmp::min(x.saturating_add(w), self.width),
                core::cmp::min(y.saturating_add(h), self.height),
            )
        } else {
            let z = self.zoom_percent as isize;
            let ox = self.view_ox as isize;
            let oy = self.view_oy as isize;
            let px0 = ((x as isize - ox) * z) / 100;
            let py0 = ((y as isize - oy) * z) / 100;
            let px1 = (((x + w) as isize - ox) * z) / 100;
            let py1 = (((y + h) as isize - oy) * z) / 100;
            if px1 <= 0 || py1 <= 0 || px0 >= self.width as isize || py0 >= self.height as isize {
                return;
            }
            (
                px0.max(0) as usize,
                py0.max(0) as usize,
                px1.min(self.width as isize) as usize,
                py1.min(self.height as isize) as usize,
            )
        };

        if let Some((cx, cy, cw, ch)) = self.clip {
            sx = core::cmp::max(sx, cx);
            sy = core::cmp::max(sy, cy);
            x_end = core::cmp::min(x_end, cx.saturating_add(cw));
            y_end = core::cmp::min(y_end, cy.saturating_add(ch));
        }
        if sx >= x_end || sy >= y_end {
            return;
        }

        for row in sy..y_end {
            let offset = row * self.width + sx;
            let span = x_end - sx;
            let row_slice = core::slice::from_raw_parts_mut(self.fb_base.add(offset), span);
            row_slice.fill(color);
            #[cfg(test)]
            {
                self.writes = self.writes.saturating_add(span);
            }
        }
    }

    pub unsafe fn draw_glass_card(&mut self, x: usize, y: usize, w: usize, h: usize, bg_color: u32, border_color: u32) {
        self.fill_rect(x, y, w, h, bg_color);
        self.fill_rect(x, y, w, 2, border_color);
        self.fill_rect(x, y + h.saturating_sub(2), w, 2, border_color);
        self.fill_rect(x, y, 2, h, border_color);
        self.fill_rect(x + w.saturating_sub(2), y, 2, h, border_color);
    }

    pub unsafe fn draw_border(&mut self, x: usize, y: usize, w: usize, h: usize, t: usize, color: u32) {
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h.saturating_sub(t), w, t, color);
        self.fill_rect(x, y, t, h, color);
        self.fill_rect(x + w.saturating_sub(t), y, t, h, color);
    }

    pub unsafe fn draw_char(&mut self, x: usize, y: usize, c: u8, color: u32, scale: usize) {
        if x >= self.width || y >= self.height {
            return;
        }
        let glyph_idx = match c {
            b' ' => 0,
            b'-' => 1,
            b'.' => 2,
            b'/' => 3,
            b'0'..=b'9' => 4 + (c - b'0') as usize,
            b':' => 14,
            b'=' => 15,
            b'A'..=b'Z' => 16 + (c - b'A') as usize,
            b'a'..=b'z' => 16 + (c - b'a') as usize,
            b'[' => 42,
            b']' => 43,
            b'>' => 44,
            b'<' => 45,
            b'_' => 46,
            b'%' => 47,
            b'+' => 48,
            b'#' => 49,
            b'(' => 50,
            b')' => 51,
            b',' => 52,
            b'!' => 53,
            b'?' => 54,
            b'*' => 55,
            _ => 0,
        };

        let glyph = &FONT_8X16_MINIMAL[glyph_idx * 16..(glyph_idx + 1) * 16];

        for (row, &byte) in glyph.iter().enumerate() {
            if byte == 0 {
                continue;
            }
            let mut col = 0usize;
            while col < 8 {
                if (byte & (0x80 >> col)) != 0 {
                    let start = col;
                    col += 1;
                    while col < 8 && (byte & (0x80 >> col)) != 0 {
                        col += 1;
                    }
                    self.fill_rect(
                        x + start * scale,
                        y + row * scale,
                        (col - start) * scale,
                        scale,
                        color,
                    );
                } else {
                    col += 1;
                }
            }
        }
    }

    pub unsafe fn draw_string(&mut self, x: usize, y: usize, text: &str, color: u32, scale: usize) {
        let mut cur_x = x;
        for b in text.bytes() {
            if cur_x >= self.width {
                break;
            }
            self.draw_char(cur_x, y, b, color, scale);
            cur_x = cur_x.saturating_add(8 * scale + 2);
        }
    }

    pub unsafe fn draw_centered_string(
        &mut self,
        rx: usize,
        ry: usize,
        rw: usize,
        rh: usize,
        text: &str,
        color: u32,
        scale: usize,
    ) {
        let char_adv = 8 * scale + 2;
        let text_w = if text.is_empty() { 0 } else { text.len() * char_adv - 2 };
        let text_h = 10 * scale;
        let px = rx + rw.saturating_sub(text_w) / 2;
        let py = ry + rh.saturating_sub(text_h) / 2;
        self.draw_string(px, py, text, color, scale);
    }

    pub unsafe fn draw_line_segment(
        &mut self,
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
        // Sample cleanly at 2px step to keep rendering fast and deterministic
        let inc = if steps > 40 { (steps / 40).max(1) } else { 1 };
        let mut i = 0usize;
        while i <= steps {
            let px = (x0 as isize + (dx * i as isize) / steps as isize).max(0) as usize;
            let py = (y0 as isize + (dy * i as isize) / steps as isize).max(0) as usize;
            self.fill_rect(px.saturating_sub(half), py.saturating_sub(half), thickness, thickness, color);
            i += inc;
        }
    }
}

impl crate::ui::PixelSurface for HardwareScreenPainter {
    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    #[inline]
    fn read_pixel(&self, x: usize, y: usize) -> Option<u32> {
        if !self.readable || self.zoom_percent > 100 || x >= self.width || y >= self.height {
            return None;
        }
        // SAFETY: `self.readable` guarantees cached RAM backing and `x < self.width && y < self.height`.
        let val = unsafe { core::ptr::read(self.fb_base.add(y * self.width + x)) };
        Some(val)
    }

    #[inline]
    fn is_clipped(&self) -> bool {
        self.clip.is_some()
    }

    fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        // SAFETY: Coordinates are bounds-checked and clamped inside `HardwareScreenPainter::fill_rect`.
        unsafe {
            HardwareScreenPainter::fill_rect(self, x, y, w, h, color);
        }
    }

    fn blit_row(&mut self, x: usize, y: usize, row: &[u32]) {
        if row.is_empty() {
            return;
        }
        if self.zoom_percent > 100 {
            for (i, &c) in row.iter().enumerate() {
                // SAFETY: `fill_rect` clamps viewport-transformed coordinates to panel dimensions and `self.clip`.
                unsafe {
                    HardwareScreenPainter::fill_rect(self, x.saturating_add(i), y, 1, 1, c);
                }
            }
            return;
        }
        if x >= self.width || y >= self.height {
            #[cfg(test)]
            {
                self.oob_attempts = self.oob_attempts.saturating_add(1);
            }
            return;
        }
        let mut sx = x;
        let mut x_end = core::cmp::min(x.saturating_add(row.len()), self.width);
        if let Some((cx, cy, cw, ch)) = self.clip {
            if y < cy || y >= cy.saturating_add(ch) {
                return;
            }
            sx = core::cmp::max(sx, cx);
            x_end = core::cmp::min(x_end, cx.saturating_add(cw));
        }
        if sx >= x_end {
            return;
        }
        let span = x_end - sx;
        let src_off = sx - x;
        let fb_off = y * self.width + sx;
        // SAFETY: `sx < x_end <= self.width` and `y < self.height`, so `fb_off..fb_off + span` stays inside the mapped framebuffer.
        unsafe {
            let dst = core::slice::from_raw_parts_mut(self.fb_base.add(fb_off), span);
            dst.copy_from_slice(&row[src_off..src_off + span]);
        }
        #[cfg(test)]
        {
            self.writes = self.writes.saturating_add(span);
        }
    }

    fn draw_char(&mut self, x: usize, y: usize, c: u8, color: u32, scale: usize) {
        if x >= self.width || y >= self.height || scale == 0 {
            return;
        }
        if let Some((cx, cy, cw, ch)) = self.clip {
            let gw = 8usize.saturating_mul(scale);
            let gh = 16usize.saturating_mul(scale);
            if x.saturating_add(gw) <= cx
                || x >= cx.saturating_add(cw)
                || y.saturating_add(gh) <= cy
                || y >= cy.saturating_add(ch)
            {
                return;
            }
        }
        let glyph = crate::ui::font::glyph_bitmap(c);
        for (row, &byte) in glyph.iter().enumerate() {
            if byte == 0 {
                continue;
            }
            let mut col = 0usize;
            while col < 8 {
                if (byte & (0x80 >> col)) != 0 {
                    let run_start = col;
                    while col < 8 && (byte & (0x80 >> col)) != 0 {
                        col += 1;
                    }
                    let span = (col - run_start) * scale;
                    unsafe {
                        HardwareScreenPainter::fill_rect(
                            self,
                            x + run_start * scale,
                            y + row * scale,
                            span,
                            scale,
                            color,
                        );
                    }
                } else {
                    col += 1;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    IndigoDark,
    OledContrast,
    AmberNight,
}

impl ThemeMode {
    pub const fn next(self) -> Self {
        match self {
            Self::IndigoDark => Self::OledContrast,
            Self::OledContrast => Self::AmberNight,
            Self::AmberNight => Self::IndigoDark,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::IndigoDark => "INDIGO DARK",
            Self::OledContrast => "OLED CONTRAST",
            Self::AmberNight => "AMBER NIGHT",
        }
    }

    pub const fn palette(self) -> ThemePalette {
        match self {
            Self::IndigoDark => ThemePalette {
                base0: TOK_COLOR_BASE_0,
                base1: TOK_COLOR_BASE_1,
                glass_bg: TOK_COLOR_GLASS_BG,
                glass_border: TOK_COLOR_GLASS_BORDER,
                accent: TOK_COLOR_ACCENT,
                ok: TOK_COLOR_OK,
                alert: TOK_COLOR_ALERT,
                text0: TOK_COLOR_TEXT_0,
                text1: TOK_COLOR_TEXT_1,
            },
            Self::OledContrast => ThemePalette {
                base0: 0xFF00_0000,
                base1: 0xFF0A_0C10,
                glass_bg: 0xFF10_131A,
                glass_border: 0xFF4A_5578,
                accent: 0xFF38_BDF8,
                ok: 0xFF22_E58A,
                alert: 0xFFFF_5252,
                text0: 0xFFFF_FFFF,
                text1: 0xFFB8_C2D8,
            },
            Self::AmberNight => ThemePalette {
                base0: 0xFF12_0D08,
                base1: 0xFF1C_140C,
                glass_bg: 0xFF24_1A10,
                glass_border: 0xFF4A_3520,
                accent: 0xFFFF_B020,
                ok: 0xFF6E_DF9A,
                alert: 0xFFFF_6448,
                text0: 0xFFFF_F3E0,
                text1: 0xFFC7_A882,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub base0: u32,
    pub base1: u32,
    pub glass_bg: u32,
    pub glass_border: u32,
    pub accent: u32,
    pub ok: u32,
    pub alert: u32,
    pub text0: u32,
    pub text1: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReticleMode {
    Always,
    PressOrK58,
}

impl ReticleMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Always => Self::PressOrK58,
            Self::PressOrK58 => Self::Always,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "ALWAYS VISIBLE",
            Self::PressOrK58 => "PRESS / K58 ONLY",
        }
    }
}

pub const fn locale_screen_title(scr: AppScreen, locale: usize) -> &'static str {
    match (locale % 3, scr) {
        (1, AppScreen::Home) => "MUKHYA / HOME",
        (1, AppScreen::QuickSettings) => "TVARIT VYAVASTHA",
        (1, AppScreen::Settings) => "VYAVASTHA / SETTINGS",
        (1, AppScreen::AboutDevice) => "KARUVI PARICHAY",
        (1, AppScreen::HardwareDiagnostics) => "YANTRA PARIKSHA",
        (1, AppScreen::DisplayTest) => "PRADARSHAN PARIKSHA",
        (1, AppScreen::TouchTest) => "SPARSH PARIKSHA",
        (2, AppScreen::Home) => "MUGAPPU / HOME",
        (2, AppScreen::QuickSettings) => "VIRAIVU AMAIPPU",
        (2, AppScreen::Settings) => "AMAIPPU / SETTINGS",
        (2, AppScreen::AboutDevice) => "KARUVI VIVARAM",
        (2, AppScreen::HardwareDiagnostics) => "VANKARUVI SODHANAI",
        (2, AppScreen::DisplayTest) => "THIRAI SODHANAI",
        (2, AppScreen::TouchTest) => "THODU SODHANAI",
        _ => scr.title(),
    }
}

const fn locale_back_label(locale: usize) -> &'static str {
    match locale % 3 {
        1 => "< PEECHE",
        2 => "< PIN",
        _ => "< BACK",
    }
}

const fn locale_home_label(locale: usize) -> &'static str {
    match locale % 3 {
        1 => "MUKHYA",
        2 => "MUGAPPU",
        _ => "HOME",
    }
}

#[cfg(not(test))]
fn telemetry_display_panel() -> (bool, &'static str) {
    let dr = super::display_panel::display_panel_report();
    (dr.verified, dr.dsi_mode.as_str())
}

#[cfg(test)]
fn telemetry_display_panel() -> (bool, &'static str) {
    (false, "UNAVAILABLE (HOST)")
}

#[cfg(not(test))]
fn telemetry_backlight() -> (&'static str, &'static str) {
    let dr = super::display_panel::display_panel_report();
    (dr.backlight_mode.as_str(), dr.backlight_hw_status.as_label())
}

#[cfg(test)]
fn telemetry_backlight() -> (&'static str, &'static str) {
    ("DTBO Pending", "Pref Saved (Host / No HW)")
}

#[cfg(not(test))]
#[inline(always)]
fn pet_watchdog() {
    crate::hal::platform::qcom_watchdog::pet();
}

#[cfg(test)]
#[inline(always)]
fn pet_watchdog() {}

#[cfg(not(test))]
fn telemetry_ufs_ready() -> bool {
    let ufs_rep = super::ufs_hanoip::ufs_report();
    ufs_rep.bootloader_left_ufs_initialized()
        && ufs_rep.status == super::ufs_hanoip::UfsProbeStatus::ReadOnlyVerified
}

#[cfg(test)]
fn telemetry_ufs_ready() -> bool {
    false
}

#[cfg(not(test))]
fn telemetry_ufs_u0() -> super::ufs_hanoip::UfsHanoipReport {
    super::ufs_hanoip::ufs_report()
}

#[cfg(not(test))]
fn telemetry_cntfrq_hz() -> u64 {
    super::hanoip::sp72_report().cntfrq_hz
}

#[cfg(test)]
fn telemetry_cntfrq_hz() -> u64 {
    19_200_000
}

#[cfg(not(test))]
fn telemetry_total_ram_mb() -> u64 {
    let inv = crate::mm::HARDWARE_INVENTORY.lock();
    inv.dtb.total_ram_bytes / (1024 * 1024)
}

#[cfg(test)]
fn telemetry_total_ram_mb() -> u64 {
    0
}

#[cfg(not(test))]
fn telemetry_irq_ticks_and_gic() -> (u64, bool) {
    (crate::interrupts::get_ticks(), crate::drivers::gicv3::is_irq_dispatch_ready())
}

#[cfg(test)]
fn telemetry_irq_ticks_and_gic() -> (u64, bool) {
    (0, false)
}

#[cfg(not(test))]
fn init_finalized_touch_subsystem(touch_harness: &mut KernelTouchControllerHarness) {
    // Hardened touchscreen boundary (`29e34ad` / `indos-touchscreen-operational`):
    // Initialize touch GPIO pins and ILI7807S controller unconditionally before storage or
    // wireless probes so touch never depends on UFS, RPMh, Modem, Wi-Fi, BT, or QMI state.
    touch_harness.init_hardware_pins();
    let rep = super::ilitek_tddi::probe_and_init_touch();
    if !rep.ap_ready {
        delay_ms(20);
        touch_harness.init_hardware_pins();
        let _ = super::ilitek_tddi::probe_and_init_touch();
    }
}

#[cfg(not(test))]
fn reprobe_touch_ic_action() {
    let mut harness = KernelTouchControllerHarness::new();
    init_finalized_touch_subsystem(&mut harness);
}

#[cfg(test)]
fn reprobe_touch_ic_action() {
    // Host emulator tests keep hardware bring-up unmocked and truthful (never faking TOUCH OK).
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn read_cntfrq_safe() -> u64 {
    let freq: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
    }
    freq
}

#[cfg(not(target_arch = "aarch64"))]
#[inline(always)]
fn read_cntfrq_safe() -> u64 {
    0
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn read_cntpct_safe() -> u64 {
    let cnt: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) cnt, options(nomem, nostack));
    }
    cnt
}

#[cfg(not(target_arch = "aarch64"))]
#[inline(always)]
fn read_cntpct_safe() -> u64 {
    0
}

fn delay_ms_freq(ms: u32, timer_freq: u64) {
    let cnt_start = read_cntpct_safe();
    let ticks_per_ms = if timer_freq >= 1000 { timer_freq / 1000 } else { 0 };
    let target_ticks = (ms as u64).saturating_mul(ticks_per_ms);
    let max_spins = (ms as u64).saturating_mul(200_000);
    let mut spins = 0u64;

    while spins < max_spins {
        if target_ticks > 0 {
            let cnt_now = read_cntpct_safe();
            if cnt_now.wrapping_sub(cnt_start) >= target_ticks {
                break;
            }
        }
        spins += 1;
        pet_watchdog();
        core::hint::spin_loop();
    }
}

pub fn delay_ms(ms: u32) {
    delay_ms_freq(ms, read_cntfrq_safe());
}

fn format_dec_u64(mut val: u64, buf: &mut [u8; 20]) -> &str {
    if val == 0 {
        buf[19] = b'0';
        return core::str::from_utf8(&buf[19..]).unwrap_or("0");
    }
    let mut i = 20;
    while val > 0 && i > 0 {
        i -= 1;
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("0")
}

fn format_hex32(val: u64, buf: &mut [u8; 10]) -> &str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    buf[0] = b'0';
    buf[1] = b'X';
    for idx in 0..8 {
        let nibble = ((val >> ((7 - idx) * 4)) & 0xF) as usize;
        buf[2 + idx] = HEX[nibble];
    }
    core::str::from_utf8(buf).unwrap_or("0X00000000")
}

fn format_bytes_hex<'a>(bytes: &[u8], buf: &'a mut [u8; 24]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && pos < 24 {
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

fn format_16_bytes_hex<'a>(bytes: &[u8], buf: &'a mut [u8; 48]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = 0usize;
    let take = core::cmp::min(bytes.len(), 16);
    for (idx, &b) in bytes[..take].iter().enumerate() {
        if idx > 0 && pos < 48 {
            buf[pos] = b' ';
            pos += 1;
        }
        if pos + 2 <= 48 {
            buf[pos] = HEX[(b >> 4) as usize];
            buf[pos + 1] = HEX[(b & 0xF) as usize];
            pos += 2;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

unsafe fn draw_labeled_u64_line(
    painter: &mut HardwareScreenPainter,
    x: usize,
    y: usize,
    prefix: &str,
    val: u64,
    suffix: &str,
    color: u32,
) {
    let mut num_buf = [0u8; 20];
    let num_str = format_dec_u64(val, &mut num_buf);
    painter.draw_string(x, y, prefix, color, 2);
    let num_x = x + prefix.len() * 18;
    painter.draw_string(num_x, y, num_str, color, 2);
    if !suffix.is_empty() {
        let suf_x = num_x + num_str.len() * 18;
        painter.draw_string(suf_x, y, suffix, color, 2);
    }
}

unsafe fn draw_kv_str(
    painter: &mut HardwareScreenPainter,
    x: usize,
    y: usize,
    key: &str,
    val: &str,
    key_col: u32,
    val_col: u32,
) {
    painter.draw_string(x, y, key, key_col, 2);
    painter.draw_string(x + key.len() * 18, y, val, val_col, 2);
}

/// Legacy engineering splash retained as rollback fallback per Implementation Discipline.
#[cfg(not(test))]
#[allow(dead_code)]
pub unsafe fn legacy_paint_indos_hardware_splash() {
    for &fb_addr in &[HANOIP_SPLASH_FB_PRIMARY, HANOIP_SPLASH_FB_SECONDARY] {
        let mut painter = HardwareScreenPainter::new(fb_addr);
        painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT, TOK_COLOR_BASE_0);

        // Header Title
        painter.draw_string(60, 400, "IND OS", TOK_COLOR_OK, 6);
        painter.draw_string(60, 520, "SOVEREIGN ARM64 MICROKERNEL (INDK)", TOK_COLOR_TEXT_0, 2);
        painter.draw_string(60, 570, "QUALCOMM SM7150 / MOTOROLA MOTO G60", TOK_COLOR_TEXT_1, 2);

        painter.fill_rect(60, 620, HANOIP_PANEL_WIDTH - 120, 2, TOK_COLOR_GLASS_BORDER);

        painter.draw_string(60, 660, "PREPARING IND SURFACE V2...", TOK_COLOR_ACCENT, 2);
        painter.draw_string(60, 710, "WATCHDOG SAFE GUARD... OK", TOK_COLOR_OK, 2);
        painter.draw_string(60, 760, "DISPLAY PANEL... READY", TOK_COLOR_OK, 2);
        painter.draw_string(60, 810, "MMU HANDOVER... DONE", TOK_COLOR_TEXT_0, 2);
    }
}

/// Official Ind OS early-boot Act 1 ("Zero: The Beginning") splash on both CONT_SPLASH framebuffers.
#[cfg(not(test))]
pub unsafe fn paint_indos_hardware_splash() {
    for &fb_addr in &[HANOIP_SPLASH_FB_PRIMARY, HANOIP_SPLASH_FB_SECONDARY] {
        let mut painter = HardwareScreenPainter::new(fb_addr);
        painter.set_clip(None);
        painter.set_viewport(100, 0, 0);
        crate::ui::render_early_zero_splash(&mut painter);
    }
}

pub const UI_NAV_STACK_CAP: usize = 8;
pub const TOUCH_TRAIL_CAP: usize = 32;

pub struct ShellUiState {
    pub screen: AppScreen,
    pub prev_screen: AppScreen,
    pub nav_stack: [AppScreen; UI_NAV_STACK_CAP],
    pub nav_depth: usize,
    pub focus_idx: usize,
    pub locale_idx: usize,
    pub theme: ThemeMode,
    pub reticle_mode: ReticleMode,
    pub advisor_armed: bool,
    pub display_pattern: usize,
    pub pointer_x: u32,
    pub pointer_y: u32,
    pub pointer_down: bool,
    pub captured_target_idx: Option<usize>,
    pub pointer_source: PointerSource,
    pub recent_pts: [(u32, u32, PointerSource, bool); TOUCH_TRAIL_CAP],
    pub recent_count: usize,
    pub stroke_count: u32,
    pub sample_count: u32,
    pub status_feedback: &'static str,
}

impl ShellUiState {
    pub fn new() -> Self {
        let (px, py) = focus_center(AppScreen::Home, 0);
        Self {
            screen: AppScreen::Home,
            prev_screen: AppScreen::Home,
            nav_stack: [AppScreen::Home; UI_NAV_STACK_CAP],
            nav_depth: 0,
            focus_idx: 0,
            locale_idx: 0,
            theme: ThemeMode::IndigoDark,
            reticle_mode: ReticleMode::Always,
            advisor_armed: true,
            display_pattern: 0,
            pointer_x: px,
            pointer_y: py,
            pointer_down: false,
            captured_target_idx: None,
            pointer_source: PointerSource::K58Virtual,
            recent_pts: [(0, 0, PointerSource::None, false); TOUCH_TRAIL_CAP],
            recent_count: 0,
            stroke_count: 0,
            sample_count: 0,
            status_feedback: "READY",
        }
    }

    pub const fn palette(&self) -> ThemePalette {
        self.theme.palette()
    }

    pub fn navigate_to(&mut self, next: AppScreen) {
        if self.screen != next {
            self.prev_screen = self.screen;
            if self.nav_depth < UI_NAV_STACK_CAP {
                self.nav_stack[self.nav_depth] = self.screen;
                self.nav_depth += 1;
            } else {
                for i in 1..UI_NAV_STACK_CAP {
                    self.nav_stack[i - 1] = self.nav_stack[i];
                }
                self.nav_stack[UI_NAV_STACK_CAP - 1] = self.screen;
            }
            self.screen = next;
        }
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn navigate_back(&mut self) {
        let target = if self.nav_depth > 0 {
            self.nav_depth -= 1;
            self.nav_stack[self.nav_depth]
        } else if self.prev_screen != self.screen {
            let p = self.prev_screen;
            self.prev_screen = AppScreen::Home;
            p
        } else {
            AppScreen::Home
        };
        if self.screen != target {
            self.prev_screen = if self.nav_depth > 0 {
                self.nav_stack[self.nav_depth - 1]
            } else {
                AppScreen::Home
            };
            self.screen = target;
        }
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn navigate_home(&mut self) {
        self.nav_depth = 0;
        self.prev_screen = AppScreen::Home;
        self.screen = AppScreen::Home;
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn cancel_pointer(&mut self) {
        self.pointer_down = false;
        self.captured_target_idx = None;
        self.status_feedback = "POINTER CANCELLED";
    }

    pub fn record_canvas_point(&mut self, x: u32, y: u32, src: PointerSource, connected: bool) {
        for i in (1..TOUCH_TRAIL_CAP).rev() {
            self.recent_pts[i] = self.recent_pts[i - 1];
        }
        self.recent_pts[0] = (x, y, src, connected);
        if self.recent_count < TOUCH_TRAIL_CAP {
            self.recent_count += 1;
        }
        self.sample_count = self.sample_count.saturating_add(1);
        if !connected {
            self.stroke_count = self.stroke_count.saturating_add(1);
        }
    }
}

fn execute_ui_action(ui: &mut ShellUiState, action: UiTouchAction, src: PointerSource) {
    match action {
        UiTouchAction::OpenScreen(scr) => {
            ui.navigate_to(scr);
            ui.status_feedback = locale_screen_title(scr, ui.locale_idx);
        }
        UiTouchAction::NavBack => {
            ui.navigate_back();
            ui.status_feedback = "BACK";
        }
        UiTouchAction::NavHome => {
            ui.navigate_home();
            ui.status_feedback = "HOME";
        }
        UiTouchAction::SelectLocale(loc) => {
            ui.locale_idx = loc % 3;
            ui.status_feedback = match ui.locale_idx {
                1 => "LANGUAGE: HINDI",
                2 => "LANGUAGE: TAMIL",
                _ => "LANGUAGE: ENGLISH",
            };
        }
        UiTouchAction::CycleLocale => {
            ui.locale_idx = (ui.locale_idx + 1) % 3;
            ui.status_feedback = match ui.locale_idx {
                1 => "LANGUAGE: HINDI",
                2 => "LANGUAGE: TAMIL",
                _ => "LANGUAGE: ENGLISH",
            };
        }
        UiTouchAction::CycleTheme => {
            ui.theme = ui.theme.next();
            ui.status_feedback = ui.theme.label();
        }
        UiTouchAction::TogglePointerVisible => {
            ui.reticle_mode = ui.reticle_mode.toggle();
            ui.status_feedback = ui.reticle_mode.label();
        }
        UiTouchAction::ToggleAdvisor => {
            ui.advisor_armed = !ui.advisor_armed;
            ui.status_feedback = if ui.advisor_armed {
                "ADVISOR: ARMED"
            } else {
                "ADVISOR: PAUSED"
            };
        }
        UiTouchAction::ReprobeTouchIc => {
            reprobe_touch_ic_action();
            ui.status_feedback = "PROBE COMPLETE";
        }
        UiTouchAction::NextDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 1) % 4;
            ui.status_feedback = "PATTERN NEXT";
        }
        UiTouchAction::PrevDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 3) % 4;
            ui.status_feedback = "PATTERN PREV";
        }
        UiTouchAction::ClearTouchPad => {
            ui.recent_count = 0;
            ui.recent_pts = [(0, 0, PointerSource::None, false); TOUCH_TRAIL_CAP];
            ui.stroke_count = 0;
            ui.sample_count = 0;
            ui.status_feedback = "CANVAS CLEARED";
        }
        UiTouchAction::TouchCanvasSample => {
            if src == PointerSource::K58Virtual {
                ui.status_feedback = "K58 POINTER CLICK";
            } else if src.is_simulated() {
                ui.status_feedback = "SIMULATED TOUCH RECORDED";
            } else if src.is_real_finger() {
                ui.status_feedback = "FINGER TOUCH RECORDED";
            }
        }
        UiTouchAction::None => {}
    }
}

/// Shell's sole input handler: every pointer movement, capture, cancellation, and release activation flows through here.
pub fn handle_pointer_event(ui: &mut ShellUiState, ev: PointerEvent, src: PointerSource) {
    let clamped_x = ev.x.min((HANOIP_PANEL_WIDTH - 1) as u32);
    let clamped_y = ev.y.min((HANOIP_PANEL_HEIGHT - 1) as u32);
    ui.pointer_x = clamped_x;
    ui.pointer_y = clamped_y;
    ui.pointer_source = src;

    let targets = screen_targets(ui.screen);

    match ev.kind {
        PointerKind::Cancel => {
            ui.cancel_pointer();
        }
        PointerKind::Move => {
            if src == PointerSource::K58Virtual {
                ui.pointer_down = false;
                ui.captured_target_idx = None;
                return;
            }
            if !ui.pointer_down {
                return;
            }
            if ui.screen == AppScreen::TouchTest
                && src.is_stroke_source()
                && ui.captured_target_idx == Some(0)
                && targets[0].contains(clamped_x, clamped_y)
            {
                ui.record_canvas_point(clamped_x, clamped_y, src, true);
                ui.status_feedback = if src.is_simulated() {
                    "SIMULATED MOVING"
                } else {
                    "FINGER MOVING"
                };
            }
            if let Some(cap_idx) = ui.captured_target_idx {
                if cap_idx < targets.len()
                    && targets[cap_idx].action != UiTouchAction::TouchCanvasSample
                    && !targets[cap_idx].contains(ev.x, ev.y)
                {
                    ui.captured_target_idx = None;
                    ui.status_feedback = "DRAG CANCELLED";
                }
            }
        }
        PointerKind::Down => {
            ui.pointer_down = true;
            let hit = hit_test_target_index(ui.screen, ev.x, ev.y);
            ui.captured_target_idx = hit;
            if let Some(idx) = hit {
                ui.focus_idx = idx;
                if targets[idx].action == UiTouchAction::TouchCanvasSample && src.is_stroke_source() {
                    ui.record_canvas_point(clamped_x, clamped_y, src, false);
                    ui.status_feedback = if src.is_simulated() {
                        "SIMULATED DOWN"
                    } else {
                        "FINGER DOWN"
                    };
                } else {
                    ui.status_feedback = "PRESSED";
                }
            } else {
                ui.status_feedback = if ev.x >= HANOIP_PANEL_WIDTH as u32 || ev.y >= HANOIP_PANEL_HEIGHT as u32 {
                    "OUT OF BOUNDS"
                } else {
                    "NO TARGET"
                };
            }
        }
        PointerKind::Up => {
            ui.pointer_down = false;
            let cap = ui.captured_target_idx.take();
            if let Some(cap_idx) = cap {
                if cap_idx < targets.len() && targets[cap_idx].contains(ev.x, ev.y) {
                    let action = targets[cap_idx].action;
                    if action == UiTouchAction::TouchCanvasSample && src.is_stroke_source() {
                        ui.record_canvas_point(clamped_x, clamped_y, src, true);
                    }
                    execute_ui_action(ui, action, src);
                } else {
                    ui.status_feedback = "RELEASED OUTSIDE";
                }
            } else {
                ui.status_feedback = if src.is_simulated() {
                    "SIMULATED UP"
                } else if src.is_real_finger() {
                    "FINGER UP"
                } else {
                    "RELEASED"
                };
            }
        }
    }
}

pub unsafe fn render_status_bar(
    painter: &mut HardwareScreenPainter,
    uptime_sec: u32,
    timer_live: bool,
    ui: &ShellUiState,
) {
    let pal = ui.palette();
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, 64, pal.base1);
    painter.fill_rect(0, 63, HANOIP_PANEL_WIDTH, 1, pal.glass_border);

    // Keep center x=470..605 clear for top punch-hole camera cutout
    painter.draw_string(24, 16, "IND OS", pal.ok, 2);
    let loc = match ui.locale_idx {
        1 => "[HI]",
        2 => "[TA]",
        _ => "[EN]",
    };
    painter.draw_string(154, 16, loc, pal.accent, 2);
    if timer_live {
        draw_labeled_u64_line(painter, 248, 16, "UP ", uptime_sec as u64, "S", pal.text0);
    } else {
        painter.draw_string(248, 16, "TIMER WAIT", pal.text1, 2);
    }

    let tp_rep = super::ilitek_tddi::get_report();
    let ptr_lbl = if tp_rep.ap_ready { "TOUCH OK" } else { "K58 PTR" };
    painter.draw_string(620, 16, ptr_lbl, if tp_rep.ap_ready { pal.ok } else { pal.accent }, 2);
    let adv_lbl = if ui.advisor_armed { "SAFE" } else { "PAUSED" };
    painter.draw_string(880, 16, adv_lbl, if ui.advisor_armed { pal.ok } else { pal.alert }, 2);
}

unsafe fn render_page_header(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(ui.screen);
    let total = targets.len();
    let cur = (ui.focus_idx % total) + 1;

    painter.draw_glass_card(36, 74, 1008, 72, pal.base1, pal.glass_border);
    painter.draw_string(60, 94, locale_screen_title(ui.screen, ui.locale_idx), pal.text0, 2);

    let mut b1 = [0u8; 20];
    let mut b2 = [0u8; 20];
    let s1 = format_dec_u64(cur as u64, &mut b1);
    let s2 = format_dec_u64(total as u64, &mut b2);
    painter.draw_string(740, 94, "FOCUS ", pal.text1, 2);
    painter.draw_string(848, 94, s1, pal.ok, 2);
    painter.draw_string(884, 94, "/", pal.text1, 2);
    painter.draw_string(906, 94, s2, pal.ok, 2);
}

unsafe fn render_focus_outline(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(ui.screen);
    if targets.is_empty() {
        return;
    }
    let idx = if ui.pointer_down {
        ui.captured_target_idx.unwrap_or(ui.focus_idx) % targets.len()
    } else {
        ui.focus_idx % targets.len()
    };
    let t = targets[idx];
    let color = if ui.pointer_down && ui.captured_target_idx.is_some() {
        pal.text0
    } else {
        pal.ok
    };
    painter.draw_border(t.x as usize, t.y as usize, t.w as usize, t.h as usize, 4, color);
}

unsafe fn render_bottom_nav(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::AboutDevice); // universal bottom targets sit at last 2 items
    let back = targets[targets.len() - 2];
    let home = targets[targets.len() - 1];

    painter.draw_glass_card(
        back.x as usize,
        back.y as usize,
        back.w as usize,
        back.h as usize,
        pal.base1,
        pal.glass_border,
    );
    painter.draw_centered_string(
        back.x as usize,
        back.y as usize,
        back.w as usize,
        back.h as usize,
        locale_back_label(ui.locale_idx),
        pal.text0,
        3,
    );

    painter.draw_glass_card(
        home.x as usize,
        home.y as usize,
        home.w as usize,
        home.h as usize,
        pal.base1,
        pal.glass_border,
    );
    painter.draw_centered_string(
        home.x as usize,
        home.y as usize,
        home.w as usize,
        home.h as usize,
        locale_home_label(ui.locale_idx),
        pal.accent,
        3,
    );
}

unsafe fn draw_virtual_pointer(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    if ui.reticle_mode == ReticleMode::PressOrK58
        && !ui.pointer_down
        && ui.pointer_source != PointerSource::K58Virtual
    {
        return;
    }
    let pal = ui.palette();
    let cx = core::cmp::min(ui.pointer_x as usize, HANOIP_PANEL_WIDTH.saturating_sub(28)).max(28);
    let cy = core::cmp::min(ui.pointer_y as usize, HANOIP_PANEL_HEIGHT.saturating_sub(28)).max(28);
    let ring = if ui.pointer_down { pal.ok } else { pal.accent };

    // Hollow corner reticle + tiny center dot so underlying button text stays readable
    painter.draw_border(cx - 20, cy - 20, 40, 40, 3, ring);
    painter.fill_rect(cx - 24, cy - 1, 10, 2, pal.text0);
    painter.fill_rect(cx + 14, cy - 1, 10, 2, pal.text0);
    painter.fill_rect(cx - 1, cy - 24, 2, 10, pal.text0);
    painter.fill_rect(cx - 1, cy + 14, 2, 10, pal.text0);
    painter.fill_rect(cx - 3, cy - 3, 6, 6, ring);
}

unsafe fn render_home_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    // Card A: Clean Consumer Hero + Quick Settings Pill + Language Chips
    painter.draw_glass_card(36, 158, 1008, 276, pal.glass_bg, pal.glass_border);
    let hero_title = match ui.locale_idx {
        1 => "NAMASTE IND OS",
        2 => "VANAKKAM IND OS",
        _ => "IND SURFACE V2",
    };
    let hero_sub = match ui.locale_idx {
        1 => "SWADESHI MOBILE SHELL / HANOIP",
        2 => "IND OS MOBILE SHELL / HANOIP",
        _ => "SOVEREIGN MOBILE SHELL / HANOIP",
    };
    painter.draw_string(64, 184, hero_title, pal.text0, 3);
    painter.draw_string(64, 250, hero_sub, pal.text1, 2);

    let targets = screen_targets(AppScreen::Home);
    let qs = targets[4];
    painter.draw_glass_card(qs.x as usize, qs.y as usize, qs.w as usize, qs.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(qs.x as usize, qs.y as usize, qs.w as usize, qs.h as usize, "QUICK SETTINGS", pal.accent, 2);

    let langs = ["ENGLISH", "HINDI", "TAMIL"];
    for i in 0..3usize {
        let chip = targets[5 + i];
        let active = ui.locale_idx == i;
        let bg = if active { pal.accent } else { pal.base1 };
        let fg = if active { pal.base0 } else { pal.text0 };
        painter.draw_glass_card(chip.x as usize, chip.y as usize, chip.w as usize, chip.h as usize, bg, pal.glass_border);
        painter.draw_centered_string(chip.x as usize, chip.y as usize, chip.w as usize, chip.h as usize, langs[i], fg, 2);
    }

    // Card B: Balanced 2x2 App Tiles (`Settings`, `About Device`, `Display Test`, `Touch Test`)
    let tile_subs = match ui.locale_idx {
        1 => [
            ("SYSTEM", "VYAVASTHA", "BHASHA, THEME, DIAG", "SETTINGS CONTROLS"),
            ("DEVICE", "PARICHAY", "MOTO G60 HANOIP", "HARDWARE SPECS"),
            ("DISPLAY", "PARIKSHA", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "SPARSH PAD", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
        2 => [
            ("SYSTEM", "AMAIPPU", "MOZHI, THEME, DIAG", "SETTINGS CONTROLS"),
            ("DEVICE", "VIVARAM", "MOTO G60 HANOIP", "HARDWARE SPECS"),
            ("DISPLAY", "SODHANAI", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "THODU PAD", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
        _ => [
            ("SYSTEM", "SETTINGS", "LANGUAGE, THEME,", "ADVISOR + DIAG"),
            ("ABOUT", "DEVICE", "MOTO G60 HANOIP", "SPECS + STATUS"),
            ("DISPLAY", "TEST", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "TEST", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
    };
    let open_lbl = match ui.locale_idx {
        1 => "KHOLEIN ->",
        2 => "THIRA ->",
        _ => "OPEN TILE ->",
    };
    for i in 0..4usize {
        let t = targets[i];
        let x = t.x as usize;
        let y = t.y as usize;
        let w = t.w as usize;
        let h = t.h as usize;
        painter.draw_glass_card(x, y, w, h, pal.base1, pal.glass_border);
        painter.fill_rect(x + 2, y + 2, w - 4, 8, pal.accent);
        painter.draw_string(x + 32, y + 48, tile_subs[i].0, pal.text0, 3);
        painter.draw_string(x + 32, y + 104, tile_subs[i].1, pal.text0, 3);
        painter.draw_string(x + 32, y + 220, tile_subs[i].2, pal.text1, 2);
        painter.draw_string(x + 32, y + 266, tile_subs[i].3, pal.text1, 2);
        painter.draw_string(x + 32, y + h - 72, open_lbl, pal.ok, 2);
    }

    // Card C: Truthful System Overview & Pointer State
    let cy = 1494usize;
    painter.draw_glass_card(36, cy, 1008, 750, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, cy + 28, "SYSTEM OVERVIEW", pal.accent, 2);

    let tp_rep = super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();
    let (disp_ok, disp_mode) = telemetry_display_panel();
    draw_kv_str(
        painter,
        64,
        cy + 92,
        "DISPLAY   : ",
        if disp_ok { disp_mode } else { "1080X2460 (HW UNVERIFIED)" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.text0 },
    );
    draw_kv_str(
        painter,
        64,
        cy + 144,
        "TOUCH     : ",
        if tp_rep.ap_ready { "CAPACITIVE ACTIVE" } else { "UNRESOLVED / K58 PTR" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        cy + 196,
        "ADVISOR   : ",
        if ui.advisor_armed { "ARMED AND SAFE" } else { "PAUSED BY USER" },
        pal.text1,
        if ui.advisor_armed { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        cy + 248,
        "STORAGE   : ",
        if ufs_ready { "UFS READY (RO)" } else { "UNAVAILABLE / STANDBY" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    );
    draw_kv_str(painter, 64, cy + 300, "THEME     : ", ui.theme.label(), pal.text1, pal.accent);

    painter.fill_rect(64, cy + 362, 952, 2, pal.glass_border);
    painter.draw_string(64, cy + 394, "POINTER + K58 NAVIGATION", pal.ok, 2);
    painter.draw_string(64, cy + 448, "TAP OR K58 SHORT: FOCUS NEXT  / LONG: ACTIVATE", pal.text0, 2);
    let focused_lbl = targets[ui.focus_idx % targets.len()].label;
    draw_kv_str(painter, 64, cy + 516, "SELECTED  : ", focused_lbl, pal.text1, pal.ok);
    draw_kv_str(painter, 64, cy + 572, "LAST EVENT: ", ui.status_feedback, pal.text1, pal.accent);
    draw_labeled_u64_line(painter, 64, cy + 628, "NAV DEPTH : ", ui.nav_depth as u64, " SCREEN(S) IN STACK", pal.text1);
}

unsafe fn render_quick_settings_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::QuickSettings);
    let tp_rep = super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();

    let lang_v = match ui.locale_idx {
        1 => "HINDI (TAP CYCLE)",
        2 => "TAMIL (TAP CYCLE)",
        _ => "ENGLISH (TAP CYCLE)",
    };
    let adv_v = if ui.advisor_armed { "ARMED (SAFE)" } else { "PAUSED (OFF)" };
    let cards = [
        ("LANGUAGE", lang_v, pal.text0),
        ("THEME", ui.theme.label(), pal.accent),
        ("ADVISOR", adv_v, if ui.advisor_armed { pal.ok } else { pal.alert }),
        ("RETICLE", ui.reticle_mode.label(), pal.text0),
        ("DISPLAY TEST", "120HZ PATTERNS ->", pal.accent),
        ("TOUCH TEST", if tp_rep.ap_ready { "CAPACITIVE ->" } else { "TRACE PAD ->" }, pal.ok),
        ("ALL SETTINGS", "FULL PREFS ->", pal.text0),
        ("DIAGNOSTICS", "SPI / INT9 ->", pal.accent),
    ];

    for i in 0..8usize {
        let t = targets[i];
        let bd = if i == 2 && !ui.advisor_armed { pal.alert } else if i == 1 { pal.accent } else { pal.glass_border };
        painter.draw_glass_card(t.x as usize, t.y as usize, t.w as usize, t.h as usize, pal.base1, bd);
        painter.draw_string(t.x as usize + 26, t.y as usize + 34, cards[i].0, pal.text0, 3);
        painter.draw_string(t.x as usize + 26, t.y as usize + 120, cards[i].1, cards[i].2, 2);
    }

    painter.draw_glass_card(36, 1116, 1008, 1124, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, 1152, "QUICK CONTROL CENTER + DEVICE STATUS", pal.accent, 2);
    draw_kv_str(painter, 64, 1226, "DISPLAY PANEL : ", "1080 X 2460 120HZ", pal.text1, pal.ok);
    draw_kv_str(
        painter,
        64,
        1292,
        "TOUCH INPUT   : ",
        if tp_rep.ap_ready { "CAPACITIVE LIVE" } else { "UNRESOLVED (K58 FALLBACK)" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        1358,
        "STORAGE (UFS) : ",
        if ufs_ready { "PROBED READY (NO RW FS)" } else { "UNAVAILABLE" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    );
    draw_kv_str(painter, 64, 1424, "WIFI / BT     : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1);
    draw_kv_str(painter, 64, 1490, "AUDIO / MODEM : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1);
    painter.fill_rect(64, 1564, 952, 2, pal.glass_border);
    draw_kv_str(painter, 64, 1608, "ACTIVE THEME  : ", ui.theme.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 64, 1674, "RETICLE MODE  : ", ui.reticle_mode.label(), pal.text1, pal.ok);
    draw_kv_str(painter, 64, 1740, "LAST SOURCE   : ", ui.pointer_source.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 64, 1806, "LAST ACTION   : ", ui.status_feedback, pal.text1, pal.text0);
}

unsafe fn render_settings_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::Settings);
    let lang_str = match ui.locale_idx {
        1 => "ACTIVE: HINDI (TAP TO CYCLE EN/HI/TA)",
        2 => "ACTIVE: TAMIL (TAP TO CYCLE EN/HI/TA)",
        _ => "ACTIVE: ENGLISH (TAP TO CYCLE EN/HI/TA)",
    };
    let adv_str = if ui.advisor_armed {
        "STATE: ARMED SAFE GUARD (TAP TO PAUSE)"
    } else {
        "STATE: PAUSED BY USER (TAP TO ARM)"
    };
    let rows = [
        ("1. SYSTEM LANGUAGE", lang_str, pal.text0),
        ("2. SURFACE THEME", ui.theme.label(), pal.accent),
        ("3. ADVISOR GUARD", adv_str, if ui.advisor_armed { pal.ok } else { pal.alert }),
        ("4. POINTER RETICLE", ui.reticle_mode.label(), pal.text0),
        ("5. TOUCH AND INPUT", "INTERACTIVE TRACE PAD + COUNTERS ->", pal.ok),
        ("6. DISPLAY TEST", "CALIBRATION SLIDES + MDSS STATUS ->", pal.accent),
        ("7. HW DIAGNOSTICS", "RAW SPI, INT9, CLK, IRAM AUDIT ->", pal.accent),
    ];

    for i in 0..7usize {
        let t = targets[i];
        let border = if i == 1 || i == 6 { pal.accent } else { pal.glass_border };
        painter.draw_glass_card(t.x as usize, t.y as usize, t.w as usize, t.h as usize, pal.base1, border);
        painter.draw_string(t.x as usize + 32, t.y as usize + 32, rows[i].0, pal.text0, 3);
        painter.draw_string(t.x as usize + 32, t.y as usize + 108, rows[i].1, rows[i].2, 2);
    }

    painter.draw_glass_card(36, 1510, 1008, 730, pal.glass_bg, pal.glass_border);
    painter.draw_string(68, 1548, "PREFERENCES + SYSTEM INTEGRITY", pal.accent, 2);
    draw_kv_str(painter, 68, 1618, "LOCALE   : ", match ui.locale_idx { 1 => "HINDI", 2 => "TAMIL", _ => "ENGLISH" }, pal.text1, pal.ok);
    draw_kv_str(painter, 68, 1676, "THEME    : ", ui.theme.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 68, 1734, "ADVISOR  : ", if ui.advisor_armed { "ARMED" } else { "PAUSED" }, pal.text1, if ui.advisor_armed { pal.ok } else { pal.alert });
    draw_kv_str(painter, 68, 1792, "RETICLE  : ", ui.reticle_mode.label(), pal.text1, pal.text0);
    painter.fill_rect(68, 1858, 944, 2, pal.glass_border);
    painter.draw_string(68, 1898, "ALL CONTROLS ACTIVATE ON POINTER UP RELEASE.", pal.text0, 2);
    painter.draw_string(68, 1954, "DRAG OUTSIDE TARGET CANCELS ACTIVATION SAFELY.", pal.text1, 2);
    draw_labeled_u64_line(painter, 68, 2022, "BACK STACK DEPTH: ", ui.nav_depth as u64, " PAGE(S)", pal.ok);
}

unsafe fn render_about_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState, uptime_sec: u32) {
    let pal = ui.palette();
    let cntfrq_hz = telemetry_cntfrq_hz();
    let tp_rep = super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();
    let total_ram_mb = telemetry_total_ram_mb();
    let (disp_ok, disp_mode) = telemetry_display_panel();

    painter.draw_glass_card(36, 168, 1008, 1660, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, 206, "MOTOROLA MOTO G60", pal.text0, 4);
    painter.draw_string(64, 290, "POWERED BY IND OS SURFACE V2", pal.accent, 2);
    painter.fill_rect(64, 356, 952, 2, pal.glass_border);

    let mut b_ram = [0u8; 20];
    let mut b_up = [0u8; 20];
    let mut b_ev = [0u8; 20];
    let ram_str = format_dec_u64(total_ram_mb, &mut b_ram);
    let up_str = format_dec_u64(uptime_sec as u64, &mut b_up);
    let (cap_irq, cap_poll, k58_c, _) = get_event_source_counts();
    let cap_c = cap_irq.saturating_add(cap_poll);
    let k58_str = format_dec_u64(k58_c as u64, &mut b_ev);

    let mut y = 398usize;
    let step = 76usize;
    draw_kv_str(painter, 64, y, "MODEL         : ", "MOTO G60 (HANOIP)", pal.text1, pal.text0); y += step;
    draw_kv_str(painter, 64, y, "PROCESSOR     : ", "QUALCOMM SM7150 ARM64", pal.text1, pal.text0); y += step;
    if total_ram_mb > 0 {
        draw_kv_str(painter, 64, y, "MEMORY        : ", ram_str, pal.text1, pal.ok);
        painter.draw_string(64 + (16 + ram_str.len()) * 18, y, " MB DISCOVERED", pal.text0, 2);
    } else {
        draw_kv_str(painter, 64, y, "MEMORY        : ", "UNAVAILABLE (HOST TEST)", pal.text1, pal.text1);
    }
    y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "DISPLAY PANEL : ",
        if disp_ok { disp_mode } else { "1080X2460 (HOST / UNPROBED)" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.text0 },
    ); y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "TOUCH HW      : ",
        if tp_rep.ap_ready { "ILI7807S LIVE" } else { "UNRESOLVED (SPI AP 9B REPEAT)" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    ); y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "STORAGE BUS   : ",
        if ufs_ready { "UFS PROBED (READ-ONLY)" } else { "UNAVAILABLE / STANDBY" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    ); y += step;
    draw_labeled_u64_line(painter, 64, y, "KERNEL TIMER  : ", cntfrq_hz, " HZ", pal.text0); y += step;
    draw_kv_str(painter, 64, y, "SESSION UP    : ", up_str, pal.text1, pal.ok);
    painter.draw_string(64 + (16 + up_str.len()) * 18, y, " SECONDS", pal.text0, 2); y += step;
    draw_kv_str(painter, 64, y, "K58 POINTERS  : ", k58_str, pal.text1, pal.accent); y += step;
    draw_labeled_u64_line(painter, 64, y, "CAP TOUCH CNT : ", cap_c as u64, " PKTS", pal.text1); y += step;
    draw_kv_str(painter, 64, y, "LOCALE MODE   : ", match ui.locale_idx { 1 => "HINDI", 2 => "TAMIL", _ => "ENGLISH" }, pal.text1, pal.ok); y += step;
    draw_kv_str(painter, 64, y, "SURFACE THEME : ", ui.theme.label(), pal.text1, pal.accent); y += step;
    draw_kv_str(painter, 64, y, "NETWORK / BT  : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1); y += step;
    draw_kv_str(painter, 64, y, "AUDIO / CAMERA: ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1); y += step;
    draw_kv_str(painter, 64, y, "BOOT CONTRACT : ", "RAM BOOT (RULE N-06 SAFE)", pal.text1, pal.ok);

    let targets = screen_targets(AppScreen::AboutDevice);
    let b_set = targets[0];
    let b_diag = targets[1];
    painter.draw_glass_card(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, "OPEN SETTINGS", pal.text0, 2);

    painter.draw_glass_card(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, "DIAGNOSTICS", pal.accent, 2);
}

unsafe fn render_hardware_diagnostics_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let tp = super::ilitek_tddi::get_report();
    let d = tp.spi_diag;
    let (ticks, gic_live) = telemetry_irq_ticks_and_gic();
    let (k58, k88, k89) = get_key_levels();

    // Header Card: Variant + Gate Mode + AP Stage + Block Count Reconciliation
    painter.draw_glass_card(36, 156, 1008, 144, pal.base1, pal.accent);
    let var_str = if tp.variant_with_ice_exit {
        if tp.crc_bypassed {
            "VAR: V1 (+ICE_EXIT)  CRC_BYPASS: YES"
        } else {
            "VAR: V1 (+ICE_EXIT)  CRC_BYPASS: NO"
        }
    } else if tp.crc_bypassed {
        "VAR: V2 (-ICE_EXIT)  CRC_BYPASS: YES"
    } else {
        "VAR: V2 (-ICE_EXIT)  CRC_BYPASS: NO"
    };
    painter.draw_string(54, 170, var_str, pal.accent, 2);
    draw_kv_str(
        painter,
        54,
        210,
        "STAGE: ",
        super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        pal.text1,
        if tp.ap_ready { pal.ok } else { pal.alert },
    );
    draw_labeled_u64_line(painter, 500, 210, "ATT:", tp.ap_attempts as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 680, 210, "ERR:", d.xfer_errors as u64, "", if d.xfer_errors == 0 { pal.ok } else { pal.alert });
    painter.draw_string(
        830,
        210,
        if gic_live { "GIC:OK" } else { "GIC:WT" },
        if gic_live { pal.ok } else { pal.alert },
        2,
    );
    draw_labeled_u64_line(painter, 54, 250, "UPLOAD: ", tp.bytes_uploaded as u64, "B/", pal.ok);
    draw_labeled_u64_line(painter, 324, 250, "", tp.blocks_uploaded as u64, "BLK  AP:81920B  FW:3C73387B", pal.text1);

    // Card 1: 64-Byte IRAM Readback Diff + Full 81,916-Byte CRC Audit (Requirement #1)
    painter.draw_glass_card(36, 308, 1008, 488, pal.glass_bg, pal.glass_border);
    painter.draw_string(54, 322, "IRAM 64B BYTE DIFF (SOURCE VS READBACK)", pal.accent, 2);

    let mut b_exp = [0u8; 10];
    let mut b_crc = [0u8; 10];
    let mut b_w0 = [0u8; 10];
    let mut b_off = [0u8; 10];
    let mut hx_e = [0u8; 48];
    let mut hx_g = [0u8; 48];

    draw_kv_str(painter, 54, 360, "EXP CRC:", format_hex32(tp.ap_trailer_crc as u64, &mut b_exp), pal.text1, pal.ok);
    draw_kv_str(painter, 450, 360, "GOT CRC:", format_hex32(tp.iram_readback_crc as u64, &mut b_crc), pal.text1, if tp.iram_readback_crc == tp.ap_trailer_crc { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 54, 398, "MATCH64:", tp.iram_match_64 as u64, "/64", if tp.iram_match_64 == 64 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 310, 398, "MISM64:", tp.iram_mismatch_64 as u64, "/64", if tp.iram_mismatch_64 == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 540, 398, "TOT_B1:", tp.iram_total_mismatch_b1 as u64, "/81916", if tp.iram_total_mismatch_b1 == 0 { pal.ok } else { pal.alert });

    if tp.iram_first_fail_off >= 0 {
        draw_kv_str(painter, 54, 436, "1ST@", format_hex32(tp.iram_first_fail_off as u64, &mut b_off), pal.text1, pal.alert);
        let mut fe = [0u8; 24];
        let mut fg = [0u8; 24];
        draw_kv_str(painter, 330, 436, "E:", format_bytes_hex(&[tp.iram_first_fail_exp], &mut fe), pal.text1, pal.ok);
        draw_kv_str(painter, 430, 436, "G:", format_bytes_hex(&[tp.iram_first_fail_got], &mut fg), pal.text1, pal.alert);
    } else {
        painter.draw_string(54, 436, "1ST FAIL: NONE (ALL 81916B MATCH)", pal.ok, 2);
    }
    draw_kv_str(painter, 540, 436, "RD4_W0:", format_hex32(tp.iram_word0_u32 as u64, &mut b_w0), pal.text1, pal.text0);

    let row_y = [476usize, 514, 554, 592, 632, 670, 710, 748];
    let elabels = ["E00:", "E16:", "E32:", "E48:"];
    let glabels = ["G00:", "G16:", "G32:", "G48:"];
    for blk in 0..4usize {
        let lo = blk * 16;
        let hi = lo + 16;
        let eq = tp.iram_diff_expected[lo..hi] == tp.iram_diff_readback[lo..hi];
        draw_kv_str(painter, 54, row_y[blk * 2], elabels[blk], format_16_bytes_hex(&tp.iram_diff_expected[lo..hi], &mut hx_e), pal.text1, pal.text0);
        draw_kv_str(painter, 54, row_y[blk * 2 + 1], glabels[blk], format_16_bytes_hex(&tp.iram_diff_readback[lo..hi], &mut hx_g), pal.text1, if eq { pal.ok } else { pal.alert });
    }

    // Card 2: Post-Reset TX/RX + Mid-Transfer 0xF6 Hardware Sampling (overlaps resolved)
    painter.draw_glass_card(36, 804, 1008, 412, pal.base1, pal.glass_border);
    painter.draw_string(54, 818, "POST-RESET TX / RX + 0XF6 MID-XFER SAMPLING", pal.accent, 2);

    let mut hb_exit = [0u8; 24];
    let mut hb_post = [0u8; 24];
    let mut hb_r24 = [0u8; 24];
    let mut hb_r22 = [0u8; 24];
    let mut hb_r21 = [0u8; 24];
    let mut b_ftcfg = [0u8; 10];
    let mut b_fcmd0 = [0u8; 10];
    let mut b_fst = [0u8; 10];
    let mut b_wcb = [0u8; 10];
    let mut b_wca = [0u8; 10];

    draw_kv_str(painter, 54, 856, "TX EXIT:", format_bytes_hex(&tp.tx_exit_bytes, &mut hb_exit), pal.text1, pal.text0);
    draw_kv_str(painter, 520, 856, "TX POST:", format_bytes_hex(&tp.tx_post_reset, &mut hb_post), pal.text1, pal.ok);

    draw_labeled_u64_line(painter, 54, 894, "XFER B:", tp.tx_xfer_before as u64, "", pal.text1);
    draw_labeled_u64_line(painter, 270, 894, "A:", tp.tx_xfer_after as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 450, 894, "NOW:", d.xfer_count as u64, "", pal.ok);
    draw_kv_str(painter, 650, 894, "WC B:", format_hex32(tp.tx_fifo_wc_before as u64, &mut b_wcb), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 934, "F6 TCFG:", format_hex32(tp.f6_inflight_trans_cfg as u64, &mut b_ftcfg), pal.text1, pal.text0);
    draw_kv_str(painter, 412, 934, "CMD0:", format_hex32(tp.f6_inflight_m_cmd0 as u64, &mut b_fcmd0), pal.text1, pal.text0);
    draw_kv_str(painter, 720, 934, "ST:", format_hex32(tp.f6_inflight_status as u64, &mut b_fst), pal.text1, pal.ok);

    let f6_cs_tog = (tp.f6_inflight_trans_cfg >> 1) & 1;
    let f6_frag = (tp.f6_inflight_m_cmd0 >> 2) & 1;
    let f6_act = tp.f6_inflight_status & 1;
    draw_labeled_u64_line(painter, 54, 972, "MID-XFER CS_TOGGLE=", f6_cs_tog as u64, "", if f6_cs_tog == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 440, 972, "FRAG=", f6_frag as u64, "", if f6_frag == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 610, 972, "M_ACTIVE=", f6_act as u64, "", if f6_act == 1 { pal.ok } else { pal.text1 });

    let mut b_lst = [0u8; 10];
    let mut b_fe0 = [0u8; 10];
    let mut hb_r21t = [0u8; 24];
    draw_kv_str(painter, 54, 1012, "RX24: ", format_bytes_hex(&tp.rx_24, &mut hb_r24), pal.text1, pal.text0);
    if tp.iram_last_fail_off >= 0 {
        draw_kv_str(painter, 596, 1012, "LST:", format_hex32(tp.iram_last_fail_off as u64, &mut b_lst), pal.text1, pal.alert);
    } else {
        painter.draw_string(596, 1012, "LST:NONE", pal.ok, 2);
    }
    draw_labeled_u64_line(painter, 864, 1012, "FWM:", tp.iram_fw_info_mism as u64, "", if tp.iram_fw_info_mism == 0 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1050, "RX22: ", format_bytes_hex(&tp.rx_22, &mut hb_r22), pal.text1, pal.text0);
    draw_kv_str(painter, 596, 1050, "FE0:", format_hex32(tp.fw_13fe0_rb as u64, &mut b_fe0), pal.text1, if tp.fw_13fe0_rb == 0x1000_0A00 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1088, "RX21: ", format_bytes_hex(&tp.rx_21, &mut hb_r21), pal.text1, pal.text0);
    draw_kv_str(painter, 596, 1088, "21T:", format_bytes_hex(&tp.rx_21_tail, &mut hb_r21t), pal.text1, pal.accent);
    draw_kv_str(painter, 54, 1130, "AP RESULT: ", tp.note, pal.text1, if tp.ap_ready { pal.ok } else { pal.alert });
    draw_kv_str(painter, 54, 1170, "WC_AFTER: ", format_hex32(tp.tx_fifo_wc_after as u64, &mut b_wca), pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 490, 1170, "IRQ TICKS:", ticks, "", pal.ok);

    // Card 3: Physical INT9 + Live SCLK + Throughput (overlaps resolved)
    painter.draw_glass_card(36, 1224, 1008, 250, pal.glass_bg, pal.glass_border);
    painter.draw_string(54, 1238, "INT9 GPIO 9 (30 X 20MS = 600MS) + CLK", pal.accent, 2);

    let mut s_line1 = [b' '; 15];
    let mut s_line2 = [b' '; 15];
    for i in 0..15 {
        s_line1[i] = if tp.int9_samples[i] == 0 { b'0' } else { b'1' };
        s_line2[i] = if tp.int9_samples[15 + i] == 0 { b'0' } else { b'1' };
    }
    let st1 = core::str::from_utf8(&s_line1).unwrap_or("111111111111111");
    let st2 = core::str::from_utf8(&s_line2).unwrap_or("111111111111111");
    let low_cnt = super::ilitek_tddi::count_int9_low_samples(&tp.int9_samples);

    draw_kv_str(painter, 54, 1280, "T00-14:", st1, pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 480, 1280, "LOW:", low_cnt as u64, "/30", if low_cnt > 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 680, 1280, "G9:", tp.ap_gpio9_raw as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 780, 1280, "K58:", k58 as u64, "", pal.text0);

    draw_kv_str(painter, 54, 1322, "T15-29:", st2, pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 480, 1322, "V-:", k88 as u64, "", pal.text1);
    draw_labeled_u64_line(painter, 580, 1322, "V+:", k89 as u64, "", pal.text1);

    let mut b_dfsr = [0u8; 10];
    let mut b_perf = [0u8; 10];
    let mut b_ser = [0u8; 10];
    let mut b_mirq = [0u8; 10];
    draw_labeled_u64_line(painter, 54, 1366, "SCLK:", tp.cfg_sclk_khz as u64, "K", pal.ok);
    draw_labeled_u64_line(painter, 310, 1366, "MEAS:", tp.measured_kbps as u64, "KBPS", pal.ok);
    draw_kv_str(painter, 660, 1366, "M_IRQ:", format_hex32(d.last_m_irq as u64, &mut b_mirq), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 1410, "DFSR:", format_hex32(d.dfsr_cmd as u64, &mut b_dfsr), pal.text1, pal.text0);
    draw_kv_str(painter, 360, 1410, "PERF:", format_hex32(d.perf_dfsr_sel as u64, &mut b_perf), pal.text1, pal.text0);
    draw_kv_str(painter, 680, 1410, "SER:", format_hex32(d.ser_m_clk_cfg as u64, &mut b_ser), pal.text1, pal.text0);

    // Card 4: ICE + MCU PC + Touch Acquisition Raw 0xA3 Payload (overlaps resolved)
    painter.draw_glass_card(36, 1482, 1008, 578, pal.base1, pal.glass_border);
    painter.draw_string(54, 1498, "ICE + MCU PC (T0 VS T5 +5S) + TOUCH ACQ", pal.accent, 2);

    let mut b_dum = [0u8; 10];
    let mut b_pid = [0u8; 10];
    let mut b_pc0 = [0u8; 10];
    let mut b_pc5 = [0u8; 10];
    let mut b_lat = [0u8; 10];
    let mut b_wdt = [0u8; 10];
    let mut b_cor = [0u8; 10];
    let mut b_prt = [0u8; 10];
    let mut b_fw = [0u8; 10];

    draw_kv_str(painter, 54, 1544, "ICE DUM :", format_hex32(tp.dummy_readback as u64, &mut b_dum), pal.text1, if tp.dummy_readback == tp.dummy_expected { pal.ok } else { pal.alert });
    draw_kv_str(painter, 480, 1544, "CHIP PID:", format_hex32(tp.chip_pid as u64, &mut b_pid), pal.text1, if tp.chip_pid != 0 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1592, "MCU_PC_T0:", format_hex32(tp.pc_diag as u64, &mut b_pc0), pal.text1, pal.ok);
    draw_kv_str(painter, 480, 1592, "MCU_PC_T5:", format_hex32(tp.pc_diag_t5 as u64, &mut b_pc5), pal.text1, if tp.pc_diag_t5 != tp.pc_diag { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1640, "LATCH    :", format_hex32(tp.latch_diag as u64, &mut b_lat), pal.text1, pal.text0);
    draw_kv_str(painter, 480, 1640, "MCU_WDT  :", format_hex32(tp.wdt_diag as u64, &mut b_wdt), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 1688, "CORE:", format_hex32(tp.core_ver as u64, &mut b_cor), pal.text1, pal.text0);
    draw_kv_str(painter, 370, 1688, "PRT:", format_hex32(tp.proto_ver as u64, &mut b_prt), pal.text1, pal.text0);
    draw_kv_str(painter, 680, 1688, "FW:", format_hex32(tp.fw_ver as u64, &mut b_fw), pal.text1, pal.text0);

    painter.fill_rect(54, 1742, 972, 2, pal.glass_border);
    painter.draw_string(54, 1756, "PROV: FW_ILITEK_TDDI_TM 358761B (BLK 127584B)", pal.text1, 2);
    draw_labeled_u64_line(painter, 54, 1796, "TOUCH ACQ IDLE_G9:", tp.ap_idle_gpio9_raw as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 410, 1796, "EDGES:", tp.int9_touch_edges as u64, "", if tp.int9_touch_edges > 0 { pal.ok } else { pal.text1 });
    draw_labeled_u64_line(painter, 640, 1796, "IRQ_P:", tp.irq_touch_pkts as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 820, 1796, "POLL_P:", tp.poll_touch_pkts as u64, "", pal.accent);
    draw_labeled_u64_line(painter, 54, 1836, "PKT_OK:", tp.pkt_ok_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 270, 1836, "ERR:", tp.pkt_err_count as u64, "", if tp.pkt_err_count == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 470, 1836, "A3:", tp.ack_rx_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 680, 1836, "SUM:", tp.last_ack_calc_sum as u64, "", pal.accent);
    draw_labeled_u64_line(painter, 830, 1836, "ACK:", tp.last_touch_ack as u64, "", pal.text0);

    let mut tr1 = [0u8; 24];
    let mut tr2 = [0u8; 24];
    let mut tr3 = [0u8; 24];
    let mut tr_f3 = [0u8; 24];
    let mut tr_er = [0u8; 24];
    draw_kv_str(painter, 54, 1880, "A3_RAW0..7 : ", format_bytes_hex(&tp.last_ack_raw16[..8], &mut tr1), pal.text1, pal.ok);
    draw_kv_str(painter, 54, 1924, "A3_RAW8..15: ", format_bytes_hex(&tp.last_ack_raw16[8..16], &mut tr2), pal.text1, pal.ok);
    draw_kv_str(painter, 714, 1924, "F3:", format_bytes_hex(&tp.rx_f3_busy, &mut tr_f3), pal.text1, pal.accent);
    draw_kv_str(painter, 54, 1968, "A3_TAIL35..: ", format_bytes_hex(&tp.last_ack_tail8, &mut tr3), pal.text1, pal.accent);
    draw_kv_str(painter, 714, 1968, "ER:", format_bytes_hex(&tp.fail_non_a3_head, &mut tr_er), pal.text1, pal.alert);
    draw_labeled_u64_line(painter, 54, 2012, "LAST XY: X=", tp.last_x as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 350, 2012, "Y=", tp.last_y as u64, "", pal.text0);
    painter.draw_string(580, 2012, if tp.touch_down { "STATE: DOWN" } else { "STATE: UP" }, if tp.touch_down { pal.ok } else { pal.text1 }, 2);

    let targets = screen_targets(AppScreen::HardwareDiagnostics);
    let b_re = targets[0];
    let b_set = targets[1];
    painter.draw_glass_card(b_re.x as usize, b_re.y as usize, b_re.w as usize, b_re.h as usize, pal.base1, pal.ok);
    painter.draw_centered_string(b_re.x as usize, b_re.y as usize, b_re.w as usize, b_re.h as usize, "RE-RUN PROBE", pal.ok, 2);
    painter.draw_glass_card(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, "TOUCH TEST", pal.accent, 2);
}

unsafe fn render_display_test_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let (disp_ok, disp_mode) = telemetry_display_panel();
    painter.draw_glass_card(36, 166, 1008, 220, pal.base1, pal.glass_border);
    draw_kv_str(
        painter,
        64,
        192,
        "PANEL HW: ",
        if disp_ok { disp_mode } else { "MDSS/DSI0 HOST UNAVAILABLE" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.accent },
    );
    draw_labeled_u64_line(painter, 64, 248, "ACTIVE PATTERN: ", (ui.display_pattern + 1) as u64, " / 4  (1080X2460 120HZ)", pal.ok);
    painter.draw_string(64, 304, "TAP CANVAS OR PREV / NEXT TO STEP SLIDES", pal.text1, 2);

    let targets = screen_targets(AppScreen::DisplayTest);
    let canvas = targets[0];
    let bx = canvas.x as usize;
    let by = canvas.y as usize;
    let bw = canvas.w as usize;
    let bh = canvas.h as usize;
    painter.draw_glass_card(bx, by, bw, bh, pal.base0, pal.accent);

    match ui.display_pattern % 4 {
        0 => {
            // Color Swatches with WCAG-high-contrast text
            let colors = [
                ("ACCENT PRIMARY", pal.accent, 0xFFFF_FFFFu32),
                ("SUCCESS MINT", pal.ok, 0xFF0E_0F14u32),
                ("ALERT CORAL", pal.alert, 0xFF0E_0F14u32),
                ("PURE WHITE", 0xFFFF_FFFF, 0xFF0E_0F14u32),
                ("PURE RED", 0xFFFF_0000, 0xFFFF_FFFFu32),
                ("PURE GREEN", 0xFF00_FF00, 0xFF0E_0F14u32),
                ("PURE BLUE", 0xFF00_00FF, 0xFFFF_FFFFu32),
            ];
            let sh = bh / colors.len();
            for (i, &(name, col, fg)) in colors.iter().enumerate() {
                let sy = by + 10 + i * sh;
                painter.fill_rect(bx + 20, sy, bw - 40, sh - 16, col);
                painter.draw_string(bx + 44, sy + 20, name, fg, 3);
            }
        }
        1 => {
            // Contrast Checkerboard
            let cell = 84usize;
            let cols = (bw - 24) / cell;
            let rows = (bh - 24) / cell;
            for r in 0..rows {
                for c in 0..cols {
                    let col = if (r + c) % 2 == 0 { pal.text0 } else { pal.base1 };
                    painter.fill_rect(bx + 12 + c * cell, by + 12 + r * cell, cell - 2, cell - 2, col);
                }
            }
        }
        2 => {
            // Concentric Alignment Frames + Crosshair
            for step in 0..8usize {
                let off = 24 + step * 48;
                let col = if step % 2 == 0 { pal.ok } else { pal.accent };
                painter.draw_border(bx + off, by + off, bw - off * 2, bh - off * 2, 4, col);
            }
            painter.fill_rect(bx + 20, by + bh / 2 - 2, bw - 40, 4, pal.text0);
            painter.fill_rect(bx + bw / 2 - 2, by + 20, 4, bh - 40, pal.text0);
        }
        _ => {
            // Luminance Ramp Bars
            for i in 0..16u32 {
                let shade = i * 17;
                let argb = 0xFF00_0000 | (shade << 16) | (shade << 8) | shade;
                let rh = (bh - 24) / 16;
                painter.fill_rect(bx + 12, by + 12 + (i as usize) * rh, bw - 24, rh - 2, argb);
            }
        }
    }

    let b_prev = targets[1];
    let b_next = targets[2];
    painter.draw_glass_card(b_prev.x as usize, b_prev.y as usize, b_prev.w as usize, b_prev.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_prev.x as usize, b_prev.y as usize, b_prev.w as usize, b_prev.h as usize, "< PREV PATTERN", pal.text0, 2);
    painter.draw_glass_card(b_next.x as usize, b_next.y as usize, b_next.w as usize, b_next.h as usize, pal.base1, pal.ok);
    painter.draw_centered_string(b_next.x as usize, b_next.y as usize, b_next.w as usize, b_next.h as usize, "NEXT PATTERN >", pal.ok, 2);
}

unsafe fn render_touch_test_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let (cap_irq_cnt, cap_poll_cnt, k58_cnt, _last_src) = get_event_source_counts();
    #[cfg(not(test))]
    let tp_rep = super::ilitek_tddi::get_report();

    // Source-Separated Real Touch Counters Card (ZERO synthetic events in production)
    painter.draw_glass_card(36, 166, 1008, 434, pal.base1, pal.glass_border);
    #[cfg(test)]
    {
        if ui.pointer_source.is_simulated() || get_simulated_input_count() > 0 {
            painter.draw_string(64, 192, "SIMULATOR INPUT (HOST TEST - NOT HW)", pal.accent, 2);
        } else {
            painter.draw_string(64, 192, "CAPACITIVE TOUCH + K58 POINTER TEST", pal.accent, 2);
        }
    }
    #[cfg(not(test))]
    painter.draw_string(
        64,
        192,
        if tp_rep.ap_ready { "CAPACITIVE TOUCH + K58 POINTER TEST" } else { "TOUCH HW UNRESOLVED (K58 POINTER ONLY)" },
        if tp_rep.ap_ready { pal.accent } else { pal.alert },
        2,
    );

    draw_labeled_u64_line(
        painter,
        64,
        246,
        "CAPACITIVE IRQ : ",
        cap_irq_cnt as u64,
        " (GPIO9 EDGE PKTS)",
        if cap_irq_cnt > 0 { pal.ok } else { pal.text1 },
    );
    draw_labeled_u64_line(
        painter,
        64,
        294,
        "CAPACITIVE POLL: ",
        cap_poll_cnt as u64,
        " (SPI 0X83 POLLS)",
        if cap_poll_cnt > 0 { pal.ok } else { pal.text1 },
    );
    draw_labeled_u64_line(painter, 64, 342, "K58 VIRTUAL    : ", k58_cnt as u64, " (FALLBACK KEY)", pal.accent);
    draw_kv_str(painter, 64, 392, "LAST SOURCE    : ", ui.pointer_source.label(), pal.text1, pal.ok);
    draw_labeled_u64_line(painter, 64, 440, "X=", ui.pointer_x as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 220, 440, "Y=", ui.pointer_y as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 380, 440, "STROKES:", ui.stroke_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 640, 440, "PTS:", ui.sample_count as u64, "", pal.text0);
    draw_kv_str(painter, 860, 440, "", if ui.pointer_down { "DOWN" } else { "UP" }, pal.text1, if ui.pointer_down { pal.ok } else { pal.accent });
    draw_kv_str(painter, 64, 496, "STATUS         : ", ui.status_feedback, pal.text1, pal.ok);
    #[cfg(test)]
    draw_labeled_u64_line(painter, 64, 544, "SIM EVENTS(TST): ", get_simulated_input_count() as u64, " (NEVER HW)", pal.accent);

    // Interactive Canvas Area (`(36, 620, 1008, 1360)`)
    let targets = screen_targets(AppScreen::TouchTest);
    let pad = targets[0];
    painter.draw_glass_card(
        pad.x as usize,
        pad.y as usize,
        pad.w as usize,
        pad.h as usize,
        pal.base0,
        pal.accent,
    );
    painter.fill_rect(pad.x as usize + 20, (pad.y + pad.h / 2) as usize, pad.w as usize - 40, 1, pal.glass_border);
    painter.fill_rect((pad.x + pad.w / 2) as usize, pad.y as usize + 20, 1, pad.h as usize - 40, pal.glass_border);
    painter.draw_string(pad.x as usize + 32, pad.y as usize + 28, "INTERACTIVE STROKE PAD (36..1044 X 620..1980)", pal.text1, 2);

    if ui.recent_count == 0 {
        painter.draw_string(pad.x as usize + 120, pad.y as usize + 620, "TOUCH OR SIMULATE STROKE TO DRAW", pal.text0, 2);
        painter.draw_string(pad.x as usize + 120, pad.y as usize + 670, "ZERO SYNTHETIC DATA IN PRODUCTION", pal.ok, 2);
    } else {
        for i in 0..ui.recent_count {
            let (px, py, src, connected) = ui.recent_pts[i];
            let clamped_x = core::cmp::min(px as usize, HANOIP_PANEL_WIDTH - 48).max(52);
            let clamped_y = core::cmp::min(py as usize, (pad.y + pad.h - 40) as usize).max((pad.y + 160) as usize);
            let col = if src == PointerSource::CapacitiveIrq { pal.ok } else { pal.accent };
            if connected && i + 1 < ui.recent_count {
                let (nx, ny, _, _) = ui.recent_pts[i + 1];
                let ncx = core::cmp::min(nx as usize, HANOIP_PANEL_WIDTH - 48).max(52);
                let ncy = core::cmp::min(ny as usize, (pad.y + pad.h - 40) as usize).max((pad.y + 160) as usize);
                painter.draw_line_segment(clamped_x, clamped_y, ncx, ncy, 8, col);
            }
            let sz = if i == 0 { 26 } else { 12 };
            painter.fill_rect(clamped_x - sz / 2, clamped_y - sz / 2, sz, sz, col);
        }
        let (lx, ly, lsrc, _) = ui.recent_pts[0];
        let hdr_lbl = if lsrc.is_simulated() { "LAST SIM SRC   : " } else { "LAST FINGER SRC: " };
        draw_kv_str(painter, pad.x as usize + 32, pad.y as usize + 74, hdr_lbl, lsrc.label(), pal.text1, if lsrc.is_simulated() { pal.accent } else { pal.ok });
        draw_labeled_u64_line(painter, pad.x as usize + 32, pad.y as usize + 114, "LAST X=", lx as u64, "", pal.text0);
        draw_labeled_u64_line(painter, pad.x as usize + 280, pad.y as usize + 114, "LAST Y=", ly as u64, "", pal.text0);
    }

    let b_clr = targets[1];
    let b_diag = targets[2];
    painter.draw_glass_card(b_clr.x as usize, b_clr.y as usize, b_clr.w as usize, b_clr.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_clr.x as usize, b_clr.y as usize, b_clr.w as usize, b_clr.h as usize, "CLEAR PAD", pal.text0, 2);
    painter.draw_glass_card(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, "DIAGNOSTICS", pal.accent, 2);
}

pub unsafe fn render_screen_frame(
    painter: &mut HardwareScreenPainter,
    uptime_sec: u32,
    timer_live: bool,
    ui: &ShellUiState,
) {
    let pal = ui.palette();
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT, pal.base0);
    render_status_bar(painter, uptime_sec, timer_live, ui);
    render_page_header(painter, ui);

    match ui.screen {
        AppScreen::Home => render_home_screen(painter, ui),
        AppScreen::QuickSettings => render_quick_settings_screen(painter, ui),
        AppScreen::Settings => render_settings_screen(painter, ui),
        AppScreen::AboutDevice => render_about_screen(painter, ui, uptime_sec),
        AppScreen::HardwareDiagnostics => render_hardware_diagnostics_screen(painter, ui),
        AppScreen::DisplayTest => render_display_test_screen(painter, ui),
        AppScreen::TouchTest => render_touch_test_screen(painter, ui),
    }

    render_bottom_nav(painter, ui);
    render_focus_outline(painter, ui);
    draw_virtual_pointer(painter, ui);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRefreshKind {
    None,
    StatusBarOnly,
    FullFrame,
}

pub fn should_refresh_display(
    screen: AppScreen,
    first_frame: bool,
    ui_dirty: bool,
    timer_changed: bool,
    second_changed: bool,
    diag_changed: bool,
) -> DisplayRefreshKind {
    let diag_refresh = screen == AppScreen::HardwareDiagnostics && second_changed && diag_changed;
    if first_frame || ui_dirty || timer_changed || diag_refresh {
        DisplayRefreshKind::FullFrame
    } else if second_changed {
        DisplayRefreshKind::StatusBarOnly
    } else {
        DisplayRefreshKind::None
    }
}

/// Shared harness event dispatcher used identically by hardware loop and host emulator tests.
pub fn dispatch_harness_event(ui: &mut ShellUiState, ev: KernelTouchPoint) -> bool {
    match ev.id {
        CAPACITIVE_TOUCH_ID | CAPACITIVE_POLL_TAG_ID => {
            let src = if ev.id == CAPACITIVE_TOUCH_ID {
                PointerSource::CapacitiveIrq
            } else {
                PointerSource::CapacitivePoll
            };
            let kind = match ev.action {
                KernelTouchAction::Down => PointerKind::Down,
                KernelTouchAction::Move => PointerKind::Move,
                KernelTouchAction::Up => PointerKind::Up,
                KernelTouchAction::Cancel => PointerKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != PointerKind::Move || moved_enough {
                handle_pointer_event(ui, PointerEvent { x: ev.x, y: ev.y, kind }, src);
                return true;
            }
            false
        }
        #[cfg(test)]
        SIMULATED_TOUCH_ID => {
            if ev.action == KernelTouchAction::Down {
                record_simulated_touch_event();
            }
            let kind = match ev.action {
                KernelTouchAction::Down => PointerKind::Down,
                KernelTouchAction::Move => PointerKind::Move,
                KernelTouchAction::Up => PointerKind::Up,
                KernelTouchAction::Cancel => PointerKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != PointerKind::Move || moved_enough {
                handle_pointer_event(
                    ui,
                    PointerEvent { x: ev.x, y: ev.y, kind },
                    PointerSource::SimulatedInput,
                );
                return true;
            }
            false
        }
        K58_EVENT_SHORT_NEXT_ID => {
            let targets = screen_targets(ui.screen);
            if !targets.is_empty() {
                ui.focus_idx = (ui.focus_idx + 1) % targets.len();
                let (nx, ny) = focus_center(ui.screen, ui.focus_idx);
                ui.status_feedback = targets[ui.focus_idx].label;
                handle_pointer_event(
                    ui,
                    PointerEvent { x: nx, y: ny, kind: PointerKind::Move },
                    PointerSource::K58Virtual,
                );
                return true;
            }
            false
        }
        K58_EVENT_LONG_TAP_ID => {
            let (px, py) = (ui.pointer_x, ui.pointer_y);
            handle_pointer_event(
                ui,
                PointerEvent { x: px, y: py, kind: PointerKind::Down },
                PointerSource::K58Virtual,
            );
            handle_pointer_event(
                ui,
                PointerEvent { x: px, y: py, kind: PointerKind::Up },
                PointerSource::K58Virtual,
            );
            true
        }
        _ => false,
    }
}

#[cfg(not(test))]
fn resolution_flags_mask(r: &crate::mm::dtb::DmaAddressResolution) -> u8 {
    crate::ui::shell::pack_dma_flags(
        r.aligned_1k,
        r.in_ram_bank,
        r.in_reserved,
        r.in_kernel_ttbr1_map,
        r.in_frame_allocator,
        r.unsafe_to_dereference,
        r.reserved.no_map,
        r.reserved.from_memreserve,
    )
}

#[cfg(not(test))]
pub fn collect_system_snapshot(uptime_sec: u32, timer_live: bool) -> crate::ui::SystemSnapshot {
    let tp = super::ilitek_tddi::get_report();
    let probes = super::hanoip_probes::hanoip_probes_report();
    let ws = super::hanoip_wireless::wireless_snapshot();
    let ufs_rep = telemetry_ufs_u0();
    let mut ufs_ram_banks = [(0u64, 0u64); 16];
    let n_banks = (ufs_rep.dtb_ram_bank_count as usize).min(16);
    for i in 0..n_banks {
        ufs_ram_banks[i] = (ufs_rep.dtb_ram_banks[i].base, ufs_rep.dtb_ram_banks[i].size);
    }
    let (disp_ok, dsi_mode) = telemetry_display_panel();
    let (backlight_mode_label, backlight_hw_label) = telemetry_backlight();
    let (irq_ticks, gic_live) = telemetry_irq_ticks_and_gic();
    let (k58_tlmm, _vol_down_tlmm, _vol_up_tlmm) = unsafe { get_key_levels() };
    let pmic = super::hanoip_pmic::report();
    let k58 = if pmic.kpdpwr_pressed { 0 } else { k58_tlmm };
    let vol_down = if pmic.resin_pressed { 0 } else { 1 };
    let vol_up = if pmic.vol_up_pressed { 0 } else { 1 };
    let (cap_irq, cap_poll, _k58_cnt, _) = unsafe { get_event_source_counts() };
    let low_samples = super::ilitek_tddi::count_int9_low_samples(&tp.int9_samples);
    let ts = crate::time::snapshot_now();

    crate::ui::SystemSnapshot {
        build_hash: option_env!("INDK_GIT_HASH").unwrap_or("29E34AD4"),
        fw_sha_short: "3C73387B",
        uptime_sec,
        timer_live,
        cntfrq_hz: telemetry_cntfrq_hz(),
        total_ram_mb: telemetry_total_ram_mb(),
        irq_ticks,
        gic_live,
        display_verified: disp_ok,
        dsi_mode,
        ufs_probed_ok: telemetry_ufs_ready(),
        ufs_data_live: ufs_rep.status == super::ufs_hanoip::UfsProbeStatus::ReadOnlyVerified,
        ufs_ro_guard: !ufs_rep.persistent_rw_active,
        ufs_rw_persistent: ufs_rep.persistent_rw_active,
        ufs_ownership_label: ufs_rep.ownership_verdict.as_short_label(),
        ufs_persist_lun: ufs_rep.persistent_lun,
        ufs_persist_start_lba: ufs_rep.persistent_part_start_lba,
        ufs_persist_blocks: ufs_rep.persistent_part_blocks,
        ufs_persist_part_name: ufs_rep.persistent_part_name,
        ufs_persist_part_name_len: ufs_rep.persistent_part_name_len,
        ufs_persist_writes: ufs_rep.persistent_writes_issued,
        ufs_persist_syncs: ufs_rep.persistent_syncs_issued,
        ufs_blocked_writes: ufs_rep.blocked_write_attempts,
        ufs_persist_boot_count: crate::fs::persist::persisted_boot_count(),
        ufs_persist_note: ufs_rep.persistent_stage_note,
        persist_mounted: crate::fs::persist::is_persistent_active(),
        persist_restored_existing: crate::fs::persist::persistent_restored_existing(),
        touch_ap_ready: tp.ap_ready,
        touch_stage: super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        touch_note: tp.note,
        variant_ice_exit: tp.variant_with_ice_exit,
        crc_bypassed: tp.crc_bypassed,
        chip_pid: tp.chip_pid,
        core_ver: tp.core_ver,
        proto_ver: tp.proto_ver,
        fw_ver: tp.fw_ver,
        sclk_khz: tp.cfg_sclk_khz,
        measured_kbps: tp.measured_kbps,
        bytes_uploaded: tp.bytes_uploaded,
        blocks_uploaded: tp.blocks_uploaded,
        irq_pkts: tp.irq_touch_pkts,
        poll_pkts: tp.poll_touch_pkts,
        pkt_ok: tp.pkt_ok_count,
        pkt_err: tp.pkt_err_count,
        ack_rx_count: tp.ack_rx_count,
        last_ack_sum: tp.last_ack_calc_sum,
        int9_edges: tp.int9_touch_edges,
        int9_low_samples: low_samples,
        gpio9_raw: tp.ap_gpio9_raw,
        k58: k58 as u8,
        vol_down: vol_down as u8,
        vol_up: vol_up as u8,
        last_touch_x: tp.last_x,
        last_touch_y: tp.last_y,
        last_touch_down: tp.touch_down,
        cap_irq_events: cap_irq,
        cap_poll_events: cap_poll,
        sim_events: 0,
        rx_f3: tp.rx_f3_busy,
        rx_24: tp.rx_24,
        rx_22: tp.rx_22,
        rx_21: tp.rx_21,
        spmi_probed_ok: probes.spmi.status.is_ready(),
        spmi_status_label: probes.spmi.status.as_label(),
        spmi_arb_ver: probes.spmi.arb_version_raw,
        tsens_probed_ok: probes.tsens.status.is_ready(),
        tsens_status_label: probes.tsens.status.as_label(),
        tsens0_deci_c: super::hanoip_pmic::report().tsens0_deci_c.or(probes.tsens.tsens0.temp_deci_c),
        usb_dwc3_probed_ok: {
            let u = crate::drivers::usb_dwc3::report();
            if u.last_error == "DEFERRED: USB DWC3 ISOLATED" {
                false
            } else {
                probes.usb_dwc3.status.is_ready() || u.initialized
            }
        },
        usb_dwc3_status_label: {
            let u = crate::drivers::usb_dwc3::report();
            if u.configured {
                "USB CDC-ACM CONNECTED"
            } else if u.initialized {
                "USB DWC3 DEVICE ARMED"
            } else if u.last_error == "DEFERRED: USB DWC3 ISOLATED" {
                "USB DWC3 DEFERRED"
            } else {
                probes.usb_dwc3.status.as_label()
            }
        },
        usb_dwc3_id: {
            let u = crate::drivers::usb_dwc3::report();
            if u.gsnpsid != 0 { u.gsnpsid } else { probes.usb_dwc3.gsnpsid_raw }
        },
        usb_diag_tuple: {
            let u = crate::drivers::usb_dwc3::report();
            (u.dsts_raw, u.dctl_raw, u.qcfg_raw, u.hspy_raw)
        },
        usb_evt_irq_cnts: {
            let u = crate::drivers::usb_dwc3::report();
            (u.event_count, u.irq_count)
        },
        wall_epoch_sec: ts.utc_epoch_sec,
        wall_subsec_ms: ts.subsec_ms,
        wall_source: ts.source,
        monotonic_ms: ts.monotonic_ms,
        pm6150_rtc_status: ts.pm6150_rtc_status,
        backlight_mode_label,
        backlight_hw_label,
        ufs_handoff_label: ufs_rep.handoff_state.as_label(),
        ufs_dtbo_merged: ufs_rep.dt_runtime_dtbo_merged,
        ufs_gdsc_reg: ufs_rep.gdsc_reg,
        ufs_clk_mask: ufs_rep.ufs_clk_mask,
        ufs_tlmm_rst: ufs_rep.tlmm_reset_io,
        ufs_hce: ufs_rep.reg_hce,
        ufs_hcs: ufs_rep.reg_hcs,
        ufs_ver: ufs_rep.reg_ver,
        ufs_cap: ufs_rep.reg_cap,
        ufs_utrlba: ufs_rep.reg_utrlba,
        ufs_utrlrsr: ufs_rep.reg_utrlrsr,
        ufs_tlmm_rst_ctl: ufs_rep.tlmm_reset_ctl,
        ufs_utrlbau: ufs_rep.reg_utrlbau,
        ufs_utrldbr: ufs_rep.reg_utrldbr,
        ufs_utrlcnr_supported: ufs_rep.utrlcnr_supported,
        ufs_utrlcnr: ufs_rep.reg_utrlcnr,
        ufs_utmrlba: ufs_rep.reg_utmrlba,
        ufs_utmrlbau: ufs_rep.reg_utmrlbau,
        ufs_utmrlrsr: ufs_rep.reg_utmrlrsr,
        ufs_utmrldbr: ufs_rep.reg_utmrldbr,
        ufs_is: ufs_rep.reg_is,
        ufs_ie: ufs_rep.reg_ie,
        ufs_uecpa: ufs_rep.reg_uecpa,
        ufs_uecdl: ufs_rep.reg_uecdl,
        ufs_uecn: ufs_rep.reg_uecn,
        ufs_uect: ufs_rep.reg_uect,
        ufs_uecdme: ufs_rep.reg_uecdme,
        ufs_hcpid: ufs_rep.reg_hcpid,
        ufs_hcmid: ufs_rep.reg_hcmid,
        ufs_dt_iommus: ufs_rep.dt_iommus_present,
        ufs_queue_label: ufs_rep.queue_ownership.as_label(),
        ufs_utrl_class_label: ufs_rep.utrl_resolution.class.label(),
        ufs_utrl_flags_mask: resolution_flags_mask(&ufs_rep.utrl_resolution),
        ufs_utrl_ram_base: ufs_rep.utrl_resolution.ram_bank.base,
        ufs_utrl_ram_size: ufs_rep.utrl_resolution.ram_bank.size,
        ufs_utrl_rsv_base: ufs_rep.utrl_resolution.reserved.base,
        ufs_utrl_rsv_size: ufs_rep.utrl_resolution.reserved.size,
        ufs_utrl_rsv_label: ufs_rep.utrl_resolution.reserved.label,
        ufs_utrl_rsv_label_len: ufs_rep.utrl_resolution.reserved.label_len,
        ufs_utrl_prev_base: ufs_rep.utrl_resolution.prev_reserved.base,
        ufs_utrl_prev_size: ufs_rep.utrl_resolution.prev_reserved.size,
        ufs_utrl_prev_label: ufs_rep.utrl_resolution.prev_reserved.label,
        ufs_utrl_prev_label_len: ufs_rep.utrl_resolution.prev_reserved.label_len,
        ufs_utrl_next_base: ufs_rep.utrl_resolution.next_reserved.base,
        ufs_utrl_next_size: ufs_rep.utrl_resolution.next_reserved.size,
        ufs_utrl_next_label: ufs_rep.utrl_resolution.next_reserved.label,
        ufs_utrl_next_label_len: ufs_rep.utrl_resolution.next_reserved.label_len,
        ufs_utmrl_class_label: ufs_rep.utmrl_resolution.class.label(),
        ufs_utmrl_flags_mask: resolution_flags_mask(&ufs_rep.utmrl_resolution),
        ufs_utmrl_ram_base: ufs_rep.utmrl_resolution.ram_bank.base,
        ufs_utmrl_ram_size: ufs_rep.utmrl_resolution.ram_bank.size,
        ufs_utmrl_rsv_base: ufs_rep.utmrl_resolution.reserved.base,
        ufs_utmrl_rsv_size: ufs_rep.utmrl_resolution.reserved.size,
        ufs_utmrl_rsv_label: ufs_rep.utmrl_resolution.reserved.label,
        ufs_utmrl_rsv_label_len: ufs_rep.utmrl_resolution.reserved.label_len,
        ufs_alloc_base: ufs_rep.alloc_window_base,
        ufs_alloc_size: ufs_rep.alloc_window_size,
        ufs_safe_ceiling: ufs_rep.safe_ceiling,
        ufs_dtb_addr: ufs_rep.dtb_addr,
        ufs_dtb_size: ufs_rep.dtb_size,
        ufs_ram_bank_count: ufs_rep.dtb_ram_bank_count,
        ufs_reserved_count: ufs_rep.dtb_reserved_count,
        ufs_memreserve_count: ufs_rep.dtb_memreserve_count,
        ufs_ram_banks,
        wifi_dtb_present: probes.wifi.icnss_dtb,
        wifi_driver_ready: probes.wifi.status.is_ready(),
        wifi_hw_initializing: ws.wifi_initializing,
        wifi_icnss_base: probes.wifi.icnss_base,
        wifi_mac_valid: probes.wifi.mac_found,
        wifi_mac: probes.wifi.mac_addr,
        wifi_status_label: probes.wifi.status_label(),
        wifi_stage_detail: ws.wifi_detail_label,
        wifi_power_on: ws.wifi_power_rails_on,
        wifi_ipv4: ws.wifi_ipv4,
        wifi_dhcp_bound: ws.wifi_dhcp_bound,
        bt_dtb_present: probes.bt.wcn3990_dtb && probes.bt.hsuart_dtb,
        bt_driver_ready: probes.bt.status.is_ready(),
        bt_hw_initializing: ws.bt_initializing,
        bt_hsuart_base: probes.bt.hsuart_base,
        bt_mac_valid: probes.bt.mac_found,
        bt_mac: probes.bt.mac_addr,
        bt_status_label: probes.bt.status_label(),
        bt_stage_detail: ws.bt_detail_label,
        bt_power_on: ws.bt_power_rails_on,
        bt_fw_loaded: ws.bt_fw_bytes > 0,
        bt_connected: matches!(ws.bt_stage, crate::drivers::wcn3990_bt::BtHwStage::Connected),
        bt_edl_soc_id: ws.bt_edl_soc_id,
        bt_hci_version: ws.bt_hci_version,
        wireless_power_summary: if ws.executed_on_target {
            ws.rpmh_diag_label
        } else {
            "UNPROBED (HOST)"
        },
        rpmh_diag_tuple: ws.rpmh_diag_tuple,
        bt_diag_tuple: ws.bt_diag_tuple,
        pil_diag_tuple: ws.pil_diag_tuple,
        pil_meta_diag: ws.pil_meta_diag,
        pil_gcc_diag: ws.pil_gcc_diag,
        pil_ipc_diag: ws.pil_ipc_diag,
        w_ipc_diag_tuple: ws.w_ipc_diag_tuple,
        audio_dtb_present: probes.audio.lpass_dtb,
        audio_driver_ready: probes.audio.status.is_ready(),
        audio_status_label: probes.audio.audio_label(),
        audio_hw_path: {
            let asnap = crate::services::audio::snapshot();
            if asnap.hw_path != crate::ui::audio_service::AudioHardwarePath::Unavailable {
                asnap.hw_path
            } else if super::audio_hanoip::status().aw882xx_chip_id.is_some()
                || super::audio_hanoip::status().fsa4480_dev_id.is_some()
            {
                crate::ui::audio_service::AudioHardwarePath::CodecProbedAdspPending
            } else {
                crate::ui::audio_service::AudioHardwarePath::Unavailable
            }
        },
        audio_playback_state: crate::services::audio::snapshot().playback_state,
        audio_frames_mixed: crate::services::audio::snapshot()
            .pcm_frames_mixed
            .min(u32::MAX as u64) as u32,
        audio_spectrum_bands: crate::hal::platform::audio_hanoip::pcm_spectrum_bands(),
        aw882xx_chip_id: super::audio_hanoip::status().aw882xx_chip_id,
        wired_headset_present: super::audio_hanoip::status().wired_headset_present,
        battery: crate::services::battery::snapshot(),
        location_hw: crate::services::location::hardware_status(),
        camera_hw: crate::services::camera::snapshot(),
        modem_voice_online: crate::services::telephony::snapshot().voice_qmi_online,
        modem_wms_online: crate::services::messaging::snapshot().wms_qmi_online,
        modem_sim_ready: crate::services::telephony::snapshot().sim_status == crate::services::telephony::SimSlotStatus::Present,
        modem_signal_dbm: crate::services::telephony::snapshot().signal_dbm,
        modem_status_label: crate::services::telephony::snapshot().reg_status.label(),
        alarm_wake_cap: crate::services::alarm::report().wake_capability,
        pm6150_alarm_ctl_raw: crate::services::alarm::report().pm6150_alarm_en_ctl,
        haptics_dtb_present: probes.audio.vibrator_dtb,
        haptics_driver_ready: super::hanoip_pmic::report().vib_writable || probes.audio.vibrator_write_ready,
        haptics_status_label: if super::hanoip_pmic::report().initialized {
            super::hanoip_pmic::report().vib_last_status
        } else {
            probes.audio.haptics_label()
        },
        disp_active_fb: super::display_panel::mdss_scanout_geometry().active_scanout_fb as u32,
        disp_shadow_active: super::display_panel::mdss_scanout_geometry().shadow_fb_active,
        disp_vig0_addr: super::display_panel::mdss_scanout_geometry().vig0_addr,
        disp_vig0_out: super::display_panel::mdss_scanout_geometry().vig0_out_size,
        disp_dma0_addr: super::display_panel::mdss_scanout_geometry().dma0_addr,
        disp_dma0_out: super::display_panel::mdss_scanout_geometry().dma0_out_size,
        disp_lm0_out: super::display_panel::mdss_scanout_geometry().lm0_out_size,
        disp_stride_bytes: super::display_panel::mdss_scanout_geometry().active_stride_bytes,
        disp_src_format: super::display_panel::mdss_scanout_geometry().active_src_format,
        free_ram_kib: ((crate::mm::FRAME_ALLOCATOR.lock().free_frames() * crate::mm::PAGE_SIZE) / 1024)
            .min(u32::MAX as usize) as u32,
    }
}

#[cfg(test)]
pub fn collect_system_snapshot(uptime_sec: u32, timer_live: bool) -> crate::ui::SystemSnapshot {
    let tp = super::ilitek_tddi::get_report();
    let (cap_irq, cap_poll, _k58_cnt, _) = unsafe { get_event_source_counts() };
    let (disp_ok, dsi_mode) = telemetry_display_panel();
    let (backlight_mode_label, backlight_hw_label) = telemetry_backlight();
    crate::ui::SystemSnapshot {
        build_hash: option_env!("INDK_GIT_HASH").unwrap_or("HOST-TEST"),
        fw_sha_short: "3C73387B",
        uptime_sec,
        timer_live,
        cntfrq_hz: telemetry_cntfrq_hz(),
        total_ram_mb: telemetry_total_ram_mb(),
        irq_ticks: 0,
        gic_live: false,
        display_verified: disp_ok,
        dsi_mode,
        ufs_probed_ok: false,
        ufs_ro_guard: true,
        touch_ap_ready: tp.ap_ready,
        touch_stage: super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        touch_note: tp.note,
        variant_ice_exit: tp.variant_with_ice_exit,
        crc_bypassed: tp.crc_bypassed,
        chip_pid: tp.chip_pid,
        core_ver: tp.core_ver,
        proto_ver: tp.proto_ver,
        fw_ver: tp.fw_ver,
        sclk_khz: tp.cfg_sclk_khz,
        measured_kbps: tp.measured_kbps,
        bytes_uploaded: tp.bytes_uploaded,
        blocks_uploaded: tp.blocks_uploaded,
        irq_pkts: tp.irq_touch_pkts,
        poll_pkts: tp.poll_touch_pkts,
        pkt_ok: tp.pkt_ok_count,
        pkt_err: tp.pkt_err_count,
        ack_rx_count: tp.ack_rx_count,
        last_ack_sum: tp.last_ack_calc_sum,
        int9_edges: tp.int9_touch_edges,
        int9_low_samples: 0,
        gpio9_raw: tp.ap_gpio9_raw,
        k58: 1,
        vol_down: 1,
        vol_up: 1,
        last_touch_x: tp.last_x,
        last_touch_y: tp.last_y,
        last_touch_down: tp.touch_down,
        cap_irq_events: cap_irq,
        cap_poll_events: cap_poll,
        sim_events: get_simulated_input_count(),
        rx_f3: tp.rx_f3_busy,
        rx_24: tp.rx_24,
        rx_22: tp.rx_22,
        rx_21: tp.rx_21,
        spmi_probed_ok: false,
        spmi_status_label: "UNPROBED (HOST)",
        spmi_arb_ver: 0,
        tsens_probed_ok: false,
        tsens_status_label: "UNPROBED (HOST)",
        tsens0_deci_c: None,
        usb_dwc3_probed_ok: false,
        usb_dwc3_status_label: "UNPROBED (HOST)",
        usb_dwc3_id: 0,
        wall_epoch_sec: 0,
        wall_subsec_ms: 0,
        wall_source: crate::ui::clock::WallClockSource::UnsetMonotonicOnly,
        monotonic_ms: (uptime_sec as u64).saturating_mul(1000),
        pm6150_rtc_status: "UNPROBED (HOST)",
        backlight_mode_label,
        backlight_hw_label,
        ufs_handoff_label: "UNPROBED (HOST)",
        ufs_dtbo_merged: false,
        ufs_gdsc_reg: 0,
        ufs_clk_mask: 0,
        ufs_tlmm_rst: 0,
        ufs_hce: 0,
        ufs_hcs: 0,
        ufs_ver: 0,
        ufs_cap: 0,
        ufs_utrlba: 0,
        ufs_utrlrsr: 0,
        ..crate::ui::SystemSnapshot::empty()
    }
}

/// Shared UX-01 harness event dispatcher used identically by hardware loop and host emulator tests.
pub fn dispatch_shell_harness_event(ui: &mut crate::ui::IndosShellState, ev: KernelTouchPoint) -> bool {
    let mut reprobe = || {
        reprobe_touch_ic_action();
    };
    match ev.id {
        CAPACITIVE_TOUCH_ID | CAPACITIVE_POLL_TAG_ID => {
            let kind = match ev.action {
                KernelTouchAction::Down => crate::ui::shell::PointerInputKind::Down,
                KernelTouchAction::Move => crate::ui::shell::PointerInputKind::Move,
                KernelTouchAction::Up => crate::ui::shell::PointerInputKind::Up,
                KernelTouchAction::Cancel => crate::ui::shell::PointerInputKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != crate::ui::shell::PointerInputKind::Move || moved_enough {
                crate::ui::shell::handle_pointer_input(ui, ev.x, ev.y, kind, true, false, &mut reprobe);
                return true;
            }
            false
        }
        #[cfg(test)]
        SIMULATED_TOUCH_ID => {
            if ev.action == KernelTouchAction::Down {
                record_simulated_touch_event();
            }
            let kind = match ev.action {
                KernelTouchAction::Down => crate::ui::shell::PointerInputKind::Down,
                KernelTouchAction::Move => crate::ui::shell::PointerInputKind::Move,
                KernelTouchAction::Up => crate::ui::shell::PointerInputKind::Up,
                KernelTouchAction::Cancel => crate::ui::shell::PointerInputKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != crate::ui::shell::PointerInputKind::Move || moved_enough {
                crate::ui::shell::handle_pointer_input(ui, ev.x, ev.y, kind, false, false, &mut reprobe);
                return true;
            }
            false
        }
        K58_EVENT_SHORT_NEXT_ID => {
            crate::ui::shell::handle_k58_step(ui);
            true
        }
        K58_EVENT_LONG_TAP_ID => {
            crate::ui::shell::handle_k58_activate(ui, &mut reprobe);
            true
        }
        _ => false,
    }
}

#[cfg(not(test))]
pub unsafe fn render_dashboard(
    painter: &mut HardwareScreenPainter,
    _active_card: usize,
    uptime_sec: u32,
    _taps: u32,
    _k58_live: u32,
) {
    let mut ui = crate::ui::IndosShellState::with_security_hooks(
        crate::consent::KERNEL_UI_SECURITY_HOOKS,
    );
    ui.sync_security_baseline();
    let snap = collect_system_snapshot(uptime_sec, false);
    ui.sync_time_tick(&snap);
    crate::time::set_tz_and_format(
        ui.settings.timezone().offset_sec(),
        ui.settings.clock_24h(),
    );
    crate::ui::shell::render_shell_frame(painter, &ui, &snap);
}

/// Plays the Five-Act "From Zero to Infinity" cold-boot sequence (~4.8s at ~30 FPS)
/// before entering the interactive Ind OS shell, petting the watchdog on every frame.
#[cfg(not(test))]
fn play_cold_boot_animation(timer_freq: u64, timer_live: bool) {
    let mut anim_primary = crate::ui::BootAnimationState::new();
    let mut anim_secondary = crate::ui::BootAnimationState::new();
    let start_cnt = read_cntpct_safe();
    let mut sim_elapsed_ms: u32 = 0;
    let mut frame_idx: u32 = 0;
    let mut use_cntpct = timer_live && timer_freq >= 1000;

    while frame_idx <= 200 {
        pet_watchdog();

        let elapsed_ms = if use_cntpct {
            let delta = read_cntpct_safe().wrapping_sub(start_cnt);
            let ms = delta.saturating_mul(1000) / timer_freq;
            ms.min(crate::ui::TOTAL_BOOT_ANIM_MS as u64) as u32
        } else {
            sim_elapsed_ms.min(crate::ui::TOTAL_BOOT_ANIM_MS)
        };

        let full_clear = frame_idx == 0;
        anim_primary.set_elapsed(elapsed_ms);
        anim_secondary.set_elapsed(elapsed_ms);

        for (fb_addr, st) in [
            (HANOIP_SPLASH_FB_PRIMARY, &mut anim_primary),
            (HANOIP_SPLASH_FB_SECONDARY, &mut anim_secondary),
        ] {
            pet_watchdog();
            let mut painter = HardwareScreenPainter::new(fb_addr);
            painter.set_clip(None);
            painter.set_viewport(100, 0, 0);
            crate::ui::render_boot_frame(&mut painter, st, full_clear);
        }

        if elapsed_ms >= crate::ui::TOTAL_BOOT_ANIM_MS {
            break;
        }

        frame_idx += 1;
        if use_cntpct {
            let next_target_ms = elapsed_ms
                .saturating_add(crate::ui::BOOT_FRAME_INTERVAL_MS)
                .min(crate::ui::TOTAL_BOOT_ANIM_MS);
            let target_ticks = ((next_target_ms as u64).saturating_mul(timer_freq)) / 1000;
            let mut spin = 0u32;
            while read_cntpct_safe().wrapping_sub(start_cnt) < target_ticks && spin < 2_500_000 {
                pet_watchdog();
                core::hint::spin_loop();
                spin += 1;
            }
            if spin >= 2_500_000 {
                use_cntpct = false;
                sim_elapsed_ms = next_target_ms;
            }
        } else {
            delay_ms_freq(crate::ui::BOOT_FRAME_INTERVAL_MS, timer_freq);
            sim_elapsed_ms = sim_elapsed_ms.saturating_add(crate::ui::BOOT_FRAME_INTERVAL_MS);
        }
    }
}

/// Copy finished pixels inside `[rx..rx+rw, ry..ry+rh)` from cached shadow RAM -> live VRAM.
/// Never clears VRAM first, eliminating live scanout flicker/tearing flashes.
#[cfg(not(test))]
unsafe fn flush_shadow_rect_to_vram(
    shadow_ptr: *const u32,
    scanout_fb_phys: usize,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
) {
    if rw == 0 || rh == 0 || rx >= HANOIP_PANEL_WIDTH || ry >= HANOIP_PANEL_HEIGHT {
        return;
    }
    let x0 = rx;
    let y0 = ry;
    let x1 = core::cmp::min(rx.saturating_add(rw), HANOIP_PANEL_WIDTH);
    let y1 = core::cmp::min(ry.saturating_add(rh), HANOIP_PANEL_HEIGHT);
    let span = x1.saturating_sub(x0);
    if span == 0 || y0 >= y1 {
        return;
    }
    let dst_base = crate::mm::page_table::phys_to_kernel_ptr::<u32>(scanout_fb_phys);
    for row in y0..y1 {
        let off = row * HANOIP_PANEL_WIDTH + x0;
        core::ptr::copy_nonoverlapping(shadow_ptr.add(off), dst_base.add(off), span);
        if (row & 63) == 0 {
            pet_watchdog();
        }
    }
    #[cfg(target_arch = "aarch64")]
    core::arch::asm!("dsb sy", options(nostack, preserves_flags));
}

#[cfg(not(test))]
pub fn run_interactive_display_loop() -> ! {
    let timer_freq = read_cntfrq_safe();
    let boot_cnt = read_cntpct_safe();

    // Non-blocking check that CNTPCT_EL0 advances
    let mut timer_live = false;
    if timer_freq >= 1000 {
        for _ in 0..4096 {
            core::hint::spin_loop();
        }
        if read_cntpct_safe() != boot_cnt {
            timer_live = true;
        }
    }

    // Play the official Five-Act "From Zero to Infinity" cold boot identity cleanly into Frame 0.
    play_cold_boot_animation(timer_freq, timer_live);

    let mut last_second = 0u64;
    let mut last_wireless_slot_ms = 0u64;
    let mut wireless_next_is_bt = true;
    let mut last_ipc_poll_ms = 0u64;
    let mut last_ipc_redraw_ms = 0u64;
    let mut prev_pil_label: &'static str = "";
    let mut prev_wlfw_label: &'static str = "";
    let mut last_bt_poll_ms = 0u64;
    let mut last_bt_redraw_ms = 0u64;
    let mut prev_bt_stage_label: &'static str = "";
    let mut last_wifi_net_poll_ms = 0u64;
    let mut last_persist_flush_ms = 0u64;
    let mut wifi_scan_active = false;
    let mut wifi_scan_started_ms = 0u64;
    let mut bt_scan_active = false;
    let mut bt_conn_active = false;
    let mut boot_wireless_kicked = false;
    let mut boot_wireless_armed_ms: Option<u64> = None;
    let mut boot_wireless_idle_frames: u16 = 0;
    let mut last_timer_live = timer_live;
    let mut last_keys = (1u32, 1u32, 1u32);
    let mut last_tp_sig = (0u32, 0u32, 0u32);
    let mut first_frame = true;
    let mut ui_state = crate::ui::IndosShellState::with_security_hooks_locked(
        crate::consent::KERNEL_UI_SECURITY_HOOKS,
    );
    ui_state.sync_security_baseline();

    // Allocate Cached Normal-WB Shadow Composition Buffer (`1080 * 2460 * 4` = 10.14 MiB)
    // so UI clearing & layered widget compositing NEVER hit live scanout VRAM mid-refresh.
    let active_scanout_fb = super::display_panel::detect_active_scanout_fb();
    let shadow_fb_ptr: Option<*mut u32> = super::hanoip_resources::alloc_coherent_dma(
        HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT * 4,
        16_384,
    )
    .ok()
    .map(|(pa, _)| (crate::mm::PHYS_DIRECT_MAP + pa as usize) as *mut u32);
    super::display_panel::set_shadow_buffer_active(shadow_fb_ptr.is_some(), active_scanout_fb);
    let mut last_applied_brightness_pct: u8 = 0;
    let mut last_synced_alarm_delta: Option<Option<u32>> = None;
    let mut prev_pmic_batt_sec: u64 = 0;
    let mut last_minute_bucket: i64 = -1;
    let mut fastboot_chord_since_ms: Option<u64> = None;
    let mut prev_kpdpwr_pressed = false;
    let mut kpdpwr_down_since_ms: Option<u64> = None;
    let mut kpdpwr_long_fired = false;
    let mut kpdpwr_debounce_ms: u64 = 0;
    let mut prev_resin_pressed = false;
    let mut resin_next_repeat_ms: u64 = 0;
    let mut prev_vol_up_pressed = false;
    let mut vol_up_next_repeat_ms: u64 = 0;
    let mut prev_shot_chord_pressed = false;

    let mut touch_harness = KernelTouchControllerHarness::new();
    let mut hw_initialized = false;
    let mut subsys_probed_once = false;

    loop {
        pet_watchdog();

        let cntpct = read_cntpct_safe();
        if !timer_live && timer_freq >= 1000 && cntpct != boot_cnt {
            timer_live = true;
        }

        let current_second = if timer_live && timer_freq > 0 {
            cntpct.wrapping_sub(boot_cnt) / timer_freq
        } else {
            0
        };
        let loop_mono_ms = if timer_live && timer_freq > 0 {
            cntpct.wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
        } else {
            0
        };
        ui_state.last_mono_ms = loop_mono_ms;

        if !hw_initialized {
            hw_initialized = true;
            pet_watchdog();
            let _ = super::hanoip::verify_sp72_boot_chain(boot_cnt);
            let _ = super::hanoip::verify_sp73_kernel_core();
            let _ = super::display_panel::probe_display_panel();

            // Finalized touchscreen initialization boundary before storage or wireless probes.
            pet_watchdog();
            init_finalized_touch_subsystem(&mut touch_harness);

            pet_watchdog();
            let ts_boot = crate::time::snapshot_now();
            let pboot = crate::fs::mount_and_restore(&mut ui_state, ts_boot.utc_epoch_sec, loop_mono_ms);
            super::hanoip_resources::record_device_state(
                super::hanoip_resources::DeviceId::Ufshci,
                if pboot.disk_present && (pboot.mounted_existing || pboot.formatted_fresh) {
                    super::hanoip_resources::DeviceLifecycle::Operational
                } else {
                    super::hanoip_resources::DeviceLifecycle::Unavailable
                },
                pboot.boot_count as u32,
            );
            pet_watchdog();
            let _ = super::hanoip_probes::probe_hanoip_silicon_ro();
            // Refresh PM6150 RTC anchor once SPMI is initialized
            if let Ok(rtc_secs) = crate::drivers::spmi::spmi_read_pm6150_rtc_secs() {
                if !crate::time::snapshot_now().source.is_valid_wall_clock() {
                    let _ = rtc_secs;
                    crate::time::init_wall_clock();
                }
            }
            // Apply restored (or safe default) display brightness to WLED + DSI0 immediately
            let target_bl = ui_state.settings.brightness_percent();
            let _ = super::display_panel::apply_display_brightness(target_bl);
            last_applied_brightness_pct = target_bl;
            pet_watchdog();
            let _ = super::hanoip_pmic::init(loop_mono_ms);
            let _ = crate::services::battery::refresh_from_hardware();
            pet_watchdog();
            // USB DWC3 initialization is isolated/deferred by default because calling
            // `usb_dwc3::init()` on physical SM7150 causes a ~5s hang and white-screen reset.
            // Enable explicitly via `INDK_ENABLE_USB_DWC3_INIT=1` only for isolated debugging.
            let _ = if option_env!("INDK_ENABLE_USB_DWC3_INIT").is_some() {
                crate::drivers::usb_dwc3::init()
            } else {
                crate::drivers::usb_dwc3::mark_deferred("DEFERRED: USB DWC3 ISOLATED")
            };
            pet_watchdog();
            super::hanoip_probes::hanoip_sync_wireless_probe_report();
            let ws_boot = super::hanoip_wireless::wireless_snapshot();
            ui_state.wifi_hw_ready = ws_boot.wifi_ready;
            ui_state.wifi_hw_initializing = ws_boot.wifi_initializing;
            ui_state.bt_hw_ready = ws_boot.bt_ready;
            ui_state.bt_hw_initializing = ws_boot.bt_initializing;
            ui_state.haptics_hw_ready = super::hanoip_pmic::report().vib_writable;
            prev_pil_label = ws_boot.modem_boot_action_label;
            prev_wlfw_label = ws_boot.wlfw_stage_label;
            prev_bt_stage_label = ws_boot.bt_stage_label;
            let post_init_ms = if timer_live && timer_freq > 0 {
                read_cntpct_safe().wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
            } else {
                loop_mono_ms
            };
            boot_wireless_armed_ms = Some(post_init_ms);
            if ws_boot.wifi_ready {
                ui_state.wifi.desired_enabled = true;
                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                ui_state.wifi.last_error = None;
                ui_state.wifi.last_notice = Some("Wi-Fi Ready");
            } else {
                if !ws_boot.wifi_initializing {
                    ui_state.wifi.desired_enabled = false;
                    ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Disabled;
                    ui_state.wifi.last_error = None;
                }
                ui_state.wifi.last_notice = Some(if ws_boot.wifi_detail_label.is_empty() {
                    "Tap toggle to enable Wi-Fi"
                } else {
                    ws_boot.wifi_detail_label
                });
            }
            if ws_boot.bt_ready {
                ui_state.bluetooth.desired_enabled = true;
                ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                ui_state.bluetooth.last_error = None;
                ui_state.bluetooth.last_notice = Some("Bluetooth Ready");
            } else {
                if !ws_boot.bt_initializing {
                    ui_state.bluetooth.desired_enabled = false;
                    ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Disabled;
                    ui_state.bluetooth.last_error = None;
                }
                ui_state.bluetooth.last_notice = Some(if ws_boot.bt_detail_label.is_empty() {
                    "Tap toggle to enable Bluetooth"
                } else {
                    ws_boot.bt_detail_label
                });
            }
            crate::hal::platform::qcom_watchdog::pet();
            ui_state.status_banner = if pboot.disk_present && (pboot.mounted_existing || pboot.formatted_fresh) {
                "IndFS UFS storage mounted"
            } else {
                "RAM-only fallback active"
            };
            ui_state.full_dirty = true;
        }

        let mut touch_event_this_tick = false;
        if hw_initialized {
            let _ = super::hanoip_pmic::poll(loop_mono_ms, current_second);
            let _ = crate::drivers::usb_dwc3::poll();
            if !subsys_probed_once
                && !first_frame
                && !ui_state.pointer_down
                && boot_wireless_armed_ms
                    .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 4_500)
            {
                subsys_probed_once = true;
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing geni_i2c...");
                let _ = super::geni_i2c::probe_all_buses();
                let _ = crate::drivers::usb_dwc3::poll();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing sdhci2...");
                let _ = super::sdhci_hanoip::probe_sdhci2();
                let _ = crate::drivers::usb_dwc3::poll();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing camera/audio/sensors...");
                let _ = super::hanoip_subsystems_hw::probe_and_init(
                    super::hanoip_wireless::wireless_prefer_slot_b(),
                );
                let _ = super::camera_hanoip::probe_and_init();
                let _ = crate::services::audio::probe_hardware_and_sync(
                    ui_state.settings.sound_mode(),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Media),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Ring),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Alarm),
                    ui_state.settings.audio_route(),
                    ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
                );
                let snap_pre = collect_system_snapshot(current_second as u32, timer_live);
                let (wall_epoch, _, wall_src) = ui_state.resolve_wall_time(&snap_pre);
                let delta_s = ui_state
                    .alarms
                    .next_alarm(
                        wall_epoch,
                        wall_src.is_valid_wall_clock(),
                        ui_state.settings.timezone().offset_sec(),
                    )
                    .map(|(_, t_utc, _, _)| t_utc.saturating_sub(wall_epoch).max(1) as u32);
                let _ = crate::services::alarm::sync_rtc_alarm_hardware(delta_s);
                last_synced_alarm_delta = Some(delta_s);
                crate::hal::platform::qcom_watchdog::pet();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probes complete");
                ui_state.full_dirty = true;
            }
            if let Some(usb_bl) = crate::drivers::usb_dwc3::take_pending_brightness() {
                if ui_state.settings.set_brightness_percent(crate::ui::settings_store::STORE_ALL_CAPS, usb_bl).is_ok() {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_SETTINGS;
                    last_applied_brightness_pct = ui_state.settings.brightness_percent();
                    ui_state.full_dirty = true;
                }
            }
            if let Some(to_bootloader) = crate::drivers::usb_dwc3::take_pending_reboot() {
                if crate::fs::is_persistent_active() {
                    let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                }
                if to_bootloader {
                    super::hanoip::psci_reboot_bootloader();
                } else {
                    super::hanoip::psci_system_reset();
                }
            }
            let _ = touch_harness.poll_hardware(true, cntpct, ui_state.screen as usize);

            // Enforce TouchInput consent at hardware ingestion boundary (`HIGH-02`) while
            // keeping physical K58 accessibility button events flowing so user can re-enable.
            let touch_permitted = ui_state.is_scope_enforced(crate::ui::ConsentScope::TouchInput);
            if touch_permitted {
                // Real capacitive digitizer input -> explicit CapacitiveIrq or CapacitivePoll source
                if let Some((mut tp_ev, via_irq)) = super::ilitek_tddi::poll_capacitive_touch() {
                    touch_event_this_tick = true;
                    if tp_ev.action == KernelTouchAction::Down {
                        record_capacitive_touch_event(via_irq);
                    }
                    tp_ev.id = if via_irq { CAPACITIVE_TOUCH_ID } else { CAPACITIVE_POLL_TAG_ID };
                    let _ = touch_harness.post_event(tp_ev);
                }
            } else {
                // Drain one hardware controller report without routing into UI while TouchInput is revoked.
                if super::ilitek_tddi::poll_capacitive_touch().is_some() {
                    touch_event_this_tick = true;
                }
            }

            while let Some(ev) = touch_harness.pop_event() {
                touch_event_this_tick = true;
                if !touch_permitted
                    && (ev.id == CAPACITIVE_TOUCH_ID || ev.id == CAPACITIVE_POLL_TAG_ID)
                {
                    continue;
                }
                let _ = dispatch_shell_harness_event(&mut ui_state, ev);
            }
            crate::ui::tick_active_gesture(&mut ui_state, loop_mono_ms, &mut || {
                reprobe_touch_ic_action();
            });

            let tp_idle = !touch_event_this_tick
                && !ui_state.pointer_down
                && !super::ilitek_tddi::get_report().touch_down;
            if !boot_wireless_kicked && tp_idle {
                let settled = if timer_live && timer_freq > 0 {
                    boot_wireless_armed_ms
                        .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 3_000)
                } else {
                    boot_wireless_idle_frames >= 180
                };
                if !settled {
                    boot_wireless_idle_frames = boot_wireless_idle_frames.saturating_add(1);
                } else {
                    boot_wireless_kicked = true;
                    last_wireless_slot_ms = loop_mono_ms;
                    super::hanoip_wireless::set_boot_trace_hook(None);
                    let ws_kick = super::hanoip_wireless::wireless_kick_nonblocking_boot();
                    super::hanoip_probes::hanoip_sync_wireless_probe_report();
                    ui_state.wifi_hw_ready = ws_kick.wifi_ready;
                    ui_state.wifi_hw_initializing = ws_kick.wifi_initializing;
                    ui_state.bt_hw_ready = ws_kick.bt_ready;
                    ui_state.bt_hw_initializing = ws_kick.bt_initializing;
                    if ws_kick.wifi_ready {
                        ui_state.wifi.desired_enabled = true;
                        ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some("Wi-Fi ready");
                    } else if ws_kick.wifi_initializing {
                        ui_state.wifi.desired_enabled = true;
                        ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                    } else {
                        ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                    }
                    if ws_kick.bt_ready {
                        ui_state.bluetooth.desired_enabled = true;
                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some("Bluetooth ready");
                    } else if ws_kick.bt_initializing {
                        ui_state.bluetooth.desired_enabled = true;
                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some("Starting Bluetooth");
                    } else {
                        ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                    }
                    last_ipc_redraw_ms = loop_mono_ms;
                    last_bt_redraw_ms = loop_mono_ms;
                    ui_state.full_dirty = true;
                }
            }

            if let Some(enable) = ui_state.pending_wifi_hw_toggle.take() {
                if !enable {
                    wifi_scan_active = false;
                }
                match super::hanoip_wireless::wifi_set_enabled(enable) {
                    Ok(ws) => {
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.wifi_hw_ready = ws.wifi_ready;
                        ui_state.wifi_hw_initializing = ws.wifi_initializing;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.phase = if !enable {
                            crate::ui::connectivity::WifiRadioPhase::Disabled
                        } else if ws.wifi_dhcp_bound {
                            crate::ui::connectivity::WifiRadioPhase::Connected
                        } else if ws.wifi_ready {
                            crate::ui::connectivity::WifiRadioPhase::Ready
                        } else {
                            crate::ui::connectivity::WifiRadioPhase::Enabling
                        };
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some(if !enable {
                            "Wi-Fi off"
                        } else if ws.wifi_ready {
                            "Wi-Fi ready"
                        } else {
                            "Starting Wi-Fi"
                        });
                        ui_state.status_banner = ui_state.wifi.last_notice.unwrap_or("Wi-Fi updated");
                    }
                    Err(_msg) => {
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.wifi_hw_ready = false;
                        ui_state.wifi_hw_initializing = false;
                        if enable {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                        }
                        ui_state.status_banner = "Wi-Fi unavailable";
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_wifi_hw_disconnect {
                ui_state.pending_wifi_hw_disconnect = false;
                let _ = super::hanoip_probes::hanoip_wifi_disconnect();
                super::hanoip_probes::hanoip_sync_wireless_probe_report();
                let ws = super::hanoip_wireless::wireless_snapshot();
                ui_state.wifi_hw_ready = ws.wifi_ready;
                ui_state.wifi.phase = if ws.wifi_ready {
                    crate::ui::connectivity::WifiRadioPhase::Ready
                } else {
                    crate::ui::connectivity::WifiRadioPhase::Disabled
                };
                ui_state.wifi.last_error = None;
                ui_state.wifi.last_notice = Some("Disconnected from Wi-Fi network");
                ui_state.status_banner = "Disconnected Wi-Fi";
                ui_state.full_dirty = true;
            }

            if let Some(id) = ui_state.pending_wifi_hw_connect.take() {
                if let Some(prof) = ui_state.wifi.find_profile(id).copied() {
                    let sec = match prof.security {
                        crate::ui::connectivity::WifiSecurityKind::Open => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Open
                        }
                        crate::ui::connectivity::WifiSecurityKind::Wpa2Psk => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Wpa2Psk
                        }
                        crate::ui::connectivity::WifiSecurityKind::Wpa3Sae => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Wpa3Sae
                        }
                    };
                    let mut matched_bssid = [0u8; 6];
                    for sr in ui_state.wifi.scan_results.iter() {
                        if sr.active && sr.ssid_str() == prof.ssid_str() {
                            matched_bssid = sr.bssid;
                            break;
                        }
                    }
                    match super::hanoip_probes::hanoip_wifi_connect_passphrase(
                        prof.ssid_str(),
                        matched_bssid,
                        sec,
                        prof.psk_str().as_bytes(),
                    ) {
                        Ok(()) => {
                            ui_state.wifi.phase = if sec == crate::drivers::wcn3990_wifi::Iee80211Security::Open {
                                crate::ui::connectivity::WifiRadioPhase::DhcpWait
                            } else {
                                crate::ui::connectivity::WifiRadioPhase::Authenticating
                            };
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Connecting to Wi-Fi...");
                            ui_state.status_banner = "Connecting to Wi-Fi...";
                        }
                        Err(_msg) => {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi connection failed");
                            ui_state.status_banner = "Wi-Fi connection failed";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_wifi_hw_scan {
                ui_state.pending_wifi_hw_scan = false;
                if !ui_state.wifi_hw_ready && ui_state.wifi_hw_initializing {
                    ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                    ui_state.wifi.phase_since_ms = loop_mono_ms;
                    ui_state.wifi.last_error = None;
                    ui_state.wifi.last_notice = Some("Starting Wi-Fi...");
                    ui_state.status_banner = "Starting Wi-Fi...";
                } else {
                    match super::hanoip_probes::hanoip_wifi_start_scan_async() {
                        Ok(()) => {
                            wifi_scan_active = true;
                            wifi_scan_started_ms = loop_mono_ms;
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Scanning;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Scanning for Wi-Fi networks...");
                            ui_state.status_banner = "Scanning for Wi-Fi networks...";
                        }
                        Err(msg) => {
                            wifi_scan_active = false;
                            let ws = super::hanoip_wireless::wireless_snapshot();
                            ui_state.wifi_hw_ready = ws.wifi_ready;
                            ui_state.wifi_hw_initializing = ws.wifi_initializing;
                            if ws.wifi_initializing && !ws.wifi_ready {
                                ui_state.wifi.desired_enabled = true;
                                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                                ui_state.wifi.phase_since_ms = loop_mono_ms;
                                ui_state.wifi.last_error = None;
                                ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                                ui_state.status_banner = "Starting Wi-Fi...";
                            } else {
                                ui_state.wifi.fail_scan_with_hw_error("Unable to scan Wi-Fi right now");
                                let _ = msg;
                                ui_state.status_banner = "Unable to scan Wi-Fi right now";
                            }
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if let Some(enable) = ui_state.pending_bt_hw_toggle.take() {
                if !enable {
                    bt_scan_active = false;
                    bt_conn_active = false;
                }
                match super::hanoip_wireless::bt_set_enabled(enable) {
                    Ok(ws) => {
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.phase = if !enable {
                            crate::ui::connectivity::BtRadioPhase::Disabled
                        } else if ws.bt_ready {
                            crate::ui::connectivity::BtRadioPhase::Ready
                        } else {
                            crate::ui::connectivity::BtRadioPhase::HciResetting
                        };
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some(if !enable {
                            "Bluetooth off"
                        } else if ws.bt_ready {
                            "Bluetooth ready"
                        } else {
                            "Starting Bluetooth"
                        });
                        ui_state.status_banner =
                            ui_state.bluetooth.last_notice.unwrap_or("Bluetooth updated");
                    }
                    Err(_msg) => {
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.bt_hw_ready = false;
                        ui_state.bt_hw_initializing = false;
                        if enable {
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                        }
                        ui_state.status_banner = "Bluetooth unavailable";
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_hw_disconnect {
                ui_state.pending_bt_hw_disconnect = false;
                bt_conn_active = false;
                let _ = super::hanoip_probes::hanoip_bt_disconnect();
                super::hanoip_probes::hanoip_sync_wireless_probe_report();
                let ws = super::hanoip_wireless::wireless_snapshot();
                ui_state.bt_hw_ready = ws.bt_ready;
                ui_state.bluetooth.phase = if ws.bt_ready {
                    crate::ui::connectivity::BtRadioPhase::Ready
                } else {
                    crate::ui::connectivity::BtRadioPhase::Disabled
                };
                ui_state.bluetooth.last_error = None;
                ui_state.bluetooth.last_notice = Some("Bluetooth disconnected cleanly");
                ui_state.status_banner = "Disconnected Bluetooth device";
                ui_state.full_dirty = true;
            }

            if let Some(id) = ui_state.pending_bt_hw_connect.take() {
                if let Some(dev) = ui_state.bluetooth.find_device(id).copied() {
                    match super::hanoip_probes::hanoip_bt_start_connect_async(dev.addr, dev.is_ble, loop_mono_ms) {
                        Ok(()) => {
                            bt_conn_active = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Pairing;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Connecting Bluetooth link...");
                            ui_state.status_banner = "Connecting Bluetooth device...";
                        }
                        Err(_msg) => {
                            bt_conn_active = false;
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth connection failed");
                            ui_state.status_banner = "Bluetooth connection failed";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_hw_scan {
                ui_state.pending_bt_hw_scan = false;
                if !ui_state.bt_hw_ready && ui_state.bt_hw_initializing {
                    ui_state.bluetooth.desired_enabled = true;
                    ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                    ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                    ui_state.bluetooth.last_error = None;
                    ui_state.bluetooth.last_notice = Some("Starting Bluetooth...");
                    ui_state.status_banner = "Starting Bluetooth...";
                } else {
                    match super::hanoip_probes::hanoip_bt_start_scan_async(loop_mono_ms) {
                        Ok(()) => {
                            bt_scan_active = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Scanning;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Scanning for nearby devices...");
                            ui_state.status_banner = "Scanning Bluetooth devices...";
                        }
                        Err(_msg) => {
                            bt_scan_active = false;
                            ui_state.bluetooth.fail_scan_with_hw_error("Unable to scan for Bluetooth devices");
                            ui_state.status_banner = "Unable to scan for Bluetooth devices";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if (ui_state.persist_dirty_flags & crate::ui::shell::PERSIST_DIRTY_ALARMS) != 0 {
                let snap_now = collect_system_snapshot(current_second as u32, timer_live);
                let (wall_epoch, _, wall_src) = ui_state.resolve_wall_time(&snap_now);
                let delta_s = ui_state
                    .alarms
                    .next_alarm(
                        wall_epoch,
                        wall_src.is_valid_wall_clock(),
                        ui_state.settings.timezone().offset_sec(),
                    )
                    .map(|(_, t_utc, _, _)| t_utc.saturating_sub(wall_epoch).max(1) as u32);
                if Some(delta_s) != last_synced_alarm_delta {
                    let _ = crate::services::alarm::sync_rtc_alarm_hardware(delta_s);
                    last_synced_alarm_delta = Some(delta_s);
                }
            }
            let tp_idle_for_flush = !ui_state.pointer_down && !super::ilitek_tddi::get_report().touch_down;
            if ui_state.persist_dirty_flags != 0
                && crate::fs::is_persistent_active()
                && tp_idle_for_flush
                && loop_mono_ms.saturating_sub(last_persist_flush_ms) >= 400
            {
                let _ = crate::fs::flush_if_persistent(&mut ui_state, false);
                last_persist_flush_ms = loop_mono_ms;
                ui_state.full_dirty = true;
            }

            if let Some(is_reboot) = ui_state.pending_power_action.take() {
                if crate::fs::is_persistent_active() {
                    let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                }
                if is_reboot {
                    super::hanoip::psci_system_reset();
                } else {
                    super::hanoip::psci_system_off();
                }
            }
        }

        let mut snap = collect_system_snapshot(current_second as u32, timer_live);
        let mut refresh_wireless_snap = false;
        ui_state.sync_time_tick(&snap);
        crate::time::set_tz_and_format(
            ui_state.settings.timezone().offset_sec(),
            ui_state.settings.clock_24h(),
        );
        if hw_initialized {
            let before_cnt = ui_state.notifications.visible_count();
            ui_state.notifications.sync_real_system_state(
                snap.touch_ap_ready,
                snap.display_verified,
                snap.ufs_ro_guard,
                current_second as u32,
            );
            ui_state.runtime.sync_boot_causes(
                snap.touch_ap_ready,
                snap.ufs_ro_guard,
                current_second as u32,
            );
            if ui_state.notifications.visible_count() != before_cnt {
                ui_state.full_dirty = true;
            }
            let tp_poll_snap = super::ilitek_tddi::get_report();
            let touch_busy = touch_event_this_tick || ui_state.pointer_down || tp_poll_snap.touch_down;
            let bt_due = (ui_state.bt_hw_initializing
                || ui_state.bt_hw_ready
                || ui_state.bluetooth.desired_enabled
                || bt_scan_active
                || bt_conn_active)
                && loop_mono_ms.saturating_sub(last_bt_poll_ms) >= 20;
            let ipc_due = (ui_state.wifi.desired_enabled || ui_state.wifi_hw_initializing)
                && loop_mono_ms.saturating_sub(last_ipc_poll_ms) >= 20;
            let scan_due = wifi_scan_active;
            let net_due = matches!(
                ui_state.wifi.phase,
                crate::ui::connectivity::WifiRadioPhase::Authenticating
                    | crate::ui::connectivity::WifiRadioPhase::DhcpWait
                    | crate::ui::connectivity::WifiRadioPhase::Connected
            ) && loop_mono_ms.saturating_sub(last_wifi_net_poll_ms) >= 20;

            let can_step_wireless = !touch_busy
                && !ui_state.full_dirty
                && loop_mono_ms.saturating_sub(last_wireless_slot_ms) >= 20
                && (bt_due || ipc_due || scan_due || net_due);

            if can_step_wireless {
                if bt_due && (wireless_next_is_bt || !(ipc_due || scan_due || net_due)) {
                    wireless_next_is_bt = false;
                    last_bt_poll_ms = loop_mono_ms;
                    let bt_changed = super::hanoip_wireless::poll_bt_async_step(loop_mono_ms);
                    if bt_changed {
                        refresh_wireless_snap = true;
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::hanoip_wireless::wireless_snapshot();
                        let prev_bt_ready = ui_state.bt_hw_ready;
                        let prev_bt_init = ui_state.bt_hw_initializing;
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;

                        if bt_scan_active {
                            let mut raw_bt = [crate::drivers::wcn3990_bt::BtDiscoveredDevice::empty();
                                crate::drivers::wcn3990_bt::BT_MAX_DISCOVERED];
                            if let Some(scan_res) = super::hanoip_probes::hanoip_bt_poll_scan_step(&mut raw_bt) {
                                bt_scan_active = false;
                                match scan_res {
                                    Ok(cnt) => {
                                        let mut mapped = [crate::ui::connectivity::BtScanResultEntry::empty();
                                            crate::ui::connectivity::MAX_BT_SCAN_RESULTS];
                                        let n = cnt.min(mapped.len());
                                        for i in 0..n {
                                            let src = raw_bt[i];
                                            mapped[i] = crate::ui::connectivity::BtScanResultEntry {
                                                active: src.valid,
                                                addr: src.bd_addr,
                                                name: src.name,
                                                name_len: src.name_len,
                                                rssi_dbm: src.rssi_dbm,
                                                is_ble: src.is_ble,
                                                class: crate::ui::connectivity::BtDeviceClass::Peripheral,
                                            };
                                        }
                                        ui_state.bluetooth.set_real_scan_results(&mapped[..n]);
                                        ui_state.status_banner =
                                            ui_state.bluetooth.last_notice.unwrap_or("Bluetooth scan complete");
                                    }
                                    Err(_msg) => {
                                        ui_state.bluetooth.fail_scan_with_hw_error("Unable to scan for Bluetooth devices");
                                        ui_state.status_banner = "Unable to scan for Bluetooth devices";
                                    }
                                }
                                ui_state.full_dirty = true;
                            }
                        }

                        if bt_conn_active {
                            if let Some(conn_res) = super::hanoip_probes::hanoip_bt_poll_connect_step() {
                                bt_conn_active = false;
                                match conn_res {
                                    Ok(()) => {
                                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Connected;
                                        ui_state.bluetooth.last_error = None;
                                        ui_state.bluetooth.last_notice = Some("Bluetooth connected");
                                        ui_state.status_banner = "Connected Bluetooth device";
                                    }
                                    Err(_msg) => {
                                        ui_state.bluetooth.fail_scan_with_hw_error("Connection failed");
                                        ui_state.status_banner = "Bluetooth connection failed";
                                    }
                                }
                                ui_state.full_dirty = true;
                            }
                        }

                        if ws.bt_ready
                            && matches!(
                                ui_state.bluetooth.phase,
                                crate::ui::connectivity::BtRadioPhase::Disabled
                                    | crate::ui::connectivity::BtRadioPhase::HardwareUnavailable
                                    | crate::ui::connectivity::BtRadioPhase::HciResetting
                                    | crate::ui::connectivity::BtRadioPhase::ErrorTimeout
                            )
                        {
                            ui_state.bluetooth.desired_enabled = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Bluetooth ready");
                        } else if ws.bt_initializing && ui_state.bluetooth.desired_enabled {
                            if ui_state.bluetooth.phase != crate::ui::connectivity::BtRadioPhase::HciResetting {
                                ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                            }
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Starting Bluetooth");
                        } else if !ws.bt_ready && !ws.bt_initializing && ui_state.bluetooth.desired_enabled && !bt_scan_active && !bt_conn_active {
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                            ui_state.status_banner = "Bluetooth unavailable";
                        }
                        let discrete_change = ws.bt_ready != prev_bt_ready
                            || ws.bt_initializing != prev_bt_init
                            || ws.bt_stage_label != prev_bt_stage_label;
                        if discrete_change || loop_mono_ms.saturating_sub(last_bt_redraw_ms) >= 300 {
                            prev_bt_stage_label = ws.bt_stage_label;
                            last_bt_redraw_ms = loop_mono_ms;
                            ui_state.full_dirty = true;
                        }
                        if prev_bt_init && !ws.bt_initializing {
                            ui_state.status_banner = if ws.bt_ready {
                                "Bluetooth ready"
                            } else {
                                "Bluetooth unavailable"
                            };
                            ui_state.full_dirty = true;
                        }
                    }
                } else if ipc_due {
                    wireless_next_is_bt = true;
                    last_ipc_poll_ms = loop_mono_ms;
                    let ipc_changed = super::hanoip_wireless::poll_wireless_ipc_step(loop_mono_ms);
                    if ipc_changed {
                        refresh_wireless_snap = true;
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::hanoip_wireless::wireless_snapshot();
                        let prev_wifi_ready = ui_state.wifi_hw_ready;
                        let prev_wifi_init = ui_state.wifi_hw_initializing;
                        ui_state.wifi_hw_ready = ws.wifi_ready;
                        ui_state.wifi_hw_initializing = ws.wifi_initializing;
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;
                        if ws.wifi_ready
                            && matches!(
                                ui_state.wifi.phase,
                                crate::ui::connectivity::WifiRadioPhase::Disabled
                                    | crate::ui::connectivity::WifiRadioPhase::HardwareUnavailable
                                    | crate::ui::connectivity::WifiRadioPhase::Enabling
                                    | crate::ui::connectivity::WifiRadioPhase::ErrorTimeout
                            )
                        {
                            ui_state.wifi.desired_enabled = true;
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Wi-Fi ready");
                        } else if ws.wifi_initializing && ui_state.wifi.desired_enabled {
                            if ui_state.wifi.phase != crate::ui::connectivity::WifiRadioPhase::Enabling {
                                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                            }
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                        } else if !ws.wifi_ready && !ws.wifi_initializing && ui_state.wifi.desired_enabled {
                            ui_state.wifi.desired_enabled = false;
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                            ui_state.status_banner = "Wi-Fi unavailable";
                        }
                        if !ws.wifi_initializing && !ws.bt_initializing {
                            super::hanoip_wireless::set_boot_trace_hook(None);
                            ui_state.full_dirty = true;
                        }
                        let discrete_change = ws.wifi_ready != prev_wifi_ready
                            || ws.wifi_initializing != prev_wifi_init
                            || ws.modem_boot_action_label != prev_pil_label
                            || ws.wlfw_stage_label != prev_wlfw_label;
                        if discrete_change || loop_mono_ms.saturating_sub(last_ipc_redraw_ms) >= 500 {
                            prev_pil_label = ws.modem_boot_action_label;
                            prev_wlfw_label = ws.wlfw_stage_label;
                            last_ipc_redraw_ms = loop_mono_ms;
                            ui_state.full_dirty = true;
                        }
                    }
                } else if scan_due {
                    wireless_next_is_bt = true;
                    if loop_mono_ms.saturating_sub(wifi_scan_started_ms) < 8_000 {
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                    }
                    let mut raw_wifi = [crate::drivers::wcn3990_wifi::WifiRealScanEntry::empty();
                        crate::drivers::wcn3990_wifi::WIFI_MAX_SCAN_RESULTS];
                    match super::hanoip_probes::hanoip_wifi_poll_scan_step(&mut raw_wifi) {
                        Some(Ok(cnt)) => {
                            refresh_wireless_snap = true;
                            wifi_scan_active = false;
                            let mut mapped = [crate::ui::connectivity::WifiScanResultEntry::empty();
                                crate::ui::connectivity::MAX_WIFI_SCAN_RESULTS];
                            let n = cnt.min(mapped.len());
                            for i in 0..n {
                                let src = raw_wifi[i];
                                mapped[i] = crate::ui::connectivity::WifiScanResultEntry {
                                    active: src.valid,
                                    ssid: src.ssid,
                                    ssid_len: src.ssid_len,
                                    bssid: src.bssid,
                                    rssi_dbm: src.rssi_dbm,
                                    channel: src.channel,
                                    security: match src.security {
                                        crate::drivers::wcn3990_wifi::Iee80211Security::Open => {
                                            crate::ui::connectivity::WifiSecurityKind::Open
                                        }
                                        crate::drivers::wcn3990_wifi::Iee80211Security::WpaPsk
                                        | crate::drivers::wcn3990_wifi::Iee80211Security::Wpa2Psk => {
                                            crate::ui::connectivity::WifiSecurityKind::Wpa2Psk
                                        }
                                        crate::drivers::wcn3990_wifi::Iee80211Security::Wpa3Sae => {
                                            crate::ui::connectivity::WifiSecurityKind::Wpa3Sae
                                        }
                                    },
                                };
                            }
                            ui_state.wifi.set_real_scan_results(&mapped[..n]);
                            ui_state.status_banner = ui_state.wifi.last_notice.unwrap_or("Scan complete");
                            ui_state.full_dirty = true;
                        }
                        Some(Err(_msg)) => {
                            refresh_wireless_snap = true;
                            wifi_scan_active = false;
                            ui_state.wifi.fail_scan_with_hw_error("Unable to scan Wi-Fi right now");
                            ui_state.status_banner = "Unable to scan Wi-Fi right now";
                            ui_state.full_dirty = true;
                        }
                        None => {}
                    }
                } else if net_due {
                    wireless_next_is_bt = true;
                    last_wifi_net_poll_ms = loop_mono_ms;
                    if super::hanoip_wireless::poll_wifi_net_step(loop_mono_ms) {
                        refresh_wireless_snap = true;
                        super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::hanoip_wireless::wireless_snapshot();
                        if let Some(Err(_msg)) = super::hanoip_probes::hanoip_wifi_connect_poll_status() {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi connection failed");
                            ui_state.status_banner = "Wi-Fi connection failed";
                        } else if ws.wifi_dhcp_bound {
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Connected;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Connected");
                            ui_state.status_banner = "Connected to Wi-Fi network";
                        } else if matches!(ws.wifi_stage, crate::drivers::wcn3990_wifi::WifiHwStage::Connected)
                            && ui_state.wifi.phase == crate::ui::connectivity::WifiRadioPhase::Authenticating
                        {
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::DhcpWait;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_notice = Some("Obtaining IP address...");
                        }
                        ui_state.full_dirty = true;
                    }
                }

                let post_cnt = read_cntpct_safe();
                last_wireless_slot_ms = if timer_live && timer_freq > 0 {
                    post_cnt.wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
                } else {
                    loop_mono_ms
                };
            }
        }

        // Apply hardware display brightness immediately whenever slider/settings change
        let desired_bl = ui_state.settings.brightness_percent();
        if desired_bl != last_applied_brightness_pct {
            let _ = super::display_panel::apply_display_brightness(desired_bl);
            last_applied_brightness_pct = desired_bl;
            ui_state.full_dirty = true;
        }

        if ui_state.pending_haptic_pulse {
            ui_state.pending_haptic_pulse = false;
            let _ = super::hanoip_pmic::trigger_vibrator_pulse(40, loop_mono_ms);
        }

        if ui_state.pending_audio_policy_sync {
            ui_state.pending_audio_policy_sync = false;
            crate::services::audio::sync_policy(
                ui_state.settings.sound_mode(),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Media),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Ring),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Alarm),
                ui_state.settings.audio_route(),
                ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
            );
        }

        if ui_state.pending_audio_test_chime {
            ui_state.pending_audio_test_chime = false;
            let _ = crate::services::audio::request_chime(
                crate::ui::audio_service::AudioClientKind::SystemTest,
                crate::ui::settings_store::AudioStreamKind::Media,
                crate::ui::audio_service::RingtoneId::AuroraChime,
                loop_mono_ms,
                Some(600),
            );
            ui_state.full_dirty = true;
        }
        if ui_state.pending_battery_refresh || (hw_initialized && current_second != prev_pmic_batt_sec) {
            prev_pmic_batt_sec = current_second;
            ui_state.pending_battery_refresh = false;
            let _ = crate::services::battery::refresh_from_hardware();
            let _ = crate::services::location::refresh_from_hardware();
            let _ = crate::services::net::refresh_from_hardware();
            let _ = crate::services::telephony::refresh_from_hardware();
            let _ = crate::services::messaging::refresh_from_hardware();
            ui_state.full_dirty = true;
        }
        if ui_state.pending_location_probe {
            ui_state.pending_location_probe = false;
            let _ = super::hanoip_wireless::modem_loc_start_fix();
            let _ = crate::services::location::refresh_from_hardware();
            match crate::services::location::request_fix_for_app(
                &mut ui_state.location,
                crate::ui::location::LocationAppId::Diagnostics,
                true,
                ui_state.clock_sec as i64,
            ) {
                Ok(_) => ui_state.status_banner = "Location updated",
                Err(e) => ui_state.status_banner = e.label(),
            }
            refresh_wireless_snap = true;
            ui_state.full_dirty = true;
        }
        if let Some((_alarm_id, ringtone)) = ui_state.pending_alarm_ring.take() {
            crate::services::alarm::trigger_alarm_audio(ringtone, loop_mono_ms);
        }
        if ui_state.pending_alarm_stop {
            ui_state.pending_alarm_stop = false;
            crate::services::alarm::stop_alarm_audio();
        }
        if let Some((fname, flen)) = ui_state.pending_screenshot_delete_name.take() {
            if let Ok(s) = core::str::from_utf8(&fname[..flen as usize]) {
                let _ = crate::fs::persist::delete_named_blob(s);
            }
        }
        if ui_state.pending_music_scan {
            ui_state.pending_music_scan = false;
            let found = crate::services::music::scan_indfs_media(&mut ui_state.music);
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_MUSIC;
            ui_state.status_banner = if found > 0 {
                "Loaded IndFS WAV/FLAC media tracks"
            } else {
                "Media scan complete (built-in synth tracks ready)"
            };
            ui_state.full_dirty = true;
        }
        if ui_state.music.is_playing {
            let _ = crate::services::music::step_playback(
                &mut ui_state.music,
                loop_mono_ms,
                ui_state.settings.silent_mode(),
            );
        }
        if ui_state.pending_phone_dial {
            ui_state.pending_phone_dial = false;
            let mut num_buf = [0u8; crate::ui::phone::DIAL_BUF_CAP];
            let nlen = ui_state.phone.dial_len.min(num_buf.len());
            num_buf[..nlen].copy_from_slice(&ui_state.phone.dial_buf[..nlen]);
            let num_s = core::str::from_utf8(&num_buf[..nlen]).unwrap_or("");
            match crate::services::telephony::dial_call(num_s, loop_mono_ms) {
                Ok(_) => {
                    ui_state.phone.in_call = true;
                    ui_state.phone.call_elapsed_sec = 0;
                    ui_state.phone.last_error = None;
                    ui_state.phone.record_call(
                        num_s,
                        crate::ui::phone::CallDirection::Outgoing,
                        0,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.status_banner = "Dialing...";
                }
                Err(e) => {
                    ui_state.phone.in_call = false;
                    ui_state.phone.last_error = Some(e.label());
                    ui_state.phone.record_call(
                        num_s,
                        crate::ui::phone::CallDirection::FailedOffline,
                        0,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CALLS;
            ui_state.full_dirty = true;
        }
        if ui_state.pending_phone_end {
            ui_state.pending_phone_end = false;
            let _ = crate::services::telephony::end_active_call();
        }
        if ui_state.pending_msg_send {
            ui_state.pending_msg_send = false;
            let mut rbuf = [0u8; crate::ui::messages::MSG_ADDR_CAP];
            let rlen = ui_state.messages.draft_recip_len.min(rbuf.len());
            rbuf[..rlen].copy_from_slice(&ui_state.messages.draft_recip[..rlen]);
            let mut bbuf = [0u8; crate::ui::messages::MSG_BODY_CAP];
            let blen = ui_state.messages.draft_body_len.min(bbuf.len());
            bbuf[..blen].copy_from_slice(&ui_state.messages.draft_body[..blen]);
            let recip = core::str::from_utf8(&rbuf[..rlen]).unwrap_or("");
            let body = core::str::from_utf8(&bbuf[..blen]).unwrap_or("");
            let mref = ui_state.messages.next_msg_ref;
            match crate::services::messaging::submit_sms(recip, body, mref) {
                Ok((_, pdu_len)) => {
                    ui_state.messages.record_message(
                        recip,
                        body,
                        crate::ui::messages::MsgDeliveryState::Sent,
                        true,
                        pdu_len.min(255) as u8,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.messages.open_thread(recip);
                    ui_state.messages.last_error = None;
                    ui_state.status_banner = "Message sent";
                }
                Err((err, pdu_len)) => {
                    let msg_state = if matches!(
                        err,
                        crate::services::messaging::SmsSendError::WmsServiceOffline
                            | crate::services::messaging::SmsSendError::SimAbsent
                    ) {
                        crate::ui::messages::MsgDeliveryState::QueuedOffline
                    } else {
                        crate::ui::messages::MsgDeliveryState::Failed
                    };
                    if pdu_len > 0 {
                        ui_state.messages.record_message(
                            recip,
                            body,
                            msg_state,
                            true,
                            pdu_len.min(255) as u8,
                            ui_state.clock_sec as i64,
                        );
                        ui_state.messages.open_thread(recip);
                    }
                    ui_state.messages.last_error = Some(err.label());
                    ui_state.status_banner = err.label();
                }
            }
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_MSGS;
            ui_state.full_dirty = true;
        }
        if let Some((pkg_idx, approved_perms)) = ui_state.pending_store_install.take() {
            match crate::services::pkgmgr::install_package_kernel(
                &mut ui_state.store,
                pkg_idx,
                approved_perms,
            ) {
                Ok(()) => {
                    let pkg_title = ui_state
                        .store
                        .packages
                        .get(pkg_idx)
                        .map(|p| p.title)
                        .unwrap_or("App");
                    let _ = ui_state.notifications.post(
                        crate::ui::notifications::CAP_NOTIFY_POST,
                        "indos.store",
                        "Ind Store",
                        crate::ui::notifications::NotifPriority::Normal,
                        ui_state.clock_sec,
                        "Package Installed",
                        pkg_title,
                        None,
                    );
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_STORE;
                    ui_state.status_banner = "Verified & installed package in IndFS";
                }
                Err(e) => {
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.full_dirty = true;
        }
        if let Some(pkg_idx) = ui_state.pending_store_uninstall.take() {
            if crate::services::pkgmgr::uninstall_package_kernel(&mut ui_state.store, pkg_idx) {
                ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_STORE;
                ui_state.status_banner = "Package removed from IndFS";
            } else {
                ui_state.status_banner = "Package not installed";
            }
            ui_state.full_dirty = true;
        }
        if ui_state.pending_store_tamper_test {
            ui_state.pending_store_tamper_test = false;
            let mut buf = [0u8; crate::services::pkgmgr::MAX_IPK_BUNDLE_BYTES];
            let ok = if let Ok(len) = crate::services::pkgmgr::build_signed_repo_ipk(&ui_state.store, 0, &mut buf) {
                let mut bad_sha = buf;
                bad_sha[crate::services::pkgmgr::IPK_HEADER_LEN + 2] ^= 0xAA;
                let sha_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_sha[..len])
                    == Err(crate::ui::store::InstallVerifyError::CorruptSha256);
                let mut bad_sig = buf;
                bad_sig[100] ^= 0x55;
                let sig_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_sig[..len])
                    == Err(crate::ui::store::InstallVerifyError::InvalidSignature);
                let mut bad_path = buf;
                bad_path[16..40].fill(0);
                bad_path[16..27].copy_from_slice(b"settings.db");
                let path_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_path[..len])
                    == Err(crate::ui::store::InstallVerifyError::ProtectedPathViolation);
                sha_rej && sig_rej && path_rej
            } else {
                false
            };
            ui_state.store.last_error = None;
            ui_state.store.last_status = if ok {
                "SHA-256, HMAC-SHA256 & Protected Path Gate: PASS"
            } else {
                "Package verification self-test FAILED"
            };
            ui_state.status_banner = ui_state.store.last_status;
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_probe {
            ui_state.pending_camera_probe = false;
            let hw = crate::services::camera::refresh_hardware_status();
            ui_state.status_banner = if hw.sensor_streaming {
                "Camera ready"
            } else {
                "Camera sensor unavailable"
            };
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_capture {
            ui_state.pending_camera_capture = false;
            let ts = ui_state.clock_sec as i64;
            let res = crate::services::camera::capture_photo_kernel(
                &mut ui_state.camera,
                &mut ui_state.location,
                loop_mono_ms,
                ts,
            );
            match res {
                Ok(_) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CAMERA;
                    ui_state.status_banner = "Photo saved to Gallery";
                }
                Err(e) => {
                    ui_state.camera.is_recording = false;
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_diag_capture {
            ui_state.pending_camera_diag_capture = false;
            let ts = ui_state.clock_sec as i64;
            let res = crate::services::camera::capture_diagnostic_pattern_kernel(
                &mut ui_state.camera,
                &mut ui_state.location,
                loop_mono_ms,
                ts,
            );
            match res {
                Ok(_) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CAMERA;
                    ui_state.status_banner = "Saved QOI test pattern to IndFS Camera Gallery";
                }
                Err(e) => ui_state.status_banner = e.label(),
            }
            ui_state.full_dirty = true;
        }
        if let Some((fname, flen)) = ui_state.pending_camera_delete_name.take() {
            if let Ok(s) = core::str::from_utf8(&fname[..flen as usize]) {
                let _ = crate::fs::persist::delete_named_blob(s);
            }
        }
        let _ = crate::services::audio::tick(loop_mono_ms);

        let tlmm_keys = unsafe { get_key_levels() };
        let pmic = super::hanoip_pmic::report();
        // Arm physical buttons strictly relative to `post_init_ms` so cold-boot animation (~4.8s)
        // never triggers immediate button/chord actions at Frame 0, and NEVER OR TLMM 88/89 (`TP_INT`)
        // into PMIC Vol-/Vol+ channels.
        let buttons_armed = boot_wireless_armed_ms
            .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 500);
        let vol_down_active = buttons_armed && pmic.resin_pressed;
        let vol_up_active = buttons_armed && pmic.vol_up_pressed;

        if hw_initialized && buttons_armed {
            let mut noop_reprobe = || {};
            if pmic.kpdpwr_pressed {
                if !prev_kpdpwr_pressed && loop_mono_ms.saturating_sub(kpdpwr_debounce_ms) >= 35 {
                    prev_kpdpwr_pressed = true;
                    kpdpwr_down_since_ms = Some(loop_mono_ms);
                    kpdpwr_long_fired = false;
                    kpdpwr_debounce_ms = loop_mono_ms;
                } else if prev_kpdpwr_pressed
                    && !kpdpwr_long_fired
                    && kpdpwr_down_since_ms.is_some_and(|t0| loop_mono_ms.saturating_sub(t0) >= 1_000)
                {
                    kpdpwr_long_fired = true;
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::OpenScreen(crate::ui::shell::ShellScreen::PowerOptions),
                        false,
                        &mut noop_reprobe,
                    );
                    let _ = super::hanoip_pmic::trigger_vibrator_pulse(35, loop_mono_ms);
                }
            } else if prev_kpdpwr_pressed && loop_mono_ms.saturating_sub(kpdpwr_debounce_ms) >= 35 {
                prev_kpdpwr_pressed = false;
                kpdpwr_debounce_ms = loop_mono_ms;
                kpdpwr_down_since_ms = None;
                if !kpdpwr_long_fired && !vol_down_active && !vol_up_active {
                    let act = if ui_state.locked {
                        crate::ui::shell::UiAction::UnlockDevice
                    } else {
                        crate::ui::shell::UiAction::LockDevice
                    };
                    crate::ui::shell::execute_ui_action(&mut ui_state, act, false, &mut noop_reprobe);
                }
                kpdpwr_long_fired = false;
            }

            if vol_down_active && !vol_up_active {
                if !prev_resin_pressed {
                    prev_resin_pressed = true;
                    resin_next_repeat_ms = loop_mono_ms.saturating_add(420);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(-10),
                        false,
                        &mut noop_reprobe,
                    );
                } else if loop_mono_ms >= resin_next_repeat_ms {
                    resin_next_repeat_ms = loop_mono_ms.saturating_add(220);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(-10),
                        false,
                        &mut noop_reprobe,
                    );
                }
            } else if !vol_down_active {
                prev_resin_pressed = false;
            }

            if vol_up_active && !vol_down_active {
                if !prev_vol_up_pressed {
                    prev_vol_up_pressed = true;
                    vol_up_next_repeat_ms = loop_mono_ms.saturating_add(420);
                    if ui_state.settings.silent_mode() {
                        crate::ui::shell::execute_ui_action(
                            &mut ui_state,
                            crate::ui::shell::UiAction::SetSoundMode(
                                crate::ui::settings_store::SoundMode::Sound,
                            ),
                            false,
                            &mut noop_reprobe,
                        );
                    }
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(10),
                        false,
                        &mut noop_reprobe,
                    );
                } else if loop_mono_ms >= vol_up_next_repeat_ms {
                    vol_up_next_repeat_ms = loop_mono_ms.saturating_add(220);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(10),
                        false,
                        &mut noop_reprobe,
                    );
                }
            } else if !vol_up_active {
                prev_vol_up_pressed = false;
            }
        }

        let keys = (
            if buttons_armed && pmic.kpdpwr_pressed { 0 } else { tlmm_keys.0 },
            if vol_down_active { 0 } else { 1 },
            if vol_up_active { 0 } else { 1 },
        );
        // Hardware safety chord: (Assistant K58 + Vol-) OR all 3 PMIC buttons (Power + Vol- + Vol+)
        // held >= 2500 ms -> flush IndFS & enter fastboot. Never trigger on two floating/idle pins.
        let shot_chord_held = buttons_armed && match ui_state.screenshots.shortcut {
            crate::ui::screenshot::ScreenshotShortcut::VolDownAndVolUp => {
                vol_down_active && vol_up_active && !pmic.kpdpwr_pressed && tlmm_keys.0 != 0
            }
            crate::ui::screenshot::ScreenshotShortcut::AssistantAndVolUp => {
                tlmm_keys.0 == 0 && vol_up_active && !vol_down_active && !pmic.kpdpwr_pressed
            }
            crate::ui::screenshot::ScreenshotShortcut::QuickPanelOnly => false,
        };
        if shot_chord_held && !prev_shot_chord_pressed {
            prev_shot_chord_pressed = true;
            let mut noop_reprobe = || {};
            crate::ui::shell::execute_ui_action(
                &mut ui_state,
                crate::ui::shell::UiAction::CaptureScreenshotNow,
                false,
                &mut noop_reprobe,
            );
        } else if !shot_chord_held {
            prev_shot_chord_pressed = false;
        }
        let fastboot_chord_held = buttons_armed
            && ((tlmm_keys.0 == 0 && pmic.resin_pressed)
                || (pmic.kpdpwr_pressed && pmic.resin_pressed && pmic.vol_up_pressed));
        if fastboot_chord_held {
            if let Some(t0) = fastboot_chord_since_ms {
                if loop_mono_ms.saturating_sub(t0) >= 2_500 {
                    if crate::fs::is_persistent_active() {
                        let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                    }
                    super::hanoip::psci_reboot_bootloader();
                }
            } else {
                fastboot_chord_since_ms = Some(loop_mono_ms);
            }
        } else {
            fastboot_chord_since_ms = None;
        }
        let tp_snap = super::ilitek_tddi::get_report();
        let tp_sig = (
            tp_snap.irq_touch_pkts,
            tp_snap.poll_touch_pkts,
            tp_snap.int9_touch_edges.wrapping_add(tp_snap.ack_rx_count),
        );
        let ts_loop = crate::time::snapshot_now();
        let minute_bucket = if ts_loop.source.is_valid_wall_clock() {
            ts_loop.utc_epoch_sec.div_euclid(60)
        } else {
            (current_second / 60) as i64
        };
        let second_changed = current_second != last_second;
        let minute_changed = minute_bucket != last_minute_bucket;
        let diag_changed = keys != last_keys || tp_sig != last_tp_sig;
        let shell_time_tick = minute_changed
            || (second_changed && ui_state.screen == crate::ui::ShellScreen::ClockApp)
            || (second_changed
                && ui_state.screen == crate::ui::ShellScreen::HardwareDiagnostics
                && diag_changed);

        if refresh_wireless_snap {
            snap = collect_system_snapshot(current_second as u32, timer_live);
        }

        let refresh = crate::ui::shell::evaluate_shell_refresh(
            &mut ui_state,
            first_frame,
            timer_live != last_timer_live,
            shell_time_tick,
            diag_changed,
        );

        match refresh {
            crate::ui::ShellRefreshKind::FullFrame => {
                let was_first_frame = first_frame;
                first_frame = false;
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_timer_live = timer_live;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` points to Cached Normal-WB RAM mapped for full panel.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    unsafe {
                        flush_shadow_rect_to_vram(
                            s_ptr,
                            active_scanout_fb,
                            0,
                            0,
                            HANOIP_PANEL_WIDTH,
                            HANOIP_PANEL_HEIGHT,
                        );
                        if was_first_frame && active_scanout_fb == HANOIP_SPLASH_FB_PRIMARY {
                            flush_shadow_rect_to_vram(
                                s_ptr,
                                HANOIP_SPLASH_FB_SECONDARY,
                                0,
                                0,
                                HANOIP_PANEL_WIDTH,
                                HANOIP_PANEL_HEIGHT,
                            );
                        }
                    }
                } else {
                    pet_watchdog();
                    let mut painter = HardwareScreenPainter::new(active_scanout_fb);
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                }
            }
            crate::ui::ShellRefreshKind::Region(r) => {
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` holds full previous shadow frame; only dirty rect `r` is repainted.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    if r == crate::ui::shell::DirtyRect::STATUS_BAR && vp.zoom_percent <= 100 {
                        crate::ui::shell::render_status_only(&mut painter, &ui_state, &snap);
                    } else {
                        if vp.zoom_percent <= 100 {
                            painter.set_clip(Some((r.x, r.y, r.w, r.h)));
                        } else {
                            painter.set_clip(None);
                        }
                        crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    }
                    unsafe {
                        flush_shadow_rect_to_vram(s_ptr, active_scanout_fb, r.x, r.y, r.w, r.h);
                    }
                } else {
                    pet_watchdog();
                    let mut painter = HardwareScreenPainter::new(active_scanout_fb);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    if r == crate::ui::shell::DirtyRect::STATUS_BAR && vp.zoom_percent <= 100 {
                        crate::ui::shell::render_status_only(&mut painter, &ui_state, &snap);
                    } else {
                        if vp.zoom_percent <= 100 {
                            painter.set_clip(Some((r.x, r.y, r.w, r.h)));
                        } else {
                            painter.set_clip(None);
                        }
                        crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    }
                }
            }
            crate::ui::ShellRefreshKind::None => {}
        }

        if ui_state.pending_screenshot_capture {
            ui_state.pending_screenshot_capture = false;
            let res = crate::services::screenshot::capture_from_kernel_surface(
                &mut ui_state.screenshots,
                HANOIP_PANEL_WIDTH,
                HANOIP_PANEL_HEIGHT,
                ui_state.clock_sec as i64,
                |x, y| {
                    let off = y * HANOIP_PANEL_WIDTH + x;
                    if let Some(s_ptr) = shadow_fb_ptr {
                        // SAFETY: `(x, y)` is bounded to active panel dimensions within coherent DMA `shadow_fb_ptr`.
                        unsafe { core::ptr::read(s_ptr.add(off)) }
                    } else {
                        let vaddr = crate::mm::PHYS_DIRECT_MAP + active_scanout_fb;
                        // SAFETY: `(x, y)` is bounded to active panel dimensions inside scanout VRAM mapping.
                        unsafe { core::ptr::read_volatile((vaddr as *const u32).add(off)) }
                    }
                },
            );
            match res {
                Ok(outcome) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_SCREENSHOTS;
                    if ui_state.settings.sound_mode() == crate::ui::settings_store::SoundMode::Sound {
                        let _ = crate::services::audio::request_chime(
                            crate::ui::audio_service::AudioClientKind::CameraShutter,
                            crate::ui::settings_store::AudioStreamKind::Media,
                            crate::ui::audio_service::RingtoneId::ShutterClick,
                            loop_mono_ms,
                            Some(60),
                        );
                    }
                    if ui_state.screenshots.notify_enabled {
                        let _ = ui_state.notifications.post(
                            crate::ui::notifications::CAP_NOTIFY_POST,
                            "ind.sys.screenshots",
                            "Screenshots",
                            crate::ui::notifications::NotifPriority::Normal,
                            ui_state.clock_sec,
                            "Screenshot captured",
                            outcome.entry.filename_str(),
                            None,
                        );
                    }
                    ui_state.status_banner = if outcome.persisted_to_disk {
                        "Screenshot saved to IndFS"
                    } else {
                        "Screenshot captured (RAM preview)"
                    };
                    if ui_state.screenshots.preview_enabled
                        && ui_state.screen != crate::ui::shell::ShellScreen::Screenshots
                    {
                        ui_state.navigate_to(crate::ui::shell::ShellScreen::Screenshots);
                    }
                }
                Err(e) => {
                    ui_state.status_banner = e.label();
                    if ui_state.screenshots.notify_enabled {
                        let _ = ui_state.notifications.post(
                            crate::ui::notifications::CAP_NOTIFY_POST,
                            "ind.sys.screenshots",
                            "Screenshots",
                            crate::ui::notifications::NotifPriority::Normal,
                            ui_state.clock_sec,
                            "Screenshot capture failed",
                            e.label(),
                            None,
                        );
                    }
                }
            }
            ui_state.full_dirty = true;
        }

        delay_ms_freq(8, timer_freq);
    }
}

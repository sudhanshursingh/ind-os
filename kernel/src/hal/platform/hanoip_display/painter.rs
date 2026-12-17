//! Software framebuffer painter (`HardwareScreenPainter`), minimal font table, and boot splashes.

use super::*;

/// Minimal 8x16 ASCII bitmap font table
pub(super) static FONT_8X16_MINIMAL: [u8; 16 * 56] = [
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

pub struct HardwareScreenPainter {
    fb_base: *mut u32,
    width: usize,
    height: usize,
    stride_pixels: usize,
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
        let stride_pixels = super::super::display_panel::active_scanout_stride_px();
        Self {
            fb_base: crate::mm::page_table::phys_to_kernel_ptr::<u32>(fb_base),
            width: HANOIP_PANEL_WIDTH,
            height: HANOIP_PANEL_HEIGHT,
            stride_pixels: stride_pixels.max(HANOIP_PANEL_WIDTH),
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
            stride_pixels: HANOIP_PANEL_WIDTH,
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
            stride_pixels: width,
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

        let span = x_end - sx;
        let color64 = (color as u64) | ((color as u64) << 32);
        let color128 = (color64 as u128) | ((color64 as u128) << 64);
        for row in sy..y_end {
            let offset = row * self.stride_pixels + sx;
            let mut ptr = self.fb_base.add(offset);
            let mut rem = span;
            // Align destination to 16 bytes so `u128` stores issue aligned `STP` bursts safely on VRAM/WB.
            while rem > 0 && ((ptr as usize) & 15) != 0 {
                core::ptr::write(ptr, color);
                ptr = ptr.add(1);
                rem -= 1;
            }
            let chunks16 = rem / 4;
            if chunks16 > 0 {
                let p128 = ptr as *mut u128;
                let mut i = 0usize;
                while i + 4 <= chunks16 {
                    core::ptr::write(p128.add(i), color128);
                    core::ptr::write(p128.add(i + 1), color128);
                    core::ptr::write(p128.add(i + 2), color128);
                    core::ptr::write(p128.add(i + 3), color128);
                    i += 4;
                }
                while i < chunks16 {
                    core::ptr::write(p128.add(i), color128);
                    i += 1;
                }
                ptr = ptr.add(chunks16 * 4);
                rem &= 3;
            }
            if rem >= 2 {
                core::ptr::write(ptr as *mut u64, color64);
                ptr = ptr.add(2);
                rem -= 2;
            }
            if rem > 0 {
                core::ptr::write(ptr, color);
            }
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
        if scale == 0 || x >= self.width || y >= self.height {
            return;
        }
        if self.zoom_percent <= 100 {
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
        let val = unsafe { core::ptr::read(self.fb_base.add(y * self.stride_pixels + x)) };
        Some(val)
    }

    #[inline]
    fn is_clipped(&self) -> bool {
        self.clip.is_some()
    }

    #[inline]
    fn clip_rect(&self) -> Option<(usize, usize, usize, usize)> {
        self.clip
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
        let fb_off = y * self.stride_pixels + sx;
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
        if self.zoom_percent > 100 {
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
                        // SAFETY: Coordinates are bounds-checked inside `HardwareScreenPainter::fill_rect`.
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
            return;
        }
        let (cx0, cy0, cx1, cy1) = match self.clip {
            Some((cx, cy, cw, ch)) => (
                cx,
                cy,
                core::cmp::min(cx.saturating_add(cw), self.width),
                core::cmp::min(cy.saturating_add(ch), self.height),
            ),
            None => (0, 0, self.width, self.height),
        };
        let gw = 8usize.saturating_mul(scale);
        let gh = 16usize.saturating_mul(scale);
        if x >= cx1 || y >= cy1 || x.saturating_add(gw) <= cx0 || y.saturating_add(gh) <= cy0 {
            return;
        }
        let glyph = crate::ui::font::glyph_bitmap(c);
        let color64 = (color as u64) | ((color as u64) << 32);
        for (row, &byte) in glyph.iter().enumerate() {
            if byte == 0 {
                continue;
            }
            let sy = core::cmp::max(y + row * scale, cy0);
            let ey = core::cmp::min(y + (row + 1) * scale, cy1);
            if sy >= ey {
                continue;
            }
            let mut col = 0usize;
            while col < 8 {
                if (byte & (0x80 >> col)) != 0 {
                    let run_start = col;
                    while col < 8 && (byte & (0x80 >> col)) != 0 {
                        col += 1;
                    }
                    let sx = core::cmp::max(x + run_start * scale, cx0);
                    let ex = core::cmp::min(x + col * scale, cx1);
                    if sx < ex {
                        let span = ex - sx;
                        for py in sy..ey {
                            // SAFETY: `sx < ex <= self.width` and `py < self.height`, strictly inside mapped FB.
                            unsafe {
                                let mut ptr = self.fb_base.add(py * self.stride_pixels + sx);
                                let mut rem = span;
                                if rem >= 2 && ((ptr as usize) & 7) == 0 {
                                    while rem >= 2 {
                                        core::ptr::write(ptr as *mut u64, color64);
                                        ptr = ptr.add(2);
                                        rem -= 2;
                                    }
                                }
                                while rem > 0 {
                                    core::ptr::write(ptr, color);
                                    ptr = ptr.add(1);
                                    rem -= 1;
                                }
                            }
                            #[cfg(test)]
                            {
                                self.writes = self.writes.saturating_add(span);
                            }
                        }
                    }
                } else {
                    col += 1;
                }
            }
        }
    }
}

pub(super) unsafe fn draw_labeled_u64_line(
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

pub(super) unsafe fn draw_kv_str(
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

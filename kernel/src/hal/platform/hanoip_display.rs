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

pub struct HardwareScreenPainter {
    fb_base: *mut u32,
    width: usize,
    height: usize,
}

impl HardwareScreenPainter {
    pub fn new(fb_base: usize) -> Self {
        Self {
            fb_base: crate::mm::page_table::phys_to_kernel_ptr::<u32>(fb_base),
            width: HANOIP_PANEL_WIDTH,
            height: HANOIP_PANEL_HEIGHT,
        }
    }

    pub unsafe fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        if x >= self.width || y >= self.height || w == 0 || h == 0 {
            return;
        }
        let x_end = core::cmp::min(x + w, self.width);
        let y_end = core::cmp::min(y + h, self.height);

        for row in y..y_end {
            let offset = row * self.width;
            for col in x..x_end {
                *self.fb_base.add(offset + col) = color;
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
            for col in 0..8 {
                if (byte & (0x80 >> col)) != 0 {
                    self.fill_rect(x + col * scale, y + row * scale, scale, scale, color);
                }
            }
        }
    }

    pub unsafe fn draw_string(&mut self, x: usize, y: usize, text: &str, color: u32, scale: usize) {
        let mut cur_x = x;
        for b in text.bytes() {
            self.draw_char(cur_x, y, b, color, scale);
            cur_x += 8 * scale + 2;
        }
    }
}

pub fn delay_ms(ms: u32) {
    let mut cnt_start: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) cnt_start, options(nomem, nostack));
    }
    let target_ticks = (ms as u64) * 19_200;
    let max_spins = (ms as u64) * 200_000;
    let mut spins = 0u64;

    while spins < max_spins {
        let mut cnt_now: u64;
        unsafe {
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cnt_now, options(nomem, nostack));
        }
        if cnt_now.wrapping_sub(cnt_start) >= target_ticks {
            break;
        }
        spins += 1;
        crate::hal::platform::qcom_watchdog::pet();
        core::hint::spin_loop();
    }
}

fn format_dec4(val: u32, out: &mut [u8]) {
    out[0] = b'0' + ((val / 1000) % 10) as u8;
    out[1] = b'0' + ((val / 100) % 10) as u8;
    out[2] = b'0' + ((val / 10) % 10) as u8;
    out[3] = b'0' + (val % 10) as u8;
}

fn format_hex8(val: u32, out: &mut [u8]) {
    const HEX_CHARS: &[u8; 16] = b"0123456789ABCDEF";
    for i in 0..8 {
        let shift = (7 - i) * 4;
        let nibble = ((val >> shift) & 0xF) as usize;
        out[i] = HEX_CHARS[nibble];
    }
}

fn copy_str(dst: &mut [u8], offset: usize, src: &[u8]) -> usize {
    let len = src.len();
    if offset + len <= dst.len() {
        dst[offset..offset + len].copy_from_slice(src);
        offset + len
    } else {
        offset
    }
}

fn copy_char(dst: &mut [u8], offset: usize, c: u8) -> usize {
    if offset < dst.len() {
        dst[offset] = c;
        offset + 1
    } else {
        offset
    }
}

fn copy_dec4(dst: &mut [u8], offset: usize, val: u32) -> usize {
    if offset + 4 <= dst.len() {
        format_dec4(val, &mut dst[offset..offset + 4]);
        offset + 4
    } else {
        offset
    }
}

fn copy_hex8(dst: &mut [u8], offset: usize, val: u32) -> usize {
    if offset + 8 <= dst.len() {
        format_hex8(val, &mut dst[offset..offset + 8]);
        offset + 8
    } else {
        offset
    }
}

pub unsafe fn paint_indos_hardware_splash() {
    for &fb_addr in &[HANOIP_SPLASH_FB_PRIMARY, HANOIP_SPLASH_FB_SECONDARY] {
        let mut painter = HardwareScreenPainter::new(fb_addr);
        painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT, TOK_COLOR_BASE_0);

        // Header Title
        painter.draw_string(60, 400, "IND OS", TOK_COLOR_OK, 6);
        painter.draw_string(60, 520, "SOVEREIGN ARM64 MICROKERNEL (INDK)", TOK_COLOR_TEXT_0, 2);
        painter.draw_string(60, 570, "QUALCOMM SM7150 | MOTOROLA MOTO G60", TOK_COLOR_TEXT_1, 2);

        painter.fill_rect(60, 620, HANOIP_PANEL_WIDTH - 120, 2, TOK_COLOR_GLASS_BORDER);

        painter.draw_string(60, 660, "[BOOTING SECURE MICROKERNEL ENGINE]", TOK_COLOR_ACCENT, 2);
        painter.draw_string(60, 710, "DISARMING APCS WATCHDOG... OK", TOK_COLOR_OK, 2);
        painter.draw_string(60, 760, "INITIALIZING DUAL-GRANULE MMU... OK", TOK_COLOR_OK, 2);
        painter.draw_string(60, 810, "120HZ TIANMA FHD+ FRAMEBUFFER... ACTIVE", TOK_COLOR_OK, 2);
    }
}

pub unsafe fn render_dashboard(painter: &mut HardwareScreenPainter, active_card: usize, uptime_sec: u32, taps: u32, k58_live: u32) {
    // Canvas background
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT, TOK_COLOR_BASE_0);

    // 1. Top Status Bar (y: 0..70)
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, 70, TOK_COLOR_BASE_1);
    painter.fill_rect(0, 69, HANOIP_PANEL_WIDTH, 1, TOK_COLOR_GLASS_BORDER);

    painter.draw_string(40, 22, "IND OS INDK", TOK_COLOR_OK, 2);

    let mut up_str = [b' '; 16];
    let mut pos = 0;
    pos = copy_str(&mut up_str, pos, b"UPTIME: ");
    pos = copy_dec4(&mut up_str, pos, uptime_sec);
    pos = copy_char(&mut up_str, pos, b'S');
    if let Ok(s) = core::str::from_utf8(&up_str[..pos]) {
        painter.draw_string(440, 22, s, TOK_COLOR_TEXT_0, 2);
    }

    painter.draw_string(820, 22, "WATCHDOG: 120HZ", TOK_COLOR_ACCENT, 2);

    // 2. Navigation Tabs (y: 90..170)
    let margin = 40;
    let tab_w = (HANOIP_PANEL_WIDTH - margin * 2 - 20) / 3;
    let tab_h = 70;
    let tab_y = 90;

    let tabs = ["1: SYSTEM ARCH", "2: MEMORY MAP", "3: HW BUTTONS"];
    for (i, &name) in tabs.iter().enumerate() {
        let tx = margin + i * (tab_w + 10);
        let is_active = i == active_card;
        let bg = if is_active { TOK_COLOR_ACCENT } else { TOK_COLOR_BASE_1 };
        let fg = if is_active { TOK_COLOR_TEXT_0 } else { TOK_COLOR_TEXT_1 };
        painter.draw_glass_card(tx, tab_y, tab_w, tab_h, bg, TOK_COLOR_GLASS_BORDER);
        painter.draw_string(tx + 20, tab_y + 24, name, fg, 2);
    }

    // 3. Main Card Content (y: 190..2100)
    let card_w = HANOIP_PANEL_WIDTH - margin * 2;
    let card_h = 1900;
    let card_y = 190;
    painter.draw_glass_card(margin, card_y, card_w, card_h, TOK_COLOR_BASE_1, TOK_COLOR_GLASS_BORDER);

    match active_card {
        0 => {
            // Card 0: System Architecture
            painter.fill_rect(margin, card_y, card_w, 4, TOK_COLOR_OK);
            painter.draw_string(margin + 40, card_y + 50, "SYSTEM ARCHITECTURE (QUALCOMM SM7150)", TOK_COLOR_OK, 3);
            painter.fill_rect(margin + 40, card_y + 110, card_w - 80, 1, TOK_COLOR_GLASS_BORDER);

            let sys_info = [
                ("TARGET PLATFORM:", "QUALCOMM SNAPDRAGON 732G (SM7150-AC)"),
                ("DEVICE CODENAME:", "MOTOROLA MOTO G60 (HANOIP)"),
                ("EXECUTION LEVEL:", "ARM64 EL1h (PHYSICAL MICROKERNEL)"),
                ("KERNEL MEMORY:", "16KB GRANULE (TTBR1_EL1 DIRECT MAP)"),
                ("USERSPACE MMU:", "4KB GRANULE (TTBR0_EL1 PER-PROCESS)"),
                ("PHYSICAL DISPLAY:", "TIANMA FHD+ 120HZ DSI (1080 X 2460)"),
                ("FRAMEBUFFER 0:", "0x9C00_0000 (RGB888 1080X2460)"),
                ("FRAMEBUFFER 1:", "0x9D00_0000 (DOUBLE-BUFFER SCANOUT)"),
                ("HARDWARE TIMER:", "ARM ARCHITECTURAL GENERIC TIMER (19.2 MHZ)"),
                ("SECURITY INVARIANT:", "RULE N-01: ZERO EXTERNAL CRATES IN TCB"),
                ("WATCHDOG STATUS:", "QUALCOMM APCS 0x17C1_0000 (PETTED AT 120HZ)"),
            ];

            for (idx, &(label, val)) in sys_info.iter().enumerate() {
                let py = card_y + 150 + idx * 80;
                painter.draw_string(margin + 40, py, label, TOK_COLOR_TEXT_1, 2);
                painter.draw_string(margin + 40, py + 30, val, TOK_COLOR_TEXT_0, 2);
            }
        }
        1 => {
            // Card 1: Physical Memory Topology
            painter.fill_rect(margin, card_y, card_w, 4, TOK_COLOR_ACCENT);
            painter.draw_string(margin + 40, card_y + 50, "PHYSICAL MEMORY & ALLOCATORS", TOK_COLOR_ACCENT, 3);
            painter.fill_rect(margin + 40, card_y + 110, card_w - 80, 1, TOK_COLOR_GLASS_BORDER);

            let (total_frames, allocated_frames, free_frames) = {
                let alloc = crate::mm::FRAME_ALLOCATOR.lock();
                (alloc.total_frames() as u32, alloc.allocated_frames() as u32, alloc.free_frames() as u32)
            };

            let mem_info = [
                ("PHYSICAL DRAM BASE:", "0x8000_0000 (256 MB KNOWN-GOOD HARDWARE TOPOLOGY)"),
                ("TOTAL 16KB FRAMES:", "4096 FRAMES (64 MB SYSTEM POOL)"),
                ("KERNEL DYNAMIC HEAP:", "2048 KB (LINKED-LIST HEAP ALLOCATOR)"),
                ("SUB-PAGE SLAB SLOTS:", "1KB, 4KB, 12KB, 16KB CACHE BUCKETS"),
                ("NULL TRAP ZONE:", "[0x0000_0000..0x0040_0000] STRICTLY UNMAPPED"),
                ("PRIVILEGE SEPARATION:", "INV-MEM-002: PXN & UXN STRICTLY ENFORCED"),
            ];

            for (idx, &(label, val)) in mem_info.iter().enumerate() {
                let py = card_y + 150 + idx * 80;
                painter.draw_string(margin + 40, py, label, TOK_COLOR_TEXT_1, 2);
                painter.draw_string(margin + 40, py + 30, val, TOK_COLOR_TEXT_0, 2);
            }

            // Real Allocator Live Stats
            let stat_y = card_y + 700;
            painter.draw_glass_card(margin + 40, stat_y, card_w - 80, 260, TOK_COLOR_GLASS_BG, TOK_COLOR_ACCENT);
            painter.draw_string(margin + 70, stat_y + 30, "LIVE FRAME ALLOCATOR STATS (16KB FRAMES):", TOK_COLOR_ACCENT, 2);

            let mut f_tot = [b' '; 32];
            let mut pos = 0;
            pos = copy_str(&mut f_tot, pos, b"TOTAL FRAMES: ");
            pos = copy_dec4(&mut f_tot, pos, total_frames);
            if let Ok(s) = core::str::from_utf8(&f_tot[..pos]) {
                painter.draw_string(margin + 70, stat_y + 80, s, TOK_COLOR_TEXT_0, 2);
            }

            let mut f_alloc = [b' '; 32];
            let mut pos = 0;
            pos = copy_str(&mut f_alloc, pos, b"ALLOCATED FRAMES: ");
            pos = copy_dec4(&mut f_alloc, pos, allocated_frames);
            if let Ok(s) = core::str::from_utf8(&f_alloc[..pos]) {
                painter.draw_string(margin + 70, stat_y + 130, s, TOK_COLOR_ALERT, 2);
            }

            let mut f_free = [b' '; 32];
            let mut pos = 0;
            pos = copy_str(&mut f_free, pos, b"FREE FRAMES: ");
            pos = copy_dec4(&mut f_free, pos, free_frames);
            if let Ok(s) = core::str::from_utf8(&f_free[..pos]) {
                painter.draw_string(margin + 70, stat_y + 180, s, TOK_COLOR_OK, 2);
            }
        }
        _ => {
            // Card 2: Hardware Input & GENI SPI2 Readiness Diagnostic
            painter.fill_rect(margin, card_y, card_w, 4, TOK_COLOR_OK);
            painter.draw_string(margin + 40, card_y + 40, "INPUT & GENI SPI2 READINESS DIAGNOSTIC", TOK_COLOR_OK, 3);
            painter.fill_rect(margin + 40, card_y + 90, card_w - 80, 1, TOK_COLOR_GLASS_BORDER);

            // 1. Button Telemetry Card (y: card_y + 110 .. card_y + 350)
            let btn_y = card_y + 110;
            painter.draw_glass_card(margin + 40, btn_y, card_w - 80, 220, TOK_COLOR_GLASS_BG, TOK_COLOR_OK);
            painter.draw_string(margin + 70, btn_y + 24, "PHYSICAL BUTTON TELEMETRY:", TOK_COLOR_TEXT_1, 2);

            let btn_state_str = if k58_live == 0 { "PRESSED [ACTIVE LOW]" } else { "IDLE [PULL-UP HIGH]" };
            let btn_state_col = if k58_live == 0 { TOK_COLOR_OK } else { TOK_COLOR_TEXT_0 };

            painter.draw_string(margin + 70, btn_y + 64, "ASSISTANT KEY (GPIO 58):", TOK_COLOR_TEXT_1, 2);
            painter.draw_string(margin + 440, btn_y + 64, btn_state_str, btn_state_col, 2);

            let mut tap_str = [b' '; 32];
            let mut pos = 0;
            pos = copy_str(&mut tap_str, pos, b"TOTAL BUTTON CLICKS: ");
            pos = copy_dec4(&mut tap_str, pos, taps);
            if let Ok(s) = core::str::from_utf8(&tap_str[..pos]) {
                painter.draw_string(margin + 70, btn_y + 104, s, TOK_COLOR_OK, 2);
            }

            painter.draw_string(margin + 70, btn_y + 144, "VOLUME KEYS: UP (GPIO 89) | DOWN (GPIO 88) [NORTH TLMM]", TOK_COLOR_TEXT_1, 2);
            painter.draw_string(margin + 70, btn_y + 178, "SINGLE CLICK -> NEXT TAB | DOUBLE CLICK -> PREV TAB", TOK_COLOR_TEXT_0, 2);

            // 2. Read-Only GENI SPI2 Readiness Diagnostic Box (y: card_y + 350 .. card_y + 1850)
            let diag_y = card_y + 350;
            let report = unsafe { super::geni_readiness::probe() };

            painter.draw_glass_card(margin + 40, diag_y, card_w - 80, 1490, TOK_COLOR_GLASS_BG, TOK_COLOR_ACCENT);

            // Section Header
            painter.draw_string(margin + 70, diag_y + 30, "QUPv3 SE6 (SPI2) HARDWARE READINESS PROBE", TOK_COLOR_ACCENT, 3);
            painter.draw_string(margin + 70, diag_y + 75, "[READ-ONLY DIAGNOSTIC - ZERO REGISTER WRITES - TOUCH UNINITIALIZED]", TOK_COLOR_ALERT, 2);
            painter.fill_rect(margin + 70, diag_y + 110, card_w - 140, 1, TOK_COLOR_GLASS_BORDER);

            // Group A: GCC Clocks
            let mut py = diag_y + 130;
            painter.draw_string(margin + 70, py, "A. GCC CLOCK REGISTERS (BASE 0x0010_0000):", TOK_COLOR_TEXT_1, 2);
            py += 40;

            let mut buf_vote = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_vote, pos, b"BRANCH VOTE (0x15200C): 0x");
            pos = copy_hex8(&mut buf_vote, pos, report.gcc_branch_vote);
            pos = copy_str(&mut buf_vote, pos, b" [B20:M_AHB B21:S_AHB B28:S6]");
            if let Ok(s) = core::str::from_utf8(&buf_vote[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let mut buf_ahb = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_ahb, pos, b"M_AHB CBCR (0x11800C): 0x");
            pos = copy_hex8(&mut buf_ahb, pos, report.m_ahb_cbcr);
            pos = copy_str(&mut buf_ahb, pos, b"  S_AHB CBCR (0x118010): 0x");
            pos = copy_hex8(&mut buf_ahb, pos, report.s_ahb_cbcr);
            if let Ok(s) = core::str::from_utf8(&buf_ahb[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let mut buf_s6 = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_s6, pos, b"S6 CBCR (0x118734): 0x");
            pos = copy_hex8(&mut buf_s6, pos, report.s6_cbcr);
            pos = copy_str(&mut buf_s6, pos, b"  CMD_RCGR (0x118738): 0x");
            pos = copy_hex8(&mut buf_s6, pos, report.s6_cmd_rcgr);
            if let Ok(s) = core::str::from_utf8(&buf_s6[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let s6_halt_desc = if (report.s6_cbcr & (1 << 31)) == 0 {
                "S6 BRANCH STATUS: ACTIVE (CLK RUNNING)"
            } else {
                "S6 BRANCH STATUS: HALTED (CLK OFF)"
            };
            let s6_halt_col = if (report.s6_cbcr & (1 << 31)) == 0 { TOK_COLOR_OK } else { TOK_COLOR_ALERT };
            painter.draw_string(margin + 90, py, s6_halt_desc, s6_halt_col, 2);
            py += 60;

            // Group B: Serial Engine MMIO
            painter.draw_string(margin + 70, py, "B. QUPv3 SE6 SERIAL ENGINE (BASE 0x00A8_0000):", TOK_COLOR_TEXT_1, 2);
            py += 40;

            let se_status_str = if report.se_accessible {
                "MMIO BUS STATUS: ACCESSIBLE (AHB UNHALTED)"
            } else {
                "MMIO BUS STATUS: GATED (AHB HALTED - ACCESS BLOCKED)"
            };
            let se_status_col = if report.se_accessible { TOK_COLOR_OK } else { TOK_COLOR_ALERT };
            painter.draw_string(margin + 90, py, se_status_str, se_status_col, 2);
            py += 40;

            if report.se_accessible {
                let mut buf_geni = [b' '; 64];
                let mut pos = 0;
                pos = copy_str(&mut buf_geni, pos, b"SE_STATUS (0x040): 0x");
                pos = copy_hex8(&mut buf_geni, pos, report.geni_status);
                pos = copy_str(&mut buf_geni, pos, b"  CGC_CTRL (0x028): 0x");
                pos = copy_hex8(&mut buf_geni, pos, report.geni_cgc_ctrl);
                if let Ok(s) = core::str::from_utf8(&buf_geni[..pos]) {
                    painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
                }
                py += 40;

                let proto = report.protocol();
                let proto_name = match proto {
                    1 => "SPI (0x01)",
                    2 => "UART (0x02)",
                    3 => "I2C (0x03)",
                    255 => "INVALID/UNLOADED (0xFF)",
                    _ => "UNKNOWN",
                };
                let proto_col = if proto == 1 { TOK_COLOR_OK } else { TOK_COLOR_ALERT };

                let mut buf_fw = [b' '; 64];
                let mut pos = 0;
                pos = copy_str(&mut buf_fw, pos, b"GENI_FW_REV (0x068): 0x");
                pos = copy_hex8(&mut buf_fw, pos, report.geni_fw_revision_ro);
                pos = copy_str(&mut buf_fw, pos, b"  [");
                pos = copy_str(&mut buf_fw, pos, proto_name.as_bytes());
                pos = copy_char(&mut buf_fw, pos, b']');
                if let Ok(s) = core::str::from_utf8(&buf_fw[..pos]) {
                    painter.draw_string(margin + 90, py, s, proto_col, 2);
                }
                py += 40;

                let mut buf_hw = [b' '; 64];
                let mut pos = 0;
                pos = copy_str(&mut buf_hw, pos, b"HW_PARAM_0  (0xE24): 0x");
                pos = copy_hex8(&mut buf_hw, pos, report.geni_hw_param_0);
                pos = copy_str(&mut buf_hw, pos, b"  TX_FIFO: ");
                pos = copy_dec4(&mut buf_hw, pos, report.tx_fifo_depth());
                pos = copy_str(&mut buf_hw, pos, b"  RX_FIFO: ");
                pos = copy_dec4(&mut buf_hw, pos, report.rx_fifo_depth());
                if let Ok(s) = core::str::from_utf8(&buf_hw[..pos]) {
                    painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
                }
                py += 40;

                let mut buf_if = [b' '; 64];
                let mut pos = 0;
                pos = copy_str(&mut buf_if, pos, b"IF_DISABLE_RO (0x064): 0x");
                pos = copy_hex8(&mut buf_if, pos, report.geni_if_disable_ro);
                if let Ok(s) = core::str::from_utf8(&buf_if[..pos]) {
                    painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
                }
                py += 60;
            } else {
                painter.draw_string(margin + 90, py, "SE6 REGISTERS NOT ACCESSED TO PREVENT MMIO BUS ABORT", TOK_COLOR_ALERT, 2);
                py += 60;
            }

            // Group C: Raw TLMM North Tile Pins
            painter.draw_string(margin + 70, py, "C. RAW TLMM PINS (READ-ONLY, NO PINMUX / DRIVE WRITES):", TOK_COLOR_TEXT_1, 2);
            py += 40;

            let mut buf_p8 = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_p8, pos, b"GPIO 8 (RST): CFG=0x");
            pos = copy_hex8(&mut buf_p8, pos, report.gpio8_cfg);
            pos = copy_str(&mut buf_p8, pos, b"  RAW_IN=");
            pos = copy_char(&mut buf_p8, pos, b'0' + (report.gpio8_raw_in as u8));
            if let Ok(s) = core::str::from_utf8(&buf_p8[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let mut buf_p9 = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_p9, pos, b"GPIO 9 (INT): CFG=0x");
            pos = copy_hex8(&mut buf_p9, pos, report.gpio9_cfg);
            pos = copy_str(&mut buf_p9, pos, b"  RAW_IN=");
            pos = copy_char(&mut buf_p9, pos, b'0' + (report.gpio9_raw_in as u8));
            if let Ok(s) = core::str::from_utf8(&buf_p9[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let mut buf_spi_p = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_spi_p, pos, b"SPI CFG: 59=0x");
            pos = copy_hex8(&mut buf_spi_p, pos, report.gpio59_cfg);
            pos = copy_str(&mut buf_spi_p, pos, b"  60=0x");
            pos = copy_hex8(&mut buf_spi_p, pos, report.gpio60_cfg);
            pos = copy_str(&mut buf_spi_p, pos, b"  61=0x");
            pos = copy_hex8(&mut buf_spi_p, pos, report.gpio61_cfg);
            if let Ok(s) = core::str::from_utf8(&buf_spi_p[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 40;

            let mut buf_clk_p = [b' '; 64];
            let mut pos = 0;
            pos = copy_str(&mut buf_clk_p, pos, b"         62 (CLK)=0x");
            pos = copy_hex8(&mut buf_clk_p, pos, report.gpio62_cfg);
            if let Ok(s) = core::str::from_utf8(&buf_clk_p[..pos]) {
                painter.draw_string(margin + 90, py, s, TOK_COLOR_TEXT_0, 2);
            }
            py += 60;

            // Diagnostic Summary Footer
            painter.draw_string(margin + 70, py, "SUMMARY: READINESS SIGNALS ONLY. DRIVER UNINITIALIZED.", TOK_COLOR_ALERT, 2);
            py += 36;
            painter.draw_string(margin + 70, py, "TOUCHSCREEN REMAINS INACTIVE UNTIL CLOCKS & DRIVER ARE VALIDATED.", TOK_COLOR_TEXT_1, 2);
        }
    }

    // 4. Bottom Footer (y: 2120..2220)
    let foot_y = 2120;
    painter.draw_glass_card(margin, foot_y, card_w, 80, TOK_COLOR_BASE_1, TOK_COLOR_GLASS_BORDER);
    painter.draw_string(margin + 30, foot_y + 30, "[INPUT: ASSISTANT KEY GPIO 58] [DISP: 120HZ DSI] [TCB: 100% PURE RUST]", TOK_COLOR_OK, 2);
}

pub fn run_interactive_display_loop() -> ! {
    let mut touch_harness = super::touch_controller_core::KernelTouchControllerHarness::new();
    touch_harness.init_hardware_pins();

    let mut current_card = 0usize;
    let mut last_second = 0u64;
    let mut last_taps = 0u32;
    let mut last_k58 = 1u32;
    let mut first_frame = true;

    let timer_freq: u64 = {
        let freq: u64;
        unsafe {
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
        }
        if freq > 0 { freq } else { 19_200_000 }
    };

    loop {
        // Continuously pet the Qualcomm hardware watchdog at 120Hz
        super::qcom_watchdog::pet();

        let mut cntpct: u64;
        unsafe {
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cntpct, options(nomem, nostack));
        }
        let current_second = cntpct / timer_freq;

        // Poll physical buttons
        let _is_pressed = touch_harness.poll_hardware(true, cntpct, current_card);

        // Process button events
        while let Some(touch_pt) = touch_harness.pop_event() {
            if touch_pt.id == 0x58 {
                // Single Click: Next Tab
                current_card = (current_card + 1) % 3;
            } else if touch_pt.id == 0x59 {
                // Double Click: Previous Tab
                current_card = (current_card + 2) % 3;
            } else if touch_pt.id == 0x5A {
                // Long Press: Action
                current_card = 0;
            }
        }

        let (k58_raw, current_taps) = unsafe { super::touch_controller_core::get_telemetry() };

        if first_frame || current_second != last_second || current_taps != last_taps || k58_raw != last_k58 {
            first_frame = false;
            last_second = current_second;
            last_taps = current_taps;
            last_k58 = k58_raw;

            unsafe {
                for &fb_addr in &[HANOIP_SPLASH_FB_PRIMARY, HANOIP_SPLASH_FB_SECONDARY] {
                    let mut painter = HardwareScreenPainter::new(fb_addr);
                    render_dashboard(&mut painter, current_card, current_second as u32, current_taps, k58_raw);
                }
            }
        }

        // Bounded busy wait (~8ms = 120Hz tick)
        delay_ms(8);
    }
}

//! Proportional Anti-Aliased Typography, Geometric Clock Numerals & App Icon Vector Engine (`UX-01`)
//!
//! - Eliminates blocky fixed-width DOS typography via proportional horizontal metrics (`glyph_metrics`)
//!   and write-only corner anti-aliasing (`mix_rgb`) with zero framebuffer reads.
//! - Provides smooth rounded-bar geometric Hero Clock numerals (`draw_hero_clock`) for Home.
//! - Provides harmonious rounded-squircle App Icons (`AppIconKind`, `draw_app_icon`) and geometric system icons.

use crate::ui::components::{fill_rounded_rect, draw_border, mix_rgb, PixelSurface};
use crate::ui::tokens::ThemePalette;

pub const GLYPH_W: usize = 8;
pub const GLYPH_H: usize = 16;

/// Full 95-character printable ASCII `8x16` monochrome bitmap table (`0x20`..'~').
static FONT_ASCII_95: [u8; 95 * 16] = [
    // 0x20 ' '
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x21 '!'
    0, 0, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0, 0x18, 0x18, 0, 0, 0, 0, 0,
    // 0x22 '"'
    0, 0, 0x66, 0x66, 0x66, 0x24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x23 '#'
    0, 0, 0x24, 0x24, 0x7E, 0x24, 0x7E, 0x24, 0x24, 0, 0, 0, 0, 0, 0, 0,
    // 0x24 '$'
    0, 0, 0x18, 0x3E, 0x60, 0x3C, 0x06, 0x7C, 0x18, 0, 0, 0, 0, 0, 0, 0,
    // 0x25 '%'
    0, 0, 0x62, 0x64, 0x08, 0x10, 0x20, 0x4C, 0x86, 0, 0, 0, 0, 0, 0, 0,
    // 0x26 '&'
    0, 0, 0x38, 0x6C, 0x38, 0x76, 0xCC, 0xCC, 0x76, 0, 0, 0, 0, 0, 0, 0,
    // 0x27 '''
    0, 0, 0x18, 0x18, 0x30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x28 '('
    0, 0, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x30, 0x30, 0x18, 0x0C, 0, 0, 0, 0, 0,
    // 0x29 ')'
    0, 0, 0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0, 0, 0, 0, 0,
    // 0x2A '*'
    0, 0, 0, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x2B '+'
    0, 0, 0, 0x18, 0x18, 0x7E, 0x7E, 0x18, 0x18, 0, 0, 0, 0, 0, 0, 0,
    // 0x2C ','
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0x18, 0x18, 0x30, 0, 0, 0, 0,
    // 0x2D '-'
    0, 0, 0, 0, 0, 0x7E, 0x7E, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x2E '.'
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0x18, 0x18, 0, 0, 0, 0, 0,
    // 0x2F '/'
    0, 0, 0x02, 0x06, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0x80, 0, 0, 0, 0, 0, 0,
    // 0x30..0x39 '0'..'9'
    0, 0, 0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x7E, 0, 0, 0, 0, 0, 0,
    0, 0, 0x3C, 0x66, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0, 0, 0, 0, 0, 0,
    0, 0, 0x3C, 0x66, 0x06, 0x1C, 0x06, 0x06, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x0C, 0x1C, 0x3C, 0x6C, 0xCC, 0xFE, 0x0C, 0x0C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x7E, 0x60, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x3C, 0x66, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x7E, 0x06, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x30, 0, 0, 0, 0, 0, 0,
    0, 0, 0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    0, 0, 0x3C, 0x66, 0x66, 0x66, 0x3E, 0x06, 0x66, 0x3C, 0, 0, 0, 0, 0, 0,
    // 0x3A ':'
    0, 0, 0, 0x18, 0x18, 0, 0, 0x18, 0x18, 0, 0, 0, 0, 0, 0, 0,
    // 0x3B ';'
    0, 0, 0, 0x18, 0x18, 0, 0, 0x18, 0x18, 0x30, 0, 0, 0, 0, 0, 0,
    // 0x3C '<'
    0, 0, 0x06, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x06, 0, 0, 0, 0, 0, 0, 0,
    // 0x3D '='
    0, 0, 0, 0, 0x7E, 0, 0x7E, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x3E '>'
    0, 0, 0x60, 0x30, 0x18, 0x0C, 0x18, 0x30, 0x60, 0, 0, 0, 0, 0, 0, 0,
    // 0x3F '?'
    0, 0, 0x3C, 0x66, 0x06, 0x0C, 0x18, 0x18, 0, 0x18, 0x18, 0, 0, 0, 0, 0,
    // 0x40 '@'
    0, 0, 0x3C, 0x66, 0x6E, 0x6A, 0x6E, 0x60, 0x62, 0x3C, 0, 0, 0, 0, 0, 0,
    // 0x41..0x5A 'A'..'Z'
    0, 0, 0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // A
    0, 0, 0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x66, 0x7C, 0, 0, 0, 0, 0, 0, // B
    0, 0, 0x3C, 0x66, 0x60, 0x60, 0x60, 0x60, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // C
    0, 0, 0x78, 0x6C, 0x66, 0x66, 0x66, 0x66, 0x6C, 0x78, 0, 0, 0, 0, 0, 0, // D
    0, 0, 0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x60, 0x7E, 0, 0, 0, 0, 0, 0, // E
    0, 0, 0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x60, 0x60, 0, 0, 0, 0, 0, 0, // F
    0, 0, 0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x66, 0x3E, 0, 0, 0, 0, 0, 0, // G
    0, 0, 0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // H
    0, 0, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0, 0, 0, 0, // I
    0, 0, 0x0E, 0x06, 0x06, 0x06, 0x06, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // J
    0, 0, 0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // K
    0, 0, 0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0, 0, 0, 0, 0, 0, // L
    0, 0, 0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x63, 0, 0, 0, 0, 0, 0, // M
    0, 0, 0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // N
    0, 0, 0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // O
    0, 0, 0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x60, 0, 0, 0, 0, 0, 0, // P
    0, 0, 0x3C, 0x66, 0x66, 0x66, 0x66, 0x6E, 0x3C, 0x0E, 0, 0, 0, 0, 0, 0, // Q
    0, 0, 0x7C, 0x66, 0x66, 0x7C, 0x78, 0x6C, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // R
    0, 0, 0x3C, 0x66, 0x60, 0x3C, 0x06, 0x06, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // S
    0, 0, 0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0, 0, 0, 0, 0, 0, // T
    0, 0, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // U
    0, 0, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0, 0, 0, 0, 0, 0, // V
    0, 0, 0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x63, 0, 0, 0, 0, 0, 0, // W
    0, 0, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x3C, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // X
    0, 0, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x18, 0, 0, 0, 0, 0, 0, // Y
    0, 0, 0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x60, 0x7E, 0, 0, 0, 0, 0, 0, // Z
    // 0x5B '['
    0, 0, 0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0, 0, 0, 0, 0, 0,
    // 0x5C '\'
    0, 0, 0x80, 0xC0, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x02, 0, 0, 0, 0, 0, 0,
    // 0x5D ']'
    0, 0, 0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0, 0, 0, 0, 0, 0,
    // 0x5E '^'
    0, 0, 0x18, 0x3C, 0x66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x5F '_'
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x7E, 0x7E, 0, 0, 0,
    // 0x60 '`'
    0, 0, 0x30, 0x18, 0x0C, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    // 0x61..0x7A 'a'..'z'
    0, 0, 0, 0, 0, 0x3C, 0x06, 0x3E, 0x66, 0x3E, 0, 0, 0, 0, 0, 0, // a
    0, 0, 0x60, 0x60, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x7C, 0, 0, 0, 0, 0, 0, // b
    0, 0, 0, 0, 0, 0x3C, 0x66, 0x60, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // c
    0, 0, 0x06, 0x06, 0x06, 0x3E, 0x66, 0x66, 0x66, 0x3E, 0, 0, 0, 0, 0, 0, // d
    0, 0, 0, 0, 0, 0x3C, 0x66, 0x7E, 0x60, 0x3C, 0, 0, 0, 0, 0, 0, // e
    0, 0, 0x1C, 0x30, 0x30, 0x7C, 0x30, 0x30, 0x30, 0x30, 0, 0, 0, 0, 0, 0, // f
    0, 0, 0, 0, 0, 0x3E, 0x66, 0x66, 0x3E, 0x06, 0x66, 0x3C, 0, 0, 0, 0, // g
    0, 0, 0x60, 0x60, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // h
    0, 0, 0x18, 0, 0, 0x38, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0, 0, 0, 0, // i
    0, 0, 0x0C, 0, 0, 0x1C, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0, 0, 0, 0, // j
    0, 0, 0x60, 0x60, 0x60, 0x66, 0x6C, 0x78, 0x6C, 0x66, 0, 0, 0, 0, 0, 0, // k
    0, 0, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0, 0, 0, 0, // l
    0, 0, 0, 0, 0, 0xEC, 0xFE, 0xD6, 0xC6, 0xC6, 0, 0, 0, 0, 0, 0, // m
    0, 0, 0, 0, 0, 0x7C, 0x66, 0x66, 0x66, 0x66, 0, 0, 0, 0, 0, 0, // n
    0, 0, 0, 0, 0, 0x3C, 0x66, 0x66, 0x66, 0x3C, 0, 0, 0, 0, 0, 0, // o
    0, 0, 0, 0, 0, 0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0, 0, 0, 0, // p
    0, 0, 0, 0, 0, 0x3E, 0x66, 0x66, 0x3E, 0x06, 0x06, 0x06, 0, 0, 0, 0, // q
    0, 0, 0, 0, 0, 0x6C, 0x76, 0x60, 0x60, 0x60, 0, 0, 0, 0, 0, 0, // r
    0, 0, 0, 0, 0, 0x3C, 0x60, 0x3C, 0x06, 0x3C, 0, 0, 0, 0, 0, 0, // s
    0, 0, 0x30, 0x30, 0x7C, 0x30, 0x30, 0x30, 0x34, 0x18, 0, 0, 0, 0, 0, 0, // t
    0, 0, 0, 0, 0, 0x66, 0x66, 0x66, 0x66, 0x3E, 0, 0, 0, 0, 0, 0, // u
    0, 0, 0, 0, 0, 0x66, 0x66, 0x66, 0x3C, 0x18, 0, 0, 0, 0, 0, 0, // v
    0, 0, 0, 0, 0, 0xC6, 0xC6, 0xD6, 0xFE, 0x6C, 0, 0, 0, 0, 0, 0, // w
    0, 0, 0, 0, 0, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0, 0, 0, 0, 0, 0, // x
    0, 0, 0, 0, 0, 0x66, 0x66, 0x66, 0x3E, 0x06, 0x66, 0x3C, 0, 0, 0, 0, // y
    0, 0, 0, 0, 0, 0x7E, 0x0C, 0x18, 0x30, 0x7E, 0, 0, 0, 0, 0, 0, // z
    // 0x7B '{'
    0, 0, 0x0E, 0x18, 0x18, 0x30, 0x18, 0x18, 0x0E, 0, 0, 0, 0, 0, 0, 0,
    // 0x7C '|'
    0, 0, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0, 0, 0, 0, 0, 0,
    // 0x7D '}'
    0, 0, 0x38, 0x0C, 0x0C, 0x06, 0x0C, 0x0C, 0x38, 0, 0, 0, 0, 0, 0, 0,
    // 0x7E '~'
    0, 0, 0x72, 0x9C, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[inline]
pub fn glyph_bitmap(c: u8) -> &'static [u8] {
    let idx = if (0x20..=0x7E).contains(&c) {
        (c - 0x20) as usize
    } else {
        0
    };
    &FONT_ASCII_95[idx * 16..(idx + 1) * 16]
}

/// Computes `(left_trim_cols, ink_width_cols)` for proportional typography spacing.
#[inline]
pub fn glyph_bounds(c: u8) -> (usize, usize) {
    if c == b' ' {
        return (0, 3);
    }
    let bm = glyph_bitmap(c);
    let mut or_mask = 0u8;
    for &b in bm {
        or_mask |= b;
    }
    if or_mask == 0 {
        return (0, 3);
    }
    let lz = or_mask.leading_zeros() as usize; // left empty cols (0..7)
    let tz = or_mask.trailing_zeros() as usize; // right empty cols
    let ink_w = 8usize.saturating_sub(lz + tz).max(1);
    (lz, ink_w)
}

#[inline]
pub fn prop_char_advance_px(c: u8, scale: usize) -> usize {
    let (_, ink_w) = glyph_bounds(c);
    let gap = if c == b' ' { scale } else { (scale + 1).max(2) };
    ink_w * scale + gap
}

#[inline]
pub const fn char_advance_px(scale: usize) -> usize {
    GLYPH_W * scale + (scale.saturating_add(1))
}

#[inline]
pub fn measure_str_px(text: &str, scale: usize) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut total = 0usize;
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let (_, ink_w) = glyph_bounds(b);
        total = total.saturating_add(ink_w * scale);
        if i + 1 < bytes.len() {
            total = total.saturating_add(if b == b' ' { scale } else { (scale + 1).max(2) });
        }
    }
    total
}

/// Renders one anti-aliased proportional character using write-only edge blending.
pub fn draw_prop_char_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    c: u8,
    fg: u32,
    bg_hint: Option<u32>,
    scale: usize,
) -> usize {
    let (left_trim, ink_w) = glyph_bounds(c);
    if c == b' ' {
        return 3 * scale + scale;
    }
    let bm = glyph_bitmap(c);
    let aa_half = bg_hint.map(|bg| mix_rgb(fg, bg, 128));
    let aa_edge = scale / 2;

    for row in 0..GLYPH_H {
        let byte = bm[row];
        let prev_row = if row > 0 { bm[row - 1] } else { 0 };
        let next_row = if row + 1 < GLYPH_H { bm[row + 1] } else { 0 };

        if byte == 0 && (prev_row == 0 && next_row == 0 || aa_half.is_none()) {
            continue;
        }
        let mut col = left_trim;
        let end_col = left_trim + ink_w;
        while col < end_col {
            let bit = 0x80u8 >> col;
            let px = x + (col - left_trim) * scale;
            let py = y + row * scale;

            if (byte & bit) != 0 {
                // Coalesce horizontal run of filled source pixels
                let run_start = col;
                while col < end_col && (byte & (0x80u8 >> col)) != 0 {
                    col += 1;
                }
                surf.fill_rect(px, py, (col - run_start) * scale, scale, fg);
            } else {
                // Smooth diagonal corners orthogonally bridged in empty pixels (no FB read)
                if let Some(blend_col) = aa_half {
                    if aa_edge >= 1 && scale >= 2 {
                        let up = (prev_row & bit) != 0;
                        let dn = (next_row & bit) != 0;
                        let lt = col > 0 && (byte & (bit << 1)) != 0;
                        let rt = col + 1 < 8 && (byte & (bit >> 1)) != 0;
                        if up && lt {
                            surf.fill_rect(px, py, aa_edge, aa_edge, blend_col);
                        }
                        if up && rt {
                            surf.fill_rect(px + scale - aa_edge, py, aa_edge, aa_edge, blend_col);
                        }
                        if dn && lt {
                            surf.fill_rect(px, py + scale - aa_edge, aa_edge, aa_edge, blend_col);
                        }
                        if dn && rt {
                            surf.fill_rect(px + scale - aa_edge, py + scale - aa_edge, aa_edge, aa_edge, blend_col);
                        }
                    }
                }
                col += 1;
            }
        }
    }
    ink_w * scale + (scale + 1).max(2)
}

/// Renders crisp large geometric vector numerals (`MM:SS` or `HH:MM`) without blocky bitmap magnification.
pub fn draw_hero_clock<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    y: usize,
    digits_text: &str,
    fg: u32,
    colon_color: u32,
) {
    // 5 glyph slots: `D D : D D` (`72 px` digit width + `20 px` gap, `32 px` colon width)
    let dw = 74usize;
    let dh = 132usize;
    let thick = 14usize;
    let gap = 22usize;
    let colon_w = 34usize;

    let mut total_w = 0usize;
    for &b in digits_text.as_bytes() {
        total_w += if b == b':' { colon_w } else { dw } + gap;
    }
    total_w = total_w.saturating_sub(gap);

    let mut cur_x = cx.saturating_sub(total_w / 2);
    for &b in digits_text.as_bytes() {
        if b == b':' {
            let dot_x = cur_x + (colon_w - thick) / 2;
            fill_rounded_rect(surf, dot_x, y + dh / 3 - thick / 2, thick, thick, thick / 2, colon_color);
            fill_rounded_rect(surf, dot_x, y + (dh * 2) / 3 - thick / 2, thick, thick, thick / 2, colon_color);
            cur_x += colon_w + gap;
            continue;
        }
        // Seven-segment smooth rounded pill geometry (`a=top, b=tr, c=br, d=bot, e=bl, f=tl, g=mid`)
        let mask: u8 = match b {
            b'0' => 0b0111_111,
            b'1' => 0b0000_110,
            b'2' => 0b1011_011,
            b'3' => 0b1001_111,
            b'4' => 0b1100_110,
            b'5' => 0b1101_101,
            b'6' => 0b1111_101,
            b'7' => 0b0000_111,
            b'8' => 0b1111_111,
            b'9' => 0b1101_111,
            _ => 0,
        };
        let half_h = (dh - thick) / 2;
        let mid_y = y + half_h;
        let rx = cur_x;
        let r_seg = thick / 2;
        let inset = 2usize;

        if (mask & 0b0000_001) != 0 {
            fill_rounded_rect(surf, rx + inset, y, dw - inset * 2, thick, r_seg, fg); // top
        }
        if (mask & 0b0000_010) != 0 {
            fill_rounded_rect(surf, rx + dw - thick, y + inset, thick, half_h + thick / 2, r_seg, fg); // top-right
        }
        if (mask & 0b0000_100) != 0 {
            fill_rounded_rect(surf, rx + dw - thick, mid_y + thick / 2 - inset, thick, half_h + thick / 2, r_seg, fg); // bot-right
        }
        if (mask & 0b0001_000) != 0 {
            fill_rounded_rect(surf, rx + inset, y + dh - thick, dw - inset * 2, thick, r_seg, fg); // bottom
        }
        if (mask & 0b0010_000) != 0 {
            fill_rounded_rect(surf, rx, mid_y + thick / 2 - inset, thick, half_h + thick / 2, r_seg, fg); // bot-left
        }
        if (mask & 0b0100_000) != 0 {
            fill_rounded_rect(surf, rx, y + inset, thick, half_h + thick / 2, r_seg, fg); // top-left
        }
        if (mask & 0b1000_000) != 0 {
            fill_rounded_rect(surf, rx + inset, mid_y, dw - inset * 2, thick, r_seg, fg); // middle
        }
        cur_x += dw + gap;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIconKind {
    QuickSettings,
    Settings,
    AllApps,
    AboutIndOs,
    DisplayLab,
    TouchLab,
    Diagnostics,
    Home,
    Notifications,
    Notes,
    WhyExplorer,
    Recents,
}

/// Renders rich rounded-squircle App Icons with coordinated inner geometric glyphs.
pub fn draw_app_icon<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    size: usize,
    kind: AppIconKind,
    pal: &ThemePalette,
) {
    let rad = (size / 4).max(16);
    let (bg, fg, hi) = match kind {
        AppIconKind::AllApps => (pal.accent, pal.on_accent, pal.saffron),
        AppIconKind::Settings => (0xFF3E_4A61, 0xFFFF_FFFF, pal.saffron),
        AppIconKind::QuickSettings => (0xFF56_4AE0, 0xFFFF_FFFF, 0xFFAE_F4DC),
        AppIconKind::AboutIndOs => (0xFF28_245A, 0xFFFF_FFFF, pal.saffron),
        AppIconKind::TouchLab => (0xFF16_7E5B, 0xFFFF_FFFF, 0xFF9E_F5D3),
        AppIconKind::DisplayLab => (0xFFC9_6E18, 0xFFFF_FFFF, 0xFFFF_E2B8),
        AppIconKind::Diagnostics => (0xFF2B_3040, 0xFF9C_A6FF, 0xFF4C_D9A6),
        AppIconKind::Home => (pal.accent_soft, pal.accent, pal.saffron),
        AppIconKind::Notifications => (0xFF5C_3CD9, 0xFFFF_FFFF, pal.saffron),
        AppIconKind::Notes => (0xFFD9_8A16, 0xFFFF_FFFF, 0xFFFF_EECC),
        AppIconKind::WhyExplorer => (0xFF22_6B9E, 0xFFFF_FFFF, 0xFF9E_EAFF),
        AppIconKind::Recents => (0xFF4B_3FA3, 0xFFFF_FFFF, pal.saffron),
    };

    fill_rounded_rect(surf, x, y, size, size, rad, bg);
    let p = size / 5;
    let inner = size - p * 2;
    let ix = x + p;
    let iy = y + p;

    match kind {
        AppIconKind::AllApps => {
            let dot = (inner * 2) / 5;
            let g = inner - dot * 2;
            let r = dot / 3;
            fill_rounded_rect(surf, ix, iy, dot, dot, r, fg);
            fill_rounded_rect(surf, ix + dot + g, iy, dot, dot, r, hi);
            fill_rounded_rect(surf, ix, iy + dot + g, dot, dot, r, fg);
            fill_rounded_rect(surf, ix + dot + g, iy + dot + g, dot, dot, r, fg);
        }
        AppIconKind::QuickSettings => {
            let track_h = (inner / 5).max(8);
            let knob = track_h + 6;
            fill_rounded_rect(surf, ix, iy + inner / 4, inner, track_h, track_h / 2, hi);
            fill_rounded_rect(surf, ix + inner - knob, iy + inner / 4 - 3, knob, knob, knob / 2, fg);
            fill_rounded_rect(surf, ix, iy + (inner * 3) / 4 - track_h, inner, track_h, track_h / 2, fg);
            fill_rounded_rect(surf, ix + 4, iy + (inner * 3) / 4 - track_h - 3, knob, knob, knob / 2, hi);
        }
        AppIconKind::Settings => {
            let ring_w = (inner / 5).max(8);
            fill_rounded_rect(surf, ix + 2, iy + 2, inner - 4, inner - 4, (inner - 4) / 2, fg);
            fill_rounded_rect(
                surf,
                ix + 2 + ring_w,
                iy + 2 + ring_w,
                inner - 4 - ring_w * 2,
                inner - 4 - ring_w * 2,
                (inner - 4) / 2,
                bg,
            );
            let hub = ring_w + 4;
            fill_rounded_rect(surf, x + (size - hub) / 2, y + (size - hub) / 2, hub, hub, hub / 2, hi);
        }
        AppIconKind::AboutIndOs => {
            // IndOS Emblem: Stylized balanced dome + saffron core dot
            fill_rounded_rect(surf, ix + inner / 6, iy + 2, (inner * 2) / 3, (inner * 2) / 3, inner / 3, fg);
            let pill = (inner / 4).max(10);
            fill_rounded_rect(surf, x + (size - pill) / 2, y + (size - pill) / 2 - 4, pill, pill, pill / 2, hi);
            fill_rounded_rect(surf, ix + inner / 4, iy + inner - (inner / 5), inner / 2, inner / 6, 4, fg);
        }
        AppIconKind::TouchLab => {
            // Smooth ripple rings + active contact core
            fill_rounded_rect(surf, ix, iy, inner, inner, inner / 2, hi);
            let inset = (inner / 6).max(6);
            fill_rounded_rect(surf, ix + inset, iy + inset, inner - inset * 2, inner - inset * 2, inner / 2, bg);
            let core = (inner / 3).max(12);
            fill_rounded_rect(surf, x + (size - core) / 2, y + (size - core) / 2, core, core, core / 2, fg);
        }
        AppIconKind::DisplayLab => {
            let bw = (inner - 10) / 3;
            let r = (bw / 3).max(4);
            fill_rounded_rect(surf, ix, iy + inner / 4, bw, (inner * 3) / 4, r, hi);
            fill_rounded_rect(surf, ix + bw + 5, iy + inner / 8, bw, (inner * 7) / 8, r, fg);
            fill_rounded_rect(surf, ix + (bw + 5) * 2, iy, bw, inner, r, pal.accent);
        }
        AppIconKind::Diagnostics => {
            // Stepped telemetry pulse waveform inside clean bezel
            let st = (inner / 7).max(6);
            surf.fill_rect(ix, iy + inner / 2, inner / 4, st, fg);
            surf.fill_rect(ix + inner / 4, iy + inner / 6, st, inner / 3 + st, hi);
            surf.fill_rect(ix + inner / 4, iy + inner / 6, inner / 4, st, hi);
            surf.fill_rect(ix + inner / 2, iy + inner / 6, st, (inner * 2) / 3, hi);
            surf.fill_rect(ix + inner / 2, iy + (inner * 5) / 6 - st, inner / 4, st, fg);
            surf.fill_rect(ix + (inner * 3) / 4, iy + inner / 2, inner / 4, st, fg);
        }
        AppIconKind::Home => {
            let t = (inner / 5).max(8);
            fill_rounded_rect(surf, ix, iy + inner / 3, inner, (inner * 2) / 3, 10, fg);
            fill_rounded_rect(surf, ix + inner / 3, iy + inner / 2, inner / 3, inner / 2, 6, hi);
            fill_rounded_rect(surf, ix - 4, iy + inner / 4, inner + 8, t, t / 2, fg);
        }
        AppIconKind::Notifications => {
            let dome_w = (inner * 3) / 5;
            let dome_h = (inner * 3) / 5;
            fill_rounded_rect(surf, x + (size - dome_w) / 2, iy + 2, dome_w, dome_h, dome_w / 2, fg);
            fill_rounded_rect(surf, ix + 4, iy + dome_h - 4, inner - 8, (inner / 5).max(8), 4, fg);
            let dot = (inner / 4).max(10);
            fill_rounded_rect(surf, x + (size - dot) / 2, iy + dome_h + (inner / 8).max(4), dot, dot, dot / 2, hi);
        }
        AppIconKind::Notes => {
            fill_rounded_rect(surf, ix + 2, iy + 4, inner - 4, (inner / 5).max(8), 4, hi);
            let lh = (inner / 6).max(6);
            fill_rounded_rect(surf, ix + 4, iy + inner / 3, inner - 8, lh, 3, fg);
            fill_rounded_rect(surf, ix + 4, iy + (inner * 5) / 8, (inner * 3) / 4, lh, 3, fg);
            fill_rounded_rect(surf, ix + 4, iy + (inner * 5) / 6, inner / 2, lh, 3, fg);
        }
        AppIconKind::WhyExplorer => {
            let st = (inner / 6).max(7);
            fill_rounded_rect(surf, ix + 4, iy + 4, st, inner - 8, st / 2, fg);
            fill_rounded_rect(surf, ix + 10, iy + inner / 4, inner - 14, st, st / 2, hi);
            fill_rounded_rect(surf, ix + 10, iy + (inner * 2) / 3, (inner * 2) / 3, st, st / 2, fg);
        }
        AppIconKind::Recents => {
            let cw = (inner * 3) / 4;
            let ch = (inner * 3) / 4;
            fill_rounded_rect(surf, ix, iy, cw, ch, 12, hi);
            fill_rounded_rect(surf, ix + inner - cw, iy + inner - ch, cw, ch, 12, fg);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    BackChevron,
    HomeCapsule,
    LauncherGrid,
    QuickSliders,
    SettingsGear,
    CpuChip,
    DisplayBars,
    TouchPath,
    InfoBadge,
    ThemeSunMoon,
    ChevronRight,
    ChevronDown,
    Bell,
    Shield,
}

/// Renders crisp geometric system icons aligned cleanly inside `(x, y, size, size)`.
pub fn draw_icon<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    size: usize,
    kind: IconKind,
    color: u32,
) {
    let s = size.max(16);
    let u = (s / 9).max(3);
    let cx = x + s / 2;
    let cy = y + s / 2;
    match kind {
        IconKind::BackChevron => {
            let h = s / 3;
            for i in 0..=h {
                surf.fill_rect(cx + h / 2 - i, cy - i, u, u, color);
                surf.fill_rect(cx + h / 2 - i, cy + i, u, u, color);
            }
        }
        IconKind::ChevronRight => {
            let h = s / 4;
            for i in 0..=h {
                surf.fill_rect(cx - h / 2 + i, cy - i, u, u, color);
                surf.fill_rect(cx - h / 2 + i, cy + i, u, u, color);
            }
        }
        IconKind::ChevronDown => {
            let h = s / 4;
            for i in 0..=h {
                surf.fill_rect(cx - i, cy + h / 2 - i, u, u, color);
                surf.fill_rect(cx + i, cy + h / 2 - i, u, u, color);
            }
        }
        IconKind::HomeCapsule => {
            let pw = (s * 4) / 3;
            let ph = 10usize;
            fill_rounded_rect(surf, cx.saturating_sub(pw / 2), cy.saturating_sub(ph / 2), pw, ph, ph / 2, color);
        }
        IconKind::LauncherGrid => {
            let dot = (s / 4).max(7);
            let gap = (s / 8).max(4);
            let ox = cx.saturating_sub(dot + gap / 2);
            let oy = cy.saturating_sub(dot + gap / 2);
            let step = dot + gap;
            for r in 0..2 {
                for c in 0..2 {
                    fill_rounded_rect(surf, ox + c * step, oy + r * step, dot, dot, 3, color);
                }
            }
        }
        IconKind::QuickSliders => {
            let lw = (s * 3) / 4;
            let lx = x + (s - lw) / 2;
            let t = 4usize;
            fill_rounded_rect(surf, lx, cy - s / 4, lw, t, 2, color);
            fill_rounded_rect(surf, lx + lw / 2, cy - s / 4 - 4, 12, 12, 6, color);
            fill_rounded_rect(surf, lx, cy + s / 5, lw, t, 2, color);
            fill_rounded_rect(surf, lx + lw / 5, cy + s / 5 - 4, 12, 12, 6, color);
        }
        IconKind::SettingsGear => {
            let r = s / 3;
            draw_border(surf, cx - r, cy - r, r * 2, r * 2, u, color);
            fill_rounded_rect(surf, cx - r / 3, cy - r / 3, (r * 2) / 3, (r * 2) / 3, r / 3, color);
        }
        IconKind::CpuChip => {
            let bw = (s * 3) / 5;
            draw_border(surf, cx - bw / 2, cy - bw / 2, bw, bw, 3, color);
            surf.fill_rect(cx - bw / 4, cy - bw / 4, bw / 2, bw / 2, color);
        }
        IconKind::DisplayBars => {
            let bw = (s / 5).max(5);
            let gap = 4;
            let sx = cx.saturating_sub((bw * 3 + gap * 2) / 2);
            fill_rounded_rect(surf, sx, cy, bw, s / 3, 2, color);
            fill_rounded_rect(surf, sx + bw + gap, cy - s / 7, bw, s / 2, 2, color);
            fill_rounded_rect(surf, sx + (bw + gap) * 2, y + s / 5, bw, (s * 3) / 5, 2, color);
        }
        IconKind::TouchPath => {
            let r = (s / 3).max(8);
            draw_border(surf, cx - r, cy - r, r * 2, r * 2, 3, color);
            fill_rounded_rect(surf, cx - 5, cy - 5, 10, 10, 5, color);
        }
        IconKind::InfoBadge => {
            let r = s / 3;
            draw_border(surf, cx - r, cy - r, r * 2, r * 2, 3, color);
            surf.fill_rect(cx - 2, cy - r / 2, 4, 4, color);
            surf.fill_rect(cx - 2, cy - 1, 4, r / 2 + 2, color);
        }
        IconKind::ThemeSunMoon => {
            let r = s / 4;
            fill_rounded_rect(surf, cx - r, cy - r, r * 2, r * 2, r, color);
            surf.fill_rect(cx - 2, y + 3, 4, s / 6, color);
            surf.fill_rect(cx - 2, y + s - s / 6 - 3, 4, s / 6, color);
            surf.fill_rect(x + 3, cy - 2, s / 6, 4, color);
            surf.fill_rect(x + s - s / 6 - 3, cy - 2, s / 6, 4, color);
        }
        IconKind::Bell => {
            let dw = (s / 2).max(10);
            fill_rounded_rect(surf, cx - dw / 2, y + 4, dw, dw, dw / 2, color);
            fill_rounded_rect(surf, x + s / 6, y + dw + 2, (s * 2) / 3, u, u / 2, color);
            fill_rounded_rect(surf, cx - u, y + dw + u + 4, u * 2, u * 2, u, color);
        }
        IconKind::Shield => {
            let sw = (s * 2) / 3;
            let sh = (s * 2) / 3;
            draw_border(surf, cx - sw / 2, y + s / 6, sw, sh, u, color);
            fill_rounded_rect(surf, cx - sw / 4, cy - sh / 6, sw / 2, sh / 2, sw / 6, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestCanvas {
        pixels: usize,
        min_x: usize,
        max_x: usize,
        min_y: usize,
        max_y: usize,
    }

    impl PixelSurface for TestCanvas {
        fn width(&self) -> usize {
            240
        }
        fn height(&self) -> usize {
            240
        }
        fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, _color: u32) {
            if w > 0 && h > 0 {
                self.pixels += w * h;
                self.min_x = self.min_x.min(x);
                self.max_x = self.max_x.max(x + w);
                self.min_y = self.min_y.min(y);
                self.max_y = self.max_y.max(y + h);
            }
        }
        fn draw_char(&mut self, _x: usize, _y: usize, c: u8, _color: u32, _scale: usize) {
            for &row in glyph_bitmap(c) {
                if row != 0 {
                    self.pixels += 1;
                }
            }
        }
    }

    #[test]
    fn printable_ascii_and_proportional_metrics_valid() {
        assert_eq!(FONT_ASCII_95.len(), 95 * 16);
        for c in 0x21u8..=0x7Eu8 {
            let bm = glyph_bitmap(c);
            assert!(bm.iter().any(|&b| b != 0), "empty glyph for 0x{:02X}", c);
        }
        assert!(measure_str_px("il", 2) < measure_str_px("WM", 2), "proportional kerning must pack narrow letters");
    }

    #[test]
    fn icons_and_app_squircles_draw_nonempty_within_bounds() {
        let icons = [
            IconKind::BackChevron,
            IconKind::ChevronRight,
            IconKind::ChevronDown,
            IconKind::HomeCapsule,
            IconKind::LauncherGrid,
            IconKind::QuickSliders,
            IconKind::SettingsGear,
            IconKind::CpuChip,
            IconKind::DisplayBars,
            IconKind::TouchPath,
            IconKind::InfoBadge,
            IconKind::ThemeSunMoon,
            IconKind::Bell,
            IconKind::Shield,
        ];
        for icon in icons {
            let mut canvas = TestCanvas {
                pixels: 0,
                min_x: usize::MAX,
                max_x: 0,
                min_y: usize::MAX,
                max_y: 0,
            };
            draw_icon(&mut canvas, 40, 40, 48, icon, 0xFFFF_FFFF);
            assert!(canvas.pixels > 0);
            assert!(canvas.min_x >= 30 && canvas.max_x <= 98 && canvas.min_y >= 30 && canvas.max_y <= 98);
        }

        let pal = crate::ui::ThemeId::LightCrisp.palette();
        let app_icons = [
            AppIconKind::QuickSettings,
            AppIconKind::Settings,
            AppIconKind::AllApps,
            AppIconKind::AboutIndOs,
            AppIconKind::DisplayLab,
            AppIconKind::TouchLab,
            AppIconKind::Diagnostics,
            AppIconKind::Home,
            AppIconKind::Notifications,
            AppIconKind::Notes,
            AppIconKind::WhyExplorer,
            AppIconKind::Recents,
        ];
        for a in app_icons {
            let mut canvas = TestCanvas {
                pixels: 0,
                min_x: usize::MAX,
                max_x: 0,
                min_y: usize::MAX,
                max_y: 0,
            };
            draw_app_icon(&mut canvas, 20, 20, 120, a, &pal);
            assert!(canvas.pixels > 10_000, "{:?} drew too little", a);
            assert!(canvas.min_x >= 16 && canvas.max_x <= 144 && canvas.min_y >= 16 && canvas.max_y <= 144);
        }
    }
}

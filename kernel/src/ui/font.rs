//! Proportional Anti-Aliased Typography, Geometric Clock Numerals & App Icon Vector Engine (`UX-01`)
//!
//! - Eliminates blocky fixed-width DOS typography via proportional horizontal metrics (`glyph_metrics`)
//!   and write-only corner anti-aliasing (`mix_rgb`) with zero framebuffer reads.
//! - Provides smooth rounded-bar geometric Hero Clock numerals (`draw_hero_clock`) for Home.
//! - Provides harmonious rounded-squircle App Icons (`AppIconKind`, `draw_app_icon`) and geometric system icons.

use crate::ui::components::{
    draw_line_segment, draw_rounded_ring, fill_rounded_rect, mix_rgb, PixelSurface,
};
use crate::ui::font_data::{
    AaGlyphMeta, BODY_FONT_ALPHA, BODY_FONT_CELL_H, BODY_FONT_METRICS, HEAD_FONT_ALPHA,
    HEAD_FONT_CELL_H, HEAD_FONT_METRICS, HERO_CHAR_ORDER, HERO_FONT_ALPHA, HERO_FONT_METRICS,
};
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

static FONT_DEVANAGARI_12X16: &[(u32, [u16; 16])] = &[
    (0x0901, [0x1F0,0x0F0,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0902, [0x040,0x060,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0903, [0x000,0x000,0x000,0x000,0x000,0x060,0x000,0x000,0x060,0x060,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0904, [0x0C0,0x0F0,0x038,0x3BC,0x3D8,0x0D8,0x1D8,0x0F8,0x2D8,0x7D8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0905, [0x000,0x000,0x000,0x3BC,0x3D8,0x0D8,0x1D8,0x0F8,0x2D8,0x7D8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0906, [0x000,0x000,0x000,0x77F,0x5A6,0x1A4,0x3A4,0x1E4,0xDA4,0xF24,0x024,0x000,0x000,0x000,0x000,0x000]),
    (0x0907, [0x000,0x000,0x000,0x3FC,0x030,0x1F0,0x180,0x0F0,0x0F8,0x1F0,0x0E0,0x030,0x000,0x000,0x000,0x000]),
    (0x0908, [0x038,0x060,0x060,0x3FC,0x030,0x1F0,0x180,0x0F0,0x0F8,0x1F0,0x0E0,0x030,0x000,0x000,0x000,0x000]),
    (0x0909, [0x000,0x000,0x000,0x3F8,0x030,0x030,0x0F0,0x070,0x130,0x1F0,0x0E0,0x000,0x000,0x000,0x000,0x000]),
    (0x090A, [0x000,0x000,0x000,0x7FC,0x0E0,0x060,0x1F8,0x0FC,0x26C,0x7F8,0x1C0,0x000,0x000,0x000,0x000,0x000]),
    (0x090B, [0x000,0x000,0x000,0xFFF,0x068,0x7F8,0x7FC,0x0FC,0x1F8,0x77E,0x06E,0x000,0x000,0x000,0x000,0x000]),
    (0x090C, [0x000,0x000,0x000,0x7FE,0x010,0x1F8,0x3F8,0x36C,0x358,0x1B0,0x19E,0x01C,0x000,0x000,0x000,0x000]),
    (0x090D, [0x1F8,0x0F0,0x000,0x3FC,0x198,0x198,0x190,0x1B0,0x0E0,0x070,0x030,0x010,0x000,0x000,0x000,0x000]),
    (0x090E, [0x1C0,0x0F0,0x030,0x3FC,0x198,0x198,0x190,0x1B0,0x0E0,0x070,0x030,0x010,0x000,0x000,0x000,0x000]),
    (0x090F, [0x000,0x000,0x000,0x3FC,0x198,0x198,0x190,0x1B0,0x0E0,0x070,0x030,0x010,0x000,0x000,0x000,0x000]),
    (0x0910, [0x0E0,0x060,0x030,0x3FC,0x198,0x198,0x190,0x1B0,0x0E0,0x070,0x030,0x010,0x000,0x000,0x000,0x000]),
    (0x0911, [0x03E,0x03C,0x000,0x77F,0x5A6,0x1A4,0x3A4,0x1E4,0xDA4,0xF24,0x024,0x000,0x000,0x000,0x000,0x000]),
    (0x0912, [0x070,0x03C,0x00C,0x77F,0x5A6,0x1A4,0x3A4,0x1E4,0xDA4,0xF24,0x024,0x000,0x000,0x000,0x000,0x000]),
    (0x0913, [0x038,0x018,0x00C,0x77F,0x5A6,0x1A4,0x3A4,0x1E4,0xDA4,0xF24,0x024,0x000,0x000,0x000,0x000,0x000]),
    (0x0914, [0x07C,0x03C,0x01C,0x77F,0x5A6,0x1A4,0x3A4,0x1E4,0xDA4,0xF24,0x024,0x000,0x000,0x000,0x000,0x000]),
    (0x0915, [0x000,0x000,0x000,0x7FE,0x060,0x3FC,0x37C,0x264,0x3FC,0x1F8,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x0916, [0x000,0x000,0x000,0xFFE,0x19C,0x1FC,0x7EC,0x76C,0x33C,0x1FC,0x0EC,0x000,0x000,0x000,0x000,0x000]),
    (0x0917, [0x000,0x000,0x000,0x3FC,0x1B0,0x190,0x190,0x190,0x090,0x010,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x0918, [0x000,0x000,0x000,0x7FC,0x198,0x1D8,0x1D8,0x198,0x1F8,0x0F8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0919, [0x000,0x000,0x000,0x7FC,0x030,0x1F0,0x188,0x1F0,0x3F0,0x1F0,0x0E0,0x000,0x000,0x000,0x000,0x000]),
    (0x091A, [0x000,0x000,0x000,0x7FC,0x018,0x3F8,0x1D8,0x198,0x1F8,0x0F8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x091B, [0x000,0x000,0x000,0x7FC,0x310,0x338,0x1E8,0x1B8,0x318,0x1F0,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x091C, [0x000,0x000,0x000,0x7FE,0x008,0x278,0x6F8,0x368,0x3E8,0x1C8,0x008,0x000,0x000,0x000,0x000,0x000]),
    (0x091D, [0x000,0x000,0x000,0x7FE,0x06C,0x3EC,0x30C,0x3FC,0x3FC,0x3EC,0x3CC,0x0E0,0x000,0x000,0x000,0x000]),
    (0x091E, [0x000,0x000,0x000,0x7FE,0x008,0x1C8,0x078,0x278,0x3E8,0x1C8,0x008,0x000,0x000,0x000,0x000,0x000]),
    (0x091F, [0x000,0x000,0x000,0x3F8,0x030,0x0F0,0x1E0,0x180,0x180,0x0F8,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x0920, [0x000,0x000,0x000,0x3FC,0x020,0x0F0,0x1F8,0x118,0x198,0x1F0,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x0921, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x080,0x0F8,0x1F8,0x1F8,0x0F0,0x000,0x000,0x000,0x000,0x000]),
    (0x0922, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x1C0,0x1F0,0x1F8,0x0F0,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x0923, [0x000,0x000,0x000,0x7FE,0x36C,0x36C,0x36C,0x3CC,0x1CC,0x00C,0x00C,0x000,0x000,0x000,0x000,0x000]),
    (0x0924, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x1F0,0x110,0x190,0x190,0x090,0x000,0x000,0x000,0x000,0x000]),
    (0x0925, [0x000,0x000,0x000,0x1DC,0x358,0x1D8,0x3D8,0x338,0x3F8,0x1F8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0926, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x1C0,0x190,0x1B8,0x0F0,0x018,0x008,0x000,0x000,0x000,0x000]),
    (0x0927, [0x000,0x000,0x000,0x7BC,0x198,0x1D8,0x1D8,0x198,0x1F8,0x0F8,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0928, [0x000,0x000,0x000,0x3F8,0x030,0x030,0x1F0,0x1B0,0x030,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x0929, [0x000,0x000,0x000,0x3F8,0x030,0x030,0x1F0,0x1B0,0x030,0x130,0x1B0,0x000,0x000,0x000,0x000,0x000]),
    (0x092A, [0x000,0x000,0x000,0x3FC,0x190,0x190,0x1B0,0x1F0,0x0F0,0x010,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x092B, [0x000,0x000,0x000,0xFFE,0x260,0x27C,0x27C,0x3E4,0x1FC,0x078,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x092C, [0x000,0x000,0x000,0x3FC,0x050,0x1F0,0x1D0,0x1F0,0x1F0,0x0F0,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x092D, [0x000,0x000,0x000,0x3BC,0x198,0x198,0x1F8,0x1F8,0x198,0x018,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x092E, [0x000,0x000,0x000,0x3FC,0x198,0x190,0x1F0,0x1F0,0x190,0x010,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x092F, [0x000,0x000,0x000,0x3FC,0x0D8,0x0D8,0x198,0x198,0x1F8,0x058,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x0930, [0x000,0x000,0x000,0x1F8,0x020,0x020,0x1E0,0x0E0,0x0C0,0x060,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x0931, [0x000,0x000,0x000,0x1F8,0x030,0x020,0x1E0,0x0E0,0x0E0,0x160,0x130,0x000,0x000,0x000,0x000,0x000]),
    (0x0932, [0x000,0x000,0x000,0x7FE,0x008,0x1F8,0x3F8,0x368,0x348,0x188,0x188,0x000,0x000,0x000,0x000,0x000]),
    (0x0933, [0x000,0x000,0x000,0x7FE,0x010,0x1F8,0x3FC,0x26C,0x3EC,0x3F8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0934, [0x000,0x000,0x000,0x7FE,0x010,0x1F8,0x3FC,0x26C,0x3EC,0x3F8,0x040,0x040,0x000,0x000,0x000,0x000]),
    (0x0935, [0x000,0x000,0x000,0x3FC,0x010,0x0F0,0x190,0x1B0,0x1F0,0x0F0,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x0936, [0x000,0x000,0x000,0x1DE,0x378,0x378,0x3D8,0x7D8,0x318,0x1D8,0x0C8,0x000,0x000,0x000,0x000,0x000]),
    (0x0937, [0x000,0x000,0x000,0x3FC,0x1D0,0x1F0,0x1F0,0x1F0,0x0F0,0x010,0x010,0x000,0x000,0x000,0x000,0x000]),
    (0x0938, [0x000,0x000,0x000,0x7FC,0x0D8,0x0D8,0x3F8,0x3F8,0x198,0x198,0x0D8,0x000,0x000,0x000,0x000,0x000]),
    (0x0939, [0x000,0x000,0x000,0x3F8,0x030,0x1F0,0x180,0x0F0,0x1F0,0x190,0x0F0,0x070,0x000,0x000,0x000,0x000]),
    (0x093A, [0x000,0x060,0x060,0x040,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x093B, [0x000,0x060,0x060,0x0F0,0x060,0x060,0x060,0x060,0x060,0x060,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x093C, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x040,0x040,0x000,0x000,0x000]),
    (0x093D, [0x000,0x000,0x000,0x0F0,0x0C0,0x0C0,0x0F0,0x030,0x018,0x1F0,0x0E0,0x000,0x000,0x000,0x000,0x000]),
    (0x093E, [0x000,0x000,0x000,0x0F0,0x060,0x060,0x060,0x060,0x060,0x060,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x093F, [0x1F8,0x18C,0x184,0x7C0,0x180,0x100,0x100,0x100,0x100,0x100,0x100,0x000,0x000,0x000,0x000,0x000]),
    (0x0940, [0x1E0,0x360,0x130,0x078,0x030,0x030,0x030,0x030,0x030,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x0941, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x030,0x178,0x198,0x0F8,0x060,0x000]),
    (0x0942, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x0C0,0x1F0,0x1B0,0x1D8,0x000,0x000]),
    (0x0943, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x060,0x0C0,0x0F0,0x0F0,0x000,0x000]),
    (0x0944, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x0E0,0x0C0,0x0E0,0x0C0,0x0F0,0x000]),
    (0x0945, [0x1F0,0x0F0,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0946, [0x1C0,0x0F0,0x030,0x010,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0947, [0x0C0,0x060,0x030,0x010,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0948, [0x1F0,0x0F0,0x070,0x010,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0949, [0x1F8,0x0F0,0x000,0x0F0,0x060,0x060,0x060,0x060,0x060,0x060,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x094A, [0x180,0x1E0,0x070,0x078,0x030,0x030,0x030,0x030,0x030,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x094B, [0x180,0x0C0,0x060,0x0F8,0x030,0x020,0x020,0x020,0x020,0x020,0x020,0x000,0x000,0x000,0x000,0x000]),
    (0x094C, [0x3E0,0x1E0,0x070,0x078,0x030,0x030,0x030,0x030,0x030,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x094D, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x040,0x060,0x060,0x000,0x000]),
    (0x094E, [0x000,0x000,0x000,0x0E0,0x0C0,0x0C0,0x0C0,0x0C0,0x0C0,0x0C0,0x0C0,0x000,0x000,0x000,0x000,0x000]),
    (0x094F, [0x160,0x1E0,0x0F0,0x078,0x030,0x030,0x030,0x030,0x030,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x0950, [0x000,0x030,0x048,0x778,0x730,0x18E,0x30F,0x39B,0x1BB,0xFFE,0x704,0x000,0x000,0x000,0x000,0x000]),
    (0x0951, [0x040,0x040,0x040,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0952, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x1F8,0x000,0x000,0x000]),
    (0x0953, [0x0C0,0x060,0x020,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0954, [0x060,0x060,0x040,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0955, [0x0F0,0x0F0,0x0F0,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0956, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x1F0,0x000,0x000,0x000]),
    (0x0957, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x1F0,0x1F0,0x1F0,0x000]),
    (0x0958, [0x000,0x000,0x000,0x7FE,0x060,0x3FC,0x37C,0x264,0x3FC,0x1F8,0x360,0x000,0x000,0x000,0x000,0x000]),
    (0x0959, [0x000,0x000,0x000,0xFFE,0x19C,0x1FC,0x7EC,0x76C,0x33C,0x1FC,0x2EC,0x200,0x000,0x000,0x000,0x000]),
    (0x095A, [0x000,0x000,0x000,0x3FC,0x1B0,0x190,0x190,0x190,0x090,0x090,0x190,0x000,0x000,0x000,0x000,0x000]),
    (0x095B, [0x000,0x000,0x000,0x7FE,0x008,0x278,0x6F8,0x368,0x3E8,0x1C8,0x308,0x000,0x000,0x000,0x000,0x000]),
    (0x095C, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x080,0x0F8,0x1F8,0x1F8,0x0F0,0x020,0x020,0x000,0x000,0x000]),
    (0x095D, [0x000,0x000,0x000,0x3FC,0x030,0x0F0,0x1C0,0x1F0,0x1F8,0x0F0,0x060,0x060,0x000,0x000,0x000,0x000]),
    (0x095E, [0x000,0x000,0x000,0xFFE,0x260,0x27C,0x27C,0x3E4,0x1FC,0x278,0x360,0x000,0x000,0x000,0x000,0x000]),
    (0x095F, [0x000,0x000,0x000,0x3FC,0x0D8,0x0D8,0x198,0x198,0x1F8,0x058,0x198,0x000,0x000,0x000,0x000,0x000]),
    (0x0960, [0x000,0x000,0x000,0xFFF,0x068,0x7F8,0x7F8,0x0FC,0x1FC,0x77C,0x06E,0x00C,0x000,0x000,0x000,0x000]),
    (0x0961, [0x000,0x000,0x000,0x7FE,0x030,0x1F0,0x3F8,0x258,0x370,0x3BC,0x198,0x01E,0x000,0x000,0x000,0x000]),
    (0x0962, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x1F0,0x3F0,0x3D8,0x330,0x138]),
    (0x0963, [0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x1E0,0x3F0,0x2F0,0x338,0x338]),
    (0x0964, [0x000,0x000,0x000,0x060,0x060,0x060,0x060,0x060,0x060,0x060,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x0965, [0x000,0x000,0x000,0x190,0x190,0x190,0x190,0x190,0x190,0x190,0x190,0x000,0x000,0x000,0x000,0x000]),
    (0x0966, [0x000,0x000,0x000,0x000,0x060,0x0F0,0x1B0,0x0F0,0x0F0,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0967, [0x000,0x000,0x000,0x0F0,0x0F0,0x0F0,0x070,0x0E0,0x0E0,0x060,0x030,0x000,0x000,0x000,0x000,0x000]),
    (0x0968, [0x000,0x000,0x000,0x0F0,0x030,0x010,0x0F0,0x0E0,0x060,0x060,0x020,0x000,0x000,0x000,0x000,0x000]),
    (0x0969, [0x000,0x000,0x000,0x0F0,0x0B0,0x070,0x070,0x030,0x1F0,0x0E0,0x070,0x020,0x000,0x000,0x000,0x000]),
    (0x096A, [0x000,0x000,0x000,0x190,0x190,0x1F0,0x0E0,0x0F0,0x1B0,0x0F0,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x096B, [0x000,0x000,0x000,0x080,0x180,0x1A0,0x130,0x1F0,0x0F0,0x018,0x018,0x000,0x000,0x000,0x000,0x000]),
    (0x096C, [0x000,0x000,0x000,0x1E0,0x180,0x1C0,0x1E0,0x1A0,0x1B0,0x1F0,0x010,0x018,0x000,0x000,0x000,0x000]),
    (0x096D, [0x000,0x000,0x000,0x100,0x130,0x178,0x168,0x1F8,0x198,0x0F8,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x096E, [0x000,0x000,0x000,0x030,0x060,0x0C0,0x0C0,0x180,0x190,0x0F0,0x060,0x000,0x000,0x000,0x000,0x000]),
    (0x096F, [0x000,0x000,0x000,0x0F0,0x0F0,0x0F0,0x0F0,0x060,0x070,0x030,0x030,0x000,0x000,0x000,0x000,0x000]),
]; // 111 glyphs

static FONT_TAMIL_12X16: &[(u32, [u16; 16])] = &[
    (0x0B82, [0x000,0x060,0x040,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B83, [0x000,0x000,0x000,0x000,0x0E0,0x0E0,0x0E0,0x3B8,0x3F8,0x3B8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B85, [0x000,0x000,0x000,0x000,0x0F6,0x1FE,0x0FE,0x7FE,0x61E,0x7F6,0x3E6,0x000,0x000,0x000,0x000,0x000]),
    (0x0B86, [0x000,0x000,0x000,0x000,0x1E8,0x3F8,0x1B8,0xFFC,0xC3E,0xFEF,0x3FA,0x07E,0x07C,0x010,0x000,0x000]),
    (0x0B87, [0x0F8,0x1FC,0x306,0x3F6,0x2FA,0x2FA,0x35A,0x3FA,0x7FE,0x4EE,0x7F8,0x000,0x000,0x000,0x000,0x000]),
    (0x0B88, [0x000,0x000,0x000,0x000,0x3F8,0x320,0x320,0x3F8,0x320,0x320,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B89, [0x000,0x000,0x000,0x000,0x780,0xF80,0x7C0,0x780,0xF00,0x7FE,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B8A, [0x000,0x000,0x000,0x200,0xF3E,0xFFE,0xFFE,0x77E,0xE7E,0xFFF,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B8E, [0x000,0x000,0x000,0x000,0x0F8,0x198,0x390,0x3D0,0x3D0,0x190,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B8F, [0x000,0x000,0x000,0x000,0x0F8,0x198,0x390,0x3D0,0x3D0,0x190,0x030,0x060,0x000,0x000,0x000,0x000]),
    (0x0B90, [0x000,0x000,0x000,0x000,0x3B8,0x3FC,0x7EC,0x3FC,0x3FC,0x66C,0x2EC,0x3F8,0x000,0x000,0x000,0x000]),
    (0x0B92, [0x000,0x000,0x000,0x000,0x1F8,0x31C,0x3BC,0x2AC,0x3BC,0x138,0x1B8,0x1B0,0x0E0,0x000,0x000,0x000]),
    (0x0B93, [0x000,0x000,0x000,0x000,0x1F8,0x31C,0x3BC,0x2AC,0x3BC,0x1B8,0x1F8,0x1F0,0x0E0,0x000,0x000,0x000]),
    (0x0B94, [0x000,0x000,0x000,0x300,0x7BF,0xCAA,0xFFA,0xFFA,0xFBA,0x1BA,0x580,0x500,0x700,0x000,0x000,0x000]),
    (0x0B95, [0x000,0x000,0x000,0x000,0x0F8,0x0A0,0x1F8,0x33C,0x36C,0x1F8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B99, [0x000,0x000,0x000,0x000,0x7F4,0x6C6,0x6F6,0x6DE,0x6F6,0x6FC,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B9A, [0x000,0x000,0x000,0x000,0x0F8,0x0B0,0x1F8,0x330,0x320,0x1E0,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0B9C, [0x000,0x000,0x000,0x000,0x1F8,0x3FC,0x3EC,0x3FC,0x3F8,0x23C,0x37C,0x3DC,0x000,0x000,0x000,0x000]),
    (0x0B9E, [0x000,0x000,0x000,0x000,0x0FC,0x7D8,0xF9C,0xFDE,0xFD2,0x596,0x606,0x3FC,0x0F0,0x000,0x000,0x000]),
    (0x0B9F, [0x000,0x000,0x000,0x000,0x200,0x200,0x200,0x200,0x200,0x3FC,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BA3, [0x000,0x000,0x000,0x000,0x7FE,0xDFE,0xFFE,0xF6E,0xFFE,0x7FE,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BA4, [0x000,0x000,0x000,0x000,0x0F8,0x0B0,0x1F8,0x33C,0x32C,0x1EC,0x1F8,0x3E0,0x300,0x000,0x000,0x000]),
    (0x0BA8, [0x000,0x000,0x000,0x000,0x1F8,0x360,0x378,0x37C,0x36C,0x378,0x1F8,0x3E0,0x200,0x000,0x000,0x000]),
    (0x0BA9, [0x000,0x000,0x000,0x000,0x3FE,0x77C,0x7F4,0x7D4,0x7F4,0x774,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BAA, [0x000,0x000,0x000,0x000,0x308,0x308,0x308,0x308,0x308,0x3F8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BAE, [0x000,0x000,0x000,0x000,0x370,0x378,0x348,0x348,0x358,0x3F8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BAF, [0x000,0x000,0x000,0x000,0x248,0x248,0x248,0x248,0x3C8,0x3F8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB0, [0x000,0x000,0x000,0x000,0x1F0,0x1A0,0x1A0,0x1A0,0x1A0,0x1A0,0x060,0x0C0,0x000,0x000,0x000,0x000]),
    (0x0BB1, [0x000,0x000,0x000,0x000,0x1F8,0x1F8,0x16C,0x16C,0x16C,0x178,0x1F0,0x3E0,0x300,0x000,0x000,0x000]),
    (0x0BB2, [0x000,0x000,0x000,0x000,0x1D8,0x36C,0x76C,0x7EC,0x3EC,0x3B8,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB3, [0x000,0x000,0x000,0x000,0x3FE,0x7EC,0x768,0x7E8,0x7E8,0x368,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB4, [0x000,0x000,0x000,0x000,0x370,0x378,0x348,0x348,0x358,0x3F8,0x070,0x3F0,0x1C0,0x000,0x000,0x000]),
    (0x0BB5, [0x000,0x000,0x000,0x000,0x1E4,0x3E4,0x3B4,0x3F4,0x3F4,0x1FC,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB6, [0x000,0x000,0x000,0x000,0x6FE,0x6F6,0x696,0x696,0x696,0x39C,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB7, [0x000,0x000,0x000,0x000,0x39C,0x6DC,0x774,0x774,0x7DC,0x7FE,0x004,0x004,0x000,0x000,0x000,0x000]),
    (0x0BB8, [0x000,0x000,0x000,0x000,0x3F6,0x6F6,0xED3,0xFD3,0x7DA,0x7CE,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BB9, [0x000,0x000,0x000,0x204,0x73E,0xDBA,0xEEB,0xFEB,0xFEB,0x7EA,0x7FE,0xFF8,0xC00,0x000,0x000,0x000]),
    (0x0BBE, [0x000,0x000,0x000,0x000,0x1F0,0x1A0,0x1A0,0x1A0,0x1A0,0x1A0,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BBF, [0x060,0x0F0,0x190,0x190,0x0D8,0x018,0x018,0x018,0x018,0x018,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC0, [0x060,0x0F0,0x0F0,0x0C0,0x0E0,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC1, [0x000,0x000,0x000,0x000,0x1F8,0x078,0x070,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC2, [0x000,0x000,0x0F8,0x0D8,0x3F8,0x0F8,0x0F8,0x070,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC6, [0x000,0x1F8,0x198,0x30C,0x20C,0x20C,0x2EC,0x3BC,0x3AC,0x1EC,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC7, [0x000,0x0F8,0x1F8,0x168,0x378,0x330,0x338,0x168,0x1F8,0x0F0,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BC8, [0x000,0x000,0x000,0x000,0x3FC,0x77E,0x7F6,0x7D6,0x7F6,0x77C,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BCA, [0x000,0x700,0x580,0x880,0x8FF,0xACE,0xF8E,0xDCE,0xFDE,0x6BE,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BCB, [0x000,0x700,0x700,0xF00,0xB7F,0x81A,0xB8A,0xF8A,0x7DA,0x77A,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BCC, [0x000,0x600,0xD00,0x900,0x9FF,0x9B6,0xF3E,0xFBE,0xFBE,0x75E,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BCD, [0x000,0x060,0x040,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000,0x000]),
    (0x0BD0, [0x000,0x000,0x000,0x1F8,0x3FC,0x60C,0x77C,0x7FC,0x3FC,0x09C,0x1F0,0x1F0,0x0E0,0x000,0x000,0x000]),
]; // 50 glyphs

#[inline]
pub fn indic_glyph_bitmap(c: char) -> Option<&'static [u16; 16]> {
    let cp = c as u32;
    let table: &[(u32, [u16; 16])] = if (0x0900..=0x097F).contains(&cp) {
        FONT_DEVANAGARI_12X16
    } else if (0x0B80..=0x0BFF).contains(&cp) {
        FONT_TAMIL_12X16
    } else {
        return None;
    };
    table
        .binary_search_by_key(&cp, |&(k, _)| k)
        .ok()
        .map(|idx| &table[idx].1)
}

/// Computes `(left_trim_cols, ink_width_cols)` for a 12x16 Indic bitmap glyph.
#[inline]
pub fn indic_glyph_bounds(bm: &[u16; 16]) -> (usize, usize) {
    let mut or_mask = 0u16;
    for &row in bm {
        or_mask |= row & 0x0FFF;
    }
    if or_mask == 0 {
        return (0, 3);
    }
    let lz_16 = or_mask.leading_zeros() as usize;
    let left_trim = lz_16.saturating_sub(4);
    let right_trim = (or_mask.trailing_zeros() as usize).min(12);
    let ink_w = 12usize.saturating_sub(left_trim + right_trim).max(1);
    (left_trim, ink_w)
}

#[inline]
const fn is_indic_combining_overlay(c: char) -> bool {
    matches!(
        c,
        '\u{0901}'..='\u{0902}'
            | '\u{093C}'
            | '\u{0941}'..='\u{0948}'
            | '\u{094D}'
            | '\u{0951}'..='\u{0957}'
            | '\u{0962}'..='\u{0963}'
            | '\u{0B82}'
            | '\u{0BC0}'
            | '\u{0BCD}'
    )
}

#[inline]
const fn is_indic_prebase_matra(c: char) -> bool {
    matches!(c, '\u{093F}' | '\u{0BC6}'..='\u{0BC8}')
}

#[inline]
const fn is_indic_virama(c: char) -> bool {
    matches!(c, '\u{094D}' | '\u{0BCD}')
}

fn push_visual_char(out: &mut [char; 96], len: &mut usize, c: char) {
    if *len >= out.len() {
        return;
    }
    if is_indic_prebase_matra(c) && *len > 0 {
        // Reorder prebase vowel signs (Devanagari ि, Tamil ெ/ே/ை) before the cluster head.
        let mut insert_at = *len;
        loop {
            if insert_at == 0 {
                break;
            }
            insert_at -= 1;
            if out[insert_at] == '\u{093C}' && insert_at > 0 {
                insert_at -= 1;
            }
            if insert_at >= 2 && is_indic_virama(out[insert_at - 1]) {
                insert_at -= 1;
                continue;
            }
            break;
        }
        let mut idx = *len;
        while idx > insert_at {
            out[idx] = out[idx - 1];
            idx -= 1;
        }
        out[insert_at] = c;
        *len += 1;
    } else {
        out[*len] = c;
        *len += 1;
    }
}

fn shape_indic_segment(seg: &str, out: &mut [char; 96]) -> usize {
    let mut len = 0usize;
    for c in seg.chars() {
        if len >= out.len() {
            break;
        }
        match c {
            // Split two-part Tamil vowel signs around the preceding base glyph.
            '\u{0BCA}' => {
                push_visual_char(out, &mut len, '\u{0BC6}');
                push_visual_char(out, &mut len, '\u{0BBE}');
            }
            '\u{0BCB}' => {
                push_visual_char(out, &mut len, '\u{0BC7}');
                push_visual_char(out, &mut len, '\u{0BBE}');
            }
            '\u{0BCC}' => {
                push_visual_char(out, &mut len, '\u{0BC6}');
                push_visual_char(out, &mut len, '\u{0BB3}');
            }
            _ => push_visual_char(out, &mut len, c),
        }
    }
    len
}

fn draw_indic_glyph_12x16_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    bm: &[u16; 16],
    left_trim: usize,
    ink_w: usize,
    fg: u32,
    aa_half: Option<u32>,
    scale: usize,
) {
    let aa_edge = scale / 2;
    let end_col = left_trim + ink_w;
    for row in 0..GLYPH_H {
        let bits = bm[row];
        let prev_row = if row > 0 { bm[row - 1] } else { 0 };
        let next_row = if row + 1 < GLYPH_H { bm[row + 1] } else { 0 };
        if bits == 0 && ((prev_row == 0 && next_row == 0) || aa_half.is_none()) {
            continue;
        }
        let mut col = left_trim;
        while col < end_col {
            let mask = 0x0800u16 >> col;
            let px = x + (col - left_trim) * scale;
            let py = y + row * scale;
            if (bits & mask) != 0 {
                let run_start = col;
                while col < end_col && (bits & (0x0800u16 >> col)) != 0 {
                    col += 1;
                }
                surf.fill_rect(px, py, (col - run_start) * scale, scale, fg);
            } else {
                if let Some(blend_col) = aa_half {
                    if aa_edge >= 1 && scale >= 2 {
                        let up = (prev_row & mask) != 0;
                        let dn = (next_row & mask) != 0;
                        let lt = col > 0 && (bits & (mask << 1)) != 0;
                        let rt = col + 1 < 12 && (bits & (mask >> 1)) != 0;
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
}

/// Renders UTF-8 mixed ASCII and Indic (Devanagari/Tamil) text with zero heap allocation.
pub fn draw_unicode_str_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    text: &str,
    fg: u32,
    bg_hint: Option<u32>,
    scale: usize,
) {
    let max_w = surf.width();
    let aa_half = bg_hint.map(|bg| mix_rgb(fg, bg, 128));
    let mut cx = x;
    let mut prev_x = x;
    let mut prev_w = 0usize;
    let mut has_prev_base = false;
    let mut overlay_count = 0u8;
    let mut buf = ['\0'; 96];

    for word in text.split_inclusive(|ch: char| ch.is_ascii()) {
        let len = shape_indic_segment(word, &mut buf);
        for &ch in &buf[..len] {
            if cx >= max_w {
                return;
            }
            if ch.is_ascii() {
                let adv = draw_prop_char_aa(surf, cx, y, ch as u8, fg, bg_hint, scale);
                has_prev_base = false;
                overlay_count = 0;
                cx = cx.saturating_add(adv);
            } else if let Some(bm) = indic_glyph_bitmap(ch) {
                let (left_trim, ink_w) = indic_glyph_bounds(bm);
                let gw = ink_w * scale;
                if is_indic_combining_overlay(ch) && has_prev_base {
                    let mut ox = prev_x.saturating_add(prev_w.saturating_sub(gw) / 2);
                    // Avoid colliding stacked top marks (e.g., vowel sign + anusvara) on the same column.
                    if overlay_count > 0 && prev_w > gw {
                        ox = ox
                            .saturating_add((overlay_count as usize) * 3 * scale.max(1))
                            .min(prev_x.saturating_add(prev_w.saturating_sub(gw)));
                    }
                    overlay_count = overlay_count.saturating_add(1);
                    draw_indic_glyph_12x16_aa(surf, ox, y, bm, left_trim, ink_w, fg, aa_half, scale);
                } else {
                    draw_indic_glyph_12x16_aa(surf, cx, y, bm, left_trim, ink_w, fg, aa_half, scale);
                    prev_x = cx;
                    prev_w = gw;
                    has_prev_base = true;
                    overlay_count = 0;
                    cx = cx.saturating_add(gw + scale.max(1));
                }
            } else {
                let adv = draw_prop_char_aa(surf, cx, y, b'?', fg, bg_hint, scale);
                has_prev_base = false;
                overlay_count = 0;
                cx = cx.saturating_add(adv);
            }
        }
    }
}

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
fn body_glyph_meta(c: u8) -> AaGlyphMeta {
    let idx = if (0x20..=0x7E).contains(&c) {
        (c - 0x20) as usize
    } else {
        0
    };
    BODY_FONT_METRICS[idx]
}

#[inline]
fn head_glyph_meta(c: u8) -> AaGlyphMeta {
    let idx = if (0x20..=0x7E).contains(&c) {
        (c - 0x20) as usize
    } else {
        0
    };
    HEAD_FONT_METRICS[idx]
}

#[inline]
fn hero_glyph_meta(c: u8) -> Option<AaGlyphMeta> {
    let mut i = 0usize;
    while i < HERO_CHAR_ORDER.len() {
        if HERO_CHAR_ORDER[i] == c {
            return Some(HERO_FONT_METRICS[i]);
        }
        i += 1;
    }
    None
}

#[inline]
fn sample_nibble(alpha_table: &[u8], m: AaGlyphMeta, gx: usize, gy: usize) -> u32 {
    if gx >= m.w as usize || gy >= m.h as usize {
        return 0;
    }
    let idx = gy * (m.w as usize) + gx;
    let byte = alpha_table[(m.offset as usize) + (idx >> 1)];
    let nib = if (idx & 1) == 0 { byte >> 4 } else { byte & 0xF };
    (nib as u32 * 255) / 15
}

/// Bilinearly samples a 4-bpp packed glyph alpha map at fixed-point `[0..w] << 8`.
#[inline]
fn sample_nibble_bilinear(alpha_table: &[u8], m: AaGlyphMeta, fx_256: usize, fy_256: usize) -> u32 {
    let w = m.w as usize;
    let h = m.h as usize;
    if w == 0 || h == 0 {
        return 0;
    }
    let x0 = (fx_256 >> 8).min(w - 1);
    let y0 = (fy_256 >> 8).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx_256 & 0xFF;
    let ty = fy_256 & 0xFF;
    let itx = 256 - tx;
    let ity = 256 - ty;

    let a00 = sample_nibble(alpha_table, m, x0, y0);
    let a10 = sample_nibble(alpha_table, m, x1, y0);
    let a01 = sample_nibble(alpha_table, m, x0, y1);
    let a11 = sample_nibble(alpha_table, m, x1, y1);

    let top = (a00 * itx as u32 + a10 * tx as u32) >> 8;
    let bot = (a01 * itx as u32 + a11 * tx as u32) >> 8;
    (top * ity as u32 + bot * ty as u32) >> 8
}

#[inline]
pub fn prop_char_advance_px(c: u8, scale: usize) -> usize {
    if scale <= 1 {
        let (_, ink_w) = glyph_bounds(c);
        return ink_w + if c == b' ' { 2 } else { 2 };
    }
    if scale == 2 {
        return body_glyph_meta(c).advance as usize;
    }
    let m = head_glyph_meta(c);
    if scale == 3 {
        return m.advance as usize;
    }
    ((m.advance as usize) * scale + 1) / 3
}

#[inline]
pub const fn prop_cell_height_px(scale: usize) -> usize {
    if scale <= 1 {
        GLYPH_H
    } else if scale == 2 {
        BODY_FONT_CELL_H
    } else if scale == 3 {
        HEAD_FONT_CELL_H
    } else {
        (HEAD_FONT_CELL_H * scale + 1) / 3
    }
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
    if text.is_ascii() {
        let mut total = 0usize;
        for &b in text.as_bytes() {
            total = total.saturating_add(prop_char_advance_px(b, scale));
        }
        return total;
    }
    let mut total = 0usize;
    let mut pending_gap = 0usize;
    let mut has_prev_base = false;
    let mut buf = ['\0'; 96];
    for word in text.split_inclusive(|ch: char| ch.is_ascii()) {
        let len = shape_indic_segment(word, &mut buf);
        for &ch in &buf[..len] {
            if ch.is_ascii() {
                total = total.saturating_add(pending_gap + prop_char_advance_px(ch as u8, scale));
                pending_gap = 0;
                has_prev_base = false;
            } else if let Some(bm) = indic_glyph_bitmap(ch) {
                if is_indic_combining_overlay(ch) && has_prev_base {
                    continue;
                }
                let (_, ink_w) = indic_glyph_bounds(bm);
                total = total.saturating_add(pending_gap + ink_w * scale);
                pending_gap = scale.max(1);
                has_prev_base = true;
            } else {
                total = total.saturating_add(pending_gap + prop_char_advance_px(b'?', scale));
                pending_gap = 0;
                has_prev_base = false;
            }
        }
    }
    total
}

fn draw_4bpp_glyph<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    m: AaGlyphMeta,
    alpha_table: &[u8],
    scale_num: usize,
    scale_den: usize,
    fg: u32,
    bg_hint: Option<u32>,
) {
    let gw_src = m.w as usize;
    let gh_src = m.h as usize;
    if gw_src == 0 || gh_src == 0 || scale_num == 0 || scale_den == 0 {
        return;
    }

    let ox = x + (m.x_off as usize * scale_num) / scale_den;
    let oy = y + (m.y_off as usize * scale_num) / scale_den;
    let sw = surf.width();
    let sh = surf.height();
    if ox >= sw || oy >= sh {
        return;
    }
    let clip = surf.clip_rect();

    if scale_num == scale_den {
        let draw_w = gw_src.min(sw - ox);
        let draw_h = gh_src.min(sh - oy);
        if !super::components::clip_overlaps(clip, ox, oy, draw_w, draw_h) {
            return;
        }
        let (r0, r1) = super::components::clip_y_range(clip, oy, draw_h);
        if let Some(bg) = bg_hint {
            let mut row_buf = [bg; 128];
            let safe_w = draw_w.min(row_buf.len());
            for row in r0..r1 {
                for col in 0..safe_w {
                    let a = sample_nibble(alpha_table, m, col, row);
                    row_buf[col] = if a >= 253 {
                        fg
                    } else if a <= 4 {
                        bg
                    } else {
                        mix_rgb(fg, bg, a)
                    };
                }
                surf.blit_row(ox, oy + row, &row_buf[..safe_w]);
            }
        } else {
            for row in r0..r1 {
                let mut col = 0usize;
                while col < draw_w {
                    if sample_nibble(alpha_table, m, col, row) >= 120 {
                        let rs = col;
                        col += 1;
                        while col < draw_w && sample_nibble(alpha_table, m, col, row) >= 120 {
                            col += 1;
                        }
                        surf.fill_rect(ox + rs, oy + row, col - rs, 1, fg);
                    } else {
                        col += 1;
                    }
                }
            }
        }
        return;
    }

    let out_w = ((gw_src * scale_num + scale_den - 1) / scale_den).min(sw - ox).min(128);
    let out_h = ((gh_src * scale_num + scale_den - 1) / scale_den).min(sh - oy);
    if out_w == 0 || out_h == 0 || !super::components::clip_overlaps(clip, ox, oy, out_w, out_h) {
        return;
    }
    let (r0, r1) = super::components::clip_y_range(clip, oy, out_h);

    if let Some(bg) = bg_hint {
        let mut row_buf = [bg; 128];
        for row in r0..r1 {
            let fy_256 = (row * scale_den * 256) / scale_num;
            for col in 0..out_w {
                let fx_256 = (col * scale_den * 256) / scale_num;
                let a = sample_nibble_bilinear(alpha_table, m, fx_256, fy_256);
                row_buf[col] = if a >= 250 {
                    fg
                } else if a <= 6 {
                    bg
                } else {
                    mix_rgb(fg, bg, a)
                };
            }
            surf.blit_row(ox, oy + row, &row_buf[..out_w]);
        }
    } else {
        for row in r0..r1 {
            let fy_256 = (row * scale_den * 256) / scale_num;
            let mut col = 0usize;
            while col < out_w {
                let fx_256 = (col * scale_den * 256) / scale_num;
                if sample_nibble_bilinear(alpha_table, m, fx_256, fy_256) >= 120 {
                    let rs = col;
                    col += 1;
                    while col < out_w
                        && sample_nibble_bilinear(
                            alpha_table,
                            m,
                            (col * scale_den * 256) / scale_num,
                            fy_256,
                        ) >= 120
                    {
                        col += 1;
                    }
                    surf.fill_rect(ox + rs, oy + row, col - rs, 1, fg);
                } else {
                    col += 1;
                }
            }
        }
    }
}

/// Renders one smooth 4-bpp geometric proportional character using write-only span blending.
pub fn draw_prop_char_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    c: u8,
    fg: u32,
    bg_hint: Option<u32>,
    scale: usize,
) -> usize {
    if scale <= 1 {
        let (left_trim, ink_w) = glyph_bounds(c);
        if c == b' ' {
            return 5;
        }
        let bm = glyph_bitmap(c);
        for row in 0..GLYPH_H {
            let byte = bm[row];
            if byte == 0 {
                continue;
            }
            let mut col = left_trim;
            let end_col = left_trim + ink_w;
            while col < end_col {
                if (byte & (0x80u8 >> col)) != 0 {
                    let rs = col;
                    while col < end_col && (byte & (0x80u8 >> col)) != 0 {
                        col += 1;
                    }
                    surf.fill_rect(x + (rs - left_trim), y + row, col - rs, 1, fg);
                } else {
                    col += 1;
                }
            }
        }
        return ink_w + 2;
    }

    if scale == 2 {
        let m = body_glyph_meta(c);
        draw_4bpp_glyph(surf, x, y, m, &BODY_FONT_ALPHA, 1, 1, fg, bg_hint);
        return m.advance as usize;
    }

    let m = head_glyph_meta(c);
    if scale == 3 {
        draw_4bpp_glyph(surf, x, y, m, &HEAD_FONT_ALPHA, 1, 1, fg, bg_hint);
        return m.advance as usize;
    }

    draw_4bpp_glyph(surf, x, y, m, &HEAD_FONT_ALPHA, scale, 3, fg, bg_hint);
    ((m.advance as usize) * scale + 1) / 3
}

#[inline]
pub fn measure_hero_digits_with_h(digits_text: &str, dh: usize) -> usize {
    let mut total = 0usize;
    for &b in digits_text.as_bytes() {
        if let Some(m) = hero_glyph_meta(b) {
            total += ((m.advance as usize) * dh + 37) / 74;
        } else {
            total += prop_char_advance_px(b, (dh / 24).max(3));
        }
    }
    total
}

/// Measures width of geometric numerals rendered by `draw_hero_digits`.
pub fn measure_hero_digits_px(digits_text: &str, dw: usize, gap: usize, colon_w: usize) -> usize {
    let _ = (dw, gap, colon_w);
    measure_hero_digits_with_h(digits_text, 132)
}

/// Renders crisp circular 4-bpp geometric numerals left-aligned at `(x, y)` scaled smoothly to height `dh`
/// with optional `bg_hint` write-only scanline AA blending (`surf.blit_row`).
pub fn draw_hero_digits_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    dh: usize,
    _dw: usize,
    _thick: usize,
    _gap: usize,
    digits_text: &str,
    fg: u32,
    colon_color: u32,
    bg_hint: Option<u32>,
) -> usize {
    let mut cur_x = x;
    let sw = surf.width();
    let sh = surf.height();
    let top_trim = (14 * dh) / 74;

    for &b in digits_text.as_bytes() {
        let Some(m) = hero_glyph_meta(b) else {
            let adv = prop_char_advance_px(b, (dh / 24).max(3));
            cur_x += adv;
            continue;
        };
        let col = if b == b':' { colon_color } else { fg };
        let gw_src = m.w as usize;
        let gh_src = m.h as usize;
        let out_w = (gw_src * dh + 37) / 74;
        let out_h = (gh_src * dh + 37) / 74;
        let adv = ((m.advance as usize) * dh + 37) / 74;
        let ox = cur_x + ((m.x_off as usize) * dh + 37) / 74;
        let oy = if b == b':' {
            // Optically center colon vertically inside hero digit cap height
            y + dh.saturating_sub(out_h) / 2
        } else {
            let raw_oy = y + ((m.y_off as usize) * dh + 37) / 74;
            raw_oy.saturating_sub(top_trim)
        };

        let clip = surf.clip_rect();
        if out_w > 0 && out_h > 0 && ox < sw && oy < sh {
            let cw = out_w.min(sw - ox).min(192);
            let ch = out_h.min(sh - oy);
            if super::components::clip_overlaps(clip, ox, oy, cw, ch) {
                let (r0, r1) = super::components::clip_y_range(clip, oy, ch);
                if let Some(bg) = bg_hint {
                    let mut row_buf = [bg; 192];
                    for r in r0..r1 {
                        let fy_256 = (r * 74 * 256) / dh.max(1);
                        let mut any = false;
                        for ci in 0..cw {
                            let fx_256 = (ci * 74 * 256) / dh.max(1);
                            let a = sample_nibble_bilinear(&HERO_FONT_ALPHA, m, fx_256, fy_256);
                            if a <= 6 {
                                row_buf[ci] = bg;
                            } else {
                                any = true;
                                row_buf[ci] = if a >= 250 { col } else { mix_rgb(col, bg, a) };
                            }
                        }
                        if any {
                            surf.blit_row(ox, oy + r, &row_buf[..cw]);
                        }
                    }
                } else {
                    for r in r0..r1 {
                        let fy_256 = (r * 74 * 256) / dh.max(1);
                        let mut c_idx = 0usize;
                        while c_idx < cw {
                            let fx_256 = (c_idx * 74 * 256) / dh.max(1);
                            let a = sample_nibble_bilinear(&HERO_FONT_ALPHA, m, fx_256, fy_256);
                            if a >= 140 {
                                let rs = c_idx;
                                c_idx += 1;
                                while c_idx < cw
                                    && sample_nibble_bilinear(
                                        &HERO_FONT_ALPHA,
                                        m,
                                        (c_idx * 74 * 256) / dh.max(1),
                                        fy_256,
                                    ) >= 140
                                {
                                    c_idx += 1;
                                }
                                surf.fill_rect(ox + rs, oy + r, c_idx - rs, 1, col);
                            } else {
                                c_idx += 1;
                            }
                        }
                    }
                }
            }
        }
        cur_x += adv;
    }
    cur_x.saturating_sub(x)
}

/// Renders crisp circular 4-bpp geometric numerals left-aligned at `(x, y)` scaled smoothly to height `dh`.
pub fn draw_hero_digits<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    dh: usize,
    dw: usize,
    thick: usize,
    gap: usize,
    digits_text: &str,
    fg: u32,
    colon_color: u32,
) -> usize {
    draw_hero_digits_aa(surf, x, y, dh, dw, thick, gap, digits_text, fg, colon_color, None)
}

/// Renders crisp centered large circular geometric clock numerals (`MM:SS` or `HH:MM:SS`) with AA blending.
pub fn draw_hero_clock<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    y: usize,
    digits_text: &str,
    fg: u32,
    colon_color: u32,
) {
    let dh = 132usize;
    let total_w = measure_hero_digits_with_h(digits_text, dh);
    let start_x = cx.saturating_sub(total_w / 2);
    let _ = draw_hero_digits(surf, start_x, y, dh, 72, 18, 20, digits_text, fg, colon_color);
}

/// Renders crisp centered large circular geometric clock numerals blended cleanly onto `bg`.
pub fn draw_hero_clock_aa<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    y: usize,
    digits_text: &str,
    fg: u32,
    colon_color: u32,
    bg: u32,
) {
    let dh = 132usize;
    let total_w = measure_hero_digits_with_h(digits_text, dh);
    let start_x = cx.saturating_sub(total_w / 2);
    let _ = draw_hero_digits_aa(surf, start_x, y, dh, 72, 18, 20, digits_text, fg, colon_color, Some(bg));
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
    Clock,
    Calculator,
    Calendar,
    Contacts,
    Music,
    Phone,
    Messages,
    IndStore,
    Camera,
    ThemeSwatch,
}

/// Renders unified Ind OS rounded-squircle App Icons harmonized to the active `ThemePalette`.
pub fn draw_app_icon<S: PixelSurface + ?Sized>(
    surf: &mut S,
    x: usize,
    y: usize,
    size: usize,
    kind: AppIconKind,
    pal: &ThemePalette,
) {
    let rad = ((size * 28) / 100).max(16);
    let is_light = ((pal.base0 >> 8) & 0xFF) > 0xA0;
    let tint_blue = mix_rgb(pal.accent, pal.surface_alt, if is_light { 36 } else { 44 });
    let tint_cyan = mix_rgb(pal.cyan, pal.surface_alt, if is_light { 34 } else { 42 });
    let tint_ok = mix_rgb(pal.ok, pal.surface_alt, if is_light { 32 } else { 40 });
    let tint_gold = mix_rgb(pal.gold, pal.surface_alt, if is_light { 32 } else { 38 });
    let (bg, fg, hi) = match kind {
        AppIconKind::AllApps => (pal.accent_soft, pal.text0, pal.saffron),
        AppIconKind::Clock => (pal.saffron_soft, pal.text0, pal.saffron),
        AppIconKind::Calendar => (tint_blue, pal.text0, pal.accent),
        AppIconKind::Calculator => (tint_ok, pal.text0, pal.ok),
        AppIconKind::Notes => (tint_cyan, pal.text0, pal.cyan),
        AppIconKind::Contacts => (tint_blue, if is_light { pal.accent } else { pal.cyan }, pal.accent),
        AppIconKind::Music => (pal.saffron_soft, pal.text0, pal.saffron),
        AppIconKind::Phone => (tint_ok, pal.ok, pal.cyan),
        AppIconKind::Messages => (tint_cyan, pal.text0, pal.cyan),
        AppIconKind::IndStore => (tint_gold, pal.text0, pal.accent),
        AppIconKind::Camera => (pal.surface_alt, pal.text0, pal.cyan),
        AppIconKind::Settings => (pal.surface_alt, pal.text0, pal.cyan),
        AppIconKind::QuickSettings => (pal.accent_soft, pal.text0, pal.cyan),
        AppIconKind::Notifications => (tint_gold, pal.text0, pal.gold),
        AppIconKind::WhyExplorer => (tint_ok, pal.ok, pal.cyan),
        AppIconKind::Recents => (tint_blue, pal.text0, pal.cyan),
        AppIconKind::AboutIndOs => (if is_light { pal.base1 } else { pal.base0 }, pal.text0, pal.cyan),
        AppIconKind::Home => (pal.accent_soft, pal.text0, pal.cyan),
        AppIconKind::ThemeSwatch => (pal.surface_alt, pal.text0, pal.gold),
        AppIconKind::TouchLab => (pal.surface_alt, pal.text1, pal.cyan),
        AppIconKind::DisplayLab => (pal.surface_alt, pal.text1, pal.gold),
        AppIconKind::Diagnostics => (pal.surface_alt, pal.text1, pal.ok),
    };

    fill_rounded_rect(surf, x, y, size, size, rad, bg);
    if size >= 40 {
        let ring_col = if is_light { pal.border_subtle } else { mix_rgb(pal.border_focus, bg, 56) };
        draw_rounded_ring(surf, x, y, size, size, rad, 2, ring_col);
    }

    let p = (size * 22) / 100;
    let inner = size.saturating_sub(p * 2);
    let ix = x + p;
    let iy = y + p;

    match kind {
        AppIconKind::AllApps => {
            let g = (inner / 6).max(6);
            let dot = (inner.saturating_sub(g)) / 2;
            let r = (dot / 3).max(4);
            fill_rounded_rect(surf, ix, iy, dot, dot, r, pal.cyan);
            fill_rounded_rect(surf, ix + dot + g, iy, dot, dot, r, fg);
            fill_rounded_rect(surf, ix, iy + dot + g, dot, dot, r, fg);
            fill_rounded_rect(surf, ix + dot + g, iy + dot + g, dot, dot, r, hi);
        }
        AppIconKind::QuickSettings => {
            let track_h = (inner / 5).max(8);
            let knob = track_h + 6;
            fill_rounded_rect(surf, ix, iy + inner / 4, inner, track_h, track_h / 2, hi);
            fill_rounded_rect(surf, ix + inner.saturating_sub(knob), iy + inner / 4 - 3, knob, knob, knob / 2, fg);
            fill_rounded_rect(surf, ix, iy + (inner * 3) / 4 - track_h, inner, track_h, track_h / 2, pal.accent);
            fill_rounded_rect(surf, ix + 2, iy + (inner * 3) / 4 - track_h - 3, knob, knob, knob / 2, fg);
        }
        AppIconKind::Settings => {
            let ring_w = (inner / 5).max(8);
            let st = (inner / 7).max(5);
            let cx = x + size / 2;
            let cy = y + size / 2;
            fill_rounded_rect(surf, cx - st / 2, iy - 2, st, inner + 4, st / 2, fg);
            fill_rounded_rect(surf, ix - 2, cy - st / 2, inner + 4, st, st / 2, fg);
            fill_rounded_rect(surf, ix + 3, iy + 3, inner.saturating_sub(6), inner.saturating_sub(6), (inner.saturating_sub(6)) / 2, fg);
            fill_rounded_rect(
                surf,
                ix + 3 + ring_w,
                iy + 3 + ring_w,
                inner.saturating_sub(6 + ring_w * 2),
                inner.saturating_sub(6 + ring_w * 2),
                (inner.saturating_sub(6)) / 2,
                bg,
            );
            let hub = ring_w + 4;
            fill_rounded_rect(surf, cx - hub / 2, cy - hub / 2, hub, hub, hub / 2, hi);
        }
        AppIconKind::AboutIndOs => {
            let logo_w = ((size * 72) / 100).max(24);
            let logo_h = ((logo_w * crate::ui::logo_data::LOGO_HEIGHT) / crate::ui::logo_data::LOGO_WIDTH).max(19);
            let lx = x + (size.saturating_sub(logo_w)) / 2;
            let ly = y + (size.saturating_sub(logo_h)) / 2;
            crate::ui::logo::draw_indos_logo_scaled(surf, lx, ly, logo_w, logo_h, bg, None);
        }
        AppIconKind::TouchLab => {
            fill_rounded_rect(surf, ix + 2, iy + 2, inner - 4, inner - 4, (inner - 4) / 2, hi);
            let inset = (inner / 5).max(6);
            fill_rounded_rect(surf, ix + 2 + inset, iy + 2 + inset, inner - 4 - inset * 2, inner - 4 - inset * 2, inner / 2, bg);
            let core = (inner / 3).max(10);
            fill_rounded_rect(surf, x + (size - core) / 2, y + (size - core) / 2, core, core, core / 2, fg);
        }
        AppIconKind::DisplayLab => {
            let gap = 5;
            let bw = (inner.saturating_sub(gap * 2)) / 3;
            let r = (bw / 3).max(4);
            fill_rounded_rect(surf, ix, iy + inner / 3, bw, (inner * 2) / 3, r, pal.cyan);
            fill_rounded_rect(surf, ix + bw + gap, iy + inner / 6, bw, (inner * 5) / 6, r, pal.accent);
            fill_rounded_rect(surf, ix + (bw + gap) * 2, iy, bw, inner, r, hi);
        }
        AppIconKind::Diagnostics => {
            let st = (inner / 7).max(5);
            let cy = y + size / 2;
            draw_line_segment(surf, ix, cy + 4, ix + inner / 4, cy + 4, st, fg);
            draw_line_segment(surf, ix + inner / 4, cy + 4, ix + (inner * 2) / 5, iy + 4, st, hi);
            draw_line_segment(surf, ix + (inner * 2) / 5, iy + 4, ix + (inner * 3) / 5, iy + inner - 4, st, hi);
            draw_line_segment(surf, ix + (inner * 3) / 5, iy + inner - 4, ix + (inner * 3) / 4, cy + 4, st, fg);
            draw_line_segment(surf, ix + (inner * 3) / 4, cy + 4, ix + inner, cy + 4, st, fg);
        }
        AppIconKind::Home => {
            let st = (inner / 7).max(6);
            let cx = x + size / 2;
            draw_line_segment(surf, ix, iy + inner / 2, cx, iy + 4, st, fg);
            draw_line_segment(surf, cx, iy + 4, ix + inner, iy + inner / 2, st, fg);
            fill_rounded_rect(surf, ix + inner / 6, iy + inner / 2 - 2, (inner * 2) / 3, inner / 2 + 2, 8, fg);
            fill_rounded_rect(surf, cx - inner / 6, iy + (inner * 5) / 8, inner / 3, (inner * 3) / 8, 5, hi);
        }
        AppIconKind::Notifications => {
            let dw = (inner * 5) / 8;
            let dh = (inner * 3) / 5;
            fill_rounded_rect(surf, x + (size - dw) / 2, iy + 2, dw, dh, dw / 2, fg);
            fill_rounded_rect(surf, ix + 4, iy + dh - 6, inner - 8, (inner / 6).max(8), 4, fg);
            let dot = (inner / 4).max(10);
            fill_rounded_rect(surf, x + (size - dot) / 2, iy + dh + (inner / 8).max(4), dot, dot, dot / 2, hi);
        }
        AppIconKind::Notes => {
            let top_h = (inner / 4).max(7);
            fill_rounded_rect(surf, ix + 2, iy, inner - 4, inner, 10, if is_light { pal.base1 } else { fg });
            fill_rounded_rect(surf, ix + 2, iy, inner - 4, top_h, 6, hi);
            let lh = (inner / 9).max(3);
            let lp = ix + (inner / 5).max(6);
            let lw = inner.saturating_sub((inner / 5).max(6) * 2);
            fill_rounded_rect(surf, lp, iy + (inner * 44) / 100, lw, lh, lh / 2, pal.accent);
            fill_rounded_rect(surf, lp, iy + (inner * 62) / 100, (lw * 4) / 5, lh, lh / 2, pal.text1);
            fill_rounded_rect(surf, lp, iy + (inner * 80) / 100, (lw * 3) / 5, lh, lh / 2, pal.saffron);
        }
        AppIconKind::WhyExplorer => {
            let node = (inner / 4).max(12);
            let st = (node / 2).max(5);
            let cx = ix + node;
            draw_line_segment(surf, cx, iy + node / 2, cx, iy + inner - node / 2, st, fg);
            draw_line_segment(surf, cx, y + size / 2, ix + inner - node / 2, y + size / 2, st, hi);
            fill_rounded_rect(surf, cx - node / 2, iy + 2, node, node, node / 2, fg);
            fill_rounded_rect(surf, ix + inner - node, y + size / 2 - node / 2, node, node, node / 2, hi);
            fill_rounded_rect(surf, cx - node / 2, iy + inner - node - 2, node, node, node / 2, pal.saffron);
        }
        AppIconKind::Recents => {
            let cw = (inner * 7) / 10;
            let ch = (inner * 7) / 10;
            fill_rounded_rect(surf, ix, iy, cw, ch, 10, hi);
            fill_rounded_rect(surf, ix + inner - cw, iy + inner - ch, cw, ch, 10, fg);
        }
        AppIconKind::Clock => {
            let ring_t = (inner / 8).max(5);
            fill_rounded_rect(surf, ix, iy, inner, inner, inner / 2, fg);
            fill_rounded_rect(
                surf,
                ix + ring_t,
                iy + ring_t,
                inner - ring_t * 2,
                inner - ring_t * 2,
                (inner - ring_t * 2) / 2,
                bg,
            );
            let cx = x + size / 2;
            let cy = y + size / 2;
            let ht = (inner / 11).max(5);
            draw_line_segment(surf, cx, cy, cx - inner / 5, cy - inner / 5, ht, pal.cyan);
            draw_line_segment(surf, cx, cy, cx + inner / 4, cy - inner / 8, ht, fg);
            let hub = ht + 4;
            fill_rounded_rect(surf, cx - hub / 2, cy - hub / 2, hub, hub, hub / 2, hi);
        }
        AppIconKind::Calculator => {
            let top_h = (inner / 4).max(12);
            fill_rounded_rect(surf, ix + 2, iy + 2, inner - 4, top_h, 6, hi);
            let k_y0 = iy + top_h + (inner / 7).max(7);
            let avail_h = inner.saturating_sub(top_h + (inner / 7).max(7));
            let gap = (inner / 9).max(5);
            let kw = (inner.saturating_sub(gap) / 2).max(10);
            let kh = (avail_h.saturating_sub(gap) / 2).max(10);
            fill_rounded_rect(surf, ix + 2, k_y0, kw - 2, kh, 6, fg);
            fill_rounded_rect(surf, ix + kw + gap, k_y0, kw - 2, kh, 6, fg);
            fill_rounded_rect(surf, ix + 2, k_y0 + kh + gap, kw - 2, kh, 6, pal.cyan);
            fill_rounded_rect(surf, ix + kw + gap, k_y0 + kh + gap, kw - 2, kh, 6, pal.saffron);
        }
        AppIconKind::Calendar => {
            let top_h = (inner * 30) / 100;
            fill_rounded_rect(surf, ix, iy + 2, inner, top_h, 8, hi);
            let body_y = iy + top_h - 4;
            let body_h = inner.saturating_sub(top_h - 4);
            let gap = (inner / 11).max(4);
            let kw = (inner.saturating_sub(gap + 8) / 2).max(8);
            let kh = (body_h.saturating_sub(gap + 10) / 2).max(8);
            let c_muted = mix_rgb(fg, bg, 110);
            fill_rounded_rect(surf, ix + 4, body_y + 6, kw, kh, 4, c_muted);
            fill_rounded_rect(surf, ix + 4 + kw + gap, body_y + 6, kw, kh, 4, c_muted);
            fill_rounded_rect(surf, ix + 4, body_y + 6 + kh + gap, kw, kh, 4, pal.cyan);
            fill_rounded_rect(surf, ix + 4 + kw + gap, body_y + 6 + kh + gap, kw, kh, 4, pal.gold);
        }
        AppIconKind::Contacts => {
            let cx = x + size / 2;
            let head = (inner / 3).max(12);
            fill_rounded_rect(surf, cx - head / 2, iy + 2, head, head, head / 2, fg);
            let sh_w = (inner * 3) / 4;
            let sh_h = (inner * 2) / 5;
            fill_rounded_rect(
                surf,
                cx - sh_w / 2,
                iy + head + (inner / 8).max(4),
                sh_w,
                sh_h,
                sh_h / 2,
                hi,
            );
        }
        AppIconKind::ThemeSwatch => {
            let dot = (inner / 2).max(14);
            fill_rounded_rect(surf, ix + 2, iy + (inner - dot) / 2, dot, dot, dot / 2, pal.cyan);
            fill_rounded_rect(surf, ix + inner / 2 - dot / 2, iy + 2, dot, dot, dot / 2, pal.accent);
            fill_rounded_rect(surf, ix + inner - dot - 2, iy + (inner - dot) / 2, dot, dot, dot / 2, pal.saffron);
        }
        AppIconKind::Music => {
            let bw = (inner / 4).max(8);
            fill_rounded_rect(surf, ix + 4, iy + inner / 2, bw, inner / 2 - 2, 4, pal.cyan);
            fill_rounded_rect(surf, ix + inner / 2 - bw / 2, iy + inner / 5, bw, (inner * 4) / 5 - 2, 4, hi);
            fill_rounded_rect(surf, ix + inner - bw - 4, iy + (inner * 3) / 8, bw, (inner * 5) / 8 - 2, 4, fg);
        }
        AppIconKind::Phone => {
            let pad = (inner / 4).max(8);
            fill_rounded_rect(surf, ix + pad, iy + 2, inner - pad * 2, inner - 4, 8, hi);
            fill_rounded_rect(surf, ix + pad + 4, iy + 10, inner - pad * 2 - 8, (inner * 5) / 8, 4, fg);
        }
        AppIconKind::Messages => {
            let bh = (inner * 3) / 4;
            fill_rounded_rect(surf, ix + 2, iy + 4, inner - 4, bh, 10, hi);
            fill_rounded_rect(surf, ix + 10, iy + bh / 3, inner / 2, 6, 3, bg);
            fill_rounded_rect(surf, ix + 10, iy + bh / 3 + 12, inner / 3, 6, 3, bg);
        }
        AppIconKind::IndStore => {
            let bh = (inner * 3) / 4;
            fill_rounded_rect(surf, ix + 4, iy + inner / 4, inner - 8, bh - 2, 8, fg);
            draw_rounded_ring(surf, ix + inner / 4, iy + 2, inner / 2, inner / 3, 8, 4, hi);
            let dot = (inner / 4).max(10);
            fill_rounded_rect(surf, x + size / 2 - dot / 2, y + size / 2, dot, dot, 4, pal.cyan);
        }
        AppIconKind::Camera => {
            let lens = (inner * 4) / 5;
            let lx = x + (size.saturating_sub(lens)) / 2;
            let ly = y + (size.saturating_sub(lens)) / 2;
            draw_rounded_ring(surf, lx, ly, lens, lens, lens / 2, 6, fg);
            let core = (lens / 2).max(10);
            fill_rounded_rect(surf, x + (size - core) / 2, y + (size - core) / 2, core, core, core / 2, hi);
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
    Search,
    CloseX,
    Wifi,
    Bluetooth,
    BrightnessSun,
    VolumeSound,
    Lock,
    Power,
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
            draw_line_segment(surf, cx + h / 2, cy - h, cx - h / 2, cy, u, color);
            draw_line_segment(surf, cx - h / 2, cy, cx + h / 2, cy + h, u, color);
        }
        IconKind::ChevronRight => {
            let h = s / 4;
            draw_line_segment(surf, cx - h / 2, cy - h, cx + h / 2, cy, u, color);
            draw_line_segment(surf, cx + h / 2, cy, cx - h / 2, cy + h, u, color);
        }
        IconKind::ChevronDown => {
            let h = s / 4;
            draw_line_segment(surf, cx - h, cy - h / 2, cx, cy + h / 2, u, color);
            draw_line_segment(surf, cx, cy + h / 2, cx + h, cy - h / 2, u, color);
        }
        IconKind::HomeCapsule => {
            let pw = s;
            let ph = (s / 5).max(8);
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
                    fill_rounded_rect(surf, ox + c * step, oy + r * step, dot, dot, (dot / 3).max(2), color);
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
            draw_rounded_ring(surf, cx - r, cy - r, r * 2, r * 2, r, u.max(3), color);
            fill_rounded_rect(surf, cx - r / 3, cy - r / 3, (r * 2) / 3, (r * 2) / 3, r / 3, color);
        }
        IconKind::CpuChip => {
            let bw = (s * 3) / 5;
            draw_rounded_ring(surf, cx - bw / 2, cy - bw / 2, bw, bw, 6, 3, color);
            fill_rounded_rect(surf, cx - bw / 4, cy - bw / 4, bw / 2, bw / 2, 4, color);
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
            draw_rounded_ring(surf, cx - r, cy - r, r * 2, r * 2, r, 3, color);
            fill_rounded_rect(surf, cx - 5, cy - 5, 10, 10, 5, color);
        }
        IconKind::InfoBadge => {
            let r = s / 3;
            draw_rounded_ring(surf, cx - r, cy - r, r * 2, r * 2, r, 3, color);
            fill_rounded_rect(surf, cx - 2, cy - r / 2, 4, 4, 2, color);
            fill_rounded_rect(surf, cx - 2, cy - 1, 4, r / 2 + 2, 2, color);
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
            draw_rounded_ring(surf, cx - sw / 2, y + s / 6, sw, sh, sw / 3, u.max(3), color);
            fill_rounded_rect(surf, cx - sw / 4, cy - sh / 6, sw / 2, sh / 2, sw / 5, color);
        }
        IconKind::Search => {
            let rad = (s * 30) / 100;
            let lt = (s / 8).max(3);
            let ring_cx = x + (s * 40) / 100;
            let ring_cy = y + (s * 40) / 100;
            let rw = rad * 2;
            crate::ui::components::draw_rounded_ring(
                surf,
                ring_cx.saturating_sub(rad),
                ring_cy.saturating_sub(rad),
                rw,
                rw,
                rad,
                lt,
                color,
            );
            draw_line_segment(
                surf,
                ring_cx + (rad * 7) / 10,
                ring_cy + (rad * 7) / 10,
                x + s - s / 6,
                y + s - s / 6,
                lt,
                color,
            );
        }
        IconKind::CloseX => {
            let pad = s / 4;
            draw_line_segment(surf, x + pad, y + pad, x + s - pad, y + s - pad, u, color);
            draw_line_segment(surf, x + s - pad, y + pad, x + pad, y + s - pad, u, color);
        }
        IconKind::Wifi => {
            let lt = (s / 10).max(2);
            let dot = (s / 7).max(4);
            fill_rounded_rect(surf, cx - dot / 2, y + s - s / 4, dot, dot, dot / 2, color);
            // Outer chevron wave
            draw_line_segment(surf, x + s / 7, cy - s / 8, cx, y + s / 5, lt, color);
            draw_line_segment(surf, cx, y + s / 5, x + s - s / 7, cy - s / 8, lt, color);
            // Inner chevron wave
            draw_line_segment(surf, x + (s * 2) / 7, cy + s / 10, cx, y + (s * 2) / 5, lt, color);
            draw_line_segment(surf, cx, y + (s * 2) / 5, x + s - (s * 2) / 7, cy + s / 10, lt, color);
        }
        IconKind::Bluetooth => {
            let lt = (s / 10).max(2);
            let top = y + s / 6;
            let bot = y + s - s / 6;
            let mid = cy;
            let right_x = x + (s * 3) / 4;
            let left_x = x + s / 4;
            draw_line_segment(surf, cx, top, cx, bot, lt, color);
            draw_line_segment(surf, cx, top, right_x, (top + mid) / 2, lt, color);
            draw_line_segment(surf, right_x, (top + mid) / 2, left_x, cy + s / 8, lt, color);
            draw_line_segment(surf, cx, bot, right_x, (mid + bot) / 2, lt, color);
            draw_line_segment(surf, right_x, (mid + bot) / 2, left_x, cy.saturating_sub(s / 8), lt, color);
        }
        IconKind::BrightnessSun => {
            let r = (s / 5).max(4);
            let lt = (s / 11).max(2);
            fill_rounded_rect(surf, cx - r, cy - r, r * 2, r * 2, r, color);
            let d0 = r + (s / 12).max(2);
            let d1 = (s / 2).saturating_sub(lt).max(d0 + 2);
            draw_line_segment(surf, cx, cy.saturating_sub(d1), cx, cy.saturating_sub(d0), lt, color);
            draw_line_segment(surf, cx, cy + d0, cx, cy + d1, lt, color);
            draw_line_segment(surf, cx.saturating_sub(d1), cy, cx.saturating_sub(d0), cy, lt, color);
            draw_line_segment(surf, cx + d0, cy, cx + d1, cy, lt, color);
        }
        IconKind::VolumeSound => {
            let lt = (s / 10).max(2);
            let cone_x = x + s / 5;
            surf.fill_rect(cone_x, cy.saturating_sub(s / 8), (s / 6).max(3), (s / 4).max(6), color);
            draw_line_segment(surf, cone_x + s / 8, cy, cx + s / 10, y + s / 4, lt, color);
            draw_line_segment(surf, cone_x + s / 8, cy, cx + s / 10, y + s - s / 4, lt, color);
            draw_line_segment(surf, cx + s / 10, y + s / 4, cx + s / 10, y + s - s / 4, lt, color);
            // Wave arcs
            draw_line_segment(surf, cx + s / 4, cy.saturating_sub(s / 5), cx + s / 4, cy + s / 5, lt, color);
            draw_line_segment(surf, x + s - s / 6, cy.saturating_sub(s / 3), x + s - s / 6, cy + s / 3, lt, color);
        }
        IconKind::Lock => {
            let bw = ((s * 3) / 5).max(12);
            let bh = ((s * 2) / 5).max(10);
            let sw = (bw * 2) / 3;
            let sh = (s / 3).max(8);
            draw_rounded_ring(
                surf,
                cx.saturating_sub(sw / 2),
                y + (s / 8).max(2),
                sw,
                sh,
                sw / 2,
                u.max(3),
                color,
            );
            fill_rounded_rect(
                surf,
                cx.saturating_sub(bw / 2),
                y + s - bh - (s / 10),
                bw,
                bh,
                (bw / 5).max(4),
                color,
            );
        }
        IconKind::Power => {
            let r = (s / 3).max(8);
            draw_rounded_ring(surf, cx - r, cy - r, r * 2, r * 2, r, u.max(3), color);
            draw_line_segment(surf, cx, y + s / 6, cx, cy, u.max(3), color);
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
            IconKind::Search,
            IconKind::CloseX,
            IconKind::Wifi,
            IconKind::Bluetooth,
            IconKind::BrightnessSun,
            IconKind::VolumeSound,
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

        let pal = crate::ui::ThemeId::MidnightZero.palette();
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
            AppIconKind::Clock,
            AppIconKind::Calculator,
            AppIconKind::Calendar,
            AppIconKind::Contacts,
            AppIconKind::Music,
            AppIconKind::Phone,
            AppIconKind::Messages,
            AppIconKind::IndStore,
            AppIconKind::Camera,
            AppIconKind::ThemeSwatch,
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

    #[test]
    fn indic_tables_and_unicode_renderer_draw_nonempty_within_bounds() {
        // Verify sorted codepoints so binary search never misses glyphs.
        for w in FONT_DEVANAGARI_12X16.windows(2) {
            assert!(w[0].0 < w[1].0, "Devanagari table must be strictly sorted");
        }
        for w in FONT_TAMIL_12X16.windows(2) {
            assert!(w[0].0 < w[1].0, "Tamil table must be strictly sorted");
        }

        // Verify prebase matra visual reordering: 'ि' moves before 'ह', 'ெ' + 'ா' surround 'த'.
        let mut buf = ['\0'; 96];
        let hi_len = shape_indic_segment("हिन्दी", &mut buf);
        assert_eq!(&buf[..hi_len], &['\u{093F}', 'ह', 'न', '\u{094D}', 'द', '\u{0940}']);
        let ta_len = shape_indic_segment("தொடு", &mut buf);
        assert_eq!(&buf[..ta_len], &['\u{0BC6}', 'த', '\u{0BBE}', '\u{0B9F}', '\u{0BC1}']);

        let samples = [
            "हिन्दी मुख्य अनुप्रयोग सूचना परिचय",
            "தமிழ் முகப்பு செயலிகள் அறிவிப்பு விவரம்",
            "Ind OS परिचय",
            "Ind OS விவரம்",
        ];
        for s in samples {
            for ch in s.chars().filter(|c| !c.is_ascii()) {
                assert!(indic_glyph_bitmap(ch).is_some(), "missing Indic glyph U+{:04X}", ch as u32);
            }
            let measured = measure_str_px(s, 2);
            assert!(measured > 40 && measured < 900, "unexpected width {} for {}", measured, s);
            let mut canvas = TestCanvas {
                pixels: 0,
                min_x: usize::MAX,
                max_x: 0,
                min_y: usize::MAX,
                max_y: 0,
            };
            draw_unicode_str_aa(&mut canvas, 40, 40, s, 0xFFFF_FFFF, Some(0xFF00_0000), 2);
            assert!(canvas.pixels > 100, "Indic string '{}' drew too few pixels", s);
            assert!(canvas.min_x >= 40 && canvas.max_x < 40 + measured + 8);
            assert!(canvas.min_y >= 40 && canvas.max_y < 40 + GLYPH_H * 2);
        }
    }
}

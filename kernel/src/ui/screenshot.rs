//! Native Screenshot Capture Settings, Lossless QOI/BMP24 Streaming Encoders & Gallery State (`B1`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap (`INV-COMP-002`).
//! Streams directly from the active synchronized framebuffer pixel reader `(x, y) -> 0x00RRGGBB`
//! without copying the full 10.1 MiB screen into intermediate heap buffers.

#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};
use crate::ui::components::format_u64_buf;

pub const MAX_SCREENSHOTS: usize = 8;
pub const THUMB_W: usize = 24;
pub const THUMB_H: usize = 54;
pub const THUMB_LEN: usize = THUMB_W * THUMB_H;
pub const PREVIEW_W: usize = 144;
pub const PREVIEW_H: usize = 328;
const PREVIEW_WORDS: usize = (PREVIEW_W * PREVIEW_H) / 2;
const ATOMIC_ZERO: AtomicU32 = AtomicU32::new(0);
static PREVIEW_SLAB: [AtomicU32; PREVIEW_WORDS] = [ATOMIC_ZERO; PREVIEW_WORDS];
static PREVIEW_ENTRY_ID: AtomicU32 = AtomicU32::new(0);
static PREVIEW_ENTRY_CRC: AtomicU32 = AtomicU32::new(0);
static PREVIEW_READY: AtomicBool = AtomicBool::new(false);
pub const SHOTS_BLOCK_BYTES: usize = 4096;
pub const SHOTS_MAGIC: [u8; 4] = *b"ISHT";
pub const SHOTS_FORMAT_VER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotFormat {
    QoiFull = 0,    // 1080x2460 QOI lossless
    QoiCompact = 1, // 540x1230 QOI 2x downsampled lossless
    Bmp24 = 2,      // 540x1230 or full BMP24 when storage permits
}

impl ScreenshotFormat {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::QoiCompact,
            2 => Self::Bmp24,
            _ => Self::QoiFull,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::QoiFull => Self::QoiCompact,
            Self::QoiCompact => Self::Bmp24,
            Self::Bmp24 => Self::QoiFull,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::QoiFull => "QOI Lossless (1080x2460)",
            Self::QoiCompact => "QOI Compact (540x1230)",
            Self::Bmp24 => "BMP Uncompressed (540x1230)",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::QoiFull | Self::QoiCompact => ".qoi",
            Self::Bmp24 => ".bmp",
        }
    }

    pub const fn scale_div(self) -> usize {
        match self {
            Self::QoiFull => 1,
            Self::QoiCompact | Self::Bmp24 => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotSaveLocation {
    IndFsScreenshots = 0,
    VolatileRamOnly = 1,
}

impl ScreenshotSaveLocation {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::VolatileRamOnly,
            _ => Self::IndFsScreenshots,
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::IndFsScreenshots => Self::VolatileRamOnly,
            Self::VolatileRamOnly => Self::IndFsScreenshots,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::IndFsScreenshots => "IndFS /Screenshots (Persistent)",
            Self::VolatileRamOnly => "RAM Gallery Preview Only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotShortcut {
    VolDownAndVolUp = 0,
    AssistantAndVolUp = 1,
    QuickPanelOnly = 2,
}

impl ScreenshotShortcut {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::AssistantAndVolUp,
            2 => Self::QuickPanelOnly,
            _ => Self::VolDownAndVolUp,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::VolDownAndVolUp => Self::AssistantAndVolUp,
            Self::AssistantAndVolUp => Self::QuickPanelOnly,
            Self::QuickPanelOnly => Self::VolDownAndVolUp,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::VolDownAndVolUp => "Hold Vol- + Vol+ (no conflict)",
            Self::AssistantAndVolUp => "Hold Assist K58 + Vol+",
            Self::QuickPanelOnly => "Quick Settings Only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotError {
    BufferOverflow,
    StorageFullOrUnavailable,
    StorageNotMounted,
    StorageReadOnly,
    StorageInodeTableFull,
    StorageOutOfSpace,
    StorageIoError,
    FramebufferUnavailable,
    CorruptOutput,
    NotFound,
}

impl ScreenshotError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::BufferOverflow => "Screenshot exceeds encoder buffer",
            Self::StorageFullOrUnavailable => "IndFS persistent storage unavailable or full",
            Self::StorageNotMounted => "IndFS storage not mounted or UFS partition missing",
            Self::StorageReadOnly => "IndFS underlying partition or device is read-only",
            Self::StorageInodeTableFull => "IndFS inode table full (file limit reached)",
            Self::StorageOutOfSpace => "IndFS partition data blocks exhausted",
            Self::StorageIoError => "Storage block-device I/O or checksum failure",
            Self::FramebufferUnavailable => "Active framebuffer unavailable on host",
            Self::CorruptOutput => "Screenshot integrity check failed",
            Self::NotFound => "Screenshot entry not found",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenshotEntry {
    pub id: u32,
    pub active: bool,
    pub filename: [u8; 24],
    pub filename_len: u8,
    pub format: ScreenshotFormat,
    pub width: u16,
    pub height: u16,
    pub byte_len: u32,
    pub crc32c: u32,
    pub timestamp_sec: i64,
    pub persisted: bool,
    pub thumb_rgb565: [u16; THUMB_LEN],
}

impl ScreenshotEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            filename: [0u8; 24],
            filename_len: 0,
            format: ScreenshotFormat::QoiFull,
            width: 0,
            height: 0,
            byte_len: 0,
            crc32c: 0,
            timestamp_sec: 0,
            persisted: false,
            thumb_rgb565: [0u16; THUMB_LEN],
        }
    }

    pub fn filename_str(&self) -> &str {
        core::str::from_utf8(&self.filename[..self.filename_len as usize]).unwrap_or("shot.qoi")
    }
}

pub struct ScreenshotState {
    pub format: ScreenshotFormat,
    pub save_location: ScreenshotSaveLocation,
    pub notify_enabled: bool,
    pub preview_enabled: bool,
    pub shortcut: ScreenshotShortcut,
    pub entries: [ScreenshotEntry; MAX_SCREENSHOTS],
    pub next_seq: u32,
    pub selected_id: Option<u32>,
    pub preview_toast_id: Option<u32>,
    pub last_error: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl ScreenshotState {
    pub const fn new() -> Self {
        Self {
            format: ScreenshotFormat::QoiCompact,
            save_location: ScreenshotSaveLocation::IndFsScreenshots,
            notify_enabled: true,
            preview_enabled: true,
            shortcut: ScreenshotShortcut::VolDownAndVolUp,
            entries: [ScreenshotEntry::empty(); MAX_SCREENSHOTS],
            next_seq: 1,
            selected_id: None,
            preview_toast_id: None,
            last_error: None,
            saved_crc32c: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.entries.iter().filter(|e| e.active).count()
    }

    pub fn find(&self, id: u32) -> Option<&ScreenshotEntry> {
        self.entries.iter().find(|e| e.active && e.id == id)
    }

    /// Allocates a collision-free unique sequence filename (`shot_0001.qoi`, etc.).
    pub fn allocate_unique_filename(
        &mut self,
        fmt: ScreenshotFormat,
        out_name: &mut [u8; 24],
    ) -> (u32, u8) {
        let mut candidate = self.next_seq.max(1);
        for _ in 0..64 {
            let mut buf = [0u8; 24];
            let len = format_unique_filename(candidate, fmt, &mut buf);
            let exists = self.entries.iter().any(|e| {
                e.active && e.filename_len == len && e.filename[..len as usize] == buf[..len as usize]
            });
            if !exists {
                self.next_seq = candidate.saturating_add(1).max(1);
                *out_name = buf;
                return (candidate, len);
            }
            candidate = candidate.saturating_add(1).max(1);
        }
        let len = format_unique_filename(candidate, fmt, out_name);
        self.next_seq = candidate.saturating_add(1).max(1);
        (candidate, len)
    }

    pub fn record_entry(&mut self, entry: ScreenshotEntry) {
        let slot = self
            .entries
            .iter()
            .position(|e| !e.active)
            .unwrap_or_else(|| {
                // Evict oldest entry cleanly if gallery ring reaches capacity
                let mut oldest_idx = 0usize;
                for i in 1..MAX_SCREENSHOTS {
                    if self.entries[i].id < self.entries[oldest_idx].id {
                        oldest_idx = i;
                    }
                }
                oldest_idx
            });
        self.entries[slot] = entry;
        if self.next_seq <= entry.id {
            self.next_seq = entry.id.saturating_add(1);
        }
        if self.preview_enabled {
            self.preview_toast_id = Some(entry.id);
        }
        self.selected_id = Some(entry.id);
        self.last_error = None;
    }

    pub fn delete_entry(&mut self, id: u32) -> Result<[u8; 24], ScreenshotError> {
        let Some(e) = self.entries.iter_mut().find(|e| e.active && e.id == id) else {
            return Err(ScreenshotError::NotFound);
        };
        let fname = e.filename;
        *e = ScreenshotEntry::empty();
        if self.selected_id == Some(id) {
            self.selected_id = self.entries.iter().find(|x| x.active).map(|x| x.id);
        }
        if self.preview_toast_id == Some(id) {
            self.preview_toast_id = None;
        }
        Ok(fname)
    }

    pub fn serialize_block(&mut self, out: &mut [u8; SHOTS_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let mut p = UI_BLOCK_HDR_LEN;
        out[p] = self.format.code();
        out[p + 1] = self.save_location.code();
        out[p + 2] = self.notify_enabled as u8;
        out[p + 3] = self.preview_enabled as u8;
        out[p + 4] = self.shortcut.code();
        out[p + 5..p + 9].copy_from_slice(&self.next_seq.to_le_bytes());
        let cnt = self.count() as u32;
        out[p + 9..p + 13].copy_from_slice(&cnt.to_le_bytes());
        p += 16;

        for e in self.entries.iter() {
            if !e.active || p + 52 > SHOTS_BLOCK_BYTES {
                continue;
            }
            out[p..p + 4].copy_from_slice(&e.id.to_le_bytes());
            out[p + 4] = e.format.code();
            out[p + 5] = e.filename_len;
            out[p + 6..p + 8].copy_from_slice(&e.width.to_le_bytes());
            out[p + 8..p + 10].copy_from_slice(&e.height.to_le_bytes());
            out[p + 10..p + 14].copy_from_slice(&e.byte_len.to_le_bytes());
            out[p + 14..p + 18].copy_from_slice(&e.crc32c.to_le_bytes());
            out[p + 18..p + 26].copy_from_slice(&e.timestamp_sec.to_le_bytes());
            out[p + 26] = e.persisted as u8;
            out[p + 28..p + 52].copy_from_slice(&e.filename);
            p += 52;
        }
        let payload_len = p - UI_BLOCK_HDR_LEN;
        let _ = seal_ui_block(SHOTS_MAGIC, SHOTS_FORMAT_VER, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; SHOTS_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let p = verify_ui_block(SHOTS_MAGIC, SHOTS_FORMAT_VER, blk)
            .ok_or("shots_crc_or_magic_mismatch")?;
        if p.len() < 16 {
            return Err("shots_truncated");
        }
        self.format = ScreenshotFormat::from_code(p[0]);
        self.save_location = ScreenshotSaveLocation::from_code(p[1]);
        self.notify_enabled = p[2] != 0;
        self.preview_enabled = p[3] != 0;
        self.shortcut = ScreenshotShortcut::from_code(p[4]);
        let next_seq = u32::from_le_bytes([p[5], p[6], p[7], p[8]]);
        let count = u32::from_le_bytes([p[9], p[10], p[11], p[12]]) as usize;
        if count > MAX_SCREENSHOTS || 16 + count * 52 > p.len() {
            return Err("shots_count_corrupt");
        }
        self.entries = [ScreenshotEntry::empty(); MAX_SCREENSHOTS];
        self.next_seq = next_seq.max(1);
        for i in 0..count {
            let rec = &p[16 + i * 52..16 + (i + 1) * 52];
            let mut e = ScreenshotEntry::empty();
            e.id = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]).max(1);
            e.active = true;
            e.format = ScreenshotFormat::from_code(rec[4]);
            e.filename_len = rec[5].min(24);
            e.width = u16::from_le_bytes([rec[6], rec[7]]);
            e.height = u16::from_le_bytes([rec[8], rec[9]]);
            e.byte_len = u32::from_le_bytes([rec[10], rec[11], rec[12], rec[13]]);
            e.crc32c = u32::from_le_bytes([rec[14], rec[15], rec[16], rec[17]]);
            e.timestamp_sec = i64::from_le_bytes([
                rec[18], rec[19], rec[20], rec[21], rec[22], rec[23], rec[24], rec[25],
            ]);
            e.persisted = rec[26] != 0;
            e.filename.copy_from_slice(&rec[28..52]);
            self.entries[i] = e;
            if e.id >= self.next_seq {
                self.next_seq = e.id.saturating_add(1);
            }
        }
        self.selected_id = self.entries.iter().find(|x| x.active).map(|x| x.id);
        self.saved_crc32c = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
        Ok(count)
    }
}

pub fn format_unique_filename(seq: u32, fmt: ScreenshotFormat, out: &mut [u8; 24]) -> u8 {
    out.fill(0);
    let mut pos = 0usize;
    for &b in b"shot_" {
        out[pos] = b;
        pos += 1;
    }
    let mut nbuf = [0u8; 20];
    let ds = format_u64_buf(seq as u64, &mut nbuf);
    if ds.len() < 4 {
        for _ in 0..(4 - ds.len()) {
            out[pos] = b'0';
            pos += 1;
        }
    }
    for &b in ds.as_bytes() {
        if pos < 20 {
            out[pos] = b;
            pos += 1;
        }
    }
    for &b in fmt.extension().as_bytes() {
        if pos < 24 {
            out[pos] = b;
            pos += 1;
        }
    }
    pos as u8
}

#[inline]
fn rgb888_to_rgb565(r: u32, g: u32, b: u32) -> u16 {
    let r5 = ((r >> 3) & 0x1F) as u16;
    let g6 = ((g >> 2) & 0x3F) as u16;
    let b5 = ((b >> 3) & 0x1F) as u16;
    (r5 << 11) | (g6 << 5) | b5
}

#[inline]
fn rgb565_to_rgb888_u32(px: u16) -> u32 {
    let r = (((px >> 11) & 0x1F) as u32 * 255 + 15) / 31;
    let g = (((px >> 5) & 0x3F) as u32 * 255 + 31) / 63;
    let b = ((px & 0x1F) as u32 * 255 + 15) / 31;
    (r << 16) | (g << 8) | b
}

/// Returns `true` if the shared high-resolution static preview cache holds `(id, crc32c)`.
pub fn preview_cache_matches(id: u32, crc32c: u32) -> bool {
    PREVIEW_READY.load(Ordering::Acquire)
        && PREVIEW_ENTRY_ID.load(Ordering::Relaxed) == id
        && PREVIEW_ENTRY_CRC.load(Ordering::Relaxed) == crc32c
}

/// Invalidates the high-resolution preview cache if it currently holds deleted entry `id`.
pub fn invalidate_preview_cache_if_id(id: u32) {
    if PREVIEW_ENTRY_ID.load(Ordering::Relaxed) == id {
        PREVIEW_READY.store(false, Ordering::Release);
    }
}

/// Reads row `py` (`0..PREVIEW_H`) from the high-resolution RGB565 cache into `out`,
/// duplicating each pixel horizontally by `scale` (`out.len() >= PREVIEW_W * scale`).
pub fn read_preview_row_rgb888(py: usize, scale: usize, out: &mut [u32]) {
    if py >= PREVIEW_H || scale == 0 {
        return;
    }
    let word_base = (py * PREVIEW_W) / 2;
    let mut dst = 0usize;
    for wx in 0..(PREVIEW_W / 2) {
        if dst + 2 * scale > out.len() {
            break;
        }
        let packed = PREVIEW_SLAB[word_base + wx].load(Ordering::Relaxed);
        let c0 = rgb565_to_rgb888_u32((packed & 0xFFFF) as u16);
        let c1 = rgb565_to_rgb888_u32(((packed >> 16) & 0xFFFF) as u16);
        for _ in 0..scale {
            out[dst] = c0;
            dst += 1;
        }
        for _ in 0..scale {
            out[dst] = c1;
            dst += 1;
        }
    }
}

#[inline]
fn store_preview_row(py: usize, row_rgb565: &[u16; PREVIEW_W]) {
    if py >= PREVIEW_H {
        return;
    }
    let word_base = (py * PREVIEW_W) / 2;
    for wx in 0..(PREVIEW_W / 2) {
        let lo = row_rgb565[wx * 2] as u32;
        let hi = row_rgb565[wx * 2 + 1] as u32;
        PREVIEW_SLAB[word_base + wx].store(lo | (hi << 16), Ordering::Relaxed);
    }
}

/// Samples a `4x4`-averaged `24x54` RGB565 miniature preview directly from the framebuffer reader.
pub fn sample_thumbnail_rgb565<F>(src_w: usize, src_h: usize, mut read_rgb: F, out: &mut [u16; THUMB_LEN])
where
    F: FnMut(usize, usize) -> u32,
{
    if src_w == 0 || src_h == 0 {
        out.fill(0);
        return;
    }
    let box_avg = src_w >= THUMB_W * 4 && src_h >= THUMB_H * 4;
    for ty in 0..THUMB_H {
        let y0 = (ty * src_h) / THUMB_H;
        let y1 = (((ty + 1) * src_h) / THUMB_H).max(y0 + 1).min(src_h);
        for tx in 0..THUMB_W {
            let x0 = (tx * src_w) / THUMB_W;
            let x1 = (((tx + 1) * src_w) / THUMB_W).max(x0 + 1).min(src_w);
            if box_avg {
                let mut rs = 0u32;
                let mut gs = 0u32;
                let mut bs = 0u32;
                let cw = x1 - x0;
                let ch = y1 - y0;
                for sy_i in 0..4usize {
                    let sy = (y0 + (sy_i * ch) / 4).min(src_h - 1);
                    for sx_i in 0..4usize {
                        let sx = (x0 + (sx_i * cw) / 4).min(src_w - 1);
                        let px = read_rgb(sx, sy);
                        rs += (px >> 16) & 0xFF;
                        gs += (px >> 8) & 0xFF;
                        bs += px & 0xFF;
                    }
                }
                out[ty * THUMB_W + tx] = rgb888_to_rgb565(rs / 16, gs / 16, bs / 16);
            } else {
                let px = read_rgb(x0.min(src_w - 1), y0.min(src_h - 1));
                out[ty * THUMB_W + tx] = rgb888_to_rgb565((px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF);
            }
        }
    }
}

/// Populates the shared `144x328` static BSS preview cache using `4x4` box averaging.
pub fn capture_preview_from_reader<F>(
    entry_id: u32,
    crc32c: u32,
    src_w: usize,
    src_h: usize,
    mut read_rgb: F,
) where
    F: FnMut(usize, usize) -> u32,
{
    if src_w == 0 || src_h == 0 {
        return;
    }
    PREVIEW_READY.store(false, Ordering::Release);
    let mut row = [0u16; PREVIEW_W];
    let box_avg = src_w >= PREVIEW_W * 4 && src_h >= PREVIEW_H * 4;
    for py in 0..PREVIEW_H {
        let y0 = (py * src_h) / PREVIEW_H;
        let y1 = (((py + 1) * src_h) / PREVIEW_H).max(y0 + 1).min(src_h);
        let ch = y1 - y0;
        for px in 0..PREVIEW_W {
            let x0 = (px * src_w) / PREVIEW_W;
            let x1 = (((px + 1) * src_w) / PREVIEW_W).max(x0 + 1).min(src_w);
            let cw = x1 - x0;
            row[px] = if box_avg {
                let mut rs = 0u32;
                let mut gs = 0u32;
                let mut bs = 0u32;
                for sy_i in 0..4usize {
                    let sy = (y0 + (sy_i * ch) / 4).min(src_h - 1);
                    for sx_i in 0..4usize {
                        let sx = (x0 + (sx_i * cw) / 4).min(src_w - 1);
                        let rgb = read_rgb(sx, sy);
                        rs += (rgb >> 16) & 0xFF;
                        gs += (rgb >> 8) & 0xFF;
                        bs += rgb & 0xFF;
                    }
                }
                rgb888_to_rgb565(rs / 16, gs / 16, bs / 16)
            } else {
                let rgb = read_rgb(x0.min(src_w - 1), y0.min(src_h - 1));
                rgb888_to_rgb565((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF)
            };
        }
        store_preview_row(py, &row);
    }
    PREVIEW_ENTRY_ID.store(entry_id, Ordering::Relaxed);
    PREVIEW_ENTRY_CRC.store(crc32c, Ordering::Relaxed);
    PREVIEW_READY.store(true, Ordering::Release);
}

struct PreviewBandAccumulator {
    cur_ty: usize,
    r: [u32; PREVIEW_W],
    g: [u32; PREVIEW_W],
    b: [u32; PREVIEW_W],
    cnt: [u16; PREVIEW_W],
}

impl PreviewBandAccumulator {
    fn new() -> Self {
        Self {
            cur_ty: 0,
            r: [0; PREVIEW_W],
            g: [0; PREVIEW_W],
            b: [0; PREVIEW_W],
            cnt: [0; PREVIEW_W],
        }
    }

    fn flush_to(&mut self, next_ty: usize) {
        if self.cur_ty < PREVIEW_H {
            let mut out = [0u16; PREVIEW_W];
            for px in 0..PREVIEW_W {
                let c = self.cnt[px] as u32;
                if c > 0 {
                    out[px] = rgb888_to_rgb565(self.r[px] / c, self.g[px] / c, self.b[px] / c);
                }
            }
            while self.cur_ty < next_ty && self.cur_ty < PREVIEW_H {
                store_preview_row(self.cur_ty, &out);
                self.cur_ty += 1;
            }
        }
        self.r.fill(0);
        self.g.fill(0);
        self.b.fill(0);
        self.cnt.fill(0);
        self.cur_ty = next_ty;
    }

    fn push(&mut self, sx: usize, sy: usize, img_w: usize, img_h: usize, r: u8, g: u8, b: u8) {
        let ty = ((sy * PREVIEW_H) / img_h).min(PREVIEW_H - 1);
        if ty > self.cur_ty {
            self.flush_to(ty);
        }
        let tx0 = ((sx * PREVIEW_W) / img_w).min(PREVIEW_W - 1);
        let tx1 = (((sx + 1) * PREVIEW_W) / img_w).max(tx0 + 1).min(PREVIEW_W);
        for tx in tx0..tx1 {
            self.r[tx] += r as u32;
            self.g[tx] += g as u32;
            self.b[tx] += b as u32;
            self.cnt[tx] = self.cnt[tx].saturating_add(1);
        }
    }
}

/// Decodes a persisted QOI (`"qoif"`) or 24-bit BMP (`"BM"`) screenshot blob directly
/// into the crisp static `144x328` preview slab with zero heap allocation.
pub fn decode_qoi_or_bmp24_into_preview(
    entry_id: u32,
    crc32c: u32,
    raw: &[u8],
) -> Result<(), ScreenshotError> {
    if raw.len() >= 14 && &raw[0..4] == b"qoif" {
        let w = u32::from_be_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
        let h = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
        let channels = raw[12];
        if w == 0 || h == 0 || w > 4096 || h > 4096 || (channels != 3 && channels != 4) {
            return Err(ScreenshotError::CorruptOutput);
        }
        PREVIEW_READY.store(false, Ordering::Release);
        let mut band = PreviewBandAccumulator::new();
        let mut index = [(0u8, 0u8, 0u8, 0u8); 64];
        let mut cur = (0u8, 0u8, 0u8, 255u8);
        let mut pos = 14usize;
        let total = w.saturating_mul(h);
        let mut dx = 0usize;
        let mut dy = 0usize;
        let mut decoded = 0usize;
        while decoded < total {
            let mut rep = 1usize;
            if pos >= raw.len() {
                break;
            }
            let b1 = raw[pos];
            if b1 == 0xFE {
                if pos + 4 > raw.len() {
                    break;
                }
                cur.0 = raw[pos + 1];
                cur.1 = raw[pos + 2];
                cur.2 = raw[pos + 3];
                pos += 4;
            } else if b1 == 0xFF {
                if pos + 5 > raw.len() {
                    break;
                }
                cur.0 = raw[pos + 1];
                cur.1 = raw[pos + 2];
                cur.2 = raw[pos + 3];
                cur.3 = raw[pos + 4];
                pos += 5;
            } else {
                let tag = b1 & 0xC0;
                if tag == 0x00 {
                    cur = index[(b1 & 0x3F) as usize];
                    pos += 1;
                } else if tag == 0x40 {
                    let dr = (((b1 >> 4) & 0x03) as i8) - 2;
                    let dg = (((b1 >> 2) & 0x03) as i8) - 2;
                    let db = ((b1 & 0x03) as i8) - 2;
                    cur.0 = cur.0.wrapping_add_signed(dr);
                    cur.1 = cur.1.wrapping_add_signed(dg);
                    cur.2 = cur.2.wrapping_add_signed(db);
                    pos += 1;
                } else if tag == 0x80 {
                    if pos + 2 > raw.len() {
                        break;
                    }
                    let b2 = raw[pos + 1];
                    let dg = ((b1 & 0x3F) as i8) - 32;
                    let dr = dg + ((((b2 >> 4) & 0x0F) as i8) - 8);
                    let db = dg + (((b2 & 0x0F) as i8) - 8);
                    cur.0 = cur.0.wrapping_add_signed(dr);
                    cur.1 = cur.1.wrapping_add_signed(dg);
                    cur.2 = cur.2.wrapping_add_signed(db);
                    pos += 2;
                } else {
                    rep = ((b1 & 0x3F) as usize) + 1;
                    pos += 1;
                }
            }
            if rep == 1 {
                let hash = ((cur.0 as usize) * 3
                    + (cur.1 as usize) * 5
                    + (cur.2 as usize) * 7
                    + (cur.3 as usize) * 11)
                    % 64;
                index[hash] = cur;
            }
            let take = rep.min(total - decoded);
            for _ in 0..take {
                band.push(dx, dy, w, h, cur.0, cur.1, cur.2);
                dx += 1;
                if dx >= w {
                    dx = 0;
                    dy += 1;
                }
            }
            decoded += take;
        }
        band.flush_to(PREVIEW_H);
        PREVIEW_ENTRY_ID.store(entry_id, Ordering::Relaxed);
        PREVIEW_ENTRY_CRC.store(crc32c, Ordering::Relaxed);
        PREVIEW_READY.store(true, Ordering::Release);
        return Ok(());
    }
    if raw.len() >= 54 && &raw[0..2] == b"BM" {
        let data_off = u32::from_le_bytes([raw[10], raw[11], raw[12], raw[13]]) as usize;
        let raw_w = i32::from_le_bytes([raw[18], raw[19], raw[20], raw[21]]);
        let raw_h = i32::from_le_bytes([raw[22], raw[23], raw[24], raw[25]]);
        let bpp = u16::from_le_bytes([raw[28], raw[29]]);
        if raw_w <= 0 || raw_h == 0 || bpp != 24 || data_off >= raw.len() {
            return Err(ScreenshotError::CorruptOutput);
        }
        let w = raw_w as usize;
        let h = raw_h.unsigned_abs() as usize;
        let top_down = raw_h < 0;
        let row_stride = (w * 3 + 3) & !3;
        if data_off + row_stride.saturating_mul(h) > raw.len() {
            return Err(ScreenshotError::CorruptOutput);
        }
        PREVIEW_READY.store(false, Ordering::Release);
        let mut row = [0u16; PREVIEW_W];
        let box_avg = w >= PREVIEW_W * 4 && h >= PREVIEW_H * 4;
        for py in 0..PREVIEW_H {
            let y0 = (py * h) / PREVIEW_H;
            let y1 = (((py + 1) * h) / PREVIEW_H).max(y0 + 1).min(h);
            let ch = y1 - y0;
            for px in 0..PREVIEW_W {
                let x0 = (px * w) / PREVIEW_W;
                let x1 = (((px + 1) * w) / PREVIEW_W).max(x0 + 1).min(w);
                let cw = x1 - x0;
                row[px] = if box_avg {
                    let mut rs = 0u32;
                    let mut gs = 0u32;
                    let mut bs = 0u32;
                    for sy_i in 0..4usize {
                        let sy = (y0 + (sy_i * ch) / 4).min(h - 1);
                        let src_row = if top_down { sy } else { h - 1 - sy };
                        let r_base = data_off + src_row * row_stride;
                        for sx_i in 0..4usize {
                            let sx = (x0 + (sx_i * cw) / 4).min(w - 1);
                            let p = r_base + sx * 3;
                            bs += raw[p] as u32;
                            gs += raw[p + 1] as u32;
                            rs += raw[p + 2] as u32;
                        }
                    }
                    rgb888_to_rgb565(rs / 16, gs / 16, bs / 16)
                } else {
                    let src_row = if top_down { y0 } else { h - 1 - y0.min(h - 1) };
                    let p = data_off + src_row * row_stride + x0.min(w - 1) * 3;
                    rgb888_to_rgb565(raw[p + 2] as u32, raw[p + 1] as u32, raw[p] as u32)
                };
            }
            store_preview_row(py, &row);
        }
        PREVIEW_ENTRY_ID.store(entry_id, Ordering::Relaxed);
        PREVIEW_ENTRY_CRC.store(crc32c, Ordering::Relaxed);
        PREVIEW_READY.store(true, Ordering::Release);
        return Ok(());
    }
    Err(ScreenshotError::CorruptOutput)
}

/// Streams a QOI lossless image directly from `read_rgb(x, y) -> 0x00RRGGBB` into `out` without copying the framebuffer.
pub fn encode_qoi_from_reader<F>(
    src_w: usize,
    src_h: usize,
    scale_div: usize,
    mut read_rgb: F,
    out: &mut [u8],
) -> Result<(u16, u16, usize), ScreenshotError>
where
    F: FnMut(usize, usize) -> u32,
{
    let step = scale_div.max(1);
    let dst_w = src_w / step;
    let dst_h = src_h / step;
    if dst_w == 0 || dst_h == 0 || out.len() < 22 {
        return Err(ScreenshotError::BufferOverflow);
    }

    out[0..4].copy_from_slice(b"qoif");
    out[4..8].copy_from_slice(&(dst_w as u32).to_be_bytes());
    out[8..12].copy_from_slice(&(dst_h as u32).to_be_bytes());
    out[12] = 4; // RGBA
    out[13] = 0; // sRGB
    let mut pos = 14usize;

    let mut index = [(0u8, 0u8, 0u8, 0u8); 64];
    let mut prev = (0u8, 0u8, 0u8, 255u8);
    let mut run = 0u8;

    let total = dst_w * dst_h;
    for p_idx in 0..total {
        let dy = p_idx / dst_w;
        let dx = p_idx % dst_w;
        let px = read_rgb(dx * step, dy * step);
        let cur = (((px >> 16) & 0xFF) as u8, ((px >> 8) & 0xFF) as u8, (px & 0xFF) as u8, 255u8);

        if cur == prev {
            run += 1;
            if run == 62 || p_idx + 1 == total {
                if pos >= out.len().saturating_sub(8) {
                    return Err(ScreenshotError::BufferOverflow);
                }
                out[pos] = 0xC0 | (run - 1);
                pos += 1;
                run = 0;
            }
        } else {
            if run > 0 {
                if pos >= out.len().saturating_sub(8) {
                    return Err(ScreenshotError::BufferOverflow);
                }
                out[pos] = 0xC0 | (run - 1);
                pos += 1;
                run = 0;
            }
            let hash = ((cur.0 as usize) * 3 + (cur.1 as usize) * 5 + (cur.2 as usize) * 7 + (cur.3 as usize) * 11) % 64;
            if index[hash] == cur {
                if pos >= out.len().saturating_sub(8) {
                    return Err(ScreenshotError::BufferOverflow);
                }
                out[pos] = hash as u8;
                pos += 1;
            } else {
                index[hash] = cur;
                let dr = cur.0.wrapping_sub(prev.0) as i8;
                let dg = cur.1.wrapping_sub(prev.1) as i8;
                let db = cur.2.wrapping_sub(prev.2) as i8;
                let dr_dg = dr.wrapping_sub(dg);
                let db_dg = db.wrapping_sub(dg);

                if (-2..=1).contains(&dr) && (-2..=1).contains(&dg) && (-2..=1).contains(&db) {
                    if pos >= out.len().saturating_sub(8) {
                        return Err(ScreenshotError::BufferOverflow);
                    }
                    out[pos] = 0x40 | (((dr + 2) as u8) << 4) | (((dg + 2) as u8) << 2) | ((db + 2) as u8);
                    pos += 1;
                } else if (-32..=31).contains(&dg) && (-8..=7).contains(&dr_dg) && (-8..=7).contains(&db_dg) {
                    if pos + 2 > out.len().saturating_sub(8) {
                        return Err(ScreenshotError::BufferOverflow);
                    }
                    out[pos] = 0x80 | ((dg + 32) as u8);
                    out[pos + 1] = (((dr_dg + 8) as u8) << 4) | ((db_dg + 8) as u8);
                    pos += 2;
                } else {
                    if pos + 4 > out.len().saturating_sub(8) {
                        return Err(ScreenshotError::BufferOverflow);
                    }
                    out[pos] = 0xFE;
                    out[pos + 1] = cur.0;
                    out[pos + 2] = cur.1;
                    out[pos + 3] = cur.2;
                    pos += 4;
                }
            }
            prev = cur;
        }
    }

    if pos + 8 > out.len() {
        return Err(ScreenshotError::BufferOverflow);
    }
    out[pos..pos + 8].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    Ok((dst_w as u16, dst_h as u16, pos + 8))
}

/// Streams a standard 24-bit bottom-up BMP directly from `read_rgb(x, y) -> 0x00RRGGBB`.
pub fn encode_bmp24_from_reader<F>(
    src_w: usize,
    src_h: usize,
    scale_div: usize,
    mut read_rgb: F,
    out: &mut [u8],
) -> Result<(u16, u16, usize), ScreenshotError>
where
    F: FnMut(usize, usize) -> u32,
{
    let step = scale_div.max(1);
    let dst_w = src_w / step;
    let dst_h = src_h / step;
    if dst_w == 0 || dst_h == 0 {
        return Err(ScreenshotError::BufferOverflow);
    }
    let row_raw = dst_w * 3;
    let row_stride = (row_raw + 3) & !3;
    let total_bytes = 54 + row_stride * dst_h;
    if out.len() < total_bytes {
        return Err(ScreenshotError::BufferOverflow);
    }

    out[0..2].copy_from_slice(b"BM");
    out[2..6].copy_from_slice(&(total_bytes as u32).to_le_bytes());
    out[6..10].copy_from_slice(&0u32.to_le_bytes());
    out[10..14].copy_from_slice(&54u32.to_le_bytes());
    out[14..18].copy_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    out[18..22].copy_from_slice(&(dst_w as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(dst_h as i32).to_le_bytes());
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&24u16.to_le_bytes());
    out[30..54].fill(0);

    let mut p = 54usize;
    for row_inv in 0..dst_h {
        let dy = dst_h - 1 - row_inv;
        for dx in 0..dst_w {
            let px = read_rgb(dx * step, dy * step);
            out[p] = (px & 0xFF) as u8;
            out[p + 1] = ((px >> 8) & 0xFF) as u8;
            out[p + 2] = ((px >> 16) & 0xFF) as u8;
            p += 3;
        }
        while p % 4 != 54 % 4 {
            out[p] = 0;
            p += 1;
        }
    }
    // Zero any alignment padding bytes cleanly
    Ok((dst_w as u16, dst_h as u16, total_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_filenames_skip_existing_collisions() {
        let mut st = ScreenshotState::new();
        let mut n1 = [0u8; 24];
        let (id1, len1) = st.allocate_unique_filename(ScreenshotFormat::QoiCompact, &mut n1);
        assert_eq!((id1, &n1[..len1 as usize]), (1, b"shot_0001.qoi".as_slice()));

        let mut e = ScreenshotEntry::empty();
        e.id = 2;
        e.active = true;
        e.filename_len = format_unique_filename(2, ScreenshotFormat::QoiCompact, &mut e.filename);
        st.record_entry(e);

        let mut n3 = [0u8; 24];
        let (id3, len3) = st.allocate_unique_filename(ScreenshotFormat::QoiCompact, &mut n3);
        assert_eq!(id3, 3);
        assert_eq!(&n3[..len3 as usize], b"shot_0003.qoi".as_slice());
    }

    #[test]
    fn qoi_and_bmp24_streaming_encoders_produce_valid_images() {
        let mut out = [0u8; 4096];
        let mut img = [0u32; 8 * 8];
        for y in 0..8 {
            for x in 0..8 {
                img[y * 8 + x] = if x < 4 { 0x00112233 } else { 0x00FFAA00 + (y as u32) };
            }
        }
        let (qw, qh, qlen) = encode_qoi_from_reader(8, 8, 1, |x, y| img[y * 8 + x], &mut out).unwrap();
        assert_eq!((qw, qh), (8, 8));
        assert_eq!(&out[0..4], b"qoif");
        assert_eq!(&out[qlen - 8..qlen], &[0, 0, 0, 0, 0, 0, 0, 1]);

        let (bw, bh, blen) = encode_bmp24_from_reader(8, 8, 1, |x, y| img[y * 8 + x], &mut out).unwrap();
        assert_eq!((bw, bh), (8, 8));
        assert_eq!(&out[0..2], b"BM");
        assert_eq!(blen, 54 + 8 * 24);
    }

    #[test]
    fn screenshot_state_block_roundtrips_settings_and_gallery() {
        let mut s1 = ScreenshotState::new();
        s1.format = ScreenshotFormat::Bmp24;
        s1.shortcut = ScreenshotShortcut::AssistantAndVolUp;
        s1.notify_enabled = false;
        let mut e = ScreenshotEntry::empty();
        e.id = 4;
        e.active = true;
        e.filename_len = format_unique_filename(4, ScreenshotFormat::Bmp24, &mut e.filename);
        e.width = 540;
        e.height = 1230;
        e.byte_len = 99_000;
        e.crc32c = 0xDEAD_BEEF;
        e.persisted = true;
        s1.record_entry(e);

        let mut blk = [0u8; SHOTS_BLOCK_BYTES];
        s1.serialize_block(&mut blk);

        let mut s2 = ScreenshotState::new();
        assert_eq!(s2.deserialize_block(&blk).unwrap(), 1);
        assert_eq!(s2.format, ScreenshotFormat::Bmp24);
        assert_eq!(s2.shortcut, ScreenshotShortcut::AssistantAndVolUp);
        assert!(!s2.notify_enabled);
        assert_eq!(s2.find(4).unwrap().filename_str(), "shot_0004.bmp");
        assert_eq!(s2.find(4).unwrap().crc32c, 0xDEAD_BEEF);
    }

    #[test]
    fn qoi_and_bmp24_decode_populates_crisp_preview_cache() {
        let mut out = [0u8; 4096];
        let (qw, qh, qlen) = encode_qoi_from_reader(
            16,
            16,
            1,
            |x, y| if x < 8 && y < 8 { 0x00FF0000 } else { 0x000080FF },
            &mut out,
        )
        .unwrap();
        assert_eq!((qw, qh), (16, 16));
        decode_qoi_or_bmp24_into_preview(77, 0x1234, &out[..qlen]).unwrap();
        assert!(preview_cache_matches(77, 0x1234));
        let mut row0 = [0u32; PREVIEW_W * 2];
        read_preview_row_rgb888(0, 2, &mut row0);
        assert!(row0[0] & 0xFF0000 > 0xE00000);
        assert!(row0[PREVIEW_W * 2 - 1] & 0x0000FF > 0xE0);

        let (_, _, blen) = encode_bmp24_from_reader(
            16,
            16,
            1,
            |x, _y| if x < 8 { 0x0000FF00 } else { 0x000000FF },
            &mut out,
        )
        .unwrap();
        decode_qoi_or_bmp24_into_preview(78, 0x5678, &out[..blen]).unwrap();
        assert!(preview_cache_matches(78, 0x5678));
        invalidate_preview_cache_if_id(78);
        assert!(!preview_cache_matches(78, 0x5678));
    }
}

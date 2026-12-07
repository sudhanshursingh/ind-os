//! Native Camera Application State, Hardware Boundary, Gallery & Persistence (`D2`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Persists camera settings & latest photo/video thumbnails into 4 KiB IndFS `camera.db`.

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};
use crate::ui::components::format_u64_buf;

pub const MAX_CAMERA_ENTRIES: usize = 4;
pub const CAM_THUMB_W: usize = 24;
pub const CAM_THUMB_H: usize = 18;
pub const CAM_THUMB_LEN: usize = CAM_THUMB_W * CAM_THUMB_H; // 432 px = 864 B RGB565
pub const CAM_BLOCK_BYTES: usize = 4096;
pub const CAM_MAGIC: [u8; 4] = *b"ICAM";
pub const CAM_FORMAT_VER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraStage {
    Unavailable = 0,
    ControllerProbedSensorPending = 1,
    ReadyStreaming = 2,
}

impl CameraStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "Unavailable",
            Self::ControllerProbedSensorPending => "Camera sensor unavailable",
            Self::ReadyStreaming => "Camera Ready",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraHwSnapshot {
    pub probed: bool,
    pub gcc_clocks_on: bool,
    pub titan_gdsc_on: bool,
    pub icp_fw_ready: bool,
    pub sensor_streaming: bool,
    pub cam_cc_id_word: u32,
    pub cci0_hw_version: u32,
    pub stage: CameraStage,
    pub status_label: &'static str,
}

impl CameraHwSnapshot {
    pub const fn unprobed() -> Self {
        Self {
            probed: false,
            gcc_clocks_on: false,
            titan_gdsc_on: false,
            icp_fw_ready: false,
            sensor_streaming: false,
            cam_cc_id_word: 0,
            cci0_hw_version: 0,
            stage: CameraStage::Unavailable,
            status_label: "UNPROBED (HOST)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    Photo = 0,
    Video = 1,
    Gallery = 2,
}

impl CameraMode {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::Video,
            2 => Self::Gallery,
            _ => Self::Photo,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Photo => "Photo",
            Self::Video => "Video",
            Self::Gallery => "Gallery",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraFacing {
    RearMain = 0,
    FrontSelfie = 1,
}

impl CameraFacing {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::FrontSelfie,
            _ => Self::RearMain,
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::RearMain => Self::FrontSelfie,
            Self::FrontSelfie => Self::RearMain,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::RearMain => "Rear Camera",
            Self::FrontSelfie => "Front Camera",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashMode {
    Off = 0,
    Auto = 1,
    On = 2,
}

impl FlashMode {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::Auto,
            2 => Self::On,
            _ => Self::Off,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Auto,
            Self::Auto => Self::On,
            Self::On => Self::Off,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Flash: Off",
            Self::Auto => "Flash: Auto",
            Self::On => "Flash: On",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraError {
    SensorStreamUnavailable,
    StorageFullOrUnavailable,
    LocationDenied,
    EntryNotFound,
}

impl CameraError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::SensorStreamUnavailable => "Camera sensor/CCI stream unavailable on hardware",
            Self::StorageFullOrUnavailable => "IndFS storage unavailable for camera file",
            Self::LocationDenied => "Geotag omitted (Location off or Camera permission denied)",
            Self::EntryNotFound => "Camera gallery item not found",
        }
    }
}

pub fn format_unique_camera_filename(seq: u32, is_video: bool, out: &mut [u8; 24]) -> u8 {
    out.fill(0);
    let prefix: &[u8] = if is_video { b"vid_" } else { b"img_" };
    let ext: &[u8] = if is_video { b".vid" } else { b".qoi" };
    let mut pos = 0usize;
    for &b in prefix {
        out[pos] = b;
        pos += 1;
    }
    let mut nbuf = [0u8; 20];
    let ns = format_u64_buf(seq.max(1) as u64, &mut nbuf);
    for _ in ns.len()..4 {
        out[pos] = b'0';
        pos += 1;
    }
    for &b in ns.as_bytes() {
        if pos + ext.len() < out.len() {
            out[pos] = b;
            pos += 1;
        }
    }
    for &b in ext {
        if pos < out.len() {
            out[pos] = b;
            pos += 1;
        }
    }
    pos as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraMediaEntry {
    pub id: u32,
    pub active: bool,
    pub is_video: bool,
    pub is_hardware_sensor: bool,
    pub persisted: bool,
    pub facing: CameraFacing,
    pub filename: [u8; 24],
    pub filename_len: u8,
    pub width: u16,
    pub height: u16,
    pub byte_len: u32,
    pub crc32c: u32,
    pub has_geotag: bool,
    pub lat_e6: i32,
    pub lon_e6: i32,
    pub thumb_rgb565: [u16; CAM_THUMB_LEN],
}

impl CameraMediaEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            is_video: false,
            is_hardware_sensor: false,
            persisted: false,
            facing: CameraFacing::RearMain,
            filename: [0; 24],
            filename_len: 0,
            width: 0,
            height: 0,
            byte_len: 0,
            crc32c: 0,
            has_geotag: false,
            lat_e6: 0,
            lon_e6: 0,
            thumb_rgb565: [0; CAM_THUMB_LEN],
        }
    }

    pub fn filename_str(&self) -> &str {
        core::str::from_utf8(&self.filename[..self.filename_len as usize]).unwrap_or("img_0001.qoi")
    }
}

pub struct CameraState {
    pub mode: CameraMode,
    pub facing: CameraFacing,
    pub flash: FlashMode,
    pub zoom_pct: u16, // 100 = 1.0x, 200 = 2.0x
    pub grid_enabled: bool,
    pub geotag_enabled: bool,
    pub is_recording: bool,
    pub record_elapsed_sec: u16,
    pub entries: [CameraMediaEntry; MAX_CAMERA_ENTRIES],
    pub next_seq: u32,
    pub selected_id: Option<u32>,
    pub last_error: Option<&'static str>,
    pub last_geotag_note: &'static str,
    pub saved_crc32c: u32,
}

impl CameraState {
    pub const fn new() -> Self {
        Self {
            mode: CameraMode::Photo,
            facing: CameraFacing::RearMain,
            flash: FlashMode::Auto,
            zoom_pct: 100,
            grid_enabled: true,
            geotag_enabled: false,
            is_recording: false,
            record_elapsed_sec: 0,
            entries: [CameraMediaEntry::empty(); MAX_CAMERA_ENTRIES],
            next_seq: 1,
            selected_id: None,
            last_error: None,
            last_geotag_note: "Geotagging disabled",
            saved_crc32c: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.entries.iter().filter(|e| e.active).count()
    }

    pub fn find(&self, id: u32) -> Option<&CameraMediaEntry> {
        self.entries.iter().find(|e| e.active && e.id == id)
    }

    pub fn step_zoom(&mut self) {
        self.zoom_pct = match self.zoom_pct {
            0..=149 => 200,
            150..=399 => 400,
            _ => 100,
        };
    }

    pub fn tick_1s(&mut self) {
        if self.is_recording {
            self.record_elapsed_sec = self.record_elapsed_sec.saturating_add(1);
        }
    }

    pub fn allocate_unique_filename(&mut self, is_video: bool, out: &mut [u8; 24]) -> (u32, u8) {
        let mut seq = self.next_seq.max(1);
        for _ in 0..64 {
            let mut cand = [0u8; 24];
            let len = format_unique_camera_filename(seq, is_video, &mut cand);
            let dup = self.entries.iter().any(|e| {
                e.active && e.filename_len == len && e.filename[..len as usize] == cand[..len as usize]
            });
            if !dup {
                *out = cand;
                self.next_seq = seq.saturating_add(1).max(1);
                return (seq, len);
            }
            seq = seq.saturating_add(1).max(1);
        }
        let len = format_unique_camera_filename(seq, is_video, out);
        self.next_seq = seq.saturating_add(1).max(1);
        (seq, len)
    }

    pub fn record_entry(&mut self, entry: CameraMediaEntry) {
        let slot = self
            .entries
            .iter()
            .position(|e| !e.active)
            .unwrap_or_else(|| {
                let mut oldest = 0usize;
                for i in 1..MAX_CAMERA_ENTRIES {
                    if self.entries[i].id < self.entries[oldest].id {
                        oldest = i;
                    }
                }
                oldest
            });
        self.entries[slot] = entry;
        if self.next_seq <= entry.id {
            self.next_seq = entry.id.saturating_add(1);
        }
        self.selected_id = Some(entry.id);
        self.last_error = None;
    }

    pub fn delete_entry(&mut self, id: u32) -> Result<[u8; 24], CameraError> {
        let Some(e) = self.entries.iter_mut().find(|e| e.active && e.id == id) else {
            return Err(CameraError::EntryNotFound);
        };
        let fname = e.filename;
        *e = CameraMediaEntry::empty();
        if self.selected_id == Some(id) {
            self.selected_id = self.entries.iter().find(|x| x.active).map(|x| x.id);
        }
        Ok(fname)
    }

    pub fn serialize_block(&mut self, out: &mut [u8; CAM_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let mut p = UI_BLOCK_HDR_LEN;
        out[p] = self.mode.code();
        out[p + 1] = self.facing.code();
        out[p + 2] = self.flash.code();
        out[p + 3] = self.grid_enabled as u8;
        out[p + 4] = self.geotag_enabled as u8;
        out[p + 5] = self.count() as u8;
        out[p + 6..p + 8].copy_from_slice(&self.zoom_pct.to_le_bytes());
        out[p + 8..p + 12].copy_from_slice(&self.next_seq.to_le_bytes());
        p += 12;

        // 924 B per entry * 4 = 3696 B (+12 = 3708 B <= 4080 B payload)
        for e in self.entries.iter() {
            if !e.active || p + 924 > CAM_BLOCK_BYTES {
                continue;
            }
            out[p..p + 4].copy_from_slice(&e.id.to_le_bytes());
            out[p + 4] = e.facing.code();
            out[p + 5] = ((e.is_video as u8) << 0)
                | ((e.is_hardware_sensor as u8) << 1)
                | ((e.persisted as u8) << 2)
                | ((e.has_geotag as u8) << 3);
            out[p + 6] = e.filename_len;
            out[p + 8..p + 10].copy_from_slice(&e.width.to_le_bytes());
            out[p + 10..p + 12].copy_from_slice(&e.height.to_le_bytes());
            out[p + 12..p + 16].copy_from_slice(&e.byte_len.to_le_bytes());
            out[p + 16..p + 20].copy_from_slice(&e.crc32c.to_le_bytes());
            out[p + 20..p + 24].copy_from_slice(&e.lat_e6.to_le_bytes());
            out[p + 24..p + 28].copy_from_slice(&e.lon_e6.to_le_bytes());
            out[p + 28..p + 52].copy_from_slice(&e.filename);
            let mut tp = p + 60;
            for &px in e.thumb_rgb565.iter() {
                out[tp..tp + 2].copy_from_slice(&px.to_le_bytes());
                tp += 2;
            }
            p += 924;
        }
        let payload_len = p - UI_BLOCK_HDR_LEN;
        let _ = seal_ui_block(CAM_MAGIC, CAM_FORMAT_VER, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; CAM_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let p = verify_ui_block(CAM_MAGIC, CAM_FORMAT_VER, blk)
            .ok_or("camera_crc_or_magic_mismatch")?;
        if p.len() < 12 {
            return Err("camera_truncated");
        }
        self.mode = CameraMode::from_code(p[0]);
        self.facing = CameraFacing::from_code(p[1]);
        self.flash = FlashMode::from_code(p[2]);
        self.grid_enabled = p[3] != 0;
        self.geotag_enabled = p[4] != 0;
        let cnt = (p[5] as usize).min(MAX_CAMERA_ENTRIES);
        self.zoom_pct = u16::from_le_bytes([p[6], p[7]]).clamp(100, 400);
        self.next_seq = u32::from_le_bytes([p[8], p[9], p[10], p[11]]).max(1);
        if 12 + cnt * 924 > p.len() {
            return Err("camera_entries_corrupt");
        }
        self.entries = [CameraMediaEntry::empty(); MAX_CAMERA_ENTRIES];
        for i in 0..cnt {
            let r = &p[12 + i * 924..12 + (i + 1) * 924];
            let mut e = CameraMediaEntry::empty();
            e.id = u32::from_le_bytes([r[0], r[1], r[2], r[3]]).max(1);
            e.active = true;
            e.facing = CameraFacing::from_code(r[4]);
            e.is_video = (r[5] & 1) != 0;
            e.is_hardware_sensor = (r[5] & 2) != 0;
            e.persisted = (r[5] & 4) != 0;
            e.has_geotag = (r[5] & 8) != 0;
            e.filename_len = r[6].min(24);
            e.width = u16::from_le_bytes([r[8], r[9]]);
            e.height = u16::from_le_bytes([r[10], r[11]]);
            e.byte_len = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
            e.crc32c = u32::from_le_bytes([r[16], r[17], r[18], r[19]]);
            e.lat_e6 = i32::from_le_bytes([r[20], r[21], r[22], r[23]]);
            e.lon_e6 = i32::from_le_bytes([r[24], r[25], r[26], r[27]]);
            e.filename.copy_from_slice(&r[28..52]);
            for ti in 0..CAM_THUMB_LEN {
                let off = 60 + ti * 2;
                e.thumb_rgb565[ti] = u16::from_le_bytes([r[off], r[off + 1]]);
            }
            self.entries[i] = e;
        }
        self.selected_id = self.entries.iter().rev().find(|e| e.active).map(|e| e.id);
        Ok(cnt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_state_unique_names_zoom_and_block_roundtrip() {
        let mut cam = CameraState::new();
        cam.facing = CameraFacing::FrontSelfie;
        cam.flash = FlashMode::On;
        cam.geotag_enabled = true;
        cam.step_zoom();
        assert_eq!(cam.zoom_pct, 200);

        let mut fname = [0u8; 24];
        let (id, flen) = cam.allocate_unique_filename(false, &mut fname);
        let mut e = CameraMediaEntry::empty();
        e.id = id;
        e.active = true;
        e.facing = cam.facing;
        e.persisted = true;
        e.filename = fname;
        e.filename_len = flen;
        e.width = 128;
        e.height = 96;
        e.byte_len = 5120;
        e.has_geotag = true;
        e.lat_e6 = 28_613_900;
        e.lon_e6 = 77_209_000;
        e.thumb_rgb565[0] = 0xF800;
        cam.record_entry(e);

        let mut blk = [0u8; CAM_BLOCK_BYTES];
        cam.serialize_block(&mut blk);

        let mut restored = CameraState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 1);
        assert_eq!(restored.facing, CameraFacing::FrontSelfie);
        assert_eq!(restored.flash, FlashMode::On);
        assert!(restored.geotag_enabled);
        assert_eq!(restored.zoom_pct, 200);
        assert_eq!(restored.entries[0].filename_str(), "img_0001.qoi");
        assert_eq!(restored.entries[0].thumb_rgb565[0], 0xF800);
    }
}

//! Shared Native Screenshot Capture & Atomic Persistence Service (`B1`)
//!
//! Coordinates synchronized framebuffer readback (`shadow_fb` / scanout), QOI/BMP24 encoding,
//! atomic multi-block IndFS persistence (`write_blob_extent`), failure handling, and thumbnail generation.

#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use crate::fs::crc32::crc32c;
#[cfg(not(test))]
use crate::ui::screenshot::{decode_qoi_or_bmp24_into_preview, preview_cache_matches};
use crate::ui::screenshot::{
    capture_preview_from_reader, encode_bmp24_from_reader, encode_qoi_from_reader,
    sample_thumbnail_rgb565, ScreenshotEntry, ScreenshotError, ScreenshotFormat,
    ScreenshotSaveLocation, ScreenshotState, THUMB_LEN,
};

pub const MAX_SHOT_ENCODE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureOutcome {
    pub entry: ScreenshotEntry,
    pub persisted_to_disk: bool,
}

pub fn classify_storage_err(err: &str) -> ScreenshotError {
    if err.contains("EROFS") || err.contains("WriteProtected") || err.contains("read-only") {
        ScreenshotError::StorageReadOnly
    } else if err.contains("Inode table full") {
        ScreenshotError::StorageInodeTableFull
    } else if err.contains("ENOSPC") {
        ScreenshotError::StorageOutOfSpace
    } else if err.contains("EIO") || err.contains("ETIMEDOUT") {
        ScreenshotError::StorageIoError
    } else if err.contains("ENODEV") || err.contains("unavailable") {
        ScreenshotError::StorageNotMounted
    } else {
        ScreenshotError::StorageFullOrUnavailable
    }
}

/// Captures directly from a synchronized pixel source `(x, y) -> 0x00RRGGBB`, compresses without
/// intermediate full-screen allocation, generates a preview thumbnail, and optionally persists atomically.
pub fn capture_from_pixel_reader<F, S>(
    state: &mut ScreenshotState,
    src_w: usize,
    src_h: usize,
    timestamp_sec: i64,
    mut read_rgb: F,
    mut save_blob: S,
) -> Result<CaptureOutcome, ScreenshotError>
where
    F: FnMut(usize, usize) -> u32,
    S: FnMut(&str, &[u8]) -> Result<u32, &'static str>,
{
    if src_w == 0 || src_h == 0 {
        state.last_error = Some(ScreenshotError::FramebufferUnavailable.label());
        return Err(ScreenshotError::FramebufferUnavailable);
    }

    let fmt = state.format;
    let mut fname = [0u8; 24];
    let (seq_id, flen) = state.allocate_unique_filename(fmt, &mut fname);

    let mut thumb = [0u16; THUMB_LEN];
    sample_thumbnail_rgb565(src_w, src_h, &mut read_rgb, &mut thumb);

    let mut out_buf = vec![0u8; MAX_SHOT_ENCODE_BYTES];
    let scale = fmt.scale_div();
    let encoded = match fmt {
        ScreenshotFormat::QoiFull | ScreenshotFormat::QoiCompact => {
            encode_qoi_from_reader(src_w, src_h, scale, &mut read_rgb, &mut out_buf)
        }
        ScreenshotFormat::Bmp24 => {
            encode_bmp24_from_reader(src_w, src_h, scale, &mut read_rgb, &mut out_buf)
        }
    };

    let (w, h, len) = match encoded {
        Ok(tuple) => tuple,
        Err(e) => {
            state.last_error = Some(e.label());
            return Err(e);
        }
    };

    let payload = &out_buf[..len];
    let sum = crc32c(payload);
    let fname_str = core::str::from_utf8(&fname[..flen as usize]).unwrap_or("shot.qoi");

    let mut persisted = false;
    if state.save_location == ScreenshotSaveLocation::IndFsScreenshots {
        match save_blob(fname_str, payload) {
            Ok(_) => persisted = true,
            Err(err_msg) => {
                // Never commit an incomplete file; classify exact storage failure reason clearly.
                let classified = classify_storage_err(err_msg);
                state.last_error = Some(classified.label());
                return Err(classified);
            }
        }
    }

    let entry = ScreenshotEntry {
        id: seq_id,
        active: true,
        filename: fname,
        filename_len: flen,
        format: fmt,
        width: w,
        height: h,
        byte_len: len as u32,
        crc32c: sum,
        timestamp_sec,
        persisted,
        thumb_rgb565: thumb,
    };
    capture_preview_from_reader(seq_id, sum, src_w, src_h, &mut read_rgb);
    state.record_entry(entry);

    Ok(CaptureOutcome {
        entry,
        persisted_to_disk: persisted,
    })
}

/// Lazily reads a persisted QOI/BMP24 screenshot from IndFS into the crisp `144x328` preview slab.
#[cfg(not(test))]
pub fn hydrate_preview_from_indfs(entry: &ScreenshotEntry) -> bool {
    if !entry.active || !entry.persisted || entry.byte_len == 0 {
        return false;
    }
    if preview_cache_matches(entry.id, entry.crc32c) {
        return true;
    }
    let fname = entry.filename_str();
    if fname.is_empty() {
        return false;
    }
    let cap = (entry.byte_len as usize).clamp(64, MAX_SHOT_ENCODE_BYTES);
    let mut raw = vec![0u8; cap];
    let Ok(read_len) = crate::fs::persist::read_named_blob_into(fname, &mut raw) else {
        return false;
    };
    decode_qoi_or_bmp24_into_preview(entry.id, entry.crc32c, &raw[..read_len.min(cap)]).is_ok()
}

#[cfg(not(test))]
pub fn capture_from_kernel_surface<F>(
    state: &mut ScreenshotState,
    src_w: usize,
    src_h: usize,
    timestamp_sec: i64,
    read_rgb: F,
) -> Result<CaptureOutcome, ScreenshotError>
where
    F: FnMut(usize, usize) -> u32,
{
    capture_from_pixel_reader(state, src_w, src_h, timestamp_sec, read_rgb, |name, data| {
        crate::fs::persist::save_named_blob(name, data)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_capture_prevents_partial_writes_on_storage_failure() {
        let mut st = ScreenshotState::new();
        st.format = ScreenshotFormat::QoiCompact;
        st.save_location = ScreenshotSaveLocation::IndFsScreenshots;

        let err = capture_from_pixel_reader(
            &mut st,
            16,
            16,
            1000,
            |x, _| if x < 8 { 0x00102030 } else { 0x00405060 },
            |_, _| Err("ENOSPC: Out of blocks"),
        )
        .unwrap_err();
        assert_eq!(err, ScreenshotError::StorageOutOfSpace);
        assert_eq!(st.count(), 0, "Failed write must not register partial screenshot");
        assert_eq!(classify_storage_err("ENODEV: Persistent storage unavailable"), ScreenshotError::StorageNotMounted);
        assert_eq!(classify_storage_err("EROFS: Medium read-only"), ScreenshotError::StorageReadOnly);
        assert_eq!(classify_storage_err("ENOSPC: Inode table full"), ScreenshotError::StorageInodeTableFull);
        assert_eq!(classify_storage_err("EIO: UFS write error"), ScreenshotError::StorageIoError);

        let ok = capture_from_pixel_reader(
            &mut st,
            16,
            16,
            1001,
            |x, _| if x < 8 { 0x00102030 } else { 0x00405060 },
            |_name, data| {
                assert_eq!(&data[0..4], b"qoif");
                Ok(1)
            },
        )
        .unwrap();
        assert!(ok.persisted_to_disk);
        assert_eq!(st.count(), 1);
    }
}

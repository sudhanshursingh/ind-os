//! Shared Native Screenshot Capture & Atomic Persistence Service (`B1`)
//!
//! Coordinates synchronized framebuffer readback (`shadow_fb` / scanout), QOI/BMP24 encoding,
//! atomic multi-block IndFS persistence (`write_blob_extent`), failure handling, and thumbnail generation.

#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use crate::fs::crc32::crc32c;
use crate::ui::screenshot::{
    encode_bmp24_from_reader, encode_qoi_from_reader, sample_thumbnail_rgb565, ScreenshotEntry,
    ScreenshotError, ScreenshotFormat, ScreenshotSaveLocation, ScreenshotState, THUMB_LEN,
};

pub const MAX_SHOT_ENCODE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureOutcome {
    pub entry: ScreenshotEntry,
    pub persisted_to_disk: bool,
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
            Err(_) => {
                // Never commit an incomplete file; if storage is unavailable/full fail clearly.
                state.last_error = Some(ScreenshotError::StorageFullOrUnavailable.label());
                return Err(ScreenshotError::StorageFullOrUnavailable);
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
    state.record_entry(entry);

    Ok(CaptureOutcome {
        entry,
        persisted_to_disk: persisted,
    })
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
            |_, _| Err("ENOSPC"),
        )
        .unwrap_err();
        assert_eq!(err, ScreenshotError::StorageFullOrUnavailable);
        assert_eq!(st.count(), 0, "Failed write must not register partial screenshot");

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

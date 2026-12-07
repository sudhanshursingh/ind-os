//! Shared Native Camera System Service (`D2`)
//!
//! Coordinates camera capture with:
//! - Hardware HAL honesty (`camera_hanoip` — never fakes live CSI sensor frames)
//! - Shared Audio Service (`AudioClientKind::CameraShutter`)
//! - Shared Location Service (`LocationAppId::Camera` permission-gated geotagging)
//! - Shared Lossless QOI Image Encoder + Atomic IndFS extent persistence

#![forbid(unsafe_code)]

use crate::ui::audio_service::{AudioClientKind, RingtoneId};
use crate::ui::camera::{
    CameraError, CameraHwSnapshot, CameraMediaEntry, CameraState, CAM_THUMB_H, CAM_THUMB_LEN,
    CAM_THUMB_W,
};
use crate::ui::location::{LocationAppId, LocationState};
use crate::ui::screenshot::encode_qoi_from_reader;
use crate::ui::settings_store::AudioStreamKind;

fn crc32c_bytes(data: &[u8]) -> u32 {
    crate::ui::app_runtime::crc32c(data)
}

#[inline]
fn rgb888_to_rgb565(rgb: u32) -> u16 {
    let r = ((rgb >> 19) & 0x1F) as u16;
    let g = ((rgb >> 10) & 0x3F) as u16;
    let b = ((rgb >> 3) & 0x1F) as u16;
    (r << 11) | (g << 5) | b
}

pub fn refresh_hardware_status() -> CameraHwSnapshot {
    crate::hal::platform::camera_hanoip::probe_and_init().to_ui_snapshot()
}

pub fn snapshot() -> CameraHwSnapshot {
    crate::hal::platform::camera_hanoip::report().to_ui_snapshot()
}

fn capture_frame_common<F, W>(
    cam: &mut CameraState,
    loc: &mut LocationState,
    hw: CameraHwSnapshot,
    allow_diagnostic_pattern: bool,
    now_ms: u64,
    timestamp_sec: i64,
    mut read_sensor_px: F,
    mut write_blob: W,
) -> Result<CameraMediaEntry, CameraError>
where
    F: FnMut(usize, usize) -> u32,
    W: FnMut(&str, &[u8]) -> Result<usize, &'static str>,
{
    if !allow_diagnostic_pattern && !hw.sensor_streaming {
        cam.last_error = Some(hw.status_label);
        return Err(CameraError::SensorStreamUnavailable);
    }

    let width = 128usize;
    let height = 96usize;
    let mut qoi_buf = [0u8; 40_960];
    let (_, _, byte_len) = encode_qoi_from_reader(
        width,
        height,
        1,
        |x, y| {
            if hw.sensor_streaming && !allow_diagnostic_pattern {
                read_sensor_px(x, y)
            } else {
                // Explicit SM7150 ISP Calibration Test Pattern (never disguised as live CSI feed)
                let band = ((x / 16) + (y / 16)) & 7;
                match band {
                    0 => 0x00FF_FFFF,
                    1 => 0x00FF_D400,
                    2 => 0x0022_D3EE,
                    3 => 0x0010_B981,
                    4 => 0x00F4_3F5E,
                    5 => 0x00F9_7316,
                    6 => 0x0025_63EB,
                    _ => 0x000F_172A,
                }
            }
        },
        &mut qoi_buf,
    )
    .map_err(|_| CameraError::StorageFullOrUnavailable)?;

    let mut fname = [0u8; 24];
    let (id, flen) = cam.allocate_unique_filename(false, &mut fname);
    let fname_s = core::str::from_utf8(&fname[..flen as usize]).unwrap_or("img_0001.qoi");

    write_blob(fname_s, &qoi_buf[..byte_len]).map_err(|_| CameraError::StorageFullOrUnavailable)?;

    // Play camera shutter chime via shared AudioService
    let _ = crate::services::audio::request_chime(
        AudioClientKind::CameraShutter,
        AudioStreamKind::Media,
        RingtoneId::AuroraChime,
        now_ms,
        Some(120),
    );

    // Optional Geotagging strictly gated by Location Master + Per-App Camera Permission
    let (has_geotag, lat_e6, lon_e6) = if cam.geotag_enabled {
        match crate::services::location::request_fix_for_app(
            loc,
            LocationAppId::Camera,
            true,
            timestamp_sec,
        ) {
            Ok(fix) => {
                cam.last_geotag_note = "Location tagged";
                (true, fix.lat_e6, fix.lon_e6)
            }
            Err(e) => {
                cam.last_geotag_note = e.label();
                (false, 0, 0)
            }
        }
    } else {
        cam.last_geotag_note = "Geotagging disabled";
        (false, 0, 0)
    };

    let mut thumb = [0u16; CAM_THUMB_LEN];
    for ty in 0..CAM_THUMB_H {
        let sy = (ty * height) / CAM_THUMB_H;
        for tx in 0..CAM_THUMB_W {
            let sx = (tx * width) / CAM_THUMB_W;
            let px = if hw.sensor_streaming && !allow_diagnostic_pattern {
                read_sensor_px(sx, sy)
            } else {
                let band = ((sx / 16) + (sy / 16)) & 7;
                match band {
                    0 => 0x00FF_FFFF,
                    1 => 0x00FF_D400,
                    2 => 0x0022_D3EE,
                    3 => 0x0010_B981,
                    4 => 0x00F4_3F5E,
                    5 => 0x00F9_7316,
                    6 => 0x0025_63EB,
                    _ => 0x000F_172A,
                }
            };
            thumb[ty * CAM_THUMB_W + tx] = rgb888_to_rgb565(px);
        }
    }

    let entry = CameraMediaEntry {
        id,
        active: true,
        is_video: false,
        is_hardware_sensor: hw.sensor_streaming && !allow_diagnostic_pattern,
        persisted: true,
        facing: cam.facing,
        filename: fname,
        filename_len: flen,
        width: width as u16,
        height: height as u16,
        byte_len: byte_len as u32,
        crc32c: crc32c_bytes(&qoi_buf[..byte_len]),
        has_geotag,
        lat_e6,
        lon_e6,
        thumb_rgb565: thumb,
    };
    cam.record_entry(entry);
    Ok(entry)
}

/// Primary photo capture: strictly requires live MIPI CSI/sensor streaming (`hw.sensor_streaming`).
pub fn capture_photo_with<F, W>(
    cam: &mut CameraState,
    loc: &mut LocationState,
    hw: CameraHwSnapshot,
    now_ms: u64,
    timestamp_sec: i64,
    read_sensor_px: F,
    write_blob: W,
) -> Result<CameraMediaEntry, CameraError>
where
    F: FnMut(usize, usize) -> u32,
    W: FnMut(&str, &[u8]) -> Result<usize, &'static str>,
{
    capture_frame_common(cam, loc, hw, false, now_ms, timestamp_sec, read_sensor_px, write_blob)
}

/// Explicit ISP calibration pattern capture for testing Gallery, QOI, Geotag, Shutter & IndFS when sensor is offline.
pub fn capture_diagnostic_pattern_with<W>(
    cam: &mut CameraState,
    loc: &mut LocationState,
    hw: CameraHwSnapshot,
    now_ms: u64,
    timestamp_sec: i64,
    write_blob: W,
) -> Result<CameraMediaEntry, CameraError>
where
    W: FnMut(&str, &[u8]) -> Result<usize, &'static str>,
{
    capture_frame_common(cam, loc, hw, true, now_ms, timestamp_sec, |_, _| 0, write_blob)
}

#[cfg(not(test))]
pub fn capture_photo_kernel(
    cam: &mut CameraState,
    loc: &mut LocationState,
    now_ms: u64,
    timestamp_sec: i64,
) -> Result<CameraMediaEntry, CameraError> {
    let hw = snapshot();
    capture_photo_with(cam, loc, hw, now_ms, timestamp_sec, |_, _| 0, |name, data| {
        crate::fs::persist::save_named_blob(name, data).map(|_| data.len())
    })
}

#[cfg(not(test))]
pub fn capture_diagnostic_pattern_kernel(
    cam: &mut CameraState,
    loc: &mut LocationState,
    now_ms: u64,
    timestamp_sec: i64,
) -> Result<CameraMediaEntry, CameraError> {
    let hw = snapshot();
    capture_diagnostic_pattern_with(cam, loc, hw, now_ms, timestamp_sec, |name, data| {
        crate::fs::persist::save_named_blob(name, data).map(|_| data.len())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::location::{LocationFixSample, LocationProviderKind};

    #[test]
    fn camera_service_gates_missing_sensor_and_enforces_location_permission_on_test_pattern() {
        let mut cam = CameraState::new();
        let mut loc = LocationState::new();
        let unavail = CameraHwSnapshot::unprobed();
        assert_eq!(
            capture_photo_with(&mut cam, &mut loc, unavail, 100, 1000, |_, _| 0, |_, _| Ok(1)),
            Err(CameraError::SensorStreamUnavailable)
        );

        // Diagnostic pattern works with Location denied -> no geotag
        cam.geotag_enabled = true;
        let e1 = capture_diagnostic_pattern_with(&mut cam, &mut loc, unavail, 200, 1001, |n, d| {
            assert_eq!(n, "img_0001.qoi");
            assert!(d.starts_with(b"qoif"));
            Ok(d.len())
        })
        .unwrap();
        assert!(!e1.is_hardware_sensor);
        assert!(!e1.has_geotag);

        // Grant Location master + Camera permission + verified fix -> geotag recorded!
        loc.enabled = true;
        loc.set_app_permission(LocationAppId::Camera, true);
        let _ = crate::services::location::update_hardware_probe(
            true,
            true,
            true,
            true,
            Some(LocationFixSample {
                valid: true,
                lat_e6: 28_613_900,
                lon_e6: 77_209_000,
                alt_m_tenths: 2160,
                accuracy_m: 8,
                satellites_used: 9,
                provider: LocationProviderKind::AssistedGnss,
                timestamp_sec: 1002,
            }),
        );
        let e2 = capture_diagnostic_pattern_with(&mut cam, &mut loc, unavail, 300, 1002, |n, d| {
            assert_eq!(n, "img_0002.qoi");
            Ok(d.len())
        })
        .unwrap();
        assert!(e2.has_geotag);
        assert_eq!(e2.lat_e6, 28_613_900);
        crate::services::audio::stop_client(AudioClientKind::CameraShutter);
    }
}

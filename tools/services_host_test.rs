//! Host test runner for Ind OS kernel system services & pure platform HAL logic.
//!
//! Compiles `kernel/src/ui`, `kernel/src/hal/platform/{audio_hanoip, ...}`, and
//! `kernel/src/services/*` directly with `rustc --edition 2021 --test` using a minimal
//! std `Mutex`-backed `Spinlock` stub so real service/decoder/HAL logic runs on the host.

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

pub mod sync {
    use super::{Mutex, MutexGuard};

    pub mod spinlock {
        pub use std::sync::MutexGuard as SpinlockGuard;
    }

    pub struct Spinlock<T> {
        inner: Mutex<T>,
    }

    impl<T> Spinlock<T> {
        pub const fn new(v: T) -> Self {
            Self { inner: Mutex::new(v) }
        }

        pub fn lock(&self) -> MutexGuard<'_, T> {
            self.inner.lock().unwrap_or_else(|e| e.into_inner())
        }
    }
}

#[path = "../kernel/src/hal/platform/audio_hanoip.rs"]
pub mod host_audio_hanoip;
#[path = "../kernel/src/hal/platform/battery_hanoip.rs"]
pub mod host_battery_hanoip;
#[path = "../kernel/src/hal/platform/camera_hanoip.rs"]
pub mod host_camera_hanoip;

pub mod hal {
    pub mod platform {
        pub use crate::host_audio_hanoip as audio_hanoip;
        pub use crate::host_battery_hanoip as battery_hanoip;
        pub use crate::host_camera_hanoip as camera_hanoip;
    }
}

#[path = "../kernel/src/audit/sha256.rs"]
pub mod host_audit_sha256;

pub mod audit {
    pub use crate::host_audit_sha256 as sha256;
}

#[path = "../kernel/src/ui/mod.rs"]
pub mod ui;

#[path = "../kernel/src/fs/block.rs"]
pub mod host_fs_block;
#[path = "../kernel/src/fs/crc32.rs"]
pub mod host_fs_crc32;
#[path = "../kernel/src/fs/journal.rs"]
pub mod host_fs_journal;
#[path = "../kernel/src/fs/indfs.rs"]
pub mod host_fs_indfs;

pub mod fs {
    pub use crate::host_fs_block as block;
    pub use crate::host_fs_crc32 as crc32;
    pub use crate::host_fs_indfs as indfs;
    pub use crate::host_fs_journal as journal;
}

#[path = "../kernel/src/drivers/bt_obex.rs"]
pub mod host_bt_obex;

pub mod drivers {
    pub use crate::host_bt_obex as bt_obex;
}

#[path = "../kernel/src/services/mod.rs"]
pub mod services;

#[cfg(test)]
mod host_service_integration_tests {
    use super::*;
    use std::sync::Mutex;
    use crate::ui::{AudioClientKind, AudioOutputRoute, AudioPlaybackState, RingtoneId, SoundMode};
    use crate::ui::settings_store::AudioStreamKind;

    static GLOBAL_SVC_GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn shared_audio_service_focus_and_pcm_ring_integration() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        services::audio::sync_policy(SoundMode::Sound, 80, 90, 95, AudioOutputRoute::Speaker, false);
        let base_completions = services::audio::snapshot().completion_count;
        let sid = services::audio::request_chime(
            AudioClientKind::SystemTest,
            AudioStreamKind::Media,
            RingtoneId::AuroraChime,
            1000,
            Some(500),
        )
        .expect("chime should start under Sound mode");
        let snap = services::audio::snapshot();
        assert_eq!(snap.playback_state, AudioPlaybackState::Playing);
        assert_eq!(snap.active_client, Some(AudioClientKind::SystemTest));
        assert!(snap.pcm_frames_mixed > 0);

        let (mixed, peak, valid) = hal::platform::audio_hanoip::pcm_ring_stats();
        assert!(mixed > 0);
        assert!(peak > 0);
        assert!(valid > 0);

        services::audio::stop_session(sid, true).unwrap();
        let snap_after = services::audio::snapshot();
        // Without ADSP PCM active, software synthesis completed into PCM ring while honestly exposing HW limitation.
        assert_eq!(snap_after.playback_state, crate::ui::AudioPlaybackState::Error);
        assert_eq!(snap_after.last_error, Some(crate::ui::AudioError::HardwareUnavailable));
        assert_eq!(snap_after.completion_count, base_completions + 1);
    }

    #[test]
    fn shared_battery_service_updates_snapshot_and_alerts_honestly() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let _ = services::battery::update_from_readings(
            false, false, None, None, None, None, false, 0, 0, 0, 0, 0,
        );
        let unp = services::battery::snapshot();
        assert!(!unp.telemetry_valid);
        assert_eq!(unp.soc_pct, None);

        let (snap, alert) = services::battery::update_from_readings(
            true, true, Some(4150), Some(5040), Some(78), Some(295), true, 2, 1 << 3, 0, 0, 1,
        );
        assert!(snap.telemetry_valid);
        assert_eq!(snap.soc_pct, Some(78));
        assert_eq!(snap.charging_source, crate::ui::ChargingSource::AcDcp);
        assert_eq!(alert, None);

        let (low_snap, low_alert) = services::battery::update_from_readings(
            true, true, Some(3460), None, Some(15), Some(260), false, 7, 0, 0, 0, 1,
        );
        assert_eq!(low_snap.alert_level, crate::ui::BatteryAlertLevel::Low);
        assert_eq!(low_alert, Some(crate::ui::BatteryAlertLevel::Low));
    }

    #[test]
    fn shared_alarm_service_triggers_shared_audio_session() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        services::audio::sync_policy(
            crate::ui::SoundMode::Silent,
            70,
            80,
            90,
            crate::ui::AudioOutputRoute::Speaker,
            false,
        );
        services::alarm::trigger_alarm_audio(crate::ui::RingtoneId::MidnightBell, 5000);
        let asnap = services::audio::snapshot();
        // Critical ClockAlarm bypasses Silent policy cleanly through shared AudioService
        assert_eq!(asnap.playback_state, crate::ui::AudioPlaybackState::Playing);
        assert_eq!(asnap.active_client, Some(crate::ui::AudioClientKind::ClockAlarm));
        services::alarm::stop_alarm_audio();
    }

    struct SimDisk {
        blocks: Vec<[u8; 4096]>,
    }

    impl SimDisk {
        fn new(n: usize) -> Self {
            Self {
                blocks: vec![[0u8; 4096]; n],
            }
        }
    }

    impl fs::block::BlockDevice for SimDisk {
        fn read_block(&self, block_idx: u64, buf: &mut [u8; 4096]) -> Result<(), &'static str> {
            let b = self.blocks.get(block_idx as usize).ok_or("out_of_range")?;
            *buf = *b;
            Ok(())
        }
        fn write_block(&mut self, block_idx: u64, buf: &[u8; 4096]) -> Result<(), &'static str> {
            let b = self.blocks.get_mut(block_idx as usize).ok_or("out_of_range")?;
            *b = *buf;
            Ok(())
        }
        fn block_count(&self) -> u64 {
            self.blocks.len() as u64
        }
    }

    #[test]
    fn screenshot_service_qoi_and_bmp_survive_indfs_remount() {
        let mut disk = SimDisk::new(256);
        let mut indfs = fs::indfs::IndFs::format(&mut disk).expect("format 256-blk disk");
        let free_before = indfs.free_data_blocks_estimate();
        assert!(free_before >= 230);

        let mut shots = crate::ui::ScreenshotState::new();
        shots.format = crate::ui::ScreenshotFormat::QoiCompact;
        shots.save_location = crate::ui::ScreenshotSaveLocation::IndFsScreenshots;

        let outcome = services::screenshot::capture_from_pixel_reader(
            &mut shots,
            64,
            128,
            1700000000,
            |x, y| {
                let r = ((x * 4) & 0xFF) as u32;
                let g = ((y * 2) & 0xFF) as u32;
                let b = (((x ^ y) * 3) & 0xFF) as u32;
                (r << 16) | (g << 8) | b
            },
            |name, data| {
                assert!(data.starts_with(b"qoif"));
                assert!(data.len() > 4096, "test multi-block extent allocation");
                indfs.write_blob_extent(&mut disk, name, data)
            },
        )
        .expect("qoi screenshot capture + extent persist");
        assert!(outcome.persisted_to_disk);
        let fname = outcome.entry.filename_str().to_string();
        assert_eq!(outcome.entry.width, 32);
        assert_eq!(outcome.entry.height, 64);

        // Also capture a BMP24 screenshot (unique name)
        shots.format = crate::ui::ScreenshotFormat::Bmp24;
        let bmp_out = services::screenshot::capture_from_pixel_reader(
            &mut shots,
            40,
            40,
            1700000010,
            |x, y| ((x as u32 * 8) << 16) | ((y as u32 * 8) << 8) | 0x44,
            |name, data| {
                assert!(data.starts_with(b"BM"));
                indfs.write_blob_extent(&mut disk, name, data)
            },
        )
        .expect("bmp screenshot capture + extent persist");
        assert_ne!(bmp_out.entry.filename_str(), fname);
        indfs.sync_clean(&mut disk).expect("clean sync");

        // Reboot simulation: drop IndFs, remount from SimDisk, verify intact bytes & CRC32C
        drop(indfs);
        let mut mounted = fs::indfs::IndFs::mount(&mut disk).expect("remount");
        let sz = mounted.file_size(&fname).expect("qoi file present after reboot");
        assert_eq!(sz as u32, outcome.entry.byte_len);
        let mut readback = vec![0u8; sz];
        let got = mounted.read_blob_into(&disk, &fname, &mut readback).expect("crc32c verified read");
        assert_eq!(got, sz);
        assert_eq!(fs::crc32::crc32c(&readback), outcome.entry.crc32c);

        // Delete frees contiguous extent blocks back cleanly
        let deleted = mounted.delete_file(&mut disk, &fname).expect("delete qoi");
        assert!(deleted);
        assert!(mounted.file_size(&fname).is_none());
    }

    #[test]
    fn shared_location_service_honesty_and_permission_enforcement() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let st_unavail = services::location::update_hardware_probe(false, false, true, false, None);
        assert!(!st_unavail.qmi_loc_online);

        let mut loc = crate::ui::LocationState::new();
        loc.enabled = true;
        loc.set_app_permission(crate::ui::LocationAppId::Camera, true);
        let err = services::location::request_fix_for_app(
            &mut loc,
            crate::ui::LocationAppId::Camera,
            true,
            2000,
        )
        .unwrap_err();
        assert_eq!(err, crate::ui::LocationError::HardwareProviderUnavailable);
        assert!(!loc.last_fix.valid);

        let sample = crate::ui::LocationFixSample {
            valid: true,
            lat_e6: 28_613_900,
            lon_e6: 77_209_000,
            alt_m_tenths: 2160,
            accuracy_m: 10,
            satellites_used: 8,
            provider: crate::ui::LocationProviderKind::AssistedGnss,
            timestamp_sec: 1700000555,
        };
        let _ = services::location::update_hardware_probe(true, true, true, true, Some(sample));
        let got = services::location::request_fix_for_app(
            &mut loc,
            crate::ui::LocationAppId::Camera,
            true,
            2001,
        )
        .expect("deliver valid QMI LOC fix");
        assert_eq!(got.lat_e6, 28_613_900);
        assert_eq!(got.lon_e6, 77_209_000);
    }

    #[test]
    fn comms_net_telephony_and_messaging_services_integration() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let net = services::net::update_from_wireless_state(
            true, false, true, true, [192, 168, 10, 88], "Bound", true, false, true, "HID/A2DP",
        );
        assert_eq!(net.wifi_ipv4, [192, 168, 10, 88]);
        assert!(net.bt_connected);
        assert_eq!(services::net::check_external_transport_ready(), Ok([192, 168, 10, 88]));

        let _ = services::telephony::update_from_modem_probe(
            false, false, false, false, false, 0, None, b"",
        );
        assert_eq!(
            services::telephony::dial_call("100", 123),
            Err(services::telephony::TelephonyError::VoiceServiceOffline)
        );
        let _ = services::messaging::update_from_modem(false, false);
        let (err, pdu_len) = services::messaging::submit_sms("+919876543210", "IndOS Sprint B", 3).unwrap_err();
        assert_eq!(err, services::messaging::SmsSendError::WmsServiceOffline);
        assert!(pdu_len > 10);
    }

    #[test]
    fn c_sprint_music_phone_messages_ind_store_pkgmgr_and_indfs() {
        use std::cell::RefCell;

        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        services::audio::sync_policy(SoundMode::Sound, 80, 80, 85, AudioOutputRoute::Speaker, false);

        // 1. Genuine WAV file decode -> IndFS blob -> Music Player PCM synthesis into AudioService
        let mut wav = vec![0u8; 44 + 64];
        wav[0..4].copy_from_slice(b"RIFF");
        wav[4..8].copy_from_slice(&((36 + 64) as u32).to_le_bytes());
        wav[8..12].copy_from_slice(b"WAVE");
        wav[12..16].copy_from_slice(b"fmt ");
        wav[16..20].copy_from_slice(&16u32.to_le_bytes());
        wav[20..22].copy_from_slice(&1u16.to_le_bytes());
        wav[22..24].copy_from_slice(&2u16.to_le_bytes());
        wav[24..28].copy_from_slice(&48_000u32.to_le_bytes());
        wav[28..32].copy_from_slice(&(48_000u32 * 4).to_le_bytes());
        wav[32..34].copy_from_slice(&4u16.to_le_bytes());
        wav[34..36].copy_from_slice(&16u16.to_le_bytes());
        wav[36..40].copy_from_slice(b"data");
        wav[40..44].copy_from_slice(&(64u32).to_le_bytes());

        let disk = RefCell::new(SimDisk::new(256));
        let indfs = RefCell::new(fs::indfs::IndFs::format(&mut *disk.borrow_mut()).expect("format IndFS"));
        {
            let mut d = disk.borrow_mut();
            indfs.borrow_mut().write_blob_extent(&mut *d, "track1.wav", &wav).expect("save track1.wav");
        }
        let mut read_wav = vec![0u8; wav.len()];
        let n = indfs.borrow().read_blob_into(&*disk.borrow(), "track1.wav", &mut read_wav).unwrap();
        let mut music = crate::ui::music::MusicPlayerState::new();
        let fmt = services::music::register_decoded_media_blob(&mut music, "track1.wav", "IndFS WAV", &read_wav[..n]).unwrap();
        assert_eq!(fmt, crate::ui::music::TrackFormat::WavPcm);
        music.select_track_by_id(4);
        assert_eq!(music.toggle_play_pause(false), Ok(true));
        let frames_before = services::audio::snapshot().pcm_frames_mixed;
        assert!(services::music::step_playback(&mut music, 5000, false));
        assert!(services::audio::snapshot().pcm_frames_mixed > frames_before);
        music.stop();
        assert!(!services::music::step_playback(&mut music, 5020, false));

        // 2. Ind Store `.ipk` signed install onto IndFS + tamper rejection + remount verification
        let mut store = crate::ui::store::IndStoreState::new();
        services::pkgmgr::install_package_with(
            &mut store,
            1,
            crate::ui::store::IPK_PERM_STORAGE | crate::ui::store::IPK_PERM_LOCATION,
            |name, data| {
                let mut d = disk.borrow_mut();
                indfs.borrow_mut().write_blob_extent(&mut *d, name, data).map_err(|_| "indfs_write_err")?;
                Ok(data.len() as u32)
            },
        )
        .expect("verified .ipk write to IndFS");
        assert!(store.packages[1].installed);
        assert!(store.packages[1].signature_verified);

        let mut store_blk = [0u8; crate::ui::store::STORE_BLOCK_BYTES];
        store.serialize_block(&mut store_blk);
        {
            let mut d = disk.borrow_mut();
            indfs.borrow_mut().write_named_block(&mut *d, "store.db", &store_blk).unwrap();
        }
        drop(indfs);

        let mut raw_disk = disk.into_inner();
        let remounted = fs::indfs::IndFs::mount(&mut raw_disk).expect("remount IndFS");
        let pkg_sz = remounted.file_size("pkg_compass.ipk").expect("installed ipk survives reboot");
        let mut pkg_bytes = vec![0u8; pkg_sz];
        assert_eq!(remounted.read_blob_into(&raw_disk, "pkg_compass.ipk", &mut pkg_bytes).unwrap(), pkg_sz);
        let (_, perms, bname) = services::pkgmgr::verify_ipk_bundle(&pkg_bytes).expect("remounted ipk HMAC+SHA256 valid");
        assert_eq!(bname, "pkg_compass.ipk");
        assert_ne!(perms & crate::ui::store::IPK_PERM_LOCATION, 0);

        let mut db_back = [0u8; crate::ui::store::STORE_BLOCK_BYTES];
        assert_eq!(remounted.read_blob_into(&raw_disk, "store.db", &mut db_back).unwrap(), crate::ui::store::STORE_BLOCK_BYTES);
        let mut restored_store = crate::ui::store::IndStoreState::new();
        assert_eq!(restored_store.deserialize_block(&db_back).unwrap(), 1);
        assert!(restored_store.packages[1].installed);

        // 3. Telephony & SMS cleanup so global state stays neutral
        let _ = services::telephony::update_from_modem_probe(true, true, true, true, true, 1, Some(-80), b"MPSS");
        assert!(services::telephony::dial_call("+919800112233", 6000).is_ok());
        assert!(services::telephony::end_active_call().is_ok());
        let _ = services::messaging::update_from_modem(true, true);
        let (pdu, pdu_len) = services::messaging::submit_sms("+919800112233", "Verified QMI WMS", 4).unwrap();
        assert!(pdu_len > 15 && pdu[1] == 0x11);
    }

    #[test]
    fn d_sprint_camera_hal_service_geotag_and_gallery_persistence() {
        let _g = GLOBAL_SVC_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        services::audio::sync_policy(SoundMode::Sound, 80, 80, 85, AudioOutputRoute::Speaker, false);

        // 1. Hardware honesty: unmapped / unpowered camera hardware fails photo capture without fake frames
        let hw_off = hal::platform::camera_hanoip::probe_and_init().to_ui_snapshot();
        assert!(!hw_off.sensor_streaming);
        let mut cam = crate::ui::camera::CameraState::new();
        let mut loc = crate::ui::location::LocationState::new();
        assert_eq!(
            services::camera::capture_photo_with(&mut cam, &mut loc, hw_off, 1000, 500, |_, _| 0, |_, _| Ok(1)),
            Err(crate::ui::camera::CameraError::SensorStreamUnavailable)
        );

        // 2. Diagnostic test pattern exercises QOI encoding + IndFS extent write + AudioService shutter + Location permission gate + IndFS reboot persistence
        let mut disk = SimDisk::new(256);
        let mut indfs = fs::indfs::IndFs::format(&mut disk).expect("format camera IndFS");
        cam.geotag_enabled = true;
        loc.enabled = true;
        loc.set_app_permission(crate::ui::location::LocationAppId::Camera, true);
        let _ = services::location::update_hardware_probe(
            true,
            true,
            true,
            true,
            Some(crate::ui::location::LocationFixSample {
                valid: true,
                lat_e6: 12_971_600,
                lon_e6: 77_594_600,
                alt_m_tenths: 9200,
                accuracy_m: 7,
                satellites_used: 10,
                provider: crate::ui::location::LocationProviderKind::GnssQmiLoc,
                timestamp_sec: 1700000888,
            }),
        );
        let entry = services::camera::capture_diagnostic_pattern_with(
            &mut cam,
            &mut loc,
            hw_off,
            1100,
            1700000888,
            |name, data| {
                assert!(data.starts_with(b"qoif"));
                indfs.write_blob_extent(&mut disk, name, data).map_err(|_| "indfs_err")?;
                Ok(data.len())
            },
        )
        .expect("calibration QOI stored in IndFS");
        assert!(entry.has_geotag);
        assert_eq!(entry.lat_e6, 12_971_600);
        assert_eq!(entry.filename_str(), "img_0001.qoi");

        let mut blk = [0u8; crate::ui::camera::CAM_BLOCK_BYTES];
        cam.serialize_block(&mut blk);
        indfs.write_named_block(&mut disk, "camera.db", &blk).unwrap();
        drop(indfs);

        let remounted = fs::indfs::IndFs::mount(&mut disk).expect("remount IndFS");
        let sz = remounted.file_size("img_0001.qoi").expect("img_0001.qoi persists across reboot");
        let mut qoi_back = vec![0u8; sz];
        assert_eq!(remounted.read_blob_into(&disk, "img_0001.qoi", &mut qoi_back).unwrap(), sz);
        assert!(qoi_back.starts_with(b"qoif"));

        let mut db_back = [0u8; crate::ui::camera::CAM_BLOCK_BYTES];
        assert_eq!(remounted.read_blob_into(&disk, "camera.db", &mut db_back).unwrap(), crate::ui::camera::CAM_BLOCK_BYTES);
        let mut restored = crate::ui::camera::CameraState::new();
        assert_eq!(restored.deserialize_block(&db_back).unwrap(), 1);
        assert_eq!(restored.entries[0].filename_str(), "img_0001.qoi");
        assert_eq!(restored.entries[0].lat_e6, 12_971_600);
        services::audio::stop_client(AudioClientKind::CameraShutter);
    }
}

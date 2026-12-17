//! Display loop pending service/media/store/camera action handlers and screenshot capture.

use super::*;

#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
pub(super) fn process_service_and_media_actions(
    ui_state: &mut crate::ui::IndosShellState,
    loop_mono_ms: u64,
    current_second: u64,
    hw_initialized: bool,
    last_applied_brightness_pct: &mut u8,
    last_bl_hw_write_ms: &mut u64,
    prev_pmic_batt_sec: &mut u64,
    refresh_wireless_snap: &mut bool,
) {
        // Apply synchronous display brightness cleanly (`16ms` ~60Hz during active drag; immediate on click/release)
        let desired_bl = ui_state.settings.brightness_percent();
        if desired_bl != *last_applied_brightness_pct {
            let drag_due = loop_mono_ms.saturating_sub(*last_bl_hw_write_ms) >= 16;
            if !ui_state.pointer_down || drag_due {
                let c0 = super::read_cntpct_safe();
                let _ = super::super::display_panel::apply_display_brightness(desired_bl);
                let c1 = super::read_cntpct_safe();
                let freq = super::read_cntfrq_safe().max(1);
                let dur_us = c1.wrapping_sub(c0).saturating_mul(1_000_000) / freq;
                super::super::ramoops::PROC_COUNTERS
                    .last_bl_write_us
                    .store(dur_us.min(u32::MAX as u64) as u32, core::sync::atomic::Ordering::Relaxed);
                super::super::ramoops::PROC_COUNTERS
                    .bl_write_count
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                *last_applied_brightness_pct = desired_bl;
                *last_bl_hw_write_ms = loop_mono_ms;
            }
        }

        if ui_state.pending_refresh_rate_sync {
            ui_state.pending_refresh_rate_sync = false;
            let hw_hz = super::super::display_panel::display_panel_report().detected_hw_hz;
            let eff_hz = ui_state.settings.refresh_rate().effective_hz(hw_hz);
            let _ = super::super::display_panel::apply_display_refresh_rate(eff_hz);
            ui_state.full_dirty = true;
        }

        if ui_state.pending_haptic_pulse {
            ui_state.pending_haptic_pulse = false;
            let _ = super::super::hanoip_pmic::trigger_vibrator_pulse(40, loop_mono_ms);
        }

        if ui_state.pending_audio_policy_sync {
            ui_state.pending_audio_policy_sync = false;
            crate::services::audio::sync_policy(
                ui_state.settings.sound_mode(),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Media),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Ring),
                ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Alarm),
                ui_state.settings.audio_route(),
                ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
            );
        }

        if ui_state.pending_audio_test_chime {
            ui_state.pending_audio_test_chime = false;
            let _ = crate::services::audio::request_chime(
                crate::ui::audio_service::AudioClientKind::SystemTest,
                crate::ui::settings_store::AudioStreamKind::Media,
                crate::ui::audio_service::RingtoneId::AuroraChime,
                loop_mono_ms,
                Some(600),
            );
            ui_state.full_dirty = true;
        }
        if ui_state.pending_battery_refresh || (hw_initialized && current_second != *prev_pmic_batt_sec) {
            *prev_pmic_batt_sec = current_second;
            let forced_batt_req = ui_state.pending_battery_refresh;
            ui_state.pending_battery_refresh = false;
            let _ = crate::services::battery::refresh_from_hardware();
            let _ = crate::services::location::refresh_from_hardware();
            let _ = crate::services::net::refresh_from_hardware();
            let _ = crate::services::telephony::refresh_from_hardware_at(loop_mono_ms);
            let _ = crate::services::messaging::refresh_from_hardware();
            if super::super::audio_hanoip::poll_jack_detect_changed() {
                ui_state.pending_audio_policy_sync = true;
            }
            if forced_batt_req {
                ui_state.full_dirty = true;
            }
        }
        if ui_state.pending_location_probe {
            ui_state.pending_location_probe = false;
            let _ = super::super::hanoip_wireless::modem_loc_start_fix();
            let _ = crate::services::location::refresh_from_hardware();
            match crate::services::location::request_fix_for_app(
                &mut ui_state.location,
                crate::ui::location::LocationAppId::Diagnostics,
                true,
                ui_state.clock_sec as i64,
            ) {
                Ok(_) => ui_state.status_banner = "Location updated",
                Err(e) => ui_state.status_banner = e.label(),
            }
            *refresh_wireless_snap = true;
            ui_state.full_dirty = true;
        }
        if let Some((_alarm_id, ringtone)) = ui_state.pending_alarm_ring.take() {
            crate::services::alarm::trigger_alarm_audio(ringtone, loop_mono_ms);
        }
        if ui_state.pending_alarm_stop {
            ui_state.pending_alarm_stop = false;
            crate::services::alarm::stop_alarm_audio();
        }
        if let Some((fname, flen)) = ui_state.pending_screenshot_delete_name.take() {
            if let Ok(s) = core::str::from_utf8(&fname[..flen as usize]) {
                let _ = crate::fs::persist::delete_named_blob(s);
            }
        }
        if ui_state.pending_music_scan {
            ui_state.pending_music_scan = false;
            let found = crate::services::music::scan_indfs_media(&mut ui_state.music);
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_MUSIC;
            ui_state.status_banner = if found > 0 {
                "Loaded IndFS WAV/FLAC media tracks"
            } else {
                "Media scan complete (built-in synth tracks ready)"
            };
            ui_state.full_dirty = true;
        }
        if ui_state.music.is_playing {
            let _ = crate::services::music::step_playback(
                &mut ui_state.music,
                loop_mono_ms,
                ui_state.settings.silent_mode(),
            );
        }
        if ui_state.pending_phone_dial {
            ui_state.pending_phone_dial = false;
            let mut num_buf = [0u8; crate::ui::phone::DIAL_BUF_CAP];
            let nlen = ui_state.phone.dial_len.min(num_buf.len());
            num_buf[..nlen].copy_from_slice(&ui_state.phone.dial_buf[..nlen]);
            let num_s = core::str::from_utf8(&num_buf[..nlen]).unwrap_or("");
            match crate::services::telephony::dial_call(num_s, loop_mono_ms) {
                Ok(_) => {
                    ui_state.phone.in_call = true;
                    ui_state.phone.call_elapsed_sec = 0;
                    ui_state.phone.last_error = None;
                    ui_state.phone.record_call(
                        num_s,
                        crate::ui::phone::CallDirection::Outgoing,
                        0,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.status_banner = "Dialing...";
                }
                Err(e) => {
                    ui_state.phone.in_call = false;
                    ui_state.phone.last_error = Some(e.label());
                    ui_state.phone.record_call(
                        num_s,
                        crate::ui::phone::CallDirection::FailedOffline,
                        0,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CALLS;
            ui_state.full_dirty = true;
        }
        if ui_state.pending_phone_end {
            ui_state.pending_phone_end = false;
            let _ = crate::services::telephony::end_active_call();
        }
        if ui_state.pending_msg_send {
            ui_state.pending_msg_send = false;
            let mut rbuf = [0u8; crate::ui::messages::MSG_ADDR_CAP];
            let rlen = ui_state.messages.draft_recip_len.min(rbuf.len());
            rbuf[..rlen].copy_from_slice(&ui_state.messages.draft_recip[..rlen]);
            let mut bbuf = [0u8; crate::ui::messages::MSG_BODY_CAP];
            let blen = ui_state.messages.draft_body_len.min(bbuf.len());
            bbuf[..blen].copy_from_slice(&ui_state.messages.draft_body[..blen]);
            let recip = core::str::from_utf8(&rbuf[..rlen]).unwrap_or("");
            let body = core::str::from_utf8(&bbuf[..blen]).unwrap_or("");
            let mref = ui_state.messages.next_msg_ref;
            match crate::services::messaging::submit_sms(recip, body, mref) {
                Ok((_, pdu_len)) => {
                    ui_state.messages.record_message(
                        recip,
                        body,
                        crate::ui::messages::MsgDeliveryState::Sent,
                        true,
                        pdu_len.min(255) as u8,
                        ui_state.clock_sec as i64,
                    );
                    ui_state.messages.open_thread(recip);
                    ui_state.messages.last_error = None;
                    ui_state.status_banner = "Message sent";
                }
                Err((err, pdu_len)) => {
                    let msg_state = if matches!(
                        err,
                        crate::services::messaging::SmsSendError::WmsServiceOffline
                            | crate::services::messaging::SmsSendError::SimAbsent
                    ) {
                        crate::ui::messages::MsgDeliveryState::QueuedOffline
                    } else {
                        crate::ui::messages::MsgDeliveryState::Failed
                    };
                    if pdu_len > 0 {
                        ui_state.messages.record_message(
                            recip,
                            body,
                            msg_state,
                            true,
                            pdu_len.min(255) as u8,
                            ui_state.clock_sec as i64,
                        );
                        ui_state.messages.open_thread(recip);
                    }
                    ui_state.messages.last_error = Some(err.label());
                    ui_state.status_banner = err.label();
                }
            }
            ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_MSGS;
            ui_state.full_dirty = true;
        }
        if let Some((pkg_idx, approved_perms)) = ui_state.pending_store_install.take() {
            match crate::services::pkgmgr::install_package_kernel(
                &mut ui_state.store,
                pkg_idx,
                approved_perms,
            ) {
                Ok(()) => {
                    let pkg_title = ui_state
                        .store
                        .packages
                        .get(pkg_idx)
                        .map(|p| p.title)
                        .unwrap_or("App");
                    let _ = ui_state.notifications.post(
                        crate::ui::notifications::CAP_NOTIFY_POST,
                        "indos.store",
                        "Ind Store",
                        crate::ui::notifications::NotifPriority::Normal,
                        ui_state.clock_sec,
                        "Package Installed",
                        pkg_title,
                        None,
                    );
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_STORE;
                    ui_state.status_banner = "Verified & installed package in IndFS";
                }
                Err(e) => {
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.full_dirty = true;
        }
        if let Some(pkg_idx) = ui_state.pending_store_uninstall.take() {
            if crate::services::pkgmgr::uninstall_package_kernel(&mut ui_state.store, pkg_idx) {
                ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_STORE;
                ui_state.status_banner = "Package removed from IndFS";
            } else {
                ui_state.status_banner = "Package not installed";
            }
            ui_state.full_dirty = true;
        }
        if ui_state.pending_store_tamper_test {
            ui_state.pending_store_tamper_test = false;
            let mut buf = [0u8; crate::services::pkgmgr::MAX_IPK_BUNDLE_BYTES];
            let ok = if let Ok(len) = crate::services::pkgmgr::build_signed_repo_ipk(&ui_state.store, 0, &mut buf) {
                let mut bad_sha = buf;
                bad_sha[crate::services::pkgmgr::IPK_HEADER_LEN + 2] ^= 0xAA;
                let sha_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_sha[..len])
                    == Err(crate::ui::store::InstallVerifyError::CorruptSha256);
                let mut bad_sig = buf;
                bad_sig[100] ^= 0x55;
                let sig_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_sig[..len])
                    == Err(crate::ui::store::InstallVerifyError::InvalidSignature);
                let mut bad_path = buf;
                bad_path[16..40].fill(0);
                bad_path[16..27].copy_from_slice(b"settings.db");
                let path_rej = crate::services::pkgmgr::verify_ipk_bundle(&bad_path[..len])
                    == Err(crate::ui::store::InstallVerifyError::ProtectedPathViolation);
                sha_rej && sig_rej && path_rej
            } else {
                false
            };
            ui_state.store.last_error = None;
            ui_state.store.last_status = if ok {
                "SHA-256, HMAC-SHA256 & Protected Path Gate: PASS"
            } else {
                "Package verification self-test FAILED"
            };
            ui_state.status_banner = ui_state.store.last_status;
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_probe {
            ui_state.pending_camera_probe = false;
            let hw = crate::services::camera::refresh_hardware_status();
            ui_state.status_banner = if hw.sensor_streaming {
                "Camera ready"
            } else {
                "Camera sensor unavailable"
            };
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_capture {
            ui_state.pending_camera_capture = false;
            let ts = ui_state.clock_sec as i64;
            let res = crate::services::camera::capture_photo_kernel(
                &mut ui_state.camera,
                &mut ui_state.location,
                loop_mono_ms,
                ts,
            );
            match res {
                Ok(_) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CAMERA;
                    ui_state.status_banner = "Photo saved to Gallery";
                }
                Err(e) => {
                    ui_state.camera.is_recording = false;
                    ui_state.status_banner = e.label();
                }
            }
            ui_state.full_dirty = true;
        }
        if ui_state.pending_camera_diag_capture {
            ui_state.pending_camera_diag_capture = false;
            let ts = ui_state.clock_sec as i64;
            let res = crate::services::camera::capture_diagnostic_pattern_kernel(
                &mut ui_state.camera,
                &mut ui_state.location,
                loop_mono_ms,
                ts,
            );
            match res {
                Ok(_) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_CAMERA;
                    ui_state.status_banner = "Saved QOI test pattern to IndFS Camera Gallery";
                }
                Err(e) => ui_state.status_banner = e.label(),
            }
            ui_state.full_dirty = true;
        }
        if let Some((fname, flen)) = ui_state.pending_camera_delete_name.take() {
            if let Ok(s) = core::str::from_utf8(&fname[..flen as usize]) {
                let _ = crate::fs::persist::delete_named_blob(s);
            }
        }
        let _ = crate::services::audio::tick(loop_mono_ms);
}

#[cfg(not(test))]
pub(super) fn process_pending_screenshot_capture(
    ui_state: &mut crate::ui::IndosShellState,
    loop_mono_ms: u64,
    shadow_fb_ptr: Option<*mut u32>,
    active_scanout_fb: usize,
) {
        if ui_state.pending_screenshot_capture {
            ui_state.pending_screenshot_capture = false;
            let res = crate::services::screenshot::capture_from_kernel_surface(
                &mut ui_state.screenshots,
                HANOIP_PANEL_WIDTH,
                HANOIP_PANEL_HEIGHT,
                ui_state.clock_sec as i64,
                |x, y| {
                    let off = y * HANOIP_PANEL_WIDTH + x;
                    if let Some(s_ptr) = shadow_fb_ptr {
                        // SAFETY: `(x, y)` is bounded to active panel dimensions within coherent DMA `shadow_fb_ptr`.
                        unsafe { core::ptr::read(s_ptr.add(off)) }
                    } else {
                        let vaddr = crate::mm::PHYS_DIRECT_MAP + active_scanout_fb;
                        // SAFETY: `(x, y)` is bounded to active panel dimensions inside scanout VRAM mapping.
                        unsafe { core::ptr::read_volatile((vaddr as *const u32).add(off)) }
                    }
                },
            );
            match res {
                Ok(outcome) => {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_SCREENSHOTS;
                    if ui_state.settings.sound_mode() == crate::ui::settings_store::SoundMode::Sound {
                        let _ = crate::services::audio::request_chime(
                            crate::ui::audio_service::AudioClientKind::CameraShutter,
                            crate::ui::settings_store::AudioStreamKind::Media,
                            crate::ui::audio_service::RingtoneId::ShutterClick,
                            loop_mono_ms,
                            Some(60),
                        );
                    }
                    if ui_state.screenshots.notify_enabled {
                        let _ = ui_state.notifications.post(
                            crate::ui::notifications::CAP_NOTIFY_POST,
                            "ind.sys.screenshots",
                            "Screenshots",
                            crate::ui::notifications::NotifPriority::Normal,
                            ui_state.clock_sec,
                            "Screenshot captured",
                            outcome.entry.filename_str(),
                            None,
                        );
                    }
                    ui_state.status_banner = if outcome.persisted_to_disk {
                        "Screenshot saved to IndFS"
                    } else {
                        "Screenshot captured (RAM preview)"
                    };
                    if ui_state.screenshots.preview_enabled
                        && ui_state.screen != crate::ui::shell::ShellScreen::Screenshots
                    {
                        ui_state.navigate_to(crate::ui::shell::ShellScreen::Screenshots);
                    }
                }
                Err(e) => {
                    ui_state.status_banner = e.label();
                    if ui_state.screenshots.notify_enabled {
                        let _ = ui_state.notifications.post(
                            crate::ui::notifications::CAP_NOTIFY_POST,
                            "ind.sys.screenshots",
                            "Screenshots",
                            crate::ui::notifications::NotifPriority::Normal,
                            ui_state.clock_sec,
                            "Screenshot capture failed",
                            e.label(),
                            None,
                        );
                    }
                }
            }
            ui_state.full_dirty = true;
        }
        if ui_state.screen == crate::ui::shell::ShellScreen::Screenshots {
            let sel_opt = ui_state
                .screenshots
                .selected_id
                .and_then(|id| ui_state.screenshots.find(id))
                .or_else(|| ui_state.screenshots.entries.iter().rev().find(|e| e.active));
            if let Some(sel) = sel_opt.copied() {
                static LAST_HYDRATE_ID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                static LAST_HYDRATE_CRC: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                let prev_id = LAST_HYDRATE_ID.load(core::sync::atomic::Ordering::Relaxed);
                let prev_crc = LAST_HYDRATE_CRC.load(core::sync::atomic::Ordering::Relaxed);
                if sel.persisted
                    && !crate::ui::screenshot::preview_cache_matches(sel.id, sel.crc32c)
                    && (prev_id != sel.id || prev_crc != sel.crc32c)
                {
                    LAST_HYDRATE_ID.store(sel.id, core::sync::atomic::Ordering::Relaxed);
                    LAST_HYDRATE_CRC.store(sel.crc32c, core::sync::atomic::Ordering::Relaxed);
                    if crate::services::screenshot::hydrate_preview_from_indfs(&sel) {
                        ui_state.full_dirty = true;
                    }
                }
            }
        }
}

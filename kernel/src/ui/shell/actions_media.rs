//! Media, Ind Store, Camera, and Companion & Personal Learning action handlers.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::actions_guards::*;
use super::actions_system::{apply_brightness_bar_x, record_brightness_update, set_brightness_pref, sync_audio_policy_state};
use super::state::IndosShellState;
use super::types::*;
use crate::ui::a11y::next_zoom_preset;
use crate::ui::app_runtime::{APP_ALL_CAPS, CAP_APP_NOTES_WRITE};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{CalEditorField, CalView, CalendarEvent, CivilDate};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactsView};
use crate::ui::connectivity::{format_mac_colon, WifiEditorField, WifiView};
use crate::ui::notifications::{AisSafetyMode, NotifPriority, ShadeViewTab, CAP_NOTIFY_POST, CAP_QUICK_SETTINGS_WRITE};
use crate::ui::settings_store::{AudioOutputRoute, ConsentScope, SettingsCategory, SoundMode, StoreError, STORE_ALL_CAPS};
use crate::ui::tokens::{CONTENT_W, HANOIP_WIDTH, SCREEN_MARGIN_X};

pub(super) fn handle_media_action(ui: &mut IndosShellState, action: UiAction) {
    match action {
        UiAction::MusicSetTab(tab) => {
            ui.music.tab = tab;
            ui.status_banner = "Music";
            ui.full_dirty = true;
        }
        UiAction::MusicPlayPause => {
            match ui.music.toggle_play_pause(ui.settings.silent_mode()) {
                Ok(true) => {
                    let _ = ui.audio_svc.request_playback(
                        crate::ui::audio_service::AudioClientKind::MusicPlayer,
                        crate::ui::settings_store::AudioStreamKind::Media,
                        None,
                        ui.last_mono_ms,
                        20_000,
                    );
                    ui.status_banner = "Playing via shared AudioService";
                }
                Ok(false) => {
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
                    ui.status_banner = "Music paused";
                }
                Err(e) => {
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
                    ui.status_banner = e;
                }
            }
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.full_dirty = true;
        }
        UiAction::MusicStop => {
            ui.music.stop();
            ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Music stopped";
            ui.full_dirty = true;
        }
        UiAction::MusicNext => {
            ui.music.step_track(true);
            ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Skipped to next track";
            ui.full_dirty = true;
        }
        UiAction::MusicPrev => {
            ui.music.step_track(false);
            ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Skipped to previous track";
            ui.full_dirty = true;
        }
        UiAction::MusicSelectTrack(id) => {
            if ui.music.select_track_by_id(id) {
                ui.music.tab = crate::ui::music::MusicTab::NowPlaying;
                ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
                ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
                ui.status_banner = "Track selected";
            }
            ui.full_dirty = true;
        }
        UiAction::MusicToggleFavorite => {
            let fav = ui.music.toggle_favorite_current();
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = if fav { "Added to Favorites playlist" } else { "Removed from Favorites" };
            ui.full_dirty = true;
        }
        UiAction::MusicCycleRepeat => {
            ui.music.repeat = ui.music.repeat.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = ui.music.repeat.label();
            ui.full_dirty = true;
        }
        UiAction::MusicToggleShuffle => {
            ui.music.shuffle = !ui.music.shuffle;
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = if ui.music.shuffle { "Shuffle enabled" } else { "Shuffle off" };
            ui.full_dirty = true;
        }
        UiAction::MusicCyclePlaylist => {
            ui.music.playlist_filter = ui.music.playlist_filter.next();
            ui.status_banner = ui.music.playlist_filter.label();
            ui.full_dirty = true;
        }
        UiAction::MusicScanMedia => {
            ui.pending_music_scan = true;
            ui.status_banner = "Scanning IndFS WAV/FLAC media...";
            ui.full_dirty = true;
        }
        UiAction::StoreSetTab(tab) => {
            ui.store.tab = tab;
            ui.store.last_error = None;
            ui.full_dirty = true;
        }
        UiAction::StoreSelectPkg(idx) => {
            if idx < crate::ui::store::MAX_STORE_PACKAGES {
                ui.store.selected_idx = idx;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreBeginInstall(idx) => {
            ui.store.open_install_prompt(idx);
            ui.status_banner = "Approve capabilities to verify & install .ipk";
            ui.full_dirty = true;
        }
        UiAction::StoreTogglePendingPerm(bit) => {
            ui.store.toggle_pending_perm(bit);
            ui.full_dirty = true;
        }
        UiAction::StoreConfirmInstall => {
            if (ui.store.pending_perm_mask & crate::ui::store::IPK_PERM_STORAGE) == 0 {
                let msg = crate::ui::store::InstallVerifyError::PermissionDeniedByUser.label();
                ui.store.last_error = Some(msg);
                ui.status_banner = msg;
            } else {
                ui.pending_store_install = Some((ui.store.selected_idx, ui.store.pending_perm_mask));
                ui.status_banner = "Verifying .ipk SHA-256 & HMAC signature...";
            }
            ui.full_dirty = true;
        }
        UiAction::StoreCancelPrompt => {
            ui.store.tab = crate::ui::store::StoreTab::Catalog;
            ui.store.last_error = None;
            ui.status_banner = "Install canceled";
            ui.full_dirty = true;
        }
        UiAction::StoreUninstallPkg(idx) => {
            ui.pending_store_uninstall = Some(idx);
            ui.status_banner = "Removing verified package from IndFS...";
            ui.full_dirty = true;
        }
        UiAction::StoreLaunchPkg(idx) => {
            if let Some(pkg) = ui.store.packages.get(idx) {
                if pkg.installed && pkg.signature_verified {
                    ui.store.running_idx = Some(idx);
                    ui.store.runner_ticks = ui.store.runner_ticks.saturating_add(1);
                    ui.store.tab = crate::ui::store::StoreTab::AppRunner;
                    ui.status_banner = pkg.title;
                } else {
                    ui.store.last_error = Some("Package signature not verified");
                    ui.status_banner = "Refused launch: unverified package";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::StoreToggleInstalledPerm(idx, bit) => {
            ui.store.toggle_installed_perm(idx, bit);
            ui.persist_dirty_flags |= PERSIST_DIRTY_STORE;
            ui.status_banner = "Updated app runtime permission grant";
            ui.full_dirty = true;
        }
        UiAction::StoreTestTamperReject => {
            ui.pending_store_tamper_test = true;
            ui.status_banner = "Running SHA-256 / HMAC / protected-path rejection self-test...";
            ui.full_dirty = true;
        }
        UiAction::CameraSetMode(mode) => {
            ui.camera.mode = mode;
            ui.camera.last_error = None;
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = mode.label();
            ui.full_dirty = true;
        }
        UiAction::CameraToggleFacing => {
            ui.camera.facing = ui.camera.facing.toggle();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.facing.label();
            ui.full_dirty = true;
        }
        UiAction::CameraCycleFlash => {
            ui.camera.flash = ui.camera.flash.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.flash.label();
            ui.full_dirty = true;
        }
        UiAction::CameraStepZoom => {
            ui.camera.step_zoom();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = match ui.camera.zoom_pct {
                200 => "Zoom: 2.0x",
                400 => "Zoom: 4.0x",
                _ => "Zoom: 1.0x",
            };
            ui.full_dirty = true;
        }
        UiAction::CameraToggleGrid => {
            ui.camera.grid_enabled = !ui.camera.grid_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = if ui.camera.grid_enabled { "Composition grid on" } else { "Composition grid off" };
            ui.full_dirty = true;
        }
        UiAction::CameraToggleGeotag => {
            ui.camera.geotag_enabled = !ui.camera.geotag_enabled;
            ui.camera.last_geotag_note = if ui.camera.geotag_enabled {
                if ui.location.is_app_allowed(crate::ui::location::LocationAppId::Camera) {
                    "Geotagging active (Location granted)"
                } else {
                    "Geotag enabled - grant Location perm in Settings"
                }
            } else {
                "Geotagging disabled"
            };
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.last_geotag_note;
            ui.full_dirty = true;
        }
        UiAction::CameraCapturePhoto => {
            ui.pending_camera_capture = true;
            ui.motion.on_camera_capture(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.status_banner = "Checking camera sensor...";
            ui.full_dirty = true;
        }
        UiAction::CameraToggleRecordVideo => {
            if !ui.camera.is_recording {
                // Recording starts only if sensor stream active; otherwise surface honest hardware check
                ui.pending_camera_capture = true;
                ui.status_banner = "Checking video camera...";
            } else {
                ui.camera.is_recording = false;
                ui.camera.record_elapsed_sec = 0;
                ui.status_banner = "Video recording stopped";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraCaptureDiagnosticPattern => {
            ui.pending_camera_diag_capture = true;
            ui.status_banner = "Saving captured image to Gallery...";
            ui.full_dirty = true;
        }
        UiAction::CameraSelectEntry(id) => {
            if ui.camera.find(id).is_some() {
                ui.camera.selected_id = Some(id);
                ui.status_banner = "Selected gallery image";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraDeleteEntry(id) => {
            if let Ok(fname) = ui.camera.delete_entry(id) {
                let flen = fname.iter().position(|&b| b == 0).unwrap_or(24) as u8;
                if flen > 0 {
                    ui.pending_camera_delete_name = Some((fname, flen));
                }
                ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
                ui.status_banner = "Deleted camera media from IndFS";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraProbeHardware => {
            ui.pending_camera_probe = true;
            ui.status_banner = "Checking camera sensor...";
            ui.full_dirty = true;
        }
        UiAction::CameraSetZoom(zoom_pct) => {
            ui.camera.zoom_pct = zoom_pct.clamp(100, 400);
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = match ui.camera.zoom_pct {
                100 => "Camera 1.0x",
                200 => "Camera 2.0x",
                _ => "Camera 4.0x",
            };
            ui.full_dirty = true;
        }
        UiAction::OpenCompanion => {
            ui.navigate_to(ShellScreen::Companion);
            ui.status_banner = "Ind Companion";
        }
        UiAction::CompanionPreset(idx) => {
            let prompt = match idx {
                0 => "Check battery",
                1 => "Toggle Wi-Fi",
                2 => "Brightness up",
                3 => "Set 5 min timer",
                4 => "Privacy and AIS status",
                _ => "Open Camera",
            };
            ui.companion.set_query_preset(prompt);
            execute_companion_query(ui);
        }
        UiAction::CompanionToggleKeyboard => {
            ui.companion.keyboard_open = !ui.companion.keyboard_open;
            ui.status_banner = if ui.companion.keyboard_open {
                "Companion keyboard open"
            } else {
                "Companion keyboard hidden"
            };
            ui.full_dirty = true;
        }
        UiAction::CompanionKeyChar(ch) => {
            ui.companion.push_char(ch);
            ui.full_dirty = true;
        }
        UiAction::CompanionBackspace => {
            ui.companion.pop_char();
            ui.full_dirty = true;
        }
        UiAction::CompanionClear => {
            ui.companion.clear_query();
            ui.companion.set_response_text(
                "Ready on this device",
                "Ask for settings, battery, alarms, apps, or local privacy controls.",
                None,
            );
            ui.status_banner = "Companion cleared";
            ui.full_dirty = true;
        }
        UiAction::CompanionSubmit => {
            execute_companion_query(ui);
            ui.motion.tab.trigger(ui.last_mono_ms, 320, ui.settings.reduced_motion());
        }
        UiAction::CompanionRunFollowUp => {
            if let Some(app_idx) = ui.companion.follow_up_app_idx {
                let target = IndosShellState::learn_idx_to_screen(app_idx);
                ui.navigate_to(target);
                ui.status_banner = "Opened suggested app";
            } else {
                ui.status_banner = "No follow-up action selected";
                ui.full_dirty = true;
            }
        }
        UiAction::LearnerToggleEnable => {
            let next = !ui.learner.enabled;
            ui.learner.set_enabled(next);
            ui.motion.on_toggle_change(6, next, ui.last_mono_ms, (36, 1024, 1008, 432), ui.settings.reduced_motion());
            ui.status_banner = if next {
                "On-device learning enabled (local only)"
            } else {
                "On-device learning disabled"
            };
            ui.full_dirty = true;
        }
        UiAction::LearnerTogglePause => {
            ui.learner.toggle_paused();
            ui.status_banner = if ui.learner.paused {
                "On-device learning paused"
            } else {
                "On-device learning active"
            };
            ui.full_dirty = true;
        }
        UiAction::LearnerClearAll => {
            ui.learner.clear_all();
            ui.status_banner = "Cleared learned local preferences";
            ui.full_dirty = true;
        }
        UiAction::MusicSeekDelta(delta) => {
            ui.music.seek_delta_sec(delta);
            ui.status_banner = if delta < 0 { "Rewound 10s" } else { "Skipped 10s" };
            ui.full_dirty = true;
        }
        UiAction::StoreOpenDetail(idx) => {
            ui.store.selected_idx = idx;
            ui.store_detail_return_tab = ui.store.tab;
            ui.store.tab = crate::ui::store::StoreTab::Detail;
            ui.store_security_expanded = false;
            ui.store_search_open = false;
            ui.status_banner = "App details";
            ui.full_dirty = true;
        }
        UiAction::StoreSetCategory(cat) => {
            ui.store_category = cat;
            ui.status_banner = cat.label();
            ui.full_dirty = true;
        }
        UiAction::StoreToggleSecurity => {
            ui.store_security_expanded = !ui.store_security_expanded;
            ui.status_banner = if ui.store_security_expanded {
                "Package verification details shown"
            } else {
                "Package verification details collapsed"
            };
            ui.full_dirty = true;
        }
        UiAction::StoreToggleSearch => {
            ui.store_search_open = !ui.store_search_open;
            ui.status_banner = if ui.store_search_open {
                "Search Ind Store"
            } else {
                "Ind Store"
            };
            ui.full_dirty = true;
        }
        UiAction::StoreSearchChar(ch) => {
            if ui.store_search_len < ui.store_search_query.len() {
                ui.store_search_query[ui.store_search_len] = ch.to_ascii_lowercase();
                ui.store_search_len += 1;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreSearchBackspace => {
            if ui.store_search_len > 0 {
                ui.store_search_len -= 1;
                ui.store_search_query[ui.store_search_len] = 0;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreSearchClear => {
            ui.store_search_query = [0u8; 24];
            ui.store_search_len = 0;
            ui.full_dirty = true;
        }
        _ => {}
    }
}

pub(super) fn execute_companion_query(ui: &mut IndosShellState) {
    use crate::ui::companion::CompanionIntent;
    use crate::ui::notifications::AisSafetyMode;

    if ui.notifications.ais_mode == AisSafetyMode::Killed {
        ui.companion.set_response_text(
            "Companion paused by Kill Switch",
            "AIS Kill Switch is active. Restore AIS in Privacy Settings to resume assistant actions.",
            Some(10),
        );
        ui.status_banner = "AIS Kill Switch active";
        ui.full_dirty = true;
        return;
    }

    let intent = crate::ui::companion::CompanionState::classify_query(ui.companion.query_str());
    ui.companion.last_intent = intent;
    match intent {
        CompanionIntent::BatteryStatus => {
            if let (true, Some(pct)) = (ui.battery.telemetry_valid, ui.battery.soc_pct) {
                let mut msg = [0u8; 96];
                let state_s = if ui.battery.charging_state.is_charging() { "charging" } else { "discharging" };
                let s = format_companion_u8_msg("Battery at ", pct, "% (", state_s, ")", &mut msg);
                ui.companion.set_response_text("Battery Status", s, Some(10));
            } else {
                ui.companion.set_response_text(
                    "Battery Telemetry",
                    "Battery gauge is awaiting hardware probe on this boot; Power & Battery settings open cleanly.",
                    Some(10),
                );
            }
            ui.status_banner = "Companion checked battery";
        }
        CompanionIntent::ConnectivityStatus => {
            let wifi_s = if ui.wifi.desired_enabled { "Wi-Fi on" } else { "Wi-Fi off" };
            let bt_s = if ui.bluetooth.desired_enabled { "Bluetooth on" } else { "Bluetooth off" };
            let mut buf = [0u8; 96];
            let s = join_two_parts(wifi_s, "  |  ", bt_s, &mut buf);
            ui.companion.set_response_text("Connectivity", s, Some(10));
            ui.status_banner = "Companion checked connectivity";
        }
        CompanionIntent::ToggleWifi => {
            let next_on = !ui.wifi.desired_enabled;
            ui.wifi.request_toggle(ui.wifi_hw_ready || ui.wifi_hw_initializing, ui.last_mono_ms);
            ui.pending_wifi_hw_toggle = Some(ui.wifi.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.companion.set_response_text(
                "Wi-Fi Updated",
                if next_on { "Requested Wi-Fi radio activation." } else { "Turned Wi-Fi radio off." },
                Some(10),
            );
            ui.status_banner = "Companion toggled Wi-Fi";
        }
        CompanionIntent::ToggleBluetooth => {
            let next_on = !ui.bluetooth.desired_enabled;
            ui.bluetooth.request_toggle(ui.bt_hw_ready || ui.bt_hw_initializing, ui.last_mono_ms);
            ui.pending_bt_hw_toggle = Some(ui.bluetooth.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.companion.set_response_text(
                "Bluetooth Updated",
                if next_on { "Requested Bluetooth radio activation." } else { "Turned Bluetooth off." },
                None,
            );
            ui.status_banner = "Companion toggled Bluetooth";
        }
        CompanionIntent::BrightnessUp | CompanionIntent::BrightnessDown => {
            let delta = if intent == CompanionIntent::BrightnessUp { 15 } else { -15 };
            if let Ok(pct) = ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta) {
                record_brightness_update(ui, pct);
                let mut msg = [0u8; 96];
                let s = format_companion_u8_msg("Screen brightness set to ", pct, "%", "", "", &mut msg);
                ui.companion.set_response_text("Display Brightness", s, Some(10));
            } else {
                ui.companion.set_response_text("Display Brightness", "Could not adjust brightness.", None);
            }
        }
        CompanionIntent::ToggleSilent => {
            if let Ok(silent) = ui.settings.toggle_silent_mode(STORE_ALL_CAPS) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                sync_audio_policy_state(ui);
                ui.companion.set_response_text(
                    "Sound Profile",
                    if silent { "Device switched to Silent mode." } else { "Device restored to Ring mode." },
                    None,
                );
                ui.status_banner = "Companion updated sound";
            }
        }
        CompanionIntent::StartTimer5m => {
            ui.clock_app.timer.reset();
            ui.clock_app.timer.set_duration_sec(300);
            ui.clock_app.timer.start_or_pause(ui.last_mono_ms);
            ui.clock_app.tab = crate::ui::clock::ClockTab::Timer;
            ui.companion.set_response_text(
                "5-Minute Timer Running",
                "Started a 5:00 countdown in Clock. Tap below to inspect timer.",
                Some(6),
            );
            ui.status_banner = "Started 5m timer";
        }
        CompanionIntent::OpenCamera => {
            ui.companion.set_response_text("Camera Ready", "Opening Camera viewfinder.", Some(2));
            ui.navigate_to(ShellScreen::CameraApp);
            return;
        }
        CompanionIntent::OpenMusic => {
            ui.companion.set_response_text("Music Ready", "Opening Music Player.", Some(3));
            ui.navigate_to(ShellScreen::MusicApp);
            return;
        }
        CompanionIntent::OpenStore => {
            ui.companion.set_response_text("Ind Store Ready", "Opening Ind Store marketplace.", Some(4));
            ui.navigate_to(ShellScreen::StoreApp);
            return;
        }
        CompanionIntent::OpenPhone => {
            ui.companion.set_response_text("Phone Ready", "Opening Phone & Contacts.", Some(0));
            ui.navigate_to(ShellScreen::PhoneApp);
            return;
        }
        CompanionIntent::OpenCalculator => {
            ui.companion.set_response_text("Calculator Ready", "Opening Calculator.", Some(5));
            ui.navigate_to(ShellScreen::CalculatorApp);
            return;
        }
        CompanionIntent::OpenAlarms => {
            ui.clock_app.tab = crate::ui::clock::ClockTab::Alarm;
            ui.companion.set_response_text("Alarms & Clock", "Opening Clock alarms.", Some(6));
            ui.navigate_to(ShellScreen::ClockApp);
            return;
        }
        CompanionIntent::OpenMessages => {
            ui.companion.set_response_text("Messages Ready", "Opening Messages inbox.", Some(1));
            ui.navigate_to(ShellScreen::MessagesApp);
            return;
        }
        CompanionIntent::OpenActivityLog => {
            ui.companion.set_response_text("Why Explorer", "Opening on-device transparency log.", Some(11));
            ui.navigate_to(ShellScreen::WhyExplorer);
            return;
        }
        CompanionIntent::OpenSettings => {
            ui.companion.set_response_text("Settings", "Opening Settings.", Some(10));
            ui.navigate_to(ShellScreen::Settings);
            return;
        }
        CompanionIntent::PrivacyReport => {
            let msg = if ui.learner.is_collecting() {
                "Local learning active on device only. No cloud upload; inspect or clear counts below."
            } else {
                "On-device learning is paused/off. AIS action engine runs locally without network telemetry."
            };
            ui.companion.set_response_text("Privacy & AI Runtime", msg, Some(11));
            ui.status_banner = "Companion privacy summary";
        }
        CompanionIntent::HelpCapabilities | CompanionIntent::None => {
            ui.companion.set_response_text(
                "Supported On-Device Actions",
                "Try: battery status, toggle Wi-Fi, brightness up, set 5m timer, open Camera/Music/Store.",
                Some(4),
            );
            ui.status_banner = "Companion help";
        }
    }
    ui.runtime.record_why(
        ui.clock_sec as u32,
        crate::ui::app_runtime::WhyCategory::System,
        "Companion",
        ui.companion.response_title,
        "On-device assistant action",
    );
    ui.full_dirty = true;
}

fn format_companion_u8_msg<'a>(
    prefix: &'a str,
    val: u8,
    mid: &str,
    suffix: &str,
    tail: &str,
    buf: &'a mut [u8; 96],
) -> &'a str {
    let mut p = 0usize;
    for chunk in [prefix.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    let d100 = val / 100;
    let d10 = (val / 10) % 10;
    let d1 = val % 10;
    if d100 > 0 && p < buf.len() {
        buf[p] = b'0' + d100;
        p += 1;
    }
    if (d100 > 0 || d10 > 0) && p < buf.len() {
        buf[p] = b'0' + d10;
        p += 1;
    }
    if p < buf.len() {
        buf[p] = b'0' + d1;
        p += 1;
    }
    for chunk in [mid.as_bytes(), suffix.as_bytes(), tail.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    core::str::from_utf8(&buf[..p]).unwrap_or(prefix)
}

fn join_two_parts<'a>(a: &'a str, sep: &str, b: &str, buf: &'a mut [u8; 96]) -> &'a str {
    let mut p = 0usize;
    for chunk in [a.as_bytes(), sep.as_bytes(), b.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    core::str::from_utf8(&buf[..p]).unwrap_or(a)
}


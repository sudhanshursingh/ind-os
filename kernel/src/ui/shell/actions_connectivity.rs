//! Wireless (Wi-Fi/Bluetooth), Audio streams/routing, Battery, and Location action handlers.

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

pub(super) fn handle_connectivity_action(ui: &mut IndosShellState, action: UiAction) {
    match action {
        UiAction::WifiToggleRadio => {
            ui.wifi.request_toggle(
                ui.wifi_hw_ready || ui.wifi_hw_initializing,
                ui.last_mono_ms,
            );
            ui.pending_wifi_hw_toggle = Some(ui.wifi.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = ui.wifi.last_error.or(ui.wifi.last_notice).unwrap_or("Wi-Fi updated");
            ui.full_dirty = true;
        }
        UiAction::WifiScanNow => {
            ui.pending_wifi_hw_scan = true;
            match ui.wifi.trigger_scan(ui.wifi_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Scanning 2.4/5 GHz networks...",
                Err(_) => {
                    ui.status_banner = ui
                        .wifi
                        .last_error
                        .unwrap_or("Unable to scan Wi-Fi right now");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiOpenAddProfile => {
            ui.wifi.begin_add_profile();
            ui.kbd_symbols = false;
            ui.status_banner = "Add Wi-Fi network profile";
            ui.full_dirty = true;
        }
        UiAction::WifiCancelAddProfile => {
            ui.wifi.view = WifiView::Overview;
            ui.wifi.last_error = None;
            ui.status_banner = "Wi-Fi & Network";
            ui.full_dirty = true;
        }
        UiAction::WifiSetField(f) => {
            ui.wifi.active_field = f;
            ui.kbd_symbols = false;
            ui.status_banner = f.label();
            ui.full_dirty = true;
        }
        UiAction::WifiCycleSecurity => {
            ui.wifi.draft_security = ui.wifi.draft_security.next();
            if !ui.wifi.draft_security.requires_psk() {
                ui.wifi.active_field = WifiEditorField::Ssid;
            }
            ui.status_banner = ui.wifi.draft_security.label();
            ui.full_dirty = true;
        }
        UiAction::WifiToggleAutoConnect => {
            ui.wifi.draft_auto_connect = !ui.wifi.draft_auto_connect;
            ui.full_dirty = true;
        }
        UiAction::WifiSaveProfile => {
            match ui.wifi.commit_draft() {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                    ui.status_banner = "Saved Wi-Fi network profile";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::WifiAttemptConnect(id) => {
            ui.pending_wifi_hw_connect = Some(id);
            match ui.wifi.attempt_connect(id, ui.wifi_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Authenticating with network...",
                Err(_) => {
                    ui.status_banner = ui
                        .wifi
                        .last_error
                        .unwrap_or("Unable to connect right now");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiDisconnect(_id) => {
            ui.pending_wifi_hw_disconnect = true;
            ui.wifi.phase = if ui.wifi_hw_ready {
                crate::ui::connectivity::WifiRadioPhase::Ready
            } else {
                crate::ui::connectivity::WifiRadioPhase::Disabled
            };
            ui.wifi.last_error = None;
            ui.wifi.last_notice = Some("Disconnecting Wi-Fi...");
            ui.status_banner = "Disconnecting Wi-Fi...";
            ui.full_dirty = true;
        }
        UiAction::WifiSelectScannedAp(idx) => {
            if let Some(ap) = ui.wifi.scan_results.get(idx).copied().filter(|a| a.active && a.ssid_len > 0) {
                let mut ssid_buf = [0u8; 32];
                let slen = (ap.ssid_len as usize).min(ap.ssid.len()).min(32);
                ssid_buf[..slen].copy_from_slice(&ap.ssid[..slen]);
                if let Ok(ssid_str) = core::str::from_utf8(&ssid_buf[..slen]) {
                    if ap.security == crate::ui::connectivity::WifiSecurityKind::Open {
                        match ui.wifi.save_profile(ssid_str, "", ap.security, false) {
                            Ok(id) => {
                                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                                ui.pending_wifi_hw_connect = Some(id);
                                match ui.wifi.attempt_connect(id, ui.wifi_hw_ready, ui.last_mono_ms) {
                                    Ok(_) => ui.status_banner = "Connecting to open Wi-Fi network...",
                                    Err(_) => {
                                        ui.status_banner = ui
                                            .wifi
                                            .last_error
                                            .unwrap_or("Unable to connect right now");
                                    }
                                }
                            }
                            Err(e) => ui.status_banner = e.label(),
                        }
                    } else {
                        ui.wifi.begin_add_profile_with(ssid_str, ap.security);
                        ui.kbd_symbols = false;
                        ui.status_banner = "Enter passphrase & Save profile";
                    }
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiDeleteProfile(id) => {
            if ui.wifi.delete_profile(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Forgot Wi-Fi profile & zeroed PSK";
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleRadio => {
            ui.bluetooth.request_toggle(
                ui.bt_hw_ready || ui.bt_hw_initializing,
                ui.last_mono_ms,
            );
            ui.pending_bt_hw_toggle = Some(ui.bluetooth.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = ui
                .bluetooth
                .last_error
                .or(ui.bluetooth.last_notice)
                .unwrap_or("Bluetooth updated");
            ui.full_dirty = true;
        }
        UiAction::BtScanNow => {
            ui.pending_bt_hw_scan = true;
            match ui.bluetooth.trigger_scan(ui.bt_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Scanning BLE + Classic BT devices...",
                Err(_) => {
                    ui.status_banner = ui
                        .bluetooth
                        .last_error
                        .unwrap_or("Unable to scan for Bluetooth devices");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleDiscoverable => {
            ui.bluetooth.discoverable = !ui.bluetooth.discoverable;
            ui.pending_bt_discoverable_sync = Some(ui.bluetooth.discoverable);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = if ui.bluetooth.discoverable {
                "Visible to nearby Bluetooth devices"
            } else {
                "Hidden from nearby Bluetooth searches"
            };
            ui.full_dirty = true;
        }
        UiAction::BtVerifyHciCodec => {
            ui.bluetooth.run_hci_codec_self_test();
            ui.status_banner = ui.bluetooth.last_notice.unwrap_or("HCI codec tested");
            ui.full_dirty = true;
        }
        UiAction::BtAttemptConnect(id) => {
            ui.pending_bt_hw_connect = Some(id);
            match ui.bluetooth.attempt_connect(id, ui.bt_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Opening L2CAP ACL link...",
                Err(_) => {
                    ui.status_banner = ui
                        .bluetooth
                        .last_error
                        .unwrap_or("Unable to connect right now");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtDisconnect(_id) => {
            ui.pending_bt_hw_disconnect = true;
            ui.bluetooth.phase = if ui.bt_hw_ready {
                crate::ui::connectivity::BtRadioPhase::Ready
            } else {
                crate::ui::connectivity::BtRadioPhase::Disabled
            };
            ui.bluetooth.last_error = None;
            ui.bluetooth.last_notice = Some("Disconnecting Bluetooth link...");
            ui.status_banner = "Disconnecting Bluetooth device...";
            ui.full_dirty = true;
        }
        UiAction::BtPairScanned(idx) => {
            if let Some(scanned) = ui.bluetooth.scan_results.get(idx).copied().filter(|d| d.active) {
                let mut mac_buf = [0u8; 17];
                let mac_str = format_mac_colon(&scanned.addr, &mut mac_buf);
                let mut name_buf = [0u8; 32];
                let name_s = if scanned.name_len > 0 {
                    let sl = (scanned.name_len as usize).min(scanned.name.len()).min(32);
                    name_buf[..sl].copy_from_slice(&scanned.name[..sl]);
                    core::str::from_utf8(&name_buf[..sl]).unwrap_or(mac_str)
                } else {
                    mac_str
                };
                if let Ok(id) = ui.bluetooth.add_paired_record_with_type(
                    name_s,
                    scanned.addr,
                    scanned.class,
                    false,
                    scanned.is_ble,
                ) {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                    ui.pending_bt_hw_connect = Some(id);
                    match ui.bluetooth.attempt_connect(id, ui.bt_hw_ready, ui.last_mono_ms) {
                        Ok(_) => ui.status_banner = "Connecting to Bluetooth device...",
                        Err(_) => {
                            ui.status_banner = ui
                                .bluetooth
                                .last_error
                                .unwrap_or("Unable to connect right now");
                        }
                    }
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtUnpairDevice(id) => {
            if ui.bluetooth.unpair_device(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Unpaired Bluetooth device";
            }
            ui.full_dirty = true;
        }
        UiAction::BtSetView(view) => {
            ui.bluetooth.view = view;
            ui.full_dirty = true;
        }
        UiAction::BtOpenSendPicker => {
            // Seed from persisted screenshots synchronously if present, and ask hardware event loop to merge IndFS files
            let mut tmp = [([0u8; 24], 0u8, 0u64); crate::ui::connectivity::MAX_BT_PICKER_FILES];
            let mut cnt = 0usize;
            for entry in ui.screenshots.entries.iter().rev() {
                if cnt >= tmp.len() {
                    break;
                }
                if entry.active && entry.filename_len > 0 && entry.byte_len > 0 {
                    tmp[cnt] = (entry.filename, entry.filename_len, entry.byte_len as u64);
                    cnt += 1;
                }
            }
            if cnt > 0 {
                ui.bluetooth.refresh_picker_files(&tmp[..cnt]);
            }
            ui.pending_bt_refresh_files = true;
            ui.bluetooth.view = crate::ui::connectivity::BtSettingsView::FilePicker;
            ui.status_banner = "Select a file to send";
            ui.full_dirty = true;
        }
        UiAction::BtSendPickedFile(idx) => {
            if ui.bluetooth.phase != crate::ui::connectivity::BtRadioPhase::Connected {
                ui.bluetooth.last_error = Some("Connect to a paired device first");
                ui.status_banner = "Connect to a paired device first";
                ui.full_dirty = true;
                return;
            }
            if let Some(f) = ui.bluetooth.picker_files.get(idx).copied().filter(|e| e.active) {
                let mut peer_buf = [0u8; 24];
                let mut peer_len = 0usize;
                if let Some(dev) = ui.bluetooth.connected_device() {
                    let nb = dev.name_str().as_bytes();
                    let nl = nb.len().min(peer_buf.len());
                    peer_buf[..nl].copy_from_slice(&nb[..nl]);
                    peer_len = nl;
                }
                let peer_name = core::str::from_utf8(&peer_buf[..peer_len]).unwrap_or("Phone");
                let mut fn_buf = [0u8; 24];
                let fl = (f.name_len as usize).min(24);
                fn_buf[..fl].copy_from_slice(&f.name[..fl]);
                let fname = core::str::from_utf8(&fn_buf[..fl]).unwrap_or("file.bin");
                ui.bluetooth.begin_outgoing_transfer_ui(peer_name, fname, f.size_bytes, f.kind);
                ui.pending_bt_send_file = Some((f.name, f.name_len, f.size_bytes));
                ui.status_banner = "Starting Bluetooth file transfer...";
            }
            ui.full_dirty = true;
        }
        UiAction::BtAcceptIncomingTransfer => {
            if ui.bluetooth.transfer_phase == crate::ui::connectivity::BtTransferUiPhase::IncomingOffer {
                let total = ui.bluetooth.active_transfer.total_bytes;
                ui.bluetooth.update_transfer_progress_ui(
                    crate::ui::connectivity::BtTransferUiPhase::Receiving,
                    0,
                    total,
                    "Receiving file...",
                );
                ui.bluetooth.view = crate::ui::connectivity::BtSettingsView::Transfer;
                ui.pending_bt_rx_decision = Some(true);
                ui.status_banner = "Accepting incoming Bluetooth file...";
            }
            ui.full_dirty = true;
        }
        UiAction::BtDeclineIncomingTransfer => {
            if ui.bluetooth.transfer_phase == crate::ui::connectivity::BtTransferUiPhase::IncomingOffer {
                ui.bluetooth.finish_transfer_ui(
                    crate::ui::connectivity::BtTransferOutcome::Declined,
                    "Incoming transfer declined",
                );
                ui.pending_bt_rx_decision = Some(false);
                ui.status_banner = "Incoming Bluetooth file declined";
            }
            ui.full_dirty = true;
        }
        UiAction::BtCancelTransfer => {
            if ui.bluetooth.transfer_phase.is_active() {
                ui.pending_bt_transfer_cancel = true;
                ui.bluetooth.finish_transfer_ui(
                    crate::ui::connectivity::BtTransferOutcome::Cancelled,
                    "File transfer cancelled",
                );
                ui.status_banner = "Bluetooth transfer cancelled";
            }
            ui.full_dirty = true;
        }
        UiAction::BtDismissTransferBanner => {
            if !ui.bluetooth.transfer_phase.is_active() {
                ui.bluetooth.transfer_phase = crate::ui::connectivity::BtTransferUiPhase::Idle;
                ui.bluetooth.active_transfer.active = false;
                ui.bluetooth.view = crate::ui::connectivity::BtSettingsView::Main;
            }
            ui.full_dirty = true;
        }
        UiAction::StepStreamVolume(kind, delta) => {
            match ui.settings.adjust_stream_volume(STORE_ALL_CAPS, kind, delta as i16) {
                Ok(pct) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.status_banner = if pct == 0 {
                        "Stream volume muted"
                    } else {
                        "Stream volume updated"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SetSoundMode(mode) => {
            match ui.settings.set_sound_mode(STORE_ALL_CAPS, mode, ui.haptics_hw_ready) {
                Ok(SoundMode::Silent) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Silent mode enabled";
                }
                Ok(SoundMode::Sound) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Sound mode enabled";
                }
                Ok(SoundMode::VibrateOnly) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    if ui.haptics_hw_ready {
                        ui.pending_haptic_pulse = true;
                    }
                    ui.status_banner = "Vibrate mode enabled";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = "Vibrate unavailable";
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SelectAudioRoute(route) => {
            match ui.settings.select_audio_route(
                STORE_ALL_CAPS,
                route,
                ui.audio_hw_ready,
                ui.bt_hw_ready,
            ) {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Audio output route updated";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = if route == AudioOutputRoute::BluetoothA2dp {
                        "Bluetooth audio unavailable"
                    } else {
                        "Audio output route unavailable"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::TestAudioChime => {
            sync_audio_policy_state(ui);
            ui.pending_audio_test_chime = true;
            let res = ui.audio_svc.request_playback(
                crate::ui::audio_service::AudioClientKind::SystemTest,
                crate::ui::AudioStreamKind::Media,
                Some(crate::ui::audio_service::RingtoneId::AuroraChime),
                ui.last_mono_ms,
                600,
            );
            ui.status_banner = match res {
                Ok(_) => {
                    if ui.audio_hw_ready {
                        "Playing Aurora Chime via shared AudioService"
                    } else {
                        "Audio queued (output hardware initializing)"
                    }
                }
                Err(e) => e.label(),
            };
            ui.full_dirty = true;
        }
        UiAction::RefreshBatteryStatus => {
            ui.pending_battery_refresh = true;
            ui.status_banner = ui.battery.status_summary;
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleLocation => {
            ui.screenshots.save_location = ui.screenshots.save_location.toggle();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.save_location.label();
            ui.full_dirty = true;
        }
        UiAction::LocationToggleMaster => {
            let enabled = ui.location.toggle_master();
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = if enabled {
                "Location Services enabled"
            } else {
                "Location Services off"
            };
            ui.full_dirty = true;
        }
        UiAction::LocationCycleMode => {
            ui.location.cycle_mode();
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = ui.location.mode.label();
            ui.full_dirty = true;
        }
        UiAction::LocationToggleAppPerm(app) => {
            let next = !ui.location.is_app_allowed(app);
            ui.location.set_app_permission(app, next);
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = if next {
                "App location permission granted"
            } else {
                "App location permission revoked"
            };
            ui.full_dirty = true;
        }
        UiAction::LocationRequestProbeFix => {
            match ui.location.evaluate_access(
                crate::ui::location::LocationAppId::Diagnostics,
                true,
                ui.clock_sec as i64,
            ) {
                Ok(()) => {
                    ui.pending_location_probe = true;
                    ui.status_banner = "Requesting location update...";
                }
                Err(e) => {
                    ui.pending_location_probe = false;
                    ui.status_banner = e.label();
                }
            }
            ui.full_dirty = true;
        }
        _ => {}
    }
}

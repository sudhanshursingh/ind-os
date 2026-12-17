//! Shell navigation, Settings, Privacy consents, Notifications, Launcher, Display/Touch & brightness/power actions.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::actions_guards::*;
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

pub(super) fn handle_system_action(
    ui: &mut IndosShellState,
    action: UiAction,
    is_real_finger: bool,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    match action {
        UiAction::OpenScreen(next) => {
            if next == ShellScreen::HardwareDiagnostics
                && !ui.is_scope_enforced(ConsentScope::DevDiagnostics)
            {
                ui.status_banner = "Diagnostics blocked (consent revoked)";
                ui.runtime.record_why(
                    ui.clock_sec,
                    crate::ui::app_runtime::WhyCategory::Security,
                    "Privacy Gate",
                    "Blocked Diagnostics View",
                    "DevDiagnostics consent revoked",
                );
                ui.full_dirty = true;
            } else if next == ShellScreen::LockScreen {
                ui.lock_device();
                ui.status_banner = next.title(ui.locale());
            } else if next == ui.screen {
                ui.status_banner = next.short_code();
                ui.mark_region_dirty(DirtyRect::STATUS_BAR);
            } else {
                ui.navigate_to(next);
                ui.status_banner = next.title(ui.locale());
            }
        }
        UiAction::NavBack => ui.navigate_back(),
        UiAction::NavHome => ui.navigate_home(),
        UiAction::ToggleLauncher => {
            if ui.screen == ShellScreen::AppLauncher {
                ui.navigate_home();
            } else {
                ui.navigate_to(ShellScreen::AppLauncher);
                ui.status_banner = "All applications";
            }
        }
        UiAction::CycleTheme => {
            let next_t = ui.theme().next();
            let res = ui.settings.set_theme(STORE_ALL_CAPS, next_t);
            let lbl = next_t.label();
            let hr = ui.current_local_hour();
            ui.learner.record_theme_change(hr);
            apply_settings_persist_result(ui, res.map(|_| ()), lbl);
        }
        UiAction::SelectTheme(t) => {
            let res = ui.settings.set_theme(STORE_ALL_CAPS, t);
            let lbl = t.label();
            let hr = ui.current_local_hour();
            ui.learner.record_theme_change(hr);
            apply_settings_persist_result(ui, res.map(|_| ()), lbl);
        }
        UiAction::CycleTextScale => {
            let next_s = ui.text_scale().toggle();
            let res = ui.settings.set_text_scale(STORE_ALL_CAPS, next_s);
            let lbl = next_s.label();
            apply_settings_persist_result(ui, res.map(|_| ()), lbl);
        }
        UiAction::CycleRefreshRate => {
            let next_r = ui.settings.refresh_rate().next();
            let res = ui.settings.set_refresh_rate(STORE_ALL_CAPS, next_r);
            ui.pending_refresh_rate_sync = true;
            let lbl = next_r.banner();
            apply_settings_persist_result(ui, res.map(|_| ()), lbl);
        }
        UiAction::CycleLocale => {
            let next_l = ui.locale().next();
            let res = ui.settings.set_locale(STORE_ALL_CAPS, next_l);
            let lbl = next_l.name();
            apply_settings_persist_result(ui, res.map(|_| ()), lbl);
        }
        UiAction::CycleTimezone => {
            let next_tz = ui.settings.timezone().next();
            let res = ui.settings.set_timezone(STORE_ALL_CAPS, next_tz);
            let wall_utc = ui.today_utc_sec;
            ui.alarms.reconcile_clock_or_tz_change(wall_utc, next_tz.offset_sec());
            apply_settings_persist_result(ui, res, next_tz.label());
        }
        UiAction::ToggleClock24h => {
            let next_24h = !ui.settings.clock_24h();
            let res = ui.settings.set_clock_24h(STORE_ALL_CAPS, next_24h);
            ui.motion.on_toggle_change(4, next_24h, ui.last_mono_ms, (36, 424, 1008, 108), ui.settings.reduced_motion());
            apply_settings_persist_result(
                ui,
                res,
                if next_24h { "24-hour clock" } else { "12-hour clock" },
            );
        }
        UiAction::ToggleReticle => {
            if !ui.is_scope_enforced(ConsentScope::DisplayOverlay) {
                ui.status_banner = "Overlay reticle blocked (consent revoked)";
                ui.full_dirty = true;
            } else {
                let next_r = ui.reticle_mode().toggle();
                let res = ui.settings.set_reticle_mode(STORE_ALL_CAPS, next_r);
                ui.motion.on_toggle_change(5, next_r == crate::ui::settings_store::ShellReticleMode::Always, ui.last_mono_ms, (36, 432, 1008, 116), ui.settings.reduced_motion());
                apply_settings_persist_result(ui, res, next_r.label());
            }
        }
        UiAction::ToggleReducedMotion => {
            let next_m = !ui.reduced_motion();
            let res = ui.settings.set_reduced_motion(STORE_ALL_CAPS, next_m);
            ui.motion.on_toggle_change(2, next_m, ui.last_mono_ms, (36, 316, 1008, 116), next_m);
            apply_settings_persist_result(
                ui,
                res,
                if next_m { "Reduced motion enabled" } else { "Standard 220ms animations" },
            );
        }
        UiAction::SetSettingsCategory(cat) => {
            ui.settings_category = cat;
            ui.settings_scroll_y = 0;
            ui.screen_scroll_y = 0;
            ui.scroll_vel_y_q8 = 0;
            ui.drag_scrolling = false;
            ui.motion.on_screen_push(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = cat.title();
            ui.full_dirty = true;
        }
        UiAction::ToggleHighContrast => {
            let next_hc = !ui.settings.high_contrast();
            let res = ui.settings.set_high_contrast(STORE_ALL_CAPS, next_hc);
            ui.motion.on_toggle_change(1, next_hc, ui.last_mono_ms, (36, 316, 1008, 116), ui.settings.reduced_motion());
            apply_settings_persist_result(
                ui,
                res,
                if next_hc { "High contrast enabled" } else { "Standard palette contrast" },
            );
        }
        UiAction::CycleMagnifier => {
            if !ui.is_scope_enforced(ConsentScope::DisplayOverlay) {
                ui.status_banner = "Magnifier blocked (overlay consent revoked)";
                ui.full_dirty = true;
            } else {
                let next_z = next_zoom_preset(ui.settings.magnifier_percent());
                match ui.settings.set_magnifier_percent(STORE_ALL_CAPS, next_z) {
                    Ok(z) => {
                        ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                        ui.a11y_scanner.pan_focus_x = ui.pointer_x;
                        ui.a11y_scanner.pan_focus_y = ui.pointer_y;
                        ui.status_banner = match z {
                            100 => "Magnifier 100% (Off)",
                            150 => "Magnifier 150%",
                            200 => "Magnifier 200%",
                            300 => "Magnifier 300%",
                            _ => "Magnifier 400%",
                        };
                        ui.runtime.record_why(
                            ui.clock_sec,
                            crate::ui::app_runtime::WhyCategory::System,
                            "Accessibility",
                            ui.status_banner,
                            "Viewport zoom changed",
                        );
                    }
                    Err(e) => ui.status_banner = store_err_banner(e),
                }
                ui.full_dirty = true;
            }
        }
        UiAction::ToggleSwitchAccess => {
            let next_sw = !ui.settings.switch_scan_enabled();
            match ui.settings.set_switch_scan(STORE_ALL_CAPS, next_sw) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    if next_sw {
                        ui.pointer_k58 = true;
                    }
                    ui.motion.on_toggle_change(3, next_sw, ui.last_mono_ms, (36, 664, 1008, 116), ui.settings.reduced_motion());
                    ui.status_banner = if next_sw {
                        "Switch access scanning active"
                    } else {
                        "Switch access paused"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::ToggleConsent(scope) => {
            ui.sync_security_baseline();
            let mut candidate = ui.settings;
            match candidate.toggle_consent(STORE_ALL_CAPS, scope, ui.clock_sec) {
                Ok(granted) => {
                    let sec = (ui.security_hooks.sync_consent)(
                        scope,
                        granted,
                        ui.notifications.ais_mode,
                        ui.clock_sec,
                    );
                    if sec.broker_active && !sec.applied {
                        // Fail-closed: discard candidate so UI and ConsentBroker never split-brain (`HIGH-01`, `HIGH-02`).
                        ui.status_banner = if sec.status_message.is_empty() {
                            "Consent change rejected (audit/broker full)"
                        } else {
                            sec.status_message
                        };
                        ui.full_dirty = true;
                        return;
                    }
                    ui.settings = candidate;
                    if scope == ConsentScope::AisAdvisory {
                        ui.notifications.ais_mode = sec.effective_ais_mode;
                    }
                    if sec.audit_seq.is_some() {
                        ui.last_audit_seq = sec.audit_seq;
                    }
                    let summary = if granted { "Consent granted" } else { "Consent revoked" };
                    // Advisory shade notice is non-fatal when privacy change and kernel audit already committed.
                    let _ = ui.notifications.post_with_audit(
                        crate::ui::notifications::CAP_NOTIFY_POST,
                        "ind.sys.privacy",
                        "Privacy",
                        crate::ui::notifications::NotifPriority::Normal,
                        ui.clock_sec,
                        scope.label(),
                        summary,
                        Some(summary),
                        sec.audit_seq,
                    );
                    ui.runtime.record_why(
                        ui.clock_sec,
                        crate::ui::app_runtime::WhyCategory::Security,
                        "Privacy Settings",
                        summary,
                        scope.label(),
                    );
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.motion.on_toggle_change(10 + (scope as u32), granted, ui.last_mono_ms, (36, 432, 1008, 600), ui.settings.reduced_motion());
                    ui.status_banner = summary;
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::VerifySettingsIntegrity => {
            ui.status_banner = if ui.settings.verify_integrity() {
                "Settings integrity verified"
            } else {
                "Settings checksum mismatch detected"
            };
            ui.full_dirty = true;
        }
        UiAction::ResetSettingsDefaults => perform_settings_reset(ui),
        UiAction::RestartDevice => request_power_confirmation(ui, ConfirmModalKind::RestartDevice),
        UiAction::ShutdownDevice => request_power_confirmation(ui, ConfirmModalKind::ShutdownDevice),
        UiAction::SetShadeTab(tab) => {
            ui.notifications.active_tab = tab;
            if ui.screen != ShellScreen::QuickSettings {
                ui.navigate_to(ShellScreen::QuickSettings);
            }
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = match tab {
                ShadeViewTab::QuickControls => "Quick Controls",
                ShadeViewTab::Notifications => "Notifications",
                ShadeViewTab::ConsentReceipts => "Consent Receipts",
            };
            ui.full_dirty = true;
        }
        UiAction::ToggleDnd => {
            match ui.notifications.toggle_dnd(CAP_QUICK_SETTINGS_WRITE) {
                Ok(true) => ui.status_banner = "Do Not Disturb enabled",
                Ok(false) => ui.status_banner = "Do Not Disturb off",
                Err(_) => ui.status_banner = "DND toggle permission denied",
            }
            ui.full_dirty = true;
        }
        UiAction::ToggleNotifGrouping => {
            ui.notifications.group_by_app = !ui.notifications.group_by_app;
            ui.status_banner = if ui.notifications.group_by_app {
                "Grouped by application"
            } else {
                "Chronological order"
            };
            ui.full_dirty = true;
        }
        UiAction::CycleAisMode => {
            let target_mode = ui.notifications.ais_mode.next();
            apply_ais_mode_change(
                ui,
                target_mode,
                false,
                "AIS policy unchanged (audit/broker full)",
                "AIS policy: Active",
                "AIS policy: Restricted",
                "AIS kill switch engaged",
                "AIS Policy",
                "Updated from Quick Controls",
            );
        }
        UiAction::ToggleAisKillSwitch => {
            let target_mode = if ui.notifications.ais_mode == AisSafetyMode::Killed {
                AisSafetyMode::Active
            } else {
                AisSafetyMode::Killed
            };
            apply_ais_mode_change(
                ui,
                target_mode,
                true,
                "AIS kill toggle failed (audit/broker full)",
                "AIS restored to Active",
                "AIS policy: Restricted",
                "AIS kill switch active",
                "AIS Kill Switch",
                "Manual hardware/shade kill switch",
            );
        }
        UiAction::MarkNotifRead(id) => {
            ui.status_banner = match ui.notifications.mark_read(id) {
                Ok(()) => "Notification marked read",
                Err(_) => "Notification not found",
            };
            ui.full_dirty = true;
        }
        UiAction::DismissNotif(id) => {
            ui.status_banner = match ui.notifications.dismiss(id) {
                Ok(()) => "Notification dismissed",
                Err(_) => "Notification already cleared",
            };
            ui.full_dirty = true;
        }
        UiAction::ClearAllNotifs => {
            let cleared = ui.notifications.dismiss_all_visible();
            ui.status_banner = if cleared > 0 {
                "Visible notifications cleared"
            } else {
                "No visible notifications"
            };
            ui.full_dirty = true;
        }
        UiAction::DismissReceipt(rid) => {
            ui.status_banner = match ui.notifications.dismiss_receipt(rid) {
                Ok(()) => "Consent receipt acknowledged",
                Err(_) => "Consent receipt not found",
            };
            ui.full_dirty = true;
        }
        UiAction::OpenApp(slot) => {
            let scr = app_slot_to_screen(slot);
            if scr == ShellScreen::HardwareDiagnostics
                && !ui.is_scope_enforced(ConsentScope::DevDiagnostics)
            {
                ui.status_banner = "Diagnostics blocked (consent revoked)";
                ui.full_dirty = true;
            } else {
                ui.navigate_to(scr);
                ui.status_banner = scr.title(ui.locale());
            }
        }
        UiAction::ToggleAppPin(slot) => {
            match ui.runtime.toggle_pin(APP_ALL_CAPS, slot) {
                Ok(pinned) => {
                    ui.status_banner = if pinned { "App pinned in Recents" } else { "App unpinned" };
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SuspendApp(slot) => {
            ui.status_banner = match ui.runtime.suspend_app(APP_ALL_CAPS, slot, ui.clock_sec) {
                Ok(()) => "App suspended cleanly",
                Err(e) => runtime_err_banner(e),
            };
            ui.full_dirty = true;
        }
        UiAction::CloseRecentsTask(slot) => {
            match ui.runtime.terminate_app(APP_ALL_CAPS, slot, ui.clock_sec) {
                Ok(()) => {
                    ui.focus_idx = 0;
                    ui.captured_target_idx = None;
                    ui.status_banner = "Task closed";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::ClearUnpinnedTasks => {
            let closed = ui.runtime.clear_all_unpinned(APP_ALL_CAPS, ui.clock_sec).unwrap_or(0);
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = if closed > 0 {
                "Cleared unpinned tasks"
            } else {
                "Pinned tasks retained"
            };
            ui.full_dirty = true;
        }
        UiAction::SimulateAppFault(slot) => {
            let title = ui.runtime.contain_app_fault(slot, ui.clock_sec, "Isolated runtime exception");
            let _ = ui.notifications.post(
                crate::ui::notifications::CAP_NOTIFY_POST,
                "ind.sys.runtime",
                title,
                crate::ui::notifications::NotifPriority::High,
                ui.clock_sec,
                "App stopped safely",
                "Fault contained; sibling apps unaffected",
                Some("Crash containment isolated task"),
            );
            ui.screen = ShellScreen::Recents;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = "App fault contained";
            ui.full_dirty = true;
        }
        UiAction::ReprobeTouchIc => {
            if !ui.is_scope_enforced(ConsentScope::DevDiagnostics) {
                ui.status_banner = "HW probe blocked (diagnostics consent revoked)";
                ui.runtime.record_why(
                    ui.clock_sec,
                    crate::ui::app_runtime::WhyCategory::Security,
                    "Privacy Gate",
                    "Blocked HW Reprobe",
                    "DevDiagnostics consent revoked",
                );
                ui.full_dirty = true;
            } else {
                on_reprobe_touch();
                ui.status_banner = "Touch controller checked";
                ui.full_dirty = true;
            }
        }
        UiAction::NextDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 1) % 4;
            ui.status_banner = "Pattern updated";
            ui.full_dirty = true;
        }
        UiAction::PrevDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 3) % 4;
            ui.status_banner = "Pattern updated";
            ui.full_dirty = true;
        }
        UiAction::ClearTouchPad => ui.clear_trace(),
        UiAction::ToggleTouchDebugOverlay => {
            ui.touch_debug_overlay = !ui.touch_debug_overlay;
            ui.status_banner = if ui.touch_debug_overlay {
                "Touch debug overlay on"
            } else {
                "Touch debug overlay off"
            };
            ui.full_dirty = true;
        }
        UiAction::TouchCanvasSample => {
            ui.record_trace_point(ui.pointer_x, ui.pointer_y, is_real_finger, false);
            ui.status_banner = "Point sampled";
            ui.full_dirty = true;
        }
        UiAction::LauncherOpenSearch => {
            ui.launcher_category = LauncherCategory::All;
            ui.launcher_search_open = true;
            if ui.screen != ShellScreen::AppLauncher {
                ui.navigate_to(ShellScreen::AppLauncher);
            }
            ui.status_banner = "Search applications";
            ui.full_dirty = true;
        }
        UiAction::LauncherToggleSearch => {
            ui.launcher_search_open = !ui.launcher_search_open;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = if ui.launcher_search_open {
                "Search keyboard active"
            } else {
                "Search keyboard closed"
            };
            ui.full_dirty = true;
        }
        UiAction::LauncherSetCategory(cat) => {
            ui.launcher_category = cat;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = cat.label();
            ui.full_dirty = true;
        }
        UiAction::LauncherSearchChar(ch) => {
            ui.launcher_push_char(ch);
            ui.status_banner = "Search updated";
            if ui.screen == ShellScreen::AppLauncher && ui.launcher_search_open {
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: 196,
                    w: HANOIP_WIDTH,
                    h: 2128,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::LauncherSearchBackspace => {
            ui.launcher_pop_char();
            ui.status_banner = "Search updated";
            if ui.screen == ShellScreen::AppLauncher && ui.launcher_search_open {
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: 196,
                    w: HANOIP_WIDTH,
                    h: 2128,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::LauncherSearchClear => {
            ui.launcher_clear_search();
            ui.launcher_category = LauncherCategory::All;
            ui.launcher_search_open = false;
            ui.status_banner = "Search cleared";
            ui.full_dirty = true;
        }
        UiAction::SetShadeExpanded(expanded) => {
            ui.shade_expanded = expanded;
            if expanded && ui.notifications.active_tab == ShadeViewTab::QuickControls {
                ui.status_banner = "Control Center expanded";
            } else if expanded {
                ui.notifications.active_tab = ShadeViewTab::QuickControls;
                ui.status_banner = "Control Center expanded";
            } else {
                ui.status_banner = "Quick Controls compact";
            }
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.full_dirty = true;
        }
        UiAction::ToggleSilentMode => {
            match ui.settings.toggle_silent_mode(STORE_ALL_CAPS) {
                Ok(silent) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    let hr = ui.current_local_hour();
                    ui.learner.record_shortcut_tap(hr);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::SilentMode,
                        if silent { 0 } else { ui.settings.volume_percent() },
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                    ui.status_banner = if silent {
                        "Silent mode enabled"
                    } else {
                        "Ring mode active"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::StepVolume(delta) => {
            match ui.settings.adjust_volume_percent(STORE_ALL_CAPS, delta as i16) {
                Ok(pct) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::Volume,
                        pct,
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                    ui.status_banner = if pct == 0 {
                        "Volume muted (0%)"
                    } else {
                        "Volume updated"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::StepBrightness(delta) => {
            match ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta as i16) {
                Ok(pct) => {
                    record_brightness_update(ui, pct);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::Brightness,
                        pct,
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                }
                Err(e) => {
                    ui.status_banner = store_err_banner(e);
                    ui.full_dirty = true;
                }
            }
        }
        UiAction::ApplyBrightnessBar => {
            let cur = ui.settings.brightness_percent();
            let next = if cur >= 100 { 10 } else { cur.saturating_add(10).min(100) };
            set_brightness_pref(ui, next);
            ui.motion.trigger_hud(
                crate::ui::motion::HudKind::Brightness,
                ui.settings.brightness_percent(),
                ui.last_mono_ms,
                ui.settings.reduced_motion(),
            );
        }
        UiAction::ToggleDiagUfsPage => {
            ui.diag_ufs_page = !ui.diag_ufs_page;
            ui.status_banner = if ui.diag_ufs_page {
                "UFS U0-B DMA & memory map"
            } else {
                "Diagnostics overview"
            };
            ui.full_dirty = true;
        }
        UiAction::ShowUnavailable(msg) => {
            ui.status_banner = msg;
            ui.full_dirty = true;
        }
        UiAction::OpenSettingsCategory(cat) => {
            ui.navigate_to(ShellScreen::Settings);
            ui.settings_category = cat;
            ui.settings_scroll_y = 0;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = match cat {
                SettingsCategory::Network => {
                    if ui.wifi_hw_ready {
                        "Wi-Fi & Network: Ready"
                    } else if ui.wifi_hw_initializing {
                        "Wi-Fi & Network: Starting"
                    } else if ui.wifi.desired_enabled {
                        "Wi-Fi & Network: Disconnected"
                    } else {
                        "Wi-Fi & Network: Off"
                    }
                }
                SettingsCategory::Bluetooth => {
                    if ui.bt_hw_ready {
                        "Bluetooth: Ready"
                    } else if ui.bt_hw_initializing {
                        "Bluetooth: Starting"
                    } else if ui.bluetooth.desired_enabled {
                        "Bluetooth: Disconnected"
                    } else {
                        "Bluetooth: Off"
                    }
                }
                SettingsCategory::Audio => "Sound & Audio",
                SettingsCategory::Battery => ui.battery.status_summary,
                _ => cat.title(),
            };
            ui.full_dirty = true;
        }
        UiAction::LockDevice => {
            ui.lock_device();
            ui.status_banner = "Ind OS Locked";
        }
        UiAction::UnlockDevice => {
            ui.unlock_device();
            ui.status_banner = "Ind OS Unlocked";
        }
        UiAction::OpenConfirmModal(kind) => {
            if matches!(kind, ConfirmModalKind::RestartDevice | ConfirmModalKind::ShutdownDevice) {
                request_power_confirmation(ui, kind);
            } else {
                ui.open_confirm_modal(kind);
            }
        }
        UiAction::ConfirmModalAccept => {
            ui.status_banner = "No confirmation dialog open";
            ui.full_dirty = true;
        }
        UiAction::DismissConfirmModal => {
            ui.dismiss_confirm_modal();
            ui.status_banner = "No confirmation dialog open";
        }
        _ => {}
    }
}

pub(super) fn record_brightness_update(ui: &mut IndosShellState, pct: u8) {
    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
    ui.motion.trigger_hud(
        crate::ui::motion::HudKind::Brightness,
        pct,
        ui.last_mono_ms,
        ui.settings.reduced_motion(),
    );
    let next_banner = if pct <= 10 {
        "Brightness at 10% safety floor"
    } else if pct >= 100 {
        "Brightness at 100% max"
    } else {
        "Brightness updated (10-100%)"
    };
    let banner_changed = ui.status_banner != next_banner;
    ui.status_banner = next_banner;
    // Isolate brightness drags to slider + HUD pill unless status footer text also changed.
    let hud_band = DirtyRect { x: 276, y: 112, w: 528, h: 100 };
    if banner_changed
        && ((ui.screen == ShellScreen::Settings && ui.settings_category == SettingsCategory::Appearance)
            || ui.screen == ShellScreen::QuickSettings)
    {
        ui.mark_region_dirty(DirtyRect {
            x: 0,
            y: 108,
            w: HANOIP_WIDTH,
            h: 2224,
        });
    } else if ui.screen == ShellScreen::Settings && ui.settings_category == SettingsCategory::Appearance {
        let sy = (1076i32 - ui.settings_scroll_y).clamp(104, 2120) as usize;
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: sy,
            w: CONTENT_W,
            h: 204,
        });
        ui.mark_region_dirty(hud_band);
    } else if ui.screen == ShellScreen::QuickSettings {
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: 616,
            w: CONTENT_W,
            h: 260,
        });
        ui.mark_region_dirty(hud_band);
    } else {
        ui.mark_region_dirty(hud_band);
    }
}

pub(super) fn set_brightness_pref(ui: &mut IndosShellState, target_pct: u8) {
    match ui.settings.set_brightness_percent(STORE_ALL_CAPS, target_pct) {
        Ok(pct) => record_brightness_update(ui, pct),
        Err(e) => {
            ui.status_banner = store_err_banner(e);
            ui.full_dirty = true;
        }
    }
}

pub(super) fn apply_brightness_bar_x(ui: &mut IndosShellState, tgt: UiTarget, px: u32) {
    let pad = 16u32;
    let x0 = tgt.x.saturating_add(pad);
    let span = tgt.w.saturating_sub(pad.saturating_mul(2)).max(1);
    let rel = px.clamp(x0, x0.saturating_add(span)).saturating_sub(x0);
    let pct = 10u8 + (((rel * 90) + (span / 2)) / span) as u8;
    set_brightness_pref(ui, pct);
}

pub(super) fn sync_audio_policy_state(ui: &mut IndosShellState) {
    ui.pending_audio_policy_sync = true;
    ui.audio_svc.sync_policy(
        ui.settings.sound_mode(),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Media),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Ring),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Alarm),
        ui.settings.audio_route(),
    );
}


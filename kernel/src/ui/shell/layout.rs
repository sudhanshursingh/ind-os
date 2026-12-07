//! Single-source interactive target layout calculation and hit testing.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{push_brightness_slider_targets, push_text_keyboard_targets};
use crate::ui::app_runtime::{AppSlot, MAX_APPS};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{month_grid_info, CalEditorField, CalView, CivilDate, MAX_CAL_EVENTS};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactGroup, ContactsView, MAX_CONTACTS};
use crate::ui::connectivity::{WifiEditorField, WifiView};
use crate::ui::settings_store::{
    AudioOutputRoute, AudioStreamKind, ConsentScope, SettingsCategory, SoundMode,
};
use crate::ui::tokens::{
    CARD_GAP_PX, CONTENT_W, HANOIP_WIDTH, NAV_BAR_Y, SCREEN_MARGIN_X, STATUS_BAR_H, ThemeId,
};

/// Authoritative single-source interactive layout table shared by rendering & touch routing.
pub fn layout_targets(ui: &IndosShellState) -> TargetList {
    layout_targets_internal(ui, true)
}

/// Unscrolled logical-canvas layout targets for renderers whose `TransitionSurface` applies scroll offset.
pub fn layout_targets_unscrolled(ui: &IndosShellState) -> TargetList {
    layout_targets_internal(ui, false)
}

fn layout_targets_internal(ui: &IndosShellState, apply_scroll: bool) -> TargetList {
    let mut t = TargetList::new();
    let mut next_id = 0u8;

    let cw = CONTENT_W as u32; // 1008
    let mx = SCREEN_MARGIN_X as u32; // 36
    let col_w = (cw - CARD_GAP_PX as u32) / 2; // 494
    let col2_x = mx + col_w + CARD_GAP_PX as u32; // 550

    // Modal overlay captures exclusively the modal scrim & actions cleanly (zero bleed-through)
    if let Some(modal) = ui.active_modal {
        t.push(UiTarget {
            id: next_id,
            x: 0,
            y: STATUS_BAR_H as u32,
            w: HANOIP_WIDTH as u32,
            h: 680,
            label: "Dismiss Dialog",
            role: UiRole::SecondaryCard,
            action: UiAction::DismissConfirmModal,
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: 76,
            y: 1236,
            w: 448,
            h: 104,
            label: "Cancel",
            role: UiRole::ActionBtn,
            action: UiAction::DismissConfirmModal,
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: 556,
            y: 1236,
            w: 448,
            h: 104,
            label: modal.confirm_label(),
            role: UiRole::PrimaryCard,
            action: UiAction::ConfirmModalAccept,
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: 0,
            y: 1396,
            w: HANOIP_WIDTH as u32,
            h: (NAV_BAR_Y as u32).saturating_sub(1396),
            label: "Close Overlay",
            role: UiRole::SecondaryCard,
            action: UiAction::DismissConfirmModal,
        });
        let _ = next_id;
        return t;
    }

    // Isolated Lock Screen exposes no unlocked navigation chrome
    if ui.screen == ShellScreen::LockScreen {
        if ui.music.is_playing || ui.music.is_paused {
            for &(tx, tw, lbl, role, act) in &[
                (mx + 24, 280u32, "Prev", UiRole::ActionBtn, UiAction::MusicPrev),
                (mx + 324, 360, if ui.music.is_playing { "Pause" } else { "Play" }, UiRole::PrimaryCard, UiAction::MusicPlayPause),
                (mx + 704, 280, "Next", UiRole::ActionBtn, UiAction::MusicNext),
            ] {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 1320,
                    w: tw,
                    h: 68,
                    label: lbl,
                    role,
                    action: act,
                });
                next_id += 1;
            }
        }
        if ui.alarms.active_ringing().is_some() {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1580,
                w: col_w,
                h: 108,
                label: "Snooze Alarm",
                role: UiRole::ActionBtn,
                action: UiAction::AlarmSnoozeRinging,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1580,
                w: col_w,
                h: 108,
                label: "Dismiss Alarm",
                role: UiRole::PrimaryCard,
                action: UiAction::AlarmDismissRinging,
            });
            next_id += 1;
        }
        t.push(UiTarget {
            id: next_id,
            x: mx,
            y: 1720,
            w: cw,
            h: 112,
            label: "Unlock Ind OS",
            role: UiRole::PrimaryCard,
            action: UiAction::UnlockDevice,
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: mx,
            y: 1852,
            w: col_w,
            h: 104,
            label: "AIS Lockdown",
            role: UiRole::ActionBtn,
            action: UiAction::OpenConfirmModal(ConfirmModalKind::AisLockdown),
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: col2_x,
            y: 1852,
            w: col_w,
            h: 104,
            label: "Emergency Info",
            role: UiRole::UnavailableBtn,
            action: UiAction::ShowUnavailable(
                "Emergency cellular dialer unavailable: modem driver pending",
            ),
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: mx,
            y: 1976,
            w: cw,
            h: 104,
            label: "Restart / Power Off",
            role: UiRole::SecondaryCard,
            action: UiAction::OpenScreen(ShellScreen::PowerOptions),
        });
        let _ = next_id;
        return t;
    }

    // Zone 1: Status bar quick pull-down tap target (`targets[0]`)
    t.push(UiTarget {
        id: next_id,
        x: 0,
        y: 0,
        w: HANOIP_WIDTH as u32,
        h: STATUS_BAR_H as u32,
        label: "Quick Settings",
        role: UiRole::StatusBarPull,
        action: UiAction::OpenScreen(ShellScreen::QuickSettings),
    });
    next_id += 1;

    // Zone 3: Persistent Navigation Bar (`targets[1..=3]`)
    let nav_y = (NAV_BAR_Y + 16) as u32;
    for (nx, lbl, role, act) in [
        (24u32, "Back", UiRole::NavBackBtn, UiAction::NavBack),
        (372u32, "Home", UiRole::NavHomeBtn, UiAction::NavHome),
        (720u32, "Apps", UiRole::NavAppsBtn, UiAction::ToggleLauncher),
    ] {
        t.push(UiTarget {
            id: next_id,
            x: nx,
            y: nav_y,
            w: 336,
            h: 96,
            label: lbl,
            role,
            action: act,
        });
        next_id += 1;
    }

    match ui.screen {
        ShellScreen::Home => {
            super::layout_core::push_home_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::AppLauncher => {
            super::layout_core::push_launcher_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::QuickSettings => {
            super::layout_core::push_quick_settings_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::Notifications => {
            super::layout_core::push_notifications_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::Settings => {
            if ui.settings_category != SettingsCategory::Root {
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 204,
                    w: 360,
                    h: 72,
                    label: "All Settings",
                    role: UiRole::ActionBtn,
                    action: UiAction::SetSettingsCategory(SettingsCategory::Root),
                });
                next_id += 1;
            }
            match ui.settings_category {
                SettingsCategory::Root => {
                    let root_rows = [
                        (256u32, 104u32, "Wi-Fi & Network", UiAction::SetSettingsCategory(SettingsCategory::Network)),
                        (360u32, 104u32, "Bluetooth", UiAction::SetSettingsCategory(SettingsCategory::Bluetooth)),
                        (464u32, 104u32, "Sound & Audio", UiAction::SetSettingsCategory(SettingsCategory::Audio)),
                        (568u32, 104u32, "Battery & Power", UiAction::SetSettingsCategory(SettingsCategory::Battery)),
                        (672u32, 104u32, "Screenshots & Capture", UiAction::SetSettingsCategory(SettingsCategory::Screenshots)),
                        (776u32, 104u32, "Location & GNSS", UiAction::SetSettingsCategory(SettingsCategory::Location)),
                        (880u32, 104u32, "Appearance & Display", UiAction::SetSettingsCategory(SettingsCategory::Appearance)),
                        (984u32, 104u32, "Navigation & Touch", UiAction::SetSettingsCategory(SettingsCategory::Navigation)),
                        (1088u32, 104u32, "Privacy & Consents", UiAction::SetSettingsCategory(SettingsCategory::Privacy)),
                        (1192u32, 104u32, "Accessibility", UiAction::SetSettingsCategory(SettingsCategory::Accessibility)),
                        (1296u32, 104u32, "System & Storage", UiAction::SetSettingsCategory(SettingsCategory::System)),
                        (1468u32, 120u32, "About Ind OS", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (1588u32, 120u32, "Developer Details & Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
                    ];
                    for &(ry, rh, lbl, act) in root_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: rh,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Battery => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1120,
                        w: CONTENT_W as u32,
                        h: 108,
                        label: "Refresh Battery Status",
                        role: UiRole::PrimaryCard,
                        action: UiAction::RefreshBatteryStatus,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1248,
                        w: col_w,
                        h: 108,
                        label: "Power Options",
                        role: UiRole::SecondaryCard,
                        action: UiAction::OpenScreen(ShellScreen::PowerOptions),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 1248,
                        w: col_w,
                        h: 108,
                        label: "Hardware Diagnostics",
                        role: UiRole::SecondaryCard,
                        action: UiAction::OpenScreen(ShellScreen::HardwareDiagnostics),
                    });
                    next_id += 1;
                }
                SettingsCategory::Screenshots => {
                    let s_rows = [
                        (560u32, "Image Format", UiAction::ScreenshotCycleFormat),
                        (668u32, "Save Location", UiAction::ScreenshotCycleLocation),
                        (776u32, "Capture Notification", UiAction::ScreenshotToggleNotify),
                        (884u32, "Auto Preview", UiAction::ScreenshotTogglePreview),
                        (992u32, "Button Shortcut", UiAction::ScreenshotCycleShortcut),
                    ];
                    for &(ry, lbl, act) in s_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 108,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1132,
                        w: col_w,
                        h: 112,
                        label: "Capture Screen",
                        role: UiRole::PrimaryCard,
                        action: UiAction::CaptureScreenshotNow,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 1132,
                        w: col_w,
                        h: 112,
                        label: "Open Gallery",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ScreenshotOpenGallery,
                    });
                    next_id += 1;
                }
                SettingsCategory::Location => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 596,
                        w: col_w,
                        h: 104,
                        label: "Location Switch",
                        role: UiRole::ActionBtn,
                        action: UiAction::LocationToggleMaster,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 596,
                        w: col_w,
                        h: 104,
                        label: "Provider Mode",
                        role: UiRole::SecondaryCard,
                        action: UiAction::LocationCycleMode,
                    });
                    next_id += 1;
                    let apps = [
                        crate::ui::location::LocationAppId::Camera,
                        crate::ui::location::LocationAppId::Clock,
                        crate::ui::location::LocationAppId::Messages,
                        crate::ui::location::LocationAppId::IndStore,
                    ];
                    for (i, &app) in apps.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 780 + (i as u32) * 108,
                            w: cw,
                            h: 108,
                            label: app.label(),
                            role: UiRole::SecondaryCard,
                            action: UiAction::LocationToggleAppPerm(app),
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1244,
                        w: cw,
                        h: 112,
                        label: "Update Location Fix",
                        role: UiRole::PrimaryCard,
                        action: UiAction::LocationRequestProbeFix,
                    });
                    next_id += 1;
                }
                SettingsCategory::Audio => {
                    for (i, &mode) in SoundMode::ALL.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (i as u32) * 344,
                            y: 572,
                            w: 320,
                            h: 84,
                            label: mode.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::SetSoundMode(mode),
                        });
                        next_id += 1;
                    }
                    for (i, &stream) in AudioStreamKind::ALL.iter().enumerate() {
                        let ry = 684 + (i as u32) * 152;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 20,
                            y: ry + 22,
                            w: 120,
                            h: 88,
                            label: "-",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepStreamVolume(stream, -10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 832,
                            y: ry + 22,
                            w: 156,
                            h: 88,
                            label: "+",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepStreamVolume(stream, 10),
                        });
                        next_id += 1;
                    }
                    for (i, &route) in AudioOutputRoute::ALL.iter().enumerate() {
                        let rx = if i % 2 == 0 { mx } else { col2_x };
                        let ry = 1176 + ((i / 2) as u32) * 104;
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: ry,
                            w: col_w,
                            h: 88,
                            label: route.label(),
                            role: UiRole::SecondaryCard,
                            action: UiAction::SelectAudioRoute(route),
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1388,
                        w: CONTENT_W as u32,
                        h: 84,
                        label: "Test Audio Chime",
                        role: UiRole::PrimaryCard,
                        action: UiAction::TestAudioChime,
                    });
                    next_id += 1;
                }
                SettingsCategory::Bluetooth => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 564,
                        w: col_w,
                        h: 88,
                        label: "Bluetooth Radio",
                        role: UiRole::PrimaryCard,
                        action: UiAction::BtToggleRadio,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 564,
                        w: col_w,
                        h: 88,
                        label: "Scan LE Devices",
                        role: UiRole::SecondaryCard,
                        action: UiAction::BtScanNow,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 668,
                        w: col_w,
                        h: 84,
                        label: "Discoverable",
                        role: UiRole::ActionBtn,
                        action: UiAction::BtToggleDiscoverable,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 668,
                        w: col_w,
                        h: 84,
                        label: "Verify HCI Codec",
                        role: UiRole::SecondaryCard,
                        action: UiAction::BtVerifyHciCodec,
                    });
                    next_id += 1;
                    let mut row = 0u32;
                    for d in ui.bluetooth.devices.iter() {
                        if !d.active {
                            continue;
                        }
                        if row >= 4 {
                            break;
                        }
                        let ry = 840 + row * 140;
                        let is_conn = ui.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected
                            && ui.bluetooth.selected_device_id == Some(d.id);
                        t.push(UiTarget {
                            id: next_id,
                            x: 596,
                            y: ry + 20,
                            w: 212,
                            h: 84,
                            label: if is_conn { "Disconnect" } else { "Connect" },
                            role: UiRole::SecondaryCard,
                            action: if is_conn {
                                UiAction::BtDisconnect(d.id)
                            } else {
                                UiAction::BtAttemptConnect(d.id)
                            },
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 824,
                            y: ry + 20,
                            w: 200,
                            h: 84,
                            label: "Unpair",
                            role: UiRole::ActionBtn,
                            action: UiAction::BtUnpairDevice(d.id),
                        });
                        next_id += 1;
                        row += 1;
                    }
                    let mut srow = 0u32;
                    for (raw_idx, sr) in ui.bluetooth.scan_results.iter().enumerate() {
                        if !sr.active || srow >= 3 {
                            continue;
                        }
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 20,
                            y: 1554 + srow * 120,
                            w: cw - 40,
                            h: 104,
                            label: "Connect Scanned BT Device",
                            role: UiRole::ActionBtn,
                            action: UiAction::BtPairScanned(raw_idx),
                        });
                        next_id += 1;
                        srow += 1;
                    }
                }
                SettingsCategory::Network => {
                    match ui.wifi.view {
                        WifiView::Overview => {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 564,
                                w: col_w,
                                h: 88,
                                label: "Wi-Fi Radio",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiToggleRadio,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 564,
                                w: col_w,
                                h: 88,
                                label: "Scan Networks",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiScanNow,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: 736,
                                y: 676,
                                w: 308,
                                h: 72,
                                label: "+ Add Network",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiOpenAddProfile,
                            });
                            next_id += 1;
                            let mut row = 0u32;
                            for p in ui.wifi.profiles.iter() {
                                if !p.active {
                                    continue;
                                }
                                if row >= 5 {
                                    break;
                                }
                                let ry = 772 + row * 140;
                                let is_conn = matches!(
                                    ui.wifi.phase,
                                    crate::ui::connectivity::WifiRadioPhase::Connected
                                        | crate::ui::connectivity::WifiRadioPhase::DhcpWait
                                        | crate::ui::connectivity::WifiRadioPhase::Authenticating
                                ) && ui.wifi.selected_profile_id == Some(p.id);
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 596,
                                    y: ry + 20,
                                    w: 212,
                                    h: 84,
                                    label: if is_conn { "Disconnect" } else { "Connect" },
                                    role: UiRole::SecondaryCard,
                                    action: if is_conn {
                                        UiAction::WifiDisconnect(p.id)
                                    } else {
                                        UiAction::WifiAttemptConnect(p.id)
                                    },
                                });
                                next_id += 1;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 824,
                                    y: ry + 20,
                                    w: 200,
                                    h: 84,
                                    label: "Forget",
                                    role: UiRole::ActionBtn,
                                    action: UiAction::WifiDeleteProfile(p.id),
                                });
                                next_id += 1;
                                row += 1;
                            }
                            let mut srow = 0u32;
                            for (raw_idx, ap) in ui.wifi.scan_results.iter().enumerate() {
                                if !ap.active || srow >= 3 {
                                    continue;
                                }
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + 20,
                                    y: 1614 + srow * 120,
                                    w: cw - 40,
                                    h: 104,
                                    label: "Select Scanned AP",
                                    role: UiRole::ActionBtn,
                                    action: UiAction::WifiSelectScannedAp(raw_idx),
                                });
                                next_id += 1;
                                srow += 1;
                            }
                        }
                        WifiView::AddProfile => {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 316,
                                w: cw,
                                h: 112,
                                label: "SSID",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiSetField(WifiEditorField::Ssid),
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 448,
                                w: col_w,
                                h: 88,
                                label: "Security",
                                role: UiRole::ActionBtn,
                                action: UiAction::WifiCycleSecurity,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 448,
                                w: col_w,
                                h: 88,
                                label: "Auto-Connect",
                                role: UiRole::ActionBtn,
                                action: UiAction::WifiToggleAutoConnect,
                            });
                            next_id += 1;
                            if ui.wifi.draft_security.requires_psk() {
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 556,
                                    w: cw,
                                    h: 112,
                                    label: "Passphrase",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::WifiSetField(WifiEditorField::Psk),
                                });
                                next_id += 1;
                            }
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 692,
                                w: col_w,
                                h: 96,
                                label: "Cancel",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiCancelAddProfile,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 692,
                                w: col_w,
                                h: 96,
                                label: "Save Network",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiSaveProfile,
                            });
                            next_id += 1;
                            push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                        }
                    }
                }
                SettingsCategory::Appearance => {
                    let themes = [
                        ThemeId::MidnightZero,
                        ThemeId::DaylightCrisp,
                        ThemeId::OledObsidian,
                        ThemeId::AmberNight,
                    ];
                    for (idx, &th) in themes.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: if idx % 2 == 0 { mx } else { col2_x },
                            y: 316 + ((idx / 2) as u32) * 124,
                            w: col_w,
                            h: 108,
                            label: th.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::SelectTheme(th),
                        });
                        next_id += 1;
                    }
                    let app_rows = [
                        (592u32, "Text Size", UiAction::CycleTextScale),
                        (708u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (824u32, "Display Calibration", UiAction::OpenScreen(ShellScreen::DisplayTest)),
                    ];
                    for &(ry, lbl, act) in app_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 116,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    push_brightness_slider_targets(&mut t, &mut next_id, mx, 1028, 68);
                }
                SettingsCategory::Navigation => {
                    let nav_rows = [
                        (316u32, "Motion & Transitions", UiAction::ToggleReducedMotion),
                        (432u32, "Touch Indicator", UiAction::ToggleReticle),
                        (548u32, "Touch Studio Canvas", UiAction::OpenScreen(ShellScreen::TouchTest)),
                    ];
                    for &(ry, lbl, act) in nav_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 116,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Privacy => {
                    for (idx, &scope) in ConsentScope::ALL.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 432 + (idx as u32) * 144,
                            w: cw,
                            h: 128,
                            label: scope.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::ToggleConsent(scope),
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + cw - 320,
                        y: 1052,
                        w: 296,
                        h: 72,
                        label: "Personal Learning",
                        role: UiRole::ActionBtn,
                        action: UiAction::LearnerToggleEnable,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 24,
                        y: 1236,
                        w: 468,
                        h: 80,
                        label: "Pause Learning",
                        role: UiRole::SecondaryCard,
                        action: UiAction::LearnerTogglePause,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 516,
                        y: 1236,
                        w: 468,
                        h: 80,
                        label: "Clear Learned Data",
                        role: UiRole::SecondaryCard,
                        action: UiAction::LearnerClearAll,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 24,
                        y: 1344,
                        w: cw - 48,
                        h: 80,
                        label: "Open Companion Intelligence",
                        role: UiRole::PrimaryCard,
                        action: UiAction::OpenCompanion,
                    });
                    next_id += 1;
                }
                SettingsCategory::Accessibility => {
                    let a11y_rows = [
                        (316u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (432u32, "Text Size", UiAction::CycleTextScale),
                        (548u32, "Screen Magnifier", UiAction::CycleMagnifier),
                        (664u32, "Switch Access Scan", UiAction::ToggleSwitchAccess),
                        (780u32, "Reduce Motion", UiAction::ToggleReducedMotion),
                        (896u32, "Touch Indicator", UiAction::ToggleReticle),
                    ];
                    for &(ry, lbl, act) in a11y_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 116,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::System => {
                    let sys_rows = [
                        (316u32, "Time Zone", UiAction::CycleTimezone),
                        (424u32, "24-Hour Clock", UiAction::ToggleClock24h),
                        (532u32, "Language / Locale", UiAction::CycleLocale),
                        (640u32, "Verify Integrity Checksum", UiAction::VerifySettingsIntegrity),
                        (748u32, "Restore Factory Defaults", UiAction::ResetSettingsDefaults),
                        (856u32, "System Information", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (964u32, "Developer Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
                    ];
                    for &(ry, lbl, act) in sys_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 108,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let bw = (cw - 20) / 2;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1352,
                        w: bw,
                        h: 112,
                        label: "Restart Device",
                        role: UiRole::ActionBtn,
                        action: UiAction::RestartDevice,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + bw + 20,
                        y: 1352,
                        w: bw,
                        h: 112,
                        label: "Power Off",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ShutdownDevice,
                    });
                    next_id += 1;
                }
            }
            if apply_scroll && ui.settings_scroll_y != 0 {
                let scroll_y = ui.settings_scroll_y;
                let top_y = crate::ui::tokens::MAIN_CANVAS_Y as i32;
                let bot_y = NAV_BAR_Y as i32;
                let mut i = 4usize; // Preserve Zone 1 Status Bar (0) + Zone 3 Nav Bar (1..=3)
                while i < t.count {
                    let ny0 = t.items[i].y as i32 - scroll_y;
                    let ny1 = ny0 + t.items[i].h as i32;
                    let cy0 = ny0.max(top_y);
                    let cy1 = ny1.min(bot_y);
                    if cy0 >= cy1 {
                        t.items[i].w = 0;
                        t.items[i].h = 0;
                    } else {
                        t.items[i].y = cy0 as u32;
                        t.items[i].h = (cy1 - cy0) as u32;
                    }
                    i += 1;
                }
            }
            let _ = next_id;
        }
        ShellScreen::Recents => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 228,
                w: col_w,
                h: 72,
                label: "All Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::AppLauncher),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 228,
                w: col_w,
                h: 72,
                label: "Clear Unpinned",
                role: UiRole::ActionBtn,
                action: UiAction::ClearUnpinnedTasks,
            });
            next_id += 1;

            let mut slots = [AppSlot::Notes; MAX_APPS];
            let cnt = ui.runtime.collect_recents(&mut slots).min(4);
            if cnt == 0 {
                let quick_slots = [
                    (AppSlot::Clock, "Clock"),
                    (AppSlot::Messages, "Messages"),
                    (AppSlot::Music, "Music"),
                    (AppSlot::Camera, "Camera"),
                ];
                for (i, &(slot, lbl)) in quick_slots.iter().enumerate() {
                    let row = (i / 2) as u32;
                    let col = (i % 2) as u32;
                    t.push(UiTarget {
                        id: next_id,
                        x: if col == 0 { mx } else { col2_x },
                        y: 1520 + row * 196,
                        w: col_w,
                        h: 172,
                        label: lbl,
                        role: UiRole::SecondaryCard,
                        action: UiAction::OpenApp(slot),
                    });
                    next_id += 1;
                }
            } else {
                for i in 0..cnt {
                    let slot = slots[i];
                    let ry = 324 + (i as u32) * 392;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: ry,
                        w: 640,
                        h: 356,
                        label: ui.runtime.instance(slot).manifest.title,
                        role: UiRole::PrimaryCard,
                        action: UiAction::OpenApp(slot),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 656,
                        y: ry,
                        w: 168,
                        h: 168,
                        label: "Pin",
                        role: UiRole::ActionBtn,
                        action: UiAction::ToggleAppPin(slot),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 840,
                        y: ry,
                        w: 168,
                        h: 168,
                        label: "Close",
                        role: UiRole::ActionBtn,
                        action: UiAction::CloseRecentsTask(slot),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 656,
                        y: ry + 188,
                        w: 352,
                        h: 168,
                        label: "Suspend",
                        role: UiRole::SecondaryCard,
                        action: UiAction::SuspendApp(slot),
                    });
                    next_id += 1;
                }
            }
            let _ = next_id;
        }
        ShellScreen::NotesApp => {
            let hdr = [
                (mx, 320u32, "Next Note", UiAction::NoteNextDoc),
                (mx + 340, 320, "Save Note", UiAction::NoteSave),
                (mx + 680, 328, "Clear Note", UiAction::NoteClear),
            ];
            for &(hx, hw, lbl, act) in hdr.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: hx,
                    y: 204,
                    w: hw,
                    h: 72,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: act,
                });
                next_id += 1;
            }
            let chips = [
                (mx, 1408u32, "Touch", UiAction::NoteInsert(" Touch")),
                (mx + 343, 1408, "Note", UiAction::NoteInsert(" Note")),
                (mx + 686, 1408, "Done", UiAction::NoteInsert(" Done")),
                (mx, 1564, "Check", UiAction::NoteInsert(" Check")),
                (mx + 343, 1564, "Dash -", UiAction::NoteInsert(" -")),
                (mx + 686, 1564, "Backspace", UiAction::NoteBackspace),
            ];
            for &(cx, cy, lbl, act) in chips.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: cx,
                    y: cy,
                    w: 322,
                    h: 128,
                    label: lbl,
                    role: UiRole::SecondaryCard,
                    action: act,
                });
                next_id += 1;
            }
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1732,
                w: col_w,
                h: 112,
                label: "Recent Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1732,
                w: col_w,
                h: 112,
                label: "Save Copy",
                role: UiRole::PrimaryCard,
                action: UiAction::NoteSave,
            });
            let _ = next_id;
        }
        ShellScreen::WhyExplorer => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 204,
                w: col_w,
                h: 72,
                label: "Filter Timeline",
                role: UiRole::ActionBtn,
                action: UiAction::CycleWhyFilter,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 204,
                w: col_w,
                h: 72,
                label: "Privacy Consents",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Settings),
            });
            let _ = next_id;
        }
        ShellScreen::AboutDevice => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 2088,
                w: col_w,
                h: 104,
                label: "Developer Diagnostics",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::HardwareDiagnostics),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 2088,
                w: col_w,
                h: 104,
                label: "Power & Lock",
                role: UiRole::ActionBtn,
                action: UiAction::OpenScreen(ShellScreen::PowerOptions),
            });
            let _ = next_id;
        }
        ShellScreen::PowerOptions => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 956,
                w: col_w,
                h: 168,
                label: "Restart Device",
                role: UiRole::ActionBtn,
                action: UiAction::RestartDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 956,
                w: col_w,
                h: 168,
                label: "Power Off Device",
                role: UiRole::PrimaryCard,
                action: UiAction::ShutdownDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1148,
                w: col_w,
                h: 148,
                label: if ui.locked { "Already Locked" } else { "Lock Screen" },
                role: UiRole::SecondaryCard,
                action: UiAction::LockDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1148,
                w: col_w,
                h: 148,
                label: "Cancel & Return",
                role: UiRole::SecondaryCard,
                action: UiAction::NavBack,
            });
            let _ = next_id;
        }
        ShellScreen::LockScreen => {}
        ShellScreen::Companion => {
            super::layout_core::push_companion_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::HardwareDiagnostics => {
            let btn3_w = (cw - 32) / 3;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 216,
                w: btn3_w,
                h: 72,
                label: "Re-probe Touch",
                role: UiRole::PrimaryCard,
                action: UiAction::ReprobeTouchIc,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + btn3_w + 16,
                y: 216,
                w: btn3_w,
                h: 72,
                label: "Touch Canvas",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::TouchTest),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + (btn3_w + 16) * 2,
                y: 216,
                w: btn3_w,
                h: 72,
                label: if ui.diag_ufs_page { "Overview" } else { "UFS U0-B Map" },
                role: UiRole::SecondaryCard,
                action: UiAction::ToggleDiagUfsPage,
            });
            let _ = next_id;
        }
        ShellScreen::DisplayTest => {
            t.push(UiTarget {
                id: next_id,
                x: 0,
                y: crate::ui::tokens::MAIN_CANVAS_Y as u32,
                w: HANOIP_WIDTH as u32,
                h: 1996,
                label: "Pattern Viewport",
                role: UiRole::CanvasSurface,
                action: UiAction::NextDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 2124,
                w: col_w,
                h: 120,
                label: "Prev Pattern",
                role: UiRole::SecondaryCard,
                action: UiAction::PrevDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 2124,
                w: col_w,
                h: 120,
                label: "Next Pattern",
                role: UiRole::PrimaryCard,
                action: UiAction::NextDisplayPattern,
            });
            let _ = next_id;
        }
        ShellScreen::TouchTest => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 344,
                w: cw,
                h: 1716,
                label: "Touch Studio Canvas",
                role: UiRole::CanvasSurface,
                action: UiAction::TouchCanvasSample,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + 220,
                y: 2092,
                w: 568,
                h: 120,
                label: "Clear Canvas",
                role: UiRole::ActionBtn,
                action: UiAction::ClearTouchPad,
            });
            let _ = next_id;
        }
        ShellScreen::ClockApp => {
            // Mode Tabs (`y = 228, h = 76`, `SCREEN_MARGIN_X = 36` grid, 4 tabs * 240 + 16 gap)
            let tabs = [
                (mx, "Clock", ClockTab::Clock),
                (mx + 256, "Alarm", ClockTab::Alarm),
                (mx + 512, "Stopwatch", ClockTab::Stopwatch),
                (mx + 768, "Timer", ClockTab::Timer),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 228,
                    w: 240,
                    h: 76,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetClockTab(tab),
                });
                next_id += 1;
            }
            match ui.clock_app.tab {
                ClockTab::Alarm => match ui.alarms.view {
                    crate::ui::alarm::AlarmView::List => {
                        if ui.alarms.active_ringing().is_some() {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 332,
                                w: col_w,
                                h: 88,
                                label: "Snooze",
                                role: UiRole::ActionBtn,
                                action: UiAction::AlarmSnoozeRinging,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 332,
                                w: col_w,
                                h: 88,
                                label: "Dismiss",
                                role: UiRole::PrimaryCard,
                                action: UiAction::AlarmDismissRinging,
                            });
                            next_id += 1;
                        }
                        let ctrl_y = if ui.alarms.active_ringing().is_some() { 440 } else { 332 };
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ctrl_y,
                            w: 500,
                            h: 88,
                            label: "+ New Alarm",
                            role: UiRole::PrimaryCard,
                            action: UiAction::AlarmOpenNew,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 520,
                            y: ctrl_y,
                            w: 232,
                            h: 88,
                            label: "< Prev",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmStepPage(-1),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 776,
                            y: ctrl_y,
                            w: 232,
                            h: 88,
                            label: "Next >",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmStepPage(1),
                        });
                        next_id += 1;

                        let list_y = ctrl_y + 112;
                        let skip = ui.alarms.page * 3;
                        let mut active_idx = 0usize;
                        let mut shown = 0usize;
                        for a in ui.alarms.alarms.iter() {
                            if !a.active {
                                continue;
                            }
                            if active_idx >= skip && shown < 3 {
                                let row_y = list_y + (shown as u32) * 240;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + 520,
                                    y: row_y + 112,
                                    w: 152,
                                    h: 84,
                                    label: if a.enabled { "On" } else { "Off" },
                                    role: if a.enabled { UiRole::PrimaryCard } else { UiRole::SecondaryCard },
                                    action: UiAction::AlarmToggleEnabled(a.id),
                                });
                                next_id += 1;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + 684,
                                    y: row_y + 112,
                                    w: 152,
                                    h: 84,
                                    label: "Edit",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::AlarmOpenEdit(a.id),
                                });
                                next_id += 1;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + 848,
                                    y: row_y + 112,
                                    w: 140,
                                    h: 84,
                                    label: "Del",
                                    role: UiRole::ActionBtn,
                                    action: UiAction::AlarmDelete(a.id),
                                });
                                next_id += 1;
                                shown += 1;
                            }
                            active_idx += 1;
                        }
                    }
                    crate::ui::alarm::AlarmView::Editor => {
                        for &(tx, w, lbl, act) in [
                            (mx, 232u32, "Hr -", UiAction::AlarmAdjustHour(-1)),
                            (mx + 252, 232, "Hr +", UiAction::AlarmAdjustHour(1)),
                            (mx + 524, 232, "Min -", UiAction::AlarmAdjustMin(-5)),
                            (mx + 776, 232, "Min +", UiAction::AlarmAdjustMin(5)),
                        ]
                        .iter()
                        {
                            t.push(UiTarget {
                                id: next_id,
                                x: tx,
                                y: 444,
                                w,
                                h: 84,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: act,
                            });
                            next_id += 1;
                        }
                        const DAY_BTNS: [(u8, &str); 7] = [
                            (crate::ui::alarm::DAY_SUN, "Su"),
                            (crate::ui::alarm::DAY_MON, "Mo"),
                            (crate::ui::alarm::DAY_TUE, "Tu"),
                            (crate::ui::alarm::DAY_WED, "We"),
                            (crate::ui::alarm::DAY_THU, "Th"),
                            (crate::ui::alarm::DAY_FRI, "Fr"),
                            (crate::ui::alarm::DAY_SAT, "Sa"),
                        ];
                        for (di, &(bit, lbl)) in DAY_BTNS.iter().enumerate() {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + (di as u32) * 146,
                                y: 552,
                                w: 130,
                                h: 80,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::AlarmToggleDay(bit),
                            });
                            next_id += 1;
                        }
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 656,
                            w: col_w,
                            h: 84,
                            label: "Cycle Label",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmCycleLabel,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 656,
                            w: col_w,
                            h: 84,
                            label: if ui.alarms.draft_editing_label { "Hide Keys" } else { "Type Label" },
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmToggleLabelKeyboard,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 760,
                            w: col_w,
                            h: 84,
                            label: "Ringtone",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmCycleRingtone,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 760,
                            w: col_w,
                            h: 84,
                            label: "Snooze",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmCycleSnooze,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 868,
                            w: col_w,
                            h: 92,
                            label: "Save Alarm",
                            role: UiRole::PrimaryCard,
                            action: UiAction::AlarmSaveDraft,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 868,
                            w: col_w,
                            h: 92,
                            label: "Cancel",
                            role: UiRole::SecondaryCard,
                            action: UiAction::AlarmCancelEdit,
                        });
                        next_id += 1;
                        if ui.alarms.draft_editing_label {
                            push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                        }
                    }
                },
                ClockTab::Clock => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 732,
                        w: cw,
                        h: 116,
                        label: "Time Zone",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CycleTimezone,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 868,
                        w: cw,
                        h: 116,
                        label: "24-Hour Clock",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ToggleClock24h,
                    });
                    next_id += 1;
                    let row1 = [
                        (mx, 240u32, "-1h", UiAction::AdjustWallTimeSec(-3600)),
                        (mx + 256, 240u32, "+1h", UiAction::AdjustWallTimeSec(3600)),
                        (mx + 512, 240u32, "-15m", UiAction::AdjustWallTimeSec(-900)),
                        (mx + 768, 240u32, "+15m", UiAction::AdjustWallTimeSec(900)),
                    ];
                    for &(rx, rw, lbl, act) in row1.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 1024,
                            w: rw,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let row2 = [
                        (mx, "-1 Day", UiAction::AdjustWallTimeSec(-86_400)),
                        (mx + 342, "+1 Day", UiAction::AdjustWallTimeSec(86_400)),
                        (mx + 684, "Sync RTC", UiAction::SyncHardwareRtc),
                    ];
                    for &(rx, lbl, act) in row2.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 1140,
                            w: 324,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                ClockTab::Stopwatch => {
                    let sw_btns = [
                        (mx, if ui.clock_app.stopwatch.running { "Pause" } else { "Start" }, UiAction::ClockStopwatchToggle),
                        (mx + 342, "Lap", UiAction::ClockStopwatchLap),
                        (mx + 684, "Reset", UiAction::ClockStopwatchReset),
                    ];
                    for &(bx, lbl, act) in sw_btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 820,
                            w: 324,
                            h: 108,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                ClockTab::Timer => {
                    let presets = [
                        (mx, 240u32, "-10s", UiAction::ClockTimerAdjustSec(-10)),
                        (mx + 256, 240u32, "+10s", UiAction::ClockTimerAdjustSec(10)),
                        (mx + 512, 240u32, "+1m", UiAction::ClockTimerAdjustSec(60)),
                        (mx + 768, 240u32, "+5m", UiAction::ClockTimerAdjustSec(300)),
                    ];
                    for &(rx, rw, lbl, act) in presets.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 780,
                            w: rw,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let act_btns = [
                        (mx, if ui.clock_app.timer.running { "Pause" } else { "Start" }, UiAction::ClockTimerToggle),
                        (mx + 342, "Dismiss", UiAction::ClockTimerDismiss),
                        (mx + 684, "Reset", UiAction::ClockTimerReset),
                    ];
                    for &(bx, lbl, act) in act_btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 916,
                            w: 324,
                            h: 108,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
            }
            let _ = next_id;
        }
        ShellScreen::CalculatorApp => {
            // Mode Tabs (`targets[4..=6]`, `y = 200, h = 72`, `SCREEN_MARGIN_X = 36` grid)
            let tabs = [
                (mx, "Standard", CalcTab::Standard),
                (mx + 342, "Scientific", CalcTab::Scientific),
                (mx + 684, "History", CalcTab::History),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 200,
                    w: 324,
                    h: 72,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetCalcTab(tab),
                });
                next_id += 1;
            }
            match ui.calculator.tab {
                CalcTab::Standard => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 24,
                        y: 304,
                        w: 164,
                        h: 64,
                        label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + cw - 196,
                        y: 304,
                        w: 172,
                        h: 64,
                        label: "Copy",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcMemoryOp(4),
                    });
                    next_id += 1;
                    for (mi, &(op, lbl)) in [(0u8, "MC"), (1, "MR"), (2, "M+"), (3, "M-")].iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (mi as u32) * 256,
                            y: 656,
                            w: 240,
                            h: 68,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: UiAction::CalcMemoryOp(op),
                        });
                        next_id += 1;
                    }
                    let cols = [mx, mx + 256, mx + 512, mx + 768];
                    let rows = [752u32, 1020, 1288, 1556, 1824];
                    let keys: [[(&'static str, CalcKey); 4]; 5] = [
                        [("AC", CalcKey::ClearAll), ("( )", CalcKey::SmartParen), ("%", CalcKey::Percent), ("/", CalcKey::Div)],
                        [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("*", CalcKey::Mul)],
                        [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("-", CalcKey::Sub)],
                        [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("+", CalcKey::Add)],
                        [("<-", CalcKey::Backspace), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("=", CalcKey::Equals)],
                    ];
                    for (r, &ry) in rows.iter().enumerate() {
                        for (c, &rx) in cols.iter().enumerate() {
                            let (lbl, key) = keys[r][c];
                            t.push(UiTarget {
                                id: next_id,
                                x: rx,
                                y: ry,
                                w: 240,
                                h: 244,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::CalcPress(key),
                            });
                            next_id += 1;
                        }
                    }
                }
                CalcTab::Scientific => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 24,
                        y: 304,
                        w: 164,
                        h: 64,
                        label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + cw - 196,
                        y: 304,
                        w: 172,
                        h: 64,
                        label: "Copy",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcMemoryOp(4),
                    });
                    next_id += 1;
                    for (mi, &(op, lbl)) in [(0u8, "MC"), (1, "MR"), (2, "M+"), (3, "M-")].iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (mi as u32) * 256,
                            y: 656,
                            w: 240,
                            h: 68,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: UiAction::CalcMemoryOp(op),
                        });
                        next_id += 1;
                    }
                    let cols = [mx, mx + 205, mx + 410, mx + 615, mx + 820];
                    let rows = [748u32, 980, 1212, 1444, 1676, 1908];
                    let keys: [[(&'static str, CalcKey); 5]; 6] = [
                        [("sin", CalcKey::Sin), ("cos", CalcKey::Cos), ("tan", CalcKey::Tan), ("ln", CalcKey::Ln), ("log", CalcKey::Log10)],
                        [("AC", CalcKey::ClearAll), ("(", CalcKey::LeftParen), (")", CalcKey::RightParen), ("<-", CalcKey::Backspace), ("/", CalcKey::Div)],
                        [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("sqrt", CalcKey::Sqrt), ("*", CalcKey::Mul)],
                        [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("^", CalcKey::Pow), ("-", CalcKey::Sub)],
                        [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("%", CalcKey::Percent), ("+", CalcKey::Add)],
                        [("pi", CalcKey::Pi), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("e", CalcKey::E), ("=", CalcKey::Equals)],
                    ];
                    for (r, &ry) in rows.iter().enumerate() {
                        for (c, &rx) in cols.iter().enumerate() {
                            let (lbl, key) = keys[r][c];
                            t.push(UiTarget {
                                id: next_id,
                                x: rx,
                                y: ry,
                                w: 188,
                                h: 210,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::CalcPress(key),
                            });
                            next_id += 1;
                        }
                    }
                }
                CalcTab::History => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + cw - 320,
                        y: 304,
                        w: 320,
                        h: 84,
                        label: "Clear History",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcClearHistory,
                    });
                    next_id += 1;
                    let show = (ui.calculator.history_count as usize).min(12);
                    for i in 0..show {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 416 + (i as u32) * 144,
                            w: cw,
                            h: 124,
                            label: "Recall Calculation",
                            role: UiRole::SecondaryCard,
                            action: UiAction::CalcPress(CalcKey::RecallHistory(i)),
                        });
                        next_id += 1;
                    }
                }
            }
            let _ = next_id;
        }
        ShellScreen::CalendarApp => {
            let tz_off = ui.settings.timezone().offset_sec();
            match ui.calendar.view {
                CalView::Month | CalView::Week | CalView::Day | CalView::Agenda => {
                    // View Tabs (`targets[4..=7]`, `y = 220, h = 72`, `SCREEN_MARGIN_X = 36` 4-col grid)
                    let views = [
                        (mx, "Month", CalView::Month),
                        (mx + 256, "Week", CalView::Week),
                        (mx + 512, "Day", CalView::Day),
                        (mx + 768, "Agenda", CalView::Agenda),
                    ];
                    for &(vx, lbl, v) in views.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: vx,
                            y: 220,
                            w: 240,
                            h: 72,
                            label: lbl,
                            role: UiRole::PrimaryCard,
                            action: UiAction::SetCalView(v),
                        });
                        next_id += 1;
                    }
                    // Header Action Bar (`y = 312, h = 76`)
                    if !matches!(ui.calendar.view, CalView::Agenda) {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 312,
                            w: 120,
                            h: 76,
                            label: "<",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalStepPeriod(-1),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 548,
                            y: 312,
                            w: 148,
                            h: 76,
                            label: "Today",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalGoToday,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 712,
                            y: 312,
                            w: 120,
                            h: 76,
                            label: ">",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalStepPeriod(1),
                        });
                        next_id += 1;
                    } else {
                        t.push(UiTarget {
                            id: next_id,
                            x: 676,
                            y: 312,
                            w: 156,
                            h: 76,
                            label: "Today",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalGoToday,
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: 848,
                        y: 312,
                        w: 196,
                        h: 76,
                        label: "+ New",
                        role: UiRole::PrimaryCard,
                        action: UiAction::CalNewEvent,
                    });
                    next_id += 1;

                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    match ui.calendar.view {
                        CalView::Month => {
                            let sel = ui.calendar.selected_date;
                            let (first_wd, dim, _) = month_grid_info(sel.year, sel.month);
                            for day in 1..=dim {
                                let cell = (first_wd as usize) + ((day - 1) as usize);
                                let row = (cell / 7) as u32;
                                let col = (cell % 7) as u32;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + col * 146,
                                    y: 456 + row * 98,
                                    w: 132,
                                    h: 88,
                                    label: "Select Date",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalSelectDate(CivilDate::new(sel.year, sel.month, day)),
                                });
                                next_id += 1;
                            }
                            let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs).min(5);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 1136 + (i as u32) * 144,
                                    w: cw,
                                    h: 124,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Week => {
                            let wk_start = ui.calendar.selected_date.week_start_sunday();
                            for col in 0..7u32 {
                                let d = wk_start.add_days(col as i32);
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx + col * 146,
                                    y: 416,
                                    w: 132,
                                    h: 104,
                                    label: "Select Day",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalSelectDate(d),
                                });
                                next_id += 1;
                            }
                            let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs).min(8);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 604 + (i as u32) * 152,
                                    w: cw,
                                    h: 132,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Day => {
                            let cnt = ui.calendar.events_for_date(ui.calendar.selected_date, tz_off, &mut idxs).min(8);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 524 + (i as u32) * 156,
                                    w: cw,
                                    h: 136,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Agenda => {
                            let anchor = ui.calendar.selected_date.at_local_hm_to_utc(0, 0, tz_off);
                            let cnt = ui.calendar.upcoming_events(anchor, &mut idxs).min(9);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 416 + (i as u32) * 152,
                                    w: cw,
                                    h: 132,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        _ => {}
                    }
                }
                CalView::Detail(eid) => {
                    let btns = [
                        (mx, "Edit", UiAction::CalEditEvent(eid)),
                        (mx + 342, "Delete", UiAction::CalDeleteEvent(eid)),
                        (mx + 684, "Back", UiAction::CalEditorCancel),
                    ];
                    for &(bx, lbl, act) in btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 816,
                            w: 324,
                            h: 104,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                CalView::Editor => {
                    // Field Tabs (`targets[4..=6]`, `y = 220, h = 72`, `SCREEN_MARGIN_X = 36` 3-col grid)
                    let ftabs = [
                        (mx, "Title*", CalEditorField::Title),
                        (mx + 342, "Location", CalEditorField::Location),
                        (mx + 684, "Notes", CalEditorField::Notes),
                    ];
                    for &(fx, lbl, fld) in ftabs.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: fx,
                            y: 220,
                            w: 324,
                            h: 72,
                            label: lbl,
                            role: UiRole::PrimaryCard,
                            action: UiAction::CalSetEditorField(fld),
                        });
                        next_id += 1;
                    }
                    // Phrase Chips Row 1 (`y = 508, h = 72`, 4 chips across 36..1044)
                    let row1: [&'static str; 4] = match ui.calendar.draft.active_field {
                        CalEditorField::Title => ["Team Sync", "Doctor", "Lunch", "Flight"],
                        CalEditorField::Location => ["Office", "Home", "Clinic", "Lab"],
                        CalEditorField::Notes => ["Bring ID", "Slides", "Priority", "Verify"],
                    };
                    let xs1 = [mx, mx + 256, mx + 512, mx + 768];
                    for (i, &lbl) in row1.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: xs1[i],
                            y: 508,
                            w: 240,
                            h: 72,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorAppend(lbl),
                        });
                        next_id += 1;
                    }
                    // Phrase + Edit Chips Row 2 (`y = 594, h = 72`, 5 chips)
                    let row2: [(&'static str, UiAction); 5] = match ui.calendar.draft.active_field {
                        CalEditorField::Title => [
                            ("Review", UiAction::CalEditorAppend("Review")),
                            ("Release", UiAction::CalEditorAppend("Release")),
                            ("Dinner", UiAction::CalEditorAppend("Dinner")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                        CalEditorField::Location => [
                            ("Room 2", UiAction::CalEditorAppend("Room 2")),
                            ("City", UiAction::CalEditorAppend("Bengaluru")),
                            ("Remote", UiAction::CalEditorAppend("Remote")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                        CalEditorField::Notes => [
                            ("Agenda", UiAction::CalEditorAppend("Agenda")),
                            ("Ready", UiAction::CalEditorAppend("Ready")),
                            ("Urgent", UiAction::CalEditorAppend("Urgent")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                    };
                    let xs2 = [mx, mx + 205, mx + 410, mx + 615, mx + 820];
                    for (i, &(lbl, act)) in row2.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: xs2[i],
                            y: 594,
                            w: 188,
                            h: 72,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    // Start Date/Time Adjusters (`y = 752, h = 76`, 6 chips across 36..1044)
                    let steps = [
                        ("-1d", -86_400i64),
                        ("+1d", 86_400),
                        ("-1h", -3600),
                        ("+1h", 3600),
                        ("-15m", -900),
                        ("+15m", 900),
                    ];
                    for (i, &(lbl, delta)) in steps.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (i as u32) * 170,
                            y: 752,
                            w: 158,
                            h: 76,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorShiftStartSec(delta),
                        });
                        next_id += 1;
                    }
                    // End Date/Time Adjusters (`y = 918, h = 76`, 6 chips)
                    for (i, &(lbl, delta)) in steps.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (i as u32) * 170,
                            y: 918,
                            w: 158,
                            h: 76,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorShiftEndSec(delta),
                        });
                        next_id += 1;
                    }
                    // Reminder Selector (`y = 1030, h = 88`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1030,
                        w: cw,
                        h: 88,
                        label: "Reminder Alert",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CalEditorCycleReminder,
                    });
                    next_id += 1;
                    // Footer Cancel / Save (`y = 1200, h = 104`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1200,
                        w: col_w,
                        h: 104,
                        label: "Cancel",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorCancel,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 1200,
                        w: col_w,
                        h: 104,
                        label: "Save Event",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorSave,
                    });
                    next_id += 1;
                }
            }
            let _ = next_id;
        }
        ShellScreen::ContactsApp => {
            match ui.contacts.view {
                ContactsView::List => {
                    t.push(UiTarget {
                        id: next_id,
                        x: 616,
                        y: 104,
                        w: 188,
                        h: 80,
                        label: "vCard",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsOpenVcf,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 820,
                        y: 104,
                        w: 224,
                        h: 80,
                        label: "+ New",
                        role: UiRole::PrimaryCard,
                        action: UiAction::ContactsNew,
                    });
                    next_id += 1;

                    let has_q = ui.contacts.search_len > 0;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 228,
                        w: if has_q { 820 } else { cw },
                        h: 96,
                        label: "Search Contacts",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsToggleSearch,
                    });
                    next_id += 1;
                    if has_q {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 836,
                            y: 228,
                            w: 172,
                            h: 96,
                            label: "Clear",
                            role: UiRole::ActionBtn,
                            action: UiAction::ContactsSearchClear,
                        });
                        next_id += 1;
                    }

                    for (i, &grp) in ContactGroup::ALL.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (i as u32) * 204,
                            y: 340,
                            w: 192,
                            h: 68,
                            label: grp.filter_label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::ContactsSetGroup(grp),
                        });
                        next_id += 1;
                    }

                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 420,
                        w: 292,
                        h: 68,
                        label: "Favorites Only",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsToggleFavFilter,
                    });
                    next_id += 1;

                    let mut matched = [0usize; MAX_CONTACTS];
                    let cnt = ui.contacts.filtered_indices(&mut matched);
                    let per_page = if ui.contacts.search_active { 7 } else { 10 };
                    let start = (ui.contacts.list_page * per_page).min(cnt);
                    if start > 0 {
                        t.push(UiTarget {
                            id: next_id,
                            x: 760,
                            y: 420,
                            w: 132,
                            h: 68,
                            label: "Prev",
                            role: UiRole::ActionBtn,
                            action: UiAction::ContactsStepPage(-1),
                        });
                        next_id += 1;
                    }
                    if start + per_page < cnt {
                        t.push(UiTarget {
                            id: next_id,
                            x: 912,
                            y: 420,
                            w: 132,
                            h: 68,
                            label: "Next",
                            role: UiRole::ActionBtn,
                            action: UiAction::ContactsStepPage(1),
                        });
                        next_id += 1;
                    }

                    if cnt == 0 {
                        t.push(UiTarget {
                            id: next_id,
                            x: 84,
                            y: 776,
                            w: 444,
                            h: 96,
                            label: "+ New Contact",
                            role: UiRole::PrimaryCard,
                            action: UiAction::ContactsNew,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 552,
                            y: 776,
                            w: 444,
                            h: 96,
                            label: "Import .vcf",
                            role: UiRole::SecondaryCard,
                            action: UiAction::ContactsOpenVcf,
                        });
                        next_id += 1;
                    } else {
                        let show_end = (start + per_page).min(cnt);
                        for (row, &idx) in matched[start..show_end].iter().enumerate() {
                            let c = ui.contacts.entries[idx];
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 508 + (row as u32) * 144,
                                w: cw,
                                h: 132,
                                label: "Open Contact",
                                role: UiRole::SecondaryCard,
                                action: UiAction::ContactsOpenDetail(c.id),
                            });
                            next_id += 1;
                        }
                    }

                    if ui.contacts.search_active {
                        push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                    }
                }
                ContactsView::Detail(id) => {
                    for (i, &(x, y, lbl, act)) in [
                        (mx, 768u32, "Edit Contact", UiAction::ContactsEdit(id)),
                        (col2_x, 768, "Toggle Star", UiAction::ContactsToggleFavorite(id)),
                        (mx, 896, "Export .vcf", UiAction::ContactsExportSingleVcf(id)),
                        (col2_x, 896, "Delete Contact", UiAction::ContactsDelete(id)),
                    ]
                    .iter()
                    .enumerate()
                    {
                        t.push(UiTarget {
                            id: next_id,
                            x,
                            y,
                            w: col_w,
                            h: 112,
                            label: lbl,
                            role: if i == 0 { UiRole::PrimaryCard } else { UiRole::ActionBtn },
                            action: act,
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1044,
                        w: cw,
                        h: 104,
                        label: "Back to All Contacts",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsCloseSubView,
                    });
                    next_id += 1;
                }
                ContactsView::Editor => {
                    t.push(UiTarget {
                        id: next_id,
                        x: 588,
                        y: 104,
                        w: 212,
                        h: 80,
                        label: "Cancel",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsCancelEdit,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 816,
                        y: 104,
                        w: 228,
                        h: 80,
                        label: "Save",
                        role: UiRole::PrimaryCard,
                        action: UiAction::ContactsSaveDraft,
                    });
                    next_id += 1;
                    for (i, &(field, y)) in [
                        (ContactField::Name, 232u32),
                        (ContactField::Phone, 358),
                        (ContactField::Email, 484),
                        (ContactField::Notes, 610),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let _ = i;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y,
                            w: cw,
                            h: 112,
                            label: field.label(),
                            role: UiRole::SecondaryCard,
                            action: UiAction::ContactsSetField(field),
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 744,
                        w: col_w,
                        h: 96,
                        label: "Cycle Group",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsCycleDraftGroup,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 744,
                        w: col_w,
                        h: 96,
                        label: "Toggle Star",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsToggleDraftFav,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 880,
                        w: col_w,
                        h: 100,
                        label: "Cancel",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsCancelEdit,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 880,
                        w: col_w,
                        h: 100,
                        label: "Save Contact",
                        role: UiRole::PrimaryCard,
                        action: UiAction::ContactsSaveDraft,
                    });
                    next_id += 1;
                    push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                }
                ContactsView::VcfSheet => {
                    for &(y, lbl, act) in &[
                        (988u32, "Export All Contacts (.vcf)", UiAction::ContactsExportAllVcf),
                        (1112, "Verify .vcf Roundtrip", UiAction::ContactsRoundtripVcf),
                        (1236, "Import Sample vCard", UiAction::ContactsImportSampleVcf),
                        (1360, "Back to Contacts", UiAction::ContactsCloseSubView),
                    ] {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y,
                            w: cw,
                            h: 108,
                            label: lbl,
                            role: if y == 988 { UiRole::PrimaryCard } else { UiRole::SecondaryCard },
                            action: act,
                        });
                        next_id += 1;
                    }
                }
            }
            let _ = next_id;
        }
        ShellScreen::Screenshots => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 208,
                w: col_w,
                h: 72,
                label: "< Settings",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenSettingsCategory(SettingsCategory::Screenshots),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 208,
                w: col_w,
                h: 72,
                label: "Capture New",
                role: UiRole::PrimaryCard,
                action: UiAction::CaptureScreenshotNow,
            });
            next_id += 1;
            if let Some(sel) = ui
                .screenshots
                .selected_id
                .and_then(|id| ui.screenshots.find(id))
                .or_else(|| ui.screenshots.entries.iter().rev().find(|e| e.active))
            {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 360,
                    y: 904,
                    w: 320,
                    h: 88,
                    label: "Delete Shot",
                    role: UiRole::ActionBtn,
                    action: UiAction::ScreenshotDeleteEntry(sel.id),
                });
                next_id += 1;
            }
            let mut row = 0u32;
            for e in ui.screenshots.entries.iter().rev() {
                if !e.active || row >= 4 {
                    continue;
                }
                let ry = 1068 + row * 176;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: ry,
                    w: 804,
                    h: 152,
                    label: "Select Shot",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ScreenshotSelectEntry(e.id),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 820,
                    y: ry + 24,
                    w: 188,
                    h: 104,
                    label: "Delete",
                    role: UiRole::ActionBtn,
                    action: UiAction::ScreenshotDeleteEntry(e.id),
                });
                next_id += 1;
                row += 1;
            }
            let _ = next_id;
        }
        ShellScreen::MusicApp => {
            super::layout_apps_media::push_music_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::PhoneApp => {
            super::layout_apps_media::push_phone_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::MessagesApp => {
            use crate::ui::messages::{MessagesView, MsgField, MAX_MESSAGES};
            match ui.messages.view {
                MessagesView::Threads => {
                    t.push(UiTarget {
                        id: next_id, x: mx, y: 208, w: 636, h: 84,
                        label: "New Message", role: UiRole::PrimaryCard, action: UiAction::MsgOpenCompose,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx + 656, y: 208, w: 352, h: 84,
                        label: "Contacts", role: UiRole::SecondaryCard, action: UiAction::OpenApp(AppSlot::Contacts),
                    });
                    next_id += 1;
                    let mut threads = [0usize; MAX_MESSAGES];
                    let cnt = ui.messages.collect_unique_threads(&mut threads).min(9);
                    for i in 0..cnt {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 320 + (i as u32) * 192,
                            w: cw,
                            h: 172,
                            label: "Open SMS Thread",
                            role: UiRole::SecondaryCard,
                            action: UiAction::MsgOpenThread(threads[i]),
                        });
                        next_id += 1;
                    }
                }
                MessagesView::ThreadDetail => {
                    t.push(UiTarget {
                        id: next_id, x: mx, y: 208, w: 320, h: 76,
                        label: "Threads", role: UiRole::SecondaryCard, action: UiAction::MsgBackToThreads,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx + 688, y: 208, w: 320, h: 76,
                        label: "Delete Thread", role: UiRole::ActionBtn, action: UiAction::MsgDeleteThread,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx + 736, y: 1548, w: 272, h: 140,
                        label: "Send", role: UiRole::PrimaryCard, action: UiAction::MsgSendDraft,
                    });
                    next_id += 1;
                    push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                }
                MessagesView::Compose => {
                    t.push(UiTarget {
                        id: next_id, x: mx, y: 208, w: 320, h: 76,
                        label: "Cancel", role: UiRole::SecondaryCard, action: UiAction::MsgBackToThreads,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx + 688, y: 208, w: 320, h: 76,
                        label: "Send SMS", role: UiRole::PrimaryCard, action: UiAction::MsgSendDraft,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx, y: 312, w: cw, h: 180,
                        label: "Recipient", role: UiRole::SecondaryCard, action: UiAction::MsgSetField(MsgField::Recipient),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id, x: mx, y: 516, w: cw, h: 460,
                        label: "SMS Body", role: UiRole::SecondaryCard, action: UiAction::MsgSetField(MsgField::Body),
                    });
                    next_id += 1;
                    push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                }
            }
            let _ = next_id;
        }
        ShellScreen::StoreApp => {
            super::layout_apps_media::push_store_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::CameraApp => {
            super::layout_apps_media::push_camera_targets(&mut t, &mut next_id, ui);
        }
    }
    debug_assert!(!t.has_overflow(), "UiTarget capacity MAX_UI_TARGETS exceeded");
    t
}

/// Static layout snapshot for default state on a given `ShellScreen`.
pub fn screen_layout_targets(screen: ShellScreen) -> TargetList {
    let mut tmp = IndosShellState::new();
    tmp.screen = screen;
    layout_targets(&tmp)
}

pub fn hit_test_targets(targets: &[UiTarget], px: u32, py: u32) -> Option<usize> {
    for (idx, t) in targets.iter().enumerate() {
        if t.contains(px, py) {
            return Some(idx);
        }
    }
    None
}


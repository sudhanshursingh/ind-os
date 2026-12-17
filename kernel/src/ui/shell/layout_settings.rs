//! Interactive target layout computation for Settings categories and scroll viewport.

#![forbid(unsafe_code)]
#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{push_brightness_slider_targets, push_text_keyboard_targets};
use crate::ui::connectivity::{
    BtRadioPhase, BtSettingsView, BtTransferUiPhase, WifiEditorField, WifiView,
};
use crate::ui::settings_store::{
    AudioOutputRoute, AudioStreamKind, ConsentScope, SettingsCategory, SoundMode,
};
use crate::ui::tokens::{CARD_GAP_PX, CONTENT_W, SCREEN_MARGIN_X, ThemeId};

/// Targets for all `SettingsCategory` subviews with optional vertical scroll clipping.
pub(super) fn push_settings_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState, apply_scroll: bool) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
                match ui.bluetooth.view {
                    BtSettingsView::Main => {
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
                            label: "Scan Nearby",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtScanNow,
                        });
                        next_id += 1;

                        let tri_w = 320u32;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 668,
                            w: tri_w,
                            h: 84,
                            label: "Discoverable",
                            role: UiRole::ActionBtn,
                            action: UiAction::BtToggleDiscoverable,
                        });
                        next_id += 1;
                        let tx_active_or_offer = ui.bluetooth.transfer_phase.is_active();
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 344,
                            y: 668,
                            w: tri_w,
                            h: 84,
                            label: if tx_active_or_offer { "Transfer" } else { "Send File" },
                            role: UiRole::PrimaryCard,
                            action: if tx_active_or_offer {
                                UiAction::BtSetView(BtSettingsView::Transfer)
                            } else {
                                UiAction::BtOpenSendPicker
                            },
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 688,
                            y: 668,
                            w: tri_w,
                            h: 84,
                            label: "Diagnostics",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtSetView(BtSettingsView::Diagnostics),
                        });
                        next_id += 1;

                        let has_incoming = ui.bluetooth.transfer_phase == BtTransferUiPhase::IncomingOffer;
                        if has_incoming {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 20,
                                y: 904,
                                w: col_w - 20,
                                h: 88,
                                label: "Accept File",
                                role: UiRole::PrimaryCard,
                                action: UiAction::BtAcceptIncomingTransfer,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 904,
                                w: col_w - 20,
                                h: 88,
                                label: "Decline",
                                role: UiRole::SecondaryCard,
                                action: UiAction::BtDeclineIncomingTransfer,
                            });
                            next_id += 1;
                        }

                        let paired_hdr_y = if has_incoming { 1032u32 } else { 776u32 };
                        let paired_list_y = paired_hdr_y + 58;
                        let max_paired_rows = if has_incoming { 2usize } else { 3usize };
                        let mut row = 0u32;
                        for d in ui.bluetooth.devices.iter() {
                            if !d.active || (row as usize) >= max_paired_rows {
                                continue;
                            }
                            let ry = paired_list_y + row * 136;
                            let is_conn = ui.bluetooth.phase == BtRadioPhase::Connected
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
                                label: "Forget",
                                role: UiRole::ActionBtn,
                                action: UiAction::BtUnpairDevice(d.id),
                            });
                            next_id += 1;
                            row += 1;
                        }

                        let scan_card_y = paired_list_y + (row.max(1)) * 136 + 20;
                        let mut srow = 0u32;
                        for (raw_idx, sr) in ui.bluetooth.scan_results.iter().enumerate() {
                            if !sr.active || srow >= 3 {
                                continue;
                            }
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 20,
                                y: scan_card_y + 126 + srow * 120,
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
                    BtSettingsView::FilePicker => {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 300,
                            w: 280,
                            h: 88,
                            label: "Back",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtSetView(BtSettingsView::Main),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + cw - 300,
                            y: 300,
                            w: 300,
                            h: 88,
                            label: "Transfers",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtSetView(BtSettingsView::Transfer),
                        });
                        next_id += 1;

                        let mut frow = 0u32;
                        for (i, entry) in ui.bluetooth.picker_files.iter().enumerate() {
                            if !entry.active || frow >= 6 {
                                continue;
                            }
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 564 + frow * 132,
                                w: cw,
                                h: 112,
                                label: "Send Picked File",
                                role: UiRole::ActionBtn,
                                action: UiAction::BtSendPickedFile(i),
                            });
                            next_id += 1;
                            frow += 1;
                        }
                    }
                    BtSettingsView::Transfer => {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 300,
                            w: 280,
                            h: 88,
                            label: "Back",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtSetView(BtSettingsView::Main),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + cw - 300,
                            y: 300,
                            w: 300,
                            h: 88,
                            label: "Send File",
                            role: UiRole::PrimaryCard,
                            action: UiAction::BtOpenSendPicker,
                        });
                        next_id += 1;

                        if ui.bluetooth.transfer_phase == BtTransferUiPhase::IncomingOffer {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 24,
                                y: 780,
                                w: col_w - 24,
                                h: 92,
                                label: "Accept",
                                role: UiRole::PrimaryCard,
                                action: UiAction::BtAcceptIncomingTransfer,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 780,
                                w: col_w - 24,
                                h: 92,
                                label: "Decline",
                                role: UiRole::SecondaryCard,
                                action: UiAction::BtDeclineIncomingTransfer,
                            });
                            next_id += 1;
                        } else if ui.bluetooth.transfer_phase.is_active() {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 24,
                                y: 780,
                                w: cw - 48,
                                h: 92,
                                label: "Cancel Transfer",
                                role: UiRole::ActionBtn,
                                action: UiAction::BtCancelTransfer,
                            });
                            next_id += 1;
                        } else if ui.bluetooth.active_transfer.active {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 24,
                                y: 780,
                                w: cw - 48,
                                h: 92,
                                label: "Done",
                                role: UiRole::SecondaryCard,
                                action: UiAction::BtDismissTransferBanner,
                            });
                            next_id += 1;
                        }
                    }
                    BtSettingsView::Diagnostics => {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 300,
                            w: 300,
                            h: 88,
                            label: "Back",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtSetView(BtSettingsView::Main),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + cw - 380,
                            y: 300,
                            w: 380,
                            h: 88,
                            label: "Verify HCI Codec",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtVerifyHciCodec,
                        });
                        next_id += 1;
                    }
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
                        push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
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
                    (824u32, "Refresh Rate", UiAction::CycleRefreshRate),
                    (940u32, "Display Calibration", UiAction::OpenScreen(ShellScreen::DisplayTest)),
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
                push_brightness_slider_targets(t, &mut next_id, mx, 1144, 68);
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
        let _ = apply_scroll;
        let _ = next_id;
    *next_id_out = next_id;
}


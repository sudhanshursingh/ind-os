//! Single-source interactive target layout calculation and hit testing.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    push_brightness_slider_targets, push_notif_list_targets, push_qwerty_char_rows,
    push_receipt_list_targets, push_text_keyboard_targets, KBD_ROW4_H, KBD_ROW4_Y,
};
use crate::ui::app_runtime::{AppSlot, MAX_APPS};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{month_grid_info, CalEditorField, CalView, CivilDate, MAX_CAL_EVENTS};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactGroup, ContactsView, MAX_CONTACTS};
use crate::ui::connectivity::{WifiEditorField, WifiView};
use crate::ui::notifications::ShadeViewTab;
use crate::ui::settings_store::{
    AudioOutputRoute, AudioStreamKind, ConsentScope, SettingsCategory, SoundMode,
};
use crate::ui::tokens::{
    CARD_GAP_PX, CONTENT_W, HANOIP_WIDTH, NAV_BAR_Y, SCREEN_MARGIN_X, STATUS_BAR_H, ThemeId,
};

/// Authoritative single-source interactive layout table shared by rendering & touch routing.
pub fn layout_targets(ui: &IndosShellState) -> TargetList {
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
            // Band 1: Architectural Hero Clock (`x = 36..720`) + Today Calendar Plaque (`x = 740..1044`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 96,
                w: 684,
                h: 256,
                label: "Open Clock",
                role: UiRole::PrimaryCard,
                action: UiAction::OpenApp(AppSlot::Clock),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 740,
                y: 96,
                w: 304,
                h: 256,
                label: "Open Calendar Today",
                role: UiRole::PrimaryCard,
                action: UiAction::OpenApp(AppSlot::Calendar),
            });
            next_id += 1;

            // Band 2: Today's Schedule / Up Next Card (`y = 384..632`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 384,
                w: cw,
                h: 248,
                label: "Today's Schedule",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenApp(AppSlot::Calendar),
            });
            next_id += 1;

            // Band 3: Bento Dual Glance — Quick Note + Quick Controls (`y = 660..856`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 660,
                w: col_w,
                h: 196,
                label: "Quick Note",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenApp(AppSlot::Notes),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 660,
                w: col_w,
                h: 196,
                label: "Quick Controls",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::QuickSettings),
            });
            next_id += 1;

            // Band 4: Search Capsule (`y = 888..992`) -> Opens Launcher Search immediately
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 888,
                w: cw,
                h: 104,
                label: "Search Apps & Tools",
                role: UiRole::ActionBtn,
                action: UiAction::LauncherOpenSearch,
            });
            next_id += 1;

            // Band 5: Pinned Everyday Essentials Row (`y = 1100..1336`, 4 clean squircles)
            let row_xs = [36u32, 294, 552, 810];
            let row_apps = [
                ("Notes", UiAction::OpenApp(AppSlot::Notes)),
                ("Notifications", UiAction::OpenScreen(ShellScreen::Notifications)),
                ("Contacts", UiAction::OpenApp(AppSlot::Contacts)),
                ("Settings", UiAction::OpenScreen(ShellScreen::Settings)),
            ];
            for (i, &(lbl, act)) in row_apps.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: row_xs[i],
                    y: 1100,
                    w: 234,
                    h: 236,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: act,
                });
                next_id += 1;
            }

            // Band 6: Appearance Theme Swatch + Recent Apps Switcher (`y = 1384..1572`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1384,
                w: col_w,
                h: 188,
                label: "Appearance",
                role: UiRole::SecondaryCard,
                action: UiAction::CycleTheme,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1384,
                w: col_w,
                h: 188,
                label: "Recent Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;

            // Band 7: Quiet Privacy & System Overview Strip (`y = 1612..1764`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1612,
                w: cw,
                h: 152,
                label: "Privacy & System",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Settings),
            });
            next_id += 1;

            // Band 8: Floating Consumer Dock Capsule (`y = 1968..2212`, 4 core daily apps — zero dev tools)
            let dock_xs = [56u32, 300, 544, 788];
            let dock_apps = [
                ("Calendar", UiAction::OpenApp(AppSlot::Calendar)),
                ("Clock", UiAction::OpenApp(AppSlot::Clock)),
                ("Calculator", UiAction::OpenApp(AppSlot::Calculator)),
                ("All Apps", UiAction::OpenScreen(ShellScreen::AppLauncher)),
            ];
            for (i, &(lbl, act)) in dock_apps.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: dock_xs[i],
                    y: 1982,
                    w: 236,
                    h: 216,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: act,
                });
                next_id += 1;
            }
            let _ = next_id;
        }
        ShellScreen::AppLauncher => {
            // Top-right Recents shortcut chip (`y = 108, h = 76`)
            t.push(UiTarget {
                id: next_id,
                x: 760,
                y: 108,
                w: 284,
                h: 76,
                label: "Recent Apps",
                role: UiRole::ActionBtn,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;

            // Interactive Search Bar (`y = 228, h = 96`, clean 16px breathing below subtitle)
            let has_q = ui.launcher_query_len > 0;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 228,
                w: if has_q { 820 } else { cw },
                h: 96,
                label: "Search Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::LauncherToggleSearch,
            });
            next_id += 1;
            if has_q {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 836,
                    y: 228,
                    w: 172,
                    h: 96,
                    label: "Clear Search",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
            }

            // 4 Category filter pills (`y = 344, h = 72`, `w = 240`, gap `16`)
            for (i, &cat) in LauncherCategory::ALL.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + (i as u32) * 256,
                    y: 344,
                    w: 240,
                    h: 72,
                    label: cat.label(),
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSetCategory(cat),
                });
                next_id += 1;
            }

            let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
            let m_cnt = filter_launcher_catalog(
                ui.launcher_category,
                ui.launcher_query_str(),
                &mut matched,
            );
            let default_sectioned = ui.launcher_category == LauncherCategory::All
                && ui.launcher_query_len == 0
                && !ui.launcher_search_open;

            if default_sectioned {
                // Section 1: Everyday (5 columns cleanly across `y = 508`, w=190, gap=14)
                let row5_xs = [36u32, 240, 444, 648, 852];
                for i in 0..5 {
                    let e = LAUNCHER_CATALOG[i];
                    t.push(UiTarget {
                        id: next_id,
                        x: row5_xs[i],
                        y: 508,
                        w: 190,
                        h: 232,
                        label: e.short_label,
                        role: UiRole::PrimaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Section 2: System & Intelligence (3 columns x 2 rows, `y = 836` and `y = 1074`)
                let row3_xs = [36u32, 380, 724];
                for slot in 0..6 {
                    let e = LAUNCHER_CATALOG[5 + slot];
                    let r = slot / 3;
                    let c = slot % 3;
                    t.push(UiTarget {
                        id: next_id,
                        x: row3_xs[c],
                        y: 836 + (r as u32) * 238,
                        w: 320,
                        h: 220,
                        label: e.short_label,
                        role: UiRole::SecondaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Section 3: Device Utilities (3 columns inside muted utilities band, `y = 1424 < 1700`)
                for slot in 0..3 {
                    let e = LAUNCHER_CATALOG[11 + slot];
                    t.push(UiTarget {
                        id: next_id,
                        x: row3_xs[slot],
                        y: 1424,
                        w: 320,
                        h: 216,
                        label: e.short_label,
                        role: UiRole::SecondaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Lower Quick Switch & Control Center Jump Cards (`y = 1768 >= 1700`)
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 1768,
                    w: col_w,
                    h: 156,
                    label: "Switch Apps",
                    role: UiRole::SecondaryCard,
                    action: UiAction::OpenScreen(ShellScreen::Recents),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: col2_x,
                    y: 1768,
                    w: col_w,
                    h: 156,
                    label: "Control Center",
                    role: UiRole::SecondaryCard,
                    action: UiAction::OpenScreen(ShellScreen::QuickSettings),
                });
                next_id += 1;
            } else if m_cnt == 0 {
                // Empty search state clear filter CTA
                t.push(UiTarget {
                    id: next_id,
                    x: 280,
                    y: 668,
                    w: 520,
                    h: 88,
                    label: "Show All Apps",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
            } else {
                let max_vis = if ui.launcher_search_open { 6 } else { 11 };
                let show = m_cnt.min(max_vis);
                for i in 0..show {
                    let e = LAUNCHER_CATALOG[matched[i]];
                    let ry = 442 + (i as u32) * 132;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: ry,
                        w: cw,
                        h: 116,
                        label: e.title,
                        role: UiRole::PrimaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
            }

            if ui.launcher_search_open {
                push_qwerty_char_rows(
                    &mut t,
                    &mut next_id,
                    false,
                    UiAction::LauncherSearchChar,
                    UiAction::LauncherSearchBackspace,
                );

                // Row 4: Clear | Space | Done (`y = KBD_ROW4_Y`)
                t.push(UiTarget {
                    id: next_id,
                    x: 36,
                    y: KBD_ROW4_Y,
                    w: 224,
                    h: KBD_ROW4_H,
                    label: "Clear",
                    role: UiRole::SecondaryCard,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 276,
                    y: KBD_ROW4_Y,
                    w: 528,
                    h: KBD_ROW4_H,
                    label: "Space",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchChar(b' '),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 820,
                    y: KBD_ROW4_Y,
                    w: 224,
                    h: KBD_ROW4_H,
                    label: "Done",
                    role: UiRole::PrimaryCard,
                    action: UiAction::LauncherToggleSearch,
                });
            }
            let _ = next_id;
        }
        ShellScreen::QuickSettings => {
            // Segmented Shade Bar (`targets[4..=6]`, `y = 232, h = 68`)
            let tab_w = 328u32;
            let tabs = [
                (mx, "Controls", ShadeViewTab::QuickControls),
                (mx + tab_w + 12, "Notifications", ShadeViewTab::Notifications),
                (mx + (tab_w + 12) * 2, "Receipts", ShadeViewTab::ConsentReceipts),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 232,
                    w: tab_w,
                    h: 68,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: UiAction::SetShadeTab(tab),
                });
                next_id += 1;
            }

            // Header Lock, Power & Expand / Collapse pills (`y = 114, h = 68`)
            t.push(UiTarget {
                id: next_id,
                x: 500,
                y: 114,
                w: 160,
                h: 68,
                label: "Lock",
                role: UiRole::SecondaryCard,
                action: UiAction::LockDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 672,
                y: 114,
                w: 184,
                h: 68,
                label: "Power",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::PowerOptions),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 868,
                y: 114,
                w: 176,
                h: 68,
                label: if ui.shade_expanded { "Collapse" } else { "Expand" },
                role: UiRole::ActionBtn,
                action: UiAction::SetShadeExpanded(!ui.shade_expanded),
            });
            next_id += 1;

            match ui.notifications.active_tab {
                ShadeViewTab::QuickControls => {
                    let tiles = [
                        (
                            "Wi-Fi",
                            UiRole::SecondaryCard,
                            UiAction::OpenSettingsCategory(SettingsCategory::Network),
                        ),
                        (
                            "Bluetooth",
                            UiRole::SecondaryCard,
                            UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth),
                        ),
                        ("Silent Mode", UiRole::ActionBtn, UiAction::ToggleSilentMode),
                        ("Do Not Disturb", UiRole::ActionBtn, UiAction::ToggleDnd),
                        ("Theme", UiRole::ActionBtn, UiAction::CycleTheme),
                        ("Text Size", UiRole::ActionBtn, UiAction::CycleTextScale),
                    ];
                    for (idx, &(lbl, role, act)) in tiles.iter().enumerate() {
                        let row = idx / 2;
                        let col = idx % 2;
                        t.push(UiTarget {
                            id: next_id,
                            x: if col == 0 { mx } else { col2_x },
                            y: 324 + (row as u32) * 154,
                            w: col_w,
                            h: 136,
                            label: lbl,
                            role,
                            action: act,
                        });
                        next_id += 1;
                    }
                    // Synchronized AIS Policy + 1-Tap Kill Switch Banner (`y = 786, h = 152`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 786,
                        w: 668,
                        h: 152,
                        label: "AIS Policy",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CycleAisMode,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 684,
                        y: 786,
                        w: 324,
                        h: 152,
                        label: "AIS Kill Switch",
                        role: UiRole::ActionBtn,
                        action: UiAction::ToggleAisKillSwitch,
                    });
                    next_id += 1;

                    if ui.shade_expanded {
                        // Expanded Control Center: Brightness Slider + Volume Stepper + Honest Vibrate + Footer
                        push_brightness_slider_targets(&mut t, &mut next_id, mx, 1020, 68);
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1152,
                            w: 132,
                            h: 156,
                            label: "Vol -",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepVolume(-10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 536,
                            y: 1152,
                            w: 132,
                            h: 156,
                            label: "Vol +",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepVolume(10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 684,
                            y: 1152,
                            w: 324,
                            h: 156,
                            label: "Vibrate",
                            role: if ui.haptics_hw_ready {
                                UiRole::ActionBtn
                            } else {
                                UiRole::UnavailableBtn
                            },
                            action: if ui.haptics_hw_ready {
                                UiAction::SetSoundMode(
                                    if ui.settings.sound_mode()
                                        == crate::ui::settings_store::SoundMode::VibrateOnly
                                    {
                                        crate::ui::settings_store::SoundMode::Sound
                                    } else {
                                        crate::ui::settings_store::SoundMode::VibrateOnly
                                    },
                                )
                            } else {
                                UiAction::ShowUnavailable(
                                    "Vibrate unavailable: QTI Haptics driver pending (SP-95)",
                                )
                            },
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1328,
                            w: col_w,
                            h: 104,
                            label: "Notifications",
                            role: UiRole::SecondaryCard,
                            action: UiAction::SetShadeTab(ShadeViewTab::Notifications),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 1328,
                            w: col_w,
                            h: 104,
                            label: "All Settings",
                            role: UiRole::PrimaryCard,
                            action: UiAction::OpenScreen(ShellScreen::Settings),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1448,
                            w: col_w,
                            h: 104,
                            label: "Restart",
                            role: UiRole::SecondaryCard,
                            action: UiAction::RestartDevice,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 1448,
                            w: col_w,
                            h: 104,
                            label: "Power Off",
                            role: UiRole::ActionBtn,
                            action: UiAction::ShutdownDevice,
                        });
                        let _ = next_id;
                    } else {
                        // Compact shade: Interactive Brightness Slider + Full Controls + All Settings
                        push_brightness_slider_targets(&mut t, &mut next_id, mx, 1004, 64);
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1088,
                            w: col_w,
                            h: 104,
                            label: "Full Controls",
                            role: UiRole::SecondaryCard,
                            action: UiAction::SetShadeExpanded(true),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 1088,
                            w: col_w,
                            h: 104,
                            label: "All Settings",
                            role: UiRole::PrimaryCard,
                            action: UiAction::OpenScreen(ShellScreen::Settings),
                        });
                        let _ = next_id;
                    }
                }
                ShadeViewTab::Notifications => {
                    push_notif_list_targets(ui, &mut t, &mut next_id, 324);
                }
                ShadeViewTab::ConsentReceipts => {
                    push_receipt_list_targets(ui, &mut t, &mut next_id, 324);
                }
            }
        }
        ShellScreen::Notifications => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 212,
                w: col_w,
                h: 72,
                label: "Do Not Disturb",
                role: UiRole::ActionBtn,
                action: UiAction::ToggleDnd,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 212,
                w: col_w,
                h: 72,
                label: "Consent Receipts",
                role: UiRole::SecondaryCard,
                action: UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts),
            });
            next_id += 1;
            push_notif_list_targets(ui, &mut t, &mut next_id, 304);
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
                        (256u32, 84u32, "Wi-Fi & Network", UiAction::SetSettingsCategory(SettingsCategory::Network)),
                        (340u32, 84u32, "Bluetooth", UiAction::SetSettingsCategory(SettingsCategory::Bluetooth)),
                        (424u32, 84u32, "Sound & Audio", UiAction::SetSettingsCategory(SettingsCategory::Audio)),
                        (508u32, 84u32, "Appearance & Display", UiAction::SetSettingsCategory(SettingsCategory::Appearance)),
                        (592u32, 84u32, "Navigation & Touch", UiAction::SetSettingsCategory(SettingsCategory::Navigation)),
                        (676u32, 84u32, "Privacy & Consents", UiAction::SetSettingsCategory(SettingsCategory::Privacy)),
                        (760u32, 84u32, "Accessibility", UiAction::SetSettingsCategory(SettingsCategory::Accessibility)),
                        (844u32, 84u32, "System & Storage", UiAction::SetSettingsCategory(SettingsCategory::System)),
                        (992u32, 112u32, "About Ind OS", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (1104u32, 112u32, "Developer Details & Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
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
                            y: 316 + ((idx / 2) as u32) * 116,
                            w: col_w,
                            h: 100,
                            label: th.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::SelectTheme(th),
                        });
                        next_id += 1;
                    }
                    let app_rows = [
                        (576u32, "Text Size", UiAction::CycleTextScale),
                        (688u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (800u32, "Display Calibration", UiAction::OpenScreen(ShellScreen::DisplayTest)),
                    ];
                    for &(ry, lbl, act) in app_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    push_brightness_slider_targets(&mut t, &mut next_id, mx, 1000, 68);
                }
                SettingsCategory::Navigation => {
                    let nav_rows = [
                        (316u32, "Motion & Transitions", UiAction::ToggleReducedMotion),
                        (428u32, "Touch Indicator", UiAction::ToggleReticle),
                        (540u32, "Touch Studio Canvas", UiAction::OpenScreen(ShellScreen::TouchTest)),
                    ];
                    for &(ry, lbl, act) in nav_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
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
                            y: 428 + (idx as u32) * 116,
                            w: cw,
                            h: 108,
                            label: scope.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::ToggleConsent(scope),
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Accessibility => {
                    let a11y_rows = [
                        (316u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (428u32, "Text Size", UiAction::CycleTextScale),
                        (540u32, "Screen Magnifier", UiAction::CycleMagnifier),
                        (652u32, "Switch Access Scan", UiAction::ToggleSwitchAccess),
                        (764u32, "Reduce Motion", UiAction::ToggleReducedMotion),
                        (876u32, "Touch Indicator", UiAction::ToggleReticle),
                    ];
                    for &(ry, lbl, act) in a11y_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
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
                        (412u32, "24-Hour Clock", UiAction::ToggleClock24h),
                        (508u32, "Language / Locale", UiAction::CycleLocale),
                        (604u32, "Verify Integrity Checksum", UiAction::VerifySettingsIntegrity),
                        (700u32, "Restore Factory Defaults", UiAction::ResetSettingsDefaults),
                        (796u32, "System Information", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (892u32, "Developer Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
                    ];
                    for &(ry, lbl, act) in sys_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 96,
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
                        y: 1236,
                        w: bw,
                        h: 88,
                        label: "Restart Device",
                        role: UiRole::ActionBtn,
                        action: UiAction::RestartDevice,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + bw + 20,
                        y: 1236,
                        w: bw,
                        h: 88,
                        label: "Power Off",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ShutdownDevice,
                    });
                    next_id += 1;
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
            for i in 0..cnt {
                let slot = slots[i];
                let ry = 324 + (i as u32) * 244;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: ry,
                    w: 640,
                    h: 224,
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
                    h: 104,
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
                    h: 104,
                    label: "Close",
                    role: UiRole::ActionBtn,
                    action: UiAction::CloseRecentsTask(slot),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 656,
                    y: ry + 120,
                    w: 352,
                    h: 104,
                    label: "Suspend",
                    role: UiRole::SecondaryCard,
                    action: UiAction::SuspendApp(slot),
                });
                next_id += 1;
            }
            let _ = next_id;
        }
        ShellScreen::NotesApp => {
            let hdr = [
                (mx, 320u32, "Next Note", UiAction::NoteNextDoc),
                (mx + 340, 320, "Save CRC32C", UiAction::NoteSave),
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
                (mx, 708u32, "OK", UiAction::NoteInsert(" OK")),
                (mx + 343, 708, "Touch", UiAction::NoteInsert(" Touch")),
                (mx + 686, 708, "Build", UiAction::NoteInsert(" Build")),
                (mx, 828, "Verify", UiAction::NoteInsert(" Verify")),
                (mx + 343, 828, "Sep -", UiAction::NoteInsert(" -")),
                (mx + 686, 828, "Backspace", UiAction::NoteBackspace),
            ];
            for &(cx, cy, lbl, act) in chips.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: cx,
                    y: cy,
                    w: 322,
                    h: 96,
                    label: lbl,
                    role: UiRole::SecondaryCard,
                    action: act,
                });
                next_id += 1;
            }
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 956,
                w: col_w,
                h: 96,
                label: "Recent Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 956,
                w: col_w,
                h: 96,
                label: "Fault Isolate Test",
                role: UiRole::ActionBtn,
                action: UiAction::SimulateAppFault(AppSlot::Notes),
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
                y: 2168,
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
                y: 2168,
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
                y: 664,
                w: col_w,
                h: 112,
                label: "Restart Device",
                role: UiRole::ActionBtn,
                action: UiAction::RestartDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 664,
                w: col_w,
                h: 112,
                label: "Power Off Device",
                role: UiRole::PrimaryCard,
                action: UiAction::ShutdownDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 796,
                w: col_w,
                h: 104,
                label: if ui.locked { "Already Locked" } else { "Lock Screen" },
                role: UiRole::SecondaryCard,
                action: UiAction::LockDevice,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 796,
                w: col_w,
                h: 104,
                label: "Cancel & Return",
                role: UiRole::SecondaryCard,
                action: UiAction::NavBack,
            });
            let _ = next_id;
        }
        ShellScreen::LockScreen => {}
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
                x: mx,
                y: 248,
                w: cw,
                h: 1620,
                label: "Pattern Viewport",
                role: UiRole::CanvasSurface,
                action: UiAction::NextDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1924,
                w: col_w,
                h: 104,
                label: "Previous",
                role: UiRole::SecondaryCard,
                action: UiAction::PrevDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1924,
                w: col_w,
                h: 104,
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
                y: 352,
                w: cw,
                h: 1540,
                label: "Touch Studio Canvas",
                role: UiRole::CanvasSurface,
                action: UiAction::TouchCanvasSample,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 330,
                y: 1940,
                w: 420,
                h: 104,
                label: "Clear Canvas",
                role: UiRole::ActionBtn,
                action: UiAction::ClearTouchPad,
            });
            let _ = next_id;
        }
        ShellScreen::ClockApp => {
            // Mode Tabs (`targets[4..=6]`, `y = 228, h = 76`, `SCREEN_MARGIN_X = 36` grid)
            let tabs = [
                (mx, "Clock", ClockTab::Clock),
                (mx + 342, "Stopwatch", ClockTab::Stopwatch),
                (mx + 684, "Timer", ClockTab::Timer),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 228,
                    w: 324,
                    h: 76,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetClockTab(tab),
                });
                next_id += 1;
            }
            match ui.clock_app.tab {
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
            // Mode Tabs (`targets[4..=6]`, `y = 228, h = 76`, `SCREEN_MARGIN_X = 36` grid)
            let tabs = [
                (mx, "Standard", CalcTab::Standard),
                (mx + 342, "Scientific", CalcTab::Scientific),
                (mx + 684, "History", CalcTab::History),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 228,
                    w: 324,
                    h: 76,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetCalcTab(tab),
                });
                next_id += 1;
            }
            match ui.calculator.tab {
                CalcTab::Standard => {
                    let cols = [mx, mx + 256, mx + 512, mx + 768];
                    let rows = [628u32, 798, 968, 1138, 1308];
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
                                h: 150,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::CalcPress(key),
                            });
                            next_id += 1;
                        }
                    }
                }
                CalcTab::Scientific => {
                    // Angle Mode toggle (`targets[7]`, sits in top-right of readout header `y=344`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + cw - 236,
                        y: 344,
                        w: 216,
                        h: 72,
                        label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                    });
                    next_id += 1;
                    let cols = [mx, mx + 205, mx + 410, mx + 615, mx + 820];
                    let rows = [598u32, 738, 878, 1018, 1158, 1298];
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
                                h: 122,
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
                        y: 328,
                        w: 320,
                        h: 84,
                        label: "Clear History",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcClearHistory,
                    });
                    next_id += 1;
                    let show = (ui.calculator.history_count as usize).min(8);
                    for i in 0..show {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 436 + (i as u32) * 124,
                            w: cw,
                            h: 104,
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
                            let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs).min(3);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 1136 + (i as u32) * 136,
                                    w: cw,
                                    h: 116,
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
                            let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs).min(6);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 604 + (i as u32) * 136,
                                    w: cw,
                                    h: 118,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Day => {
                            let cnt = ui.calendar.events_for_date(ui.calendar.selected_date, tz_off, &mut idxs).min(7);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 524 + (i as u32) * 136,
                                    w: cw,
                                    h: 120,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Agenda => {
                            let anchor = ui.calendar.selected_date.at_local_hm_to_utc(0, 0, tz_off);
                            let cnt = ui.calendar.upcoming_events(anchor, &mut idxs).min(8);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 416 + (i as u32) * 136,
                                    w: cw,
                                    h: 120,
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


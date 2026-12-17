//! Single-source interactive target layout calculation and hit testing.

use super::state::IndosShellState;
use super::types::*;
use crate::ui::tokens::{
    CARD_GAP_PX, CONTENT_W, HANOIP_WIDTH, NAV_BAR_Y, SCREEN_MARGIN_X, STATUS_BAR_H,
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
            super::layout_settings::push_settings_targets(&mut t, &mut next_id, ui, apply_scroll);
        }
        ShellScreen::Recents => {
            super::layout_system::push_recents_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::NotesApp => {
            super::layout_system::push_notes_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::WhyExplorer => {
            super::layout_system::push_why_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::AboutDevice => {
            super::layout_system::push_about_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::PowerOptions => {
            super::layout_system::push_power_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::LockScreen => {}
        ShellScreen::Companion => {
            super::layout_core::push_companion_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::HardwareDiagnostics => {
            super::layout_system::push_diagnostics_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::DisplayTest => {
            super::layout_system::push_display_test_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::TouchTest => {
            super::layout_system::push_touch_test_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::ClockApp => {
            super::layout_apps::push_clock_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::CalculatorApp => {
            super::layout_apps::push_calculator_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::CalendarApp => {
            super::layout_apps::push_calendar_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::ContactsApp => {
            super::layout_comms::push_contacts_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::Screenshots => {
            super::layout_comms::push_screenshots_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::MusicApp => {
            super::layout_apps_media::push_music_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::PhoneApp => {
            super::layout_apps_media::push_phone_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::MessagesApp => {
            super::layout_comms::push_messages_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::StoreApp => {
            super::layout_apps_media::push_store_targets(&mut t, &mut next_id, ui);
        }
        ShellScreen::CameraApp => {
            super::layout_apps_media::push_camera_targets(&mut t, &mut next_id, ui);
        }
    }
    if apply_scroll {
        let scroll_y = ui.current_scroll_y();
        if scroll_y != 0 && ui.active_modal.is_none() && !ui.locked {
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


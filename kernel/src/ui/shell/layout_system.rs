//! Interactive target layout computation for System, Companion, Notes, and Diagnostics screens.

#![forbid(unsafe_code)]
#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use crate::ui::app_runtime::{AppSlot, MAX_APPS};
use crate::ui::tokens::{CARD_GAP_PX, CONTENT_W, HANOIP_WIDTH, SCREEN_MARGIN_X};

/// Targets for Recents switcher.
pub(super) fn push_recents_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Notes app.
pub(super) fn push_notes_targets(t: &mut TargetList, next_id_out: &mut u8, _ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Why Explorer.
pub(super) fn push_why_targets(t: &mut TargetList, next_id_out: &mut u8, _ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for About Device.
pub(super) fn push_about_targets(t: &mut TargetList, next_id_out: &mut u8, _ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Power Options.
pub(super) fn push_power_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Hardware Diagnostics.
pub(super) fn push_diagnostics_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Display Test.
pub(super) fn push_display_test_targets(t: &mut TargetList, next_id_out: &mut u8, _ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
    *next_id_out = next_id;
}

/// Targets for Touch Studio.
pub(super) fn push_touch_test_targets(t: &mut TargetList, next_id_out: &mut u8, _ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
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
            x: mx,
            y: 2092,
            w: col_w,
            h: 120,
            label: "Clear Canvas",
            role: UiRole::ActionBtn,
            action: UiAction::ClearTouchPad,
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: col2_x,
            y: 2092,
            w: col_w,
            h: 120,
            label: "Debug Overlay",
            role: UiRole::ActionBtn,
            action: UiAction::ToggleTouchDebugOverlay,
        });
        next_id += 1;
    *next_id_out = next_id;
}


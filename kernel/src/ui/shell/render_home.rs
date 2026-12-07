//! Screen renderers for Recents, Notes, and Why Explorer.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    app_slot_icon, find_target_by_action, format_count_label, render_screen_title,
    render_viewport_footer, truncate_ascii_preview,
};
use crate::ui::app_runtime::{AppLifecycleState, AppSlot, WhyEvent, MAX_APPS, MAX_WHY_EVENTS};
use crate::ui::components::{
    draw_elevated_card, draw_mono_string, draw_pill_badge, draw_pill_button,
    draw_status_state_card, draw_string_aa, format_hex32_buf, ButtonRole, PixelSurface,
    UiConditionKind,
};
use crate::ui::font::draw_app_icon;
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, RADIUS_L, RADIUS_M, SCREEN_MARGIN_X, VIEWPORT_BODY_BOTTOM_Y,
    viewport_span_h,
};

fn format_recents_summary<'a>(
    ui: &IndosShellState,
    slot: AppSlot,
    buf: &'a mut [u8; 44],
) -> &'a str {
    match slot {
        AppSlot::Calendar => {
            let n = ui.calendar.active_count();
            if n == 0 {
                "No scheduled events"
            } else {
                let mut cb = [0u8; 40];
                let s = format_count_label("", n, " scheduled events", &mut cb);
                truncate_ascii_preview(s, 36, buf)
            }
        }
        AppSlot::Contacts => {
            let n = ui.contacts.active_count();
            if n == 0 {
                "No saved contacts"
            } else {
                let mut cb = [0u8; 40];
                let s = format_count_label("", n, " saved contacts", &mut cb);
                truncate_ascii_preview(s, 36, buf)
            }
        }
        AppSlot::Calculator => {
            if ui.calculator.history_count == 0 {
                "Standard & scientific calculator"
            } else {
                truncate_ascii_preview(ui.calculator.preview_str(), 32, buf)
            }
        }
        AppSlot::Clock => {
            if ui.clock_app.timer.running {
                "Countdown timer running"
            } else if ui.clock_app.stopwatch.running {
                "Stopwatch running"
            } else {
                "World clock, stopwatch & timer"
            }
        }
        AppSlot::Notes => {
            let doc = ui.runtime.notes.active();
            if doc.text().is_empty() {
                doc.title
            } else {
                truncate_ascii_preview(doc.text(), 32, buf)
            }
        }
        AppSlot::Settings => "Theme, privacy, clock & system",
        AppSlot::Notifications => "System alerts & reminders",
        AppSlot::WhyExplorer => "Permissions & activity log",
        AppSlot::AboutDevice => "Device overview",
        AppSlot::DisplayLab => "Display calibration",
        AppSlot::TouchStudio => "Capacitive touch pad",
        AppSlot::Diagnostics => "Hardware overview",
        AppSlot::Music => {
            if ui.music.is_playing {
                "Playing via AudioService"
            } else {
                "WAV/FLAC audio & playlists"
            }
        }
        AppSlot::Phone => {
            if ui.phone.in_call {
                "Voice call active"
            } else {
                "Dialer keypad & call log"
            }
        }
        AppSlot::Messages => {
            let unread = ui.messages.unread_count();
            if unread > 0 {
                let mut mb = [0u8; 40];
                let s = format_count_label("", unread, " unread messages", &mut mb);
                truncate_ascii_preview(s, 36, buf)
            } else {
                "SMS threads & 3GPP PDU"
            }
        }
        AppSlot::IndStore => {
            let inst = ui.store.installed_count();
            if inst > 0 {
                let mut sb = [0u8; 40];
                let s = format_count_label("", inst, " installed packages", &mut sb);
                truncate_ascii_preview(s, 36, buf)
            } else {
                "Signed .ipk repository"
            }
        }
        AppSlot::Camera => {
            let cnt = ui.camera.count();
            if cnt > 0 {
                let mut cb = [0u8; 40];
                let s = format_count_label("", cnt, " photos in gallery", &mut cb);
                truncate_ascii_preview(s, 36, buf)
            } else {
                "Photo, video & flash"
            }
        }
    }
}

pub(super) fn render_recents<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let mut sub_buf = [0u8; 40];
    let sub = format_count_label("Open tasks: ", ui.runtime.recents_count(), " (tap card to resume)", &mut sub_buf);
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, all)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AppLauncher)) {
        draw_pill_button(
            surf, all.x as usize, all.y as usize, all.w as usize, all.h as usize, RADIUS_M,
            "All Apps", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ClearUnpinnedTasks) {
        draw_pill_button(
            surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, RADIUS_M,
            "Clear Unpinned", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    let mut slots = [AppSlot::Notes; MAX_APPS];
    let cnt = ui.runtime.collect_recents(&mut slots).min(4);
    if cnt == 0 {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            324,
            CONTENT_W,
            640,
            UiConditionKind::Empty,
            "No open apps right now",
            "Open Phone, Messages, Music, Camera, or Clock to resume tasks here",
            Some("All closed tasks stay cleared from Recents"),
            sc,
            pal,
        );
        draw_elevated_card(surf, SCREEN_MARGIN_X, 992, CONTENT_W, 480, RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1028, "Quick Launch Shelf", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1084, "Tap any app card below or swipe up for Home", pal.text1, pal.surface_alt, 2);
        for &(slot, sub) in &[
            (AppSlot::Clock, "World time & alarms"),
            (AppSlot::Messages, "3GPP SMS threads"),
            (AppSlot::Music, "Local WAV/FLAC audio"),
            (AppSlot::Camera, "Photo & video"),
        ] {
            if let Some((idx, qcard)) = find_target_by_action(targets, UiAction::OpenApp(slot)) {
                let pressed = cap == Some(idx);
                let bg = if pressed { pal.accent_soft } else { pal.base1 };
                draw_elevated_card(
                    surf, qcard.x as usize, qcard.y as usize, qcard.w as usize, qcard.h as usize,
                    RADIUS_L, bg, pressed, k_focus == Some(idx), pal,
                );
                draw_app_icon(surf, qcard.x as usize + 22, qcard.y as usize + 54, 64, app_slot_icon(slot), pal);
                draw_string_aa(surf, qcard.x as usize + 104, qcard.y as usize + 46, qcard.label, pal.text0, bg, sc);
                draw_string_aa(surf, qcard.x as usize + 104, qcard.y as usize + 102, sub, pal.text1, bg, 2);
            }
        }
        draw_elevated_card(surf, SCREEN_MARGIN_X, 1916, CONTENT_W, VIEWPORT_BODY_BOTTOM_Y - 1916, RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1952, "Multitasking & Isolation", pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 2010, "Open applications preserve document state across switches while paused apps remain suspended.", pal.text1, pal.base1, 2);
        render_viewport_footer(surf, ui.status_banner, pal);
        return;
    }

    for i in 0..cnt {
        let slot = slots[i];
        let inst = ui.runtime.instance(slot);
        let Some((c_idx, card)) = find_target_by_action(targets, UiAction::OpenApp(slot)) else {
            continue;
        };
        let pressed = cap == Some(c_idx);
        let focused = k_focus == Some(c_idx);
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);

        draw_app_icon(surf, card.x as usize + 24, card.y as usize + 24, 72, app_slot_icon(slot), pal);
        let st_bg = match inst.state {
            AppLifecycleState::Foreground => pal.ok,
            AppLifecycleState::Background => pal.accent,
            AppLifecycleState::Suspended => pal.saffron,
            _ => pal.disabled_bg,
        };
        let state_lbl = match inst.state {
            AppLifecycleState::Foreground => "Active",
            AppLifecycleState::Background => "Open",
            AppLifecycleState::Suspended => "Paused",
            _ => "Closed",
        };
        let sw = draw_pill_badge(surf, card.x as usize + 116, card.y as usize + 24, 38, state_lbl, st_bg, pal.on_accent, 2);
        if inst.pinned {
            draw_pill_badge(surf, card.x as usize + 130 + sw, card.y as usize + 24, 38, "Pinned", pal.saffron_soft, pal.saffron, 2);
        }
        draw_string_aa(surf, card.x as usize + 116, card.y as usize + 82, inst.manifest.title, pal.text0, bg, sc);
        let mut sbuf = [0u8; 44];
        let summary = format_recents_summary(ui, slot, &mut sbuf);
        draw_string_aa(surf, card.x as usize + 28, card.y as usize + 150, summary, pal.text1, bg, 2);

        if let Some((p_idx, pin_b)) = find_target_by_action(targets, UiAction::ToggleAppPin(slot)) {
            let lbl = if inst.pinned { "Unpin" } else { "Pin" };
            draw_pill_button(
                surf, pin_b.x as usize, pin_b.y as usize, pin_b.w as usize, pin_b.h as usize, RADIUS_M,
                lbl, if inst.pinned { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(p_idx), k_focus == Some(p_idx), 2, pal,
            );
        }
        if let Some((x_idx, cls_b)) = find_target_by_action(targets, UiAction::CloseRecentsTask(slot)) {
            draw_pill_button(
                surf, cls_b.x as usize, cls_b.y as usize, cls_b.w as usize, cls_b.h as usize, RADIUS_M,
                "Close", ButtonRole::Destructive, cap == Some(x_idx), k_focus == Some(x_idx), 2, pal,
            );
        }
        if let Some((s_idx, sus_b)) = find_target_by_action(targets, UiAction::SuspendApp(slot)) {
            let lbl = if inst.state == AppLifecycleState::Suspended { "Paused" } else { "Pause" };
            draw_pill_button(
                surf, sus_b.x as usize, sus_b.y as usize, sus_b.w as usize, sus_b.h as usize, RADIUS_M,
                lbl, ButtonRole::Secondary, cap == Some(s_idx), k_focus == Some(s_idx), 2, pal,
            );
        }
    }
    let rec_tail_y = 324 + cnt * 392;
    if rec_tail_y + 160 <= VIEWPORT_BODY_BOTTOM_Y {
        draw_elevated_card(
            surf, SCREEN_MARGIN_X, rec_tail_y, CONTENT_W,
            VIEWPORT_BODY_BOTTOM_Y.saturating_sub(rec_tail_y), RADIUS_L, pal.surface_alt, false, false, pal,
        );
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, rec_tail_y + 32, "Task Manager", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, rec_tail_y + 90, "Tap any card to resume, Pin to keep active, or Clear Unpinned above.", pal.text1, pal.surface_alt, 2);
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_notes_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let doc = ui.runtime.notes.active();
    render_screen_title(surf, doc.title, Some(ui.status_banner), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    for &(act, role) in [
        (UiAction::NoteNextDoc, ButtonRole::Secondary),
        (UiAction::NoteSave, ButtonRole::Primary),
        (UiAction::NoteClear, ButtonRole::Secondary),
    ].iter() {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // Expanded Full-Height Document Workspace Card (`y = 300..1360`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 1060, RADIUS_L, pal.base1, false, false, pal);
    let mut crc_buf = [0u8; 10];
    let crc_hex = format_hex32_buf(doc.current_crc32c() as u64, &mut crc_buf);
    let status_lbl = if ui.runtime.notes.dirty {
        "Unsaved edits"
    } else if doc.verify_crc() {
        "Saved & verified"
    } else {
        "Storage mismatch"
    };
    let st_bg = if ui.runtime.notes.dirty {
        pal.saffron_soft
    } else if doc.verify_crc() {
        pal.accent_soft
    } else {
        pal.alert
    };
    let st_fg = if ui.runtime.notes.dirty {
        pal.saffron
    } else if doc.verify_crc() {
        pal.accent
    } else {
        pal.on_accent
    };
    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 328, 44, status_lbl, st_bg, st_fg, 2);
    draw_mono_string(surf, 600, 338, "CRC32C:", pal.text1, 2);
    draw_mono_string(surf, 760, 338, crc_hex, pal.accent, 2);
    surf.fill_rect(SCREEN_MARGIN_X + 28, 396, CONTENT_W - 56, 1, pal.border_subtle);

    let txt = doc.text();
    if txt.is_empty() {
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 440, "Tap quick chips below to compose your note...", pal.text1, pal.base1, sc);
    } else {
        let bytes = txt.as_bytes();
        let line_cap = 38usize;
        for row in 0..12 {
            let start = row * line_cap;
            if start >= bytes.len() {
                break;
            }
            let end = (start + line_cap).min(bytes.len());
            if let Ok(seg) = core::str::from_utf8(&bytes[start..end]) {
                draw_string_aa(surf, SCREEN_MARGIN_X + 32, 432 + row * 64, seg, pal.text0, pal.base1, sc);
            }
        }
    }
    let mut len_buf = [0u8; 40];
    let len_lbl = format_count_label("Characters: ", doc.len, "/128 (Preserved across restarts)", &mut len_buf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1296, len_lbl, pal.text1, pal.base1, 2);

    // Tactile composer chips (`y = 1408..1844`)
    for (idx, t) in targets.iter().enumerate() {
        match t.action {
            UiAction::NoteInsert(_) | UiAction::NoteBackspace => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            UiAction::OpenScreen(ShellScreen::Recents) => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            _ => {
                if t.y >= 1700 && t.action == UiAction::NoteSave {
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }
        }
    }

    draw_elevated_card(
        surf, SCREEN_MARGIN_X, 1876, CONTENT_W,
        VIEWPORT_BODY_BOTTOM_Y.saturating_sub(1876), RADIUS_L, pal.surface_alt, false, false, pal,
    );
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1916, "Offline Notes Storage", pal.text0, pal.surface_alt, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1978, "Notes stay saved locally with checksum integrity verification.", pal.text1, pal.surface_alt, 2);
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_why_explorer<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some("Causal decision & provenance timeline"), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, f_btn)) = find_target_by_action(targets, UiAction::CycleWhyFilter) {
        let lbl = match ui.runtime.why_filter {
            crate::ui::app_runtime::WhyFilter::All => "Filter: All",
            crate::ui::app_runtime::WhyFilter::System => "Filter: System",
            crate::ui::app_runtime::WhyFilter::Security => "Filter: Security",
            crate::ui::app_runtime::WhyFilter::Apps => "Filter: Apps",
        };
        draw_pill_button(
            surf, f_btn.x as usize, f_btn.y as usize, f_btn.w as usize, f_btn.h as usize, RADIUS_M,
            lbl, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, s_btn)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
        draw_pill_button(
            surf, s_btn.x as usize, s_btn.y as usize, s_btn.w as usize, s_btn.h as usize, RADIUS_M,
            "Privacy Settings", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    let mut events = [WhyEvent::empty(); MAX_WHY_EVENTS];
    let cnt = ui.runtime.collect_why_events(&mut events).min(9);
    if cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 320, CONTENT_W, viewport_span_h(320), RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 376, "No matching causal events", pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 436, "OS boot guards, consents & lifecycle transitions appear here", pal.text1, pal.base1, 2);
        render_viewport_footer(surf, ui.status_banner, pal);
        return;
    }

    for i in 0..cnt {
        let ev = events[i];
        let ry = 304 + i * 204;
        draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 184, RADIUS_L, pal.base1, false, false, pal);
        let cat_bg = match ev.category {
            crate::ui::app_runtime::WhyCategory::Security => pal.alert,
            crate::ui::app_runtime::WhyCategory::System => pal.accent,
            crate::ui::app_runtime::WhyCategory::Apps => pal.saffron,
        };
        draw_pill_badge(surf, SCREEN_MARGIN_X + 28, ry + 18, 34, ev.category.label(), cat_bg, pal.on_accent, 2);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 220, ry + 18, 34, ev.actor, pal.surface_alt, pal.text0, 2);
        let mut tbuf = [0u8; 40];
        let t_lbl = format_count_label("T+", ev.timestamp_sec as usize, "s", &mut tbuf);
        draw_string_aa(surf, SCREEN_MARGIN_X + CONTENT_W - 140, ry + 24, t_lbl, pal.text1, pal.base1, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, ev.action, pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 124, ev.cause, pal.text1, pal.base1, 2);
    }
    let tail_y = 304 + cnt * 204;
    if tail_y + 120 <= VIEWPORT_BODY_BOTTOM_Y {
        draw_elevated_card(surf, SCREEN_MARGIN_X, tail_y, CONTENT_W, VIEWPORT_BODY_BOTTOM_Y - tail_y, RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, tail_y + 32, "Audit & Permission Provenance", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, tail_y + 88, "Every sensitive permission change and security check is logged cleanly.", pal.text1, pal.surface_alt, 2);
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}

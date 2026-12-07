//! Shared shell layout geometry constants, target lookup helpers, and reusable UI widgets.

use super::state::IndosShellState;
use super::types::*;
use crate::ui::app_runtime::AppSlot;
use crate::ui::components::{
    draw_brand_spectrum_bar, draw_elevated_card, draw_pill_badge, draw_pill_button,
    draw_rounded_ring, draw_status_state_card, draw_string_aa, fill_rounded_rect,
    format_u64_buf, ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::font::{draw_icon, measure_str_px, AppIconKind, IconKind};
use crate::ui::notifications::{
    ConsentReceiptEntry, NotificationEntry, MAX_NOTIFS, MAX_RECEIPTS,
};
use crate::ui::tokens::{
    ThemePalette, CARD_GAP_PX, CONTENT_W, HANOIP_WIDTH, MAIN_CANVAS_Y, RADIUS_L, RADIUS_M,
    RADIUS_S, RADIUS_XL, SCREEN_MARGIN_X, VIEWPORT_BODY_BOTTOM_Y, VIEWPORT_FOOTER_H,
    VIEWPORT_FOOTER_Y, viewport_span_h,
};

pub(super) const NOTIF_VIEW_ROWS: usize = 8;

pub(super) struct PanelListGeom {
    pub(super) card_x: usize,
    pub(super) card_w: usize,
    pub(super) btn_x: usize,
    pub(super) btn_w: usize,
    pub(super) row_h: usize,
    pub(super) row_stride: usize,
    pub(super) header_gap: usize,
    pub(super) btn_h: usize,
    pub(super) empty_h: usize,
}

pub(super) const PANEL_LIST_GEOM: PanelListGeom = PanelListGeom {
    card_x: SCREEN_MARGIN_X,
    card_w: 780,
    btn_x: SCREEN_MARGIN_X + 796,
    btn_w: 212,
    row_h: 192,
    row_stride: 212,
    header_gap: 100,
    btn_h: 76,
    empty_h: 360,
};

#[inline]
pub(super) fn render_viewport_footer<S: PixelSurface + ?Sized>(
    surf: &mut S,
    text: &str,
    pal: &ThemePalette,
) {
    crate::ui::components::draw_string_centered_aa(
        surf,
        SCREEN_MARGIN_X,
        VIEWPORT_FOOTER_Y + 6,
        CONTENT_W,
        VIEWPORT_FOOTER_H.saturating_sub(12),
        text,
        pal.text1,
        pal.base0,
        2,
    );
}

#[inline]
pub(super) const fn panel_list_row_y(base_y: usize, row_idx: usize) -> usize {
    base_y + row_idx * PANEL_LIST_GEOM.row_stride
}

#[inline]
pub(super) const fn receipt_card_rect(start_y: usize, row_idx: usize) -> (usize, usize, usize, usize) {
    (
        PANEL_LIST_GEOM.card_x,
        panel_list_row_y(start_y, row_idx),
        PANEL_LIST_GEOM.card_w,
        PANEL_LIST_GEOM.row_h,
    )
}

pub(super) const KBD_TRAY_X: usize = 20;
pub(super) const KBD_TRAY_Y: usize = 1720;
pub(super) const KBD_TRAY_W: usize = HANOIP_WIDTH - 40;
pub(super) const KBD_TRAY_H: usize = 520;
pub(super) const KBD_ROW1_Y: u32 = 1744;
pub(super) const KBD_ROW2_Y: u32 = 1868;
pub(super) const KBD_ROW3_Y: u32 = 1992;
pub(super) const KBD_ROW4_Y: u32 = 2116;
pub(super) const KBD_KEY_H: u32 = 108;
pub(super) const KBD_ROW4_H: u32 = 104;

pub(super) fn push_qwerty_char_rows(
    t: &mut TargetList,
    next_id: &mut u8,
    sym_mode: bool,
    make_char: fn(u8) -> UiAction,
    backspace_act: UiAction,
) {
    let row1: [(&str, u8); 10] = if sym_mode {
        [
            ("1", b'1'), ("2", b'2'), ("3", b'3'), ("4", b'4'), ("5", b'5'),
            ("6", b'6'), ("7", b'7'), ("8", b'8'), ("9", b'9'), ("0", b'0'),
        ]
    } else {
        [
            ("Q", b'q'), ("W", b'w'), ("E", b'e'), ("R", b'r'), ("T", b't'),
            ("Y", b'y'), ("U", b'u'), ("I", b'i'), ("O", b'o'), ("P", b'p'),
        ]
    };
    for (i, &(lbl, ch)) in row1.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 36 + (i as u32) * 102,
            y: KBD_ROW1_Y,
            w: 90,
            h: KBD_KEY_H,
            label: lbl,
            role: UiRole::ActionBtn,
            action: make_char(ch),
        });
        *next_id += 1;
    }
    let row2: [(&str, u8); 9] = if sym_mode {
        [
            ("+", b'+'), ("-", b'-'), ("(", b'('), (")", b')'), (".", b'.'),
            ("_", b'_'), ("@", b'@'), ("/", b'/'), ("#", b'#'),
        ]
    } else {
        [
            ("A", b'a'), ("S", b's'), ("D", b'd'), ("F", b'f'), ("G", b'g'),
            ("H", b'h'), ("J", b'j'), ("K", b'k'), ("L", b'l'),
        ]
    };
    for (i, &(lbl, ch)) in row2.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 60 + (i as u32) * 108,
            y: KBD_ROW2_Y,
            w: 96,
            h: KBD_KEY_H,
            label: lbl,
            role: UiRole::ActionBtn,
            action: make_char(ch),
        });
        *next_id += 1;
    }
    let row3: [(&str, u8); 7] = if sym_mode {
        [
            (",", b','), (":", b':'), (";", b';'), ("!", b'!'),
            ("&", b'&'), ("?", b'?'), ("*", b'*'),
        ]
    } else {
        [
            ("Z", b'z'), ("X", b'x'), ("C", b'c'), ("V", b'v'),
            ("B", b'b'), ("N", b'n'), ("M", b'm'),
        ]
    };
    for (i, &(lbl, ch)) in row3.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 36 + (i as u32) * 114,
            y: KBD_ROW3_Y,
            w: 102,
            h: KBD_KEY_H,
            label: lbl,
            role: UiRole::ActionBtn,
            action: make_char(ch),
        });
        *next_id += 1;
    }
    t.push(UiTarget {
        id: *next_id,
        x: 834,
        y: KBD_ROW3_Y,
        w: 210,
        h: KBD_KEY_H,
        label: "Del",
        role: UiRole::ActionBtn,
        action: backspace_act,
    });
    *next_id += 1;
}

pub(super) fn push_notif_list_targets(
    ui: &IndosShellState,
    t: &mut TargetList,
    next_id: &mut u8,
    start_y: u32,
) {
    let cw = CONTENT_W as u32;
    let mx = PANEL_LIST_GEOM.card_x as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;

    t.push(UiTarget {
        id: *next_id,
        x: mx,
        y: start_y,
        w: col_w,
        h: PANEL_LIST_GEOM.btn_h as u32,
        label: "Group by App",
        role: UiRole::ActionBtn,
        action: UiAction::ToggleNotifGrouping,
    });
    *next_id += 1;

    t.push(UiTarget {
        id: *next_id,
        x: col2_x,
        y: start_y,
        w: col_w,
        h: PANEL_LIST_GEOM.btn_h as u32,
        label: "Clear Visible",
        role: UiRole::SecondaryCard,
        action: UiAction::ClearAllNotifs,
    });
    *next_id += 1;

    let mut items = [NotificationEntry::empty(); MAX_NOTIFS];
    let cnt = ui.notifications.collect_visible(&mut items).min(NOTIF_VIEW_ROWS);
    let list_y = start_y as usize + PANEL_LIST_GEOM.header_gap;
    for i in 0..cnt {
        let ry = panel_list_row_y(list_y, i) as u32;
        let id = items[i].id;
        t.push(UiTarget {
            id: *next_id,
            x: PANEL_LIST_GEOM.card_x as u32,
            y: ry,
            w: PANEL_LIST_GEOM.card_w as u32,
            h: PANEL_LIST_GEOM.row_h as u32,
            label: items[i].app_label,
            role: UiRole::PrimaryCard,
            action: UiAction::MarkNotifRead(id),
        });
        *next_id += 1;
        t.push(UiTarget {
            id: *next_id,
            x: PANEL_LIST_GEOM.btn_x as u32,
            y: ry,
            w: PANEL_LIST_GEOM.btn_w as u32,
            h: PANEL_LIST_GEOM.row_h as u32,
            label: "Dismiss",
            role: UiRole::ActionBtn,
            action: UiAction::DismissNotif(id),
        });
        *next_id += 1;
    }
}

pub(super) fn push_receipt_list_targets(
    ui: &IndosShellState,
    t: &mut TargetList,
    next_id: &mut u8,
    start_y: u32,
) {
    let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
    let cnt = ui.notifications.collect_active_receipts(&mut recs).min(NOTIF_VIEW_ROWS);
    for i in 0..cnt {
        let ry = panel_list_row_y(start_y as usize, i) as u32;
        let rid = recs[i].receipt_id;
        t.push(UiTarget {
            id: *next_id,
            x: PANEL_LIST_GEOM.btn_x as u32,
            y: ry,
            w: PANEL_LIST_GEOM.btn_w as u32,
            h: PANEL_LIST_GEOM.row_h as u32,
            label: "Ack",
            role: UiRole::ActionBtn,
            action: UiAction::DismissReceipt(rid),
        });
        *next_id += 1;
    }
}

pub(super) fn push_brightness_slider_targets(
    t: &mut TargetList,
    next_id: &mut u8,
    mx: u32,
    bar_y: u32,
    bar_h: u32,
) {
    let controls = [
        (mx + 24, 104u32, "Bright -", UiAction::StepBrightness(-10)),
        (mx + 144, 720u32, "Brightness Slider", UiAction::ApplyBrightnessBar),
        (mx + 880, 104u32, "Bright +", UiAction::StepBrightness(10)),
    ];
    for &(x, w, label, action) in controls.iter() {
        t.push(UiTarget {
            id: *next_id,
            x,
            y: bar_y,
            w,
            h: bar_h,
            label,
            role: UiRole::ActionBtn,
            action,
        });
        *next_id += 1;
    }
}

pub(super) fn push_text_keyboard_targets(t: &mut TargetList, next_id: &mut u8, sym_mode: bool) {
    push_qwerty_char_rows(
        t,
        next_id,
        sym_mode,
        UiAction::TextKeyChar,
        UiAction::TextKeyBackspace,
    );

    t.push(UiTarget {
        id: *next_id,
        x: 36,
        y: KBD_ROW4_Y,
        w: 168,
        h: KBD_ROW4_H,
        label: if sym_mode { "ABC" } else { "123/@" },
        role: UiRole::SecondaryCard,
        action: UiAction::TextKeyToggleSymbols,
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 216,
        y: KBD_ROW4_Y,
        w: 164,
        h: KBD_ROW4_H,
        label: "Clear",
        role: UiRole::SecondaryCard,
        action: UiAction::TextKeyClear,
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 392,
        y: KBD_ROW4_Y,
        w: 340,
        h: KBD_ROW4_H,
        label: "Space",
        role: UiRole::ActionBtn,
        action: UiAction::TextKeyChar(b' '),
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 744,
        y: KBD_ROW4_Y,
        w: 116,
        h: KBD_ROW4_H,
        label: if sym_mode { "@" } else { "." },
        role: UiRole::ActionBtn,
        action: UiAction::TextKeyChar(if sym_mode { b'@' } else { b'.' }),
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 872,
        y: KBD_ROW4_Y,
        w: 172,
        h: KBD_ROW4_H,
        label: "Done",
        role: UiRole::PrimaryCard,
        action: UiAction::TextKeyDone,
    });
    *next_id += 1;
}

pub(super) fn render_screen_title<S: PixelSurface + ?Sized>(
    surf: &mut S,
    title: &str,
    subtitle: Option<&str>,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    // Subtle calm saffron progress notch if transitioning cleanly into view
    if ui.transition_frames > 0 {
        fill_rounded_rect(surf, SCREEN_MARGIN_X, MAIN_CANVAS_Y + 12, 56, 6, 3, pal.saffron);
    }
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 4,
        112,
        title,
        pal.text0,
        pal.base0,
        ui.text_scale().heading_scale(),
    );
    if let Some(sub) = subtitle {
        let sub_y = if ui.text_scale().heading_scale() > 3 { 166 } else { 160 };
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, sub_y, sub, pal.text1, pal.base0, 2);
    }
}

pub(super) const fn app_slot_icon(slot: AppSlot) -> AppIconKind {
    match slot {
        AppSlot::Notes => AppIconKind::Notes,
        AppSlot::WhyExplorer => AppIconKind::WhyExplorer,
        AppSlot::TouchStudio => AppIconKind::TouchLab,
        AppSlot::DisplayLab => AppIconKind::DisplayLab,
        AppSlot::Notifications => AppIconKind::Notifications,
        AppSlot::Settings => AppIconKind::Settings,
        AppSlot::AboutDevice => AppIconKind::AboutIndOs,
        AppSlot::Diagnostics => AppIconKind::Diagnostics,
        AppSlot::Clock => AppIconKind::Clock,
        AppSlot::Calculator => AppIconKind::Calculator,
        AppSlot::Calendar => AppIconKind::Calendar,
        AppSlot::Contacts => AppIconKind::Contacts,
        AppSlot::Music => AppIconKind::Music,
        AppSlot::Phone => AppIconKind::Phone,
        AppSlot::Messages => AppIconKind::Messages,
        AppSlot::IndStore => AppIconKind::IndStore,
        AppSlot::Camera => AppIconKind::Camera,
    }
}

pub(super) fn truncate_ascii_preview<'a>(src: &str, max_bytes: usize, buf: &'a mut [u8; 44]) -> &'a str {
    let cap = max_bytes.min(buf.len());
    let mut len = 0usize;
    let bytes = src.as_bytes();
    for &b in bytes.iter() {
        let ch = if b >= 0x20 && b < 0x7F { b } else { b' ' };
        if len + 3 >= cap && bytes.len() > cap {
            buf[len] = b'.';
            buf[len + 1] = b'.';
            buf[len + 2] = b'.';
            len += 3;
            break;
        }
        if len >= cap {
            break;
        }
        buf[len] = ch;
        len += 1;
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

pub(super) fn find_target_by_action(targets: &[UiTarget], action: UiAction) -> Option<(usize, UiTarget)> {
    for (i, &t) in targets.iter().enumerate() {
        if t.action == action {
            return Some((i, t));
        }
    }
    None
}

pub(super) fn find_target_by_action_and_label(
    targets: &[UiTarget],
    action: UiAction,
    label: &str,
) -> Option<(usize, UiTarget)> {
    for (i, &t) in targets.iter().enumerate() {
        if t.action == action && t.label == label {
            return Some((i, t));
        }
    }
    None
}

pub(super) fn render_keyboard_tray_backdrop<S: PixelSurface + ?Sized>(surf: &mut S, pal: &ThemePalette) {
    fill_rounded_rect(
        surf,
        KBD_TRAY_X,
        KBD_TRAY_Y,
        KBD_TRAY_W,
        KBD_TRAY_H,
        RADIUS_XL,
        pal.surface_alt,
    );
    draw_rounded_ring(
        surf,
        KBD_TRAY_X,
        KBD_TRAY_Y,
        KBD_TRAY_W,
        KBD_TRAY_H,
        RADIUS_XL,
        2,
        pal.border_subtle,
    );
}

pub(super) fn format_count_label<'a>(prefix: &str, count: usize, suffix: &str, buf: &'a mut [u8; 40]) -> &'a str {
    let mut num_buf = [0u8; 20];
    let num_s = format_u64_buf(count as u64, &mut num_buf);
    let mut len = 0usize;
    for s in [prefix, num_s, suffix] {
        for &b in s.as_bytes() {
            if len < buf.len() {
                buf[len] = b;
                len += 1;
            }
        }
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

pub(super) fn render_notif_panel<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    start_y: usize,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, grp)) = find_target_by_action(targets, UiAction::ToggleNotifGrouping) {
        let lbl = if ui.notifications.group_by_app {
            "Grouped: By App"
        } else {
            "Order: Latest"
        };
        draw_pill_button(
            surf,
            grp.x as usize,
            grp.y as usize,
            grp.w as usize,
            grp.h as usize,
            RADIUS_M,
            lbl,
            if ui.notifications.group_by_app { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ClearAllNotifs) {
        draw_pill_button(
            surf,
            clr.x as usize,
            clr.y as usize,
            clr.w as usize,
            clr.h as usize,
            RADIUS_M,
            "Clear Visible",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    let mut items = [NotificationEntry::empty(); MAX_NOTIFS];
    let cnt = ui.notifications.collect_visible(&mut items).min(NOTIF_VIEW_ROWS);
    if cnt == 0 {
        let empty_y = start_y + PANEL_LIST_GEOM.header_gap;
        let fill_h = viewport_span_h(empty_y).min(960).max(PANEL_LIST_GEOM.empty_h);
        draw_elevated_card(
            surf,
            PANEL_LIST_GEOM.card_x,
            empty_y,
            CONTENT_W,
            fill_h,
            RADIUS_L,
            pal.base1,
            false,
            false,
            pal,
        );
        let msg = if ui.notifications.dnd_enabled {
            "Do Not Disturb is active"
        } else {
            "All caught up"
        };
        let hint = if ui.notifications.dnd_enabled {
            "Only Critical system alerts interrupt DND"
        } else {
            "OS updates, messages, alarms & security notices appear here"
        };
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, empty_y + 48, msg, pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, empty_y + 108, hint, pal.text1, pal.base1, 2);
        let sum_y = empty_y + fill_h + 24;
        if sum_y + 180 <= VIEWPORT_BODY_BOTTOM_Y {
            let sum_h = VIEWPORT_BODY_BOTTOM_Y.saturating_sub(sum_y);
            draw_elevated_card(surf, SCREEN_MARGIN_X, sum_y, CONTENT_W, sum_h, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 36, sum_y + 36, "Notification & Privacy Summary", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 36, sum_y + 98, "Grouped alerts and signed permission receipts remain inspectable here.", pal.text1, pal.surface_alt, 2);
        }
        render_viewport_footer(surf, ui.status_banner, pal);
        return;
    }

    for i in 0..cnt {
        let item = items[i];
        let Some((c_idx, card)) = find_target_by_action(targets, UiAction::MarkNotifRead(item.id)) else {
            continue;
        };
        let pressed = cap == Some(c_idx);
        let focused = k_focus == Some(c_idx);
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(
            surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1,
            pressed, focused, pal,
        );
        if !item.is_read {
            fill_rounded_rect(surf, card.x as usize + 10, card.y as usize + 22, 8, card.h as usize - 44, 4, pal.accent);
        }
        draw_pill_badge(surf, card.x as usize + 30, card.y as usize + 18, 34, item.app_label, pal.surface_alt, pal.accent, 2);
        let pri_bg = if item.priority.overrides_dnd() { pal.alert } else { pal.saffron_soft };
        let pri_fg = if item.priority.overrides_dnd() { pal.on_accent } else { pal.saffron };
        draw_pill_badge(surf, card.x as usize + 260, card.y as usize + 18, 34, item.priority.label(), pri_bg, pri_fg, 2);
        if item.receipt_id.is_some() {
            draw_pill_badge(surf, card.x as usize + 460, card.y as usize + 18, 34, "Receipt", pal.accent_soft, pal.accent, 2);
        }
        let state_lbl = if item.is_read { "Read" } else { "New" };
        draw_string_aa(surf, card.x as usize + 650, card.y as usize + 24, state_lbl, pal.text1, bg, 2);
        draw_string_aa(surf, card.x as usize + 30, card.y as usize + 72, item.title_str(), pal.text0, bg, 2);
        draw_string_aa(surf, card.x as usize + 30, card.y as usize + 118, item.body_str(), pal.text1, bg, 2);

        if let Some((d_idx, dis)) = find_target_by_action(targets, UiAction::DismissNotif(item.id)) {
            draw_pill_button(
                surf, dis.x as usize, dis.y as usize, dis.w as usize, dis.h as usize, RADIUS_L,
                "Dismiss", ButtonRole::Secondary, cap == Some(d_idx), k_focus == Some(d_idx), 2, pal,
            );
        }
    }
    let list_bottom = start_y + PANEL_LIST_GEOM.header_gap + cnt * PANEL_LIST_GEOM.row_stride;
    if list_bottom + 140 <= VIEWPORT_BODY_BOTTOM_Y {
        let rem_h = VIEWPORT_BODY_BOTTOM_Y.saturating_sub(list_bottom);
        draw_elevated_card(surf, SCREEN_MARGIN_X, list_bottom, CONTENT_W, rem_h, RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, list_bottom + 36, "Notification Center", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, list_bottom + 94, "Tap a notice card to mark read, or Dismiss to archive.", pal.text1, pal.surface_alt, 2);
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_receipts_panel<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    start_y: usize,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
    let cnt = ui.notifications.collect_active_receipts(&mut recs).min(NOTIF_VIEW_ROWS);

    if cnt == 0 {
        let card_h = viewport_span_h(start_y).min(1120).max(PANEL_LIST_GEOM.empty_h);
        draw_elevated_card(
            surf,
            PANEL_LIST_GEOM.card_x,
            start_y,
            CONTENT_W,
            card_h,
            RADIUS_L,
            pal.base1,
            false,
            false,
            pal,
        );
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, start_y + 48, "No active consent receipts", pal.text0, pal.base1, sc);
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 36,
            start_y + 108,
            "Receipts persist after dismissing notices until acknowledged",
            pal.text1,
            pal.base1,
            2,
        );
        let sum_y = start_y + card_h + 24;
        if sum_y + 180 <= VIEWPORT_BODY_BOTTOM_Y {
            let sum_h = VIEWPORT_BODY_BOTTOM_Y.saturating_sub(sum_y);
            draw_elevated_card(surf, SCREEN_MARGIN_X, sum_y, CONTENT_W, sum_h, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 36, sum_y + 36, "Permission Receipt Log", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 36, sum_y + 98, "Every sensitive access grants an auditable receipt.", pal.text1, pal.surface_alt, 2);
        }
        render_viewport_footer(surf, ui.status_banner, pal);
        return;
    }

    for i in 0..cnt {
        let rec = recs[i];
        let (rx, ry, rw, rh) = receipt_card_rect(start_y, i);
        draw_elevated_card(surf, rx, ry, rw, rh, RADIUS_L, pal.base1, false, false, pal);
        let mut rbuf = [0u8; 40];
        let rid_lbl = format_count_label("Receipt #", rec.receipt_id as usize, "", &mut rbuf);
        draw_pill_badge(surf, rx + 28, ry + 18, 34, rid_lbl, pal.accent_soft, pal.accent, 2);
        draw_pill_badge(surf, rx + 240, ry + 18, 34, rec.app_label, pal.surface_alt, pal.text0, 2);
        draw_string_aa(surf, rx + 28, ry + 72, rec.summary_str(), pal.text0, pal.base1, 2);
        let mut abuf = [0u8; 40];
        let audit_note = if let Some(seq) = rec.kernel_audit_seq {
            format_count_label("Kernel Audit seq #", seq as usize, " (SHA-256)", &mut abuf)
        } else {
            "Audit record preserved across notice dismiss"
        };
        draw_string_aa(
            surf,
            rx + 28,
            ry + 118,
            audit_note,
            pal.text1,
            pal.base1,
            2,
        );

        if let Some((d_idx, dis)) = find_target_by_action(targets, UiAction::DismissReceipt(rec.receipt_id)) {
            draw_pill_button(
                surf, dis.x as usize, dis.y as usize, dis.w as usize, dis.h as usize, RADIUS_L,
                dis.label, ButtonRole::Primary, cap == Some(d_idx), k_focus == Some(d_idx), 2, pal,
            );
        }
    }
    let rec_bottom = start_y + cnt * PANEL_LIST_GEOM.row_stride;
    if rec_bottom + 140 <= VIEWPORT_BODY_BOTTOM_Y {
        let rem_h = VIEWPORT_BODY_BOTTOM_Y.saturating_sub(rec_bottom);
        draw_elevated_card(surf, SCREEN_MARGIN_X, rec_bottom, CONTENT_W, rem_h, RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, rec_bottom + 36, "Audited Consent History", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, rec_bottom + 94, "Receipts confirm security spine approval events.", pal.text1, pal.surface_alt, 2);
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_brightness_slider_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    _snap: &SystemSnapshot,
    targets: &[UiTarget],
    card_y: usize,
    compact: bool,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let card_h = if compact { 128 } else { 180 };
    draw_elevated_card(
        surf,
        SCREEN_MARGIN_X,
        card_y,
        CONTENT_W,
        card_h,
        RADIUS_L,
        pal.base1,
        false,
        false,
        pal,
    );

    let pct = ui.settings.brightness_percent().clamp(10, 100);
    let mut bbuf = [0u8; 40];
    let title_lbl = format_count_label("Brightness: ", pct as usize, "%", &mut bbuf);
    let icon_y = if compact { card_y + 12 } else { card_y + 20 };
    let icon_sz = if compact { 28 } else { 34 };
    draw_icon(surf, SCREEN_MARGIN_X + 24, icon_y, icon_sz, IconKind::BrightnessSun, pal.accent);
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 24 + icon_sz + 10,
        icon_y + 2,
        title_lbl,
        pal.text0,
        pal.base1,
        if compact { 2 } else { sc },
    );

    let level_badge = if pct >= 80 {
        "High"
    } else if pct <= 25 {
        "Low"
    } else {
        "Balanced"
    };
    let badge_h = if compact { 32 } else { 36 };
    let badge_y = if compact { card_y + 10 } else { card_y + 16 };
    let badge_w = crate::ui::font::measure_str_px(level_badge, 2) + 32;
    let badge_x = (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(badge_w);
    draw_pill_badge(surf, badge_x, badge_y, badge_h, level_badge, pal.surface_alt, pal.text1, 2);

    if let Some((idx, bm)) = find_target_by_action(targets, UiAction::StepBrightness(-10)) {
        draw_pill_button(
            surf,
            bm.x as usize,
            bm.y as usize,
            bm.w as usize,
            bm.h as usize,
            RADIUS_M,
            "-",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, bp)) = find_target_by_action(targets, UiAction::StepBrightness(10)) {
        draw_pill_button(
            surf,
            bp.x as usize,
            bp.y as usize,
            bp.w as usize,
            bp.h as usize,
            RADIUS_M,
            "+",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, bar)) = find_target_by_action(targets, UiAction::ApplyBrightnessBar) {
        let track_h = if compact { 18usize } else { 24usize };
        let track_y = bar.y as usize + (bar.h as usize).saturating_sub(track_h) / 2;
        fill_rounded_rect(
            surf,
            bar.x as usize,
            track_y,
            bar.w as usize,
            track_h,
            track_h / 2,
            pal.surface_alt,
        );
        // Subtle 10% haptic notch ticks along track
        for step in 1..10usize {
            let tick_x = bar.x as usize + (bar.w as usize * step) / 10;
            surf.fill_rect(tick_x, track_y + 4, 2, track_h.saturating_sub(8), pal.border_subtle);
        }
        let pad = 16usize;
        let usable = (bar.w as usize).saturating_sub(pad * 2).max(1);
        let knob_cx = bar.x as usize + pad + (usable * (pct as usize - 10)) / 90;
        let fill_w = (knob_cx.saturating_sub(bar.x as usize) + track_h / 2).min(bar.w as usize);
        fill_rounded_rect(surf, bar.x as usize, track_y, fill_w, track_h, track_h / 2, pal.accent);
        if fill_w > 16 {
            draw_brand_spectrum_bar(surf, bar.x as usize + 6, track_y + 4, fill_w.saturating_sub(12), track_h.saturating_sub(8));
        }
        let knob_d = if compact { 36usize } else { 42usize };
        let knob_x = knob_cx.saturating_sub(knob_d / 2);
        let knob_y = bar.y as usize + (bar.h as usize).saturating_sub(knob_d) / 2;
        let ring_col = if cap == Some(idx) || k_focus == Some(idx) {
            pal.border_focus
        } else {
            pal.cyan
        };
        fill_rounded_rect(surf, knob_x, knob_y, knob_d, knob_d, knob_d / 2, ring_col);
        fill_rounded_rect(
            surf,
            knob_x + 5,
            knob_y + 5,
            knob_d - 10,
            knob_d - 10,
            (knob_d - 10) / 2,
            pal.base1,
        );
    }

    if !compact {
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 24,
            card_y + 142,
            "Drag slider or tap - / + to adjust display backlight",
            pal.text1,
            pal.base1,
            2,
        );
    }
}

pub(super) fn render_grouped_row<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    value: &str,
    pressed: bool,
    focused: bool,
    draw_divider_below: bool,
    scale: usize,
    pal: &ThemePalette,
) {
    let row_bg = if pressed { pal.accent_soft } else { pal.base1 };
    if pressed {
        fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_S, pal.accent_soft);
    }
    if focused {
        draw_rounded_ring(surf, t.x as usize + 4, t.y as usize + 4, t.w as usize - 8, t.h as usize - 8, RADIUS_S, 3, pal.border_focus);
    }
    draw_string_aa(surf, t.x as usize + 32, t.y as usize + 38, t.label, pal.text0, row_bg, scale);
    let val_w = crate::ui::font::measure_str_px(value, 2);
    let vx = (t.x as usize + t.w as usize).saturating_sub(val_w + 76);
    draw_string_aa(surf, vx, t.y as usize + 40, value, pal.accent, row_bg, 2);
    draw_icon(surf, t.x as usize + t.w as usize - 54, t.y as usize + 42, 26, IconKind::ChevronRight, pal.text1);
    if draw_divider_below {
        surf.fill_rect(t.x as usize + 32, t.y as usize + t.h as usize - 1, t.w as usize - 64, 1, pal.border_subtle);
    }
}

pub(super) fn is_wireless_failure_detail(detail: &str) -> bool {
    detail.starts_with("EIO:")
        || detail.starts_with("ENODEV:")
        || detail.starts_with("ENOENT:")
        || detail.starts_with("ETIMEDOUT:")
        || detail.starts_with("EACCES:")
        || detail.starts_with("EPROTO:")
        || detail.starts_with("EINVAL:")
        || detail.starts_with("EBUSY:")
        || detail.contains(" ERR")
        || detail.contains("UNSUP")
        || detail.contains("SILENT")
        || detail.contains("CRASHED")
        || detail.contains("UNAVAIL")
        || detail.contains("UNMAP")
        || detail.contains("NOT FOUND")
        || detail.contains("PAS ")
        || detail.contains("BOUNDS")
}

pub(super) fn wireless_lifecycle_label<'a>(
    ready: bool,
    initializing: bool,
    desired_enabled: bool,
    phase_label: &'static str,
    detail: &'static str,
    saved_count: usize,
    saved_suffix: &'static str,
    buf: &'a mut [u8; 40],
) -> &'a str {
    if ready {
        return phase_label;
    }
    if initializing {
        return "Starting";
    }
    if is_wireless_failure_detail(detail) {
        return "Connection failed";
    }
    if !desired_enabled {
        return "Off";
    }
    if saved_count > 0 {
        return format_count_label("", saved_count, saved_suffix, buf);
    }
    "Starting"
}

pub(super) fn render_scan_row_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    title: &str,
    meta: &str,
    pressed: bool,
    focused: bool,
    sc: usize,
    pal: &ThemePalette,
) {
    let row_bg = if pressed { pal.accent_soft } else { pal.base1 };
    draw_elevated_card(
        surf,
        t.x as usize,
        t.y as usize,
        t.w as usize,
        t.h as usize,
        RADIUS_M,
        row_bg,
        pressed,
        focused,
        pal,
    );
    draw_string_aa(surf, t.x as usize + 24, t.y as usize + 38, title, pal.text0, row_bg, sc);
    draw_right_aligned_str(
        surf,
        t.x as usize + t.w as usize - 24,
        t.y as usize + 40,
        360,
        meta,
        pal.text1,
        row_bg,
        2,
    );
}

pub(super) fn render_wireless_scan_condition<S: PixelSurface + ?Sized>(
    surf: &mut S,
    y: usize,
    hw_ready: bool,
    hw_initializing: bool,
    desired_enabled: bool,
    err: Option<&'static str>,
    status_lbl: &'static str,
    idle_hint: &'static str,
    sc: usize,
    pal: &ThemePalette,
) {
    let (kind, title, detail, hint) = if let Some(e) = err {
        (
            UiConditionKind::Error,
            "Wireless Operation Failed",
            e,
            Some("Check radio initialization state before retrying"),
        )
    } else if is_wireless_failure_detail(status_lbl) {
        (
            UiConditionKind::Error,
            "Radio Bring-Up Fault",
            status_lbl,
            Some("Hardware driver returned a probe or initialization error"),
        )
    } else if hw_initializing {
        (
            UiConditionKind::Loading,
            "Starting wireless radio",
            status_lbl,
            None,
        )
    } else if !hw_ready {
        (
            UiConditionKind::Unavailable,
            "Radio Unavailable",
            status_lbl,
            Some("Preference saved; waiting for radio readiness"),
        )
    } else if !desired_enabled {
        (
            UiConditionKind::Empty,
            "Radio Turned Off",
            "Turn on radio above to scan nearby devices",
            Some(idle_hint),
        )
    } else {
        (
            UiConditionKind::Empty,
            "No Nearby Results Yet",
            idle_hint,
            Some("Tap Scan above to refresh nearby results"),
        )
    };
    draw_status_state_card(
        surf,
        SCREEN_MARGIN_X,
        y,
        CONTENT_W,
        180,
        kind,
        title,
        detail,
        hint,
        sc,
        pal,
    );
}

pub(super) fn draw_about_kv_row<S: PixelSurface + ?Sized>(
    surf: &mut S,
    y: usize,
    label: &str,
    value: &str,
    val_col: u32,
    card_bg: u32,
    draw_div: bool,
    pal: &ThemePalette,
) {
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, y + 16, label, pal.text0, card_bg, 2);
    draw_right_aligned_str(
        surf,
        SCREEN_MARGIN_X + CONTENT_W - 28,
        y + 16,
        590,
        value,
        val_col,
        card_bg,
        2,
    );
    if draw_div {
        surf.fill_rect(SCREEN_MARGIN_X + 28, y + 66, CONTENT_W - 56, 1, pal.border_subtle);
    }
}

pub(super) fn draw_right_aligned_str<S: PixelSurface + ?Sized>(
    surf: &mut S,
    right_x: usize,
    y: usize,
    max_w: usize,
    s: &str,
    fg: u32,
    bg: u32,
    pref_scale: usize,
) {
    let mut sc = pref_scale;
    while sc > 1 && measure_str_px(s, sc) > max_w {
        sc -= 1;
    }
    let w = measure_str_px(s, sc);
    let draw_x = right_x.saturating_sub(w);
    draw_string_aa(surf, draw_x, y, s, fg, bg, sc);
}

pub(super) fn push_ascii_slice(buf: &mut [u8], pos: &mut usize, s: &str) {
    for &b in s.as_bytes() {
        if *pos < buf.len() {
            buf[*pos] = b;
            *pos += 1;
        }
    }
}

pub(super) fn format_text_with_cursor<'a>(val: &str, show_cursor: bool, max_chars: usize, buf: &'a mut [u8; 44]) -> &'a str {
    let mut len = 0usize;
    let take = val.len().min(max_chars).min(buf.len().saturating_sub(2));
    buf[..take].copy_from_slice(&val.as_bytes()[..take]);
    len += take;
    if show_cursor && len < buf.len() {
        buf[len] = b'_';
        len += 1;
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

pub(super) fn render_text_keyboard<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    render_keyboard_tray_backdrop(surf, pal);

    for (idx, &t) in targets.iter().enumerate() {
        let is_kbd = matches!(
            t.action,
            UiAction::TextKeyChar(_)
                | UiAction::TextKeyBackspace
                | UiAction::TextKeyClear
                | UiAction::TextKeyToggleSymbols
                | UiAction::TextKeyDone
        );
        if !is_kbd {
            continue;
        }
        let role = match t.action {
            UiAction::TextKeyDone => ButtonRole::Primary,
            _ => ButtonRole::Secondary,
        };
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            role,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
}


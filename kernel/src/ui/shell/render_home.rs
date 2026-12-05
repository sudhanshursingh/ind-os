//! Screen renderers for Home, App Launcher, Recents, Notes, Why Explorer, Notifications, and Quick Settings.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    app_slot_icon, find_launcher_body_target, find_target_by_action,
    find_target_by_action_and_label, find_target_in_y_range, format_count_label,
    format_day_2digits, month_short, render_brightness_slider_card, render_keyboard_tray_backdrop,
    render_notif_panel, render_receipts_panel, render_screen_title, truncate_ascii_preview,
    wireless_lifecycle_label, KBD_ROW4_Y,
};
use crate::ui::app_runtime::{AppLifecycleState, AppSlot, WhyEvent, MAX_APPS, MAX_WHY_EVENTS};
use crate::ui::calendar::{format_local_hm, CivilDate, MAX_CAL_EVENTS};
use crate::ui::clock::{format_date_and_tz, format_time_hhmm, DateTime, TimezoneId};
use crate::ui::components::{
    draw_brand_spectrum_bar, draw_elevated_card, draw_mono_string, draw_pill_badge,
    draw_pill_button, draw_status_state_card, draw_string_aa, draw_string_centered_aa,
    fill_rounded_rect, format_hex32_buf, ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::font::{draw_app_icon, draw_hero_digits_aa, draw_icon, measure_str_px, AppIconKind, IconKind};
use crate::ui::notifications::{AisSafetyMode, ShadeViewTab};
use crate::ui::settings_store::{PersistencePosture, SettingsCategory};
use crate::ui::tokens::{TextScale, ThemeId, ThemePalette, CONTENT_W, RADIUS_L, RADIUS_M, RADIUS_XL, SCREEN_MARGIN_X};

/// Home Screen (`Sprint 4`): Architectural Warm Ivory & Cobalt Consumer Shell.
pub(super) fn render_home_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    let tz: TimezoneId = ui.settings.timezone();
    let tz_off = tz.offset_sec();
    let is_24h = ui.settings.clock_24h();

    // 1. Editorial Hero Clock zone
    if let Some((idx, t_clk)) = find_target_by_action_and_label(targets, UiAction::OpenApp(AppSlot::Clock), "Open Clock") {
        let p_clk = cap == Some(idx);
        let f_clk = k_focus == Some(idx);
        let clk_bg = if p_clk { pal.accent_soft } else { pal.wallpaper_arc };
        draw_elevated_card(
            surf,
            t_clk.x as usize,
            t_clk.y as usize,
            t_clk.w as usize,
            t_clk.h as usize,
            RADIUS_XL,
            pal.wallpaper_arc,
            p_clk,
            f_clk,
            pal,
        );
        // Official brand-spectrum accent stripe along hero clock left edge
        draw_brand_spectrum_bar(surf, t_clk.x as usize + 22, t_clk.y as usize + 34, 8, 188);

        // Clean active consumer eyebrow caption (Timer / Stopwatch / Timezone)
        if ui.clock_app.timer.expired {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Timer Finished!", pal.alert, pal.on_accent, 2);
        } else if ui.clock_app.timer.running {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Timer Active", pal.saffron_soft, pal.saffron, 2);
        } else if ui.clock_app.stopwatch.running {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Stopwatch Running", pal.accent_soft, pal.cyan, 2);
        } else {
            draw_string_aa(surf, t_clk.x as usize + 52, t_clk.y as usize + 30, tz.label(), pal.cyan, clk_bg, 2);
        }

        if wall_src.is_valid_wall_clock() {
            let dt = DateTime::from_unix_sec(wall_epoch, tz_off);
            let mut clk_buf = [0u8; 12];
            let clk = format_time_hhmm(dt, is_24h, false, &mut clk_buf);
            let digits_w = draw_hero_digits_aa(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 80,
                114,
                64,
                16,
                18,
                clk,
                pal.text0,
                pal.cyan,
                Some(clk_bg),
            );
            if !is_24h {
                let ampm = if dt.hour < 12 { "AM" } else { "PM" };
                draw_pill_badge(
                    surf,
                    (t_clk.x as usize + 66 + digits_w).min(t_clk.x as usize + t_clk.w as usize - 96),
                    t_clk.y as usize + 96,
                    42,
                    ampm,
                    pal.accent_soft,
                    pal.cyan,
                    2,
                );
            }
            let mut date_buf = [0u8; 48];
            let date_str = format_date_and_tz(dt, tz, &mut date_buf);
            draw_string_aa(surf, t_clk.x as usize + 52, t_clk.y as usize + 206, date_str, pal.text1, clk_bg, 2);
        } else {
            let _ = draw_hero_digits_aa(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 80,
                114,
                64,
                16,
                18,
                "--:--",
                pal.text1,
                pal.warn,
                Some(clk_bg),
            );
            draw_string_aa(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 206,
                "Time unset  -  Tap to set clock",
                pal.warn,
                clk_bg,
                2,
            );
        }
    }

    // 2. Today Calendar Plaque (`targets[5]`)
    let plaque_date = if wall_src.is_valid_wall_clock() {
        CivilDate::from_utc_epoch(wall_epoch, tz_off)
    } else {
        ui.calendar.selected_date
    };
    let mut day_indices = [0usize; MAX_CAL_EVENTS];
    let today_ev_cnt = ui.calendar.events_for_date(plaque_date, tz_off, &mut day_indices);

    if let Some((idx, t_cal)) = find_target_by_action_and_label(targets, UiAction::OpenApp(AppSlot::Calendar), "Open Calendar Today") {
        let p_cal = cap == Some(idx);
        let f_cal = k_focus == Some(idx);
        let c_bg = if p_cal { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_cal.x as usize, t_cal.y as usize, t_cal.w as usize, t_cal.h as usize, RADIUS_XL, pal.base1, p_cal, f_cal, pal);
        draw_string_aa(surf, t_cal.x as usize + 28, t_cal.y as usize + 26, plaque_date.weekday_short(), pal.saffron, c_bg, 2);
        let mon_str = month_short(plaque_date.month);
        let mw = measure_str_px(mon_str, 2);
        draw_string_aa(surf, t_cal.x as usize + t_cal.w as usize - 28 - mw, t_cal.y as usize + 26, mon_str, pal.text1, c_bg, 2);

        let mut d_buf = [0u8; 4];
        let day_str = format_day_2digits(plaque_date.day, &mut d_buf);
        let _ = draw_hero_digits_aa(surf, t_cal.x as usize + 32, t_cal.y as usize + 76, 86, 46, 12, 12, day_str, pal.cyan, pal.saffron, Some(c_bg));

        let mut ev_buf = [0u8; 40];
        let (ev_lbl, pill_bg, pill_fg) = if today_ev_cnt == 0 {
            ("Free today", pal.surface_alt, pal.text1)
        } else if today_ev_cnt == 1 {
            ("1 event", pal.accent_soft, pal.accent)
        } else {
            (format_count_label("", today_ev_cnt, " events", &mut ev_buf), pal.accent_soft, pal.accent)
        };
        draw_pill_badge(surf, t_cal.x as usize + 24, t_cal.y as usize + 188, 42, ev_lbl, pill_bg, pill_fg, 2);
    }

    // 3. Today's Schedule / Up Next Card
    if let Some((idx, t_ag)) = find_target_by_action_and_label(targets, UiAction::OpenApp(AppSlot::Calendar), "Today's Schedule") {
        let p_ag = cap == Some(idx);
        let f_ag = k_focus == Some(idx);
        let ag_bg = if p_ag { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_ag.x as usize, t_ag.y as usize, t_ag.w as usize, t_ag.h as usize, RADIUS_L, pal.base1, p_ag, f_ag, pal);
        fill_rounded_rect(surf, t_ag.x as usize + 24, t_ag.y as usize + 28, 8, t_ag.h as usize - 56, 4, pal.accent);
        draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 26, "Today's Schedule", pal.text0, ag_bg, sc);
        draw_icon(surf, t_ag.x as usize + t_ag.w as usize - 56, t_ag.y as usize + 32, 26, IconKind::ChevronRight, pal.accent);

        if today_ev_cnt == 0 {
            draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 96, "Nothing scheduled today", pal.text1, ag_bg, 2);
            let total_ev = ui.calendar.active_count();
            if total_ev > 0 {
                let mut ub = [0u8; 40];
                let u_lbl = format_count_label("", total_ev, " event(s) in Calendar  -  Tap to view", &mut ub);
                draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 144, u_lbl, pal.accent, ag_bg, 2);
            } else {
                draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 144, "Tap to plan events or check upcoming dates in Calendar", pal.text1, ag_bg, 2);
            }
        } else {
            let show = today_ev_cnt.min(2);
            for i in 0..show {
                let ev = &ui.calendar.events[day_indices[i]];
                let ry = t_ag.y as usize + 84 + i * 74;
                let mut hm_buf = [0u8; 8];
                let hm = format_local_hm(ev.start_utc_sec, tz_off, &mut hm_buf);
                let bw = draw_pill_badge(surf, t_ag.x as usize + 50, ry, 44, hm, pal.accent_soft, pal.accent, 2);
                let mut tbuf = [0u8; 44];
                let title_pv = truncate_ascii_preview(ev.title_str(), 26, &mut tbuf);
                draw_string_aa(surf, t_ag.x as usize + 66 + bw, ry + 6, title_pv, pal.text0, ag_bg, 2);
                let loc = ev.location_str();
                if !loc.is_empty() {
                    let mut lbuf = [0u8; 44];
                    let loc_pv = truncate_ascii_preview(loc, 14, &mut lbuf);
                    let lw = measure_str_px(loc_pv, 2);
                    draw_string_aa(surf, t_ag.x as usize + t_ag.w as usize - 36 - lw, ry + 6, loc_pv, pal.text1, ag_bg, 2);
                }
            }
        }
    }

    // 4. Bento Dual Glance — Quick Note & Quick Controls
    if let Some((idx, w_note)) = find_target_by_action_and_label(targets, UiAction::OpenApp(AppSlot::Notes), "Quick Note") {
        let p_n = cap == Some(idx);
        let bg = if p_n { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_note.x as usize, w_note.y as usize, w_note.w as usize, w_note.h as usize, RADIUS_L, pal.base1, p_n, k_focus == Some(idx), pal);
        let nx = w_note.x as usize + 28;
        let ny = w_note.y as usize + 26;
        draw_app_icon(surf, nx, ny, 50, AppIconKind::Notes, pal);
        draw_string_aa(surf, nx + 66, ny + 8, "Notes", pal.text0, bg, sc);
        let doc = ui.runtime.notes.active();
        draw_string_aa(surf, nx, ny + 74, doc.title, pal.accent, bg, 2);
        let mut pbuf = [0u8; 44];
        let preview = if doc.text().is_empty() {
            "Tap to jot down a note"
        } else {
            truncate_ascii_preview(doc.text(), 24, &mut pbuf)
        };
        draw_string_aa(surf, nx, ny + 114, preview, pal.text1, bg, 2);
    }

    if let Some((idx, w_quick)) = find_target_by_action_and_label(targets, UiAction::OpenScreen(ShellScreen::QuickSettings), "Quick Controls") {
        let p_q = cap == Some(idx);
        let bg = if p_q { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_quick.x as usize, w_quick.y as usize, w_quick.w as usize, w_quick.h as usize, RADIUS_L, pal.base1, p_q, k_focus == Some(idx), pal);
        let qx = w_quick.x as usize + 28;
        let qy = w_quick.y as usize + 26;
        fill_rounded_rect(surf, qx, qy, 50, 50, 16, pal.accent_soft);
        draw_icon(surf, qx + 11, qy + 11, 28, IconKind::QuickSliders, pal.accent);
        draw_string_aa(surf, qx + 66, qy + 8, "Quick Controls", pal.text0, bg, sc);
        let line1 = if ui.notifications.ais_mode == AisSafetyMode::Killed {
            "AI Off  -  Tap to restore"
        } else if ui.notifications.dnd_enabled {
            "Do Not Disturb Active"
        } else if ui.settings.silent_mode() {
            "Silent Mode  -  Ring Off"
        } else {
            "Ring Policy & Controls Ready"
        };
        draw_string_aa(surf, qx, qy + 74, line1, pal.text1, bg, 2);
        let mut nbuf = [0u8; 40];
        let line2 = if ui.notifications.unread_visible_count() > 0 {
            format_count_label("", ui.notifications.unread_visible_count(), " unread alerts", &mut nbuf)
        } else {
            "Swipe down or tap Control Center"
        };
        draw_string_aa(surf, qx, qy + 114, line2, pal.accent, bg, 2);
    }

    // 5. Universal App Search Capsule
    if let Some((idx, t_srch)) = find_target_by_action(targets, UiAction::LauncherOpenSearch) {
        let p_s = cap == Some(idx);
        let bg = if p_s { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_srch.x as usize, t_srch.y as usize, t_srch.w as usize, t_srch.h as usize, 32, pal.base1, p_s, k_focus == Some(idx), pal);
        fill_rounded_rect(surf, t_srch.x as usize + 22, t_srch.y as usize + 22, 60, 60, 30, pal.accent_soft);
        draw_icon(surf, t_srch.x as usize + 36, t_srch.y as usize + 36, 32, IconKind::Search, pal.accent);
        draw_string_aa(surf, t_srch.x as usize + 102, t_srch.y as usize + 36, "Search apps, notes & settings...", pal.text1, bg, 2);
        draw_pill_badge(surf, t_srch.x as usize + t_srch.w as usize - 168, t_srch.y as usize + 30, 44, "Apps", pal.surface_alt, pal.accent, 2);
    }

    // 6. Pinned Everyday Essentials
    draw_string_aa(surf, SCREEN_MARGIN_X + 6, 1044, "Pinned Apps", pal.text1, pal.base0, 2);
    surf.fill_rect(SCREEN_MARGIN_X + 6, 1082, CONTENT_W - 12, 1, pal.border_subtle);

    let pinned_icons = [
        (AppIconKind::Notes, "Notes", UiAction::OpenApp(AppSlot::Notes)),
        (AppIconKind::Notifications, "Notifications", UiAction::OpenScreen(ShellScreen::Notifications)),
        (AppIconKind::Contacts, "Contacts", UiAction::OpenApp(AppSlot::Contacts)),
        (AppIconKind::Settings, "Settings", UiAction::OpenScreen(ShellScreen::Settings)),
    ];
    for (slot, &(ic, lbl, act)) in pinned_icons.iter().enumerate() {
        let Some((idx, t)) = find_target_by_action_and_label(targets, act, lbl) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        if pressed || focused {
            fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_L, pal.accent_soft);
        }
        let icon_x = t.x as usize + (t.w as usize - 128) / 2;
        let icon_y = t.y as usize + 18;
        draw_app_icon(surf, icon_x, icon_y, 128, ic, pal);
        if slot == 1 {
            let unread = ui.notifications.unread_visible_count();
            if unread > 0 {
                let mut nb = [0u8; 40];
                let badge = format_count_label("", unread, "", &mut nb);
                draw_pill_badge(surf, icon_x + 92, icon_y - 4, 36, badge, pal.saffron, pal.on_accent, 2);
            }
        }
        draw_string_centered_aa(surf, t.x as usize, icon_y + 140, t.w as usize, 48, lbl, pal.text0, if pressed { pal.accent_soft } else { pal.base0 }, 2);
    }

    // 7. Personalization Swatch & Recent Tasks Row
    if let Some((idx, w_theme)) = find_target_by_action(targets, UiAction::CycleTheme) {
        let p_t = cap == Some(idx);
        let bg = if p_t { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_theme.x as usize, w_theme.y as usize, w_theme.w as usize, w_theme.h as usize, RADIUS_L, pal.base1, p_t, k_focus == Some(idx), pal);
        let tx = w_theme.x as usize + 28;
        let ty = w_theme.y as usize + 26;
        fill_rounded_rect(surf, tx, ty, 32, 32, 16, pal.cyan);
        fill_rounded_rect(surf, tx + 22, ty, 32, 32, 16, pal.accent);
        fill_rounded_rect(surf, tx + 44, ty, 32, 32, 16, pal.saffron);
        draw_string_aa(surf, tx, ty + 48, "Appearance", pal.text0, bg, sc);
        draw_string_aa(surf, tx, ty + 96, ui.theme().label(), pal.cyan, bg, 2);
    }

    if let Some((idx, w_rec)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Recents)) {
        let p_r = cap == Some(idx);
        let bg = if p_r { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_rec.x as usize, w_rec.y as usize, w_rec.w as usize, w_rec.h as usize, RADIUS_L, pal.base1, p_r, k_focus == Some(idx), pal);
        let rx = w_rec.x as usize + 28;
        let ry = w_rec.y as usize + 26;
        draw_app_icon(surf, rx, ry, 42, AppIconKind::Recents, pal);
        let rcnt = ui.runtime.recents_count();
        let mut rbuf = [0u8; 40];
        let rsub = if rcnt == 0 {
            "No open background apps"
        } else if rcnt == 1 {
            "1 open app  -  Tap to switch"
        } else {
            format_count_label("", rcnt, " open apps  -  Switch", &mut rbuf)
        };
        draw_string_aa(surf, rx, ry + 54, "Recent Apps", pal.text0, bg, sc);
        draw_string_aa(surf, rx, ry + 102, rsub, pal.text1, bg, 2);
    }

    // 8. Quiet Privacy & Storage Overview Strip
    if let Some((idx, w_priv)) = find_target_by_action_and_label(targets, UiAction::OpenScreen(ShellScreen::Settings), "Privacy & System") {
        let p_p = cap == Some(idx);
        let bg = if p_p { pal.accent_soft } else { pal.surface_alt };
        draw_elevated_card(
            surf,
            w_priv.x as usize,
            w_priv.y as usize,
            w_priv.w as usize,
            w_priv.h as usize,
            RADIUS_L,
            pal.surface_alt,
            p_p,
            k_focus == Some(idx),
            pal,
        );
        fill_rounded_rect(surf, w_priv.x as usize + 24, w_priv.y as usize + 36, 68, 68, 22, pal.base1);
        draw_icon(surf, w_priv.x as usize + 38, w_priv.y as usize + 50, 40, IconKind::Shield, pal.cyan);
        let p_title = if ui.notifications.ais_mode == AisSafetyMode::Killed {
            "AI Safety Switch Engaged"
        } else {
            "On-Device Privacy Active"
        };
        let p_sub = match ui.settings.persistence_posture() {
            PersistencePosture::IndFsPersistent => "Settings & events saved to IndFS storage",
            PersistencePosture::RamOnlyGuarded => "Running in session memory  -  Manage privacy",
        };
        draw_string_aa(surf, w_priv.x as usize + 114, w_priv.y as usize + 30, p_title, pal.text0, bg, 2);
        draw_string_aa(surf, w_priv.x as usize + 114, w_priv.y as usize + 74, p_sub, pal.text1, bg, 2);
        draw_icon(surf, w_priv.x as usize + w_priv.w as usize - 54, w_priv.y as usize + 56, 26, IconKind::ChevronRight, pal.text1);
    }

    // Subtle gesture hint strip gently bridging Home cards to floating Dock
    draw_string_centered_aa(surf, 140, 1906, 800, 36, "Swipe bottom for Home  -  Hold for Recents", pal.text1, pal.base0, 2);

    // 9. Floating Consumer Dock Capsule (pure consumer apps + Launcher)
    draw_elevated_card(surf, 36, 1968, 1008, 244, 40, pal.base1, false, false, pal);
    let dock_icons = [
        (AppIconKind::Calendar, "Calendar", UiAction::OpenApp(AppSlot::Calendar)),
        (AppIconKind::Clock, "Clock", UiAction::OpenApp(AppSlot::Clock)),
        (AppIconKind::Calculator, "Calculator", UiAction::OpenApp(AppSlot::Calculator)),
        (AppIconKind::AllApps, "All Apps", UiAction::OpenScreen(ShellScreen::AppLauncher)),
    ];
    for &(ic, lbl, act) in dock_icons.iter() {
        let Some((idx, t)) = find_target_by_action_and_label(targets, act, lbl) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        if pressed || focused {
            fill_rounded_rect(surf, t.x as usize + 10, t.y as usize + 8, t.w as usize - 20, t.h as usize - 16, RADIUS_L, pal.accent_soft);
        }
        let icon_x = t.x as usize + (t.w as usize - 108) / 2;
        let icon_y = t.y as usize + 18;
        draw_app_icon(surf, icon_x, icon_y, 108, ic, pal);
        draw_string_centered_aa(surf, t.x as usize, icon_y + 120, t.w as usize, 42, lbl, pal.text0, if pressed { pal.accent_soft } else { pal.base1 }, 2);
    }

    // Only surface brief status pill below dock when an urgent system notice is active
    if ui.status_banner != "Welcome to Ind OS"
        && ui.status_banner != "Home"
        && ui.status_banner != "Ind OS"
        && (ui.status_banner.contains("blocked")
            || ui.status_banner.contains("Timer")
            || ui.status_banner.contains("reminder"))
    {
        draw_pill_badge(surf, 240, 2236, 44, ui.status_banner, pal.saffron_soft, pal.saffron, 2);
    }
}

fn render_launcher_tile<S: PixelSurface + ?Sized>(
    surf: &mut S,
    entry: &LauncherAppEntry,
    t: UiTarget,
    pressed: bool,
    focused: bool,
    bg_parent: u32,
    icon_sz: usize,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    if pressed || focused {
        fill_rounded_rect(surf, t.x as usize + 6, t.y as usize + 6, t.w as usize - 12, t.h as usize - 12, RADIUS_L, pal.accent_soft);
    }
    let ix = t.x as usize + (t.w as usize).saturating_sub(icon_sz) / 2;
    let iy = t.y as usize + 16;
    draw_app_icon(surf, ix, iy, icon_sz, entry.icon, pal);
    if entry.icon == AppIconKind::Notifications {
        let unread = ui.notifications.unread_visible_count();
        if unread > 0 {
            let mut nb = [0u8; 40];
            let badge = format_count_label("", unread, "", &mut nb);
            draw_pill_badge(surf, ix + icon_sz.saturating_sub(34), iy.saturating_sub(4), 34, badge, pal.saffron, pal.on_accent, 2);
        }
    } else if entry.icon == AppIconKind::Recents {
        let rcnt = ui.runtime.recents_count();
        if rcnt > 0 {
            let mut rb = [0u8; 40];
            let badge = format_count_label("", rcnt, "", &mut rb);
            draw_pill_badge(surf, ix + icon_sz.saturating_sub(34), iy.saturating_sub(4), 34, badge, pal.accent, pal.on_accent, 2);
        }
    }
    draw_string_centered_aa(
        surf,
        t.x as usize,
        iy + icon_sz + 14,
        t.w as usize,
        44,
        t.label,
        pal.text0,
        if pressed { pal.accent_soft } else { bg_parent },
        2,
    );
}

pub(super) fn render_app_launcher<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
    let m_cnt = filter_launcher_catalog(
        ui.launcher_category,
        ui.launcher_query_str(),
        &mut matched,
    );
    let mut sub_buf = [0u8; 40];
    let sub = if ui.launcher_query_len > 0 || ui.launcher_category != LauncherCategory::All {
        format_count_label("", m_cnt, " matching items", &mut sub_buf)
    } else {
        "Everyday apps, system & utilities"
    };
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

    // Top-right Recents shortcut button (`targets[4]`)
    if let Some((idx, rec_b)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Recents)) {
        if rec_b.y < 200 {
            let mut rbuf = [0u8; 40];
            let rlbl = format_count_label("Recents (", ui.runtime.recents_count(), ")", &mut rbuf);
            draw_pill_button(
                surf, rec_b.x as usize, rec_b.y as usize, rec_b.w as usize, rec_b.h as usize, RADIUS_M,
                rlbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // Search Capsule Bar (`LauncherToggleSearch`)
    if let Some((idx, s_bar)) = find_target_by_action(targets, UiAction::LauncherToggleSearch) {
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx) || ui.launcher_search_open;
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, s_bar.x as usize, s_bar.y as usize, s_bar.w as usize, s_bar.h as usize, 30, pal.base1, pressed, focused, pal);
        draw_icon(surf, s_bar.x as usize + 28, s_bar.y as usize + 34, 32, IconKind::Search, pal.accent);
        if ui.launcher_query_len == 0 {
            let hint = if ui.launcher_search_open {
                "Type below to filter apps..."
            } else {
                "Search apps by name..."
            };
            draw_string_aa(surf, s_bar.x as usize + 82, s_bar.y as usize + 34, hint, pal.text1, bg, 2);
        } else {
            draw_string_aa(surf, s_bar.x as usize + 82, s_bar.y as usize + 28, ui.launcher_query_str(), pal.text0, bg, sc);
        }
    }
    if ui.launcher_query_len > 0 {
        for (idx, &t) in targets.iter().enumerate() {
            if t.action == UiAction::LauncherSearchClear && t.y < 300 {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    "Clear", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
                break;
            }
        }
    }

    // Category filter bar
    for &cat in LauncherCategory::ALL.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::LauncherSetCategory(cat)) {
            let active = ui.launcher_category == cat;
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 24,
                cat.label(), if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    let default_sectioned = ui.launcher_category == LauncherCategory::All
        && ui.launcher_query_len == 0
        && !ui.launcher_search_open;

    if default_sectioned {
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 456, "Everyday", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 492, CONTENT_W - 12, 1, pal.border_subtle);
        for e in &LAUNCHER_CATALOG[..5] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.base0, 132, ui, pal);
            }
        }

        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 780, "System & Intelligence", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 816, CONTENT_W - 12, 1, pal.border_subtle);
        for e in &LAUNCHER_CATALOG[5..11] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.base0, 122, ui, pal);
            }
        }

        // Elevated container setting Device Utilities cleanly apart from daily apps
        draw_elevated_card(surf, SCREEN_MARGIN_X, 1348, CONTENT_W, 340, RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 24, 1374, "Device Utilities", pal.cyan, pal.surface_alt, 2);
        for e in &LAUNCHER_CATALOG[11..14] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.surface_alt, 114, ui, pal);
            }
        }

        // Lower Quick Switch & Control Center Jump Cards (`y = 1768..1924`)
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 1720, "Quick Access", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 1752, CONTENT_W - 12, 1, pal.border_subtle);
        if let Some((idx, sw)) = targets.iter().enumerate().find(|(_, t)| t.label == "Switch Apps") {
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, sw.x as usize, sw.y as usize, sw.w as usize, sw.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, sw.x as usize + 22, sw.y as usize + 38, 64, AppIconKind::Recents, pal);
            let mut rb = [0u8; 40];
            let r_sub = if ui.runtime.recents_count() == 0 {
                "No open tasks"
            } else {
                format_count_label("", ui.runtime.recents_count(), " running apps", &mut rb)
            };
            draw_string_aa(surf, sw.x as usize + 106, sw.y as usize + 40, "Recent Apps", pal.text0, bg, sc);
            draw_string_aa(surf, sw.x as usize + 106, sw.y as usize + 90, r_sub, pal.text1, bg, 2);
        }
        if let Some((idx, cc)) = targets.iter().enumerate().find(|(_, t)| t.label == "Control Center") {
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, cc.x as usize, cc.y as usize, cc.w as usize, cc.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, cc.x as usize + 22, cc.y as usize + 38, 64, AppIconKind::QuickSettings, pal);
            let cc_sub = if ui.notifications.dnd_enabled {
                "DND On  -  Theme & Sound"
            } else if ui.settings.silent_mode() {
                "Silent  -  Theme & Alerts"
            } else {
                "Sound, Theme & AIS"
            };
            draw_string_aa(surf, cc.x as usize + 106, cc.y as usize + 40, "Control Center", pal.text0, bg, sc);
            draw_string_aa(surf, cc.x as usize + 106, cc.y as usize + 90, cc_sub, pal.text1, bg, 2);
        }

        // Calm footer summary card (`y = 1968..2108`, balances bottom canvas cleanly)
        draw_elevated_card(surf, SCREEN_MARGIN_X, 1968, CONTENT_W, 136, RADIUS_L, pal.wallpaper_arc, false, false, pal);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 20, 1994, CONTENT_W - 40, 40, "Sandboxed & offline-first  -  Zero hidden background services", pal.text0, pal.wallpaper_arc, 2);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 20, 2042, CONTENT_W - 40, 36, "Swipe up from bottom for Home  |  Hold for Recents", pal.text1, pal.wallpaper_arc, 2);
    } else if m_cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 468, CONTENT_W, 320, RADIUS_L, pal.base1, false, false, pal);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 24, 518, CONTENT_W - 48, 48, "No matching applications", pal.text0, pal.base1, sc);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 24, 576, CONTENT_W - 48, 40, "Try another keyword or clear your search filter", pal.text1, pal.base1, 2);
        if let Some((idx, clr)) = find_target_in_y_range(targets, UiAction::LauncherSearchClear, 500, 1000) {
            draw_pill_button(
                surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, RADIUS_M,
                clr.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    } else {
        let max_vis = if ui.launcher_search_open { 6 } else { 11 };
        let show = m_cnt.min(max_vis);
        for i in 0..show {
            let e = &LAUNCHER_CATALOG[matched[i]];
            let Some((idx, card)) = find_launcher_body_target(targets, e.action) else {
                continue;
            };
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, card.x as usize + 22, card.y as usize + 20, 76, e.icon, pal);
            draw_string_aa(surf, card.x as usize + 122, card.y as usize + 22, e.title, pal.text0, bg, sc);
            draw_string_aa(surf, card.x as usize + 122, card.y as usize + 68, e.subtitle, pal.text1, bg, 2);
            let badge_w = measure_str_px(e.category.label(), 2) + 32;
            draw_pill_badge(
                surf,
                (card.x as usize + card.w as usize).saturating_sub(badge_w + 68),
                card.y as usize + 36,
                40,
                e.category.label(),
                pal.surface_alt,
                pal.text1,
                2,
            );
            draw_icon(surf, card.x as usize + card.w as usize - 54, card.y as usize + 44, 26, IconKind::ChevronRight, pal.accent);
        }
    }

    // Touch QWERTY keyboard tray when search open
    if ui.launcher_search_open {
        render_keyboard_tray_backdrop(surf, pal);
        for (idx, &t) in targets.iter().enumerate() {
            let is_kbd = matches!(
                t.action,
                UiAction::LauncherSearchChar(_) | UiAction::LauncherSearchBackspace
            ) || (t.y >= KBD_ROW4_Y && matches!(t.action, UiAction::LauncherSearchClear | UiAction::LauncherToggleSearch));
            if !is_kbd {
                continue;
            }
            let role = match t.action {
                UiAction::LauncherToggleSearch => ButtonRole::Primary,
                UiAction::LauncherSearchClear | UiAction::LauncherSearchBackspace => ButtonRole::Secondary,
                _ => ButtonRole::Secondary,
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 18,
                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }
}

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

    // Empty state cleanly shifted below `y = 228` buttons
    let mut slots = [AppSlot::Notes; MAX_APPS];
    let cnt = ui.runtime.collect_recents(&mut slots).min(4);
    if cnt == 0 {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            324,
            CONTENT_W,
            236,
            UiConditionKind::Empty,
            "No open apps right now",
            "Open Calendar, Clock, Notes or Calculator to switch tasks",
            Some("All closed tasks stay cleared from Recents"),
            sc,
            pal,
        );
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

    // Document Workspace Card (`y = 300..680`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 380, RADIUS_L, pal.base1, false, false, pal);
    let mut crc_buf = [0u8; 10];
    let crc_hex = format_hex32_buf(doc.current_crc32c() as u64, &mut crc_buf);
    let status_lbl = if ui.runtime.notes.dirty {
        "Unsaved edits (RAM)"
    } else if doc.verify_crc() {
        "CRC32C Verified"
    } else {
        "CRC32C Mismatch"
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
    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 326, 44, status_lbl, st_bg, st_fg, 2);
    draw_mono_string(surf, 600, 336, "CRC32C:", pal.text1, 2);
    draw_mono_string(surf, 760, 336, crc_hex, pal.accent, 2);

    let txt = doc.text();
    if txt.is_empty() {
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 430, "Tap key chips below to compose...", pal.text1, pal.base1, sc);
    } else {
        let bytes = txt.as_bytes();
        let line_cap = 38usize;
        for row in 0..3 {
            let start = row * line_cap;
            if start >= bytes.len() {
                break;
            }
            let end = (start + line_cap).min(bytes.len());
            if let Ok(seg) = core::str::from_utf8(&bytes[start..end]) {
                draw_string_aa(surf, SCREEN_MARGIN_X + 32, 412 + row * 56, seg, pal.text0, pal.base1, sc);
            }
        }
    }
    let mut len_buf = [0u8; 40];
    let len_lbl = format_count_label("Bytes: ", doc.len, "/128 (Preserved across backgrounding)", &mut len_buf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 620, len_lbl, pal.text1, pal.base1, 2);

    // Tactile composer chips (`targets[7..=12]`)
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
                    t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            UiAction::SimulateAppFault(_) => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            _ => {}
        }
    }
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
        draw_elevated_card(surf, SCREEN_MARGIN_X, 320, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 376, "No matching causal events", pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 436, "OS boot guards, consents & lifecycle transitions appear here", pal.text1, pal.base1, 2);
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
}

pub(super) fn render_notifications_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(ui.status_banner), ui, pal);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, dnd)) = find_target_by_action(targets, UiAction::ToggleDnd) {
        let lbl = if ui.notifications.dnd_enabled { "DND: Enabled" } else { "DND: Off" };
        draw_pill_button(
            surf, dnd.x as usize, dnd.y as usize, dnd.w as usize, dnd.h as usize, RADIUS_M,
            lbl, if ui.notifications.dnd_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, rbt)) = find_target_by_action(targets, UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts)) {
        let mut rbuf = [0u8; 40];
        let lbl = format_count_label("Receipts (", ui.notifications.active_receipt_count(), ")", &mut rbuf);
        draw_pill_button(
            surf, rbt.x as usize, rbt.y as usize, rbt.w as usize, rbt.h as usize, RADIUS_M,
            lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    render_notif_panel(surf, ui, targets, 304, pal);
}

pub(super) fn render_quick_settings<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    // Centered grab handle pill
    fill_rounded_rect(surf, 500, 82, 80, 10, 5, pal.border_subtle);
    let title = if ui.shade_expanded {
        "Control Center"
    } else {
        ui.screen.title(ui.locale())
    };
    render_screen_title(surf, title, Some(ui.status_banner), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, l_btn)) = find_target_by_action(targets, UiAction::LockDevice) {
        draw_pill_button(
            surf,
            l_btn.x as usize,
            l_btn.y as usize,
            l_btn.w as usize,
            l_btn.h as usize,
            RADIUS_M,
            l_btn.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    if let Some((idx, p_btn)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::PowerOptions)) {
        draw_pill_button(
            surf,
            p_btn.x as usize,
            p_btn.y as usize,
            p_btn.w as usize,
            p_btn.h as usize,
            RADIUS_M,
            p_btn.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    if let Some((idx, exp_btn)) = find_target_by_action(targets, UiAction::SetShadeExpanded(!ui.shade_expanded)) {
        draw_pill_button(
            surf,
            exp_btn.x as usize,
            exp_btn.y as usize,
            exp_btn.w as usize,
            exp_btn.h as usize,
            RADIUS_M,
            exp_btn.label,
            if ui.shade_expanded { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    // Segmented Top Shade Tabs (`Controls | Notifications | Receipts`)
    let mut nbuf = [0u8; 40];
    let mut rbuf = [0u8; 40];
    let notif_lbl = format_count_label("Notices (", ui.notifications.visible_count(), ")", &mut nbuf);
    let rcpt_lbl = format_count_label("Receipts (", ui.notifications.active_receipt_count(), ")", &mut rbuf);
    let seg_tabs = [
        (ShadeViewTab::QuickControls, "Controls"),
        (ShadeViewTab::Notifications, notif_lbl),
        (ShadeViewTab::ConsentReceipts, rcpt_lbl),
    ];
    for &(tab, lbl) in seg_tabs.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetShadeTab(tab)) {
            let active = ui.notifications.active_tab == tab;
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    match ui.notifications.active_tab {
        ShadeViewTab::Notifications => {
            render_notif_panel(surf, ui, targets, 324, pal);
            return;
        }
        ShadeViewTab::ConsentReceipts => {
            render_receipts_panel(surf, ui, targets, 324, pal);
            return;
        }
        ShadeViewTab::QuickControls => {}
    }

    // Consumer 3x2 Control Grid (`Wi-Fi | Bluetooth`, `Silent | DND`, `Theme | Text Size`)
    let wifi_act = UiAction::OpenSettingsCategory(SettingsCategory::Network);
    let bt_act = UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth);
    let silent = ui.settings.silent_mode();
    let wifi_init = ui.wifi_hw_initializing || snap.wifi_hw_initializing;
    let bt_init = ui.bt_hw_initializing || snap.bt_hw_initializing;
    let mut wbuf = [0u8; 40];
    let wifi_sub = wireless_lifecycle_label(
        ui.wifi_hw_ready,
        wifi_init,
        ui.wifi.desired_enabled,
        ui.wifi.phase.label(),
        snap.wifi_stage_detail,
        ui.wifi.active_profile_count(),
        " saved",
        &mut wbuf,
    );
    let mut bbuf = [0u8; 40];
    let bt_sub = wireless_lifecycle_label(
        ui.bt_hw_ready,
        bt_init,
        ui.bluetooth.desired_enabled,
        ui.bluetooth.phase.label(),
        snap.bt_stage_detail,
        ui.bluetooth.paired_count(),
        " paired",
        &mut bbuf,
    );
    let tiles = [
        (wifi_act, "Wi-Fi", wifi_sub, IconKind::Wifi, ui.wifi.desired_enabled || wifi_init || ui.wifi_hw_ready, false),
        (bt_act, "Bluetooth", bt_sub, IconKind::Bluetooth, ui.bluetooth.desired_enabled || bt_init || ui.bt_hw_ready, false),
        (
            UiAction::ToggleSilentMode,
            "Silent Mode",
            if silent { "Silent On" } else { "Ring Policy" },
            IconKind::VolumeSound,
            silent,
            false,
        ),
        (
            UiAction::ToggleDnd,
            "Do Not Disturb",
            if ui.notifications.dnd_enabled { "DND Active" } else { "All Alerts" },
            IconKind::Bell,
            ui.notifications.dnd_enabled,
            false,
        ),
        (
            UiAction::CycleTheme,
            "Theme",
            ui.theme().short_label(),
            IconKind::ThemeSunMoon,
            ui.theme() != ThemeId::MidnightZero,
            false,
        ),
        (
            UiAction::CycleTextScale,
            "Text Size",
            ui.text_scale().short_label(),
            IconKind::DisplayBars,
            ui.text_scale() != TextScale::Standard,
            false,
        ),
    ];
    for &(act, lbl, val, ic, is_active, is_unavailable) in tiles.iter() {
        let Some((idx, t)) = find_target_by_action(targets, act) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        let bg = if pressed {
            pal.accent_soft
        } else if is_unavailable {
            pal.surface_alt
        } else if is_active {
            pal.accent
        } else {
            pal.base1
        };
        let fg = if pressed {
            pal.accent
        } else if is_unavailable {
            pal.disabled_fg
        } else if is_active {
            pal.on_accent
        } else {
            pal.text0
        };
        let sub_fg = if pressed {
            pal.text1
        } else if is_unavailable {
            pal.disabled_fg
        } else if is_active {
            pal.on_accent_sub
        } else {
            pal.text1
        };
        draw_elevated_card(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_L,
            bg,
            pressed,
            focused,
            pal,
        );
        let (badge_bg, badge_fg) = if is_unavailable {
            (pal.disabled_bg, fg)
        } else if is_active && !pressed {
            (pal.accent_soft, pal.border_focus)
        } else {
            (pal.surface_alt, fg)
        };
        fill_rounded_rect(surf, t.x as usize + 22, t.y as usize + 34, 68, 68, 22, badge_bg);
        draw_icon(surf, t.x as usize + 36, t.y as usize + 48, 40, ic, badge_fg);
        draw_string_aa(surf, t.x as usize + 108, t.y as usize + 32, lbl, fg, bg, sc);
        draw_string_aa(surf, t.x as usize + 108, t.y as usize + 82, val, sub_fg, bg, 2);
    }

    // AIS Policy Banner (`CycleAisMode`) + 1-Tap Kill Switch (`ToggleAisKillSwitch`)
    let ais = ui.notifications.ais_mode;
    if let Some((idx, p_card)) = find_target_by_action(targets, UiAction::CycleAisMode) {
        let pressed = cap == Some(idx);
        let card_bg = if ais == AisSafetyMode::Killed { pal.alert } else { pal.base1 };
        let fg = if ais == AisSafetyMode::Killed && !pressed { pal.on_accent } else { pal.text0 };
        let sub = if ais == AisSafetyMode::Killed && !pressed { pal.on_accent } else { pal.text1 };
        draw_elevated_card(
            surf, p_card.x as usize, p_card.y as usize, p_card.w as usize, p_card.h as usize,
            RADIUS_L, card_bg, pressed, k_focus == Some(idx), pal,
        );
        fill_rounded_rect(surf, p_card.x as usize + 24, p_card.y as usize + 42, 68, 68, 22, pal.surface_alt);
        draw_icon(surf, p_card.x as usize + 38, p_card.y as usize + 56, 40, IconKind::Shield, pal.accent);
        draw_string_aa(surf, p_card.x as usize + 112, p_card.y as usize + 34, "AIS Safety Policy", fg, card_bg, sc);
        draw_string_aa(surf, p_card.x as usize + 112, p_card.y as usize + 88, ais.label(), sub, card_bg, 2);
    }
    if let Some((idx, k_btn)) = find_target_by_action(targets, UiAction::ToggleAisKillSwitch) {
        let lbl = if ais == AisSafetyMode::Killed { "Restore AIS" } else { "Kill Switch" };
        let role = if ais == AisSafetyMode::Killed { ButtonRole::Primary } else { ButtonRole::Destructive };
        draw_pill_button(
            surf, k_btn.x as usize, k_btn.y as usize, k_btn.w as usize, k_btn.h as usize,
            RADIUS_L, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    if ui.shade_expanded {
        // Expanded Control Center: Brightness Slider + Volume Stepper + Honest Vibrate + Footer
        render_brightness_slider_card(surf, ui, snap, targets, 956, false, pal);

        // Volume Control Card (`Vol -`, `Media Volume`, `Vol +`)
        let vol_card_y = 1152usize;
        draw_elevated_card(surf, SCREEN_MARGIN_X, vol_card_y, 668, 156, RADIUS_L, pal.base1, false, false, pal);
        if let Some((idx, vm)) = find_target_by_action(targets, UiAction::StepVolume(-10)) {
            draw_pill_button(
                surf, vm.x as usize + 12, vm.y as usize + 24, vm.w as usize - 24, vm.h as usize - 48, RADIUS_M,
                "-", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        let mut vbuf = [0u8; 40];
        let v_pct = if ui.settings.silent_mode() { 0 } else { ui.settings.volume_percent() as usize };
        let v_lbl = format_count_label("Volume: ", v_pct, "%", &mut vbuf);
        draw_icon(surf, SCREEN_MARGIN_X + 150, vol_card_y + 24, 34, IconKind::VolumeSound, if ui.settings.silent_mode() { pal.disabled_fg } else { pal.cyan });
        draw_string_aa(surf, SCREEN_MARGIN_X + 196, vol_card_y + 26, v_lbl, pal.text0, pal.base1, sc);
        fill_rounded_rect(surf, SCREEN_MARGIN_X + 150, vol_card_y + 78, 368, 22, 11, pal.surface_alt);
        if v_pct > 0 {
            let vw = (368usize * v_pct / 100).max(22);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 150, vol_card_y + 78, vw, 22, 11, pal.cyan);
        }
        draw_string_aa(surf, SCREEN_MARGIN_X + 150, vol_card_y + 114, if ui.audio_hw_ready { "SM7150 Audio Active" } else if ui.haptics_hw_ready { "Volume policy (PM6150L haptic OK)" } else { "WCD937x codec pending" }, pal.text1, pal.base1, 2);
        if let Some((idx, vp)) = find_target_by_action(targets, UiAction::StepVolume(10)) {
            draw_pill_button(
                surf, vp.x as usize + 12, vp.y as usize + 24, vp.w as usize - 24, vp.h as usize - 48, RADIUS_M,
                "+", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        // Vibrate / Haptics Tile (PM6150L SPMI when ready, honest fallback when unprobed)
        if let Some((idx, vib)) = targets.iter().enumerate().find(|(_, t)| t.label == "Vibrate" && t.y >= 1100) {
            let pressed = cap == Some(idx);
            let focused = k_focus == Some(idx);
            if ui.haptics_hw_ready {
                let is_vib = ui.settings.sound_mode() == crate::ui::settings_store::SoundMode::VibrateOnly;
                let bg = if pressed {
                    pal.accent_soft
                } else if is_vib {
                    pal.accent
                } else {
                    pal.base1
                };
                let fg = if pressed {
                    pal.accent
                } else if is_vib {
                    pal.on_accent
                } else {
                    pal.text0
                };
                let sub = if is_vib { "Active (PM6150L)" } else { "PM6150L Ready" };
                draw_elevated_card(
                    surf, vib.x as usize, vib.y as usize, vib.w as usize, vib.h as usize, RADIUS_L,
                    bg, pressed, focused, pal,
                );
                draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 34, "Vibrate", fg, bg, sc);
                draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 84, sub, fg, bg, 2);
            } else {
                let bg = if pressed { pal.accent_soft } else { pal.surface_alt };
                draw_elevated_card(
                    surf, vib.x as usize, vib.y as usize, vib.w as usize, vib.h as usize, RADIUS_L,
                    bg, pressed, focused, pal,
                );
                draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 34, "Vibrate", pal.disabled_fg, bg, sc);
                draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 84, "No Haptics Driver", pal.disabled_fg, bg, 2);
            }
        }

        // Clean Footer (`Notifications` + `All Settings`)
        if let Some((idx, n_btn)) = targets.iter().enumerate().find(|(_, t)| t.label == "Notifications" && t.y >= 1300) {
            draw_pill_button(
                surf, n_btn.x as usize, n_btn.y as usize, n_btn.w as usize, n_btn.h as usize, RADIUS_M,
                "Notifications", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        if let Some((idx, set)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
            draw_pill_button(
                surf, set.x as usize, set.y as usize, set.w as usize, set.h as usize, RADIUS_M,
                set.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        // Direct Power Actions (`Restart` + `Power Off`)
        if let Some((idx, rb)) = find_target_by_action(targets, UiAction::RestartDevice) {
            draw_pill_button(
                surf, rb.x as usize, rb.y as usize, rb.w as usize, rb.h as usize, RADIUS_M,
                rb.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        if let Some((idx, po)) = find_target_by_action(targets, UiAction::ShutdownDevice) {
            draw_pill_button(
                surf, po.x as usize, po.y as usize, po.w as usize, po.h as usize, RADIUS_M,
                po.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        fill_rounded_rect(surf, 480, 1572, 120, 10, 5, pal.border_focus);
        draw_string_centered_aa(surf, 120, 1596, 840, 36, "Swipe up to collapse Control Center", pal.text1, pal.base0, 2);
    } else {
        // Compact shade brightness strip + full-control expander
        render_brightness_slider_card(surf, ui, snap, targets, 956, true, pal);
        if let Some((idx, full_btn)) = targets.iter().enumerate().find(|(_, t)| t.label == "Full Controls") {
            draw_pill_button(
                surf, full_btn.x as usize, full_btn.y as usize, full_btn.w as usize, full_btn.h as usize, RADIUS_M,
                full_btn.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        if let Some((idx, set)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
            draw_pill_button(
                surf, set.x as usize, set.y as usize, set.w as usize, set.h as usize, RADIUS_M,
                set.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        fill_rounded_rect(surf, 480, 1218, 120, 10, 5, pal.border_focus);
        draw_string_centered_aa(surf, 100, 1242, 880, 36, "Swipe down for full controls  |  Swipe up to dismiss", pal.text1, pal.base0, 2);
    }
}


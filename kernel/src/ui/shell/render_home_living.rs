#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    find_target_by_action, find_target_by_action_and_label, format_count_label,
    render_brightness_slider_card, render_keyboard_tray_backdrop, render_notif_panel,
    render_receipts_panel, render_screen_title, render_viewport_footer, KBD_ROW4_Y,
};
use crate::ui::app_runtime::AppSlot;
use crate::ui::calendar::{format_local_hm, CivilDate, MAX_CAL_EVENTS};
use crate::ui::clock::{format_date_and_tz, format_time_hhmm, DateTime};
use crate::ui::components::{
    apply_press_scale, draw_elevated_card, draw_line_segment, draw_pill_badge, draw_pill_button,
    draw_rounded_ring, draw_string_aa, draw_string_centered_aa, fill_rounded_rect, mix_rgb,
    ButtonRole, PixelSurface,
};
use crate::ui::font::{draw_app_icon, draw_hero_digits_aa, draw_icon, AppIconKind, IconKind};
use crate::ui::logo::{draw_indos_logo_scaled, draw_indos_wordmark};
use crate::ui::notifications::{AisSafetyMode, NotificationEntry, ShadeViewTab, MAX_NOTIFS};
use crate::ui::settings_store::{PersistencePosture, SoundMode};
use crate::ui::surfaces::{
    draw_ambient_orb, draw_circle_ring, draw_companion_orb, draw_editorial_empty_state,
    draw_liquid_glass_rect, draw_progress_bar, draw_search_input, draw_text_clipped_aa,
    draw_waveform_bars, fill_gradient_v, fill_rounded_gradient_v, lerp_color, EmptyEmblemKind,
    GlassMaterial,
};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, MAIN_CANVAS_Y, RADIUS_L, RADIUS_M, RADIUS_XL,
    SCREEN_MARGIN_X,
};

fn format_alarm_hm_str<'a>(hour: u8, minute: u8, clock_24h: bool, buf: &'a mut [u8; 24]) -> &'a str {
    let disp_h = if clock_24h {
        hour % 24
    } else {
        let h12 = hour % 12;
        if h12 == 0 { 12 } else { h12 }
    };
    let ampm = if clock_24h {
        ""
    } else if (hour % 24) < 12 {
        " AM"
    } else {
        " PM"
    };
    let mut p = 0usize;
    for &b in b"Alarm " {
        buf[p] = b;
        p += 1;
    }
    buf[p] = b'0' + (disp_h / 10);
    buf[p + 1] = b'0' + (disp_h % 10);
    buf[p + 2] = b':';
    buf[p + 3] = b'0' + (minute / 10);
    buf[p + 4] = b'0' + (minute % 10);
    p += 5;
    for &b in ampm.as_bytes() {
        if p < buf.len() {
            buf[p] = b;
            p += 1;
        }
    }
    core::str::from_utf8(&buf[..p]).unwrap_or("Alarm")
}

/// Complete Living Interface 2026 Decluttered Home Screen (`<= 6` interactive elements).
/// Serene day-part animated sky, hero clock/date, 1 adaptive Live Glance card, 2x2 quick actions,
/// unaltered canonical Ind OS centerpiece watermark, and bottom Liquid Glass Search & App Library pill.
pub(super) fn render_home_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let body_sc = ui.text_scale().body_scale();
    let sc = body_sc.min(3);
    let (rdx, rdy, vmag) = if ui.pointer_down {
        (
            (ui.drag_vel_x / 450).clamp(-4, 4),
            (ui.drag_vel_y / 450).clamp(-4, 4),
            ui.drag_vel_x.abs().max(ui.drag_vel_y.abs()) as u32,
        )
    } else {
        (0, 0, 0)
    };

    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    let wall_valid = wall_src.is_valid_wall_clock();
    let tz_off = ui.settings.timezone().offset_sec();
    let local_hour = ui.current_local_hour();
    let phase = ((ui.last_mono_ms.max(snap.monotonic_ms) / 24) % 1000) as u32;

    // 1. Animated day-part ambient gradient (`y = 104..702`) with glowing solar/lunar orb
    let (sky_top, sky_bot, orb_col) = pal.ambient_header_stops_animated(local_hour, phase);
    fill_gradient_v(surf, 0, MAIN_CANVAS_Y, HANOIP_WIDTH, 438, sky_top, sky_bot);
    fill_gradient_v(surf, 0, 542, HANOIP_WIDTH, 160, sky_bot, pal.base0);
    draw_ambient_orb(surf, 880, 228, 148, orb_col, sky_top, 16);
    crate::ui::surfaces::capture_and_blur_quarter_backdrop(
        surf,
        pal,
        local_hour,
        phase,
        &[(0, crate::ui::surfaces::BACKDROP_H)],
    );

    // 2. Hero Editorial Clock, Day-Part Greeting & Subtle Device Whisper (`stagger 0`)
    let (clk_sy, _) = ui.motion.stagger_child(0);
    let cy_off = clk_sy.max(0) as usize;
    let greeting = match local_hour % 24 {
        _ if !wall_valid => "Ind OS Living Surface",
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Good night",
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 6, 138 + cy_off, greeting, pal.cyan, sky_top, body_sc.clamp(2, 3));

    let dt = DateTime::from_unix_sec(wall_epoch, tz_off);
    let mut tbuf = [0u8; 12];
    let time_s = if wall_valid {
        format_time_hhmm(dt, ui.settings.clock_24h(), true, &mut tbuf)
    } else {
        "00:00"
    };
    let _ = draw_hero_digits_aa(
        surf,
        SCREEN_MARGIN_X,
        186 + cy_off,
        148,
        0,
        0,
        0,
        time_s,
        pal.text0,
        pal.cyan,
        Some(sky_top),
    );

    let mut dbuf = [0u8; 48];
    let date_line = if wall_valid {
        format_date_and_tz(dt, ui.settings.timezone(), &mut dbuf)
    } else {
        "Set local clock in Clock app"
    };
    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 6,
        368 + cy_off,
        660,
        date_line,
        pal.text1,
        Some(sky_bot),
        2,
    );
    let conn_whisper = if snap.battery.telemetry_valid {
        if let Some(pct) = snap.battery.soc_pct {
            if snap.battery.charging_state.is_charging() {
                "Battery charging"
            } else if pct <= 20 {
                "Low battery"
            } else if ui.wifi.desired_enabled {
                "Wi-Fi & System Ready"
            } else {
                "System Ready"
            }
        } else {
            "System Ready"
        }
    } else if ui.wifi.desired_enabled {
        "Wi-Fi Ready  |  Swipe down for Quick Controls"
    } else {
        "Swipe down for Quick Controls"
    };
    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 6,
        416 + cy_off,
        740,
        conn_whisper,
        pal.text1,
        Some(sky_bot),
        2,
    );

    // 3. Single Adaptive Living Glance Card (`y = 556..896`, stagger 1)
    let glance_idx = targets.iter().enumerate().find(|(_, t)| t.y == 556);
    if let Some((idx, g_t)) = glance_idx {
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        let (gsy, _) = ui.motion.stagger_child(1);
        let gy = (g_t.y as usize).saturating_add(gsy.max(0) as usize);
        let p_sc = if pressed { ui.motion.press_scale_permille() } else { 1000 };
        let (rx, ry, rw, rh) = apply_press_scale(g_t.x as usize, gy, g_t.w as usize, g_t.h as usize, p_sc);
        let glass = GlassMaterial::card(pal, 1);
        let g_bg = mix_rgb(glass.base_tint, pal.base0, glass.tint_alpha as u32);
        draw_liquid_glass_rect(surf, rx, ry, rw, rh, RADIUS_XL, &glass, rdx, rdy, vmag, pal.base0);
        if pressed {
            draw_rounded_ring(surf, rx, ry, rw, rh, RADIUS_XL, 2, pal.cyan);
        } else if focused {
            draw_rounded_ring(surf, rx, ry, rw, rh, RADIUS_XL, 3, pal.border_focus);
        }

        match g_t.action {
            UiAction::OpenApp(AppSlot::Music) => {
                draw_pill_badge(surf, rx + 32, ry + 30, 38, "NOW PLAYING", pal.accent, pal.on_accent, 2);
                let tr_title = ui.music.current_track().map(|t| t.title_str()).unwrap_or("Ind OS Audio");
                let tr_artist = ui.music.current_track().map(|t| t.artist_str()).unwrap_or("Built-in library");
                draw_text_clipped_aa(surf, rx + 32, ry + 96, rw.saturating_sub(320), tr_title, pal.text0, Some(g_bg), 3);
                draw_text_clipped_aa(surf, rx + 32, ry + 152, rw.saturating_sub(320), tr_artist, pal.text1, Some(g_bg), 2);
                draw_waveform_bars(
                    surf,
                    rx + rw.saturating_sub(264),
                    ry + 104,
                    220,
                    124,
                    &snap.audio_spectrum_bands,
                    pal.cyan,
                    pal.saffron,
                    true,
                    pal,
                );
                draw_text_clipped_aa(surf, rx + 32, ry + rh.saturating_sub(56), rw - 64, "Tap to open controls & queue", pal.cyan, Some(g_bg), 2);
            }
            UiAction::OpenApp(AppSlot::Calendar) => {
                draw_pill_badge(surf, rx + 32, ry + 30, 38, "TODAY'S SCHEDULE", pal.saffron_soft, pal.saffron, 2);
                let today = CivilDate::from_utc_epoch(wall_epoch, tz_off);
                let mut day_indices = [0usize; MAX_CAL_EVENTS];
                let day_cnt = ui.calendar.events_for_date(today, tz_off, &mut day_indices);
                if day_cnt > 0 {
                    let ev = &ui.calendar.events[day_indices[0]];
                    let mut hbuf = [0u8; 8];
                    let hm = format_local_hm(ev.start_utc_sec, tz_off, &mut hbuf);
                    draw_text_clipped_aa(surf, rx + 32, ry + 102, rw - 64, ev.title_str(), pal.text0, Some(g_bg), 3);
                    draw_string_aa(surf, rx + 32, ry + 162, hm, pal.saffron, g_bg, 2);
                    if day_cnt > 1 {
                        let mut mb = [0u8; 40];
                        let ms = format_count_label("+", day_cnt - 1, " more events today", &mut mb);
                        draw_string_aa(surf, rx + 180, ry + 162, ms, pal.text1, g_bg, 2);
                    }
                }
                draw_text_clipped_aa(surf, rx + 32, ry + rh.saturating_sub(56), rw - 64, "Tap to inspect Calendar", pal.cyan, Some(g_bg), 2);
            }
            UiAction::OpenScreen(ShellScreen::Notifications) => {
                let unread = ui.notifications.unread_visible_count();
                let mut items = [NotificationEntry::empty(); MAX_NOTIFS];
                let vis = ui.notifications.collect_visible(&mut items);
                let mut nbuf = [0u8; 40];
                let nlbl = format_count_label("", unread, " UNREAD ALERTS", &mut nbuf);
                draw_pill_badge(surf, rx + 32, ry + 30, 38, nlbl, pal.saffron_soft, pal.saffron, 2);
                if vis > 0 {
                    draw_text_clipped_aa(surf, rx + 32, ry + 102, rw - 64, items[0].title_str(), pal.text0, Some(g_bg), 3);
                    draw_text_clipped_aa(surf, rx + 32, ry + 158, rw - 64, items[0].body_str(), pal.text1, Some(g_bg), 2);
                }
                draw_text_clipped_aa(surf, rx + 32, ry + rh.saturating_sub(56), rw - 64, "Tap to open Notifications & Receipts", pal.cyan, Some(g_bg), 2);
            }
            UiAction::OpenApp(AppSlot::Clock) => {
                draw_pill_badge(surf, rx + 32, ry + 30, 38, "UPCOMING ALARM", pal.saffron_soft, pal.saffron, 2);
                if let Some((_, _, h, m)) = ui.alarms.next_alarm(wall_epoch, wall_valid, tz_off) {
                    let mut abuf = [0u8; 24];
                    let al_lbl = format_alarm_hm_str(h, m, ui.settings.clock_24h(), &mut abuf);
                    draw_icon(surf, rx + 32, ry + 114, 44, IconKind::Bell, pal.saffron);
                    draw_string_aa(surf, rx + 92, ry + 118, al_lbl, pal.text0, g_bg, 3);
                }
                draw_text_clipped_aa(surf, rx + 32, ry + rh.saturating_sub(56), rw - 64, "Tap to adjust alarms & timers", pal.cyan, Some(g_bg), 2);
            }
            _ => {
                // Default Calm Living Companion Glance
                let pulse = ((phase * 2) % 1000).min(1000);
                let active = ui.notifications.ais_mode != AisSafetyMode::Killed;
                draw_companion_orb(surf, rx + 76, ry + 104, 38, pulse, active, pal);
                draw_pill_badge(
                    surf,
                    rx + 144,
                    ry + 36,
                    36,
                    if active { "IND COMPANION" } else { "COMPANION PAUSED" },
                    pal.surface_alt,
                    if active { pal.cyan } else { pal.text1 },
                    2,
                );
                draw_text_clipped_aa(
                    surf,
                    rx + 144,
                    ry + 94,
                    rw - 180,
                    "Private on-device assistance",
                    pal.text0,
                    Some(g_bg),
                    body_sc.clamp(2, 4),
                );
                let hint = if !active {
                    "AIS safety pause enabled  |  Tap to inspect controls"
                } else if ui.learner.is_collecting() && ui.learner.total_events > 0 {
                    ui.learner.last_event_summary
                } else {
                    "Ask about settings, timers, privacy & shortcuts locally"
                };
                draw_text_clipped_aa(surf, rx + 36, ry + 186, rw - 72, hint, pal.text1, Some(g_bg), body_sc.min(3));
                draw_text_clipped_aa(surf, rx + 36, ry + rh.saturating_sub(56), rw - 72, "Tap to open Ind Companion ->", pal.cyan, Some(g_bg), 2);
            }
        }
    }

    // 4. Serene 2x2 Quick Actions (`Phone`, `Messages`, `Camera`, `Settings`, staggers 2..=5)
    let missed = ui
        .phone
        .logs
        .iter()
        .filter(|l| l.active && l.direction == crate::ui::phone::CallDirection::Missed)
        .count();
    let msg_unread = ui.messages.unread_count();
    let cam_shots = ui.camera.count();
    let sett_lbl = match ui.settings.persistence_posture() {
        PersistencePosture::IndFsPersistent => "Protected & Saved",
        PersistencePosture::RamOnlyGuarded => "Local Session",
    };
    let mut p_buf = [0u8; 40];
    let phone_sub = if missed > 0 {
        format_count_label("", missed, " missed", &mut p_buf)
    } else {
        "Dialer & Calls"
    };
    let mut m_buf = [0u8; 40];
    let msg_sub = if msg_unread > 0 {
        format_count_label("", msg_unread, " unread", &mut m_buf)
    } else {
        "Conversations"
    };
    let mut c_buf = [0u8; 40];
    let cam_sub = if cam_shots > 0 {
        format_count_label("", cam_shots, " captured", &mut c_buf)
    } else {
        "Viewfinder"
    };

    let quick_meta = [
        (UiAction::OpenApp(AppSlot::Phone), AppIconKind::Phone, "Phone", phone_sub),
        (UiAction::OpenApp(AppSlot::Messages), AppIconKind::Messages, "Messages", msg_sub),
        (UiAction::OpenApp(AppSlot::Camera), AppIconKind::Camera, "Camera", cam_sub),
        (UiAction::OpenScreen(ShellScreen::Settings), AppIconKind::Settings, "Settings", sett_lbl),
    ];
    for (qi, &(act, icon, title, sub)) in quick_meta.iter().enumerate() {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            let pressed = cap == Some(idx);
            let focused = k_focus == Some(idx);
            let (sy, _) = ui.motion.stagger_child(2 + qi);
            let qy = (t.y as usize).saturating_add(sy.max(0) as usize);
            let p_sc = if pressed { ui.motion.press_scale_permille() } else { 1000 };
            let (rx, ry, rw, rh) = apply_press_scale(t.x as usize, qy, t.w as usize, t.h as usize, p_sc);
            let q_glass = GlassMaterial::card(pal, 0);
            let q_bg = mix_rgb(q_glass.base_tint, pal.base0, q_glass.tint_alpha as u32);
            draw_liquid_glass_rect(surf, rx, ry, rw, rh, RADIUS_L, &q_glass, rdx, rdy, vmag, pal.base0);
            if pressed {
                draw_rounded_ring(surf, rx, ry, rw, rh, RADIUS_L, 2, pal.cyan);
            } else if focused {
                draw_rounded_ring(surf, rx, ry, rw, rh, RADIUS_L, 3, pal.border_focus);
            }
            draw_app_icon(surf, rx + 26, ry + 50, 100, icon, pal);
            draw_string_aa(surf, rx + 148, ry + 58, title, pal.text0, q_bg, sc);
            draw_text_clipped_aa(surf, rx + 148, ry + 114, rw.saturating_sub(170), sub, pal.text1, Some(q_bg), 2);
        }
    }

    // 5. Serene Breathing Space with Unaltered Canonical Ind OS Identity (`y = 1520..1860`)
    let light_bg = ((pal.base0 >> 8) & 0xFF) > 0xA0;
    let logo_mono = if light_bg { Some(pal.text1) } else { None };
    draw_indos_logo_scaled(surf, (HANOIP_WIDTH - 144) / 2, 1584, 144, 112, pal.base0, logo_mono);
    draw_indos_wordmark(surf, HANOIP_WIDTH / 2, 1736, pal.text1, pal.base0, 620);

    // 6. Floating Liquid Glass Search & App Library Dock Capsule (`y = 1976..2128`, stagger 6)
    if let Some((idx, dt)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AppLauncher)) {
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        let (sy, _) = ui.motion.stagger_child(6);
        let dy = (dt.y as usize).saturating_add(sy.max(0) as usize);
        let p_sc = if pressed { ui.motion.press_scale_permille() } else { 1000 };
        let (rx, ry, rw, rh) = apply_press_scale(dt.x as usize, dy, dt.w as usize, dt.h as usize, p_sc);
        let s_glass = GlassMaterial::sheet(pal);
        let s_bg = mix_rgb(s_glass.base_tint, pal.base0, s_glass.tint_alpha as u32);
        draw_liquid_glass_rect(surf, rx, ry, rw, rh, 44, &s_glass, rdx, rdy, vmag, pal.base0);
        if pressed {
            draw_rounded_ring(surf, rx, ry, rw, rh, 44, 2, pal.cyan);
        } else if focused {
            draw_rounded_ring(surf, rx, ry, rw, rh, 44, 3, pal.border_focus);
        }
        draw_circle_ring(surf, rx + 52, ry + rh / 2 - 4, 15, 3, pal.cyan);
        draw_line_segment(surf, rx + 62, ry + rh / 2 + 6, rx + 73, ry + rh / 2 + 17, 3, pal.cyan);
        draw_text_clipped_aa(
            surf,
            rx + 98,
            ry + rh / 2 - 14,
            rw.saturating_sub(330),
            "Search apps & App Library",
            pal.text0,
            Some(s_bg),
            2,
        );
        draw_pill_badge(
            surf,
            rx + rw.saturating_sub(196),
            ry + (rh - 48) / 2,
            48,
            "19 Apps >",
            pal.accent_soft,
            pal.cyan,
            2,
        );
    }
}

/// Search-First Application Launcher & App Library (`y = 64..2332`) with Liquid Glass grid.
pub(super) fn render_app_launcher<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let body_sc = ui.text_scale().body_scale();
    let sc = body_sc.min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let local_hour = ui.current_local_hour();
    let (sky_top, sky_bot, orb_col) = pal.ambient_header_stops_animated(local_hour, 0);
    fill_gradient_v(surf, 0, MAIN_CANVAS_Y, HANOIP_WIDTH, 218, sky_top, sky_bot);
    fill_gradient_v(surf, 0, 322, HANOIP_WIDTH, 160, sky_bot, pal.base0);
    draw_ambient_orb(surf, 880, 164, 128, orb_col, sky_top, 14);
    crate::ui::surfaces::capture_and_blur_quarter_backdrop(
        surf,
        pal,
        local_hour,
        0,
        &[(0, crate::ui::surfaces::BACKDROP_H)],
    );

    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Search first  |  Browse all libraries"),
        ui,
        pal,
    );

    for (act, lbl) in [
        (UiAction::OpenScreen(ShellScreen::Recents), "Recents"),
        (UiAction::OpenScreen(ShellScreen::QuickSettings), "Controls"),
    ] {
        if let Some((idx, t)) = find_target_by_action_and_label(targets, act, lbl) {
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                RADIUS_M,
                lbl,
                ButtonRole::Secondary,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    if let Some((_, st)) = find_target_by_action(targets, UiAction::LauncherToggleSearch) {
        draw_search_input(
            surf,
            st.x as usize,
            st.y as usize,
            st.w as usize,
            st.h as usize,
            ui.launcher_query_str(),
            "Type app name to filter instantly...",
            ui.launcher_search_open,
            pal,
        );
    }
    if ui.launcher_query_len > 0 {
        if let Some((idx, cl)) = find_target_by_action(targets, UiAction::LauncherSearchClear) {
            if cl.y < 320 {
                draw_pill_button(
                    surf,
                    cl.x as usize,
                    cl.y as usize,
                    cl.w as usize,
                    cl.h as usize,
                    RADIUS_M,
                    "Clear",
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
        }
    }

    for &cat in LauncherCategory::ALL.iter() {
        if let Some((idx, ct)) = find_target_by_action(targets, UiAction::LauncherSetCategory(cat)) {
            let active = ui.launcher_category == cat;
            draw_pill_button(
                surf,
                ct.x as usize,
                ct.y as usize,
                ct.w as usize,
                ct.h as usize,
                32,
                ct.label,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
    let cnt = filter_launcher_catalog(ui.launcher_category, ui.launcher_query_str(), &mut matched);
    let glass_card = GlassMaterial::card(pal, 0);
    let g_bg = mix_rgb(glass_card.base_tint, pal.base0, glass_card.tint_alpha as u32);
    if cnt == 0 {
        draw_editorial_empty_state(
            surf,
            SCREEN_MARGIN_X,
            456,
            CONTENT_W,
            340,
            EmptyEmblemKind::Search,
            "No matching apps",
            "Try another name or clear search filter",
            pal,
        );
        if let Some((idx, clr)) = find_target_by_action(targets, UiAction::LauncherSearchClear) {
            draw_pill_button(
                surf,
                clr.x as usize,
                clr.y as usize,
                clr.w as usize,
                clr.h as usize,
                RADIUS_M,
                "Show All Apps",
                ButtonRole::Primary,
                cap == Some(idx),
                k_focus == Some(idx),
                sc,
                pal,
            );
        }
    } else {
        for (pos, &cat_idx) in matched[..cnt].iter().enumerate() {
            let e = LAUNCHER_CATALOG[cat_idx];
            if let Some((idx, t)) = find_target_by_action_and_label(targets, e.action, e.title) {
                let pressed = cap == Some(idx);
                let focused = k_focus == Some(idx);
                let (sy, _) = ui.motion.stagger_child(pos);
                let ty = (t.y as usize).saturating_add(sy.max(0) as usize);
                let p_sc = if pressed { ui.motion.press_scale_permille() } else { 1000 };
                let (rx, ry, rw, rh) = apply_press_scale(t.x as usize, ty, t.w as usize, t.h as usize, p_sc);
                draw_liquid_glass_rect(surf, rx, ry, rw, rh, 28, &glass_card, 0, 0, 0, pal.base0);
                if pressed {
                    draw_rounded_ring(surf, rx, ry, rw, rh, 28, 2, pal.cyan);
                } else if focused {
                    draw_rounded_ring(surf, rx, ry, rw, rh, 28, 3, pal.border_focus);
                }
                draw_app_icon(surf, rx + (rw.saturating_sub(104)) / 2, ry + 22, 104, e.icon, pal);
                draw_string_centered_aa(surf, rx + 8, ry + 144, rw.saturating_sub(16), 44, e.short_label, pal.text0, g_bg, 2);
            }
        }
    }

    if ui.launcher_search_open {
        let tray_glass = GlassMaterial::sheet(pal);
        draw_liquid_glass_rect(surf, 16, 1712, HANOIP_WIDTH - 32, 536, 36, &tray_glass, 0, 0, 0, pal.base0);
        render_keyboard_tray_backdrop(surf, pal);
        for (idx, &t) in targets.iter().enumerate() {
            let is_kbd = matches!(
                t.action,
                UiAction::LauncherSearchChar(_) | UiAction::LauncherSearchBackspace
            ) || (t.y >= KBD_ROW4_Y
                && matches!(t.action, UiAction::LauncherSearchClear | UiAction::LauncherToggleSearch));
            if !is_kbd {
                continue;
            }
            let role = if t.action == UiAction::LauncherToggleSearch {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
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
    } else {
        // Bottom Ind Companion & Notifications Bridge (`y = 1664..1820`)
        if let Some((idx, ct)) = find_target_by_action(targets, UiAction::OpenCompanion) {
            fill_rounded_gradient_v(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, RADIUS_L, pal.accent_soft, pal.base1);
            draw_rounded_ring(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, RADIUS_L, 1, pal.border_focus);
            draw_companion_orb(surf, ct.x as usize + 56, ct.y as usize + 78, 26, 400, true, pal);
            draw_string_aa(surf, ct.x as usize + 98, ct.y as usize + 44, "Ind Companion", pal.text0, pal.accent_soft, 2);
            draw_string_aa(surf, ct.x as usize + 98, ct.y as usize + 84, "Settings, timer & learning", pal.text1, pal.base1, 2);
            let _ = idx;
        }
        if let Some((idx, nt)) = targets
            .iter()
            .enumerate()
            .find(|(_, t)| t.action == UiAction::OpenScreen(ShellScreen::Notifications) && t.y >= 1600)
        {
            fill_rounded_gradient_v(surf, nt.x as usize, nt.y as usize, nt.w as usize, nt.h as usize, RADIUS_L, pal.surface_elevated(), pal.base1);
            draw_rounded_ring(surf, nt.x as usize, nt.y as usize, nt.w as usize, nt.h as usize, RADIUS_L, 1, pal.hairline());
            draw_app_icon(surf, nt.x as usize + 24, nt.y as usize + 42, 72, AppIconKind::Notifications, pal);
            draw_string_aa(surf, nt.x as usize + 114, nt.y as usize + 44, "Notifications", pal.text0, pal.surface_elevated(), 2);
            let mut nbuf = [0u8; 40];
            let ns = format_count_label("", ui.notifications.unread_visible_count(), " unread alerts", &mut nbuf);
            draw_string_aa(surf, nt.x as usize + 114, nt.y as usize + 84, ns, pal.text1, pal.base1, 2);
            let _ = idx;
        }

        // Calm Privacy & Gesture Overview Card (`y = 1852..2180`)
        let sum_top = pal.surface_elevated();
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1852, CONTENT_W, 328, RADIUS_L, sum_top, pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1852, CONTENT_W, 328, RADIUS_L, 1, pal.hairline());
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1894, "Ind OS App Ecosystem", pal.text0, sum_top, 3);
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1952,
            CONTENT_W - 56,
            "All apps run isolated with capability gating & inspectable receipts.",
            pal.text1,
            Some(pal.base1),
            2,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            2000,
            CONTENT_W - 56,
            if ui.learner.enabled {
                "Local preference ranking active on device only (zero telemetry upload)."
            } else {
                "Local learning is off until you opt in from Companion."
            },
            pal.cyan,
            Some(pal.base1),
            2,
        );
        fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, 2066, CONTENT_W - 56, 76, 20, pal.surface_alt);
        draw_string_centered_aa(
            surf,
            SCREEN_MARGIN_X + 40,
            2082,
            CONTENT_W - 80,
            44,
            "Swipe up from bottom for Home  |  Hold for Recent Apps",
            pal.text0,
            pal.surface_alt,
            2,
        );
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

/// Standalone Notifications screen with editorial empty illustration.
pub(super) fn render_notifications_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Alerts & quiet mode controls"),
        ui,
        pal,
    );
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, cc)) = find_target_by_action_and_label(
        targets,
        UiAction::OpenScreen(ShellScreen::QuickSettings),
        "Control Center",
    ) {
        draw_pill_button(
            surf,
            cc.x as usize,
            cc.y as usize,
            cc.w as usize,
            cc.h as usize,
            RADIUS_M,
            "Control Center",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    if let Some((idx, dnd)) = find_target_by_action(targets, UiAction::ToggleDnd) {
        draw_pill_button(
            surf,
            dnd.x as usize,
            dnd.y as usize,
            dnd.w as usize,
            dnd.h as usize,
            RADIUS_M,
            if ui.notifications.dnd_enabled { "DND: On" } else { "Do Not Disturb" },
            if ui.notifications.dnd_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, rbt)) = find_target_by_action(targets, UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts)) {
        let mut rbuf = [0u8; 40];
        let lbl = format_count_label("Receipts (", ui.notifications.active_receipt_count(), ")", &mut rbuf);
        draw_pill_button(
            surf,
            rbt.x as usize,
            rbt.y as usize,
            rbt.w as usize,
            rbt.h as usize,
            RADIUS_M,
            lbl,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    if ui.notifications.visible_count() == 0 {
        draw_editorial_empty_state(
            surf,
            SCREEN_MARGIN_X,
            320,
            CONTENT_W,
            1080,
            EmptyEmblemKind::Notifications,
            "You're all caught up",
            "No unread system or app notifications right now",
            pal,
        );
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1432, CONTENT_W, 760, RADIUS_L, pal.surface_elevated(), pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1432, CONTENT_W, 760, RADIUS_L, 1, pal.hairline());
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1474, "Quiet Mode & Delivery Policy", pal.text0, pal.surface_elevated(), 3);
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1536,
            CONTENT_W - 56,
            if ui.notifications.dnd_enabled {
                "Do Not Disturb is active: normal alerts are hushed cleanly."
            } else {
                "Standard delivery active: alerts surface cleanly in this drawer."
            },
            pal.cyan,
            Some(pal.base1),
            2,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1592,
            CONTENT_W - 56,
            "Critical safety and timer alerts stay reliable even when quiet hours are active.",
            pal.text1,
            Some(pal.base1),
            2,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1880,
            CONTENT_W - 56,
            "Tap Privacy Receipts above to review permission and safety audit records.",
            pal.text1,
            Some(pal.base1),
            2,
        );
        render_viewport_footer(surf, ui.status_banner, pal);
    } else {
        render_notif_panel(surf, ui, targets, 292, pal);
    }
}

/// Transformed Control Center (`Compact` & `Expanded`) eliminating raw engineering clutter.
pub(super) fn render_quick_settings<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let body_sc = ui.text_scale().body_scale();
    let sc = body_sc.min(3);

    // Grab handle inside canvas (`y = 108`) & clean header
    fill_rounded_rect(surf, 496, MAIN_CANVAS_Y + 4, 88, 6, 3, pal.border_subtle);
    render_screen_title(
        surf,
        if ui.shade_expanded { "Control Center" } else { "Quick Controls" },
        Some(if ui.notifications.dnd_enabled { "Do Not Disturb active" } else { "Tap tiles to adjust device controls" }),
        ui,
        pal,
    );

    if let Some((idx, ex)) = find_target_by_action(targets, UiAction::SetShadeExpanded(!ui.shade_expanded)) {
        draw_pill_button(
            surf,
            ex.x as usize,
            ex.y as usize,
            ex.w as usize,
            ex.h as usize,
            RADIUS_M,
            if ui.shade_expanded { "Compact" } else { "Expand" },
            ButtonRole::Primary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, pw)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::PowerOptions)) {
        draw_pill_button(
            surf,
            pw.x as usize,
            pw.y as usize,
            pw.w as usize,
            pw.h as usize,
            RADIUS_M,
            "Power",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    // Tabs: Controls | Notices | Receipts
    for (tab, lbl) in [
        (ShadeViewTab::QuickControls, "Controls"),
        (ShadeViewTab::Notifications, "Notices"),
        (ShadeViewTab::ConsentReceipts, "Receipts"),
    ] {
        if let Some((idx, tt)) = find_target_by_action(targets, UiAction::SetShadeTab(tab)) {
            let active = ui.notifications.active_tab == tab;
            draw_pill_button(
                surf,
                tt.x as usize,
                tt.y as usize,
                tt.w as usize,
                tt.h as usize,
                34,
                lbl,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    match ui.notifications.active_tab {
        ShadeViewTab::Notifications => {
            if ui.notifications.visible_count() == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    312,
                    CONTENT_W,
                    1080,
                    EmptyEmblemKind::Notifications,
                    "No unread notifications",
                    "Privacy receipts stay preserved in Receipts",
                    pal,
                );
                fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1424, CONTENT_W, 768, RADIUS_L, pal.surface_elevated(), pal.base1);
                draw_rounded_ring(surf, SCREEN_MARGIN_X, 1424, CONTENT_W, 768, RADIUS_L, 1, pal.hairline());
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1468, "Control Center & Notification Privacy", pal.text0, pal.surface_elevated(), 3);
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1532,
                    CONTENT_W - 56,
                    "Notifications never share message text with background services.",
                    pal.text1,
                    Some(pal.base1),
                    2,
                );
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1880,
                    CONTENT_W - 56,
                    "Switch to Controls for Wi-Fi, brightness, audio & Privacy Guard.",
                    pal.cyan,
                    Some(pal.base1),
                    2,
                );
                render_viewport_footer(surf, ui.status_banner, pal);
            } else {
                render_notif_panel(surf, ui, targets, 288, pal);
            }
            return;
        }
        ShadeViewTab::ConsentReceipts => {
            render_receipts_panel(surf, ui, targets, 288, pal);
            return;
        }
        ShadeViewTab::QuickControls => {}
    }

    // 3x2 Sculpted Toggle Tile Grid (`y = 288..612`)
    for (idx, &t) in targets.iter().enumerate() {
        let is_tile = t.y >= 280 && t.y < 620 && t.w == 320 && t.h >= 136;
        if !is_tile {
            continue;
        }
        let (is_on, sub_txt, icon_k) = match t.action {
            UiAction::OpenSettingsCategory(crate::ui::settings_store::SettingsCategory::Network) => (
                ui.wifi.desired_enabled,
                if ui.wifi_hw_ready { "Connected" } else if ui.wifi.desired_enabled { "Ready" } else { "Off" },
                IconKind::Wifi,
            ),
            UiAction::OpenSettingsCategory(crate::ui::settings_store::SettingsCategory::Bluetooth) => (
                ui.bluetooth.desired_enabled,
                if ui.bt_hw_ready { "Active" } else if ui.bluetooth.desired_enabled { "Ready" } else { "Off" },
                IconKind::Bluetooth,
            ),
            UiAction::ToggleSilentMode => (
                ui.settings.silent_mode(),
                if ui.settings.silent_mode() { "Muted" } else { "Sound on" },
                IconKind::Bell,
            ),
            UiAction::ToggleDnd => (
                ui.notifications.dnd_enabled,
                if ui.notifications.dnd_enabled { "Silencing" } else { "Off" },
                IconKind::Bell,
            ),
            UiAction::LocationToggleMaster => (
                ui.location.enabled,
                if ui.location.enabled { "Permitted" } else { "Blocked" },
                IconKind::Lock,
            ),
            UiAction::SetSoundMode(SoundMode::VibrateOnly) | UiAction::ShowUnavailable(_) => (
                ui.settings.sound_mode() == SoundMode::VibrateOnly,
                if ui.haptics_hw_ready { "Active" } else { "No Haptics" },
                IconKind::VolumeSound,
            ),
            UiAction::OpenCompanion => (
                ui.notifications.ais_mode != AisSafetyMode::Killed,
                "Assistant",
                IconKind::InfoBadge,
            ),
            _ => (false, "", IconKind::InfoBadge),
        };
        let bg = if cap == Some(idx) {
            pal.accent_soft
        } else if is_on {
            lerp_color(pal.accent_soft, pal.accent, 380)
        } else {
            pal.surface_elevated()
        };
        fill_rounded_gradient_v(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 24, bg, pal.base1);
        draw_rounded_ring(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            24,
            if k_focus == Some(idx) || is_on { 2 } else { 1 },
            if k_focus == Some(idx) { pal.border_focus } else if is_on { pal.cyan } else { pal.hairline() },
        );
        draw_icon(surf, t.x as usize + 22, t.y as usize + 24, 34, icon_k, if is_on { pal.cyan } else { pal.text1 });
        draw_text_clipped_aa(surf, t.x as usize + 22, t.y as usize + 70, 276, t.label, pal.text0, Some(bg), 2);
        draw_text_clipped_aa(surf, t.x as usize + 22, t.y as usize + 106, 276, sub_txt, if is_on { pal.cyan } else { pal.text1 }, Some(pal.base1), 2);
    }

    if !ui.shade_expanded {
        // Compact Control Center layout
        let ais_killed = ui.notifications.ais_mode == AisSafetyMode::Killed;
        if let Some((idx, g_t)) = find_target_by_action(targets, UiAction::ToggleAisKillSwitch) {
            draw_pill_button(
                surf,
                g_t.x as usize,
                g_t.y as usize,
                g_t.w as usize,
                g_t.h as usize,
                RADIUS_M,
                if ais_killed { "AI: Paused" } else { "Privacy Guard" },
                if ais_killed { ButtonRole::Destructive } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
        if let Some((idx, s_t)) = find_target_by_action(targets, UiAction::CaptureScreenshotQuick) {
            draw_pill_button(
                surf,
                s_t.x as usize,
                s_t.y as usize,
                s_t.w as usize,
                s_t.h as usize,
                RADIUS_M,
                "Screenshot",
                ButtonRole::Secondary,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
        if let Some((idx, ts_t)) = find_target_by_action(targets, UiAction::CycleTextScale) {
            draw_pill_button(
                surf,
                ts_t.x as usize,
                ts_t.y as usize,
                ts_t.w as usize,
                ts_t.h as usize,
                RADIUS_M,
                "Text Size",
                ButtonRole::Secondary,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }

        render_brightness_slider_card(surf, ui, snap, targets, 732, true, pal);

        // Volume Bar Card (`y = 908..1060`)
        draw_elevated_card(surf, SCREEN_MARGIN_X, 908, CONTENT_W, 152, RADIUS_L, pal.base1, false, false, pal);
        let vol = ui.settings.volume_percent();
        let mut vbuf = [0u8; 40];
        let v_lbl = format_count_label("Media & Ring Volume: ", vol as usize, "%", &mut vbuf);
        draw_string_aa(surf, SCREEN_MARGIN_X + 24, 924, v_lbl, pal.text0, pal.base1, 2);
        draw_progress_bar(surf, 206, 992, 668, 22, (vol as u32) * 10, pal.cyan, pal.surface_alt);
        for (act, lbl) in [(UiAction::StepVolume(-10), "-"), (UiAction::StepVolume(10), "+")] {
            if let Some((idx, vt)) = find_target_by_action(targets, act) {
                draw_pill_button(surf, vt.x as usize, vt.y as usize, vt.w as usize, vt.h as usize, 20, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
        }

        // Now Playing + Quick Utilities (`y = 1084..1344`)
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1084, 492, 248, RADIUS_L, pal.media_surface(), pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1084, 492, 248, RADIUS_L, 1, pal.hairline());
        let tr = ui.music.current_track().map(|t| t.title_str()).unwrap_or("Music Player");
        draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 24, 1110, 444, tr, pal.text0, Some(pal.media_surface()), 2);
        draw_waveform_bars(surf, SCREEN_MARGIN_X + 24, 1152, 444, 60, &snap.audio_spectrum_bands, pal.cyan, pal.saffron, ui.music.is_playing, pal);
        for (act, lbl) in [
            (UiAction::MusicPrev, "Prev"),
            (UiAction::MusicPlayPause, if ui.music.is_playing { "Pause" } else { "Play" }),
            (UiAction::MusicNext, "Next"),
        ] {
            if let Some((idx, mt)) = find_target_by_action(targets, act) {
                draw_pill_button(surf, mt.x as usize, mt.y as usize, mt.w as usize, mt.h as usize, 20, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
        }

        for (act, lbl) in [
            (UiAction::OpenSettingsCategory(crate::ui::settings_store::SettingsCategory::Battery), "Battery"),
            (UiAction::CycleTheme, "Theme"),
            (UiAction::OpenScreen(ShellScreen::Settings), "All Settings"),
        ] {
            if let Some((idx, bt)) = find_target_by_action(targets, act) {
                draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
        }

        // Clean compact shade bottom summary & scrim divider (y = 1356..1580)
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1364, CONTENT_W, 188, RADIUS_L, pal.surface_elevated(), pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1364, CONTENT_W, 188, RADIUS_L, 1, pal.hairline());
        let unread_cnt = ui.notifications.unread_visible_count();
        let mut ab = [0u8; 40];
        let alert_sum = if unread_cnt == 0 {
            "No unread notifications"
        } else {
            format_count_label("", unread_cnt, " active alerts in Notices", &mut ab)
        };
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1396, "Activity & Alerts", pal.text0, pal.surface_elevated(), 2);
        draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 28, 1440, CONTENT_W - 56, alert_sum, pal.text1, Some(pal.base1), 2);
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1482,
            CONTENT_W - 56,
            "Tap Expand above for full audio mixer, display & motion toggles",
            pal.cyan,
            Some(pal.base1),
            2,
        );
        fill_rounded_rect(surf, 460, 1584, 160, 8, 4, pal.border_subtle);

        // Subtle Backdrop Peek Surface (`y = 1632..2192`) beneath Compact Shade
        let peek_top = pal.wallpaper_arc;
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1632, CONTENT_W, 560, RADIUS_L, peek_top, pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1632, CONTENT_W, 560, RADIUS_L, 1, pal.border_subtle);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 1666, 36, "GLANCE", pal.accent_soft, pal.cyan, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 168, 1666, "Ambient Continuity & Schedule", pal.text0, peek_top, 2);
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1732,
            CONTENT_W - 56,
            if ui.alarms.active_count() > 0 {
                "Scheduled alarm active  |  Check Clock for upcoming wake time"
            } else {
                "No active alarms  |  Swipe up or press Home to return"
            },
            pal.text1,
            Some(pal.base1),
            2,
        );
        draw_waveform_bars(
            surf,
            SCREEN_MARGIN_X + 28,
            1816,
            CONTENT_W - 56,
            132,
            &snap.audio_spectrum_bands,
            pal.cyan,
            pal.saffron,
            ui.music.is_playing,
            pal,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1996,
            CONTENT_W - 56,
            if ui.notifications.ais_mode == AisSafetyMode::Killed {
                "Privacy Safety: AIS Kill Switch engaged (advisory AI paused)"
            } else if ui.learner.enabled {
                "Personal Companion active locally  |  Zero background upload"
            } else {
                "Personal Companion ready  |  Opt in inside Companion to adapt shortcuts"
            },
            pal.cyan,
            Some(pal.base1),
            2,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            2088,
            CONTENT_W - 56,
            "Swipe up from bottom handle to close Quick Controls",
            pal.text1,
            Some(pal.base1),
            2,
        );
    } else {
        // Expanded Control Center
        render_brightness_slider_card(surf, ui, snap, targets, 620, false, pal);

        draw_elevated_card(surf, SCREEN_MARGIN_X, 852, CONTENT_W, 244, RADIUS_L, pal.base1, false, false, pal);
        let vol = ui.settings.volume_percent();
        let mut vbuf = [0u8; 40];
        let v_lbl = format_count_label("Master Audio Level: ", vol as usize, "%", &mut vbuf);
        draw_string_aa(surf, SCREEN_MARGIN_X + 24, 872, v_lbl, pal.text0, pal.base1, 2);
        draw_progress_bar(surf, 206, 940, 668, 22, (vol as u32) * 10, pal.cyan, pal.surface_alt);
        for (act, lbl, role) in [
            (UiAction::StepVolume(-10), "-", ButtonRole::Secondary),
            (UiAction::StepVolume(10), "+", ButtonRole::Secondary),
            (UiAction::SetSoundMode(SoundMode::Sound), "Sound", if ui.settings.sound_mode() == SoundMode::Sound { ButtonRole::Primary } else { ButtonRole::Secondary }),
            (UiAction::SetSoundMode(SoundMode::Silent), "Silent", if ui.settings.sound_mode() == SoundMode::Silent { ButtonRole::Primary } else { ButtonRole::Secondary }),
            (UiAction::TestAudioChime, "Test Chime", ButtonRole::Secondary),
        ] {
            if let Some((idx, vt)) = find_target_by_action(targets, act) {
                draw_pill_button(surf, vt.x as usize, vt.y as usize, vt.w as usize, vt.h as usize, 20, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
        }

        draw_string_aa(surf, SCREEN_MARGIN_X, 1104, "Display & Motion", pal.text1, pal.base0, 2);
        for (act, lbl, on) in [
            (UiAction::ToggleReducedMotion, "Reduce Motion", ui.settings.reduced_motion()),
            (UiAction::CycleTextScale, ui.text_scale().short_label(), false),
            (UiAction::ToggleHighContrast, "High Contrast", ui.settings.high_contrast()),
        ] {
            if let Some((idx, at)) = find_target_by_action(targets, act) {
                draw_pill_button(
                    surf,
                    at.x as usize,
                    at.y as usize,
                    at.w as usize,
                    at.h as usize,
                    RADIUS_M,
                    lbl,
                    if on { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
        }

        let ais_killed = ui.notifications.ais_mode == AisSafetyMode::Killed;
        for (act, lbl, role) in [
            (UiAction::ToggleAisKillSwitch, if ais_killed { "AI: Paused" } else { "Privacy Guard" }, if ais_killed { ButtonRole::Destructive } else { ButtonRole::Secondary }),
            (UiAction::CaptureScreenshotQuick, "Screenshot", ButtonRole::Secondary),
            (UiAction::OpenCompanion, "Companion", ButtonRole::Primary),
            (UiAction::OpenSettingsCategory(crate::ui::settings_store::SettingsCategory::Battery), "Battery", ButtonRole::Secondary),
            (UiAction::OpenScreen(ShellScreen::Settings), "All Settings", ButtonRole::Secondary),
            (UiAction::CycleTheme, ui.theme().short_label(), ButtonRole::Secondary),
            (UiAction::SetShadeTab(ShadeViewTab::Notifications), "Notifications", ButtonRole::Secondary),
            (UiAction::SetShadeExpanded(false), "Collapse Shade", ButtonRole::Secondary),
        ] {
            if let Some((idx, ut)) = find_target_by_action(targets, act) {
                draw_pill_button(surf, ut.x as usize, ut.y as usize, ut.w as usize, ut.h as usize, RADIUS_M, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
        }

        // Expanded Control Center device status card (`y = 1600..2220`)
        let sum_top = pal.surface_elevated();
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1600, CONTENT_W, 592, RADIUS_L, sum_top, pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1600, CONTENT_W, 592, RADIUS_L, 1, pal.hairline());
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1636, "Device & Companion Status", pal.text0, sum_top, 3);
        let mut bat_s = [0u8; 40];
        let bat_lbl = if let (true, Some(pct)) = (snap.battery.telemetry_valid, snap.battery.soc_pct) {
            format_count_label("Battery: ", pct as usize, "%", &mut bat_s)
        } else {
            "Battery: Waiting for fuel gauge"
        };
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1700, bat_lbl, pal.cyan, sum_top, 2);
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1752,
            if ui.location.enabled { "Location: Enabled (on-device GNSS gating)" } else { "Location: Off (privacy protected)" },
            pal.text1,
            pal.base1,
            2,
        );
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1804,
            if ui.learner.enabled {
                "Local Learning: Active on device only"
            } else {
                "Local Learning: Off until opted in"
            },
            pal.text1,
            pal.base1,
            2,
        );
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1856,
            ui.settings.persistence_posture().detail_label(),
            pal.text1,
            pal.base1,
            2,
        );
        draw_waveform_bars(
            surf,
            SCREEN_MARGIN_X + 28,
            1932,
            CONTENT_W - 56,
            120,
            &snap.audio_spectrum_bands,
            pal.cyan,
            pal.saffron,
            ui.music.is_playing,
            pal,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            2096,
            CONTENT_W - 56,
            if ui.music.is_playing {
                ui.music.current_track().map(|t| t.title_str()).unwrap_or("Now playing")
            } else {
                "Audio analyzer idle while media is stopped"
            },
            pal.text1,
            Some(pal.base1),
            2,
        );
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

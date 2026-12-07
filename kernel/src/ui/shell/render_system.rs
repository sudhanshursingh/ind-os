//! Screen renderers for About Device, Lock Screen, Power Options, Hardware Diagnostics, Display Test, and Touch Test.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    draw_about_kv_row, find_target_by_action, format_count_label, render_screen_title,
    render_viewport_footer,
};
use crate::ui::clock::{format_date_and_tz, format_time_hhmm, DateTime};
use crate::ui::components::{
    draw_brand_spectrum_bar, draw_elevated_card, draw_line_segment, draw_mono_string,
    draw_pill_badge, draw_pill_button, draw_rounded_ring, draw_status_state_card, draw_string_aa,
    draw_string_centered_aa, fill_rounded_rect, fixed_ascii_str, format_bytes_hex_buf,
    format_deci_c_buf, format_hex32_buf, format_hex64_buf, format_mmss, format_u64_buf,
    ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::font::{draw_app_icon, draw_hero_digits_aa, draw_icon, measure_str_px, AppIconKind, IconKind};
use crate::ui::notifications::AisSafetyMode;
use crate::ui::settings_store::{ConsentScope, PersistencePosture};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, RADIUS_L, RADIUS_M, RADIUS_XL, SCREEN_MARGIN_X,
    viewport_span_h,
};

pub(super) fn render_about<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Consolidated Hardware, Storage & Platform Health"),
        ui,
        pal,
    );

    // 1. Device Identity Card (`y = 196..476`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 196, CONTENT_W, 280, RADIUS_XL, pal.base1, false, false, pal);
    draw_app_icon(surf, SCREEN_MARGIN_X + 28, 222, 92, AppIconKind::AboutIndOs, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 144, 224, "Ind OS  -  Moto G60 (hanoip)", pal.text0, pal.base1, sc.min(3));
    draw_brand_spectrum_bar(surf, SCREEN_MARGIN_X + 144, 274, 176, 4);
    draw_pill_badge(surf, SCREEN_MARGIN_X + 336, 258, 36, "Pure Ind Native", pal.accent_soft, pal.cyan, 2);
    surf.fill_rect(SCREEN_MARGIN_X + 28, 326, CONTENT_W - 56, 1, pal.border_subtle);
    draw_about_kv_row(surf, 338, "Platform / Panel", "SM7150 (SD732G) | 1080x2460", pal.text1, pal.base1, true, pal);
    draw_about_kv_row(surf, 408, "Kernel Build / FW", snap.build_hash, pal.accent, pal.base1, false, pal);

    // 2. Consolidated Live Hardware & Sensors Card (`y = 496..1184`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 496, CONTENT_W, 688, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 518, "Hardware & Peripherals", pal.text0, pal.base1, sc);
    let mut tbuf = [0u8; 12];
    let (therm_val, therm_col) = if snap.tsens_probed_ok {
        if let Some(dc) = snap.tsens0_deci_c {
            (format_deci_c_buf(dc, &mut tbuf), pal.ok)
        } else {
            (snap.tsens_status_label, pal.warn)
        }
    } else {
        ("Unavailable (TSENS unprobed)", pal.warn)
    };
    draw_about_kv_row(surf, 578, "Thermal (TSENS0)", therm_val, therm_col, pal.base1, true, pal);

    let touch_col = if snap.touch_ap_ready { pal.ok } else { pal.saffron };
    draw_about_kv_row(surf, 652, "Touch (ILI7807S)", snap.touch_stage, touch_col, pal.base1, true, pal);

    let bl_col = if snap.display_verified { pal.text0 } else { pal.text1 };
    draw_about_kv_row(surf, 726, "Display / Backlight", snap.backlight_hw_label, bl_col, pal.base1, true, pal);
    let mut bbuf = [0u8; 40];
    let (bat_lbl, bat_col) = if snap.battery.telemetry_valid {
        let mut pct_b = [0u8; 12];
        let p = crate::ui::battery::format_battery_badge(&snap.battery, &mut pct_b);
        let pos = {
            let mut n = 0usize;
            for &b in p.as_bytes() {
                if n < bbuf.len() {
                    bbuf[n] = b;
                    n += 1;
                }
            }
            for &b in b" - ".iter() {
                if n < bbuf.len() {
                    bbuf[n] = b;
                    n += 1;
                }
            }
            for &b in snap.battery.charging_state.label().as_bytes() {
                if n < bbuf.len() {
                    bbuf[n] = b;
                    n += 1;
                }
            }
            n
        };
        let col = if snap.battery.alert_level == crate::ui::battery::BatteryAlertLevel::Normal {
            pal.ok
        } else {
            pal.warn
        };
        (core::str::from_utf8(&bbuf[..pos]).unwrap_or("--%"), col)
    } else {
        ("Unavailable", pal.warn)
    };
    draw_about_kv_row(surf, 800, "Battery", bat_lbl, bat_col, pal.base1, true, pal);
    draw_about_kv_row(
        surf,
        874,
        "Audio",
        snap.audio_status_label,
        if snap.audio_driver_ready { pal.ok } else { pal.warn },
        pal.base1,
        true,
        pal,
    );
    draw_about_kv_row(
        surf,
        948,
        "Haptics",
        snap.haptics_status_label,
        if snap.haptics_driver_ready { pal.ok } else { pal.warn },
        pal.base1,
        true,
        pal,
    );
    let mut mbuf = [0u8; 40];
    let ram_val = if snap.total_ram_mb > 0 {
        format_count_label("", snap.total_ram_mb as usize, " MiB LPDDR4X", &mut mbuf)
    } else {
        "Unprobed (Host preview)"
    };
    draw_about_kv_row(surf, 1022, "Memory (DRAM)", ram_val, pal.text1, pal.base1, true, pal);
    let mut ubuf = [0u8; 8];
    draw_about_kv_row(surf, 1096, "System Uptime", format_mmss(snap.uptime_sec, &mut ubuf), pal.accent, pal.base1, false, pal);

    // 3. Storage, Persistence & Wireless Readiness (`y = 1204..1600`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1204, CONTENT_W, 396, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1226, "Storage, Integrity & Wireless", pal.text0, pal.base1, sc);
    draw_about_kv_row(
        surf,
        1286,
        "IndFS Persistence",
        ui.settings.persistence_posture().detail_label(),
        if snap.ufs_rw_persistent { pal.ok } else { pal.saffron },
        pal.base1,
        true,
        pal,
    );
    let mut cbuf = [0u8; 19];
    let c_hex = format_hex64_buf(ui.settings.checksum(), &mut cbuf);
    draw_about_kv_row(surf, 1360, "Settings Checksum", c_hex, if ui.settings.verify_integrity() { pal.ok } else { pal.alert }, pal.base1, true, pal);
    draw_about_kv_row(
        surf,
        1434,
        "Wi-Fi",
        snap.wifi_status_label,
        if snap.wifi_driver_ready { pal.ok } else { pal.text1 },
        pal.base1,
        true,
        pal,
    );
    draw_about_kv_row(
        surf,
        1508,
        "Bluetooth",
        snap.bt_status_label,
        if snap.bt_driver_ready { pal.ok } else { pal.text1 },
        pal.base1,
        false,
        pal,
    );

    // 4. Shared Condition Card (`y = 1624..2044`)
    if snap.wifi_hw_initializing || snap.bt_hw_initializing {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            1624,
            CONTENT_W,
            420,
            UiConditionKind::Loading,
            "Wireless Radios Starting",
            "Wi-Fi and Bluetooth radios are initializing",
            Some("Check Developer Diagnostics for radio telemetry"),
            sc,
            pal,
        );
    } else if !snap.tsens_probed_ok || snap.total_ram_mb == 0 {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            1624,
            CONTENT_W,
            420,
            UiConditionKind::Unavailable,
            "Partial Hardware Telemetry",
            "Battery fuel gauge pending; probed subsystems shown accurately",
            Some("Use Developer Diagnostics below for low-level bus dumps"),
            sc,
            pal,
        );
    } else {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            1624,
            CONTENT_W,
            420,
            UiConditionKind::Empty,
            "No Active System Faults",
            "Probed display, touch, thermal & storage subsystems are nominal",
            Some("Tap Developer Diagnostics below for low-level bus dumps"),
            sc,
            pal,
        );
    }

    // 5. Bottom Action Row (`y = 2088..2192`) + Unified Footer (`VIEWPORT_FOOTER_Y`)
    if let Some((idx, diag_btn)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)) {
        draw_pill_button(
            surf,
            diag_btn.x as usize,
            diag_btn.y as usize,
            diag_btn.w as usize,
            diag_btn.h as usize,
            RADIUS_M,
            diag_btn.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, pwr_btn)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::PowerOptions)) {
        draw_pill_button(
            surf,
            pwr_btn.x as usize,
            pwr_btn.y as usize,
            pwr_btn.w as usize,
            pwr_btn.h as usize,
            RADIUS_M,
            pwr_btn.label,
            ButtonRole::Primary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_lock_screen<S: PixelSurface + ?Sized>(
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
    let tz = ui.settings.timezone();
    let is_24h = ui.settings.clock_24h();

    // Isolated lock header with Ind OS emblem
    crate::ui::logo::draw_indos_logo_scaled(
        surf,
        (HANOIP_WIDTH - 96) / 2,
        118,
        96,
        75,
        pal.base0,
        None,
    );
    draw_pill_badge(
        surf,
        SCREEN_MARGIN_X,
        214,
        42,
        "Locked  -  Ind OS",
        pal.surface_alt,
        pal.text0,
        2,
    );
    let (ais_lbl, ais_bg, ais_fg) = match ui.notifications.ais_mode {
        AisSafetyMode::Killed => ("AIS Kill Switch Active", pal.alert, pal.on_accent),
        AisSafetyMode::Restricted => ("AIS Restricted", pal.saffron_soft, pal.saffron),
        AisSafetyMode::Active => ("AIS Active", pal.accent_soft, pal.cyan),
    };
    let ais_w = measure_str_px(ais_lbl, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(ais_w),
        214,
        42,
        ais_lbl,
        ais_bg,
        ais_fg,
        2,
    );

    // Parallax Hero Lock Clock Card (`y = 280..580`) with Liquid Glass depth & smooth ambient orb
    let parallax_y = if ui.active_gesture == ActiveGestureKind::BottomNav {
        (-(ui.motion.container_transform().2.abs() / 4)).max(-36)
    } else {
        0
    };
    let card_y = (280i32 + parallax_y).max(120) as usize;
    let lock_glass = crate::ui::surfaces::GlassMaterial::card(pal, 1);
    let card_bg = crate::ui::components::mix_rgb(lock_glass.base_tint, pal.base0, lock_glass.tint_alpha as u32);
    crate::ui::surfaces::draw_liquid_glass_rect(
        surf,
        SCREEN_MARGIN_X,
        card_y,
        CONTENT_W,
        300,
        RADIUS_XL,
        &lock_glass,
        0,
        parallax_y,
        if ui.active_gesture == ActiveGestureKind::BottomNav { 900 } else { 0 },
        pal.base0,
    );
    crate::ui::surfaces::draw_ambient_orb(
        surf,
        860,
        card_y + 128,
        116,
        crate::ui::surfaces::lerp_color(card_bg, pal.cyan, 380),
        card_bg,
        14,
    );
    draw_brand_spectrum_bar(surf, SCREEN_MARGIN_X + 24, card_y + 36, 8, 228);
    draw_string_aa(surf, SCREEN_MARGIN_X + 54, card_y + 32, tz.label(), pal.cyan, card_bg, 2);
    if wall_src.is_valid_wall_clock() {
        let dt = DateTime::from_unix_sec(wall_epoch, tz.offset_sec());
        let mut clk_buf = [0u8; 12];
        let clk = format_time_hhmm(dt, is_24h, false, &mut clk_buf);
        let digits_w = draw_hero_digits_aa(
            surf,
            SCREEN_MARGIN_X + 54,
            card_y + 84,
            114,
            64,
            16,
            18,
            clk,
            pal.text0,
            pal.cyan,
            Some(card_bg),
        );
        if !is_24h {
            let ampm = if dt.hour < 12 { "AM" } else { "PM" };
            draw_pill_badge(
                surf,
                (SCREEN_MARGIN_X + 68 + digits_w).min(SCREEN_MARGIN_X + CONTENT_W - 96),
                card_y + 100,
                42,
                ampm,
                pal.accent_soft,
                pal.cyan,
                2,
            );
        }
        let mut date_buf = [0u8; 48];
        let date_str = format_date_and_tz(dt, tz, &mut date_buf);
        draw_string_aa(surf, SCREEN_MARGIN_X + 54, card_y + 222, date_str, pal.text1, card_bg, 2);
    } else {
        let _ = draw_hero_digits_aa(
            surf,
            SCREEN_MARGIN_X + 54,
            card_y + 84,
            114,
            64,
            16,
            18,
            "--:--",
            pal.text0,
            pal.cyan,
            Some(card_bg),
        );
        let mut ubuf = [0u8; 8];
        draw_string_aa(surf, SCREEN_MARGIN_X + 54, card_y + 222, format_mmss(snap.uptime_sec, &mut ubuf), pal.text1, card_bg, 2);
    }

    // Staggered Isolated Lock Posture Summary Card (`y = 616..976`)
    let (lock_sy, _) = ui.motion.stagger_child(1);
    let post_y = (616usize).saturating_add(lock_sy.max(0) as usize);
    let post_glass = crate::ui::surfaces::GlassMaterial::card(pal, 0);
    let post_bg = crate::ui::components::mix_rgb(post_glass.base_tint, pal.base0, post_glass.tint_alpha as u32);
    crate::ui::surfaces::draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, post_y, CONTENT_W, 360, RADIUS_L, &post_glass, 0, 0, 0, pal.base0);
    draw_icon(surf, SCREEN_MARGIN_X + 30, post_y + 30, 34, IconKind::Lock, pal.accent);
    draw_string_aa(surf, SCREEN_MARGIN_X + 80, post_y + 32, "Lock Posture Protected", pal.text0, post_bg, sc);
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 30,
        post_y + 96,
        "Notifications, Quick Settings, and app launcher stay isolated while locked.",
        pal.text1,
        post_bg,
        2,
    );
    surf.fill_rect(SCREEN_MARGIN_X + 30, post_y + 156, CONTENT_W - 60, 1, pal.border_subtle);
    let notif_priv = if ui.notifications.unread_visible_count() > 0 {
        "Notification previews hidden until unlock"
    } else {
        "No unread alerts queued"
    };
    draw_about_kv_row(surf, post_y + 172, "Notification Privacy", notif_priv, pal.text0, post_bg, true, pal);
    let touch_priv = if snap.touch_ap_ready { "Active & ready" } else { "Initializing touch" };
    draw_about_kv_row(surf, post_y + 238, "Touch Input", touch_priv, if snap.touch_ap_ready { pal.ok } else { pal.saffron }, post_bg, true, pal);
    let next_alarm_lock = if let Some(ra) = ui.alarms.active_ringing() {
        ra.label_str()
    } else if let Some((_, _, nh, nm)) = ui.alarms.next_alarm(
        wall_epoch,
        wall_src.is_valid_wall_clock(),
        tz.offset_sec(),
    ) {
        let mut e = crate::ui::alarm::AlarmEntry::empty();
        e.hour = nh;
        e.minute = nm;
        let mut tb = [0u8; 10];
        let _ = e.format_time(is_24h, &mut tb);
        "Scheduled (Active OS)"
    } else {
        "No alarm scheduled"
    };
    draw_about_kv_row(
        surf,
        post_y + 300,
        "Clock Alarms",
        next_alarm_lock,
        if ui.alarms.active_ringing().is_some() { pal.alert } else { pal.text0 },
        post_bg,
        false,
        pal,
    );

    // Optional clear notice card when Emergency Info triggered (`y = 996`)
    if ui.status_banner.contains("unavailable") || ui.status_banner.contains("Unavailable") {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            996,
            CONTENT_W,
            192,
            UiConditionKind::Unavailable,
            "Emergency Cellular Dialer Pending",
            ui.status_banner,
            Some("Modem calling radio not yet active"),
            sc,
            pal,
        );
    } else {
        draw_string_centered_aa(surf, 80, 1648, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
    }

    if ui.music.is_playing || ui.music.is_paused {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 1220, CONTENT_W, 184, RADIUS_L, pal.base1, false, false, pal);
        let m_title = ui.music.current_track().map(|t| t.title_str()).unwrap_or("Music Player");
        let m_sub = if ui.music.is_playing { "Playing audio" } else { "Paused" };
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1244, m_title, pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1298, m_sub, pal.cyan, pal.base1, 2);
        crate::ui::surfaces::draw_waveform_bars(
            surf,
            668,
            1244,
            340,
            48,
            &snap.audio_spectrum_bands,
            pal.cyan,
            pal.saffron,
            ui.music.is_playing,
            pal,
        );
        for &(act, role) in &[
            (UiAction::MusicPrev, ButtonRole::Secondary),
            (UiAction::MusicPlayPause, ButtonRole::Primary),
            (UiAction::MusicNext, ButtonRole::Secondary),
        ] {
            if let Some((idx, t)) = find_target_by_action(targets, act) {
                let lbl = if act == UiAction::MusicPlayPause {
                    if ui.music.is_playing { "Pause" } else { "Play" }
                } else {
                    t.label
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
        }
    }

    // Interactive Lock Screen Controls (`y = 1440..2080`)
    if let Some(ra) = ui.alarms.active_ringing() {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 1444, CONTENT_W, 116, RADIUS_L, pal.alert, false, false, pal);
        let mut ab = [0u8; 10];
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1468, "ALARM RINGING", pal.on_accent, pal.alert, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1514, ra.label_str(), pal.on_accent, pal.alert, 2);
        let hm_s = ra.format_time(is_24h, &mut ab);
        let hm_w = measure_str_px(hm_s, sc);
        draw_string_aa(surf, (SCREEN_MARGIN_X + CONTENT_W - 28).saturating_sub(hm_w), 1472, hm_s, pal.on_accent, pal.alert, sc);
        for &(act, role) in &[
            (UiAction::AlarmSnoozeRinging, ButtonRole::Secondary),
            (UiAction::AlarmDismissRinging, ButtonRole::Primary),
        ] {
            if let Some((idx, t)) = find_target_by_action(targets, act) {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
        }
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::UnlockDevice) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_L,
            "Unlock Ind OS  (or swipe up)",
            ButtonRole::Primary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenConfirmModal(ConfirmModalKind::AisLockdown)) {
        let role = if ui.notifications.ais_mode == AisSafetyMode::Killed {
            ButtonRole::Secondary
        } else {
            ButtonRole::Destructive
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
    if let Some((idx, t)) = find_target_by_action(
        targets,
        UiAction::ShowUnavailable("Emergency cellular dialer unavailable: modem driver pending"),
    ) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::PowerOptions)) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
}

pub(super) fn render_power_options<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Controlled Power, Restart & Session Lock"),
        ui,
        pal,
    );

    if let Some(is_reboot) = ui.power_handoff_requested {
        let (title, detail, hint) = if is_reboot {
            (
                "PSCI Warm Restart Requested",
                "IndFS flushed; waiting on platform PSCI_SYSTEM_RESET handoff",
                Some("Hardware reset has not completed if host UI remains active"),
            )
        } else {
            (
                "PSCI Power-Off Requested",
                "Shutdown requested; hardware power loss is NOT confirmed here",
                Some("Physical PMIC cut depends on firmware PSCI_SYSTEM_OFF execution"),
            )
        };
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            204,
            CONTENT_W,
            220,
            UiConditionKind::Loading,
            title,
            detail,
            hint,
            sc,
            pal,
        );
    } else {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 204, CONTENT_W, 434, RADIUS_XL, pal.base1, false, false, pal);
        draw_icon(surf, SCREEN_MARGIN_X + 28, 232, 42, IconKind::Power, pal.accent);
        draw_string_aa(surf, SCREEN_MARGIN_X + 86, 238, "Safe Power Management", pal.text0, pal.base1, sc);
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            302,
            "Opening this menu does not restart or power off your device.",
            pal.text1,
            pal.base1,
            2,
        );
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            346,
            "Every destructive action opens a dismissible confirmation dialog.",
            pal.text1,
            pal.base1,
            2,
        );
        surf.fill_rect(SCREEN_MARGIN_X + 28, 404, CONTENT_W - 56, 1, pal.border_subtle);
        let mut pbat_buf = [0u8; 40];
        let pbat_lbl = if ui.battery.telemetry_valid {
            let mut pb = [0u8; 12];
            let pct_s = crate::ui::battery::format_battery_badge(&ui.battery, &mut pb);
            let mut f = FixedDiagBuf::new(&mut pbat_buf);
            f.push_str(pct_s);
            f.push_str(" | ");
            f.push_str(ui.battery.charging_state.label());
            f.finish()
        } else {
            ui.battery.status_summary
        };
        draw_about_kv_row(
            surf,
            420,
            "Battery Status",
            pbat_lbl,
            if ui.battery.telemetry_valid { pal.text0 } else { pal.warn },
            pal.base1,
            true,
            pal,
        );
        draw_about_kv_row(
            surf,
            486,
            "Storage Posture",
            ui.settings.persistence_posture().detail_label(),
            pal.text0,
            pal.base1,
            true,
            pal,
        );
        draw_about_kv_row(
            surf,
            552,
            "Session Lock State",
            if ui.locked { "Locked" } else { "Unlocked" },
            if ui.locked { pal.saffron } else { pal.ok },
            pal.base1,
            false,
            pal,
        );
    }

    if let Some((idx, t)) = find_target_by_action(targets, UiAction::RestartDevice) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_L,
            t.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::ShutdownDevice) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_L,
            t.label,
            ButtonRole::Destructive,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::LockDevice) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::NavBack) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            ButtonRole::Primary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    draw_elevated_card(surf, SCREEN_MARGIN_X, 684, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 720, "Storage Flush & Boot Recovery Assurance", pal.text0, pal.base1, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 782, "All settings, messages, alarms & notes sync cleanly before PSCI handoff.", pal.text1, pal.base1, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 840, "Recovery partitions remain protected and untouched on restart.", pal.cyan, pal.base1, 2);

    draw_elevated_card(surf, SCREEN_MARGIN_X, 1328, CONTENT_W, viewport_span_h(1328), RADIUS_L, pal.surface_alt, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1372, "PSCI Firmware Handoff Policy", pal.text0, pal.surface_alt, sc);
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 28,
        1436,
        "Confirming Restart or Power Off flushes IndFS WAL before firmware PSCI call.",
        pal.text1,
        pal.surface_alt,
        2,
    );
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 28,
        1504,
        "Hardware reset & power-down require explicit confirmation in the popup dialog.",
        pal.cyan,
        pal.surface_alt,
        2,
    );
    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_diagnostics<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        "Developer Diagnostics",
        Some(if ui.diag_ufs_page {
            if snap.ufs_rw_persistent {
                "UFS registers, partition bounds & memory map"
            } else {
                "UFS U0-B DMA & memory map (Read-Only)"
            }
        } else {
            "Storage, Write Guard, Touch & SoC telemetry"
        }),
        ui,
        pal,
    );

    if !ui.is_scope_enforced(ConsentScope::DevDiagnostics) {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            260,
            CONTENT_W,
            224,
            UiConditionKind::Unavailable,
            "Developer Telemetry Revoked",
            "Enable DevDiagnostics in Privacy & Consents to inspect telemetry",
            Some("SoC registers, SPI RX buffers, and HW reprobe remain blocked"),
            ui.text_scale().body_scale(),
            pal,
        );
        return;
    }

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for &(act, is_ufs_primary) in &[
        (UiAction::ReprobeTouchIc, false),
        (UiAction::OpenScreen(ShellScreen::TouchTest), false),
        (UiAction::ToggleDiagUfsPage, true),
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            let role = if ui.diag_ufs_page == is_ufs_primary
                && (is_ufs_primary || act == UiAction::ReprobeTouchIc)
            {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label,
                role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    if ui.diag_ufs_page {
        render_diagnostics_ufs_u0b(surf, ui, snap, pal);
        return;
    }

    let mut b_up = [0u8; 20];
    let mut b_blk = [0u8; 20];
    let mut b_pid = [0u8; 10];
    let mut b_fw = [0u8; 10];
    let mut b_core = [0u8; 10];
    let mut b_prt = [0u8; 10];
    let mut b_ok = [0u8; 20];
    let mut b_err = [0u8; 20];
    let mut b_edg = [0u8; 20];
    let mut b_lx = [0u8; 20];
    let mut b_ly = [0u8; 20];
    let mut b_f3 = [0u8; 24];
    let mut b_r24 = [0u8; 24];
    let mut b_r22 = [0u8; 24];
    let mut b_r21 = [0u8; 24];
    let mut b_ram = [0u8; 20];
    let mut b_frq = [0u8; 20];
    let mut b_tck = [0u8; 20];
    let mut b_diag = [0u8; 64];

    // Panel 1 (`y = 304..872`, h=568): UFS Storage, Persistence, Partition Policy & Write Guard
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 568, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 322, "UFS Storage, Persistence & Write Guard", pal.accent, pal.base1, 2);
    let (src_badge, src_fg) = if snap.ufs_data_live && snap.ufs_rw_persistent {
        ("LIVE HW: RW GPT", pal.ok)
    } else if snap.ufs_data_live && snap.ufs_probed_ok {
        ("LIVE HW: RO GUARD", pal.warn)
    } else if snap.ufs_data_live {
        ("LIVE HW: GATED", pal.warn)
    } else if snap.ufs_probed_ok {
        ("CACHED PROBE", pal.warn)
    } else {
        ("HW UNAVAILABLE", pal.warn)
    };
    let src_w = crate::ui::font::measure_str_px(src_badge, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(src_w),
        316,
        34,
        src_badge,
        pal.surface_alt,
        src_fg,
        2,
    );

    // A. UFS Status
    let ufs_ver_maj = (snap.ufs_ver >> 8) & 0xFF;
    let ufs_ver_min = (snap.ufs_ver >> 4) & 0x0F;
    let ufs_dp = (snap.ufs_hcs & 1) != 0;
    let ufs_hce_on = (snap.ufs_hce & 1) != 0;
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if !snap.ufs_data_live && !snap.ufs_probed_ok {
            f.push_str(snap.ufs_handoff_label);
        } else {
            f.push_str(if snap.ufs_rw_persistent { "RW ACTIVE | " } else if snap.ufs_probed_ok { "RO PROBE  | " } else { "GATED     | " });
            f.push_str("UFSHCI ");
            f.push_u64(ufs_ver_maj as u64);
            f.push_byte(b'.');
            f.push_u64(ufs_ver_min as u64);
            f.push_str(" HCE=");
            f.push_u64(u64::from(ufs_hce_on));
            f.push_str(" DP=");
            f.push_u64(u64::from(ufs_dp));
        }
        draw_mono_string(surf, 60, 368, "UFS STATUS:", pal.text1, 2);
        draw_mono_string(
            surf,
            232,
            368,
            f.finish(),
            if snap.ufs_rw_persistent || snap.ufs_probed_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 408, "OWNER/SRC :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(snap.ufs_ownership_label);
        f.push_str(if snap.ufs_data_live { " [LIVE MMIO]" } else { " [NO HW IO]" });
        draw_mono_string(
            surf,
            232,
            408,
            f.finish(),
            if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
            2,
        );
    }

    // B. Persistence Posture
    let boot_num = snap.ufs_persist_boot_count.max(ui.persisted_boot_count);
    let persist_ok = snap.persist_mounted
        && ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent;
    draw_mono_string(surf, 60, 452, "PERSIST   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if persist_ok {
            f.push_str("IndFS Active | Boot #");
            f.push_u64(boot_num.max(1));
            f.push_str(if snap.persist_restored_existing {
                " | Restored"
            } else {
                " | Fresh Format"
            });
        } else if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
            f.push_str("Posture=IndFS (Mount Pending)");
        } else {
            f.push_str("RAM-Only Fallback (Volatile, 0 Saved)");
        }
        draw_mono_string(
            surf,
            232,
            452,
            f.finish(),
            if persist_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 492, "RETENTION :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(ui.settings.persistence_posture().short_label());
        f.push_str(" | Saves:");
        f.push_u64(ui.persist_save_seq as u64);
        f.push_str(" | ");
        f.push_str(snap.ufs_persist_note);
        draw_mono_string(surf, 232, 492, f.finish(), pal.text0, 2);
    }

    // C. Partition Protection Policy
    surf.fill_rect(60, 536, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 550, "ALLOW PART:", pal.text1, 2);
    draw_mono_string(surf, 232, 550, "indos_persist, kpan, last_parti* (>=2MiB)", pal.ok, 2);
    draw_mono_string(surf, 60, 590, "DENY PART :", pal.text1, 2);
    draw_mono_string(surf, 232, 590, "*_b SlotB, xbl/abl, modemst, persist, meta", pal.alert, 2);
    draw_mono_string(surf, 60, 630, "POLICY    :", pal.text1, 2);
    draw_mono_string(
        surf,
        232,
        630,
        if snap.ufs_rw_persistent {
            "Partition-Scoped LBA Clamp (Non-SlotB Only)"
        } else {
            "Fail-Closed Read-Only Guard (0 NAND Writes)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );

    // D. Write Guard / FLASH GUARD
    surf.fill_rect(60, 674, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 688, "FLASH GRD :", pal.text1, 2);
    let (fg_lbl, fg_col) = if snap.ufs_rw_persistent && !snap.ufs_ro_guard {
        ("SCOPED RW ARMED (BOUNDED)", pal.ok)
    } else if snap.ufs_ro_guard {
        ("LOCKED RO GUARD (0 WRITES)", pal.warn)
    } else {
        ("FAULT / UNVERIFIED GUARD", pal.alert)
    };
    draw_mono_string(surf, 232, 688, fg_lbl, fg_col, 2);

    draw_mono_string(surf, 60, 728, "ALLOW SCP :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if snap.ufs_rw_persistent {
            let pname_len = snap.ufs_persist_part_name_len.min(snap.ufs_persist_part_name.len());
            let pname = core::str::from_utf8(&snap.ufs_persist_part_name[..pname_len]).unwrap_or("part");
            f.push_str("LUN");
            f.push_u64(snap.ufs_persist_lun as u64);
            f.push_byte(b' ');
            f.push_str(pname);
            f.push_str(" [");
            f.push_u64(snap.ufs_persist_start_lba);
            f.push_str("..");
            f.push_u64(snap.ufs_persist_start_lba.saturating_add(snap.ufs_persist_blocks));
            f.push_str("] (");
            f.push_u64(snap.ufs_persist_blocks);
            f.push_str(" blks)");
        } else {
            f.push_str("NONE (All Physical Writes Blocked)");
        }
        draw_mono_string(surf, 232, 728, f.finish(), if snap.ufs_rw_persistent { pal.ok } else { pal.warn }, 2);
    }

    draw_mono_string(surf, 60, 768, "DENY SCP  :", pal.text1, 2);
    draw_mono_string(surf, 232, 768, "All other LUNs & LBAs outside target scope", pal.text0, 2);

    draw_mono_string(surf, 60, 812, "UFS I/O   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str("WR:");
        f.push_u64(snap.ufs_persist_writes as u64);
        f.push_str(" SYNC:");
        f.push_u64(snap.ufs_persist_syncs as u64);
        f.push_str(" BLK:");
        f.push_u64(snap.ufs_blocked_writes as u64);
        f.push_str(" DSI:");
        f.push_str(if snap.display_verified { "OK" } else { "PEND" });
        draw_mono_string(surf, 232, 812, f.finish(), pal.text0, 2);
    }

    // Panel 2 (`y = 888..1204`, h=316): Touch IC & Build Provenance (`ILI7807S`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 888, CONTENT_W, 316, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 906, "Touch IC & Build Provenance (ILI7807S)", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 948, "BUILD :", pal.text1, 2);
    draw_mono_string(surf, 180, 948, snap.build_hash, pal.text0, 2);
    draw_mono_string(surf, 480, 948, "FW SHA:", pal.text1, 2);
    draw_mono_string(surf, 610, 948, snap.fw_sha_short, pal.ok, 2);
    draw_mono_string(surf, 60, 988, "STAGE :", pal.text1, 2);
    draw_mono_string(surf, 180, 988, snap.touch_stage, if snap.touch_ap_ready { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 560, 988, "UP:", pal.text1, 2);
    draw_mono_string(surf, 620, 988, format_u64_buf(snap.bytes_uploaded as u64, &mut b_up), pal.ok, 2);
    draw_mono_string(surf, 790, 988, "B:", pal.text1, 2);
    draw_mono_string(surf, 830, 988, format_u64_buf(snap.blocks_uploaded as u64, &mut b_blk), pal.ok, 2);
    draw_mono_string(surf, 60, 1028, "NOTE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1028, snap.touch_note, pal.text0, 2);
    draw_mono_string(surf, 60, 1068, "PID   :", pal.text1, 2);
    draw_mono_string(surf, 180, 1068, format_hex32_buf(snap.chip_pid as u64, &mut b_pid), pal.ok, 2);
    draw_mono_string(surf, 480, 1068, "FW VER:", pal.text1, 2);
    draw_mono_string(surf, 610, 1068, format_hex32_buf(snap.fw_ver as u64, &mut b_fw), pal.text0, 2);
    draw_mono_string(surf, 60, 1108, "CORE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1108, format_hex32_buf(snap.core_ver as u64, &mut b_core), pal.text0, 2);
    draw_mono_string(surf, 480, 1108, "PROTO :", pal.text1, 2);
    draw_mono_string(surf, 610, 1108, format_hex32_buf(snap.proto_ver as u64, &mut b_prt), pal.text0, 2);
    draw_mono_string(surf, 60, 1148, "RX F3 :", pal.text1, 2);
    draw_mono_string(surf, 180, 1148, format_bytes_hex_buf(&snap.rx_f3, &mut b_f3), pal.accent, 2);
    draw_mono_string(surf, 480, 1148, "RX 24 :", pal.text1, 2);
    draw_mono_string(surf, 610, 1148, format_bytes_hex_buf(&snap.rx_24[..4], &mut b_r24), pal.text0, 2);

    // Panel 3 (`y = 1220..1744`, h=524): SoC Resources, Interrupts & Sensors
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1220, CONTENT_W, 524, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 1238, "SoC Resources, Interrupts & Sensors", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 1280, "PKT OK:", pal.text1, 2);
    draw_mono_string(surf, 190, 1280, format_u64_buf(snap.pkt_ok as u64, &mut b_ok), pal.ok, 2);
    draw_mono_string(surf, 390, 1280, "ERR:", pal.text1, 2);
    draw_mono_string(surf, 470, 1280, format_u64_buf(snap.pkt_err as u64, &mut b_err), if snap.pkt_err == 0 { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 640, 1280, "EDGES:", pal.text1, 2);
    draw_mono_string(surf, 760, 1280, format_u64_buf(snap.int9_edges as u64, &mut b_edg), pal.ok, 2);
    draw_mono_string(surf, 60, 1320, "LAST X:", pal.text1, 2);
    draw_mono_string(surf, 190, 1320, format_u64_buf(snap.last_touch_x as u64, &mut b_lx), pal.text0, 2);
    draw_mono_string(surf, 390, 1320, "Y:", pal.text1, 2);
    draw_mono_string(surf, 440, 1320, format_u64_buf(snap.last_touch_y as u64, &mut b_ly), pal.text0, 2);
    draw_mono_string(surf, 640, 1320, if snap.last_touch_down { "DOWN" } else { "UP" }, pal.ok, 2);
    draw_mono_string(surf, 760, 1320, if snap.gic_live { "GIC:OK" } else { "GIC:WT" }, if snap.gic_live { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1360, "DTB RAM:", pal.text1, 2);
    draw_mono_string(surf, 200, 1360, format_u64_buf(snap.total_ram_mb, &mut b_ram), pal.text0, 2);
    draw_mono_string(surf, 330, 1360, "MB", pal.text1, 2);
    draw_mono_string(surf, 440, 1360, "CNTFRQ:", pal.text1, 2);
    draw_mono_string(surf, 580, 1360, format_u64_buf(snap.cntfrq_hz, &mut b_frq), pal.text0, 2);
    draw_mono_string(surf, 60, 1400, "TICKS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1400, format_u64_buf(snap.irq_ticks, &mut b_tck), pal.ok, 2);
    draw_mono_string(surf, 440, 1400, "CAP/PL/SM:", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_u64(snap.cap_irq_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.cap_poll_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.sim_events as u64);
        draw_mono_string(surf, 620, 1400, f.finish(), pal.text0, 2);
    }

    draw_mono_string(surf, 60, 1440, "KEYS  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1440, if snap.k58 == 0 { "K58=0" } else { "K58=1" }, pal.text0, 2);
    draw_mono_string(surf, 320, 1440, if snap.vol_down == 0 { "V-=0" } else { "V-=1" }, pal.text0, 2);
    draw_mono_string(surf, 440, 1440, if snap.vol_up == 0 { "V+=0" } else { "V+=1" }, pal.text0, 2);
    draw_mono_string(surf, 560, 1440, "RX22:", pal.text1, 2);
    draw_mono_string(surf, 660, 1440, format_bytes_hex_buf(&snap.rx_22[..4], &mut b_r22), pal.text0, 2);

    draw_mono_string(surf, 60, 1480, "HAL   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1480, if snap.variant_ice_exit { "geni_spi+ilitek (V1 ICE)" } else { "geni_spi+ilitek (V2)" }, pal.text1, 2);

    let mut b_spmi = [0u8; 10];
    let mut b_usb = [0u8; 10];
    let mut b_usb_ds = [0u8; 10];
    let mut b_usb_ev = [0u8; 20];
    let mut b_usb_hs = [0u8; 10];
    let mut b_tmp = [0u8; 12];
    draw_mono_string(surf, 60, 1524, "SPMI  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1524, snap.spmi_status_label, if snap.spmi_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.spmi_probed_ok {
        draw_mono_string(surf, 680, 1524, format_hex32_buf(snap.spmi_arb_ver as u64, &mut b_spmi), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1564, "TSENS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1564, snap.tsens_status_label, if snap.tsens_probed_ok { pal.ok } else { pal.warn }, 2);
    if let Some(deci) = snap.tsens0_deci_c {
        draw_mono_string(surf, 680, 1564, format_deci_c_buf(deci, &mut b_tmp), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1604, "USB   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1604, snap.usb_dwc3_status_label, if snap.usb_dwc3_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.usb_dwc3_probed_ok {
        draw_mono_string(surf, 680, 1604, format_hex32_buf(snap.usb_dwc3_id as u64, &mut b_usb), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1644, "RTC   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1644, snap.pm6150_rtc_status, if snap.wall_source.is_valid_wall_clock() { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1684, "RX 21 :", pal.text1, 2);
    draw_mono_string(surf, 190, 1684, format_bytes_hex_buf(&snap.rx_21[..4], &mut b_r21), pal.text0, 2);
    if snap.usb_dwc3_probed_ok {
        draw_mono_string(surf, 436, 1684, "DS:", pal.text1, 2);
        draw_mono_string(surf, 488, 1684, format_hex32_buf(snap.usb_diag_tuple.0 as u64, &mut b_usb_ds), pal.text0, 2);
        draw_mono_string(surf, 660, 1684, "E:", pal.text1, 2);
        draw_mono_string(surf, 696, 1684, format_u64_buf(snap.usb_evt_irq_cnts.0 as u64, &mut b_usb_ev), pal.text0, 2);
        draw_mono_string(surf, 764, 1684, "H:", pal.text1, 2);
        draw_mono_string(surf, 800, 1684, format_hex32_buf(snap.usb_diag_tuple.3 as u64, &mut b_usb_hs), pal.text0, 2);
    }
    draw_mono_string(surf, 60, 1716, "BATT  :", pal.text1, 2);
    {
        let mut bb_raw = [0u8; 64];
        let mut fb = FixedDiagBuf::new(&mut bb_raw);
        if snap.battery.pmic_probed {
            let mut pb = [0u8; 12];
            fb.push_str(crate::ui::battery::format_battery_badge(&snap.battery, &mut pb));
            if let Some(mv) = snap.battery.vbat_mv {
                fb.push_str(" V=");
                fb.push_u64(mv as u64);
                fb.push_str("mV");
            }
            fb.push_str(" ");
            fb.push_str(snap.battery.charging_source.short_label());
            fb.push_str(" QG:");
            fb.push_hex_byte(snap.battery.qg_status1);
        } else {
            fb.push_str("UNPROBED (HOST/SPMI)");
        }
        draw_mono_string(
            surf,
            190,
            1716,
            fb.finish(),
            if snap.battery.telemetry_valid { pal.ok } else { pal.warn },
            2,
        );
    }

    // Panel 4 (`y = 1760..2266`, h=506): UFS Register Snapshot & Wireless Radio Probes
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1760, CONTENT_W, 506, RADIUS_L, pal.base1, false, false, pal);
    let ufs_p4_title = if snap.ufs_rw_persistent {
        "UFS Registers (Scoped RW) & Wireless"
    } else if snap.ufs_data_live {
        "UFS U0 Registers (Read-Only) & Wireless"
    } else {
        "UFS Registers (Unavailable) & Wireless"
    };
    draw_string_aa(surf, 60, 1778, ufs_p4_title, pal.accent, pal.base1, 2);
    let dtbo_tag = if snap.ufs_dtbo_merged { "DTBO:MERGED" } else { "DT:BASE/NO-DTBO" };
    let dtbo_w = crate::ui::font::measure_str_px(dtbo_tag, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(dtbo_w),
        1772,
        34,
        dtbo_tag,
        pal.surface_alt,
        if snap.ufs_dtbo_merged { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 1824, "HANDOFF:", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        1824,
        snap.ufs_handoff_label,
        if snap.ufs_probed_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_rows = [
        (1868usize, "GDSC:", snap.ufs_gdsc_reg, "CLKS:", snap.ufs_clk_mask as u32, "RST:", snap.ufs_tlmm_rst),
        (1912usize, "HCE:", snap.ufs_hce, "HCS:", snap.ufs_hcs, "VER:", snap.ufs_ver),
        (1956usize, "CAP:", snap.ufs_cap, "UTL:", snap.ufs_utrlba, "RSR:", snap.ufs_utrlrsr),
        (2000usize, "IS :", snap.ufs_is, "DME:", snap.ufs_uecdme, "TM :", snap.ufs_utmrlrsr),
    ];
    let mut b_hx = [0u8; 10];
    for &(ry, l1, v1, l2, v2, l3, v3) in reg_rows.iter() {
        draw_mono_string(surf, 60, ry, l1, pal.text1, 2);
        draw_mono_string(surf, 162, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 386, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 488, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 712, ry, l3, pal.text1, 2);
        draw_mono_string(surf, 804, ry, format_hex32_buf(v3 as u64, &mut b_hx), pal.text0, 2);
    }

    surf.fill_rect(60, 2052, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 2064, "WIFI  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2064,
        snap.wifi_status_label,
        if snap.wifi_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    let mut mac_w = [0u8; 17];
    let mut mac_b = [0u8; 17];
    draw_mono_string(surf, 60, 2096, "W-IPC :", pal.text1, 2);
    if !snap.wifi_driver_ready
        && (snap.pil_diag_tuple.0 != 0 || snap.pil_diag_tuple.1 != 0 || snap.pil_ipc_diag != 0)
    {
        let mut wbuf = [0u8; 64];
        let mut wb = FixedDiagBuf::new(&mut wbuf);
        let (step, smc, pa, _fid) = snap.pil_diag_tuple;
        let (meta_len, hash_w0) = snap.pil_meta_diag;
        let (g_bef, g_aft, ce1_st, prng_st) = snap.pil_gcc_diag;
        if smc == -99 && (g_bef != 0 || g_aft != 0 || ce1_st != 0 || prng_st != 0) {
            wb.push_str("E:-99 V:");
            wb.push_hex_trim32(g_bef);
            wb.push_byte(b'>');
            wb.push_hex_trim32(g_aft);
            wb.push_str(" C:");
            wb.push_hex_trim32(ce1_st);
            wb.push_str(" R:");
            wb.push_hex_trim32(prng_st);
        } else if smc == 0 && snap.pil_ipc_diag != 0 {
            let ipc_code = (snap.pil_ipc_diag >> 16) & 0xFFFF;
            let seg_idx = snap.pil_ipc_diag & 0xFFFF;
            wb.push_str("S");
            wb.push_u64(step as u64);
            wb.push_str(" I:");
            wb.push_u64(ipc_code as u64);
            wb.push_byte(b':');
            wb.push_u64(seg_idx as u64);
            wb.push_str(" P:");
            wb.push_hex_raw32(pa);
            wb.push_str(" L:");
            wb.push_u64(meta_len as u64);
            wb.push_str(" H:");
            wb.push_hex_raw32(hash_w0);
        } else {
            wb.push_str("S");
            wb.push_u64(step as u64);
            wb.push_str(" E:");
            if smc < 0 {
                wb.push_byte(b'-');
                wb.push_u64(smc.unsigned_abs() as u64);
            } else {
                wb.push_u64(smc as u64);
            }
            wb.push_str(" P:");
            wb.push_hex_raw32(pa);
            wb.push_str(" L:");
            wb.push_u64(meta_len as u64);
            wb.push_str(" H:");
            wb.push_hex_raw32(hash_w0);
        }
        draw_mono_string(surf, 196, 2096, wb.finish(), pal.warn, 2);
    } else {
        draw_mono_string(surf, 196, 2096, snap.wifi_stage_detail, pal.text0, 2);
    }
    draw_mono_string(surf, 60, 2128, "BT    :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2128,
        snap.bt_status_label,
        if snap.bt_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 2160, "BT-HW :", pal.text1, 2);
    if !snap.bt_driver_ready && snap.bt_diag_tuple != (0, 0, 0, 0) {
        let mut bbuf = [0u8; 64];
        let mut bb = FixedDiagBuf::new(&mut bbuf);
        let (fw_and_sub, ios_raw, irq_or_evt, st_flags) = snap.bt_diag_tuple;
        let err_c = (st_flags >> 24) & 0x3F;
        let has_evt = ((st_flags >> 30) & 1) != 0;
        let err_sub = (fw_and_sub >> 16) & 0xFF;
        bb.push_str("S");
        bb.push_u64((st_flags & 0xFF) as u64);
        bb.push_str(" E:");
        bb.push_u64(err_c as u64);
        if has_evt {
            bb.push_byte(b'(');
            bb.push_hex_byte(err_sub as u8);
            bb.push_str(") EV:");
            bb.push_hex_raw32(irq_or_evt);
            bb.push_str(" I:");
            bb.push_u64(ios_raw as u64);
            bb.push_str(" T:");
            bb.push_u64(((st_flags >> 8) & 0xFFFF) as u64);
        } else {
            bb.push_str(" R:");
            bb.push_u64((fw_and_sub & 0xFFFF) as u64);
            bb.push_str(" I:");
            bb.push_u64(ios_raw as u64);
            bb.push_str(" Q:");
            bb.push_u64(irq_or_evt as u64);
            bb.push_str(" T:");
            bb.push_u64(((st_flags >> 8) & 0xFFFF) as u64);
        }
        draw_mono_string(surf, 196, 2160, bb.finish(), pal.warn, 2);
    } else {
        draw_mono_string(surf, 196, 2160, snap.bt_stage_detail, pal.text0, 2);
    }
    draw_mono_string(surf, 60, 2192, "RPMH  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2192,
        snap.wireless_power_summary,
        if snap.wifi_power_on || snap.bt_power_on { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 2224, "RPMH2 :", pal.text1, 2);
    if snap.rpmh_diag_tuple != (0, 0, 0, 0) {
        let mut rbuf = [0u8; 64];
        let mut rb = FixedDiagBuf::new(&mut rbuf);
        let (drv, v_tcs, dm, exec_d) = snap.rpmh_diag_tuple;
        rb.push_str("D:");
        rb.push_hex_raw32(drv);
        rb.push_str(" VT:");
        rb.push_hex_raw32(v_tcs);
        rb.push_str(" M:");
        rb.push_hex_raw32(dm);
        rb.push_str(" E:");
        rb.push_hex_raw32(exec_d);
        draw_mono_string(surf, 196, 2224, rb.finish(), pal.text0, 2);
    } else {
        draw_mono_string(surf, 196, 2224, "HOST/UNPROBED", pal.text1, 2);
    }
    let _ = (&mut mac_w, &mut mac_b);
    let _ = sc;
}

struct FixedDiagBuf<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> FixedDiagBuf<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    fn push_byte(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }

    fn push_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            self.push_byte(b);
        }
    }

    fn push_u64(&mut self, v: u64) {
        let mut ub = [0u8; 20];
        self.push_str(format_u64_buf(v, &mut ub));
    }

    fn push_hex_compact(&mut self, v: u64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let hi = (v >> 32) as u32;
        if hi == 0 {
            let mut hx = [0u8; 10];
            self.push_str(format_hex32_buf(v, &mut hx));
            return;
        }
        self.push_str("0x");
        let mut started = false;
        for i in 0..8 {
            let nib = ((hi >> ((7 - i) * 4)) & 0xF) as usize;
            if nib != 0 || started {
                self.push_byte(HEX[nib]);
                started = true;
            }
        }
        self.push_byte(b'_');
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            self.push_byte(HEX[nib]);
        }
    }

    fn push_hex_byte(&mut self, b: u8) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        self.push_byte(HEX[(b >> 4) as usize]);
        self.push_byte(HEX[(b & 0xF) as usize]);
    }

    fn push_hex_raw32(&mut self, v: u32) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            self.push_byte(HEX[nib]);
        }
    }

    fn push_hex_trim32(&mut self, v: u32) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        if v == 0 {
            self.push_byte(b'0');
            return;
        }
        let mut started = false;
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            if nib != 0 || started {
                self.push_byte(HEX[nib]);
                started = true;
            }
        }
    }

    fn push_size_human(&mut self, size: u64) {
        if size >= (1 << 20) {
            self.push_u64(size >> 20);
            self.push_byte(b'M');
        } else {
            self.push_u64(size >> 10);
            self.push_byte(b'K');
        }
    }

    fn finish(self) -> &'a str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

fn format_dma_flags_line(flags: u8, buf: &mut [u8; 42]) -> &str {
    let mut f = FixedDiagBuf::new(buf);
    let yn = |mask: u8| if (flags & mask) != 0 { "Y" } else { "N" };
    f.push_str("1K:");
    f.push_str(yn(DMA_FLAG_ALIGNED_1K));
    f.push_str(" RAM:");
    f.push_str(yn(DMA_FLAG_IN_RAM));
    f.push_str(" RSV:");
    f.push_str(yn(DMA_FLAG_IN_RSV));
    f.push_str(" KMAP:");
    f.push_str(yn(DMA_FLAG_IN_KMAP));
    f.push_str(" AL:");
    f.push_str(yn(DMA_FLAG_IN_ALLOC));
    f.push_str(" DRF:");
    f.push_str(if (flags & DMA_FLAG_UNSAFE_DEREF) != 0 { "NO" } else { "OK" });
    f.finish()
}

fn format_rsv_line<'a>(
    base: u64,
    size: u64,
    flags: Option<u8>,
    lbl: &[u8; 24],
    lbl_len: u8,
    none_msg: &'a str,
    buf: &'a mut [u8; 42],
) -> &'a str {
    if size == 0 {
        return none_msg;
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(fl) = flags {
        let tag = if (fl & DMA_FLAG_RSV_MEMRESERVE) != 0 {
            "MR "
        } else if (fl & DMA_FLAG_RSV_NOMAP) != 0 {
            "NM "
        } else {
            "MP "
        };
        f.push_str(tag);
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    let name = fixed_ascii_str(lbl, lbl_len);
    if !name.is_empty() {
        f.push_byte(b' ');
        f.push_str(name);
    }
    f.finish()
}

fn format_bank_row<'a>(idx: Option<usize>, base: u64, size: u64, buf: &'a mut [u8; 48]) -> &'a str {
    if size == 0 {
        return "NONE";
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(i) = idx {
        f.push_byte(b'0' + ((i / 10) as u8));
        f.push_byte(b'0' + ((i % 10) as u8));
        f.push_str(": ");
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    f.push_str(" (");
    f.push_size_human(size);
    f.push_byte(b')');
    f.finish()
}

fn render_diagnostics_ufs_u0b<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    pal: &ThemePalette,
) {
    let mut b_hx = [0u8; 10];
    let mut b64 = [0u8; 19];
    let mut b_line = [0u8; 42];
    let mut b_bank = [0u8; 48];

    // Card A (`y = 304..818`, h=514): Live UFSHCI Registers & Ownership Verdict
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 514, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(
        surf,
        56,
        320,
        if snap.ufs_rw_persistent {
            "UFS Registers (Scoped RW Armed)"
        } else {
            "UFS U0-B Registers (0 Writes)"
        },
        pal.accent,
        pal.base1,
        2,
    );
    let q_ok = (snap.ufs_hce & 1) != 0 && snap.ufs_utrldbr == 0 && snap.ufs_utmrldbr == 0 && snap.ufs_probed_ok;
    let q_w = crate::ui::font::measure_str_px(snap.ufs_queue_label, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(q_w),
        314,
        34,
        snap.ufs_queue_label,
        pal.surface_alt,
        if q_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_pairs = [
        ("UTRLBA  :", snap.ufs_utrlba, "UTRLBAU :", snap.ufs_utrlbau),
        ("UTRLRSR :", snap.ufs_utrlrsr, "UTRLDBR :", snap.ufs_utrldbr),
        ("UTRLCNR :", snap.ufs_utrlcnr, "HCE     :", snap.ufs_hce),
        ("UTMRLBA :", snap.ufs_utmrlba, "UTMRLBAU:", snap.ufs_utmrlbau),
        ("UTMRLRSR:", snap.ufs_utmrlrsr, "UTMRLDBR:", snap.ufs_utmrldbr),
        ("HCS     :", snap.ufs_hcs, "IS      :", snap.ufs_is),
        ("IE      :", snap.ufs_ie, "VER     :", snap.ufs_ver),
        ("CAP     :", snap.ufs_cap, "GDSC    :", snap.ufs_gdsc_reg),
        ("UECPA   :", snap.ufs_uecpa, "UECDL   :", snap.ufs_uecdl),
        ("UECN    :", snap.ufs_uecn, "UECT    :", snap.ufs_uect),
        ("UECDME  :", snap.ufs_uecdme, "CLKS    :", snap.ufs_clk_mask as u32),
        ("RST_CTL :", snap.ufs_tlmm_rst_ctl, "RST_IO  :", snap.ufs_tlmm_rst),
        ("HCPID   :", snap.ufs_hcpid, "HCMID   :", snap.ufs_hcmid),
    ];
    for (row_idx, &(l1, v1, l2, v2)) in reg_pairs.iter().enumerate() {
        let ry = 362 + row_idx * 34;
        if row_idx == 2 && !snap.ufs_utrlcnr_supported {
            draw_mono_string(surf, 56, ry, "0x64 RSV:", pal.text1, 2);
            draw_mono_string(surf, 236, ry, "UNSUP (VER<3.0)", pal.text1, 2);
        } else {
            draw_mono_string(surf, 56, ry, l1, pal.text1, 2);
            draw_mono_string(surf, 236, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        }
        draw_mono_string(surf, 548, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 728, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
    }

    // Card B (`y = 832..1372`, h=540): 64-bit UTRL/UTMRL DMA classification, reserved bounds & TTBR1 window
    draw_elevated_card(surf, SCREEN_MARGIN_X, 832, CONTENT_W, 540, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 848, "UTRL / UTMRL 64-bit DMA & Bounds", pal.accent, pal.base1, 2);
    let iommu_tag = if snap.ufs_dt_iommus { "IOMMU:PRESENT" } else { "IOMMU:NONE (1:1 PA)" };
    let iommu_w = crate::ui::font::measure_str_px(iommu_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(iommu_w),
        842,
        34,
        iommu_tag,
        pal.surface_alt,
        if snap.ufs_dt_iommus { pal.warn } else { pal.ok },
        2,
    );

    let utrl_64 = ((snap.ufs_utrlbau as u64) << 32) | (snap.ufs_utrlba as u64);
    let utmrl_64 = ((snap.ufs_utmrlbau as u64) << 32) | (snap.ufs_utmrlba as u64);
    draw_mono_string(surf, 56, 890, "UTRL64 :", pal.text1, 2);
    draw_mono_string(surf, 212, 890, format_hex64_buf(utrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 890, snap.ufs_utrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 926, "U_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 926, format_dma_flags_line(snap.ufs_utrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 962, "U_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        962,
        format_bank_row(None, snap.ufs_utrl_ram_base, snap.ufs_utrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 998, "U_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        998,
        format_rsv_line(
            snap.ufs_utrl_rsv_base,
            snap.ufs_utrl_rsv_size,
            if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utrl_rsv_label,
            snap.ufs_utrl_rsv_label_len,
            "NONE (UNRESERVED IN RAM)",
            &mut b_line,
        ),
        if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1034, "U_PREV :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1034,
        format_rsv_line(
            snap.ufs_utrl_prev_base,
            snap.ufs_utrl_prev_size,
            None,
            &snap.ufs_utrl_prev_label,
            snap.ufs_utrl_prev_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1070, "U_NEXT :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1070,
        format_rsv_line(
            snap.ufs_utrl_next_base,
            snap.ufs_utrl_next_size,
            None,
            &snap.ufs_utrl_next_label,
            snap.ufs_utrl_next_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1108, "UTMRL64:", pal.text1, 2);
    draw_mono_string(surf, 212, 1108, format_hex64_buf(utmrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 1108, snap.ufs_utmrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 1144, "T_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 1144, format_dma_flags_line(snap.ufs_utmrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 1180, "T_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1180,
        format_bank_row(None, snap.ufs_utmrl_ram_base, snap.ufs_utmrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 1216, "T_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1216,
        format_rsv_line(
            snap.ufs_utmrl_rsv_base,
            snap.ufs_utmrl_rsv_size,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utmrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utmrl_rsv_label,
            snap.ufs_utmrl_rsv_label_len,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RAM) != 0 {
                "NONE (UNRESERVED IN RAM)"
            } else {
                "NONE"
            },
            &mut b_line,
        ),
        if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1254, "KMAP   :", pal.text1, 2);
    draw_mono_string(surf, 212, 1254, "0x80000000..0x88000000 (128M TTBR1)", pal.text0, 2);

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_alloc_base);
        f.push_str("..");
        f.push_hex_compact(snap.ufs_alloc_base.saturating_add(snap.ufs_alloc_size));
        f.push_str(" C:");
        f.push_hex_compact(snap.ufs_safe_ceiling);
        draw_mono_string(surf, 56, 1290, "ALLOC  :", pal.text1, 2);
        draw_mono_string(surf, 212, 1290, f.finish(), pal.text0, 2);
    }

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_dtb_addr);
        f.push_str("+");
        f.push_hex_compact(snap.ufs_dtb_size);
        f.push_str(if snap.ufs_dtbo_merged { " DTBO:YES" } else { " DTBO:NO" });
        draw_mono_string(surf, 56, 1326, "DTB    :", pal.text1, 2);
        draw_mono_string(surf, 212, 1326, f.finish(), pal.text0, 2);
    }

    // Card C (`y = 1386..1850`, h=464): Runtime `/memory` banks `[0..10)`
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1386, CONTENT_W, 464, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1402, "Runtime /memory Banks (0..9)", pal.accent, pal.base1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_str("BK:");
        f.push_u64(snap.ufs_ram_bank_count as u64);
        f.push_str(" RSV:");
        f.push_u64(snap.ufs_reserved_count as u64);
        f.push_str(" MR:");
        f.push_u64(snap.ufs_memreserve_count as u64);
        let cnt_str = f.finish();
        let cnt_w = crate::ui::font::measure_str_px(cnt_str, 2) + 32;
        draw_pill_badge(
            surf,
            (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(cnt_w),
            1396,
            34,
            cnt_str,
            pal.surface_alt,
            pal.text0,
            2,
        );
    }
    let bank_total = (snap.ufs_ram_bank_count as usize).min(16);
    for row in 0..bank_total.min(10) {
        let (b, s) = snap.ufs_ram_banks[row];
        draw_mono_string(
            surf,
            56,
            1444 + row * 38,
            format_bank_row(Some(row), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    if bank_total == 0 {
        draw_mono_string(surf, 56, 1444, "NO RUNTIME DTB /memory BANKS CAPTURED", pal.warn, 2);
    }

    // Card D (`y = 1864..2238`, h=374): Remaining `/memory` banks, Partition Scope & Retention Summary
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1864, CONTENT_W, 374, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1882, "Partition Protection, Policy & Banks 10..14", pal.accent, pal.base1, 2);
    let ro_tag = if snap.ufs_rw_persistent {
        "RW SCOPED GPT"
    } else if snap.ufs_ro_guard {
        "0 WRITES (RO)"
    } else {
        "GUARD FAULT"
    };
    let ro_w = crate::ui::font::measure_str_px(ro_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(ro_w),
        1876,
        34,
        ro_tag,
        pal.surface_alt,
        if snap.ufs_rw_persistent {
            pal.ok
        } else if snap.ufs_ro_guard {
            pal.warn
        } else {
            pal.alert
        },
        2,
    );
    let rem_rows = bank_total.saturating_sub(10).min(4);
    for r in 0..rem_rows {
        let bi = 10 + r;
        let (b, s) = snap.ufs_ram_banks[bi];
        draw_mono_string(
            surf,
            56,
            1926 + r * 36,
            format_bank_row(Some(bi), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    let policy_y = 1926 + rem_rows * 36;
    draw_mono_string(
        surf,
        56,
        policy_y,
        if snap.ufs_rw_persistent {
            "ALLOW: indos_persist/kpan/last_parti*"
        } else {
            "ALLOW SCP: NONE (RO FLASH GUARD LOCKED)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(
        surf,
        56,
        policy_y + 38,
        "DENY : *_b SlotB, xbl/abl, modemst, persist, meta",
        pal.alert,
        2,
    );
    let mut b_p = [0u8; 48];
    let mut pf = FixedDiagBuf::new(&mut b_p);
    pf.push_str("POSTURE: ");
    pf.push_str(ui.settings.persistence_posture().short_label());
    pf.push_str(" | OWNER: ");
    pf.push_str(snap.ufs_ownership_label);
    draw_mono_string(surf, 56, policy_y + 76, pf.finish(), pal.text0, 2);
}

pub(super) fn render_display_test<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sw = surf.width();
    let _sh = surf.height();
    let pat = ui.display_pattern % 4;

    // Paint true edge-to-edge test surface (`0..sw, MAIN_CANVAS_Y..NAV_BAR_Y`) before overlay chrome.
    let top_y = crate::ui::tokens::MAIN_CANVAS_Y;
    let bot_y = crate::ui::tokens::NAV_BAR_Y;
    let canvas_h = bot_y.saturating_sub(top_y);

    match pat {
        0 => {
            surf.fill_rect(0, top_y, sw, canvas_h, 0xFF06_0911);
            // Major & minor calibration grid (`x = 0..1080`, `y = 104..2332`)
            for gx in (90..sw).step_by(90) {
                surf.fill_rect(gx, top_y, 1, canvas_h, 0xFF1A_263E);
            }
            for gy in (top_y..bot_y).step_by(120) {
                surf.fill_rect(0, gy, sw, 1, 0xFF1A_263E);
            }
        }
        1 => {
            draw_brand_spectrum_bar(surf, 0, top_y, sw, 36);
            let bars = [
                0xFFFF_FFFF, 0xFFFB_BF24, 0xFF22_D3EE, 0xFF10_B981,
                0xFFD9_46EF, 0xFFF4_3F5E, 0xFF25_63EB, 0xFF00_0000,
            ];
            let bw = sw / bars.len();
            for (i, &c) in bars.iter().enumerate() {
                let x = i * bw;
                let w = if i + 1 == bars.len() { sw - x } else { bw };
                surf.fill_rect(x, top_y + 36, w, canvas_h.saturating_sub(36), c);
            }
        }
        2 => {
            let bands = 16usize;
            let bh = canvas_h / bands;
            for b in 0..bands {
                let v = ((b * 255) / (bands - 1)) as u32;
                let y = top_y + b * bh;
                let h = if b + 1 == bands { bot_y - y } else { bh };
                surf.fill_rect(0, y, sw, h, 0xFF00_0000 | (v << 16) | (v << 8) | v);
            }
        }
        _ => {
            let cell = 60usize;
            for y in (top_y..bot_y).step_by(cell) {
                let row = (y - top_y) / cell;
                let h = cell.min(bot_y - y);
                for x in (0..sw).step_by(cell) {
                    let col = x / cell;
                    let w = cell.min(sw - x);
                    let c = if (row + col) % 2 == 0 { 0xFF10_1829 } else { 0xFFD9_E2F2 };
                    surf.fill_rect(x, y, w, h, c);
                }
            }
        }
    }

    // Readability telemetry panel centered clear of grid crosshairs (`y = 320..1080`)
    let box_x = SCREEN_MARGIN_X + 20;
    let box_w = CONTENT_W - 40;
    let box_y = 260usize;
    let box_h = 692usize;
    draw_elevated_card(surf, box_x, box_y, box_w, box_h, RADIUS_L, pal.base1, false, false, pal);

    let pat_lbl = match pat {
        0 => "Mode 1/4: 1080x2460 Edge Calibration",
        1 => "Mode 2/4: Full-Width Color Bars",
        2 => "Mode 3/4: 16-Step Luminance Ramp",
        _ => "Mode 4/4: Touch & Checkerboard Grid",
    };
    draw_string_aa(surf, box_x + 28, box_y + 24, pat_lbl, pal.text0, pal.base1, 3);
    draw_string_aa(
        surf,
        box_x + 28,
        box_y + 78,
        "Verify 4 corner markers, crosshair & edges fill panel cleanly",
        pal.cyan,
        pal.base1,
        2,
    );

    let mut row_y = box_y + 132;
    let mut fmt_line = |lbl: &str, val_str: &str, vcol: u32| {
        draw_mono_string(surf, box_x + 28, row_y, lbl, pal.text1, 2);
        draw_mono_string(surf, box_x + 312, row_y, val_str, vcol, 2);
        row_y += 50;
    };

    fmt_line("PANEL / DSI :", snap.dsi_mode, if snap.display_verified { pal.ok } else { pal.warn });

    let mut fb_b = [0u8; 10];
    let fb_s = format_hex32_buf(snap.disp_active_fb as u64, &mut fb_b);
    let mode_tag = if snap.disp_shadow_active { "SHADOW FB OK" } else { "DIRECT VRAM" };
    fmt_line("SCANOUT FB  :", fb_s, pal.cyan);
    fmt_line("COMPOSITOR  :", mode_tag, if snap.disp_shadow_active { pal.ok } else { pal.warn });

    let mut vb = [0u8; 40];
    let v_w = snap.disp_vig0_out & 0xFFFF;
    let v_h = snap.disp_vig0_out >> 16;
    let vig_str = if snap.disp_vig0_out != 0 {
        format_hw_res_pair(v_w, v_h, &mut vb)
    } else {
        "INACTIVE (0x0)"
    };
    fmt_line("VIG0 OUT    :", vig_str, pal.text0);

    let mut db = [0u8; 40];
    let d_w = snap.disp_dma0_out & 0xFFFF;
    let d_h = snap.disp_dma0_out >> 16;
    let dma_str = if snap.disp_dma0_out != 0 {
        format_hw_res_pair(d_w, d_h, &mut db)
    } else {
        "INACTIVE (0x0)"
    };
    fmt_line("DMA0 OUT    :", dma_str, pal.text0);

    let mut lb = [0u8; 40];
    let l_w = snap.disp_lm0_out & 0xFFFF;
    let l_h = snap.disp_lm0_out >> 16;
    let lm_str = if snap.disp_lm0_out != 0 {
        format_hw_res_pair(l_w, l_h, &mut lb)
    } else {
        "UNPROBED"
    };
    fmt_line("LM0 MIXER   :", lm_str, pal.text0);

    let mut sb = [0u8; 40];
    let st_s = format_count_label("", snap.disp_stride_bytes as usize, " B/row (RGBX8888)", &mut sb);
    fmt_line("ROW STRIDE  :", st_s, pal.cyan);

    let mut tb = [0u8; 40];
    let t_s = format_hw_res_pair(ui.pointer_x, ui.pointer_y, &mut tb);
    fmt_line("TOUCH (X,Y) :", t_s, if ui.pointer_down { pal.ok } else { pal.saffron });

    let mut mb = [0u8; 40];
    let ram_s = format_count_label("", (snap.free_ram_kib / 1024) as usize, " MiB free DMA", &mut mb);
    fmt_line("FREE RAM    :", ram_s, pal.text1);

    // Subtle badge hints at the 4 corners (`inset past R=103 bezel`)
    draw_pill_badge(surf, 68, top_y + 16, 42, "TL (0,0)", pal.base1, pal.cyan, 2);
    draw_pill_badge(surf, sw - 260, top_y + 16, 42, "TR (1079,0)", pal.base1, pal.cyan, 2);
    draw_pill_badge(surf, 68, 2046, 42, "BL (0,2459)", pal.base1, pal.cyan, 2);
    draw_pill_badge(surf, sw - 284, 2046, 42, "BR (1079,2459)", pal.base1, pal.cyan, 2);

    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for (idx, &t) in targets.iter().enumerate() {
        if t.role == UiRole::CanvasSurface
            || !matches!(t.action, UiAction::PrevDisplayPattern | UiAction::NextDisplayPattern)
        {
            continue;
        }
        draw_pill_button(
            surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label,
            if t.action == UiAction::NextDisplayPattern {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            },
            cap == Some(idx), k_focus == Some(idx), 3, pal,
        );
    }
}

/// Edge-to-edge (`0..1080 x 0..2460`) overlay for Display Calibration drawn ABOVE chrome.
/// Preserves the top cutout test box (`x=460..620, y=12..52`) while lighting all 4 edges & corners.
pub(super) fn render_display_calibration_overlay<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    _snap: &SystemSnapshot,
    pal: &ThemePalette,
) {
    let sw = surf.width();
    let sh = surf.height();
    let edge_c = pal.cyan;
    let corner_c = pal.saffron;
    let mid_c = 0xFFFF_FFFF;

    // 1. Active boundary lines at the literal outermost physical pixel rows & columns
    surf.fill_rect(0, 0, sw, 4, edge_c);
    surf.fill_rect(0, sh - 4, sw, 4, edge_c);
    surf.fill_rect(0, 0, 4, sh, edge_c);
    surf.fill_rect(sw - 4, 0, 4, sh, edge_c);

    // Chrome boundary markers (`y=104`, `y=2332`)
    surf.fill_rect(0, crate::ui::tokens::MAIN_CANVAS_Y, sw, 2, pal.ok);
    surf.fill_rect(0, crate::ui::tokens::NAV_BAR_Y, sw, 2, pal.ok);

    // 2. Full-width horizontal lines & full-height vertical lines
    for &hy in &[615usize, 1230, 1845] {
        let th = if hy == 1230 { 4 } else { 2 };
        let col = if hy == 1230 { corner_c } else { 0xFF38_BDF8 };
        surf.fill_rect(0, hy.saturating_sub(th / 2), sw, th, col);
    }
    // Left/right quarter verticals run full `0..2460`; center line runs below top cutout zone (`>=53`)
    surf.fill_rect(270, 0, 2, sh, 0xFF38_BDF8);
    surf.fill_rect(810, 0, 2, sh, 0xFF38_BDF8);
    surf.fill_rect(538, 0, 4, 10, corner_c);
    surf.fill_rect(538, 54, 4, sh - 54, corner_c);

    // Camera cutout alignment ticks (`x=505..575, y=103` physical bezel check, below y=52 invariant)
    surf.fill_rect(505, 101, 70, 3, pal.alert);

    // 3. Center Crosshair (`540, 1230`)
    let cx = sw / 2;
    let cy = sh / 2;
    surf.fill_rect(cx.saturating_sub(96), cy.saturating_sub(3), 192, 6, mid_c);
    surf.fill_rect(cx.saturating_sub(3), cy.saturating_sub(96), 6, 192, mid_c);
    draw_rounded_ring(surf, cx.saturating_sub(64), cy.saturating_sub(64), 128, 128, 64, 4, pal.cyan);
    draw_rounded_ring(surf, cx.saturating_sub(18), cy.saturating_sub(18), 36, 36, 18, 3, corner_c);

    // 4. Four corner L-markers (`72x72`, thickness `8px` at `(0,0)`, `(sw-1,0)`, `(0,sh-1)`, `(sw-1,sh-1)`)
    let len = 76usize;
    let tk = 8usize;
    // Top-Left
    surf.fill_rect(0, 0, len, tk, corner_c);
    surf.fill_rect(0, 0, tk, len, corner_c);
    // Top-Right
    surf.fill_rect(sw - len, 0, len, tk, corner_c);
    surf.fill_rect(sw - tk, 0, tk, len, corner_c);
    // Bottom-Left
    surf.fill_rect(0, sh - tk, len, tk, corner_c);
    surf.fill_rect(0, sh - len, tk, len, corner_c);
    // Bottom-Right
    surf.fill_rect(sw - len, sh - tk, len, tk, corner_c);
    surf.fill_rect(sw - tk, sh - len, tk, len, corner_c);

    // Live Touch Target Crosshair inside Display Calibration
    if ui.pointer_x > 0 || ui.pointer_y > 0 {
        let tx = (ui.pointer_x as usize).min(sw.saturating_sub(1));
        let ty = (ui.pointer_y as usize).min(sh.saturating_sub(1));
        if ty >= 56 {
            surf.fill_rect(tx.saturating_sub(28), ty.saturating_sub(2), 56, 4, pal.ok);
            surf.fill_rect(tx.saturating_sub(2), ty.saturating_sub(28), 4, 56, pal.ok);
        }
    }
}

fn format_hw_res_pair<'a>(w: u32, h: u32, buf: &'a mut [u8; 40]) -> &'a str {
    let mut b1 = [0u8; 20];
    let mut b2 = [0u8; 20];
    let s1 = format_u64_buf(w as u64, &mut b1);
    let s2 = format_u64_buf(h as u64, &mut b2);
    let mut pos = 0usize;
    for &b in s1.as_bytes() {
        if pos < buf.len() {
            buf[pos] = b;
            pos += 1;
        }
    }
    for &b in b" x " {
        if pos < buf.len() {
            buf[pos] = b;
            pos += 1;
        }
    }
    for &b in s2.as_bytes() {
        if pos < buf.len() {
            buf[pos] = b;
            pos += 1;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("0 x 0")
}

pub(super) fn render_touch_test<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some("Draw continuously across canvas"), ui, pal);

    let mut bx = [0u8; 20];
    let mut by = [0u8; 20];
    let mut bs = [0u8; 20];

    // Minimalist stone status pill (`y = 248..318`)
    fill_rounded_rect(surf, SCREEN_MARGIN_X, 248, CONTENT_W, 70, 35, pal.surface_alt);
    draw_string_aa(surf, 68, 266, "X:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 108, 266, format_u64_buf(ui.pointer_x as u64, &mut bx), pal.text0, 2);
    draw_string_aa(surf, 238, 266, "Y:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 278, 266, format_u64_buf(ui.pointer_y as u64, &mut by), pal.text0, 2);
    draw_string_aa(surf, 430, 266, "Strokes:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 560, 266, format_u64_buf(ui.stroke_count as u64, &mut bs), pal.accent, 2);
    draw_string_aa(surf, 720, 266, ui.status_banner, pal.ok, pal.surface_alt, 2);

    // Expansive soft studio canvas
    let Some(c_tgt) = targets
        .iter()
        .find(|t| t.role == UiRole::CanvasSurface && t.action == UiAction::TouchCanvasSample)
        .copied()
    else {
        return;
    };
    let cx = c_tgt.x as usize;
    let cy = c_tgt.y as usize;
    let cw = c_tgt.w as usize;
    let ch = c_tgt.h as usize;
    draw_elevated_card(surf, cx, cy, cw, ch, RADIUS_L, pal.base1, false, false, pal);

    // Delicate calibration reference dots instead of harsh full lines
    for gy in (cy + 160..cy + ch - 40).step_by(160) {
        for gx in (cx + 160..cx + cw - 40).step_by(160) {
            fill_rounded_rect(surf, gx - 2, gy - 2, 5, 5, 2, pal.border_subtle);
        }
    }

    if ui.trace_count == 0 {
        draw_string_centered_aa(surf, cx, cy, cw, ch, "Touch and drag anywhere inside canvas", pal.text1, pal.base1, 2);
    } else {
        for i in 0..ui.trace_count {
            let p = ui.trace_pts[i];
            let dot_col = if p.is_real_finger { pal.ok } else { pal.accent };
            let px = (p.x as usize).clamp(cx + 8, cx + cw - 8);
            let py = (p.y as usize).clamp(cy + 8, cy + ch - 8);
            if p.connected && i + 1 < ui.trace_count {
                let prev = ui.trace_pts[i + 1];
                let qx = (prev.x as usize).clamp(cx + 8, cx + cw - 8);
                let qy = (prev.y as usize).clamp(cy + 8, cy + ch - 8);
                draw_line_segment(surf, qx, qy, px, py, 9, dot_col);
            } else {
                fill_rounded_rect(surf, px - 6, py - 6, 12, 12, 6, dot_col);
            }
        }
    }

    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    if let Some((c_idx, clr)) = find_target_by_action(targets, UiAction::ClearTouchPad) {
        draw_pill_button(
            surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, 52, clr.label,
            ButtonRole::Secondary, cap == Some(c_idx), k_focus == Some(c_idx), ui.text_scale().body_scale(), pal,
        );
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}


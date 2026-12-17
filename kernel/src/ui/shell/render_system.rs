//! Screen renderers for About Device, Lock Screen, Power Options, Display Test, and Touch Test.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::render_diagnostics::FixedDiagBuf;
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

    // 3. Storage, Persistence, Wireless & Cellular Identity (`y = 1204..1612`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1204, CONTENT_W, 408, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1222, "Storage, Integrity & Wireless", pal.text0, pal.base1, sc);
    draw_about_kv_row(
        surf,
        1280,
        "IndFS Persistence",
        ui.settings.persistence_posture().detail_label(),
        if snap.ufs_rw_persistent { pal.ok } else { pal.saffron },
        pal.base1,
        true,
        pal,
    );
    let mut cbuf = [0u8; 19];
    let c_hex = format_hex64_buf(ui.settings.checksum(), &mut cbuf);
    draw_about_kv_row(surf, 1344, "Settings Checksum", c_hex, if ui.settings.verify_integrity() { pal.ok } else { pal.alert }, pal.base1, true, pal);
    draw_about_kv_row(
        surf,
        1408,
        "Wi-Fi",
        snap.wifi_status_label,
        if snap.wifi_driver_ready { pal.ok } else { pal.text1 },
        pal.base1,
        true,
        pal,
    );
    draw_about_kv_row(
        surf,
        1472,
        "Bluetooth",
        snap.bt_status_label,
        if snap.bt_driver_ready { pal.ok } else { pal.text1 },
        pal.base1,
        true,
        pal,
    );
    let imei_val = if snap.modem_imei_len > 0 {
        core::str::from_utf8(&snap.modem_imei[..(snap.modem_imei_len as usize).min(snap.modem_imei.len())])
            .unwrap_or("IMEI Unavailable")
    } else {
        snap.modem_status_label
    };
    draw_about_kv_row(
        surf,
        1536,
        "Modem / IMEI",
        imei_val,
        if snap.modem_imei_len > 0 || snap.modem_voice_online { pal.ok } else { pal.text1 },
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

    // M9 Live Boot & Touch Checkpoint Telemetry Strip (`y = 2104..2178`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 2104, CONTENT_W, 74, RADIUS_M, pal.base1, false, false, pal);
    {
        let el0_lbl = match snap.m9_el0_stage {
            1 => "RUN",
            2 => "OK",
            3 => "NOGIC",
            _ => "PEND",
        };
        let mut l1 = [0u8; 72];
        let mut f1 = FixedDiagBuf::new(&mut l1);
        f1.push_str("M9 HB:");
        f1.push_u64(snap.m9_loop_hb);
        f1.push_str(" SMP:");
        f1.push_u64(snap.m9_smp_online as u64);
        f1.push_byte(b'/');
        f1.push_u64(snap.m9_smp_discovered as u64);
        f1.push_str(" EL0:");
        f1.push_str(el0_lbl);
        f1.push_str(" TP:");
        f1.push_str(snap.m9_tp_tag);
        f1.push_str(" SCLK:");
        f1.push_u64(snap.sclk_khz as u64);
        draw_mono_string(
            surf,
            SCREEN_MARGIN_X + 20,
            2116,
            f1.finish(),
            if snap.touch_ap_ready { pal.ok } else { pal.saffron },
            2,
        );

        let irq_lbl = if snap.m9_irq240_masked {
            "MASK"
        } else if snap.m9_irq240_on {
            "ON"
        } else {
            "OFF"
        };
        let mut l2 = [0u8; 72];
        let mut f2 = FixedDiagBuf::new(&mut l2);
        f2.push_str("IRQ240:");
        f2.push_str(irq_lbl);
        f2.push_byte(b'/');
        f2.push_u64(snap.m9_irq240_cnt as u64);
        f2.push_str(" REC:");
        f2.push_u64(snap.m9_bus_recov as u64);
        f2.push_str(" PKT:");
        f2.push_u64(snap.pkt_ok as u64);
        f2.push_byte(b'/');
        f2.push_u64(snap.pkt_err as u64);
        f2.push_str(" UX:");
        f2.push_u64(snap.m9_ux_pushes as u64);
        draw_mono_string(surf, SCREEN_MARGIN_X + 20, 2146, f2.finish(), pal.text1, 2);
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
    let clip = surf.clip_rect();
    let (vis0, vis1) = crate::ui::components::clip_y_range(clip, top_y, canvas_h);

    match pat {
        0 => {
            surf.fill_rect(0, top_y + vis0, sw, vis1.saturating_sub(vis0), 0xFF06_0911);
            // Major & minor calibration grid (`x = 0..1080`, `y = 104..2332`)
            for gx in (90..sw).step_by(90) {
                if crate::ui::components::clip_overlaps(clip, gx, top_y, 1, canvas_h) {
                    surf.fill_rect(gx, top_y + vis0, 1, vis1.saturating_sub(vis0), 0xFF1A_263E);
                }
            }
            for gy in (top_y..bot_y).step_by(120) {
                if crate::ui::components::clip_overlaps(clip, 0, gy, sw, 1) {
                    surf.fill_rect(0, gy, sw, 1, 0xFF1A_263E);
                }
            }
        }
        1 => {
            if crate::ui::components::clip_overlaps(clip, 0, top_y, sw, 36) {
                draw_brand_spectrum_bar(surf, 0, top_y, sw, 36);
            }
            let bars = [
                0xFFFF_FFFF, 0xFFFB_BF24, 0xFF22_D3EE, 0xFF10_B981,
                0xFFD9_46EF, 0xFFF4_3F5E, 0xFF25_63EB, 0xFF00_0000,
            ];
            let bw = sw / bars.len();
            for (i, &c) in bars.iter().enumerate() {
                let x = i * bw;
                let w = if i + 1 == bars.len() { sw - x } else { bw };
                if crate::ui::components::clip_overlaps(clip, x, top_y + 36, w, canvas_h.saturating_sub(36)) {
                    surf.fill_rect(x, top_y + 36, w, canvas_h.saturating_sub(36), c);
                }
            }
        }
        2 => {
            let bands = 16usize;
            let bh = canvas_h / bands;
            for b in 0..bands {
                let v = ((b * 255) / (bands - 1)) as u32;
                let y = top_y + b * bh;
                let h = if b + 1 == bands { bot_y - y } else { bh };
                if crate::ui::components::clip_overlaps(clip, 0, y, sw, h) {
                    surf.fill_rect(0, y, sw, h, 0xFF00_0000 | (v << 16) | (v << 8) | v);
                }
            }
        }
        _ => {
            let cell = 60usize;
            let row0 = (vis0 / cell) * cell;
            let mut y = top_y + row0;
            while y < top_y + vis1 {
                let row = (y - top_y) / cell;
                let h = cell.min(bot_y - y);
                for x in (0..sw).step_by(cell) {
                    let col = x / cell;
                    let w = cell.min(sw - x);
                    if crate::ui::components::clip_overlaps(clip, x, y, w, h) {
                        let c = if (row + col) % 2 == 0 { 0xFF10_1829 } else { 0xFFD9_E2F2 };
                        surf.fill_rect(x, y, w, h, c);
                    }
                }
                y += cell;
            }
        }
    }

    // Readability telemetry panel centered clear of grid crosshairs (`y = 260..952`)
    let box_x = SCREEN_MARGIN_X + 20;
    let box_w = CONTENT_W - 40;
    let box_y = 260usize;
    let box_h = 692usize;
    if crate::ui::components::clip_overlaps(clip, box_x, box_y, box_w, box_h) {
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
    let mut rfb = [0u8; 40];
    let eff_hz = ui.settings.refresh_rate().effective_hz(snap.display_hw_hz) as usize;
    let rf_str = if snap.display_hw_hz != 0 {
        format_count_label("MDSS ", snap.display_hw_hz as usize, " Hz / UI OK", &mut rfb)
    } else {
        format_count_label("UI ", eff_hz, " Hz (Host)", &mut rfb)
    };
    fmt_line("REFRESH HZ  :", rf_str, pal.cyan);

    let mut fb_b = [0u8; 10];
    let fb_s = format_hex32_buf(snap.disp_active_fb as u64, &mut fb_b);
    let mode_tag = if snap.disp_shadow_active { "SHADOW FB OK" } else { "DIRECT VRAM" };
    fmt_line("SCANOUT FB  :", fb_s, pal.cyan);
    fmt_line("COMPOSITOR  :", mode_tag, if snap.disp_shadow_active { pal.ok } else { pal.warn });

    let mut vb = [0u8; 40];
    let vig_str = format_dual_pipe_res(snap.disp_vig0_out, snap.disp_vig1_out, "INACTIVE (0x0)", &mut vb);
    fmt_line("VIG0/1 OUT  :", vig_str, pal.text0);

    let mut db = [0u8; 40];
    let dma_str = format_dual_pipe_res(snap.disp_dma0_out, snap.disp_dma1_out, "INACTIVE (0x0)", &mut db);
    fmt_line("DMA0/1 OUT  :", dma_str, pal.text0);

    let mut lb = [0u8; 40];
    let lm_str = format_dual_pipe_res(snap.disp_lm0_out, snap.disp_lm1_out, "UNPROBED", &mut lb);
    fmt_line("LM0/1 MIXER :", lm_str, pal.text0);

    let mut sb = [0u8; 40];
    let st_s = format_count_label("", snap.disp_stride_bytes as usize, " B/row (RGBX8888)", &mut sb);
    fmt_line("ROW STRIDE  :", st_s, pal.cyan);

    let mut tb = [0u8; 40];
    let t_s = format_hw_res_pair(ui.pointer_x, ui.pointer_y, &mut tb);
    fmt_line("TOUCH (X,Y) :", t_s, if ui.pointer_down { pal.ok } else { pal.saffron });

    let mut mb = [0u8; 40];
    let ram_s = format_count_label("", (snap.free_ram_kib / 1024) as usize, " MiB free DMA", &mut mb);
    fmt_line("FREE RAM    :", ram_s, pal.text1);
    }

    // Telemetry Card 2 (`y = 974..1394`): Boot M1..M8, 120Hz Pacing & End-to-End Touch Pipeline
    let b2_x = box_x;
    let b2_w = box_w;
    let b2_y = 974usize;
    let b2_h = 420usize;
    if crate::ui::components::clip_overlaps(clip, b2_x, b2_y, b2_w, b2_h) {
        use super::render_diagnostics::FixedDiagBuf;
        draw_elevated_card(surf, b2_x, b2_y, b2_w, b2_h, RADIUS_L, pal.base1, false, false, pal);
        let mut ry = b2_y + 24;
        let mut line_row = |lbl: &str, val: &str, col: u32| {
            draw_mono_string(surf, b2_x + 28, ry, lbl, pal.text1, 2);
            draw_mono_string(surf, b2_x + 248, ry, val, col, 2);
            ry += 46;
        };

        let mut b1 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b1);
            db.push_str("M1:");
            db.push_u64(snap.boot_m1_handoff_ms as u64);
            db.push_str(" M2:");
            db.push_u64(snap.boot_m2_disp_ctrl_ms as u64);
            db.push_str(" M3:");
            db.push_u64(snap.boot_m3_panel_bl_ms as u64);
            db.push_str(" M4:");
            db.push_u64(snap.boot_m4_fb_map_ms as u64);
            db.push_str("ms");
            line_row("BOOT 1-4  :", db.finish(), pal.cyan);
        }

        let mut b2 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b2);
            db.push_str("M5:");
            db.push_u64(snap.boot_m5_splash_own_ms as u64);
            db.push_str(" M6:");
            db.push_u64(snap.boot_m6_first_frame_ms as u64);
            db.push_str(" M7:");
            db.push_u64(snap.boot_m7_dbl_buf_ms as u64);
            db.push_str(" M8:");
            db.push_u64(snap.boot_m8_scanout_ms as u64);
            db.push_str("ms");
            line_row("BOOT 5-8  :", db.finish(), if snap.boot_m8_scanout_ms <= 1000 { pal.ok } else { pal.saffron });
        }

        let mut b3 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b3);
            db.push_str("TP:");
            db.push_u64(snap.boot_touch_init_ms as u64);
            db.push_str(" FS:");
            db.push_u64(snap.boot_persist_ms as u64);
            db.push_str(" BL:");
            db.push_u64(snap.boot_bl_pct as u64);
            db.push_str(if snap.boot_theme_dark { "% Dk " } else { "% Lt " });
            db.push_str(if snap.boot_shadow_is_cached { "RAM" } else { "NC" });
            line_row("BOOT CFG  :", db.finish(), if snap.boot_shadow_is_cached { pal.ok } else { pal.warn });
        }

        let mut b4 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b4);
            db.push_str("Req:");
            db.push_u64(snap.perf_target_hz as u64);
            db.push_str(" HW:");
            db.push_u64(snap.perf_panel_hw_hz as u64);
            db.push_str(" V:");
            db.push_u64(snap.perf_vsync_period_us as u64);
            db.push_str("us FPS:");
            db.push_u64(snap.perf_render_fps as u64);
            line_row("SCANOUT   :", db.finish(), pal.cyan);
        }

        let mut b5 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b5);
            db.push_str("Miss:");
            db.push_u64(snap.perf_missed_frames as u64);
            db.push_str(" [");
            db.push_u64(snap.perf_pacing_buckets[0] as u64);
            db.push_str("/");
            db.push_u64(snap.perf_pacing_buckets[1] as u64);
            db.push_str("/");
            db.push_u64(snap.perf_pacing_buckets[2] as u64);
            db.push_str("/");
            db.push_u64(snap.perf_pacing_buckets[3] as u64);
            db.push_str(if snap.perf_dfps_switched { "] SW" } else { "] NO" });
            line_row("PACING    :", db.finish(), pal.text0);
        }

        let mut b6 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b6);
            db.push_str("IRQ:");
            db.push_u64(snap.perf_touch_irq_hz as u64);
            db.push_str(" Rep:");
            db.push_u64(snap.perf_touch_report_hz as u64);
            db.push_str(" UI:");
            db.push_u64(snap.perf_touch_ui_hz as u64);
            db.push_str(" C:");
            db.push_u64(snap.perf_touch_cadence_us as u64);
            db.push_str("us");
            line_row("TOUCH HZ  :", db.finish(), if snap.perf_touch_report_hz >= 60 { pal.ok } else { pal.saffron });
        }

        let mut b7 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b7);
            db.push_str("SPI:");
            db.push_u64(snap.perf_touch_spi_us as u64);
            db.push_str("/");
            db.push_u64(snap.perf_touch_max_spi_us as u64);
            db.push_str("u Q:");
            db.push_u64(snap.perf_touch_q_depth as u64);
            db.push_str("/");
            db.push_u64(snap.perf_touch_q_max as u64);
            db.push_str(" D:");
            db.push_u64(snap.perf_touch_q_drops as u64);
            db.push_str(" C:");
            db.push_u64(snap.perf_touch_coalesced as u64);
            line_row("SPI & Q   :", db.finish(), pal.text0);
        }

        let mut b8 = [0u8; 64];
        {
            let mut db = FixedDiagBuf::new(&mut b8);
            db.push_str("I2R:");
            db.push_u64(snap.perf_touch_in_to_render_us as u64);
            db.push_str("/");
            db.push_u64(snap.perf_touch_max_in_to_render_us as u64);
            db.push_str(" L:");
            db.push_u64(snap.perf_loop_last_us as u64);
            db.push_str(" ");
            db.push_str(super::types::block_stage_label(snap.perf_longest_block_tag));
            db.push_str(":");
            db.push_u64(snap.perf_longest_block_us as u64);
            line_row("LAT/BLK   :", db.finish(), pal.cyan);
        }
    }

    // Subtle badge hints at the 4 corners (`inset past R=103 bezel`)
    if crate::ui::components::clip_overlaps(clip, 68, top_y + 16, 220, 42) {
        draw_pill_badge(surf, 68, top_y + 16, 42, "TL (0,0)", pal.base1, pal.cyan, 2);
    }
    if crate::ui::components::clip_overlaps(clip, sw - 260, top_y + 16, 240, 42) {
        draw_pill_badge(surf, sw - 260, top_y + 16, 42, "TR (1079,0)", pal.base1, pal.cyan, 2);
    }
    if crate::ui::components::clip_overlaps(clip, 68, bot_y - 58, 240, 42) {
        draw_pill_badge(surf, 68, bot_y - 58, 42, "BL (0,2459)", pal.base1, pal.cyan, 2);
    }
    if crate::ui::components::clip_overlaps(clip, sw - 284, bot_y - 58, 260, 42) {
        draw_pill_badge(surf, sw - 284, bot_y - 58, 42, "BR (1079,2459)", pal.base1, pal.cyan, 2);
    }

    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for (idx, &t) in targets.iter().enumerate() {
        if t.role == UiRole::CanvasSurface
            || !matches!(t.action, UiAction::PrevDisplayPattern | UiAction::NextDisplayPattern)
        {
            continue;
        }
        if crate::ui::components::clip_overlaps(clip, t.x as usize, t.y as usize, t.w as usize, t.h as usize) {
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
    let clip = surf.clip_rect();
    let edge_c = pal.cyan;
    let corner_c = pal.saffron;
    let mid_c = 0xFFFF_FFFF;

    // 1. Active boundary lines at the literal outermost physical pixel rows & columns
    if crate::ui::components::clip_overlaps(clip, 0, 0, sw, 4) {
        surf.fill_rect(0, 0, sw, 4, edge_c);
    }
    if crate::ui::components::clip_overlaps(clip, 0, sh - 4, sw, 4) {
        surf.fill_rect(0, sh - 4, sw, 4, edge_c);
    }
    if crate::ui::components::clip_overlaps(clip, 0, 0, 4, sh) {
        surf.fill_rect(0, 0, 4, sh, edge_c);
    }
    if crate::ui::components::clip_overlaps(clip, sw - 4, 0, 4, sh) {
        surf.fill_rect(sw - 4, 0, 4, sh, edge_c);
    }

    // Chrome boundary markers (`y=104`, `y=2332`)
    if crate::ui::components::clip_overlaps(clip, 0, crate::ui::tokens::MAIN_CANVAS_Y, sw, 2) {
        surf.fill_rect(0, crate::ui::tokens::MAIN_CANVAS_Y, sw, 2, pal.ok);
    }
    if crate::ui::components::clip_overlaps(clip, 0, crate::ui::tokens::NAV_BAR_Y, sw, 2) {
        surf.fill_rect(0, crate::ui::tokens::NAV_BAR_Y, sw, 2, pal.ok);
    }

    // 2. Full-width horizontal lines & full-height vertical lines
    for &hy in &[615usize, 1230, 1845] {
        let th = if hy == 1230 { 4 } else { 2 };
        let col = if hy == 1230 { corner_c } else { 0xFF38_BDF8 };
        let y0 = hy.saturating_sub(th / 2);
        if crate::ui::components::clip_overlaps(clip, 0, y0, sw, th) {
            surf.fill_rect(0, y0, sw, th, col);
        }
    }
    // Left/right quarter verticals run full `0..2460`; center line runs below top cutout zone (`>=53`)
    if crate::ui::components::clip_overlaps(clip, 270, 0, 2, sh) {
        surf.fill_rect(270, 0, 2, sh, 0xFF38_BDF8);
    }
    if crate::ui::components::clip_overlaps(clip, 810, 0, 2, sh) {
        surf.fill_rect(810, 0, 2, sh, 0xFF38_BDF8);
    }
    if crate::ui::components::clip_overlaps(clip, 538, 0, 4, 10) {
        surf.fill_rect(538, 0, 4, 10, corner_c);
    }
    if crate::ui::components::clip_overlaps(clip, 538, 54, 4, sh - 54) {
        surf.fill_rect(538, 54, 4, sh - 54, corner_c);
    }

    // Camera cutout alignment ticks (`x=505..575, y=103` physical bezel check, below y=52 invariant)
    if crate::ui::components::clip_overlaps(clip, 505, 101, 70, 3) {
        surf.fill_rect(505, 101, 70, 3, pal.alert);
    }

    // 3. Center Crosshair (`540, 1230`)
    let cx = sw / 2;
    let cy = sh / 2;
    if crate::ui::components::clip_overlaps(clip, cx.saturating_sub(96), cy.saturating_sub(96), 192, 192) {
        surf.fill_rect(cx.saturating_sub(96), cy.saturating_sub(3), 192, 6, mid_c);
        surf.fill_rect(cx.saturating_sub(3), cy.saturating_sub(96), 6, 192, mid_c);
        draw_rounded_ring(surf, cx.saturating_sub(64), cy.saturating_sub(64), 128, 128, 64, 4, pal.cyan);
        draw_rounded_ring(surf, cx.saturating_sub(18), cy.saturating_sub(18), 36, 36, 18, 3, corner_c);
    }

    // 4. Four corner L-markers (`76x76`, thickness `8px` at corners)
    let len = 76usize;
    let tk = 8usize;
    if crate::ui::components::clip_overlaps(clip, 0, 0, len, len) {
        surf.fill_rect(0, 0, len, tk, corner_c);
        surf.fill_rect(0, 0, tk, len, corner_c);
    }
    if crate::ui::components::clip_overlaps(clip, sw - len, 0, len, len) {
        surf.fill_rect(sw - len, 0, len, tk, corner_c);
        surf.fill_rect(sw - tk, 0, tk, len, corner_c);
    }
    if crate::ui::components::clip_overlaps(clip, 0, sh - len, len, len) {
        surf.fill_rect(0, sh - tk, len, tk, corner_c);
        surf.fill_rect(0, sh - len, tk, len, corner_c);
    }
    if crate::ui::components::clip_overlaps(clip, sw - len, sh - len, len, len) {
        surf.fill_rect(sw - len, sh - tk, len, tk, corner_c);
        surf.fill_rect(sw - tk, sh - len, tk, len, corner_c);
    }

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

fn format_dual_pipe_res<'a>(
    p0: u32,
    p1: u32,
    empty_lbl: &'static str,
    buf: &'a mut [u8; 40],
) -> &'a str {
    if p0 == 0 && p1 == 0 {
        return empty_lbl;
    }
    let w0 = p0 & 0xFFFF;
    let h0 = p0 >> 16;
    let w1 = p1 & 0xFFFF;
    let h1 = p1 >> 16;
    let (w, h, split) = if w0 > 0 && w1 > 0 && h0 == h1 {
        (w0 + w1, h0, true)
    } else if p0 != 0 {
        (w0, h0, false)
    } else {
        (w1, h1, false)
    };
    let res_len = format_hw_res_pair(w, h, buf).len();
    let mut pos = res_len;
    if split {
        let suffix: &[u8] = if w0 == 540 && w1 == 540 {
            b" (540x2 split)"
        } else {
            b" (split)"
        };
        for &b in suffix {
            if pos < buf.len() {
                buf[pos] = b;
                pos += 1;
            }
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or(empty_lbl)
}

pub(super) fn render_touch_test<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let clip = surf.clip_rect();
    if crate::ui::components::clip_overlaps(clip, 0, crate::ui::tokens::MAIN_CANVAS_Y, HANOIP_WIDTH, 144) {
        render_screen_title(surf, ui.screen.title(ui.locale()), Some("Draw continuously across canvas"), ui, pal);
    }

    if crate::ui::components::clip_overlaps(clip, SCREEN_MARGIN_X, 248, CONTENT_W, 70) {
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
    }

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
    if crate::ui::components::clip_overlaps(clip, cx, cy, cw, ch) {
        draw_elevated_card(surf, cx, cy, cw, ch, RADIUS_L, pal.base1, false, false, pal);

        // Delicate calibration reference dots instead of harsh full lines
        for gy in (cy + 160..cy + ch - 40).step_by(160) {
            for gx in (cx + 160..cx + cw - 40).step_by(160) {
                if crate::ui::components::clip_overlaps(clip, gx - 2, gy - 2, 5, 5) {
                    fill_rounded_rect(surf, gx - 2, gy - 2, 5, 5, 2, pal.border_subtle);
                }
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
                    let sx = qx.min(px).saturating_sub(8);
                    let sy = qy.min(py).saturating_sub(8);
                    let sw = qx.max(px).saturating_add(8).saturating_sub(sx);
                    let sh = qy.max(py).saturating_add(8).saturating_sub(sy);
                    if crate::ui::components::clip_overlaps(clip, sx, sy, sw, sh) {
                        draw_line_segment(surf, qx, qy, px, py, 9, dot_col);
                    }
                } else if crate::ui::components::clip_overlaps(clip, px - 6, py - 6, 12, 12) {
                    fill_rounded_rect(surf, px - 6, py - 6, 12, 12, 6, dot_col);
                }
            }
        }
    }

    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    if let Some((c_idx, clr)) = find_target_by_action(targets, UiAction::ClearTouchPad) {
        if crate::ui::components::clip_overlaps(clip, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize) {
            draw_pill_button(
                surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, 52, clr.label,
                ButtonRole::Secondary, cap == Some(c_idx), k_focus == Some(c_idx), ui.text_scale().body_scale(), pal,
            );
        }
    }
    if let Some((d_idx, dbg_t)) = find_target_by_action(targets, UiAction::ToggleTouchDebugOverlay) {
        if crate::ui::components::clip_overlaps(clip, dbg_t.x as usize, dbg_t.y as usize, dbg_t.w as usize, dbg_t.h as usize) {
            draw_pill_button(
                surf,
                dbg_t.x as usize,
                dbg_t.y as usize,
                dbg_t.w as usize,
                dbg_t.h as usize,
                52,
                if ui.touch_debug_overlay { "Debug: ON" } else { "Debug: OFF" },
                if ui.touch_debug_overlay { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(d_idx),
                k_focus == Some(d_idx),
                ui.text_scale().body_scale(),
                pal,
            );
        }
    }
    if crate::ui::components::clip_overlaps(clip, 0, crate::ui::tokens::NAV_BAR_Y - 60, HANOIP_WIDTH, 60) {
        render_viewport_footer(surf, ui.status_banner, pal);
    }
}


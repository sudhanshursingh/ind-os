//! Screen renderers for Settings Hub, Audio & Volume, Bluetooth, and Wi-Fi & Network.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    draw_right_aligned_str, find_target_by_action, format_count_label, format_text_with_cursor,
    render_brightness_slider_card, render_grouped_row, render_scan_row_card, render_screen_title,
    render_text_keyboard, render_wireless_scan_condition, truncate_ascii_preview,
    wireless_lifecycle_label,
};
use crate::ui::components::{
    draw_elevated_card, draw_mono_string, draw_pill_badge, draw_pill_button, draw_rounded_ring,
    draw_status_state_card, draw_string_aa, draw_string_centered_aa, fill_rounded_rect,
    format_u64_buf, ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::connectivity::{format_mac_colon, WifiView};
use crate::ui::font::measure_str_px;
use crate::ui::settings_store::{
    AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, ConsentScope, PersistencePosture,
    SettingsCategory, SoundMode, SystemSettingsStore,
};
use crate::ui::tokens::{ThemeId, ThemePalette, CONTENT_W, RADIUS_L, RADIUS_M, SCREEN_MARGIN_X};

pub(super) fn render_settings<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cat = ui.settings_category;
    let title = if cat == SettingsCategory::Root {
        ui.screen.title(ui.locale())
    } else {
        cat.title()
    };
    render_screen_title(surf, title, Some(cat.subtitle()), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top Integrity & Persistence Status Strip (`y = 204` on Root, right side of Back pill on Sub-views)
    let int_ok = ui.settings.verify_integrity();
    let posture = ui.settings.persistence_posture();
    let int_bg = if int_ok { pal.surface_alt } else { pal.alert };
    let int_fg = if int_ok { pal.ok } else { pal.on_accent };
    let int_lbl = if !int_ok {
        "Integrity Mismatch"
    } else if posture == PersistencePosture::IndFsPersistent {
        "FNV-1a OK - Persistent"
    } else {
        "FNV-1a OK - RAM-Only"
    };
    let int_w = measure_str_px(int_lbl, 2) + 32;
    let int_x = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(int_w);
    if cat != SettingsCategory::Root {
        if let Some((idx, back_t)) = find_target_by_action(targets, UiAction::SetSettingsCategory(SettingsCategory::Root)) {
            draw_pill_button(
                surf, back_t.x as usize, back_t.y as usize, back_t.w as usize, back_t.h as usize,
                RADIUS_M, "< All Settings", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
        draw_pill_badge(surf, int_x, 212, 52, int_lbl, int_bg, int_fg, 2);
    } else {
        draw_pill_badge(surf, int_x, 118, 48, int_lbl, int_bg, int_fg, 2);
    }

    match cat {
        SettingsCategory::Root => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 256, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let mut app_buf = [0u8; 40];
            let app_val = if ui.settings.high_contrast() { "High Contrast" } else { ui.theme().short_label() };
            let priv_cnt = ui.settings.granted_consent_count();
            let priv_val = format_count_label("", priv_cnt, "/4 Active", &mut app_buf);
            let mut w_buf = [0u8; 40];
            let wifi_val = wireless_lifecycle_label(
                ui.wifi_hw_ready,
                ui.wifi_hw_initializing || snap.wifi_hw_initializing,
                ui.wifi.desired_enabled,
                ui.wifi.phase.label(),
                snap.wifi_stage_detail,
                ui.wifi.active_profile_count(),
                " saved",
                &mut w_buf,
            );
            let mut b_buf = [0u8; 40];
            let bt_val = wireless_lifecycle_label(
                ui.bt_hw_ready,
                ui.bt_hw_initializing || snap.bt_hw_initializing,
                ui.bluetooth.desired_enabled,
                ui.bluetooth.phase.label(),
                snap.bt_stage_detail,
                ui.bluetooth.paired_count(),
                " paired",
                &mut b_buf,
            );
            let mut a_buf = [0u8; 40];
            let aud_val = if ui.settings.silent_mode() {
                "Silent"
            } else {
                format_count_label("Sound ", ui.settings.volume_percent() as usize, "%", &mut a_buf)
            };
            let root_vals = [
                (UiAction::SetSettingsCategory(SettingsCategory::Network), wifi_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Bluetooth), bt_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Audio), aud_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Appearance), app_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Navigation), ui.reticle_mode().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::Privacy), priv_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Accessibility), ui.text_scale().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::System), ui.locale().name(), false),
            ];
            for &(act, val, div) in root_vals.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }

            draw_string_aa(surf, 52, 952, "Device & Engineering", pal.text1, pal.base0, 2);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 992, CONTENT_W, 224, RADIUS_L, pal.base1, false, false, pal);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AboutDevice)) {
                render_grouped_row(surf, t, "Moto G60", cap == Some(idx), k_focus == Some(idx), true, sc, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)) {
                render_grouped_row(surf, t, "Isolated", cap == Some(idx), k_focus == Some(idx), false, sc, pal);
            }
        }
        SettingsCategory::Network => render_settings_network(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Bluetooth => render_settings_bluetooth(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Audio => render_settings_audio(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Appearance => {
            for &th in [
                ThemeId::MidnightZero,
                ThemeId::DaylightCrisp,
                ThemeId::OledObsidian,
                ThemeId::AmberNight,
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::SelectTheme(th)) {
                    let active = ui.theme() == th;
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        th.label(), if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }
            draw_elevated_card(surf, SCREEN_MARGIN_X, 576, CONTENT_W, 336, RADIUS_L, pal.base1, false, false, pal);
            let hc_val = if ui.settings.high_contrast() { "On" } else { "Off" };
            for &(act, val, div) in [
                (UiAction::CycleTextScale, ui.text_scale().label(), true),
                (UiAction::ToggleHighContrast, hc_val, true),
                (UiAction::OpenScreen(ShellScreen::DisplayTest), "Pattern grid", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
            render_brightness_slider_card(surf, ui, snap, targets, 936, false, pal);
        }
        SettingsCategory::Navigation => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 336, RADIUS_L, pal.base1, false, false, pal);
            let anim_v = if ui.reduced_motion() { "Reduced" } else { "Standard 220ms" };
            for &(act, val, div) in [
                (UiAction::ToggleReducedMotion, anim_v, true),
                (UiAction::ToggleReticle, ui.reticle_mode().label(), true),
                (UiAction::OpenScreen(ShellScreen::TouchTest), "Draw & verify", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
        }
        SettingsCategory::Privacy => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 96, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 336, "Kernel broker & policy enforced permissions", pal.text0, pal.surface_alt, 2);
            let mut sbuf = [0u8; 40];
            let sec_badge = if let Some(seq) = ui.last_audit_seq {
                format_count_label("Audit #", seq as usize, "", &mut sbuf)
            } else {
                "Security Spine"
            };
            let sec_w = crate::ui::font::measure_str_px(sec_badge, 2) + 32;
            let sec_x = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(sec_w + 24);
            draw_pill_badge(surf, sec_x, 328, 48, sec_badge, pal.accent_soft, pal.accent, 2);
            for &scope in ConsentScope::ALL.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleConsent(scope)) {
                    let granted = ui.settings.is_consent_granted(scope);
                    let pressed = cap == Some(idx);
                    let focused = k_focus == Some(idx);
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);
                    let badge_lbl = if granted { "Granted" } else { "Revoked" };
                    let b_w = crate::ui::font::measure_str_px(badge_lbl, 2) + 32;
                    let b_x = (t.x as usize + t.w as usize).saturating_sub(b_w + 24);
                    let lbl_scale = sc.min(2);
                    draw_string_aa(surf, t.x as usize + 30, t.y as usize + 38, scope.label(), pal.text0, if pressed { pal.accent_soft } else { pal.base1 }, lbl_scale);
                    draw_pill_badge(
                        surf,
                        b_x,
                        t.y as usize + 28,
                        52,
                        badge_lbl,
                        if granted { pal.accent } else { pal.alert },
                        pal.on_accent,
                        2,
                    );
                }
            }
        }
        SettingsCategory::Accessibility => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let hc_val = if ui.settings.high_contrast() { "Enabled" } else { "Off" };
            let mut zbuf = [0u8; 40];
            let zoom_val = format_count_label("", ui.settings.magnifier_percent() as usize, "%", &mut zbuf);
            let sw_val = if ui.settings.switch_scan_enabled() { "Scanning" } else { "Off" };
            let anim_v = if ui.reduced_motion() { "Reduced" } else { "Standard" };
            for &(act, val, div) in [
                (UiAction::ToggleHighContrast, hc_val, true),
                (UiAction::CycleTextScale, ui.text_scale().label(), true),
                (UiAction::CycleMagnifier, zoom_val, true),
                (UiAction::ToggleSwitchAccess, sw_val, true),
                (UiAction::ToggleReducedMotion, anim_v, true),
                (UiAction::ToggleReticle, ui.reticle_mode().label(), false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
        }
        SettingsCategory::System => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let mut rbuf = [0u8; 40];
            let rev_s = format_count_label("Rev #", ui.settings.revision() as usize, "", &mut rbuf);
            let fmt_s = if ui.settings.clock_24h() { "24-Hour" } else { "12-Hour" };
            for &(act, val, div) in [
                (UiAction::CycleTimezone, ui.settings.timezone().label(), true),
                (UiAction::ToggleClock24h, fmt_s, true),
                (UiAction::CycleLocale, ui.locale().name(), true),
                (UiAction::VerifySettingsIntegrity, rev_s, true),
                (UiAction::ResetSettingsDefaults, "Factory safe", true),
                (UiAction::OpenScreen(ShellScreen::AboutDevice), "Moto G60", true),
                (UiAction::OpenScreen(ShellScreen::HardwareDiagnostics), "Isolated", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }

            // Honest Storage Posture Card (`INV-UFS-JRN-003` vs IndFS WAL + checksum)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1016, CONTENT_W, 196, RADIUS_L, pal.surface_alt, false, false, pal);
            let mut cbuf = [0u8; 20];
            let c_hex = format_u64_buf(ui.settings.checksum(), &mut cbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1044, "Persistence Posture", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1098, ui.settings.persistence_posture().detail_label(), pal.text1, pal.surface_alt, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 30, 1152, "FNV1A:", pal.text1, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 160, 1152, c_hex, pal.accent, 2);
            if ui.persisted_boot_count > 0 {
                let mut bbuf = [0u8; 40];
                let boot_s = format_count_label("Boot #", ui.persisted_boot_count as usize, "", &mut bbuf);
                draw_pill_badge(surf, SCREEN_MARGIN_X + 700, 1142, 44, boot_s, pal.accent_soft, pal.accent, 2);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::RestartDevice) {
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
                    RADIUS_M,
                    t.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    sc,
                    pal,
                );
            }
        }
    }

    if !matches!(
        cat,
        SettingsCategory::Network | SettingsCategory::Bluetooth | SettingsCategory::Audio
    ) {
        let banner_y = if cat == SettingsCategory::System { 1364 } else { 1268 };
        draw_string_centered_aa(surf, 100, banner_y, 880, 44, ui.status_banner, pal.text1, pal.base0, 2);
    }
}

fn render_settings_audio<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let pcm = AudioPcmRingSpec::CANONICAL_48K;

    // 1. LPASS / Bolero / WCD937x & Vibrator LDO Discovery Card (`y = 300..548`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 248, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "LPASS Audio & Haptics", pal.text0, pal.base1, sc);
    let badge_bg = if snap.audio_driver_ready { pal.accent_soft } else { pal.saffron_soft };
    let badge_fg = if snap.audio_driver_ready { pal.accent } else { pal.saffron };
    draw_pill_badge(
        surf,
        740,
        324,
        42,
        if snap.audio_driver_ready { "PCM Ready" } else { "Not started" },
        badge_bg,
        badge_fg,
        2,
    );
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.audio_status_label, pal.text1, pal.base1, 2);

    let mut rbuf = [0u8; 40];
    let ring_s = format_count_label("48kHz / 16b / 2ch  (", pcm.ring_bytes() / 1024, " KiB ring)", &mut rbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 434, "PCM Ring", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 434, 620, ring_s, pal.text0, pal.base1, 2);

    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 482, "Haptics", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 482, 680, snap.haptics_status_label, pal.text1, pal.base1, 2);

    // 2. Sound Mode Selector (`Sound | Silent | Vibrate`, `y = 572`)
    for &mode in SoundMode::ALL.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetSoundMode(mode)) {
            let active = ui.settings.sound_mode() == mode;
            let role = if mode == SoundMode::VibrateOnly && !snap.haptics_driver_ready {
                ButtonRole::Unavailable
            } else if active {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                mode.label(), role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // 3. Per-Stream Volume Steppers (`Media`, `Ring`, `Alarm`, `y = 684..1130`)
    for (i, &stream) in AudioStreamKind::ALL.iter().enumerate() {
        let ry = 684 + i * 152;
        draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 132, RADIUS_L, pal.base1, false, false, pal);
        let pct = ui.settings.stream_volume(stream) as usize;
        let muted = ui.settings.silent_mode() && matches!(stream, AudioStreamKind::Media | AudioStreamKind::Ring);
        let disp_pct = if muted { 0 } else { pct };

        if let Some((idx, vm)) = find_target_by_action(targets, UiAction::StepStreamVolume(stream, -10)) {
            draw_pill_button(
                surf, vm.x as usize, vm.y as usize, vm.w as usize, vm.h as usize, RADIUS_M,
                "-", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        let mut lbuf = [0u8; 40];
        let lbl = format_count_label(
            match stream {
                AudioStreamKind::Media => "Media Volume: ",
                AudioStreamKind::Ring => "Ring Volume: ",
                AudioStreamKind::Alarm => "Alarm Volume: ",
            },
            disp_pct,
            "%",
            &mut lbuf,
        );
        draw_string_aa(surf, SCREEN_MARGIN_X + 168, ry + 26, lbl, pal.text0, pal.base1, sc);
        fill_rounded_rect(surf, SCREEN_MARGIN_X + 168, ry + 84, 628, 22, 11, pal.surface_alt);
        if disp_pct > 0 {
            let bw = (628usize * disp_pct / 100).max(22);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 168, ry + 84, bw, 22, 11, pal.accent);
        }
        if let Some((idx, vp)) = find_target_by_action(targets, UiAction::StepStreamVolume(stream, 10)) {
            draw_pill_button(
                surf, vp.x as usize, vp.y as usize, vp.w as usize, vp.h as usize, RADIUS_M,
                "+", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
    }

    // 4. Hardware-Gated Output Routing (`y = 1148..1396`)
    draw_string_aa(surf, SCREEN_MARGIN_X + 8, 1136, "Output Routing (Hardware Gated)", pal.text1, pal.base0, 2);
    for &route in AudioOutputRoute::ALL.iter() {
        if let Some((idx, rt)) = find_target_by_action(targets, UiAction::SelectAudioRoute(route)) {
            let avail = SystemSettingsStore::route_available(route, snap.audio_driver_ready, snap.bt_driver_ready);
            let active = ui.settings.audio_route() == route && avail;
            let role = if !avail {
                ButtonRole::Unavailable
            } else if active {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, rt.x as usize, rt.y as usize, rt.w as usize, rt.h as usize, RADIUS_M,
                route.label(), role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    draw_string_centered_aa(surf, 80, 1424, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn render_settings_bluetooth<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // 1. WCN3990 H4/HSUART Hardware Discovery Card (`y = 300..540`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "WCN3990 Bluetooth HCI", pal.text0, pal.base1, sc);
    let badge_bg = if snap.bt_driver_ready {
        pal.accent_soft
    } else {
        pal.saffron_soft
    };
    let badge_fg = if snap.bt_driver_ready {
        pal.accent
    } else {
        pal.saffron
    };
    let mut bbuf = [0u8; 40];
    let bt_badge_lbl = wireless_lifecycle_label(
        snap.bt_driver_ready,
        snap.bt_hw_initializing,
        ui.bluetooth.desired_enabled,
        ui.bluetooth.phase.label(),
        snap.bt_stage_detail,
        0,
        "",
        &mut bbuf,
    );
    let bt_bw = crate::ui::font::measure_str_px(bt_badge_lbl, 2) + 32;
    let bt_bx = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(bt_bw + 24);
    draw_pill_badge(surf, bt_bx, 324, 42, bt_badge_lbl, badge_bg, badge_fg, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.bt_status_label, pal.text1, pal.base1, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 418, snap.bt_stage_detail, pal.text1, pal.base1, 2);

    let mut mac_buf = [0u8; 17];
    let mac_lbl = if snap.bt_mac_valid {
        format_mac_colon(&snap.bt_mac, &mut mac_buf)
    } else if snap.bt_dtb_present {
        "BD_ADDR unset in bootargs"
    } else {
        "DTB unprobed (host)"
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 454, "Bluetooth MAC", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 454, 620, mac_lbl, pal.text0, pal.base1, 2);

    let uart_lbl = if snap.bt_fw_loaded {
        "SE3 UART3 + Cherokee FW OK"
    } else if snap.bt_power_on {
        "SE3 UART3 + RPMh Rails On"
    } else if snap.bt_dtb_present {
        "qcom,qup_uart@0x88c000 (hsuart0)"
    } else {
        "Not probed on host"
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 492, "Transport", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 492, 620, uart_lbl, pal.text1, pal.base1, 2);

    // 2. Radio & Protocol Actions (`y = 564` & `y = 668`)
    if let Some((idx, tg)) = find_target_by_action(targets, UiAction::BtToggleRadio) {
        let lbl = if ui.bluetooth.desired_enabled {
            "BT Pref: On"
        } else {
            "BT Pref: Off"
        };
        draw_pill_button(
            surf, tg.x as usize, tg.y as usize, tg.w as usize, tg.h as usize, RADIUS_M, lbl,
            if ui.bluetooth.desired_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, sc_b)) = find_target_by_action(targets, UiAction::BtScanNow) {
        draw_pill_button(
            surf, sc_b.x as usize, sc_b.y as usize, sc_b.w as usize, sc_b.h as usize, RADIUS_M,
            sc_b.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, disc_b)) = find_target_by_action(targets, UiAction::BtToggleDiscoverable) {
        let lbl = if ui.bluetooth.discoverable { "Discoverable: On" } else { "Discoverable: Off" };
        draw_pill_button(
            surf, disc_b.x as usize, disc_b.y as usize, disc_b.w as usize, disc_b.h as usize, RADIUS_M,
            lbl, if ui.bluetooth.discoverable { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, hci_b)) = find_target_by_action(targets, UiAction::BtVerifyHciCodec) {
        let lbl = if ui.bluetooth.hci_codec_verified { "H4/HCI Codec OK" } else { hci_b.label };
        draw_pill_button(
            surf, hci_b.x as usize, hci_b.y as usize, hci_b.w as usize, hci_b.h as usize, RADIUS_M,
            lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    // 3. Paired Devices (`y = 776..1420`)
    let mut pbuf = [0u8; 40];
    let p_hdr = format_count_label("Paired Devices (", ui.bluetooth.paired_count(), ")", &mut pbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 8, 782, p_hdr, pal.text0, pal.base0, sc);

    if ui.bluetooth.paired_count() == 0 {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            840,
            CONTENT_W,
            200,
            UiConditionKind::Empty,
            "No paired Bluetooth devices",
            "Pairing requires WCN3990 HSUART + NVM patch",
            Some("Tap Scan Devices once BT HCI is ready"),
            sc,
            pal,
        );
    } else {
        let mut row = 0usize;
        for d in ui.bluetooth.devices.iter() {
            if !d.active || row >= 4 {
                continue;
            }
            let ry = 840 + row * 140;
            draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 124, RADIUS_L, pal.base1, false, false, pal);
            let mut nbuf = [0u8; 44];
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 22, truncate_ascii_preview(d.name_str(), 22, &mut nbuf), pal.text0, pal.base1, sc);
            let mut dbuf = [0u8; 17];
            let m_s = format_mac_colon(&d.addr, &mut dbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, m_s, pal.text1, pal.base1, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 340, ry + 68, 36, d.class.label(), pal.surface_alt, pal.text1, 2);

            if let Some((idx, c_b)) = find_target_by_action(targets, UiAction::BtAttemptConnect(d.id))
                .or_else(|| find_target_by_action(targets, UiAction::BtDisconnect(d.id)))
            {
                let role = if c_b.action == UiAction::BtDisconnect(d.id) {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                };
                draw_pill_button(surf, c_b.x as usize, c_b.y as usize, c_b.w as usize, c_b.h as usize, RADIUS_M, c_b.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, u_b)) = find_target_by_action(targets, UiAction::BtUnpairDevice(d.id)) {
                draw_pill_button(surf, u_b.x as usize, u_b.y as usize, u_b.w as usize, u_b.h as usize, RADIUS_M, u_b.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            row += 1;
        }
    }

    // 4. Honest LE Scan Card (`y = 1428..`) with full 104px ROW_ITEM_MIN_H tap rows
    let bt_shown = ui.bluetooth.last_scan_count.min(3);
    let bt_card_h = if bt_shown > 0 { 130 + bt_shown * 120 } else { 192 };
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1428, CONTENT_W, bt_card_h, RADIUS_L, pal.surface_alt, false, false, pal);
    let mut sb = [0u8; 40];
    let s_lbl = format_count_label("Live BT Scan: ", ui.bluetooth.last_scan_count, " devices discovered", &mut sb);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1452, s_lbl, pal.text0, pal.surface_alt, sc);
    let bt_det = ui
        .bluetooth
        .last_error
        .or(ui.bluetooth.last_notice)
        .unwrap_or(if snap.bt_driver_ready {
            "WCN3990 H4/HCI ready (HCI_LE_Set_Scan_Enable)"
        } else {
            snap.bt_status_label
        });
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1502, bt_det, pal.text1, pal.surface_alt, 2);
    if bt_shown > 0 {
        let mut srow = 0usize;
        for (raw_idx, d) in ui.bluetooth.scan_results.iter().enumerate() {
            if !d.active || srow >= 3 {
                continue;
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::BtPairScanned(raw_idx)) {
                let mut dbuf = [0u8; 17];
                let m_s = format_mac_colon(&d.addr, &mut dbuf);
                let nm = if d.name_len > 0 { d.name_str() } else { m_s };
                let mut nb = [0u8; 44];
                render_scan_row_card(
                    surf,
                    t,
                    truncate_ascii_preview(nm, 20, &mut nb),
                    m_s,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    sc,
                    pal,
                );
            }
            srow += 1;
        }
    } else {
        let mut ab = [0u8; 40];
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1554, format_count_label("Scan requests: ", ui.bluetooth.scan_attempts as usize, "", &mut ab), pal.text1, pal.surface_alt, 2);
    }

    draw_string_centered_aa(surf, 80, 1428 + bt_card_h + 24, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
    if bt_shown == 0 {
        render_wireless_scan_condition(
            surf,
            1428 + bt_card_h + 84,
            snap.bt_driver_ready,
            snap.bt_hw_initializing,
            ui.bluetooth.desired_enabled,
            ui.bluetooth.last_error,
            snap.bt_status_label,
            "No discovered Bluetooth devices in range",
            sc,
            pal,
        );
    }
}

fn render_settings_network<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    match ui.wifi.view {
        WifiView::Overview => {
            // 1. Hardware Discovery & Radio Status Card (`y = 300..540`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "WCN3990 / ICNSS Radio", pal.text0, pal.base1, sc);
            let badge_bg = if snap.wifi_driver_ready || snap.wifi_hw_initializing {
                pal.accent_soft
            } else {
                pal.saffron_soft
            };
            let badge_fg = if snap.wifi_driver_ready || snap.wifi_hw_initializing {
                pal.accent
            } else {
                pal.saffron
            };
            let mut wbuf = [0u8; 40];
            let wifi_badge_lbl = wireless_lifecycle_label(
                snap.wifi_driver_ready,
                snap.wifi_hw_initializing,
                ui.wifi.desired_enabled,
                ui.wifi.phase.label(),
                snap.wifi_stage_detail,
                0,
                "",
                &mut wbuf,
            );
            let wifi_bw = crate::ui::font::measure_str_px(wifi_badge_lbl, 2) + 32;
            let wifi_bx = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(wifi_bw + 24);
            draw_pill_badge(surf, wifi_bx, 324, 42, wifi_badge_lbl, badge_bg, badge_fg, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.wifi_status_label, pal.text1, pal.base1, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 418, snap.wifi_stage_detail, pal.text1, pal.base1, 2);

            let mut mac_buf = [0u8; 17];
            let mac_lbl = if snap.wifi_mac_valid {
                format_mac_colon(&snap.wifi_mac, &mut mac_buf)
            } else if snap.wifi_dtb_present {
                "MAC unset in /chosen/bootargs"
            } else {
                "DTB unprobed (host)"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 454, "Wi-Fi MAC", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 454, 620, mac_lbl, pal.text0, pal.base1, 2);

            let icnss_lbl = if snap.wifi_power_on {
                "icnss@18800000 (RPMh VRM On)"
            } else if snap.wifi_dtb_present {
                "qcom,icnss@18800000"
            } else {
                "Not probed on host"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 492, "Host Device", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 492, 620, icnss_lbl, pal.text1, pal.base1, 2);

            // 2. Radio Toggle & Honest Scan Buttons (`y = 564`)
            if let Some((idx, tg)) = find_target_by_action(targets, UiAction::WifiToggleRadio) {
                let lbl = if ui.wifi.desired_enabled {
                    "Wi-Fi Pref: On"
                } else {
                    "Wi-Fi Pref: Off"
                };
                draw_pill_button(
                    surf,
                    tg.x as usize,
                    tg.y as usize,
                    tg.w as usize,
                    tg.h as usize,
                    RADIUS_M,
                    lbl,
                    if ui.wifi.desired_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if let Some((idx, sc_b)) = find_target_by_action(targets, UiAction::WifiScanNow) {
                draw_pill_button(
                    surf,
                    sc_b.x as usize,
                    sc_b.y as usize,
                    sc_b.w as usize,
                    sc_b.h as usize,
                    RADIUS_M,
                    sc_b.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            // 3. Saved Networks Header + List (`y = 676..1460`)
            let mut sbuf = [0u8; 40];
            let s_hdr = format_count_label("Saved Networks (", ui.wifi.active_profile_count(), ")", &mut sbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 8, 694, s_hdr, pal.text0, pal.base0, sc);
            if let Some((idx, add_b)) = find_target_by_action(targets, UiAction::WifiOpenAddProfile) {
                draw_pill_button(
                    surf,
                    add_b.x as usize,
                    add_b.y as usize,
                    add_b.w as usize,
                    add_b.h as usize,
                    36,
                    add_b.label,
                    ButtonRole::Primary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            if ui.wifi.active_profile_count() == 0 {
                draw_status_state_card(
                    surf,
                    SCREEN_MARGIN_X,
                    772,
                    CONTENT_W,
                    200,
                    UiConditionKind::Empty,
                    "No saved Wi-Fi networks",
                    "Add an SSID & WPA2/WPA3 profile persisted to netcfg.db",
                    Some("Tap + Add Network above to save a profile"),
                    sc,
                    pal,
                );
            } else {
                let mut row = 0usize;
                for p in ui.wifi.profiles.iter() {
                    if !p.active || row >= 5 {
                        continue;
                    }
                    let ry = 772 + row * 140;
                    draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 124, RADIUS_L, pal.base1, false, false, pal);
                    let mut nbuf = [0u8; 44];
                    let ssid_pv = truncate_ascii_preview(p.ssid_str(), 22, &mut nbuf);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 22, ssid_pv, pal.text0, pal.base1, sc);
                    let auto_lbl = if p.auto_connect { "Auto-connect" } else { "Manual" };
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, p.security.label(), pal.text1, pal.base1, 2);
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 220, ry + 68, 36, auto_lbl, pal.surface_alt, pal.text1, 2);

                    if let Some((idx, c_b)) = find_target_by_action(targets, UiAction::WifiAttemptConnect(p.id))
                        .or_else(|| find_target_by_action(targets, UiAction::WifiDisconnect(p.id)))
                    {
                        let role = if c_b.action == UiAction::WifiDisconnect(p.id) {
                            ButtonRole::Primary
                        } else {
                            ButtonRole::Secondary
                        };
                        draw_pill_button(surf, c_b.x as usize, c_b.y as usize, c_b.w as usize, c_b.h as usize, RADIUS_M, c_b.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    if let Some((idx, d_b)) = find_target_by_action(targets, UiAction::WifiDeleteProfile(p.id)) {
                        draw_pill_button(surf, d_b.x as usize, d_b.y as usize, d_b.w as usize, d_b.h as usize, RADIUS_M, d_b.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    row += 1;
                }
            }

            // 4. Honest Live Scan Status Card (`y = 1488..`) with full 104px ROW_ITEM_MIN_H tap rows
            let wf_shown = ui.wifi.last_scan_ap_count.min(3);
            let wf_card_h = if wf_shown > 0 { 130 + wf_shown * 120 } else { 192 };
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1488, CONTENT_W, wf_card_h, RADIUS_L, pal.surface_alt, false, false, pal);
            let mut sc_buf = [0u8; 40];
            let sc_cnt = format_count_label("Live AP Scan: ", ui.wifi.last_scan_ap_count, " networks found", &mut sc_buf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1512, sc_cnt, pal.text0, pal.surface_alt, sc);
            let detail = ui
                .wifi
                .last_error
                .or(ui.wifi.last_notice)
                .unwrap_or(if snap.wifi_driver_ready {
                    "WCN3990 radio ready for 802.11 scan"
                } else {
                    snap.wifi_status_label
                });
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1562, detail, pal.text1, pal.surface_alt, 2);
            if wf_shown > 0 {
                let mut srow = 0usize;
                for (raw_idx, ap) in ui.wifi.scan_results.iter().enumerate() {
                    if !ap.active || srow >= 3 {
                        continue;
                    }
                    if let Some((idx, t)) = find_target_by_action(targets, UiAction::WifiSelectScannedAp(raw_idx)) {
                        let mut nb = [0u8; 44];
                        let ssid_lbl = if ap.ssid_len > 0 { ap.ssid_str() } else { "<hidden SSID>" };
                        render_scan_row_card(
                            surf,
                            t,
                            truncate_ascii_preview(ssid_lbl, 22, &mut nb),
                            ap.security.label(),
                            cap == Some(idx),
                            k_focus == Some(idx),
                            sc,
                            pal,
                        );
                    }
                    srow += 1;
                }
            } else {
                let mut at_buf = [0u8; 40];
                let at_lbl = format_count_label("Scan requests: ", ui.wifi.scan_attempts as usize, "", &mut at_buf);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1616, at_lbl, pal.text1, pal.surface_alt, 2);
            }

            draw_string_centered_aa(surf, 80, 1488 + wf_card_h + 24, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
            if wf_shown == 0 {
                render_wireless_scan_condition(
                    surf,
                    1488 + wf_card_h + 84,
                    snap.wifi_driver_ready,
                    snap.wifi_hw_initializing,
                    ui.wifi.desired_enabled,
                    ui.wifi.last_error,
                    snap.wifi_status_label,
                    "No 802.11 access points scanned yet",
                    sc,
                    pal,
                );
            }
        }
        WifiView::AddProfile => {
            for (idx, &t) in targets.iter().enumerate() {
                match t.action {
                    UiAction::WifiSetField(f) => {
                        let active = ui.wifi.active_field == f;
                        let bg = if active { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg, cap == Some(idx), active, pal);
                        if active {
                            draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                        }
                        draw_string_aa(surf, t.x as usize + 24, t.y as usize + 16, f.label(), if active { pal.accent } else { pal.text1 }, bg, 2);
                        let raw = ui.wifi.draft_field_str(f);
                        if raw.is_empty() && !active {
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 56, "Tap to type...", pal.text1, bg, 2);
                        } else {
                            let mut fb = [0u8; 44];
                            let val = format_text_with_cursor(raw, active, 32, &mut fb);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 54, val, pal.text0, bg, 2);
                        }
                    }
                    UiAction::WifiCycleSecurity => {
                        let mut sb = [0u8; 40];
                        let mut pos = 0usize;
                        for seg in ["Security: ", ui.wifi.draft_security.label()] {
                            for &b in seg.as_bytes() {
                                if pos < sb.len() {
                                    sb[pos] = b;
                                    pos += 1;
                                }
                            }
                        }
                        let lbl = core::str::from_utf8(&sb[..pos]).unwrap_or("Security");
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::WifiToggleAutoConnect => {
                        let lbl = if ui.wifi.draft_auto_connect { "Auto-Connect: On" } else { "Auto-Connect: Off" };
                        draw_pill_button(
                            surf,
                            t.x as usize,
                            t.y as usize,
                            t.w as usize,
                            t.h as usize,
                            RADIUS_M,
                            lbl,
                            if ui.wifi.draft_auto_connect { ButtonRole::Primary } else { ButtonRole::Secondary },
                            cap == Some(idx),
                            k_focus == Some(idx),
                            2,
                            pal,
                        );
                    }
                    UiAction::WifiCancelAddProfile => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::WifiSaveProfile => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    _ => {}
                }
            }
            if !ui.wifi.draft_security.requires_psk() {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 556, CONTENT_W, 112, RADIUS_M, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 24, 594, "Open network selected (no passphrase required)", pal.text1, pal.surface_alt, 2);
            }
            let msg = ui.wifi.last_error.unwrap_or(ui.status_banner);
            let msg_col = if ui.wifi.last_error.is_some() { pal.alert } else { pal.text1 };
            draw_string_centered_aa(surf, 64, 836, 952, 44, msg, msg_col, pal.base0, 2);
            render_text_keyboard(surf, ui, targets, pal);
        }
    }
}


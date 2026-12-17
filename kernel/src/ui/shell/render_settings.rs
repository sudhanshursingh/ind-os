//! Screen renderers for Settings Hub, Audio & Volume, Bluetooth, and Wi-Fi & Network.

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    draw_right_aligned_str, find_target_by_action, format_count_label, format_text_with_cursor,
    render_brightness_slider_card, render_grouped_row, render_scan_row_card, render_screen_title,
    render_text_keyboard, render_viewport_footer, render_wireless_scan_condition,
    truncate_ascii_preview, wireless_lifecycle_label,
};
use crate::ui::components::{
    draw_elevated_card, draw_mono_string, draw_pill_badge, draw_pill_button, draw_rounded_ring,
    draw_status_state_card, draw_string_aa, draw_string_centered_aa, fill_rounded_rect,
    format_deci_c_buf, format_u64_buf, mix_rgb, ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::connectivity::{
    format_bytes_compact, format_mac_colon, BtRadioPhase, BtSettingsView, BtTransferDirection,
    BtTransferOutcome, BtTransferUiPhase, WifiView,
};
use crate::ui::font::{draw_icon, measure_str_px, IconKind};
use crate::ui::settings_store::{
    AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, ConsentScope, PersistencePosture,
    SettingsCategory, SoundMode, SystemSettingsStore,
};
use crate::ui::surfaces::{
    draw_capsule_switch_spring, draw_liquid_glass_rect, draw_liquid_slider, draw_text_clipped_aa,
    GlassMaterial,
};
use crate::ui::tokens::{
    ThemeId, ThemePalette, CONTENT_W, RADIUS_L, RADIUS_M, RADIUS_S, SCREEN_MARGIN_X,
    VIEWPORT_BODY_BOTTOM_Y, viewport_span_h,
};

#[allow(clippy::too_many_arguments)]
fn draw_glass_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    radius: usize,
    depth_layer: u8,
    pressed: bool,
    focused: bool,
    pal: &ThemePalette,
) -> u32 {
    let mat = GlassMaterial::card(pal, depth_layer);
    let (rdx, rdy, vmag) = if ui.pointer_down {
        (
            (ui.drag_vel_x / 450).clamp(-4, 4),
            (ui.drag_vel_y / 450).clamp(-4, 4),
            ui.drag_vel_x.abs().max(ui.drag_vel_y.abs()) as u32,
        )
    } else {
        (0, 0, 0)
    };
    draw_liquid_glass_rect(surf, x, y, w, h, radius, &mat, rdx, rdy, vmag, pal.base0);
    if pressed {
        draw_rounded_ring(surf, x, y, w, h, radius, 2, pal.cyan);
    } else if focused {
        draw_rounded_ring(surf, x, y, w, h, radius, 3, pal.border_focus);
    }
    mix_rgb(mat.base_tint, pal.base0, mat.tint_alpha as u32)
}

#[allow(clippy::too_many_arguments)]
fn render_glass_grouped_row<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    value: &str,
    pressed: bool,
    focused: bool,
    draw_divider_below: bool,
    scale: usize,
    glass_bg: u32,
    pal: &ThemePalette,
) {
    let row_bg = if pressed { pal.accent_soft } else { glass_bg };
    if pressed {
        fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_S, pal.accent_soft);
    }
    if focused {
        draw_rounded_ring(surf, t.x as usize + 4, t.y as usize + 4, t.w as usize - 8, t.h as usize - 8, RADIUS_S, 3, pal.border_focus);
    }
    draw_string_aa(surf, t.x as usize + 32, t.y as usize + 38, t.label, pal.text0, row_bg, scale);
    let val_w = measure_str_px(value, 2);
    let vx = (t.x as usize + t.w as usize).saturating_sub(val_w + 76);
    let val_col = if ((pal.base0 >> 8) & 0xFF) > 0xA0 { pal.accent } else { pal.cyan };
    draw_string_aa(surf, vx, t.y as usize + 40, value, val_col, row_bg, 2);
    draw_icon(surf, t.x as usize + t.w as usize - 54, t.y as usize + 42, 26, IconKind::ChevronRight, pal.text1);
    if draw_divider_below {
        surf.fill_rect(t.x as usize + 32, t.y as usize + t.h as usize - 1, t.w as usize - 64, 1, pal.border_subtle);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_glass_toggle_row<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    t: UiTarget,
    toggle_id: u32,
    on: bool,
    pressed: bool,
    focused: bool,
    draw_divider_below: bool,
    scale: usize,
    glass_bg: u32,
    pal: &ThemePalette,
) {
    let row_bg = if pressed { pal.accent_soft } else { glass_bg };
    if pressed {
        fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_S, pal.accent_soft);
    }
    if focused {
        draw_rounded_ring(surf, t.x as usize + 4, t.y as usize + 4, t.w as usize - 8, t.h as usize - 8, RADIUS_S, 3, pal.border_focus);
    }
    draw_string_aa(surf, t.x as usize + 32, t.y as usize + 40, t.label, pal.text0, row_bg, scale);
    let knob_p = ui.motion.toggle_progress_permille(toggle_id, on);
    let sw_x = (t.x as usize + t.w as usize).saturating_sub(124);
    let sw_y = t.y as usize + (t.h as usize).saturating_sub(48) / 2;
    draw_capsule_switch_spring(surf, sw_x, sw_y, 92, 48, knob_p, on, focused, pal);
    if draw_divider_below {
        surf.fill_rect(t.x as usize + 32, t.y as usize + t.h as usize - 1, t.w as usize - 64, 1, pal.border_subtle);
    }
}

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
        "Protected & Saved"
    } else {
        "Protected - Session"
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

    // Cache quarter-res backdrop with static phase=0 on Settings so hour/theme transitions
    // blur once and cache-hit at 0 cost on subsequent interactions.
    crate::ui::surfaces::capture_and_blur_quarter_backdrop(
        surf,
        pal,
        ui.current_local_hour(),
        0,
        &[(0, crate::ui::surfaces::BACKDROP_H)],
    );

    match cat {
        SettingsCategory::Root => {
            let root_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 256, CONTENT_W, 1144, RADIUS_L, 0, false, false, pal);
            let mut app_buf = [0u8; 40];
            let app_val = if ui.settings.high_contrast() {
                "High Contrast"
            } else {
                ui.settings.refresh_rate().short_label()
            };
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
            let mut bat_buf = [0u8; 12];
            let bat_val = if snap.battery.telemetry_valid {
                crate::ui::battery::format_battery_badge(&snap.battery, &mut bat_buf)
            } else {
                "No Sensor"
            };
            let mut sh_buf = [0u8; 40];
            let sh_val = if ui.screenshots.count() > 0 {
                format_count_label("", ui.screenshots.count(), " saved", &mut sh_buf)
            } else {
                ui.screenshots.format.label()
            };
            let mut lc_buf = [0u8; 40];
            let loc_val = if !ui.location.enabled {
                "Off"
            } else {
                format_count_label("On (", ui.location.granted_app_count(), " apps)", &mut lc_buf)
            };
            let root_vals = [
                (UiAction::SetSettingsCategory(SettingsCategory::Network), wifi_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Bluetooth), bt_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Audio), aud_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Battery), bat_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Screenshots), sh_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Location), loc_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Appearance), app_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Navigation), ui.reticle_mode().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::Privacy), priv_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Accessibility), ui.text_scale().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::System), ui.locale().name(), false),
            ];
            for (row_i, &(act, val, div)) in root_vals.iter().enumerate() {
                if let Some((idx, mut t)) = find_target_by_action(targets, act) {
                    let (sy, _) = ui.motion.stagger_child(row_i);
                    if sy > 0 {
                        t.y = t.y.saturating_add(sy as u32);
                    }
                    render_glass_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, root_bg, pal);
                }
            }

            draw_string_aa(surf, 52, 1428, "System & Advanced", pal.text1, pal.base0, 2);
            let adv_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1468, CONTENT_W, 240, RADIUS_L, 0, false, false, pal);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AboutDevice)) {
                render_glass_grouped_row(surf, t, "Moto G60", cap == Some(idx), k_focus == Some(idx), true, sc, adv_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)) {
                render_glass_grouped_row(surf, t, "Inspect Logs", cap == Some(idx), k_focus == Some(idx), false, sc, adv_bg, pal);
            }

            // Fullscreen Lower Overview Card (`1732..2564` aligned with `max_scroll_y = 320`)
            let ov_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1732, CONTENT_W, viewport_span_h(1732) + 320, RADIUS_L, 1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1772, "System Preferences & Integrity", pal.text0, ov_bg, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1834, ui.settings.persistence_posture().detail_label(), pal.cyan, ov_bg, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1894, "Changes persist automatically with checksum protection and capability enforcement.", pal.text1, ov_bg, 2);
            let mut st_b = [0u8; 40];
            let chip_fg = if ((pal.base0 >> 8) & 0xFF) > 0xA0 { pal.accent } else { pal.cyan };
            draw_pill_badge(surf, SCREEN_MARGIN_X + 32, 1972, 44, ui.theme().label(), pal.base1, chip_fg, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 280, 1972, 44, format_count_label("", priv_cnt, " permissions active", &mut st_b), pal.base1, pal.text0, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 2064, "Panel Geometry: 1080 x 2460 Native Portrait | Full-Edge Touch", pal.text0, ov_bg, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 2120, "Render Pipeline: Zero-Heap Composition | Capability-Gated Actions", pal.text1, ov_bg, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 32, 2190, 44, "1080 x 2460", pal.surface_alt, chip_fg, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 260, 2190, 44, "Touch: Full Area", pal.surface_alt, pal.ok, 2);
        }
        SettingsCategory::Network => render_settings_network(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Bluetooth => render_settings_bluetooth(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Audio => render_settings_audio(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Battery => render_settings_battery(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Screenshots => render_settings_screenshots(surf, ui, targets, sc, pal),
        SettingsCategory::Location => render_settings_location(surf, ui, snap, targets, sc, pal),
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
            let app_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 592, CONTENT_W, 464, RADIUS_L, 0, false, false, pal);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleTextScale) {
                render_glass_grouped_row(surf, t, ui.text_scale().label(), cap == Some(idx), k_focus == Some(idx), true, sc, app_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleHighContrast) {
                render_glass_toggle_row(surf, ui, t, 1, ui.settings.high_contrast(), cap == Some(idx), k_focus == Some(idx), true, sc, app_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleRefreshRate) {
                render_glass_grouped_row(surf, t, ui.settings.refresh_rate().label(), cap == Some(idx), k_focus == Some(idx), true, sc, app_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::DisplayTest)) {
                render_glass_grouped_row(surf, t, "Pattern grid", cap == Some(idx), k_focus == Some(idx), false, sc, app_bg, pal);
            }
            render_brightness_slider_card(surf, ui, snap, targets, 1080, false, pal);

            let prev_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1288, CONTENT_W, viewport_span_h(1288), RADIUS_L, 1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1328, "Live Theme & Readability Preview", pal.text0, prev_bg, sc);
            let sample_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X + 32, 1404, CONTENT_W - 64, 340, RADIUS_L, 2, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 64, 1448, "Ind OS Headline Sample", pal.text0, sample_bg, sc.max(3));
            draw_string_aa(surf, SCREEN_MARGIN_X + 64, 1524, "Proportional anti-aliased text scales dynamically across all apps.", pal.text1, sample_bg, ui.text_scale().body_scale());
            draw_pill_badge(surf, SCREEN_MARGIN_X + 64, 1640, 48, ui.theme().label(), pal.accent, pal.on_accent, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 320, 1640, 48, ui.text_scale().label(), pal.saffron_soft, pal.saffron, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 560, 1640, 48, ui.settings.refresh_rate().short_label(), pal.accent_soft, pal.cyan, 2);
            let mut hzb = [0u8; 40];
            let eff_hz = ui.settings.refresh_rate().effective_hz(snap.display_hw_hz) as usize;
            let hz_line = format_count_label("Display Panel: 1080 x 2460 @ ", eff_hz, " Hz", &mut hzb);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1796, hz_line, pal.cyan, prev_bg, 2);
            let mut hwb = [0u8; 40];
            let hw_line = if snap.display_hw_hz != 0 {
                format_count_label("MDSS Active Scanout: ", snap.display_hw_hz as usize, " Hz Video", &mut hwb)
            } else {
                "60 / 90 / 120 Hz motion & brightness remain active across apps."
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1852, hw_line, pal.text1, prev_bg, 2);
        }
        SettingsCategory::Navigation => {
            let nav_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 316, CONTENT_W, 348, RADIUS_L, 0, false, false, pal);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleReducedMotion) {
                render_glass_toggle_row(surf, ui, t, 2, ui.reduced_motion(), cap == Some(idx), k_focus == Some(idx), true, sc, nav_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleReticle) {
                render_glass_grouped_row(surf, t, ui.reticle_mode().label(), cap == Some(idx), k_focus == Some(idx), true, sc, nav_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::TouchTest)) {
                render_glass_grouped_row(surf, t, "Draw & verify", cap == Some(idx), k_focus == Some(idx), false, sc, nav_bg, pal);
            }
            let guide_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 692, CONTENT_W, viewport_span_h(692), RADIUS_L, 1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 732, "System Gesture & Navigation Guide", pal.text0, guide_bg, sc);
            for (gi, &(gtitle, gdesc)) in [
                ("1. Swipe up from bottom bar", "Return immediately to Home Screen from any full-screen app."),
                ("2. Swipe inward from left or right edge", "Navigate Back one screen cleanly without leaving stray modals."),
                ("3. Swipe down from top status bar", "Open Quick Panel with Wi-Fi, Bluetooth, Brightness, Volume & Location."),
                ("4. Three-button bottom navigation bar", "Back, Home & Apps stay pinned below every screen for one-tap access."),
            ].iter().enumerate() {
                let gy = 816 + gi * 320;
                let item_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X + 28, gy, CONTENT_W - 56, 280, RADIUS_L, 0, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 56, gy + 36, gtitle, pal.cyan, item_bg, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 56, gy + 112, gdesc, pal.text1, item_bg, 2);
            }
        }
        SettingsCategory::Privacy => {
            let p_hdr_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 304, CONTENT_W, 104, RADIUS_L, 1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 340, "App permissions & privacy policy controls", pal.text0, p_hdr_bg, 2);
            let mut sbuf = [0u8; 40];
            let sec_badge = if let Some(seq) = ui.last_audit_seq {
                format_count_label("Event #", seq as usize, "", &mut sbuf)
            } else {
                "Protected"
            };
            let sec_w = measure_str_px(sec_badge, 2) + 32;
            let sec_x = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(sec_w + 24);
            draw_pill_badge(surf, sec_x, 332, 48, sec_badge, pal.accent_soft, pal.accent, 2);
            for &scope in ConsentScope::ALL.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleConsent(scope)) {
                    let granted = ui.settings.is_consent_granted(scope);
                    let pressed = cap == Some(idx);
                    let focused = k_focus == Some(idx);
                    let card_bg = draw_glass_card(surf, ui, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, 0, pressed, focused, pal);
                    let badge_lbl = if granted { "Allowed" } else { "Off" };
                    let lbl_scale = sc.min(2);
                    draw_string_aa(surf, t.x as usize + 30, t.y as usize + 46, scope.label(), pal.text0, card_bg, lbl_scale);
                    let sw_x = (t.x as usize + t.w as usize).saturating_sub(124);
                    let sw_y = t.y as usize + (t.h as usize).saturating_sub(48) / 2;
                    let knob_p = ui.motion.toggle_progress_permille(10 + (scope as u32), granted);
                    draw_capsule_switch_spring(surf, sw_x, sw_y, 92, 48, knob_p, granted, focused, pal);
                    let bw = measure_str_px(badge_lbl, 2) + 28;
                    draw_pill_badge(
                        surf,
                        sw_x.saturating_sub(bw + 16),
                        t.y as usize + 40,
                        48,
                        badge_lbl,
                        if granted { pal.accent_soft } else { pal.surface_alt },
                        if granted { pal.accent } else { pal.text1 },
                        2,
                    );
                }
            }
            let lrn_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1024, CONTENT_W, 432, RADIUS_L, 1, false, false, pal);
            draw_text_clipped_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1054,
                628,
                "Personal Learning (On-Device)",
                pal.text0,
                Some(lrn_bg),
                sc,
            );
            draw_text_clipped_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1106,
                628,
                "Opt-in local learning only (no cloud telemetry).",
                pal.text1,
                Some(lrn_bg),
                2,
            );
            draw_text_clipped_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1150,
                940,
                ui.learner.last_event_summary,
                pal.cyan,
                Some(lrn_bg),
                2,
            );
            if let Some((idx, lt)) = find_target_by_action(targets, UiAction::LearnerToggleEnable) {
                let on = ui.learner.enabled;
                draw_pill_button(
                    surf,
                    lt.x as usize,
                    lt.y as usize,
                    lt.w as usize,
                    lt.h as usize,
                    RADIUS_M,
                    if on { "Enabled" } else { "Opt In" },
                    if on { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if let Some((idx, pt)) = find_target_by_action(targets, UiAction::LearnerTogglePause) {
                draw_pill_button(
                    surf,
                    pt.x as usize,
                    pt.y as usize,
                    pt.w as usize,
                    pt.h as usize,
                    RADIUS_M,
                    if ui.learner.paused { "Resume Learning" } else { "Pause Learning" },
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if let Some((idx, ct)) = find_target_by_action(targets, UiAction::LearnerClearAll) {
                draw_pill_button(
                    surf,
                    ct.x as usize,
                    ct.y as usize,
                    ct.w as usize,
                    ct.h as usize,
                    RADIUS_M,
                    "Clear Learned Data",
                    ButtonRole::Destructive,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if let Some((idx, oc)) = find_target_by_action(targets, UiAction::OpenCompanion) {
                draw_pill_button(
                    surf,
                    oc.x as usize,
                    oc.y as usize,
                    oc.w as usize,
                    oc.h as usize,
                    RADIUS_M,
                    "Open Ind Companion",
                    ButtonRole::Primary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            let foot_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1480, CONTENT_W, viewport_span_h(1480), RADIUS_L, 0, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1516, "Privacy & Local Processing", pal.text0, foot_bg, sc);
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1576,
                "All consent scopes above enforce fail-closed gating across hardware & AIS.",
                pal.text1,
                foot_bg,
                2,
            );
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1632,
                "Personal learning never collects message contents, credentials, or background logs.",
                pal.text1,
                foot_bg,
                2,
            );
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1880,
                "Pause, inspect, or wipe learned preferences cleanly at any moment.",
                pal.cyan,
                foot_bg,
                2,
            );
        }
        SettingsCategory::Accessibility => {
            let a11y_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 316, CONTENT_W, 696, RADIUS_L, 0, false, false, pal);
            let mut zbuf = [0u8; 40];
            let zoom_val = format_count_label("", ui.settings.magnifier_percent() as usize, "%", &mut zbuf);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleHighContrast) {
                render_glass_toggle_row(surf, ui, t, 1, ui.settings.high_contrast(), cap == Some(idx), k_focus == Some(idx), true, sc, a11y_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleTextScale) {
                render_glass_grouped_row(surf, t, ui.text_scale().label(), cap == Some(idx), k_focus == Some(idx), true, sc, a11y_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleMagnifier) {
                render_glass_grouped_row(surf, t, zoom_val, cap == Some(idx), k_focus == Some(idx), true, sc, a11y_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleSwitchAccess) {
                render_glass_toggle_row(surf, ui, t, 3, ui.settings.switch_scan_enabled(), cap == Some(idx), k_focus == Some(idx), true, sc, a11y_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleReducedMotion) {
                render_glass_toggle_row(surf, ui, t, 2, ui.reduced_motion(), cap == Some(idx), k_focus == Some(idx), true, sc, a11y_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleReticle) {
                render_glass_grouped_row(surf, t, ui.reticle_mode().label(), cap == Some(idx), k_focus == Some(idx), false, sc, a11y_bg, pal);
            }
            let a_foot = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1044, CONTENT_W, viewport_span_h(1044), RADIUS_L, 1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1088, "Accessibility & Assistive Controls", pal.text0, a_foot, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1156, "High Contrast, Text Scaling, Magnifier, and Switch Scan adjust live across every screen.", pal.text1, a_foot, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1224, "Hardware side-button scanning activates automatically when Switch Access is enabled.", pal.cyan, a_foot, 2);
        }
        SettingsCategory::System => {
            let sys_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 316, CONTENT_W, 756, RADIUS_L, 0, false, false, pal);
            let mut rbuf = [0u8; 40];
            let rev_s = format_count_label("Rev #", ui.settings.revision() as usize, "", &mut rbuf);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleTimezone) {
                render_glass_grouped_row(surf, t, ui.settings.timezone().label(), cap == Some(idx), k_focus == Some(idx), true, sc, sys_bg, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleClock24h) {
                render_glass_toggle_row(surf, ui, t, 4, ui.settings.clock_24h(), cap == Some(idx), k_focus == Some(idx), true, sc, sys_bg, pal);
            }
            for &(act, val, div) in [
                (UiAction::CycleLocale, ui.locale().name(), true),
                (UiAction::VerifySettingsIntegrity, rev_s, true),
                (UiAction::ResetSettingsDefaults, "Factory safe", true),
                (UiAction::OpenScreen(ShellScreen::AboutDevice), "Moto G60", true),
                (UiAction::OpenScreen(ShellScreen::HardwareDiagnostics), "Open", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_glass_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, sys_bg, pal);
                }
            }

            // Honest Storage Posture Card (`y = 1100..1320`)
            let pos_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1100, CONTENT_W, 220, RADIUS_L, 1, false, false, pal);
            let mut cbuf = [0u8; 20];
            let c_hex = format_u64_buf(ui.settings.checksum(), &mut cbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1130, "Persistence Posture", pal.text0, pos_bg, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1188, ui.settings.persistence_posture().detail_label(), pal.text1, pos_bg, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 30, 1246, "CHECKSUM:", pal.text1, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 210, 1246, c_hex, pal.accent, 2);
            if ui.persisted_boot_count > 0 {
                let mut bbuf = [0u8; 40];
                let boot_s = format_count_label("Boot #", ui.persisted_boot_count as usize, "", &mut bbuf);
                draw_pill_badge(surf, SCREEN_MARGIN_X + 700, 1238, 44, boot_s, pal.accent_soft, pal.accent, 2);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::RestartDevice) {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize,
                    RADIUS_M, t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal,
                );
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ShutdownDevice) {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize,
                    RADIUS_M, t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
                );
            }
            let s_foot = draw_glass_card(surf, ui, SCREEN_MARGIN_X, 1492, CONTENT_W, viewport_span_h(1492), RADIUS_L, 0, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1534, "Storage Safety & Reboot Integrity", pal.text0, s_foot, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1602, "System settings, alarms, messages, contacts, and installed packages verify on boot.", pal.text1, s_foot, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1668, "Restart or Power Off flushes pending writes cleanly before firmware handoff.", pal.cyan, s_foot, 2);
        }
    }

    if !matches!(
        cat,
        SettingsCategory::Network
            | SettingsCategory::Bluetooth
            | SettingsCategory::Audio
            | SettingsCategory::Battery
            | SettingsCategory::Screenshots
            | SettingsCategory::Location
    ) {
        render_viewport_footer(surf, ui.status_banner, pal);
    }
}

fn render_settings_location<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let hw = &snap.location_hw;
    let loc = &ui.location;

    draw_elevated_card(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 276, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "Location Services & GNSS", pal.text0, pal.base1, sc.min(3));
    let badge_lbl = if !loc.enabled {
        "Off"
    } else if loc.last_fix.valid {
        "Fix Active"
    } else if hw.qmi_loc_online {
        "Ready"
    } else {
        "Searching"
    };
    let (bbg, bfg) = if !loc.enabled {
        (pal.surface_alt, pal.text1)
    } else if loc.last_fix.valid || hw.qmi_loc_online {
        (pal.accent_soft, pal.ok)
    } else {
        (pal.saffron_soft, pal.saffron)
    };
    let bw = measure_str_px(badge_lbl, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(bw + 24),
        322,
        42,
        badge_lbl,
        bbg,
        bfg,
        2,
    );
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 382, hw.status_summary, pal.text1, pal.base1, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 430, hw.active_provider.label(), pal.cyan, pal.base1, 2);
    if loc.last_fix.valid {
        let mut lat_b = [0u8; 16];
        let mut lon_b = [0u8; 16];
        let mut cb = [0u8; 40];
        let lat_s = crate::ui::location::format_microdeg(loc.last_fix.lat_e6, &mut lat_b);
        let lon_s = crate::ui::location::format_microdeg(loc.last_fix.lon_e6, &mut lon_b);
        let mut pos = 0usize;
        for seg in ["Fix: ", lat_s, ", ", lon_s] {
            for &ch in seg.as_bytes() {
                if pos < cb.len() {
                    cb[pos] = ch;
                    pos += 1;
                }
            }
        }
        let coords = core::str::from_utf8(&cb[..pos]).unwrap_or("Fix: available");
        draw_mono_string(surf, SCREEN_MARGIN_X + 28, 480, coords, pal.ok, 2);
    } else {
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            480,
            "Coordinates: unavailable (never fabricated)",
            pal.text1,
            pal.base1,
            2,
        );
    }

    if let Some((idx, t)) = find_target_by_action(targets, UiAction::LocationToggleMaster) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            if loc.enabled { "Location: On" } else { "Location: Off" },
            if loc.enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, t)) = find_target_by_action(targets, UiAction::LocationCycleMode) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            loc.mode.label(),
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    draw_string_aa(surf, 52, 736, "Per-App Location Access (Revocable, Foreground-Only)", pal.text1, pal.base0, 2);
    draw_elevated_card(surf, SCREEN_MARGIN_X, 780, CONTENT_W, 432, RADIUS_L, pal.base1, false, false, pal);
    let apps = [
        (crate::ui::location::LocationAppId::Camera, true),
        (crate::ui::location::LocationAppId::Clock, true),
        (crate::ui::location::LocationAppId::Messages, true),
        (crate::ui::location::LocationAppId::IndStore, false),
    ];
    for &(app, div) in apps.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::LocationToggleAppPerm(app)) {
            let val = if loc.is_app_allowed(app) { "Allowed" } else { "Denied" };
            render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
        }
    }

    if let Some((idx, t)) = find_target_by_action(targets, UiAction::LocationRequestProbeFix) {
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

    draw_elevated_card(surf, SCREEN_MARGIN_X, 1384, CONTENT_W, viewport_span_h(1384), RADIUS_L, pal.surface_alt, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1428, "Privacy & Satellite Accuracy", pal.text0, pal.surface_alt, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1496, "Ind OS never runs hidden background tracking or synthesizes fake coordinates.", pal.text1, pal.surface_alt, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1560, "Apps may query coordinates only while explicitly allowed and foreground-active.", pal.cyan, pal.surface_alt, 2);
    render_viewport_footer(surf, ui.status_banner, pal);
}

fn render_settings_screenshots<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let st = &ui.screenshots;

    draw_elevated_card(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 324, "Display Framebuffer Capture", pal.text0, pal.base1, sc.min(3));
    let mut cbuf = [0u8; 40];
    let cnt_lbl = format_count_label("", st.count(), "/8 Saved", &mut cbuf);
    let bw = measure_str_px(cnt_lbl, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(bw + 24),
        322,
        42,
        cnt_lbl,
        pal.accent_soft,
        pal.accent,
        2,
    );
    let mode_lbl = if st.save_location == crate::ui::screenshot::ScreenshotSaveLocation::VolatileRamOnly {
        "Mode: RAM gallery preview (volatile)"
    } else if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
        "Mode: Atomic IndFS extent persistence active"
    } else {
        "Mode: IndFS configured (awaiting writable storage)"
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, mode_lbl, pal.text1, pal.base1, 2);
    let last_lbl = if let Some(err) = st.last_error {
        err
    } else if let Some(entry) = st.entries.iter().rev().find(|e| e.active) {
        entry.filename_str()
    } else {
        "No capture triggered in session yet"
    };
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 28,
        436,
        last_lbl,
        if st.last_error.is_some() { pal.alert } else { pal.cyan },
        pal.base1,
        2,
    );

    draw_elevated_card(surf, SCREEN_MARGIN_X, 560, CONTENT_W, 540, RADIUS_L, pal.base1, false, false, pal);
    let rows = [
        (UiAction::ScreenshotCycleFormat, st.format.label(), true),
        (UiAction::ScreenshotCycleLocation, st.save_location.label(), true),
        (UiAction::ScreenshotToggleNotify, if st.notify_enabled { "On" } else { "Off" }, true),
        (UiAction::ScreenshotTogglePreview, if st.preview_enabled { "On" } else { "Off" }, true),
        (UiAction::ScreenshotCycleShortcut, st.shortcut.label(), false),
    ];
    for &(act, val, div) in rows.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
        }
    }

    for &(act, role) in &[
        (UiAction::CaptureScreenshotNow, ButtonRole::Primary),
        (UiAction::ScreenshotOpenGallery, ButtonRole::Secondary),
    ] {
        if let Some((idx, tb)) = find_target_by_action(targets, act) {
            draw_pill_button(
                surf, tb.x as usize, tb.y as usize, tb.w as usize, tb.h as usize, RADIUS_M,
                tb.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    draw_elevated_card(surf, SCREEN_MARGIN_X, 1272, CONTENT_W, viewport_span_h(1272), RADIUS_L, pal.surface_alt, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1312, "Shortcut Policy & Storage Format", pal.text0, pal.surface_alt, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1378, "Power short/long, single Vol-/+, and Fastboot chords stay intact.", pal.text1, pal.surface_alt, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1442, "Full 1080 x 2460 captures store atomically to Screenshots Gallery.", pal.cyan, pal.surface_alt, 2);
    render_viewport_footer(surf, ui.status_banner, pal);
}

fn render_settings_battery<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let bat = &snap.battery;

    draw_elevated_card(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 796, RADIUS_L, pal.base1, false, false, pal);
    let mut pbuf = [0u8; 12];
    let pct_str = crate::ui::battery::format_battery_badge(bat, &mut pbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 330, pct_str, pal.text0, pal.base1, sc.max(4));
    let (badge_bg, badge_fg) = if !bat.telemetry_valid {
        (pal.saffron_soft, pal.saffron)
    } else if bat.alert_level == crate::ui::battery::BatteryAlertLevel::Critical {
        (pal.alert, pal.on_accent)
    } else if bat.charging_state.is_charging()
        || bat.charging_state == crate::ui::battery::BatteryChargingState::Full
    {
        (pal.accent_soft, pal.ok)
    } else {
        (pal.surface_alt, pal.text0)
    };
    let st_lbl = bat.charging_state.label();
    let bw = measure_str_px(st_lbl, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(bw + 24),
        334,
        46,
        st_lbl,
        badge_bg,
        badge_fg,
        2,
    );
    // Wide Visual Battery Bar (`y = 416`)
    let bar_w = CONTENT_W - 56;
    fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, 416, bar_w, 28, 14, pal.surface_alt);
    if let Some(pct) = bat.soc_pct {
        if bat.telemetry_valid {
            let bpct = (pct as usize).clamp(1, 100);
            let fill_w = (bar_w * bpct / 100).max(28);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, 416, fill_w, 28, 14, badge_fg);
        }
    }
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 466, bat.status_summary, pal.text1, pal.base1, 2);
    surf.fill_rect(SCREEN_MARGIN_X + 28, 520, CONTENT_W - 56, 1, pal.border_subtle);

    let mut vbuf = [0u8; 40];
    let vbat_str = if let Some(mv) = bat.vbat_mv {
        format_count_label("", mv as usize, " mV", &mut vbuf)
    } else {
        "Unavailable"
    };
    let mut ubuf = [0u8; 40];
    let vbus_str = if let Some(mv) = bat.vbus_mv {
        format_count_label("", mv as usize, " mV", &mut ubuf)
    } else if bat.usb_present {
        "Connected (VBUS uncalibrated)"
    } else {
        "Unplugged"
    };
    let mut tbuf = [0u8; 12];
    let temp_str = if let Some(dc) = bat.temp_deci_c {
        format_deci_c_buf(dc as i32, &mut tbuf)
    } else {
        "Unavailable"
    };
    let mut rbuf = [0u8; 40];
    let hw_str = if bat.is_soc_estimated() {
        "Estimated (VBAT OCV)"
    } else if bat.pmic_probed {
        format_count_label("QGauge Active (", bat.refresh_count as usize, ")", &mut rbuf)
    } else {
        "Unavailable"
    };

    let rows = [
        ("Charging Source", bat.charging_source.label(), pal.text0),
        ("Battery Voltage", vbat_str, pal.text0),
        ("USB / Input Rail", vbus_str, pal.text1),
        ("Battery Temp", temp_str, pal.text0),
        ("Health / Alert", bat.health.label(), if bat.alert_level == crate::ui::battery::BatteryAlertLevel::Normal { pal.text0 } else { pal.warn }),
        ("Sensor Path", hw_str, pal.text1),
    ];
    for (i, &(k, v, vc)) in rows.iter().enumerate() {
        let ry = 548 + i * 86;
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry, k, pal.text1, pal.base1, 2);
        draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, ry, 580, v, vc, pal.base1, 2);
    }

    for &(act, role) in &[
        (UiAction::RefreshBatteryStatus, ButtonRole::Primary),
        (UiAction::OpenScreen(ShellScreen::PowerOptions), ButtonRole::Secondary),
        (UiAction::OpenScreen(ShellScreen::HardwareDiagnostics), ButtonRole::Secondary),
    ] {
        if let Some((idx, tb)) = find_target_by_action(targets, act) {
            draw_pill_button(
                surf, tb.x as usize, tb.y as usize, tb.w as usize, tb.h as usize, RADIUS_M,
                tb.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1384, CONTENT_W, viewport_span_h(1384), RADIUS_L, pal.surface_alt, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1428, "Battery Health & Power Policy", pal.text0, pal.surface_alt, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1496, "Readings come directly from hardware telemetry and remain honest when disconnected.", pal.text1, pal.surface_alt, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1562, "Low battery (<=15%) and critical thresholds (<=5%) trigger alert banners automatically.", pal.cyan, pal.surface_alt, 2);
    render_viewport_footer(surf, ui.status_banner, pal);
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
    let _pcm = AudioPcmRingSpec::CANONICAL_48K;

    // 1. Audio & Sound Output Card (`y = 300..548`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 248, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "Sound & Output Routing", pal.text0, pal.base1, sc);
    let badge_bg = if snap.audio_driver_ready { pal.accent_soft } else { pal.saffron_soft };
    let badge_fg = if snap.audio_driver_ready { pal.accent } else { pal.saffron };
    draw_pill_badge(
        surf,
        740,
        324,
        42,
        if snap.audio_driver_ready { "Ready" } else { "Idle" },
        badge_bg,
        badge_fg,
        2,
    );
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.audio_hw_path.label(), pal.text1, pal.base1, 2);

    let mut rbuf = [0u8; 40];
    let ring_s = format_count_label("48 kHz Stereo  |  Frames: ", snap.audio_frames_mixed.max(ui.audio_svc.pcm_frames_mixed as u32) as usize, "", &mut rbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 434, "Playback Mix", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 434, 620, ring_s, pal.text0, pal.base1, 2);

    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 482, "Vibration", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 482, 680, if snap.haptics_driver_ready { "Ready" } else { "Not Wired" }, pal.text1, pal.base1, 2);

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

    for (i, &stream) in AudioStreamKind::ALL.iter().enumerate() {
        let ry = 684 + i * 152;
        let st_bg = draw_glass_card(surf, ui, SCREEN_MARGIN_X, ry, CONTENT_W, 132, RADIUS_L, 0, false, false, pal);
        let pct = ui.settings.stream_volume(stream) as usize;
        let muted = ui.settings.silent_mode() && matches!(stream, AudioStreamKind::Media | AudioStreamKind::Ring);
        let disp_pct = if muted { 0 } else { pct };

        if let Some((idx, vm)) = find_target_by_action(targets, UiAction::StepStreamVolume(stream, -10)) {
            draw_pill_button(
                surf, vm.x as usize, vm.y as usize, vm.w as usize, vm.h as usize, RADIUS_M,
                "-", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        let s_name = match stream {
            AudioStreamKind::Media => "Media Volume",
            AudioStreamKind::Ring => "Ring Volume",
            AudioStreamKind::Alarm => "Alarm Volume",
        };
        let mut vbuf = [0u8; 40];
        let val_s = format_count_label("", disp_pct, "%", &mut vbuf);
        let focused_s = k_focus.map_or(false, |fi| {
            targets.get(fi).map_or(false, |t| matches!(t.action, UiAction::StepStreamVolume(s, _) if s == stream))
        });
        let _ = st_bg;
        draw_liquid_slider(surf, SCREEN_MARGIN_X + 168, ry + 30, 628, 72, disp_pct as u8, s_name, val_s, focused_s, pal);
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

    if let Some((idx, tb)) = find_target_by_action(targets, UiAction::TestAudioChime) {
        draw_pill_button(
            surf, tb.x as usize, tb.y as usize, tb.w as usize, tb.h as usize, RADIUS_M,
            tb.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    draw_elevated_card(surf, SCREEN_MARGIN_X, 1500, CONTENT_W, viewport_span_h(1500), RADIUS_L, pal.surface_alt, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1544, "Audio Focus & Output Policy", pal.text0, pal.surface_alt, sc);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1612, "Media, Ring, and Alarm streams coordinate cleanly so alarm & call audio take priority.", pal.text1, pal.surface_alt, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1676, "Silent mode mutes media and ring tones without suppressing alarms.", pal.cyan, pal.surface_alt, 2);
    render_viewport_footer(surf, ui.status_banner, pal);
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

    match ui.bluetooth.view {
        BtSettingsView::Main => {
            // 1. Consumer Bluetooth Status Hero Card (`y = 300..540`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
            let connected_peer = ui.bluetooth.connected_device();
            let hero_title = if let Some(peer) = connected_peer {
                peer.name_str()
            } else {
                "Bluetooth"
            };
            let mut hbuf = [0u8; 44];
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                326,
                truncate_ascii_preview(hero_title, 22, &mut hbuf),
                pal.text0,
                pal.base1,
                sc,
            );

            let is_conn = ui.bluetooth.phase == BtRadioPhase::Connected;
            let (badge_bg, badge_fg, badge_lbl) = if !ui.bluetooth.desired_enabled && !snap.bt_driver_ready {
                (pal.surface_alt, pal.text1, "Off")
            } else if is_conn {
                (pal.accent_soft, pal.ok, "Connected")
            } else if snap.bt_driver_ready {
                (pal.accent_soft, pal.accent, ui.bluetooth.phase.label())
            } else if snap.bt_hw_initializing {
                (pal.saffron_soft, pal.saffron, "Starting")
            } else {
                (pal.saffron_soft, pal.saffron, ui.bluetooth.phase.label())
            };
            let bt_bw = measure_str_px(badge_lbl, 2) + 32;
            let bt_bx = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(bt_bw + 24);
            draw_pill_badge(surf, bt_bx, 324, 42, badge_lbl, badge_bg, badge_fg, 2);

            let sub_msg = if is_conn {
                "Connected and ready to send or receive files"
            } else if ui.bluetooth.last_error.is_some() {
                ui.bluetooth.last_error.unwrap_or("Bluetooth unavailable")
            } else if snap.bt_driver_ready {
                if ui.bluetooth.discoverable {
                    "Visible to nearby phones and accessories"
                } else {
                    "Ready to connect and share files"
                }
            } else if snap.bt_hw_initializing {
                "Starting Bluetooth wireless..."
            } else {
                "Turn on Bluetooth to connect and share files"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, sub_msg, pal.text1, pal.base1, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 444, "Visibility", pal.text1, pal.base1, 2);
            let vis_lbl = if !ui.bluetooth.desired_enabled {
                "Hidden (Bluetooth Off)"
            } else if ui.bluetooth.discoverable {
                "Visible to nearby devices"
            } else {
                "Hidden to new scans"
            };
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 444, 600, vis_lbl, pal.text0, pal.base1, 2);

            let mut pcnt_buf = [0u8; 40];
            let paired_summary = format_count_label("Paired devices: ", ui.bluetooth.paired_count(), "", &mut pcnt_buf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 488, paired_summary, pal.text1, pal.base1, 2);
            let share_state = if ui.bluetooth.transfer_phase.is_active() {
                ui.bluetooth.transfer_phase.label()
            } else {
                "File Share Ready"
            };
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 488, 520, share_state, pal.cyan, pal.base1, 2);

            // 2. Primary Consumer Actions (`y = 564`, `y = 668`)
            if let Some((idx, tg)) = find_target_by_action(targets, UiAction::BtToggleRadio) {
                let lbl = if ui.bluetooth.desired_enabled { "Bluetooth: On" } else { "Bluetooth: Off" };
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
                let lbl = if ui.bluetooth.discoverable { "Visible: On" } else { "Visible: Off" };
                draw_pill_button(
                    surf, disc_b.x as usize, disc_b.y as usize, disc_b.w as usize, disc_b.h as usize, RADIUS_M,
                    lbl, if ui.bluetooth.discoverable { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            if let Some((idx, send_b)) = find_target_by_action(targets, UiAction::BtOpenSendPicker)
                .or_else(|| find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Transfer)))
            {
                draw_pill_button(
                    surf, send_b.x as usize, send_b.y as usize, send_b.w as usize, send_b.h as usize, RADIUS_M,
                    send_b.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            if let Some((idx, diag_b)) = find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Diagnostics)) {
                draw_pill_button(
                    surf, diag_b.x as usize, diag_b.y as usize, diag_b.w as usize, diag_b.h as usize, RADIUS_M,
                    diag_b.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }

            // 3. Incoming File Request Banner (`y = 776..1010`)
            let has_incoming = ui.bluetooth.transfer_phase == BtTransferUiPhase::IncomingOffer;
            if has_incoming {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 776, CONTENT_W, 232, RADIUS_L, pal.accent_soft, true, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 796, "Incoming Bluetooth File", pal.text0, pal.accent_soft, sc);
                let mut fbuf = [0u8; 44];
                let fname = truncate_ascii_preview(ui.bluetooth.active_transfer.filename_str(), 22, &mut fbuf);
                let mut szb = [0u8; 20];
                let sz = format_bytes_compact(ui.bluetooth.active_transfer.total_bytes, &mut szb);
                draw_pill_badge(
                    surf,
                    SCREEN_MARGIN_X + CONTENT_W - 148,
                    796,
                    38,
                    ui.bluetooth.active_transfer.kind.badge(),
                    pal.base1,
                    pal.cyan,
                    2,
                );
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 846, fname, pal.text0, pal.accent_soft, 2);
                draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 846, 300, sz, pal.text1, pal.accent_soft, 2);

                if let Some((idx, acc)) = find_target_by_action(targets, UiAction::BtAcceptIncomingTransfer) {
                    draw_pill_button(surf, acc.x as usize, acc.y as usize, acc.w as usize, acc.h as usize, RADIUS_M, "Accept", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                if let Some((idx, dec)) = find_target_by_action(targets, UiAction::BtDeclineIncomingTransfer) {
                    draw_pill_button(surf, dec.x as usize, dec.y as usize, dec.w as usize, dec.h as usize, RADIUS_M, "Decline", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // 4. Paired Devices List
            let paired_hdr_y = if has_incoming { 1032usize } else { 776usize };
            let paired_list_y = paired_hdr_y + 58;
            let max_paired_rows = if has_incoming { 2usize } else { 3usize };
            let mut pbuf = [0u8; 40];
            let p_hdr = format_count_label("Paired Devices (", ui.bluetooth.paired_count(), ")", &mut pbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 8, paired_hdr_y + 4, p_hdr, pal.text0, pal.base0, sc);

            let mut row = 0usize;
            if ui.bluetooth.paired_count() == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, paired_list_y, CONTENT_W, 124, RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, paired_list_y + 24, "No paired Bluetooth devices", pal.text0, pal.surface_alt, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, paired_list_y + 68, "Tap Scan Nearby above to discover another phone", pal.text1, pal.surface_alt, 2);
            } else {
                for d in ui.bluetooth.devices.iter() {
                    if !d.active || row >= max_paired_rows {
                        continue;
                    }
                    let ry = paired_list_y + row * 136;
                    let is_this_conn = ui.bluetooth.phase == BtRadioPhase::Connected && ui.bluetooth.selected_device_id == Some(d.id);
                    draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 120, RADIUS_L, pal.base1, is_this_conn, false, pal);
                    let mut nbuf = [0u8; 44];
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 22, truncate_ascii_preview(d.name_str(), 22, &mut nbuf), pal.text0, pal.base1, sc);
                    let status_txt = if is_this_conn { "Connected" } else { d.class.label() };
                    let (sbg, sfg) = if is_this_conn { (pal.accent_soft, pal.ok) } else { (pal.surface_alt, pal.text1) };
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, ry + 68, 36, status_txt, sbg, sfg, 2);

                    if let Some((idx, c_b)) = find_target_by_action(targets, UiAction::BtAttemptConnect(d.id))
                        .or_else(|| find_target_by_action(targets, UiAction::BtDisconnect(d.id)))
                    {
                        let role = if c_b.action == UiAction::BtDisconnect(d.id) { ButtonRole::Primary } else { ButtonRole::Secondary };
                        draw_pill_button(surf, c_b.x as usize, c_b.y as usize, c_b.w as usize, c_b.h as usize, RADIUS_M, c_b.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    if let Some((idx, u_b)) = find_target_by_action(targets, UiAction::BtUnpairDevice(d.id)) {
                        draw_pill_button(surf, u_b.x as usize, u_b.y as usize, u_b.w as usize, u_b.h as usize, RADIUS_M, u_b.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    row += 1;
                }
            }

            // 5. Nearby Discovered Devices (`scan_card_y`)
            let scan_card_y = paired_list_y + (row.max(1)) * 136 + 20;
            let bt_shown = ui.bluetooth.last_scan_count.min(3);
            let bt_card_h = if bt_shown > 0 { 130 + bt_shown * 120 } else { 196 };
            if scan_card_y + bt_card_h <= VIEWPORT_BODY_BOTTOM_Y {
                draw_elevated_card(surf, SCREEN_MARGIN_X, scan_card_y, CONTENT_W, bt_card_h, RADIUS_L, pal.surface_alt, false, false, pal);
                let mut sb = [0u8; 40];
                let s_lbl = format_count_label("Nearby Devices (", ui.bluetooth.last_scan_count, ")", &mut sb);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, scan_card_y + 24, s_lbl, pal.text0, pal.surface_alt, sc);
                let scan_sub = ui.bluetooth.last_error.or(ui.bluetooth.last_notice).unwrap_or("Tap Scan Nearby to find phones");
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, scan_card_y + 72, scan_sub, pal.text1, pal.surface_alt, 2);

                if bt_shown > 0 {
                    let mut srow = 0usize;
                    for (raw_idx, d) in ui.bluetooth.scan_results.iter().enumerate() {
                        if !d.active || srow >= 3 {
                            continue;
                        }
                        if let Some((idx, t)) = find_target_by_action(targets, UiAction::BtPairScanned(raw_idx)) {
                            let mut dbuf = [0u8; 17];
                            let m_s = format_mac_colon(&d.addr, &mut dbuf);
                            let nm = if d.name_len > 0 { d.name_str() } else { "Unnamed Device" };
                            let mut nb = [0u8; 44];
                            render_scan_row_card(
                                surf,
                                t,
                                truncate_ascii_preview(nm, 20, &mut nb),
                                if d.name_len > 0 { "Tap to pair & connect" } else { m_s },
                                cap == Some(idx),
                                k_focus == Some(idx),
                                sc,
                                pal,
                            );
                        }
                        srow += 1;
                    }
                } else {
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, scan_card_y + 128, "No nearby devices found yet. Ensure other phone is discoverable.", pal.text1, pal.surface_alt, 2);
                }
            }

            let footer_y = scan_card_y + bt_card_h + 20;
            if footer_y + 128 <= VIEWPORT_BODY_BOTTOM_Y {
                draw_elevated_card(surf, SCREEN_MARGIN_X, footer_y, CONTENT_W, viewport_span_h(footer_y), RADIUS_L, pal.base1, false, false, pal);
                if ui.bluetooth.active_transfer.active {
                    let mut fb = [0u8; 44];
                    let fn_s = truncate_ascii_preview(ui.bluetooth.active_transfer.filename_str(), 22, &mut fb);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, footer_y + 28, fn_s, pal.text0, pal.base1, sc);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, footer_y + 84, ui.bluetooth.active_transfer.status_msg, pal.cyan, pal.base1, 2);
                } else {
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, footer_y + 28, "Bluetooth File Sharing (OPP)", pal.text0, pal.base1, sc);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, footer_y + 84, "Connect to a peer and tap Send File to share screenshots, photos, or PDFs.", pal.text1, pal.base1, 2);
                }
            }
        }

        BtSettingsView::FilePicker => {
            if let Some((idx, bk)) = find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Main)) {
                draw_pill_button(surf, bk.x as usize, bk.y as usize, bk.w as usize, bk.h as usize, RADIUS_M, "< Back", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, tr)) = find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Transfer)) {
                draw_pill_button(surf, tr.x as usize, tr.y as usize, tr.w as usize, tr.h as usize, RADIUS_M, tr.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 408, CONTENT_W, 132, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 430, "Choose a File to Send", pal.text0, pal.base1, sc);
            if let Some(peer) = ui.bluetooth.connected_device() {
                let mut nb = [0u8; 44];
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 484, truncate_ascii_preview(peer.name_str(), 26, &mut nb), pal.ok, pal.base1, 2);
            } else {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 484, "Not connected to a phone yet — connect first to send", pal.saffron, pal.base1, 2);
            }

            let mut shown = 0usize;
            for (i, entry) in ui.bluetooth.picker_files.iter().enumerate() {
                if !entry.active || shown >= 6 {
                    continue;
                }
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::BtSendPickedFile(i)) {
                    let is_cap = cap == Some(idx);
                    let is_foc = k_focus == Some(idx);
                    let bg = if is_cap { pal.accent_soft } else { pal.base1 };
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, bg, is_cap, is_foc, pal);
                    draw_pill_badge(surf, t.x as usize + 24, t.y as usize + 34, 40, entry.kind.badge(), pal.surface_alt, pal.cyan, 2);
                    let mut fb = [0u8; 44];
                    draw_string_aa(surf, t.x as usize + 136, t.y as usize + 22, truncate_ascii_preview(entry.name_str(), 22, &mut fb), pal.text0, bg, sc);
                    let mut szb = [0u8; 20];
                    let sz = format_bytes_compact(entry.size_bytes, &mut szb);
                    draw_string_aa(surf, t.x as usize + 136, t.y as usize + 68, sz, pal.text1, bg, 2);
                    draw_pill_badge(surf, t.x as usize + t.w as usize - 140, t.y as usize + 34, 42, "Send", pal.accent_soft, pal.accent, 2);
                }
                shown += 1;
            }
            if shown == 0 {
                draw_status_state_card(
                    surf,
                    SCREEN_MARGIN_X,
                    564,
                    CONTENT_W,
                    440,
                    UiConditionKind::Empty,
                    "No files ready to send",
                    "Capture a screenshot or save a document in IndOS first",
                    Some("Received Bluetooth files will also appear here"),
                    sc,
                    pal,
                );
            }
        }

        BtSettingsView::Transfer => {
            if let Some((idx, bk)) = find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Main)) {
                draw_pill_button(surf, bk.x as usize, bk.y as usize, bk.w as usize, bk.h as usize, RADIUS_M, "< Back", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, snd)) = find_target_by_action(targets, UiAction::BtOpenSendPicker) {
                draw_pill_button(surf, snd.x as usize, snd.y as usize, snd.w as usize, snd.h as usize, RADIUS_M, snd.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 412, CONTENT_W, 488, RADIUS_L, pal.base1, false, false, pal);
            if !ui.bluetooth.active_transfer.active {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 444, "No Active File Transfer", pal.text0, pal.base1, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 504, "Tap Send File above to push a file to a connected device.", pal.text1, pal.base1, 2);
            } else {
                let tr = &ui.bluetooth.active_transfer;
                let dir_lbl = match tr.direction {
                    BtTransferDirection::Send => "Sending File",
                    BtTransferDirection::Receive => "Receiving File",
                };
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 440, dir_lbl, pal.text0, pal.base1, sc);
                draw_pill_badge(surf, SCREEN_MARGIN_X + CONTENT_W - 220, 438, 40, tr.kind.badge(), pal.surface_alt, pal.cyan, 2);

                let mut nb = [0u8; 44];
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 500, truncate_ascii_preview(tr.filename_str(), 24, &mut nb), pal.text0, pal.base1, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 548, tr.peer_str(), pal.text1, pal.base1, 2);

                let pct = tr.percent_u8() as usize;
                let bar_x = SCREEN_MARGIN_X + 28;
                let bar_y = 612usize;
                let bar_w = CONTENT_W - 56;
                fill_rounded_rect(surf, bar_x, bar_y, bar_w, 28, 14, pal.surface_alt);
                let fill_w = (bar_w * pct) / 100;
                if fill_w >= 12 {
                    let fill_col = match ui.bluetooth.transfer_phase {
                        BtTransferUiPhase::Failed => pal.saffron,
                        BtTransferUiPhase::Completed => pal.ok,
                        _ => pal.accent,
                    };
                    fill_rounded_rect(surf, bar_x, bar_y, fill_w, 28, 14, fill_col);
                }

                let mut done_b = [0u8; 20];
                let mut tot_b = [0u8; 20];
                let done_s = format_bytes_compact(tr.bytes_done, &mut done_b);
                let tot_s = format_bytes_compact(tr.total_bytes, &mut tot_b);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 660, done_s, pal.text1, pal.base1, 2);
                draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 660, 260, tot_s, pal.text0, pal.base1, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 708, tr.status_msg, pal.cyan, pal.base1, 2);

                if let Some((idx, acc)) = find_target_by_action(targets, UiAction::BtAcceptIncomingTransfer) {
                    draw_pill_button(surf, acc.x as usize, acc.y as usize, acc.w as usize, acc.h as usize, RADIUS_M, "Accept", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                if let Some((idx, dec)) = find_target_by_action(targets, UiAction::BtDeclineIncomingTransfer) {
                    draw_pill_button(surf, dec.x as usize, dec.y as usize, dec.w as usize, dec.h as usize, RADIUS_M, "Decline", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                if let Some((idx, can)) = find_target_by_action(targets, UiAction::BtCancelTransfer)
                    .or_else(|| find_target_by_action(targets, UiAction::BtDismissTransferBanner))
                {
                    let role = if can.action == UiAction::BtCancelTransfer { ButtonRole::Destructive } else { ButtonRole::Secondary };
                    draw_pill_button(surf, can.x as usize, can.y as usize, can.w as usize, can.h as usize, RADIUS_M, can.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            draw_string_aa(surf, SCREEN_MARGIN_X + 8, 928, "Recent Transfers", pal.text0, pal.base0, sc);
            if ui.bluetooth.history_count == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 984, CONTENT_W, 140, RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1028, "No completed transfers yet", pal.text1, pal.surface_alt, 2);
            } else {
                for (i, h) in ui.bluetooth.history.iter().take(ui.bluetooth.history_count).enumerate() {
                    let hy = 984 + i * 126;
                    draw_elevated_card(surf, SCREEN_MARGIN_X, hy, CONTENT_W, 112, RADIUS_L, pal.base1, false, false, pal);
                    let mut fb = [0u8; 44];
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, hy + 20, truncate_ascii_preview(h.filename_str(), 22, &mut fb), pal.text0, pal.base1, 2);
                    let mut szb = [0u8; 20];
                    let sz = format_bytes_compact(h.total_bytes, &mut szb);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, hy + 64, sz, pal.text1, pal.base1, 2);
                    let out_lbl = h.outcome.map_or("Done", BtTransferOutcome::label);
                    let (obg, ofg) = if matches!(h.outcome, Some(BtTransferOutcome::Sent | BtTransferOutcome::Received)) {
                        (pal.accent_soft, pal.ok)
                    } else {
                        (pal.saffron_soft, pal.saffron)
                    };
                    draw_pill_badge(surf, SCREEN_MARGIN_X + CONTENT_W - 184, hy + 34, 40, out_lbl, obg, ofg, 2);
                }
            }
        }

        BtSettingsView::Diagnostics => {
            if let Some((idx, bk)) = find_target_by_action(targets, UiAction::BtSetView(BtSettingsView::Main)) {
                draw_pill_button(surf, bk.x as usize, bk.y as usize, bk.w as usize, bk.h as usize, RADIUS_M, "< Bluetooth", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, hci_b)) = find_target_by_action(targets, UiAction::BtVerifyHciCodec) {
                let lbl = if ui.bluetooth.hci_codec_verified { "H4/HCI Codec OK" } else { hci_b.label };
                draw_pill_button(surf, hci_b.x as usize, hci_b.y as usize, hci_b.w as usize, hci_b.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 412, CONTENT_W, 480, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 440, "Bluetooth Hardware & Protocol Diagnostics", pal.text0, pal.base1, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 500, "Controller", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 500, 560, "WCN3990 SE3 HSUART @ 0x88C000", pal.text0, pal.base1, 2);

            let mut mac_buf = [0u8; 17];
            let mac_lbl = if snap.bt_mac_valid { format_mac_colon(&snap.bt_mac, &mut mac_buf) } else { "Unavailable" };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 556, "Local BD_ADDR", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 556, 500, mac_lbl, pal.cyan, pal.base1, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 612, "Driver State", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 612, 560, snap.bt_status_label, pal.text0, pal.base1, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 668, "HCI / Bringup Stage", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 668, 560, snap.bt_stage_detail, pal.text1, pal.base1, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 724, "OBEX / OPP Profile", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 724, 560, "SDP 0x1105 | RFCOMM Ch 12 | MTU 1024", pal.ok, pal.base1, 2);

            let mut sb = [0u8; 40];
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 780, "Scan Requests", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 780, 300, format_count_label("", ui.bluetooth.scan_attempts as usize, "", &mut sb), pal.text0, pal.base1, 2);

            draw_elevated_card(surf, SCREEN_MARGIN_X, 920, CONTENT_W, 560, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 948, "Paired Raw Device Addresses", pal.text0, pal.surface_alt, sc);
            let mut drow = 0usize;
            for d in ui.bluetooth.devices.iter() {
                if !d.active || drow >= 4 {
                    continue;
                }
                let ry = 1012 + drow * 88;
                let mut nb = [0u8; 44];
                let mut mb = [0u8; 17];
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry, truncate_ascii_preview(d.name_str(), 18, &mut nb), pal.text0, pal.surface_alt, 2);
                draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, ry, 420, format_mac_colon(&d.addr, &mut mb), pal.cyan, pal.surface_alt, 2);
                drow += 1;
            }
            if drow == 0 {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1012, "No paired MAC records stored in netcfg.db", pal.text1, pal.surface_alt, 2);
            }
        }
    }
    render_viewport_footer(surf, ui.status_banner, pal);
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
            // 1. Radio Status Card (`y = 300..540`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "Wi-Fi & Wireless Network", pal.text0, pal.base1, sc);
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
            let wifi_sub_msg = if snap.wifi_dhcp_bound {
                "Connected to Wi-Fi network"
            } else if snap.wifi_driver_ready {
                "Wi-Fi ready to scan"
            } else if snap.wifi_hw_initializing {
                "Starting Wi-Fi..."
            } else {
                "Wi-Fi hardware unavailable"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, wifi_sub_msg, pal.text1, pal.base1, 2);

            let mut mac_buf = [0u8; 17];
            let mac_lbl = if snap.wifi_mac_valid {
                format_mac_colon(&snap.wifi_mac, &mut mac_buf)
            } else {
                "Unavailable"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 444, "Wi-Fi MAC", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 444, 620, mac_lbl, pal.text0, pal.base1, 2);

            let mut ip_buf = [0u8; 32];
            let icnss_lbl = if snap.wifi_dhcp_bound && snap.wifi_ipv4 != [0; 4] {
                let b = &snap.wifi_ipv4;
                let mut pos = 0usize;
                for &s in ["IPv4: ".as_bytes()].iter() {
                    ip_buf[..s.len()].copy_from_slice(s);
                    pos = s.len();
                }
                for (oi, &oct) in b.iter().enumerate() {
                    let mut n = oct;
                    let mut d = [0u8; 3];
                    let mut dc = 0usize;
                    if n == 0 {
                        d[0] = b'0';
                        dc = 1;
                    } else {
                        while n > 0 {
                            d[dc] = b'0' + (n % 10);
                            n /= 10;
                            dc += 1;
                        }
                    }
                    while dc > 0 {
                        dc -= 1;
                        ip_buf[pos] = d[dc];
                        pos += 1;
                    }
                    if oi < 3 {
                        ip_buf[pos] = b'.';
                        pos += 1;
                    }
                }
                core::str::from_utf8(&ip_buf[..pos]).unwrap_or("Connected")
            } else if snap.wifi_driver_ready {
                "Ready"
            } else if snap.wifi_power_on {
                "Powered"
            } else {
                "Offline"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 488, "Network Status", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 488, 620, icnss_lbl, pal.text1, pal.base1, 2);

            // 2. Radio Toggle & Honest Scan Buttons (`y = 564`)
            if let Some((idx, tg)) = find_target_by_action(targets, UiAction::WifiToggleRadio) {
                let lbl = if ui.wifi.desired_enabled {
                    "Wi-Fi: On"
                } else {
                    "Wi-Fi: Off"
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
                    688,
                    UiConditionKind::Empty,
                    "No saved Wi-Fi networks",
                    "Add a Wi-Fi network profile to connect automatically",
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
                    "Wi-Fi radio ready to scan"
                } else if snap.wifi_hw_initializing {
                    "Starting Wi-Fi..."
                } else {
                    "Wi-Fi unavailable"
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

            let wf_end_y = 1488 + wf_card_h + 24;
            if wf_shown == 0 {
                render_wireless_scan_condition(
                    surf,
                    wf_end_y,
                    snap.wifi_driver_ready,
                    snap.wifi_hw_initializing,
                    ui.wifi.desired_enabled,
                    ui.wifi.last_error,
                    if snap.wifi_driver_ready {
                        "Wi-Fi ready"
                    } else if snap.wifi_hw_initializing {
                        "Starting Wi-Fi"
                    } else {
                        "Wi-Fi radio unavailable"
                    },
                    "No 802.11 access points scanned yet",
                    sc,
                    pal,
                );
                let fill_y = wf_end_y + 204;
                if fill_y + 120 <= VIEWPORT_BODY_BOTTOM_Y {
                    draw_elevated_card(surf, SCREEN_MARGIN_X, fill_y, CONTENT_W, viewport_span_h(fill_y), RADIUS_L, pal.base1, false, false, pal);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, fill_y + 32, "Saved Profiles & Offline Security", pal.text0, pal.base1, sc);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, fill_y + 92, "WPA2/WPA3 credentials are persisted locally with zero cloud telemetry.", pal.text1, pal.base1, 2);
                }
            } else if wf_end_y + 120 <= VIEWPORT_BODY_BOTTOM_Y {
                draw_elevated_card(surf, SCREEN_MARGIN_X, wf_end_y, CONTENT_W, viewport_span_h(wf_end_y), RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, wf_end_y + 32, "Tap a discovered network above to prefill SSID & connect", pal.text0, pal.surface_alt, sc);
            }
            render_viewport_footer(surf, ui.status_banner, pal);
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


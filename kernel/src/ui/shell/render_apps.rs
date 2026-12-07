//! Screen renderers for native applications (Clock, Calculator, Calendar, Contacts).

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    draw_right_aligned_str, find_target_by_action, format_count_label, format_text_with_cursor,
    push_ascii_slice, render_grouped_row, render_screen_title, render_text_keyboard,
    render_viewport_footer, truncate_ascii_preview,
};
use crate::ui::alarm::{AlarmEntry, AlarmView};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{
    format_civil_date, format_local_hm, CalEditorField, CalView, CalendarEvent, CivilDate,
    MAX_CAL_EVENTS,
};
use crate::ui::clock::{
    format_stopwatch_ms, format_time_hhmmss, format_weekday_date, ClockTab, DateTime,
};
use crate::ui::components::{
    draw_elevated_card, draw_mono_string, draw_pill_badge, draw_pill_button, draw_rounded_ring,
    draw_string_aa, draw_string_centered_aa, fill_rounded_rect, format_hex32_buf, format_u64_buf,
    ButtonRole, PixelSurface,
};
use crate::ui::contacts::{ContactField, ContactGroup, ContactsView, MAX_CONTACTS};
use crate::ui::font::{draw_hero_clock_aa, draw_icon, IconKind};
use crate::ui::settings_store::{PersistencePosture, SettingsCategory};
use crate::ui::surfaces::{
    draw_editorial_empty_state, fill_rounded_gradient_v, EmptyEmblemKind,
};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, RADIUS_L, RADIUS_M, SCREEN_MARGIN_X,
    VIEWPORT_BODY_BOTTOM_Y, viewport_span_h,
};

fn format_hms_u32(total_sec: u32, buf: &mut [u8; 10]) -> &str {
    let h = total_sec / 3600;
    let m = (total_sec / 60) % 60;
    let s = total_sec % 60;
    let mut pos = 0usize;
    if h > 0 {
        let hh = h.min(99) as u8;
        buf[pos] = b'0' + (hh / 10);
        buf[pos + 1] = b'0' + (hh % 10);
        buf[pos + 2] = b':';
        pos += 3;
    }
    buf[pos] = b'0' + ((m as u8) / 10);
    buf[pos + 1] = b'0' + ((m as u8) % 10);
    buf[pos + 2] = b':';
    buf[pos + 3] = b'0' + ((s as u8) / 10);
    buf[pos + 4] = b'0' + ((s as u8) % 10);
    pos += 5;
    core::str::from_utf8(&buf[..pos]).unwrap_or("00:00")
}

pub(super) fn render_clock_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        "Clock",
        Some("System wall clock, stopwatch & countdown timer"),
        ui,
        pal,
    );

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top mode tabs
    for &tab in &[
        ClockTab::Clock,
        ClockTab::Alarm,
        ClockTab::Stopwatch,
        ClockTab::Timer,
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetClockTab(tab)) {
            let active = ui.clock_app.tab == tab;
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                38,
                t.label,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                sc,
                pal,
            );
        }
    }

    match ui.clock_app.tab {
        ClockTab::Clock => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 332, CONTENT_W, 372, RADIUS_L, pal.base1, false, false, pal);
            let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
            let tz = ui.settings.timezone();
            let is_24h = ui.settings.clock_24h();
            let src_bg = if wall_src.is_valid_wall_clock() { pal.saffron_soft } else { pal.surface_alt };
            let src_fg = if wall_src.is_valid_wall_clock() { pal.saffron } else { pal.warn };
            draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 356, 40, wall_src.label(), src_bg, src_fg, 2);

            if wall_src.is_valid_wall_clock() {
                let dt = DateTime::from_unix_sec(wall_epoch, tz.offset_sec());
                let mut hms_buf = [0u8; 16];
                let hms = format_time_hhmmss(dt, is_24h, &mut hms_buf);
                let hero_digits = if hms.len() >= 8 { &hms[..8] } else { hms };
                draw_hero_clock_aa(surf, HANOIP_WIDTH / 2, 424, hero_digits, pal.text0, pal.cyan, pal.base1);
                if !is_24h {
                    let ampm = if dt.hour < 12 { "AM" } else { "PM" };
                    draw_pill_badge(surf, 920, 444, 44, ampm, pal.accent_soft, pal.cyan, 2);
                }
                let mut wd_buf = [0u8; 24];
                let wd_str = format_weekday_date(dt, &mut wd_buf);
                draw_string_centered_aa(surf, 80, 580, 920, 40, wd_str, pal.text0, pal.base1, sc);
                draw_string_centered_aa(surf, 80, 628, 920, 40, tz.region(), pal.text1, pal.base1, 2);
            } else {
                draw_hero_clock_aa(surf, HANOIP_WIDTH / 2, 424, "--:--:--", pal.text1, pal.warn, pal.base1);
                draw_string_centered_aa(
                    surf,
                    80,
                    588,
                    920,
                    40,
                    "Hardware RTC unavailable - tap +/- below to set manually",
                    pal.warn,
                    pal.base1,
                    2,
                );
            }

            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleTimezone) {
                render_grouped_row(surf, t, tz.label(), cap == Some(idx), k_focus == Some(idx), true, sc, pal);
            }
            let fmt_val = if is_24h { "24-Hour" } else { "12-Hour" };
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleClock24h) {
                render_grouped_row(surf, t, fmt_val, cap == Some(idx), k_focus == Some(idx), false, sc, pal);
            }

            for (idx, &t) in targets.iter().enumerate() {
                if !matches!(t.action, UiAction::AdjustWallTimeSec(_) | UiAction::SyncHardwareRtc) {
                    continue;
                }
                let role = if matches!(t.action, UiAction::SyncHardwareRtc) {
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
                    32,
                    t.label,
                    role,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            // Hardware Provenance Card (`y = 1276..1580`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1276, CONTENT_W, 300, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1308, "Hardware Time Source & Policy", pal.text0, pal.surface_alt, sc);
            let mut fq_buf = [0u8; 20];
            draw_mono_string(surf, SCREEN_MARGIN_X + 28, 1364, "SOURCE:", pal.text1, 2);
            draw_mono_string(surf, 228, 1364, wall_src.label(), pal.accent, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 28, 1412, "CNTFRQ:", pal.text1, 2);
            draw_mono_string(surf, 228, 1412, format_u64_buf(snap.cntfrq_hz, &mut fq_buf), pal.text0, 2);
            draw_mono_string(surf, 508, 1412, "HZ", pal.text1, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 28, 1460, "HANOIP:", pal.text1, 2);
            draw_mono_string(surf, 228, 1460, snap.pm6150_rtc_status, pal.warn, 2);
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1514,
                "Monotonic CNTPCT_EL0 ticks continuously with zero synthetic RTC",
                pal.text1,
                pal.surface_alt,
                2,
            );
            let next_a = ui.alarms.next_alarm(
                wall_epoch,
                wall_src.is_valid_wall_clock(),
                tz.offset_sec(),
            );
            let mut nabuf = [0u8; 32];
            let next_str = if let Some((_, _, nh, nm)) = next_a {
                let mut f = [0u8; 10];
                let mut e = AlarmEntry::empty();
                e.hour = nh;
                e.minute = nm;
                let hm = e.format_time(is_24h, &mut f);
                let mut pos = 0usize;
                for &b in b"Next Alarm: ".iter().chain(hm.as_bytes().iter()) {
                    if pos < nabuf.len() {
                        nabuf[pos] = b;
                        pos += 1;
                    }
                }
                core::str::from_utf8(&nabuf[..pos]).unwrap_or("Next Alarm")
            } else {
                "Next Alarm: None scheduled"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1592, next_str, pal.accent, pal.base0, 2);

            draw_elevated_card(
                surf, SCREEN_MARGIN_X, 1652, CONTENT_W, viewport_span_h(1652), RADIUS_L, pal.base1, false, false, pal,
            );
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1692, "World Time & Schedule Readiness", pal.text0, pal.base1, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1756, tz.region(), pal.cyan, pal.base1, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1816, "Calendar reminders & scheduled alarms follow your active time zone automatically.", pal.text1, pal.base1, 2);
        }
        ClockTab::Alarm => {
            render_clock_alarms(surf, ui, snap, targets, sc, pal);
        }
        ClockTab::Stopwatch => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 332, CONTENT_W, 448, RADIUS_L, pal.base1, false, false, pal);
            let elapsed_ms = ui.clock_app.stopwatch.elapsed_ms(snap.monotonic_ms);
            let state_lbl = if ui.clock_app.stopwatch.running {
                "Running (CNTPCT_EL0)"
            } else if elapsed_ms > 0 {
                "Paused"
            } else {
                "Ready"
            };
            draw_pill_badge(
                surf,
                SCREEN_MARGIN_X + 28,
                356,
                40,
                state_lbl,
                if ui.clock_app.stopwatch.running { pal.accent_soft } else { pal.surface_alt },
                if ui.clock_app.stopwatch.running { pal.ok } else { pal.text1 },
                2,
            );

            let mut sw_buf = [0u8; 16];
            let sw_str = format_stopwatch_ms(elapsed_ms, &mut sw_buf);
            let hero_mmss = if sw_str.len() >= 5 { &sw_str[..5] } else { "00:00" };
            draw_hero_clock_aa(surf, HANOIP_WIDTH / 2, 424, hero_mmss, pal.text0, pal.cyan, pal.base1);
            draw_string_centered_aa(surf, 120, 594, 840, 64, sw_str, pal.cyan, pal.base1, 4);

            for &(act, role) in &[
                (UiAction::ClockStopwatchToggle, ButtonRole::Primary),
                (UiAction::ClockStopwatchLap, ButtonRole::Secondary),
                (UiAction::ClockStopwatchReset, ButtonRole::Secondary),
            ] {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 40, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), sc, pal,
                    );
                }
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 972, CONTENT_W, viewport_span_h(972), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1004, "Recorded Laps (Most Recent First)", pal.text0, pal.surface_alt, sc);
            if ui.clock_app.stopwatch.lap_count == 0 {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1084, "No laps recorded yet - tap Lap while running", pal.text1, pal.surface_alt, 2);
            } else {
                for li in 0..(ui.clock_app.stopwatch.lap_count as usize).min(12) {
                    let ly = 1072 + li * 88;
                    let mut lb = [b'L', b'a', b'p', b' ', b'1', b':'];
                    if li < 9 {
                        lb[4] = b'1' + (li as u8);
                    } else {
                        lb[3] = b'1';
                        lb[4] = b'0' + ((li + 1 - 10) as u8);
                    }
                    let lap_lbl = core::str::from_utf8(&lb).unwrap_or("Lap:");
                    let mut lms_b = [0u8; 16];
                    let lms_s = format_stopwatch_ms(ui.clock_app.stopwatch.laps_ms[li], &mut lms_b);
                    draw_mono_string(surf, SCREEN_MARGIN_X + 28, ly, lap_lbl, pal.text1, 3);
                    draw_mono_string(surf, 248, ly, lms_s, pal.text0, 3);
                }
            }
        }
        ClockTab::Timer => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 332, CONTENT_W, 408, RADIUS_L, pal.base1, false, false, pal);
            let rem_ms = ui.clock_app.timer.remaining_ms(snap.monotonic_ms);
            let rem_sec = if ui.clock_app.timer.running && rem_ms > 0 {
                ((rem_ms + 999) / 1000) as u32
            } else {
                (rem_ms / 1000) as u32
            };
            let badge_s = if ui.clock_app.timer.expired {
                "EXPIRED - Timer Reached 00:00"
            } else if ui.clock_app.timer.running {
                "Counting Down"
            } else {
                "Ready"
            };
            draw_pill_badge(
                surf,
                SCREEN_MARGIN_X + 28,
                356,
                40,
                badge_s,
                if ui.clock_app.timer.expired { pal.alert } else { pal.saffron_soft },
                if ui.clock_app.timer.expired { pal.on_accent } else { pal.saffron },
                2,
            );
            let mut rem_b = [0u8; 10];
            let rem_s = format_hms_u32(rem_sec, &mut rem_b);
            draw_hero_clock_aa(surf, HANOIP_WIDTH / 2, 424, rem_s, pal.text0, pal.cyan, pal.base1);

            let mut pre_b = [0u8; 10];
            let pre_s = format_hms_u32(ui.clock_app.timer.configured_sec, &mut pre_b);
            draw_string_aa(surf, 360, 614, "Configured:", pal.text1, pal.base1, 2);
            draw_mono_string(surf, 560, 614, pre_s, pal.cyan, 2);

            for (idx, &t) in targets.iter().enumerate() {
                if !matches!(
                    t.action,
                    UiAction::ClockTimerAdjustSec(_)
                        | UiAction::ClockTimerToggle
                        | UiAction::ClockTimerDismiss
                        | UiAction::ClockTimerReset
                ) {
                    continue;
                }
                let role = if matches!(t.action, UiAction::ClockTimerToggle) {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                    role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 1068, CONTENT_W, viewport_span_h(1068), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1108, "Countdown Progress & Status", pal.text0, pal.surface_alt, sc);
            let conf_ms = (ui.clock_app.timer.configured_sec as u64).max(1) * 1000;
            let bar_w = CONTENT_W - 56;
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, 1184, bar_w, 28, 14, pal.base1);
            let fill_w = ((bar_w as u64 * rem_ms.min(conf_ms)) / conf_ms) as usize;
            if fill_w > 0 {
                fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, 1184, fill_w.max(24), 28, 14, if ui.clock_app.timer.expired { pal.alert } else { pal.accent });
            }
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                1252,
                if ui.clock_app.timer.expired {
                    "Notification posted to system shade - tap Dismiss or Reset"
                } else {
                    "Countdown remains accurate continuously using system monotonic clock"
                },
                if ui.clock_app.timer.expired { pal.alert } else { pal.text1 },
                pal.surface_alt,
                2,
            );
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

fn render_clock_alarms<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let is_24h = ui.settings.clock_24h();

    match ui.alarms.view {
        AlarmView::List => {
            let ringing = ui.alarms.active_ringing();
            if let Some(ra) = ringing {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 324, CONTENT_W, 108, RADIUS_L, pal.alert, false, false, pal);
                let mut tb = [0u8; 10];
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 344, ra.format_time(is_24h, &mut tb), pal.on_accent, pal.alert, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 240, 348, ra.label_str(), pal.on_accent, pal.alert, 2);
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

            for &(act, role) in &[
                (UiAction::AlarmOpenNew, ButtonRole::Primary),
                (UiAction::AlarmStepPage(-1), ButtonRole::Secondary),
                (UiAction::AlarmStepPage(1), ButtonRole::Secondary),
            ] {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            let ctrl_y = if ringing.is_some() { 440usize } else { 332usize };
            let list_y = ctrl_y + 112;
            let skip = ui.alarms.page * 3;
            let mut active_idx = 0usize;
            let mut shown = 0usize;
            for a in ui.alarms.alarms.iter() {
                if !a.active {
                    continue;
                }
                if active_idx >= skip && shown < 3 {
                    let ry = list_y + shown * 240;
                    draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 216, RADIUS_L, pal.base1, false, false, pal);
                    let mut tbuf = [0u8; 10];
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 26, a.format_time(is_24h, &mut tbuf), pal.text0, pal.base1, sc.max(3));
                    let mut dbuf = [0u8; 28];
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 104, a.format_days(&mut dbuf), pal.accent, pal.base1, 2);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 156, a.label_str(), pal.text1, pal.base1, 2);
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 340, ry + 28, 38, a.ringtone.label(), pal.surface_alt, pal.text1, 2);

                    for &(act, role) in &[
                        (UiAction::AlarmToggleEnabled(a.id), if a.enabled { ButtonRole::Primary } else { ButtonRole::Secondary }),
                        (UiAction::AlarmOpenEdit(a.id), ButtonRole::Secondary),
                        (UiAction::AlarmDelete(a.id), ButtonRole::Destructive),
                    ] {
                        if let Some((idx, t)) = find_target_by_action(targets, act) {
                            draw_pill_button(
                                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                            );
                        }
                    }
                    shown += 1;
                }
                active_idx += 1;
            }

            if ui.alarms.active_count() == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, list_y, CONTENT_W, 360, RADIUS_L, pal.base1, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, list_y + 44, "No Alarms Configured", pal.text0, pal.base1, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, list_y + 108, "Tap + New Alarm to schedule one-shot or weekly alarms", pal.text1, pal.base1, 2);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 1296, CONTENT_W, viewport_span_h(1296), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1336, "Alarm Schedule & Wakeup Scope", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1404, ui.alarms.wake_cap.summary_label(), pal.warn, pal.surface_alt, 2);
            let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
            let next_a = ui.alarms.next_alarm(
                wall_epoch,
                wall_src.is_valid_wall_clock(),
                ui.settings.timezone().offset_sec(),
            );
            let mut nb = [0u8; 32];
            let next_lbl = if let Some((_, _, nh, nm)) = next_a {
                let mut e = AlarmEntry::empty();
                e.hour = nh;
                e.minute = nm;
                let mut tb = [0u8; 10];
                let hm = e.format_time(is_24h, &mut tb);
                let mut pos = 0usize;
                for &b in b"Next fire: ".iter().chain(hm.as_bytes().iter()) {
                    if pos < nb.len() {
                        nb[pos] = b;
                        pos += 1;
                    }
                }
                core::str::from_utf8(&nb[..pos]).unwrap_or("Next fire")
            } else if wall_src.is_valid_wall_clock() {
                "Next fire: none enabled"
            } else {
                "Wall clock unset (sync RTC or adjust time in Clock tab)"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1468, next_lbl, pal.accent, pal.surface_alt, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1536, "Active alarms persist across restarts and sound through Speaker when triggered.", pal.text1, pal.surface_alt, 2);
        }
        AlarmView::Editor => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 324, CONTENT_W, 108, RADIUS_L, pal.base1, false, false, pal);
            let mut e_tmp = AlarmEntry::empty();
            e_tmp.hour = ui.alarms.draft_hour;
            e_tmp.minute = ui.alarms.draft_minute;
            e_tmp.days_mask = ui.alarms.draft_days_mask;
            let mut tb = [0u8; 10];
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 344, e_tmp.format_time(is_24h, &mut tb), pal.text0, pal.base1, sc.min(3));
            let mut db = [0u8; 28];
            draw_string_aa(surf, SCREEN_MARGIN_X + 320, 356, e_tmp.format_days(&mut db), pal.accent, pal.base1, 2);

            for act in [
                UiAction::AlarmAdjustHour(-1),
                UiAction::AlarmAdjustHour(1),
                UiAction::AlarmAdjustMin(-5),
                UiAction::AlarmAdjustMin(5),
            ] {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            const DAY_BITS: [u8; 7] = [
                crate::ui::alarm::DAY_SUN,
                crate::ui::alarm::DAY_MON,
                crate::ui::alarm::DAY_TUE,
                crate::ui::alarm::DAY_WED,
                crate::ui::alarm::DAY_THU,
                crate::ui::alarm::DAY_FRI,
                crate::ui::alarm::DAY_SAT,
            ];
            for &bit in DAY_BITS.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::AlarmToggleDay(bit)) {
                    let active = (ui.alarms.draft_days_mask & bit) != 0;
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        t.label, if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            let lbl_s = core::str::from_utf8(
                &ui.alarms.draft_label[..ui.alarms.draft_label_len as usize],
            )
            .unwrap_or("Alarm");
            let ring_lbl = ui.alarms.draft_ringtone.label();
            let snz_lbl = match ui.alarms.draft_snooze_min {
                5 => "Snooze: 5m",
                15 => "Snooze: 15m",
                _ => "Snooze: 10m",
            };
            let btn_labels: [(UiAction, &str, ButtonRole); 6] = [
                (UiAction::AlarmCycleLabel, if lbl_s.is_empty() { "Label: (None)" } else { lbl_s }, ButtonRole::Secondary),
                (UiAction::AlarmToggleLabelKeyboard, if ui.alarms.draft_editing_label { "Hide Keys" } else { "Type Label" }, ButtonRole::Secondary),
                (UiAction::AlarmCycleRingtone, ring_lbl, ButtonRole::Secondary),
                (UiAction::AlarmCycleSnooze, snz_lbl, ButtonRole::Secondary),
                (UiAction::AlarmSaveDraft, "Save Alarm", ButtonRole::Primary),
                (UiAction::AlarmCancelEdit, "Cancel", ButtonRole::Secondary),
            ];
            for (act, lbl, role) in btn_labels {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }
            if ui.alarms.draft_editing_label {
                let mut fbuf = [0u8; 44];
                let shown_txt = format_text_with_cursor(lbl_s, true, 24, &mut fbuf);
                draw_elevated_card(surf, SCREEN_MARGIN_X, 984, CONTENT_W, 92, RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1012, shown_txt, pal.text0, pal.surface_alt, 2);
                render_text_keyboard(surf, ui, targets, pal);
            } else {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 996, CONTENT_W, viewport_span_h(996), RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1036, "Alarm Summary", pal.text0, pal.surface_alt, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1100, "Select days, choose ringtone and snooze duration, then tap Save Alarm.", pal.text1, pal.surface_alt, 2);
            }
        }
    }
}

fn calc_key_role(key: CalcKey) -> ButtonRole {
    match key {
        CalcKey::Equals => ButtonRole::Primary,
        CalcKey::ClearAll => ButtonRole::Destructive,
        CalcKey::Digit(_) | CalcKey::Dot => ButtonRole::Secondary,
        _ => ButtonRole::Chip,
    }
}

pub(super) fn render_calculator_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Standard, scientific & session history"),
        ui,
        pal,
    );

    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top Mode Tabs (`y = 200, h = 72`)
    for &tab in &[CalcTab::Standard, CalcTab::Scientific, CalcTab::History] {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetCalcTab(tab)) {
            let active = ui.calculator.tab == tab;
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                34,
                t.label,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    match ui.calculator.tab {
        CalcTab::Standard | CalcTab::Scientific => {
            let disp_top = pal.surface_elevated();
            fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 288, CONTENT_W, 348, RADIUS_L, disp_top, pal.base1);
            draw_rounded_ring(surf, SCREEN_MARGIN_X, 288, CONTENT_W, 348, RADIUS_L, 1, pal.hairline());

            if let Some((idx, deg_btn)) = find_target_by_action(targets, UiAction::CalcPress(CalcKey::ToggleAngleMode)) {
                draw_pill_button(
                    surf,
                    deg_btn.x as usize,
                    deg_btn.y as usize,
                    deg_btn.w as usize,
                    deg_btn.h as usize,
                    32,
                    deg_btn.label,
                    ButtonRole::Chip,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if ui.calc_has_mem {
                draw_pill_badge(surf, 240, 316, 40, "M Stored", pal.saffron_soft, pal.saffron, 2);
            }
            if let Some((idx, cp_btn)) = find_target_by_action(targets, UiAction::CalcMemoryOp(4)) {
                let cp_lbl = if ui.last_mono_ms < ui.calc_copied_until_ms { "Copied" } else { "Copy" };
                draw_pill_button(
                    surf,
                    cp_btn.x as usize,
                    cp_btn.y as usize,
                    cp_btn.w as usize,
                    cp_btn.h as usize,
                    32,
                    cp_lbl,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            let expr = ui.calculator.expr_str();
            draw_right_aligned_str(
                surf,
                SCREEN_MARGIN_X + CONTENT_W - 28,
                404,
                936,
                if expr.is_empty() { "0" } else { expr },
                if ui.calculator.just_evaluated { pal.text1 } else { pal.text0 },
                disp_top,
                if ui.calculator.tab == CalcTab::Standard { 4 } else { 3 },
            );
            if let Some(err) = ui.calculator.error {
                draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 514, 936, err.label(), pal.alert, pal.base1, 3);
            } else {
                let res = ui.calculator.preview_str();
                draw_right_aligned_str(
                    surf,
                    SCREEN_MARGIN_X + CONTENT_W - 28,
                    502,
                    936,
                    if res.is_empty() { "0" } else { res },
                    if ui.calculator.just_evaluated { pal.cyan } else { pal.text0 },
                    pal.base1,
                    6,
                );
            }

            // Memory Bar (`MC`, `MR`, `M+`, `M-`)
            for &(op, lbl) in &[(0u8, "MC"), (1, "MR"), (2, "M+"), (3, "M-")] {
                if let Some((idx, mt)) = find_target_by_action(targets, UiAction::CalcMemoryOp(op)) {
                    let active_mr = op == 1 && ui.calc_has_mem;
                    draw_pill_button(
                        surf,
                        mt.x as usize,
                        mt.y as usize,
                        mt.w as usize,
                        mt.h as usize,
                        28,
                        lbl,
                        if active_mr { ButtonRole::Chip } else { ButtonRole::Secondary },
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }

            for (idx, &t) in targets.iter().enumerate() {
                let UiAction::CalcPress(k) = t.action else {
                    continue;
                };
                if k == CalcKey::ToggleAngleMode {
                    continue;
                }
                let role = calc_key_role(k);
                let label_sc = if t.label.len() >= 3 { 2 } else { 4 };
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    32,
                    t.label,
                    role,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    label_sc,
                    pal,
                );
            }
        }
        CalcTab::History => {
            draw_string_aa(surf, SCREEN_MARGIN_X, 324, "Calculation History (tap to recall)", pal.text0, pal.base0, sc);
            if let Some((idx, clr)) = find_target_by_action(targets, UiAction::CalcClearHistory) {
                draw_pill_button(
                    surf,
                    clr.x as usize,
                    clr.y as usize,
                    clr.w as usize,
                    clr.h as usize,
                    34,
                    clr.label,
                    ButtonRole::Destructive,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if ui.calculator.history_count == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    420,
                    CONTENT_W,
                    540,
                    EmptyEmblemKind::Bookmarks,
                    "No saved calculations yet",
                    "Results appear cleanly here when you evaluate with =",
                    pal,
                );
            } else {
                let shown = (ui.calculator.history_count as usize).min(12);
                for (idx, &t) in targets.iter().enumerate() {
                    let UiAction::CalcPress(CalcKey::RecallHistory(entry_idx)) = t.action else {
                        continue;
                    };
                    if entry_idx >= shown {
                        break;
                    }
                    let item = ui.calculator.history[entry_idx];
                    let pressed = cap == Some(idx);
                    let focused = k_focus == Some(idx);
                    draw_elevated_card(
                        surf,
                        t.x as usize,
                        t.y as usize,
                        t.w as usize,
                        t.h as usize,
                        RADIUS_L,
                        pal.base1,
                        pressed,
                        focused,
                        pal,
                    );
                    let bg = if pressed { pal.accent_soft } else { pal.base1 };
                    draw_string_aa(surf, t.x as usize + 28, t.y as usize + 40, item.expr_str(), pal.text0, bg, 3);
                    draw_right_aligned_str(
                        surf,
                        t.x as usize + t.w as usize - 28,
                        t.y as usize + 38,
                        420,
                        item.result_str(),
                        pal.cyan,
                        bg,
                        3,
                    );
                }
            }
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

fn format_day_num<'a>(d: u8, buf: &'a mut [u8; 4]) -> &'a str {
    let mut pos = 0usize;
    if d >= 10 {
        buf[pos] = b'0' + (d / 10);
        pos += 1;
    }
    buf[pos] = b'0' + (d % 10);
    pos += 1;
    core::str::from_utf8(&buf[..pos]).unwrap_or("1")
}

fn format_month_year<'a>(d: CivilDate, buf: &'a mut [u8; 24]) -> &'a str {
    let mut pos = 0usize;
    push_ascii_slice(buf, &mut pos, d.month_name());
    push_ascii_slice(buf, &mut pos, " ");
    let mut yb = [0u8; 20];
    let ys = format_u64_buf(d.year.max(0) as u64, &mut yb);
    push_ascii_slice(buf, &mut pos, ys);
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn format_date_and_hm<'a>(utc_sec: i64, tz_off: i32, buf: &'a mut [u8; 32]) -> &'a str {
    let d = CivilDate::from_utc_epoch(utc_sec, tz_off);
    let mut db = [0u8; 24];
    let mut hb = [0u8; 8];
    let mut pos = 0usize;
    push_ascii_slice(buf, &mut pos, format_civil_date(d, &mut db));
    push_ascii_slice(buf, &mut pos, "  ");
    push_ascii_slice(buf, &mut pos, format_local_hm(utc_sec, tz_off, &mut hb));
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn format_event_time_span<'a>(ev: &CalendarEvent, tz_off: i32, show_date: bool, buf: &'a mut [u8; 48]) -> &'a str {
    let mut pos = 0usize;
    let mut b1 = [0u8; 8];
    let mut b2 = [0u8; 8];
    if show_date {
        let sd = CivilDate::from_utc_epoch(ev.start_utc_sec, tz_off);
        let mut db = [0u8; 24];
        push_ascii_slice(buf, &mut pos, format_civil_date(sd, &mut db));
        push_ascii_slice(buf, &mut pos, "  ");
    }
    push_ascii_slice(buf, &mut pos, format_local_hm(ev.start_utc_sec, tz_off, &mut b1));
    push_ascii_slice(buf, &mut pos, " - ");
    push_ascii_slice(buf, &mut pos, format_local_hm(ev.end_utc_sec, tz_off, &mut b2));
    if ev.crosses_midnight(tz_off) {
        push_ascii_slice(buf, &mut pos, " (+1d)");
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn render_cal_event_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    ev: &CalendarEvent,
    tz_off: i32,
    show_date: bool,
    pressed: bool,
    focused: bool,
    sc: usize,
    pal: &ThemePalette,
) {
    let bg = if pressed { pal.accent_soft } else { pal.base1 };
    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);
    // Accent bar on left edge of event card
    let bar_col = if ev.crosses_midnight(tz_off) { pal.saffron } else { pal.accent };
    fill_rounded_rect(surf, t.x as usize + 12, t.y as usize + 18, 8, t.h as usize - 36, 4, bar_col);

    let mut span_b = [0u8; 48];
    let span_s = format_event_time_span(ev, tz_off, show_date, &mut span_b);
    draw_string_aa(surf, t.x as usize + 36, t.y as usize + 18, ev.title_str(), pal.text0, bg, sc);
    draw_string_aa(surf, t.x as usize + 36, t.y as usize + 66, span_s, pal.text1, bg, 2);

    if ev.location_len > 0 {
        draw_right_aligned_str(
            surf,
            t.x as usize + t.w as usize - 54,
            t.y as usize + 22,
            320,
            ev.location_str(),
            pal.accent,
            bg,
            2,
        );
    }
    if let Some(_) = ev.reminder_mins {
        let r_txt = if ev.reminder_fired { "Notified" } else { CalendarEvent::reminder_label(ev.reminder_mins) };
        draw_right_aligned_str(
            surf,
            t.x as usize + t.w as usize - 54,
            t.y as usize + 66,
            260,
            r_txt,
            if ev.reminder_fired { pal.ok } else { pal.saffron },
            bg,
            2,
        );
    }
    draw_icon(surf, t.x as usize + t.w as usize - 40, t.y as usize + (t.h as usize / 2).saturating_sub(12), 24, IconKind::ChevronRight, pal.text1);
}

pub(super) fn render_calendar_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let tz = ui.settings.timezone();
    let tz_off = tz.offset_sec();
    let today_opt = if ui.today_valid {
        Some(CivilDate::from_utc_epoch(ui.today_utc_sec, tz_off))
    } else {
        None
    };
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let subtitle = if ui.today_valid {
        ui.settings.persistence_posture().detail_label()
    } else {
        "Wall clock unset - set Clock to anchor Today & reminders"
    };
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(subtitle), ui, pal);

    match ui.calendar.view {
        CalView::Month | CalView::Week | CalView::Day | CalView::Agenda => {
            // Top View Switcher Tabs
            for &view in &[CalView::Month, CalView::Week, CalView::Day, CalView::Agenda] {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetCalView(view)) {
                    let active = ui.calendar.view == view;
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                        if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            // Header Action Buttons
            for (idx, &t) in targets.iter().enumerate() {
                if matches!(
                    t.action,
                    UiAction::CalStepPeriod(_) | UiAction::CalGoToday | UiAction::CalNewEvent
                ) {
                    let role = if matches!(t.action, UiAction::CalNewEvent) {
                        ButtonRole::Primary
                    } else {
                        ButtonRole::Secondary
                    };
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            let sel = ui.calendar.selected_date;
            match ui.calendar.view {
                CalView::Month => {
                    let mut my_b = [0u8; 24];
                    let my_s = format_month_year(sel, &mut my_b);
                    draw_string_centered_aa(surf, 176, 326, 364, 48, my_s, pal.text0, pal.base0, sc);

                    let wd_names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
                    for (col, &wn) in wd_names.iter().enumerate() {
                        draw_string_centered_aa(surf, SCREEN_MARGIN_X + col * 146, 412, 132, 32, wn, pal.text1, pal.base0, 2);
                    }

                    for (idx, &t) in targets.iter().enumerate() {
                        if let UiAction::CalSelectDate(d) = t.action {
                            let is_sel = d == sel;
                            let is_today = today_opt == Some(d);
                            let has_ev = ui.calendar.has_events_on_date(d, tz_off);
                            let bg = if is_sel {
                                pal.accent
                            } else if is_today {
                                pal.saffron_soft
                            } else if cap == Some(idx) {
                                pal.accent_soft
                            } else {
                                pal.base1
                            };
                            let fg = if is_sel {
                                pal.on_accent
                            } else if is_today {
                                pal.saffron
                            } else {
                                pal.text0
                            };
                            fill_rounded_rect(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg);
                            if is_today && !is_sel {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 2, pal.saffron);
                            } else if k_focus == Some(idx) {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                            }
                            let mut db = [0u8; 4];
                            let d_s = format_day_num(d.day, &mut db);
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 16, t.w as usize, 40, d_s, fg, bg, sc);
                            if has_ev {
                                let dot_c = if is_sel { pal.saffron } else { pal.cyan };
                                fill_rounded_rect(surf, t.x as usize + (t.w as usize / 2) - 10, t.y as usize + 66, 20, 8, 4, dot_c);
                            }
                        }
                    }

                    let mut sd_b = [0u8; 24];
                    let sd_s = format_civil_date(sel, &mut sd_b);
                    draw_string_aa(surf, SCREEN_MARGIN_X, 1080, sd_s, pal.text0, pal.base0, sc);
                    if today_opt == Some(sel) {
                        draw_pill_badge(surf, 440, 1076, 36, "Today", pal.saffron_soft, pal.saffron, 2);
                    }

                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, SCREEN_MARGIN_X, 1136, CONTENT_W, 712, RADIUS_L, pal.surface_alt, false, false, pal);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1212, "No events on selected date", pal.text0, pal.surface_alt, sc);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1272, "Tap + New above to add an event with reminder", pal.text1, pal.surface_alt, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, false, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Week => {
                    let wk_start = sel.week_start_sunday();
                    let mut wb = [0u8; 24];
                    draw_string_centered_aa(surf, 176, 326, 364, 48, format_civil_date(wk_start, &mut wb), pal.text0, pal.base0, 2);

                    for (idx, &t) in targets.iter().enumerate() {
                        if let UiAction::CalSelectDate(d) = t.action {
                            let is_sel = d == sel;
                            let is_today = today_opt == Some(d);
                            let has_ev = ui.calendar.has_events_on_date(d, tz_off);
                            let bg = if is_sel {
                                pal.accent
                            } else if is_today {
                                pal.saffron_soft
                            } else {
                                pal.base1
                            };
                            let fg = if is_sel { pal.on_accent } else { pal.text0 };
                            fill_rounded_rect(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg);
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 14, t.w as usize, 28, d.weekday_short(), fg, bg, 2);
                            let mut db = [0u8; 4];
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 46, t.w as usize, 36, format_day_num(d.day, &mut db), fg, bg, sc);
                            if has_ev {
                                fill_rounded_rect(surf, t.x as usize + (t.w as usize / 2) - 10, t.y as usize + 86, 20, 8, 4, if is_sel { pal.saffron } else { pal.accent });
                            }
                            if k_focus == Some(idx) {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                            }
                        }
                    }

                    draw_string_aa(surf, SCREEN_MARGIN_X, 548, "Week Schedule", pal.text0, pal.base0, sc);
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, SCREEN_MARGIN_X, 604, CONTENT_W, 1244, RADIUS_L, pal.surface_alt, false, false, pal);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 668, "No events scheduled this week", pal.text0, pal.surface_alt, sc);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 728, "Select any day above or tap + New", pal.text1, pal.surface_alt, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, true, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Day => {
                    let mut db = [0u8; 24];
                    let d_s = format_civil_date(sel, &mut db);
                    draw_string_centered_aa(surf, 176, 326, 364, 48, sel.month_short(), pal.text0, pal.base0, sc);
                    draw_elevated_card(surf, SCREEN_MARGIN_X, 412, CONTENT_W, 92, RADIUS_L, pal.surface_alt, false, false, pal);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 440, d_s, pal.text0, pal.surface_alt, sc);
                    let mut cnt_b = [0u8; 40];
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs);
                    let cnt_s = format_count_label("", cnt, " events", &mut cnt_b);
                    draw_pill_badge(surf, 780, 438, 40, cnt_s, pal.accent_soft, pal.accent, 2);

                    if cnt == 0 {
                        draw_elevated_card(surf, SCREEN_MARGIN_X, 528, CONTENT_W, 1320, RADIUS_L, pal.base1, false, false, pal);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 592, "No events on this day", pal.text0, pal.base1, sc);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 652, "Tap + New to create a timed or midnight-crossing event", pal.text1, pal.base1, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, false, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Agenda => {
                    draw_string_aa(surf, SCREEN_MARGIN_X, 330, "Upcoming Schedule", pal.text0, pal.base0, sc);
                    let anchor = sel.at_local_hm_to_utc(0, 0, tz_off);
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.upcoming_events(anchor, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, SCREEN_MARGIN_X, 416, CONTENT_W, 1432, RADIUS_L, pal.base1, false, false, pal);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 484, "Agenda is clear", pal.text0, pal.base1, sc);
                        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 544, "No events from selected date onward - tap + New", pal.text1, pal.base1, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, true, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }

            // Expanded Persistence & Reminder Card filling cleanly down to `VIEWPORT_BODY_BOTTOM_Y` (`1880..2244`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1880, CONTENT_W, viewport_span_h(1880), RADIUS_L, pal.surface_alt, false, false, pal);
            let mut cb = [0u8; 10];
            let c_hex = format_hex32_buf(ui.calendar.saved_crc32c as u64, &mut cb);
            let cal_store_lbl = if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
                "Storage: IndFS WAL (Persistent)"
            } else {
                "Storage: Session Cache + Checksum"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1924, cal_store_lbl, pal.text0, pal.surface_alt, sc);
            draw_mono_string(surf, SCREEN_MARGIN_X + 28, 1996, "CRC32C:", pal.text1, 2);
            draw_mono_string(surf, 200, 1996, c_hex, pal.accent, 2);
            draw_string_aa(
                surf,
                440,
                1996,
                if ui.today_valid { "Reminders: Live while active" } else { "Reminders: Wall clock unset" },
                if ui.today_valid { pal.ok } else { pal.warn },
                pal.surface_alt,
                2,
            );
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 2068, "Tap any date cell to inspect or tap + New above to add a timed reminder.", pal.text1, pal.surface_alt, 2);
        }
        CalView::Detail(eid) => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 228, CONTENT_W, 552, RADIUS_L, pal.base1, false, false, pal);
            if let Some(ev) = ui.calendar.find_by_id(eid) {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 260, ev.title_str(), pal.text0, pal.base1, 4);
                if ev.crosses_midnight(tz_off) {
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 326, 40, "Crosses Midnight", pal.saffron_soft, pal.saffron, 2);
                }
                let mut sb = [0u8; 32];
                let mut eb = [0u8; 32];
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 396, "Start:", pal.text1, pal.base1, 2);
                draw_string_aa(surf, 228, 396, format_date_and_hm(ev.start_utc_sec, tz_off, &mut sb), pal.text0, pal.base1, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 452, "End:", pal.text1, pal.base1, 2);
                draw_string_aa(surf, 228, 452, format_date_and_hm(ev.end_utc_sec, tz_off, &mut eb), pal.text0, pal.base1, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 512, "Location:", pal.text1, pal.base1, 2);
                draw_string_aa(
                    surf, 228, 512,
                    if ev.location_len > 0 { ev.location_str() } else { "None" },
                    pal.text0, pal.base1, 2,
                );
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 572, "Notes:", pal.text1, pal.base1, 2);
                draw_string_aa(
                    surf, 228, 572,
                    if ev.notes_len > 0 { ev.notes_str() } else { "None" },
                    pal.text0, pal.base1, 2,
                );
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 636, "Reminder:", pal.text1, pal.base1, 2);
                let rem_status = if ev.reminder_mins.is_none() {
                    "Off"
                } else if ev.reminder_fired {
                    "Fired in current session"
                } else if ui.today_valid {
                    CalendarEvent::reminder_label(ev.reminder_mins)
                } else {
                    "Pending wall clock (Time Unset)"
                };
                draw_string_aa(surf, 228, 636, rem_status, pal.accent, pal.base1, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 704, tz.label(), pal.text1, pal.base1, 2);
            } else {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 300, "Event no longer exists", pal.alert, pal.base1, sc);
            }

            for (idx, &t) in targets.iter().enumerate() {
                let role = match t.action {
                    UiAction::CalEditEvent(_) => ButtonRole::Primary,
                    UiAction::CalDeleteEvent(_) => ButtonRole::Destructive,
                    UiAction::CalEditorCancel => ButtonRole::Secondary,
                    _ => continue,
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 38, t.label,
                    role, cap == Some(idx), k_focus == Some(idx), sc, pal,
                );
            }
        }
        CalView::Editor => {
            // Active Field Tabs
            for &fld in &[CalEditorField::Title, CalEditorField::Location, CalEditorField::Notes] {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::CalSetEditorField(fld)) {
                    let active = ui.calendar.draft.active_field == fld;
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                        if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            // Draft Text Card (`y = 308..490`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 308, CONTENT_W, 182, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "Title:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 228, 326,
                if ui.calendar.draft.title_len > 0 { ui.calendar.draft.title_str() } else { "(tap chip below)" },
                if ui.calendar.draft.title_len > 0 { pal.text0 } else { pal.warn },
                pal.base1, 2,
            );
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 380, "Location:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 228, 380,
                if ui.calendar.draft.location_len > 0 { ui.calendar.draft.location_str() } else { "Optional" },
                pal.text0, pal.base1, 2,
            );
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 434, "Notes:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 228, 434,
                if ui.calendar.draft.notes_len > 0 { ui.calendar.draft.notes_str() } else { "Optional" },
                pal.text0, pal.base1, 2,
            );

            // Start & End Readouts
            let mut sb = [0u8; 32];
            let mut eb = [0u8; 32];
            draw_string_aa(surf, SCREEN_MARGIN_X, 702, "Start:", pal.text1, pal.base0, 2);
            draw_string_aa(surf, 168, 702, format_date_and_hm(ui.calendar.draft.start_utc_sec, tz_off, &mut sb), pal.text0, pal.base0, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X, 868, "End:", pal.text1, pal.base0, 2);
            let bad_range = ui.calendar.draft.end_utc_sec <= ui.calendar.draft.start_utc_sec;
            draw_string_aa(
                surf, 168, 868,
                format_date_and_hm(ui.calendar.draft.end_utc_sec, tz_off, &mut eb),
                if bad_range { pal.alert } else { pal.text0 },
                pal.base0, 2,
            );
            if bad_range {
                draw_pill_badge(surf, 720, 862, 36, "End <= Start!", pal.alert, pal.on_accent, 2);
            }

            // Render Editor Buttons
            for (idx, &t) in targets.iter().enumerate() {
                if !matches!(
                    t.action,
                    UiAction::CalEditorAppend(_)
                        | UiAction::CalEditorBackspace
                        | UiAction::CalEditorClearField
                        | UiAction::CalEditorShiftStartSec(_)
                        | UiAction::CalEditorShiftEndSec(_)
                        | UiAction::CalEditorCycleReminder
                        | UiAction::CalEditorSave
                        | UiAction::CalEditorCancel
                ) {
                    continue;
                }
                if matches!(t.action, UiAction::CalEditorCycleReminder) {
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, cap == Some(idx), k_focus == Some(idx), pal);
                    draw_string_aa(surf, t.x as usize + 28, t.y as usize + 26, "Reminder Alert", pal.text0, pal.base1, sc);
                    draw_right_aligned_str(
                        surf, t.x as usize + t.w as usize - 28, t.y as usize + 26, 360,
                        CalendarEvent::reminder_label(ui.calendar.draft.reminder_mins),
                        pal.accent, pal.base1, sc,
                    );
                } else {
                    let role = match t.action {
                        UiAction::CalEditorSave => ButtonRole::Primary,
                        UiAction::CalEditorBackspace | UiAction::CalEditorClearField => ButtonRole::Destructive,
                        UiAction::CalEditorAppend(_) => ButtonRole::Secondary,
                        _ => ButtonRole::Chip,
                    };
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 32, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            if let Some(err) = ui.calendar.draft.error {
                draw_string_centered_aa(surf, 64, 1142, 952, 40, err.label(), pal.alert, pal.base0, 2);
            }
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1344, CONTENT_W, viewport_span_h(1344), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1388, "Event & Midnight Scheduling", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1456, "Multi-day and past-midnight spans are validated automatically against local time zone.", pal.text1, pal.surface_alt, 2);
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

pub(super) fn render_contacts_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let mut sub_buf = [0u8; 40];
    match ui.contacts.view {
        ContactsView::List => {
            let sub = if ui.contacts.is_loading {
                "Loading IndFS address book..."
            } else if ui.contacts.active_count() == 0 {
                "No contacts saved (IndFS persisted)"
            } else {
                format_count_label("", ui.contacts.active_count(), " contacts saved", &mut sub_buf)
            };
            render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

            for &(act, role) in &[
                (UiAction::ContactsOpenVcf, ButtonRole::Secondary),
                (UiAction::ContactsNew, ButtonRole::Primary),
            ] {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    if t.y < 220 {
                        draw_pill_button(
                            surf,
                            t.x as usize,
                            t.y as usize,
                            t.w as usize,
                            t.h as usize,
                            36,
                            t.label,
                            role,
                            cap == Some(idx),
                            k_focus == Some(idx),
                            2,
                            pal,
                        );
                    }
                }
            }

            if let Some((idx, sb)) = find_target_by_action(targets, UiAction::ContactsToggleSearch) {
                let pressed = cap == Some(idx) || k_focus == Some(idx);
                draw_elevated_card(
                    surf,
                    sb.x as usize,
                    sb.y as usize,
                    sb.w as usize,
                    sb.h as usize,
                    RADIUS_M,
                    pal.base1,
                    pressed,
                    ui.contacts.search_active,
                    pal,
                );
                if ui.contacts.search_active {
                    draw_rounded_ring(surf, sb.x as usize, sb.y as usize, sb.w as usize, sb.h as usize, RADIUS_M, 3, pal.border_focus);
                }
                let q = ui.contacts.search_str();
                if q.is_empty() && !ui.contacts.search_active {
                    draw_string_aa(surf, sb.x as usize + 28, sb.y as usize + 30, "Search name, phone, email, notes...", pal.text1, pal.base1, 2);
                } else {
                    let mut qb = [0u8; 44];
                    let disp = format_text_with_cursor(q, ui.contacts.search_active, 24, &mut qb);
                    draw_string_aa(surf, sb.x as usize + 28, sb.y as usize + 28, disp, pal.text0, pal.base1, sc);
                }
            }
            if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ContactsSearchClear) {
                draw_pill_button(
                    surf,
                    clr.x as usize,
                    clr.y as usize,
                    clr.w as usize,
                    clr.h as usize,
                    RADIUS_M,
                    clr.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            for &grp in ContactGroup::ALL.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::ContactsSetGroup(grp)) {
                    let active = ui.contacts.filter_group == grp;
                    draw_pill_button(
                        surf,
                        t.x as usize,
                        t.y as usize,
                        t.w as usize,
                        t.h as usize,
                        32,
                        t.label,
                        if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }

            if let Some((idx, fav_btn)) = find_target_by_action(targets, UiAction::ContactsToggleFavFilter) {
                draw_pill_button(
                    surf,
                    fav_btn.x as usize,
                    fav_btn.y as usize,
                    fav_btn.w as usize,
                    fav_btn.h as usize,
                    28,
                    fav_btn.label,
                    if ui.contacts.favorites_only { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            for &act in &[UiAction::ContactsStepPage(-1), UiAction::ContactsStepPage(1)] {
                if let Some((idx, pg)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf,
                        pg.x as usize,
                        pg.y as usize,
                        pg.w as usize,
                        pg.h as usize,
                        28,
                        pg.label,
                        ButtonRole::Secondary,
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }

            let mut matched = [0usize; MAX_CONTACTS];
            let cnt = ui.contacts.filtered_indices(&mut matched);
            let mut m_buf = [0u8; 40];
            let m_lbl = format_count_label("Matches: ", cnt, "", &mut m_buf);
            draw_string_aa(surf, 356, 434, m_lbl, pal.text1, pal.base0, 2);

            if ui.contacts.is_loading {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 524, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
                draw_string_centered_aa(surf, 60, 596, 960, 44, "Loading contacts from IndFS...", pal.text0, pal.base1, sc);
            } else if cnt == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 524, CONTENT_W, 920, RADIUS_L, pal.base1, false, false, pal);
                let (head, desc) = if ui.contacts.active_count() == 0 {
                    ("No contacts yet", "Create a contact or import a .vcf vCard 3.0 file")
                } else {
                    ("No matching contacts", "Try clearing your search text or group filter")
                };
                draw_string_centered_aa(surf, 60, 610, 960, 48, head, pal.text0, pal.base1, sc);
                draw_string_centered_aa(surf, 60, 680, 960, 40, desc, pal.text1, pal.base1, 2);
                for (idx, &t) in targets.iter().enumerate() {
                    if t.y >= 700 && matches!(t.action, UiAction::ContactsNew | UiAction::ContactsOpenVcf) {
                        let role = if matches!(t.action, UiAction::ContactsNew) {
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
                }
                if !ui.contacts.search_active {
                    draw_elevated_card(surf, SCREEN_MARGIN_X, 1472, CONTENT_W, viewport_span_h(1472), RADIUS_L, pal.surface_alt, false, false, pal);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1516, "Local Encrypted Address Book", pal.text0, pal.surface_alt, sc);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1584, "Contacts store offline in IndFS and work seamlessly across Phone and Messages.", pal.text1, pal.surface_alt, 2);
                }
            } else {
                for (idx, &t) in targets.iter().enumerate() {
                    if let UiAction::ContactsOpenDetail(cid) = t.action {
                        let Some(c) = ui.contacts.find(cid) else {
                            continue;
                        };
                        let pressed = cap == Some(idx);
                        let bg = if pressed { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);

                        let av_bg = if c.favorite { pal.saffron_soft } else { pal.accent_soft };
                        let av_fg = if c.favorite { pal.saffron } else { pal.accent };
                        fill_rounded_rect(surf, t.x as usize + 22, t.y as usize + 22, 92, 92, 46, av_bg);
                        let mut ibuf = [0u8; 2];
                        let init = c.initials(&mut ibuf);
                        draw_string_centered_aa(surf, t.x as usize + 22, t.y as usize + 44, 92, 48, init, av_fg, av_bg, sc);

                        let mut nbuf = [0u8; 44];
                        let n_pv = truncate_ascii_preview(c.name_str(), 24, &mut nbuf);
                        draw_string_aa(surf, t.x as usize + 136, t.y as usize + 22, n_pv, pal.text0, bg, sc);

                        if c.favorite {
                            draw_pill_badge(surf, t.x as usize + t.w as usize - 280, t.y as usize + 24, 36, "FAV", pal.saffron_soft, pal.saffron, 2);
                        }
                        draw_pill_badge(surf, t.x as usize + t.w as usize - 172, t.y as usize + 24, 36, c.group.filter_label(), pal.surface_alt, pal.text1, 2);

                        let sub_line = if !c.phone_str().is_empty() {
                            c.phone_str()
                        } else {
                            c.email_str()
                        };
                        let mut pbuf = [0u8; 44];
                        let p_pv = truncate_ascii_preview(sub_line, 34, &mut pbuf);
                        draw_string_aa(surf, t.x as usize + 136, t.y as usize + 78, p_pv, pal.text1, bg, 2);
                    }
                }
            }

            if ui.contacts.search_active {
                render_text_keyboard(surf, ui, targets, pal);
            } else {
                let tail_y = if cnt == 0 { 1472 } else { (524 + cnt.min(9) * 164).min(VIEWPORT_BODY_BOTTOM_Y.saturating_sub(180)) };
                if tail_y + 120 <= VIEWPORT_BODY_BOTTOM_Y {
                    draw_elevated_card(surf, SCREEN_MARGIN_X, tail_y, CONTENT_W, viewport_span_h(tail_y), RADIUS_L, pal.surface_alt, false, false, pal);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, tail_y + 32, "Contacts & Quick Calling", pal.text0, pal.surface_alt, sc);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, tail_y + 90, "Tap any contact card to edit details, mark favorite, or export vCard.", pal.text1, pal.surface_alt, 2);
                }
                render_viewport_footer(surf, ui.status_banner, pal);
            }
        }
        ContactsView::Detail(cid) => {
            render_screen_title(surf, "Contact", Some("Stored in IndFS contacts.db"), ui, pal);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 232, CONTENT_W, 504, RADIUS_L, pal.base1, false, false, pal);

            if let Some(c) = ui.contacts.find(cid) {
                let av_bg = if c.favorite { pal.saffron_soft } else { pal.accent_soft };
                let av_fg = if c.favorite { pal.saffron } else { pal.accent };
                fill_rounded_rect(surf, SCREEN_MARGIN_X + 32, 268, 108, 108, 54, av_bg);
                let mut ibuf = [0u8; 2];
                draw_string_centered_aa(surf, SCREEN_MARGIN_X + 32, 294, 108, 56, c.initials(&mut ibuf), av_fg, av_bg, sc);

                let mut nbuf = [0u8; 44];
                let name_pv = truncate_ascii_preview(c.name_str(), 22, &mut nbuf);
                draw_string_aa(surf, SCREEN_MARGIN_X + 164, 278, name_pv, pal.text0, pal.base1, sc);
                draw_pill_badge(surf, SCREEN_MARGIN_X + 164, 340, 40, c.group.label(), pal.surface_alt, pal.text1, 2);
                if c.favorite {
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 360, 340, 40, "Favorite", pal.saffron_soft, pal.saffron, 2);
                }

                let rows: [(&str, &str); 3] = [
                    ("Phone", if c.phone_str().is_empty() { "Not set" } else { c.phone_str() }),
                    ("Email", if c.email_str().is_empty() { "Not set" } else { c.email_str() }),
                    ("Notes", if c.notes_str().is_empty() { "None" } else { c.notes_str() }),
                ];
                for (i, &(k, v)) in rows.iter().enumerate() {
                    let ry = 420 + i * 98;
                    surf.fill_rect(SCREEN_MARGIN_X + 28, ry - 12, CONTENT_W - 56, 1, pal.border_subtle);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, ry, k, pal.text1, pal.base1, 2);
                    let mut vbuf = [0u8; 44];
                    let v_pv = truncate_ascii_preview(v, 30, &mut vbuf);
                    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 32, ry, 680, v_pv, pal.text0, pal.base1, 2);
                }
            } else {
                draw_string_centered_aa(surf, 64, 440, 952, 48, "Contact not found", pal.alert, pal.base1, sc);
            }

            for (idx, &t) in targets.iter().enumerate() {
                let role = match t.action {
                    UiAction::ContactsEdit(_) => ButtonRole::Primary,
                    UiAction::ContactsDelete(_) => ButtonRole::Destructive,
                    UiAction::ContactsToggleFavorite(_)
                    | UiAction::ContactsExportSingleVcf(_)
                    | UiAction::ContactsCloseSubView => ButtonRole::Secondary,
                    _ => continue,
                };
                draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 1184, CONTENT_W, viewport_span_h(1184), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1228, "Cryptographic Delete & Privacy", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1296, "Delete zeroes all field bytes before freeing slot in IndFS.", pal.text1, pal.surface_alt, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1360, "Shared caller identification reads locally with zero network lookups.", pal.cyan, pal.surface_alt, 2);
            render_viewport_footer(surf, ui.status_banner, pal);
        }
        ContactsView::Editor => {
            let heading = if ui.contacts.editing_id.is_some() {
                "Edit Contact"
            } else {
                "New Contact"
            };
            render_screen_title(surf, heading, Some("Tap a field below to edit"), ui, pal);

            for (idx, &t) in targets.iter().enumerate() {
                match t.action {
                    UiAction::ContactsSetField(field) => {
                        let active = ui.contacts.active_field == field;
                        let bg = if active { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg, cap == Some(idx), active, pal);
                        if active {
                            draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                        }
                        let fld_lbl = if field == ContactField::Name { "Name *" } else { field.label() };
                        draw_string_aa(surf, t.x as usize + 24, t.y as usize + 16, fld_lbl, if active { pal.accent } else { pal.text1 }, bg, 2);
                        let raw = ui.contacts.draft_field_str(field);
                        if raw.is_empty() && !active {
                            let hint = match field {
                                ContactField::Name => "Required contact name",
                                ContactField::Phone => "Optional phone (e.g. +91...)",
                                ContactField::Email => "Optional email (user@domain)",
                                ContactField::Notes => "Optional notes",
                            };
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 56, hint, pal.text1, bg, 2);
                        } else {
                            let mut fb = [0u8; 44];
                            let val = format_text_with_cursor(raw, active, 32, &mut fb);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 54, val, pal.text0, bg, 2);
                        }
                    }
                    UiAction::ContactsCycleDraftGroup => {
                        let mut gbuf = [0u8; 44];
                        let gl = ui.contacts.draft_group.label();
                        let mut pos = 0usize;
                        for seg in ["Group: ", gl] {
                            for &b in seg.as_bytes() {
                                if pos < gbuf.len() {
                                    gbuf[pos] = b;
                                    pos += 1;
                                }
                            }
                        }
                        let lbl = core::str::from_utf8(&gbuf[..pos]).unwrap_or("Group");
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsToggleDraftFav => {
                        let lbl = if ui.contacts.draft_favorite {
                            "Favorite: Starred"
                        } else {
                            "Favorite: Off"
                        };
                        let role = if ui.contacts.draft_favorite { ButtonRole::Primary } else { ButtonRole::Secondary };
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsSaveDraft => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsCancelEdit => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    _ => {}
                }
            }

            if let Some(err) = ui.contacts.last_error {
                draw_string_centered_aa(surf, 64, 1004, 952, 44, err, pal.alert, pal.base0, 2);
            } else {
                draw_string_centered_aa(surf, 64, 1004, 952, 44, ui.status_banner, pal.text1, pal.base0, 2);
            }
            render_text_keyboard(surf, ui, targets, pal);
        }
        ContactsView::VcfSheet => {
            render_screen_title(surf, "vCard (.vcf)", Some("vCard 3.0 zero-heap export & import"), ui, pal);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 232, CONTENT_W, 716, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 260, "vCard 3.0 Buffer", pal.text0, pal.base1, sc);
            let mut b_buf = [0u8; 40];
            let b_lbl = format_count_label("", ui.contacts.vcf_last_bytes, " bytes", &mut b_buf);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 760, 260, 40, b_lbl, pal.accent_soft, pal.accent, 2);
            surf.fill_rect(SCREEN_MARGIN_X + 24, 316, CONTENT_W - 48, 1, pal.border_subtle);

            let vcf_txt = ui.contacts.vcf_preview_str();
            if vcf_txt.is_empty() {
                draw_string_centered_aa(surf, 64, 520, 952, 44, "No vCard exported yet", pal.text1, pal.base1, sc);
                draw_string_centered_aa(surf, 64, 584, 952, 40, "Export contacts or import a local .vcf file below", pal.text1, pal.base1, 2);
            } else {
                for (row, line) in vcf_txt.lines().take(12).enumerate() {
                    let trimmed = if line.len() > 46 { &line[..46] } else { line };
                    draw_mono_string(surf, SCREEN_MARGIN_X + 28, 344 + row * 46, trimmed, pal.text0, 2);
                }
            }

            for (idx, &t) in targets.iter().enumerate() {
                let role = match t.action {
                    UiAction::ContactsExportAllVcf => ButtonRole::Primary,
                    UiAction::ContactsRoundtripVcf
                    | UiAction::ContactsImportSampleVcf
                    | UiAction::ContactsCloseSubView => ButtonRole::Secondary,
                    _ => continue,
                };
                draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1500, CONTENT_W, viewport_span_h(1500), RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1544, "vCard 3.0 Offline Portability", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 32, 1612, "Standards-compliant vCard encoding keeps full name, phone, email and notes offline.", pal.text1, pal.surface_alt, 2);
            render_viewport_footer(surf, ui.status_banner, pal);
        }
    }
}

#[inline]
fn rgb565_to_rgb888(px: u16) -> u32 {
    let r5 = ((px >> 11) & 0x1F) as u32;
    let g6 = ((px >> 5) & 0x3F) as u32;
    let b5 = (px & 0x1F) as u32;
    let r = (r5 << 3) | (r5 >> 2);
    let g = (g6 << 2) | (g6 >> 4);
    let b = (b5 << 3) | (b5 >> 2);
    (r << 16) | (g << 8) | b
}

pub(super) fn render_screenshots<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Captured QOI & BMP24 frames stored via IndFS"),
        ui,
        pal,
    );

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    for &(act, role) in &[
        (UiAction::OpenSettingsCategory(SettingsCategory::Screenshots), ButtonRole::Secondary),
        (UiAction::CaptureScreenshotNow, ButtonRole::Primary),
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // Expanded Preview Card (`y = 304..1036`, `732 px` tall)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 732, RADIUS_L, pal.base1, false, false, pal);
    let sel_opt = ui
        .screenshots
        .selected_id
        .and_then(|id| ui.screenshots.find(id))
        .or_else(|| ui.screenshots.entries.iter().rev().find(|e| e.active));
    if let Some(sel) = sel_opt {
        let tx = SCREEN_MARGIN_X + 28;
        let ty: usize = 336;
        let scale = 12usize;
        surf.fill_rect(
            tx.saturating_sub(2),
            ty.saturating_sub(2),
            crate::ui::screenshot::THUMB_W * scale + 4,
            crate::ui::screenshot::THUMB_H * scale + 4,
            pal.border_subtle,
        );
        if sel.thumb_rgb565.iter().any(|&px| px != 0) {
            for py in 0..crate::ui::screenshot::THUMB_H {
                for px in 0..crate::ui::screenshot::THUMB_W {
                    let rgb = rgb565_to_rgb888(sel.thumb_rgb565[py * crate::ui::screenshot::THUMB_W + px]);
                    surf.fill_rect(tx + px * scale, ty + py * scale, scale, scale, rgb);
                }
            }
        } else {
            surf.fill_rect(tx, ty, crate::ui::screenshot::THUMB_W * scale, crate::ui::screenshot::THUMB_H * scale, pal.surface_alt);
            draw_string_centered_aa(surf, tx + 8, ty + 288, crate::ui::screenshot::THUMB_W * scale - 16, 40, "IndFS", pal.cyan, pal.surface_alt, 2);
        }

        let rx = SCREEN_MARGIN_X + 360;
        draw_string_aa(surf, rx, 344, sel.filename_str(), pal.text0, pal.base1, sc.min(3));
        draw_pill_badge(
            surf,
            rx,
            406,
            40,
            sel.format.label(),
            pal.accent_soft,
            pal.accent,
            2,
        );

        let mut dbuf = [0u8; 40];
        let mut wbuf = [0u8; 40];
        let mut hbuf = [0u8; 40];
        let ws = format_count_label("", sel.width as usize, "x", &mut wbuf);
        let hs = format_count_label("", sel.height as usize, " px", &mut hbuf);
        let mut dpos = 0usize;
        push_ascii_slice(&mut dbuf, &mut dpos, ws);
        push_ascii_slice(&mut dbuf, &mut dpos, hs);
        let dim_str = core::str::from_utf8(&dbuf[..dpos]).unwrap_or("");
        draw_string_aa(surf, rx, 480, "Resolution:", pal.text1, pal.base1, 2);
        draw_mono_string(surf, rx + 210, 480, dim_str, pal.text0, 2);

        let mut bbuf = [0u8; 40];
        let sz_str = format_count_label("", sel.byte_len as usize, " B", &mut bbuf);
        draw_string_aa(surf, rx, 540, "Encoded Size:", pal.text1, pal.base1, 2);
        draw_mono_string(surf, rx + 210, 540, sz_str, pal.text0, 2);

        let mut cbuf = [0u8; 10];
        let crc_s = format_hex32_buf(sel.crc32c as u64, &mut cbuf);
        draw_string_aa(surf, rx, 600, "CRC32C:", pal.text1, pal.base1, 2);
        draw_mono_string(surf, rx + 210, 600, crc_s, pal.cyan, 2);

        draw_string_aa(
            surf,
            rx,
            668,
            if sel.persisted {
                "Persisted in IndFS across reboot"
            } else {
                "Volatile RAM session preview"
            },
            if sel.persisted { pal.ok } else { pal.warn },
            pal.base1,
            2,
        );

        if let Some((idx, db)) = find_target_by_action(targets, UiAction::ScreenshotDeleteEntry(sel.id)) {
            draw_pill_button(
                surf, db.x as usize, db.y as usize, db.w as usize, db.h as usize, RADIUS_M,
                db.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    } else {
        draw_string_centered_aa(surf, 80, 600, 920, 48, "No screenshots captured yet", pal.text0, pal.base1, sc.min(3));
        draw_string_centered_aa(surf, 80, 668, 920, 40, "Tap Capture New, Quick Panel -> Screenshot, or press shortcut", pal.text1, pal.base1, 2);
    }

    let mut row = 0usize;
    for e in ui.screenshots.entries.iter().rev() {
        if !e.active || row >= 4 {
            continue;
        }
        let selected = ui.screenshots.selected_id == Some(e.id);
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::ScreenshotSelectEntry(e.id)) {
            let pressed = cap == Some(idx);
            let focused = k_focus == Some(idx);
            let bg = if pressed {
                pal.accent_soft
            } else if selected {
                pal.surface_alt
            } else {
                pal.base1
            };
            draw_elevated_card(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L,
                bg, pressed, focused || selected, pal,
            );
            draw_string_aa(surf, t.x as usize + 28, t.y as usize + 28, e.filename_str(), pal.text0, bg, 2);
            let mut sbuf = [0u8; 40];
            let sz_lbl = format_count_label("", e.byte_len as usize, " B", &mut sbuf);
            draw_string_aa(surf, t.x as usize + 28, t.y as usize + 82, sz_lbl, pal.text1, bg, 2);
            draw_pill_badge(
                surf,
                t.x as usize + 340,
                t.y as usize + 74,
                38,
                if e.persisted { "IndFS" } else { "RAM" },
                pal.accent_soft,
                if e.persisted { pal.ok } else { pal.warn },
                2,
            );
        }
        if let Some((idx, db)) = targets.iter().enumerate().find(|(_, t)| t.action == UiAction::ScreenshotDeleteEntry(e.id) && t.y >= 1060) {
            draw_pill_button(
                surf, db.x as usize, db.y as usize, db.w as usize, db.h as usize, RADIUS_M,
                db.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
        row += 1;
    }

    let list_end_y = 1068 + row * 176;
    if list_end_y + 120 <= VIEWPORT_BODY_BOTTOM_Y {
        draw_elevated_card(surf, SCREEN_MARGIN_X, list_end_y, CONTENT_W, viewport_span_h(list_end_y), RADIUS_L, pal.surface_alt, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, list_end_y + 36, "Framebuffer Gallery Storage", pal.text0, pal.surface_alt, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, list_end_y + 96, "Captures encode the full 1080 x 2460 screen in QOI or BMP24.", pal.text1, pal.surface_alt, 2);
    }
    render_viewport_footer(surf, ui.status_banner, pal);
}


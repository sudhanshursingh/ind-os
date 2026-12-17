//! Productivity & system utilities action handlers: Clock, Calculator, Calendar, Alarms, Screenshots & Notes.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::actions_guards::*;
use super::actions_system::{apply_brightness_bar_x, record_brightness_update, set_brightness_pref, sync_audio_policy_state};
use super::state::IndosShellState;
use super::types::*;
use crate::ui::a11y::next_zoom_preset;
use crate::ui::app_runtime::{APP_ALL_CAPS, CAP_APP_NOTES_WRITE};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{CalEditorField, CalView, CalendarEvent, CivilDate};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactsView};
use crate::ui::connectivity::{format_mac_colon, WifiEditorField, WifiView};
use crate::ui::notifications::{AisSafetyMode, NotifPriority, ShadeViewTab, CAP_NOTIFY_POST, CAP_QUICK_SETTINGS_WRITE};
use crate::ui::settings_store::{AudioOutputRoute, ConsentScope, SettingsCategory, SoundMode, StoreError, STORE_ALL_CAPS};
use crate::ui::tokens::{CONTENT_W, HANOIP_WIDTH, SCREEN_MARGIN_X};

pub(super) fn handle_apps_action(ui: &mut IndosShellState, action: UiAction) {
    match action {
        UiAction::SetClockTab(tab) => {
            ui.clock_app.tab = tab;
            ui.status_banner = match tab {
                ClockTab::Clock => "World & System Clock",
                ClockTab::Alarm => "Alarm Scheduler (Active OS)",
                ClockTab::Stopwatch => "Monotonic Stopwatch",
                ClockTab::Timer => "Countdown Timer",
            };
            ui.full_dirty = true;
        }
        UiAction::AdjustWallTimeSec(delta) => {
            let cur_utc = if let Some((base_utc, base_mono_ms)) = ui.manual_epoch_override {
                base_utc.saturating_add((ui.last_mono_ms.saturating_sub(base_mono_ms) / 1000) as i64)
            } else if ui.last_hw_valid {
                ui.last_hw_epoch_sec
            } else {
                // Honest explicit user manual entry anchor (`2026-11-29 06:30:00 UTC` = `12:00:00 IST`)
                1_795_933_800
            };
            let new_utc = cur_utc.saturating_add(delta);
            ui.manual_epoch_override = Some((new_utc, ui.last_mono_ms));
            ui.alarms
                .reconcile_clock_or_tz_change(new_utc, ui.settings.timezone().offset_sec());
            ui.persist_dirty_flags |= PERSIST_DIRTY_CLOCK;
            ui.status_banner = "Manual wall clock adjusted";
            ui.full_dirty = true;
        }
        UiAction::SyncHardwareRtc => {
            ui.manual_epoch_override = None;
            if ui.last_hw_valid {
                ui.alarms.reconcile_clock_or_tz_change(
                    ui.last_hw_epoch_sec,
                    ui.settings.timezone().offset_sec(),
                );
            }
            ui.persist_dirty_flags |= PERSIST_DIRTY_CLOCK;
            ui.status_banner = if ui.last_hw_valid {
                "Synced to hardware RTC"
            } else {
                "Hardware RTC unavailable"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchToggle => {
            ui.clock_app.stopwatch.start_or_pause(ui.last_mono_ms);
            ui.status_banner = if ui.clock_app.stopwatch.running {
                "Stopwatch running"
            } else {
                "Stopwatch paused"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchLap => {
            ui.clock_app.stopwatch.record_lap(ui.last_mono_ms);
            ui.status_banner = "Stopwatch lap recorded";
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchReset => {
            ui.clock_app.stopwatch.reset();
            ui.status_banner = "Stopwatch reset";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerAdjustSec(delta) => {
            ui.clock_app.timer.adjust_sec(delta);
            ui.status_banner = "Timer preset updated";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerToggle => {
            ui.clock_app.timer.start_or_pause(ui.last_mono_ms);
            ui.status_banner = if ui.clock_app.timer.running {
                "Timer running"
            } else {
                "Timer paused"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockTimerReset => {
            ui.clock_app.timer.reset();
            ui.status_banner = "Timer reset";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerDismiss => {
            ui.clock_app.timer.dismiss();
            ui.status_banner = "Timer alert dismissed";
            ui.full_dirty = true;
        }
        UiAction::SetCalcTab(tab) => {
            ui.calculator.tab = tab;
            ui.status_banner = match tab {
                CalcTab::Standard => "Standard Calculator",
                CalcTab::Scientific => "Scientific Mode",
                CalcTab::History => "Calculation History",
            };
            ui.full_dirty = true;
        }
        UiAction::CalcPress(key) => {
            ui.calculator.press(key);
            ui.status_banner = if let Some(err) = ui.calculator.error {
                err.label()
            } else if matches!(key, CalcKey::ToggleAngleMode) {
                if ui.calculator.deg_mode { "Angle mode: DEG" } else { "Angle mode: RAD" }
            } else if matches!(key, CalcKey::Equals) {
                "Calculated"
            } else if matches!(key, CalcKey::ClearAll) {
                "Cleared"
            } else if matches!(key, CalcKey::RecallHistory(_)) {
                "Recalled from history"
            } else {
                "Calculator"
            };
            if ui.screen == ShellScreen::CalculatorApp
                && matches!(ui.calculator.tab, CalcTab::Standard | CalcTab::Scientific)
                && !matches!(key, CalcKey::ToggleAngleMode | CalcKey::RecallHistory(_))
            {
                ui.mark_region_dirty(DirtyRect {
                    x: SCREEN_MARGIN_X,
                    y: 288,
                    w: CONTENT_W,
                    h: 348,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::CalcClearHistory => {
            ui.calculator.clear_history();
            ui.status_banner = "History cleared";
            ui.full_dirty = true;
        }
        UiAction::SetCalView(v) => {
            if !matches!(v, CalView::Detail(_) | CalView::Editor) {
                ui.calendar.return_view = v;
            }
            ui.calendar.view = v;
            ui.status_banner = match v {
                CalView::Month => "Month view",
                CalView::Week => "Week view",
                CalView::Day => "Day view",
                CalView::Agenda => "Agenda view",
                CalView::Detail(_) => "Event details",
                CalView::Editor => "Edit event",
            };
            ui.full_dirty = true;
        }
        UiAction::CalStepPeriod(delta) => {
            let sel = ui.calendar.selected_date;
            ui.calendar.selected_date = match ui.calendar.view {
                CalView::Month => sel.add_months(delta),
                CalView::Week => sel.add_days(delta * 7),
                _ => sel.add_days(delta),
            };
            ui.status_banner = if delta < 0 { "Previous period" } else { "Next period" };
            ui.full_dirty = true;
        }
        UiAction::CalSelectDate(d) => {
            ui.calendar.selected_date = d;
            ui.status_banner = "Date selected";
            ui.full_dirty = true;
        }
        UiAction::CalGoToday => {
            if ui.today_valid {
                let tz_off = ui.settings.timezone().offset_sec();
                ui.calendar.selected_date = CivilDate::from_utc_epoch(ui.today_utc_sec, tz_off);
                ui.status_banner = "Jumped to today";
            } else {
                ui.status_banner = "Wall clock unset - set Clock to anchor Today";
            }
            ui.full_dirty = true;
        }
        UiAction::CalNewEvent => {
            let tz_off = ui.settings.timezone().offset_sec();
            ui.calendar.open_new_draft(tz_off);
            ui.status_banner = "New calendar event";
            ui.full_dirty = true;
        }
        UiAction::CalOpenDetail(eid) => {
            if !matches!(ui.calendar.view, CalView::Detail(_) | CalView::Editor) {
                ui.calendar.return_view = ui.calendar.view;
            }
            ui.calendar.view = CalView::Detail(eid);
            ui.status_banner = "Event details";
            ui.full_dirty = true;
        }
        UiAction::CalEditEvent(eid) => {
            if ui.calendar.open_edit_draft(eid).is_ok() {
                ui.status_banner = "Editing event";
            } else {
                ui.status_banner = "Event not found";
            }
            ui.full_dirty = true;
        }
        UiAction::CalDeleteEvent(eid) => {
            if ui.calendar.delete_event(eid).is_ok() {
                ui.calendar.view = ui.calendar.return_view;
                ui.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                ui.status_banner = "Event deleted";
            } else {
                ui.status_banner = "Event not found";
            }
            ui.full_dirty = true;
        }
        UiAction::CalSetEditorField(f) => {
            ui.calendar.draft.active_field = f;
            ui.status_banner = match f {
                CalEditorField::Title => "Editing title",
                CalEditorField::Location => "Editing location",
                CalEditorField::Notes => "Editing notes",
            };
            ui.full_dirty = true;
        }
        UiAction::CalEditorAppend(txt) => {
            ui.calendar.draft.append_active_text(txt);
            ui.status_banner = txt;
            ui.full_dirty = true;
        }
        UiAction::CalEditorBackspace => {
            ui.calendar.draft.backspace_active();
            ui.status_banner = "Character removed";
            ui.full_dirty = true;
        }
        UiAction::CalEditorClearField => {
            ui.calendar.draft.clear_active();
            ui.status_banner = "Field cleared";
            ui.full_dirty = true;
        }
        UiAction::CalEditorShiftStartSec(delta) => {
            ui.calendar.draft.error = None;
            ui.calendar.draft.start_utc_sec = ui.calendar.draft.start_utc_sec.saturating_add(delta);
            ui.status_banner = "Start time updated";
            ui.full_dirty = true;
        }
        UiAction::CalEditorShiftEndSec(delta) => {
            ui.calendar.draft.error = None;
            ui.calendar.draft.end_utc_sec = ui.calendar.draft.end_utc_sec.saturating_add(delta);
            ui.status_banner = "End time updated";
            ui.full_dirty = true;
        }
        UiAction::CalEditorCycleReminder => {
            ui.calendar.draft.reminder_mins = CalendarEvent::next_reminder_preset(ui.calendar.draft.reminder_mins);
            ui.status_banner = CalendarEvent::reminder_label(ui.calendar.draft.reminder_mins);
            ui.full_dirty = true;
        }
        UiAction::CalEditorSave => {
            let tz_off = ui.settings.timezone().offset_sec();
            match ui.calendar.save_draft() {
                Ok(_) => {
                    ui.calendar.selected_date = CivilDate::from_utc_epoch(ui.calendar.draft.start_utc_sec, tz_off);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                    ui.status_banner = "Event saved cleanly";
                }
                Err(e) => {
                    ui.status_banner = e.label();
                }
            }
            ui.full_dirty = true;
        }
        UiAction::CalEditorCancel => {
            ui.calendar.view = ui.calendar.return_view;
            ui.status_banner = "Cancelled";
            ui.full_dirty = true;
        }
        UiAction::NoteInsert(txt) => {
            match ui.runtime.notes.append_str(CAP_APP_NOTES_WRITE, txt) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Edited note";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteBackspace => {
            match ui.runtime.notes.backspace(CAP_APP_NOTES_WRITE) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Character removed";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteClear => {
            match ui.runtime.notes.clear_active(CAP_APP_NOTES_WRITE) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Note cleared";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteSave => {
            match ui.runtime.notes.save_active(CAP_APP_NOTES_WRITE) {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Saved with CRC32C";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteNextDoc => {
            ui.runtime.notes.next_doc();
            ui.status_banner = ui.runtime.notes.active().title;
            ui.full_dirty = true;
        }
        UiAction::CycleWhyFilter => {
            ui.runtime.why_filter = ui.runtime.why_filter.next();
            ui.status_banner = ui.runtime.why_filter.label();
            ui.full_dirty = true;
        }
        UiAction::AlarmOpenNew => {
            ui.clock_app.tab = ClockTab::Alarm;
            ui.alarms.open_new_editor();
            ui.status_banner = "Create new alarm";
            ui.full_dirty = true;
        }
        UiAction::AlarmOpenEdit(id) => {
            ui.clock_app.tab = ClockTab::Alarm;
            match ui.alarms.open_edit_editor(id) {
                Ok(()) => ui.status_banner = "Edit alarm schedule",
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleEnabled(id) => {
            match ui.alarms.toggle_alarm(id) {
                Ok(on) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = if on { "Alarm enabled (saved)" } else { "Alarm disabled (saved)" };
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmDelete(id) => {
            match ui.alarms.delete_alarm(id) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm deleted";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmStepPage(delta) => {
            let total = ui.alarms.active_count();
            let pages = ((total + 2) / 3).max(1);
            if delta < 0 && ui.alarms.page > 0 {
                ui.alarms.page -= 1;
            } else if delta > 0 && ui.alarms.page + 1 < pages {
                ui.alarms.page += 1;
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmAdjustHour(dh) => {
            ui.alarms.adjust_draft_time(dh, 0);
            ui.full_dirty = true;
        }
        UiAction::AlarmAdjustMin(dm) => {
            ui.alarms.adjust_draft_time(0, dm);
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleDay(bit) => {
            ui.alarms.toggle_draft_day(bit);
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleLabel => {
            ui.alarms.cycle_draft_label();
            ui.status_banner = "Alarm label preset cycled";
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleLabelKeyboard => {
            ui.alarms.draft_editing_label = !ui.alarms.draft_editing_label;
            ui.status_banner = if ui.alarms.draft_editing_label {
                "Type custom alarm label"
            } else {
                "Label keyboard hidden"
            };
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleRingtone => {
            ui.alarms.cycle_draft_ringtone();
            ui.status_banner = ui.alarms.draft_ringtone.label();
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleSnooze => {
            ui.alarms.cycle_draft_snooze();
            ui.status_banner = "Snooze duration updated";
            ui.full_dirty = true;
        }
        UiAction::AlarmSaveDraft => {
            match ui.alarms.save_draft() {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm saved to IndFS";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmCancelEdit => {
            ui.alarms.editing_id = None;
            ui.alarms.draft_editing_label = false;
            ui.alarms.view = crate::ui::alarm::AlarmView::List;
            ui.status_banner = "Alarm edit canceled";
            ui.full_dirty = true;
        }
        UiAction::AlarmSnoozeRinging => {
            let now_utc = if ui.today_valid { ui.today_utc_sec } else { 0 };
            match ui.alarms.snooze_ringing(now_utc) {
                Ok((_, _mins)) => {
                    ui.pending_alarm_stop = true;
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::ClockAlarm);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm snoozed";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmDismissRinging => {
            match ui.alarms.dismiss_ringing() {
                Ok(_) => {
                    ui.pending_alarm_stop = true;
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::ClockAlarm);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm dismissed";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::CaptureScreenshotQuick => {
            if ui.screen == ShellScreen::QuickSettings {
                ui.navigate_back();
            }
            ui.pending_screenshot_capture = true;
            ui.screenshots.last_error = None;
            ui.status_banner = "Capturing displayed screen...";
            ui.full_dirty = true;
        }
        UiAction::CaptureScreenshotNow => {
            ui.pending_screenshot_capture = true;
            ui.screenshots.last_error = None;
            ui.status_banner = "Capturing current screen...";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleFormat => {
            ui.screenshots.format = ui.screenshots.format.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.format.label();
            ui.full_dirty = true;
        }
        UiAction::ScreenshotToggleNotify => {
            ui.screenshots.notify_enabled = !ui.screenshots.notify_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = if ui.screenshots.notify_enabled {
                "Screenshot notifications enabled"
            } else {
                "Screenshot notifications muted"
            };
            ui.full_dirty = true;
        }
        UiAction::ScreenshotTogglePreview => {
            ui.screenshots.preview_enabled = !ui.screenshots.preview_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = if ui.screenshots.preview_enabled {
                "Auto-open preview after capture"
            } else {
                "Silent capture preview off"
            };
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleShortcut => {
            ui.screenshots.shortcut = ui.screenshots.shortcut.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.shortcut.label();
            ui.full_dirty = true;
        }
        UiAction::ScreenshotOpenGallery => {
            ui.navigate_to(ShellScreen::Screenshots);
            ui.status_banner = "Screenshots Gallery";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotSelectEntry(id) => {
            ui.screenshots.selected_id = Some(id);
            ui.status_banner = "Selected screenshot";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotDeleteEntry(id) => {
            let mut del_name = None;
            for e in ui.screenshots.entries.iter() {
                if e.active && e.id == id {
                    del_name = Some((e.filename, e.filename_len));
                    break;
                }
            }
            if ui.screenshots.delete_entry(id).is_ok() {
                crate::ui::screenshot::invalidate_preview_cache_if_id(id);
                if del_name.is_some() {
                    ui.pending_screenshot_delete_name = del_name;
                }
                ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
                ui.status_banner = "Screenshot deleted";
            } else {
                ui.status_banner = "Screenshot not found";
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneDialCall => {
            let trimmed = ui.phone.dial_str().trim();
            if trimmed.is_empty() {
                ui.phone.last_error = Some("Enter a phone number to dial");
                ui.status_banner = "Enter a phone number to dial";
            } else {
                ui.pending_phone_dial = true;
                ui.status_banner = "Checking cellular network...";
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneCallLogIdx(idx) => {
            if let Some(l) = ui.phone.logs.get(idx).copied() {
                if l.active {
                    ui.phone.set_dial_number(l.number_str());
                    ui.phone.tab = crate::ui::phone::PhoneTab::Keypad;
                    ui.status_banner = "Loaded number from call log";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneEndCall => {
            ui.phone.in_call = false;
            ui.phone.call_elapsed_sec = 0;
            ui.phone.call_muted = false;
            ui.pending_phone_end = true;
            ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::PhoneCall);
            ui.status_banner = "Call ended";
            ui.full_dirty = true;
        }
        UiAction::CalcMemoryOp(op) => {
            let cur_val = if !ui.calculator.expr_str().is_empty() {
                crate::ui::calculator::evaluate_bytes(
                    ui.calculator.expr_str().as_bytes(),
                    ui.calculator.deg_mode,
                )
                .ok()
            } else {
                None
            };
            match op {
                0 => {
                    ui.calc_mem_val = 0.0;
                    ui.calc_has_mem = false;
                    ui.status_banner = "Calculator memory cleared";
                }
                1 => {
                    if ui.calc_has_mem {
                        let mut buf = [0u8; crate::ui::calculator::CALC_RESULT_CAP];
                        let mem_s = crate::ui::calculator::format_calc_f64(ui.calc_mem_val, &mut buf);
                        ui.calculator.press(CalcKey::ClearAll);
                        for &b in mem_s.as_bytes() {
                            match b {
                                b'0'..=b'9' => ui.calculator.press(CalcKey::Digit(b - b'0')),
                                b'.' => ui.calculator.press(CalcKey::Dot),
                                b'-' => ui.calculator.press(CalcKey::Sub),
                                _ => {}
                            }
                        }
                        ui.status_banner = "Recalled M";
                    } else {
                        ui.status_banner = "Memory empty";
                    }
                }
                2 => {
                    if let Some(v) = cur_val {
                        ui.calc_mem_val = if ui.calc_has_mem { ui.calc_mem_val + v } else { v };
                        ui.calc_has_mem = true;
                        ui.status_banner = "Added to M";
                    } else {
                        ui.status_banner = "Nothing to store in M";
                    }
                }
                3 => {
                    if let Some(v) = cur_val {
                        ui.calc_mem_val = if ui.calc_has_mem { ui.calc_mem_val - v } else { -v };
                        ui.calc_has_mem = true;
                        ui.status_banner = "Subtracted from M";
                    } else {
                        ui.status_banner = "Nothing to subtract from M";
                    }
                }
                _ => {
                    ui.calc_copied_until_ms = ui.last_mono_ms.saturating_add(1800);
                    ui.status_banner = "Result ready to copy";
                }
            }
            ui.full_dirty = true;
        }
        _ => {}
    }
}

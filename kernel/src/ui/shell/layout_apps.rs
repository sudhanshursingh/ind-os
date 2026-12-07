//! Interactive target layout computation for Clock, Calculator, and Calendar apps.

#![forbid(unsafe_code)]
#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::push_text_keyboard_targets;
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{month_grid_info, CalEditorField, CalView, CivilDate, MAX_CAL_EVENTS};
use crate::ui::clock::ClockTab;
use crate::ui::tokens::{CARD_GAP_PX, CONTENT_W, SCREEN_MARGIN_X};

/// Targets for Clock app.
pub(super) fn push_clock_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        // Mode Tabs (`y = 228, h = 76`, `SCREEN_MARGIN_X = 36` grid, 4 tabs * 240 + 16 gap)
        let tabs = [
            (mx, "Clock", ClockTab::Clock),
            (mx + 256, "Alarm", ClockTab::Alarm),
            (mx + 512, "Stopwatch", ClockTab::Stopwatch),
            (mx + 768, "Timer", ClockTab::Timer),
        ];
        for &(tx, lbl, tab) in tabs.iter() {
            t.push(UiTarget {
                id: next_id,
                x: tx,
                y: 228,
                w: 240,
                h: 76,
                label: lbl,
                role: UiRole::PrimaryCard,
                action: UiAction::SetClockTab(tab),
            });
            next_id += 1;
        }
        match ui.clock_app.tab {
            ClockTab::Alarm => match ui.alarms.view {
                crate::ui::alarm::AlarmView::List => {
                    if ui.alarms.active_ringing().is_some() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 332,
                            w: col_w,
                            h: 88,
                            label: "Snooze",
                            role: UiRole::ActionBtn,
                            action: UiAction::AlarmSnoozeRinging,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 332,
                            w: col_w,
                            h: 88,
                            label: "Dismiss",
                            role: UiRole::PrimaryCard,
                            action: UiAction::AlarmDismissRinging,
                        });
                        next_id += 1;
                    }
                    let ctrl_y = if ui.alarms.active_ringing().is_some() { 440 } else { 332 };
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: ctrl_y,
                        w: 500,
                        h: 88,
                        label: "+ New Alarm",
                        role: UiRole::PrimaryCard,
                        action: UiAction::AlarmOpenNew,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 520,
                        y: ctrl_y,
                        w: 232,
                        h: 88,
                        label: "< Prev",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmStepPage(-1),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 776,
                        y: ctrl_y,
                        w: 232,
                        h: 88,
                        label: "Next >",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmStepPage(1),
                    });
                    next_id += 1;

                    let list_y = ctrl_y + 112;
                    let skip = ui.alarms.page * 3;
                    let mut active_idx = 0usize;
                    let mut shown = 0usize;
                    for a in ui.alarms.alarms.iter() {
                        if !a.active {
                            continue;
                        }
                        if active_idx >= skip && shown < 3 {
                            let row_y = list_y + (shown as u32) * 240;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 520,
                                y: row_y + 112,
                                w: 152,
                                h: 84,
                                label: if a.enabled { "On" } else { "Off" },
                                role: if a.enabled { UiRole::PrimaryCard } else { UiRole::SecondaryCard },
                                action: UiAction::AlarmToggleEnabled(a.id),
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 684,
                                y: row_y + 112,
                                w: 152,
                                h: 84,
                                label: "Edit",
                                role: UiRole::SecondaryCard,
                                action: UiAction::AlarmOpenEdit(a.id),
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + 848,
                                y: row_y + 112,
                                w: 140,
                                h: 84,
                                label: "Del",
                                role: UiRole::ActionBtn,
                                action: UiAction::AlarmDelete(a.id),
                            });
                            next_id += 1;
                            shown += 1;
                        }
                        active_idx += 1;
                    }
                }
                crate::ui::alarm::AlarmView::Editor => {
                    for &(tx, w, lbl, act) in [
                        (mx, 232u32, "Hr -", UiAction::AlarmAdjustHour(-1)),
                        (mx + 252, 232, "Hr +", UiAction::AlarmAdjustHour(1)),
                        (mx + 524, 232, "Min -", UiAction::AlarmAdjustMin(-5)),
                        (mx + 776, 232, "Min +", UiAction::AlarmAdjustMin(5)),
                    ]
                    .iter()
                    {
                        t.push(UiTarget {
                            id: next_id,
                            x: tx,
                            y: 444,
                            w,
                            h: 84,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    const DAY_BTNS: [(u8, &str); 7] = [
                        (crate::ui::alarm::DAY_SUN, "Su"),
                        (crate::ui::alarm::DAY_MON, "Mo"),
                        (crate::ui::alarm::DAY_TUE, "Tu"),
                        (crate::ui::alarm::DAY_WED, "We"),
                        (crate::ui::alarm::DAY_THU, "Th"),
                        (crate::ui::alarm::DAY_FRI, "Fr"),
                        (crate::ui::alarm::DAY_SAT, "Sa"),
                    ];
                    for (di, &(bit, lbl)) in DAY_BTNS.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (di as u32) * 146,
                            y: 552,
                            w: 130,
                            h: 80,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::AlarmToggleDay(bit),
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 656,
                        w: col_w,
                        h: 84,
                        label: "Cycle Label",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmCycleLabel,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 656,
                        w: col_w,
                        h: 84,
                        label: if ui.alarms.draft_editing_label { "Hide Keys" } else { "Type Label" },
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmToggleLabelKeyboard,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 760,
                        w: col_w,
                        h: 84,
                        label: "Ringtone",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmCycleRingtone,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 760,
                        w: col_w,
                        h: 84,
                        label: "Snooze",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmCycleSnooze,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 868,
                        w: col_w,
                        h: 92,
                        label: "Save Alarm",
                        role: UiRole::PrimaryCard,
                        action: UiAction::AlarmSaveDraft,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 868,
                        w: col_w,
                        h: 92,
                        label: "Cancel",
                        role: UiRole::SecondaryCard,
                        action: UiAction::AlarmCancelEdit,
                    });
                    next_id += 1;
                    if ui.alarms.draft_editing_label {
                        push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
                    }
                }
            },
            ClockTab::Clock => {
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 732,
                    w: cw,
                    h: 116,
                    label: "Time Zone",
                    role: UiRole::SecondaryCard,
                    action: UiAction::CycleTimezone,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 868,
                    w: cw,
                    h: 116,
                    label: "24-Hour Clock",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ToggleClock24h,
                });
                next_id += 1;
                let row1 = [
                    (mx, 240u32, "-1h", UiAction::AdjustWallTimeSec(-3600)),
                    (mx + 256, 240u32, "+1h", UiAction::AdjustWallTimeSec(3600)),
                    (mx + 512, 240u32, "-15m", UiAction::AdjustWallTimeSec(-900)),
                    (mx + 768, 240u32, "+15m", UiAction::AdjustWallTimeSec(900)),
                ];
                for &(rx, rw, lbl, act) in row1.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: rx,
                        y: 1024,
                        w: rw,
                        h: 96,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
                let row2 = [
                    (mx, "-1 Day", UiAction::AdjustWallTimeSec(-86_400)),
                    (mx + 342, "+1 Day", UiAction::AdjustWallTimeSec(86_400)),
                    (mx + 684, "Sync RTC", UiAction::SyncHardwareRtc),
                ];
                for &(rx, lbl, act) in row2.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: rx,
                        y: 1140,
                        w: 324,
                        h: 96,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
            }
            ClockTab::Stopwatch => {
                let sw_btns = [
                    (mx, if ui.clock_app.stopwatch.running { "Pause" } else { "Start" }, UiAction::ClockStopwatchToggle),
                    (mx + 342, "Lap", UiAction::ClockStopwatchLap),
                    (mx + 684, "Reset", UiAction::ClockStopwatchReset),
                ];
                for &(bx, lbl, act) in sw_btns.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: bx,
                        y: 820,
                        w: 324,
                        h: 108,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
            }
            ClockTab::Timer => {
                let presets = [
                    (mx, 240u32, "-10s", UiAction::ClockTimerAdjustSec(-10)),
                    (mx + 256, 240u32, "+10s", UiAction::ClockTimerAdjustSec(10)),
                    (mx + 512, 240u32, "+1m", UiAction::ClockTimerAdjustSec(60)),
                    (mx + 768, 240u32, "+5m", UiAction::ClockTimerAdjustSec(300)),
                ];
                for &(rx, rw, lbl, act) in presets.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: rx,
                        y: 780,
                        w: rw,
                        h: 96,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
                let act_btns = [
                    (mx, if ui.clock_app.timer.running { "Pause" } else { "Start" }, UiAction::ClockTimerToggle),
                    (mx + 342, "Dismiss", UiAction::ClockTimerDismiss),
                    (mx + 684, "Reset", UiAction::ClockTimerReset),
                ];
                for &(bx, lbl, act) in act_btns.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: bx,
                        y: 916,
                        w: 324,
                        h: 108,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
            }
        }
        let _ = next_id;
    *next_id_out = next_id;
}

/// Targets for Calculator app.
pub(super) fn push_calculator_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        // Mode Tabs (`targets[4..=6]`, `y = 200, h = 72`, `SCREEN_MARGIN_X = 36` grid)
        let tabs = [
            (mx, "Standard", CalcTab::Standard),
            (mx + 342, "Scientific", CalcTab::Scientific),
            (mx + 684, "History", CalcTab::History),
        ];
        for &(tx, lbl, tab) in tabs.iter() {
            t.push(UiTarget {
                id: next_id,
                x: tx,
                y: 200,
                w: 324,
                h: 72,
                label: lbl,
                role: UiRole::PrimaryCard,
                action: UiAction::SetCalcTab(tab),
            });
            next_id += 1;
        }
        match ui.calculator.tab {
            CalcTab::Standard => {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 24,
                    y: 304,
                    w: 164,
                    h: 64,
                    label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                    role: UiRole::ActionBtn,
                    action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + cw - 196,
                    y: 304,
                    w: 172,
                    h: 64,
                    label: "Copy",
                    role: UiRole::ActionBtn,
                    action: UiAction::CalcMemoryOp(4),
                });
                next_id += 1;
                for (mi, &(op, lbl)) in [(0u8, "MC"), (1, "MR"), (2, "M+"), (3, "M-")].iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + (mi as u32) * 256,
                        y: 656,
                        w: 240,
                        h: 68,
                        label: lbl,
                        role: UiRole::SecondaryCard,
                        action: UiAction::CalcMemoryOp(op),
                    });
                    next_id += 1;
                }
                let cols = [mx, mx + 256, mx + 512, mx + 768];
                let rows = [752u32, 1020, 1288, 1556, 1824];
                let keys: [[(&'static str, CalcKey); 4]; 5] = [
                    [("AC", CalcKey::ClearAll), ("( )", CalcKey::SmartParen), ("%", CalcKey::Percent), ("/", CalcKey::Div)],
                    [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("*", CalcKey::Mul)],
                    [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("-", CalcKey::Sub)],
                    [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("+", CalcKey::Add)],
                    [("<-", CalcKey::Backspace), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("=", CalcKey::Equals)],
                ];
                for (r, &ry) in rows.iter().enumerate() {
                    for (c, &rx) in cols.iter().enumerate() {
                        let (lbl, key) = keys[r][c];
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: ry,
                            w: 240,
                            h: 244,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalcPress(key),
                        });
                        next_id += 1;
                    }
                }
            }
            CalcTab::Scientific => {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 24,
                    y: 304,
                    w: 164,
                    h: 64,
                    label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                    role: UiRole::ActionBtn,
                    action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + cw - 196,
                    y: 304,
                    w: 172,
                    h: 64,
                    label: "Copy",
                    role: UiRole::ActionBtn,
                    action: UiAction::CalcMemoryOp(4),
                });
                next_id += 1;
                for (mi, &(op, lbl)) in [(0u8, "MC"), (1, "MR"), (2, "M+"), (3, "M-")].iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + (mi as u32) * 256,
                        y: 656,
                        w: 240,
                        h: 68,
                        label: lbl,
                        role: UiRole::SecondaryCard,
                        action: UiAction::CalcMemoryOp(op),
                    });
                    next_id += 1;
                }
                let cols = [mx, mx + 205, mx + 410, mx + 615, mx + 820];
                let rows = [748u32, 980, 1212, 1444, 1676, 1908];
                let keys: [[(&'static str, CalcKey); 5]; 6] = [
                    [("sin", CalcKey::Sin), ("cos", CalcKey::Cos), ("tan", CalcKey::Tan), ("ln", CalcKey::Ln), ("log", CalcKey::Log10)],
                    [("AC", CalcKey::ClearAll), ("(", CalcKey::LeftParen), (")", CalcKey::RightParen), ("<-", CalcKey::Backspace), ("/", CalcKey::Div)],
                    [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("sqrt", CalcKey::Sqrt), ("*", CalcKey::Mul)],
                    [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("^", CalcKey::Pow), ("-", CalcKey::Sub)],
                    [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("%", CalcKey::Percent), ("+", CalcKey::Add)],
                    [("pi", CalcKey::Pi), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("e", CalcKey::E), ("=", CalcKey::Equals)],
                ];
                for (r, &ry) in rows.iter().enumerate() {
                    for (c, &rx) in cols.iter().enumerate() {
                        let (lbl, key) = keys[r][c];
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: ry,
                            w: 188,
                            h: 210,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalcPress(key),
                        });
                        next_id += 1;
                    }
                }
            }
            CalcTab::History => {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + cw - 320,
                    y: 304,
                    w: 320,
                    h: 84,
                    label: "Clear History",
                    role: UiRole::ActionBtn,
                    action: UiAction::CalcClearHistory,
                });
                next_id += 1;
                let show = (ui.calculator.history_count as usize).min(12);
                for i in 0..show {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 416 + (i as u32) * 144,
                        w: cw,
                        h: 124,
                        label: "Recall Calculation",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CalcPress(CalcKey::RecallHistory(i)),
                    });
                    next_id += 1;
                }
            }
        }
        let _ = next_id;
    *next_id_out = next_id;
}

/// Targets for Calendar app.
pub(super) fn push_calendar_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        let tz_off = ui.settings.timezone().offset_sec();
        match ui.calendar.view {
            CalView::Month | CalView::Week | CalView::Day | CalView::Agenda => {
                // View Tabs (`targets[4..=7]`, `y = 220, h = 72`, `SCREEN_MARGIN_X = 36` 4-col grid)
                let views = [
                    (mx, "Month", CalView::Month),
                    (mx + 256, "Week", CalView::Week),
                    (mx + 512, "Day", CalView::Day),
                    (mx + 768, "Agenda", CalView::Agenda),
                ];
                for &(vx, lbl, v) in views.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: vx,
                        y: 220,
                        w: 240,
                        h: 72,
                        label: lbl,
                        role: UiRole::PrimaryCard,
                        action: UiAction::SetCalView(v),
                    });
                    next_id += 1;
                }
                // Header Action Bar (`y = 312, h = 76`)
                if !matches!(ui.calendar.view, CalView::Agenda) {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 312,
                        w: 120,
                        h: 76,
                        label: "<",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalStepPeriod(-1),
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 548,
                        y: 312,
                        w: 148,
                        h: 76,
                        label: "Today",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalGoToday,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 712,
                        y: 312,
                        w: 120,
                        h: 76,
                        label: ">",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalStepPeriod(1),
                    });
                    next_id += 1;
                } else {
                    t.push(UiTarget {
                        id: next_id,
                        x: 676,
                        y: 312,
                        w: 156,
                        h: 76,
                        label: "Today",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalGoToday,
                    });
                    next_id += 1;
                }
                t.push(UiTarget {
                    id: next_id,
                    x: 848,
                    y: 312,
                    w: 196,
                    h: 76,
                    label: "+ New",
                    role: UiRole::PrimaryCard,
                    action: UiAction::CalNewEvent,
                });
                next_id += 1;

                let mut idxs = [0usize; MAX_CAL_EVENTS];
                match ui.calendar.view {
                    CalView::Month => {
                        let sel = ui.calendar.selected_date;
                        let (first_wd, dim, _) = month_grid_info(sel.year, sel.month);
                        for day in 1..=dim {
                            let cell = (first_wd as usize) + ((day - 1) as usize);
                            let row = (cell / 7) as u32;
                            let col = (cell % 7) as u32;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + col * 146,
                                y: 456 + row * 98,
                                w: 132,
                                h: 88,
                                label: "Select Date",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalSelectDate(CivilDate::new(sel.year, sel.month, day)),
                            });
                            next_id += 1;
                        }
                        let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs).min(5);
                        for i in 0..cnt {
                            let ev = ui.calendar.events[idxs[i]];
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 1136 + (i as u32) * 144,
                                w: cw,
                                h: 124,
                                label: "Open Event",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalOpenDetail(ev.id),
                            });
                            next_id += 1;
                        }
                    }
                    CalView::Week => {
                        let wk_start = ui.calendar.selected_date.week_start_sunday();
                        for col in 0..7u32 {
                            let d = wk_start.add_days(col as i32);
                            t.push(UiTarget {
                                id: next_id,
                                x: mx + col * 146,
                                y: 416,
                                w: 132,
                                h: 104,
                                label: "Select Day",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalSelectDate(d),
                            });
                            next_id += 1;
                        }
                        let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs).min(8);
                        for i in 0..cnt {
                            let ev = ui.calendar.events[idxs[i]];
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 604 + (i as u32) * 152,
                                w: cw,
                                h: 132,
                                label: "Open Event",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalOpenDetail(ev.id),
                            });
                            next_id += 1;
                        }
                    }
                    CalView::Day => {
                        let cnt = ui.calendar.events_for_date(ui.calendar.selected_date, tz_off, &mut idxs).min(8);
                        for i in 0..cnt {
                            let ev = ui.calendar.events[idxs[i]];
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 524 + (i as u32) * 156,
                                w: cw,
                                h: 136,
                                label: "Open Event",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalOpenDetail(ev.id),
                            });
                            next_id += 1;
                        }
                    }
                    CalView::Agenda => {
                        let anchor = ui.calendar.selected_date.at_local_hm_to_utc(0, 0, tz_off);
                        let cnt = ui.calendar.upcoming_events(anchor, &mut idxs).min(9);
                        for i in 0..cnt {
                            let ev = ui.calendar.events[idxs[i]];
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 416 + (i as u32) * 152,
                                w: cw,
                                h: 132,
                                label: "Open Event",
                                role: UiRole::SecondaryCard,
                                action: UiAction::CalOpenDetail(ev.id),
                            });
                            next_id += 1;
                        }
                    }
                    _ => {}
                }
            }
            CalView::Detail(eid) => {
                let btns = [
                    (mx, "Edit", UiAction::CalEditEvent(eid)),
                    (mx + 342, "Delete", UiAction::CalDeleteEvent(eid)),
                    (mx + 684, "Back", UiAction::CalEditorCancel),
                ];
                for &(bx, lbl, act) in btns.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: bx,
                        y: 816,
                        w: 324,
                        h: 104,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
            }
            CalView::Editor => {
                // Field Tabs (`targets[4..=6]`, `y = 220, h = 72`, `SCREEN_MARGIN_X = 36` 3-col grid)
                let ftabs = [
                    (mx, "Title*", CalEditorField::Title),
                    (mx + 342, "Location", CalEditorField::Location),
                    (mx + 684, "Notes", CalEditorField::Notes),
                ];
                for &(fx, lbl, fld) in ftabs.iter() {
                    t.push(UiTarget {
                        id: next_id,
                        x: fx,
                        y: 220,
                        w: 324,
                        h: 72,
                        label: lbl,
                        role: UiRole::PrimaryCard,
                        action: UiAction::CalSetEditorField(fld),
                    });
                    next_id += 1;
                }
                // Phrase Chips Row 1 (`y = 508, h = 72`, 4 chips across 36..1044)
                let row1: [&'static str; 4] = match ui.calendar.draft.active_field {
                    CalEditorField::Title => ["Team Sync", "Doctor", "Lunch", "Flight"],
                    CalEditorField::Location => ["Office", "Home", "Clinic", "Lab"],
                    CalEditorField::Notes => ["Bring ID", "Slides", "Priority", "Verify"],
                };
                let xs1 = [mx, mx + 256, mx + 512, mx + 768];
                for (i, &lbl) in row1.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: xs1[i],
                        y: 508,
                        w: 240,
                        h: 72,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorAppend(lbl),
                    });
                    next_id += 1;
                }
                // Phrase + Edit Chips Row 2 (`y = 594, h = 72`, 5 chips)
                let row2: [(&'static str, UiAction); 5] = match ui.calendar.draft.active_field {
                    CalEditorField::Title => [
                        ("Review", UiAction::CalEditorAppend("Review")),
                        ("Release", UiAction::CalEditorAppend("Release")),
                        ("Dinner", UiAction::CalEditorAppend("Dinner")),
                        ("<-", UiAction::CalEditorBackspace),
                        ("Clr", UiAction::CalEditorClearField),
                    ],
                    CalEditorField::Location => [
                        ("Room 2", UiAction::CalEditorAppend("Room 2")),
                        ("City", UiAction::CalEditorAppend("Bengaluru")),
                        ("Remote", UiAction::CalEditorAppend("Remote")),
                        ("<-", UiAction::CalEditorBackspace),
                        ("Clr", UiAction::CalEditorClearField),
                    ],
                    CalEditorField::Notes => [
                        ("Agenda", UiAction::CalEditorAppend("Agenda")),
                        ("Ready", UiAction::CalEditorAppend("Ready")),
                        ("Urgent", UiAction::CalEditorAppend("Urgent")),
                        ("<-", UiAction::CalEditorBackspace),
                        ("Clr", UiAction::CalEditorClearField),
                    ],
                };
                let xs2 = [mx, mx + 205, mx + 410, mx + 615, mx + 820];
                for (i, &(lbl, act)) in row2.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: xs2[i],
                        y: 594,
                        w: 188,
                        h: 72,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: act,
                    });
                    next_id += 1;
                }
                // Start Date/Time Adjusters (`y = 752, h = 76`, 6 chips across 36..1044)
                let steps = [
                    ("-1d", -86_400i64),
                    ("+1d", 86_400),
                    ("-1h", -3600),
                    ("+1h", 3600),
                    ("-15m", -900),
                    ("+15m", 900),
                ];
                for (i, &(lbl, delta)) in steps.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + (i as u32) * 170,
                        y: 752,
                        w: 158,
                        h: 76,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorShiftStartSec(delta),
                    });
                    next_id += 1;
                }
                // End Date/Time Adjusters (`y = 918, h = 76`, 6 chips)
                for (i, &(lbl, delta)) in steps.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + (i as u32) * 170,
                        y: 918,
                        w: 158,
                        h: 76,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorShiftEndSec(delta),
                    });
                    next_id += 1;
                }
                // Reminder Selector (`y = 1030, h = 88`)
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 1030,
                    w: cw,
                    h: 88,
                    label: "Reminder Alert",
                    role: UiRole::SecondaryCard,
                    action: UiAction::CalEditorCycleReminder,
                });
                next_id += 1;
                // Footer Cancel / Save (`y = 1200, h = 104`)
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 1200,
                    w: col_w,
                    h: 104,
                    label: "Cancel",
                    role: UiRole::ActionBtn,
                    action: UiAction::CalEditorCancel,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: col2_x,
                    y: 1200,
                    w: col_w,
                    h: 104,
                    label: "Save Event",
                    role: UiRole::ActionBtn,
                    action: UiAction::CalEditorSave,
                });
                next_id += 1;
            }
        }
        let _ = next_id;
    *next_id_out = next_id;
}


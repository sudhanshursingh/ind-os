#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    push_brightness_slider_targets, push_notif_list_targets, push_qwerty_char_rows,
    push_receipt_list_targets, push_text_keyboard_targets, KBD_ROW4_H, KBD_ROW4_Y,
};
use crate::ui::app_runtime::AppSlot;
use crate::ui::notifications::ShadeViewTab;
use crate::ui::settings_store::{SettingsCategory, SoundMode};
use crate::ui::tokens::{CONTENT_W, SCREEN_MARGIN_X};

#[inline]
fn add_tgt(
    t: &mut TargetList,
    next_id: &mut u8,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    label: &'static str,
    action: UiAction,
    role: UiRole,
) {
    let id = *next_id;
    *next_id = next_id.saturating_add(1);
    t.push(UiTarget {
        id,
        x,
        y,
        w,
        h,
        label,
        action,
        role,
    });
}

/// Decluttered Living Interface 2026 Home screen (`<= 6` interactive body elements total).
/// Adaptive Live Glance + 2x2 Quick Actions grid + bottom Search & App Library capsule.
pub(super) fn push_home_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    // 1. Single Adaptive Live Glance Card (`y = 556..896`)
    let tz_off = ui.settings.timezone().offset_sec();
    let wall_epoch = ui.today_utc_sec;
    let today = crate::ui::calendar::CivilDate::from_utc_epoch(wall_epoch, tz_off);
    let mut day_indices = [0usize; crate::ui::calendar::MAX_CAL_EVENTS];
    let day_cnt = if wall_epoch > 0 {
        ui.calendar.events_for_date(today, tz_off, &mut day_indices)
    } else {
        0
    };
    let (glance_lbl, glance_act) = if ui.music.is_playing {
        ("Now Playing", UiAction::OpenApp(AppSlot::Music))
    } else if day_cnt > 0 {
        ("Today Schedule", UiAction::OpenApp(AppSlot::Calendar))
    } else if ui.notifications.unread_visible_count() > 0 {
        ("Notifications", UiAction::OpenScreen(ShellScreen::Notifications))
    } else if ui.alarms.next_alarm(wall_epoch, wall_epoch > 0, tz_off).is_some() {
        ("Upcoming Alarm", UiAction::OpenApp(AppSlot::Clock))
    } else {
        ("Companion", UiAction::OpenCompanion)
    };
    add_tgt(
        t,
        next_id,
        SCREEN_MARGIN_X as u32,
        556,
        CONTENT_W as u32,
        340,
        glance_lbl,
        glance_act,
        UiRole::PrimaryCard,
    );

    // 2..5. Serene 2x2 Quick Actions Grid (`Phone`, `Messages`, `Camera`, `Settings`)
    let quick = [
        (36u32, 956u32, "Phone", UiAction::OpenApp(AppSlot::Phone), UiRole::PrimaryCard),
        (552u32, 956u32, "Messages", UiAction::OpenApp(AppSlot::Messages), UiRole::PrimaryCard),
        (36u32, 1188u32, "Camera", UiAction::OpenApp(AppSlot::Camera), UiRole::PrimaryCard),
        (552u32, 1188u32, "Settings", UiAction::OpenScreen(ShellScreen::Settings), UiRole::SecondaryCard),
    ];
    for (x, y, lbl, act, role) in quick {
        add_tgt(t, next_id, x, y, 492, 206, lbl, act, role);
    }

    // 6. Floating Search & App Library Capsule (`y = 1976..2128`)
    add_tgt(
        t,
        next_id,
        SCREEN_MARGIN_X as u32,
        1976,
        CONTENT_W as u32,
        152,
        "Search & All Apps",
        UiAction::OpenScreen(ShellScreen::AppLauncher),
        UiRole::PrimaryCard,
    );
}

/// Interactive targets for App Launcher (`LAUNCHER_CATALOG` stays cleanly within `y = 410..1700`).
pub(super) fn push_launcher_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    add_tgt(
        t,
        next_id,
        664,
        112,
        184,
        72,
        "Recents",
        UiAction::OpenScreen(ShellScreen::Recents),
        UiRole::ActionBtn,
    );
    add_tgt(
        t,
        next_id,
        864,
        112,
        180,
        72,
        "Controls",
        UiAction::OpenScreen(ShellScreen::QuickSettings),
        UiRole::ActionBtn,
    );

    let has_q = ui.launcher_query_len > 0;
    add_tgt(
        t,
        next_id,
        SCREEN_MARGIN_X as u32,
        244,
        if has_q { 840 } else { CONTENT_W as u32 },
        78,
        "Search apps",
        UiAction::LauncherToggleSearch,
        UiRole::SecondaryCard,
    );
    if has_q {
        add_tgt(
            t,
            next_id,
            892,
            244,
            152,
            78,
            "Clear",
            UiAction::LauncherSearchClear,
            UiRole::ActionBtn,
        );
    }

    let cats = [
        LauncherCategory::All,
        LauncherCategory::Everyday,
        LauncherCategory::System,
        LauncherCategory::Utilities,
    ];
    for (i, &c) in cats.iter().enumerate() {
        let cx = 36 + (i as u32) * 256;
        add_tgt(
            t,
            next_id,
            cx,
            336,
            240,
            64,
            c.label(),
            UiAction::LauncherSetCategory(c),
            UiRole::SecondaryCard,
        );
    }

    let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
    let cnt = filter_launcher_catalog(
        ui.launcher_category,
        ui.launcher_query_str(),
        &mut matched,
    );

    if cnt == 0 {
        add_tgt(
            t,
            next_id,
            340,
            664,
            400,
            88,
            "Show All Apps",
            UiAction::LauncherSearchClear,
            UiRole::ActionBtn,
        );
    } else {
        for (pos, &cat_idx) in matched[..cnt].iter().enumerate() {
            let col = (pos % 4) as u32;
            let row = (pos / 4) as u32;
            if row >= 5 {
                break;
            }
            let x = 36 + col * 258;
            let y = 424 + row * 234;
            let e = LAUNCHER_CATALOG[cat_idx];
            add_tgt(t, next_id, x, y, 234, 214, e.title, e.action, UiRole::PrimaryCard);
        }
    }

    if ui.launcher_search_open {
        push_qwerty_char_rows(
            t,
            next_id,
            false,
            UiAction::LauncherSearchChar,
            UiAction::LauncherSearchBackspace,
        );
        add_tgt(
            t,
            next_id,
            SCREEN_MARGIN_X as u32,
            KBD_ROW4_Y as u32,
            320,
            KBD_ROW4_H as u32,
            "Clear",
            UiAction::LauncherSearchClear,
            UiRole::SecondaryCard,
        );
        add_tgt(
            t,
            next_id,
            724,
            KBD_ROW4_Y as u32,
            320,
            KBD_ROW4_H as u32,
            "Done",
            UiAction::LauncherToggleSearch,
            UiRole::ActionBtn,
        );
    } else {
        add_tgt(
            t,
            next_id,
            36,
            1664,
            492,
            156,
            "Ind Companion",
            UiAction::OpenCompanion,
            UiRole::SecondaryCard,
        );
        add_tgt(
            t,
            next_id,
            552,
            1664,
            492,
            156,
            "Notifications",
            UiAction::OpenScreen(ShellScreen::Notifications),
            UiRole::SecondaryCard,
        );
    }
}

/// Interactive targets for Ind Companion & Local Behavior Learning (`y = 64..2332`).
pub(super) fn push_companion_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    add_tgt(
        t,
        next_id,
        780,
        112,
        264,
        72,
        "Privacy Log",
        UiAction::OpenApp(AppSlot::WhyExplorer),
        UiRole::ActionBtn,
    );

    add_tgt(
        t,
        next_id,
        SCREEN_MARGIN_X as u32,
        324,
        636,
        84,
        "Ask Companion",
        UiAction::CompanionToggleKeyboard,
        UiRole::SecondaryCard,
    );
    add_tgt(
        t,
        next_id,
        688,
        324,
        172,
        84,
        "Run",
        UiAction::CompanionSubmit,
        UiRole::ActionBtn,
    );
    add_tgt(
        t,
        next_id,
        876,
        324,
        168,
        84,
        "Clear",
        UiAction::CompanionClear,
        UiRole::SecondaryCard,
    );

    if ui.companion.follow_up_app_idx.is_some() {
        add_tgt(
            t,
            next_id,
            64,
            584,
            360,
            72,
            "Open Suggested App",
            UiAction::CompanionRunFollowUp,
            UiRole::ActionBtn,
        );
    }

    let presets = [
        (0usize, "Battery"),
        (1, "Toggle Wi-Fi"),
        (2, "Brighter"),
        (3, "5m Timer"),
        (4, "Privacy"),
        (5, "Camera"),
    ];
    for (i, &(pid, lbl)) in presets.iter().enumerate() {
        let col = (i % 3) as u32;
        let row = (i / 3) as u32;
        let px = 36 + col * 344;
        let py = 740 + row * 92;
        add_tgt(t, next_id, px, py, 320, 76, lbl, UiAction::CompanionPreset(pid), UiRole::ActionBtn);
    }

    if ui.companion.keyboard_open {
        push_text_keyboard_targets(t, next_id, ui.kbd_symbols);
    } else {
        add_tgt(
            t,
            next_id,
            720,
            964,
            296,
            72,
            "Enable Learning",
            UiAction::LearnerToggleEnable,
            UiRole::ActionBtn,
        );
        add_tgt(
            t,
            next_id,
            60,
            1064,
            452,
            72,
            "Pause Learning",
            UiAction::LearnerTogglePause,
            UiRole::ActionBtn,
        );
        add_tgt(
            t,
            next_id,
            536,
            1064,
            480,
            72,
            "Clear Learned Data",
            UiAction::LearnerClearAll,
            UiRole::ActionBtn,
        );
    }
}

/// Interactive targets for QuickSettings (`Compact` & `Expanded` Control Center + Notification/Receipt tabs).
pub(super) fn push_quick_settings_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    let tabs = [
        (ShadeViewTab::QuickControls, "Controls"),
        (ShadeViewTab::Notifications, "Notices"),
        (ShadeViewTab::ConsentReceipts, "Receipts"),
    ];
    for (i, &(tab, lbl)) in tabs.iter().enumerate() {
        let tx = 36 + (i as u32) * 344;
        add_tgt(t, next_id, tx, 200, 320, 68, lbl, UiAction::SetShadeTab(tab), UiRole::SecondaryCard);
    }

    let next_exp = !ui.shade_expanded;
    add_tgt(
        t,
        next_id,
        628,
        112,
        232,
        72,
        if ui.shade_expanded { "Compact" } else { "Expand" },
        UiAction::SetShadeExpanded(next_exp),
        UiRole::ActionBtn,
    );
    add_tgt(
        t,
        next_id,
        876,
        112,
        168,
        72,
        "Power",
        UiAction::OpenScreen(ShellScreen::PowerOptions),
        UiRole::ActionBtn,
    );

    match ui.notifications.active_tab {
        ShadeViewTab::Notifications => {
            push_notif_list_targets(ui, t, next_id, 288);
        }
        ShadeViewTab::ConsentReceipts => {
            push_receipt_list_targets(ui, t, next_id, 288);
        }
        ShadeViewTab::QuickControls if !ui.shade_expanded => {
            let tiles = [
                (0usize, "Wi-Fi", UiAction::OpenSettingsCategory(SettingsCategory::Network)),
                (1, "Bluetooth", UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth)),
                (2, "Silent", UiAction::ToggleSilentMode),
                (3, "Do Not Disturb", UiAction::ToggleDnd),
                (4, "Location", UiAction::LocationToggleMaster),
                (5, "Companion", UiAction::OpenCompanion),
            ];
            for &(idx, lbl, act) in tiles.iter() {
                let col = (idx % 3) as u32;
                let row = (idx / 3) as u32;
                add_tgt(
                    t,
                    next_id,
                    36 + col * 344,
                    288 + row * 168,
                    320,
                    148,
                    lbl,
                    act,
                    UiRole::PrimaryCard,
                );
            }

            add_tgt(
                t,
                next_id,
                36,
                628,
                320,
                84,
                "Privacy Guard",
                UiAction::ToggleAisKillSwitch,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                380,
                628,
                320,
                84,
                "Screenshot",
                UiAction::CaptureScreenshotQuick,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                724,
                628,
                320,
                84,
                "Text Size",
                UiAction::CycleTextScale,
                UiRole::ActionBtn,
            );

            push_brightness_slider_targets(t, next_id, SCREEN_MARGIN_X as u32, 796, 80);

            add_tgt(t, next_id, 60, 964, 128, 76, "Vol -", UiAction::StepVolume(-10), UiRole::ActionBtn);
            add_tgt(t, next_id, 892, 964, 128, 76, "Vol +", UiAction::StepVolume(10), UiRole::ActionBtn);

            add_tgt(
                t,
                next_id,
                36,
                1084,
                492,
                128,
                "Music Player",
                UiAction::OpenApp(AppSlot::Music),
                UiRole::PrimaryCard,
            );
            add_tgt(
                t,
                next_id,
                552,
                1084,
                236,
                128,
                "Battery",
                UiAction::OpenSettingsCategory(SettingsCategory::Battery),
                UiRole::SecondaryCard,
            );
            add_tgt(
                t,
                next_id,
                804,
                1084,
                240,
                128,
                "Theme",
                UiAction::CycleTheme,
                UiRole::ActionBtn,
            );
            add_tgt(t, next_id, 56, 1232, 136, 80, "Prev", UiAction::MusicPrev, UiRole::ActionBtn);
            add_tgt(t, next_id, 208, 1232, 148, 80, "Play", UiAction::MusicPlayPause, UiRole::ActionBtn);
            add_tgt(t, next_id, 372, 1232, 136, 80, "Next", UiAction::MusicNext, UiRole::ActionBtn);
            add_tgt(
                t,
                next_id,
                552,
                1232,
                492,
                80,
                "All Settings",
                UiAction::OpenScreen(ShellScreen::Settings),
                UiRole::SecondaryCard,
            );
        }
        ShadeViewTab::QuickControls => {
            let vib_action = if ui.haptics_hw_ready {
                UiAction::SetSoundMode(SoundMode::VibrateOnly)
            } else {
                UiAction::ShowUnavailable("Vibrate unavailable")
            };
            let vib_role = if ui.haptics_hw_ready {
                UiRole::PrimaryCard
            } else {
                UiRole::UnavailableBtn
            };
            let tiles = [
                (0usize, "Wi-Fi", UiAction::OpenSettingsCategory(SettingsCategory::Network), UiRole::PrimaryCard),
                (1, "Bluetooth", UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth), UiRole::PrimaryCard),
                (2, "Vibrate", vib_action, vib_role),
                (3, "Silent", UiAction::ToggleSilentMode, UiRole::PrimaryCard),
                (4, "Do Not Disturb", UiAction::ToggleDnd, UiRole::PrimaryCard),
                (5, "Location", UiAction::LocationToggleMaster, UiRole::PrimaryCard),
            ];
            for &(idx, lbl, act, role) in tiles.iter() {
                let col = (idx % 3) as u32;
                let row = (idx / 3) as u32;
                add_tgt(t, next_id, 36 + col * 344, 288 + row * 164, 320, 144, lbl, act, role);
            }

            push_brightness_slider_targets(t, next_id, SCREEN_MARGIN_X as u32, 684, 84);

            add_tgt(t, next_id, 60, 912, 128, 76, "Vol -", UiAction::StepVolume(-10), UiRole::ActionBtn);
            add_tgt(t, next_id, 892, 912, 128, 76, "Vol +", UiAction::StepVolume(10), UiRole::ActionBtn);
            add_tgt(
                t,
                next_id,
                56,
                1004,
                296,
                68,
                "Sound",
                UiAction::SetSoundMode(SoundMode::Sound),
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                372,
                1004,
                296,
                68,
                "Silent",
                UiAction::SetSoundMode(SoundMode::Silent),
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                688,
                1004,
                336,
                68,
                "Test Chime",
                UiAction::TestAudioChime,
                UiRole::ActionBtn,
            );

            add_tgt(
                t,
                next_id,
                36,
                1140,
                320,
                84,
                "Reduce Motion",
                UiAction::ToggleReducedMotion,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                380,
                1140,
                320,
                84,
                "Text Size",
                UiAction::CycleTextScale,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                724,
                1140,
                320,
                84,
                "High Contrast",
                UiAction::ToggleHighContrast,
                UiRole::ActionBtn,
            );

            add_tgt(
                t,
                next_id,
                36,
                1264,
                320,
                88,
                "Privacy Guard",
                UiAction::ToggleAisKillSwitch,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                380,
                1264,
                320,
                88,
                "Screenshot",
                UiAction::CaptureScreenshotQuick,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                724,
                1264,
                320,
                88,
                "Companion",
                UiAction::OpenCompanion,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                36,
                1376,
                320,
                88,
                "Battery",
                UiAction::OpenSettingsCategory(SettingsCategory::Battery),
                UiRole::SecondaryCard,
            );
            add_tgt(
                t,
                next_id,
                380,
                1376,
                320,
                88,
                "All Settings",
                UiAction::OpenScreen(ShellScreen::Settings),
                UiRole::SecondaryCard,
            );
            add_tgt(
                t,
                next_id,
                724,
                1376,
                320,
                88,
                "Theme",
                UiAction::CycleTheme,
                UiRole::ActionBtn,
            );
            add_tgt(
                t,
                next_id,
                36,
                1484,
                492,
                84,
                "Notifications",
                UiAction::SetShadeTab(ShadeViewTab::Notifications),
                UiRole::SecondaryCard,
            );
            add_tgt(
                t,
                next_id,
                552,
                1484,
                492,
                84,
                "Collapse Shade",
                UiAction::SetShadeExpanded(false),
                UiRole::SecondaryCard,
            );
        }
    }
}

/// Interactive targets for standalone Notifications screen.
pub(super) fn push_notifications_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    add_tgt(
        t,
        next_id,
        740,
        112,
        304,
        72,
        "Control Center",
        UiAction::OpenScreen(ShellScreen::QuickSettings),
        UiRole::ActionBtn,
    );
    add_tgt(
        t,
        next_id,
        SCREEN_MARGIN_X as u32,
        204,
        492,
        68,
        if ui.notifications.dnd_enabled { "DND On" } else { "Do Not Disturb" },
        UiAction::ToggleDnd,
        UiRole::ActionBtn,
    );
    add_tgt(
        t,
        next_id,
        552,
        204,
        492,
        68,
        "Privacy Receipts",
        UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts),
        UiRole::SecondaryCard,
    );
    push_notif_list_targets(ui, t, next_id, 292);
}

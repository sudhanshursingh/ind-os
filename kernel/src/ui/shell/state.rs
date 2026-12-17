//! Stateful shell controller (`IndosShellState`) and persistence/security baseline hooks.

use super::types::*;
use crate::ui::a11y::{MagnifierViewport, SwitchScannerState};
use crate::ui::app_runtime::{AppRuntimeEngine, APP_ALL_CAPS};
use crate::ui::audio_service::{AudioClientKind, AudioServiceState, RingtoneId};
use crate::ui::battery::{BatteryAlertLevel, BatteryStatusSnapshot};
use crate::ui::calculator::CalculatorState;
use crate::ui::calendar::{CalView, CalendarState, MAX_CAL_EVENTS};
use crate::ui::clock::{ClockAppState, WallClockSource};
use crate::ui::contacts::{ContactsState, ContactsView};
use crate::ui::connectivity::{BtConfigState, WifiConfigState, WifiView};
use crate::ui::notifications::{
    AisSafetyMode, NotificationManager, NotifPriority, CAP_NOTIFY_POST,
};
use crate::ui::security::UiSecurityHooks;
use crate::ui::settings_store::{
    AudioStreamKind, ConsentScope, SettingsCategory, ShellReticleMode, SystemSettingsStore,
    STORE_ALL_CAPS,
};
use crate::ui::tokens::{LocaleId, TextScale, ThemeId, HANOIP_HEIGHT, HANOIP_WIDTH};

pub struct IndosShellState {
    pub screen: ShellScreen,
    pub prev_screen: ShellScreen,
    pub nav_stack: [ShellScreen; NAV_STACK_DEPTH],
    pub nav_depth: usize,
    pub settings: SystemSettingsStore,
    pub settings_category: SettingsCategory,
    pub notifications: NotificationManager,
    pub runtime: AppRuntimeEngine,
    pub a11y_scanner: SwitchScannerState,
    pub clock_sec: u32,
    pub display_pattern: u8,
    pub pointer_x: u32,
    pub pointer_y: u32,
    pub pointer_down: bool,
    pub down_start_x: u32,
    pub down_start_y: u32,
    pub pointer_real_finger: bool,
    pub pointer_k58: bool,
    pub captured_target_idx: Option<usize>,
    pub focus_idx: usize,
    pub status_banner: &'static str,
    pub action_ticks: u32,
    pub transition_frames: u8,
    pub trace_pts: [TraceSample; TOUCH_TRACE_CAP],
    pub trace_count: usize,
    pub stroke_count: u32,
    pub sample_count: u32,
    pub active_stroke_open: bool,
    pub dirty_rect: Option<DirtyRect>,
    pub full_dirty: bool,
    pub security_hooks: UiSecurityHooks,
    pub last_audit_seq: Option<u64>,
    pub security_baseline_synced: bool,
    pub clock_app: ClockAppState,
    pub manual_epoch_override: Option<(i64, u64)>,
    pub last_mono_ms: u64,
    pub last_hw_epoch_sec: i64,
    pub last_hw_valid: bool,
    pub calculator: CalculatorState,
    pub calendar: CalendarState,
    pub contacts: ContactsState,
    pub wifi: WifiConfigState,
    pub wifi_hw_ready: bool,
    pub wifi_hw_initializing: bool,
    pub bluetooth: BtConfigState,
    pub bt_hw_ready: bool,
    pub bt_hw_initializing: bool,
    pub audio_hw_ready: bool,
    pub haptics_hw_ready: bool,
    pub kbd_symbols: bool,
    pub today_utc_sec: i64,
    pub today_valid: bool,
    pub persisted_boot_count: u64,
    pub persist_dirty_flags: u16,
    pub persist_save_seq: u32,
    pub launcher_category: LauncherCategory,
    pub launcher_search_open: bool,
    pub launcher_query: [u8; LAUNCHER_QUERY_CAP],
    pub launcher_query_len: usize,
    pub active_gesture: ActiveGestureKind,
    pub gesture_down_ms: u64,
    pub gesture_hold_start_ms: Option<u64>,
    pub gesture_hold_anchor_x: u32,
    pub gesture_hold_anchor_y: u32,
    pub gesture_committed: bool,
    pub shade_expanded: bool,
    pub diag_ufs_page: bool,
    pub pending_power_action: Option<bool>,
    pub locked: bool,
    pub pre_lock_screen: ShellScreen,
    pub active_modal: Option<ConfirmModalKind>,
    pub power_handoff_requested: Option<bool>,
    pub power_handoff_count: u32,
    pub security_sync_failures: u32,
    pub security_next_retry_mono_ms: u64,
    pub security_baseline_enforced: bool,
    pub pending_wifi_hw_scan: bool,
    pub pending_bt_hw_scan: bool,
    pub pending_wifi_hw_toggle: Option<bool>,
    pub pending_bt_hw_toggle: Option<bool>,
    pub pending_wifi_hw_connect: Option<u32>,
    pub pending_bt_hw_connect: Option<u32>,
    pub pending_wifi_hw_disconnect: bool,
    pub pending_bt_hw_disconnect: bool,
    pub pending_bt_discoverable_sync: Option<bool>,
    pub pending_bt_refresh_files: bool,
    pub pending_bt_send_file: Option<([u8; 24], u8, u64)>,
    pub pending_bt_rx_decision: Option<bool>,
    pub pending_bt_transfer_cancel: bool,
    pub pending_haptic_pulse: bool,
    pub audio_svc: AudioServiceState,
    pub pending_audio_policy_sync: bool,
    pub pending_audio_test_chime: bool,
    pub battery: BatteryStatusSnapshot,
    pub alarms: crate::ui::alarm::AlarmSchedulerState,
    pub screenshots: crate::ui::screenshot::ScreenshotState,
    pub location: crate::ui::location::LocationState,
    pub music: crate::ui::music::MusicPlayerState,
    pub phone: crate::ui::phone::PhoneAppState,
    pub messages: crate::ui::messages::MessagesAppState,
    pub store: crate::ui::store::IndStoreState,
    pub camera: crate::ui::camera::CameraState,
    pub pending_battery_refresh: bool,
    pub pending_refresh_rate_sync: bool,
    pub pending_location_probe: bool,
    pub pending_music_scan: bool,
    pub pending_phone_dial: bool,
    pub pending_phone_end: bool,
    pub pending_msg_send: bool,
    pub pending_store_install: Option<(usize, u16)>,
    pub pending_store_uninstall: Option<usize>,
    pub pending_store_tamper_test: bool,
    pub pending_camera_probe: bool,
    pub pending_camera_capture: bool,
    pub pending_camera_diag_capture: bool,
    pub pending_camera_delete_name: Option<([u8; 24], u8)>,
    pub last_batt_alert_notified: BatteryAlertLevel,
    pub pending_alarm_ring: Option<(u32, RingtoneId)>,
    pub pending_alarm_stop: bool,
    pub pending_screenshot_capture: bool,
    pub pending_screenshot_delete_name: Option<([u8; 24], u8)>,
    pub motion: crate::ui::motion::MotionState,
    pub learner: crate::ui::companion::BehaviorLearnerState,
    pub companion: crate::ui::companion::CompanionState,
    pub calc_mem_val: f64,
    pub calc_has_mem: bool,
    pub calc_copied_until_ms: u64,
    pub store_category: crate::ui::store::StoreCategory,
    pub store_search_query: [u8; 24],
    pub store_search_len: usize,
    pub store_search_open: bool,
    pub store_security_expanded: bool,
    pub store_detail_return_tab: crate::ui::store::StoreTab,
    pub drag_prev_x: u32,
    pub drag_prev_y: u32,
    pub drag_prev_ms: u64,
    pub drag_vel_x: i32,
    pub drag_vel_y: i32,
    pub settings_scroll_y: i32,
    pub screen_scroll_y: i32,
    pub drag_scroll_start_y: i32,
    pub scroll_vel_y_q8: i32,
    pub scroll_last_tick_ms: u64,
    pub drag_scrolling: bool,
    pub touch_debug_overlay: bool,
    pub touch_dbg_hits: u32,
    pub touch_dbg_total: u32,
    pub touch_dbg_deadband_rejects: u32,
    pub touch_dbg_last_x: u32,
    pub touch_dbg_last_y: u32,
    pub touch_dbg_last_hit: bool,
}

impl IndosShellState {
    pub const fn new() -> Self {
        Self::with_security_hooks(UiSecurityHooks::noop())
    }

    pub const fn with_security_hooks_locked(security_hooks: UiSecurityHooks) -> Self {
        let mut s = Self::with_security_hooks(security_hooks);
        s.locked = true;
        s.screen = ShellScreen::LockScreen;
        s.prev_screen = ShellScreen::Home;
        s.pre_lock_screen = ShellScreen::Home;
        s.status_banner = "Device locked";
        s
    }

    pub const fn with_security_hooks(security_hooks: UiSecurityHooks) -> Self {
        Self {
            screen: ShellScreen::Home,
            prev_screen: ShellScreen::Home,
            nav_stack: [ShellScreen::Home; NAV_STACK_DEPTH],
            nav_depth: 0,
            settings: SystemSettingsStore::new(),
            settings_category: SettingsCategory::Root,
            notifications: NotificationManager::new(),
            runtime: AppRuntimeEngine::new(),
            a11y_scanner: SwitchScannerState::new(),
            clock_sec: 0,
            display_pattern: 0,
            pointer_x: (HANOIP_WIDTH as u32) / 2,
            pointer_y: (HANOIP_HEIGHT as u32) / 2,
            pointer_down: false,
            down_start_x: 0,
            down_start_y: 0,
            pointer_real_finger: false,
            pointer_k58: false,
            captured_target_idx: None,
            focus_idx: 0,
            status_banner: "Welcome to Ind OS",
            action_ticks: 0,
            transition_frames: 0,
            trace_pts: [TraceSample {
                x: 0,
                y: 0,
                connected: false,
                is_real_finger: false,
            }; TOUCH_TRACE_CAP],
            trace_count: 0,
            stroke_count: 0,
            sample_count: 0,
            active_stroke_open: false,
            dirty_rect: None,
            full_dirty: true,
            security_hooks,
            last_audit_seq: None,
            security_baseline_synced: false,
            clock_app: ClockAppState::new(),
            manual_epoch_override: None,
            last_mono_ms: 0,
            last_hw_epoch_sec: 0,
            last_hw_valid: false,
            calculator: CalculatorState::new(),
            calendar: CalendarState::new(),
            contacts: ContactsState::new(),
            wifi: WifiConfigState::new(),
            wifi_hw_ready: false,
            wifi_hw_initializing: false,
            bluetooth: BtConfigState::new(),
            bt_hw_ready: false,
            bt_hw_initializing: false,
            audio_hw_ready: false,
            haptics_hw_ready: false,
            kbd_symbols: false,
            today_utc_sec: 0,
            today_valid: false,
            persisted_boot_count: 0,
            persist_dirty_flags: 0,
            persist_save_seq: 0,
            launcher_category: LauncherCategory::All,
            launcher_search_open: false,
            launcher_query: [0u8; LAUNCHER_QUERY_CAP],
            launcher_query_len: 0,
            active_gesture: ActiveGestureKind::None,
            gesture_down_ms: 0,
            gesture_hold_start_ms: None,
            gesture_hold_anchor_x: 0,
            gesture_hold_anchor_y: 0,
            gesture_committed: false,
            shade_expanded: false,
            diag_ufs_page: false,
            pending_power_action: None,
            locked: false,
            pre_lock_screen: ShellScreen::Home,
            active_modal: None,
            power_handoff_requested: None,
            power_handoff_count: 0,
            security_sync_failures: 0,
            security_next_retry_mono_ms: 0,
            security_baseline_enforced: false,
            pending_wifi_hw_scan: false,
            pending_bt_hw_scan: false,
            pending_wifi_hw_toggle: None,
            pending_bt_hw_toggle: None,
            pending_wifi_hw_connect: None,
            pending_bt_hw_connect: None,
            pending_wifi_hw_disconnect: false,
            pending_bt_hw_disconnect: false,
            pending_bt_discoverable_sync: None,
            pending_bt_refresh_files: false,
            pending_bt_send_file: None,
            pending_bt_rx_decision: None,
            pending_bt_transfer_cancel: false,
            pending_haptic_pulse: false,
            audio_svc: AudioServiceState::new(),
            pending_audio_policy_sync: false,
            pending_audio_test_chime: false,
            battery: BatteryStatusSnapshot::unavailable(),
            alarms: crate::ui::alarm::AlarmSchedulerState::new(),
            screenshots: crate::ui::screenshot::ScreenshotState::new(),
            location: crate::ui::location::LocationState::new(),
            music: crate::ui::music::MusicPlayerState::new(),
            phone: crate::ui::phone::PhoneAppState::new(),
            messages: crate::ui::messages::MessagesAppState::new(),
            store: crate::ui::store::IndStoreState::new(),
            camera: crate::ui::camera::CameraState::new(),
            pending_battery_refresh: false,
            pending_refresh_rate_sync: false,
            pending_location_probe: false,
            pending_music_scan: false,
            pending_phone_dial: false,
            pending_phone_end: false,
            pending_msg_send: false,
            pending_store_install: None,
            pending_store_uninstall: None,
            pending_store_tamper_test: false,
            pending_camera_probe: false,
            pending_camera_capture: false,
            pending_camera_diag_capture: false,
            pending_camera_delete_name: None,
            last_batt_alert_notified: BatteryAlertLevel::Normal,
            pending_alarm_ring: None,
            pending_alarm_stop: false,
            pending_screenshot_capture: false,
            pending_screenshot_delete_name: None,
            motion: crate::ui::motion::MotionState::new(),
            learner: crate::ui::companion::BehaviorLearnerState::new(),
            companion: crate::ui::companion::CompanionState::new(),
            calc_mem_val: 0.0,
            calc_has_mem: false,
            calc_copied_until_ms: 0,
            store_category: crate::ui::store::StoreCategory::All,
            store_search_query: [0u8; 24],
            store_search_len: 0,
            store_search_open: false,
            store_security_expanded: false,
            store_detail_return_tab: crate::ui::store::StoreTab::Catalog,
            drag_prev_x: 0,
            drag_prev_y: 0,
            drag_prev_ms: 0,
            drag_vel_x: 0,
            drag_vel_y: 0,
            settings_scroll_y: 0,
            screen_scroll_y: 0,
            drag_scroll_start_y: 0,
            scroll_vel_y_q8: 0,
            scroll_last_tick_ms: 0,
            drag_scrolling: false,
            touch_debug_overlay: false,
            touch_dbg_hits: 0,
            touch_dbg_total: 0,
            touch_dbg_deadband_rejects: 0,
            touch_dbg_last_x: 0,
            touch_dbg_last_y: 0,
            touch_dbg_last_hit: false,
        }
    }

    pub const fn new_locked() -> Self {
        let mut s = Self::new();
        s.locked = true;
        s.screen = ShellScreen::LockScreen;
        s.prev_screen = ShellScreen::Home;
        s.pre_lock_screen = ShellScreen::Home;
        s.status_banner = "Device locked";
        s
    }

    pub fn lock_device(&mut self) {
        self.reset_active_gesture();
        self.active_modal = None;
        if self.power_handoff_requested.is_none() {
            self.pending_power_action = None;
        }
        if !self.locked {
            self.pre_lock_screen = if matches!(self.screen, ShellScreen::LockScreen | ShellScreen::PowerOptions) {
                ShellScreen::Home
            } else {
                self.screen
            };
        }
        self.locked = true;
        self.prev_screen = self.screen;
        self.screen = ShellScreen::LockScreen;
        self.motion.on_lock_transition(self.last_mono_ms, self.settings.reduced_motion());
        self.runtime.move_foreground_to_background();
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.status_banner = "Device locked";
        self.full_dirty = true;
    }

    pub fn unlock_device(&mut self) {
        self.reset_active_gesture();
        self.active_modal = None;
        self.locked = false;
        self.screen = if matches!(self.pre_lock_screen, ShellScreen::LockScreen | ShellScreen::PowerOptions) {
            ShellScreen::Home
        } else {
            self.pre_lock_screen
        };
        self.sync_runtime_screen();
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        self.motion.on_lock_transition(self.last_mono_ms, self.settings.reduced_motion());
        self.status_banner = "Unlocked";
        self.full_dirty = true;
    }

    pub fn open_confirm_modal(&mut self, kind: ConfirmModalKind) {
        self.reset_active_gesture();
        self.active_modal = Some(kind);
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.status_banner = kind.badge();
        self.full_dirty = true;
    }

    pub fn dismiss_confirm_modal(&mut self) {
        self.active_modal = None;
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.status_banner = "Cancelled";
        self.full_dirty = true;
    }

    pub fn launcher_query_str(&self) -> &str {
        core::str::from_utf8(&self.launcher_query[..self.launcher_query_len]).unwrap_or("")
    }

    pub fn launcher_push_char(&mut self, ch: u8) {
        if self.launcher_query_len < LAUNCHER_QUERY_CAP {
            self.launcher_query[self.launcher_query_len] = ch.to_ascii_lowercase();
            self.launcher_query_len += 1;
        }
    }

    pub fn launcher_pop_char(&mut self) {
        if self.launcher_query_len > 0 {
            self.launcher_query_len -= 1;
            self.launcher_query[self.launcher_query_len] = 0;
        }
    }

    pub fn launcher_clear_search(&mut self) {
        self.launcher_query = [0u8; LAUNCHER_QUERY_CAP];
        self.launcher_query_len = 0;
    }

    pub fn resolve_wall_time(&self, snap: &SystemSnapshot) -> (i64, u32, WallClockSource) {
        if let Some((base_utc, base_mono_ms)) = self.manual_epoch_override {
            let delta_ms = snap.monotonic_ms.saturating_sub(base_mono_ms);
            let sec = base_utc.saturating_add((delta_ms / 1000) as i64);
            let sub = (delta_ms % 1000) as u32;
            (sec, sub, WallClockSource::UserConfigured)
        } else {
            (snap.wall_epoch_sec, snap.wall_subsec_ms, snap.wall_source)
        }
    }

    pub fn sync_time_tick(&mut self, snap: &SystemSnapshot) {
        let sec_changed = snap.uptime_sec != self.clock_sec;
        self.clock_sec = snap.uptime_sec;
        self.last_mono_ms = snap.monotonic_ms;
        if sec_changed {
            if self.music.is_playing {
                self.music.tick_1s();
                self.full_dirty = true;
            }
            if self.phone.in_call {
                self.phone.call_elapsed_sec = self.phone.call_elapsed_sec.saturating_add(1);
                self.full_dirty = true;
            }
            if self.camera.is_recording {
                self.camera.tick_1s();
                self.full_dirty = true;
            }
        }
        self.last_hw_epoch_sec = snap.wall_epoch_sec;
        self.last_hw_valid = snap.wall_source.is_valid_wall_clock();
        self.wifi_hw_ready = snap.wifi_driver_ready;
        self.wifi_hw_initializing = snap.wifi_hw_initializing && !snap.wifi_driver_ready;
        self.wifi.tick(
            snap.wifi_driver_ready || self.wifi_hw_initializing,
            snap.monotonic_ms,
        );
        self.bt_hw_ready = snap.bt_driver_ready;
        self.bt_hw_initializing = snap.bt_hw_initializing && !snap.bt_driver_ready;
        self.bluetooth.tick(
            snap.bt_driver_ready || self.bt_hw_initializing,
            snap.monotonic_ms,
        );
        self.audio_hw_ready = snap.audio_driver_ready;
        self.haptics_hw_ready = snap.haptics_driver_ready;
        self.audio_svc.update_hardware_probe(
            snap.aw882xx_chip_id,
            None,
            snap.wired_headset_present,
            self.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
            snap.audio_dtb_present,
            snap.audio_driver_ready,
        );
        self.audio_svc.sync_policy(
            self.settings.sound_mode(),
            self.settings.stream_volume(AudioStreamKind::Media),
            self.settings.stream_volume(AudioStreamKind::Ring),
            self.settings.stream_volume(AudioStreamKind::Alarm),
            self.settings.audio_route(),
        );
        let _ = self.audio_svc.tick(snap.monotonic_ms);
        let (wall_epoch, _, wall_src) = self.resolve_wall_time(snap);
        let wall_valid = wall_src.is_valid_wall_clock();
        self.today_utc_sec = wall_epoch;
        self.today_valid = wall_valid;
        self.calendar.sync_initial_today(
            wall_epoch,
            wall_valid,
            self.settings.timezone().offset_sec(),
        );
        let mut due_ids = [0u32; MAX_CAL_EVENTS];
        let due_cnt = self
            .calendar
            .poll_due_reminders(wall_epoch, wall_valid, &mut due_ids);
        for &eid in &due_ids[..due_cnt] {
            if let Some(ev) = self.calendar.find_by_id(eid) {
                let mut tbuf = [0u8; 40];
                let mut r_pos = 0usize;
                for &b in ev.title_str().as_bytes() {
                    if r_pos < tbuf.len() {
                        tbuf[r_pos] = b;
                        r_pos += 1;
                    }
                }
                let body = core::str::from_utf8(&tbuf[..r_pos]).unwrap_or("Upcoming event");
                let _ = self.notifications.post(
                    CAP_NOTIFY_POST,
                    "indos.calendar",
                    "Calendar",
                    NotifPriority::High,
                    snap.uptime_sec,
                    "Calendar Reminder",
                    body,
                    None,
                );
                self.status_banner = "Calendar reminder";
                self.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                self.full_dirty = true;
            }
        }
        if self.clock_app.timer.tick(snap.monotonic_ms) {
            let _ = self.notifications.post(
                CAP_NOTIFY_POST,
                "indos.clock",
                "Clock",
                NotifPriority::High,
                snap.uptime_sec,
                "Timer Finished",
                "Countdown timer reached 00:00",
                None,
            );
            self.status_banner = "Timer expired";
            self.full_dirty = true;
        }
        self.battery = snap.battery;
        if snap.battery.telemetry_valid {
            match snap.battery.alert_level {
                BatteryAlertLevel::Critical
                    if self.last_batt_alert_notified != BatteryAlertLevel::Critical =>
                {
                    self.last_batt_alert_notified = BatteryAlertLevel::Critical;
                    let _ = self.notifications.post(
                        CAP_NOTIFY_POST,
                        "indos.battery",
                        "Battery",
                        NotifPriority::Critical,
                        snap.uptime_sec,
                        "Critical Battery (<=5%)",
                        "Connect charger immediately",
                        None,
                    );
                    self.full_dirty = true;
                }
                BatteryAlertLevel::Low
                    if self.last_batt_alert_notified == BatteryAlertLevel::Normal =>
                {
                    self.last_batt_alert_notified = BatteryAlertLevel::Low;
                    let _ = self.notifications.post(
                        CAP_NOTIFY_POST,
                        "indos.battery",
                        "Battery",
                        NotifPriority::High,
                        snap.uptime_sec,
                        "Low Battery (<=15%)",
                        "Connect USB/AC charger soon",
                        None,
                    );
                    self.full_dirty = true;
                }
                BatteryAlertLevel::Normal => {
                    if snap.battery.charging_state.is_charging()
                        || snap.battery.soc_pct.is_some_and(|p| p >= 20)
                    {
                        self.last_batt_alert_notified = BatteryAlertLevel::Normal;
                    }
                }
                _ => {}
            }
        }
        self.alarms.wake_cap = snap.alarm_wake_cap;
        self.alarms.pm6150_alarm_ctl_raw = snap.pm6150_alarm_ctl_raw;
        if let Some(ev) = self.alarms.tick(
            wall_epoch,
            wall_valid,
            self.settings.timezone().offset_sec(),
        ) {
            let _ = self.audio_svc.request_playback(
                AudioClientKind::ClockAlarm,
                AudioStreamKind::Alarm,
                Some(ev.ringtone),
                snap.monotonic_ms,
                30_000,
            );
            self.pending_alarm_ring = Some((ev.id, ev.ringtone));
            if self.haptics_hw_ready {
                self.pending_haptic_pulse = true;
            }
            let mut abuf = [0u8; 32];
            let mut n = 0usize;
            for &b in ev.label_str().as_bytes() {
                if n < abuf.len() {
                    abuf[n] = b;
                    n += 1;
                }
            }
            let title = if ev.is_snooze { "Snoozed Alarm" } else { "Alarm Ringing" };
            let body = core::str::from_utf8(&abuf[..n]).unwrap_or("Scheduled Alarm");
            let _ = self.notifications.post(
                CAP_NOTIFY_POST,
                "indos.clock",
                "Clock Alarm",
                NotifPriority::Critical,
                snap.uptime_sec,
                title,
                body,
                None,
            );
            self.status_banner = "ALARM RINGING - Snooze or Dismiss";
            self.full_dirty = true;
        }
    }

    pub fn bind_security_hooks(&mut self, hooks: UiSecurityHooks) {
        self.security_hooks = hooks;
        self.security_baseline_synced = false;
        self.security_baseline_enforced = false;
        self.security_sync_failures = 0;
        self.security_next_retry_mono_ms = 0;
    }

    pub fn reset_security_sync_backoff(&mut self) {
        self.security_sync_failures = 0;
        self.security_next_retry_mono_ms = 0;
    }

    pub fn sync_security_baseline(&mut self) {
        if self.security_baseline_synced {
            return;
        }
        if self.security_sync_failures >= 3 && self.last_mono_ms < self.security_next_retry_mono_ms {
            self.security_baseline_enforced = false;
            self.notifications.ais_mode = AisSafetyMode::Killed;
            self.status_banner = "Security broker busy (backoff active)";
            return;
        }
        let res = (self.security_hooks.sync_baseline)(
            self.settings.is_consent_granted(ConsentScope::TouchInput),
            self.settings.is_consent_granted(ConsentScope::DisplayOverlay),
            self.settings.is_consent_granted(ConsentScope::AisAdvisory),
            self.settings.is_consent_granted(ConsentScope::DevDiagnostics),
            self.notifications.ais_mode,
            self.clock_sec,
        );
        if res.broker_active && !res.applied {
            self.security_baseline_synced = false;
            self.security_baseline_enforced = false;
            self.security_sync_failures = self.security_sync_failures.saturating_add(1);
            if self.security_sync_failures >= 3 {
                let shift = (self.security_sync_failures - 3).min(5);
                let delay_ms = 1_000u64 << shift;
                self.security_next_retry_mono_ms = self.last_mono_ms.saturating_add(delay_ms);
                self.notifications.ais_mode = AisSafetyMode::Killed;
                self.status_banner = if res.status_message.is_empty() {
                    "Security broker unavailable: fail-closed backoff"
                } else {
                    res.status_message
                };
            }
            return;
        }
        // Reconcile local AIS/Privacy state to authoritative kernel spine view (`HIGH-03`)
        if res.broker_active {
            let consent_ok = self
                .settings
                .set_consent(
                    STORE_ALL_CAPS,
                    ConsentScope::AisAdvisory,
                    res.effective_ais_advisory,
                    self.clock_sec,
                )
                .is_ok();
            if !consent_ok {
                self.notifications.ais_mode = AisSafetyMode::Killed;
                self.security_baseline_synced = false;
                self.security_baseline_enforced = false;
                self.status_banner = "Security store error: AIS locked down";
                self.full_dirty = true;
                return;
            }
            self.notifications.ais_mode = res.effective_ais_mode;
            self.security_baseline_enforced = res.applied && res.policy_enforced;
        } else {
            self.security_baseline_enforced = true;
        }
        self.security_sync_failures = 0;
        self.security_next_retry_mono_ms = 0;
        self.security_baseline_synced = true;
        if res.audit_seq.is_some() {
            self.last_audit_seq = res.audit_seq;
        }
    }

    pub fn audit_log_len(&self) -> usize {
        (self.security_hooks.query_audit_count)()
    }

    /// Evaluates whether `scope` is currently permitted by BOTH local consent store AND kernel security spine (`HIGH-02`).
    pub fn is_scope_enforced(&self, scope: ConsentScope) -> bool {
        if !self.settings.is_consent_granted(scope) {
            return false;
        }
        if scope == ConsentScope::AisAdvisory && self.notifications.ais_mode == AisSafetyMode::Killed {
            return false;
        }
        (self.security_hooks.check_scope_permitted)(scope, self.clock_sec)
    }

    /// Evaluates whether an AIS advisory (`requires_execution_call=false`) or autonomous execution (`true`) is permitted (`HIGH-02`, `HIGH-03`).
    pub fn is_ais_action_permitted(&self, requires_execution_call: bool) -> bool {
        if !self.settings.is_consent_granted(ConsentScope::AisAdvisory) {
            return false;
        }
        let local_ok = match self.notifications.ais_mode {
            AisSafetyMode::Active => true,
            AisSafetyMode::Restricted => !requires_execution_call,
            AisSafetyMode::Killed => false,
        };
        if !local_ok {
            return false;
        }
        (self.security_hooks.check_ais_permitted)(requires_execution_call, self.clock_sec)
    }

    #[inline]
    pub const fn theme(&self) -> ThemeId {
        self.settings.theme()
    }

    #[inline]
    pub const fn text_scale(&self) -> TextScale {
        self.settings.text_scale()
    }

    #[inline]
    pub const fn locale(&self) -> LocaleId {
        self.settings.locale()
    }

    #[inline]
    pub const fn reticle_mode(&self) -> ShellReticleMode {
        self.settings.reticle_mode()
    }

    #[inline]
    pub const fn reduced_motion(&self) -> bool {
        self.settings.reduced_motion()
    }

    pub fn magnifier_viewport(&self) -> MagnifierViewport {
        let eff_zoom = if self.settings.magnifier_percent() > 100
            && self.is_scope_enforced(ConsentScope::DisplayOverlay)
        {
            self.settings.magnifier_percent()
        } else {
            100
        };
        MagnifierViewport::from_focus(
            eff_zoom,
            self.a11y_scanner.pan_focus_x,
            self.a11y_scanner.pan_focus_y,
        )
    }

    pub fn sync_runtime_screen(&mut self) {
        if let Some(slot) = screen_to_app_slot(self.screen) {
            let _ = self.runtime.focus_app(APP_ALL_CAPS, slot, self.clock_sec);
        } else {
            self.runtime.move_foreground_to_background();
        }
    }

    pub fn mark_region_dirty(&mut self, r: DirtyRect) {
        self.dirty_rect = Some(match self.dirty_rect {
            Some(prev) => prev.union(r),
            None => r,
        });
    }

    pub fn reset_active_gesture(&mut self) {
        self.active_gesture = ActiveGestureKind::None;
        self.gesture_hold_start_ms = None;
        self.gesture_committed = false;
    }

    pub fn navigate_to(&mut self, next: ShellScreen) {
        self.reset_active_gesture();
        self.active_modal = None;
        if self.locked && !matches!(next, ShellScreen::LockScreen | ShellScreen::PowerOptions) {
            self.screen = ShellScreen::LockScreen;
            self.status_banner = "Unlock device first";
            self.full_dirty = true;
            return;
        }
        if next == ShellScreen::PowerOptions && self.power_handoff_requested.is_none() {
            // Opening PowerOptions cleanly must never enqueue a destructive hardware power call.
            self.pending_power_action = None;
        }
        if self.screen == next {
            return;
        }
        if next == ShellScreen::Settings {
            self.settings_category = SettingsCategory::Root;
        }
        if next == ShellScreen::QuickSettings {
            self.shade_expanded = false;
        }
        self.launcher_search_open = next == ShellScreen::AppLauncher;
        if self.nav_depth < NAV_STACK_DEPTH {
            self.nav_stack[self.nav_depth] = self.screen;
            self.nav_depth += 1;
        } else {
            for i in 0..NAV_STACK_DEPTH - 1 {
                self.nav_stack[i] = self.nav_stack[i + 1];
            }
            self.nav_stack[NAV_STACK_DEPTH - 1] = self.screen;
        }
        self.prev_screen = self.screen;
        self.screen = next;
        let hour = self.current_local_hour();
        if let Some(learn_idx) = Self::screen_to_learn_idx(next) {
            self.learner.record_app_open(learn_idx, hour);
        }
        self.motion.on_screen_push(self.last_mono_ms, self.settings.reduced_motion());
        self.sync_runtime_screen();
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        self.full_dirty = true;
    }

    /// Maximum vertical scroll extent in logical pixels for the active screen/view (`0` if unscrollable).
    pub const fn max_scroll_y(&self) -> i32 {
        if self.locked || self.active_modal.is_some() {
            return 0;
        }
        match self.screen {
            ShellScreen::Settings => {
                if matches!(self.wifi.view, crate::ui::connectivity::WifiView::AddProfile) {
                    0
                } else {
                    match self.settings_category {
                        SettingsCategory::Root => 320,
                        _ => 0,
                    }
                }
            }
            ShellScreen::HardwareDiagnostics => 0,
            ShellScreen::AppLauncher => 0,
            ShellScreen::StoreApp => {
                if !self.store_search_open
                    && matches!(
                        self.store.tab,
                        crate::ui::store::StoreTab::Catalog | crate::ui::store::StoreTab::Installed
                    )
                {
                    400
                } else {
                    0
                }
            }
            ShellScreen::MessagesApp
            | ShellScreen::ContactsApp
            | ShellScreen::WhyExplorer
            | ShellScreen::AboutDevice => 0,
            _ => 0,
        }
    }

    /// Active clamped vertical scroll offset (`px`) for the current screen.
    pub fn current_scroll_y(&self) -> i32 {
        let max_y = self.max_scroll_y();
        if max_y <= 0 {
            return 0;
        }
        let raw = if matches!(self.screen, ShellScreen::Settings) {
            self.settings_scroll_y
        } else {
            self.screen_scroll_y
        };
        raw.clamp(0, max_y)
    }

    /// Updates clamped vertical scroll offset for the active screen.
    pub fn set_current_scroll_y(&mut self, val: i32) {
        let max_y = self.max_scroll_y();
        let clamped = if max_y > 0 { val.clamp(0, max_y) } else { 0 };
        if matches!(self.screen, ShellScreen::Settings) {
            self.settings_scroll_y = clamped;
        } else {
            self.screen_scroll_y = clamped;
        }
    }

    /// Advances kinetic momentum scroll by fixed-point exponential decay; returns `true` if offset changed.
    pub fn tick_scroll_physics(&mut self, now_ms: u64, frame_interval_ms: u64) -> bool {
        if self.pointer_down || self.scroll_vel_y_q8 == 0 {
            return false;
        }
        let max_y = self.max_scroll_y();
        if max_y <= 0 || self.settings.reduced_motion() {
            self.scroll_vel_y_q8 = 0;
            return false;
        }
        let min_dt = if frame_interval_ms <= 10 { 7 } else { 14 };
        let dt = now_ms.saturating_sub(self.scroll_last_tick_ms);
        if self.scroll_last_tick_ms != 0 && dt < min_dt {
            return false;
        }
        let eff_dt = dt.clamp(min_dt, 48) as i32;
        self.scroll_last_tick_ms = now_ms;

        let cur_y = self.current_scroll_y();
        let delta_px = (self.scroll_vel_y_q8 * eff_dt) / 256;
        let next_y = (cur_y + delta_px).clamp(0, max_y);

        // Smooth exponential deceleration (`~5%` per 10ms) invariant across 60/90/120 Hz.
        let decay_permille = (1000i32 - eff_dt * 5).clamp(800, 985);
        self.scroll_vel_y_q8 = (self.scroll_vel_y_q8 * decay_permille) / 1000;
        if next_y == cur_y || self.scroll_vel_y_q8.abs() < 36 {
            self.scroll_vel_y_q8 = 0;
        }
        self.set_current_scroll_y(next_y);
        next_y != cur_y
    }

    pub fn current_local_hour(&self) -> u8 {
        let local_sec = self.today_utc_sec.saturating_add(self.settings.timezone().offset_sec() as i64);
        let day_sec = local_sec.rem_euclid(86_400);
        (day_sec / 3_600) as u8
    }

    pub const fn screen_to_learn_idx(scr: ShellScreen) -> Option<usize> {
        match scr {
            ShellScreen::PhoneApp => Some(0),
            ShellScreen::MessagesApp => Some(1),
            ShellScreen::CameraApp => Some(2),
            ShellScreen::MusicApp => Some(3),
            ShellScreen::StoreApp => Some(4),
            ShellScreen::CalculatorApp => Some(5),
            ShellScreen::ClockApp => Some(6),
            ShellScreen::CalendarApp => Some(7),
            ShellScreen::ContactsApp => Some(8),
            ShellScreen::NotesApp => Some(9),
            ShellScreen::Settings => Some(10),
            ShellScreen::WhyExplorer => Some(11),
            _ => None,
        }
    }

    pub const fn learn_idx_to_screen(idx: usize) -> ShellScreen {
        match idx {
            0 => ShellScreen::PhoneApp,
            1 => ShellScreen::MessagesApp,
            2 => ShellScreen::CameraApp,
            3 => ShellScreen::MusicApp,
            4 => ShellScreen::StoreApp,
            5 => ShellScreen::CalculatorApp,
            6 => ShellScreen::ClockApp,
            7 => ShellScreen::CalendarApp,
            8 => ShellScreen::ContactsApp,
            9 => ShellScreen::NotesApp,
            10 => ShellScreen::Settings,
            11 => ShellScreen::WhyExplorer,
            _ => ShellScreen::Home,
        }
    }

    pub fn store_search_str(&self) -> &str {
        core::str::from_utf8(&self.store_search_query[..self.store_search_len]).unwrap_or("")
    }

    pub fn navigate_back(&mut self) {
        self.reset_active_gesture();
        if self.active_modal.take().is_some() {
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Cancelled";
            self.full_dirty = true;
            return;
        }
        if self.locked {
            if self.screen != ShellScreen::LockScreen {
                self.screen = ShellScreen::LockScreen;
                if self.power_handoff_requested.is_none() {
                    self.pending_power_action = None;
                }
                self.status_banner = "Device locked";
                self.full_dirty = true;
            } else {
                self.captured_target_idx = None;
                self.status_banner = "Locked - swipe up or tap Unlock";
            }
            return;
        }
        if self.screen == ShellScreen::Home {
            self.captured_target_idx = None;
            self.status_banner = "Home";
            return;
        }
        if self.screen == ShellScreen::CalendarApp
            && matches!(self.calendar.view, CalView::Detail(_) | CalView::Editor)
        {
            self.calendar.view = self.calendar.return_view;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Returned to Calendar";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::ContactsApp {
            if !matches!(self.contacts.view, ContactsView::List) {
                self.contacts.view = match self.contacts.view {
                    ContactsView::Editor => self.contacts.return_view,
                    _ => ContactsView::List,
                };
                self.contacts.last_error = None;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Returned to Contacts";
                self.full_dirty = true;
                return;
            }
            if self.contacts.search_active {
                self.contacts.search_active = false;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Search keyboard closed";
                self.full_dirty = true;
                return;
            }
        }
        if self.screen == ShellScreen::AppLauncher && self.launcher_search_open {
            self.launcher_search_open = false;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Search keyboard closed";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::QuickSettings && self.shade_expanded {
            self.shade_expanded = false;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Collapsed Control Center";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::Settings && self.settings_category != SettingsCategory::Root {
            if self.settings_category == SettingsCategory::Network && self.wifi.view == WifiView::AddProfile {
                self.wifi.view = WifiView::Overview;
                self.wifi.last_error = None;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Wi-Fi & Network";
                self.full_dirty = true;
                return;
            }
            self.settings_category = SettingsCategory::Root;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "All Settings";
            self.full_dirty = true;
            return;
        }
        if self.nav_depth > 0 {
            self.nav_depth -= 1;
            let parent = self.nav_stack[self.nav_depth];
            self.prev_screen = if self.nav_depth > 0 {
                self.nav_stack[self.nav_depth - 1]
            } else {
                ShellScreen::Home
            };
            self.screen = parent;
            self.status_banner = "Back";
        } else {
            self.prev_screen = ShellScreen::Home;
            self.screen = ShellScreen::Home;
            self.status_banner = "Home";
        }
        self.sync_runtime_screen();
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.captured_target_idx = None;
        self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        self.motion.on_screen_pop(self.last_mono_ms, self.settings.reduced_motion());
        self.full_dirty = true;
    }

    pub fn navigate_home(&mut self) {
        self.reset_active_gesture();
        self.active_modal = None;
        if self.locked {
            self.screen = ShellScreen::LockScreen;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Unlock device first";
            self.full_dirty = true;
            return;
        }
        self.prev_screen = self.screen;
        self.screen = ShellScreen::Home;
        self.settings_category = SettingsCategory::Root;
        self.settings_scroll_y = 0;
        self.screen_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.scroll_vel_y_q8 = 0;
        self.drag_scrolling = false;
        self.launcher_search_open = false;
        self.shade_expanded = false;
        self.sync_runtime_screen();
        self.nav_depth = 0;
        self.focus_idx = 0;
        self.settings_scroll_y = 0;
        self.drag_scroll_start_y = 0;
        self.captured_target_idx = None;
        if self.prev_screen != ShellScreen::Home {
            self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
            self.motion.on_screen_pop(self.last_mono_ms, self.settings.reduced_motion());
        }
        self.status_banner = "Welcome to Ind OS";
        self.full_dirty = true;
    }

    pub fn record_trace_point(&mut self, x: u32, y: u32, is_real_finger: bool, connect: bool) {
        if !connect {
            self.stroke_count = self.stroke_count.saturating_add(1);
        }
        self.sample_count = self.sample_count.saturating_add(1);
        let cap = TOUCH_TRACE_CAP.min(self.trace_count + 1);
        let mut i = cap.saturating_sub(1);
        while i > 0 {
            self.trace_pts[i] = self.trace_pts[i - 1];
            i -= 1;
        }
        self.trace_pts[0] = TraceSample {
            x,
            y,
            connected: connect,
            is_real_finger,
        };
        if self.trace_count < TOUCH_TRACE_CAP {
            self.trace_count += 1;
        }
    }

    pub fn clear_trace(&mut self) {
        self.trace_count = 0;
        self.stroke_count = 0;
        self.sample_count = 0;
        self.active_stroke_open = false;
        self.status_banner = "Canvas cleared";
        self.full_dirty = true;
    }
}

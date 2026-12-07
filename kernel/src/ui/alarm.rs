//! Native Alarm Scheduler, Persistence & Ringing State Machine (`A3`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap (`INV-COMP-002`).
//! Extends the native Clock application (`ClockTab::Alarm`).
//!
//! Power/Wakeup Honesty (`Rule N-02`):
//! - Active OS alarms work whenever Ind OS is running using the synchronized wall clock.
//! - Low-power suspend / powered-off RTC alarms require `PM6150 @0x61` SPMI alarm write
//!   ownership + GIC wake routing + ABL `qcom,qpnp-rtc-alarm-pwrup` firmware handoff,
//!   none of which are claimed unless explicitly verified.

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};
use crate::ui::audio_service::RingtoneId;
use crate::ui::clock::{days_in_month, is_leap_year, DateTime, TimezoneId};

pub const MAX_ALARMS: usize = 12;
pub const ALARM_LABEL_CAP: usize = 24;
pub const ALARMS_BLOCK_BYTES: usize = 4096;
pub const ALARMS_MAGIC: [u8; 4] = *b"NALM";
pub const ALARMS_FORMAT_VER: u32 = 1;

/// Weekday bitmask mapped directly to `DateTime::weekday` (`0 = Sun .. 6 = Sat`).
pub const DAY_SUN: u8 = 1 << 0;
pub const DAY_MON: u8 = 1 << 1;
pub const DAY_TUE: u8 = 1 << 2;
pub const DAY_WED: u8 = 1 << 3;
pub const DAY_THU: u8 = 1 << 4;
pub const DAY_FRI: u8 = 1 << 5;
pub const DAY_SAT: u8 = 1 << 6;
pub const DAYS_WEEKDAYS: u8 = DAY_MON | DAY_TUE | DAY_WED | DAY_THU | DAY_FRI;
pub const DAYS_WEEKENDS: u8 = DAY_SUN | DAY_SAT;
pub const DAYS_EVERY_DAY: u8 = 0x7F;

pub const ALARM_LABEL_PRESETS: [&str; 6] = [
    "Alarm",
    "Wake Up",
    "Morning",
    "Meeting",
    "Medicine",
    "Reminder",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmWakeCapability {
    OsRunningOnly = 0,
    HardwareRtcAlarmReadOnly = 1,
    HardwareRtcWakeArmed = 2,
}

impl AlarmWakeCapability {
    pub const fn summary_label(self) -> &'static str {
        match self {
            Self::OsRunningOnly => "Device awake only (no sleep wake)",
            Self::HardwareRtcAlarmReadOnly => "Device awake ready (standby wake off)",
            Self::HardwareRtcWakeArmed => "Scheduled on hardware wake alarm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmError {
    TableFull,
    NotFound,
    InvalidTime,
    NothingRinging,
}

impl AlarmError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::TableFull => "Alarm limit reached (max 12 alarms)",
            Self::NotFound => "Alarm entry not found",
            Self::InvalidTime => "Invalid alarm time",
            Self::NothingRinging => "No alarm currently ringing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmView {
    List,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmEntry {
    pub id: u32,
    pub active: bool,
    pub enabled: bool,
    pub hour: u8,
    pub minute: u8,
    pub days_mask: u8,
    pub ringtone: RingtoneId,
    pub snooze_minutes: u8,
    pub label: [u8; ALARM_LABEL_CAP],
    pub label_len: u8,
    pub ringing: bool,
    pub snooze_until_utc_sec: Option<i64>,
    pub last_fired_minute_bucket: i64,
}

impl AlarmEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            enabled: false,
            hour: 7,
            minute: 0,
            days_mask: 0,
            ringtone: RingtoneId::AuroraChime,
            snooze_minutes: 10,
            label: [0u8; ALARM_LABEL_CAP],
            label_len: 0,
            ringing: false,
            snooze_until_utc_sec: None,
            last_fired_minute_bucket: i64::MIN,
        }
    }

    pub fn label_str(&self) -> &str {
        if self.label_len == 0 {
            return "Alarm";
        }
        core::str::from_utf8(&self.label[..self.label_len as usize]).unwrap_or("Alarm")
    }

    pub fn format_time<'a>(&self, clock_24h: bool, buf: &'a mut [u8; 10]) -> &'a str {
        let mut p = 0usize;
        if clock_24h {
            buf[p] = b'0' + (self.hour / 10);
            buf[p + 1] = b'0' + (self.hour % 10);
            buf[p + 2] = b':';
            buf[p + 3] = b'0' + (self.minute / 10);
            buf[p + 4] = b'0' + (self.minute % 10);
            p = 5;
        } else {
            let h12 = match self.hour % 12 {
                0 => 12,
                v => v,
            };
            buf[p] = b'0' + (h12 / 10);
            buf[p + 1] = b'0' + (h12 % 10);
            buf[p + 2] = b':';
            buf[p + 3] = b'0' + (self.minute / 10);
            buf[p + 4] = b'0' + (self.minute % 10);
            buf[p + 5] = b' ';
            buf[p + 6] = if self.hour >= 12 { b'P' } else { b'A' };
            buf[p + 7] = b'M';
            p = 8;
        }
        core::str::from_utf8(&buf[..p]).unwrap_or("07:00")
    }

    pub fn format_days<'a>(&self, buf: &'a mut [u8; 28]) -> &'a str {
        let m = self.days_mask & 0x7F;
        let s: &[u8] = if m == 0 {
            b"Once"
        } else if m == DAYS_EVERY_DAY {
            b"Daily"
        } else if m == DAYS_WEEKDAYS {
            b"Weekdays"
        } else if m == DAYS_WEEKENDS {
            b"Weekends"
        } else {
            const NAMES: [(u8, &[u8]); 7] = [
                (DAY_MON, b"Mon"),
                (DAY_TUE, b"Tue"),
                (DAY_WED, b"Wed"),
                (DAY_THU, b"Thu"),
                (DAY_FRI, b"Fri"),
                (DAY_SAT, b"Sat"),
                (DAY_SUN, b"Sun"),
            ];
            let mut p = 0usize;
            for &(bit, nm) in NAMES.iter() {
                if (m & bit) != 0 {
                    if p > 0 && p < buf.len() {
                        buf[p] = b' ';
                        p += 1;
                    }
                    for &b in nm {
                        if p < buf.len() {
                            buf[p] = b;
                            p += 1;
                        }
                    }
                }
            }
            return core::str::from_utf8(&buf[..p]).unwrap_or("Repeat");
        };
        let n = s.len().min(buf.len());
        buf[..n].copy_from_slice(&s[..n]);
        core::str::from_utf8(&buf[..n]).unwrap_or("Once")
    }

    /// Computes exact next trigger UTC epoch second (`>= now_utc_sec`) in local timezone.
    pub fn next_trigger_utc(&self, now_utc_sec: i64, tz_offset_sec: i32) -> Option<i64> {
        if !self.active || !self.enabled {
            return None;
        }
        if let Some(snz) = self.snooze_until_utc_sec {
            return Some(snz);
        }
        let now_bucket = now_utc_sec.div_euclid(60);
        let local_now = DateTime::from_unix_sec(now_utc_sec, tz_offset_sec);

        for day_delta in 0..=7i64 {
            let mut y = local_now.year;
            let mut m = local_now.month;
            let mut d = (local_now.day as i64) + day_delta;
            while d > days_in_month(y, m) as i64 {
                d -= days_in_month(y, m) as i64;
                m += 1;
                if m > 12 {
                    m = 1;
                    y += 1;
                }
            }
            let cand_wd = ((local_now.weekday as i64 + day_delta).rem_euclid(7)) as u8;
            if self.days_mask != 0 && ((self.days_mask & (1u8 << cand_wd)) == 0) {
                continue;
            }
            let cand_dt = DateTime {
                year: y,
                month: m,
                day: d as u8,
                hour: self.hour,
                minute: self.minute,
                second: 0,
                weekday: cand_wd,
            };
            let cand_utc = cand_dt.to_unix_sec(tz_offset_sec);
            let cand_bucket = cand_utc.div_euclid(60);
            if cand_bucket > now_bucket {
                return Some(cand_utc);
            }
            // Same minute bucket only valid if it hasn't already fired this minute.
            if cand_bucket == now_bucket && self.last_fired_minute_bucket != cand_bucket {
                return Some(cand_utc);
            }
        }
        let _ = is_leap_year(local_now.year);
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmFireEvent {
    pub id: u32,
    pub ringtone: RingtoneId,
    pub label: [u8; ALARM_LABEL_CAP],
    pub label_len: u8,
    pub is_snooze: bool,
}

impl AlarmFireEvent {
    pub fn label_str(&self) -> &str {
        if self.label_len == 0 {
            return "Alarm";
        }
        core::str::from_utf8(&self.label[..self.label_len as usize]).unwrap_or("Alarm")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmSchedulerState {
    pub alarms: [AlarmEntry; MAX_ALARMS],
    pub next_id: u32,
    pub view: AlarmView,
    pub editing_id: Option<u32>,
    pub draft_hour: u8,
    pub draft_minute: u8,
    pub draft_days_mask: u8,
    pub draft_ringtone: RingtoneId,
    pub draft_snooze_min: u8,
    pub draft_label: [u8; ALARM_LABEL_CAP],
    pub draft_label_len: u8,
    pub draft_editing_label: bool,
    pub page: usize,
    pub last_checked_tz_off: i32,
    pub last_checked_utc_sec: i64,
    pub wake_cap: AlarmWakeCapability,
    pub pm6150_alarm_ctl_raw: u8,
    pub saved_crc32c: u32,
}

impl AlarmSchedulerState {
    pub const fn new() -> Self {
        Self {
            alarms: [AlarmEntry::empty(); MAX_ALARMS],
            next_id: 1,
            view: AlarmView::List,
            editing_id: None,
            draft_hour: 7,
            draft_minute: 0,
            draft_days_mask: DAYS_WEEKDAYS,
            draft_ringtone: RingtoneId::AuroraChime,
            draft_snooze_min: 10,
            draft_label: [b'W', b'a', b'k', b'e', b' ', b'U', b'p', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            draft_label_len: 7,
            draft_editing_label: false,
            page: 0,
            last_checked_tz_off: TimezoneId::Ist.offset_sec(),
            last_checked_utc_sec: 0,
            wake_cap: AlarmWakeCapability::OsRunningOnly,
            pm6150_alarm_ctl_raw: 0,
            saved_crc32c: 0,
        }
    }

    pub fn active_count(&self) -> usize {
        self.alarms.iter().filter(|a| a.active).count()
    }

    pub fn enabled_count(&self) -> usize {
        self.alarms.iter().filter(|a| a.active && a.enabled).count()
    }

    pub fn find(&self, id: u32) -> Option<&AlarmEntry> {
        self.alarms.iter().find(|a| a.active && a.id == id)
    }

    pub fn active_ringing(&self) -> Option<&AlarmEntry> {
        self.alarms.iter().find(|a| a.active && a.ringing)
    }

    pub fn open_new_editor(&mut self) {
        self.editing_id = None;
        self.draft_hour = 7;
        self.draft_minute = 0;
        self.draft_days_mask = 0;
        self.draft_ringtone = RingtoneId::AuroraChime;
        self.draft_snooze_min = 10;
        self.set_draft_label("Wake Up");
        self.draft_editing_label = false;
        self.view = AlarmView::Editor;
    }

    pub fn open_edit_editor(&mut self, id: u32) -> Result<(), AlarmError> {
        let Some(a) = self.find(id).copied() else {
            return Err(AlarmError::NotFound);
        };
        self.editing_id = Some(id);
        self.draft_hour = a.hour;
        self.draft_minute = a.minute;
        self.draft_days_mask = a.days_mask;
        self.draft_ringtone = a.ringtone;
        self.draft_snooze_min = a.snooze_minutes;
        self.draft_label = a.label;
        self.draft_label_len = a.label_len;
        self.draft_editing_label = false;
        self.view = AlarmView::Editor;
        Ok(())
    }

    pub fn set_draft_label(&mut self, text: &str) {
        self.draft_label.fill(0);
        let mut n = 0usize;
        for &b in text.as_bytes() {
            if n < ALARM_LABEL_CAP && (0x20..=0x7E).contains(&b) {
                self.draft_label[n] = b;
                n += 1;
            }
        }
        self.draft_label_len = n as u8;
    }

    pub fn cycle_draft_label(&mut self) {
        let cur = core::str::from_utf8(&self.draft_label[..self.draft_label_len as usize]).unwrap_or("");
        let pos = ALARM_LABEL_PRESETS.iter().position(|&p| p == cur).unwrap_or(ALARM_LABEL_PRESETS.len() - 1);
        let next = ALARM_LABEL_PRESETS[(pos + 1) % ALARM_LABEL_PRESETS.len()];
        self.set_draft_label(next);
    }

    pub fn push_draft_label_char(&mut self, ch: u8) {
        if (0x20..=0x7E).contains(&ch) && (self.draft_label_len as usize) < ALARM_LABEL_CAP {
            let idx = self.draft_label_len as usize;
            self.draft_label[idx] = ch;
            self.draft_label_len += 1;
        }
    }

    pub fn pop_draft_label_char(&mut self) {
        if self.draft_label_len > 0 {
            self.draft_label_len -= 1;
            self.draft_label[self.draft_label_len as usize] = 0;
        }
    }

    pub fn adjust_draft_time(&mut self, hour_delta: i8, min_delta: i8) {
        let h = ((self.draft_hour as i16) + (hour_delta as i16)).rem_euclid(24);
        let m = ((self.draft_minute as i16) + (min_delta as i16)).rem_euclid(60);
        self.draft_hour = h as u8;
        self.draft_minute = m as u8;
    }

    pub fn toggle_draft_day(&mut self, day_bit: u8) {
        self.draft_days_mask ^= day_bit & 0x7F;
    }

    pub fn cycle_draft_ringtone(&mut self) {
        self.draft_ringtone = self.draft_ringtone.next_alarm();
    }

    pub fn cycle_draft_snooze(&mut self) {
        self.draft_snooze_min = match self.draft_snooze_min {
            5 => 10,
            10 => 15,
            _ => 5,
        };
    }

    pub fn save_draft(&mut self) -> Result<u32, AlarmError> {
        if self.draft_hour > 23 || self.draft_minute > 59 {
            return Err(AlarmError::InvalidTime);
        }
        if let Some(eid) = self.editing_id {
            let Some(slot) = self.alarms.iter_mut().find(|a| a.active && a.id == eid) else {
                return Err(AlarmError::NotFound);
            };
            slot.hour = self.draft_hour;
            slot.minute = self.draft_minute;
            slot.days_mask = self.draft_days_mask & 0x7F;
            slot.ringtone = self.draft_ringtone;
            slot.snooze_minutes = self.draft_snooze_min.clamp(1, 30);
            slot.label = self.draft_label;
            slot.label_len = self.draft_label_len;
            slot.enabled = true;
            slot.ringing = false;
            slot.snooze_until_utc_sec = None;
            slot.last_fired_minute_bucket = i64::MIN;
            self.editing_id = None;
            self.draft_editing_label = false;
            self.view = AlarmView::List;
            return Ok(eid);
        }
        let Some(slot_idx) = self.alarms.iter().position(|a| !a.active) else {
            return Err(AlarmError::TableFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mut entry = AlarmEntry::empty();
        entry.id = id;
        entry.active = true;
        entry.enabled = true;
        entry.hour = self.draft_hour;
        entry.minute = self.draft_minute;
        entry.days_mask = self.draft_days_mask & 0x7F;
        entry.ringtone = self.draft_ringtone;
        entry.snooze_minutes = self.draft_snooze_min.clamp(1, 30);
        entry.label = self.draft_label;
        entry.label_len = self.draft_label_len;
        self.alarms[slot_idx] = entry;
        self.draft_editing_label = false;
        self.view = AlarmView::List;
        Ok(id)
    }

    pub fn create_alarm_direct(
        &mut self,
        hour: u8,
        minute: u8,
        days_mask: u8,
        label: &str,
        ringtone: RingtoneId,
    ) -> Result<u32, AlarmError> {
        if hour > 23 || minute > 59 {
            return Err(AlarmError::InvalidTime);
        }
        let Some(slot_idx) = self.alarms.iter().position(|a| !a.active) else {
            return Err(AlarmError::TableFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mut e = AlarmEntry::empty();
        e.id = id;
        e.active = true;
        e.enabled = true;
        e.hour = hour;
        e.minute = minute;
        e.days_mask = days_mask & 0x7F;
        e.ringtone = ringtone;
        self.set_entry_label(&mut e, label);
        self.alarms[slot_idx] = e;
        Ok(id)
    }

    fn set_entry_label(&self, e: &mut AlarmEntry, text: &str) {
        e.label.fill(0);
        let mut n = 0usize;
        for &b in text.as_bytes() {
            if n < ALARM_LABEL_CAP && (0x20..=0x7E).contains(&b) {
                e.label[n] = b;
                n += 1;
            }
        }
        e.label_len = n as u8;
    }

    pub fn delete_alarm(&mut self, id: u32) -> Result<(), AlarmError> {
        let Some(a) = self.alarms.iter_mut().find(|a| a.active && a.id == id) else {
            return Err(AlarmError::NotFound);
        };
        *a = AlarmEntry::empty();
        if self.editing_id == Some(id) {
            self.editing_id = None;
            self.view = AlarmView::List;
        }
        Ok(())
    }

    pub fn toggle_alarm(&mut self, id: u32) -> Result<bool, AlarmError> {
        let Some(a) = self.alarms.iter_mut().find(|a| a.active && a.id == id) else {
            return Err(AlarmError::NotFound);
        };
        a.enabled = !a.enabled;
        a.ringing = false;
        a.snooze_until_utc_sec = None;
        if a.enabled {
            a.last_fired_minute_bucket = i64::MIN;
        }
        Ok(a.enabled)
    }

    pub fn snooze_ringing(&mut self, now_utc_sec: i64) -> Result<(u32, u8), AlarmError> {
        let Some(a) = self.alarms.iter_mut().find(|a| a.active && a.ringing) else {
            return Err(AlarmError::NothingRinging);
        };
        a.ringing = false;
        a.enabled = true;
        a.snooze_until_utc_sec = Some(now_utc_sec.saturating_add((a.snooze_minutes as i64) * 60));
        Ok((a.id, a.snooze_minutes))
    }

    pub fn dismiss_ringing(&mut self) -> Result<u32, AlarmError> {
        let Some(a) = self.alarms.iter_mut().find(|a| a.active && a.ringing) else {
            return Err(AlarmError::NothingRinging);
        };
        a.ringing = false;
        a.snooze_until_utc_sec = None;
        if a.days_mask == 0 {
            a.enabled = false;
        }
        Ok(a.id)
    }

    /// Recomputes guards safely on timezone switch or large manual clock adjustment.
    pub fn reconcile_clock_or_tz_change(&mut self, wall_epoch_sec: i64, tz_offset_sec: i32) {
        let cur_bucket = wall_epoch_sec.div_euclid(60);
        for a in self.alarms.iter_mut() {
            if !a.active {
                continue;
            }
            if a.last_fired_minute_bucket != i64::MIN && a.last_fired_minute_bucket != cur_bucket {
                a.last_fired_minute_bucket = i64::MIN;
            }
            if let Some(snz) = a.snooze_until_utc_sec {
                // Discard snooze if user shifted clock far into the past (> 12h away) or > 15m past due
                if wall_epoch_sec + 43_200 < snz || wall_epoch_sec > snz + 900 {
                    a.snooze_until_utc_sec = None;
                }
            }
        }
        self.last_checked_tz_off = tz_offset_sec;
        self.last_checked_utc_sec = wall_epoch_sec;
    }

    /// Polls alarms against wall clock; guarantees at most one fire per alarm per minute.
    pub fn tick(
        &mut self,
        wall_epoch_sec: i64,
        wall_valid: bool,
        tz_offset_sec: i32,
    ) -> Option<AlarmFireEvent> {
        if !wall_valid {
            return None;
        }
        if tz_offset_sec != self.last_checked_tz_off
            || (self.last_checked_utc_sec > 0
                && (wall_epoch_sec - self.last_checked_utc_sec).abs() > 120)
        {
            self.reconcile_clock_or_tz_change(wall_epoch_sec, tz_offset_sec);
        } else {
            self.last_checked_utc_sec = wall_epoch_sec;
        }

        let cur_bucket = wall_epoch_sec.div_euclid(60);
        let local = DateTime::from_unix_sec(wall_epoch_sec, tz_offset_sec);
        let wd_bit = 1u8 << (local.weekday % 7);

        for a in self.alarms.iter_mut() {
            if !a.active || !a.enabled {
                continue;
            }
            if let Some(snz) = a.snooze_until_utc_sec {
                if wall_epoch_sec >= snz && wall_epoch_sec < snz.saturating_add(120) {
                    a.snooze_until_utc_sec = None;
                    a.ringing = true;
                    a.last_fired_minute_bucket = cur_bucket;
                    return Some(AlarmFireEvent {
                        id: a.id,
                        ringtone: a.ringtone,
                        label: a.label,
                        label_len: a.label_len,
                        is_snooze: true,
                    });
                }
            }
            if a.last_fired_minute_bucket == cur_bucket {
                continue;
            }
            let day_ok = a.days_mask == 0 || ((a.days_mask & wd_bit) != 0);
            if day_ok && a.hour == local.hour && a.minute == local.minute {
                a.last_fired_minute_bucket = cur_bucket;
                a.ringing = true;
                // One-shot alarms stay enabled only until dismissed or snoozed (or disabled on dismiss).
                return Some(AlarmFireEvent {
                    id: a.id,
                    ringtone: a.ringtone,
                    label: a.label,
                    label_len: a.label_len,
                    is_snooze: false,
                });
            }
        }
        None
    }

    pub fn next_alarm(&self, now_utc_sec: i64, wall_valid: bool, tz_offset_sec: i32) -> Option<(u32, i64, u8, u8)> {
        if !wall_valid {
            return None;
        }
        let mut best: Option<(u32, i64, u8, u8)> = None;
        for a in self.alarms.iter() {
            if let Some(t_utc) = a.next_trigger_utc(now_utc_sec, tz_offset_sec) {
                if best.map_or(true, |(_, bt, _, _)| t_utc < bt) {
                    let dt = DateTime::from_unix_sec(t_utc, tz_offset_sec);
                    best = Some((a.id, t_utc, dt.hour, dt.minute));
                }
            }
        }
        best
    }

    pub fn serialize_block(&mut self, out: &mut [u8; ALARMS_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let mut p = UI_BLOCK_HDR_LEN;
        let cnt = self.active_count() as u32;
        out[p..p + 4].copy_from_slice(&self.next_id.to_le_bytes());
        out[p + 4..p + 8].copy_from_slice(&cnt.to_le_bytes());
        p += 8;
        for a in self.alarms.iter() {
            if !a.active {
                continue;
            }
            if p + 36 > ALARMS_BLOCK_BYTES {
                break;
            }
            out[p..p + 4].copy_from_slice(&a.id.to_le_bytes());
            out[p + 4] = a.enabled as u8;
            out[p + 5] = a.hour;
            out[p + 6] = a.minute;
            out[p + 7] = a.days_mask;
            out[p + 8] = a.ringtone.code();
            out[p + 9] = a.snooze_minutes;
            out[p + 10] = a.label_len;
            out[p + 11] = 0;
            out[p + 12..p + 12 + ALARM_LABEL_CAP].copy_from_slice(&a.label);
            p += 36;
        }
        let payload_len = p - UI_BLOCK_HDR_LEN;
        let _ = seal_ui_block(ALARMS_MAGIC, ALARMS_FORMAT_VER, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; ALARMS_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let payload = verify_ui_block(ALARMS_MAGIC, ALARMS_FORMAT_VER, blk)
            .ok_or("alarms_crc_or_magic_mismatch")?;
        if payload.len() < 8 {
            return Err("alarms_truncated");
        }
        let next_id = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let count = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
        if count > MAX_ALARMS || 8 + count * 36 > payload.len() {
            return Err("alarms_count_corrupt");
        }
        self.alarms = [AlarmEntry::empty(); MAX_ALARMS];
        self.next_id = next_id.max(1);
        for i in 0..count {
            let off = 8 + i * 36;
            let rec = &payload[off..off + 36];
            let id = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
            let hour = rec[5];
            let minute = rec[6];
            if hour > 23 || minute > 59 {
                return Err("alarms_invalid_entry");
            }
            let mut e = AlarmEntry::empty();
            e.id = id.max(1);
            e.active = true;
            e.enabled = rec[4] != 0;
            e.hour = hour;
            e.minute = minute;
            e.days_mask = rec[7] & 0x7F;
            e.ringtone = RingtoneId::from_code(rec[8]);
            e.snooze_minutes = rec[9].clamp(1, 30);
            e.label_len = rec[10].min(ALARM_LABEL_CAP as u8);
            e.label.copy_from_slice(&rec[12..12 + ALARM_LABEL_CAP]);
            self.alarms[i] = e;
            if e.id >= self.next_id {
                self.next_id = e.id.saturating_add(1);
            }
        }
        self.saved_crc32c = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_fires_once_no_duplicate_and_supports_snooze_and_dismiss() {
        let mut sched = AlarmSchedulerState::new();
        // 2026-12-07 is Monday (weekday = 1). 07:00 UTC
        let monday_0659 = DateTime {
            year: 2026,
            month: 12,
            day: 7,
            hour: 6,
            minute: 59,
            second: 30,
            weekday: 1,
        }
        .to_unix_sec(0);

        let id = sched
            .create_alarm_direct(7, 0, DAY_MON | DAY_WED, "Standup", RingtoneId::MidnightBell)
            .unwrap();

        assert!(sched.tick(monday_0659, true, 0).is_none());
        // 07:00:00 -> fires once
        let monday_0700 = monday_0659 + 30;
        let ev1 = sched.tick(monday_0700, true, 0).expect("must fire at 07:00");
        assert_eq!(ev1.id, id);
        assert_eq!(ev1.label_str(), "Standup");
        // Subsequent ticks within same minute NEVER double-fire
        assert!(sched.tick(monday_0700 + 15, true, 0).is_none());
        assert!(sched.tick(monday_0700 + 59, true, 0).is_none());

        // Snooze (+10 min) stops ringing, re-triggers at 07:10:05
        let (_, mins) = sched.snooze_ringing(monday_0700 + 10).unwrap();
        assert_eq!(mins, 10);
        assert!(sched.active_ringing().is_none());
        assert!(sched.tick(monday_0700 + 300, true, 0).is_none());
        let snz_ev = sched.tick(monday_0700 + 615, true, 0).expect("snooze fire");
        assert!(snz_ev.is_snooze);
        assert_eq!(sched.dismiss_ringing().unwrap(), id);
        assert!(sched.find(id).unwrap().enabled, "Repeating alarm stays enabled");
    }

    #[test]
    fn oneshot_disables_on_dismiss_and_timezone_shift_recomputes_next() {
        let mut sched = AlarmSchedulerState::new();
        let once_id = sched
            .create_alarm_direct(12, 30, 0, "Once", RingtoneId::AuroraChime)
            .unwrap();
        // 2026-12-07 07:00:00 UTC == 12:30:00 IST (+05:30)
        let utc_0700 = DateTime {
            year: 2026, month: 12, day: 7, hour: 7, minute: 0, second: 0, weekday: 1,
        }.to_unix_sec(0);

        let ev = sched.tick(utc_0700, true, TimezoneId::Ist.offset_sec()).unwrap();
        assert_eq!(ev.id, once_id);
        sched.dismiss_ringing().unwrap();
        assert!(!sched.find(once_id).unwrap().enabled);

        // Next scheduled alarm honors TZ shift cleanly
        let rep_id = sched
            .create_alarm_direct(8, 0, DAYS_EVERY_DAY, "Daily", RingtoneId::SaffronPulse)
            .unwrap();
        let next_ist = sched.next_alarm(utc_0700, true, TimezoneId::Ist.offset_sec()).unwrap();
        assert_eq!(next_ist.0, rep_id);
        assert_eq!((next_ist.2, next_ist.3), (8, 0));
    }

    #[test]
    fn alarm_block_persistence_roundtrip_and_tamper_detection() {
        let mut s1 = AlarmSchedulerState::new();
        s1.create_alarm_direct(6, 45, DAYS_WEEKDAYS, "Gym", RingtoneId::GentleDawn).unwrap();
        s1.create_alarm_direct(21, 15, DAY_SUN, "Prep", RingtoneId::SaffronPulse).unwrap();
        let mut blk = [0u8; ALARMS_BLOCK_BYTES];
        let crc = s1.serialize_block(&mut blk);

        let mut s2 = AlarmSchedulerState::new();
        assert_eq!(s2.deserialize_block(&blk).unwrap(), 2);
        assert_eq!(s2.saved_crc32c, crc);
        let a1 = s2.find(1).unwrap();
        assert_eq!((a1.hour, a1.minute, a1.days_mask, a1.label_str()), (6, 45, DAYS_WEEKDAYS, "Gym"));

        blk[24] ^= 0xFF;
        let mut s3 = AlarmSchedulerState::new();
        assert!(s3.deserialize_block(&blk).is_err());
    }
}

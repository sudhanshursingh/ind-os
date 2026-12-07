//! System Wall-Clock Calendar, Timezone, Stopwatch & Countdown Engine (`SP-119`)
//!
//! Pure `#![no_std]`, zero heap allocation (`INV-COMP-002`), `#![forbid(unsafe_code)]`.
//! Never fabricates synthetic timestamps as hardware RTC values and never disguises
//! monotonic uptime as wall-clock time.

#![forbid(unsafe_code)]

/// Provenance of the currently displayed wall-clock timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallClockSource {
    /// Hardware ARM PL031 RTC (`0x0901_0000` on QEMU virt) + `CNTPCT_EL0` progression.
    QemuPl031Rtc,
    /// Hardware Qualcomm PM6150 QPNP RTC over SPMI v5 + `CNTPCT_EL0` progression.
    Pm6150Rtc,
    /// Explicitly configured by user via Clock UI + `CNTPCT_EL0` progression.
    UserConfigured,
    /// No readable hardware RTC and no user clock configured yet.
    UnsetMonotonicOnly,
}

impl WallClockSource {
    pub const fn code(self) -> u32 {
        match self {
            Self::UnsetMonotonicOnly => 0,
            Self::QemuPl031Rtc => 1,
            Self::UserConfigured => 2,
            Self::Pm6150Rtc => 3,
        }
    }

    pub const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::QemuPl031Rtc,
            2 => Self::UserConfigured,
            3 => Self::Pm6150Rtc,
            _ => Self::UnsetMonotonicOnly,
        }
    }

    pub const fn is_valid_wall_clock(self) -> bool {
        !matches!(self, Self::UnsetMonotonicOnly)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::QemuPl031Rtc => "PL031 RTC + CNTPCT",
            Self::Pm6150Rtc => "PM6150 RTC + CNTPCT",
            Self::UserConfigured => "Manual + CNTPCT",
            Self::UnsetMonotonicOnly => "UNSET (MONOTONIC)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::QemuPl031Rtc => "PL031 RTC",
            Self::Pm6150Rtc => "PM6150 RTC",
            Self::UserConfigured => "Manual Clock",
            Self::UnsetMonotonicOnly => "Time Unset",
        }
    }
}

/// Supported OS timezones (including half-hour IST `+05:30`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimezoneId {
    Ist, // UTC+05:30 (Asia/Kolkata)
    Utc, // UTC+00:00
    Gst, // UTC+04:00 (Asia/Dubai)
    Sgt, // UTC+08:00 (Asia/Singapore)
    Jst, // UTC+09:00 (Asia/Tokyo)
    Est, // UTC-05:00 (America/New_York)
    Pst, // UTC-08:00 (America/Los_Angeles)
}

impl TimezoneId {
    pub const fn next(self) -> Self {
        match self {
            Self::Ist => Self::Utc,
            Self::Utc => Self::Gst,
            Self::Gst => Self::Sgt,
            Self::Sgt => Self::Jst,
            Self::Jst => Self::Est,
            Self::Est => Self::Pst,
            Self::Pst => Self::Ist,
        }
    }

    pub const fn offset_sec(self) -> i32 {
        match self {
            Self::Ist => 5 * 3600 + 30 * 60, // +19800s
            Self::Utc => 0,
            Self::Gst => 4 * 3600,
            Self::Sgt => 8 * 3600,
            Self::Jst => 9 * 3600,
            Self::Est => -5 * 3600,
            Self::Pst => -8 * 3600,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Ist => "IST",
            Self::Utc => "UTC",
            Self::Gst => "GST",
            Self::Sgt => "SGT",
            Self::Jst => "JST",
            Self::Est => "EST",
            Self::Pst => "PST",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ist => "IST (+05:30)",
            Self::Utc => "UTC (+00:00)",
            Self::Gst => "GST (+04:00)",
            Self::Sgt => "SGT (+08:00)",
            Self::Jst => "JST (+09:00)",
            Self::Est => "EST (-05:00)",
            Self::Pst => "PST (-08:00)",
        }
    }

    pub const fn region(self) -> &'static str {
        match self {
            Self::Ist => "Asia/Kolkata",
            Self::Utc => "Coordinated Universal Time",
            Self::Gst => "Gulf Standard Time",
            Self::Sgt => "Singapore Standard Time",
            Self::Jst => "Japan Standard Time",
            Self::Est => "Eastern Standard Time",
            Self::Pst => "Pacific Standard Time",
        }
    }

    pub const fn id_num(self) -> u64 {
        match self {
            Self::Ist => 1,
            Self::Utc => 2,
            Self::Gst => 3,
            Self::Sgt => 4,
            Self::Jst => 5,
            Self::Est => 6,
            Self::Pst => 7,
        }
    }

    pub const fn from_id_num(id: u64) -> Self {
        match id {
            2 => Self::Utc,
            3 => Self::Gst,
            4 => Self::Sgt,
            5 => Self::Jst,
            6 => Self::Est,
            7 => Self::Pst,
            _ => Self::Ist,
        }
    }
}

/// Proleptic Gregorian civil date & time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i32,
    pub month: u8,   // 1..=12
    pub day: u8,     // 1..=31
    pub hour: u8,    // 0..=23
    pub minute: u8,  // 0..=59
    pub second: u8,  // 0..=59
    pub weekday: u8, // 0=Sun..=6=Sat
}

#[inline]
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

#[inline]
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

impl DateTime {
    pub const fn weekday_short(self) -> &'static str {
        match self.weekday {
            0 => "Sun",
            1 => "Mon",
            2 => "Tue",
            3 => "Wed",
            4 => "Thu",
            5 => "Fri",
            _ => "Sat",
        }
    }

    pub const fn month_short(self) -> &'static str {
        match self.month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            _ => "Dec",
        }
    }

    /// Converts `(utc_unix_sec + tz_offset_sec)` into exact civil date/time (Howard Hinnant algorithm).
    pub const fn from_unix_sec(utc_unix_sec: i64, tz_offset_sec: i32) -> Self {
        let local_sec = utc_unix_sec + (tz_offset_sec as i64);
        let days = local_sec.div_euclid(86_400);
        let rem_sec = local_sec.rem_euclid(86_400) as u32;

        // 1970-01-01 was Thursday (weekday = 4).
        let weekday = ((days + 4).rem_euclid(7)) as u8;

        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u32; // [0, 146096]
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
        let mp = (5 * doy + 2) / 153; // [0, 11]
        let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
        let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
        let year = (y + if m <= 2 { 1 } else { 0 }) as i32;

        Self {
            year,
            month: m as u8,
            day: d as u8,
            hour: (rem_sec / 3600) as u8,
            minute: ((rem_sec % 3600) / 60) as u8,
            second: (rem_sec % 60) as u8,
            weekday,
        }
    }

    /// Converts local civil `DateTime` + `tz_offset_sec` back into UTC Unix seconds.
    pub const fn to_unix_sec(self, tz_offset_sec: i32) -> i64 {
        let m = self.month as i64;
        let d = self.day as i64;
        let y = (self.year as i64) - if m <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as u32;
        let m_adj = if m > 2 { m - 3 } else { m + 9 } as u32;
        let doy = (153 * m_adj + 2) / 5 + (d as u32) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + (doe as i64) - 719_468;
        let local_sec =
            days * 86_400 + (self.hour as i64) * 3600 + (self.minute as i64) * 60 + (self.second as i64);
        local_sec - (tz_offset_sec as i64)
    }
}

#[inline]
fn push_u2(buf: &mut [u8], pos: &mut usize, val: u8) {
    if *pos + 2 <= buf.len() {
        buf[*pos] = b'0' + (val / 10) % 10;
        buf[*pos + 1] = b'0' + (val % 10);
        *pos += 2;
    }
}

#[inline]
fn push_bytes(buf: &mut [u8], pos: &mut usize, s: &[u8]) {
    let mut i = 0;
    while i < s.len() && *pos < buf.len() {
        buf[*pos] = s[i];
        *pos += 1;
        i += 1;
    }
}

#[inline]
fn push_i32_dec(buf: &mut [u8], pos: &mut usize, v: i32) {
    let mut n = if v < 0 {
        push_bytes(buf, pos, b"-");
        -(v as i64)
    } else {
        v as i64
    };
    let mut tmp = [0u8; 12];
    let mut len = 0usize;
    if n == 0 {
        tmp[0] = b'0';
        len = 1;
    } else {
        while n > 0 && len < tmp.len() {
            tmp[len] = b'0' + (n % 10) as u8;
            n /= 10;
            len += 1;
        }
    }
    while len > 0 {
        len -= 1;
        if *pos < buf.len() {
            buf[*pos] = tmp[len];
            *pos += 1;
        }
    }
}

/// Formats `HH:MM` (24-hour) or `hh:MM AM/PM` (`include_ampm` controls suffix for compact spaces).
pub fn format_time_hhmm<'a>(dt: DateTime, clock_24h: bool, include_ampm: bool, buf: &'a mut [u8; 12]) -> &'a str {
    let mut pos = 0usize;
    if clock_24h {
        push_u2(buf, &mut pos, dt.hour);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.minute);
    } else {
        let h12 = match dt.hour % 12 {
            0 => 12,
            h => h,
        };
        push_u2(buf, &mut pos, h12);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.minute);
        if include_ampm {
            push_bytes(buf, &mut pos, if dt.hour >= 12 { b" PM" } else { b" AM" });
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

/// Formats `HH:MM:SS` (24-hour) or `hh:MM:SS AM/PM`.
pub fn format_time_hhmmss<'a>(dt: DateTime, clock_24h: bool, buf: &'a mut [u8; 16]) -> &'a str {
    let mut pos = 0usize;
    if clock_24h {
        push_u2(buf, &mut pos, dt.hour);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.minute);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.second);
    } else {
        let h12 = match dt.hour % 12 {
            0 => 12,
            h => h,
        };
        push_u2(buf, &mut pos, h12);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.minute);
        push_bytes(buf, &mut pos, b":");
        push_u2(buf, &mut pos, dt.second);
        push_bytes(buf, &mut pos, if dt.hour >= 12 { b" PM" } else { b" AM" });
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

/// Formats `"Sun, 29 Nov 2026  ·  IST (+05:30)"` into fixed stack buffer.
pub fn format_date_and_tz<'a>(dt: DateTime, tz: TimezoneId, buf: &'a mut [u8; 48]) -> &'a str {
    let mut pos = 0usize;
    push_bytes(buf, &mut pos, dt.weekday_short().as_bytes());
    push_bytes(buf, &mut pos, b", ");
    push_u2(buf, &mut pos, dt.day);
    push_bytes(buf, &mut pos, b" ");
    push_bytes(buf, &mut pos, dt.month_short().as_bytes());
    push_bytes(buf, &mut pos, b" ");
    push_i32_dec(buf, &mut pos, dt.year);
    push_bytes(buf, &mut pos, b"  -  ");
    push_bytes(buf, &mut pos, tz.label().as_bytes());
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

/// Formats date only: `"Sun, 29 Nov 2026"`.
pub fn format_weekday_date<'a>(dt: DateTime, buf: &'a mut [u8; 24]) -> &'a str {
    let mut pos = 0usize;
    push_bytes(buf, &mut pos, dt.weekday_short().as_bytes());
    push_bytes(buf, &mut pos, b", ");
    push_u2(buf, &mut pos, dt.day);
    push_bytes(buf, &mut pos, b" ");
    push_bytes(buf, &mut pos, dt.month_short().as_bytes());
    push_bytes(buf, &mut pos, b" ");
    push_i32_dec(buf, &mut pos, dt.year);
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

/// Formats monotonic milliseconds as `MM:SS.cc` or `HH:MM:SS.c`.
pub fn format_stopwatch_ms<'a>(ms: u64, buf: &'a mut [u8; 16]) -> &'a str {
    let total_sec = ms / 1000;
    let cs = ((ms % 1000) / 10) as u8;
    let hours = total_sec / 3600;
    let mins = ((total_sec / 60) % 60) as u8;
    let secs = (total_sec % 60) as u8;
    let mut pos = 0usize;
    if hours > 0 {
        push_u2(buf, &mut pos, hours.min(99) as u8);
        push_bytes(buf, &mut pos, b":");
    }
    push_u2(buf, &mut pos, mins);
    push_bytes(buf, &mut pos, b":");
    push_u2(buf, &mut pos, secs);
    push_bytes(buf, &mut pos, b".");
    push_u2(buf, &mut pos, cs);
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockTab {
    Clock,
    Alarm,
    Stopwatch,
    Timer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopwatchState {
    pub running: bool,
    pub start_mono_ms: u64,
    pub accumulated_ms: u64,
    pub laps_ms: [u64; 4],
    pub lap_count: u8,
}

impl StopwatchState {
    pub const fn new() -> Self {
        Self {
            running: false,
            start_mono_ms: 0,
            accumulated_ms: 0,
            laps_ms: [0; 4],
            lap_count: 0,
        }
    }

    pub fn elapsed_ms(&self, now_mono_ms: u64) -> u64 {
        if self.running {
            self.accumulated_ms
                .saturating_add(now_mono_ms.saturating_sub(self.start_mono_ms))
        } else {
            self.accumulated_ms
        }
    }

    pub fn start_or_pause(&mut self, now_mono_ms: u64) {
        if self.running {
            self.accumulated_ms = self.elapsed_ms(now_mono_ms);
            self.running = false;
        } else {
            self.start_mono_ms = now_mono_ms;
            self.running = true;
        }
    }

    pub fn record_lap(&mut self, now_mono_ms: u64) {
        let elapsed = self.elapsed_ms(now_mono_ms);
        if elapsed == 0 {
            return;
        }
        // Shift newest lap into slot 0 for clean visual ordering.
        let mut i = 3;
        while i > 0 {
            self.laps_ms[i] = self.laps_ms[i - 1];
            i -= 1;
        }
        self.laps_ms[0] = elapsed;
        if (self.lap_count as usize) < 4 {
            self.lap_count += 1;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountdownTimerState {
    pub configured_sec: u32,
    pub running: bool,
    pub end_mono_ms: u64,
    pub remaining_paused_ms: u64,
    pub expired: bool,
}

impl CountdownTimerState {
    pub const fn new() -> Self {
        Self {
            configured_sec: 60,
            running: false,
            end_mono_ms: 0,
            remaining_paused_ms: 60_000,
            expired: false,
        }
    }

    pub fn set_duration_sec(&mut self, sec: u32) {
        let clamped = sec.clamp(5, 86_399);
        self.configured_sec = clamped;
        self.running = false;
        self.expired = false;
        self.remaining_paused_ms = (clamped as u64) * 1000;
    }

    pub fn adjust_sec(&mut self, delta_sec: i32) {
        let cur = self.configured_sec as i64;
        let next = (cur + delta_sec as i64).clamp(5, 86_399) as u32;
        self.set_duration_sec(next);
    }

    pub fn remaining_ms(&self, now_mono_ms: u64) -> u64 {
        if self.expired {
            0
        } else if self.running {
            self.end_mono_ms.saturating_sub(now_mono_ms)
        } else {
            self.remaining_paused_ms
        }
    }

    pub fn start_or_pause(&mut self, now_mono_ms: u64) {
        if self.expired {
            self.reset();
        }
        if self.running {
            self.remaining_paused_ms = self.end_mono_ms.saturating_sub(now_mono_ms);
            self.running = false;
        } else {
            if self.remaining_paused_ms == 0 {
                self.remaining_paused_ms = (self.configured_sec as u64) * 1000;
            }
            self.end_mono_ms = now_mono_ms.saturating_add(self.remaining_paused_ms);
            self.running = true;
            self.expired = false;
        }
    }

    /// Updates running countdown against `now_mono_ms`. Returns `true` ONLY on fresh expiration transition.
    pub fn tick(&mut self, now_mono_ms: u64) -> bool {
        if self.running && now_mono_ms >= self.end_mono_ms {
            self.running = false;
            self.remaining_paused_ms = 0;
            self.expired = true;
            return true;
        }
        false
    }

    pub fn dismiss(&mut self) {
        self.expired = false;
        self.running = false;
        self.remaining_paused_ms = (self.configured_sec as u64) * 1000;
    }

    pub fn reset(&mut self) {
        self.dismiss();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockAppState {
    pub tab: ClockTab,
    pub stopwatch: StopwatchState,
    pub timer: CountdownTimerState,
}

impl ClockAppState {
    pub const fn new() -> Self {
        Self {
            tab: ClockTab::Clock,
            stopwatch: StopwatchState::new(),
            timer: CountdownTimerState::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_year_and_civil_calendar_rollovers() {
        assert!(is_leap_year(2000));
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(1900));
        assert!(!is_leap_year(2025));
        assert!(!is_leap_year(2100));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(2100, 2), 28);

        // Epoch sanity
        let ep = DateTime::from_unix_sec(0, 0);
        assert_eq!((ep.year, ep.month, ep.day, ep.hour, ep.minute, ep.second, ep.weekday), (1970, 1, 1, 0, 0, 0, 4));
        assert_eq!(ep.to_unix_sec(0), 0);

        // Leap day rollover 2024-02-28 23:59:59 -> 2024-02-29 00:00:00 -> 2024-03-01
        let feb28 = DateTime { year: 2024, month: 2, day: 28, hour: 23, minute: 59, second: 59, weekday: 3 };
        let u_feb28 = feb28.to_unix_sec(0);
        let feb29 = DateTime::from_unix_sec(u_feb28 + 1, 0);
        assert_eq!((feb29.year, feb29.month, feb29.day, feb29.hour, feb29.minute, feb29.second), (2024, 2, 29, 0, 0, 0));
        let mar01 = DateTime::from_unix_sec(u_feb28 + 86_401, 0);
        assert_eq!((mar01.year, mar01.month, mar01.day), (2024, 3, 1));

        // Non-leap 2025-02-28 23:59:59 -> 2025-03-01 00:00:00
        let n_feb28 = DateTime { year: 2025, month: 2, day: 28, hour: 23, minute: 59, second: 59, weekday: 5 }.to_unix_sec(0);
        let n_mar01 = DateTime::from_unix_sec(n_feb28 + 1, 0);
        assert_eq!((n_mar01.year, n_mar01.month, n_mar01.day), (2025, 3, 1));

        // Year boundary rollover 2026-12-31 23:59:59 -> 2027-01-01 00:00:00
        let nye = DateTime { year: 2026, month: 12, day: 31, hour: 23, minute: 59, second: 59, weekday: 4 }.to_unix_sec(0);
        let nyd = DateTime::from_unix_sec(nye + 1, 0);
        assert_eq!((nyd.year, nyd.month, nyd.day, nyd.hour, nyd.minute, nyd.second), (2027, 1, 1, 0, 0, 0));
    }

    #[test]
    fn ist_half_hour_timezone_and_day_rollover() {
        // 2026-11-29 19:00:00 UTC + IST (+05:30) == 2026-11-30 00:30:00 IST (Mon)
        let utc_sec = DateTime { year: 2026, month: 11, day: 29, hour: 19, minute: 0, second: 0, weekday: 0 }.to_unix_sec(0);
        let ist = DateTime::from_unix_sec(utc_sec, TimezoneId::Ist.offset_sec());
        assert_eq!((ist.year, ist.month, ist.day, ist.hour, ist.minute, ist.second, ist.weekday), (2026, 11, 30, 0, 30, 0, 1));
        assert_eq!(ist.to_unix_sec(TimezoneId::Ist.offset_sec()), utc_sec);

        let mut b1 = [0u8; 48];
        let label = format_date_and_tz(ist, TimezoneId::Ist, &mut b1);
        assert_eq!(label, "Mon, 30 Nov 2026  -  IST (+05:30)");

        let mut b2 = [0u8; 12];
        assert_eq!(format_time_hhmm(ist, false, true, &mut b2), "12:30 AM");
    }

    #[test]
    fn stopwatch_and_timer_expiration_state_machine() {
        let mut sw = StopwatchState::new();
        sw.start_or_pause(1000);
        assert_eq!(sw.elapsed_ms(3550), 2550);
        sw.record_lap(3550);
        sw.record_lap(5000);
        assert_eq!(sw.lap_count, 2);
        assert_eq!(sw.laps_ms[0], 4000);
        assert_eq!(sw.laps_ms[1], 2550);
        sw.start_or_pause(6000);
        assert!(!sw.running);
        assert_eq!(sw.elapsed_ms(9000), 5000);
        sw.reset();
        assert_eq!(sw.elapsed_ms(9000), 0);

        let mut tm = CountdownTimerState::new();
        tm.set_duration_sec(10);
        tm.start_or_pause(1000);
        assert!(!tm.tick(5000));
        assert_eq!(tm.remaining_ms(5000), 6000);
        assert!(tm.tick(11_000));
        assert!(tm.expired);
        assert!(!tm.tick(12_000), "expiry notification fires once");
        tm.dismiss();
        assert!(!tm.expired);
        assert_eq!(tm.remaining_ms(13_000), 10_000);
    }
}

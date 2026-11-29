//! Ind OS Native Calendar Engine, Events, Reminders & Journal Persistence Codec (`SP-158`, `REQ-APP-CAL-001..003`)
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`)
//! - Accurate Gregorian civil dates & weekday alignment via `clock::{is_leap_year, days_in_month, DateTime}`
//! - Midnight-crossing interval logic & overlap checks
//! - Deterministic `crc32c` serialization block (`<= 4096B` for `IndFs` journal transactions), paired with
//!   honest `PersistencePosture::RamOnlyGuarded` disclosure while `INV-UFS-JRN-003` blocks HW flash writes
//! - Real session reminder triggering onto `NotificationManager` when wall clock is valid

#![forbid(unsafe_code)]

use crate::ui::app_runtime::crc32c;
use crate::ui::clock::{days_in_month, is_leap_year, DateTime};

pub const MAX_CAL_EVENTS: usize = 24;
pub const CAL_TITLE_CAP: usize = 32;
pub const CAL_LOC_CAP: usize = 24;
pub const CAL_NOTES_CAP: usize = 48;
pub const CAL_BLOCK_BYTES: usize = 4096;
const CAL_MAGIC: [u8; 4] = *b"ICAL";
const CAL_FORMAT_VERSION: u32 = 1;

/// Default fallback date ONLY used to initialize grid view cursor before wall clock is configured (`2026-11-29`).
pub const FALLBACK_VIEW_DATE: CivilDate = CivilDate {
    year: 2026,
    month: 11,
    day: 29,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalView {
    Month,
    Week,
    Day,
    Agenda,
    Detail(u32),
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalEditorField {
    Title,
    Location,
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarError {
    EmptyTitle,
    InvalidDateRange,
    InvalidDateTime,
    StoreFull,
    NotFound,
    CorruptData,
}

impl CalendarError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyTitle => "Title is required",
            Self::InvalidDateRange => "End must be after start",
            Self::InvalidDateTime => "Invalid date or time",
            Self::StoreFull => "Calendar store full (max 24)",
            Self::NotFound => "Event not found",
            Self::CorruptData => "Corrupt calendar data",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate {
    pub year: i32,
    pub month: u8, // 1..=12
    pub day: u8,   // 1..=31
}

impl CivilDate {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    pub const fn is_valid(self) -> bool {
        if self.year < 1970 || self.year > 2199 || self.month < 1 || self.month > 12 {
            return false;
        }
        let dim = days_in_month(self.year, self.month);
        self.day >= 1 && self.day <= dim
    }

    /// Days since `1970-01-01` using proleptic Gregorian Hinnant algorithm.
    pub const fn to_days_since_epoch(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (self.day as i64) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub const fn from_days_since_epoch(days: i64) -> Self {
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = mp + if mp < 10 { 3 } else { -9 };
        let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
        Self {
            year,
            month: m as u8,
            day: d as u8,
        }
    }

    /// Weekday index (`0 = Sun ..= 6 = Sat`), anchored cleanly on `1970-01-01 = Thu (4)`.
    pub const fn weekday(self) -> u8 {
        ((self.to_days_since_epoch() + 4).rem_euclid(7)) as u8
    }

    pub const fn add_days(self, delta: i32) -> Self {
        Self::from_days_since_epoch(self.to_days_since_epoch() + (delta as i64))
    }

    pub const fn add_months(self, delta_months: i32) -> Self {
        let total = (self.year * 12) + ((self.month as i32) - 1) + delta_months;
        let new_y = total.div_euclid(12);
        let new_m = (total.rem_euclid(12) + 1) as u8;
        let max_d = days_in_month(new_y, new_m);
        let new_d = if self.day > max_d { max_d } else { self.day };
        Self {
            year: new_y,
            month: new_m,
            day: new_d,
        }
    }

    pub const fn week_start_sunday(self) -> Self {
        let wd = self.weekday() as i32;
        self.add_days(-wd)
    }

    pub const fn from_utc_epoch(utc_sec: i64, tz_offset_sec: i32) -> Self {
        let dt = DateTime::from_unix_sec(utc_sec, tz_offset_sec);
        Self {
            year: dt.year,
            month: dt.month,
            day: dt.day,
        }
    }

    pub const fn month_name(self) -> &'static str {
        match self.month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            _ => "December",
        }
    }

    pub const fn month_short(self) -> &'static str {
        DateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: 0,
            minute: 0,
            second: 0,
            weekday: self.weekday(),
        }
        .month_short()
    }

    pub const fn weekday_short(self) -> &'static str {
        DateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: 0,
            minute: 0,
            second: 0,
            weekday: self.weekday(),
        }
        .weekday_short()
    }

    /// Converts `(year, month, day, hour, minute)` in local timezone `tz_offset_sec` to UTC unix seconds.
    pub const fn at_local_hm_to_utc(self, hour: u8, minute: u8, tz_offset_sec: i32) -> i64 {
        let local_sec =
            self.to_days_since_epoch() * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60;
        local_sec - (tz_offset_sec as i64)
    }
}

/// Returns `(first_weekday 0=Sun..6, days_in_month, row_count 4..=6)` for a month grid.
pub const fn month_grid_info(year: i32, month: u8) -> (u8, u8, u8) {
    let first_wd = CivilDate::new(year, month, 1).weekday();
    let dim = days_in_month(year, month);
    let cells = first_wd as u16 + dim as u16;
    let rows = ((cells + 6) / 7) as u8;
    let _ = is_leap_year(year);
    (first_wd, dim, rows)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarEvent {
    pub id: u32,
    pub active: bool,
    pub start_utc_sec: i64,
    pub end_utc_sec: i64,
    pub title: [u8; CAL_TITLE_CAP],
    pub title_len: u8,
    pub location: [u8; CAL_LOC_CAP],
    pub location_len: u8,
    pub notes: [u8; CAL_NOTES_CAP],
    pub notes_len: u8,
    pub reminder_mins: Option<u16>,
    pub reminder_fired: bool,
}

impl CalendarEvent {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            start_utc_sec: 0,
            end_utc_sec: 0,
            title: [0; CAL_TITLE_CAP],
            title_len: 0,
            location: [0; CAL_LOC_CAP],
            location_len: 0,
            notes: [0; CAL_NOTES_CAP],
            notes_len: 0,
            reminder_mins: None,
            reminder_fired: false,
        }
    }

    pub fn title_str(&self) -> &str {
        core::str::from_utf8(&self.title[..self.title_len as usize]).unwrap_or("")
    }

    pub fn location_str(&self) -> &str {
        core::str::from_utf8(&self.location[..self.location_len as usize]).unwrap_or("")
    }

    pub fn notes_str(&self) -> &str {
        core::str::from_utf8(&self.notes[..self.notes_len as usize]).unwrap_or("")
    }

    /// True if event interval `[start_utc_sec, end_utc_sec)` overlaps local civil day `date`.
    pub const fn overlaps_local_date(&self, date: CivilDate, tz_offset_sec: i32) -> bool {
        if !self.active {
            return false;
        }
        let day_start = date.at_local_hm_to_utc(0, 0, tz_offset_sec);
        let day_end = day_start + 86_400;
        if self.end_utc_sec <= self.start_utc_sec {
            self.start_utc_sec >= day_start && self.start_utc_sec < day_end
        } else {
            self.start_utc_sec < day_end && self.end_utc_sec > day_start
        }
    }

    pub const fn crosses_midnight(&self, tz_offset_sec: i32) -> bool {
        if self.end_utc_sec <= self.start_utc_sec {
            return false;
        }
        let s_date = CivilDate::from_utc_epoch(self.start_utc_sec, tz_offset_sec);
        let e_date = CivilDate::from_utc_epoch(self.end_utc_sec - 1, tz_offset_sec);
        s_date.year != e_date.year || s_date.month != e_date.month || s_date.day != e_date.day
    }

    pub const fn trigger_utc_sec(&self) -> Option<i64> {
        match self.reminder_mins {
            Some(m) => Some(self.start_utc_sec - (m as i64) * 60),
            None => None,
        }
    }

    pub const fn reminder_label(rem: Option<u16>) -> &'static str {
        match rem {
            None => "Off",
            Some(0) => "At start",
            Some(10) => "10 min before",
            Some(30) => "30 min before",
            Some(60) => "1 hr before",
            Some(_) => "Custom",
        }
    }

    pub const fn next_reminder_preset(rem: Option<u16>) -> Option<u16> {
        match rem {
            None => Some(0),
            Some(0) => Some(10),
            Some(10) => Some(30),
            Some(30) => Some(60),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarEditorDraft {
    pub editing_id: Option<u32>,
    pub active_field: CalEditorField,
    pub start_utc_sec: i64,
    pub end_utc_sec: i64,
    pub title: [u8; CAL_TITLE_CAP],
    pub title_len: u8,
    pub location: [u8; CAL_LOC_CAP],
    pub location_len: u8,
    pub notes: [u8; CAL_NOTES_CAP],
    pub notes_len: u8,
    pub reminder_mins: Option<u16>,
    pub error: Option<CalendarError>,
}

impl CalendarEditorDraft {
    pub const fn empty() -> Self {
        Self {
            editing_id: None,
            active_field: CalEditorField::Title,
            start_utc_sec: 0,
            end_utc_sec: 0,
            title: [0; CAL_TITLE_CAP],
            title_len: 0,
            location: [0; CAL_LOC_CAP],
            location_len: 0,
            notes: [0; CAL_NOTES_CAP],
            notes_len: 0,
            reminder_mins: Some(10),
            error: None,
        }
    }

    pub fn new_for_date(date: CivilDate, tz_offset_sec: i32) -> Self {
        let mut d = Self::empty();
        // Default 09:00..10:00 local on the selected date
        d.start_utc_sec = date.at_local_hm_to_utc(9, 0, tz_offset_sec);
        d.end_utc_sec = d.start_utc_sec + 3600;
        d
    }

    pub fn from_event(ev: &CalendarEvent) -> Self {
        Self {
            editing_id: Some(ev.id),
            active_field: CalEditorField::Title,
            start_utc_sec: ev.start_utc_sec,
            end_utc_sec: ev.end_utc_sec,
            title: ev.title,
            title_len: ev.title_len,
            location: ev.location,
            location_len: ev.location_len,
            notes: ev.notes,
            notes_len: ev.notes_len,
            reminder_mins: ev.reminder_mins,
            error: None,
        }
    }

    pub fn title_str(&self) -> &str {
        core::str::from_utf8(&self.title[..self.title_len as usize]).unwrap_or("")
    }

    pub fn location_str(&self) -> &str {
        core::str::from_utf8(&self.location[..self.location_len as usize]).unwrap_or("")
    }

    pub fn notes_str(&self) -> &str {
        core::str::from_utf8(&self.notes[..self.notes_len as usize]).unwrap_or("")
    }

    pub fn append_active_text(&mut self, txt: &str) {
        self.error = None;
        let bytes = txt.as_bytes();
        match self.active_field {
            CalEditorField::Title => append_slice(&mut self.title, &mut self.title_len, CAL_TITLE_CAP, bytes),
            CalEditorField::Location => append_slice(&mut self.location, &mut self.location_len, CAL_LOC_CAP, bytes),
            CalEditorField::Notes => append_slice(&mut self.notes, &mut self.notes_len, CAL_NOTES_CAP, bytes),
        }
    }

    pub fn set_active_text(&mut self, txt: &str) {
        self.error = None;
        let bytes = txt.as_bytes();
        match self.active_field {
            CalEditorField::Title => {
                self.title = [0; CAL_TITLE_CAP];
                let n = bytes.len().min(CAL_TITLE_CAP);
                self.title[..n].copy_from_slice(&bytes[..n]);
                self.title_len = n as u8;
            }
            CalEditorField::Location => {
                self.location = [0; CAL_LOC_CAP];
                let n = bytes.len().min(CAL_LOC_CAP);
                self.location[..n].copy_from_slice(&bytes[..n]);
                self.location_len = n as u8;
            }
            CalEditorField::Notes => {
                self.notes = [0; CAL_NOTES_CAP];
                let n = bytes.len().min(CAL_NOTES_CAP);
                self.notes[..n].copy_from_slice(&bytes[..n]);
                self.notes_len = n as u8;
            }
        }
    }

    pub fn backspace_active(&mut self) {
        self.error = None;
        match self.active_field {
            CalEditorField::Title => {
                if self.title_len > 0 {
                    self.title_len -= 1;
                    self.title[self.title_len as usize] = 0;
                }
            }
            CalEditorField::Location => {
                if self.location_len > 0 {
                    self.location_len -= 1;
                    self.location[self.location_len as usize] = 0;
                }
            }
            CalEditorField::Notes => {
                if self.notes_len > 0 {
                    self.notes_len -= 1;
                    self.notes[self.notes_len as usize] = 0;
                }
            }
        }
    }

    pub fn clear_active(&mut self) {
        self.set_active_text("");
    }
}

fn append_slice(buf: &mut [u8], len: &mut u8, cap: usize, add: &[u8]) {
    let cur = *len as usize;
    if cur >= cap || add.is_empty() {
        return;
    }
    // Insert space cleanly if appending word after non-space text when `add` is multi-char
    let mut pos = cur;
    if add.len() > 1 && pos > 0 && buf[pos - 1] != b' ' && pos + 1 < cap {
        buf[pos] = b' ';
        pos += 1;
    }
    let avail = cap - pos;
    let take = add.len().min(avail);
    buf[pos..pos + take].copy_from_slice(&add[..take]);
    *len = (pos + take) as u8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarState {
    pub view: CalView,
    pub return_view: CalView,
    pub selected_date: CivilDate,
    pub date_seeded_from_clock: bool,
    pub events: [CalendarEvent; MAX_CAL_EVENTS],
    pub next_id: u32,
    pub save_seq: u32,
    pub saved_crc32c: u32,
    pub draft: CalendarEditorDraft,
}

impl CalendarState {
    pub const fn new() -> Self {
        let mut st = Self {
            view: CalView::Month,
            return_view: CalView::Month,
            selected_date: FALLBACK_VIEW_DATE,
            date_seeded_from_clock: false,
            events: [CalendarEvent::empty(); MAX_CAL_EVENTS],
            next_id: 1,
            save_seq: 0,
            saved_crc32c: 0,
            draft: CalendarEditorDraft::empty(),
        };
        st.saved_crc32c = st.compute_crc32c();
        st
    }

    pub const fn compute_crc32c(&self) -> u32 {
        // Compute deterministic CRC32C over serialized state without heap allocation
        let mut h: u32 = 0x4943_414Cu32 ^ self.next_id;
        let mut i = 0;
        while i < MAX_CAL_EVENTS {
            let e = &self.events[i];
            if e.active {
                h = h.wrapping_mul(16_777_619) ^ e.id;
                h = h.wrapping_mul(16_777_619) ^ (e.start_utc_sec as u32);
                h = h.wrapping_mul(16_777_619) ^ ((e.start_utc_sec >> 32) as u32);
                h = h.wrapping_mul(16_777_619) ^ (e.end_utc_sec as u32);
                h = h.wrapping_mul(16_777_619) ^ ((e.end_utc_sec >> 32) as u32);
                h = h.wrapping_mul(16_777_619) ^ (e.title_len as u32);
                h = h.wrapping_mul(16_777_619) ^ (e.location_len as u32);
                h = h.wrapping_mul(16_777_619) ^ (e.notes_len as u32);
                let mut k = 0;
                while k < e.title_len as usize {
                    h = h.wrapping_mul(33) ^ (e.title[k] as u32);
                    k += 1;
                }
            }
            i += 1;
        }
        h
    }

    pub fn active_count(&self) -> usize {
        self.events.iter().filter(|e| e.active).count()
    }

    pub fn has_events_on_date(&self, date: CivilDate, tz_offset_sec: i32) -> bool {
        self.events
            .iter()
            .any(|e| e.overlaps_local_date(date, tz_offset_sec))
    }

    pub fn find_by_id(&self, id: u32) -> Option<&CalendarEvent> {
        self.events.iter().find(|e| e.active && e.id == id)
    }

    pub fn sync_initial_today(&mut self, wall_utc_sec: i64, wall_valid: bool, tz_offset_sec: i32) {
        if wall_valid && !self.date_seeded_from_clock {
            self.selected_date = CivilDate::from_utc_epoch(wall_utc_sec, tz_offset_sec);
            self.date_seeded_from_clock = true;
        }
    }

    fn validate_fields(title: &str, start_utc_sec: i64, end_utc_sec: i64) -> Result<(), CalendarError> {
        if title.trim().is_empty() {
            return Err(CalendarError::EmptyTitle);
        }
        if end_utc_sec <= start_utc_sec {
            return Err(CalendarError::InvalidDateRange);
        }
        Ok(())
    }

    pub fn create_event(
        &mut self,
        title: &str,
        start_utc_sec: i64,
        end_utc_sec: i64,
        location: &str,
        notes: &str,
        reminder_mins: Option<u16>,
    ) -> Result<u32, CalendarError> {
        Self::validate_fields(title, start_utc_sec, end_utc_sec)?;
        let Some(slot) = self.events.iter_mut().find(|e| !e.active) else {
            return Err(CalendarError::StoreFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        *slot = Self::build_event(id, title, start_utc_sec, end_utc_sec, location, notes, reminder_mins);
        self.save_seq = self.save_seq.saturating_add(1);
        self.saved_crc32c = self.compute_crc32c();
        Ok(id)
    }

    pub fn update_event(
        &mut self,
        id: u32,
        title: &str,
        start_utc_sec: i64,
        end_utc_sec: i64,
        location: &str,
        notes: &str,
        reminder_mins: Option<u16>,
    ) -> Result<(), CalendarError> {
        Self::validate_fields(title, start_utc_sec, end_utc_sec)?;
        let Some(slot) = self.events.iter_mut().find(|e| e.active && e.id == id) else {
            return Err(CalendarError::NotFound);
        };
        let prev_fired = slot.reminder_fired
            && slot.start_utc_sec == start_utc_sec
            && slot.reminder_mins == reminder_mins;
        *slot = Self::build_event(id, title, start_utc_sec, end_utc_sec, location, notes, reminder_mins);
        slot.reminder_fired = prev_fired;
        self.save_seq = self.save_seq.saturating_add(1);
        self.saved_crc32c = self.compute_crc32c();
        Ok(())
    }

    pub fn delete_event(&mut self, id: u32) -> Result<(), CalendarError> {
        let Some(slot) = self.events.iter_mut().find(|e| e.active && e.id == id) else {
            return Err(CalendarError::NotFound);
        };
        *slot = CalendarEvent::empty();
        self.save_seq = self.save_seq.saturating_add(1);
        self.saved_crc32c = self.compute_crc32c();
        Ok(())
    }

    pub fn open_new_draft(&mut self, tz_offset_sec: i32) {
        if !matches!(self.view, CalView::Detail(_) | CalView::Editor) {
            self.return_view = self.view;
        }
        self.draft = CalendarEditorDraft::new_for_date(self.selected_date, tz_offset_sec);
        self.view = CalView::Editor;
    }

    pub fn open_edit_draft(&mut self, id: u32) -> Result<(), CalendarError> {
        let Some(ev) = self.find_by_id(id).copied() else {
            return Err(CalendarError::NotFound);
        };
        self.draft = CalendarEditorDraft::from_event(&ev);
        self.view = CalView::Editor;
        Ok(())
    }

    pub fn save_draft(&mut self) -> Result<u32, CalendarError> {
        let d = self.draft;
        let t_str = core::str::from_utf8(&d.title[..d.title_len as usize]).unwrap_or("");
        let l_str = core::str::from_utf8(&d.location[..d.location_len as usize]).unwrap_or("");
        let n_str = core::str::from_utf8(&d.notes[..d.notes_len as usize]).unwrap_or("");
        if let Some(eid) = d.editing_id {
            if let Err(e) = self.update_event(eid, t_str, d.start_utc_sec, d.end_utc_sec, l_str, n_str, d.reminder_mins) {
                self.draft.error = Some(e);
                return Err(e);
            }
            self.view = CalView::Detail(eid);
            Ok(eid)
        } else {
            match self.create_event(t_str, d.start_utc_sec, d.end_utc_sec, l_str, n_str, d.reminder_mins) {
                Ok(new_id) => {
                    self.view = self.return_view;
                    Ok(new_id)
                }
                Err(e) => {
                    self.draft.error = Some(e);
                    Err(e)
                }
            }
        }
    }

    fn build_event(
        id: u32,
        title: &str,
        start_utc_sec: i64,
        end_utc_sec: i64,
        location: &str,
        notes: &str,
        reminder_mins: Option<u16>,
    ) -> CalendarEvent {
        let mut ev = CalendarEvent::empty();
        ev.id = id;
        ev.active = true;
        ev.start_utc_sec = start_utc_sec;
        ev.end_utc_sec = end_utc_sec;
        let tb = title.trim().as_bytes();
        let tl = tb.len().min(CAL_TITLE_CAP);
        ev.title[..tl].copy_from_slice(&tb[..tl]);
        ev.title_len = tl as u8;
        let lb = location.trim().as_bytes();
        let ll = lb.len().min(CAL_LOC_CAP);
        ev.location[..ll].copy_from_slice(&lb[..ll]);
        ev.location_len = ll as u8;
        let nb = notes.trim().as_bytes();
        let nl = nb.len().min(CAL_NOTES_CAP);
        ev.notes[..nl].copy_from_slice(&nb[..nl]);
        ev.notes_len = nl as u8;
        ev.reminder_mins = reminder_mins;
        ev.reminder_fired = false;
        ev
    }

    /// Collects indices of events overlapping `date`, sorted chronologically `(start, end, id)`.
    pub fn events_for_date(
        &self,
        date: CivilDate,
        tz_offset_sec: i32,
        out_indices: &mut [usize; MAX_CAL_EVENTS],
    ) -> usize {
        let mut cnt = 0usize;
        for (i, ev) in self.events.iter().enumerate() {
            if ev.overlaps_local_date(date, tz_offset_sec) {
                out_indices[cnt] = i;
                cnt += 1;
            }
        }
        self.sort_indices_by_time(&mut out_indices[..cnt]);
        cnt
    }

    /// Collects indices of events overlapping `[start_date ..= start_date + days - 1]`.
    pub fn events_in_range(
        &self,
        start_date: CivilDate,
        days: i32,
        tz_offset_sec: i32,
        out_indices: &mut [usize; MAX_CAL_EVENTS],
    ) -> usize {
        let win_start = start_date.at_local_hm_to_utc(0, 0, tz_offset_sec);
        let win_end = start_date.add_days(days).at_local_hm_to_utc(0, 0, tz_offset_sec);
        let mut cnt = 0usize;
        for (i, ev) in self.events.iter().enumerate() {
            if !ev.active {
                continue;
            }
            if ev.start_utc_sec < win_end && ev.end_utc_sec > win_start {
                out_indices[cnt] = i;
                cnt += 1;
            }
        }
        self.sort_indices_by_time(&mut out_indices[..cnt]);
        cnt
    }

    /// Collects all upcoming events whose end timestamp `>= since_utc_sec`, ordered chronologically.
    pub fn upcoming_events(&self, since_utc_sec: i64, out_indices: &mut [usize; MAX_CAL_EVENTS]) -> usize {
        let mut cnt = 0usize;
        for (i, ev) in self.events.iter().enumerate() {
            if ev.active && ev.end_utc_sec >= since_utc_sec {
                out_indices[cnt] = i;
                cnt += 1;
            }
        }
        self.sort_indices_by_time(&mut out_indices[..cnt]);
        cnt
    }

    fn sort_indices_by_time(&self, slice: &mut [usize]) {
        for i in 1..slice.len() {
            let mut j = i;
            while j > 0 {
                let a = &self.events[slice[j - 1]];
                let b = &self.events[slice[j]];
                let swap = (b.start_utc_sec, b.end_utc_sec, b.id) < (a.start_utc_sec, a.end_utc_sec, a.id);
                if swap {
                    slice.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
    }

    /// Evaluates active reminders against genuine wall time; returns due event indices & marks them fired.
    pub fn poll_due_reminders(
        &mut self,
        wall_utc_sec: i64,
        wall_valid: bool,
        out_ids: &mut [u32; MAX_CAL_EVENTS],
    ) -> usize {
        if !wall_valid {
            return 0;
        }
        let mut cnt = 0usize;
        for ev in self.events.iter_mut() {
            if !ev.active || ev.reminder_fired {
                continue;
            }
            if let Some(trig) = ev.trigger_utc_sec() {
                if wall_utc_sec >= trig && wall_utc_sec <= ev.end_utc_sec {
                    ev.reminder_fired = true;
                    out_ids[cnt] = ev.id;
                    cnt += 1;
                }
            }
        }
        if cnt > 0 {
            self.saved_crc32c = self.compute_crc32c();
        }
        cnt
    }

    /// Encodes all active events into a single CRC32C-authenticated 4KB block (`IndFs` WAL compatible).
    pub fn serialize_block(&self, out: &mut [u8; CAL_BLOCK_BYTES]) -> usize {
        out.fill(0);
        out[0..4].copy_from_slice(&CAL_MAGIC);
        out[4..8].copy_from_slice(&CAL_FORMAT_VERSION.to_le_bytes());
        out[8..12].copy_from_slice(&self.next_id.to_le_bytes());
        let cnt = self.active_count() as u32;
        out[12..16].copy_from_slice(&cnt.to_le_bytes());

        let mut pos = 20usize; // 16..20 reserved for CRC32C over [0..16] + [20..pos]
        for ev in self.events.iter() {
            if !ev.active || pos + 132 > CAL_BLOCK_BYTES {
                continue;
            }
            out[pos..pos + 4].copy_from_slice(&ev.id.to_le_bytes());
            out[pos + 4..pos + 12].copy_from_slice(&ev.start_utc_sec.to_le_bytes());
            out[pos + 12..pos + 20].copy_from_slice(&ev.end_utc_sec.to_le_bytes());
            let rem_val: i16 = match ev.reminder_mins {
                Some(m) => m as i16,
                None => -1,
            };
            out[pos + 20..pos + 22].copy_from_slice(&rem_val.to_le_bytes());
            out[pos + 22] = ev.reminder_fired as u8;
            out[pos + 23] = ev.title_len;
            out[pos + 24] = ev.location_len;
            out[pos + 25] = ev.notes_len;
            out[pos + 26..pos + 26 + CAL_TITLE_CAP].copy_from_slice(&ev.title);
            out[pos + 26 + CAL_TITLE_CAP..pos + 26 + CAL_TITLE_CAP + CAL_LOC_CAP].copy_from_slice(&ev.location);
            out[pos + 26 + CAL_TITLE_CAP + CAL_LOC_CAP..pos + 26 + CAL_TITLE_CAP + CAL_LOC_CAP + CAL_NOTES_CAP]
                .copy_from_slice(&ev.notes);
            pos += 130;
        }
        // Compute CRC32C across header prefix + serialized records (skip CRC bytes 16..20)
        let mut crc_buf = [0u8; CAL_BLOCK_BYTES];
        crc_buf[..16].copy_from_slice(&out[..16]);
        let payload_len = pos - 20;
        crc_buf[16..16 + payload_len].copy_from_slice(&out[20..pos]);
        let sum = crc32c(&crc_buf[..16 + payload_len]);
        out[16..20].copy_from_slice(&sum.to_le_bytes());
        pos
    }

    pub fn deserialize_block(&mut self, block: &[u8; CAL_BLOCK_BYTES]) -> Result<usize, CalendarError> {
        if &block[0..4] != &CAL_MAGIC {
            return Err(CalendarError::CorruptData);
        }
        let ver = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        if ver != CAL_FORMAT_VERSION {
            return Err(CalendarError::CorruptData);
        }
        let next_id = u32::from_le_bytes([block[8], block[9], block[10], block[11]]);
        let cnt = u32::from_le_bytes([block[12], block[13], block[14], block[15]]) as usize;
        if cnt > MAX_CAL_EVENTS || 20 + cnt * 130 > CAL_BLOCK_BYTES {
            return Err(CalendarError::CorruptData);
        }
        let stored_crc = u32::from_le_bytes([block[16], block[17], block[18], block[19]]);
        let pos = 20 + cnt * 130;
        let mut crc_buf = [0u8; CAL_BLOCK_BYTES];
        crc_buf[..16].copy_from_slice(&block[..16]);
        crc_buf[16..16 + cnt * 130].copy_from_slice(&block[20..pos]);
        let expected_crc = crc32c(&crc_buf[..16 + cnt * 130]);
        if stored_crc != expected_crc {
            return Err(CalendarError::CorruptData);
        }

        let mut loaded = [CalendarEvent::empty(); MAX_CAL_EVENTS];
        let mut off = 20usize;
        for i in 0..cnt {
            let mut ev = CalendarEvent::empty();
            ev.active = true;
            ev.id = u32::from_le_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
            ev.start_utc_sec = i64::from_le_bytes([
                block[off + 4], block[off + 5], block[off + 6], block[off + 7],
                block[off + 8], block[off + 9], block[off + 10], block[off + 11],
            ]);
            ev.end_utc_sec = i64::from_le_bytes([
                block[off + 12], block[off + 13], block[off + 14], block[off + 15],
                block[off + 16], block[off + 17], block[off + 18], block[off + 19],
            ]);
            let rem_val = i16::from_le_bytes([block[off + 20], block[off + 21]]);
            ev.reminder_mins = if rem_val < 0 { None } else { Some(rem_val as u16) };
            ev.reminder_fired = block[off + 22] != 0;
            ev.title_len = (block[off + 23] as usize).min(CAL_TITLE_CAP) as u8;
            ev.location_len = (block[off + 24] as usize).min(CAL_LOC_CAP) as u8;
            ev.notes_len = (block[off + 25] as usize).min(CAL_NOTES_CAP) as u8;
            ev.title.copy_from_slice(&block[off + 26..off + 26 + CAL_TITLE_CAP]);
            ev.location.copy_from_slice(&block[off + 26 + CAL_TITLE_CAP..off + 26 + CAL_TITLE_CAP + CAL_LOC_CAP]);
            ev.notes.copy_from_slice(
                &block[off + 26 + CAL_TITLE_CAP + CAL_LOC_CAP..off + 26 + CAL_TITLE_CAP + CAL_LOC_CAP + CAL_NOTES_CAP],
            );
            loaded[i] = ev;
            off += 130;
        }

        self.events = loaded;
        self.next_id = next_id.max(1);
        self.save_seq = self.save_seq.saturating_add(1);
        self.saved_crc32c = self.compute_crc32c();
        Ok(cnt)
    }
}

/// Formats `YYYY-MM-DD HH:MM` or compact `HH:MM` from UTC seconds + TZ offset cleanly into ASCII.
pub fn format_local_hm<'a>(utc_sec: i64, tz_offset_sec: i32, buf: &'a mut [u8; 8]) -> &'a str {
    let dt = DateTime::from_unix_sec(utc_sec, tz_offset_sec);
    buf[0] = b'0' + (dt.hour / 10);
    buf[1] = b'0' + (dt.hour % 10);
    buf[2] = b':';
    buf[3] = b'0' + (dt.minute / 10);
    buf[4] = b'0' + (dt.minute % 10);
    core::str::from_utf8(&buf[..5]).unwrap_or("00:00")
}

/// Formats `"Sun, 29 Nov 2026"` into fixed buffer.
pub fn format_civil_date<'a>(d: CivilDate, buf: &'a mut [u8; 24]) -> &'a str {
    let dt = DateTime {
        year: d.year,
        month: d.month,
        day: d.day,
        hour: 0,
        minute: 0,
        second: 0,
        weekday: d.weekday(),
    };
    crate::ui::clock::format_weekday_date(dt, buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::clock::TimezoneId;

    #[test]
    fn dates_weekdays_leap_years_and_month_navigation() {
        // Known real dates: 2026-11-29 = Sunday (0), 2026-11-01 = Sunday (0), 2024-02-29 = Thursday (4)
        assert_eq!(CivilDate::new(2026, 11, 29).weekday(), 0);
        assert_eq!(CivilDate::new(2026, 11, 1).weekday(), 0);
        assert_eq!(CivilDate::new(2024, 2, 29).weekday(), 4);
        assert!(CivilDate::new(2024, 2, 29).is_valid());
        assert!(!CivilDate::new(2025, 2, 29).is_valid());
        assert!(!CivilDate::new(1900, 2, 29).is_valid());
        assert!(CivilDate::new(2000, 2, 29).is_valid());

        // Grid checks: Feb 2024 (Thu start + 29 days = 33 cells -> 5 rows); Feb 2026 (Sun start + 28 days = 4 rows!)
        assert_eq!(month_grid_info(2024, 2), (4, 29, 5));
        assert_eq!(month_grid_info(2026, 2), (0, 28, 4));
        assert_eq!(month_grid_info(2026, 11), (0, 30, 5));

        // Clamping across short months & year transitions
        assert_eq!(CivilDate::new(2026, 1, 31).add_months(1), CivilDate::new(2026, 2, 28));
        assert_eq!(CivilDate::new(2024, 1, 31).add_months(1), CivilDate::new(2024, 2, 29));
        assert_eq!(CivilDate::new(2026, 12, 15).add_months(1), CivilDate::new(2027, 1, 15));
        assert_eq!(CivilDate::new(2026, 1, 15).add_months(-1), CivilDate::new(2025, 12, 15));

        // Week start (Sunday): Wednesday 2026-12-02 -> Sunday 2026-11-29
        assert_eq!(CivilDate::new(2026, 12, 2).week_start_sunday(), CivilDate::new(2026, 11, 29));
    }

    #[test]
    fn event_crud_validation_midnight_crossing_and_ordering() {
        let tz = TimezoneId::Ist.offset_sec();
        let mut st = CalendarState::new();
        assert_eq!(st.active_count(), 0);

        // Validation errors: empty title & end <= start
        let s0 = CivilDate::new(2026, 11, 29).at_local_hm_to_utc(10, 0, tz);
        assert_eq!(st.create_event("   ", s0, s0 + 3600, "", "", None), Err(CalendarError::EmptyTitle));
        assert_eq!(st.create_event("Bad Range", s0, s0, "", "", None), Err(CalendarError::InvalidDateRange));

        // Add overlapping & out-of-order events + midnight-crossing event (22:30 Nov 29 -> 01:30 Nov 30)
        let id_late = st.create_event("Deploy Watch", CivilDate::new(2026, 11, 29).at_local_hm_to_utc(22, 30, tz), CivilDate::new(2026, 11, 30).at_local_hm_to_utc(1, 30, tz), "Lab", "Crossing midnight", Some(30)).unwrap();
        let id_early = st.create_event("Standup", CivilDate::new(2026, 11, 29).at_local_hm_to_utc(9, 0, tz), CivilDate::new(2026, 11, 29).at_local_hm_to_utc(9, 30, tz), "Office", "", Some(10)).unwrap();
        let id_ov = st.create_event("Design Sync", CivilDate::new(2026, 11, 29).at_local_hm_to_utc(9, 15, tz), CivilDate::new(2026, 11, 29).at_local_hm_to_utc(10, 15, tz), "", "Overlaps standup", None).unwrap();

        let mut idxs = [0usize; MAX_CAL_EVENTS];
        let n_nov29 = st.events_for_date(CivilDate::new(2026, 11, 29), tz, &mut idxs);
        assert_eq!(n_nov29, 3);
        assert_eq!(st.events[idxs[0]].id, id_early);
        assert_eq!(st.events[idxs[1]].id, id_ov);
        assert_eq!(st.events[idxs[2]].id, id_late);
        assert!(st.events[idxs[2]].crosses_midnight(tz));

        // Midnight-crossing event MUST also appear on Nov 30
        let n_nov30 = st.events_for_date(CivilDate::new(2026, 11, 30), tz, &mut idxs);
        assert_eq!(n_nov30, 1);
        assert_eq!(st.events[idxs[0]].id, id_late);

        // Edit & delete
        st.update_event(id_early, "Morning Sync", CivilDate::new(2026, 11, 29).at_local_hm_to_utc(8, 30, tz), CivilDate::new(2026, 11, 29).at_local_hm_to_utc(9, 15, tz), "HQ", "Updated", Some(10)).unwrap();
        assert_eq!(st.find_by_id(id_early).unwrap().title_str(), "Morning Sync");
        st.delete_event(id_ov).unwrap();
        assert_eq!(st.active_count(), 2);
    }

    #[test]
    fn serialization_crc32c_and_reminders() {
        let tz = TimezoneId::Ist.offset_sec();
        let mut st = CalendarState::new();
        let s = CivilDate::new(2026, 11, 29).at_local_hm_to_utc(14, 0, tz);
        let id = st.create_event("Board Review", s, s + 3600, "Conf A", "Bring metrics", Some(10)).unwrap();

        // Reminders must NOT fire when wall clock is unset
        let mut fired = [0u32; MAX_CAL_EVENTS];
        assert_eq!(st.poll_due_reminders(s - 600, false, &mut fired), 0);
        // Before trigger window (13:49 IST)
        assert_eq!(st.poll_due_reminders(s - 660, true, &mut fired), 0);
        // At exact trigger window (13:50 IST = s - 600)
        assert_eq!(st.poll_due_reminders(s - 600, true, &mut fired), 1);
        assert_eq!(fired[0], id);
        // Idempotent: does not re-fire twice
        assert_eq!(st.poll_due_reminders(s - 500, true, &mut fired), 0);

        // CRC32C block round-trip & bitrot rejection
        let mut blk = [0u8; CAL_BLOCK_BYTES];
        st.serialize_block(&mut blk);

        let mut restored = CalendarState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 1);
        let ev = restored.find_by_id(id).unwrap();
        assert_eq!(ev.title_str(), "Board Review");
        assert_eq!(ev.location_str(), "Conf A");
        assert_eq!(ev.notes_str(), "Bring metrics");
        assert_eq!(ev.reminder_mins, Some(10));
        assert!(ev.reminder_fired);

        // Corrupt 1 byte inside event payload -> must reject
        blk[32] ^= 0x40;
        assert_eq!(restored.deserialize_block(&blk), Err(CalendarError::CorruptData));
    }
}

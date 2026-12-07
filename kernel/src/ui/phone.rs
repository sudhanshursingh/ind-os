//! Native Phone / Dialer Application State, Keypad, Call Log & Persistence (`C2`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Integrates with `ContactsState` (name lookup) and shared `services::telephony`.

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};
use crate::ui::contacts::ContactsState;

pub const MAX_CALL_LOG: usize = 10;
pub const DIAL_BUF_CAP: usize = 20;
pub const CALLS_BLOCK_BYTES: usize = 4096;
pub const CALLS_MAGIC: [u8; 4] = *b"ICAL";
pub const CALLS_FORMAT_VER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneTab {
    Keypad = 0,
    Recents = 1,
    Favorites = 2,
    Contacts = 3,
}

impl PhoneTab {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Favorites => "Favorites",
            Self::Recents => "Recents",
            Self::Contacts => "Contacts",
            Self::Keypad => "Keypad",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDirection {
    Outgoing = 0,
    Incoming = 1,
    Missed = 2,
    FailedOffline = 3,
}

impl CallDirection {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::Incoming,
            2 => Self::Missed,
            3 => Self::FailedOffline,
            _ => Self::Outgoing,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Outgoing => "Outgoing",
            Self::Incoming => "Incoming",
            Self::Missed => "Missed",
            Self::FailedOffline => "Failed (Offline)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallLogEntry {
    pub id: u32,
    pub active: bool,
    pub number: [u8; DIAL_BUF_CAP],
    pub number_len: u8,
    pub direction: CallDirection,
    pub duration_sec: u16,
    pub timestamp_sec: i64,
}

impl CallLogEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            number: [0; DIAL_BUF_CAP],
            number_len: 0,
            direction: CallDirection::Outgoing,
            duration_sec: 0,
            timestamp_sec: 0,
        }
    }

    pub fn number_str(&self) -> &str {
        core::str::from_utf8(&self.number[..self.number_len as usize]).unwrap_or("")
    }
}

pub struct PhoneAppState {
    pub tab: PhoneTab,
    pub dial_buf: [u8; DIAL_BUF_CAP],
    pub dial_len: usize,
    pub in_call: bool,
    pub call_muted: bool,
    pub speaker_on: bool,
    pub call_elapsed_sec: u16,
    pub logs: [CallLogEntry; MAX_CALL_LOG],
    pub next_log_id: u32,
    pub last_error: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl PhoneAppState {
    pub const fn new() -> Self {
        Self {
            tab: PhoneTab::Keypad,
            dial_buf: [0; DIAL_BUF_CAP],
            dial_len: 0,
            in_call: false,
            call_muted: false,
            speaker_on: false,
            call_elapsed_sec: 0,
            logs: [CallLogEntry::empty(); MAX_CALL_LOG],
            next_log_id: 1,
            last_error: None,
            saved_crc32c: 0,
        }
    }

    pub fn dial_str(&self) -> &str {
        core::str::from_utf8(&self.dial_buf[..self.dial_len]).unwrap_or("")
    }

    pub fn push_dial_char(&mut self, ch: u8) {
        if self.dial_len >= DIAL_BUF_CAP {
            return;
        }
        if matches!(ch, b'0'..=b'9' | b'+' | b'*' | b'#') {
            self.dial_buf[self.dial_len] = ch;
            self.dial_len += 1;
            self.last_error = None;
        }
    }

    pub fn pop_dial_char(&mut self) {
        if self.dial_len > 0 {
            self.dial_len -= 1;
            self.dial_buf[self.dial_len] = 0;
        }
        self.last_error = None;
    }

    pub fn set_dial_number(&mut self, num: &str) {
        self.dial_buf.fill(0);
        self.dial_len = 0;
        for &b in num.as_bytes() {
            self.push_dial_char(b);
        }
    }

    pub fn log_count(&self) -> usize {
        self.logs.iter().filter(|l| l.active).count()
    }

    pub fn resolve_contact_name<'a>(contacts: &'a ContactsState, number: &str) -> Option<&'a str> {
        let q = number.trim();
        if q.is_empty() {
            return None;
        }
        contacts
            .entries
            .iter()
            .find(|c| c.active && !c.phone_str().is_empty() && c.phone_str() == q)
            .map(|c| c.name_str())
    }

    pub fn record_call(
        &mut self,
        number: &str,
        dir: CallDirection,
        duration_sec: u16,
        timestamp_sec: i64,
    ) -> u32 {
        let id = self.next_log_id.max(1);
        self.next_log_id = id.saturating_add(1).max(1);
        let slot = self
            .logs
            .iter()
            .position(|l| !l.active)
            .unwrap_or_else(|| {
                let mut oldest = 0usize;
                for i in 1..MAX_CALL_LOG {
                    if self.logs[i].id < self.logs[oldest].id {
                        oldest = i;
                    }
                }
                oldest
            });
        let mut entry = CallLogEntry::empty();
        entry.id = id;
        entry.active = true;
        let nb = number.trim().as_bytes();
        let nl = nb.len().min(DIAL_BUF_CAP);
        entry.number[..nl].copy_from_slice(&nb[..nl]);
        entry.number_len = nl as u8;
        entry.direction = dir;
        entry.duration_sec = duration_sec;
        entry.timestamp_sec = timestamp_sec;
        self.logs[slot] = entry;
        id
    }

    pub fn clear_log(&mut self) {
        self.logs = [CallLogEntry::empty(); MAX_CALL_LOG];
    }

    pub fn serialize_block(&mut self, out: &mut [u8; CALLS_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let mut p = UI_BLOCK_HDR_LEN;
        out[p..p + 4].copy_from_slice(&self.next_log_id.to_le_bytes());
        let cnt = self.log_count() as u32;
        out[p + 4..p + 8].copy_from_slice(&cnt.to_le_bytes());
        p += 8;
        for l in self.logs.iter() {
            if !l.active || p + 40 > CALLS_BLOCK_BYTES {
                continue;
            }
            out[p..p + 4].copy_from_slice(&l.id.to_le_bytes());
            out[p + 4] = l.direction.code();
            out[p + 5] = l.number_len;
            out[p + 6..p + 8].copy_from_slice(&l.duration_sec.to_le_bytes());
            out[p + 8..p + 16].copy_from_slice(&l.timestamp_sec.to_le_bytes());
            out[p + 16..p + 36].copy_from_slice(&l.number);
            p += 40;
        }
        let payload_len = p - UI_BLOCK_HDR_LEN;
        let _ = seal_ui_block([CALLS_MAGIC[0], CALLS_MAGIC[1], CALLS_MAGIC[2], CALLS_MAGIC[3]], CALLS_FORMAT_VER, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; CALLS_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let p = verify_ui_block([CALLS_MAGIC[0], CALLS_MAGIC[1], CALLS_MAGIC[2], CALLS_MAGIC[3]], CALLS_FORMAT_VER, blk)
            .ok_or("calls_crc_or_magic_mismatch")?;
        if p.len() < 8 {
            return Err("calls_truncated");
        }
        self.next_log_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]).max(1);
        let count = u32::from_le_bytes([p[4], p[5], p[6], p[7]]) as usize;
        if count > MAX_CALL_LOG || 8 + count * 40 > p.len() {
            return Err("calls_count_corrupt");
        }
        self.logs = [CallLogEntry::empty(); MAX_CALL_LOG];
        for i in 0..count {
            let r = &p[8 + i * 40..8 + (i + 1) * 40];
            let mut l = CallLogEntry::empty();
            l.id = u32::from_le_bytes([r[0], r[1], r[2], r[3]]).max(1);
            l.active = true;
            l.direction = CallDirection::from_code(r[4]);
            l.number_len = r[5].min(DIAL_BUF_CAP as u8);
            l.duration_sec = u16::from_le_bytes([r[6], r[7]]);
            l.timestamp_sec = i64::from_le_bytes([r[8], r[9], r[10], r[11], r[12], r[13], r[14], r[15]]);
            l.number.copy_from_slice(&r[16..36]);
            self.logs[i] = l;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_dial_pad_and_call_log_persist_cleanly() {
        let mut ph = PhoneAppState::new();
        for ch in b"+919876543210" {
            ph.push_dial_char(*ch);
        }
        assert_eq!(ph.dial_str(), "+919876543210");
        ph.record_call("+919876543210", CallDirection::FailedOffline, 0, 1000);
        assert_eq!(ph.log_count(), 1);

        let mut blk = [0u8; CALLS_BLOCK_BYTES];
        ph.serialize_block(&mut blk);

        let mut restored = PhoneAppState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 1);
        assert_eq!(restored.logs[0].number_str(), "+919876543210");
        assert_eq!(restored.logs[0].direction, CallDirection::FailedOffline);
    }
}

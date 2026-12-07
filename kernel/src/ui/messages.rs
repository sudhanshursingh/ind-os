//! Native Messages (SMS / Thread) Application State & Persistence (`C3`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Integrates with `ContactsState`, `NotificationManager`, and `services::messaging` (QMI WMS).

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};

pub const MAX_MESSAGES: usize = 16;
pub const MSG_ADDR_CAP: usize = 20;
pub const MSG_BODY_CAP: usize = 120;
pub const MSGS_BLOCK_BYTES: usize = 4096;
pub const MSGS_MAGIC: [u8; 4] = *b"IMSG";
pub const MSGS_FORMAT_VER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessagesView {
    Threads = 0,
    ThreadDetail = 1,
    Compose = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsgField {
    Recipient = 0,
    Body = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsgDeliveryState {
    Received = 0,
    Sent = 1,
    QueuedOffline = 2,
    Failed = 3,
}

impl MsgDeliveryState {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            0 => Self::Received,
            1 => Self::Sent,
            3 => Self::Failed,
            _ => Self::QueuedOffline,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Received => "Received",
            Self::Sent => "Sent",
            Self::QueuedOffline => "Queued (Offline)",
            Self::Failed => "Delivery Failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmsMessageRecord {
    pub id: u32,
    pub active: bool,
    pub addr: [u8; MSG_ADDR_CAP],
    pub addr_len: u8,
    pub body: [u8; MSG_BODY_CAP],
    pub body_len: u8,
    pub state: MsgDeliveryState,
    pub read: bool,
    pub pdu_len: u8,
    pub timestamp_sec: i64,
}

impl SmsMessageRecord {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            addr: [0; MSG_ADDR_CAP],
            addr_len: 0,
            body: [0; MSG_BODY_CAP],
            body_len: 0,
            state: MsgDeliveryState::QueuedOffline,
            read: false,
            pdu_len: 0,
            timestamp_sec: 0,
        }
    }

    pub fn addr_str(&self) -> &str {
        core::str::from_utf8(&self.addr[..self.addr_len as usize]).unwrap_or("")
    }

    pub fn body_str(&self) -> &str {
        core::str::from_utf8(&self.body[..self.body_len as usize]).unwrap_or("")
    }
}

pub struct MessagesAppState {
    pub view: MessagesView,
    pub messages: [SmsMessageRecord; MAX_MESSAGES],
    pub selected_addr: [u8; MSG_ADDR_CAP],
    pub selected_addr_len: u8,
    pub draft_recip: [u8; MSG_ADDR_CAP],
    pub draft_recip_len: usize,
    pub draft_body: [u8; MSG_BODY_CAP],
    pub draft_body_len: usize,
    pub active_field: MsgField,
    pub next_msg_id: u32,
    pub next_msg_ref: u8,
    pub last_error: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl MessagesAppState {
    pub const fn new() -> Self {
        Self {
            view: MessagesView::Threads,
            messages: [SmsMessageRecord::empty(); MAX_MESSAGES],
            selected_addr: [0; MSG_ADDR_CAP],
            selected_addr_len: 0,
            draft_recip: [0; MSG_ADDR_CAP],
            draft_recip_len: 0,
            draft_body: [0; MSG_BODY_CAP],
            draft_body_len: 0,
            active_field: MsgField::Recipient,
            next_msg_id: 1,
            next_msg_ref: 1,
            last_error: None,
            saved_crc32c: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.messages.iter().filter(|m| m.active).count()
    }

    pub fn unread_count(&self) -> usize {
        self.messages.iter().filter(|m| m.active && !m.read && m.state == MsgDeliveryState::Received).count()
    }

    pub fn selected_addr_str(&self) -> &str {
        core::str::from_utf8(&self.selected_addr[..self.selected_addr_len as usize]).unwrap_or("")
    }

    pub fn draft_recip_str(&self) -> &str {
        core::str::from_utf8(&self.draft_recip[..self.draft_recip_len]).unwrap_or("")
    }

    pub fn draft_body_str(&self) -> &str {
        core::str::from_utf8(&self.draft_body[..self.draft_body_len]).unwrap_or("")
    }

    pub fn begin_compose(&mut self, pref_recip: Option<&str>) {
        self.view = MessagesView::Compose;
        self.draft_recip.fill(0);
        self.draft_recip_len = 0;
        self.draft_body.fill(0);
        self.draft_body_len = 0;
        self.last_error = None;
        if let Some(r) = pref_recip {
            let rb = r.as_bytes();
            let n = rb.len().min(MSG_ADDR_CAP);
            self.draft_recip[..n].copy_from_slice(&rb[..n]);
            self.draft_recip_len = n;
            self.active_field = MsgField::Body;
        } else {
            self.active_field = MsgField::Recipient;
        }
    }

    pub fn open_thread(&mut self, addr: &str) {
        let ab = addr.as_bytes();
        let n = ab.len().min(MSG_ADDR_CAP);
        self.selected_addr.fill(0);
        self.selected_addr[..n].copy_from_slice(&ab[..n]);
        self.selected_addr_len = n as u8;
        self.draft_recip.fill(0);
        self.draft_recip[..n].copy_from_slice(&ab[..n]);
        self.draft_recip_len = n;
        self.draft_body.fill(0);
        self.draft_body_len = 0;
        self.active_field = MsgField::Body;
        self.view = MessagesView::ThreadDetail;
        for m in self.messages.iter_mut() {
            if m.active && m.addr_str() == addr {
                m.read = true;
            }
        }
    }

    pub fn push_char(&mut self, ch: u8) {
        if !(0x20..=0x7E).contains(&ch) {
            return;
        }
        match self.active_field {
            MsgField::Recipient => {
                if self.draft_recip_len < MSG_ADDR_CAP {
                    self.draft_recip[self.draft_recip_len] = ch;
                    self.draft_recip_len += 1;
                }
            }
            MsgField::Body => {
                if self.draft_body_len < MSG_BODY_CAP {
                    self.draft_body[self.draft_body_len] = ch;
                    self.draft_body_len += 1;
                }
            }
        }
    }

    pub fn pop_char(&mut self) {
        match self.active_field {
            MsgField::Recipient if self.draft_recip_len > 0 => {
                self.draft_recip_len -= 1;
                self.draft_recip[self.draft_recip_len] = 0;
            }
            MsgField::Body if self.draft_body_len > 0 => {
                self.draft_body_len -= 1;
                self.draft_body[self.draft_body_len] = 0;
            }
            _ => {}
        }
    }

    pub fn clear_field(&mut self) {
        match self.active_field {
            MsgField::Recipient => {
                self.draft_recip.fill(0);
                self.draft_recip_len = 0;
            }
            MsgField::Body => {
                self.draft_body.fill(0);
                self.draft_body_len = 0;
            }
        }
    }

    pub fn record_message(
        &mut self,
        addr: &str,
        body: &str,
        state: MsgDeliveryState,
        read: bool,
        pdu_len: u8,
        timestamp_sec: i64,
    ) -> u32 {
        let id = self.next_msg_id.max(1);
        self.next_msg_id = id.saturating_add(1).max(1);
        self.next_msg_ref = self.next_msg_ref.wrapping_add(1);
        let slot = self
            .messages
            .iter()
            .position(|m| !m.active)
            .unwrap_or_else(|| {
                let mut oldest = 0usize;
                for i in 1..MAX_MESSAGES {
                    if self.messages[i].id < self.messages[oldest].id {
                        oldest = i;
                    }
                }
                oldest
            });
        let mut r = SmsMessageRecord::empty();
        r.id = id;
        r.active = true;
        let ab = addr.trim().as_bytes();
        let al = ab.len().min(MSG_ADDR_CAP);
        r.addr[..al].copy_from_slice(&ab[..al]);
        r.addr_len = al as u8;
        let bb = body.as_bytes();
        let bl = bb.len().min(MSG_BODY_CAP);
        r.body[..bl].copy_from_slice(&bb[..bl]);
        r.body_len = bl as u8;
        r.state = state;
        r.read = read;
        r.pdu_len = pdu_len;
        r.timestamp_sec = timestamp_sec;
        self.messages[slot] = r;
        id
    }

    pub fn delete_thread(&mut self, addr: &str) {
        for m in self.messages.iter_mut() {
            if m.active && m.addr_str() == addr {
                *m = SmsMessageRecord::empty();
            }
        }
        self.view = MessagesView::Threads;
    }

    pub fn collect_unique_threads(&self, out_indices: &mut [usize; MAX_MESSAGES]) -> usize {
        let mut cnt = 0usize;
        for (i, m) in self.messages.iter().enumerate().rev() {
            if !m.active {
                continue;
            }
            let addr = m.addr_str();
            let dup = out_indices[..cnt]
                .iter()
                .any(|&idx| self.messages[idx].addr_str() == addr);
            if !dup {
                out_indices[cnt] = i;
                cnt += 1;
            }
        }
        cnt
    }

    pub fn serialize_block(&mut self, out: &mut [u8; MSGS_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let mut p = UI_BLOCK_HDR_LEN;
        out[p..p + 4].copy_from_slice(&self.next_msg_id.to_le_bytes());
        let cnt = self.count() as u32;
        out[p + 4..p + 8].copy_from_slice(&cnt.to_le_bytes());
        p += 8;
        // 156 B per message * 16 = 2496 B <= 4096 B
        for m in self.messages.iter() {
            if !m.active || p + 156 > MSGS_BLOCK_BYTES {
                continue;
            }
            out[p..p + 4].copy_from_slice(&m.id.to_le_bytes());
            out[p + 4] = m.state.code();
            out[p + 5] = m.read as u8;
            out[p + 6] = m.addr_len;
            out[p + 7] = m.body_len;
            out[p + 8] = m.pdu_len;
            out[p + 12..p + 20].copy_from_slice(&m.timestamp_sec.to_le_bytes());
            out[p + 20..p + 40].copy_from_slice(&m.addr);
            out[p + 40..p + 156].copy_from_slice(&m.body[..116]);
            p += 156;
        }
        let payload_len = p - UI_BLOCK_HDR_LEN;
        let _ = seal_ui_block(MSGS_MAGIC, MSGS_FORMAT_VER, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; MSGS_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let p = verify_ui_block(MSGS_MAGIC, MSGS_FORMAT_VER, blk)
            .ok_or("msgs_crc_or_magic_mismatch")?;
        if p.len() < 8 {
            return Err("msgs_truncated");
        }
        self.next_msg_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]).max(1);
        let count = u32::from_le_bytes([p[4], p[5], p[6], p[7]]) as usize;
        if count > MAX_MESSAGES || 8 + count * 156 > p.len() {
            return Err("msgs_count_corrupt");
        }
        self.messages = [SmsMessageRecord::empty(); MAX_MESSAGES];
        for i in 0..count {
            let r = &p[8 + i * 156..8 + (i + 1) * 156];
            let mut m = SmsMessageRecord::empty();
            m.id = u32::from_le_bytes([r[0], r[1], r[2], r[3]]).max(1);
            m.active = true;
            m.state = MsgDeliveryState::from_code(r[4]);
            m.read = r[5] != 0;
            m.addr_len = r[6].min(MSG_ADDR_CAP as u8);
            m.body_len = r[7].min(116);
            m.pdu_len = r[8];
            m.timestamp_sec = i64::from_le_bytes([r[12], r[13], r[14], r[15], r[16], r[17], r[18], r[19]]);
            m.addr.copy_from_slice(&r[20..40]);
            m.body[..116].copy_from_slice(&r[40..156]);
            self.messages[i] = m;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_threads_unread_and_persistence_roundtrip() {
        let mut ms = MessagesAppState::new();
        ms.record_message("+919800112233", "Welcome to Ind OS!", MsgDeliveryState::Received, false, 32, 1000);
        ms.record_message("+919800112233", "Reply queued offline", MsgDeliveryState::QueuedOffline, true, 36, 1010);
        assert_eq!(ms.unread_count(), 1);

        let mut threads = [0usize; MAX_MESSAGES];
        assert_eq!(ms.collect_unique_threads(&mut threads), 1);

        ms.open_thread("+919800112233");
        assert_eq!(ms.unread_count(), 0);

        let mut blk = [0u8; MSGS_BLOCK_BYTES];
        ms.serialize_block(&mut blk);

        let mut restored = MessagesAppState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 2);
        assert_eq!(restored.messages[0].body_str(), "Welcome to Ind OS!");
        assert_eq!(restored.messages[1].state, MsgDeliveryState::QueuedOffline);
    }
}

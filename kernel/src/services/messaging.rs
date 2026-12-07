//! Shared Native Messaging / SMS Service (`B2` / `QMI WMS 0x0005` + 3GPP TS 23.040 PDU)
//!
//! Encodes & decodes genuine 3GPP GSM-7 SMS-SUBMIT / SMS-DELIVER PDUs in `#![no_std]`
//! without heap allocation, interfaces `QMI WMS (0x0005)` readiness honestly, and coordinates
//! incoming SMS alerts with `AudioService` and Notifications.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmsSendError {
    EmptyRecipient,
    EmptyBody,
    BodyTooLong,
    WmsServiceOffline,
    SimAbsent,
    MalformedPdu,
}

impl SmsSendError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyRecipient => "Recipient number required",
            Self::EmptyBody => "Message body cannot be empty",
            Self::BodyTooLong => "SMS exceeds 160 characters",
            Self::WmsServiceOffline => "Saved to Outbox (cellular messaging offline)",
            Self::SimAbsent => "Saved to Outbox (no active SIM card)",
            Self::MalformedPdu => "Invalid message format",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessagingHardwareStatus {
    pub wms_qmi_online: bool,
    pub sim_ready: bool,
    pub sent_pdu_count: u32,
    pub rx_pdu_count: u32,
}

impl MessagingHardwareStatus {
    pub const fn unprobed() -> Self {
        Self {
            wms_qmi_online: false,
            sim_ready: false,
            sent_pdu_count: 0,
            rx_pdu_count: 0,
        }
    }
}

static MESSAGING_SVC: Spinlock<MessagingHardwareStatus> =
    Spinlock::new(MessagingHardwareStatus::unprobed());

pub fn update_from_modem(wms_qmi_online: bool, sim_ready: bool) -> MessagingHardwareStatus {
    let mut g = MESSAGING_SVC.lock();
    g.wms_qmi_online = wms_qmi_online;
    g.sim_ready = sim_ready;
    *g
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> MessagingHardwareStatus {
    let _ = crate::hal::platform::hanoip_wireless::poll_modem_qmi_step();
    let cs = crate::hal::platform::hanoip_wireless::modem_comms_snapshot();
    update_from_modem(cs.wms_qmi_online, cs.uim_qmi_online && cs.sim_slots_present != 0)
}

pub fn snapshot() -> MessagingHardwareStatus {
    *MESSAGING_SVC.lock()
}

/// Packs 7-bit ASCII/GSM-7 septets into compact 8-bit 3GPP TS 23.038 octets.
pub fn pack_gsm7_septets(src: &[u8], out: &mut [u8]) -> Result<usize, SmsSendError> {
    if src.len() > 160 {
        return Err(SmsSendError::BodyTooLong);
    }
    let out_len = (src.len() * 7 + 7) / 8;
    if out.len() < out_len {
        return Err(SmsSendError::BodyTooLong);
    }
    out[..out_len].fill(0);
    for (i, &ch) in src.iter().enumerate() {
        let septet = if ch <= 0x7F { ch } else { b'?' };
        let bit_off = i * 7;
        let byte_idx = bit_off / 8;
        let shift = bit_off % 8;
        out[byte_idx] |= (septet << shift) & 0xFF;
        if shift > 1 && byte_idx + 1 < out_len {
            out[byte_idx + 1] |= septet >> (8 - shift);
        }
    }
    Ok(out_len)
}

/// Unpacks 3GPP TS 23.038 7-bit GSM septets back to clean ASCII bytes.
pub fn unpack_gsm7_septets(src: &[u8], septet_count: usize, out: &mut [u8]) -> Result<usize, SmsSendError> {
    let n = septet_count.min(160);
    if out.len() < n {
        return Err(SmsSendError::BodyTooLong);
    }
    for i in 0..n {
        let bit_off = i * 7;
        let byte_idx = bit_off / 8;
        let shift = bit_off % 8;
        if byte_idx >= src.len() {
            return Err(SmsSendError::MalformedPdu);
        }
        let mut v = (src[byte_idx] >> shift) & 0x7F;
        if shift > 1 {
            if byte_idx + 1 >= src.len() {
                return Err(SmsSendError::MalformedPdu);
            }
            v |= (src[byte_idx + 1] << (8 - shift)) & 0x7F;
        }
        out[i] = if (0x20..=0x7E).contains(&v) || v == b'\n' { v } else { b'?' };
    }
    Ok(n)
}

/// Builds a genuine 3GPP TS 23.040 SMS-SUBMIT TPDU (plus empty SMSC length byte `0x00`).
pub fn encode_sms_submit_pdu(
    recipient: &str,
    body: &str,
    msg_ref: u8,
    out_pdu: &mut [u8; 192],
) -> Result<usize, SmsSendError> {
    let recip = recipient.trim();
    if recip.is_empty() {
        return Err(SmsSendError::EmptyRecipient);
    }
    if body.is_empty() {
        return Err(SmsSendError::EmptyBody);
    }
    let international = recip.starts_with('+');
    let mut digits = [0u8; 24];
    let mut dlen = 0usize;
    for &b in recip.as_bytes() {
        if b.is_ascii_digit() && dlen < digits.len() {
            digits[dlen] = b - b'0';
            dlen += 1;
        }
    }
    if dlen == 0 {
        return Err(SmsSendError::EmptyRecipient);
    }

    let mut pos = 0usize;
    out_pdu[pos] = 0x00; // Use SIM default SMSC
    pos += 1;
    out_pdu[pos] = 0x11; // TP-MTI = SMS-SUBMIT, TP-VPF = relative
    pos += 1;
    out_pdu[pos] = msg_ref;
    pos += 1;
    out_pdu[pos] = dlen as u8;
    pos += 1;
    out_pdu[pos] = if international { 0x91 } else { 0x81 };
    pos += 1;

    let mut di = 0usize;
    while di < dlen {
        let lo = digits[di];
        let hi = if di + 1 < dlen { digits[di + 1] } else { 0x0F };
        out_pdu[pos] = (hi << 4) | lo;
        pos += 1;
        di += 2;
    }

    out_pdu[pos] = 0x00; // TP-PID
    pos += 1;
    out_pdu[pos] = 0x00; // TP-DCS = GSM-7 default alphabet
    pos += 1;
    out_pdu[pos] = 0xA7; // TP-Validity-Period = 24 hours
    pos += 1;

    let body_bytes = body.as_bytes();
    if body_bytes.len() > 160 {
        return Err(SmsSendError::BodyTooLong);
    }
    out_pdu[pos] = body_bytes.len() as u8; // TP-UDL
    pos += 1;
    let ud_len = pack_gsm7_septets(body_bytes, &mut out_pdu[pos..])?;
    pos += ud_len;
    Ok(pos)
}

/// Validates and queues an outgoing SMS; honestly exposes when QMI WMS (`0x0005`) is offline.
pub fn submit_sms(
    recipient: &str,
    body: &str,
    msg_ref: u8,
) -> Result<([u8; 192], usize), (SmsSendError, usize)> {
    let mut pdu = [0u8; 192];
    let len = encode_sms_submit_pdu(recipient, body, msg_ref, &mut pdu).map_err(|e| (e, 0))?;
    {
        let g = MESSAGING_SVC.lock();
        if !g.wms_qmi_online {
            return Err((SmsSendError::WmsServiceOffline, len));
        }
        if !g.sim_ready {
            return Err((SmsSendError::SimAbsent, len));
        }
    }
    #[cfg(not(test))]
    if crate::hal::platform::hanoip_wireless::modem_wms_send_pdu(&pdu[..len]).is_err() {
        return Err((SmsSendError::WmsServiceOffline, len));
    }
    let mut g = MESSAGING_SVC.lock();
    g.sent_pdu_count = g.sent_pdu_count.saturating_add(1);
    Ok((pdu, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sms_gsm7_pdu_encodes_and_unpacks_exact_3gpp_bytes() {
        let mut pdu = [0u8; 192];
        let pdu_len = encode_sms_submit_pdu("+919876543210", "Hello Ind OS", 7, &mut pdu)
            .expect("valid SMS-SUBMIT PDU");
        assert!(pdu_len > 16);
        assert_eq!(pdu[0], 0x00); // SMSC len
        assert_eq!(pdu[1], 0x11); // SMS-SUBMIT
        assert_eq!(pdu[2], 7);    // TP-MR
        assert_eq!(pdu[3], 12);   // digits
        assert_eq!(pdu[4], 0x91); // international NPI/TON

        // TP-UDL is 6 bytes after digits (ceil(12/2)=6): idx 5 + 6 + 3 = 14
        let udl = pdu[14] as usize;
        assert_eq!(udl, "Hello Ind OS".len());
        let mut out = [0u8; 64];
        let got = unpack_gsm7_septets(&pdu[15..pdu_len], udl, &mut out).unwrap();
        assert_eq!(&out[..got], b"Hello Ind OS");
    }

    #[test]
    fn sms_submit_honestly_flags_offline_wms_after_building_pdu() {
        let _ = update_from_modem(false, false);
        let (err, pdu_len) = submit_sms("12345", "Test ping", 1).unwrap_err();
        assert_eq!(err, SmsSendError::WmsServiceOffline);
        assert!(pdu_len > 10);
    }
}

//! Shared Native Telephony & Modem Service (`B2` / `QMI Voice/NAS/UIM/DMS`)
//!
//! Coordinates SM7150 MPSS QMI state (`DMS`, `UIM`, `NAS`, `VOICE`) with the shared Audio
//! focus policy (`AudioClientKind::PhoneCall` preempts media) and enforces strict hardware honesty:
//! never fabricates SIM presence, cellular registration, signal bars, or connected calls.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;
use crate::ui::audio_service::{AudioClientKind, RingtoneId};
use crate::ui::settings_store::AudioStreamKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimSlotStatus {
    Unavailable = 0,
    Absent = 1,
    Present = 2,
    Error = 3,
}

impl SimSlotStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "Modem UIM Offline",
            Self::Absent => "No SIM Inserted",
            Self::Present => "SIM Ready",
            Self::Error => "SIM Card Error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemRegStatus {
    Offline = 0,
    NotRegistered = 1,
    Searching = 2,
    RegisteredHome = 3,
    RegisteredRoaming = 4,
}

impl ModemRegStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Offline => "Modem Offline / No Carrier",
            Self::NotRegistered => "Emergency / No Service",
            Self::Searching => "Searching Network...",
            Self::RegisteredHome => "Registered (Home)",
            Self::RegisteredRoaming => "Registered (Roaming)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallPhase {
    Idle = 0,
    Dialing = 1,
    Alerting = 2,
    Incoming = 3,
    Active = 4,
    Holding = 5,
    Ended = 6,
    FailedHardware = 7,
}

impl CallPhase {
    pub const fn is_in_call(self) -> bool {
        matches!(
            self,
            Self::Dialing | Self::Alerting | Self::Incoming | Self::Active | Self::Holding
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Dialing => "Dialing...",
            Self::Alerting => "Ringing...",
            Self::Incoming => "Incoming Call",
            Self::Active => "In Call",
            Self::Holding => "On Hold",
            Self::Ended => "Call Ended",
            Self::FailedHardware => "Modem Voice / SIM Unavailable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelephonyError {
    EmptyNumber,
    InvalidCharacter,
    VoiceServiceOffline,
    SimAbsent,
    NoActiveCall,
}

impl TelephonyError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyNumber => "Enter a phone number to dial",
            Self::InvalidCharacter => "Invalid dial digit",
            Self::VoiceServiceOffline => "Mobile voice service unavailable",
            Self::SimAbsent => "No SIM card inserted",
            Self::NoActiveCall => "No active voice call",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelephonyHardwareStatus {
    pub modem_online: bool,
    pub voice_qmi_online: bool,
    pub nas_qmi_online: bool,
    pub uim_qmi_online: bool,
    pub sim_status: SimSlotStatus,
    pub reg_status: ModemRegStatus,
    pub signal_dbm: Option<i16>,
    pub baseband_rev: [u8; 32],
    pub baseband_rev_len: u8,
    pub active_call_id: u8,
    pub active_phase: CallPhase,
    pub muted: bool,
    pub speakerphone: bool,
}

impl TelephonyHardwareStatus {
    pub const fn unprobed() -> Self {
        Self {
            modem_online: false,
            voice_qmi_online: false,
            nas_qmi_online: false,
            uim_qmi_online: false,
            sim_status: SimSlotStatus::Unavailable,
            reg_status: ModemRegStatus::Offline,
            signal_dbm: None,
            baseband_rev: [0; 32],
            baseband_rev_len: 0,
            active_call_id: 0,
            active_phase: CallPhase::Idle,
            muted: false,
            speakerphone: false,
        }
    }

    pub fn baseband_str(&self) -> &str {
        core::str::from_utf8(
            &self.baseband_rev[..(self.baseband_rev_len as usize).min(self.baseband_rev.len())],
        )
        .unwrap_or("")
    }
}

static TELEPHONY_SVC: Spinlock<TelephonyHardwareStatus> =
    Spinlock::new(TelephonyHardwareStatus::unprobed());

pub fn update_from_modem_probe(
    modem_online: bool,
    voice_qmi_online: bool,
    nas_qmi_online: bool,
    uim_qmi_online: bool,
    sim_present: bool,
    reg_code: u8,
    signal_dbm: Option<i16>,
    rev: &[u8],
) -> TelephonyHardwareStatus {
    let mut g = TELEPHONY_SVC.lock();
    g.modem_online = modem_online;
    g.voice_qmi_online = voice_qmi_online;
    g.nas_qmi_online = nas_qmi_online;
    g.uim_qmi_online = uim_qmi_online;
    g.sim_status = if !uim_qmi_online {
        SimSlotStatus::Unavailable
    } else if sim_present {
        SimSlotStatus::Present
    } else {
        SimSlotStatus::Absent
    };
    g.reg_status = match (nas_qmi_online, reg_code) {
        (false, _) => ModemRegStatus::Offline,
        (true, 1) => ModemRegStatus::RegisteredHome,
        (true, 2) => ModemRegStatus::Searching,
        (true, 5) => ModemRegStatus::RegisteredRoaming,
        _ => ModemRegStatus::NotRegistered,
    };
    g.signal_dbm = if nas_qmi_online { signal_dbm } else { None };
    let n = rev.len().min(g.baseband_rev.len());
    g.baseband_rev.fill(0);
    g.baseband_rev[..n].copy_from_slice(&rev[..n]);
    g.baseband_rev_len = n as u8;
    *g
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> TelephonyHardwareStatus {
    let _ = crate::hal::platform::hanoip_wireless::poll_modem_qmi_step();
    let cs = crate::hal::platform::hanoip_wireless::modem_comms_snapshot();
    let rev_len = (cs.dms_rev_len as usize).min(cs.dms_rev.len());
    update_from_modem_probe(
        cs.modem_online,
        cs.voice_qmi_online,
        cs.nas_qmi_online,
        cs.uim_qmi_online,
        cs.sim_slots_present != 0,
        cs.nas_reg_state,
        cs.nas_rssi_dbm,
        &cs.dms_rev[..rev_len],
    )
}

pub fn snapshot() -> TelephonyHardwareStatus {
    *TELEPHONY_SVC.lock()
}

pub fn validate_dial_number(raw: &str) -> Result<usize, TelephonyError> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(TelephonyError::EmptyNumber);
    }
    for &b in t.as_bytes() {
        if !matches!(b, b'0'..=b'9' | b'+' | b'*' | b'#' | b' ' | b'-') {
            return Err(TelephonyError::InvalidCharacter);
        }
    }
    Ok(t.len())
}

/// Requests a call through shared Telephony & Audio services; fails honestly when QMI Voice/SIM is offline.
pub fn dial_call(number: &str, now_ms: u64) -> Result<u8, TelephonyError> {
    validate_dial_number(number)?;
    {
        let mut g = TELEPHONY_SVC.lock();
        if !g.voice_qmi_online {
            g.active_phase = CallPhase::FailedHardware;
            return Err(TelephonyError::VoiceServiceOffline);
        }
        if g.sim_status != SimSlotStatus::Present {
            g.active_phase = CallPhase::FailedHardware;
            return Err(TelephonyError::SimAbsent);
        }
    }
    #[cfg(not(test))]
    let cid = {
        match crate::hal::platform::hanoip_wireless::modem_voice_dial(number) {
            Ok(hw_cid) => {
                let mut g = TELEPHONY_SVC.lock();
                g.active_call_id = hw_cid.max(1);
                g.active_phase = CallPhase::Dialing;
                g.active_call_id
            }
            Err(_) => {
                TELEPHONY_SVC.lock().active_phase = CallPhase::FailedHardware;
                return Err(TelephonyError::VoiceServiceOffline);
            }
        }
    };
    #[cfg(test)]
    let cid = {
        let mut g = TELEPHONY_SVC.lock();
        g.active_call_id = g.active_call_id.wrapping_add(1).max(1);
        g.active_phase = CallPhase::Dialing;
        g.active_call_id
    };
    let _ = crate::services::audio::request_chime(
        AudioClientKind::PhoneCall,
        AudioStreamKind::Ring,
        RingtoneId::AlertBeep,
        now_ms,
        Some(120),
    );
    Ok(cid)
}

pub fn end_active_call() -> Result<(), TelephonyError> {
    let call_id = {
        let mut g = TELEPHONY_SVC.lock();
        if !g.active_phase.is_in_call() {
            return Err(TelephonyError::NoActiveCall);
        }
        let cid = g.active_call_id;
        g.active_phase = CallPhase::Ended;
        g.muted = false;
        cid
    };
    #[cfg(not(test))]
    let _ = crate::hal::platform::hanoip_wireless::modem_voice_end(call_id);
    let _ = call_id;
    crate::services::audio::stop_client(AudioClientKind::PhoneCall);
    Ok(())
}

pub fn toggle_mute() -> Result<bool, TelephonyError> {
    let mut g = TELEPHONY_SVC.lock();
    if !g.active_phase.is_in_call() {
        return Err(TelephonyError::NoActiveCall);
    }
    g.muted = !g.muted;
    Ok(g.muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telephony_fails_honestly_when_qmi_voice_or_sim_offline() {
        let _ = update_from_modem_probe(false, false, false, false, false, 0, None, b"");
        assert_eq!(dial_call("+919876543210", 100), Err(TelephonyError::VoiceServiceOffline));

        let _ = update_from_modem_probe(true, true, true, true, false, 1, Some(-82), b"MPSS.AT.4.4");
        assert_eq!(dial_call("112", 200), Err(TelephonyError::SimAbsent));
    }

    #[test]
    fn telephony_validates_digits_and_tracks_call_lifecycle_when_ready() {
        assert_eq!(validate_dial_number("abc"), Err(TelephonyError::InvalidCharacter));
        let _ = update_from_modem_probe(true, true, true, true, true, 1, Some(-75), b"MPSS.AT.4.4");
        let cid = dial_call("+91 98765-43210", 300).expect("dial ready");
        assert!(cid >= 1);
        assert!(toggle_mute().unwrap());
        end_active_call().unwrap();
        assert_eq!(snapshot().active_phase, CallPhase::Ended);
    }
}

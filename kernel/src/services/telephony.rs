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

    /// True when a call exists in any setup, ringing, active, or held phase that can be hung up or rejected.
    pub const fn can_hangup(self) -> bool {
        self.is_in_call()
    }

    /// True only when an interactive voice media path is active (`Active` or `Holding`).
    /// Outgoing `Dialing`/`Alerting`, unanswered `Incoming`, `Idle`, `Ended`, and `FailedHardware` cannot be muted.
    pub const fn can_mute(self) -> bool {
        matches!(self, Self::Active | Self::Holding)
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
    pub imei: [u8; 20],
    pub imei_len: u8,
    pub rat_label: &'static str,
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
            imei: [0; 20],
            imei_len: 0,
            rat_label: "",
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

    pub fn imei_str(&self) -> &str {
        core::str::from_utf8(
            &self.imei[..(self.imei_len as usize).min(self.imei.len())],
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

pub fn update_modem_identity_and_rat(imei: &[u8], rat_label: &'static str) {
    let mut g = TELEPHONY_SVC.lock();
    let n = imei.len().min(g.imei.len());
    g.imei.fill(0);
    g.imei[..n].copy_from_slice(&imei[..n]);
    g.imei_len = n as u8;
    g.rat_label = rat_label;
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> TelephonyHardwareStatus {
    refresh_from_hardware_at(0)
}

#[cfg(not(test))]
pub fn refresh_from_hardware_at(now_ms: u64) -> TelephonyHardwareStatus {
    let _ = crate::hal::platform::hanoip_wireless::poll_modem_qmi_step_at(now_ms);
    let cs = crate::hal::platform::hanoip_wireless::modem_comms_snapshot();
    let rev_len = (cs.dms_rev_len as usize).min(cs.dms_rev.len());
    let imei_len = (cs.dms_imei_len as usize).min(cs.dms_imei.len());
    update_modem_identity_and_rat(&cs.dms_imei[..imei_len], cs.nas_rat_label);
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
            g.active_call_id = 0;
            g.muted = false;
            return Err(TelephonyError::VoiceServiceOffline);
        }
        if g.sim_status != SimSlotStatus::Present {
            g.active_phase = CallPhase::FailedHardware;
            g.active_call_id = 0;
            g.muted = false;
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
                g.muted = false;
                g.active_call_id
            }
            Err(_) => {
                let mut g = TELEPHONY_SVC.lock();
                g.active_phase = CallPhase::FailedHardware;
                g.active_call_id = 0;
                g.muted = false;
                return Err(TelephonyError::VoiceServiceOffline);
            }
        }
    };
    #[cfg(test)]
    let cid = {
        let mut g = TELEPHONY_SVC.lock();
        g.active_call_id = g.active_call_id.wrapping_add(1).max(1);
        g.active_phase = CallPhase::Dialing;
        g.muted = false;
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

/// Registers an incoming call notification when voice QMI and SIM are ready.
pub fn receive_incoming_call() -> Result<u8, TelephonyError> {
    let mut g = TELEPHONY_SVC.lock();
    if !g.voice_qmi_online {
        g.active_phase = CallPhase::FailedHardware;
        g.active_call_id = 0;
        g.muted = false;
        return Err(TelephonyError::VoiceServiceOffline);
    }
    if g.sim_status != SimSlotStatus::Present {
        g.active_phase = CallPhase::FailedHardware;
        g.active_call_id = 0;
        g.muted = false;
        return Err(TelephonyError::SimAbsent);
    }
    g.active_call_id = g.active_call_id.wrapping_add(1).max(1);
    g.active_phase = CallPhase::Incoming;
    g.muted = false;
    Ok(g.active_call_id)
}

/// Advances an outgoing `Dialing` call to `Alerting` (remote ringing).
pub fn mark_call_alerting() -> Result<CallPhase, TelephonyError> {
    let mut g = TELEPHONY_SVC.lock();
    if g.active_phase != CallPhase::Dialing {
        return Err(TelephonyError::NoActiveCall);
    }
    g.active_phase = CallPhase::Alerting;
    Ok(g.active_phase)
}

/// Transitions a setup/ringing/held call (`Dialing`, `Alerting`, `Incoming`, or `Holding`) to `Active`.
pub fn mark_call_active() -> Result<CallPhase, TelephonyError> {
    let mut g = TELEPHONY_SVC.lock();
    if !matches!(
        g.active_phase,
        CallPhase::Dialing | CallPhase::Alerting | CallPhase::Incoming | CallPhase::Holding
    ) {
        return Err(TelephonyError::NoActiveCall);
    }
    g.active_phase = CallPhase::Active;
    Ok(g.active_phase)
}

/// Toggles call hold state between `Active` and `Holding`.
pub fn toggle_hold() -> Result<CallPhase, TelephonyError> {
    let mut g = TELEPHONY_SVC.lock();
    match g.active_phase {
        CallPhase::Active => g.active_phase = CallPhase::Holding,
        CallPhase::Holding => g.active_phase = CallPhase::Active,
        _ => return Err(TelephonyError::NoActiveCall),
    }
    Ok(g.active_phase)
}

pub fn end_active_call() -> Result<(), TelephonyError> {
    let call_id = {
        let mut g = TELEPHONY_SVC.lock();
        if !g.active_phase.can_hangup() {
            return Err(TelephonyError::NoActiveCall);
        }
        let cid = g.active_call_id;
        g.active_phase = CallPhase::Ended;
        g.active_call_id = 0;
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
    if !g.active_phase.can_mute() {
        return Err(TelephonyError::NoActiveCall);
    }
    g.muted = !g.muted;
    Ok(g.muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_SVC_GUARD: Spinlock<()> = Spinlock::new(());

    #[test]
    fn telephony_fails_honestly_when_qmi_voice_or_sim_offline() {
        let _g = TEST_SVC_GUARD.lock();
        let _ = update_from_modem_probe(false, false, false, false, false, 0, None, b"");
        assert_eq!(dial_call("+919876543210", 100), Err(TelephonyError::VoiceServiceOffline));
        assert_eq!(snapshot().active_phase, CallPhase::FailedHardware);

        let _ = update_from_modem_probe(true, true, true, true, false, 1, Some(-82), b"MPSS.AT.4.4");
        assert_eq!(dial_call("112", 200), Err(TelephonyError::SimAbsent));
        assert_eq!(snapshot().active_phase, CallPhase::FailedHardware);
    }

    #[test]
    fn telephony_validates_digits_and_tracks_call_lifecycle_when_ready() {
        let _g = TEST_SVC_GUARD.lock();
        assert_eq!(validate_dial_number(""), Err(TelephonyError::EmptyNumber));
        assert_eq!(validate_dial_number("   "), Err(TelephonyError::EmptyNumber));
        assert_eq!(validate_dial_number("abc"), Err(TelephonyError::InvalidCharacter));
        let _ = update_from_modem_probe(true, true, true, true, true, 1, Some(-75), b"MPSS.AT.4.4");

        let cid = dial_call("+91 98765-43210", 300).expect("dial ready");
        assert!(cid >= 1);
        assert_eq!(snapshot().active_phase, CallPhase::Dialing);
        // Voice path is not yet connected during Dialing: mute must fail with NoActiveCall.
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));

        assert_eq!(mark_call_alerting(), Ok(CallPhase::Alerting));
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));

        assert_eq!(mark_call_active(), Ok(CallPhase::Active));
        assert_eq!(toggle_mute(), Ok(true));
        assert!(snapshot().muted);
        assert_eq!(toggle_mute(), Ok(false));
        assert_eq!(toggle_mute(), Ok(true));

        assert_eq!(toggle_hold(), Ok(CallPhase::Holding));
        assert_eq!(toggle_mute(), Ok(false));

        end_active_call().unwrap();
        assert_eq!(snapshot().active_phase, CallPhase::Ended);
        assert_eq!(snapshot().active_call_id, 0);
        assert!(!snapshot().muted);
    }

    #[test]
    fn telephony_distinguishes_dialing_hangup_from_mute_and_rejects_invalid_transitions() {
        let _g = TEST_SVC_GUARD.lock();
        let _ = update_from_modem_probe(true, true, true, true, true, 1, Some(-78), b"MPSS.AT.4.4");

        // Mute when Idle/Ended/FailedHardware must fail cleanly.
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));
        assert_eq!(mark_call_alerting(), Err(TelephonyError::NoActiveCall));
        assert_eq!(mark_call_active(), Err(TelephonyError::NoActiveCall));
        assert_eq!(toggle_hold(), Err(TelephonyError::NoActiveCall));

        // Dialing followed directly by hangup succeeds; mute while Dialing fails.
        assert!(dial_call("100", 400).is_ok());
        assert_eq!(snapshot().active_phase, CallPhase::Dialing);
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));
        assert_eq!(toggle_hold(), Err(TelephonyError::NoActiveCall));
        assert_eq!(end_active_call(), Ok(()));
        assert_eq!(snapshot().active_phase, CallPhase::Ended);

        // Repeated hangup, post-hangup mute, and post-ended activation fail cleanly.
        assert_eq!(end_active_call(), Err(TelephonyError::NoActiveCall));
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));
        assert_eq!(mark_call_alerting(), Err(TelephonyError::NoActiveCall));
        assert_eq!(mark_call_active(), Err(TelephonyError::NoActiveCall));

        // Incoming call can be rejected (hangup) or answered (Incoming -> Active -> Mute -> Hangup).
        assert!(receive_incoming_call().is_ok());
        assert_eq!(snapshot().active_phase, CallPhase::Incoming);
        assert_eq!(toggle_mute(), Err(TelephonyError::NoActiveCall));
        assert_eq!(end_active_call(), Ok(()));
        assert_eq!(snapshot().active_phase, CallPhase::Ended);
    }
}

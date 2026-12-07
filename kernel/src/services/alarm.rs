//! Shared Kernel Alarm Scheduler & PM6150 RTC Alarm Inspector (`A3`)
//!
//! Coordinates triggered alarms with `services::audio`, `hanoip_pmic` haptics,
//! and honest PM6150 `PID_QPNP_RTC_ALARM (0x61)` capability discovery.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;
use crate::ui::alarm::{AlarmEntry, AlarmWakeCapability};
use crate::ui::audio_service::{AudioClientKind, RingtoneId};
use crate::ui::settings_store::AudioStreamKind;

pub const PM6150_RTC_ALARM_EN_CTL: u8 = 0x46;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmHardwareReport {
    pub probed: bool,
    pub rtc_alarm_pid_readable: bool,
    pub pm6150_alarm_en_ctl: u8,
    pub wake_capability: AlarmWakeCapability,
    pub active_audio_session_id: Option<u32>,
}

impl AlarmHardwareReport {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            rtc_alarm_pid_readable: false,
            pm6150_alarm_en_ctl: 0,
            wake_capability: AlarmWakeCapability::OsRunningOnly,
            active_audio_session_id: None,
        }
    }
}

static ALARM_HW_REPORT: Spinlock<AlarmHardwareReport> =
    Spinlock::new(AlarmHardwareReport::empty());

pub fn report() -> AlarmHardwareReport {
    *ALARM_HW_REPORT.lock()
}

#[cfg(not(test))]
pub fn probe_rtc_alarm_hardware() -> AlarmHardwareReport {
    let mut ctl_raw = 0u8;
    let readable = crate::drivers::spmi::spmi_obsrvr_read_u8(
        0,
        crate::drivers::spmi::PID_QPNP_RTC_ALARM,
        PM6150_RTC_ALARM_EN_CTL,
    )
    .map(|v| {
        ctl_raw = v;
        true
    })
    .unwrap_or(false);

    // Even when @0x61 is observer-readable on PM6150, SPMI write ownership, GIC wakeup IRQ,
    // and powered-off ABL `qcom,qpnp-rtc-alarm-pwrup` handoff are not enabled — keep honest!
    let mut rep = *ALARM_HW_REPORT.lock();
    rep.probed = true;
    rep.rtc_alarm_pid_readable = readable;
    rep.pm6150_alarm_en_ctl = ctl_raw;
    rep.wake_capability = if readable {
        AlarmWakeCapability::HardwareRtcAlarmReadOnly
    } else {
        AlarmWakeCapability::OsRunningOnly
    };
    *ALARM_HW_REPORT.lock() = rep;
    rep
}

#[cfg(test)]
pub fn probe_rtc_alarm_hardware() -> AlarmHardwareReport {
    AlarmHardwareReport::empty()
}

#[cfg(not(test))]
pub fn sync_rtc_alarm_hardware(delta_sec: Option<u32>) -> AlarmHardwareReport {
    use crate::drivers::spmi::{
        encode_rtc_alarm_data_and_ctl, spmi_chnl_write, spmi_obsrvr_read_u8,
        spmi_read_pm6150_rtc_secs, HANOIP_SID_PM6150_MAIN, PID_QPNP_RTC_ALARM,
        QPNP_RTC_ALARM_CTRL1_REG, QPNP_RTC_ALARM_DATA_REG, QPNP_RTC_ALARM_ENABLE_BIT,
    };

    let mut rep = probe_rtc_alarm_hardware();
    let armed_ok = match delta_sec {
        Some(delta) => {
            if let Ok(rtc_now) = spmi_read_pm6150_rtc_secs() {
                let target = rtc_now.saturating_add(delta.max(1));
                let (data, ctl) = encode_rtc_alarm_data_and_ctl(target, true);
                let w_data = spmi_chnl_write(
                    HANOIP_SID_PM6150_MAIN,
                    PID_QPNP_RTC_ALARM,
                    QPNP_RTC_ALARM_DATA_REG,
                    &data,
                )
                .is_ok();
                let w_ctl = w_data
                    && spmi_chnl_write(
                        HANOIP_SID_PM6150_MAIN,
                        PID_QPNP_RTC_ALARM,
                        QPNP_RTC_ALARM_CTRL1_REG,
                        &[ctl],
                    )
                    .is_ok();
                w_ctl
                    && spmi_obsrvr_read_u8(
                        HANOIP_SID_PM6150_MAIN,
                        PID_QPNP_RTC_ALARM,
                        QPNP_RTC_ALARM_CTRL1_REG,
                    )
                    .is_ok_and(|v| {
                        rep.pm6150_alarm_en_ctl = v;
                        (v & QPNP_RTC_ALARM_ENABLE_BIT) != 0
                    })
            } else {
                false
            }
        }
        None => {
            let _ = spmi_chnl_write(
                HANOIP_SID_PM6150_MAIN,
                PID_QPNP_RTC_ALARM,
                QPNP_RTC_ALARM_CTRL1_REG,
                &[0],
            );
            if let Ok(v) = spmi_obsrvr_read_u8(
                HANOIP_SID_PM6150_MAIN,
                PID_QPNP_RTC_ALARM,
                QPNP_RTC_ALARM_CTRL1_REG,
            ) {
                rep.pm6150_alarm_en_ctl = v;
            }
            false
        }
    };

    if armed_ok {
        rep.wake_capability = AlarmWakeCapability::HardwareRtcWakeArmed;
    }
    *ALARM_HW_REPORT.lock() = rep;
    rep
}

#[cfg(test)]
pub fn sync_rtc_alarm_hardware(_delta_sec: Option<u32>) -> AlarmHardwareReport {
    AlarmHardwareReport::empty()
}

pub fn trigger_alarm_audio(ringtone: RingtoneId, now_ms: u64) {
    if let Ok(sid) = crate::services::audio::request_chime(
        AudioClientKind::ClockAlarm,
        AudioStreamKind::Alarm,
        ringtone,
        now_ms,
        Some(30_000),
    ) {
        ALARM_HW_REPORT.lock().active_audio_session_id = Some(sid);
    }
}

pub fn stop_alarm_audio() {
    let sid = ALARM_HW_REPORT.lock().active_audio_session_id.take();
    if let Some(id) = sid {
        let _ = crate::services::audio::stop_session(id, true);
    }
}

pub fn count_enabled_alarms(alarms: &[AlarmEntry]) -> usize {
    alarms.iter().filter(|a| a.active && a.enabled).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_hw_sync_stays_honest_without_pmic_bus() {
        let rep = sync_rtc_alarm_hardware(Some(120));
        assert!(!rep.probed);
        assert_eq!(rep.wake_capability, AlarmWakeCapability::OsRunningOnly);
    }
}

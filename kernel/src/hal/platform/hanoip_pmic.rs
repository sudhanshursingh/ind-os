//! Qualcomm PM6150 / PM6150L Power, Battery, PON Key, Live TSENS Governor & Haptics Driver
//!
//! Operates strictly over the verified SPMI Arbiter v5 (`drivers/spmi.rs`) and TSENS MMIO:
//! - `PM6150 @0` `pon@800` (`PID 0x08`, `PON_RT_STS 0x10`): hardware Power (`KPDPWR`) & `RESIN` keys
//! - `PM6150 @0` `qpnp-smb5` (`PID 0x10/0x13/0x15`): read-only charger/Type-C/USB plugin status
//! - `PM6150 @0` `vadc@3100` (`PID 0x31`): live calibrated VBAT_SNS (`ch 0x84`, 1/3) & VBUS (`ch 0x08`, 1/16)
//! - `PM6150 @1` `vibrator@5300` (`PID 0x53`, 3000 mV LDO): bounded pulse (`10..=2000 ms`) with auto-stop
//! - Live `TSENS0`/`TSENS1` sampling feeding `ThermalGovernorPolicy` (`Nominal..CriticalCutoff`)

#![allow(dead_code)]

use crate::sync::Spinlock;

#[cfg(not(test))]
use super::hanoip_resources::{
    is_spmi_chnls_mapped, record_device_state, DeviceId, DeviceLifecycle,
};
use super::hanoip_subsystems::{
    evaluate_battery_safety, BatterySafetyVerdict, ThermalGovernorPolicy, ThermalZoneState,
};

pub const PM6150_SID_MAIN: u8 = 0;
pub const PM6150_SID_LDO: u8 = 1;
pub const PM6150L_SID_MAIN: u8 = 4;

// SPMI Peripheral IDs (`hanoip.dts`)
pub const PID_PON: u8 = 0x08;
pub const PID_SMB5_CHGR: u8 = 0x10;
pub const PID_SMB5_USBIN: u8 = 0x13;
pub const PID_SMB5_TYPEC: u8 = 0x15;
pub const PID_VADC: u8 = 0x31;
pub const PID_QPNP_QG: u8 = 0x48;
pub const PID_QG_SDAM: u8 = 0xB6;
pub const PID_VIB_LDO: u8 = 0x53;
/// PM6150L GPIO 2 (`volume_up` irq `0x4C10_00F1` in `stock_dump/proc_interrupts.txt`).
pub const PID_PM6150L_GPIO2_VOL_UP: u8 = 0xC1;

// Register Offsets
const PON_RT_STS: u8 = 0x10;
const SPMI_GPIO_STATUS1: u8 = 0x08;
const SPMI_GPIO_DIG_PULL: u8 = 0x42;
const SMB5_CHGR_STATUS_1: u8 = 0x06;
const SMB5_USBIN_RT_STS: u8 = 0x10;
const SMB5_TYPEC_MISC_STATUS: u8 = 0x0B;

const ADC5_USR_STATUS1: u8 = 0x08;
const ADC5_USR_DIG_PARAM: u8 = 0x42;
const ADC5_USR_CH_SEL_CTL: u8 = 0x44;
const ADC5_USR_EN_CTL1: u8 = 0x46;
const ADC5_USR_CONV_REQ: u8 = 0x47;
const ADC5_USR_DATA0: u8 = 0x50;
const ADC5_CH_USB_IN_V_DIV16: u8 = 0x08;
const ADC5_CH_BAT_THERM: u8 = 0x4A;
const ADC5_CH_VBAT_SNS: u8 = 0x84;
const QG_STATUS1_REG: u8 = 0x08;
const QG_INT_RT_STS: u8 = 0x10;
const QG_SDAM_MONO_SOC_REG: u8 = 0x4B;
const VADC5_VREF_MV: u64 = 1875;
const VADC5_FULL_SCALE: u64 = 0x4000;

const VIB_LDO_STATUS1: u8 = 0x08;
const VIB_LDO_VSET_LB: u8 = 0x40;
const VIB_LDO_EN_CTL: u8 = 0x46;
pub const VIB_MIN_MS: u16 = 10;
pub const VIB_MAX_MS: u16 = 2000;

/// Decode `PON_RT_STS (0x10)` into `(kpdpwr_pressed, resin_pressed, cblpwr_pressed)`.
#[inline]
pub const fn decode_pon_rt_sts(raw: u8) -> (bool, bool, bool) {
    ((raw & (1 << 0)) != 0, (raw & (1 << 1)) != 0, (raw & (1 << 2)) != 0)
}

/// Decode PM6150L GPIO2 (`STATUS1` `0x08`) into Volume-Up pressed state (`active_low` when pulled up).
#[inline]
pub const fn decode_pmic_vol_up(status_raw: u8, active_low: bool) -> bool {
    let high = (status_raw & (1 << 0)) != 0;
    if active_low { !high } else { high }
}

/// Scale raw 16-bit QPNP ADC5 code to millivolts (`Vref = 1875 mV`, `full_scale = 0x4000`).
#[inline]
pub const fn scale_adc5_mv(adc_code: u16, prescale_num: u32, prescale_den: u32) -> u32 {
    if adc_code > 0x7FFF || prescale_num == 0 {
        return 0;
    }
    let num = (adc_code as u64) * VADC5_VREF_MV * (prescale_den as u64);
    let den = VADC5_FULL_SCALE * (prescale_num as u64);
    (num / den) as u32
}

/// Conservative Li-Po OCV -> % curve (without fake 100% fallback on missing sensor).
pub const fn estimate_lipo_soc_pct(vbat_mv: u32) -> Option<u8> {
    if vbat_mv < 2500 || vbat_mv > 4600 {
        return None;
    }
    if vbat_mv <= 3400 {
        return Some(0);
    }
    if vbat_mv >= 4350 {
        return Some(100);
    }
    let pct = ((vbat_mv - 3400) * 100) / (4350 - 3400);
    Some(if pct > 100 { 100 } else { pct as u8 })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PmicPowerReport {
    pub initialized: bool,
    pub kpdpwr_pressed: bool,
    pub resin_pressed: bool,
    pub vol_up_pressed: bool,
    pub pon_rt_raw: u8,
    pub vol_up_raw: u8,
    pub usb_plugin: bool,
    pub chgr_status_1: u8,
    pub typec_misc_status: u8,
    pub vadc_ee_writable: bool,
    pub vbat_mv: Option<u32>,
    pub vbus_mv: Option<u32>,
    pub batt_therm_raw: Option<u16>,
    pub battery_soc_pct: Option<u8>,
    pub soc_estimated: bool,
    pub battery_safety: Option<BatterySafetyVerdict>,
    pub vib_ee_owner: u8,
    pub vib_writable: bool,
    pub vib_vset_mv: u16,
    pub vib_active: bool,
    pub vib_pulse_count: u32,
    pub vib_last_status: &'static str,
    pub tsens0_deci_c: Option<i32>,
    pub tsens1_deci_c: Option<i32>,
    pub thermal_state: ThermalZoneState,
}

impl PmicPowerReport {
    pub const fn empty() -> Self {
        Self {
            initialized: false,
            kpdpwr_pressed: false,
            resin_pressed: false,
            vol_up_pressed: false,
            pon_rt_raw: 0,
            vol_up_raw: 0xFF,
            usb_plugin: false,
            chgr_status_1: 0,
            typec_misc_status: 0,
            vadc_ee_writable: false,
            vbat_mv: None,
            vbus_mv: None,
            batt_therm_raw: None,
            battery_soc_pct: None,
            soc_estimated: false,
            battery_safety: None,
            vib_ee_owner: 0xFF,
            vib_writable: false,
            vib_vset_mv: 0,
            vib_active: false,
            vib_pulse_count: 0,
            vib_last_status: "UNINIT",
            tsens0_deci_c: None,
            tsens1_deci_c: None,
            thermal_state: ThermalZoneState::Nominal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Adc5PendingChannel {
    Idle,
    Vbat,
    Vbus,
    BatTherm,
}

struct PmicRuntimeState {
    report: PmicPowerReport,
    governor: ThermalGovernorPolicy,
    last_sample_sec: u64,
    vib_stop_at_ms: u64,
    vol_up_active_low: bool,
    vol_up_available: bool,
    adc5_step: Adc5PendingChannel,
    adc5_started_ms: u64,
}

impl PmicRuntimeState {
    const fn new() -> Self {
        Self {
            report: PmicPowerReport::empty(),
            governor: ThermalGovernorPolicy::new_conservative(),
            last_sample_sec: u64::MAX,
            vib_stop_at_ms: 0,
            vol_up_active_low: true,
            vol_up_available: false,
            adc5_step: Adc5PendingChannel::Idle,
            adc5_started_ms: 0,
        }
    }
}

static PMIC_STATE: Spinlock<PmicRuntimeState> = Spinlock::new(PmicRuntimeState::new());

/// Probe initial PMIC state (PON keys, SMB5 Type-C/USB, VADC, Vibrator LDO ownership, TSENS).
#[cfg(not(test))]
pub fn init(now_mono_ms: u64) -> PmicPowerReport {
    // Check APID EE ownership for Vibrator & VADC
    let vib_info = crate::drivers::spmi::spmi_lookup_ppid_info(PM6150_SID_LDO, PID_VIB_LDO);
    let (vib_owner, vib_writable) = match vib_info {
        Ok(e) => (e.write_ee, e.write_ee == 0 && is_spmi_chnls_mapped()),
        Err(_) => (0xFF, false),
    };

    let vadc_writable = crate::drivers::spmi::spmi_lookup_ppid_info(PM6150_SID_MAIN, PID_VADC)
        .map(|e| e.write_ee == 0 && is_spmi_chnls_mapped())
        .unwrap_or(false);

    let mut vib_vset_mv = 0u16;
    if let Ok(mut raw2) = {
        let mut b = [0u8; 2];
        crate::drivers::spmi::spmi_obsrvr_read(PM6150_SID_LDO, PID_VIB_LDO, VIB_LDO_VSET_LB, &mut b)
            .map(|_| b)
    } {
        vib_vset_mv = u16::from_le_bytes(raw2);
        let _ = &mut raw2;
    }

    let (vol_up_avail, vol_up_active_low) = match crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150L_SID_MAIN,
        PID_PM6150L_GPIO2_VOL_UP,
        SPMI_GPIO_DIG_PULL,
    ) {
        Ok(pull_reg) => {
            let pull_bits = pull_reg & 0x07;
            // Calibrate against boot-idle `STATUS1` (`VOL+` unpressed at INIT 4/7) so an unpulled
            // or differently configured PM6150L GPIO2 can NEVER report stuck-pressed at idle.
            match crate::drivers::spmi::spmi_obsrvr_read_u8(
                PM6150L_SID_MAIN,
                PID_PM6150L_GPIO2_VOL_UP,
                SPMI_GPIO_STATUS1,
            ) {
                Ok(boot_st) => {
                    let idle_high = (boot_st & 1) != 0;
                    // `pull_bits <= 5`: pull-up (`0..=3`), pull-down (`4`), high-Z (`5`).
                    (pull_bits <= 5, idle_high)
                }
                Err(_) => (false, true),
            }
        }
        Err(_) => (false, true),
    };

    {
        let mut st = PMIC_STATE.lock();
        st.report.initialized = true;
        st.vol_up_available = vol_up_avail;
        st.vol_up_active_low = vol_up_active_low;
        st.report.vadc_ee_writable = vadc_writable;
        st.report.vib_ee_owner = vib_owner;
        st.report.vib_writable = vib_writable;
        st.report.vib_vset_mv = vib_vset_mv;
        st.report.vib_last_status = if vib_writable {
            "READY (SPMI EE0)"
        } else if vib_owner != 0xFF {
            "EE_DENIED (TZ/MODEM)"
        } else {
            "APID_MISSING"
        };
        record_device_state(
            DeviceId::PmicVibrator,
            if vib_writable {
                DeviceLifecycle::Operational
            } else {
                DeviceLifecycle::Unavailable
            },
            ((vib_owner as u32) << 16) | (vib_vset_mv as u32),
        );
    }

    poll(now_mono_ms, 0)
}

#[cfg(not(test))]
fn start_adc5_conv(channel: u8, decimation_512: bool) -> bool {
    let mut params = [0u8; 6];
    if crate::drivers::spmi::spmi_obsrvr_read(
        PM6150_SID_MAIN,
        PID_VADC,
        ADC5_USR_DIG_PARAM,
        &mut params,
    )
    .is_err()
    {
        return false;
    }
    if decimation_512 {
        params[0] = (params[0] & !0x0C) | (0x01 << 2);
    }
    params[1] &= !0x07;
    params[2] = channel;
    params[3] = (params[3] & !0x0F) | 0x02;
    params[4] |= 1 << 7;
    params[5] |= 1 << 7;
    crate::drivers::spmi::spmi_chnl_write(
        PM6150_SID_MAIN,
        PID_VADC,
        ADC5_USR_DIG_PARAM,
        &params,
    )
    .is_ok()
}

#[cfg(not(test))]
fn poll_adc5_ready_code() -> Option<u16> {
    let sts = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN,
        PID_VADC,
        ADC5_USR_STATUS1,
    )
    .ok()?;
    if (sts & 0x01) != 0 && (sts & 0x02) == 0 {
        let mut raw = [0u8; 2];
        crate::drivers::spmi::spmi_obsrvr_read(
            PM6150_SID_MAIN,
            PID_VADC,
            ADC5_USR_DATA0,
            &mut raw,
        )
        .ok()?;
        Some(u16::from_le_bytes(raw))
    } else {
        None
    }
}

#[cfg(not(test))]
fn sample_fuel_gauge_soc_pct(ocv_fallback: Option<u8>) -> Option<u8> {
    if !super::hanoip::hanoip_hw_flags().pmic_fuel_gauge {
        return None;
    }
    let qg_sts = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN,
        PID_QPNP_QG,
        QG_STATUS1_REG,
    )
    .ok()?;
    let qg_rt = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN,
        PID_QPNP_QG,
        QG_INT_RT_STS,
    )
    .unwrap_or(0);
    // Bit 0 on QG INT_RT_STS is `qg-batt-missing`. Abort if missing or uninitialized status.
    if (qg_rt & 0x01) != 0 || qg_sts == 0 {
        return None;
    }
    let sdam_soc = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN,
        PID_QG_SDAM,
        QG_SDAM_MONO_SOC_REG,
    )
    .ok()?;
    if sdam_soc == 0 || sdam_soc > 100 {
        return None;
    }
    // Sanity guard against uncalibrated SDAM offset on cold bootloader handoff.
    if let Some(ocv) = ocv_fallback {
        if sdam_soc.abs_diff(ocv) > 25 {
            return None;
        }
    }
    Some(sdam_soc)
}

/// Trigger a bounded haptic vibrator LDO pulse (`10..=2000 ms`) on `pm6150@1/vibrator@5300`.
#[cfg(not(test))]
pub fn trigger_vibrator_pulse(duration_ms: u16, now_mono_ms: u64) -> Result<&'static str, &'static str> {
    let dur = duration_ms.clamp(VIB_MIN_MS, VIB_MAX_MS);
    let mut st = PMIC_STATE.lock();
    if st.report.thermal_state == ThermalZoneState::CriticalCutoff {
        return Err("THERMAL_CRITICAL_INHIBIT");
    }
    if !st.report.vib_writable {
        return Err(st.report.vib_last_status);
    }
    if crate::drivers::spmi::spmi_chnl_write_u8(PM6150_SID_LDO, PID_VIB_LDO, VIB_LDO_EN_CTL, 0x80).is_err() {
        st.report.vib_last_status = "SPMI_WRITE_ERR";
        return Err("SPMI_WRITE_ERR");
    }
    let _sts = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_LDO, PID_VIB_LDO, VIB_LDO_STATUS1);
    st.report.vib_active = true;
    st.report.vib_pulse_count = st.report.vib_pulse_count.saturating_add(1);
    st.report.vib_last_status = "PULSING";
    st.vib_stop_at_ms = now_mono_ms.saturating_add(dur as u64);
    Ok("VIB_PULSE_STARTED")
}

/// Service auto-stop timer for haptics AND refresh PON keys / 1Hz VADC / SMB5 / TSENS telemetry.
#[cfg(not(test))]
pub fn poll(now_mono_ms: u64, now_sec: u64) -> PmicPowerReport {
    // 1. Check non-blocking Vibrator auto-stop deadline first
    let need_stop_vib = {
        let st = PMIC_STATE.lock();
        st.report.vib_active && now_mono_ms >= st.vib_stop_at_ms
    };
    if need_stop_vib {
        let _ = crate::drivers::spmi::spmi_chnl_write_u8(PM6150_SID_LDO, PID_VIB_LDO, VIB_LDO_EN_CTL, 0x00);
        let mut st = PMIC_STATE.lock();
        st.report.vib_active = false;
        st.report.vib_last_status = "IDLE (OK)";
    }

    // 2. Poll real-time PM6150 PON (`Power` + `Vol-`) & PM6150L GPIO2 (`Vol+`) every loop tick
    let pon_res = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_MAIN, PID_PON, PON_RT_STS);
    let vol_up_avail = PMIC_STATE.lock().vol_up_available;
    let vol_up_res = if vol_up_avail {
        crate::drivers::spmi::spmi_obsrvr_read_u8(
            PM6150L_SID_MAIN,
            PID_PM6150L_GPIO2_VOL_UP,
            SPMI_GPIO_STATUS1,
        )
    } else {
        Err(crate::drivers::spmi::SpmiError::InvalidConfig)
    };
    if pon_res.is_ok() || vol_up_res.is_ok() {
        let mut st = PMIC_STATE.lock();
        if let Ok(pon_rt) = pon_res {
            let (kpd, res, _) = decode_pon_rt_sts(pon_rt);
            st.report.pon_rt_raw = pon_rt;
            st.report.kpdpwr_pressed = kpd;
            st.report.resin_pressed = res;
        }
        if let Ok(vup_raw) = vol_up_res {
            let act_low = st.vol_up_active_low;
            st.report.vol_up_raw = vup_raw;
            st.report.vol_up_pressed = decode_pmic_vol_up(vup_raw, act_low);
        }
        record_device_state(
            DeviceId::PowerKeys,
            DeviceLifecycle::Operational,
            ((st.report.vol_up_raw as u32) << 8) | (st.report.pon_rt_raw as u32),
        );
    }

    // 3. Non-blocking ADC5 state machine (`Vbat -> Vbus -> BatTherm`, zero blocking spins)
    let (vadc_wr, pending_step, started_ms) = {
        let st = PMIC_STATE.lock();
        (st.report.vadc_ee_writable, st.adc5_step, st.adc5_started_ms)
    };
    if vadc_wr && pending_step != Adc5PendingChannel::Idle {
        let timed_out = now_mono_ms.saturating_sub(started_ms) > 120;
        if let Some(code) = poll_adc5_ready_code() {
            let mut next_step = Adc5PendingChannel::Idle;
            let mut kick_ch: Option<(u8, bool)> = None;
            {
                let mut st = PMIC_STATE.lock();
                match pending_step {
                    Adc5PendingChannel::Vbat => {
                        let mv = scale_adc5_mv(code, 1, 3);
                        st.report.vbat_mv = Some(mv);
                        let ocv = estimate_lipo_soc_pct(mv);
                        if st.report.battery_soc_pct.is_none() || st.report.soc_estimated {
                            st.report.battery_soc_pct = ocv;
                            st.report.soc_estimated = ocv.is_some();
                        }
                        next_step = Adc5PendingChannel::Vbus;
                        kick_ch = Some((ADC5_CH_USB_IN_V_DIV16, false));
                    }
                    Adc5PendingChannel::Vbus => {
                        st.report.vbus_mv = Some(scale_adc5_mv(code, 1, 16));
                        next_step = Adc5PendingChannel::BatTherm;
                        kick_ch = Some((ADC5_CH_BAT_THERM, true));
                    }
                    Adc5PendingChannel::BatTherm => {
                        st.report.batt_therm_raw = Some(code);
                        next_step = Adc5PendingChannel::Idle;
                    }
                    Adc5PendingChannel::Idle => {}
                }
                st.adc5_step = next_step;
            }
            if let Some((ch, dec512)) = kick_ch {
                if start_adc5_conv(ch, dec512) {
                    PMIC_STATE.lock().adc5_started_ms = now_mono_ms;
                } else {
                    PMIC_STATE.lock().adc5_step = Adc5PendingChannel::Idle;
                }
            }
        } else if timed_out {
            PMIC_STATE.lock().adc5_step = Adc5PendingChannel::Idle;
        }
    }

    // 4. Periodic (1 Hz) SMB5 + Non-blocking ADC5 trigger + QGauge SoC + Live TSENS
    let need_1hz = {
        let st = PMIC_STATE.lock();
        st.last_sample_sec != now_sec
    };
    if need_1hz {
        let (t0, t1) = super::hanoip_probes::sample_live_tsens_deci_c();
        let chgr1 = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_MAIN, PID_SMB5_CHGR, SMB5_CHGR_STATUS_1).ok();
        let usbin_rt = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_MAIN, PID_SMB5_USBIN, SMB5_USBIN_RT_STS).ok();
        let typec_misc = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_MAIN, PID_SMB5_TYPEC, SMB5_TYPEC_MISC_STATUS).ok();

        let (vbat_cached, idle_step) = {
            let st = PMIC_STATE.lock();
            (st.report.vbat_mv, st.adc5_step == Adc5PendingChannel::Idle)
        };
        if vadc_wr && idle_step && start_adc5_conv(ADC5_CH_VBAT_SNS, false) {
            let mut st = PMIC_STATE.lock();
            st.adc5_step = Adc5PendingChannel::Vbat;
            st.adc5_started_ms = now_mono_ms;
        }
        let ocv_soc = vbat_cached.and_then(estimate_lipo_soc_pct);
        let qg_soc = sample_fuel_gauge_soc_pct(ocv_soc);

        let mut st = PMIC_STATE.lock();
        st.last_sample_sec = now_sec;
        st.report.tsens0_deci_c = t0;
        st.report.tsens1_deci_c = t1;
        if let Some(max_t) = match (t0, t1) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        } {
            st.report.thermal_state = st.governor.step(max_t);
            if let Some(mv) = st.report.vbat_mv {
                st.report.battery_safety = Some(evaluate_battery_safety(mv, max_t));
            }
        }
        if let Some(c) = chgr1 {
            st.report.chgr_status_1 = c;
        }
        if let Some(u) = usbin_rt {
            st.report.usb_plugin = (u & (1 << 4)) != 0;
        }
        if let Some(tc) = typec_misc {
            st.report.typec_misc_status = tc;
        }
        if let Some(fg) = qg_soc {
            st.report.battery_soc_pct = Some(fg);
            st.report.soc_estimated = false;
        } else if let Some(ocv) = ocv_soc {
            st.report.battery_soc_pct = Some(ocv);
            st.report.soc_estimated = true;
        }
        if let Some(pct) = st.report.battery_soc_pct {
            super::ramoops::PROC_COUNTERS
                .battery_soc_pct
                .store(pct as u32, core::sync::atomic::Ordering::Relaxed);
            super::ramoops::PROC_COUNTERS
                .battery_estimated
                .store(st.report.soc_estimated, core::sync::atomic::Ordering::Relaxed);
        }
        let vbat_now = st.report.vbat_mv.unwrap_or(0);
        record_device_state(
            DeviceId::PmicPower,
            if chgr1.is_some() || usbin_rt.is_some() {
                DeviceLifecycle::Operational
            } else {
                DeviceLifecycle::Unavailable
            },
            vbat_now,
        );
    }

    PMIC_STATE.lock().report
}

pub fn report() -> PmicPowerReport {
    PMIC_STATE.lock().report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adc5_scaling_and_lipo_soc_stay_truthful() {
        // VBAT 1/3 prescale: ~4200 mV -> raw ~ 12233
        let mv = scale_adc5_mv(12_233, 1, 3);
        assert!((4195..=4205).contains(&mv));
        // USB_IN div-16: ~5000 mV -> raw ~ 2731
        let vbus = scale_adc5_mv(2731, 1, 16);
        assert!((4990..=5010).contains(&vbus));
        // Out of range / invalid raw code clamps cleanly to 0 & None SoC
        assert_eq!(scale_adc5_mv(0x9000, 1, 3), 0);
        assert_eq!(estimate_lipo_soc_pct(0), None);
        assert_eq!(estimate_lipo_soc_pct(3400), Some(0));
        assert_eq!(estimate_lipo_soc_pct(4350), Some(100));
        assert_eq!(estimate_lipo_soc_pct(3875), Some(50));
    }

    #[test]
    fn pon_rt_sts_decoder_tracks_power_and_resin_keys() {
        assert_eq!(decode_pon_rt_sts(0x00), (false, false, false));
        assert_eq!(decode_pon_rt_sts(0x01), (true, false, false));
        assert_eq!(decode_pon_rt_sts(0x03), (true, true, false));
        assert_eq!(decode_pon_rt_sts(0x05), (true, false, true));
    }
}

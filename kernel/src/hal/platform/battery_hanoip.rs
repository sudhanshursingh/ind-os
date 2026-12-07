//! Moto G60 (`hanoip`) Extended PM6150 Fuel Gauge (`QPNP QG`), Charger (`SMB5`) & NTC Battery Temp HAL
//!
//! Hardware registers grounded in `tools/hanoip_assets/hanoip.dts`:
//! - `qcom,qgauge@4800` (`SID 0, PID 0x48`): `QG_STATUS1 (0x08)`
//! - `qcom,qpnp-smb5` (`SID 0`): `CHGR@1000` (`STATUS_5 0x0A`), `BATIF@1200` (`RT_STS 0x10`),
//!   `USBIN@1300` (`APSD_RESULT 0x08`)
//! - `vadc@3100` (`SID 0, PID 0x31`): `ADC5_CH_BAT_THERM (0x4A, ratiometric)` & `ADC5_CH_VPH_PWR (0x83)`

#![allow(dead_code)]

use crate::sync::Spinlock;
#[cfg(not(test))]
use crate::hal::platform::hanoip_pmic::{
    self, PID_QPNP_QG, PID_SMB5_CHGR, PID_SMB5_USBIN, PID_VADC, PM6150_SID_MAIN,
};

pub const PID_SMB5_BATIF: u8 = 0x12;
pub const SMB5_CHGR_STATUS_5: u8 = 0x0A;
pub const SMB5_BATIF_RT_STS: u8 = 0x10;
pub const SMB5_USBIN_APSD_RESULT_STATUS: u8 = 0x08;
pub const QG_STATUS1_REG: u8 = 0x08;
pub const QG_STATUS2_REG: u8 = 0x09;

pub const ADC5_CH_BAT_THERM: u8 = 0x4A;
pub const ADC5_CH_VPH_PWR: u8 = 0x83;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryHardwareExtras {
    pub probed: bool,
    pub chgr_status_5: u8,
    pub batif_rt_sts: u8,
    pub apsd_result: u8,
    pub qg_status1: u8,
    pub batt_therm_raw: Option<u16>,
    pub batt_therm_deci_c: Option<i16>,
}

impl BatteryHardwareExtras {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            chgr_status_5: 0,
            batif_rt_sts: 0,
            apsd_result: 0,
            qg_status1: 0,
            batt_therm_raw: None,
            batt_therm_deci_c: None,
        }
    }
}

static BATTERY_EXTRAS: Spinlock<BatteryHardwareExtras> =
    Spinlock::new(BatteryHardwareExtras::empty());

pub fn extras() -> BatteryHardwareExtras {
    *BATTERY_EXTRAS.lock()
}

/// Converts a ratiometric 15-bit `ADC5_CH_BAT_THERM` (`0x4A`) sample to deci-Celsius (`0.1 C`),
/// returning `None` if raw sample indicates open/shorted/disconnected NTC (`< 1800` or `> 14800`).
pub const fn decode_bat_therm_deci_c(adc_code: u16) -> Option<i16> {
    if adc_code < 1_800 || adc_code > 14_800 {
        return None;
    }
    // QCOM PM6150 100k NTC ratiometric curve (`1.875 V` ref = 16384 full-scale; ~8192 at 25 C;
    // cold temperatures raise resistance/voltage toward 13500; hot lowers toward 2400).
    // Piecewise linear interpolation matching stock SM7150 battery NTC curve (0 C .. 60 C):
    //   13200 ->  0.0 C (0)
    //   11400 -> 10.0 C (100)
    //    8192 -> 25.0 C (250)
    //    6100 -> 35.0 C (350)
    //    4300 -> 45.0 C (450)
    //    2600 -> 60.0 C (600)
    let c = adc_code as i32;
    let dc = if c >= 11_400 {
        // 0 C .. 10 C over [13200 .. 11400]
        ((13_200 - c) * 100) / 1_800
    } else if c >= 8_192 {
        // 10 C .. 25 C over [11400 .. 8192]
        100 + ((11_400 - c) * 150) / 3_208
    } else if c >= 6_100 {
        // 25 C .. 35 C over [8192 .. 6100]
        250 + ((8_192 - c) * 100) / 2_092
    } else if c >= 4_300 {
        // 35 C .. 45 C over [6100 .. 4300]
        350 + ((6_100 - c) * 100) / 1_800
    } else {
        // 45 C .. 60 C over [4300 .. 2600]
        450 + ((4_300 - c) * 150) / 1_700
    };
    Some(dc as i16)
}

pub fn prepare_adc5_therm_params(params: &mut [u8; 6], ch: u8) {
    params[0] = (params[0] & !0x0C) | (0x01 << 2); // Decimation 512
    params[2] = ch;                                // ADC5_USR_CH_SEL_CTL (0x44)
    params[4] |= 0x80;                             // ADC5_USR_EN_CTL1 (0x46)
    params[5] |= 0x80;                             // ADC5_USR_CONV_REQ (0x47)
}

#[cfg(not(test))]
fn read_adc5_therm_blocking() -> Option<u16> {
    const ADC5_USR_STATUS1: u8 = 0x08;
    const ADC5_USR_DIG_PARAM: u8 = 0x42;
    const ADC5_USR_DATA0: u8 = 0x50;

    let mut params = [0u8; 6];
    crate::drivers::spmi::spmi_obsrvr_read(PM6150_SID_MAIN, PID_VADC, ADC5_USR_DIG_PARAM, &mut params).ok()?;
    prepare_adc5_therm_params(&mut params, ADC5_CH_BAT_THERM);
    crate::drivers::spmi::spmi_chnl_write(PM6150_SID_MAIN, PID_VADC, ADC5_USR_DIG_PARAM, &params).ok()?;
    for _ in 0..8000 {
        let sts = crate::drivers::spmi::spmi_obsrvr_read_u8(PM6150_SID_MAIN, PID_VADC, ADC5_USR_STATUS1).ok()?;
        if (sts & 0x01) != 0 && (sts & 0x02) == 0 {
            let mut raw = [0u8; 2];
            crate::drivers::spmi::spmi_obsrvr_read(PM6150_SID_MAIN, PID_VADC, ADC5_USR_DATA0, &mut raw).ok()?;
            return Some(u16::from_le_bytes(raw));
        }
        core::hint::spin_loop();
    }
    None
}

#[cfg(not(test))]
pub fn poll_battery_extras() -> BatteryHardwareExtras {
    let pmic = hanoip_pmic::report();
    if !pmic.initialized {
        return BatteryHardwareExtras::empty();
    }
    let chgr_status_5 = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN, PID_SMB5_CHGR, SMB5_CHGR_STATUS_5,
    ).unwrap_or(0);
    let batif_rt_sts = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN, PID_SMB5_BATIF, SMB5_BATIF_RT_STS,
    ).unwrap_or(0);
    let apsd_result = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN, PID_SMB5_USBIN, SMB5_USBIN_APSD_RESULT_STATUS,
    ).unwrap_or(0);
    let qg_status1 = crate::drivers::spmi::spmi_obsrvr_read_u8(
        PM6150_SID_MAIN, PID_QPNP_QG, QG_STATUS1_REG,
    ).unwrap_or(0);

    let batt_therm_raw = if pmic.vadc_ee_writable {
        read_adc5_therm_blocking()
    } else {
        None
    };
    let batt_therm_deci_c = batt_therm_raw.and_then(decode_bat_therm_deci_c);

    let ext = BatteryHardwareExtras {
        probed: true,
        chgr_status_5,
        batif_rt_sts,
        apsd_result,
        qg_status1,
        batt_therm_raw,
        batt_therm_deci_c,
    };
    *BATTERY_EXTRAS.lock() = ext;
    ext
}

#[cfg(test)]
pub fn poll_battery_extras() -> BatteryHardwareExtras {
    BatteryHardwareExtras::empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bat_therm_ratiometric_curve_and_open_circuit_bounds() {
        assert_eq!(decode_bat_therm_deci_c(8192), Some(250));
        assert_eq!(decode_bat_therm_deci_c(11400), Some(100));
        assert_eq!(decode_bat_therm_deci_c(4300), Some(450));
        assert_eq!(decode_bat_therm_deci_c(400), None);
        assert_eq!(decode_bat_therm_deci_c(16_000), None);

        let mut regs = [0u8; 6];
        prepare_adc5_therm_params(&mut regs, ADC5_CH_BAT_THERM);
        assert_eq!(regs[2], ADC5_CH_BAT_THERM);
        assert_eq!(regs[4] & 0x80, 0x80);
        assert_eq!(regs[5] & 0x80, 0x80);
    }
}

//! Shared Battery & Power Telemetry State (`A1`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap (`INV-COMP-002`).
//! Honesty rule (`Rule N-02`): Never fabricates battery percentage, voltage, or temperature.
//! When the fuel gauge / VADC is unprobed or unavailable (e.g. host tests or locked EE),
//! `telemetry_valid = false` and UI surfaces display explicit unavailable state (`--%`).

#![forbid(unsafe_code)]

use crate::ui::components::format_u64_buf;

pub const BATTERY_LOW_PCT: u8 = 15;
pub const BATTERY_CRITICAL_PCT: u8 = 5;
pub const BATTERY_LOW_MV: u32 = 3_480;
pub const BATTERY_CRITICAL_MV: u32 = 3_320;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryChargingState {
    Unknown = 0,
    Charging = 1,
    Discharging = 2,
    Full = 3,
    NotCharging = 4,
}

impl BatteryChargingState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown (PMIC pending)",
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::Full => "Full",
            Self::NotCharging => "Not Charging",
        }
    }

    pub const fn is_charging(self) -> bool {
        matches!(self, Self::Charging)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargingSource {
    None = 0,
    UsbSdp = 1,
    UsbCdp = 2,
    AcDcp = 3,
    QuickCharge = 4,
    UsbPd = 5,
    UnknownUsb = 6,
}

impl ChargingSource {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Battery Only",
            Self::UsbSdp => "USB (SDP 500mA)",
            Self::UsbCdp => "USB (CDP 1.5A)",
            Self::AcDcp => "AC Charger (DCP)",
            Self::QuickCharge => "Quick Charge",
            Self::UsbPd => "USB-C PD",
            Self::UnknownUsb => "USB (Detecting)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::None => "Battery",
            Self::UsbSdp => "USB",
            Self::UsbCdp => "USB-C",
            Self::AcDcp => "AC",
            Self::QuickCharge => "QC",
            Self::UsbPd => "PD",
            Self::UnknownUsb => "USB?",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryHealth {
    Unknown = 0,
    Good = 1,
    Cold = 2,
    Overheat = 3,
    UnderVoltage = 4,
    SensorMissing = 5,
}

impl BatteryHealth {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Good => "Good",
            Self::Cold => "Cold (< 0 C)",
            Self::Overheat => "Overheat (> 45 C)",
            Self::UnderVoltage => "Under-Voltage",
            Self::SensorMissing => "Batt ID/Therm Missing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BatteryAlertLevel {
    Normal = 0,
    Low = 1,
    Critical = 2,
}

impl BatteryAlertLevel {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Low => "Low Battery (<=15%)",
            Self::Critical => "Critical Battery (<=5%)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryStatusSnapshot {
    pub telemetry_valid: bool,
    pub pmic_probed: bool,
    pub vadc_writable: bool,
    pub soc_pct: Option<u8>,
    pub vbat_mv: Option<u32>,
    pub vbus_mv: Option<u32>,
    pub temp_deci_c: Option<i16>,
    pub charging_state: BatteryChargingState,
    pub charging_source: ChargingSource,
    pub health: BatteryHealth,
    pub alert_level: BatteryAlertLevel,
    pub usb_present: bool,
    pub chgr_status_1: u8,
    pub apsd_raw: u8,
    pub qg_status1: u8,
    pub refresh_count: u32,
    pub status_summary: &'static str,
}

impl BatteryStatusSnapshot {
    /// True when SoC comes from VBAT-OCV fallback rather than the PM6150 QGauge hardware counter.
    pub const fn is_soc_estimated(&self) -> bool {
        self.telemetry_valid && self.qg_status1 == 0
    }

    pub const fn unavailable() -> Self {
        Self {
            telemetry_valid: false,
            pmic_probed: false,
            vadc_writable: false,
            soc_pct: None,
            vbat_mv: None,
            vbus_mv: None,
            temp_deci_c: None,
            charging_state: BatteryChargingState::Unknown,
            charging_source: ChargingSource::None,
            health: BatteryHealth::Unknown,
            alert_level: BatteryAlertLevel::Normal,
            usb_present: false,
            chgr_status_1: 0,
            apsd_raw: 0,
            qg_status1: 0,
            refresh_count: 0,
            status_summary: "Fuel gauge/VADC unprobed (host or locked)",
        }
    }
}

/// Decodes PM6150 SMB5 `CHGR_BATTERY_CHARGER_STATUS_1` (`0x1006`) + USB present + SoC.
pub const fn decode_smb5_charging_state(
    chgr_sts1: u8,
    usb_present: bool,
    soc_pct: Option<u8>,
) -> BatteryChargingState {
    if !usb_present {
        return BatteryChargingState::Discharging;
    }
    let st = chgr_sts1 & 0x07;
    match st {
        // 0=TRICKLE, 1=PRE_CHG, 2=FAST_CHG, 3=FULLON, 4=TAPER (upstream qcom smb5-lib.h)
        0 | 1 | 2 | 3 | 4 => BatteryChargingState::Charging,
        // 5=TERMINATE_CHARGE
        5 => {
            if matches!(soc_pct, Some(p) if p >= 98) {
                BatteryChargingState::Full
            } else {
                BatteryChargingState::Charging
            }
        }
        // 6=INHIBIT_CHARGE
        6 => BatteryChargingState::Full,
        // 7=DISABLE_CHARGE
        _ => {
            if matches!(soc_pct, Some(p) if p >= 99) {
                BatteryChargingState::Full
            } else {
                BatteryChargingState::NotCharging
            }
        }
    }
}

/// Decodes PM6150 SMB5 `USBIN_APSD_RESULT_STATUS` (`0x1308`).
pub const fn decode_smb5_apsd_source(usb_present: bool, apsd_raw: u8, typec_misc: u8) -> ChargingSource {
    if !usb_present {
        return ChargingSource::None;
    }
    if (apsd_raw & (1 << 5 | 1 << 6)) != 0 {
        return ChargingSource::QuickCharge;
    }
    if (apsd_raw & (1 << 3)) != 0 {
        return ChargingSource::AcDcp;
    }
    if (apsd_raw & (1 << 2)) != 0 {
        return ChargingSource::UsbCdp;
    }
    if (apsd_raw & (1 << 0 | 1 << 1)) != 0 {
        return ChargingSource::UsbSdp;
    }
    if (typec_misc & 0x0F) != 0 {
        return ChargingSource::UsbPd;
    }
    ChargingSource::UnknownUsb
}

pub const fn evaluate_alert_level(
    telemetry_valid: bool,
    soc_pct: Option<u8>,
    vbat_mv: Option<u32>,
    charging_state: BatteryChargingState,
) -> BatteryAlertLevel {
    if !telemetry_valid || charging_state.is_charging() {
        return BatteryAlertLevel::Normal;
    }
    if let Some(p) = soc_pct {
        if p <= BATTERY_CRITICAL_PCT {
            return BatteryAlertLevel::Critical;
        }
        if p <= BATTERY_LOW_PCT {
            return BatteryAlertLevel::Low;
        }
    }
    if let Some(mv) = vbat_mv {
        if mv <= BATTERY_CRITICAL_MV {
            return BatteryAlertLevel::Critical;
        }
        if mv <= BATTERY_LOW_MV {
            return BatteryAlertLevel::Low;
        }
    }
    BatteryAlertLevel::Normal
}

pub const fn evaluate_battery_health(
    pmic_probed: bool,
    vbat_mv: Option<u32>,
    temp_deci_c: Option<i16>,
    batif_rt_sts: u8,
) -> BatteryHealth {
    if !pmic_probed {
        return BatteryHealth::Unknown;
    }
    if (batif_rt_sts & ((1 << 4) | (1 << 5))) != 0 {
        return BatteryHealth::SensorMissing;
    }
    if let Some(dc) = temp_deci_c {
        if dc >= 450 {
            return BatteryHealth::Overheat;
        }
        if dc <= 0 {
            return BatteryHealth::Cold;
        }
    }
    if let Some(mv) = vbat_mv {
        if mv < BATTERY_CRITICAL_MV {
            return BatteryHealth::UnderVoltage;
        }
        return BatteryHealth::Good;
    }
    BatteryHealth::Unknown
}

/// Evaluates an honest `BatteryStatusSnapshot` from raw PM6150 telemetry.
#[allow(clippy::too_many_arguments)]
pub const fn build_battery_snapshot(
    pmic_probed: bool,
    vadc_writable: bool,
    vbat_mv: Option<u32>,
    vbus_mv: Option<u32>,
    soc_pct: Option<u8>,
    temp_deci_c: Option<i16>,
    usb_present: bool,
    chgr_status_1: u8,
    apsd_raw: u8,
    typec_misc: u8,
    batif_rt_sts: u8,
    qg_status1: u8,
    refresh_count: u32,
) -> BatteryStatusSnapshot {
    if !pmic_probed {
        return BatteryStatusSnapshot::unavailable();
    }
    let telemetry_valid = vbat_mv.is_some() && soc_pct.is_some();
    let charging_state = if telemetry_valid || usb_present {
        decode_smb5_charging_state(chgr_status_1, usb_present, soc_pct)
    } else {
        BatteryChargingState::Unknown
    };
    let charging_source = decode_smb5_apsd_source(usb_present, apsd_raw, typec_misc);
    let health = evaluate_battery_health(pmic_probed, vbat_mv, temp_deci_c, batif_rt_sts);
    let alert_level = evaluate_alert_level(telemetry_valid, soc_pct, vbat_mv, charging_state);

    let status_summary = if !telemetry_valid {
        if vadc_writable {
            "Battery monitor initialized; waiting for sample"
        } else {
            "Battery telemetry inaccessible"
        }
    } else if matches!(alert_level, BatteryAlertLevel::Critical) {
        "Critical battery level — connect charger"
    } else if matches!(alert_level, BatteryAlertLevel::Low) {
        "Low battery level"
    } else {
        match charging_state {
            BatteryChargingState::Charging => "Charging",
            BatteryChargingState::Full => "Battery full",
            BatteryChargingState::Discharging => "On battery power",
            BatteryChargingState::NotCharging => "Charger connected (not charging)",
            BatteryChargingState::Unknown => "Battery telemetry active",
        }
    };

    BatteryStatusSnapshot {
        telemetry_valid,
        pmic_probed,
        vadc_writable,
        soc_pct,
        vbat_mv,
        vbus_mv,
        temp_deci_c,
        charging_state,
        charging_source,
        health,
        alert_level,
        usb_present,
        chgr_status_1,
        apsd_raw,
        qg_status1,
        refresh_count,
        status_summary,
    }
}

/// Formats compact status-bar / quick-settings battery badge (`"--%"`, `"84%"`, `"84%+"`, `"100%="`).
pub fn format_battery_badge<'a>(snap: &BatteryStatusSnapshot, buf: &'a mut [u8; 12]) -> &'a str {
    let mut pos = 0usize;
    if !snap.telemetry_valid {
        if snap.usb_present {
            let s = b"CHG";
            let n = s.len().min(buf.len());
            buf[..n].copy_from_slice(&s[..n]);
            return core::str::from_utf8(&buf[..n]).unwrap_or("CHG");
        }
        let s = b"--%";
        let n = s.len().min(buf.len());
        buf[..n].copy_from_slice(&s[..n]);
        return core::str::from_utf8(&buf[..n]).unwrap_or("--%");
    }
    let soc = snap.soc_pct.unwrap_or(0).min(100);
    let mut nbuf = [0u8; 20];
    let num_s = format_u64_buf(soc as u64, &mut nbuf);
    for &b in num_s.as_bytes() {
        if pos < buf.len() {
            buf[pos] = b;
            pos += 1;
        }
    }
    if pos < buf.len() {
        buf[pos] = b'%';
        pos += 1;
    }
    if snap.charging_state == BatteryChargingState::Charging && pos < buf.len() {
        buf[pos] = b'+';
        pos += 1;
    } else if snap.charging_state == BatteryChargingState::Full && pos < buf.len() {
        buf[pos] = b'=';
        pos += 1;
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("--%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_battery_never_fabricates_percentage_or_voltage() {
        let s = BatteryStatusSnapshot::unavailable();
        assert!(!s.telemetry_valid);
        assert_eq!(s.soc_pct, None);
        assert_eq!(s.vbat_mv, None);
        assert_eq!(s.temp_deci_c, None);
        let mut buf = [0u8; 12];
        assert_eq!(format_battery_badge(&s, &mut buf), "--%");
    }

    #[test]
    fn smb5_apsd_and_charging_states_decode_accurately() {
        let chg = build_battery_snapshot(
            true,
            true,
            Some(4120),
            Some(5080),
            Some(76),
            Some(312), // 31.2 C
            true,
            0x02,      // FAST_CHG
            1 << 5,    // QC2.0
            0x01,
            0x00,
            0x01,
            1,
        );
        assert!(chg.telemetry_valid);
        assert_eq!(chg.charging_state, BatteryChargingState::Charging);
        assert_eq!(chg.charging_source, ChargingSource::QuickCharge);
        assert_eq!(chg.health, BatteryHealth::Good);
        assert_eq!(chg.alert_level, BatteryAlertLevel::Normal);
        let mut buf = [0u8; 12];
        assert_eq!(format_battery_badge(&chg, &mut buf), "76%+");

        let full = build_battery_snapshot(
            true, true, Some(4380), Some(5020), Some(100), Some(280), true, 0x05, 1 << 3, 0, 0, 0x01, 2,
        );
        assert_eq!(full.charging_state, BatteryChargingState::Full);
        assert_eq!(full.charging_source, ChargingSource::AcDcp);
    }

    #[test]
    fn low_and_critical_battery_thresholds_suppress_while_charging() {
        let crit = build_battery_snapshot(
            true, true, Some(3300), None, Some(4), Some(250), false, 0x07, 0, 0, 0, 0x01, 3,
        );
        assert_eq!(crit.alert_level, BatteryAlertLevel::Critical);
        assert_eq!(crit.health, BatteryHealth::UnderVoltage);

        let low = build_battery_snapshot(
            true, true, Some(3470), None, Some(14), Some(250), false, 0x07, 0, 0, 0, 0x01, 4,
        );
        assert_eq!(low.alert_level, BatteryAlertLevel::Low);

        // Plugging charger clears low/critical discharge alert cleanly
        let plugged = build_battery_snapshot(
            true, true, Some(3470), Some(5000), Some(14), Some(250), true, 0x02, 1 << 0, 0, 0, 0x01, 5,
        );
        assert_eq!(plugged.alert_level, BatteryAlertLevel::Normal);
    }
}

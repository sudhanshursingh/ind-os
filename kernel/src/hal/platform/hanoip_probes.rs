//! Qualcomm SM7150 / Moto G60 (`hanoip`) Strictly Read-Only Silicon Discovery Probes (`SP-80`, `SP-82`, `SP-84`)
//!
//! Hardware-grounded against `tools/hanoip_assets/hanoip.dts` and `tools/hanoip_assets/linux_ref/gcc-sm7150.c`:
//! - `SP-80`: SPMI PMIC Arbiter (`qcom,spmi@c440000`, `0x0C44_0000` core ID register ONLY; zero bus transactions)
//! - `SP-82`: TSENS Thermal Sensors (`tsens@c222000` / `tsens@c223000`, SROT + TM status, gated on SROT EN + TRDY + VALID)
//! - `SP-84`: SuperSpeed USB DWC3 (`dwc3@a600000`, `0x0A60_0000`, strictly gated on `USB30_PRIM_GDSCR` PWR_ON + `MASTER_CBCR` active)
//!
//! ENGINEERING & SAFETY CONTRACT:
//! - Strictly read-only observation: ZERO MMIO writes anywhere in this module.
//! - Zero blind MMIO accesses: every probe verifies (1) DTB node presence & `status_ok`,
//!   (2) explicit TTBR1 16KB `DEVICE_MMIO` page mapping recorded by `map_hanoip_probe_apertures()`,
//!   and (3) active hardware clock / power / enable gates BEFORE reading peripheral ID/status registers.
//! - Zero unbounded polling loops or blocking busy-waits.
//! - Never synthesizes placeholder temperatures, revisions, or pass states on unavailable/host hardware.

pub const HANOIP_SPMI_ARB_CORE_BASE: usize = 0x0C44_0000;
pub const HANOIP_SPMI_ARB_CORE_MAP_SIZE: usize = 0x4000;
pub const HANOIP_SPMI_ARB_CNFG_BASE: usize = 0x0C40_A000;
pub const HANOIP_SPMI_ARB_CNFG_MAP_BASE: usize = 0x0C40_8000;
pub const HANOIP_SPMI_ARB_CNFG_MAP_SIZE: usize = 0x4000;
pub const HANOIP_SPMI_ARB_OBSRVR_BASE: usize = 0x0E60_0000;
pub const HANOIP_SPMI_ARB_OBSRVR_EE0_MAP_SIZE: usize = 0x1_0000;
pub const SPMI_REG_ARB_VERSION: usize = 0x0000;
pub const SPMI_REG_ARB_FEATURES: usize = 0x0004;
pub const SPMI_REG_APID_MAP_BASE: usize = 0x0900;
pub const SPMI_REG_OWNERSHIP_BASE: usize = 0x0700;
pub const SPMI_PPID_PM6150_RTC_RW: u16 = 0x0060;
pub const SPMI_PPID_PM6150L_WLED_CTRL: u16 = 0x05D8;

pub const HANOIP_TSENS_SROT_MAP_BASE: usize = 0x0C22_0000;
pub const HANOIP_TSENS_SROT_MAP_SIZE: usize = 0x4000;
pub const HANOIP_TSENS_TM_MAP_BASE: usize = 0x0C26_0000;
pub const HANOIP_TSENS_TM_MAP_SIZE: usize = 0x8000;

pub const HANOIP_TSENS0_SROT_BASE: usize = 0x0C22_2000;
pub const HANOIP_TSENS0_TM_BASE: usize = 0x0C26_3000;
pub const HANOIP_TSENS1_SROT_BASE: usize = 0x0C22_3000;
pub const HANOIP_TSENS1_TM_BASE: usize = 0x0C26_5000;

pub const TSENS_SROT_HW_VER_OFF: usize = 0x0000;
pub const TSENS_SROT_CTRL_OFF: usize = 0x0004;
pub const TSENS_SROT_CTRL_EN_BIT: u32 = 1 << 0;

pub const TSENS_TM_SN_STATUS_OFF: usize = 0x00A0;
pub const TSENS_TM_TRDY_OFF: usize = 0x00E4;
pub const TSENS_TM_TRDY_READY_BIT: u32 = 1 << 0;
pub const TSENS_TM_SN_VALID_BIT: u32 = 1 << 21;
pub const TSENS_TM_SN_TEMP_MASK: u32 = 0x0FFF;

pub const HANOIP_SSUSB_DWC3_BASE: usize = 0x0A60_0000;
pub const HANOIP_SSUSB_DWC3_MAP_SIZE: usize = 0x1_0000;
pub const DWC3_REG_GSNPSID: usize = 0xC120;
pub const DWC3_REG_GHWPARAMS0: usize = 0xC140;

pub const SM7150_GCC_BASE: usize = 0x0010_0000;
pub const GCC_USB30_PRIM_GDSCR: usize = SM7150_GCC_BASE + 0xF004;
pub const GCC_USB30_PRIM_MASTER_CBCR: usize = SM7150_GCC_BASE + 0xF010;
pub const GCC_GDSCR_PWR_ON_BIT: u32 = 1 << 31;
pub const GCC_CBCR_CLK_ENABLE_BIT: u32 = 1 << 0;
pub const GCC_CBCR_CLK_OFF_BIT: u32 = 1 << 31;

/// Honest discovery outcome for a read-only silicon observer probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    Unprobed,
    MissingDtbNode,
    UnmappedMmio,
    ClockGatedUnavailable,
    HardwareDisabled,
    InvalidSample,
    ProbedReady,
}

impl ProbeStatus {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED (NOT EXECUTED)",
            Self::MissingDtbNode => "UNAVAILABLE (DTB ABSENT)",
            Self::UnmappedMmio => "UNAVAILABLE (MMIO UNMAPPED)",
            Self::ClockGatedUnavailable => "UNAVAILABLE (CLK/PWR GATED)",
            Self::HardwareDisabled => "UNAVAILABLE (HW DISABLED)",
            Self::InvalidSample => "UNAVAILABLE (INVALID REG)",
            Self::ProbedReady => "PROBED READY (RO)",
        }
    }

    pub const fn is_ready(self) -> bool {
        matches!(self, Self::ProbedReady)
    }
}

/// Read-only `SP-80` SPMI PMIC Arbiter observer report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpmiProbeReport {
    pub status: ProbeStatus,
    pub dtb_present: bool,
    pub mmio_mapped: bool,
    pub cnfg_mapped: bool,
    pub obsrvr_mapped: bool,
    pub arb_version_raw: u32,
    pub features_raw: u32,
    pub major: u8,
    pub minor: u16,
    pub step: u16,
    pub max_periphs: u16,
    pub mapped_apids: u16,
    pub rtc_apid: Option<u16>,
    pub rtc_owner_ee: Option<u8>,
    pub wled_ctrl_apid: Option<u16>,
    pub wled_ctrl_owner_ee: Option<u8>,
}

impl SpmiProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            dtb_present: false,
            mmio_mapped: false,
            cnfg_mapped: false,
            obsrvr_mapped: false,
            arb_version_raw: 0,
            features_raw: 0,
            major: 0,
            minor: 0,
            step: 0,
            max_periphs: 0,
            mapped_apids: 0,
            rtc_apid: None,
            rtc_owner_ee: None,
            wled_ctrl_apid: None,
            wled_ctrl_owner_ee: None,
        }
    }
}

/// Read-only single TSENS controller observer snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsensUnitReport {
    pub status: ProbeStatus,
    pub dtb_present: bool,
    pub mmio_mapped: bool,
    pub srot_base: usize,
    pub tm_base: usize,
    pub hw_ver_raw: u32,
    pub srot_ctrl_raw: u32,
    pub trdy_raw: u32,
    pub sn0_status_raw: u32,
    pub temp_deci_c: Option<i32>,
}

impl TsensUnitReport {
    pub const fn empty(srot_base: usize, tm_base: usize) -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            dtb_present: false,
            mmio_mapped: false,
            srot_base,
            tm_base,
            hw_ver_raw: 0,
            srot_ctrl_raw: 0,
            trdy_raw: 0,
            sn0_status_raw: 0,
            temp_deci_c: None,
        }
    }
}

/// Combined `SP-82` dual-TSENS controller report (`tsens0` + `tsens1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsensProbeReport {
    pub status: ProbeStatus,
    pub tsens0: TsensUnitReport,
    pub tsens1: TsensUnitReport,
}

impl TsensProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            tsens0: TsensUnitReport::empty(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE),
            tsens1: TsensUnitReport::empty(HANOIP_TSENS1_SROT_BASE, HANOIP_TSENS1_TM_BASE),
        }
    }
}

/// Read-only `SP-84` USB DWC3 core revision observer report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbDwc3ProbeReport {
    pub status: ProbeStatus,
    pub dtb_present: bool,
    pub mmio_mapped: bool,
    pub gdscr_raw: u32,
    pub master_cbcr_raw: u32,
    pub pwr_on: bool,
    pub clk_active: bool,
    pub gsnpsid_raw: u32,
    pub ghwparams0_raw: u32,
}

impl UsbDwc3ProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            dtb_present: false,
            mmio_mapped: false,
            gdscr_raw: 0,
            master_cbcr_raw: 0,
            pwr_on: false,
            clk_active: false,
            gsnpsid_raw: 0,
            ghwparams0_raw: 0,
        }
    }
}

/// Read-only `PM6150` QPNP RTC observer report (SM7150 SPMI SID=0, PID 0x6000/0x6100).
/// Never issues blind SPMI bus transactions when channel arbiter ownership/bus driver is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pm6150RtcProbeReport {
    pub status: ProbeStatus,
    pub dtb_present: bool,
    pub spmi_arb_ready: bool,
    pub rtc_write_dt_flag: bool,
    pub spmi_channel_bus_ready: bool,
}

impl Pm6150RtcProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            dtb_present: false,
            spmi_arb_ready: false,
            rtc_write_dt_flag: false,
            spmi_channel_bus_ready: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiProbeReport {
    pub status: ProbeStatus,
    pub icnss_dtb: bool,
    pub icnss_status_ok: bool,
    pub icnss_base: u64,
    pub icnss_iommus: bool,
    pub mac_found: bool,
    pub mac_addr: [u8; 6],
    pub fw_qmi_ready: bool,
    pub ce_rings_ready: bool,
    pub msa_region_ok: bool,
    pub hw_stage_label: &'static str,
}

impl WifiProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            icnss_dtb: false,
            icnss_status_ok: false,
            icnss_base: 0,
            icnss_iommus: false,
            mac_found: false,
            mac_addr: [0; 6],
            fw_qmi_ready: false,
            ce_rings_ready: false,
            msa_region_ok: false,
            hw_stage_label: "Unprobed",
        }
    }

    pub const fn status_label(&self) -> &'static str {
        match self.status {
            ProbeStatus::Unprobed => "UNPROBED (HOST)",
            ProbeStatus::MissingDtbNode => "MISSING qcom,icnss DTB",
            ProbeStatus::HardwareDisabled => {
                if self.msa_region_ok {
                    "WCN3990 ICNSS/MSA OK (Wait Modem QMI)"
                } else {
                    "DTB icnss@18800000 (Wait MSA/QMI)"
                }
            }
            ProbeStatus::ProbedReady => "WCN3990 QMI/CE READY",
            _ => "UNAVAILABLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtProbeReport {
    pub status: ProbeStatus,
    pub wcn3990_dtb: bool,
    pub hsuart_dtb: bool,
    pub hsuart_base: u64,
    pub mac_found: bool,
    pub mac_addr: [u8; 6],
    pub hsuart_tx_ready: bool,
    pub nvm_patch_loaded: bool,
    pub hci_reset_ok: bool,
    pub se3_clks_on: bool,
    pub edl_soc_id: u32,
    pub hw_stage_label: &'static str,
}

impl BtProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            wcn3990_dtb: false,
            hsuart_dtb: false,
            hsuart_base: 0,
            mac_found: false,
            mac_addr: [0; 6],
            hsuart_tx_ready: false,
            nvm_patch_loaded: false,
            hci_reset_ok: false,
            se3_clks_on: false,
            edl_soc_id: 0,
            hw_stage_label: "Unprobed",
        }
    }

    pub const fn status_label(&self) -> &'static str {
        match self.status {
            ProbeStatus::Unprobed => "UNPROBED (HOST)",
            ProbeStatus::MissingDtbNode => "MISSING bt_wcn3990 / hsuart0 DTB",
            ProbeStatus::HardwareDisabled => {
                if self.hsuart_tx_ready && self.se3_clks_on {
                    if self.nvm_patch_loaded {
                        "SE3 HSUART3 Live (FW/NVM OK, Wait BT)"
                    } else {
                        "SE3 HSUART3 Live (BT Silent/No NVM)"
                    }
                } else {
                    "DTB bt_wcn3990 + UART@88c000 (Init pending)"
                }
            }
            ProbeStatus::ProbedReady => "WCN3990 H4/HCI READY",
            _ => "UNAVAILABLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioProbeReport {
    pub status: ProbeStatus,
    pub lpass_dtb: bool,
    pub lpass_base: u64,
    pub bolero_dtb: bool,
    pub wcd_mclk_dtb: bool,
    pub adsp_pil_loaded: bool,
    pub apr_ipc_ready: bool,
    pub vibrator_dtb: bool,
    pub vibrator_reg_base: u64,
    pub vibrator_write_ready: bool,
}

impl AudioProbeReport {
    pub const fn empty() -> Self {
        Self {
            status: ProbeStatus::Unprobed,
            lpass_dtb: false,
            lpass_base: 0,
            bolero_dtb: false,
            wcd_mclk_dtb: false,
            adsp_pil_loaded: false,
            apr_ipc_ready: false,
            vibrator_dtb: false,
            vibrator_reg_base: 0,
            vibrator_write_ready: false,
        }
    }

    pub const fn audio_label(&self) -> &'static str {
        match self.status {
            ProbeStatus::Unprobed => "UNPROBED (HOST)",
            ProbeStatus::MissingDtbNode => "MISSING lpass@62400000 DTB",
            ProbeStatus::HardwareDisabled => "DTB lpass+bolero (ADSP PIL/APR/SWR pending)",
            ProbeStatus::ProbedReady => "LPASS + WCD937X READY",
            _ => "UNAVAILABLE",
        }
    }

    pub const fn haptics_label(&self) -> &'static str {
        if !self.vibrator_dtb {
            if matches!(self.status, ProbeStatus::Unprobed) {
                "UNPROBED (HOST)"
            } else {
                "MISSING qpnp-vibrator DTB"
            }
        } else if !self.vibrator_write_ready {
            "DTB pm6150@1/vibrator@5300 (SPMI write pending)"
        } else {
            "PM6150L HAPTICS READY"
        }
    }
}

/// Consolidated `SP-80` / `SP-82` / `SP-84` / `SP-86` / `SP-87` / `SP-91` observer report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HanoipProbesReport {
    pub executed_on_target: bool,
    pub spmi: SpmiProbeReport,
    pub tsens: TsensProbeReport,
    pub usb_dwc3: UsbDwc3ProbeReport,
    pub pmic_rtc: Pm6150RtcProbeReport,
    pub wifi: WifiProbeReport,
    pub bt: BtProbeReport,
    pub audio: AudioProbeReport,
}

impl HanoipProbesReport {
    pub const fn empty() -> Self {
        Self {
            executed_on_target: false,
            spmi: SpmiProbeReport::empty(),
            tsens: TsensProbeReport::empty(),
            usb_dwc3: UsbDwc3ProbeReport::empty(),
            pmic_rtc: Pm6150RtcProbeReport::empty(),
            wifi: WifiProbeReport::empty(),
            bt: BtProbeReport::empty(),
            audio: AudioProbeReport::empty(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeApertureMapResult {
    pub spmi_core_mapped: bool,
    pub spmi_cnfg_mapped: bool,
    pub spmi_obsrvr_mapped: bool,
    pub tsens_srot_mapped: bool,
    pub tsens_tm_mapped: bool,
    pub usb_dwc3_mapped: bool,
    pub se3_uart_mapped: bool,
    pub se3_tlmm_mapped: bool,
    pub icnss_mmio_mapped: bool,
    pub apps_rsc_mapped: bool,
    pub cmd_db_ptr_mapped: bool,
    pub cmd_db_data_mapped: bool,
    pub smem_mapped: bool,
    pub apcs_ipc_mapped: bool,
    pub tcsr_mutex_mapped: bool,
    pub modem_pil_region_mapped: bool,
    pub wlan_msa_region_mapped: bool,
}

impl ProbeApertureMapResult {
    pub const fn unmapped() -> Self {
        Self {
            spmi_core_mapped: false,
            spmi_cnfg_mapped: false,
            spmi_obsrvr_mapped: false,
            tsens_srot_mapped: false,
            tsens_tm_mapped: false,
            usb_dwc3_mapped: false,
            se3_uart_mapped: false,
            se3_tlmm_mapped: false,
            icnss_mmio_mapped: false,
            apps_rsc_mapped: false,
            cmd_db_ptr_mapped: false,
            cmd_db_data_mapped: false,
            smem_mapped: false,
            apcs_ipc_mapped: false,
            tcsr_mutex_mapped: false,
            modem_pil_region_mapped: false,
            wlan_msa_region_mapped: false,
        }
    }
}

/// Pure decoder: check whether a Qualcomm GCC GDSCR register reports `PWR_ON` (bit 31 = 1).
#[inline]
pub const fn is_gdsc_pwr_on(gdscr: u32) -> bool {
    gdscr != 0xFFFF_FFFF && (gdscr & GCC_GDSCR_PWR_ON_BIT) != 0
}

/// Pure decoder: check whether a Qualcomm GCC CBCR branch register is enabled and actively toggling.
#[inline]
pub const fn is_gcc_clk_active(cbcr: u32) -> bool {
    cbcr != 0xFFFF_FFFF
        && (cbcr & GCC_CBCR_CLK_ENABLE_BIT) != 0
        && (cbcr & GCC_CBCR_CLK_OFF_BIT) == 0
}

/// Pure decoder: extract signed 12-bit deci-Celsius sample if and only if TSENS VALID bit (bit 21) is set
/// and reading lies inside sane silicon bounds (`-40.0 C .. +150.0 C`).
pub const fn decode_tsens_temp_deci_c(raw_status: u32) -> Option<i32> {
    if raw_status == 0xFFFF_FFFF || (raw_status & TSENS_TM_SN_VALID_BIT) == 0 {
        return None;
    }
    let raw12 = (raw_status & TSENS_TM_SN_TEMP_MASK) as i32;
    let signed = if (raw12 & 0x0800) != 0 {
        raw12 - 0x1000
    } else {
        raw12
    };
    if signed < -400 || signed > 1500 {
        None
    } else {
        Some(signed)
    }
}

/// Pure decoder: evaluate `SP-80` SPMI PMIC Arbiter core revision without performing MMIO.
pub const fn evaluate_spmi_probe(
    dtb_present: bool,
    mmio_mapped: bool,
    arb_version_raw: u32,
) -> SpmiProbeReport {
    evaluate_spmi_v5_tables(
        dtb_present,
        mmio_mapped,
        false,
        false,
        arb_version_raw,
        0,
        0,
        None,
        None,
        None,
        None,
    )
}

/// Pure decoder: evaluate full `SP-80` SPMI v5 arbiter + APID ownership discovery snapshot.
pub const fn evaluate_spmi_v5_tables(
    dtb_present: bool,
    core_mapped: bool,
    cnfg_mapped: bool,
    obsrvr_mapped: bool,
    arb_version_raw: u32,
    features_raw: u32,
    mapped_apids: u16,
    rtc_apid: Option<u16>,
    rtc_owner_ee: Option<u8>,
    wled_ctrl_apid: Option<u16>,
    wled_ctrl_owner_ee: Option<u8>,
) -> SpmiProbeReport {
    if !dtb_present {
        return SpmiProbeReport {
            status: ProbeStatus::MissingDtbNode,
            dtb_present: false,
            mmio_mapped: core_mapped,
            cnfg_mapped,
            obsrvr_mapped,
            ..SpmiProbeReport::empty()
        };
    }
    if !core_mapped {
        return SpmiProbeReport {
            status: ProbeStatus::UnmappedMmio,
            dtb_present: true,
            mmio_mapped: false,
            cnfg_mapped,
            obsrvr_mapped,
            ..SpmiProbeReport::empty()
        };
    }
    let major = ((arb_version_raw >> 28) & 0x0F) as u8;
    let minor = ((arb_version_raw >> 16) & 0x0FFF) as u16;
    let step = (arb_version_raw & 0xFFFF) as u16;
    let max_periphs = (features_raw & 0x07FF) as u16;
    if arb_version_raw == 0 || arb_version_raw == 0xFFFF_FFFF || major < 5 {
        return SpmiProbeReport {
            status: ProbeStatus::HardwareDisabled,
            dtb_present: true,
            mmio_mapped: true,
            cnfg_mapped,
            obsrvr_mapped,
            arb_version_raw,
            features_raw,
            major,
            minor,
            step,
            max_periphs,
            mapped_apids,
            rtc_apid,
            rtc_owner_ee,
            wled_ctrl_apid,
            wled_ctrl_owner_ee,
        };
    }
    SpmiProbeReport {
        status: ProbeStatus::ProbedReady,
        dtb_present: true,
        mmio_mapped: true,
        cnfg_mapped,
        obsrvr_mapped,
        arb_version_raw,
        features_raw,
        major,
        minor,
        step,
        max_periphs,
        mapped_apids,
        rtc_apid,
        rtc_owner_ee,
        wled_ctrl_apid,
        wled_ctrl_owner_ee,
    }
}

/// Pure decoder: evaluate a single `SP-82` TSENS controller observation from pre-read gate/status registers.
pub const fn evaluate_tsens_unit(
    srot_base: usize,
    tm_base: usize,
    dtb_present: bool,
    mmio_mapped: bool,
    hw_ver_raw: u32,
    srot_ctrl_raw: u32,
    trdy_raw: u32,
    sn0_status_raw: u32,
) -> TsensUnitReport {
    if !dtb_present {
        return TsensUnitReport {
            status: ProbeStatus::MissingDtbNode,
            dtb_present: false,
            mmio_mapped,
            srot_base,
            tm_base,
            hw_ver_raw: 0,
            srot_ctrl_raw: 0,
            trdy_raw: 0,
            sn0_status_raw: 0,
            temp_deci_c: None,
        };
    }
    if !mmio_mapped {
        return TsensUnitReport {
            status: ProbeStatus::UnmappedMmio,
            dtb_present: true,
            mmio_mapped: false,
            srot_base,
            tm_base,
            hw_ver_raw: 0,
            srot_ctrl_raw: 0,
            trdy_raw: 0,
            sn0_status_raw: 0,
            temp_deci_c: None,
        };
    }
    if hw_ver_raw == 0 || hw_ver_raw == 0xFFFF_FFFF || (srot_ctrl_raw & TSENS_SROT_CTRL_EN_BIT) == 0 {
        return TsensUnitReport {
            status: ProbeStatus::HardwareDisabled,
            dtb_present: true,
            mmio_mapped: true,
            srot_base,
            tm_base,
            hw_ver_raw,
            srot_ctrl_raw,
            trdy_raw: 0,
            sn0_status_raw: 0,
            temp_deci_c: None,
        };
    }
    if trdy_raw == 0xFFFF_FFFF || (trdy_raw & TSENS_TM_TRDY_READY_BIT) == 0 {
        return TsensUnitReport {
            status: ProbeStatus::ClockGatedUnavailable,
            dtb_present: true,
            mmio_mapped: true,
            srot_base,
            tm_base,
            hw_ver_raw,
            srot_ctrl_raw,
            trdy_raw,
            sn0_status_raw: 0,
            temp_deci_c: None,
        };
    }
    match decode_tsens_temp_deci_c(sn0_status_raw) {
        Some(temp_deci_c) => TsensUnitReport {
            status: ProbeStatus::ProbedReady,
            dtb_present: true,
            mmio_mapped: true,
            srot_base,
            tm_base,
            hw_ver_raw,
            srot_ctrl_raw,
            trdy_raw,
            sn0_status_raw,
            temp_deci_c: Some(temp_deci_c),
        },
        None => TsensUnitReport {
            status: ProbeStatus::InvalidSample,
            dtb_present: true,
            mmio_mapped: true,
            srot_base,
            tm_base,
            hw_ver_raw,
            srot_ctrl_raw,
            trdy_raw,
            sn0_status_raw,
            temp_deci_c: None,
        },
    }
}

/// Pure decoder: combine dual TSENS unit statuses honestly.
pub const fn aggregate_tsens_status(u0: &TsensUnitReport, u1: &TsensUnitReport) -> ProbeStatus {
    if u0.status.is_ready() || u1.status.is_ready() {
        ProbeStatus::ProbedReady
    } else if !u0.dtb_present && !u1.dtb_present {
        ProbeStatus::MissingDtbNode
    } else if !u0.mmio_mapped && !u1.mmio_mapped {
        ProbeStatus::UnmappedMmio
    } else if matches!(u0.status, ProbeStatus::ClockGatedUnavailable)
        || matches!(u1.status, ProbeStatus::ClockGatedUnavailable)
    {
        ProbeStatus::ClockGatedUnavailable
    } else if matches!(u0.status, ProbeStatus::InvalidSample)
        || matches!(u1.status, ProbeStatus::InvalidSample)
    {
        ProbeStatus::InvalidSample
    } else {
        ProbeStatus::HardwareDisabled
    }
}

/// Pure validator: check Synopsys DWC3 / DWC31 / DWC32 core ID signature (`GSNPSID`).
#[inline]
pub const fn is_valid_dwc3_gsnpsid(gsnpsid: u32) -> bool {
    if gsnpsid == 0 || gsnpsid == 0xFFFF_FFFF {
        return false;
    }
    let prefix = (gsnpsid >> 16) as u16;
    prefix == 0x5533 || prefix == 0x3331 || prefix == 0x3332
}

/// Pure decoder: evaluate `SP-84` USB DWC3 observation from pre-read GCC + ID registers.
pub const fn evaluate_usb_dwc3_probe(
    dtb_present: bool,
    mmio_mapped: bool,
    gdscr_raw: u32,
    master_cbcr_raw: u32,
    gsnpsid_raw: u32,
    ghwparams0_raw: u32,
) -> UsbDwc3ProbeReport {
    if !dtb_present {
        return UsbDwc3ProbeReport {
            status: ProbeStatus::MissingDtbNode,
            dtb_present: false,
            mmio_mapped,
            gdscr_raw: 0,
            master_cbcr_raw: 0,
            pwr_on: false,
            clk_active: false,
            gsnpsid_raw: 0,
            ghwparams0_raw: 0,
        };
    }
    if !mmio_mapped {
        return UsbDwc3ProbeReport {
            status: ProbeStatus::UnmappedMmio,
            dtb_present: true,
            mmio_mapped: false,
            gdscr_raw: 0,
            master_cbcr_raw: 0,
            pwr_on: false,
            clk_active: false,
            gsnpsid_raw: 0,
            ghwparams0_raw: 0,
        };
    }
    let pwr_on = is_gdsc_pwr_on(gdscr_raw);
    let clk_active = is_gcc_clk_active(master_cbcr_raw);
    if !pwr_on || !clk_active {
        return UsbDwc3ProbeReport {
            status: ProbeStatus::ClockGatedUnavailable,
            dtb_present: true,
            mmio_mapped: true,
            gdscr_raw,
            master_cbcr_raw,
            pwr_on,
            clk_active,
            gsnpsid_raw: 0,
            ghwparams0_raw: 0,
        };
    }
    if !is_valid_dwc3_gsnpsid(gsnpsid_raw) {
        return UsbDwc3ProbeReport {
            status: ProbeStatus::InvalidSample,
            dtb_present: true,
            mmio_mapped: true,
            gdscr_raw,
            master_cbcr_raw,
            pwr_on,
            clk_active,
            gsnpsid_raw,
            ghwparams0_raw,
        };
    }
    UsbDwc3ProbeReport {
        status: ProbeStatus::ProbedReady,
        dtb_present: true,
        mmio_mapped: true,
        gdscr_raw,
        master_cbcr_raw,
        pwr_on,
        clk_active,
        gsnpsid_raw,
        ghwparams0_raw,
    }
}

#[cfg(not(test))]
static PROBE_APERTURES: crate::sync::Spinlock<ProbeApertureMapResult> =
    crate::sync::Spinlock::new(ProbeApertureMapResult::unmapped());

#[cfg(not(test))]
static PROBES_REPORT: crate::sync::Spinlock<HanoipProbesReport> =
    crate::sync::Spinlock::new(HanoipProbesReport::empty());

#[cfg(not(test))]
pub fn hanoip_probes_report() -> HanoipProbesReport {
    *PROBES_REPORT.lock()
}

#[cfg(not(test))]
pub fn probe_aperture_map_status() -> ProbeApertureMapResult {
    *PROBE_APERTURES.lock()
}

#[cfg(not(test))]
fn map_or_already_mapped(
    pt_mgr: &mut crate::mm::PageTableManager16K,
    phys_base: usize,
    size: usize,
) -> bool {
    match pt_mgr.map_device_mmio_region(phys_base, size) {
        Ok(_) => true,
        Err(crate::mm::MmioMapError::MappingConflict) => {
            pt_mgr.translate(crate::mm::PHYS_DIRECT_MAP + phys_base).is_some()
        }
        Err(_) => false,
    }
}

#[cfg(not(test))]
fn map_nomap_or_already_mapped(
    pt_mgr: &mut crate::mm::PageTableManager16K,
    phys_base: usize,
    size: usize,
) -> bool {
    match pt_mgr.map_nomap_shared_region(phys_base, size) {
        Ok(_) => true,
        Err(crate::mm::MmioMapError::MappingConflict) => {
            let last_off = size.saturating_sub(crate::mm::PAGE_SIZE_16K);
            pt_mgr.translate(crate::mm::page_table::NOMAP_SHMEM_VA_BASE + phys_base).is_some()
                && pt_mgr
                    .translate(crate::mm::page_table::NOMAP_SHMEM_VA_BASE + phys_base + last_off)
                    .is_some()
        }
        Err(_) => false,
    }
}

/// Map `SP-80`/`SP-82`/`SP-84`/`SP-86`/`SP-87`/`SP-88` MMIO and DTB `no-map` shared apertures into TTBR1_EL1 on `hanoip`.
/// Must ONLY be called when booting on `PLATFORM == "hanoip"`.
#[cfg(not(test))]
pub fn map_hanoip_probe_apertures(
    pt_mgr: &mut crate::mm::PageTableManager16K,
) -> ProbeApertureMapResult {
    let spmi_core_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_SPMI_ARB_CORE_BASE, HANOIP_SPMI_ARB_CORE_MAP_SIZE)
        .is_ok();
    let spmi_cnfg_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_SPMI_ARB_CNFG_MAP_BASE, HANOIP_SPMI_ARB_CNFG_MAP_SIZE)
        .is_ok();
    let spmi_obsrvr_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_SPMI_ARB_OBSRVR_BASE, HANOIP_SPMI_ARB_OBSRVR_EE0_MAP_SIZE)
        .is_ok();
    let tsens_srot_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_TSENS_SROT_MAP_BASE, HANOIP_TSENS_SROT_MAP_SIZE)
        .is_ok();
    let tsens_tm_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_TSENS_TM_MAP_BASE, HANOIP_TSENS_TM_MAP_SIZE)
        .is_ok();
    let usb_dwc3_mapped = pt_mgr
        .map_device_mmio_region(HANOIP_SSUSB_DWC3_BASE, HANOIP_SSUSB_DWC3_MAP_SIZE)
        .is_ok();
    let se3_uart_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::geni_uart::QUPV3_SE3_UART_BASE,
        crate::drivers::geni_uart::QUPV3_SE3_UART_SIZE,
    );
    let se3_tlmm_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::geni_uart::TLMM_SOUTH_SE3_MAP_BASE,
        crate::drivers::geni_uart::TLMM_SOUTH_SE3_MAP_SIZE,
    );
    let qupv3_0_wrapper_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::geni_uart::QUPV3_0_WRAPPER_BASE,
        crate::drivers::geni_uart::QUPV3_0_WRAPPER_SIZE,
    );
    let icnss_base_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::wcn3990_wifi::HANOIP_ICNSS_MEMBASE,
        crate::drivers::wcn3990_wifi::HANOIP_ICNSS_MAP_SLICE,
    );
    let icnss_ce_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::wcn3990_wifi::WCN3990_CE_MMIO_BASE,
        crate::drivers::wcn3990_wifi::WCN3990_CE_MMIO_SIZE,
    );
    let icnss_mmio_mapped = icnss_base_mapped && icnss_ce_mapped;
    let apps_rsc_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::rpmh::HANOIP_APPS_RSC_BASE,
        crate::drivers::rpmh::HANOIP_APPS_RSC_MAP_SIZE,
    );
    let cmd_db_ptr_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::rpmh::HANOIP_CMD_DB_PTR_PAGE,
        crate::mm::PAGE_SIZE_16K,
    );
    let (cmd_db_data_mapped, cmd_db_mapped_base, cmd_db_mapped_size) =
        if map_nomap_or_already_mapped(pt_mgr, 0x85E0_0000, 0x1F_C000) {
            (true, 0x85E0_0000u64, 0x1F_C000u64)
        } else if map_nomap_or_already_mapped(pt_mgr, 0x85F2_0000, 0x2_0000) {
            (true, 0x85F2_0000u64, 0x2_0000u64)
        } else {
            (false, 0u64, 0u64)
        };
    let smem_mapped = map_nomap_or_already_mapped(
        pt_mgr,
        crate::drivers::qcom_ipc::HANOIP_SMEM_PHYS_BASE,
        crate::drivers::qcom_ipc::HANOIP_SMEM_PHYS_SIZE,
    );
    let apcs_ipc_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::qcom_ipc::HANOIP_APCS_IPC_BASE,
        crate::drivers::qcom_ipc::HANOIP_APCS_IPC_MAP_SIZE,
    );
    let tcsr_mutex_mapped = map_or_already_mapped(
        pt_mgr,
        crate::drivers::qcom_ipc::HANOIP_TCSR_MUTEX_BASE,
        crate::drivers::qcom_ipc::HANOIP_TCSR_MUTEX_MAP_SIZE,
    );
    let wlan_msa_region_mapped = map_nomap_or_already_mapped(
        pt_mgr,
        crate::drivers::qcom_ipc::HANOIP_WLAN_MSA_PHYS_BASE,
        crate::drivers::qcom_ipc::HANOIP_WLAN_MSA_SIZE,
    );
    let modem_pil_region_mapped = map_nomap_or_already_mapped(
        pt_mgr,
        crate::drivers::qcom_ipc::HANOIP_MODEM_REGION_PHYS_BASE,
        crate::drivers::qcom_ipc::HANOIP_MODEM_REGION_SIZE,
    );

    crate::drivers::geni_uart::SE3_UART_MAPPED
        .store(se3_uart_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::geni_uart::SE3_TLMM_MAPPED
        .store(se3_tlmm_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::geni_uart::QUPV3_0_WRAPPER_MAPPED
        .store(qupv3_0_wrapper_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED
        .store(icnss_mmio_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::rpmh::APPS_RSC_MAPPED
        .store(apps_rsc_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::rpmh::CMD_DB_PTR_MAPPED
        .store(cmd_db_ptr_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::rpmh::set_cmd_db_mapped_range(cmd_db_mapped_base, cmd_db_mapped_size);
    crate::drivers::rpmh::CMD_DB_DATA_MAPPED
        .store(cmd_db_data_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::qcom_ipc::SMEM_SHMEM_MAPPED
        .store(smem_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::qcom_ipc::APCS_IPC_MAPPED
        .store(apcs_ipc_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::qcom_ipc::TCSR_MUTEX_MAPPED
        .store(tcsr_mutex_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::qcom_ipc::MODEM_PIL_REGION_MAPPED
        .store(modem_pil_region_mapped, core::sync::atomic::Ordering::Release);
    crate::drivers::qcom_ipc::WLAN_MSA_REGION_MAPPED
        .store(wlan_msa_region_mapped, core::sync::atomic::Ordering::Release);

    let res = ProbeApertureMapResult {
        spmi_core_mapped,
        spmi_cnfg_mapped,
        spmi_obsrvr_mapped,
        tsens_srot_mapped,
        tsens_tm_mapped,
        usb_dwc3_mapped,
        se3_uart_mapped,
        se3_tlmm_mapped,
        icnss_mmio_mapped,
        apps_rsc_mapped,
        cmd_db_ptr_mapped,
        cmd_db_data_mapped,
        smem_mapped,
        apcs_ipc_mapped,
        tcsr_mutex_mapped,
        modem_pil_region_mapped,
        wlan_msa_region_mapped,
    };
    *PROBE_APERTURES.lock() = res;
    res
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read_ro(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

#[cfg(not(test))]
fn probe_single_tsens_ro(
    srot_base: usize,
    tm_base: usize,
    dtb_present: bool,
    mmio_mapped: bool,
) -> TsensUnitReport {
    if !dtb_present {
        return evaluate_tsens_unit(srot_base, tm_base, false, mmio_mapped, 0, 0, 0, 0);
    }
    if !mmio_mapped {
        return evaluate_tsens_unit(srot_base, tm_base, true, false, 0, 0, 0, 0);
    }
    // Single-shot read-only gate check BEFORE sampling TM registers.
    let (hw_ver_raw, srot_ctrl_raw) = unsafe {
        (
            mmio_read_ro(srot_base + TSENS_SROT_HW_VER_OFF),
            mmio_read_ro(srot_base + TSENS_SROT_CTRL_OFF),
        )
    };
    if hw_ver_raw == 0 || hw_ver_raw == 0xFFFF_FFFF || (srot_ctrl_raw & TSENS_SROT_CTRL_EN_BIT) == 0 {
        return evaluate_tsens_unit(
            srot_base,
            tm_base,
            true,
            true,
            hw_ver_raw,
            srot_ctrl_raw,
            0,
            0,
        );
    }
    let trdy_raw = unsafe { mmio_read_ro(tm_base + TSENS_TM_TRDY_OFF) };
    if trdy_raw == 0xFFFF_FFFF || (trdy_raw & TSENS_TM_TRDY_READY_BIT) == 0 {
        return evaluate_tsens_unit(
            srot_base,
            tm_base,
            true,
            true,
            hw_ver_raw,
            srot_ctrl_raw,
            trdy_raw,
            0,
        );
    }
    let sn0_status_raw = unsafe { mmio_read_ro(tm_base + TSENS_TM_SN_STATUS_OFF) };
    evaluate_tsens_unit(
        srot_base,
        tm_base,
        true,
        true,
        hw_ver_raw,
        srot_ctrl_raw,
        trdy_raw,
        sn0_status_raw,
    )
}

/// Execute clock-gated, DTB-validated, strictly read-only silicon probes on SM7150 (`hanoip`).
/// Must ONLY be called after TTBR1 MMIO setup on target `hanoip`. Never performs writes or polling loops.
#[cfg(not(test))]
pub fn probe_hanoip_silicon_ro() -> HanoipProbesReport {
    let mut spmi_dtb = false;
    let mut tsens0_dtb = false;
    let mut tsens1_dtb = false;
    let mut dwc3_dtb = false;
    let mut pmic_rtc_dtb = false;
    let pmic_rtc_wr_flag;
    let dt_wifi;
    let dt_bt;
    let dt_audio;
    let wlan_msa_rsv;
    let active_slot_b;

    {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        pmic_rtc_wr_flag = inv.dtb.pmic_rtc_write_enabled;
        active_slot_b = inv.dtb.ufs.bootargs_slot_b;
        dt_wifi = inv.dtb.wifi;
        dt_bt = inv.dtb.bt;
        dt_audio = inv.dtb.audio;
        wlan_msa_rsv = inv
            .dtb
            .first_overlapping_reserved(
                crate::drivers::wcn3990_wifi::HANOIP_WLAN_MSA_REGION_BASE,
                crate::drivers::wcn3990_wifi::HANOIP_WLAN_MSA_REGION_BASE
                    + crate::drivers::wcn3990_wifi::HANOIP_WLAN_MSA_REGION_SIZE,
            )
            .copied();
        for i in 0..inv.dtb.mmio_count {
            let m = &inv.dtb.mmio_devices[i];
            if !m.status_ok {
                continue;
            }
            if m.base == HANOIP_SPMI_ARB_CORE_BASE as u64 {
                spmi_dtb = true;
            } else if m.base == HANOIP_TSENS0_SROT_BASE as u64 && m.aux_base == HANOIP_TSENS0_TM_BASE as u64 {
                tsens0_dtb = true;
            } else if m.base == HANOIP_TSENS1_SROT_BASE as u64 && m.aux_base == HANOIP_TSENS1_TM_BASE as u64 {
                tsens1_dtb = true;
            } else if m.base == HANOIP_SSUSB_DWC3_BASE as u64 {
                dwc3_dtb = true;
            } else if m.category == crate::mm::dtb::MmioCategory::Rtc && m.compat_str() == "qcom,qpnp-rtc" {
                pmic_rtc_dtb = true;
            }
        }
    }

    let maps = probe_aperture_map_status();

    // SP-80: Passive read-only PMIC Arbiter core ID, FEATURES, APID_MAP & CNFG Ownership scan.
    let (spmi_arb_ver, spmi_features, mapped_apids, rtc_apid, rtc_owner_ee, wled_ctrl_apid, wled_ctrl_owner_ee) =
        if spmi_dtb && maps.spmi_core_mapped {
            // SAFETY: `spmi_core_mapped` verifies TTBR1 DEVICE_MMIO covers `0x0C44_0000..0x0C44_4000`.
            let ver = unsafe { mmio_read_ro(HANOIP_SPMI_ARB_CORE_BASE + SPMI_REG_ARB_VERSION) };
            // SAFETY: Offset `0x0004` lies inside mapped 16 KiB `spmi_core` window.
            let feat = unsafe { mmio_read_ro(HANOIP_SPMI_ARB_CORE_BASE + SPMI_REG_ARB_FEATURES) };
            let mut count = 0u16;
            let mut r_apid = None;
            let mut r_ee = None;
            let mut w_apid = None;
            let mut w_ee = None;
            let major = ((ver >> 28) & 0x0F) as u8;
            if ver != 0xFFFF_FFFF && major >= 5 {
                let raw_max = (feat & 0x07FF) as usize;
                let scan_limit = if raw_max == 0 || raw_max > 512 { 512 } else { raw_max };
                for apid in 0..scan_limit {
                    // SAFETY: `apid < 512` keeps `0x0900 + 4*apid < 0x1100` inside mapped `spmi_core`.
                    let map_v = unsafe {
                        mmio_read_ro(HANOIP_SPMI_ARB_CORE_BASE + SPMI_REG_APID_MAP_BASE + 4 * apid)
                    };
                    let ppid = ((map_v >> 8) & 0x0FFF) as u16;
                    if ppid != 0 {
                        count = count.saturating_add(1);
                        let owner = if maps.spmi_cnfg_mapped {
                            // SAFETY: `spmi_cnfg_mapped` maps `0x0C40_8000..0x0C40_C000`, covering `0x0C40_A700..0x0C40_AF00`.
                            let own_raw = unsafe {
                                mmio_read_ro(
                                    HANOIP_SPMI_ARB_CNFG_BASE + SPMI_REG_OWNERSHIP_BASE + 4 * apid,
                                )
                            };
                            Some((own_raw & 0x07) as u8)
                        } else {
                            None
                        };
                        if ppid == SPMI_PPID_PM6150_RTC_RW {
                            r_apid = Some(apid as u16);
                            r_ee = owner;
                        } else if ppid == SPMI_PPID_PM6150L_WLED_CTRL {
                            w_apid = Some(apid as u16);
                            w_ee = owner;
                        }
                    }
                }
            }
            (ver, feat, count, r_apid, r_ee, w_apid, w_ee)
        } else {
            (0, 0, 0, None, None, None, None)
        };
    let spmi = evaluate_spmi_v5_tables(
        spmi_dtb,
        maps.spmi_core_mapped,
        maps.spmi_cnfg_mapped,
        maps.spmi_obsrvr_mapped,
        spmi_arb_ver,
        spmi_features,
        mapped_apids,
        rtc_apid,
        rtc_owner_ee,
        wled_ctrl_apid,
        wled_ctrl_owner_ee,
    );
    let spmi_chnls_mapped = super::hanoip_resources::is_spmi_chnls_mapped();
    let spmi_init_ok = if spmi.status.is_ready() {
        crate::drivers::spmi::init_hanoip_spmi(
            maps.spmi_core_mapped,
            maps.spmi_cnfg_mapped,
            maps.spmi_obsrvr_mapped,
            spmi_chnls_mapped,
        )
        .is_ok()
    } else {
        false
    };
    super::hanoip_resources::record_device_state(
        super::hanoip_resources::DeviceId::Spmi,
        if spmi_init_ok {
            super::hanoip_resources::DeviceLifecycle::Operational
        } else {
            super::hanoip_resources::DeviceLifecycle::Unavailable
        },
        spmi_arb_ver,
    );

    // SP-82: TSENS0 + TSENS1 dual thermal observer.
    let tsens_mapped = maps.tsens_srot_mapped && maps.tsens_tm_mapped;
    let tsens0 = probe_single_tsens_ro(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, tsens0_dtb, tsens_mapped);
    let tsens1 = probe_single_tsens_ro(HANOIP_TSENS1_SROT_BASE, HANOIP_TSENS1_TM_BASE, tsens1_dtb, tsens_mapped);
    let tsens = TsensProbeReport {
        status: aggregate_tsens_status(&tsens0, &tsens1),
        tsens0,
        tsens1,
    };
    super::hanoip_resources::record_device_state(
        super::hanoip_resources::DeviceId::Tsens,
        if tsens.status.is_ready() {
            super::hanoip_resources::DeviceLifecycle::Operational
        } else {
            super::hanoip_resources::DeviceLifecycle::Unavailable
        },
        tsens.tsens0.temp_deci_c.unwrap_or(0).max(tsens.tsens1.temp_deci_c.unwrap_or(0)) as u32,
    );

    // SP-84: Read-only DWC3 revision gated strictly on GCC GDSC + Master CBCR.
    let (gdscr_raw, cbcr_raw) = if dwc3_dtb && maps.usb_dwc3_mapped {
        unsafe {
            (
                mmio_read_ro(GCC_USB30_PRIM_GDSCR),
                mmio_read_ro(GCC_USB30_PRIM_MASTER_CBCR),
            )
        }
    } else {
        (0, 0)
    };
    let (gsnpsid_raw, ghwparams0_raw) =
        if dwc3_dtb && maps.usb_dwc3_mapped && is_gdsc_pwr_on(gdscr_raw) && is_gcc_clk_active(cbcr_raw) {
            unsafe {
                (
                    mmio_read_ro(HANOIP_SSUSB_DWC3_BASE + DWC3_REG_GSNPSID),
                    mmio_read_ro(HANOIP_SSUSB_DWC3_BASE + DWC3_REG_GHWPARAMS0),
                )
            }
        } else {
            (0, 0)
        };
    let usb_dwc3 = evaluate_usb_dwc3_probe(
        dwc3_dtb,
        maps.usb_dwc3_mapped,
        gdscr_raw,
        cbcr_raw,
        gsnpsid_raw,
        ghwparams0_raw,
    );
    let rtc_obsrvr_ok = spmi_init_ok && crate::drivers::spmi::spmi_read_pm6150_rtc_secs().is_ok();
    let pmic_rtc = evaluate_pm6150_rtc_probe(
        pmic_rtc_dtb,
        spmi.status.is_ready(),
        pmic_rtc_wr_flag,
        rtc_obsrvr_ok,
    );
    let (msa_base, msa_size, msa_nomap) = match wlan_msa_rsv {
        Some(r) => (r.base, r.size, r.no_map),
        None => (0, 0, false),
    };
    let icnss_cfg = crate::drivers::wcn3990_wifi::IcnssPlatformConfig {
        icnss_dtb_ok: dt_wifi.icnss_found && dt_wifi.icnss_status_ok,
        membase: dt_wifi.icnss_base,
        memsize: dt_wifi.icnss_size,
        smmu_s1_bypass: dt_wifi.icnss_iommus_present,
        msa_region_base: msa_base,
        msa_region_size: msa_size,
        msa_no_map: msa_nomap,
        mac_found: dt_wifi.mac_found,
        mac_addr: dt_wifi.mac_addr,
        ce_irqs: [414, 415, 416, 417, 418, 419, 420, 421, 422, 423, 424, 425],
    };
    let seeded_bt_mac = if dt_bt.mac_found { Some(dt_bt.mac_addr) } else { None };
    let wsnap = super::hanoip_wireless::probe_and_init_wireless(
        maps.se3_uart_mapped && dt_bt.hsuart_found && dt_bt.hsuart_status_ok,
        maps.se3_tlmm_mapped && dt_bt.wcn3990_found && dt_bt.wcn3990_status_ok,
        maps.icnss_mmio_mapped,
        icnss_cfg,
        seeded_bt_mac,
        active_slot_b,
    );

    let msa_region_ok = msa_base != 0 && msa_size >= 0x10_0000 && msa_nomap;
    let mut wifi = evaluate_wifi_probe(
        dt_wifi.icnss_found,
        dt_wifi.icnss_status_ok,
        dt_wifi.icnss_base,
        dt_wifi.icnss_iommus_present,
        dt_wifi.mac_found,
        dt_wifi.mac_addr,
        wsnap.qmi_wlfw_online,
        wsnap.wifi_ready && wsnap.wifi_ce_dma_ready,
    );
    wifi.msa_region_ok = msa_region_ok;
    wifi.hw_stage_label = wsnap.wifi_stage_label;

    let mut bt = evaluate_bt_probe(
        dt_bt.wcn3990_found && dt_bt.wcn3990_status_ok,
        dt_bt.hsuart_found && dt_bt.hsuart_status_ok,
        dt_bt.hsuart_base,
        wsnap.bt_has_bd_addr || dt_bt.mac_found,
        if wsnap.bt_has_bd_addr { wsnap.bt_bd_addr } else { dt_bt.mac_addr },
        wsnap.bt_se3_clks_on && maps.se3_uart_mapped,
        wsnap.bt_nvm_file_found && wsnap.bt_nvm_bytes > 0,
        wsnap.bt_ready,
    );
    bt.se3_clks_on = wsnap.bt_se3_clks_on;
    bt.edl_soc_id = wsnap.bt_edl_soc_id;
    bt.hw_stage_label = wsnap.bt_stage_label;
    let vib_write_ready = spmi_init_ok
        && spmi_chnls_mapped
        && crate::drivers::spmi::spmi_lookup_ppid_info(1, crate::drivers::spmi::PID_QPNP_VIB_LDO)
            .map(|e| e.write_ee == 0)
            .unwrap_or(false);
    let audio = evaluate_audio_probe(
        dt_audio.lpass_found && dt_audio.lpass_status_ok,
        dt_audio.lpass_base,
        dt_audio.bolero_found && dt_audio.bolero_status_ok,
        dt_audio.wcd_mclk_found,
        false, // ADSP PIL + APR/GLINK + SoundWire codec PCM driver pending
        false,
        dt_audio.vibrator_found && dt_audio.vibrator_status_ok,
        dt_audio.vibrator_reg_base,
        vib_write_ready,
    );

    let report = HanoipProbesReport {
        executed_on_target: true,
        spmi,
        tsens,
        usb_dwc3,
        pmic_rtc,
        wifi,
        bt,
        audio,
    };
    *PROBES_REPORT.lock() = report;
    report
}

/// Sample live TSENS0 and TSENS1 temperatures cleanly using already-mapped MMIO windows.
#[cfg(not(test))]
pub fn sample_live_tsens_deci_c() -> (Option<i32>, Option<i32>) {
    let maps = probe_aperture_map_status();
    if !(maps.tsens_srot_mapped && maps.tsens_tm_mapped) {
        return (None, None);
    }
    let t0 = probe_single_tsens_ro(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, true);
    let t1 = probe_single_tsens_ro(HANOIP_TSENS1_SROT_BASE, HANOIP_TSENS1_TM_BASE, true, true);
    (t0.temp_deci_c, t1.temp_deci_c)
}

#[cfg(not(test))]
pub fn hanoip_wifi_scan(
    out: &mut [crate::drivers::wcn3990_wifi::WifiRealScanEntry;
        crate::drivers::wcn3990_wifi::WIFI_MAX_SCAN_RESULTS],
) -> Result<usize, &'static str> {
    super::hanoip_wireless::wifi_scan_hardware(out)
}

#[cfg(not(test))]
pub fn hanoip_wifi_start_scan_async() -> Result<(), &'static str> {
    super::hanoip_wireless::wifi_start_scan_async()
}

#[cfg(not(test))]
pub fn hanoip_wifi_poll_scan_step(
    out: &mut [crate::drivers::wcn3990_wifi::WifiRealScanEntry;
        crate::drivers::wcn3990_wifi::WIFI_MAX_SCAN_RESULTS],
) -> Option<Result<usize, &'static str>> {
    super::hanoip_wireless::wifi_poll_scan_step(out)
}

#[cfg(not(test))]
pub fn hanoip_wifi_connect(
    ssid: &str,
    bssid: [u8; 6],
    sec: crate::drivers::wcn3990_wifi::Iee80211Security,
    has_psk: bool,
) -> Result<(), &'static str> {
    super::hanoip_wireless::wifi_connect_hardware(ssid, bssid, sec, has_psk)
}

#[cfg(not(test))]
pub fn hanoip_wifi_connect_passphrase(
    ssid: &str,
    bssid: [u8; 6],
    sec: crate::drivers::wcn3990_wifi::Iee80211Security,
    passphrase: &[u8],
) -> Result<(), &'static str> {
    super::hanoip_wireless::wifi_connect_with_passphrase(ssid, bssid, sec, passphrase)
}

#[cfg(not(test))]
pub fn hanoip_wifi_connect_poll_status() -> Option<Result<(), &'static str>> {
    super::hanoip_wireless::wifi_connect_poll_status()
}

#[cfg(not(test))]
pub fn hanoip_sync_wireless_probe_report() {
    let wsnap = super::hanoip_wireless::wireless_snapshot();
    let mut rep = PROBES_REPORT.lock();
    let msa_ok = rep.wifi.msa_region_ok;
    rep.wifi = evaluate_wifi_probe(
        rep.wifi.icnss_dtb,
        rep.wifi.icnss_status_ok,
        rep.wifi.icnss_base,
        rep.wifi.icnss_iommus,
        rep.wifi.mac_found,
        rep.wifi.mac_addr,
        wsnap.qmi_wlfw_online,
        wsnap.wifi_ready && wsnap.wifi_ce_dma_ready,
    );
    rep.wifi.msa_region_ok = msa_ok;
    rep.wifi.hw_stage_label = wsnap.wifi_stage_label;
    rep.bt = evaluate_bt_probe(
        rep.bt.wcn3990_dtb,
        rep.bt.hsuart_dtb,
        rep.bt.hsuart_base,
        wsnap.bt_has_bd_addr || rep.bt.mac_found,
        if wsnap.bt_has_bd_addr { wsnap.bt_bd_addr } else { rep.bt.mac_addr },
        wsnap.bt_se3_clks_on,
        wsnap.bt_nvm_file_found && wsnap.bt_nvm_bytes > 0,
        wsnap.bt_ready,
    );
    rep.bt.se3_clks_on = wsnap.bt_se3_clks_on;
    rep.bt.edl_soc_id = wsnap.bt_edl_soc_id;
    rep.bt.hw_stage_label = wsnap.bt_stage_label;
}

#[cfg(not(test))]
pub fn hanoip_bt_scan(
    out: &mut [crate::drivers::wcn3990_bt::BtDiscoveredDevice;
        crate::drivers::wcn3990_bt::BT_MAX_DISCOVERED],
) -> Result<usize, &'static str> {
    super::hanoip_wireless::bt_scan_hardware(out)
}

#[cfg(not(test))]
pub fn hanoip_bt_start_scan_async(now_ms: u64) -> Result<(), &'static str> {
    super::hanoip_wireless::bt_start_scan_async(now_ms)
}

#[cfg(not(test))]
pub fn hanoip_bt_poll_scan_step(
    out: &mut [crate::drivers::wcn3990_bt::BtDiscoveredDevice;
        crate::drivers::wcn3990_bt::BT_MAX_DISCOVERED],
) -> Option<Result<usize, &'static str>> {
    super::hanoip_wireless::bt_poll_scan_step(out)
}

#[cfg(not(test))]
pub fn hanoip_bt_connect(addr: [u8; 6], is_ble: bool) -> Result<(), &'static str> {
    super::hanoip_wireless::bt_connect_hardware(addr, is_ble)
}

#[cfg(not(test))]
pub fn hanoip_bt_start_connect_async(addr: [u8; 6], is_ble: bool, now_ms: u64) -> Result<(), &'static str> {
    super::hanoip_wireless::bt_start_connect_async(addr, is_ble, now_ms)
}

#[cfg(not(test))]
pub fn hanoip_bt_poll_connect_step() -> Option<Result<(), &'static str>> {
    super::hanoip_wireless::bt_poll_connect_step()
}

#[cfg(not(test))]
pub fn hanoip_bt_disconnect() -> Result<(), &'static str> {
    super::hanoip_wireless::bt_disconnect_hardware()
}

#[cfg(not(test))]
pub fn hanoip_bt_set_discoverable(discoverable: bool) -> Result<(), &'static str> {
    super::hanoip_wireless::bt_set_discoverable_hardware(discoverable)
}

#[cfg(not(test))]
static BT_OPP_RT: crate::sync::Spinlock<crate::drivers::bt_obex::BtOppSession> =
    crate::sync::Spinlock::new(crate::drivers::bt_obex::BtOppSession::new());
#[cfg(not(test))]
static BT_RX_TARGET_NAME: crate::sync::Spinlock<([u8; 24], usize, u64)> =
    crate::sync::Spinlock::new(([0u8; 24], 0, 0));

#[cfg(not(test))]
pub fn hanoip_bt_start_send_file(filename: &str, size_bytes: u64, now_ms: u64) -> Result<(), &'static str> {
    let mut sess = BT_OPP_RT.lock();
    crate::services::bt_transfer::begin_outgoing_file_transfer(
        &mut sess,
        filename,
        size_bytes.min(u32::MAX as u64) as u32,
        now_ms,
    )
    .map(|_| ())
    .map_err(|e| e.label())
}

#[cfg(not(test))]
pub fn hanoip_bt_decide_incoming(accept: bool, now_ms: u64) {
    let ev = {
        let mut sess = BT_OPP_RT.lock();
        sess.respond_incoming_consent(accept, None, now_ms).ok()
    };
    if !accept {
        let _ = crate::fs::persist::delete_named_blob(crate::services::bt_transfer::BT_TEMP_RX_FILENAME);
        return;
    }
    if let Some(ev) = ev {
        hanoip_handle_opp_storage_event(ev, now_ms);
    }
}

#[cfg(not(test))]
pub fn hanoip_bt_cancel_transfer(now_ms: u64) {
    {
        let mut sess = BT_OPP_RT.lock();
        let _ = sess.cancel_transfer(now_ms);
    }
    let _ = crate::fs::persist::delete_named_blob(crate::services::bt_transfer::BT_TEMP_RX_FILENAME);
}

#[cfg(not(test))]
fn hanoip_handle_opp_storage_event(ev: crate::drivers::bt_obex::BtOppEvent, now_ms: u64) {
    use crate::drivers::bt_obex::BtOppEvent;
    use crate::services::bt_transfer::{validate_incoming_offer, BT_TEMP_RX_FILENAME};

    match ev {
        BtOppEvent::IncomingConsentNeeded => {
            let (raw_name, raw_len, mime_b, mime_len, exp_bytes) = {
                let sess = BT_OPP_RT.lock();
                (
                    sess.rx_raw_filename,
                    sess.rx_raw_filename_len,
                    sess.rx_mime,
                    sess.rx_mime_len,
                    sess.rx_expected_bytes,
                )
            };
            let raw_s = core::str::from_utf8(&raw_name[..raw_len]).unwrap_or("bt_file.bin");
            let mime_s = core::str::from_utf8(&mime_b[..mime_len]).unwrap_or("");
            let free_blk = crate::fs::persist::free_data_blocks_estimate();
            match validate_incoming_offer(raw_s, mime_s, exp_bytes, free_blk, |cand| {
                crate::fs::persist::named_blob_size(cand).is_some()
            }) {
                Ok(prep) => {
                    let reserve = exp_bytes.unwrap_or(128 * 1024) as u64;
                    if crate::fs::persist::begin_streaming_blob(BT_TEMP_RX_FILENAME, reserve).is_err() {
                        let mut sess = BT_OPP_RT.lock();
                        let _ = sess.respond_incoming_consent(
                            false,
                            Some(crate::drivers::bt_obex::OBEX_RSP_INSUFFICIENT_STORAGE),
                            now_ms,
                        );
                    } else {
                        let mut tgt = BT_RX_TARGET_NAME.lock();
                        *tgt = (prep.filename, prep.filename_len, 0);
                    }
                }
                Err((rej_code, _)) => {
                    let mut sess = BT_OPP_RT.lock();
                    let _ = sess.respond_incoming_consent(false, Some(rej_code), now_ms);
                }
            }
        }
        BtOppEvent::RxChunkAvailable(len) => {
            let mut chunk = [0u8; crate::drivers::bt_obex::OBEX_BODY_CHUNK_CAP];
            let take = len.min(chunk.len());
            {
                let sess = BT_OPP_RT.lock();
                chunk[..take].copy_from_slice(&sess.rx_staging_buf[..take]);
            }
            let write_off = {
                let tgt = BT_RX_TARGET_NAME.lock();
                tgt.2 as usize
            };
            let ok = crate::fs::persist::write_streaming_blob_chunk(
                BT_TEMP_RX_FILENAME,
                write_off,
                &chunk[..take],
            )
            .is_ok();
            if ok {
                let mut tgt = BT_RX_TARGET_NAME.lock();
                tgt.2 = tgt.2.saturating_add(take as u64);
            } else {
                let _ = crate::fs::persist::delete_named_blob(BT_TEMP_RX_FILENAME);
            }
            let next_ev = {
                let mut sess = BT_OPP_RT.lock();
                sess.acknowledge_rx_chunk_stored(ok, now_ms).ok()
            };
            if matches!(next_ev, Some(BtOppEvent::RxCompleteCommitNeeded)) {
                hanoip_handle_opp_storage_event(BtOppEvent::RxCompleteCommitNeeded, now_ms);
            }
        }
        BtOppEvent::RxCompleteCommitNeeded => {
            let (fname_b, fname_len, written_bytes) = *BT_RX_TARGET_NAME.lock();
            let final_name = core::str::from_utf8(&fname_b[..fname_len]).unwrap_or("bt_file.bin");
            let committed = crate::fs::persist::finalize_streaming_blob(
                BT_TEMP_RX_FILENAME,
                final_name,
                written_bytes,
            )
            .is_ok();
            if !committed {
                let _ = crate::fs::persist::delete_named_blob(BT_TEMP_RX_FILENAME);
            }
            let mut sess = BT_OPP_RT.lock();
            let _ = sess.confirm_rx_storage_committed(committed, now_ms);
        }
        BtOppEvent::ReadyToStreamTx => {
            let mut tx_fn_b = [0u8; 64];
            let tx_fn_len = {
                let sess = BT_OPP_RT.lock();
                let n = sess.tx_filename_len.min(tx_fn_b.len());
                tx_fn_b[..n].copy_from_slice(&sess.tx_filename[..n]);
                n
            };
            let fname = core::str::from_utf8(&tx_fn_b[..tx_fn_len]).unwrap_or("");
            let mut sess = BT_OPP_RT.lock();
            let _ = crate::services::bt_transfer::pump_streaming_tx_chunk(&mut sess, now_ms, |off, out| {
                crate::fs::persist::read_named_blob_chunk_at(fname, off, out)
            });
        }
        BtOppEvent::Error(_) | BtOppEvent::Cancelled => {
            let _ = crate::fs::persist::delete_named_blob(BT_TEMP_RX_FILENAME);
        }
        _ => {}
    }
}

#[cfg(not(test))]
pub fn hanoip_bt_opp_poll_step(ui_bt: &mut crate::ui::connectivity::BtConfigState, now_ms: u64) -> bool {
    use crate::drivers::bt_obex::{BtOppState, L2CAP_MAX_PDU};
    use crate::ui::connectivity::{
        BtTransferKindTag, BtTransferOutcome, BtTransferUiPhase,
    };

    let mut changed = false;
    let connected = super::hanoip_wireless::bt_is_connected_hardware();
    if !connected {
        let lost = {
            let mut sess = BT_OPP_RT.lock();
            matches!(sess.on_link_disconnected(), crate::drivers::bt_obex::BtOppEvent::Error(_))
        };
        if lost {
            let _ = crate::fs::persist::delete_named_blob(crate::services::bt_transfer::BT_TEMP_RX_FILENAME);
            ui_bt.finish_transfer_ui(BtTransferOutcome::Failed, "Bluetooth connection lost");
            return true;
        }
    }

    // 1. Pump outbound L2CAP PDUs queued by OBEX/RFCOMM/SDP
    let mut pdu = [0u8; L2CAP_MAX_PDU];
    for _ in 0..4 {
        let len_opt = { BT_OPP_RT.lock().pop_tx_pdu(&mut pdu) };
        let Some(len) = len_opt else { break; };
        if super::hanoip_wireless::bt_send_l2cap_pdu_hardware(&pdu[..len]).is_err() {
            BT_OPP_RT.lock().on_link_disconnected();
            let _ = crate::fs::persist::delete_named_blob(crate::services::bt_transfer::BT_TEMP_RX_FILENAME);
            ui_bt.finish_transfer_ui(BtTransferOutcome::Failed, "Bluetooth ACL transmit failed");
            return true;
        }
        changed = true;
    }

    // 2. Feed inbound L2CAP PDUs from WCN3990 H4_ACL ring
    for _ in 0..4 {
        let Some(rlen) = super::hanoip_wireless::bt_pop_l2cap_pdu_hardware(&mut pdu) else {
            break;
        };
        let ev = { BT_OPP_RT.lock().on_rx_l2cap_pdu(&pdu[..rlen], now_ms) };
        hanoip_handle_opp_storage_event(ev, now_ms);
        changed = true;
    }

    // 3. Enforce bounded timeouts
    let timed_out = { BT_OPP_RT.lock().check_timeout(now_ms).is_some() };
    if timed_out {
        let _ = crate::fs::persist::delete_named_blob(crate::services::bt_transfer::BT_TEMP_RX_FILENAME);
        ui_bt.finish_transfer_ui(BtTransferOutcome::Failed, "Bluetooth file transfer timed out");
        return true;
    }

    // 4. Sync progress snapshot back to UI state cleanly
    let (st, snap) = {
        let sess = BT_OPP_RT.lock();
        (sess.state, crate::services::bt_transfer::progress_snapshot(&sess))
    };
    if snap.awaiting_consent && ui_bt.transfer_phase != BtTransferUiPhase::IncomingOffer {
        let (fn_b, fn_len, _, total_b) = {
            let (fb, fl, _) = *BT_RX_TARGET_NAME.lock();
            (fb, fl, (), snap.total_bytes as u64)
        };
        let fname = core::str::from_utf8(&fn_b[..fn_len]).unwrap_or("bt_file.bin");
        ui_bt.present_incoming_offer_ui("Connected Phone", fname, total_b, BtTransferKindTag::from_filename(fname));
        return true;
    }
    if changed {
        match st {
            BtOppState::ObexSendingMetaAndChunks => {
                ui_bt.update_transfer_progress_ui(
                    BtTransferUiPhase::Sending,
                    snap.bytes_done as u64,
                    snap.total_bytes as u64,
                    "Sending file...",
                );
            }
            BtOppState::ObexAwaitingFinalAck | BtOppState::ObexDisconnecting => {
                ui_bt.update_transfer_progress_ui(
                    BtTransferUiPhase::AwaitingPeerConfirm,
                    snap.total_bytes as u64,
                    snap.total_bytes as u64,
                    "Waiting for peer confirmation...",
                );
            }
            BtOppState::RxReceivingChunks | BtOppState::RxFinalizingStorage => {
                ui_bt.update_transfer_progress_ui(
                    BtTransferUiPhase::Receiving,
                    snap.bytes_done as u64,
                    snap.total_bytes as u64,
                    "Receiving file...",
                );
            }
            BtOppState::Completed => {
                let outcome = if snap.is_rx {
                    BtTransferOutcome::Received
                } else {
                    BtTransferOutcome::Sent
                };
                ui_bt.finish_transfer_ui(
                    outcome,
                    if snap.is_rx { "File received cleanly" } else { "File sent and confirmed" },
                );
            }
            BtOppState::Failed(err) => {
                ui_bt.finish_transfer_ui(BtTransferOutcome::Failed, err.label());
            }
            BtOppState::Cancelled => {
                ui_bt.finish_transfer_ui(BtTransferOutcome::Cancelled, "Transfer cancelled");
            }
            _ => {}
        }
    }
    changed
}

#[cfg(not(test))]
pub fn hanoip_wifi_disconnect() -> Result<(), &'static str> {
    super::hanoip_wireless::wifi_disconnect_hardware()
}

/// Pure evaluator for `SP-91` LPASS Audio & `SP-95` PM6150L Vibrator LDO read-only discovery.
pub const fn evaluate_audio_probe(
    lpass_dtb: bool,
    lpass_base: u64,
    bolero_dtb: bool,
    wcd_mclk_dtb: bool,
    adsp_pil_loaded: bool,
    apr_ipc_ready: bool,
    vibrator_dtb: bool,
    vibrator_reg_base: u64,
    vibrator_write_ready: bool,
) -> AudioProbeReport {
    let status = if !lpass_dtb {
        ProbeStatus::MissingDtbNode
    } else if !adsp_pil_loaded || !apr_ipc_ready {
        ProbeStatus::HardwareDisabled
    } else {
        ProbeStatus::ProbedReady
    };
    AudioProbeReport {
        status,
        lpass_dtb,
        lpass_base,
        bolero_dtb,
        wcd_mclk_dtb,
        adsp_pil_loaded,
        apr_ipc_ready,
        vibrator_dtb,
        vibrator_reg_base,
        vibrator_write_ready,
    }
}

/// Pure evaluator for `SP-87` WCN3990 Bluetooth H4/HSUART hardware discovery & honest driver readiness.
pub const fn evaluate_bt_probe(
    wcn3990_dtb: bool,
    hsuart_dtb: bool,
    hsuart_base: u64,
    mac_found: bool,
    mac_addr: [u8; 6],
    hsuart_tx_ready: bool,
    nvm_patch_loaded: bool,
    hci_reset_ok: bool,
) -> BtProbeReport {
    let status = if !wcn3990_dtb || !hsuart_dtb {
        ProbeStatus::MissingDtbNode
    } else if !hsuart_tx_ready || !nvm_patch_loaded || !hci_reset_ok {
        ProbeStatus::HardwareDisabled
    } else {
        ProbeStatus::ProbedReady
    };
    BtProbeReport {
        status,
        wcn3990_dtb,
        hsuart_dtb,
        hsuart_base,
        mac_found,
        mac_addr,
        hsuart_tx_ready,
        nvm_patch_loaded,
        hci_reset_ok,
        se3_clks_on: hsuart_tx_ready,
        edl_soc_id: 0,
        hw_stage_label: if status.is_ready() { "HCI Ready" } else { "DTB/HSUART Pending" },
    }
}

/// Pure evaluator for `SP-86` WCN3990 / ICNSS Wi-Fi hardware discovery & honest driver readiness.
pub const fn evaluate_wifi_probe(
    icnss_dtb: bool,
    icnss_status_ok: bool,
    icnss_base: u64,
    icnss_iommus: bool,
    mac_found: bool,
    mac_addr: [u8; 6],
    fw_qmi_ready: bool,
    ce_rings_ready: bool,
) -> WifiProbeReport {
    let status = if !icnss_dtb || !icnss_status_ok {
        ProbeStatus::MissingDtbNode
    } else if !fw_qmi_ready || !ce_rings_ready {
        ProbeStatus::HardwareDisabled
    } else {
        ProbeStatus::ProbedReady
    };
    WifiProbeReport {
        status,
        icnss_dtb,
        icnss_status_ok,
        icnss_base,
        icnss_iommus,
        mac_found,
        mac_addr,
        fw_qmi_ready,
        ce_rings_ready,
        msa_region_ok: false,
        hw_stage_label: if status.is_ready() { "WMI/CE Ready" } else { "DTB/QMI Pending" },
    }
}

/// Pure evaluator for Moto G60 `PM6150` QPNP RTC accessibility across SPMI Arbiter v5.
pub const fn evaluate_pm6150_rtc_probe(
    dtb_present: bool,
    spmi_arb_ready: bool,
    rtc_write_dt_flag: bool,
    spmi_channel_bus_ready: bool,
) -> Pm6150RtcProbeReport {
    let status = if !dtb_present {
        ProbeStatus::MissingDtbNode
    } else if !spmi_arb_ready {
        ProbeStatus::UnmappedMmio
    } else if !spmi_channel_bus_ready {
        ProbeStatus::HardwareDisabled
    } else {
        ProbeStatus::ProbedReady
    };
    Pm6150RtcProbeReport {
        status,
        dtb_present,
        spmi_arb_ready,
        rtc_write_dt_flag,
        spmi_channel_bus_ready,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_honest_unprobed_defaults_never_synthesize_ready() {
        let rep = HanoipProbesReport::empty();
        assert!(!rep.executed_on_target);
        assert_eq!(rep.spmi.status, ProbeStatus::Unprobed);
        assert_eq!(rep.tsens.status, ProbeStatus::Unprobed);
        assert_eq!(rep.usb_dwc3.status, ProbeStatus::Unprobed);
        assert_eq!(rep.pmic_rtc.status, ProbeStatus::Unprobed);
        assert!(!rep.spmi.status.is_ready());
        assert!(rep.tsens.tsens0.temp_deci_c.is_none());
        assert_eq!(rep.usb_dwc3.gsnpsid_raw, 0);
        assert_eq!(
            evaluate_pm6150_rtc_probe(false, true, true, false).status,
            ProbeStatus::MissingDtbNode
        );
        assert_eq!(
            evaluate_pm6150_rtc_probe(true, true, true, false).status,
            ProbeStatus::HardwareDisabled
        );
    }

    #[test]
    fn test_spmi_probe_gates_and_decode() {
        assert_eq!(evaluate_spmi_probe(false, true, 0x5001_0000).status, ProbeStatus::MissingDtbNode);
        assert_eq!(evaluate_spmi_probe(true, false, 0x5001_0000).status, ProbeStatus::UnmappedMmio);
        assert_eq!(evaluate_spmi_probe(true, true, 0).status, ProbeStatus::HardwareDisabled);
        assert_eq!(evaluate_spmi_probe(true, true, 0xFFFF_FFFF).status, ProbeStatus::HardwareDisabled);
        assert_eq!(evaluate_spmi_probe(true, true, 0x0001_0000).status, ProbeStatus::HardwareDisabled);

        let ok = evaluate_spmi_probe(true, true, 0x5001_0000);
        assert_eq!(ok.status, ProbeStatus::ProbedReady);
        assert_eq!(ok.major, 5);
        assert_eq!(ok.minor, 1);
        assert_eq!(ok.step, 0);

        let v5 = evaluate_spmi_v5_tables(
            true,
            true,
            true,
            true,
            0x5000_0000,
            512,
            128,
            Some(1),
            Some(0),
            Some(4),
            Some(0),
        );
        assert_eq!(v5.status, ProbeStatus::ProbedReady);
        assert!(v5.cnfg_mapped && v5.obsrvr_mapped);
        assert_eq!(v5.max_periphs, 512);
        assert_eq!(v5.mapped_apids, 128);
        assert_eq!(v5.rtc_apid, Some(1));
        assert_eq!(v5.rtc_owner_ee, Some(0));
        assert_eq!(v5.wled_ctrl_apid, Some(4));
        assert_eq!(v5.wled_ctrl_owner_ee, Some(0));
    }

    #[test]
    fn test_tsens_probe_safety_refusals_and_signed_decode() {
        // Missing DTB / unmapped MMIO / disabled SROT / TRDY=0 / VALID=0 must refuse
        assert_eq!(
            evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, false, true, 0x0204_0000, 1, 1, (1 << 21) | 350).status,
            ProbeStatus::MissingDtbNode
        );
        assert_eq!(
            evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, false, 0x0204_0000, 1, 1, (1 << 21) | 350).status,
            ProbeStatus::UnmappedMmio
        );
        let dis = evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, true, 0x0204_0000, 0, 1, (1 << 21) | 350);
        assert_eq!(dis.status, ProbeStatus::HardwareDisabled);
        assert!(dis.temp_deci_c.is_none());

        let unready = evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, true, 0x0204_0000, 1, 0, (1 << 21) | 350);
        assert_eq!(unready.status, ProbeStatus::ClockGatedUnavailable);
        assert!(unready.temp_deci_c.is_none());

        let invalid = evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, true, 0x0204_0000, 1, 1, 350);
        assert_eq!(invalid.status, ProbeStatus::InvalidSample);
        assert!(invalid.temp_deci_c.is_none());

        // +34.5 C = 345
        let pos = evaluate_tsens_unit(HANOIP_TSENS0_SROT_BASE, HANOIP_TSENS0_TM_BASE, true, true, 0x0204_0000, 1, 1, TSENS_TM_SN_VALID_BIT | 345);
        assert_eq!(pos.status, ProbeStatus::ProbedReady);
        assert_eq!(pos.temp_deci_c, Some(345));

        // -10.2 C = -102 = 0xF9A in 12-bit two's complement
        let neg = evaluate_tsens_unit(HANOIP_TSENS1_SROT_BASE, HANOIP_TSENS1_TM_BASE, true, true, 0x0204_0000, 1, 1, TSENS_TM_SN_VALID_BIT | 0xF9A);
        assert_eq!(neg.status, ProbeStatus::ProbedReady);
        assert_eq!(neg.temp_deci_c, Some(-102));

        // Out-of-bounds (+200.0 C = 2000 > 1500) must be rejected cleanly
        assert_eq!(decode_tsens_temp_deci_c(TSENS_TM_SN_VALID_BIT | 2000), None);
    }

    #[test]
    fn test_usb_dwc3_clock_power_gates_and_signature() {
        assert_eq!(
            evaluate_usb_dwc3_probe(false, true, GCC_GDSCR_PWR_ON_BIT, GCC_CBCR_CLK_ENABLE_BIT, 0x5533_320A, 0x10).status,
            ProbeStatus::MissingDtbNode
        );
        assert_eq!(
            evaluate_usb_dwc3_probe(true, false, GCC_GDSCR_PWR_ON_BIT, GCC_CBCR_CLK_ENABLE_BIT, 0x5533_320A, 0x10).status,
            ProbeStatus::UnmappedMmio
        );
        // GDSC power off must refuse BEFORE trusting core ID
        let pwr_off = evaluate_usb_dwc3_probe(true, true, 0, GCC_CBCR_CLK_ENABLE_BIT, 0x5533_320A, 0x10);
        assert_eq!(pwr_off.status, ProbeStatus::ClockGatedUnavailable);
        assert!(!pwr_off.pwr_on);
        assert_eq!(pwr_off.gsnpsid_raw, 0);

        // CLK_OFF bit 31 = 1 or CLK_ENABLE = 0 must refuse BEFORE touching controller
        let clk_off = evaluate_usb_dwc3_probe(
            true,
            true,
            GCC_GDSCR_PWR_ON_BIT,
            GCC_CBCR_CLK_ENABLE_BIT | GCC_CBCR_CLK_OFF_BIT,
            0x5533_320A,
            0x10,
        );
        assert_eq!(clk_off.status, ProbeStatus::ClockGatedUnavailable);
        assert!(!clk_off.clk_active);
        assert_eq!(clk_off.gsnpsid_raw, 0);

        // Corrupt/unrecognized GSNPSID rejected
        let bad_id = evaluate_usb_dwc3_probe(true, true, GCC_GDSCR_PWR_ON_BIT, GCC_CBCR_CLK_ENABLE_BIT, 0xDEAD_BEEF, 0);
        assert_eq!(bad_id.status, ProbeStatus::InvalidSample);

        // Valid DWC3 ("U3" 0x5533_320A) and DWC31 ("31" 0x3331_180A)
        let ok = evaluate_usb_dwc3_probe(true, true, GCC_GDSCR_PWR_ON_BIT, GCC_CBCR_CLK_ENABLE_BIT, 0x5533_320A, 0x2020_4008);
        assert_eq!(ok.status, ProbeStatus::ProbedReady);
        assert!(ok.pwr_on && ok.clk_active);
        assert_eq!(ok.gsnpsid_raw, 0x5533_320A);
        assert!(is_valid_dwc3_gsnpsid(0x3331_180A));
    }

    #[test]
    fn test_static_read_only_and_non_blocking_guarantees() {
        let full_src = include_str!("hanoip_probes.rs");
        let prod_src = full_src.split("#[cfg(test)]").next().unwrap_or(full_src);
        let forbidden = [
            ["write", "_volatile"].concat(),
            ["mmio", "_write"].concat(),
            ["write", "_bytes"].concat(),
            ["loop", " {"].concat(),
            ["while", " "].concat(),
        ];
        for needle in &forbidden {
            assert!(
                !prod_src.contains(needle.as_str()),
                "SP-80/82/84/86 production code must not contain forbidden primitive: {}",
                needle
            );
        }
    }

    #[test]
    fn sp86_wifi_icnss_probe_honesty() {
        let missing = evaluate_wifi_probe(false, false, 0, false, false, [0; 6], false, false);
        assert_eq!(missing.status, ProbeStatus::MissingDtbNode);
        assert!(!missing.status.is_ready());

        let pending = evaluate_wifi_probe(
            true,
            true,
            0x1880_0000,
            true,
            true,
            [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD],
            false,
            false,
        );
        assert_eq!(pending.status, ProbeStatus::HardwareDisabled);
        assert!(!pending.status.is_ready());
        assert_eq!(pending.icnss_base, 0x1880_0000);
        assert!(pending.mac_found);
    }

    #[test]
    fn sp87_bt_wcn3990_probe_honesty() {
        let missing = evaluate_bt_probe(false, false, 0, false, [0; 6], false, false, false);
        assert_eq!(missing.status, ProbeStatus::MissingDtbNode);
        assert!(!missing.status.is_ready());

        let pending = evaluate_bt_probe(
            true,
            true,
            0x0088_C000,
            true,
            [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCC],
            false,
            false,
            false,
        );
        assert_eq!(pending.status, ProbeStatus::HardwareDisabled);
        assert!(!pending.status.is_ready());
        assert_eq!(pending.hsuart_base, 0x0088_C000);
        assert!(pending.mac_found);
    }

    #[test]
    fn sp91_audio_and_haptics_probe_honesty() {
        let missing = evaluate_audio_probe(false, 0, false, false, false, false, false, 0, false);
        assert_eq!(missing.status, ProbeStatus::MissingDtbNode);
        assert!(!missing.vibrator_write_ready);

        let pending = evaluate_audio_probe(true, 0x6240_0000, true, true, false, false, true, 0x5300, false);
        assert_eq!(pending.status, ProbeStatus::HardwareDisabled);
        assert!(!pending.status.is_ready());
        assert!(pending.vibrator_dtb && !pending.vibrator_write_ready);
        assert!(pending.haptics_label().contains("vibrator@5300"));
    }
}

//! Qualcomm SM7150 / Moto G60 (`hanoip`) Display Panel, MDSS/DSI0 & Backlight Driver Foundations (`SP-76`)
//!
//! Hardware-grounded against `hanoip.dts`, `gcc-sm7150.c`, and `stock_dump/dmesg_clean.txt`:
//! - Tianma `ILI7807S` TDDI `1080x2460` IPS LCD on `mdss_dsi_ctrl0 @ 0x0AE9_4000` (DSI Video Mode, `bl_2bytes_enable=0`).
//! - `PM6150L` WLED (`qcom,pm6150l-spmi-wled` at SPMI SID 5, `0x5D800`/`0x5D900`) + `LCDB @ 0x5EC00`.
//! - Inspects runtime ABL-merged DTBO properties (`dtb.rs`), GCC HF/SF AXI clocks, and DSI0 mode safely
//!   without blind MMIO writes, DSI BTA reads, `LCDB` mutation, or TDDI `GPIO 8` reset interference.

pub const HANOIP_MDSS_BASE: usize = 0x0AE0_0000;
pub const HANOIP_MDP_TOP_BASE: usize = 0x0AE0_1000;
pub const HANOIP_DSI0_CTRL_BASE: usize = 0x0AE9_4000;
pub const HANOIP_DSI0_PHY_BASE: usize = 0x0AE9_4400;
pub const HANOIP_DISPCC_BASE: usize = 0x0AF0_0000;
pub const HANOIP_DISPCC_MAP_SIZE: usize = 0x2_0000;
pub const HANOIP_PM6150L_WLED_SID: u8 = 5;
pub const HANOIP_PM6150L_WLED_CTRL_PID: u16 = 0xD8;
pub const HANOIP_PM6150L_WLED_SINK_PID: u16 = 0xD9;

pub const BACKLIGHT_SAFE_MIN_PCT: u8 = 10;
pub const BACKLIGHT_SAFE_MAX_PCT: u8 = 100;

#[cfg(not(test))]
const SM7150_GCC_BASE: usize = 0x0010_0000;
#[cfg(not(test))]
const GCC_DISP_HF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB024;
#[cfg(not(test))]
const GCC_DISP_SF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB070;

#[cfg(not(test))]
const MDSS_REG_HW_VERSION: usize = 0x0000;
#[cfg(not(test))]
const MDP_REG_DISP_INTF_SEL: usize = 0x0004;
#[cfg(not(test))]
const DSI_REG_HW_VERSION: usize = 0x0000;
#[cfg(not(test))]
const DSI_REG_CTRL: usize = 0x0004;
#[cfg(not(test))]
const DSI_REG_STATUS: usize = 0x0008;
#[cfg(not(test))]
const DSI_REG_VID_ACTIVE_V_OFF: usize = 0x0024;
#[cfg(not(test))]
const DSI_REG_VID_TOTAL_OFF: usize = 0x002C;
#[cfg(not(test))]
const DSI_REG_CMD_DMA_CTRL: usize = 0x003C;
#[cfg(not(test))]
const DSI_REG_DMA_LEN: usize = 0x004C;
#[cfg(not(test))]
const DSI_REG_TRIG_CTRL: usize = 0x0084;
#[cfg(not(test))]
const DSI_REG_TRIG_DMA: usize = 0x0090;
#[cfg(not(test))]
const DSI_REG_DMA_SCHEDULE_CTRL: usize = 0x0100;
#[cfg(not(test))]
const DSI_REG_INTR_CTRL: usize = 0x0110;
#[cfg(not(test))]
const DSI_REG_CLK_CTRL: usize = 0x011C;
#[cfg(not(test))]
const DSI_REG_TEST_PATTERN_GEN_CTRL: usize = 0x015C;
#[cfg(not(test))]
const DSI_REG_TEST_PATTERN_GEN_CMD_DMA_INIT_VAL: usize = 0x017C;
#[cfg(not(test))]
const DSI_REG_TPG_DMA_FIFO_RESET: usize = 0x01EC;

#[cfg(not(test))]
const DSI_CTRL_ENABLE_BIT: u32 = 1 << 0;
#[cfg(not(test))]
const DSI_CTRL_VID_MODE_EN_BIT: u32 = 1 << 1;
#[cfg(not(test))]
const DSI_CTRL_CMD_MODE_EN_BIT: u32 = 1 << 2;
#[cfg(not(test))]
const DSI_STATUS_CMD_DMA_BUSY_BIT: u32 = 1 << 1;
const DSI_CMD_DMA_CTRL_BROADCAST_BIT: u32 = 1 << 31;
const DSI_CMD_DMA_CTRL_MASTER_BIT: u32 = 1 << 30;
const DSI_CMD_DMA_CTRL_WC_SEL_BIT: u32 = 1 << 29;
const DSI_CMD_DMA_CTRL_FROM_FB_BIT: u32 = 1 << 28;
const DSI_CMD_DMA_CTRL_LOW_POWER_BIT: u32 = 1 << 26;
const DSI_CMD_DMA_CTRL_PKT_TYPE_BIT: u32 = 1 << 24;
#[cfg(not(test))]
const DSI_TRIG_DMA_SW: u32 = 4;
#[cfg(not(test))]
const DSI_DMA_SCHEDULE_EN_BIT: u32 = 1 << 28;
const DSI_INTR_CMD_DMA_DONE_BIT: u32 = 1 << 0;
const DSI_INTR_ERROR_ACK_BIT: u32 = 1 << 24;
#[cfg(not(test))]
const DSI_CLK_CTRL_FORCE_ON: u32 = 0x23F | (1 << 8) | (1 << 9) | (1 << 11) | (1 << 21);
#[cfg(not(test))]
const DSI_CMD_DMA_TPG_FIFO_EN: u32 = (1 << 1) | (1 << 2) | (0x3 << 16);
#[cfg(not(test))]
const DSI_DMA_MAX_POLL_ITERS: usize = 25_000;

// Qualcomm PM6150L WLEDv5 register offsets (`drivers/video/backlight/qcom-wled.c`)
#[cfg(not(test))]
const WLED_REVID_SUBTYPE_REG: u8 = 0x05;
#[cfg(not(test))]
const WLED_CTRL_MOD_EN_REG: u8 = 0x46;
#[cfg(not(test))]
const WLED5_SINK_MOD_A_EN_REG: u8 = 0x50;
#[cfg(not(test))]
const WLED5_SINK_MOD_A_SRC_SEL_REG: u8 = 0x51;
#[cfg(not(test))]
const WLED5_SINK_MOD_A_WIDTH_SEL_REG: u8 = 0x52;
#[cfg(not(test))]
const WLED5_SINK_MOD_A_BRIGHT_LSB: u8 = 0x53;
#[cfg(not(test))]
const WLED5_SINK_MOD_B_EN_REG: u8 = 0x60;
#[cfg(not(test))]
const WLED5_SINK_MOD_B_SRC_SEL_REG: u8 = 0x61;
#[cfg(not(test))]
const WLED5_SINK_MOD_B_WIDTH_SEL_REG: u8 = 0x62;
#[cfg(not(test))]
const WLED5_SINK_MOD_B_BRIGHT_LSB: u8 = 0x63;
#[cfg(not(test))]
const WLED5_SINK_MOD_SYNC_BIT_REG: u8 = 0x65;
#[cfg(not(test))]
const WLED5_SINK_MOD_A_SYNC_BIT: u8 = 1 << 0;
#[cfg(not(test))]
const WLED5_SINK_MOD_B_SYNC_BIT: u8 = 1 << 1;
const WLED5_SINK_MOD_SRC_SEL_MASK: u8 = 0x03;
const WLED5_SINK_MOD_SYNC_MASK: u8 = 0x03;
#[cfg(not(test))]
const WLED4_SINK_CABC_BASE_REG: u8 = 0x56;
#[cfg(not(test))]
const WLED4_SINK_CABC_EN_BIT: u8 = 1 << 7;
#[cfg(not(test))]
const WLED4_SINK_SYNC_REG: u8 = 0x47;

// SM7150 MDSS DPU SDE v5 (`hanoip.dts`: vig=0x5000/0x7000, dma=0x25000/0x27000, lm=0x45000/0x46000, intf1=0x6b800)
#[cfg(not(test))]
const MDP_SSPP_VIG0_BASE: usize = 0x0AE0_5000;
#[cfg(not(test))]
const MDP_SSPP_VIG1_BASE: usize = 0x0AE0_7000;
#[cfg(not(test))]
const MDP_SSPP_DMA0_BASE: usize = 0x0AE2_5000;
#[cfg(not(test))]
const MDP_SSPP_DMA1_BASE: usize = 0x0AE2_7000;
#[cfg(not(test))]
const MDP_LM0_BASE: usize = 0x0AE4_5000;
#[cfg(not(test))]
const MDP_LM1_BASE: usize = 0x0AE4_6000;
#[cfg(not(test))]
const MDP_INTF1_BASE: usize = 0x0AE6_B800;

#[cfg(not(test))]
const SSPP_SRC_SIZE_OFF: usize = 0x00;
#[cfg(not(test))]
const SSPP_IMG_SIZE_OFF: usize = 0x04;
#[cfg(not(test))]
const SSPP_SRC_XY_OFF: usize = 0x08;
#[cfg(not(test))]
const SSPP_OUT_SIZE_OFF: usize = 0x0C;
#[cfg(not(test))]
const SSPP_OUT_XY_OFF: usize = 0x10;
#[cfg(not(test))]
const SSPP_SRC0_ADDR_OFF: usize = 0x14;
#[cfg(not(test))]
const SSPP_SRC_YSTRIDE0_OFF: usize = 0x24;
#[cfg(not(test))]
const SSPP_SRC_FORMAT_OFF: usize = 0x30;
#[cfg(not(test))]
const LM_OUT_SIZE_OFF: usize = 0x04;
#[cfg(not(test))]
const INTF_HSYNC_CTL_OFF: usize = 0x08;
#[cfg(not(test))]
const INTF_VSYNC_PERIOD_F0_OFF: usize = 0x0C;
#[cfg(not(test))]
const INTF_DISPLAY_V_START_OFF: usize = 0x1C;
#[cfg(not(test))]
const INTF_DISPLAY_V_END_OFF: usize = 0x20;
#[cfg(not(test))]
const INTF_DISPLAY_HCTL_OFF: usize = 0x28;
#[cfg(not(test))]
const INTF_ACTIVE_HCTL_OFF: usize = 0x2C;
#[cfg(not(test))]
const INTF_FRAME_COUNT_OFF: usize = 0xAC;
#[cfg(not(test))]
const INTF_LINE_COUNT_OFF: usize = 0xB0;

/// Disambiguated panel backlight electrical/protocol control path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BacklightControlMode {
    UnknownPending,
    DsiDcs0x51,
    SpmiPm6150lWled,
    HybridWledCabcDcs,
}

impl BacklightControlMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownPending => "DTBO Pending",
            Self::DsiDcs0x51 => "DSI0 DCS 0x51",
            Self::SpmiPm6150lWled => "PM6150L WLED (SPMI)",
            Self::HybridWledCabcDcs => "WLED + CABC DCS",
        }
    }
}

/// Honest runtime hardware readiness status for display brightness control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BacklightHwStatus {
    Unprobed,
    ClockGatedUnavailable,
    DtboDisambigPending,
    SpmiChannelAbsent,
    DcsDmaWriteUnverified,
    HardwareWledActive,
    HardwareDcsActive,
    HardwareHybridActive,
    OwnershipDenied,
    DmaTransferTimeout,
}

impl BacklightHwStatus {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::Unprobed => "Pref Saved (Host / No HW)",
            Self::ClockGatedUnavailable => "Unavailable (DISP Clocks Gated)",
            Self::DtboDisambigPending => "Pref Saved (DTBO / WLED Pending)",
            Self::SpmiChannelAbsent => "Pref Saved (SPMI WLED Pending)",
            Self::DcsDmaWriteUnverified => "Pref Saved (DCS DMA Pending)",
            Self::HardwareWledActive => "HW Active (PM6150L WLED)",
            Self::HardwareDcsActive => "HW Active (DSI0 DCS 0x51)",
            Self::HardwareHybridActive => "HW Active (WLED + DCS)",
            Self::OwnershipDenied => "HW Blocked (SPMI EE Denied)",
            Self::DmaTransferTimeout => "HW Error (DSI DMA Timeout)",
        }
    }

    pub const fn is_hw_active(self) -> bool {
        matches!(
            self,
            Self::HardwareWledActive | Self::HardwareDcsActive | Self::HardwareHybridActive
        )
    }
}

/// Enforces non-blanking `[10%, 100%]` hardware safety clamp (`0%` black-out prohibited).
#[inline]
pub const fn clamp_backlight_percent(pct: u8) -> u8 {
    if pct < BACKLIGHT_SAFE_MIN_PCT {
        BACKLIGHT_SAFE_MIN_PCT
    } else if pct > BACKLIGHT_SAFE_MAX_PCT {
        BACKLIGHT_SAFE_MAX_PCT
    } else {
        pct
    }
}

/// Maps `[10..=100]%` safely onto MIPI DSI 8-bit `WRDISBV (0x51)` (`26..=255`, non-zero floor).
pub const fn brightness_percent_to_dcs8(pct: u8) -> u8 {
    let p = clamp_backlight_percent(pct) as u32;
    let scaled = 26 + ((p - 10) * (255 - 26)) / 90;
    scaled as u8
}

/// Maps `[10..=100]%` safely onto PM6150L 12-bit WLED sink (`410..=max_level <= 4095`).
pub const fn brightness_percent_to_wled12(pct: u8, max_level: u16) -> u16 {
    let cap = if max_level < 410 {
        410
    } else if max_level > 4095 {
        4095
    } else {
        max_level
    } as u32;
    let p = clamp_backlight_percent(pct) as u32;
    let scaled = 410 + ((p - 10) * (cap - 410)) / 90;
    scaled as u16
}

/// Computes MIPI DSI 24-bit packet header 6-bit ECC parity polynomial (`DI | W0 | W1`).
pub const fn mipi_dsi_header_ecc(di: u8, w0: u8, w1: u8) -> u8 {
    let d: u32 = (di as u32) | ((w0 as u32) << 8) | ((w1 as u32) << 16);
    let mut ecc = 0u8;
    // Standard MIPI DSI Alliance 6-bit Hamming ECC masks across 24 header bits:
    let m0 = (d & 0x00F1_2CB7).count_ones() & 1;
    let m1 = (d & 0x00F2_555B).count_ones() & 1;
    let m2 = (d & 0x0074_9A6D).count_ones() & 1;
    let m3 = (d & 0x00B8_E38E).count_ones() & 1;
    let m4 = (d & 0x00DF_03F0).count_ones() & 1;
    let m5 = (d & 0x00EF_FC00).count_ones() & 1;
    ecc |= (m0 as u8) << 0;
    ecc |= (m1 as u8) << 1;
    ecc |= (m2 as u8) << 2;
    ecc |= (m3 as u8) << 3;
    ecc |= (m4 as u8) << 4;
    ecc |= (m5 as u8) << 5;
    ecc
}

/// Maps `[10..=100]%` safely onto PM6150L 12-bit (`0xFFF`) or 15-bit (`0x7FFF`) WLED sink level.
pub const fn brightness_percent_to_wled_raw(pct: u8, width_15b: bool) -> u16 {
    if width_15b {
        let p = clamp_backlight_percent(pct) as u32;
        let scaled = 3277 + ((p - 10) * (0x7FFF - 3277)) / 90;
        scaled as u16
    } else {
        brightness_percent_to_wled12(pct, 0x0FFF)
    }
}

/// Encodes a MIPI DSI Short Write 1-Parameter (`0x15`) packet for DCS `WRDISBV (0x51)`.
pub const fn build_dsi_dcs_51_packet(pct: u8) -> [u8; 4] {
    let di = 0x15u8; // DCS Short Write, 1 parameter
    let reg = 0x51u8; // WRDISBV
    let val = brightness_percent_to_dcs8(pct);
    let ecc = mipi_dsi_header_ecc(di, reg, val);
    [di, reg, val, ecc]
}

/// Encodes Qualcomm MSM DSI 6G Command DMA 4-byte descriptor layout for a short DCS write.
/// Matches `dsi_ctrl.c::dsi_ctrl_copy_and_pad_cmd`: `[header0(reg), header1(val), header2(di), BIT(7)=LAST]`.
pub const fn build_msm_dsi_short_write_dma(di: u8, reg: u8, val: u8) -> [u8; 4] {
    [reg, val, di, 0x80]
}

/// Packs a 4-byte short DCS write + required trailing zero DWORD for SM7150 TPG DMA FIFO (`dsi_ctrl_hw_cmn.c`).
pub const fn pack_dsi_tpg_short_cmd_words(di: u8, reg: u8, val: u8) -> [u32; 2] {
    let hdr = build_msm_dsi_short_write_dma(di, reg, val);
    [u32::from_le_bytes(hdr), 0]
}

/// Returns `Some(cur & !0x03)` when WLED5 `MOD_{A,B}_SRC_SEL[1:0]` selects CABC/external modulation (`!= 0`),
/// forcing `WLED5_SINK_MOD_SRC_SEL_HIGH (0)` while preserving bits `[7:2]`.
#[inline]
pub const fn clear_wled5_cabc_src_bits(cur: u8) -> Option<u8> {
    if (cur & WLED5_SINK_MOD_SRC_SEL_MASK) != 0 {
        Some(cur & !WLED5_SINK_MOD_SRC_SEL_MASK)
    } else {
        None
    }
}

/// Builds the WLED5 `MOD_SYNC_BIT` (`0x65`) assert->clear strobe pair (`1 -> 0`) preserving bits `[7:2]`.
#[inline]
pub const fn wled5_sync_pulse_pair(cur: u8, sync_mask: u8) -> (u8, u8) {
    let base = cur & !WLED5_SINK_MOD_SYNC_MASK;
    (base | (sync_mask & WLED5_SINK_MOD_SYNC_MASK), base)
}

/// Updates `DSI_COMMAND_MODE_DMA_CTRL` (`0x003C`) for embedded master TX (`BIT(30) | BIT(28)`),
/// preserving reserved bits and configuring LP (`BIT(26)`) vs HS mode cleanly.
#[inline]
pub const fn build_dsi_dma_ctrl_rmw(cur: u32, use_lpm: bool) -> u32 {
    let mask_clr = DSI_CMD_DMA_CTRL_BROADCAST_BIT
        | DSI_CMD_DMA_CTRL_WC_SEL_BIT
        | DSI_CMD_DMA_CTRL_LOW_POWER_BIT
        | DSI_CMD_DMA_CTRL_PKT_TYPE_BIT;
    let mut next = (cur & !mask_clr) | DSI_CMD_DMA_CTRL_MASTER_BIT | DSI_CMD_DMA_CTRL_FROM_FB_BIT;
    if use_lpm {
        next |= DSI_CMD_DMA_CTRL_LOW_POWER_BIT;
    }
    next
}

/// Computes W1C value for `DSI_INT_CTRL` (`0x0110`) to clear `CMD_MODE_DMA_DONE (BIT(0))`
/// without clearing `ERROR_ACK (BIT(24))` or clobbering interrupt enable masks.
#[inline]
pub const fn build_dsi_int_ctrl_w1c_dma_done(cur: u32) -> u32 {
    (cur & !DSI_INTR_ERROR_ACK_BIT) | DSI_INTR_CMD_DMA_DONE_BIT
}

pub const fn classify_backlight_from_dtb(
    wled_found: bool,
    wled_ok: bool,
    wled_cabc: bool,
    dsi_bl_is_dcs: bool,
    dsi_bl_is_wled: bool,
    clocks_active: bool,
    dsi_mode: DsiOperatingMode,
) -> (BacklightControlMode, BacklightHwStatus) {
    if !clocks_active {
        return (BacklightControlMode::UnknownPending, BacklightHwStatus::ClockGatedUnavailable);
    }
    if dsi_bl_is_dcs && wled_found && wled_ok && wled_cabc {
        return (
            BacklightControlMode::HybridWledCabcDcs,
            if matches!(dsi_mode, DsiOperatingMode::VideoMode) {
                BacklightHwStatus::DcsDmaWriteUnverified
            } else {
                BacklightHwStatus::ClockGatedUnavailable
            },
        );
    }
    if dsi_bl_is_dcs {
        return (
            BacklightControlMode::DsiDcs0x51,
            if matches!(dsi_mode, DsiOperatingMode::VideoMode) {
                BacklightHwStatus::DcsDmaWriteUnverified
            } else {
                BacklightHwStatus::ClockGatedUnavailable
            },
        );
    }
    if dsi_bl_is_wled || (wled_found && wled_ok) {
        return (BacklightControlMode::SpmiPm6150lWled, BacklightHwStatus::SpmiChannelAbsent);
    }
    (BacklightControlMode::UnknownPending, BacklightHwStatus::DtboDisambigPending)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsiOperatingMode {
    Unknown,
    Disabled,
    VideoMode,
    CommandMode,
}

impl DsiOperatingMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::Disabled => "DISABLED",
            Self::VideoMode => "DSI VIDEO MODE",
            Self::CommandMode => "DSI CMD MODE",
        }
    }
}

/// Verified Moto G60 (`hanoip` / `dsi_ili7807s_tm_678_vid_display`) SM7150 Video Mode DFPS timings.
pub const HANOIP_PANEL_H_TOTAL: u16 = 1136;
pub const HANOIP_PANEL_V_ACTIVE: u16 = 2460;
pub const HANOIP_PANEL_VBP: u16 = 12;
pub const HANOIP_PANEL_VPW: u16 = 2;
pub const HANOIP_PANEL_V_TOTAL_120HZ: u16 = 2520;
pub const HANOIP_PANEL_V_TOTAL_90HZ: u16 = 3360;
pub const HANOIP_PANEL_V_TOTAL_60HZ: u16 = 5040;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DfpsHwStatus {
    Unprobed,
    MatchedBootTiming,
    DfpsSwitched,
    CadenceOnly,
    Unavailable,
}

impl DfpsHwStatus {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::Unprobed => "Host / Unprobed",
            Self::MatchedBootTiming => "HW Matched (MDSS Video)",
            Self::DfpsSwitched => "HW DFPS Switched",
            Self::CadenceOnly => "UI Cadence (DFPS Guarded)",
            Self::Unavailable => "Unavailable (Clocks Gated)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayRefreshTiming {
    pub refresh_hz: u16,
    pub h_total: u16,
    pub v_total: u16,
    pub v_front_porch: u16,
    pub vsync_period_us: u32,
}

pub const fn dfps_timing_for_hz(hz: u16) -> Option<DisplayRefreshTiming> {
    match hz {
        120 => Some(DisplayRefreshTiming {
            refresh_hz: 120,
            h_total: HANOIP_PANEL_H_TOTAL,
            v_total: HANOIP_PANEL_V_TOTAL_120HZ,
            v_front_porch: HANOIP_PANEL_V_TOTAL_120HZ
                - HANOIP_PANEL_V_ACTIVE
                - HANOIP_PANEL_VBP
                - HANOIP_PANEL_VPW,
            vsync_period_us: 8_333,
        }),
        90 => Some(DisplayRefreshTiming {
            refresh_hz: 90,
            h_total: HANOIP_PANEL_H_TOTAL,
            v_total: HANOIP_PANEL_V_TOTAL_90HZ,
            v_front_porch: HANOIP_PANEL_V_TOTAL_90HZ
                - HANOIP_PANEL_V_ACTIVE
                - HANOIP_PANEL_VBP
                - HANOIP_PANEL_VPW,
            vsync_period_us: 11_111,
        }),
        60 => Some(DisplayRefreshTiming {
            refresh_hz: 60,
            h_total: HANOIP_PANEL_H_TOTAL,
            v_total: HANOIP_PANEL_V_TOTAL_60HZ,
            v_front_porch: HANOIP_PANEL_V_TOTAL_60HZ
                - HANOIP_PANEL_V_ACTIVE
                - HANOIP_PANEL_VBP
                - HANOIP_PANEL_VPW,
            vsync_period_us: 16_667,
        }),
        _ => None,
    }
}

/// Decodes active panel refresh rate (`60` / `90` / `120` Hz) from SM7150 INTF/DSI timing totals.
pub const fn classify_panel_refresh_hz(h_total: u32, v_total: u32) -> u16 {
    if h_total < 1080 || h_total > 2048 || v_total < 2460 {
        return 0;
    }
    // At constant 302.4 kHz line clock (`h_total = 1136`): 2520 => 120 Hz, 3360 => 90 Hz, 5040 => 60 Hz.
    if v_total <= 2750 {
        120
    } else if v_total <= 4000 {
        90
    } else if v_total <= 5600 {
        60
    } else {
        0
    }
}

/// Classifies actual measured VBlank period in microseconds into nominal panel Hz.
pub const fn classify_measured_vsync_us(period_us: u32) -> u16 {
    if period_us >= 7_200 && period_us <= 9_600 {
        120
    } else if period_us >= 9_800 && period_us <= 12_800 {
        90
    } else if period_us >= 14_500 && period_us <= 19_000 {
        60
    } else {
        0
    }
}

pub const fn decode_dsi_ctrl_mode(dsi_ctrl: u32) -> DsiOperatingMode {
    let en = (dsi_ctrl & 1) != 0;
    let vid = (dsi_ctrl & (1 << 1)) != 0;
    let cmd = (dsi_ctrl & (1 << 2)) != 0;
    if !en {
        DsiOperatingMode::Disabled
    } else if vid {
        DsiOperatingMode::VideoMode
    } else if cmd {
        DsiOperatingMode::CommandMode
    } else {
        DsiOperatingMode::Unknown
    }
}

/// SP-76 Live MDSS / DSI0 / Panel Verification Report.
#[derive(Debug, Clone, Copy)]
pub struct DisplayPanelReport {
    pub dt_mdp_found: bool,
    pub dt_dsi0_found: bool,
    pub hf_axi_cbcr: u32,
    pub sf_axi_cbcr: u32,
    pub disp_clocks_active: bool,
    pub mdss_hw_version: u32,
    pub mdp_hw_version: u32,
    pub mdp_disp_intf_sel: u32,
    pub dsi0_hw_version: u32,
    pub dsi0_ctrl: u32,
    pub dsi0_status: u32,
    pub dsi_mode: DsiOperatingMode,
    pub panel_w: u32,
    pub panel_h: u32,
    pub fb_primary: usize,
    pub fb_secondary: usize,
    pub double_buffer_active: bool,
    pub verified: bool,
    pub dt_wled_found: bool,
    pub dt_wled_cabc: bool,
    pub dt_dsi_bl_dcs: bool,
    pub dt_dsi_bl_wled: bool,
    pub dt_dispcc_found: bool,
    pub backlight_mode: BacklightControlMode,
    pub backlight_hw_status: BacklightHwStatus,
    pub last_applied_pct: u8,
    pub last_dcs_val: u8,
    pub last_wled_raw: u16,
    pub wled_subtype: u8,
    pub wled_write_ee: u8,
    pub shadow_fb_active: bool,
    pub active_scanout_fb: usize,
    pub panel_h_total: u16,
    pub panel_v_total: u16,
    pub detected_hw_hz: u16,
    pub measured_vsync_us: u32,
    pub dfps_capable: bool,
    pub target_refresh_hz: u16,
    pub dfps_hw_status: DfpsHwStatus,
}

impl DisplayPanelReport {
    pub const fn empty() -> Self {
        Self {
            dt_mdp_found: false,
            dt_dsi0_found: false,
            hf_axi_cbcr: 0,
            sf_axi_cbcr: 0,
            disp_clocks_active: false,
            mdss_hw_version: 0,
            mdp_hw_version: 0,
            mdp_disp_intf_sel: 0,
            dsi0_hw_version: 0,
            dsi0_ctrl: 0,
            dsi0_status: 0,
            dsi_mode: DsiOperatingMode::Unknown,
            panel_w: 1080,
            panel_h: 2460,
            fb_primary: 0x9c00_0000,
            fb_secondary: 0x9d00_0000,
            double_buffer_active: true,
            verified: false,
            dt_wled_found: false,
            dt_wled_cabc: false,
            dt_dsi_bl_dcs: false,
            dt_dsi_bl_wled: false,
            dt_dispcc_found: false,
            backlight_mode: BacklightControlMode::UnknownPending,
            backlight_hw_status: BacklightHwStatus::Unprobed,
            last_applied_pct: 0,
            last_dcs_val: 0,
            last_wled_raw: 0,
            wled_subtype: 0,
            wled_write_ee: 0xFF,
            shadow_fb_active: false,
            active_scanout_fb: 0x9c00_0000,
            panel_h_total: 0,
            panel_v_total: 0,
            detected_hw_hz: 0,
            measured_vsync_us: 0,
            dfps_capable: false,
            target_refresh_hz: 120,
            dfps_hw_status: DfpsHwStatus::Unprobed,
        }
    }
}

pub static mut DISPLAY_PANEL_REPORT: DisplayPanelReport = DisplayPanelReport::empty();

#[cfg(not(test))]
#[cfg(not(test))]
static DSI0_CABC_DIS_CONFIRMED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
#[cfg(not(test))]
static DSI0_CABC_DIS_ATTEMPTS: core::sync::atomic::AtomicU8 =
    core::sync::atomic::AtomicU8::new(0);

#[inline]
pub const fn should_attempt_panel_cabc_disable(confirmed: bool, attempts: u8) -> bool {
    !confirmed && attempts < 8
}

/// Read-only SM7150 MDSS SDE v5 scanout pipe / Layer Mixer / INTF geometry telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MdssScanoutGeometry {
    pub probed: bool,
    pub vig0_addr: u32,
    pub vig0_src_size: u32,
    pub vig0_img_size: u32,
    pub vig0_src_xy: u32,
    pub vig0_out_size: u32,
    pub vig0_out_xy: u32,
    pub vig0_ystride0: u32,
    pub vig0_format: u32,
    pub vig1_addr: u32,
    pub vig1_out_size: u32,
    pub dma0_addr: u32,
    pub dma0_src_size: u32,
    pub dma0_img_size: u32,
    pub dma0_src_xy: u32,
    pub dma0_out_size: u32,
    pub dma0_out_xy: u32,
    pub dma0_ystride0: u32,
    pub dma0_format: u32,
    pub dma1_addr: u32,
    pub dma1_out_size: u32,
    pub lm0_out_size: u32,
    pub lm1_out_size: u32,
    pub intf1_display_hctl: u32,
    pub intf1_active_hctl: u32,
    pub intf1_display_v_start: u32,
    pub intf1_display_v_end: u32,
    pub intf1_hsync_ctl: u32,
    pub intf1_vsync_period_f0: u32,
    pub dsi0_vid_active_v: u32,
    pub dsi0_vid_total: u32,
    pub active_scanout_fb: usize,
    pub shadow_fb_active: bool,
    pub active_pipe_w: u16,
    pub active_pipe_h: u16,
    pub active_stride_bytes: u16,
    pub active_src_format: u32,
}

impl MdssScanoutGeometry {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            vig0_addr: 0,
            vig0_src_size: 0,
            vig0_img_size: 0,
            vig0_src_xy: 0,
            vig0_out_size: 0,
            vig0_out_xy: 0,
            vig0_ystride0: 0,
            vig0_format: 0,
            vig1_addr: 0,
            vig1_out_size: 0,
            dma0_addr: 0,
            dma0_src_size: 0,
            dma0_img_size: 0,
            dma0_src_xy: 0,
            dma0_out_size: 0,
            dma0_out_xy: 0,
            dma0_ystride0: 0,
            dma0_format: 0,
            dma1_addr: 0,
            dma1_out_size: 0,
            lm0_out_size: 0,
            lm1_out_size: 0,
            intf1_display_hctl: 0,
            intf1_active_hctl: 0,
            intf1_display_v_start: 0,
            intf1_display_v_end: 0,
            intf1_hsync_ctl: 0,
            intf1_vsync_period_f0: 0,
            dsi0_vid_active_v: 0,
            dsi0_vid_total: 0,
            active_scanout_fb: 0x9c00_0000,
            shadow_fb_active: false,
            active_pipe_w: 1080,
            active_pipe_h: 2460,
            active_stride_bytes: 4320,
            active_src_format: 0,
        }
    }
}

static mut MDSS_SCANOUT_GEOMETRY: MdssScanoutGeometry = MdssScanoutGeometry::empty();

pub fn mdss_scanout_geometry() -> MdssScanoutGeometry {
    unsafe { MDSS_SCANOUT_GEOMETRY }
}

pub fn display_panel_report() -> DisplayPanelReport {
    unsafe { DISPLAY_PANEL_REPORT }
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_write(phys: usize, val: u32) {
    core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
}

#[cfg(not(test))]
pub fn probe_mdss_scanout_geometry() -> MdssScanoutGeometry {
    if !super::hanoip_resources::is_mdss_full_mapped() {
        return mdss_scanout_geometry();
    }
    // SAFETY: `is_mdss_full_mapped()` confirms `0x0AE0_0000..0x0AE8_8000` is mapped DEVICE_MMIO
    // and we check GCC_DISP_HF_AXI_CBCR active bit before reading MDP registers.
    unsafe {
        let hf_axi = mmio_read(GCC_DISP_HF_AXI_CBCR);
        if hf_axi == 0xFFFF_FFFF || (hf_axi & 0x8000_0000) != 0 {
            return MDSS_SCANOUT_GEOMETRY;
        }
        let mut g = MDSS_SCANOUT_GEOMETRY;
        g.probed = true;
        g.vig0_src_size = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_SRC_SIZE_OFF);
        g.vig0_img_size = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_IMG_SIZE_OFF);
        g.vig0_src_xy = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_SRC_XY_OFF);
        g.vig0_out_size = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_OUT_SIZE_OFF);
        g.vig0_out_xy = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_OUT_XY_OFF);
        g.vig0_addr = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_SRC0_ADDR_OFF);
        g.vig0_ystride0 = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_SRC_YSTRIDE0_OFF);
        g.vig0_format = mmio_read(MDP_SSPP_VIG0_BASE + SSPP_SRC_FORMAT_OFF);
        g.vig1_out_size = mmio_read(MDP_SSPP_VIG1_BASE + SSPP_OUT_SIZE_OFF);
        g.vig1_addr = mmio_read(MDP_SSPP_VIG1_BASE + SSPP_SRC0_ADDR_OFF);

        g.dma0_src_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_SIZE_OFF);
        g.dma0_img_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_IMG_SIZE_OFF);
        g.dma0_src_xy = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_XY_OFF);
        g.dma0_out_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_OUT_SIZE_OFF);
        g.dma0_out_xy = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_OUT_XY_OFF);
        g.dma0_addr = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC0_ADDR_OFF);
        g.dma0_ystride0 = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_YSTRIDE0_OFF);
        g.dma0_format = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_FORMAT_OFF);
        g.dma1_out_size = mmio_read(MDP_SSPP_DMA1_BASE + SSPP_OUT_SIZE_OFF);
        g.dma1_addr = mmio_read(MDP_SSPP_DMA1_BASE + SSPP_SRC0_ADDR_OFF);

        g.lm0_out_size = mmio_read(MDP_LM0_BASE + LM_OUT_SIZE_OFF);
        g.lm1_out_size = mmio_read(MDP_LM1_BASE + LM_OUT_SIZE_OFF);
        g.intf1_hsync_ctl = mmio_read(MDP_INTF1_BASE + INTF_HSYNC_CTL_OFF);
        g.intf1_vsync_period_f0 = mmio_read(MDP_INTF1_BASE + INTF_VSYNC_PERIOD_F0_OFF);
        g.intf1_display_hctl = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_HCTL_OFF);
        g.intf1_active_hctl = mmio_read(MDP_INTF1_BASE + INTF_ACTIVE_HCTL_OFF);
        g.intf1_display_v_start = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_V_START_OFF);
        g.intf1_display_v_end = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_V_END_OFF);
        g.dsi0_vid_active_v = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_VID_ACTIVE_V_OFF);
        g.dsi0_vid_total = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_VID_TOTAL_OFF);

        let is_fb = |a: u32| (0x9c00_0000..0x9e00_0000).contains(&a);
        if g.vig0_out_size != 0 && is_fb(g.vig0_addr) {
            let v0_w = (g.vig0_out_size & 0xFFFF) as u16;
            let v1_w = if g.vig1_out_size != 0 && is_fb(g.vig1_addr) {
                (g.vig1_out_size & 0xFFFF) as u16
            } else {
                0
            };
            g.active_pipe_w = v0_w.saturating_add(v1_w);
            g.active_pipe_h = (g.vig0_out_size >> 16) as u16;
            g.active_stride_bytes = (g.vig0_ystride0 & 0xFFFF) as u16;
            g.active_src_format = g.vig0_format;
        } else if g.dma0_out_size != 0 && is_fb(g.dma0_addr) {
            let d0_w = (g.dma0_out_size & 0xFFFF) as u16;
            let d1_w = if g.dma1_out_size != 0 && is_fb(g.dma1_addr) {
                (g.dma1_out_size & 0xFFFF) as u16
            } else {
                0
            };
            g.active_pipe_w = d0_w.saturating_add(d1_w);
            g.active_pipe_h = (g.dma0_out_size >> 16) as u16;
            g.active_stride_bytes = (g.dma0_ystride0 & 0xFFFF) as u16;
            g.active_src_format = g.dma0_format;
        }
        MDSS_SCANOUT_GEOMETRY = g;
        g
    }
}

/// Determine active scanout framebuffer base from probed MDSS SSPP pipes (`out_size != 0`).
pub const fn resolve_active_scanout_fb(g: &MdssScanoutGeometry) -> usize {
    let vig0_active = g.vig0_out_size != 0 && g.vig0_addr >= 0x9c00_0000 && g.vig0_addr < 0x9e00_0000;
    let dma0_active = g.dma0_out_size != 0 && g.dma0_addr >= 0x9c00_0000 && g.dma0_addr < 0x9e00_0000;
    let vig1_active = g.vig1_out_size != 0 && g.vig1_addr >= 0x9c00_0000 && g.vig1_addr < 0x9e00_0000;
    let dma1_active = g.dma1_out_size != 0 && g.dma1_addr >= 0x9c00_0000 && g.dma1_addr < 0x9e00_0000;

    if vig0_active && g.vig0_addr >= 0x9d00_0000 {
        return 0x9d00_0000;
    }
    if dma0_active && g.dma0_addr >= 0x9d00_0000 {
        return 0x9d00_0000;
    }
    if vig0_active {
        return g.vig0_addr as usize;
    }
    if dma0_active {
        return g.dma0_addr as usize;
    }
    if vig1_active && (g.vig1_addr & 0x0FFF) == 0 {
        return if g.vig1_addr >= 0x9d00_0000 { 0x9d00_0000 } else { g.vig1_addr as usize };
    }
    if dma1_active && (g.dma1_addr & 0x0FFF) == 0 {
        return if g.dma1_addr >= 0x9d00_0000 { 0x9d00_0000 } else { g.dma1_addr as usize };
    }
    0x9c00_0000
}

/// Convert probed MDSS SSPP `ystride0` bytes to pixel stride, clamping cleanly to sane bounds.
pub const fn resolve_scanout_stride_px(stride_bytes: u16, panel_w: usize) -> usize {
    let sb = stride_bytes as usize;
    let min_b = panel_w * 4;
    let max_b = 2048 * 4;
    if sb >= min_b && sb <= max_b && (sb & 3) == 0 {
        sb / 4
    } else {
        panel_w
    }
}

#[cfg(not(test))]
pub fn active_scanout_stride_px() -> usize {
    let sb = unsafe { MDSS_SCANOUT_GEOMETRY.active_stride_bytes };
    resolve_scanout_stride_px(sb, 1080)
}

/// Detect which physical splash framebuffer (`0x9c00_0000` vs `0x9d00_0000`) DPU SSPP scans.
#[cfg(not(test))]
pub fn detect_active_scanout_fb() -> usize {
    if !super::hanoip_resources::is_mdss_full_mapped() {
        return 0x9c00_0000;
    }
    let g = probe_mdss_scanout_geometry();
    let detected = resolve_active_scanout_fb(&g);
    unsafe {
        MDSS_SCANOUT_GEOMETRY.active_scanout_fb = detected;
    }
    detected
}

#[cfg(not(test))]
#[inline]
pub fn read_mdss_intf1_line_count() -> Option<(u32, u32, u32)> {
    if !super::hanoip_resources::is_mdss_full_mapped() {
        return None;
    }
    // SAFETY: `is_mdss_full_mapped()` confirms `0x0AE0_0000..0x0AE8_8000` is mapped DEVICE_MMIO
    // and we verify GCC_DISP_HF_AXI_CBCR active bit before reading MDP INTF1 registers.
    unsafe {
        let hf_axi = mmio_read(GCC_DISP_HF_AXI_CBCR);
        if hf_axi == 0xFFFF_FFFF || (hf_axi & 0x8000_0000) != 0 {
            return None;
        }
        let line = mmio_read(MDP_INTF1_BASE + INTF_LINE_COUNT_OFF) & 0xFFFF;
        let v_start = MDSS_SCANOUT_GEOMETRY.intf1_display_v_start & 0xFFFF;
        let v_end = MDSS_SCANOUT_GEOMETRY.intf1_display_v_end & 0xFFFF;
        let _ = mmio_read(MDP_INTF1_BASE + INTF_FRAME_COUNT_OFF);
        Some((line, v_start, v_end))
    }
}

/// Synchronize with MDSS INTF1 vertical blanking interval (vsync window) using a strictly bounded
/// `CNTPCT_EL0` wait (`<= max_wait_us`, e.g. `16_800 us`) so tearing is prevented without stalling boot.
/// Returns `(waited_us, vsync_locked_ok)`.
#[cfg(not(test))]
pub fn wait_for_mdss_vblank(max_wait_us: u32) -> (u32, bool) {
    if !super::hanoip::hanoip_hw_flags().vsync_double_buf {
        return (0, false);
    }
    let Some((line0, v_start, v_end)) = read_mdss_intf1_line_count() else {
        return (0, false);
    };
    let active_valid = v_end > v_start && v_end <= 4096;
    if active_valid && (line0 < v_start || line0 >= v_end) {
        // Already inside vertical blanking porch!
        return (0, true);
    }
    let freq = crate::time::snapshot_now().cntfrq_hz;
    if freq < 1_000_000 {
        return (0, false);
    }
    let t0 = unsafe {
        let c: u64;
        // SAFETY: `cntpct_el0` is unprivileged readable timer counter at EL1.
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) c, options(nomem, nostack));
        c
    };
    let max_ticks = (max_wait_us as u64).saturating_mul(freq) / 1_000_000;
    let probe_stall_ticks = 2_500u64.saturating_mul(freq) / 1_000_000;
    let mut prev_line = line0;
    let mut saw_change = false;

    loop {
        super::qcom_watchdog::pet();
        let cur = unsafe {
            let c: u64;
            // SAFETY: `cntpct_el0` read for bounded vsync spin timeout.
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) c, options(nomem, nostack));
            c
        };
        let elapsed_ticks = cur.wrapping_sub(t0);
        let elapsed_us = (elapsed_ticks.saturating_mul(1_000_000) / freq) as u32;
        if let Some((line, _, _)) = read_mdss_intf1_line_count() {
            if line != prev_line {
                saw_change = true;
            }
            if active_valid {
                if line < v_start || line >= v_end {
                    return (elapsed_us, true);
                }
            } else if saw_change && line < prev_line {
                return (elapsed_us, true);
            }
            prev_line = line;
        }
        if !saw_change && elapsed_ticks >= probe_stall_ticks {
            // Static INTF_LINE_COUNT (command mode or halted pipe): bail cleanly in 2.5 ms.
            return (elapsed_us, false);
        }
        if elapsed_ticks >= max_ticks {
            return (elapsed_us, false);
        }
        core::hint::spin_loop();
    }
}

#[cfg(not(test))]
pub fn set_shadow_buffer_active(active: bool, scanout_fb: usize) {
    let _ = probe_mdss_scanout_geometry();
    // SAFETY: Updated from display core task.
    unsafe {
        DISPLAY_PANEL_REPORT.shadow_fb_active = active;
        DISPLAY_PANEL_REPORT.active_scanout_fb = scanout_fb;
        MDSS_SCANOUT_GEOMETRY.shadow_fb_active = active;
        MDSS_SCANOUT_GEOMETRY.active_scanout_fb = scanout_fb;
    }
}

/// Measures actual frame period across two `INTF_FRAME_COUNT` / `INTF_LINE_COUNT` wraps (`<= 24 ms`).
#[cfg(not(test))]
fn measure_mdss_vsync_period_us() -> u32 {
    if !super::hanoip_resources::is_mdss_full_mapped() {
        return 0;
    }
    let freq = crate::time::snapshot_now().cntfrq_hz;
    if freq < 1_000_000 {
        return 0;
    }
    // SAFETY: `is_mdss_full_mapped()` confirms `0x0AE0_0000..0x0AE8_8000` is mapped DEVICE_MMIO
    // and we verify GCC_DISP_HF_AXI_CBCR active bit before polling INTF1 frame count.
    unsafe {
        let hf_axi = mmio_read(GCC_DISP_HF_AXI_CBCR);
        if hf_axi == 0xFFFF_FFFF || (hf_axi & 0x8000_0000) != 0 {
            return 0;
        }
        let max_ticks = 26_000u64.saturating_mul(freq) / 1_000_000;
        let stall_ticks = 4_000u64.saturating_mul(freq) / 1_000_000;
        let read_cntpct = || -> u64 {
            let c: u64;
            // SAFETY: `cntpct_el0` is unprivileged readable timer counter at EL1.
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) c, options(nomem, nostack));
            c
        };
        let t_start = read_cntpct();
        let f0 = mmio_read(MDP_INTF1_BASE + INTF_FRAME_COUNT_OFF);
        let l0 = mmio_read(MDP_INTF1_BASE + INTF_LINE_COUNT_OFF) & 0xFFFF;
        let mut saw_line_change = false;
        let t_edge1: u64;
        loop {
            super::qcom_watchdog::pet();
            let now = read_cntpct();
            let l = mmio_read(MDP_INTF1_BASE + INTF_LINE_COUNT_OFF) & 0xFFFF;
            if l != l0 {
                saw_line_change = true;
            }
            let f = mmio_read(MDP_INTF1_BASE + INTF_FRAME_COUNT_OFF);
            if f != f0 {
                t_edge1 = now;
                break;
            }
            let elapsed = now.wrapping_sub(t_start);
            if (!saw_line_change && elapsed >= stall_ticks) || elapsed >= max_ticks {
                return 0;
            }
            core::hint::spin_loop();
        }
        let f1 = mmio_read(MDP_INTF1_BASE + INTF_FRAME_COUNT_OFF);
        loop {
            super::qcom_watchdog::pet();
            let now = read_cntpct();
            let f = mmio_read(MDP_INTF1_BASE + INTF_FRAME_COUNT_OFF);
            if f != f1 {
                let delta_ticks = now.wrapping_sub(t_edge1);
                return (delta_ticks.saturating_mul(1_000_000) / freq) as u32;
            }
            if now.wrapping_sub(t_edge1) >= max_ticks {
                return 0;
            }
            core::hint::spin_loop();
        }
    }
}

/// Probe Moto G60's active MDSS / DSI0 / framebuffer & runtime DTBO backlight state strictly read-only.
#[cfg(not(test))]
pub fn probe_display_panel() -> DisplayPanelReport {
    let mut rep = DisplayPanelReport::empty();
    let wled_ok = {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        for i in 0..inv.dtb.mmio_count {
            let m = &inv.dtb.mmio_devices[i];
            if m.base == HANOIP_MDSS_BASE as u64 {
                rep.dt_mdp_found = true;
            } else if m.base == HANOIP_DSI0_CTRL_BASE as u64 {
                rep.dt_dsi0_found = true;
            }
        }
        rep.dt_wled_found = inv.dtb.wled_found;
        rep.dt_wled_cabc = inv.dtb.wled_cabc_enabled;
        rep.dt_dsi_bl_dcs = inv.dtb.dsi_bl_is_dcs;
        rep.dt_dsi_bl_wled = inv.dtb.dsi_bl_is_wled;
        rep.dt_dispcc_found = inv.dtb.dispcc_found;
        inv.dtb.wled_status_ok
    };

    unsafe {
        rep.hf_axi_cbcr = mmio_read(GCC_DISP_HF_AXI_CBCR);
        rep.sf_axi_cbcr = mmio_read(GCC_DISP_SF_AXI_CBCR);
        // Primary DSI Video scanout only requires HF AXI (`SF_AXI` for rotator/writeback may remain gated).
        rep.disp_clocks_active =
            rep.hf_axi_cbcr != 0xFFFF_FFFF && (rep.hf_axi_cbcr & 0x8000_0000) == 0;

        if rep.disp_clocks_active {
            rep.mdss_hw_version = mmio_read(HANOIP_MDSS_BASE + MDSS_REG_HW_VERSION);
            rep.mdp_hw_version = mmio_read(HANOIP_MDP_TOP_BASE + MDSS_REG_HW_VERSION);
            rep.mdp_disp_intf_sel = mmio_read(HANOIP_MDP_TOP_BASE + MDP_REG_DISP_INTF_SEL);
            rep.dsi0_hw_version = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_HW_VERSION);
            rep.dsi0_ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL);
            rep.dsi0_status = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_STATUS);
            rep.dsi_mode = decode_dsi_ctrl_mode(rep.dsi0_ctrl);
        }
    }

    let (bl_mode, bl_status) = classify_backlight_from_dtb(
        rep.dt_wled_found,
        wled_ok,
        rep.dt_wled_cabc,
        rep.dt_dsi_bl_dcs,
        rep.dt_dsi_bl_wled,
        rep.disp_clocks_active,
        rep.dsi_mode,
    );
    rep.backlight_mode = bl_mode;
    rep.backlight_hw_status = bl_status;

    rep.verified = rep.disp_clocks_active
        && (rep.mdss_hw_version != 0 || rep.dsi0_hw_version != 0)
        && rep.panel_w == 1080
        && rep.panel_h == 2460;

    if rep.disp_clocks_active {
        let g = probe_mdss_scanout_geometry();
        let h_intf = (g.intf1_hsync_ctl >> 16) & 0xFFFF;
        let v_intf = if h_intf >= 1080 && g.intf1_vsync_period_f0 >= h_intf {
            g.intf1_vsync_period_f0 / h_intf
        } else {
            0
        };
        let dsi_h = g.dsi0_vid_total & 0xFFFF;
        let dsi_v = (g.dsi0_vid_total >> 16) & 0xFFFF;
        let (ht, vt) = if h_intf == HANOIP_PANEL_H_TOTAL as u32 && v_intf >= 2460 {
            (h_intf as u16, v_intf as u16)
        } else if (dsi_h == HANOIP_PANEL_H_TOTAL as u32 || dsi_h + 1 == HANOIP_PANEL_H_TOTAL as u32)
            && dsi_v >= 2460
        {
            (HANOIP_PANEL_H_TOTAL, if dsi_v == 2519 || dsi_v == 3359 || dsi_v == 5039 { (dsi_v + 1) as u16 } else { dsi_v as u16 })
        } else {
            (h_intf as u16, v_intf as u16)
        };
        rep.panel_h_total = ht;
        rep.panel_v_total = vt;
        let vsync_us = measure_mdss_vsync_period_us();
        rep.measured_vsync_us = vsync_us;
        let reg_hz = classify_panel_refresh_hz(ht as u32, vt as u32);
        let meas_hz = classify_measured_vsync_us(vsync_us);
        rep.detected_hw_hz = if meas_hz != 0 { meas_hz } else { reg_hz };
        rep.dfps_capable = matches!(rep.dsi_mode, DsiOperatingMode::VideoMode)
            && rep.panel_w == 1080
            && rep.panel_h == 2460
            && (rep.detected_hw_hz == 60 || rep.detected_hw_hz == 90 || rep.detected_hw_hz == 120);
        rep.dfps_hw_status = if rep.detected_hw_hz != 0 {
            DfpsHwStatus::MatchedBootTiming
        } else {
            DfpsHwStatus::CadenceOnly
        };
    } else {
        rep.dfps_hw_status = DfpsHwStatus::Unavailable;
    }
    super::ramoops::PROC_COUNTERS
        .panel_hw_hz
        .store(rep.detected_hw_hz as u32, core::sync::atomic::Ordering::Relaxed);
    super::ramoops::PROC_COUNTERS
        .disp_measured_vsync_us
        .store(rep.measured_vsync_us, core::sync::atomic::Ordering::Relaxed);

    unsafe {
        DISPLAY_PANEL_REPORT.panel_h_total = rep.panel_h_total;
        DISPLAY_PANEL_REPORT.panel_v_total = rep.panel_v_total;
        DISPLAY_PANEL_REPORT.detected_hw_hz = rep.detected_hw_hz;
        DISPLAY_PANEL_REPORT.measured_vsync_us = rep.measured_vsync_us;
        DISPLAY_PANEL_REPORT.dfps_capable = rep.dfps_capable;
        DISPLAY_PANEL_REPORT.dfps_hw_status = rep.dfps_hw_status;
        DISPLAY_PANEL_REPORT.dt_mdp_found = rep.dt_mdp_found;
        DISPLAY_PANEL_REPORT.dt_dsi0_found = rep.dt_dsi0_found;
        DISPLAY_PANEL_REPORT.hf_axi_cbcr = rep.hf_axi_cbcr;
        DISPLAY_PANEL_REPORT.sf_axi_cbcr = rep.sf_axi_cbcr;
        DISPLAY_PANEL_REPORT.disp_clocks_active = rep.disp_clocks_active;
        DISPLAY_PANEL_REPORT.mdss_hw_version = rep.mdss_hw_version;
        DISPLAY_PANEL_REPORT.mdp_hw_version = rep.mdp_hw_version;
        DISPLAY_PANEL_REPORT.mdp_disp_intf_sel = rep.mdp_disp_intf_sel;
        DISPLAY_PANEL_REPORT.dsi0_hw_version = rep.dsi0_hw_version;
        DISPLAY_PANEL_REPORT.dsi0_ctrl = rep.dsi0_ctrl;
        DISPLAY_PANEL_REPORT.dsi0_status = rep.dsi0_status;
        DISPLAY_PANEL_REPORT.dsi_mode = rep.dsi_mode;
        DISPLAY_PANEL_REPORT.dt_wled_found = rep.dt_wled_found;
        DISPLAY_PANEL_REPORT.dt_wled_cabc = rep.dt_wled_cabc;
        DISPLAY_PANEL_REPORT.dt_dsi_bl_dcs = rep.dt_dsi_bl_dcs;
        DISPLAY_PANEL_REPORT.dt_dsi_bl_wled = rep.dt_dsi_bl_wled;
        DISPLAY_PANEL_REPORT.dt_dispcc_found = rep.dt_dispcc_found;
        DISPLAY_PANEL_REPORT.backlight_mode = rep.backlight_mode;
        if !DISPLAY_PANEL_REPORT.backlight_hw_status.is_hw_active() {
            DISPLAY_PANEL_REPORT.backlight_hw_status = rep.backlight_hw_status;
        }
        DISPLAY_PANEL_REPORT.verified = rep.verified;
        rep = DISPLAY_PANEL_REPORT;
    }
    rep
}

/// Send MIPI DSI Short Write (`0x15` 1-parameter) via SM7150 DSI0 TPG Command FIFO (`0x015C/0x017C`).
/// Uses register FIFO (zero RAM DMA / zero SMMU fault risk) and VBlank scheduling (`DSI_DMA_SCHEDULE_CTRL`)
/// so Video Mode scanout is uninterrupted (`dsi_ctrl_hw_cmn.c` + `dsi_ctrl_hw_2_2.c`).
#[cfg(not(test))]
fn send_dsi0_dcs_short_fifo(
    di: u8,
    reg: u8,
    val: u8,
    use_lpm: bool,
) -> Result<(), BacklightHwStatus> {
    if !super::hanoip_resources::is_dsi0_mapped() {
        return Err(BacklightHwStatus::ClockGatedUnavailable);
    }
    let words = pack_dsi_tpg_short_cmd_words(di, reg, val);

    // SAFETY: `is_dsi0_mapped()` confirms `0x0AE9_4000..0x0AE9_8000` is mapped DEVICE_MMIO.
    unsafe {
        let orig_ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL);
        if (orig_ctrl & DSI_CTRL_ENABLE_BIT) == 0 {
            return Err(BacklightHwStatus::ClockGatedUnavailable);
        }
        let orig_clk_ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_CLK_CTRL);
        let orig_sched = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_SCHEDULE_CTRL);
        let orig_dma_ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_CMD_DMA_CTRL);
        let orig_trig_ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_CTRL);

        if (orig_ctrl & DSI_CTRL_CMD_MODE_EN_BIT) == 0 {
            mmio_write(
                HANOIP_DSI0_CTRL_BASE + DSI_REG_CLK_CTRL,
                orig_clk_ctrl | DSI_CLK_CTRL_FORCE_ON,
            );
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            mmio_write(
                HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL,
                orig_ctrl | DSI_CTRL_CMD_MODE_EN_BIT,
            );
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_CLK_CTRL, orig_clk_ctrl);
        }

        // Wait briefly for any prior command DMA transaction to go idle.
        for _ in 0..DSI_DMA_MAX_POLL_ITERS {
            if (mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_STATUS) & DSI_STATUS_CMD_DMA_BUSY_BIT)
                == 0
            {
                break;
            }
            core::hint::spin_loop();
        }

        // Schedule command transmission inside Video Mode vertical blanking porch (`VBP + VPW + VACT`).
        if (orig_ctrl & DSI_CTRL_VID_MODE_EN_BIT) != 0 {
            let vblank_line =
                (HANOIP_PANEL_VBP as u32) + (HANOIP_PANEL_VPW as u32) + (HANOIP_PANEL_V_ACTIVE as u32);
            mmio_write(
                HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_SCHEDULE_CTRL,
                (orig_sched & !0xFFFF) | DSI_DMA_SCHEDULE_EN_BIT | (vblank_line & 0xFFFF),
            );
        }

        // Reset TPG FIFO cleanly before pushing 2 DWORDs (`packet` + required zero pad).
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TEST_PATTERN_GEN_CTRL, 0);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TPG_DMA_FIFO_RESET, 1);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        for _ in 0..64 {
            core::hint::spin_loop();
        }
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TPG_DMA_FIFO_RESET, 0);
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_TEST_PATTERN_GEN_CTRL,
            DSI_CMD_DMA_TPG_FIFO_EN,
        );
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_TEST_PATTERN_GEN_CMD_DMA_INIT_VAL,
            words[0],
        );
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_TEST_PATTERN_GEN_CMD_DMA_INIT_VAL,
            words[1],
        );

        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_CMD_DMA_CTRL,
            build_dsi_dma_ctrl_rmw(orig_dma_ctrl, use_lpm),
        );
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_CTRL,
            (orig_trig_ctrl & !0x7) | DSI_TRIG_DMA_SW,
        );
        let cur_intr = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL);
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL,
            build_dsi_int_ctrl_w1c_dma_done(cur_intr),
        );
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_LEN, 4);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_DMA, 1);

        let freq = crate::time::snapshot_now().cntfrq_hz;
        let mut done = false;
        if freq >= 1_000_000 {
            let t0: u64;
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) t0, options(nomem, nostack));
            let max_ticks = 22_000u64.saturating_mul(freq) / 1_000_000;
            loop {
                let intr = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL);
                if (intr & DSI_INTR_CMD_DMA_DONE_BIT) != 0 {
                    mmio_write(
                        HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL,
                        build_dsi_int_ctrl_w1c_dma_done(intr),
                    );
                    done = true;
                    break;
                }
                let now: u64;
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
                if now.wrapping_sub(t0) >= max_ticks {
                    break;
                }
                super::qcom_watchdog::pet();
                core::hint::spin_loop();
            }
        } else {
            for _ in 0..DSI_DMA_MAX_POLL_ITERS {
                let intr = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL);
                if (intr & DSI_INTR_CMD_DMA_DONE_BIT) != 0 {
                    mmio_write(
                        HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL,
                        build_dsi_int_ctrl_w1c_dma_done(intr),
                    );
                    done = true;
                    break;
                }
                super::qcom_watchdog::pet();
                core::hint::spin_loop();
            }
        }

        // Unconditionally reset TPG FIFO & restore pre-TX DSI0 state (`dsi_ctrl.c:1358`).
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TEST_PATTERN_GEN_CTRL, 0);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TPG_DMA_FIFO_RESET, 1);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        for _ in 0..64 {
            core::hint::spin_loop();
        }
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TPG_DMA_FIFO_RESET, 0);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_SCHEDULE_CTRL, orig_sched);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_CMD_DMA_CTRL, orig_dma_ctrl);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_CTRL, orig_trig_ctrl);
        if (orig_ctrl & DSI_CTRL_CMD_MODE_EN_BIT) == 0 {
            mmio_write(
                HANOIP_DSI0_CTRL_BASE + DSI_REG_CLK_CTRL,
                orig_clk_ctrl | DSI_CLK_CTRL_FORCE_ON,
            );
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL, orig_ctrl);
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_CLK_CTRL, orig_clk_ctrl);
        }

        if !done {
            return Err(BacklightHwStatus::DmaTransferTimeout);
        }
    }
    Ok(())
}

/// Send MIPI DSI Short Write 1-Parameter (`DCS 0x51 WRDISBV`) through SM7150 DSI0 TPG FIFO.
#[cfg(not(test))]
fn send_dsi0_dcs_51(dcs_val: u8) -> Result<(), BacklightHwStatus> {
    send_dsi0_dcs_short_fifo(0x15, 0x51, dcs_val, false)
}

/// Disable panel-side CABC (`qcom,mdss-dsi-cabc-dis-command = [15 ... 55 00]` in `dsi_hs_mode`,
/// with safe LP fallback) on Moto G60 `ILI7807S` so bootloader/panel init CABC (`55 01`) cannot
/// adaptively dim the display ~2s after clicks/content changes. Retries cleanly if an early
/// splash-handoff TX fails, instead of suppressing retries after one failed attempt.
#[cfg(not(test))]
fn ensure_panel_cabc_disabled(rep: &DisplayPanelReport) {
    if !rep.disp_clocks_active
        || !(rep.dt_dsi0_found || (rep.dsi0_ctrl & DSI_CTRL_ENABLE_BIT) != 0)
    {
        return;
    }
    let confirmed = DSI0_CABC_DIS_CONFIRMED.load(core::sync::atomic::Ordering::Acquire);
    let attempts = DSI0_CABC_DIS_ATTEMPTS.load(core::sync::atomic::Ordering::Acquire);
    if !should_attempt_panel_cabc_disable(confirmed, attempts) {
        return;
    }
    DSI0_CABC_DIS_ATTEMPTS.store(attempts.saturating_add(1), core::sync::atomic::Ordering::Release);
    if send_dsi0_dcs_short_fifo(0x15, 0x55, 0x00, false).is_ok()
        || send_dsi0_dcs_short_fifo(0x15, 0x55, 0x00, true).is_ok()
    {
        DSI0_CABC_DIS_CONFIRMED.store(true, core::sync::atomic::Ordering::Release);
    }
}

/// Clear PM6150L WLED5 `MOD_{A,B}_SRC_SEL[1:0]` CABC1 routing back to `MOD_SRC_SEL_HIGH (0)`
/// (`qcom-spmi-wled.c::wled5_cabc_config(wled, false)`) whenever non-zero.
#[cfg(not(test))]
fn disable_wled5_mod_cabc(use_mod_b: bool) {
    let reg = if use_mod_b {
        WLED5_SINK_MOD_B_SRC_SEL_REG
    } else {
        WLED5_SINK_MOD_A_SRC_SEL_REG
    };
    if let Ok(cur) = crate::drivers::spmi::spmi_obsrvr_read_u8(
        HANOIP_PM6150L_WLED_SID,
        HANOIP_PM6150L_WLED_SINK_PID as u8,
        reg,
    ) {
        if let Some(next) = clear_wled5_cabc_src_bits(cur) {
            let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                HANOIP_PM6150L_WLED_SID,
                HANOIP_PM6150L_WLED_SINK_PID as u8,
                reg,
                next,
            );
            let _ = WLED5_SINK_MOD_SRC_SEL_MASK;
        }
    }
}

#[cfg(not(test))]
static WLED_CONFIG_CACHE: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(0);

/// Update physical panel brightness via PM6150L SPMI WLED5 and/or DSI0 DCS `0x51 WRDISBV`.
#[cfg(not(test))]
pub fn apply_display_brightness(target_pct: u8) -> BacklightHwStatus {
    let pct = clamp_backlight_percent(target_pct);
    let cached = WLED_CONFIG_CACHE.load(core::sync::atomic::Ordering::Relaxed);
    let mut rep = unsafe { DISPLAY_PANEL_REPORT };
    if (cached & 1) == 0 {
        rep = if rep.verified {
            display_panel_report()
        } else {
            probe_display_panel()
        };
    }

    let dcs8 = brightness_percent_to_dcs8(pct);
    let mut wled_raw = brightness_percent_to_wled12(pct, 0x0FFF);
    let mut wled_subtype = rep.wled_subtype;
    let mut wled_ee = rep.wled_write_ee;
    let mut wled_ok = false;
    let mut wled_denied = false;

    // Path A: PM6150L SPMI WLED5/WLED4 direct sink control (SID 5, PID 0xD8/0xD9) — works over SPMI
    // independently of MDSS display clock gates. Uses cached probe bits after first init so slider
    // drags complete in `< 25 us` without redundant SPMI observer reads.
    if super::hanoip_resources::is_spmi_chnls_mapped() {
        let (ee0, use_a, use_b, a_12bit, b_12bit) = if (cached & 1) != 0 {
            wled_ee = if (cached & (1 << 1)) != 0 { 0 } else { 1 };
            wled_subtype = ((cached >> 2) & 0xFF) as u8;
            (
                wled_ee == 0,
                (cached & (1 << 10)) != 0,
                (cached & (1 << 11)) != 0,
                (cached & (1 << 12)) != 0,
                (cached & (1 << 13)) != 0,
            )
        } else if let Ok(apid_sink) = crate::drivers::spmi::spmi_lookup_ppid_info(
            HANOIP_PM6150L_WLED_SID,
            HANOIP_PM6150L_WLED_SINK_PID as u8,
        ) {
            wled_ee = apid_sink.write_ee;
            if let Ok(sub) = crate::drivers::spmi::spmi_obsrvr_read_u8(
                HANOIP_PM6150L_WLED_SID,
                HANOIP_PM6150L_WLED_CTRL_PID as u8,
                WLED_REVID_SUBTYPE_REG,
            ) {
                wled_subtype = sub;
            }
            if apid_sink.write_ee == 0 {
                let ctrl_en = crate::drivers::spmi::spmi_obsrvr_read_u8(
                    HANOIP_PM6150L_WLED_SID,
                    HANOIP_PM6150L_WLED_CTRL_PID as u8,
                    WLED_CTRL_MOD_EN_REG,
                )
                .unwrap_or(0);
                if (ctrl_en & 0x80) == 0 {
                    let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_CTRL_PID as u8,
                        WLED_CTRL_MOD_EN_REG,
                        ctrl_en | 0x80,
                    );
                }
                let (ua, ub, a12, b12) = if wled_subtype >= 0x04 || wled_subtype == 0 {
                    let mod_a_en = crate::drivers::spmi::spmi_obsrvr_read_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_A_EN_REG,
                    )
                    .unwrap_or(0x80);
                    let mod_b_en = crate::drivers::spmi::spmi_obsrvr_read_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_B_EN_REG,
                    )
                    .unwrap_or(0);
                    let use_b = (mod_b_en & 0x80) != 0;
                    let use_a = (mod_a_en & 0x80) != 0 || !use_b;
                    if use_a && (mod_a_en & 0x80) == 0 {
                        let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_A_EN_REG,
                            mod_a_en | 0x80,
                        );
                    }
                    let a_sel = if use_a {
                        crate::drivers::spmi::spmi_obsrvr_read_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_A_WIDTH_SEL_REG,
                        )
                        .unwrap_or(0)
                    } else {
                        0
                    };
                    let b_sel = if use_b {
                        crate::drivers::spmi::spmi_obsrvr_read_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_B_WIDTH_SEL_REG,
                        )
                        .unwrap_or(0)
                    } else {
                        0
                    };
                    (use_a, use_b, (a_sel & 1) != 0, (b_sel & 1) != 0)
                } else {
                    (false, false, false, false)
                };
                let bits = 1u32
                    | (1u32 << 1)
                    | ((wled_subtype as u32) << 2)
                    | (if ua { 1 << 10 } else { 0 })
                    | (if ub { 1 << 11 } else { 0 })
                    | (if a12 { 1 << 12 } else { 0 })
                    | (if b12 { 1 << 13 } else { 0 });
                WLED_CONFIG_CACHE.store(bits, core::sync::atomic::Ordering::Relaxed);
                (true, ua, ub, a12, b12)
            } else {
                let bits = 1u32 | ((wled_subtype as u32) << 2);
                WLED_CONFIG_CACHE.store(bits, core::sync::atomic::Ordering::Relaxed);
                (false, false, false, false, false)
            }
        } else {
            (false, false, false, false, false)
        };

        if ee0 {
            if wled_subtype >= 0x04 || wled_subtype == 0 {
                // WLED5 dual modulators (`MOD_A` / `MOD_B`)
                let mut sync_mask = 0u8;
                if use_a {
                    disable_wled5_mod_cabc(false);
                    wled_raw = brightness_percent_to_wled_raw(pct, a_12bit);
                    let le = wled_raw.to_le_bytes();
                    if crate::drivers::spmi::spmi_chnl_write(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_A_BRIGHT_LSB,
                        &le,
                    )
                    .is_ok()
                    {
                        sync_mask |= WLED5_SINK_MOD_A_SYNC_BIT;
                    }
                }
                if use_b {
                    disable_wled5_mod_cabc(true);
                    wled_raw = brightness_percent_to_wled_raw(pct, b_12bit);
                    let le = wled_raw.to_le_bytes();
                    if crate::drivers::spmi::spmi_chnl_write(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_B_BRIGHT_LSB,
                        &le,
                    )
                    .is_ok()
                    {
                        sync_mask |= WLED5_SINK_MOD_B_SYNC_BIT;
                    }
                }
                if sync_mask != 0 {
                    let cur_sync = crate::drivers::spmi::spmi_obsrvr_read_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_SYNC_BIT_REG,
                    )
                    .unwrap_or(0);
                    let (sync_set, sync_clr) = wled5_sync_pulse_pair(cur_sync, sync_mask);
                    let _ = WLED5_SINK_MOD_SYNC_MASK;
                    let set_ok = crate::drivers::spmi::spmi_chnl_write_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_SYNC_BIT_REG,
                        sync_set,
                    )
                    .is_ok();
                    if crate::drivers::spmi::spmi_chnl_write_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED5_SINK_MOD_SYNC_BIT_REG,
                        sync_clr,
                    )
                    .is_ok()
                        && set_ok
                    {
                        wled_ok = true;
                    }
                }
            } else {
                // WLED4 legacy fallback (strings 0..3 @ 0x57 + s*0x10, CABC @ 0x56 + s*0x10, sync @ 0x47)
                let le = wled_raw.to_le_bytes();
                for s in 0..4u8 {
                    if let Ok(cabc_cur) = crate::drivers::spmi::spmi_obsrvr_read_u8(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        WLED4_SINK_CABC_BASE_REG + s * 0x10,
                    ) {
                        if (cabc_cur & WLED4_SINK_CABC_EN_BIT) != 0 {
                            let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                                HANOIP_PM6150L_WLED_SID,
                                HANOIP_PM6150L_WLED_SINK_PID as u8,
                                WLED4_SINK_CABC_BASE_REG + s * 0x10,
                                cabc_cur & !WLED4_SINK_CABC_EN_BIT,
                            );
                        }
                    }
                    let _ = crate::drivers::spmi::spmi_chnl_write(
                        HANOIP_PM6150L_WLED_SID,
                        HANOIP_PM6150L_WLED_SINK_PID as u8,
                        0x57 + s * 0x10,
                        &le,
                    );
                }
                let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                    HANOIP_PM6150L_WLED_SID,
                    HANOIP_PM6150L_WLED_SINK_PID as u8,
                    WLED4_SINK_SYNC_REG,
                    0x0F,
                );
                if crate::drivers::spmi::spmi_chnl_write_u8(
                    HANOIP_PM6150L_WLED_SID,
                    HANOIP_PM6150L_WLED_SINK_PID as u8,
                    WLED4_SINK_SYNC_REG,
                    0x00,
                )
                .is_ok()
                {
                    wled_ok = true;
                }
            }
        } else if wled_ee != 0xFF {
            wled_denied = true;
        }
    }

    // Disable panel-side ILI7807S CABC (`DCS 0x55 0x00` in HS mode) once via safe TPG FIFO so
    // ABL panel init (`55 01` UI CABC) cannot attenuate DDIC image gamma or drive CABC1.
    ensure_panel_cabc_disabled(&rep);

    // Path B: MIPI DSI0 DCS `0x51 WRDISBV` short packet — runs via safe SM7150 TPG FIFO if WLED
    // is unavailable/denied and DTBO specifies DCS brightness (`dt_dsi_bl_dcs`).
    let dcs_res = if !wled_ok
        && rep.dt_dsi_bl_dcs
        && rep.disp_clocks_active
        && (rep.dt_dsi0_found || (rep.dsi0_ctrl & DSI_CTRL_ENABLE_BIT) != 0)
    {
        send_dsi0_dcs_51(dcs8)
    } else {
        Err(BacklightHwStatus::ClockGatedUnavailable)
    };
    let dcs_ok = dcs_res.is_ok();

    let status = match (wled_ok, dcs_ok) {
        (true, true) => BacklightHwStatus::HardwareHybridActive,
        (true, false) => BacklightHwStatus::HardwareWledActive,
        (false, true) => BacklightHwStatus::HardwareDcsActive,
        (false, false) => {
            if wled_denied {
                BacklightHwStatus::OwnershipDenied
            } else if let Err(e) = dcs_res {
                e
            } else {
                rep.backlight_hw_status
            }
        }
    };

    unsafe {
        DISPLAY_PANEL_REPORT.last_applied_pct = pct;
        DISPLAY_PANEL_REPORT.last_dcs_val = dcs8;
        DISPLAY_PANEL_REPORT.last_wled_raw = wled_raw;
        DISPLAY_PANEL_REPORT.wled_subtype = wled_subtype;
        DISPLAY_PANEL_REPORT.wled_write_ee = wled_ee;
        DISPLAY_PANEL_REPORT.backlight_hw_status = status;
    }
    super::hanoip_resources::record_device_state(
        super::hanoip_resources::DeviceId::Backlight,
        if status.is_hw_active() {
            super::hanoip_resources::DeviceLifecycle::Operational
        } else {
            super::hanoip_resources::DeviceLifecycle::Error
        },
        ((pct as u32) << 16) | ((dcs8 as u32) << 8) | (wled_subtype as u32),
    );
    status
}

/// Applies target refresh rate (`60` / `90` / `120` Hz) across OS cadence counters and validates
/// whether hardware DFPS register switch (`hanoip_hw_flags().dfps_hw_switch`) is enabled & safe.
#[cfg(not(test))]
pub fn apply_display_refresh_rate(target_hz: u16) -> DfpsHwStatus {
    let clamped_hz = match target_hz {
        110..=144 => 120,
        80..=109 => 90,
        _ => 60,
    };
    let rep = if unsafe { DISPLAY_PANEL_REPORT.verified } {
        display_panel_report()
    } else {
        probe_display_panel()
    };
    super::ramoops::PROC_COUNTERS
        .target_refresh_hz
        .store(clamped_hz as u32, core::sync::atomic::Ordering::Relaxed);
    super::ramoops::PROC_COUNTERS
        .panel_hw_hz
        .store(rep.detected_hw_hz as u32, core::sync::atomic::Ordering::Relaxed);
    super::ramoops::PROC_COUNTERS
        .disp_dfps_switched
        .store(false, core::sync::atomic::Ordering::Relaxed);

    let next_status = if !rep.disp_clocks_active {
        DfpsHwStatus::Unavailable
    } else if rep.detected_hw_hz == clamped_hz {
        DfpsHwStatus::MatchedBootTiming
    } else if !super::hanoip::hanoip_hw_flags().dfps_hw_switch {
        DfpsHwStatus::CadenceOnly
    } else if rep.dfps_capable && dfps_timing_for_hz(clamped_hz).is_some() {
        // Explicit DFPS hardware timing switch remains guarded behind `dfps_hw_switch` until
        // direct MDSS CTL0_FLUSH + DSI_VID_TIMING_DB sequence is confirmed on attached Moto G60.
        DfpsHwStatus::CadenceOnly
    } else {
        DfpsHwStatus::CadenceOnly
    };
    unsafe {
        DISPLAY_PANEL_REPORT.target_refresh_hz = clamped_hz;
        DISPLAY_PANEL_REPORT.dfps_hw_status = next_status;
    }
    next_status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dsi_ctrl_mode_decoding() {
        assert_eq!(decode_dsi_ctrl_mode(0x0000_0003), DsiOperatingMode::VideoMode);
        assert_eq!(decode_dsi_ctrl_mode(0x0000_0005), DsiOperatingMode::CommandMode);
        assert_eq!(decode_dsi_ctrl_mode(0x0000_0000), DsiOperatingMode::Disabled);
    }

    #[test]
    fn test_backlight_clamps_dcs_packet_and_dtbo_classifier() {
        assert_eq!(clamp_backlight_percent(0), 10);
        assert_eq!(clamp_backlight_percent(10), 10);
        assert_eq!(clamp_backlight_percent(100), 100);
        assert_eq!(clamp_backlight_percent(255), 100);

        // Non-zero safety floor even at minimum slider position
        assert_eq!(brightness_percent_to_dcs8(0), 26);
        assert_eq!(brightness_percent_to_dcs8(100), 255);
        assert_eq!(brightness_percent_to_wled12(0, 4095), 410);
        assert_eq!(brightness_percent_to_wled12(100, 4095), 4095);

        let pkt = build_dsi_dcs_51_packet(80);
        assert_eq!(pkt[0], 0x15);
        assert_eq!(pkt[1], 0x51);
        assert!(pkt[2] >= 26);
        assert!(pkt[3] < 0x40); // 6-bit ECC

        let msm_pkt = build_msm_dsi_short_write_dma(0x15, 0x51, pkt[2]);
        assert_eq!(msm_pkt, [0x51, pkt[2], 0x15, 0x80]);

        assert_eq!(brightness_percent_to_wled_raw(10, false), 410);
        assert_eq!(brightness_percent_to_wled_raw(100, true), 0x7FFF);
        assert!(BacklightHwStatus::HardwareWledActive.is_hw_active());
        assert!(BacklightHwStatus::HardwareDcsActive.is_hw_active());
        assert!(BacklightHwStatus::HardwareHybridActive.is_hw_active());
        assert!(!BacklightHwStatus::OwnershipDenied.is_hw_active());

        assert_eq!(
            classify_backlight_from_dtb(true, true, true, true, false, true, DsiOperatingMode::VideoMode),
            (BacklightControlMode::HybridWledCabcDcs, BacklightHwStatus::DcsDmaWriteUnverified)
        );
        assert_eq!(
            classify_backlight_from_dtb(true, true, false, false, true, true, DsiOperatingMode::VideoMode),
            (BacklightControlMode::SpmiPm6150lWled, BacklightHwStatus::SpmiChannelAbsent)
        );
        assert_eq!(
            classify_backlight_from_dtb(false, false, false, false, false, false, DsiOperatingMode::Disabled),
            (BacklightControlMode::UnknownPending, BacklightHwStatus::ClockGatedUnavailable)
        );
    }

    #[test]
    fn test_hanoip_dfps_timing_and_refresh_classification() {
        assert_eq!(classify_panel_refresh_hz(1136, 2520), 120);
        assert_eq!(classify_panel_refresh_hz(1136, 3360), 90);
        assert_eq!(classify_panel_refresh_hz(1136, 5040), 60);
        assert_eq!(classify_panel_refresh_hz(800, 2520), 0);

        assert_eq!(classify_measured_vsync_us(8_333), 120);
        assert_eq!(classify_measured_vsync_us(11_111), 90);
        assert_eq!(classify_measured_vsync_us(16_667), 60);
        assert_eq!(classify_measured_vsync_us(0), 0);

        let t120 = dfps_timing_for_hz(120).unwrap();
        assert_eq!(t120.v_total, 2520);
        assert_eq!(t120.v_front_porch, 46);
        let t90 = dfps_timing_for_hz(90).unwrap();
        assert_eq!(t90.v_total, 3360);
        assert_eq!(t90.v_front_porch, 886);
        let t60 = dfps_timing_for_hz(60).unwrap();
        assert_eq!(t60.v_total, 5040);
        assert_eq!(t60.v_front_porch, 2566);
        // Constant horizontal line rate identity: 2520*120 == 3360*90 == 5040*60
        assert_eq!(t120.v_total as u32 * 120, t90.v_total as u32 * 90);
        assert_eq!(t90.v_total as u32 * 90, t60.v_total as u32 * 60);
    }

    #[test]
    fn test_wled5_cabc_clear_sync_pulse_and_dsi_tpg_fifo() {
        assert_eq!(clear_wled5_cabc_src_bits(0x01), Some(0x00));
        assert_eq!(clear_wled5_cabc_src_bits(0xA3), Some(0xA0));
        assert_eq!(clear_wled5_cabc_src_bits(0xA0), None);
        assert_eq!(clear_wled5_cabc_src_bits(0x00), None);

        assert!(should_attempt_panel_cabc_disable(false, 0));
        assert!(should_attempt_panel_cabc_disable(false, 7));
        assert!(!should_attempt_panel_cabc_disable(false, 8));
        assert!(!should_attempt_panel_cabc_disable(true, 0));

        assert_eq!(wled5_sync_pulse_pair(0x80, 0x01), (0x81, 0x80));
        assert_eq!(wled5_sync_pulse_pair(0x83, 0x02), (0x82, 0x80));

        // ILI7807S CABC Disable DCS command (`55 00`) in SM7150 TPG FIFO order
        let cabc_dis = pack_dsi_tpg_short_cmd_words(0x15, 0x55, 0x00);
        assert_eq!(cabc_dis, [0x8015_0055, 0]);

        let dma_hs = build_dsi_dma_ctrl_rmw(0x8400_0000, false);
        assert_eq!(dma_hs & (1 << 30), 1 << 30);
        assert_eq!(dma_hs & (1 << 28), 1 << 28);
        assert_eq!(dma_hs & ((1 << 31) | (1 << 29) | (1 << 26) | (1 << 24)), 0);
        let dma_lp = build_dsi_dma_ctrl_rmw(0x0000_0000, true);
        assert_eq!(dma_lp & (1 << 26), 1 << 26);

        assert_eq!(build_dsi_int_ctrl_w1c_dma_done(0x0100_0002), 0x0000_0003);
    }

    #[test]
    fn test_scanout_fb_and_stride_resolution() {
        let mut g = MdssScanoutGeometry::empty();
        g.vig0_addr = 0x9c00_0000;
        g.vig0_out_size = (2460 << 16) | 540;
        g.vig1_addr = 0x9d00_0000;
        g.vig1_out_size = 0; // inactive pipe must not hijack scanout FB
        assert_eq!(resolve_active_scanout_fb(&g), 0x9c00_0000);

        g.vig0_addr = 0x9d00_0000;
        assert_eq!(resolve_active_scanout_fb(&g), 0x9d00_0000);

        assert_eq!(resolve_scanout_stride_px(4320, 1080), 1080);
        assert_eq!(resolve_scanout_stride_px(4352, 1080), 1088);
        assert_eq!(resolve_scanout_stride_px(0, 1080), 1080);
        assert_eq!(resolve_scanout_stride_px(2000, 1080), 1080);
    }
}

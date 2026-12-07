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
const DSI_REG_CMD_DMA_CTRL: usize = 0x003C;
#[cfg(not(test))]
const DSI_REG_DMA_BASE: usize = 0x0048;
#[cfg(not(test))]
const DSI_REG_DMA_LEN: usize = 0x004C;
#[cfg(not(test))]
const DSI_REG_TRIG_CTRL: usize = 0x0084;
#[cfg(not(test))]
const DSI_REG_TRIG_DMA: usize = 0x0090;
#[cfg(not(test))]
const DSI_REG_INTR_CTRL: usize = 0x0110;

#[cfg(not(test))]
const DSI_CTRL_ENABLE_BIT: u32 = 1 << 0;
#[cfg(not(test))]
const DSI_CTRL_VID_MODE_EN_BIT: u32 = 1 << 1;
#[cfg(not(test))]
const DSI_CTRL_CMD_MODE_EN_BIT: u32 = 1 << 2;
#[cfg(not(test))]
const DSI_STATUS_CMD_DMA_BUSY_BIT: u32 = 1 << 1;
#[cfg(not(test))]
const DSI_CMD_DMA_CTRL_FROM_FB_BIT: u32 = 1 << 28;
#[cfg(not(test))]
const DSI_CMD_DMA_CTRL_LOW_POWER_BIT: u32 = 1 << 26;
#[cfg(not(test))]
const DSI_TRIG_DMA_SW: u32 = 4;
#[cfg(not(test))]
const DSI_INTR_CMD_DMA_DONE_BIT: u32 = 1 << 0;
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
#[cfg(not(test))]
const WLED4_SINK_SYNC_REG: u8 = 0x47;

// SM7150 MDSS DPU SDE v5 (`hanoip.dts`: vig=0x5000/0x7000, dma=0x25000/0x27000, lm=0x45000, intf1=0x6b800)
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
const INTF_DISPLAY_V_START_OFF: usize = 0x1C;
#[cfg(not(test))]
const INTF_DISPLAY_V_END_OFF: usize = 0x20;
#[cfg(not(test))]
const INTF_DISPLAY_HCTL_OFF: usize = 0x28;
#[cfg(not(test))]
const INTF_ACTIVE_HCTL_OFF: usize = 0x2C;

#[cfg(not(test))]
const MDP_SSPP_VIG0_SRC0_ADDR: usize = MDP_SSPP_VIG0_BASE + SSPP_SRC0_ADDR_OFF;
#[cfg(not(test))]
const MDP_SSPP_DMA0_SRC0_ADDR: usize = MDP_SSPP_DMA0_BASE + SSPP_SRC0_ADDR_OFF;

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
/// Matches `dsi_host.c::dsi_cmd_dma_tx`: `[header1(reg), header2(val), header0(di), flags=0x80(LAST)]`.
pub const fn build_msm_dsi_short_write_dma(di: u8, reg: u8, val: u8) -> [u8; 4] {
    [reg, val, di, 0x80]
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
        }
    }
}

#[cfg(not(test))]
pub static mut DISPLAY_PANEL_REPORT: DisplayPanelReport = DisplayPanelReport::empty();

#[cfg(not(test))]
static DSI0_CMD_DMA_PADDR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

#[cfg(not(test))]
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
    pub dma0_addr: u32,
    pub dma0_src_size: u32,
    pub dma0_img_size: u32,
    pub dma0_src_xy: u32,
    pub dma0_out_size: u32,
    pub dma0_out_xy: u32,
    pub dma0_ystride0: u32,
    pub dma0_format: u32,
    pub lm0_out_size: u32,
    pub intf1_display_hctl: u32,
    pub intf1_active_hctl: u32,
    pub intf1_display_v_start: u32,
    pub intf1_display_v_end: u32,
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
            dma0_addr: 0,
            dma0_src_size: 0,
            dma0_img_size: 0,
            dma0_src_xy: 0,
            dma0_out_size: 0,
            dma0_out_xy: 0,
            dma0_ystride0: 0,
            dma0_format: 0,
            lm0_out_size: 0,
            intf1_display_hctl: 0,
            intf1_active_hctl: 0,
            intf1_display_v_start: 0,
            intf1_display_v_end: 0,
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

        g.dma0_src_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_SIZE_OFF);
        g.dma0_img_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_IMG_SIZE_OFF);
        g.dma0_src_xy = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_XY_OFF);
        g.dma0_out_size = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_OUT_SIZE_OFF);
        g.dma0_out_xy = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_OUT_XY_OFF);
        g.dma0_addr = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC0_ADDR_OFF);
        g.dma0_ystride0 = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_YSTRIDE0_OFF);
        g.dma0_format = mmio_read(MDP_SSPP_DMA0_BASE + SSPP_SRC_FORMAT_OFF);

        g.lm0_out_size = mmio_read(MDP_LM0_BASE + LM_OUT_SIZE_OFF);
        g.intf1_display_hctl = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_HCTL_OFF);
        g.intf1_active_hctl = mmio_read(MDP_INTF1_BASE + INTF_ACTIVE_HCTL_OFF);
        g.intf1_display_v_start = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_V_START_OFF);
        g.intf1_display_v_end = mmio_read(MDP_INTF1_BASE + INTF_DISPLAY_V_END_OFF);

        let is_fb = |a: u32| (0x9c00_0000..0x9e00_0000).contains(&a);
        if g.vig0_out_size != 0 && is_fb(g.vig0_addr) {
            g.active_pipe_w = (g.vig0_out_size & 0xFFFF) as u16;
            g.active_pipe_h = (g.vig0_out_size >> 16) as u16;
            g.active_stride_bytes = (g.vig0_ystride0 & 0xFFFF) as u16;
            g.active_src_format = g.vig0_format;
        } else if g.dma0_out_size != 0 && is_fb(g.dma0_addr) {
            g.active_pipe_w = (g.dma0_out_size & 0xFFFF) as u16;
            g.active_pipe_h = (g.dma0_out_size >> 16) as u16;
            g.active_stride_bytes = (g.dma0_ystride0 & 0xFFFF) as u16;
            g.active_src_format = g.dma0_format;
        }
        MDSS_SCANOUT_GEOMETRY = g;
        g
    }
}

/// Detect which physical splash framebuffer (`0x9c00_0000` vs `0x9d00_0000`) DPU SSPP scans.
#[cfg(not(test))]
pub fn detect_active_scanout_fb() -> usize {
    if !super::hanoip_resources::is_mdss_full_mapped() {
        return 0x9c00_0000;
    }
    let g = probe_mdss_scanout_geometry();
    // SAFETY: `is_mdss_full_mapped()` verifies `0x0AE0_0000..0x0AE8_8000` is mapped DEVICE_MMIO.
    let (vig1, dma1) = unsafe {
        (
            mmio_read(MDP_SSPP_VIG1_BASE + SSPP_SRC0_ADDR_OFF) as usize,
            mmio_read(MDP_SSPP_DMA1_BASE + SSPP_SRC0_ADDR_OFF) as usize,
        )
    };
    let vig0 = g.vig0_addr as usize;
    let dma0 = g.dma0_addr as usize;
    let detected = if vig0 == 0x9d00_0000 || dma0 == 0x9d00_0000 || vig1 == 0x9d00_0000 || dma1 == 0x9d00_0000 {
        0x9d00_0000
    } else if (0x9c00_0000..0x9d00_0000).contains(&dma0) && g.dma0_out_size != 0 {
        dma0
    } else if (0x9c00_0000..0x9d00_0000).contains(&vig0) && g.vig0_out_size != 0 {
        vig0
    } else {
        0x9c00_0000
    };
    unsafe {
        MDSS_SCANOUT_GEOMETRY.active_scanout_fb = detected;
    }
    detected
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

    unsafe {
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

/// Send MIPI DSI Short Write 1-Parameter (`DCS 0x51 WRDISBV`) through DSI0 Command DMA engine.
#[cfg(not(test))]
fn send_dsi0_dcs_51(dcs_val: u8) -> Result<(), BacklightHwStatus> {
    if !super::hanoip_resources::is_dsi0_mapped() {
        return Err(BacklightHwStatus::ClockGatedUnavailable);
    }
    // Ensure a cached 64B coherent DMA descriptor exists for DSI command TX.
    let mut dma_pa = DSI0_CMD_DMA_PADDR.load(core::sync::atomic::Ordering::Acquire);
    if dma_pa == 0 {
        let (pa, _) = super::hanoip_resources::alloc_coherent_dma(64, 64)
            .map_err(|_| BacklightHwStatus::DmaTransferTimeout)?;
        DSI0_CMD_DMA_PADDR.store(pa, core::sync::atomic::Ordering::Release);
        dma_pa = pa;
    }
    let pkt = build_msm_dsi_short_write_dma(0x15, 0x51, dcs_val);
    let dma_va = (crate::mm::PHYS_DIRECT_MAP as u64).wrapping_add(dma_pa) as *mut u8;
    // SAFETY: `dma_pa` is a valid 64-byte DMA frame in PHYS_DIRECT_MAP.
    unsafe {
        core::ptr::copy_nonoverlapping(pkt.as_ptr(), dma_va, 4);
    }
    let _ = super::hanoip_resources::clean_dcache_phys_range(dma_pa, 64);

    // SAFETY: `is_dsi0_mapped()` confirms `0x0AE9_4000..0x0AE9_8000` is mapped DEVICE_MMIO.
    unsafe {
        let ctrl = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL);
        if (ctrl & DSI_CTRL_ENABLE_BIT) == 0 {
            return Err(BacklightHwStatus::ClockGatedUnavailable);
        }
        if (ctrl & DSI_CTRL_CMD_MODE_EN_BIT) == 0 {
            mmio_write(
                HANOIP_DSI0_CTRL_BASE + DSI_REG_CTRL,
                ctrl | DSI_CTRL_CMD_MODE_EN_BIT | DSI_CTRL_VID_MODE_EN_BIT,
            );
        }
        // Poll until any prior command DMA transaction finishes
        for _ in 0..DSI_DMA_MAX_POLL_ITERS {
            if (mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_STATUS) & DSI_STATUS_CMD_DMA_BUSY_BIT) == 0 {
                break;
            }
            core::hint::spin_loop();
        }
        // Enable DMA fetch from TX memory in Low-Power mode (safe inside Video BLLP)
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_CMD_DMA_CTRL,
            DSI_CMD_DMA_CTRL_FROM_FB_BIT | DSI_CMD_DMA_CTRL_LOW_POWER_BIT,
        );
        let trig_cur = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_CTRL);
        mmio_write(
            HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_CTRL,
            (trig_cur & !0x7) | DSI_TRIG_DMA_SW,
        );
        // Clear pending CMD_DMA_DONE status bit
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL, DSI_INTR_CMD_DMA_DONE_BIT);
        // Program DMA physical address + 4-byte short command packet and trigger
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_BASE, dma_pa as u32);
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_DMA_LEN, 4);
        #[cfg(target_arch = "aarch64")]
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_TRIG_DMA, 1);

        let mut done = false;
        for _ in 0..DSI_DMA_MAX_POLL_ITERS {
            let intr = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL);
            let st = mmio_read(HANOIP_DSI0_CTRL_BASE + DSI_REG_STATUS);
            if (intr & DSI_INTR_CMD_DMA_DONE_BIT) != 0 || (st & DSI_STATUS_CMD_DMA_BUSY_BIT) == 0 {
                mmio_write(HANOIP_DSI0_CTRL_BASE + DSI_REG_INTR_CTRL, DSI_INTR_CMD_DMA_DONE_BIT);
                done = true;
                break;
            }
            super::qcom_watchdog::pet();
            core::hint::spin_loop();
        }
        if !done {
            return Err(BacklightHwStatus::DmaTransferTimeout);
        }
    }
    Ok(())
}

/// Update physical panel brightness via PM6150L SPMI WLED5 and/or DSI0 DCS `0x51 WRDISBV`.
#[cfg(not(test))]
pub fn apply_display_brightness(target_pct: u8) -> BacklightHwStatus {
    let pct = clamp_backlight_percent(target_pct);
    let rep = if unsafe { DISPLAY_PANEL_REPORT.verified } {
        display_panel_report()
    } else {
        probe_display_panel()
    };

    let dcs8 = brightness_percent_to_dcs8(pct);
    let mut wled_raw = brightness_percent_to_wled12(pct, 0x0FFF);
    let mut wled_subtype = rep.wled_subtype;
    let mut wled_ee = rep.wled_write_ee;
    let mut wled_ok = false;
    let mut wled_denied = false;

    // Path A: PM6150L SPMI WLED5/WLED4 direct sink control (SID 5, PID 0xD8/0xD9) — works over SPMI
    // independently of MDSS display clock gates.
    if super::hanoip_resources::is_spmi_chnls_mapped() {
        if let Ok(apid_sink) = crate::drivers::spmi::spmi_lookup_ppid_info(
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
                if wled_subtype >= 0x04 || wled_subtype == 0 {
                    // WLED5 dual modulators (`MOD_A` / `MOD_B`)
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
                    let mut sync_mask = 0u8;

                    if use_a {
                        let w_sel = crate::drivers::spmi::spmi_obsrvr_read_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_A_WIDTH_SEL_REG,
                        )
                        .unwrap_or(0);
                        wled_raw = brightness_percent_to_wled_raw(pct, (w_sel & 1) != 0);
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
                        let w_sel = crate::drivers::spmi::spmi_obsrvr_read_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_B_WIDTH_SEL_REG,
                        )
                        .unwrap_or(0);
                        wled_raw = brightness_percent_to_wled_raw(pct, (w_sel & 1) != 0);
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
                    let _ = use_b;
                    let _ = WLED5_SINK_MOD_A_SRC_SEL_REG;
                    let _ = WLED5_SINK_MOD_B_SRC_SEL_REG;
                    if sync_mask != 0 {
                        let _ = crate::drivers::spmi::spmi_chnl_write_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_SYNC_BIT_REG,
                            0x00,
                        );
                        if crate::drivers::spmi::spmi_chnl_write_u8(
                            HANOIP_PM6150L_WLED_SID,
                            HANOIP_PM6150L_WLED_SINK_PID as u8,
                            WLED5_SINK_MOD_SYNC_BIT_REG,
                            sync_mask,
                        )
                        .is_ok()
                        {
                            wled_ok = true;
                        }
                    }
                } else {
                    // WLED4 legacy fallback (strings 0..3 @ 0x57 + s*0x10, sync @ 0x47)
                    let le = wled_raw.to_le_bytes();
                    for s in 0..4u8 {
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
            } else {
                wled_denied = true;
            }
        }
    }

    // Path B: MIPI DSI0 DCS `0x51 WRDISBV` short packet — ONLY run if PM6150L WLED failed/unavailable
    // and DTBO explicitly specifies DCS brightness (`dt_dsi_bl_dcs`). On ILI7807S Video Mode where WLED5
    // drives the backlight, firing unsolicited DSI Command DMA using unmapped physical `dma_pa` mid-scanout
    // risks an MDSS/SMMU fault.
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
}

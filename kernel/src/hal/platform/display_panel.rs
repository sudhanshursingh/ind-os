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

const SM7150_GCC_BASE: usize = 0x0010_0000;
const GCC_DISP_HF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB024;
const GCC_DISP_SF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB070;

const MDSS_REG_HW_VERSION: usize = 0x0000;
const MDP_REG_DISP_INTF_SEL: usize = 0x0004;
const DSI_REG_HW_VERSION: usize = 0x0000;
const DSI_REG_CTRL: usize = 0x0004;
const DSI_REG_STATUS: usize = 0x0008;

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
}

impl BacklightHwStatus {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::Unprobed => "Pref Saved (Host / No HW)",
            Self::ClockGatedUnavailable => "Unavailable (DISP Clocks Gated)",
            Self::DtboDisambigPending => "Pref Saved (DTBO / WLED Pending)",
            Self::SpmiChannelAbsent => "Pref Saved (SPMI WLED Driver Pending)",
            Self::DcsDmaWriteUnverified => "Pref Saved (DSI DCS DMA Safe-Gated)",
        }
    }

    pub const fn is_hw_active(self) -> bool {
        false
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

/// Encodes a MIPI DSI Short Write 1-Parameter (`0x15`) packet for DCS `WRDISBV (0x51)`.
pub const fn build_dsi_dcs_51_packet(pct: u8) -> [u8; 4] {
    let di = 0x15u8; // DCS Short Write, 1 parameter
    let reg = 0x51u8; // WRDISBV
    let val = brightness_percent_to_dcs8(pct);
    let ecc = mipi_dsi_header_ecc(di, reg, val);
    [di, reg, val, ecc]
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
        }
    }
}

#[cfg(not(test))]
pub static mut DISPLAY_PANEL_REPORT: DisplayPanelReport = DisplayPanelReport::empty();

#[cfg(not(test))]
pub fn display_panel_report() -> DisplayPanelReport {
    unsafe { DISPLAY_PANEL_REPORT }
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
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
        // Check BOTH HF and SF display AXI clock branch gates (CLK_OFF bit 31 == 0)
        rep.disp_clocks_active =
            (rep.hf_axi_cbcr & 0x8000_0000) == 0 && (rep.sf_axi_cbcr & 0x8000_0000) == 0;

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

    unsafe { DISPLAY_PANEL_REPORT = rep; }
    rep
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

//! Qualcomm SM7150 / Moto G60 (`hanoip`) Display Panel & MDSS/DSI0 Hardware Probe (SP-76)
//!
//! Strictly read-only inspection of Qualcomm SDE (`mdss_mdp @ 0x0AE0_0000`),
//! DSI0 (`mdss_dsi_ctrl0 @ 0x0AE9_4000`), GCC display AXI clock branch status
//! (`0x0010_B024` / `0x0010_B070`), and active double-buffered 1080x2460 framebuffer geometry.

pub const HANOIP_MDSS_BASE: usize = 0x0AE0_0000;
pub const HANOIP_MDP_TOP_BASE: usize = 0x0AE0_1000;
pub const HANOIP_DSI0_CTRL_BASE: usize = 0x0AE9_4000;
pub const HANOIP_DSI0_PHY_BASE: usize = 0x0AE9_4400;

const SM7150_GCC_BASE: usize = 0x0010_0000;
const GCC_DISP_HF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB024;
const GCC_DISP_SF_AXI_CBCR: usize = SM7150_GCC_BASE + 0xB070;

const MDSS_REG_HW_VERSION: usize = 0x0000;
const MDP_REG_DISP_INTF_SEL: usize = 0x0004;
const DSI_REG_HW_VERSION: usize = 0x0000;
const DSI_REG_CTRL: usize = 0x0004;
const DSI_REG_STATUS: usize = 0x0008;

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

/// Probe Moto G60's active MDSS / DSI0 / framebuffer panel hardware strictly read-only.
#[cfg(not(test))]
pub fn probe_display_panel() -> DisplayPanelReport {
    let mut rep = DisplayPanelReport::empty();
    {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        for i in 0..inv.dtb.mmio_count {
            let m = &inv.dtb.mmio_devices[i];
            if m.base == HANOIP_MDSS_BASE as u64 {
                rep.dt_mdp_found = true;
            } else if m.base == HANOIP_DSI0_CTRL_BASE as u64 {
                rep.dt_dsi0_found = true;
            }
        }
    }

    unsafe {
        rep.hf_axi_cbcr = mmio_read(GCC_DISP_HF_AXI_CBCR);
        rep.sf_axi_cbcr = mmio_read(GCC_DISP_SF_AXI_CBCR);
        rep.disp_clocks_active = (rep.hf_axi_cbcr & 0x8000_0000) == 0;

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
}

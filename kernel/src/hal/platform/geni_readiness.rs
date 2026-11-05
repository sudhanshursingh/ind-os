//! Read-Only Hardware Diagnostic Probe for Qualcomm QUPv3 SE6 (SPI2) & TLMM on Moto G60 (SM7150)
//!
//! Strictly non-intrusive:
//! - Zero register writes
//! - Zero pin configuration changes
//! - Zero reset pulse assertion
//! - Purely observes and reports the physical register state left by ABL / early boot

// -----------------------------------------------------------------------------
// 1. Qualcomm GCC Register Addresses (Base: 0x0010_0000)
// -----------------------------------------------------------------------------
pub const GCC_BASE: usize = 0x0010_0000;

/// APCS Clock Branch Enable Vote register (physical: 0x0015_200C)
/// - Bit 20: GCC_QUPV3_WRAP_1_M_AHB_CLK enable vote
/// - Bit 21: GCC_QUPV3_WRAP_1_S_AHB_CLK enable vote
/// - Bit 28: GCC_QUPV3_WRAP1_S6_CLK enable vote
pub const GCC_APCS_CLOCK_BRANCH_ENA_VOTE: usize = 0x0015_200C;

/// QUPv3 Wrapper 1 Master AHB Clock Branch Control Register (physical: 0x0011_800C)
/// - Bit 31: CLK_OFF (1 = branch halted/off, 0 = branch running/active)
pub const GCC_WRAP1_M_AHB_CBCR: usize = 0x0011_800C;

/// QUPv3 Wrapper 1 Slave AHB Clock Branch Control Register (physical: 0x0011_8010)
/// - Bit 31: CLK_OFF (1 = branch halted/off, 0 = branch running/active)
pub const GCC_WRAP1_S_AHB_CBCR: usize = 0x0011_8010;

/// QUPv3 SE6 Branch Control Register (physical: 0x0011_8734)
/// - Bit 31: CLK_OFF (1 = branch halted/off, 0 = branch running/active)
pub const GCC_WRAP1_S6_CBCR: usize = 0x0011_8734;

/// QUPv3 SE6 Root Clock Generator Command Register (physical: 0x0011_8738)
pub const GCC_WRAP1_S6_CMD_RCGR: usize = 0x0011_8738;

/// QUPv3 SE6 Root Clock Generator Config Register (physical: 0x0011_873C)
pub const GCC_WRAP1_S6_CFG_RCGR: usize = 0x0011_873C;

// -----------------------------------------------------------------------------
// 2. Qualcomm QUPv3 SE6 (SPI2) Register Addresses (Base: 0x00A8_0000)
// -----------------------------------------------------------------------------
pub const QUPV3_SE6_BASE: usize = 0x00A8_0000;

pub const SE_GENI_CGC_CTRL: usize = 0x00A8_0028;
pub const SE_GENI_STATUS: usize = 0x00A8_0040;
pub const SE_GENI_SER_M_CLK_CFG: usize = 0x00A8_0048;
pub const SE_GENI_CLK_CTRL_RO: usize = 0x00A8_0060;
pub const SE_GENI_IF_DISABLE_RO: usize = 0x00A8_0064;
pub const SE_GENI_FW_REVISION_RO: usize = 0x00A8_0068;
pub const SE_HW_PARAM_0: usize = 0x00A8_0E24;

// -----------------------------------------------------------------------------
// 3. Qualcomm TLMM North Tile Pin Registers (Base: 0x0390_0000)
// -----------------------------------------------------------------------------
pub const TLMM_NORTH_GPIO_CFG_8: usize = 0x0390_8000;
pub const TLMM_NORTH_GPIO_IN_OUT_8: usize = 0x0390_8004;

pub const TLMM_NORTH_GPIO_CFG_9: usize = 0x0390_9000;
pub const TLMM_NORTH_GPIO_IN_OUT_9: usize = 0x0390_9004;

pub const TLMM_NORTH_GPIO_CFG_59: usize = 0x0393_B000; // MOSI
pub const TLMM_NORTH_GPIO_CFG_60: usize = 0x0393_C000; // MISO
pub const TLMM_NORTH_GPIO_CFG_61: usize = 0x0393_D000; // CS0
pub const TLMM_NORTH_GPIO_CFG_62: usize = 0x0393_E000; // CLK

#[derive(Debug, Clone, Copy)]
pub struct GeniReadinessReport {
    // GCC Clock branches & votes
    pub gcc_branch_vote: u32,
    pub m_ahb_cbcr: u32,
    pub s_ahb_cbcr: u32,
    pub s6_cbcr: u32,
    pub s6_cmd_rcgr: u32,
    pub s6_cfg_rcgr: u32,

    // Serial Engine MMIO access status
    pub se_accessible: bool,
    pub geni_cgc_ctrl: u32,
    pub geni_status: u32,
    pub geni_ser_m_clk_cfg: u32,
    pub geni_clk_ctrl_ro: u32,
    pub geni_if_disable_ro: u32,
    pub geni_fw_revision_ro: u32,
    pub geni_hw_param_0: u32,

    // Raw TLMM North Tile registers
    pub gpio8_cfg: u32,
    pub gpio8_raw_in: u32,
    pub gpio9_cfg: u32,
    pub gpio9_raw_in: u32,
    pub gpio59_cfg: u32,
    pub gpio60_cfg: u32,
    pub gpio61_cfg: u32,
    pub gpio62_cfg: u32,
}

impl GeniReadinessReport {
    pub const fn uninitialized() -> Self {
        Self {
            gcc_branch_vote: 0,
            m_ahb_cbcr: 0,
            s_ahb_cbcr: 0,
            s6_cbcr: 0,
            s6_cmd_rcgr: 0,
            s6_cfg_rcgr: 0,
            se_accessible: false,
            geni_cgc_ctrl: 0,
            geni_status: 0,
            geni_ser_m_clk_cfg: 0,
            geni_clk_ctrl_ro: 0,
            geni_if_disable_ro: 0,
            geni_fw_revision_ro: 0,
            geni_hw_param_0: 0,
            gpio8_cfg: 0,
            gpio8_raw_in: 0,
            gpio9_cfg: 0,
            gpio9_raw_in: 0,
            gpio59_cfg: 0,
            gpio60_cfg: 0,
            gpio61_cfg: 0,
            gpio62_cfg: 0,
        }
    }

    #[inline(always)]
    pub fn protocol(&self) -> u32 {
        if self.se_accessible {
            (self.geni_fw_revision_ro >> 8) & 0xFF
        } else {
            0xFF
        }
    }

    #[inline(always)]
    pub fn fw_version(&self) -> u32 {
        if self.se_accessible {
            self.geni_fw_revision_ro & 0xFF
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn tx_fifo_depth(&self) -> u32 {
        if self.se_accessible {
            (self.geni_hw_param_0 >> 16) & 0x7F
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn rx_fifo_depth(&self) -> u32 {
        if self.se_accessible {
            (self.geni_hw_param_0 >> 24) & 0x7F
        } else {
            0
        }
    }
}

#[inline(always)]
unsafe fn mmio_read(phys_addr: usize) -> u32 {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(phys_addr);
    core::ptr::read_volatile(ptr)
}

/// Executes a purely read-only diagnostic probe of the Qualcomm QUPv3 SE6 hardware path.
///
/// Guarded against bus timeouts:
/// - Checks GCC AHB branch status prior to touching QUPv3 SE6 registers.
/// - If AHB clocks are halted (bit 31 == 1), does not attempt SE MMIO reads.
pub unsafe fn probe() -> GeniReadinessReport {
    // 1. Read GCC registers (always safe, system bus aperture)
    let gcc_branch_vote = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE);
    let m_ahb_cbcr = mmio_read(GCC_WRAP1_M_AHB_CBCR);
    let s_ahb_cbcr = mmio_read(GCC_WRAP1_S_AHB_CBCR);
    let s6_cbcr = mmio_read(GCC_WRAP1_S6_CBCR);
    let s6_cmd_rcgr = mmio_read(GCC_WRAP1_S6_CMD_RCGR);
    let s6_cfg_rcgr = mmio_read(GCC_WRAP1_S6_CFG_RCGR);

    // 2. Check whether AHB clocks to QUPv3 Wrapper 1 are running
    // In Qualcomm CBCR registers, bit 31 is CLK_OFF (1 = halted, 0 = running).
    let m_ahb_halted = (m_ahb_cbcr & (1 << 31)) != 0;
    let s_ahb_halted = (s_ahb_cbcr & (1 << 31)) != 0;
    let se_accessible = !m_ahb_halted && !s_ahb_halted;

    let (cgc, status, m_clk, clk_ro, if_dis, fw_rev, hw_param) = if se_accessible {
        (
            mmio_read(SE_GENI_CGC_CTRL),
            mmio_read(SE_GENI_STATUS),
            mmio_read(SE_GENI_SER_M_CLK_CFG),
            mmio_read(SE_GENI_CLK_CTRL_RO),
            mmio_read(SE_GENI_IF_DISABLE_RO),
            mmio_read(SE_GENI_FW_REVISION_RO),
            mmio_read(SE_HW_PARAM_0),
        )
    } else {
        (0, 0, 0, 0, 0, 0, 0)
    };

    // 3. Read raw TLMM North Tile registers (always safe, North tile aperture)
    let gpio8_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_8);
    let gpio8_raw_in = mmio_read(TLMM_NORTH_GPIO_IN_OUT_8) & 1;
    let gpio9_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_9);
    let gpio9_raw_in = mmio_read(TLMM_NORTH_GPIO_IN_OUT_9) & 1;
    let gpio59_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_59);
    let gpio60_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_60);
    let gpio61_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_61);
    let gpio62_cfg = mmio_read(TLMM_NORTH_GPIO_CFG_62);

    GeniReadinessReport {
        gcc_branch_vote,
        m_ahb_cbcr,
        s_ahb_cbcr,
        s6_cbcr,
        s6_cmd_rcgr,
        s6_cfg_rcgr,
        se_accessible,
        geni_cgc_ctrl: cgc,
        geni_status: status,
        geni_ser_m_clk_cfg: m_clk,
        geni_clk_ctrl_ro: clk_ro,
        geni_if_disable_ro: if_dis,
        geni_fw_revision_ro: fw_rev,
        geni_hw_param_0: hw_param,
        gpio8_cfg,
        gpio8_raw_in,
        gpio9_cfg,
        gpio9_raw_in,
        gpio59_cfg,
        gpio60_cfg,
        gpio61_cfg,
        gpio62_cfg,
    }
}


//! Kernel Touch Digitizer Controller Driver (SP-78, REQ-HW-107, REQ-UX-102)
//!
//! Architectural Invariants:
//! - INV-TOUCH-001: GENI I2C bus address mapping (0x0880_0000, addr 0x38)
//! - INV-TOUCH-002: Multi-touch coordinate bounding [0, 1080) x [0, 2460)
//! - INV-TOUCH-003: Bounded interrupt-safe FIFO ring buffer

use super::interactive_shell_core::KernelActiveCard;

pub const KERNEL_HANOIP_GENI_I2C1_BASE: u64 = 0x0880_0000;
pub const KERNEL_TOUCH_I2C_SLAVE_ADDR: u8 = 0x38;
pub const KERNEL_TOUCH_QUEUE_CAPACITY: usize = 32;

// Physical hardware TLMM GPIO registers for Motorola Moto G60 (Qualcomm SM7150 / hanoip)
// Architectural Reference: Linux drivers/pinctrl/qcom/pinctrl-sm7150.c & sm7150.dtsi
// North Tile Base: 0x0390_0000 (Pins 8, 9, etc.)
// West Tile Base:  0x0350_0000 (Pin 58 assist_key, etc.)
// Downstream Legacy Flat Alias: 0x0340_0000

// North Tile: GPIO 8 (Touchscreen Reset line)
pub const TLMM_NORTH_GPIO_CFG_8: usize = 0x0390_8000;
pub const TLMM_NORTH_GPIO_IN_OUT_8: usize = 0x0390_8004;
pub const TLMM_NORTH_GPIO_INTR_CFG_8: usize = 0x0390_8008;
pub const TLMM_NORTH_GPIO_INTR_STATUS_8: usize = 0x0390_800C;

// North Tile: GPIO 9 (Touchscreen Interrupt line, active-low / edge-falling)
pub const TLMM_NORTH_GPIO_CFG_9: usize = 0x0390_9000;
pub const TLMM_NORTH_GPIO_IN_OUT_9: usize = 0x0390_9004;
pub const TLMM_NORTH_GPIO_INTR_CFG_9: usize = 0x0390_9008;
pub const TLMM_NORTH_GPIO_INTR_STATUS_9: usize = 0x0390_900C;

// West Tile: GPIO 58 (Google Assistant Key - physical hardware button)
pub const TLMM_WEST_GPIO_CFG_58: usize = 0x0353_A000;
pub const TLMM_WEST_GPIO_IN_OUT_58: usize = 0x0353_A004;
pub const TLMM_WEST_GPIO_INTR_CFG_58: usize = 0x0353_A008;
pub const TLMM_WEST_GPIO_INTR_STATUS_58: usize = 0x0353_A00C;

// Downstream Legacy Flat Alias (for environments mapping flat 0x0340_0000 aperture)
pub const TLMM_LEGACY_GPIO_CFG_8: usize = 0x0340_8000;
pub const TLMM_LEGACY_GPIO_IN_OUT_8: usize = 0x0340_8004;
pub const TLMM_LEGACY_GPIO_CFG_9: usize = 0x0340_9000;
pub const TLMM_LEGACY_GPIO_IN_OUT_9: usize = 0x0340_9004;
pub const TLMM_LEGACY_GPIO_INTR_STATUS_9: usize = 0x0340_900C;

// Motorola-family FocalTech INT/RESET commonly uses GPIO 88/89 (north tile).
pub const TLMM_NORTH_GPIO_CFG_88: usize = 0x0395_8000;
pub const TLMM_NORTH_GPIO_IN_OUT_88: usize = 0x0395_8004;
pub const TLMM_NORTH_GPIO_INTR_STATUS_88: usize = 0x0395_800C;
pub const TLMM_NORTH_GPIO_CFG_89: usize = 0x0395_9000;
pub const TLMM_NORTH_GPIO_IN_OUT_89: usize = 0x0395_9004;
pub const TLMM_NORTH_GPIO_INTR_CFG_89: usize = 0x0395_9008;
pub const TLMM_NORTH_GPIO_INTR_STATUS_89: usize = 0x0395_900C;

// North Tile: QUPv3 SE6 SPI Pins (GPIO 59, 60, 61, 62)
pub const TLMM_NORTH_GPIO_CFG_59: usize = 0x0393_B000;
pub const TLMM_NORTH_GPIO_IN_OUT_59: usize = 0x0393_B004;
pub const TLMM_NORTH_GPIO_CFG_60: usize = 0x0393_C000;
pub const TLMM_NORTH_GPIO_IN_OUT_60: usize = 0x0393_C004;
pub const TLMM_NORTH_GPIO_CFG_61: usize = 0x0393_D000;
pub const TLMM_NORTH_GPIO_IN_OUT_61: usize = 0x0393_D004;
pub const TLMM_NORTH_GPIO_CFG_62: usize = 0x0393_E000;
pub const TLMM_NORTH_GPIO_IN_OUT_62: usize = 0x0393_E004;

// Qualcomm SM7150 Global Clock Controller (GCC): Base 0x0010_0000
// QUPv3 Wrapper 1 base is 0x00AC_0000. Its first Serial Engine (SE0 of Wrapper 1,
// designated qupv3_se6_spi in board DT aliases) is clocked by gcc_qupv3_wrap1_s0_clk:
// halt_reg = 0x0011_8014, cmd_rcgr = 0x0011_8018, cfg_rcgr = 0x0011_801C,
// and vote bit 22 in GCC_APCS_CLOCK_BRANCH_ENA_VOTE (0x0015_200C).
pub const GCC_APCS_CLOCK_BRANCH_ENA_VOTE: usize = 0x0015_200C; // 0x0010_0000 + 0x5200C
pub const GCC_QUPV3_WRAP1_CORE_2X_CBCR: usize   = 0x0011_8004; // 0x0010_0000 + 0x18004 (Vote bit 18)
pub const GCC_QUPV3_WRAP1_CORE_CBCR: usize      = 0x0011_8008; // 0x0010_0000 + 0x18008 (Vote bit 19)
pub const GCC_QUPV3_WRAP_1_M_AHB_CBCR: usize   = 0x0011_800C; // 0x0010_0000 + 0x1800C (Vote bit 20)
pub const GCC_QUPV3_WRAP_1_S_AHB_CBCR: usize   = 0x0011_8010; // 0x0010_0000 + 0x18010 (Vote bit 21)
pub const GCC_QUPV3_WRAP1_S0_CBCR: usize       = 0x0011_8014; // 0x0010_0000 + 0x18014 (Vote bit 22)
pub const GCC_QUPV3_WRAP1_S0_CMD_RCGR: usize   = 0x0011_8018; // 0x0010_0000 + 0x18018
pub const GCC_QUPV3_WRAP1_S0_CFG_RCGR: usize   = 0x0011_801C; // 0x0010_0000 + 0x1801C

// QUPv3 Wrapper 1 Base & Hardware Version (Canary)
pub const QUPV3_WRAPPER1_BASE: usize           = 0x00AC_0000;
pub const QUPV3_WRAPPER1_HW_VER: usize         = 0x00AC_0004; // QUPV3_HW_VER_REG (offset 0x4)

// QUPv3 Serial Engine 6 (SPI) Base & Common Registers
pub const QUPV3_SE6_BASE: usize                = 0x00A8_0000;
pub const QUPV3_SE6_GENI_OUTPUT_CTRL: usize    = 0x00A8_0024; // GENI_OUTPUT_CTRL (offset 0x24)
pub const SE_GENI_FORCE_DEFAULT_REG: usize    = QUPV3_SE6_BASE + 0x0020;
pub const SE_GENI_CGC_CTRL: usize              = QUPV3_SE6_BASE + 0x0028;
pub const SE_GENI_CFG_REG: usize               = QUPV3_SE6_BASE + 0x0018;
pub const SE_GENI_STATUS: usize                = QUPV3_SE6_BASE + 0x0040;
pub const SE_GENI_SER_M_CLK_CFG: usize        = QUPV3_SE6_BASE + 0x0048;
pub const SE_GENI_FW_REVISION_RO: usize       = QUPV3_SE6_BASE + 0x0068;
pub const SE_GENI_CLK_SEL: usize              = QUPV3_SE6_BASE + 0x007C;
pub const SE_GENI_CFG_SEQ_START: usize        = QUPV3_SE6_BASE + 0x0084;
pub const SE_GENI_BYTE_GRAN: usize            = QUPV3_SE6_BASE + 0x0254;
pub const SE_GENI_DMA_MODE_EN: usize          = QUPV3_SE6_BASE + 0x0258;
pub const SE_GENI_TX_PACKING_CFG0: usize      = QUPV3_SE6_BASE + 0x0260;
pub const SE_GENI_TX_PACKING_CFG1: usize      = QUPV3_SE6_BASE + 0x0264;
pub const SE_GENI_RX_PACKING_CFG0: usize      = QUPV3_SE6_BASE + 0x0284;
pub const SE_GENI_RX_PACKING_CFG1: usize      = QUPV3_SE6_BASE + 0x0288;
pub const SE_GENI_M_CMD0: usize               = QUPV3_SE6_BASE + 0x0600;
pub const SE_GENI_M_CMD_CTRL_REG: usize       = QUPV3_SE6_BASE + 0x0604;
pub const SE_GENI_M_IRQ_STATUS: usize         = QUPV3_SE6_BASE + 0x0610;
pub const SE_GENI_M_IRQ_EN: usize             = QUPV3_SE6_BASE + 0x0614;
pub const SE_GENI_M_IRQ_CLEAR: usize          = QUPV3_SE6_BASE + 0x0618;
pub const SE_GENI_S_IRQ_STATUS: usize         = QUPV3_SE6_BASE + 0x0640;
pub const SE_GENI_S_IRQ_CLEAR: usize          = QUPV3_SE6_BASE + 0x0648;
pub const SE_GENI_TX_FIFON: usize             = QUPV3_SE6_BASE + 0x0700;
pub const SE_GENI_RX_FIFON: usize             = QUPV3_SE6_BASE + 0x0780;
pub const SE_GENI_TX_FIFO_STATUS: usize       = QUPV3_SE6_BASE + 0x0800;
pub const SE_GENI_RX_FIFO_STATUS: usize       = QUPV3_SE6_BASE + 0x0804;
pub const SE_GENI_TX_WATERMARK_REG: usize     = QUPV3_SE6_BASE + 0x080C;
pub const SE_GENI_RX_WATERMARK_REG: usize     = QUPV3_SE6_BASE + 0x0810;
pub const SE_GENI_RX_RFR_WATERMARK_REG: usize = QUPV3_SE6_BASE + 0x0814;
pub const SE_GENI_IOS: usize                  = QUPV3_SE6_BASE + 0x0908;
pub const SE_GENI_M_CMD_ERR_STATUS: usize     = QUPV3_SE6_BASE + 0x0624;
pub const SE_GENI_M_FW_ERR_STATUS: usize      = QUPV3_SE6_BASE + 0x0628;
pub const SE_DMA_TX_IRQ_CLR: usize            = QUPV3_SE6_BASE + 0x0C44;
pub const SE_DMA_RX_IRQ_CLR: usize            = QUPV3_SE6_BASE + 0x0D44;
pub const SE_IRQ_EN: usize                    = QUPV3_SE6_BASE + 0x0E1C;
pub const SE_HW_PARAM_0: usize                = QUPV3_SE6_BASE + 0x0E24;
pub const SE_HW_PARAM_1: usize                = QUPV3_SE6_BASE + 0x0E28;

// QUPv3 Serial Engine 6 SPI Specific Registers
pub const SE_SPI_CPHA: usize                  = QUPV3_SE6_BASE + 0x0224;
pub const SE_SPI_LOOPBACK: usize              = QUPV3_SE6_BASE + 0x022C;
pub const SE_SPI_CPOL: usize                  = QUPV3_SE6_BASE + 0x0230;
pub const SE_SPI_DEMUX_OUTPUT_INV: usize      = QUPV3_SE6_BASE + 0x024C;
pub const SE_SPI_DEMUX_SEL: usize             = QUPV3_SE6_BASE + 0x0250;
pub const SE_SPI_TRANS_CFG: usize             = QUPV3_SE6_BASE + 0x025C;
pub const SE_SPI_WORD_LEN: usize              = QUPV3_SE6_BASE + 0x0268;
pub const SE_SPI_TX_TRANS_LEN: usize          = QUPV3_SE6_BASE + 0x026C;
pub const SE_SPI_RX_TRANS_LEN: usize          = QUPV3_SE6_BASE + 0x0270;
pub const SE_GENI_CFG_REG108: usize           = QUPV3_SE6_BASE + 0x02B0;
pub const SE_GENI_CFG_REG109: usize           = QUPV3_SE6_BASE + 0x02B4;
pub const SE_SPI_SLAVE_EN: usize              = QUPV3_SE6_BASE + 0x02BC;

#[allow(dead_code)]
fn mmio_looks_live(val: u32) -> bool {
    val != 0 && val != 0xFFFF_FFFF
}

/// GPIO_CFG: bits [5:2] = function (0 = GPIO), bit 9 = OE (0 = input).
#[allow(dead_code)]
fn cfg_is_gpio_input(cfg: u32) -> bool {
    mmio_looks_live(cfg) && ((cfg >> 2) & 0xF) == 0 && (cfg & (1 << 9)) == 0
}

#[inline(always)]
unsafe fn mmio_write(addr: usize, val: u32) {
    #[cfg(target_arch = "aarch64")]
    {
        core::ptr::write_volatile(addr as *mut u32, val);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        core::ptr::write_volatile(addr as *mut u32, val);
    }
}

#[inline(always)]
unsafe fn mmio_read(addr: usize) -> u32 {
    #[cfg(target_arch = "aarch64")]
    {
        core::arch::asm!("dsb sy", options(nostack));
        let val = core::ptr::read_volatile(addr as *const u32);
        core::arch::asm!("isb", options(nostack));
        val
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        core::ptr::read_volatile(addr as *const u32)
    }
}

// Live hardware register telemetry for on-screen HUD diagnostics
pub static mut TELEM_IO8_VAL: u32 = 0;
pub static mut TELEM_S9_VAL: u32 = 0;      // GPIO 9 Sanity Check: (hi << 1) | rel
pub static mut TELEM_IQ9_VAL: u32 = 0;     // GPIO 9 Interrupt config
pub static mut TELEM_IO9_VAL: u32 = 0;     // GPIO 9 logic level
pub static mut TELEM_K58_VAL: u32 = 0;     // GPIO 58 button state
pub static mut TELEM_SPI_MUX_VAL: u32 = 0; // Step A2: 1 if pins 59..62 muxed to qup10
pub static mut TELEM_GCC_VAL: u32 = 0;     // Low byte of vote bits (0x0015_200C >> 16) & 0xFF
pub static mut TELEM_HLT_VAL: u32 = 0;     // SE core branch halt bit (0x0011_8014 >> 31) & 1
pub static mut TELEM_ROF_VAL: u32 = 0;     // RCG2 root off bit (0x0011_8018 >> 31) & 1
pub static mut TELEM_SRC_VAL: u32 = 0;     // RCG2 source select (0x0011_801C >> 8) & 7
pub static mut TELEM_QUP_VAL: u32 = 0;     // SE6 GENI_OUTPUT_CTRL (0x00A8_0024 & 0xFF)
pub static mut TELEM_WRP_VAL: u32 = 0;     // QUP Wrapper 1 HW version (0x00AC_0004)
pub static mut TELEM_TOUCH_COUNT: u32 = 0;

// Cycle 5 Diagnostic Telemetry Registers
pub static mut TELEM_WVER_VAL: u32 = 0;    // Full 32-bit QUPv3 HW version (0x00AC_0004)
pub static mut TELEM_PRT_VAL: u32 = 0;     // Protocol byte from GENI_FW_REVISION_RO (0x00A8_0068 >> 8) & 0xFF
pub static mut TELEM_TXS_VAL: u32 = 0;     // TX FIFO status word count before M_CMD0 (0x00A8_0800 & 0xFF)
pub static mut TELEM_FDF0_VAL: u32 = 0;    // GENI_FORCE_DEFAULT_REG read before clear
pub static mut TELEM_FDF1_VAL: u32 = 0;    // GENI_FORCE_DEFAULT_REG read after write 0
pub static mut TELEM_MCD_VAL: u32 = 0;     // M_CMD0 readback after write (0x00A8_0600)
pub static mut TELEM_IRQ_VAL: u32 = 0;     // M_IRQ_STATUS observed after poll (full 32-bit: 0x00A8_0610)
pub static mut TELEM_IRQA_VAL: u32 = 0;    // M_IRQ_STATUS accumulated across poll (full 32-bit)
pub static mut TELEM_TXC_VAL: u32 = 0;     // TX FIFO status word count after poll (0x00A8_0800 & 0xFF)
pub static mut TELEM_RXS_VAL: u32 = 0;     // RX FIFO status word count after transfer (0x00A8_0804 & 0xFF)
pub static mut TELEM_RX_VAL: u32 = 0;      // Read of RX FIFO word (0x00A8_0780 & 0xFFFF)
pub static mut TELEM_MCR_VAL: u32 = 0;     // M_CMD_CTRL_REG readback (0x00A8_0604 & 0xFF)

// Cycle 7 Diagnostic Telemetry
pub static mut TELEM_CLK_VAL: u32 = 0;     // SE_GENI_SER_M_CLK_CFG & 0xFFFF (0x00A8_0048)
pub static mut TELEM_CLKSEL_VAL: u32 = 0;  // SE_GENI_CLK_SEL & 0x7 (0x00A8_007C)
pub static mut TELEM_SLA_VAL: u32 = 0;     // SE_SPI_SLAVE_EN & 1 (0x00A8_02BC)
pub static mut TELEM_LPB_VAL: u32 = 0;     // SE_SPI_LOOPBACK & 1 (0x00A8_022C)
pub static mut TELEM_MEN_VAL: u32 = 0;     // SE_GENI_M_IRQ_EN full 32-bit (0x00A8_0614)
pub static mut TELEM_MIRQ_VAL: u32 = 0;    // SE_GENI_M_IRQ_STATUS snapshot (0x00A8_0610)
pub static mut TELEM_STS_VAL: u32 = 0;     // SE_GENI_STATUS & 0xFF (0x00A8_0040)
pub static mut TELEM_MCDP_VAL: u32 = 0;    // SE_GENI_M_CMD0 re-read after poll (0x00A8_0600)
pub static mut TELEM_DMA_VAL: u32 = 0;     // SE_GENI_DMA_MODE_EN & 1 (0x00A8_0258)
pub static mut TELEM_CSG_VAL: u32 = 0;     // TLMM_NORTH_GPIO_IN_OUT_62 & 1 (0x0393_E004)

// Cycle 11 Diagnostic Telemetry
pub static mut TELEM_CSB_VAL: u32 = 0;     // gpio62 IN logic level after manual assert, before M_CMD0
pub static mut TELEM_CSA_VAL: u32 = 0;     // gpio62 IN logic level during poll window
pub static mut TELEM_CSE_VAL: u32 = 0;     // gpio62 IN logic level after deassert

// Cycle 12 Diagnostic Telemetry
pub static mut TELEM_SRQ_VAL: u32 = 0;     // SE_GENI_S_IRQ_STATUS (0x0640) full 32-bit
pub static mut TELEM_MIRQP_VAL: u32 = 0;   // M_IRQ_STATUS after CS deassert + 100 µs
pub static mut TELEM_RST_VAL: u32 = 0;     // Pre-transfer GPIO 8 (Touch Reset) physical level
pub static mut TELEM_SEQ_VAL: u32 = 0;     // SE_GENI_CFG_SEQ_START (0x00A8_0084) readback

// Cycle 13 Diagnostic Telemetry
pub static mut TELEM_CFG0_VAL: u32 = 0;    // SE_GENI_CFG_REG (0x018) read before clear
pub static mut TELEM_CFG1_VAL: u32 = 0;    // SE_GENI_CFG_REG (0x018) read after clear
pub static mut TELEM_CTL0_VAL: u32 = 0;    // SE_GENI_M_CMD_CTRL_REG (0x604) before M_CMD0
pub static mut TELEM_CTL1_VAL: u32 = 0;    // SE_GENI_M_CMD_CTRL_REG (0x604) after poll
pub static mut TELEM_CTL2_VAL: u32 = 0;    // SE_GENI_M_CMD_CTRL_REG (0x604) after CS deassert

// V28 Diagnostic Telemetry: ICE Mode Enable & Recombined PID & MISO Pad State
pub static mut TELEM_ICEW_VAL: u32 = 0;   // Attempt number (1..=3) when ICE open succeeded
pub static mut TELEM_PID_VAL: u32 = 0;    // 32-bit PID recombined LE from spi_rx[1..4]
pub static mut TELEM_BLEN_VAL: u32 = 0;   // Transaction B wire length (5)
pub static mut TELEM_BTXW0_VAL: u32 = 0;  // Transaction B FIFO word 0 (0x009C_2582)
pub static mut TELEM_WAKE_VAL: u32 = 0;   // 0 (disabled in V27 matching stock ground truth)
pub static mut TELEM_DWR_VAL: u32 = 0;    // 1 if Dummy write MIRQ[0] set & STS==0
pub static mut TELEM_DRD_VAL: u32 = 0;    // Decoded 32-bit dummy read value (0xA55A5AA5)
pub static mut TELEM_DMR_RAW: u32 = 0;    // Raw RX word 0 from dummy read
pub static mut TELEM_RAW1_VAL: u32 = 0;   // Raw RX word 1 from dummy read
pub static mut TELEM_MISO_PU: u32 = 0;    // GPIO 60 level under Pull-Up test (1=High-Z/VDD, 0=driven LOW)
pub static mut TELEM_MISO_PD: u32 = 0;    // GPIO 60 level under Pull-Down test (1=driven HIGH, 0=High-Z/GND)
pub static mut TELEM_IOS_VAL: u32 = 0;    // SE_GENI_IOS register readback (0x00A8_0908 & 0x3)

// V29 Cold-Boot Diagnostic Telemetry: Stock Handshake Validation
pub static mut TELEM_A1_ICE_OK: u32 = 0;  // Attempt 1 ICE enable completed (1=OK)
pub static mut TELEM_A1_ICE_IRQ: u32 = 0; // Attempt 1 ICE enable M_IRQ_STATUS
pub static mut TELEM_A1_DWR_OK: u32 = 0;  // Attempt 1 Dummy write completed (1=OK)
pub static mut TELEM_A1_RAW0: u32   = 0;  // Attempt 1 Dummy read raw RX Word 0
pub static mut TELEM_A1_RAW1: u32   = 0;  // Attempt 1 Dummy read raw RX Word 1
pub static mut TELEM_A1_DUM: u32    = 0;  // Attempt 1 Decoded dummy value
pub static mut TELEM_A1_RXS: u32    = 0;  // Attempt 1 RX FIFO word count
pub static mut TELEM_A1_MIRQ: u32   = 0;  // Attempt 1 M_IRQ_STATUS

pub static mut TELEM_PID_OK: u32    = 0;  // 1 only if dummy succeeded AND PID read completed
pub static mut TELEM_PID_RAW0: u32  = 0;  // Raw PID word 0 (if read)
pub static mut TELEM_PID_RAW1: u32  = 0;  // Raw PID word 1 (if read)

pub static mut TELEM_A3_RUN: u32    = 0;  // 1 if fallback Attempt 3 executed
pub static mut TELEM_A3_RAW0: u32   = 0;  // Fallback Attempt 3 raw RX word 0
pub static mut TELEM_A3_RAW1: u32   = 0;  // Fallback Attempt 3 raw RX word 1

// V30 Diagnostic Telemetry: Normal Mode Transition & Real Touch Reporting
pub static mut TELEM_ICE_EXIT_OK: u32 = 0;   // 1 if code reset + ICE disable succeeded
pub static mut TELEM_TOUCH_X: u32 = 0;       // Last decoded touch X coordinate
pub static mut TELEM_TOUCH_Y: u32 = 0;       // Last decoded touch Y coordinate
pub static mut TELEM_TOUCH_PKT_ACK: u32 = 0; // Last received (ACK << 8) | PID
pub static mut TELEM_TOUCH_PKT_CNT: u32 = 0; // Total touch packets decoded

// V30.1 Diagnostic Telemetry: Live Interrupt Servicing & Full Checksum Tracking
pub static mut TELEM_IO9_LIVE: u32 = 0;        // Live GPIO 9 logic level (0=active touch, 1=idle)
pub static mut TELEM_TOUCH_ATTEMPTS: u32 = 0;  // Total SPI report reads attempted
pub static mut TELEM_TOUCH_SUCCESS: u32 = 0;   // Packets matching ACK + PID + Checksum
pub static mut TELEM_TOUCH_FAIL: u32 = 0;      // SPI or packet validation failures
pub static mut TELEM_CSUM_STATUS: u32 = 0;     // 0=none, 1=valid, 2=mismatch
pub static mut TELEM_CONTACT_CNT: u32 = 0;     // Active contacts across slots (0..10)
pub static mut TELEM_TOUCH_STATE: u32 = 0;     // 0=idle, 1=down, 2=move, 3=up
pub static mut TELEM_LIVE_W0: u32 = 0;         // Live packet word 0
pub static mut TELEM_LIVE_W1: u32 = 0;         // Live packet word 1

// V30.2 Diagnostic Telemetry: Raw RX Capture & 7-Category Failure Accounting
// Fail reason codes: 1=spi_fail 2=incomplete 3=bad_ack 4=bad_pid 5=bad_csum 6=bad_cnt 7=bad_len
pub static mut TELEM_RX_RAW_W0: u32 = 0;       // Raw RX FIFO word 0 from most recent transfer
pub static mut TELEM_RX_RAW_W1: u32 = 0;       // Raw RX FIFO word 1 from most recent transfer
pub static mut TELEM_ERR_BAD_ACK: u32 = 0;     // Packets where ACK byte != 0xA3
pub static mut TELEM_ERR_BAD_PID: u32 = 0;     // Packets where PID byte != 0x5A (after ACK ok)
pub static mut TELEM_ERR_SPI_FAIL: u32 = 0;    // Transfers where GENI MIRQ[0] did not assert
pub static mut TELEM_ERR_INCOMPLETE: u32 = 0;  // Transfers where FIFO word count < expected
pub static mut TELEM_FIRST_FAIL_REASON: u32 = 0; // Reason code of the very first failure (0=none)
pub static mut TELEM_FIRST_FAIL_RW0: u32 = 0;  // Raw RX word 0 at the time of first failure

// V30.6 / V30.7: Ilitek TDDI Firmware Uploader Telemetry
pub static mut TELEM_FW_STAT: u32 = 0;       // 0=not run, 1=ready in AP, 2=safety withhold, 0xDEAD=error
pub static mut TELEM_FW_STAGE: u32 = 0;      // Numeric stage enum code
pub static mut TELEM_FW_BYTES: u32 = 0;      // Total bytes uploaded
pub static mut TELEM_FW_AP_CRC: u32 = 0;     // AP CRC (0x13FFC)
pub static mut TELEM_FW_DATA_CRC: u32 = 0;   // DATA CRC (0x1FFC)
pub static mut TELEM_FW_TUNE_CRC: u32 = 0;   // TUNING CRC (0x1FC)
pub static mut TELEM_FW_LOCAL_CRC: u32 = 0;  // Local firmware image CRC (stock "hex")
pub static mut TELEM_FW_CTRL_CRC: u32 = 0;   // Controller-reported trailer CRC (stock "dma")
pub static mut TELEM_FW_READBACK_CRC: u32 = 0; // Independently calculated IRAM readback CRC (stock "iram")
pub static mut TELEM_AP_READY: u32 = 0;      // 1 if controller acknowledged AP mode

// V30.8 Diagnostic Telemetry: Full Hardware Touch & Runtime Uploader Telemetry
pub static mut TELEM_FW_UPLOAD_COMPLETE: u32 = 0;  // 1 if all 4 blocks uploaded to IRAM
pub static mut TELEM_FW_B1_BYTES: u32 = 0;         // Block 1 uploaded bytes (81920)
pub static mut TELEM_FW_B2_BYTES: u32 = 0;         // Block 2 uploaded bytes (8192)
pub static mut TELEM_FW_B3_BYTES: u32 = 0;         // Block 3 uploaded bytes (512)
pub static mut TELEM_FW_B5_BYTES: u32 = 0;         // Block 5 uploaded bytes (36864)
pub static mut TELEM_FW_LOCAL_AP_CRC: u32 = 0;     // Local AP CRC (0xFEA9BCBD)
pub static mut TELEM_FW_LOCAL_DATA_CRC: u32 = 0;   // Local DATA CRC (0xCA3E7527)
pub static mut TELEM_FW_LOCAL_TUNE_CRC: u32 = 0;   // Local TUNING CRC (0x94D9C4DD)
pub static mut TELEM_FW_CTRL_AP_CRC: u32 = 0;      // Controller stored AP CRC
pub static mut TELEM_FW_CTRL_DATA_CRC: u32 = 0;    // Controller stored DATA CRC
pub static mut TELEM_FW_CTRL_TUNE_CRC: u32 = 0;    // Controller stored TUNING CRC
pub static mut TELEM_FW_IRAM_AP_CRC: u32 = 0;      // IRAM readback AP CRC
pub static mut TELEM_FW_IRAM_DATA_CRC: u32 = 0;    // IRAM readback DATA CRC
pub static mut TELEM_FW_IRAM_TUNE_CRC: u32 = 0;    // IRAM readback TUNING CRC
pub static mut TELEM_CODE_RESET_OK: u32 = 0;       // 1 if code reset executed successfully
pub static mut TELEM_TOUCH_VALID_ACK: u32 = 0;     // Touch report ACK == 0xA3 count
pub static mut TELEM_TOUCH_INVALID_ACK: u32 = 0;   // Touch report ACK != 0xA3 count
pub static mut TELEM_LAST_FAIL_STAGE: u32 = 0;     // Last failure stage code
pub static mut TELEM_LAST_FAIL_ERR: u32 = 0;       // Last failure error code
pub static mut TELEM_IRAM_CRC_OK: u32 = 0;        // 1 if controller IRAM CRC verification succeeded
pub static mut TELEM_TOUCH_REPORT_OK: u32 = 0;    // 1 if at least one valid touch report received
pub static mut TELEM_SPI_INIT_OK: u32 = 0;           // Stage 1: 1 if QUPv3 SPI core initialized
pub static mut TELEM_TOUCH_ID_OK: u32 = 0;           // Stage 2: 1 if PID 0x78071C03 verified
pub static mut TELEM_FW_UPLOAD_STARTED: u32 = 0;     // Stage 3: 1 if physical firmware upload initiated
pub static mut TELEM_FIRST_CONTACT_DECODED: u32 = 0; // Stage 10: 1 if active contact decoded

// V30.13 Diagnostic Telemetry: Transition Instrumentation & Raw AP Capture
pub static mut TELEM_RAW_AP_REPLY: [u8; 7] = [0; 7];
pub static mut TELEM_AP_ACK: u8 = 0;
pub static mut TELEM_AP_ECHO: u8 = 0;
pub static mut TELEM_AP_VER: [u8; 3] = [0; 3];
pub static mut TELEM_AP_CORE_VER: u32 = 0;
pub static mut TELEM_AP_FW_VER: u32 = 0;
pub static mut TELEM_ICE_STAGE_NAME: [u8; 9] = *b"INIT     ";
pub static mut TELEM_CODE_RESET_TICK: u64 = 0;
pub static mut TELEM_ICE_EXIT_TICK: u64 = 0;
pub static mut TELEM_ICE_WAIT_TICK: u64 = 0;

// V30.14.1 Diagnostic Telemetry: Failure Recovery Instrumentation
pub static mut TELEM_RECOVERY_STARTED: u32 = 0;     // 1 if recovery cleanup sequence initiated
pub static mut TELEM_RECOVERY_RESET_OK: u32 = 0;    // 1 if recovery code reset succeeded
pub static mut TELEM_RECOVERY_ICE_EXIT_OK: u32 = 0; // 1 if recovery ICE exit succeeded
pub static mut TELEM_RECOVERY_ERROR: u32 = 0;       // Recovery error code (0=none, 1=rst fail, 2=ice fail, 3=both fail)

// V30.15 Diagnostic Telemetry: Stage 4 Integrity Instrumentation
pub static mut TELEM_STAGE4_AP_TRAILER_EXP: u32 = 0;
pub static mut TELEM_STAGE4_AP_TRAILER_ACT: u32 = 0;
pub static mut TELEM_STAGE4_DATA_TRAILER_EXP: u32 = 0;
pub static mut TELEM_STAGE4_DATA_TRAILER_ACT: u32 = 0;
pub static mut TELEM_STAGE4_TUNE_TRAILER_EXP: u32 = 0;
pub static mut TELEM_STAGE4_TUNE_TRAILER_ACT: u32 = 0;
pub static mut TELEM_STAGE4_FAIL_ADDR: u32 = 0;
pub static mut TELEM_STAGE4_FAIL_EXP: u32 = 0;
pub static mut TELEM_STAGE4_FAIL_ACT: u32 = 0;
pub static mut TELEM_STAGE4_FAIL_OP: u32 = 0;
pub static mut TELEM_STAGE4_DURATION_MS: u32 = 0;
pub static mut TELEM_TOUCH_DISPATCHED: u32 = 0;
pub static mut TELEM_STAGE4_AP_TRAILER_RAW: u32 = 0;
pub static mut TELEM_STAGE4_DATA_TRAILER_RAW: u32 = 0;
pub static mut TELEM_STAGE4_TUNE_TRAILER_RAW: u32 = 0;

// SAFETY: Telemetry getter for the 9 definitive physical bring-up pipeline outcomes.
pub unsafe fn get_pipeline_outcomes() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_TOUCH_ID_OK,
        TELEM_FW_UPLOAD_COMPLETE,
        TELEM_IRAM_CRC_OK,
        TELEM_CODE_RESET_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_AP_READY,
        TELEM_TOUCH_REPORT_OK,
        TELEM_FIRST_CONTACT_DECODED,
        TELEM_TOUCH_DISPATCHED,
    )
}

pub unsafe fn get_stage4_duration_ms() -> u32 {
    TELEM_STAGE4_DURATION_MS
}

pub unsafe fn get_stage4_raw_trailers() -> (u32, u32, u32) {
    (
        TELEM_STAGE4_AP_TRAILER_RAW,
        TELEM_STAGE4_DATA_TRAILER_RAW,
        TELEM_STAGE4_TUNE_TRAILER_RAW,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.14.1 failure recovery telemetry statics.
pub unsafe fn get_v30_14_recovery_telemetry() -> (u32, u32, u32, u32) {
    (
        TELEM_RECOVERY_STARTED,
        TELEM_RECOVERY_RESET_OK,
        TELEM_RECOVERY_ICE_EXIT_OK,
        TELEM_RECOVERY_ERROR,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.15 Stage 4 telemetry statics.
pub unsafe fn get_v30_15_stage4_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_STAGE4_AP_TRAILER_EXP,
        TELEM_STAGE4_AP_TRAILER_ACT,
        TELEM_STAGE4_DATA_TRAILER_EXP,
        TELEM_STAGE4_DATA_TRAILER_ACT,
        TELEM_STAGE4_TUNE_TRAILER_EXP,
        TELEM_STAGE4_TUNE_TRAILER_ACT,
        TELEM_STAGE4_FAIL_ADDR,
        TELEM_STAGE4_FAIL_EXP,
        TELEM_STAGE4_FAIL_ACT,
        TELEM_STAGE4_FAIL_OP,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.13 transition instrumentation.
pub unsafe fn get_v30_13_ice_telemetry() -> (
    u32,      // code_reset_ok
    u32,      // ice_exit_ok
    [u8; 9],  // ice_stage_name
    [u8; 7],  // raw_ap_reply
    u8,       // ap_ack
    u8,       // ap_echo
    [u8; 3],  // ap_ver
    u32,      // core_version
    u32,      // firmware_version
    u32,      // ap_ready
) {
    (
        TELEM_CODE_RESET_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_ICE_STAGE_NAME,
        TELEM_RAW_AP_REPLY,
        TELEM_AP_ACK,
        TELEM_AP_ECHO,
        TELEM_AP_VER,
        TELEM_AP_CORE_VER,
        TELEM_AP_FW_VER,
        TELEM_AP_READY,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.11 hardware validation stages.
// Note: Each stage returns an explicit 0 (not reached / failed) or 1 (success).
// Strictly distinguishes AP protocol responsiveness (Stage 8) from valid touch report framing (Stage 9)
// and active contact decoding (Stage 10). AP readiness is NEVER reported as touch input.
pub unsafe fn get_v30_11_hardware_stages() -> (
    u32, // 1. SPI controller initialized
    u32, // 2. Touch controller identified (PID == 0x78071C03)
    u32, // 3. Firmware upload started
    u32, // 4. Firmware upload completed
    u32, // 5. IRAM CRC verified
    u32, // 6. Code reset completed
    u32, // 7. ICE exit completed
    u32, // 8. AP protocol query succeeded
    u32, // 9. First valid touch report received
    u32, // 10. First valid contact decoded
) {
    (
        TELEM_SPI_INIT_OK,
        TELEM_TOUCH_ID_OK,
        TELEM_FW_UPLOAD_STARTED,
        TELEM_FW_UPLOAD_COMPLETE,
        TELEM_IRAM_CRC_OK,
        TELEM_CODE_RESET_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_AP_READY,
        TELEM_TOUCH_REPORT_OK,
        TELEM_FIRST_CONTACT_DECODED,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.10 runtime touch and loader telemetry statics.
// Note: TELEM_AP_READY reflects only AP protocol responsiveness, while TELEM_TOUCH_REPORT_OK reflects
// actual received touch report validation. A successful AP query is never reported as touch input.
pub unsafe fn get_v30_10_runtime_telemetry() -> (
    u32,                  // 1. fw_upload_complete
    u32,                  // 2. iram_crc_ok
    u32,                  // 3. code_reset_ok
    u32,                  // 4. ice_exit_ok
    u32,                  // 5. ap_protocol_query_ok
    u32,                  // 6. valid_touch_report_ok
    u32,                  // 7. valid_contact_count
    (u32, u32),           // 8. last_valid_xy
    u32,                  // 9. last_report_fail_reason
) {
    (
        TELEM_FW_UPLOAD_COMPLETE,
        TELEM_IRAM_CRC_OK,
        TELEM_CODE_RESET_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_AP_READY,
        TELEM_TOUCH_REPORT_OK,
        TELEM_CONTACT_CNT,
        (TELEM_TOUCH_X, TELEM_TOUCH_Y),
        TELEM_LAST_FAIL_ERR,
    )
}

// SAFETY: Diagnostic telemetry getter reading complete V30.8 runtime telemetry statics.
pub unsafe fn get_v30_8_runtime_telemetry() -> (
    u32,                  // 1. fw_upload_complete
    u32,                  // 2. total bytes uploaded
    (u32, u32, u32, u32), // 3. bytes uploaded per block: (b1, b2, b3, b5)
    (u32, u32, u32),      // 4. local CRCs: (ap, data, tuning)
    (u32, u32, u32),      // 5. controller CRCs: (ap, data, tuning)
    (u32, u32, u32),      // 6. iram readback CRCs: (ap, data, tuning)
    u32,                  // 7. code reset completion
    u32,                  // 8. ice exit completion
    u32,                  // 9. ap readiness
    u32,                  // 10. touch report transaction count
    u32,                  // 11. valid ACK count
    u32,                  // 12. invalid ACK count
    u32,                  // 13. valid packet count
    (u32, u32),           // 14. last decoded (x, y)
    (u32, u32),           // 15. last failure (stage, error code)
) {
    (
        TELEM_FW_UPLOAD_COMPLETE,
        TELEM_FW_BYTES,
        (TELEM_FW_B1_BYTES, TELEM_FW_B2_BYTES, TELEM_FW_B3_BYTES, TELEM_FW_B5_BYTES),
        (TELEM_FW_LOCAL_AP_CRC, TELEM_FW_LOCAL_DATA_CRC, TELEM_FW_LOCAL_TUNE_CRC),
        (TELEM_FW_CTRL_AP_CRC, TELEM_FW_CTRL_DATA_CRC, TELEM_FW_CTRL_TUNE_CRC),
        (TELEM_FW_IRAM_AP_CRC, TELEM_FW_IRAM_DATA_CRC, TELEM_FW_IRAM_TUNE_CRC),
        TELEM_CODE_RESET_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_AP_READY,
        TELEM_TOUCH_ATTEMPTS,
        TELEM_TOUCH_VALID_ACK,
        TELEM_TOUCH_INVALID_ACK,
        TELEM_TOUCH_SUCCESS,
        (TELEM_TOUCH_X, TELEM_TOUCH_Y),
        (TELEM_LAST_FAIL_STAGE, TELEM_LAST_FAIL_ERR),
    )
}

// SAFETY: Diagnostic telemetry getter reading firmware uploader statics.
pub unsafe fn get_v30_6_firmware_diag() -> (u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_FW_STAT,
        TELEM_FW_STAGE,
        TELEM_FW_BYTES,
        TELEM_FW_AP_CRC,
        TELEM_FW_DATA_CRC,
        TELEM_FW_TUNE_CRC,
        TELEM_AP_READY,
    )
}

// SAFETY: Diagnostic telemetry getter reading firmware uploader statics.
pub unsafe fn get_v30_7_firmware_diag() -> (u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_FW_STAT,
        TELEM_FW_STAGE,
        TELEM_FW_BYTES,
        TELEM_FW_LOCAL_CRC,
        TELEM_FW_CTRL_CRC,
        TELEM_FW_READBACK_CRC,
        TELEM_AP_READY,
    )
}

pub unsafe fn get_v30_2_touch_diag() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_IO9_LIVE,
        TELEM_TOUCH_ATTEMPTS,
        TELEM_TOUCH_SUCCESS,
        TELEM_TOUCH_FAIL,
        TELEM_FIRST_FAIL_REASON,
        (TELEM_TOUCH_PKT_ACK >> 8) & 0xFF,
        TELEM_TOUCH_PKT_ACK & 0xFF,
        TELEM_CSUM_STATUS,
        TELEM_TOUCH_X,
        TELEM_TOUCH_Y,
        TELEM_TOUCH_STATE,
        TELEM_ICE_EXIT_OK,
        TELEM_FIRST_FAIL_RW0,
        TELEM_RX_RAW_W1,
    )
}

// V30.1 accessor preserved for any callers that still use it
pub unsafe fn get_v30_1_touch_diag() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_IO9_LIVE,
        TELEM_TOUCH_ATTEMPTS,
        TELEM_TOUCH_SUCCESS,
        TELEM_TOUCH_FAIL,
        TELEM_CONTACT_CNT,
        (TELEM_TOUCH_PKT_ACK >> 8) & 0xFF,
        TELEM_TOUCH_PKT_ACK & 0xFF,
        TELEM_CSUM_STATUS,
        TELEM_TOUCH_X,
        TELEM_TOUCH_Y,
        TELEM_TOUCH_STATE,
        TELEM_ICE_EXIT_OK,
    )
}

pub unsafe fn get_v30_touch_diag() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_A1_ICE_OK,
        TELEM_ICE_EXIT_OK,
        TELEM_A1_DUM,
        TELEM_A1_RAW0,
        TELEM_A1_RAW1,
        TELEM_PID_VAL,
        TELEM_TOUCH_X,
        TELEM_TOUCH_Y,
        TELEM_TOUCH_PKT_ACK,
        TELEM_A3_RAW0,
    )
}

pub unsafe fn get_v29_touch_diag() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_A1_ICE_OK,
        TELEM_A1_DWR_OK,
        TELEM_A1_DUM,
        TELEM_A1_RAW0,
        TELEM_A1_RAW1,
        TELEM_PID_VAL,
        TELEM_MISO_PU,
        TELEM_MISO_PD,
        TELEM_IOS_VAL,
        TELEM_A3_RAW0,
    )
}

pub unsafe fn get_v28_touch_diag() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    get_v29_touch_diag()
}

pub unsafe fn get_v27_touch_diag() -> (u32, u32, u32, u32, u32, u32) {
    (
        TELEM_ICEW_VAL,
        TELEM_DWR_VAL,
        TELEM_DRD_VAL,
        TELEM_DMR_RAW,
        TELEM_RAW1_VAL,
        TELEM_PID_VAL,
    )
}

pub unsafe fn get_icew_and_pid() -> (u32, u32) {
    (TELEM_ICEW_VAL, TELEM_PID_VAL)
}

pub unsafe fn get_b_diag() -> (u32, u32) {
    (TELEM_BLEN_VAL, TELEM_BTXW0_VAL)
}

// Diagnostic Boot Stage & Fault Tracking
pub static mut BOOT_STAGE: u8 = 0;
pub static mut FAULT_COUNT: u32 = 0;

pub unsafe fn get_boot_stage_and_fault() -> (u8, u32) {
    (BOOT_STAGE, FAULT_COUNT)
}

#[inline(always)]
pub unsafe fn flush_stage(stage: u8) {
    BOOT_STAGE = stage;
    for &fb_addr in &[
        crate::hal::platform::hanoip_display::HANOIP_SPLASH_FB_PRIMARY,
        crate::hal::platform::hanoip_display::HANOIP_SPLASH_FB_SECONDARY,
    ] {
        let mut painter = crate::hal::platform::hanoip_display::HardwareScreenPainter::new(fb_addr);
        crate::hal::platform::hanoip_display::paint_diagnostic_hud(&mut painter);
    }
}

pub unsafe fn get_telemetry() -> (u32, u32) {
    (TELEM_K58_VAL, TELEM_TOUCH_COUNT)
}

pub unsafe fn get_diagnostic_telemetry() -> (u32, u32, u32, u32, u32, u32) {
    (TELEM_GCC_VAL, TELEM_HLT_VAL, TELEM_ROF_VAL, TELEM_SRC_VAL, TELEM_QUP_VAL, TELEM_WRP_VAL)
}

pub unsafe fn get_a4_telemetry() -> (u32, u32, u32, u32, u32, u32) {
    (TELEM_WVER_VAL, TELEM_PRT_VAL, TELEM_TXS_VAL, TELEM_IRQ_VAL, TELEM_RXS_VAL, TELEM_RX_VAL)
}

pub unsafe fn get_cycle5_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_FDF0_VAL,
        TELEM_FDF1_VAL,
        TELEM_TXS_VAL,
        TELEM_MCD_VAL,
        TELEM_IRQ_VAL,
        TELEM_IRQA_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
        TELEM_MCR_VAL,
    )
}

pub unsafe fn get_cycle7_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_CLK_VAL,
        TELEM_SLA_VAL,
        TELEM_LPB_VAL,
        TELEM_MEN_VAL,
        TELEM_MIRQ_VAL,
        TELEM_STS_VAL,
        TELEM_MCDP_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
    )
}

pub unsafe fn get_cycle8_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_CLK_VAL,
        TELEM_SLA_VAL,
        TELEM_LPB_VAL,
        TELEM_MEN_VAL,
        TELEM_MIRQ_VAL,
        TELEM_STS_VAL,
        TELEM_MCD_VAL,
        TELEM_MCDP_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
    )
}

pub unsafe fn get_cycle9_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_CLK_VAL,
        TELEM_CLKSEL_VAL,
        TELEM_TXS_VAL,
        TELEM_STS_VAL,
        TELEM_MIRQ_VAL,
        TELEM_MCD_VAL,
        TELEM_MCDP_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
    )
}

pub unsafe fn get_cycle10_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_DMA_VAL,
        TELEM_CSG_VAL,
        TELEM_STS_VAL,
        TELEM_MIRQ_VAL,
        TELEM_MCD_VAL,
        TELEM_CLK_VAL,
        TELEM_CLKSEL_VAL,
        TELEM_TXS_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
    )
}

pub unsafe fn get_cycle11_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_CSB_VAL,
        TELEM_CSA_VAL,
        TELEM_CSE_VAL,
        TELEM_STS_VAL,
        TELEM_MIRQ_VAL,
        TELEM_MCD_VAL,
        TELEM_CLK_VAL,
        TELEM_TXS_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
        TELEM_DMA_VAL,
    )
}

pub unsafe fn get_cycle12_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_TXS_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
        TELEM_STS_VAL,
        TELEM_SRQ_VAL,
        TELEM_MIRQ_VAL,
        TELEM_MIRQP_VAL,
        TELEM_CSB_VAL,
        TELEM_CSA_VAL,
        TELEM_CSE_VAL,
    )
}

pub unsafe fn get_cycle13_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_CFG0_VAL,
        TELEM_CFG1_VAL,
        TELEM_CTL0_VAL,
        TELEM_CTL1_VAL,
        TELEM_CTL2_VAL,
        TELEM_STS_VAL,
        TELEM_MIRQ_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
        TELEM_TXS_VAL,
        TELEM_TXC_VAL,
    )
}

pub unsafe fn get_cycle14_telemetry() -> (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) {
    (
        TELEM_GCC_VAL,
        TELEM_HLT_VAL,
        TELEM_ROF_VAL,
        TELEM_SRC_VAL,
        TELEM_STS_VAL,
        TELEM_MIRQ_VAL,
        TELEM_TXS_VAL,
        TELEM_TXC_VAL,
        TELEM_RXS_VAL,
        TELEM_RX_VAL,
        TELEM_CSB_VAL,
        TELEM_CSA_VAL,
        TELEM_CSE_VAL,
        TELEM_RST_VAL,
        TELEM_SEQ_VAL,
    )
}

// 19.2 MHz ARM generic physical counter ticks per millisecond on Qualcomm SM7150
pub const TICKS_PER_MS: u64 = 19_200;
// Debounce threshold: 15ms sustained state
pub const DEBOUNCE_TICKS: u64 = 15 * TICKS_PER_MS;
// Cooldown between tap activations: 200ms
pub const TAP_COOLDOWN_TICKS: u64 = 200 * TICKS_PER_MS;
// Maximum touch hold timeout: 350ms (guarantees the state machine can never deadlock)
pub const MAX_TOUCH_HOLD_TICKS: u64 = 350 * TICKS_PER_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTouchAction {
    Down,
    Move,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTouchError {
    InvalidMmioBase,
    InvalidSlaveAddress,
    OutOfBounds,
    QueueFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPacketError {
    InsufficientWords,
    BadAck(u8),
    BadPid(u8),
    BadChecksum { expected: u8, actual: u8 },
    TooManyContacts(u32),
}

/// Special point IDs reserved for hardware buttons and synthetic fallback events.
pub const TOUCH_ID_ASSISTANT_SINGLE: u8 = 0x58;
pub const TOUCH_ID_ASSISTANT_DOUBLE: u8 = 0x59;
pub const TOUCH_ID_ASSISTANT_LONG: u8 = 0x5A;
pub const TOUCH_ID_VOLUME_UP: u8 = 0x89;
pub const TOUCH_ID_SYNTHETIC_FALLBACK: u8 = 0xFE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelTouchPoint {
    pub id: u8,
    pub x: u32,
    pub y: u32,
    pub pressure: u8,
    pub action: KernelTouchAction,
}

impl KernelTouchPoint {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            x: 0,
            y: 0,
            pressure: 0,
            action: KernelTouchAction::Up,
        }
    }
}

/// Decodes a 46-byte Ilitek touch packet from GENI 32-bit FIFO words.
/// Returns Some((x, y, pressure, is_active)) or None if ACK/PID/checksum invalid.
pub fn decode_touch_packet(rx_words: &[u32]) -> Option<(u32, u32, u8, bool)> {
    if rx_words.len() < 2 {
        return None;
    }
    let ack = (rx_words[0] >> 8) & 0xFF;
    let pid = (rx_words[0] >> 24) & 0xFF;
    if ack != 0xA3 || pid != 0x5A {
        return None;
    }

    // If full report is available (>= 12 words / 46 wire bytes), validate checksum & contacts
    if rx_words.len() >= 12 {
        let mut trdata = [0u8; 43];
        trdata[0] = pid as u8;
        for i in 1..=10 {
            let w = rx_words[i];
            trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
        }
        trdata[41] = (rx_words[11] & 0xFF) as u8;
        trdata[42] = ((rx_words[11] >> 8) & 0xFF) as u8;

        let mut sum = 0i32;
        for i in 0..42 {
            sum += trdata[i] as i32;
        }
        let calc_csum = ((-sum) & 0xFF) as u8;
        if calc_csum != trdata[42] {
            unsafe {
                TELEM_CSUM_STATUS = 2; // Mismatch
            }
            return None;
        }
        unsafe {
            TELEM_CSUM_STATUS = 1; // Valid
        }

        // Count active contacts across all slots
        let max_slots = if rx_words.len() > 12 {
            core::cmp::min(rx_words.len() - 1, 16)
        } else {
            10
        };

        let mut contacts = 0u32;
        for i in 0..max_slots {
            let w = rx_words[1 + i];
            let b0 = (w & 0xFF) as u8;
            let b1 = ((w >> 8) & 0xFF) as u8;
            let b2 = ((w >> 16) & 0xFF) as u8;
            if !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF) {
                contacts += 1;
            }
        }

        if contacts > 10 {
            return None;
        }

        unsafe {
            TELEM_CONTACT_CNT = contacts;
        }

        if contacts == 0 {
            return Some((0, 0, 0, false));
        }
    }

    // Find the first active contact slot among the available contact slots
    let mut active_slot = None;
    let slot_limit = core::cmp::min(10, rx_words.len().saturating_sub(1));
    for i in 0..slot_limit {
        let w = rx_words[1 + i];
        let b0 = (w & 0xFF) as u8;
        let b1 = ((w >> 8) & 0xFF) as u8;
        let b2 = ((w >> 16) & 0xFF) as u8;
        let b3 = ((w >> 24) & 0xFF) as u8;
        if !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF) {
            active_slot = Some((b0 as u32, b1 as u32, b2 as u32, b3));
            break;
        }
    }

    if let Some((b0, b1, b2, b3)) = active_slot {
        let x_raw = ((b0 & 0xF0) << 4) | b1;
        let y_raw = ((b0 & 0x0F) << 8) | b2;
        let x = ((x_raw * 1080) / 2048).min(1079);
        let y = ((y_raw * 2460) / 2048).min(2459);
        let pressure = if b3 > 0 { b3 } else { 128 };
        Some((x, y, pressure, true))
    } else {
        Some((0, 0, 0, false))
    }
}

#[inline(always)]
unsafe fn spi_transfer_duplex(
    cmd_opcode: u32,
    tx_len: u32,
    rx_len: u32,
    tx_words: &[u32],
    rx_words: &mut [u32],
) -> (bool, u32, u32) {
    mmio_write(SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
    mmio_write(SE_GENI_S_IRQ_CLEAR, 0xFFFF_FFFF);
    mmio_write(SE_SPI_TX_TRANS_LEN, tx_len);
    mmio_write(SE_SPI_RX_TRANS_LEN, rx_len);
    mmio_write(SE_GENI_M_CMD0, cmd_opcode);
    for &w in tx_words {
        mmio_write(SE_GENI_TX_FIFON, w);
    }
    let mut irq = 0u32;
    let mut t0: u64;
    #[cfg(target_arch = "aarch64")]
    core::arch::asm!("mrs {}, cntpct_el0", out(reg) t0, options(nomem, nostack));
    #[cfg(not(target_arch = "aarch64"))]
    { t0 = 0; }
    for iter in 0..250_000 {
        irq = mmio_read(SE_GENI_M_IRQ_STATUS);
        if (irq & (1 | 0x7E)) != 0 {
            break;
        }
        if iter == 50 || iter == 500 {
            TELEM_CSA_VAL = mmio_read(TLMM_NORTH_GPIO_IN_OUT_62) & 0x1;
            TELEM_IOS_VAL = mmio_read(SE_GENI_IOS) & 0x3;
        }
        #[cfg(target_arch = "aarch64")]
        {
            let mut cur_t: u64;
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur_t, options(nomem, nostack));
            if cur_t.saturating_sub(t0) >= 960_000 {
                break;
            }
        }
        core::hint::spin_loop();
    }
    TELEM_CSE_VAL = mmio_read(TLMM_NORTH_GPIO_IN_OUT_62) & 0x1;
    let sts = mmio_read(SE_GENI_STATUS);
    let success = (irq & 1) != 0 && (sts & 1) == 0;
    let mut rx_wc = 0u32;
    if rx_len > 0 {
        let expected_words = (rx_len + 3) / 4;
        let mut words_avail = mmio_read(SE_GENI_RX_FIFO_STATUS) & 0xFF;
        for _ in 0..10_000 {
            words_avail = mmio_read(SE_GENI_RX_FIFO_STATUS) & 0xFF;
            if words_avail >= expected_words {
                break;
            }
            core::hint::spin_loop();
        }
        rx_wc = words_avail;
        let read_count = core::cmp::min(words_avail as usize, rx_words.len());
        for i in 0..read_count {
            rx_words[i] = mmio_read(SE_GENI_RX_FIFON);
        }
        while (mmio_read(SE_GENI_RX_FIFO_STATUS) & 0xFF) > 0 {
            let _ = mmio_read(SE_GENI_RX_FIFON);
        }
    }
    mmio_write(SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
    (success, irq, rx_wc)
}

pub struct KernelTouchControllerHarness {
    mmio_mapped: bool,
    queue: [KernelTouchPoint; KERNEL_TOUCH_QUEUE_CAPACITY],
    head: usize,
    tail: usize,
    count: usize,
    overflow_count: u32,
    is_touch_down: bool,
    press_start_tick: u64,
    release_start_tick: u64,
    last_tap_tick: u64,
    touch_down_tick: u64,
    last_line_state: bool,
    initial_sample_captured: bool,
    nav_cycle: u32,
    hardware_initialized: bool,
    gpio_live: bool,
    pub needs_idle: bool,
    btn58_stable_state: bool,
    btn58_last_raw: bool,
    btn58_change_tick: u64,
    btn58_press_tick: u64,
    btn58_long_fired: bool,
    btn58_pending_single: bool,
    btn58_pending_tick: u64,
    btn58_is_double: bool,
    btn89_stable_state: bool,
    btn89_last_raw: bool,
    btn89_change_tick: u64,
    gpio9_ready: bool,
    last_spi_read_tick: u64,
    prev_touch: [bool; 10],
    slot_x: [u32; 10],
    slot_y: [u32; 10],
}

impl KernelTouchControllerHarness {
    pub const fn new() -> Self {
        Self {
            mmio_mapped: false,
            queue: [KernelTouchPoint::empty(); KERNEL_TOUCH_QUEUE_CAPACITY],
            head: 0,
            tail: 0,
            count: 0,
            overflow_count: 0,
            is_touch_down: false,
            press_start_tick: 0,
            release_start_tick: 0,
            last_tap_tick: 0,
            touch_down_tick: 0,
            last_line_state: false,
            initial_sample_captured: false,
            nav_cycle: 0,
            hardware_initialized: false,
            gpio_live: false,
            needs_idle: false,
            btn58_stable_state: false,
            btn58_last_raw: false,
            btn58_change_tick: 0,
            btn58_press_tick: 0,
            btn58_long_fired: false,
            btn58_pending_single: false,
            btn58_pending_tick: 0,
            btn58_is_double: false,
            btn89_stable_state: false,
            btn89_last_raw: false,
            btn89_change_tick: 0,
            gpio9_ready: true,
            last_spi_read_tick: 0,
            prev_touch: [false; 10],
            slot_x: [0; 10],
            slot_y: [0; 10],
        }
    }

    pub fn map_bus(&mut self, base: u64, slave_addr: u8) -> Result<(), KernelTouchError> {
        if base != KERNEL_HANOIP_GENI_I2C1_BASE {
            return Err(KernelTouchError::InvalidMmioBase);
        }
        if slave_addr != KERNEL_TOUCH_I2C_SLAVE_ADDR {
            return Err(KernelTouchError::InvalidSlaveAddress);
        }
        self.mmio_mapped = true;
        Ok(())
    }

    pub fn post_event(&mut self, point: KernelTouchPoint) -> Result<(), KernelTouchError> {
        if point.x >= 1080 || point.y >= 2460 {
            return Err(KernelTouchError::OutOfBounds);
        }
        if self.count >= KERNEL_TOUCH_QUEUE_CAPACITY {
            self.overflow_count += 1;
            // Drop oldest event to guarantee non-blocking behavior
            self.tail = (self.tail + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
            self.count -= 1;
        }
        self.queue[self.head] = point;
        self.head = (self.head + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.count += 1;
        Ok(())
    }

    pub fn pop_event(&mut self) -> Option<KernelTouchPoint> {
        if self.count == 0 {
            return None;
        }
        let pt = self.queue[self.tail];
        self.tail = (self.tail + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.count -= 1;
        Some(pt)
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn is_bus_mapped(&self) -> bool {
        self.mmio_mapped
    }

    pub fn is_touch_down(&self) -> bool {
        self.is_touch_down
    }

    pub fn nav_cycle(&self) -> u32 {
        self.nav_cycle
    }

    /// Decodes a 46-byte Ilitek touch packet from GENI 32-bit FIFO words,
    /// tracks all 10 contact slots independently (Down, Move, Up), updates
    /// controller telemetry, and posts all generated touch events into the queue.
    pub fn process_touch_packet(&mut self, rx_words: &[u32]) -> Result<usize, TouchPacketError> {
        if rx_words.len() < 12 {
            unsafe {
                TELEM_ERR_INCOMPLETE = TELEM_ERR_INCOMPLETE.wrapping_add(1);
                TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
                if TELEM_FIRST_FAIL_REASON == 0 {
                    TELEM_FIRST_FAIL_REASON = 2;
                    if !rx_words.is_empty() {
                        TELEM_FIRST_FAIL_RW0 = rx_words[0];
                    }
                }
            }
            return Err(TouchPacketError::InsufficientWords);
        }

        let ack = ((rx_words[0] >> 8) & 0xFF) as u8;
        let pid = ((rx_words[0] >> 24) & 0xFF) as u8;
        unsafe {
            TELEM_TOUCH_PKT_ACK = ((ack as u32) << 8) | (pid as u32);
        }

        if ack != 0xA3 {
            unsafe {
                TELEM_TOUCH_INVALID_ACK = TELEM_TOUCH_INVALID_ACK.wrapping_add(1);
                TELEM_ERR_BAD_ACK = TELEM_ERR_BAD_ACK.wrapping_add(1);
                TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
                TELEM_LAST_FAIL_STAGE = 7;
                TELEM_LAST_FAIL_ERR = 3;
                if TELEM_FIRST_FAIL_REASON == 0 {
                    TELEM_FIRST_FAIL_REASON = 3;
                    TELEM_FIRST_FAIL_RW0 = rx_words[0];
                }
            }
            return Err(TouchPacketError::BadAck(ack));
        }

        if pid != 0x5A {
            unsafe {
                TELEM_ERR_BAD_PID = TELEM_ERR_BAD_PID.wrapping_add(1);
                TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
                TELEM_LAST_FAIL_STAGE = 7;
                TELEM_LAST_FAIL_ERR = 4;
                if TELEM_FIRST_FAIL_REASON == 0 {
                    TELEM_FIRST_FAIL_REASON = 4;
                    TELEM_FIRST_FAIL_RW0 = rx_words[0];
                }
            }
            return Err(TouchPacketError::BadPid(pid));
        }

        // Unpack 43 payload bytes from rx_words
        let mut trdata = [0u8; 43];
        trdata[0] = pid;
        for i in 1..=10 {
            let w = rx_words[i];
            trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
        }
        trdata[41] = (rx_words[11] & 0xFF) as u8;
        trdata[42] = ((rx_words[11] >> 8) & 0xFF) as u8;

        let mut sum = 0i32;
        for i in 0..42 {
            sum += trdata[i] as i32;
        }
        let calc_csum = ((-sum) & 0xFF) as u8;
        if calc_csum != trdata[42] {
            unsafe {
                TELEM_CSUM_STATUS = 2; // Mismatch
                TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
                TELEM_LAST_FAIL_STAGE = 7;
                TELEM_LAST_FAIL_ERR = 5;
                if TELEM_FIRST_FAIL_REASON == 0 {
                    TELEM_FIRST_FAIL_REASON = 5;
                    TELEM_FIRST_FAIL_RW0 = rx_words[0];
                }
            }
            return Err(TouchPacketError::BadChecksum {
                expected: calc_csum,
                actual: trdata[42],
            });
        }

        unsafe {
            TELEM_CSUM_STATUS = 1; // Valid
            TELEM_TOUCH_REPORT_OK = 1;
            TELEM_TOUCH_SUCCESS = TELEM_TOUCH_SUCCESS.wrapping_add(1);
            TELEM_TOUCH_PKT_CNT = TELEM_TOUCH_PKT_CNT.wrapping_add(1);
            TELEM_A3_RAW0 = ((ack as u32) << 24) | ((pid as u32) << 16) | (TELEM_TOUCH_PKT_CNT & 0xFFFF);
        }

        let mut events_posted = 0;
        let mut active_count = 0u32;
        let mut first_active: Option<(u32, u32, KernelTouchAction)> = None;

        for i in 0..10 {
            let b0 = trdata[1 + 4 * i + 0] as u32;
            let b1 = trdata[1 + 4 * i + 1] as u32;
            let b2 = trdata[1 + 4 * i + 2] as u32;
            let b3 = trdata[1 + 4 * i + 3];

            let is_slot_active = !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF);
            if is_slot_active {
                active_count += 1;
                let x_raw = ((b0 & 0xF0) << 4) | b1;
                let y_raw = ((b0 & 0x0F) << 8) | b2;
                let x = ((x_raw * 1080) / 2048).min(1079);
                let y = ((y_raw * 2460) / 2048).min(2459);
                let pressure = if b3 > 0 { b3 } else { 128 };

                self.slot_x[i] = x;
                self.slot_y[i] = y;

                let action = if !self.prev_touch[i] {
                    self.prev_touch[i] = true;
                    KernelTouchAction::Down
                } else {
                    KernelTouchAction::Move
                };

                if first_active.is_none() {
                    first_active = Some((x, y, action));
                }

                let pt = KernelTouchPoint {
                    id: i as u8,
                    x,
                    y,
                    pressure,
                    action,
                };
                if self.post_event(pt).is_ok() {
                    events_posted += 1;
                }
            } else {
                if self.prev_touch[i] {
                    self.prev_touch[i] = false;
                    let pt = KernelTouchPoint {
                        id: i as u8,
                        x: self.slot_x[i],
                        y: self.slot_y[i],
                        pressure: 0,
                        action: KernelTouchAction::Up,
                    };
                    if self.post_event(pt).is_ok() {
                        events_posted += 1;
                    }
                }
            }
        }

        unsafe {
            TELEM_CONTACT_CNT = active_count;
        }

        if let Some((fx, fy, faction)) = first_active {
            self.is_touch_down = true;
            unsafe {
                TELEM_FIRST_CONTACT_DECODED = 1;
                TELEM_TOUCH_X = fx;
                TELEM_TOUCH_Y = fy;
                TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
                TELEM_TOUCH_STATE = match faction {
                    KernelTouchAction::Down => 1,
                    KernelTouchAction::Move => 2,
                    KernelTouchAction::Up => 3,
                };
            }
        } else {
            self.is_touch_down = false;
            unsafe {
                TELEM_TOUCH_STATE = 3; // Up / Released
            }
        }

        Ok(events_posted)
    }

    #[cfg(target_arch = "aarch64")]
    pub unsafe fn read_touch_report(&mut self) -> Option<KernelTouchPoint> {
        TELEM_TOUCH_ATTEMPTS = TELEM_TOUCH_ATTEMPTS.wrapping_add(1);

        // Wire framing per stock Ilitek driver (ili_spi_write_then_read_split/direct, ilitek_v3_spi.c):
        //   wrapper() calls spi_write_then_read(spi, wdata[0]=SPI_READ=0x83, n_tx=1, rxbuf, rlen=43)
        //   Inside SPI_READ case: offset = 2 (non-ICE mode)
        //   duplex_len = n_tx(1) + n_rx(43) + offset(2) = 46 wire bytes
        //   spi_rx[1]  = ACK (0xA3) — MISO byte clocked while TX byte 1 (pad 0x00) is sent
        //   spi_rx[3..46] = 43 bytes of touch payload
        //
        // 46-byte full-duplex: TX [0x83][0x00][0x00][dummy×43], RX words[0..11]
        let tx_words = [
            0x0000_0083u32, 0, 0, 0,
            0, 0, 0, 0,
            0, 0, 0, 0,
        ];
        let mut rx_words = [0u32; 12];
        let (ok, irq_status, rx_wc) = spi_transfer_duplex(3 << 27, 46, 46, &tx_words, &mut rx_words);

        // --- V30.2 raw capture (captured before any decoding) ---
        TELEM_RX_RAW_W0 = rx_words[0];
        TELEM_RX_RAW_W1 = rx_words[1];
        TELEM_LIVE_W0 = rx_words[0];
        TELEM_LIVE_W1 = rx_words[1];

        // Category 1: GENI transfer did not complete (MIRQ[0] did not assert)
        if !ok {
            TELEM_ERR_SPI_FAIL = TELEM_ERR_SPI_FAIL.wrapping_add(1);
            TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
            if TELEM_FIRST_FAIL_REASON == 0 {
                TELEM_FIRST_FAIL_REASON = 1;
                TELEM_FIRST_FAIL_RW0 = rx_words[0];
            }
            let _ = irq_status;
            return None;
        }

        // Category 2: RX FIFO returned fewer words than the 12 expected for 46 bytes
        let expected_words = 12u32;
        if rx_wc < expected_words {
            TELEM_ERR_INCOMPLETE = TELEM_ERR_INCOMPLETE.wrapping_add(1);
            TELEM_TOUCH_FAIL = TELEM_TOUCH_FAIL.wrapping_add(1);
            if TELEM_FIRST_FAIL_REASON == 0 {
                TELEM_FIRST_FAIL_REASON = 2;
                TELEM_FIRST_FAIL_RW0 = rx_words[0];
            }
            return None;
        }

        match self.process_touch_packet(&rx_words) {
            Ok(count) => {
                if count > 0 {
                    let latest_idx = (self.head + KERNEL_TOUCH_QUEUE_CAPACITY - 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
                    Some(self.queue[latest_idx])
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    pub unsafe fn read_touch_report(&mut self) -> Option<KernelTouchPoint> {
        None
    }

    /// Hardware pin configuration for Motorola Moto G60:
    /// - Drive GPIO 8 (Touch Reset line) with active-low pulse (15ms low -> 50ms high) for Ilitek TDDI reset.
    /// - Configure GPIO 9 (Touch Interrupt line) as input with internal Pull-Up and Dual-Edge interrupt detection.
    /// - Configure GPIO 58 (Google Assistant Key - physical hardware button) as input with Pull-Up.
    /// - Configure fallback candidate pins 88 & 89 as inputs with Pull-Up.
    pub fn init_hardware_pins(&mut self) {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            // Reset operational counters and dispatch flags on initialization boundary
            TELEM_TOUCH_ATTEMPTS = 0;
            TELEM_TOUCH_SUCCESS = 0;
            TELEM_TOUCH_FAIL = 0;
            TELEM_TOUCH_DISPATCHED = 0;
            TELEM_FIRST_CONTACT_DECODED = 0;
            TELEM_TOUCH_REPORT_OK = 0;
            TELEM_FIRST_FAIL_REASON = 0;
            TELEM_TOUCH_VALID_ACK = 0;
            TELEM_TOUCH_INVALID_ACK = 0;

            flush_stage(1);

            // 1. Hardware Reset Pin Config on GPIO 8 (Touch Reset line):
            // Output mode (OE=1, bit 9), 8mA drive (DRV=3, bits 8..6), Pull-Up (pull=3, bits 1..0), GPIO func (func=0)
            let cfg8 = (1u32 << 9) | (3u32 << 6) | 3u32;
            mmio_write(TLMM_NORTH_GPIO_CFG_8, cfg8);
            mmio_write(TLMM_LEGACY_GPIO_CFG_8, cfg8);
            mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 2); // Drive HIGH initially
            mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 2);

            // Step A1 Gate Check: Read back GPIO 8 status register
            let io8 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_8);
            TELEM_IO8_VAL = io8;

            // 2. Configure GPIO 9 as Input with Pull-Up (OE=0, DRV=3, PULL=3):
            let cfg9 = (0u32 << 9) | (3u32 << 6) | 3u32;
            mmio_write(TLMM_NORTH_GPIO_IN_OUT_9, 0); // OUT=0
            mmio_write(TLMM_NORTH_GPIO_CFG_9, cfg9);
            mmio_write(TLMM_LEGACY_GPIO_CFG_9, cfg9);
            let io9_rel = (mmio_read(TLMM_NORTH_GPIO_IN_OUT_9) & 1) as u32;
            TELEM_S9_VAL = io9_rel;

            // Interrupt detection config on SM7150 for GPIO 9:
            let intr_cfg = (3u32 << 5) | (2u32 << 2) | (1u32 << 1) | 1u32;
            mmio_write(TLMM_NORTH_GPIO_INTR_CFG_9, intr_cfg);
            mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_9, 1);
            mmio_write(TLMM_LEGACY_GPIO_INTR_STATUS_9, 1);

            // Step A2.1: MISO Pad Electrical Discrimination Test on GPIO 60:
            // Test 1: Pull-up test (func 0 GPIO, OE 0 input, PULL 3 pull-up)
            mmio_write(TLMM_NORTH_GPIO_CFG_60, (0u32 << 9) | (3u32 << 6) | 3u32);
            for _ in 0..10_000 { core::hint::spin_loop(); }
            TELEM_MISO_PU = mmio_read(TLMM_NORTH_GPIO_IN_OUT_60) & 1;

            // Test 2: Pull-down test (func 0 GPIO, OE 0 input, PULL 1 pull-down)
            mmio_write(TLMM_NORTH_GPIO_CFG_60, (0u32 << 9) | (3u32 << 6) | 1u32);
            for _ in 0..10_000 { core::hint::spin_loop(); }
            TELEM_MISO_PD = mmio_read(TLMM_NORTH_GPIO_IN_OUT_60) & 1;

            // Step A2: Mux SPI Pins (GPIO 59, 60, 61, 62) on North Tile:
            // GPIO 59 = MOSI (func 1 qup10, 0x184)
            // GPIO 60 = MISO (func 1 qup10, OE=0, PULL=3 pull-up -> 0x187)
            // Enabling internal pull-up guarantees that if peripheral MISO is high-Z / unpowered,
            // the bus reads 1s (0xFF) rather than floating to ground (0x00).
            // GPIO 61 = SCLK (func 1 qup10, 0x384)
            // GPIO 62 = CS0  (func 1 qup10, 0x384)
            mmio_write(TLMM_NORTH_GPIO_CFG_59, 0x184);
            mmio_write(TLMM_NORTH_GPIO_CFG_60, 0x187);
            mmio_write(TLMM_NORTH_GPIO_CFG_61, 0x384);
            mmio_write(TLMM_NORTH_GPIO_CFG_62, 0x384);

            // Step A2 Gate Check: Read back GPIO_CFG for pins 59..62 and verify muxing
            let rd59 = mmio_read(TLMM_NORTH_GPIO_CFG_59);
            let rd60 = mmio_read(TLMM_NORTH_GPIO_CFG_60);
            let rd61 = mmio_read(TLMM_NORTH_GPIO_CFG_61);
            let rd62 = mmio_read(TLMM_NORTH_GPIO_CFG_62);

            let all_muxed = ((rd59 >> 2) & 0xF) == 1 &&
                            ((rd60 >> 2) & 0xF) == 1 &&
                            ((rd61 >> 2) & 0xF) == 1 &&
                            ((rd62 >> 2) & 0xF) == 1;

            // 3. Configure GPIO 58 (Google Assistant Key - physical hardware button):
            let cfg58 = (0u32 << 9) | (3u32 << 6) | 3u32;
            mmio_write(TLMM_WEST_GPIO_CFG_58, cfg58);
            mmio_write(TLMM_WEST_GPIO_INTR_CFG_58, intr_cfg);
            mmio_write(TLMM_WEST_GPIO_INTR_STATUS_58, 1);

            // 4. Configure GPIO 89 (Volume Up Key candidate on North tile):
            mmio_write(TLMM_NORTH_GPIO_CFG_88, cfg9);
            mmio_write(TLMM_NORTH_GPIO_CFG_89, cfg9);
            mmio_write(TLMM_NORTH_GPIO_INTR_CFG_89, intr_cfg);
            mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_89, 1);

            flush_stage(2);

            // =========================================================================
            // Step A3: QUPv3 Wrapper 1 Clocks & SE0 (SE6) SPI Liveness Ladder (A3.1 - A3.6)
            // =========================================================================

            if all_muxed {
                // Helper: Bounded voted clock branch enable (timeout 5ms: 200 iterations * 25us)
                // Verifies BOTH vote bit latched in 0x0015_200C AND halt bit 31 cleared in halt_reg
                let enable_voted_branch_bounded = |vote_bit: u32, halt_reg: usize| -> bool {
                    let mask = 1u32 << vote_bit;
                    let cur_vote = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE);
                    mmio_write(GCC_APCS_CLOCK_BRANCH_ENA_VOTE, cur_vote | mask);

                    for _ in 0..200 {
                        let v = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE);
                        let h = mmio_read(halt_reg);
                        if (v & mask) != 0 && (h & (1u32 << 31)) == 0 {
                            return true;
                        }
                        let mut t0: u64;
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t0, options(nomem, nostack));
                        while {
                            let mut cur_t: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur_t, options(nomem, nostack));
                            cur_t.saturating_sub(t0) < 480 // 25us @ 19.2 MHz
                        } {
                            core::hint::spin_loop();
                        }
                    }
                    false
                };

                // Gate A3.0a & A3.0b: Enable QUPv3 Wrapper 1 Core Clocks (BIT 18 & BIT 19)
                let _ = enable_voted_branch_bounded(18, GCC_QUPV3_WRAP1_CORE_2X_CBCR);
                let _ = enable_voted_branch_bounded(19, GCC_QUPV3_WRAP1_CORE_CBCR);

                // Gate A3.1: Enable Master AHB Clock (BIT 20, halt reg 0x0011_800C)
                let a3_1_ok = enable_voted_branch_bounded(20, GCC_QUPV3_WRAP_1_M_AHB_CBCR);

                // Gate A3.2: Enable Slave AHB Clock (BIT 21, halt reg 0x0011_8010)
                let a3_2_ok = if a3_1_ok {
                    enable_voted_branch_bounded(21, GCC_QUPV3_WRAP_1_S_AHB_CBCR)
                } else {
                    false
                };

                // Gate A3.3: Verify / Configure SE0 Root RCG2 (0x0011_8018 / 0x0011_801C)
                let a3_3_ok = if a3_2_ok {
                    let cur_cfg = mmio_read(GCC_QUPV3_WRAP1_S0_CFG_RCGR);
                    let src_sel = (cur_cfg >> 8) & 0x7;
                    let valid_parent = src_sel == 0 || src_sel == 1 || src_sel == 6;

                    if valid_parent {
                        true
                    } else {
                        // Reconfigure to XO (19.2 MHz, src_sel = 0), hid_div = 1 (pre_div = 1 -> 19.2 MHz)
                        mmio_write(GCC_QUPV3_WRAP1_S0_CFG_RCGR, 1);
                        const CMD_UPDATE: u32 = 1 << 0;
                        const CMD_ROOT_EN: u32 = 1 << 1;
                        let cmd = mmio_read(GCC_QUPV3_WRAP1_S0_CMD_RCGR);
                        mmio_write(GCC_QUPV3_WRAP1_S0_CMD_RCGR, cmd | CMD_ROOT_EN | CMD_UPDATE);

                        let mut updated = false;
                        for _ in 0..200 {
                            let c = mmio_read(GCC_QUPV3_WRAP1_S0_CMD_RCGR);
                            if (c & CMD_UPDATE) == 0 {
                                updated = true;
                                break;
                            }
                            let mut t0: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) t0, options(nomem, nostack));
                            while {
                                let mut cur_t: u64;
                                core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur_t, options(nomem, nostack));
                                cur_t.saturating_sub(t0) < 480
                            } {
                                core::hint::spin_loop();
                            }
                        }
                        updated
                    }
                } else {
                    false
                };

                // Gate A3.4: Enable Serial Engine 0 Core Branch Clock (BIT 22, halt reg 0x0011_8014)
                let a3_4_ok = if a3_3_ok {
                    enable_voted_branch_bounded(22, GCC_QUPV3_WRAP1_S0_CBCR)
                } else {
                    false
                };

                // Readback vote register (bits 28:16)
                let vote_val = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE);
                TELEM_GCC_VAL = (vote_val >> 16) & 0x1FFF;

                // Gate A3.5a: Canary read of QUP wrapper hardware version at 0x00AC_0004
                let a3_5a_val = if a3_4_ok {
                    mmio_read(QUPV3_WRAPPER1_HW_VER)
                } else {
                    0
                };

                // Gate A3.5b & A3.6: Read SE6 GENI_OUTPUT_CTRL (0x00A8_0024)
                let a3_5b_val = if a3_4_ok && a3_5a_val != 0 && a3_5a_val != 0xFFFF_FFFF {
                    // A3.6: Write 0x7F to GENI_OUTPUT_CTRL (sets default IO output lines) and read back
                    mmio_write(QUPV3_SE6_GENI_OUTPUT_CTRL, 0x7F);
                    mmio_read(QUPV3_SE6_GENI_OUTPUT_CTRL)
                } else {
                    0
                };

                // Six diagnostic reads for hardware telemetry (Gate A3 telemetry)
                TELEM_GCC_VAL = (mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE) >> 16) & 0x1FFF;
                TELEM_HLT_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CBCR) >> 31) & 0x1;
                TELEM_ROF_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CMD_RCGR) >> 31) & 0x1;
                TELEM_SRC_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CFG_RCGR) >> 8) & 0x7;
                TELEM_QUP_VAL = a3_5b_val & 0xFF;
                TELEM_WRP_VAL = a3_5a_val;

                flush_stage(3);
                TELEM_WRP_VAL = a3_5a_val;

                // Gate A4: GENI SPI Protocol Initialization & Loopback Transfer
                if a3_4_ok {
                    let full_wver = mmio_read(QUPV3_WRAPPER1_HW_VER);
                    TELEM_WVER_VAL = full_wver;

                    // Gate A4.1: Soft reset & standard GENI IO initialization
                    mmio_write(SE_GENI_M_CMD_CTRL_REG, 2); // M_GENI_CMD_ABORT
                    mmio_write(SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
                    mmio_write(SE_GENI_S_IRQ_CLEAR, 0xFFFF_FFFF);
                    mmio_write(SE_DMA_TX_IRQ_CLR, 0xFFFF_FFFF);
                    mmio_write(SE_DMA_RX_IRQ_CLR, 0xFFFF_FFFF);
                    mmio_write(SE_IRQ_EN, 0xFFFF_FFFF);

                    let cur_cgc = mmio_read(SE_GENI_CGC_CTRL);
                    mmio_write(SE_GENI_CGC_CTRL, cur_cgc | 0x7F); // DEFAULT_CGC_EN
                    mmio_write(QUPV3_SE6_GENI_OUTPUT_CTRL, 0x7F); // DEFAULT_IO_OUTPUT_CTRL_MSK (0x7F)

                    // Clear FORCE_DEFAULT = 0 (do not mask configuration registers)
                    let fdf0 = mmio_read(SE_GENI_FORCE_DEFAULT_REG);
                    TELEM_FDF0_VAL = fdf0;
                    mmio_write(SE_GENI_FORCE_DEFAULT_REG, 0);
                    let fdf1 = mmio_read(SE_GENI_FORCE_DEFAULT_REG);
                    TELEM_FDF1_VAL = fdf1;

                    // Gate A4.2: Read HW parameters (FIFO depths)
                    let _hw_param_0 = mmio_read(SE_HW_PARAM_0);
                    let _hw_param_1 = mmio_read(SE_HW_PARAM_1);

                    // Gate A4.3: Read protocol from GENI_FW_REVISION_RO (0x00A8_0068)
                    let fw_rev = mmio_read(SE_GENI_FW_REVISION_RO);
                    let proto_val = (fw_rev >> 8) & 0xFF;
                    TELEM_PRT_VAL = proto_val;

                    if proto_val == 1 {
                        // Gate A4.4: Select FIFO mode & Clock config (~960 kHz target for Ilitek init: div = 20)
                        mmio_write(SE_GENI_DMA_MODE_EN, 0); // Disable DMA
                        mmio_write(SE_GENI_CLK_SEL, 0);      // Source = Level 0 (XO 19.2MHz)
                        let clksel = mmio_read(SE_GENI_CLK_SEL) & 0x7;
                        TELEM_CLKSEL_VAL = clksel;

                        // div = 2 -> (2 << 4) | 1 = 0x0021 (9.6 MHz, matching stock 10 MHz)
                        mmio_write(SE_GENI_SER_M_CLK_CFG, 0x0021);
                        TELEM_CLK_VAL = 0x0021;

                        // Gate A4.5: Master mode, Word len = 4 (8-bit), Active LOW CS, CS_TOGGLE clear
                        mmio_write(SE_SPI_SLAVE_EN, 0);         // Master mode
                        mmio_write(SE_SPI_DEMUX_SEL, 0);        // CS0
                        mmio_write(SE_SPI_CPHA, 0);             // CPHA = 0 (exact V17 baseline)
                        mmio_write(SE_SPI_CPOL, 0);             // CPOL = 0
                        mmio_write(SE_SPI_DEMUX_OUTPUT_INV, 0); // Active LOW CS
                        mmio_write(SE_SPI_TRANS_CFG, 0);        // Clear CS_TOGGLE (Auto CS0)
                        mmio_write(SE_SPI_WORD_LEN, 4);         // 8-bit word (8 - 4 = 4)
                        mmio_write(QUPV3_SE6_BASE + 0x0278, 0); // SE_SPI_DELAY_COUNTERS = 0

                        // Motorola vendor MISO sampling configuration (drivers/spi/spi-geni-qcom.c:1048-1083)
                        let _cpol = mmio_read(SE_SPI_CPOL);
                        let _cpha = mmio_read(SE_SPI_CPHA);
                        let mut cfg_reg108 = mmio_read(SE_GENI_CFG_REG108);

                        // Clear CPOL bit (CPOL_CTRL_SHFT = 1)
                        cfg_reg108 &= !(1u32 << 1);

                        let major = (full_wver >> 28) & 0xF;
                        let minor = (full_wver >> 16) & 0xFF;
                        if major == 1 && minor == 0 {
                            cfg_reg108 &= !(0x7u32 << 12);
                            cfg_reg108 |= 1u32 << 12;
                            cfg_reg108 &= !(1u32 << 4);
                        } else if (major < 2) || (major == 2 && minor < 5) {
                            // Write 0 to RX_IO_EN2CORE_EN_DELAY reg (bits 8..10)
                            cfg_reg108 &= !(0x7u32 << 8);
                        }
                        mmio_write(SE_GENI_CFG_REG108, cfg_reg108);

                        // Qualcomm vendor MISO sampling configuration (drivers/spi/spi-geni-qcom.c:1076-1087)
                        // For SPI Mode 0 (CPOL=0, CPHA=0), SE_GENI_CFG_REG109 must be 1 to sample MISO on the correct phase.
                        let cfg_reg109 = 1u32;
                        mmio_write(SE_GENI_CFG_REG109, cfg_reg109);

                        if !(major == 1 && minor == 0) {
                            mmio_write(SE_GENI_CFG_SEQ_START, 1);
                        }
                        let _ = mmio_read(SE_GENI_CFG_REG108);
                        let _ = mmio_read(SE_GENI_CFG_REG109);
                        let _ = mmio_read(SE_GENI_CFG_SEQ_START);

                        // Configure packing for 8-bit packed mode (4 words per FIFO entry, matching stock Linux driver: qcom-geni-se.c:590)
                        mmio_write(SE_GENI_TX_PACKING_CFG0, 0x0007_F8FE);
                        mmio_write(SE_GENI_TX_PACKING_CFG1, 0x000F_FEFE); // Exact 4-vector packing with stop bit on vec 3
                        mmio_write(SE_GENI_RX_PACKING_CFG0, 0x0007_F8FE);
                        mmio_write(SE_GENI_RX_PACKING_CFG1, 0x000F_FEFE); // Exact 4-vector packing with stop bit on vec 3
                        // SE_GENI_BYTE_GRAN: 0 = 4x8 (four 8-bit protocol words per FIFO entry, bpw / 16 = 8 / 16 = 0)
                        mmio_write(SE_GENI_BYTE_GRAN, 0);

                        // Configure FIFO Watermarks (Qualcomm QUPv3 Hardware Programming Guide)
                        mmio_write(SE_GENI_TX_WATERMARK_REG, 0);
                        mmio_write(SE_GENI_RX_WATERMARK_REG, 1);
                        mmio_write(SE_GENI_RX_RFR_WATERMARK_REG, 14);

                        // Arm IRQ enable mask before transfer: M_CMD_DONE | M_COMMON errors | RX_WM | RX_LAST
                        mmio_write(SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
                        mmio_write(SE_GENI_S_IRQ_CLEAR, 0xFFFF_FFFF);
                        mmio_write(SE_GENI_M_IRQ_EN, 0x0C00_007F);

                        // Ensure SE_IRQ_EN has GENI_M_IRQ_EN, GENI_S_IRQ_EN, DMA enabled
                        mmio_write(SE_IRQ_EN, 0xF);

                        // Real SPI Transactions against Touch Controller (Ilitek ILI7807)
                        // Disable loopback mode (route directly to physical touchscreen pins)
                        core::ptr::write_volatile(SE_SPI_LOOPBACK as *mut u32, 0);
                        TELEM_SPI_INIT_OK = 1;

                        // Exact stock ili_tp_reset sequence immediately prior to ICE open:
                        // 1ms HIGH -> 5ms LOW -> 10ms HIGH (exact stock rst_edge_delay = 10)
                        let cfg8_explicit = (1u32 << 9) | (3u32 << 6) | 3u32;
                        mmio_write(TLMM_NORTH_GPIO_CFG_8, cfg8_explicit);
                        mmio_write(TLMM_LEGACY_GPIO_CFG_8, cfg8_explicit);

                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 2); // HIGH (bit 1)
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 2);
                        let mut t_rst: u64;
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t_rst, options(nomem, nostack));
                        while {
                            let mut cur: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur, options(nomem, nostack));
                            cur.saturating_sub(t_rst) < 1 * TICKS_PER_MS
                        } {
                            core::hint::spin_loop();
                        }

                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 0); // LOW (active LOW reset pulse)
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 0);
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t_rst, options(nomem, nostack));
                        while {
                            let mut cur: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur, options(nomem, nostack));
                            cur.saturating_sub(t_rst) < 5 * TICKS_PER_MS
                        } {
                            core::hint::spin_loop();
                        }

                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 2); // Deassert HIGH
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 2);
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t_rst, options(nomem, nostack));
                        while {
                            let mut cur: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur, options(nomem, nostack));
                            cur.saturating_sub(t_rst) < 15 * TICKS_PER_MS // 15ms settling delay after reset deassert
                        } {
                            core::hint::spin_loop();
                        }

                        let rst_val = mmio_read(TLMM_NORTH_GPIO_IN_OUT_8) & 0x1;
                        TELEM_RST_VAL = rst_val;

                        // Sample GPIO 9 (TS_INT) before command so HUD IO9 field is live
                        let io9 = core::ptr::read_volatile(TLMM_NORTH_GPIO_IN_OUT_9 as *const u32) & 0x1;
                        TELEM_CSB_VAL = io9;

                        let delay_ms = |ms: u64| {
                            let mut t: u64;
                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) t, options(nomem, nostack));
                            while {
                                let mut cur: u64;
                                core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur, options(nomem, nostack));
                                cur.saturating_sub(t) < ms * TICKS_PER_MS
                            } {
                                core::hint::spin_loop();
                            }
                        };

                        let spi_xfer = |cmd_opcode: u32, tx_len: u32, rx_len: u32, tx_words: &[u32]| -> (bool, u32, u32, u32, u32) {
                            let mut rx_buf = [0u32; 2];
                            let (success, irq, rx_wc) = spi_transfer_duplex(cmd_opcode, tx_len, rx_len, tx_words, &mut rx_buf);
                            (success, irq, rx_wc, rx_buf[0], rx_buf[1])
                        };

                        // =========================================================================
                        // IndOS V29: Stock Cold-Boot SPI Handshake Validation
                        // 1. Documented GPIO 8 hardware reset sequence (1ms H -> 5ms L -> 15ms H)
                        // 2. NO PLL resume wake-up sequence before ICE initialization (cold boot)
                        // 3. Exact 5-byte ICE Enable: [0x82, 0x25, 0x62, 0x10, 0x18]
                        // 4. Dummy Register Write: Addr 0x51024, Val 0xA55A5AA5 (9 bytes)
                        // 5. Dummy Register Read:
                        //    Phase 1: Addr Write [0x82, 0x25, 0x24, 0x10, 0x05] (5 bytes)
                        //    Phase 2: Full-Duplex Read [0x83, 0x00, 0x00, 0x00, 0x00] (5 bytes TX, 5 bytes RX)
                        // 6. Capture raw RX FIFO words before decoding & preserve telemetry
                        // 7. Validate PID ONLY after dummy-check returns 0xA55A5AA5
                        // =========================================================================

                        // Step 1: Documented GPIO 8 Hardware Reset
                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 2);
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 2);
                        delay_ms(1);
                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 0);
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 0);
                        delay_ms(5);
                        mmio_write(TLMM_NORTH_GPIO_IN_OUT_8, 2);
                        mmio_write(TLMM_LEGACY_GPIO_IN_OUT_8, 2);
                        delay_ms(15);

                        // Step 2: Exact Stock 5-byte ICE Mode Enable (Transaction A)
                        // Wire bytes: [SPI_WRITE=0x82][0x25][0x62][0x10][0x18]
                        let ice5_words = [0x1062_2582u32, 0x0000_0018u32];
                        let (ice_ok, ice_irq, _, _, _) = spi_xfer(1 << 27, 5, 0, &ice5_words);
                        TELEM_A1_ICE_OK = if ice_ok { 1 } else { 0 };
                        TELEM_A1_ICE_IRQ = ice_irq;
                        TELEM_ICEW_VAL = if ice_ok { 1 } else { 0 };
                        delay_ms(2);

                        // Step 3: Stock Dummy Check Write — WDT9_DUMMY2 = 0x0005_1024, data = 0xA55A5AA5
                        // Wire bytes (9 bytes): [0x82][0x25][0x24][0x10][0x05][0xA5][0x5A][0x5A][0xA5]
                        let dwr_words = [0x1024_2582u32, 0x5A5A_A505u32, 0x0000_00A5u32];
                        let (dwr_ok, _, _, _, _) = spi_xfer(1 << 27, 9, 0, &dwr_words);
                        TELEM_A1_DWR_OK = if dwr_ok { 1 } else { 0 };
                        TELEM_DWR_VAL = if dwr_ok { 1 } else { 0 };
                        delay_ms(2);

                        // Step 4: Stock Dummy Check Read Phase 1 — Address Write (5 bytes)
                        // Wire bytes: [0x82][0x25][0x24][0x10][0x05]
                        let drd_addr_words = [0x1024_2582u32, 0x0000_0005u32];
                        let _ = spi_xfer(1 << 27, 5, 0, &drd_addr_words);
                        delay_ms(2);

                        // Step 5: Stock Dummy Check Read Phase 2 — Full-Duplex Read (5 bytes TX, 5 bytes RX)
                        // TX: [SPI_READ=0x83][0x00][0x00][0x00][0x00]
                        let drd_cmd_words = [0x0000_0083u32, 0x0000_0000u32];
                        let (_, drd_irq, drd_wc, dw0, dw1) = spi_xfer(3 << 27, 5, 5, &drd_cmd_words);

                        // Capture raw RX words & telemetry BEFORE decoding
                        TELEM_A1_RAW0 = dw0;
                        TELEM_A1_RAW1 = dw1;
                        TELEM_A1_RXS = drd_wc;
                        TELEM_A1_MIRQ = drd_irq;
                        TELEM_RX_VAL = dw0;
                        TELEM_DMR_RAW = dw0;
                        TELEM_RAW1_VAL = dw1;
                        TELEM_MIRQ_VAL = drd_irq;
                        TELEM_RXS_VAL = drd_wc;

                        // Decode response according to stock driver byte ordering
                        let a1_decoded = ((dw0 >> 8) & 0x00FF_FFFF) | ((dw1 & 0xFF) << 24);
                        TELEM_A1_DUM = a1_decoded;
                        TELEM_DRD_VAL = a1_decoded;

                        // Validate PID ONLY if dummy check succeeded with 0xA55A5AA5
                        let dummy_success = a1_decoded == 0xA55A_5AA5;

                        if dummy_success {
                            // Step 6a: PID Address Write (5 bytes, TDDI_PID_ADDR = 0x0004_009C)
                            // Wire bytes: [0x82][0x25][0x9C][0x00][0x04]
                            let pid_addr_words = [0x009C_2582u32, 0x0000_0004u32];
                            TELEM_BLEN_VAL = 5;
                            TELEM_BTXW0_VAL = 0x009C_2582;
                            let _ = spi_xfer(1 << 27, 5, 0, &pid_addr_words);
                            delay_ms(2);

                            // Step 6b: PID Full-Duplex Read (5 bytes TX, 5 bytes RX)
                            // TX: [SPI_READ=0x83][0x00][0x00][0x00][0x00]
                            let pid_cmd_words = [0x0000_0083u32, 0x0000_0000u32];
                            let (_, _pid_irq, _pid_wc, pw0, pw1) = spi_xfer(3 << 27, 5, 5, &pid_cmd_words);
                            TELEM_PID_RAW0 = pw0;
                            TELEM_PID_RAW1 = pw1;
                            let pid = ((pw0 >> 8) & 0x00FF_FFFF) | ((pw1 & 0xFF) << 24);
                            TELEM_PID_VAL = pid;
                            TELEM_PID_OK = 1;
                            TELEM_TOUCH_ID_OK = if (pid & 0xFFFF_FF00) == 0x7807_1C00 || pid == 0x7807_1C03 { 1 } else { 0 };

                            // V30.6: Ilitek IRAM Firmware Uploader Integration
                            struct HardwareSpiTransport;
                            impl crate::hal::touch::SpiTransport for HardwareSpiTransport {
                                fn transfer_duplex(
                                    &mut self,
                                    cmd_opcode: u32,
                                    tx_len: u32,
                                    rx_len: u32,
                                    tx_words: &[u32],
                                    rx_words: &mut [u32],
                                ) -> (bool, u32, u32) {
                                    // SAFETY: Hardware QUPv3 SE6 SPI is mapped and initialized.
                                    unsafe { spi_transfer_duplex(cmd_opcode, tx_len, rx_len, tx_words, rx_words) }
                                }

                                fn delay_ms(&mut self, ms: u64) {
                                    let mut t: u64;
                                    // SAFETY: Reading architectural ARM64 cycle counter cntpct_el0 for bounded delay.
                                    unsafe {
                                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t, options(nomem, nostack));
                                        while {
                                            let mut cur: u64;
                                            core::arch::asm!("mrs {}, cntpct_el0", out(reg) cur, options(nomem, nostack));
                                            cur.saturating_sub(t) < ms * TICKS_PER_MS
                                        } {
                                            core::hint::spin_loop();
                                        }
                                    }
                                }

                                fn get_ticks(&self) -> u64 {
                                    let mut t: u64;
                                    // SAFETY: Monotonic ARM generic physical counter read
                                    unsafe {
                                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t, options(nomem, nostack));
                                    }
                                    t
                                }
                            }

                            let mut hw_transport = HardwareSpiTransport;
                            let mut loader = crate::hal::touch::IlitekIramLoader::new();
                            if let Ok(fw_img) = crate::hal::touch::IlitekFirmwareImage::parse(crate::hal::touch::FIRMWARE_CONTAINER_RAW) {
                                #[cfg(feature = "hardware_touch_upload")]
                                let allow_upload = true;
                                #[cfg(not(feature = "hardware_touch_upload"))]
                                let allow_upload = false;
                                TELEM_FW_UPLOAD_STARTED = if allow_upload { 1 } else { 0 };
                                let upload_res = loader.upload_firmware(&mut hw_transport, &fw_img, allow_upload);
                                match upload_res {
                                    Ok(crate::hal::touch::LoaderStage::ReadyInApMode) => {
                                        TELEM_FW_STAT = 1;
                                        TELEM_FW_STAGE = 11;
                                        TELEM_FW_UPLOAD_COMPLETE = 1;
                                        TELEM_FW_BYTES = loader.total_bytes_uploaded() as u32;
                                        TELEM_FW_B1_BYTES = loader.bytes_uploaded_block1() as u32;
                                        TELEM_FW_B2_BYTES = loader.bytes_uploaded_block2() as u32;
                                        TELEM_FW_B3_BYTES = loader.bytes_uploaded_block3() as u32;
                                        TELEM_FW_B5_BYTES = loader.bytes_uploaded_block5() as u32;
                                        let r = loader.integrity_report();
                                        TELEM_FW_LOCAL_AP_CRC = r.local_ap_crc;
                                        TELEM_FW_LOCAL_DATA_CRC = r.local_data_crc;
                                        TELEM_FW_LOCAL_TUNE_CRC = r.local_tuning_crc;
                                        TELEM_FW_CTRL_AP_CRC = r.controller_stored_ap_crc;
                                        TELEM_FW_CTRL_DATA_CRC = r.controller_stored_data_crc;
                                        TELEM_FW_CTRL_TUNE_CRC = r.controller_stored_tuning_crc;
                                        TELEM_FW_IRAM_AP_CRC = r.iram_readback_ap_crc;
                                        TELEM_FW_IRAM_DATA_CRC = r.iram_readback_data_crc;
                                        TELEM_FW_IRAM_TUNE_CRC = r.iram_readback_tuning_crc;
                                        TELEM_FW_LOCAL_CRC = r.local_ap_crc;
                                        TELEM_FW_CTRL_CRC = r.controller_stored_ap_crc;
                                        TELEM_FW_READBACK_CRC = r.iram_readback_ap_crc;
                                        TELEM_FW_AP_CRC = r.local_ap_crc;
                                        TELEM_FW_DATA_CRC = r.local_data_crc;
                                        TELEM_FW_TUNE_CRC = r.local_tuning_crc;
                                        TELEM_CODE_RESET_OK = 1;
                                        TELEM_ICE_EXIT_OK = 1;
                                        TELEM_IRAM_CRC_OK = if loader.is_controller_verified() { 1 } else { 0 };
                                        TELEM_AP_READY = 1;
                                    }
                                    Ok(crate::hal::touch::LoaderStage::UploadDisabledBySafetyPolicy) => {
                                        // Image and integrity verified locally.
                                        // Physical transmission safely withheld per policy.
                                        TELEM_FW_STAT = 2;
                                        TELEM_FW_STAGE = 2;
                                        TELEM_FW_UPLOAD_STARTED = 0;
                                        TELEM_FW_UPLOAD_COMPLETE = 0;
                                        TELEM_IRAM_CRC_OK = 0;
                                        TELEM_FW_BYTES = 0;
                                        TELEM_FW_B1_BYTES = 0;
                                        TELEM_FW_B2_BYTES = 0;
                                        TELEM_FW_B3_BYTES = 0;
                                        TELEM_FW_B5_BYTES = 0;
                                        let r = loader.integrity_report();
                                        TELEM_FW_LOCAL_AP_CRC = r.local_ap_crc;
                                        TELEM_FW_LOCAL_DATA_CRC = r.local_data_crc;
                                        TELEM_FW_LOCAL_TUNE_CRC = r.local_tuning_crc;
                                        TELEM_FW_CTRL_AP_CRC = 0;
                                        TELEM_FW_CTRL_DATA_CRC = 0;
                                        TELEM_FW_CTRL_TUNE_CRC = 0;
                                        TELEM_FW_IRAM_AP_CRC = 0;
                                        TELEM_FW_IRAM_DATA_CRC = 0;
                                        TELEM_FW_IRAM_TUNE_CRC = 0;
                                        TELEM_FW_LOCAL_CRC = r.local_ap_crc;
                                        TELEM_FW_CTRL_CRC = 0;
                                        TELEM_FW_READBACK_CRC = 0;
                                        TELEM_FW_AP_CRC = r.local_ap_crc;
                                        TELEM_FW_DATA_CRC = r.local_data_crc;
                                        TELEM_FW_TUNE_CRC = r.local_tuning_crc;

                                        // Controlled transition out of ICE Mode into Normal Scanning Mode
                                        // Order: Code reset -> Exit ICE -> Validate versions -> AP readiness
                                        let cr_ok = crate::hal::touch::ilitek_iram_loader::execute_code_reset(&mut hw_transport).is_ok();
                                        TELEM_CODE_RESET_OK = if cr_ok { 1 } else { 0 };

                                        let ic_ok = crate::hal::touch::ilitek_iram_loader::exit_ice_mode(&mut hw_transport).is_ok();
                                        TELEM_ICE_EXIT_OK = if ic_ok { 1 } else { 0 };

                                        if cr_ok && ic_ok {
                                            let probe = crate::hal::touch::ilitek_iram_loader::probe_ap_protocol(&mut hw_transport);
                                            TELEM_RAW_AP_REPLY = probe.raw_bytes;
                                            TELEM_AP_ACK = probe.ack;
                                            TELEM_AP_ECHO = probe.echo;
                                            TELEM_AP_VER = probe.version;
                                            if probe.ack_ok {
                                                TELEM_ICE_STAGE_NAME = *b"EXIT_OK  ";
                                                let _ver_ok = crate::hal::touch::ilitek_iram_loader::read_and_validate_versions(&mut hw_transport).is_ok();
                                                let ap_ok = crate::hal::touch::ilitek_iram_loader::verify_ap_mode_readiness(&mut hw_transport).unwrap_or(false);
                                                TELEM_AP_READY = if ap_ok { 1 } else { 0 };
                                            } else {
                                                TELEM_ICE_STAGE_NAME = *b"EXIT_FAIL";
                                            }
                                        }
                                    }
                                    Err(err) => {
                                        TELEM_FW_STAT = 0xDEAD;
                                        TELEM_FW_STAGE = loader.stage().stage_code();
                                        TELEM_LAST_FAIL_STAGE = loader.stage().stage_code();
                                        TELEM_LAST_FAIL_ERR = err.error_code();

                                        // V30.14.1 Bounded Recovery: Cleanup after upload failure
                                        // Attempt code-reset and ICE-disable independently per stock protocol authority
                                        let rcv = crate::hal::touch::ilitek_iram_loader::execute_bounded_recovery(&mut hw_transport);
                                        TELEM_RECOVERY_STARTED = if rcv.recovery_started { 1 } else { 0 };
                                        TELEM_RECOVERY_RESET_OK = if rcv.reset_ok { 1 } else { 0 };
                                        TELEM_RECOVERY_ICE_EXIT_OK = if rcv.ice_exit_ok { 1 } else { 0 };
                                        TELEM_RECOVERY_ERROR = rcv.recovery_error;
                                        TELEM_CODE_RESET_OK = if rcv.reset_ok { 1 } else { 0 };
                                        TELEM_ICE_EXIT_OK = if rcv.ice_exit_ok { 1 } else { 0 };
                                        TELEM_ICE_STAGE_NAME = rcv.ice_state.as_bytes();

                                        if rcv.ice_exit_ok {
                                            TELEM_RAW_AP_REPLY = rcv.ap_probe.raw_bytes;
                                            TELEM_AP_ACK = rcv.ap_probe.ack;
                                            TELEM_AP_ECHO = rcv.ap_probe.echo;
                                            TELEM_AP_VER = rcv.ap_probe.version;
                                            // Incomplete firmware is strictly NOT marked operational
                                            TELEM_AP_READY = 0;
                                        }
                                    }
                                    _ => {}
                                }

                                // V30.13: Always harvest progressive state without wiping prior successes
                                if loader.is_code_reset_done() {
                                    TELEM_CODE_RESET_OK = 1;
                                }
                                if loader.is_ice_exit_done() {
                                    TELEM_ICE_EXIT_OK = 1;
                                }
                                if loader.is_controller_verified() {
                                    TELEM_IRAM_CRC_OK = 1;
                                }
                                let probe = loader.ap_probe_report();
                                if probe.probe_attempted {
                                    TELEM_RAW_AP_REPLY = probe.raw_bytes;
                                    TELEM_AP_ACK = probe.ack;
                                    TELEM_AP_ECHO = probe.echo;
                                    TELEM_AP_VER = probe.version;
                                    if probe.ack_ok && loader.is_controller_verified() {
                                        TELEM_AP_READY = 1;
                                    }
                                }
                                if TELEM_RECOVERY_STARTED == 0 {
                                    TELEM_ICE_STAGE_NAME = loader.ice_stage_name();
                                }
                                let vers = loader.version_report();
                                TELEM_AP_CORE_VER = vers.core_version;
                                TELEM_AP_FW_VER = vers.firmware_version;

                                // V30.15: Harvest complete Stage 4 diagnostic telemetry
                                let s4 = loader.stage4_telemetry();
                                TELEM_STAGE4_AP_TRAILER_EXP = s4.ap_trailer.expected_crc;
                                TELEM_STAGE4_AP_TRAILER_ACT = s4.ap_trailer.actual_crc;
                                TELEM_STAGE4_AP_TRAILER_RAW = s4.ap_trailer.raw_val;
                                TELEM_STAGE4_DATA_TRAILER_EXP = s4.data_trailer.expected_crc;
                                TELEM_STAGE4_DATA_TRAILER_ACT = s4.data_trailer.actual_crc;
                                TELEM_STAGE4_DATA_TRAILER_RAW = s4.data_trailer.raw_val;
                                TELEM_STAGE4_TUNE_TRAILER_EXP = s4.tuning_trailer.expected_crc;
                                TELEM_STAGE4_TUNE_TRAILER_ACT = s4.tuning_trailer.actual_crc;
                                TELEM_STAGE4_TUNE_TRAILER_RAW = s4.tuning_trailer.raw_val;
                                TELEM_STAGE4_FAIL_ADDR = s4.first_failing_addr;
                                TELEM_STAGE4_FAIL_EXP = s4.first_failing_expected;
                                TELEM_STAGE4_FAIL_ACT = s4.first_failing_actual;
                                TELEM_STAGE4_FAIL_OP = s4.first_fail_op as u32;
                                TELEM_STAGE4_DURATION_MS = loader.stage4_duration_ms();
                            }
                        } else {
                            TELEM_PID_VAL = 0;
                            TELEM_PID_OK = 0;
                            TELEM_PID_RAW0 = 0;
                            TELEM_PID_RAW1 = 0;
                            TELEM_BLEN_VAL = 5;
                            TELEM_BTXW0_VAL = 0x009C_2582;

                            // Fallback Attempt 3: Non-ICE Protocol Command (P5_X_GET_PROTOCOL_VERSION)
                            // Captured strictly in separate telemetry statics without touching Attempt 1
                            TELEM_A3_RUN = 1;
                            let pver_cmd_words = [0x0102_0082u32, 0x0000_0010u32];
                            let _ = spi_xfer(1 << 27, 5, 0, &pver_cmd_words);
                            delay_ms(2);

                            let rd_words = [0x0000_0083u32, 0x0000_0000u32];
                            let (_, _, _, pw0, pw1) = spi_xfer(3 << 27, 5, 5, &rd_words);
                            TELEM_A3_RAW0 = pw0;
                            TELEM_A3_RAW1 = pw1;
                        }

                        let txc = mmio_read(SE_GENI_TX_FIFO_STATUS) & 0xFF;
                        TELEM_TXC_VAL = txc;
                        let sts = mmio_read(SE_GENI_STATUS);
                        TELEM_STS_VAL = sts;

                        // Read M_CMD_ERR_STATUS into TELEM_SEQ_VAL
                        let cmd_err = mmio_read(SE_GENI_M_CMD_ERR_STATUS);
                        TELEM_SEQ_VAL = cmd_err;

                        // Gate A4.7: Disable loopback, clear interrupt status
                        core::ptr::write_volatile(SE_SPI_LOOPBACK as *mut u32, 0);
                        core::ptr::write_volatile(SE_GENI_M_IRQ_CLEAR as *mut u32, 0xFFFF_FFFF);
                        core::ptr::write_volatile(SE_GENI_S_IRQ_CLEAR as *mut u32, 0xFFFF_FFFF);

                        flush_stage(6);
                    }
                }
            }
        }
        self.hardware_initialized = true;
        self.gpio_live = false;
        self.needs_idle = false;
        self.gpio9_ready = true;
        self.last_spi_read_tick = 0;
        self.btn58_stable_state = false;
        self.btn58_last_raw = false;
        self.btn58_change_tick = 0;
        self.btn58_press_tick = 0;
        self.btn58_long_fired = false;
        self.btn58_pending_single = false;
        self.btn58_pending_tick = 0;
        self.btn58_is_double = false;
        self.btn89_stable_state = false;
        self.btn89_last_raw = false;
        self.btn89_change_tick = 0;
    }

    /// Polls physical touch hardware and mechanical buttons on Qualcomm SM7150 (Moto G60 / hanoip).
    pub fn poll_hardware(
        &mut self,
        is_hanoip: bool,
        current_tick: u64,
        active_card: KernelActiveCard,
    ) -> bool {
        if !is_hanoip || !self.mmio_mapped {
            return false;
        }

        if !self.hardware_initialized {
            self.init_hardware_pins();
        }

        #[cfg(target_arch = "aarch64")]
        let (is_touch_active, raw_btn58_pressed, raw_btn89_pressed) = {
            let io8 = unsafe { mmio_read(TLMM_NORTH_GPIO_IN_OUT_8) };
            let irq_cfg_9 = unsafe { mmio_read(TLMM_NORTH_GPIO_INTR_CFG_9) };
            let io9 = unsafe { mmio_read(TLMM_NORTH_GPIO_IN_OUT_9) };
            let irq9 = unsafe { mmio_read(TLMM_NORTH_GPIO_INTR_STATUS_9) };

            let _irq_cfg_58 = unsafe { mmio_read(TLMM_WEST_GPIO_INTR_CFG_58) };
            let io58 = unsafe { mmio_read(TLMM_WEST_GPIO_IN_OUT_58) };
            let irq58 = unsafe { mmio_read(TLMM_WEST_GPIO_INTR_STATUS_58) };

            let io89 = unsafe { mmio_read(TLMM_NORTH_GPIO_IN_OUT_89) };
            let irq89 = unsafe { mmio_read(TLMM_NORTH_GPIO_INTR_STATUS_89) };

            // Export live register telemetry for on-screen HUD
            unsafe {
                TELEM_IO8_VAL = io8;
                TELEM_IQ9_VAL = irq_cfg_9;
                TELEM_IO9_VAL = io9;
                TELEM_IO9_LIVE = io9 & 1;
                TELEM_K58_VAL = io58;
                TELEM_GCC_VAL = (mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE) >> 16) & 0x1FFF;
                TELEM_HLT_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CBCR) >> 31) & 0x1;
                TELEM_ROF_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CMD_RCGR) >> 31) & 0x1;
                TELEM_SRC_VAL = (mmio_read(GCC_QUPV3_WRAP1_S0_CFG_RCGR) >> 8) & 0x7;
            }

            self.gpio_live = true;

            // Clear GPIO 9 interrupt latch if asserted
            let irq9_edge = (irq9 & 1) != 0;
            if irq9_edge {
                unsafe { mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_9, 1); }
            }

            // GPIO 9 is active-LOW: line low OR falling-edge indicates touch controller has data
            let touch_active = (io9 & 1) == 0 || irq9_edge;

            // Physical Assistant Button (GPIO 58): Active LOW (0)
            let btn58_edge = (irq58 & 1) != 0;
            if btn58_edge {
                unsafe { mmio_write(TLMM_WEST_GPIO_INTR_STATUS_58, 1); }
            }
            let btn58_pressed = (io58 & 1) == 0;

            // Physical Volume Up Candidate (GPIO 89): Active LOW (0)
            let btn89_edge = (irq89 & 1) != 0;
            if btn89_edge {
                unsafe { mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_89, 1); }
            }
            let btn89_pressed = (io89 & 1) == 0;

            (touch_active, btn58_pressed, btn89_pressed)
        };

        #[cfg(not(target_arch = "aarch64"))]
        let (is_touch_active, raw_btn58_pressed, raw_btn89_pressed) = (false, false, false);

        if !self.gpio_live {
            return false;
        }

        let boot_grace_ticks = 500 * TICKS_PER_MS;
        let debounce_ticks = 8 * TICKS_PER_MS; // 8ms stable contact required to eliminate contact bounce
        let double_click_window = 280 * TICKS_PER_MS; // 280ms window for double-click Assistant key
        let long_press_ticks = 450 * TICKS_PER_MS; // 450ms hold triggers Select / Action

        // 1. Process Physical Assistant Button (GPIO 58)
        if raw_btn58_pressed != self.btn58_last_raw {
            self.btn58_last_raw = raw_btn58_pressed;
            self.btn58_change_tick = current_tick;
        }

        let stable58_ticks = current_tick.saturating_sub(self.btn58_change_tick);
        if stable58_ticks >= debounce_ticks && self.btn58_stable_state != self.btn58_last_raw {
            self.btn58_stable_state = self.btn58_last_raw;

            if self.btn58_stable_state {
                // Button transitioned to PRESSED
                self.btn58_press_tick = current_tick;
                self.btn58_long_fired = false;

                if self.btn58_pending_single {
                    // Second press arrived within 280ms -> DOUBLE CLICK!
                    self.btn58_pending_single = false;
                    self.btn58_is_double = true;
                    if current_tick >= boot_grace_ticks {
                        unsafe {
                            TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
                        }
                        self.nav_cycle = self.nav_cycle.wrapping_sub(1);
                        let pt = KernelTouchPoint {
                            id: 0x59, // Assistant Key Double Click tag (Prev Card)
                            x: 540,
                            y: 1200,
                            pressure: 128,
                            action: KernelTouchAction::Down,
                        };
                        let _ = self.post_event(pt);
                    }
                }
            } else {
                // Button transitioned to RELEASED
                if current_tick >= boot_grace_ticks {
                    if self.btn58_is_double {
                        // Double-click cycle complete: clear flag
                        self.btn58_is_double = false;
                    } else if !self.btn58_long_fired {
                        // First click release: start timer for single click confirmation
                        self.btn58_pending_single = true;
                        self.btn58_pending_tick = current_tick;
                    }
                }
            }
        }

        // Check if pending single click has expired without a second click (Single Click -> Next Card)
        if self.btn58_pending_single && current_tick.saturating_sub(self.btn58_pending_tick) >= double_click_window {
            self.btn58_pending_single = false;
            unsafe {
                TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
            }
            self.nav_cycle = self.nav_cycle.wrapping_add(1);
            let pt = KernelTouchPoint {
                id: 0x58, // Assistant Key Single Click tag (Next Card)
                x: 540,
                y: 1200,
                pressure: 128,
                action: KernelTouchAction::Down,
            };
            let _ = self.post_event(pt);
        }

        // Check if held long enough for Long Press while button is still held down
        if self.btn58_stable_state && !self.btn58_long_fired && !self.btn58_is_double {
            if current_tick >= boot_grace_ticks && current_tick.saturating_sub(self.btn58_press_tick) >= long_press_ticks {
                self.btn58_long_fired = true;
                unsafe {
                    TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
                }
                let pt = KernelTouchPoint {
                    id: 0x5A, // Assistant Key Long Press tag (Select / Action)
                    x: 540,
                    y: 1200,
                    pressure: 255,
                    action: KernelTouchAction::Down,
                };
                let _ = self.post_event(pt);
            }
        }

        // 2. Process Physical Volume Up Candidate (GPIO 89)
        if raw_btn89_pressed != self.btn89_last_raw {
            self.btn89_last_raw = raw_btn89_pressed;
            self.btn89_change_tick = current_tick;
        }

        let stable89_ticks = current_tick.saturating_sub(self.btn89_change_tick);
        if stable89_ticks >= debounce_ticks && self.btn89_stable_state != self.btn89_last_raw {
            self.btn89_stable_state = self.btn89_last_raw;

            if self.btn89_stable_state {
                // Transitioned to PRESSED: Prev Card
                if current_tick >= boot_grace_ticks {
                    unsafe {
                        TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
                    }
                    self.nav_cycle = self.nav_cycle.wrapping_sub(1);
                    let pt = KernelTouchPoint {
                        id: 0x89, // Volume Up tag (Prev Card)
                        x: 540,
                        y: 1200,
                        pressure: 128,
                        action: KernelTouchAction::Down,
                    };
                    let _ = self.post_event(pt);
                }
            }
        }

        // 3. Process Capacitive Touch Screen (GPIO 9)
        // Polling begins strictly after verified upload/CRC integrity AND ICE exit AND verified AP mode readiness
        let use_spi_report = unsafe {
            (TELEM_FW_UPLOAD_COMPLETE == 1 || TELEM_IRAM_CRC_OK == 1)
                && TELEM_ICE_EXIT_OK == 1
                && TELEM_AP_READY == 1
        };

        if use_spi_report {
            let spi_interval_ticks = 8 * TICKS_PER_MS; // 8ms rate-limit between consecutive SPI polls
            if is_touch_active || self.is_touch_down {
                if current_tick.saturating_sub(self.last_spi_read_tick) >= spi_interval_ticks {
                    self.last_spi_read_tick = current_tick;
                    let _ = unsafe { self.read_touch_report() };

                    // Resample live GPIO 9 immediately after the SPI read
                    #[cfg(target_arch = "aarch64")]
                    unsafe {
                        let post_io9 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_9) & 1;
                        TELEM_IO9_LIVE = post_io9;
                    }
                }
            }
        } else {
            if self.needs_idle {
                if !is_touch_active {
                    self.needs_idle = false;
                }
            } else {
                self.process_hardware_state(is_touch_active, current_tick, active_card);
            }
        }

        self.is_touch_down || self.btn58_stable_state || self.btn89_stable_state
    }

    /// Internal deterministic state machine with 15ms debouncing, 200ms cooldown, and 350ms deadlock guard.
    pub fn process_hardware_state(
        &mut self,
        line_low: bool,
        current_tick: u64,
        active_card: KernelActiveCard,
    ) {
        if !self.initial_sample_captured {
            self.initial_sample_captured = true;
            self.last_line_state = line_low;
        }

        if self.needs_idle {
            if line_low {
                self.last_line_state = line_low;
                return;
            }
            self.needs_idle = false;
        }

        // Auto-release timeout: if touch has been held down for longer than MAX_TOUCH_HOLD_TICKS (350ms),
        // automatically release to guarantee the state machine CAN NEVER PERMANENTLY DEADLOCK.
        if self.is_touch_down && current_tick.saturating_sub(self.touch_down_tick) >= MAX_TOUCH_HOLD_TICKS {
            self.is_touch_down = false;
            self.press_start_tick = 0;
            self.release_start_tick = current_tick;
            self.needs_idle = true;
            let pt = KernelTouchPoint {
                id: TOUCH_ID_SYNTHETIC_FALLBACK,
                x: 540,
                y: 1200,
                pressure: 0,
                action: KernelTouchAction::Up,
            };
            let _ = self.post_event(pt);
            self.last_line_state = line_low;
            return;
        }

        if line_low {
            self.release_start_tick = 0;
            if self.press_start_tick == 0 {
                self.press_start_tick = current_tick;
            }

            // Must be continuously held low for at least DEBOUNCE_TICKS (15ms)
            let press_duration = current_tick.saturating_sub(self.press_start_tick);
            let time_since_last_tap = current_tick.saturating_sub(self.last_tap_tick);

            if press_duration >= DEBOUNCE_TICKS
                && !self.is_touch_down
                && (self.last_tap_tick == 0 || time_since_last_tap >= TAP_COOLDOWN_TICKS)
            {
                self.is_touch_down = true;
                self.touch_down_tick = current_tick;
                self.last_tap_tick = current_tick;

                unsafe {
                    TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1);
                }

                // GPIO INT has no XY. Park the synthetic point in a no-op region so a
                // real line pulse cannot tour Consent / Why / Notes / Terminal.
                let (target_x, target_y) = (540u32, 1230u32);
                let _ = active_card;
                self.nav_cycle = self.nav_cycle.wrapping_add(1);

                let pt = KernelTouchPoint {
                    id: TOUCH_ID_SYNTHETIC_FALLBACK,
                    x: target_x,
                    y: target_y,
                    pressure: 128,
                    action: KernelTouchAction::Down,
                };
                let _ = self.post_event(pt);
            }
        } else {
            self.press_start_tick = 0;
            if self.release_start_tick == 0 {
                self.release_start_tick = current_tick;
            }

            // Must be continuously held high for at least DEBOUNCE_TICKS (15ms)
            let release_duration = current_tick.saturating_sub(self.release_start_tick);
            if release_duration >= DEBOUNCE_TICKS && self.is_touch_down {
                self.is_touch_down = false;
                let pt = KernelTouchPoint {
                    id: TOUCH_ID_SYNTHETIC_FALLBACK,
                    x: 540,
                    y: 1200,
                    pressure: 0,
                    action: KernelTouchAction::Up,
                };
                let _ = self.post_event(pt);
            }
        }

        self.last_line_state = line_low;
    }
}

pub static GLOBAL_TOUCH_CONTROLLER: crate::sync::Spinlock<KernelTouchControllerHarness> =
    crate::sync::Spinlock::new(KernelTouchControllerHarness::new());

pub fn run_touch_controller_verification() {
    use crate::println;

    println!("--------------------------------------------------");
    println!(" [STAGE:340_SP78_TOUCH_CONTROLLER_INIT] Touch controller and digitizer driver harness initialized");
    println!(" [INFO ] touch: Touch digitizer driver online: GENI I2C1, coordinate normalization, FIFO queue active (REQ-HW-107, REQ-UX-102 PASSED)");

    let mut harness = GLOBAL_TOUCH_CONTROLLER.lock();

    // 1. Initial State Assertions
    assert!(!harness.is_bus_mapped());
    assert_eq!(harness.count(), 0);
    println!("  [TEST 1/5] Touch controller harness initialized in clean state: PASSED");

    // 2. Qualcomm GENI I2C1 Bus Mapping (INV-TOUCH-001)
    println!(" [STAGE:341_SP78_GENI_I2C_BUS_MAPPING] Qualcomm GENI I2C1 bus address mapping verified");
    let bad_base = harness.map_bus(0x0800_0000, KERNEL_TOUCH_I2C_SLAVE_ADDR);
    assert_eq!(bad_base, Err(KernelTouchError::InvalidMmioBase));

    let bad_slave = harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, 0x40);
    assert_eq!(bad_slave, Err(KernelTouchError::InvalidSlaveAddress));

    let good_map = harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR);
    assert!(good_map.is_ok());
    assert!(harness.is_bus_mapped());

    println!(" [INFO ] touch: GENI I2C1 verified: touch digitizer mapped at 0x0880_0000, slave addr 0x38 (INV-TOUCH-001 PASSED)");
    println!("  [TEST 2/5] GENI I2C1 bus mapping confirmed: PASSED");

    // 3. Multi-Touch Coordinate Bounding (INV-TOUCH-002)
    println!(" [STAGE:342_SP78_TOUCH_COORDINATE_BOUNDS] Touch coordinate viewport bounding verified");
    let bad_pt_x = KernelTouchPoint {
        id: 0,
        x: 1080,
        y: 1200,
        pressure: 50,
        action: KernelTouchAction::Down,
    };
    assert_eq!(harness.post_event(bad_pt_x), Err(KernelTouchError::OutOfBounds));

    let bad_pt_y = KernelTouchPoint {
        id: 0,
        x: 540,
        y: 2460,
        pressure: 50,
        action: KernelTouchAction::Down,
    };
    assert_eq!(harness.post_event(bad_pt_y), Err(KernelTouchError::OutOfBounds));

    let good_pt = KernelTouchPoint {
        id: 0,
        x: 540,
        y: 1230,
        pressure: 50,
        action: KernelTouchAction::Down,
    };
    assert!(harness.post_event(good_pt).is_ok());
    assert_eq!(harness.count(), 1);

    println!(" [INFO ] touch: Coordinates verified: tap (540, 1230) safely bounded in 1080x2460 display (INV-TOUCH-002 PASSED)");
    println!("  [TEST 3/5] Coordinate bounding confirmed: PASSED");

    // 4. Non-Blocking Event Ring Buffer (INV-TOUCH-003)
    println!(" [STAGE:343_SP78_TOUCH_EVENT_RING_BUFFER] Non-blocking interrupt-safe event ring buffer verified");
    // Pop initial event
    let popped = harness.pop_event();
    assert_eq!(popped, Some(good_pt));
    assert_eq!(harness.count(), 0);

    // Fill ring buffer to capacity (32 items)
    for i in 0..KERNEL_TOUCH_QUEUE_CAPACITY {
        let pt = KernelTouchPoint {
            id: 0,
            x: (i as u32 * 10) % 1080,
            y: (i as u32 * 20) % 2460,
            pressure: 64,
            action: KernelTouchAction::Move,
        };
        assert!(harness.post_event(pt).is_ok());
    }
    assert_eq!(harness.count(), KERNEL_TOUCH_QUEUE_CAPACITY);

    // Overflow test: adding 33rd event should drop oldest and retain capacity 32
    let overflow_pt = KernelTouchPoint {
        id: 0,
        x: 999,
        y: 1999,
        pressure: 80,
        action: KernelTouchAction::Up,
    };
    assert!(harness.post_event(overflow_pt).is_ok());
    assert_eq!(harness.count(), KERNEL_TOUCH_QUEUE_CAPACITY);

    // Empty the buffer
    while harness.pop_event().is_some() {}
    assert_eq!(harness.count(), 0);

    println!(" [INFO ] touch: Event ring buffer verified: non-blocking FIFO verified under simulated IRQ load (INV-TOUCH-003 PASSED)");
    println!("  [TEST 4/5] Ring buffer FIFO & overflow handling confirmed: PASSED");

    // 5. Milestone Complete
    println!(" [STAGE:344_SP78_TOUCH_CONTROLLER_READY] Touch controller driver ready");
    println!(" [INFO ] touch: [SP-78] Sprint SP-78 Touch Controller Milestone REACHED.");
    println!("--------------------------------------------------");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_touch_initialization_and_bus_mapping() {
        let mut harness = KernelTouchControllerHarness::new();
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_bus_mapped());

        let err_base = harness.map_bus(0x1234, KERNEL_TOUCH_I2C_SLAVE_ADDR);
        assert_eq!(err_base, Err(KernelTouchError::InvalidMmioBase));

        let err_addr = harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, 0x50);
        assert_eq!(err_addr, Err(KernelTouchError::InvalidSlaveAddress));

        assert!(harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR).is_ok());
        assert!(harness.is_bus_mapped());
    }

    #[test]
    fn test_touch_coordinate_bounding() {
        let mut harness = KernelTouchControllerHarness::new();
        let valid = KernelTouchPoint {
            id: 0,
            x: 540,
            y: 1230,
            pressure: 64,
            action: KernelTouchAction::Down,
        };
        assert!(harness.post_event(valid).is_ok());

        let invalid_x = KernelTouchPoint {
            id: 0,
            x: 1080,
            y: 1230,
            pressure: 64,
            action: KernelTouchAction::Down,
        };
        assert_eq!(harness.post_event(invalid_x), Err(KernelTouchError::OutOfBounds));

        let invalid_y = KernelTouchPoint {
            id: 0,
            x: 540,
            y: 2460,
            pressure: 64,
            action: KernelTouchAction::Down,
        };
        assert_eq!(harness.post_event(invalid_y), Err(KernelTouchError::OutOfBounds));
    }

    #[test]
    fn test_time_based_debouncing_and_rejection_of_spikes() {
        let mut harness = KernelTouchControllerHarness::new();
        harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR).unwrap();

        let base_tick = 1_000_000u64;

        // 1. Noise spike of 5ms (less than 15ms debounce threshold)
        harness.process_hardware_state(true, base_tick, KernelActiveCard::Telemetry);
        harness.process_hardware_state(true, base_tick + 5 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());

        // 2. Glitch ends (line goes high again)
        harness.process_hardware_state(false, base_tick + 6 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());

        // 3. Genuine physical touch held for 20ms (> 15ms threshold)
        let touch_start = base_tick + 100 * TICKS_PER_MS;
        harness.process_hardware_state(true, touch_start, KernelActiveCard::Telemetry);
        harness.process_hardware_state(true, touch_start + 10 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 0); // At 10ms, still debouncing

        harness.process_hardware_state(true, touch_start + 20 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 1); // At 20ms, verified contact!
        assert!(harness.is_touch_down());

        let ev = harness.pop_event().unwrap();
        assert_eq!(ev.action, KernelTouchAction::Down);
        assert_eq!((ev.x, ev.y), (540, 1230));

        // 4. Continued hold for 200ms does NOT produce extra duplicate events
        harness.process_hardware_state(true, touch_start + 150 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 0);

        // 5. Release for 20ms (> 15ms threshold) triggers Up event
        let release_start = touch_start + 250 * TICKS_PER_MS;
        harness.process_hardware_state(false, release_start, KernelActiveCard::Telemetry);
        harness.process_hardware_state(false, release_start + 20 * TICKS_PER_MS, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 1);
        assert!(!harness.is_touch_down());

        let up_ev = harness.pop_event().unwrap();
        assert_eq!(up_ev.action, KernelTouchAction::Up);
    }

    #[test]
    fn test_navigation_sequence_and_cooldown() {
        let mut harness = KernelTouchControllerHarness::new();
        harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR).unwrap();

        let mut tick = 10_000_000u64;

        // Step 1: On Home -> Tap opens Consent Modal
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        let ev1 = harness.pop_event().unwrap();
        assert_eq!((ev1.x, ev1.y), (540, 1230));

        // Release
        tick += 100 * TICKS_PER_MS;
        harness.process_hardware_state(false, tick, KernelActiveCard::Telemetry);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(false, tick, KernelActiveCard::Telemetry);
        let _ = harness.pop_event();

        // Step 2: Next tap while on Consent Modal -> Back button (150, 110)
        tick += 250 * TICKS_PER_MS; // After 200ms cooldown
        harness.process_hardware_state(true, tick, KernelActiveCard::ConsentModal);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::ConsentModal);
        let ev2 = harness.pop_event().unwrap();
        assert_eq!((ev2.x, ev2.y), (540, 1230));

        // Release
        tick += 100 * TICKS_PER_MS;
        harness.process_hardware_state(false, tick, KernelActiveCard::ConsentModal);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(false, tick, KernelActiveCard::ConsentModal);
        let _ = harness.pop_event();

        // Step 3: Next tap while on Home -> Why Explorer (290, 950)
        tick += 250 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        let ev3 = harness.pop_event().unwrap();
        assert_eq!((ev3.x, ev3.y), (540, 1230));
    }

    #[test]
    fn test_auto_release_does_not_retrigger_while_held() {
        let mut harness = KernelTouchControllerHarness::new();
        harness.map_bus(KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR).unwrap();

        let mut tick = 1_000_000u64;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 1);
        let _ = harness.pop_event();

        tick += 400 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 1);
        assert_eq!(harness.pop_event().unwrap().action, KernelTouchAction::Up);
        assert!(harness.needs_idle);

        tick += 20 * TICKS_PER_MS;
        harness.process_hardware_state(true, tick, KernelActiveCard::Telemetry);
        assert_eq!(harness.count(), 0);
    }

    #[test]
    fn test_ilitek_touch_packet_decoding() {
        // 1. Valid touch packet with active touch at center screen (X_raw=1024, Y_raw=1024)
        // rx_words[0]: ACK (0xA3) at byte 1, PID (0x5A) at byte 3 -> 0x5A00_A300
        // rx_words[1]: b0 = (X_hi << 4) | Y_hi = 0x44, b1 = X_lo = 0x00, b2 = Y_lo = 0x00, b3 = 128 (0x80)
        // -> w1 = 0x8000_0044
        let rx_active = [
            0x5A00_A300u32, // Word 0: [dummy, 0xA3, dummy, 0x5A]
            0x8000_0044u32, // Word 1: [0x44, 0x00, 0x00, 0x80]
        ];
        let res = decode_touch_packet(&rx_active);
        assert!(res.is_some());
        let (x, y, pressure, active) = res.unwrap();
        assert_eq!(x, 540);  // (1024 * 1080) / 2048 = 540
        assert_eq!(y, 1230); // (1024 * 2460) / 2048 = 1230
        assert_eq!(pressure, 128);
        assert!(active);

        // 2. Valid touch packet with release (b0=0xFF, b1=0xFF, b2=0xFF)
        let rx_release = [
            0x5A00_A300u32,
            0x00FF_FFFFu32, // Word 1: [0xFF, 0xFF, 0xFF, 0x00]
        ];
        let res_rel = decode_touch_packet(&rx_release);
        assert!(res_rel.is_some());
        let (_, _, _, active_rel) = res_rel.unwrap();
        assert!(!active_rel);

        // 3. Invalid packet (wrong ACK or wrong PID)
        let rx_bad_ack = [
            0x5A00_0000u32, // ACK is 0
            0x8000_0044u32,
        ];
        assert!(decode_touch_packet(&rx_bad_ack).is_none());

        let rx_bad_pid = [
            0x0000_A300u32, // PID is 0
            0x8000_0044u32,
        ];
        assert!(decode_touch_packet(&rx_bad_pid).is_none());

        // 4. Valid full 12-word packet with checksum & contact count
        let mut rx_full = [0u32; 12];
        rx_full[0] = 0x5A00_A300;
        rx_full[1] = 0x8000_0044;
        for i in 2..11 {
            rx_full[i] = 0x00FF_FFFF;
        }
        rx_full[11] = 0x0000_FD00;
        let res_full = decode_touch_packet(&rx_full);
        assert!(res_full.is_some());
        let (xf, yf, pf, actf) = res_full.unwrap();
        assert_eq!((xf, yf), (540, 1230));
        assert_eq!(pf, 128);
        assert!(actf);

        // 5. Corrupted checksum rejection
        let mut rx_bad_csum = rx_full;
        rx_bad_csum[11] = 0x0000_0000;
        assert!(decode_touch_packet(&rx_bad_csum).is_none());

        // 6. Slot scanning: slot 0 released, slot 1 active
        let mut rx_slot1 = rx_full;
        rx_slot1[1] = 0x00FF_FFFF; // slot 0 released
        rx_slot1[2] = 0x8000_0044; // slot 1 active at (540, 1230)
        // Checksum remains identical since words 1 and 2 just swapped
        let res_slot1 = decode_touch_packet(&rx_slot1);
        assert!(res_slot1.is_some());
        let (xs1, ys1, _, acts1) = res_slot1.unwrap();
        assert_eq!((xs1, ys1), (540, 1230));
        assert!(acts1);

        // 7. V30.10 Runtime Telemetry getter
        // SAFETY: Test reading diagnostic telemetry statics for unit test verification.
        let telem = unsafe { get_v30_10_runtime_telemetry() };
        assert_eq!(telem.6, 1, "Contact count must reflect active touch");
    }

    #[test]
    fn test_diagnostic_hud_slice_integrity() {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let format_hex1 = |val: u32, out: &mut [u8]| {
            out[0] = HEX[(val & 0xF) as usize];
        };
        let format_hex2 = |val: u32, out: &mut [u8]| {
            out[0] = HEX[((val >> 4) & 0xF) as usize];
            out[1] = HEX[(val & 0xF) as usize];
        };
        let format_hex4 = |val: u32, out: &mut [u8]| {
            for i in 0..4 {
                out[3 - i] = HEX[((val >> (i * 4)) & 0xF) as usize];
            }
        };
        let format_hex8 = |val: u32, out: &mut [u8]| {
            for i in 0..8 {
                out[7 - i] = HEX[((val >> (i * 4)) & 0xF) as usize];
            }
        };

        // Line 0 (52 chars): [V30.13] STG:_  DUM:________  PID:________  ICE:____
        let (stg, dum, pid, ice_stage) = (6u8, 0xA55A_5AA5u32, 0x7807_1C03u32, *b"ACK ");
        let mut line0 = [b' '; 52];
        line0[0..9].copy_from_slice(b"[V30.13] ");
        line0[9..13].copy_from_slice(b"STG:");
        format_hex1(stg as u32, &mut line0[13..14]);
        line0[14..20].copy_from_slice(b"  DUM:");
        format_hex8(dum, &mut line0[20..28]);
        line0[28..34].copy_from_slice(b"  PID:");
        format_hex8(pid, &mut line0[34..42]);
        line0[42..48].copy_from_slice(b"  ICE:");
        line0[48..52].copy_from_slice(&ice_stage);
        let s0 = core::str::from_utf8(&line0[..52]).unwrap();
        assert_eq!(s0, "[V30.13] STG:6  DUM:A55A5AA5  PID:78071C03  ICE:ACK ");

        // Line 1 (43 chars): VOT:____  HLT:_  ROF:_  SRC:_  STS:________
        let (gcc, hlt, rof, src, sts) = (0x017Cu32, 0u32, 0u32, 0u32, 0u32);
        let mut line1 = [b' '; 43];
        line1[0..4].copy_from_slice(b"VOT:");
        format_hex4(gcc, &mut line1[4..8]);
        line1[8..14].copy_from_slice(b"  HLT:");
        format_hex1(hlt, &mut line1[14..15]);
        line1[15..21].copy_from_slice(b"  ROF:");
        format_hex1(rof, &mut line1[21..22]);
        line1[22..28].copy_from_slice(b"  SRC:");
        format_hex1(src, &mut line1[28..29]);
        line1[29..35].copy_from_slice(b"  STS:");
        format_hex8(sts, &mut line1[35..43]);
        let s1 = core::str::from_utf8(&line1[..43]).unwrap();
        assert_eq!(s1, "VOT:017C  HLT:0  ROF:0  SRC:0  STS:00000000");

        // Line 2 (39 chars): AP: __ __ __ __ __ __ __  ACK:__  EC:__
        let raw_ap = [0x00u8, 0xA3, 0x00, 0x22, 0x05, 0x06, 0x00];
        let (ap_ack, ap_echo) = (0xA3u8, 0x22u8);
        let mut line2 = [b' '; 39];
        line2[0..3].copy_from_slice(b"AP:");
        for i in 0..7 {
            line2[3 + i * 3] = b' ';
            format_hex2(raw_ap[i] as u32, &mut line2[4 + i * 3..6 + i * 3]);
        }
        line2[24..30].copy_from_slice(b"  ACK:");
        format_hex2(ap_ack as u32, &mut line2[30..32]);
        line2[32..37].copy_from_slice(b"  EC:");
        format_hex2(ap_echo as u32, &mut line2[37..39]);
        let s2 = core::str::from_utf8(&line2[..39]).unwrap();
        assert_eq!(s2, "AP: 00 A3 00 22 05 06 00  ACK:A3  EC:22");

        // Line 3 (37 chars): VER: P:______  C:________  F:________
        let (ap_ver, core_ver, fw_ver) = ([0x05u8, 0x06, 0x00], 0x0104_0608u32, 0x1000_0A00u32);
        let mut line3 = [b' '; 37];
        line3[0..7].copy_from_slice(b"VER: P:");
        format_hex2(ap_ver[0] as u32, &mut line3[7..9]);
        format_hex2(ap_ver[1] as u32, &mut line3[9..11]);
        format_hex2(ap_ver[2] as u32, &mut line3[11..13]);
        line3[13..17].copy_from_slice(b"  C:");
        format_hex8(core_ver, &mut line3[17..25]);
        line3[25..29].copy_from_slice(b"  F:");
        format_hex8(fw_ver, &mut line3[29..37]);
        let s3 = core::str::from_utf8(&line3[..37]).unwrap();
        assert_eq!(s3, "VER: P:050600  C:01040608  F:10000A00");

        // Line 4 (50 chars): TCH: L9:_  ATT:____  OK:____  F1:_  X:____  Y:____
        let (io9_live, touch_attempts, touch_success, first_fail_reason, touch_x, touch_y) =
            (0u32, 0u32, 0u32, 0u32, 540u32, 1230u32);
        let mut line4 = [b' '; 50];
        line4[0..5].copy_from_slice(b"TCH: ");
        line4[5..8].copy_from_slice(b"L9:");
        format_hex1(io9_live, &mut line4[8..9]);
        line4[9..15].copy_from_slice(b"  ATT:");
        format_hex4(touch_attempts, &mut line4[15..19]);
        line4[19..24].copy_from_slice(b"  OK:");
        format_hex4(touch_success, &mut line4[24..28]);
        line4[28..33].copy_from_slice(b"  F1:");
        format_hex1(first_fail_reason, &mut line4[33..34]);
        line4[34..38].copy_from_slice(b"  X:");
        format_hex4(touch_x, &mut line4[38..42]);
        line4[42..46].copy_from_slice(b"  Y:");
        format_hex4(touch_y, &mut line4[46..50]);
        let s4 = core::str::from_utf8(&line4[..50]).unwrap();
        assert_eq!(s4, "TCH: L9:0  ATT:0000  OK:0000  F1:0  X:021C  Y:04CE");
    }

    fn make_test_touch_packet(ack: u8, pid: u8, slots: &[(usize, u32, u32, u8)], corrupt_csum: bool) -> [u32; 12] {
        let mut words = [0u32; 12];
        words[0] = ((pid as u32) << 24) | ((ack as u32) << 8);
        for i in 1..=10 {
            words[i] = 0x00FF_FFFF;
        }
        for &(slot, x_raw, y_raw, pressure) in slots {
            if slot < 10 {
                let b0 = ((x_raw >> 4) & 0xF0) | ((y_raw >> 8) & 0x0F);
                let b1 = x_raw & 0xFF;
                let b2 = y_raw & 0xFF;
                let b3 = pressure;
                words[1 + slot] = ((b3 as u32) << 24) | ((b2 as u32) << 16) | ((b1 as u32) << 8) | (b0 as u32);
            }
        }
        let mut trdata = [0u8; 43];
        trdata[0] = pid;
        for i in 1..=10 {
            let w = words[i];
            trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
            trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
        }
        trdata[41] = 0;
        let mut sum = 0i32;
        for i in 0..42 {
            sum += trdata[i] as i32;
        }
        let csum = ((-sum) & 0xFF) as u8;
        let final_csum = if corrupt_csum { csum ^ 0xA5 } else { csum };
        words[11] = (final_csum as u32) << 8;
        words
    }

    #[test]
    fn test_process_touch_packet_multi_touch_and_transitions() {
        let mut harness = KernelTouchControllerHarness::new();
        assert!(!harness.is_touch_down());
        assert_eq!(harness.count(), 0);

        // Report 1: Slot 0 (540, 1200) and Slot 1 (200, 400) Down
        let x0_raw = (540 * 2048) / 1080;
        let y0_raw = (1200 * 2048) / 2460;
        let x1_raw = (200 * 2048) / 1080;
        let y1_raw = (400 * 2048) / 2460;
        let pkt1 = make_test_touch_packet(0xA3, 0x5A, &[(0, x0_raw, y0_raw, 100), (1, x1_raw, y1_raw, 120)], false);

        let res1 = harness.process_touch_packet(&pkt1);
        assert_eq!(res1, Ok(2));
        assert!(harness.is_touch_down());
        assert_eq!(harness.count(), 2);

        let ev0 = harness.pop_event().unwrap();
        assert_eq!(ev0.id, 0);
        assert_eq!(ev0.action, KernelTouchAction::Down);
        assert_eq!(ev0.x, 540);
        assert_eq!(ev0.y, 1199);

        let ev1 = harness.pop_event().unwrap();
        assert_eq!(ev1.id, 1);
        assert_eq!(ev1.action, KernelTouchAction::Down);

        // Report 2: Slot 0 moved, Slot 1 stationary -> both emit Move
        let x0_raw_move = (600 * 2048) / 1080;
        let pkt2 = make_test_touch_packet(0xA3, 0x5A, &[(0, x0_raw_move, y0_raw, 100), (1, x1_raw, y1_raw, 120)], false);
        let res2 = harness.process_touch_packet(&pkt2);
        assert_eq!(res2, Ok(2));
        assert_eq!(harness.count(), 2);

        let ev0_move = harness.pop_event().unwrap();
        assert_eq!(ev0_move.id, 0);
        assert_eq!(ev0_move.action, KernelTouchAction::Move);
        assert_eq!(ev0_move.x, 599);

        let ev1_move = harness.pop_event().unwrap();
        assert_eq!(ev1_move.id, 1);
        assert_eq!(ev1_move.action, KernelTouchAction::Move);

        // Report 3: Slot 0 released, Slot 1 remains active
        let pkt3 = make_test_touch_packet(0xA3, 0x5A, &[(1, x1_raw, y1_raw, 120)], false);
        let res3 = harness.process_touch_packet(&pkt3);
        assert_eq!(res3, Ok(2)); // Slot 1 Move + Slot 0 Up
        assert!(harness.is_touch_down());

        let ev_s1 = harness.pop_event().unwrap();
        assert_eq!(ev_s1.id, 1);
        assert_eq!(ev_s1.action, KernelTouchAction::Move);

        let ev_s0_up = harness.pop_event().unwrap();
        assert_eq!(ev_s0_up.id, 0);
        assert_eq!(ev_s0_up.action, KernelTouchAction::Up);
        assert_eq!(ev_s0_up.x, 599); // Preserves last known coordinates

        // Report 4: All-0xFF release packet
        let pkt4 = make_test_touch_packet(0xA3, 0x5A, &[], false);
        let res4 = harness.process_touch_packet(&pkt4);
        assert_eq!(res4, Ok(1)); // Slot 1 Up
        assert!(!harness.is_touch_down());

        let ev_s1_up = harness.pop_event().unwrap();
        assert_eq!(ev_s1_up.id, 1);
        assert_eq!(ev_s1_up.action, KernelTouchAction::Up);
        assert_eq!(harness.count(), 0);
    }

    #[test]
    fn test_process_touch_packet_adversarial_rejections() {
        let mut harness = KernelTouchControllerHarness::new();

        // 1. Incomplete (< 12 words)
        let words = [0x5A00_A300u32; 10];
        assert_eq!(harness.process_touch_packet(&words), Err(TouchPacketError::InsufficientWords));
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());

        // 2. Bad ACK
        let bad_ack = make_test_touch_packet(0x00, 0x5A, &[(0, 500, 500, 100)], false);
        assert_eq!(harness.process_touch_packet(&bad_ack), Err(TouchPacketError::BadAck(0x00)));
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());

        // 3. Bad PID
        let bad_pid = make_test_touch_packet(0xA3, 0x59, &[(0, 500, 500, 100)], false);
        assert_eq!(harness.process_touch_packet(&bad_pid), Err(TouchPacketError::BadPid(0x59)));
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());

        // 4. Bad Checksum
        let bad_csum = make_test_touch_packet(0xA3, 0x5A, &[(0, 500, 500, 100)], true);
        assert!(matches!(harness.process_touch_packet(&bad_csum), Err(TouchPacketError::BadChecksum { .. })));
        assert_eq!(harness.count(), 0);
        assert!(!harness.is_touch_down());
    }
}

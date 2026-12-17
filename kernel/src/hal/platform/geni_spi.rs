//! Qualcomm SM7150 QUPv3 GENI SPI Master Driver (FIFO Polling Mode)
//!
//! Grounded directly in Linux SM7150 references (`gcc-sm7150.c`, `clk-rcg2.c`,
//! `pinctrl-sm7150.c`, `geni-se.h`, `qcom-geni-se.c`, `spi-geni-qcom.c`) and
//! Motorola Moto G60 (`hanoip`) runtime DTB (`/soc/spi@0xa80000`, SE6 in QUPv3 Wrap 1).

#![allow(dead_code)]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const HANOIP_TLMM_SUMMARY_INTID: u32 = 240; // pinctrl@3400000: SPI 208 + 32
pub const HANOIP_SE6_SPI_INTID: u32 = 385; // spi@0xa80000: SPI 353 + 32

static GPIO9_IRQ_PENDING: AtomicBool = AtomicBool::new(false);
static GPIO9_IRQ_COUNT: AtomicU32 = AtomicU32::new(0);
static TLMM_NON_TOUCH_IRQ_STREAK: AtomicU32 = AtomicU32::new(0);
static TLMM_SUMMARY_MASKED: AtomicBool = AtomicBool::new(false);
static SE6_RECOVERY_COUNT: AtomicU32 = AtomicU32::new(0);
static TOUCH_IRQ_REGISTERED: AtomicBool = AtomicBool::new(false);

// SM7150 GCC Clock Controller base (`0x0010_0000`..`0x0016_0000` mapped in TTBR1)
pub const SM7150_GCC_BASE: usize = 0x0010_0000;
pub const GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1: usize = SM7150_GCC_BASE + 0x5200C;
pub const GCC_WRAP1_CORE_2X_CBCR: usize = SM7150_GCC_BASE + 0x18004;
pub const GCC_WRAP1_CORE_CBCR: usize = SM7150_GCC_BASE + 0x18008;
pub const GCC_WRAP1_M_AHB_CBCR: usize = SM7150_GCC_BASE + 0x1800C;
pub const GCC_WRAP1_S_AHB_CBCR: usize = SM7150_GCC_BASE + 0x18010;
pub const GCC_WRAP1_S0_CBCR: usize = SM7150_GCC_BASE + 0x18014;
pub const GCC_WRAP1_S0_CMD_RCGR: usize = SM7150_GCC_BASE + 0x18018;
pub const GCC_WRAP1_S0_CFG_RCGR: usize = SM7150_GCC_BASE + 0x1801C;
pub const GCC_WRAP1_S0_CMD_DFSR: usize = SM7150_GCC_BASE + 0x1802C;
pub const GCC_WRAP1_S0_PERF_DFSR0: usize = SM7150_GCC_BASE + 0x18034;

// Vote bits in GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1 (`0x5200C`)
pub const GCC_WRAP1_CLK_VOTE_MASK: u32 = (1 << 18) | (1 << 19) | (1 << 20) | (1 << 21) | (1 << 22);
const CBCR_CLK_OFF: u32 = 1 << 31;

// SM7150 TLMM NORTH tile (`0x0390_0000` inside `0x0340_0000..0x03A0_0000` mapped in TTBR1)
pub const TLMM_NORTH_BASE: usize = 0x0390_0000;
pub const GPIO_TP_RST: usize = 8;
pub const GPIO_TP_INT: usize = 9;
pub const GPIO_SE6_SPI_MISO: usize = 59;
pub const GPIO_SE6_SPI_MOSI: usize = 60;
pub const GPIO_SE6_SPI_CLK: usize = 61;
pub const GPIO_SE6_SPI_CS0: usize = 62;

// QUPv3 Wrap 1 SE0 (`spi@0xa80000`, Moto G60 DT `qupv3_se6_spi`)
pub const QUPV3_SE6_SPI_BASE: usize = 0x00A8_0000;

// Common GENI SE register offsets
const GENI_FORCE_DEFAULT_REG: usize = 0x0020;
const GENI_OUTPUT_CTRL: usize = 0x0024;
const SE_GENI_CGC_CTRL: usize = 0x0028;
const SE_GENI_STATUS: usize = 0x0040;
const GENI_SER_M_CLK_CFG: usize = 0x0048;
const GENI_IF_DISABLE_RO: usize = 0x0064;
const GENI_FW_REVISION_RO: usize = 0x0068;
const SE_GENI_CLK_SEL: usize = 0x007C;
const SE_GENI_BYTE_GRAN: usize = 0x0254;
const SE_GENI_DMA_MODE_EN: usize = 0x0258;
const SE_GENI_TX_PACKING_CFG0: usize = 0x0260;
const SE_GENI_TX_PACKING_CFG1: usize = 0x0264;
const SE_GENI_RX_PACKING_CFG0: usize = 0x0284;
const SE_GENI_RX_PACKING_CFG1: usize = 0x0288;
const SE_GENI_M_CMD0: usize = 0x0600;
const SE_GENI_M_CMD_CTRL_REG: usize = 0x0604;
const SE_GENI_M_IRQ_STATUS: usize = 0x0610;
const SE_GENI_M_IRQ_EN: usize = 0x0614;
const SE_GENI_M_IRQ_CLEAR: usize = 0x0618;
const SE_GENI_S_IRQ_CLEAR: usize = 0x0648;
const SE_GENI_TX_FIFO0: usize = 0x0700;
const SE_GENI_RX_FIFO0: usize = 0x0780;
const SE_GENI_TX_FIFO_STATUS: usize = 0x0800;
const SE_GENI_RX_FIFO_STATUS: usize = 0x0804;
const SE_GENI_TX_WATERMARK_REG: usize = 0x080C;
const SE_GENI_RX_WATERMARK_REG: usize = 0x0810;
const SE_GENI_RX_RFR_WATERMARK_REG: usize = 0x0814;
const SE_DMA_TX_IRQ_CLR: usize = 0x0C44;
const SE_DMA_RX_IRQ_CLR: usize = 0x0D44;
const SE_GSI_EVENT_EN: usize = 0x0E18;
const SE_IRQ_EN: usize = 0x0E1C;
const SE_HW_PARAM_0: usize = 0x0E24;
const SE_DMA_GENERAL_CFG: usize = 0x0E30;

// SPI protocol-specific GENI SE register offsets (`spi-geni-qcom.c`)
const SE_SPI_CPHA: usize = 0x0224;
const SE_SPI_LOOPBACK: usize = 0x022C;
const SE_SPI_CPOL: usize = 0x0230;
const SE_SPI_DEMUX_OUTPUT_INV: usize = 0x024C;
const SE_SPI_DEMUX_SEL: usize = 0x0250;
const SE_SPI_TRANS_CFG: usize = 0x025C;
const SE_SPI_WORD_LEN: usize = 0x0268;
const SE_SPI_TX_TRANS_LEN: usize = 0x026C;
const SE_SPI_RX_TRANS_LEN: usize = 0x0270;

pub const GENI_PROTO_SPI: u32 = 1;
const SPI_TX_ONLY: u32 = 1;
const SPI_RX_ONLY: u32 = 2;
const SPI_TX_RX_CMD: u32 = SPI_TX_ONLY | SPI_RX_ONLY;
const FRAGMENTATION_PARAM: u32 = 1 << 2;

const M_CMD_ACTIVE: u32 = 1 << 0;
const M_CMD_DONE: u32 = 1 << 0;
const M_CMD_ERR_MASK: u32 = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 24) | (1 << 25) | (1 << 28) | (1 << 29);
const RX_LAST_BIT: u32 = 1 << 31;
const RX_LAST_VALID_SHIFT: u32 = 28;
const RX_FIFO_WC_MASK: u32 = 0x01FF_FFFF;
const TX_FIFO_WC_MASK: u32 = 0x0FFF_FFFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpiInitStatus {
    NotRun,
    ClockHaltTimeout,
    UnsupportedProto,
    FifoDisabled,
    Ready,
}

#[derive(Debug, Clone, Copy)]
pub struct GeniSpiDiagnostics {
    pub status: SpiInitStatus,
    pub base_addr: usize,
    pub gcc_vote_before: u32,
    pub gcc_vote_after: u32,
    pub clk_halt_mask: u32,
    pub dfsr_cmd: u32,
    pub dfsr_perf0: u32,
    pub perf_dfsr_sel: u32,
    pub cfg_rcgr: u32,
    pub se_clk_sel_reg: u32,
    pub ser_m_clk_cfg: u32,
    pub se_spi_trans_cfg: u32,
    pub fw_revision: u32,
    pub protocol: u32,
    pub if_disable: u32,
    pub hw_param0: u32,
    pub tx_fifo_depth: u32,
    pub fifo_width_bits: u32,
    pub clk_sel_used: u32,
    pub clk_div_used: u32,
    pub m_cmd0_last: u32,
    pub inflight_trans_cfg: u32,
    pub inflight_m_cmd0: u32,
    pub inflight_geni_status: u32,
    pub tx_fifo_status_before: u32,
    pub tx_fifo_status_after: u32,
    pub last_tx_bytes: [u8; 4],
    pub last_tx_len: u8,
    pub xfer_count: u32,
    pub xfer_errors: u32,
    pub last_m_irq: u32,
    pub last_geni_status: u32,
    pub note: &'static str,
}

impl GeniSpiDiagnostics {
    pub const fn empty() -> Self {
        Self {
            status: SpiInitStatus::NotRun,
            base_addr: QUPV3_SE6_SPI_BASE,
            gcc_vote_before: 0,
            gcc_vote_after: 0,
            clk_halt_mask: 0,
            dfsr_cmd: 0,
            dfsr_perf0: 0,
            perf_dfsr_sel: 0,
            cfg_rcgr: 0,
            se_clk_sel_reg: 0,
            ser_m_clk_cfg: 0,
            se_spi_trans_cfg: 0,
            fw_revision: 0,
            protocol: 0,
            if_disable: 0,
            hw_param0: 0,
            tx_fifo_depth: 0,
            fifo_width_bits: 0,
            clk_sel_used: 0,
            clk_div_used: 0,
            m_cmd0_last: 0,
            inflight_trans_cfg: 0,
            inflight_m_cmd0: 0,
            inflight_geni_status: 0,
            tx_fifo_status_before: 0,
            tx_fifo_status_after: 0,
            last_tx_bytes: [0; 4],
            last_tx_len: 0,
            xfer_count: 0,
            xfer_errors: 0,
            last_m_irq: 0,
            last_geni_status: 0,
            note: "NOT INITIALIZED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeniSpiError {
    NotReady,
    InvalidLength,
    Busy,
    Timeout,
    HardwareError(u32),
}

static SE6_READY: AtomicBool = AtomicBool::new(false);
static mut SE6_DIAG: GeniSpiDiagnostics = GeniSpiDiagnostics::empty();

pub fn get_diagnostics() -> GeniSpiDiagnostics {
    unsafe { SE6_DIAG }
}

/// Pure helper: compute `(SE_GENI_*_PACKING_CFG0, CFG1, BYTE_GRAN)` matching
/// `qcom-geni-se.c::geni_se_config_packing(8, 4, true)` for 8-bit MSB-first SPI.
pub const fn compute_geni_packing_8bpw_4pack_msb() -> (u32, u32, u32) {
    let mut cfg = [0u32; 4];
    let mut idx = 7u32;
    let mut i = 0usize;
    while i < 4 {
        // start=idx[9:5], dir=1(MSB->LSB)[4], length=7(8 bits)[3:1], stop=0[0]
        cfg[i] = (idx << 5) | (1 << 4) | (7 << 1);
        idx += 8;
        i += 1;
    }
    cfg[3] |= 1; // STOP bit on last vector
    let cfg0 = cfg[0] | (cfg[1] << 10);
    let cfg1 = cfg[2] | (cfg[3] << 10);
    let byte_gran = 8 / 16; // 0 for 4x8 packing
    (cfg0, cfg1, byte_gran)
}

/// Pure helper: compute `SE_SPI_WORD_LEN` value (`bpw - 4`).
#[inline]
pub const fn compute_spi_word_len_reg(bits_per_word: u32) -> u32 {
    if bits_per_word >= 4 {
        (bits_per_word - 4) & 0x3FF
    } else {
        0
    }
}

/// Pure helper: pack up to 4 bytes into one 32-bit little-endian GENI FIFO word.
#[inline]
pub fn pack_fifo_word_le(chunk: &[u8]) -> u32 {
    let mut b = [0u8; 4];
    let n = core::cmp::min(chunk.len(), 4);
    b[..n].copy_from_slice(&chunk[..n]);
    u32::from_le_bytes(b)
}

/// Pure helper: compute GENI SE clock source frequency (kHz) from DFSR/RCGR register value.
#[inline]
pub const fn compute_se_khz_from_rcg(rcg: u32) -> u32 {
    let src_sel = (rcg >> 8) & 0x7;
    let parent_khz = match src_sel {
        0 => 19_200,
        1 => 600_000,
        6 => 300_000,
        _ => 19_200,
    };
    let hid_div = rcg & 0x1F;
    if hid_div <= 1 {
        parent_khz
    } else {
        (parent_khz * 2) / (hid_div + 1)
    }
}

/// Pure helper: select safe GENI clock index & SER divider keeping SCLK <= `max_sclk_khz`
/// across both DFSR-enabled and non-DFSR (`GCC_WRAP1_S0_CFG_RCGR`) configurations.
pub const fn select_safe_clk_cfg_with_rcgr(
    dfsr_enabled: bool,
    perf_regs: &[u32; 8],
    cfg_rcgr: u32,
    max_sclk_khz: u32,
) -> (u32, u32) {
    let cap_khz = if max_sclk_khz == 0 { 2_400 } else { max_sclk_khz };
    let (sel_idx, se_khz) = if dfsr_enabled {
        let mut tcxo_idx: Option<usize> = None;
        let mut best_idx = 0usize;
        let mut best_khz = u32::MAX;
        let mut idx = 0usize;
        while idx < 8 {
            let reg = perf_regs[idx];
            if ((reg >> 8) & 0x7) == 0 && tcxo_idx.is_none() {
                tcxo_idx = Some(idx);
            }
            let k = compute_se_khz_from_rcg(reg);
            if k < best_khz {
                best_khz = k;
                best_idx = idx;
            }
            idx += 1;
        }
        if let Some(ti) = tcxo_idx {
            (ti as u32, compute_se_khz_from_rcg(perf_regs[ti]))
        } else {
            (best_idx as u32, best_khz)
        }
    } else {
        (0, compute_se_khz_from_rcg(cfg_rcgr))
    };

    let mut div = se_khz.saturating_add(cap_khz.saturating_sub(1)) / cap_khz;
    if div < 1 {
        div = 1;
    } else if div > 0xFFF {
        div = 0xFFF;
    }
    (sel_idx, div)
}

/// Pure helper: select conservative DFSR index (prefer TCXO `src_sel == 0`) & SER divider.
pub const fn select_conservative_clk_cfg(dfsr_enabled: bool, perf_regs: &[u32; 8]) -> (u32, u32) {
    if dfsr_enabled {
        let mut idx = 0usize;
        while idx < 8 {
            let src_sel = (perf_regs[idx] >> 8) & 0x7;
            if src_sel == 0 {
                // BI_TCXO (19.2 MHz) with divider=8 => ~2.4 MHz SCLK (or less if RCG pre-divided)
                return (idx as u32, 8);
            }
            idx += 1;
        }
        (0, 16)
    } else {
        // Non-DFS: default RCG is TCXO (19.2 MHz) or bootloader config; div=8 gives ~2.4 MHz
        (0, 8)
    }
}

/// Pure helper: extract up to 4 valid RX bytes from a 32-bit little-endian GENI RX FIFO word.
#[inline]
pub fn extract_fifo_rx_bytes(
    word: u32,
    is_final_word: bool,
    last_valid: usize,
    remaining: usize,
) -> ([u8; 4], usize) {
    let bytes = word.to_le_bytes();
    let valid = if is_final_word && last_valid > 0 && last_valid < 4 {
        last_valid
    } else {
        4
    };
    let take = core::cmp::min(valid, remaining);
    (bytes, take)
}

/// Pure helper: compute nominal GENI SPI SCLK (kHz) from live DFSR/RCGR and `GENI_SER_M_CLK_CFG`.
pub const fn compute_spi_sclk_khz(
    dfsr_cmd: u32,
    perf_dfsr_sel: u32,
    cfg_rcgr: u32,
    ser_m_clk_cfg: u32,
) -> u32 {
    let rcg = if (dfsr_cmd & 1) != 0 { perf_dfsr_sel } else { cfg_rcgr };
    let se_khz = compute_se_khz_from_rcg(rcg);
    let ser_div = (ser_m_clk_cfg >> 4) & 0xFFF;
    let eff_div = if ser_div == 0 { 1 } else { ser_div };
    se_khz / eff_div
}

/// Pure helper: compute measured wire/transfer throughput in kbps from `CNTPCT_EL0` ticks.
pub const fn compute_measured_kbps(bytes: u64, elapsed_ticks: u64, timer_freq_hz: u64) -> u32 {
    if elapsed_ticks == 0 || timer_freq_hz == 0 || bytes == 0 {
        return 0;
    }
    ((bytes.saturating_mul(8).saturating_mul(timer_freq_hz)) / elapsed_ticks.saturating_mul(1000)) as u32
}

/// Public timer counter helpers for hardware SPI timing measurement.
pub fn read_cntpct_raw() -> u64 {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        read_cntpct()
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        0
    }
}

pub fn read_cntfrq_raw() -> u64 {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let freq: u64;
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nostack));
        if freq >= 1000 { freq } else { 19_200_000 }
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        19_200_000
    }
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn mmio_read(phys: usize) -> u32 {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(phys);
    core::ptr::read_volatile(ptr)
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn mmio_write(phys: usize, val: u32) {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(phys);
    core::ptr::write_volatile(ptr, val);
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline]
unsafe fn read_cntpct() -> u64 {
    let c: u64;
    core::arch::asm!("mrs {}, cntpct_el0", out(reg) c, options(nomem, nostack));
    c
}

#[cfg(all(not(test), target_arch = "aarch64"))]
pub fn delay_us(us: u64) {
    let ticks = us.saturating_mul(19_200) / 1000;
    let ticks = if ticks == 0 { 20 } else { ticks };
    unsafe {
        let start = read_cntpct();
        while read_cntpct().wrapping_sub(start) < ticks {
            crate::hal::platform::qcom_watchdog::pet();
            core::hint::spin_loop();
        }
    }
}

#[cfg(any(test, not(target_arch = "aarch64")))]
pub fn delay_us(_us: u64) {}

pub fn delay_ms(ms: u64) {
    for _ in 0..ms {
        delay_us(1000);
    }
}

/// Configure SM7150 TLMM NORTH (`0x0390_0000`) pinmux and initial states for:
/// - GPIO 59..62 (`qup10` SPI func 1, 6 mA, pull-disable)
/// - GPIO 8 (`TP_RST`, func 0 GPIO output, initially HIGH, 8 mA)
/// - GPIO 9 (`TP_INT`, func 0 GPIO input, pull-up, 8 mA, falling-edge latch)
pub fn configure_touch_and_spi_pins() {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let spi_ctl: u32 = (2 << 6) | (1 << 2); // drv=6mA(2), func=1(qup10), pull=0, oe=0
        for pin in [GPIO_SE6_SPI_MISO, GPIO_SE6_SPI_MOSI, GPIO_SE6_SPI_CLK, GPIO_SE6_SPI_CS0] {
            let ctl_addr = TLMM_NORTH_BASE + pin * 0x1000;
            mmio_write(ctl_addr, spi_ctl);
        }

        // Set RST output HIGH before enabling OE to avoid spurious low pulse
        let rst_ctl_addr = TLMM_NORTH_BASE + GPIO_TP_RST * 0x1000;
        let rst_io_addr = rst_ctl_addr + 0x4;
        mmio_write(rst_io_addr, 1 << 1); // OUT = 1
        mmio_write(rst_ctl_addr, (1 << 9) | (3 << 6) | 3); // OE=1, drv=8mA(3), pull=UP(3), func=0

        // Configure INT (GPIO 9) as input with pull-up, RAW_STATUS_ENABLE (bit 4), and falling-edge latch
        let int_ctl_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000;
        mmio_write(int_ctl_addr, (3 << 6) | 3); // OE=0, drv=8mA(3), pull=UP(3), func=0
        // target=kpss(3)<<5, raw_status_en=1<<4, detect=falling-edge(2)<<2, polarity=0<<1, enable=1
        mmio_write(int_ctl_addr + 0x8, (3 << 5) | (1 << 4) | (2 << 2) | 1);
        // Qualcomm SM7150 TLMM INTR_STATUS clears bit 0 when written 0 (`val &= ~BIT(0)` per msm_gpio_irq_ack)
        let intr_st = mmio_read(int_ctl_addr + 0xC);
        mmio_write(int_ctl_addr + 0xC, intr_st & !1);
        GPIO9_IRQ_PENDING.store(false, Ordering::Release);
        TLMM_NON_TOUCH_IRQ_STREAK.store(0, Ordering::Release);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }
}

/// Lock-free GICv3 SPI handler for TLMM summary (`INTID 240`, SPI 208) servicing `GPIO 9` (`TP_INT`).
/// Includes an automatic storm guard so unrelated bootloader-enabled TLMM pins never lock Core 0.
#[cfg(all(not(test), target_arch = "aarch64"))]
fn handle_tlmm_touch_spi_irq(_intid: u32) {
    unsafe {
        let io_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0x4;
        let intr_st_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0xC;
        let intr_st = mmio_read(intr_st_addr);
        let level_low = (mmio_read(io_addr) & 1) == 0;
        let edge = (intr_st & 1) != 0;
        if edge {
            mmio_write(intr_st_addr, intr_st & !1);
            core::arch::asm!("dsb sy", options(nostack));
        }
        if edge || level_low {
            TLMM_NON_TOUCH_IRQ_STREAK.store(0, Ordering::Release);
            GPIO9_IRQ_PENDING.store(true, Ordering::Release);
            GPIO9_IRQ_COUNT.fetch_add(1, Ordering::Relaxed);
        } else {
            let streak = TLMM_NON_TOUCH_IRQ_STREAK.fetch_add(1, Ordering::Relaxed).saturating_add(1);
            if streak >= 8 {
                // Another TLMM pin is holding summary IRQ active; mask summary IRQ cleanly and use polling.
                crate::drivers::gicv3::disable_irq_lockfree(HANOIP_TLMM_SUMMARY_INTID);
                TLMM_SUMMARY_MASKED.store(true, Ordering::Release);
                TOUCH_IRQ_REGISTERED.store(false, Ordering::Release);
            }
        }
    }
}

/// Register the TLMM summary SPI handler (`INTID 240`) with GICv3 when active.
pub fn register_touch_irq_handler() -> bool {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        if TOUCH_IRQ_REGISTERED.load(Ordering::Acquire) {
            return true;
        }
        TLMM_SUMMARY_MASKED.store(false, Ordering::Release);
        TLMM_NON_TOUCH_IRQ_STREAK.store(0, Ordering::Release);
        if crate::drivers::gicv3::register_spi_handler(
            HANOIP_TLMM_SUMMARY_INTID,
            true,
            handle_tlmm_touch_spi_irq,
        )
        .is_ok()
        {
            TOUCH_IRQ_REGISTERED.store(true, Ordering::Release);
            return true;
        }
    }
    false
}

/// Unregister TLMM touch interrupt handler from GICv3 cleanly.
pub fn unregister_touch_irq_handler() {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        if TOUCH_IRQ_REGISTERED.swap(false, Ordering::AcqRel) {
            crate::drivers::gicv3::unregister_spi_handler(HANOIP_TLMM_SUMMARY_INTID);
        }
    }
    GPIO9_IRQ_PENDING.store(false, Ordering::Release);
}

#[inline]
pub fn get_touch_irq_latch_count() -> u32 {
    GPIO9_IRQ_COUNT.load(Ordering::Relaxed)
}

#[inline]
pub fn is_touch_irq_registered() -> bool {
    TOUCH_IRQ_REGISTERED.load(Ordering::Acquire)
}

#[inline]
pub fn is_tlmm_summary_irq_masked() -> bool {
    TLMM_SUMMARY_MASKED.load(Ordering::Acquire)
}

#[inline]
pub fn get_touch_bus_recovery_count() -> u32 {
    SE6_RECOVERY_COUNT.load(Ordering::Relaxed)
}

/// Non-destructively inspect `(irq_latched, level_low, tlmm_edge)` without clearing pending state.
pub fn peek_touch_int_pending_detailed() -> (bool, bool, bool) {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let io_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0x4;
        let intr_st_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0xC;
        let irq_latched = GPIO9_IRQ_PENDING.load(Ordering::Acquire);
        let level_low = (mmio_read(io_addr) & 1) == 0;
        let edge = (mmio_read(intr_st_addr) & 1) != 0;
        (irq_latched, level_low, edge)
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        (false, false, false)
    }
}

/// Explicitly clear software IRQ latch and TLMM `INTR_STATUS` edge after an SPI read attempt.
pub fn ack_touch_int_processed() {
    GPIO9_IRQ_PENDING.store(false, Ordering::Release);
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let intr_st_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0xC;
        let intr_st = mmio_read(intr_st_addr);
        if (intr_st & 1) != 0 {
            mmio_write(intr_st_addr, intr_st & !1);
            core::arch::asm!("dsb sy", options(nostack));
        }
    }
}

/// Non-destructively check whether `TP_INT` (`GPIO 9`) is pending via IRQ latch or active-low level.
pub fn peek_touch_int_pending() -> bool {
    let (irq_latched, level_low, edge) = peek_touch_int_pending_detailed();
    irq_latched || level_low || edge
}

/// Read TP_INT (GPIO 9) level + GICv3/TLMM edge latch: returns `true` if INT is low OR edge-latched.
pub fn poll_touch_int_asserted() -> bool {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let irq_latched = GPIO9_IRQ_PENDING.swap(false, Ordering::AcqRel);
        let io_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0x4;
        let intr_st_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0xC;
        let level_low = (mmio_read(io_addr) & 1) == 0;
        let intr_st = mmio_read(intr_st_addr);
        let edge = (intr_st & 1) != 0;
        if edge {
            // Active write-0 clear on SM7150 TLMM INTR_STATUS
            mmio_write(intr_st_addr, intr_st & !1);
            core::arch::asm!("dsb sy", options(nostack));
        }
        irq_latched || level_low || edge
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        false
    }
}

/// Read raw GPIO 9 (`TP_INT`) electrical input bit (`0` = low, `1` = high).
pub fn read_touch_int_raw() -> u8 {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let io_addr = TLMM_NORTH_BASE + GPIO_TP_INT * 0x1000 + 0x4;
        (mmio_read(io_addr) & 1) as u8
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        1
    }
}

/// Read raw GPIO 8 (`TP_RST`) output latch bit (`0` = low, `1` = high).
pub fn read_tp_reset_out_raw() -> u8 {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let rst_io_addr = TLMM_NORTH_BASE + GPIO_TP_RST * 0x1000 + 0x4;
        ((mmio_read(rst_io_addr) >> 1) & 1) as u8
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        1
    }
}

/// Drive TP_RST (GPIO 8) explicitly.
pub fn set_tp_reset_high(high: bool) {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let rst_io_addr = TLMM_NORTH_BASE + GPIO_TP_RST * 0x1000 + 0x4;
        mmio_write(rst_io_addr, if high { 1 << 1 } else { 0 });
        core::arch::asm!("dsb sy", options(nostack));
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    let _ = high;
}

/// Hardware reset pulse required by `ilitek_v3_qcom.c`:
/// HIGH (1 ms) -> LOW (5 ms) -> HIGH (55 ms).
pub fn pulse_tp_hardware_reset(edge_delay_ms: u64) {
    set_tp_reset_high(true);
    delay_ms(1);
    set_tp_reset_high(false);
    delay_ms(5);
    set_tp_reset_high(true);
    delay_ms(if edge_delay_ms < 50 { 50 } else { edge_delay_ms });
}

/// Initialize GCC Wrap 1 SE0 clocks, verify QUPv3 SE6 protocol FW is loaded (`GENI_PROTO_SPI == 1`),
/// and bring SE6 into FIFO SPI Mode 0 (CS0, 8-bit MSB-first).
#[cfg(not(test))]
pub fn init_qupv3_se6_spi() -> GeniSpiDiagnostics {
    let mut diag = GeniSpiDiagnostics::empty();

    #[cfg(target_arch = "aarch64")]
    unsafe {
        // 1. Vote on all Wrap 1 SE0 clocks via GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1 (0x0015_200C)
        let vote_before = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1);
        diag.gcc_vote_before = vote_before;
        mmio_write(
            GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1,
            vote_before | GCC_WRAP1_CLK_VOTE_MASK,
        );
        core::arch::asm!("dsb sy", "isb", options(nostack));
        diag.gcc_vote_after = mmio_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1);

        // Ensure RCG branch root is enabled if not DFS-bypassed, and poll halt bits (CLK_OFF == 0)
        let halt_regs = [
            GCC_WRAP1_CORE_2X_CBCR,
            GCC_WRAP1_CORE_CBCR,
            GCC_WRAP1_M_AHB_CBCR,
            GCC_WRAP1_S_AHB_CBCR,
            GCC_WRAP1_S0_CBCR,
        ];
        let mut halt_mask = 0u32;
        for _ in 0..2000 {
            halt_mask = 0;
            for (idx, &addr) in halt_regs.iter().enumerate() {
                if (mmio_read(addr) & CBCR_CLK_OFF) != 0 {
                    halt_mask |= 1 << idx;
                }
            }
            if halt_mask == 0 {
                break;
            }
            delay_us(10);
        }
        diag.clk_halt_mask = halt_mask;

        diag.dfsr_cmd = mmio_read(GCC_WRAP1_S0_CMD_DFSR);
        diag.dfsr_perf0 = mmio_read(GCC_WRAP1_S0_PERF_DFSR0);
        diag.cfg_rcgr = mmio_read(GCC_WRAP1_S0_CFG_RCGR);

        if halt_mask != 0 {
            diag.status = SpiInitStatus::ClockHaltTimeout;
            diag.note = "GCC WRAP1 CLOCK CLK_OFF TIMEOUT";
            SE6_DIAG = diag;
            SE6_READY.store(false, Ordering::Release);
            return diag;
        }

        // 2. Now SE6 AHB/Core/SE clocks are verified live; safely probe GENI identity registers
        let se = QUPV3_SE6_SPI_BASE;
        let fw_rev = mmio_read(se + GENI_FW_REVISION_RO);
        let if_dis = mmio_read(se + GENI_IF_DISABLE_RO);
        let hw0 = mmio_read(se + SE_HW_PARAM_0);
        let proto = (fw_rev >> 8) & 0xFF;

        diag.fw_revision = fw_rev;
        diag.protocol = proto;
        diag.if_disable = if_dis;
        diag.hw_param0 = hw0;
        diag.tx_fifo_depth = ((hw0 >> 16) & 0x3F).max(16);
        diag.fifo_width_bits = ((hw0 >> 24) & 0x3F).max(32);

        if proto != GENI_PROTO_SPI {
            diag.status = SpiInitStatus::UnsupportedProto;
            diag.note = if proto == 0 || proto == 0xFF {
                "SE6 NO SPI FW LOADED (TZ/QUPV3 FW MISSING)"
            } else {
                "SE6 NON-SPI PROTOCOL PROGRAMMED IN SE RAM"
            };
            SE6_DIAG = diag;
            SE6_READY.store(false, Ordering::Release);
            return diag;
        }

        // Check if FIFO interface is strictly disabled vs usable
        if (if_dis & 1) != 0 {
            // Note: spi-geni-qcom falls back to FIFO when no GPI DMA channels exist;
            // still record if FIFO_IF_DISABLE was set by TZ/bootloader.
            diag.note = "WARN: FIFO_IF_DISABLE=1, ATTEMPTING FIFO FALLBACK";
        }

        // 3. Configure TLMM pinmux (SPI6 + TP RST/INT) before enabling GENI IO outputs
        configure_touch_and_spi_pins();

        // 4. Cancel any stale active command on primary sequencer
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1); // M_GENI_CMD_ABORT
            delay_us(500);
        }

        // 5. Clear IRQs & enable CGC + GENI output control (`qcom-geni-se.c::geni_se_init`)
        mmio_write(se + SE_GSI_EVENT_EN, 0);
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
        mmio_write(se + SE_GENI_S_IRQ_CLEAR, 0xFFFF_FFFF);
        mmio_write(se + SE_DMA_TX_IRQ_CLR, 0xFFFF_FFFF);
        mmio_write(se + SE_DMA_RX_IRQ_CLR, 0xFFFF_FFFF);
        mmio_write(se + SE_IRQ_EN, 0xFFFF_FFFF);

        let cgc = mmio_read(se + SE_GENI_CGC_CTRL);
        mmio_write(se + SE_GENI_CGC_CTRL, cgc | 0x7F);
        let dgc = mmio_read(se + SE_DMA_GENERAL_CFG);
        mmio_write(se + SE_DMA_GENERAL_CFG, dgc | 0x0F);
        mmio_write(se + GENI_OUTPUT_CTRL, 0x7F);
        mmio_write(se + GENI_FORCE_DEFAULT_REG, 1);

        let depth = diag.tx_fifo_depth;
        mmio_write(se + SE_GENI_RX_WATERMARK_REG, depth.saturating_sub(3));
        mmio_write(se + SE_GENI_RX_RFR_WATERMARK_REG, depth.saturating_sub(2));
        mmio_write(se + SE_GENI_TX_WATERMARK_REG, 0);

        // Enable status bits in SE_GENI_M_IRQ_EN for polling SE_GENI_M_IRQ_STATUS
        mmio_write(
            se + SE_GENI_M_IRQ_EN,
            M_CMD_DONE | M_CMD_ERR_MASK | (1 << 4) | (1 << 5) | (1 << 26) | (1 << 27) | (1 << 30),
        );
        // Select FIFO mode (`GENI_DMA_MODE_EN = 0`)
        mmio_write(se + SE_GENI_DMA_MODE_EN, 0);

        // 6. Configure SPI Mode 0, CS0, 8-bit MSB-first packing
        mmio_write(se + SE_SPI_LOOPBACK, 0);
        mmio_write(se + SE_SPI_DEMUX_SEL, 0);
        mmio_write(se + SE_SPI_CPHA, 0);
        mmio_write(se + SE_SPI_CPOL, 0);
        mmio_write(se + SE_SPI_DEMUX_OUTPUT_INV, 0);
        let trans_cfg = mmio_read(se + SE_SPI_TRANS_CFG);
        mmio_write(se + SE_SPI_TRANS_CFG, trans_cfg & !(1 << 1)); // Clear CS_TOGGLE

        let (cfg0, cfg1, gran) = compute_geni_packing_8bpw_4pack_msb();
        mmio_write(se + SE_GENI_TX_PACKING_CFG0, cfg0);
        mmio_write(se + SE_GENI_TX_PACKING_CFG1, cfg1);
        mmio_write(se + SE_GENI_RX_PACKING_CFG0, cfg0);
        mmio_write(se + SE_GENI_RX_PACKING_CFG1, cfg1);
        mmio_write(se + SE_GENI_BYTE_GRAN, gran);
        mmio_write(se + SE_SPI_WORD_LEN, compute_spi_word_len_reg(8));

        // 7. Set conservative SPI clock (<= 2.4 MHz across DFSR and non-DFSR CFG_RCGR)
        let mut perf = [0u32; 8];
        for i in 0..8 {
            perf[i] = mmio_read(GCC_WRAP1_S0_PERF_DFSR0 + i * 4);
        }
        let (clk_sel, clk_div) =
            select_safe_clk_cfg_with_rcgr((diag.dfsr_cmd & 1) != 0, &perf, diag.cfg_rcgr, 2_400);
        diag.clk_sel_used = clk_sel;
        diag.clk_div_used = clk_div;
        diag.perf_dfsr_sel = perf[(clk_sel as usize) & 0x7];
        mmio_write(se + SE_GENI_CLK_SEL, clk_sel & 0x7);
        mmio_write(se + GENI_SER_M_CLK_CFG, ((clk_div & 0xFFF) << 4) | 1);
        core::arch::asm!("dsb sy", "isb", options(nostack));
        diag.se_clk_sel_reg = mmio_read(se + SE_GENI_CLK_SEL);
        diag.ser_m_clk_cfg = mmio_read(se + GENI_SER_M_CLK_CFG);
        diag.se_spi_trans_cfg = mmio_read(se + SE_SPI_TRANS_CFG);

        diag.status = SpiInitStatus::Ready;
        if diag.note == "NOT INITIALIZED" {
            diag.note = "QUPV3 SE6 GENI FIFO SPI ACTIVE";
        }
        SE6_DIAG = diag;
        SE6_READY.store(true, Ordering::Release);
    }

    diag
}

/// Attempt bounded recovery of a wedged GENI SE6 SPI sequencer/FIFO without blocking.
pub fn recover_se6_bus() -> bool {
    SE6_RECOVERY_COUNT.fetch_add(1, Ordering::Relaxed);
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        if !SE6_READY.load(Ordering::Acquire) {
            return init_qupv3_se6_spi().status == SpiInitStatus::Ready;
        }
        let se = QUPV3_SE6_SPI_BASE;
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1); // M_GENI_CMD_ABORT
            delay_us(500);
            if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
                mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 0); // M_GENI_CMD_CANCEL fallback
                delay_us(500);
            }
        }
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
        let rx_st = mmio_read(se + SE_GENI_RX_FIFO_STATUS);
        let words = (rx_st & RX_FIFO_WC_MASK) as usize;
        for _ in 0..core::cmp::min(words, 64) {
            let _ = mmio_read(se + SE_GENI_RX_FIFO0);
        }
        core::arch::asm!("dsb sy", "isb", options(nostack));
        (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) == 0
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        false
    }
}

/// Execute synchronous polled GENI FIFO SPI transfer (`SPI_WRITE` when `rx_buf` is `None`,
/// `SPI_TX_ONLY | SPI_RX_ONLY` full-duplex when `rx_buf` is `Some`).
pub fn spi_transfer_fifo(tx_buf: &[u8], mut rx_buf: Option<&mut [u8]>) -> Result<(), GeniSpiError> {
    if !SE6_READY.load(Ordering::Acquire) {
        return Err(GeniSpiError::NotReady);
    }
    if tx_buf.is_empty() || tx_buf.len() > 0x00FF_FFFF {
        return Err(GeniSpiError::InvalidLength);
    }
    if let Some(ref rx) = rx_buf {
        if rx.len() != tx_buf.len() {
            return Err(GeniSpiError::InvalidLength);
        }
    }

    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let se = QUPV3_SE6_SPI_BASE;
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 && !recover_se6_bus() {
            return Err(GeniSpiError::Busy);
        }

        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);

        let len = tx_buf.len() as u32;
        mmio_write(se + SE_SPI_TX_TRANS_LEN, len);

        let opcode = if rx_buf.is_some() {
            mmio_write(se + SE_SPI_RX_TRANS_LEN, len);
            SPI_TX_RX_CMD
        } else {
            mmio_write(se + SE_SPI_RX_TRANS_LEN, 0);
            SPI_TX_ONLY
        };

        // Record trailing 4 TX bytes & CS/CMD0 hardware config for empirical wire audit
        let start_tail = tx_buf.len().saturating_sub(4);
        let tail = &tx_buf[start_tail..];
        let mut last4 = [0u8; 4];
        last4[..tail.len()].copy_from_slice(tail);
        SE6_DIAG.last_tx_bytes = last4;
        SE6_DIAG.last_tx_len = tx_buf.len().min(255) as u8;
        SE6_DIAG.se_spi_trans_cfg = mmio_read(se + SE_SPI_TRANS_CFG);

        // Ensure CS stays low throughout this single transfer (`FRAGMENTATION = 0`)
        let m_cmd = opcode << 27;
        SE6_DIAG.m_cmd0_last = m_cmd;
        SE6_DIAG.tx_fifo_status_before = mmio_read(se + SE_GENI_TX_FIFO_STATUS);
        mmio_write(se + SE_GENI_M_CMD0, m_cmd);

        let depth = SE6_DIAG.tx_fifo_depth.max(16);
        let mut tx_off = 0usize;
        let mut rx_off = 0usize;

        // Prime initial TX FIFO words before waiting for RX/CMD_DONE, and sample
        // TRANS_CFG / M_CMD0 / GENI_STATUS mid-transfer while TX FIFO is actively shifting.
        let mut inflight_sampled = false;
        while tx_off < tx_buf.len() {
            let tx_wc = mmio_read(se + SE_GENI_TX_FIFO_STATUS) & TX_FIFO_WC_MASK;
            if tx_wc >= depth.saturating_sub(1) {
                break;
            }
            let w = pack_fifo_word_le(&tx_buf[tx_off..]);
            mmio_write(se + SE_GENI_TX_FIFO0, w);
            if !inflight_sampled {
                inflight_sampled = true;
                SE6_DIAG.inflight_trans_cfg = mmio_read(se + SE_SPI_TRANS_CFG);
                SE6_DIAG.inflight_m_cmd0 = mmio_read(se + SE_GENI_M_CMD0);
                SE6_DIAG.inflight_geni_status = mmio_read(se + SE_GENI_STATUS);
            }
            tx_off = core::cmp::min(tx_off + 4, tx_buf.len());
        }

        let start = read_cntpct();
        let timeout_ticks = 400 * 19_200; // 400 ms hard upper bound
        let mut cmd_done = false;
        let mut observed_irq = 0u32;

        loop {
            crate::hal::platform::qcom_watchdog::pet();

            // Drain RX FIFO continuously to prevent RX overflow on longer duplex reads
            if let Some(ref mut rx) = rx_buf {
                let rx_st = mmio_read(se + SE_GENI_RX_FIFO_STATUS);
                let words = (rx_st & RX_FIFO_WC_MASK) as usize;
                let rx_last = (rx_st & RX_LAST_BIT) != 0;
                let last_valid = ((rx_st >> RX_LAST_VALID_SHIFT) & 0x7) as usize;
                let mut w_idx = 0usize;
                while w_idx < words && rx_off < rx.len() {
                    let word = mmio_read(se + SE_GENI_RX_FIFO0);
                    let (bytes, take) = extract_fifo_rx_bytes(
                        word,
                        w_idx + 1 == words && rx_last,
                        last_valid,
                        rx.len() - rx_off,
                    );
                    rx[rx_off..rx_off + take].copy_from_slice(&bytes[..take]);
                    rx_off += take;
                    w_idx += 1;
                }
            } else {
                // Flush unexpected RX if any
                let rx_st = mmio_read(se + SE_GENI_RX_FIFO_STATUS);
                let words = (rx_st & RX_FIFO_WC_MASK) as usize;
                for _ in 0..words {
                    let _ = mmio_read(se + SE_GENI_RX_FIFO0);
                }
            }

            // Feed remaining TX bytes while FIFO has space
            while tx_off < tx_buf.len() {
                let tx_wc = mmio_read(se + SE_GENI_TX_FIFO_STATUS) & TX_FIFO_WC_MASK;
                if tx_wc >= depth {
                    break;
                }
                let w = pack_fifo_word_le(&tx_buf[tx_off..]);
                mmio_write(se + SE_GENI_TX_FIFO0, w);
                tx_off = core::cmp::min(tx_off + 4, tx_buf.len());
            }

            let m_irq = mmio_read(se + SE_GENI_M_IRQ_STATUS);
            if m_irq != 0 {
                observed_irq |= m_irq;
                mmio_write(se + SE_GENI_M_IRQ_CLEAR, m_irq);
            }

            if (observed_irq & M_CMD_ERR_MASK) != 0 {
                SE6_DIAG.xfer_errors = SE6_DIAG.xfer_errors.wrapping_add(1);
                SE6_DIAG.last_m_irq = observed_irq;
                SE6_DIAG.last_geni_status = mmio_read(se + SE_GENI_STATUS);
                mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1); // Abort cleanly
                return Err(GeniSpiError::HardwareError(observed_irq));
            }

            if (observed_irq & M_CMD_DONE) != 0 {
                cmd_done = true;
                // Drain any final RX FIFO word flushed simultaneously with M_CMD_DONE.
                if let Some(ref mut rx) = rx_buf {
                    if rx_off < rx.len() {
                        let rx_st = mmio_read(se + SE_GENI_RX_FIFO_STATUS);
                        let words = (rx_st & RX_FIFO_WC_MASK) as usize;
                        let rx_last = (rx_st & RX_LAST_BIT) != 0;
                        let last_valid = ((rx_st >> RX_LAST_VALID_SHIFT) & 0x7) as usize;
                        let mut w_idx = 0usize;
                        while w_idx < words && rx_off < rx.len() {
                            let word = mmio_read(se + SE_GENI_RX_FIFO0);
                            let (bytes, take) = extract_fifo_rx_bytes(
                                word,
                                w_idx + 1 == words && rx_last,
                                last_valid,
                                rx.len() - rx_off,
                            );
                            rx[rx_off..rx_off + take].copy_from_slice(&bytes[..take]);
                            rx_off += take;
                            w_idx += 1;
                        }
                    }
                }
            }

            let rx_satisfied = match rx_buf {
                Some(ref rx) => rx_off >= rx.len(),
                None => true,
            };

            if cmd_done && tx_off >= tx_buf.len() && rx_satisfied {
                break;
            }

            if read_cntpct().wrapping_sub(start) >= timeout_ticks {
                SE6_DIAG.xfer_errors = SE6_DIAG.xfer_errors.wrapping_add(1);
                SE6_DIAG.last_m_irq = observed_irq;
                SE6_DIAG.last_geni_status = mmio_read(se + SE_GENI_STATUS);
                mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1);
                return Err(GeniSpiError::Timeout);
            }
            core::hint::spin_loop();
        }

        SE6_DIAG.xfer_count = SE6_DIAG.xfer_count.wrapping_add(1);
        SE6_DIAG.last_m_irq = observed_irq;
        SE6_DIAG.last_geni_status = mmio_read(se + SE_GENI_STATUS);
        SE6_DIAG.tx_fifo_status_after = mmio_read(se + SE_GENI_TX_FIFO_STATUS);
        Ok(())
    }

    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        let _ = (&tx_buf, &mut rx_buf);
        Err(GeniSpiError::NotReady)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_geni_spi_packing_and_word_len() {
        let (cfg0, cfg1, gran) = compute_geni_packing_8bpw_4pack_msb();
        // Vector0=0x0FE, Vector1=0x1FE, Vector2=0x2FE, Vector3=0x3FF
        assert_eq!(cfg0, 0xFE | (0x1FE << 10));
        assert_eq!(cfg1, 0x2FE | (0x3FF << 10));
        assert_eq!(gran, 0);
        assert_eq!(compute_spi_word_len_reg(8), 4);
        assert_eq!(pack_fifo_word_le(&[0x82, 0x25, 0x00, 0x40]), 0x4000_2582);
        assert_eq!(pack_fifo_word_le(&[0x5A]), 0x0000_005A);
    }

    #[test]
    fn test_conservative_clk_selection() {
        let perf = [0x0100_0600, 0x0000_0000, 0x0100_0601, 0, 0, 0, 0, 0];
        // Index 1 has src_sel==0 (TCXO)
        assert_eq!(select_conservative_clk_cfg(true, &perf), (1, 8));
        assert_eq!(select_conservative_clk_cfg(false, &perf), (0, 8));
        // SCLK computation: TCXO 19.2MHz / SER div 8 = 2400 kHz
        assert_eq!(compute_spi_sclk_khz(1, 0x0000_0000, 0, (8 << 4) | 1), 2400);
        // GPLL0_EVEN 300MHz, hid_div=5 => se_khz = 300000*2/6 = 100000, SER div=10 => 10000 kHz
        assert_eq!(compute_spi_sclk_khz(0, 0, 0x0000_0605, (10 << 4) | 1), 10000);
        // Throughput measurement check: 81916 bytes in 19_200_000 ticks (1.0s) => 655 kbps
        assert_eq!(compute_measured_kbps(81_916, 19_200_000, 19_200_000), 655);
    }
}

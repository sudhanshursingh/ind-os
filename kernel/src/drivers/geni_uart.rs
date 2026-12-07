//! Qualcomm SM7150 QUPv3 Wrap 0 SE3 4-Wire GENI HSUART Driver (`0x0088_C000`)
//!
//! Hardware evidence grounded directly in:
//! - `tools/hanoip_assets/hanoip.dts`: `/soc/qcom,qup_uart@0x88c000` (`status = "ok"`, `IRQ 604`,
//!   `qcom,wakeup-byte = <0xfd>`, `qupv3_se3_ctsrx`/`rts`/`tx` on `GPIO 38..=41` in TLMM `SOUTH`)
//! - `tools/hanoip_assets/linux_ref/gcc-sm7150.c`:
//!   - `GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1 @ 0x0015_200C`: bits 6 (`wrap_0_m_ahb`), 7 (`wrap_0_s_ahb`), 13 (`wrap0_s3_clk`)
//!   - `GCC_QUPV3_WRAP_0_M_AHB_CBCR @ 0x0011_7004`, `S_AHB_CBCR @ 0x0011_7008`
//!   - `GCC_QUPV3_WRAP0_S3_CBCR @ 0x0011_73C0`, `CMD_RCGR @ 0x0011_73C4`, `CFG_RCGR @ 0x0011_73C8`
//! - `tools/hanoip_assets/linux_ref/pinctrl-sm7150.c`: `GPIO 38..=41` in `SOUTH` tile (`0x03D0_0000`), `qup03` func = `1`
//! - `tools/hanoip_assets/linux_ref/geni-se.h` & `qcom-geni-se.c`

#![allow(dead_code)]

#[cfg(not(test))]
use core::sync::atomic::{AtomicBool, Ordering};

pub const SM7150_GCC_BASE: usize = 0x0010_0000;
pub const GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1: usize = SM7150_GCC_BASE + 0x5200C;
pub const GCC_WRAP0_M_AHB_CBCR: usize = SM7150_GCC_BASE + 0x17004;
pub const GCC_WRAP0_S_AHB_CBCR: usize = SM7150_GCC_BASE + 0x17008;
pub const GCC_WRAP0_CORE_CBCR: usize = SM7150_GCC_BASE + 0x1700C;
pub const GCC_WRAP0_CORE_2X_CBCR: usize = SM7150_GCC_BASE + 0x17014;
pub const GCC_WRAP0_S3_CBCR: usize = SM7150_GCC_BASE + 0x173C0;
pub const GCC_WRAP0_S3_CMD_RCGR: usize = SM7150_GCC_BASE + 0x173C4;
pub const GCC_WRAP0_S3_CFG_RCGR: usize = SM7150_GCC_BASE + 0x173C8;
pub const GCC_WRAP0_S3_M_REG: usize = SM7150_GCC_BASE + 0x173CC;
pub const GCC_WRAP0_S3_N_REG: usize = SM7150_GCC_BASE + 0x173D0;
pub const GCC_WRAP0_S3_D_REG: usize = SM7150_GCC_BASE + 0x173D4;
pub const GCC_WRAP0_S3_DFSR: usize = SM7150_GCC_BASE + 0x173D8;
pub const GCC_WRAP0_S3_PERF_DFSR0: usize = SM7150_GCC_BASE + 0x173E0;
pub const GCC_WRAP0_S3_PERF_M_DFSR0: usize = SM7150_GCC_BASE + 0x17420;
pub const GCC_WRAP0_S3_PERF_N_DFSR0: usize = SM7150_GCC_BASE + 0x17460;

pub const RCG2_CMD_UPDATE: u32 = 1 << 0;
pub const RCG2_SRC_GPLL0_EVEN: u32 = 6 << 8;
pub const RCG2_MODE_DUAL_EDGE: u32 = 2 << 12;
pub const SER_CLK_EN: u32 = 1 << 0;
pub const SER_CLK_DIV_SHIFT: u32 = 4;

// Vote bits in GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1 (`0x5200C`) from `gcc-sm7150.c`:
// wrap0_m_ahb(6), wrap0_s_ahb(7), wrap0_core(8), wrap0_core_2x(9), wrap0_s3(13).
pub const GCC_WRAP0_SE3_VOTE_MASK: u32 =
    (1 << 6) | (1 << 7) | (1 << 8) | (1 << 9) | (1 << 13);
const CBCR_CLK_OFF: u32 = 1 << 31;

// SM7150 TLMM SOUTH tile (`0x03D0_0000`) & QUPv3 Wrap 0 SE3 GPIO 38..=41 (`qup03`)
pub const TLMM_SOUTH_BASE: usize = 0x03D0_0000;
pub const TLMM_SOUTH_SE3_MAP_BASE: usize = 0x03D2_4000;
pub const TLMM_SOUTH_SE3_MAP_SIZE: usize = 0x8000; // Covers GPIO 36..43 cleanly on 16K/4K granules
pub const GPIO_BT_UART_CTS: usize = 38;
pub const GPIO_BT_UART_RFR: usize = 39;
pub const GPIO_BT_UART_TX: usize = 40;
pub const GPIO_BT_UART_RX: usize = 41;

// QUPv3 Wrap 0 SE3 UART physical aperture (`qcom,qup_uart@0x88c000`)
pub const QUPV3_SE3_UART_BASE: usize = 0x0088_C000;
pub const QUPV3_SE3_UART_SIZE: usize = 0x4000;

// Common GENI SE registers (`geni-se.h` / `qcom-geni-se.c`)
pub const GENI_FORCE_DEFAULT_REG: usize = 0x0020;
pub const GENI_OUTPUT_CTRL: usize = 0x0024;
pub const SE_GENI_CGC_CTRL: usize = 0x0028;
pub const SE_GENI_STATUS: usize = 0x0040;
pub const GENI_SER_M_CLK_CFG: usize = 0x0048;
pub const GENI_SER_S_CLK_CFG: usize = 0x004C;
pub const GENI_IF_DISABLE_RO: usize = 0x0064;
pub const GENI_FW_REVISION_RO: usize = 0x0068;
pub const SE_GENI_CLK_SEL: usize = 0x007C;
pub const SE_GENI_BYTE_GRAN: usize = 0x0254;
pub const SE_GENI_DMA_MODE_EN: usize = 0x0258;
pub const SE_UART_TX_TRANS_CFG: usize = 0x025C;
pub const SE_GENI_TX_PACKING_CFG0: usize = 0x0260;
pub const SE_GENI_TX_PACKING_CFG1: usize = 0x0264;
pub const SE_UART_TX_WORD_LEN: usize = 0x0268;
pub const SE_UART_TX_STOP_BIT_LEN: usize = 0x026C;
pub const SE_UART_TX_TRANS_LEN: usize = 0x0270;
pub const SE_UART_RX_TRANS_CFG: usize = 0x0280;
pub const SE_GENI_RX_PACKING_CFG0: usize = 0x0284;
pub const SE_GENI_RX_PACKING_CFG1: usize = 0x0288;
pub const SE_UART_RX_WORD_LEN: usize = 0x028C;
pub const SE_UART_RX_STALE_CNT: usize = 0x0294;
pub const SE_UART_TX_PARITY_CFG: usize = 0x02A4;
pub const SE_UART_RX_PARITY_CFG: usize = 0x02A8;
pub const SE_UART_MANUAL_RFR: usize = 0x02AC;
pub const SE_GENI_M_CMD0: usize = 0x0600;
pub const SE_GENI_M_CMD_CTRL_REG: usize = 0x0604;
pub const SE_GENI_M_IRQ_STATUS: usize = 0x0610;
pub const SE_GENI_M_IRQ_EN: usize = 0x0614;
pub const SE_GENI_M_IRQ_CLEAR: usize = 0x0618;
pub const SE_GENI_S_CMD0: usize = 0x0630;
pub const SE_GENI_S_CMD_CTRL_REG: usize = 0x0634;
pub const SE_GENI_S_IRQ_STATUS: usize = 0x0640;
pub const SE_GENI_S_IRQ_EN: usize = 0x0644;
pub const SE_GENI_S_IRQ_CLEAR: usize = 0x0648;
pub const SE_GENI_TX_FIFO0: usize = 0x0700;
pub const SE_GENI_RX_FIFO0: usize = 0x0780;
pub const SE_GENI_TX_FIFO_STATUS: usize = 0x0800;
pub const SE_GENI_RX_FIFO_STATUS: usize = 0x0804;
pub const SE_GENI_TX_WATERMARK_REG: usize = 0x080C;
pub const SE_GENI_RX_WATERMARK_REG: usize = 0x0810;
pub const SE_GENI_RX_RFR_WATERMARK_REG: usize = 0x0814;
pub const SE_GENI_IOS: usize = 0x0908;
pub const SE_GSI_EVENT_EN: usize = 0x0E18;
pub const SE_IRQ_EN: usize = 0x0E1C;
pub const SE_HW_PARAM_0: usize = 0x0E24;
pub const SE_HW_PARAM_1: usize = 0x0E28;
pub const SE_DMA_GENERAL_CFG: usize = 0x0E30;

pub const GENI_PROTO_UART: u32 = 2;
const M_GENI_CMD_ACTIVE: u32 = 1 << 0;
const S_GENI_CMD_ACTIVE: u32 = 1 << 12;
const CMD_ABORT_EN: u32 = 1 << 1;
const CMD_CANCEL_EN: u32 = 1 << 2;
const FORCE_DEFAULT_BIT: u32 = 1 << 0;
const DEFAULT_CGC_EN_MSK: u32 = 0x7F;
const DMA_GEN_CGC_EN_MSK: u32 = 0x0F;
const SE_IRQ_EN_ALL_MSK: u32 = 0x0F;
const M_COMMON_GENI_M_IRQ_EN: u32 = 0x3F00_007F; // M_CMD_DONE_EN(0) + errs/abort/cancel + FIFO errs
const S_COMMON_GENI_S_IRQ_EN: u32 = 0x0300_3E3E;
const M_CMD_OPCODE_UART_START_TX: u32 = 1 << 27;
const S_CMD_OPCODE_UART_START_READ: u32 = 1 << 27;
const M_CMD_DONE_IRQ: u32 = 1 << 0;
const RX_FIFO_WC_MASK: u32 = 0x01FF_FFFF;
const RX_LAST_VALID_SHIFT: u32 = 28;
const RX_LAST_VALID_MASK: u32 = 0x7 << 28;
const UART_POLL_LIMIT: usize = 80_000;

pub const QUPV3_0_WRAPPER_BASE: usize = 0x008C_0000;
pub const QUPV3_0_WRAPPER_SIZE: usize = 0x4000;
pub const QUPV3_HW_VER_REG: usize = 0x0004;
pub const QUP_SE_VERSION_2_5: u32 = 0x2005_0000;
const UART_MANUAL_RFR_NOT_READY: u32 = 0x8000_0002; // UART_MANUAL_RFR_EN | UART_RFR_NOT_READY
pub static QUPV3_0_WRAPPER_MAPPED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub static QUP0_CORE_CLKS_ON: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[inline]
pub fn detect_qup0_sampling_rate() -> u32 {
    #[cfg(not(test))]
    {
        if QUPV3_0_WRAPPER_MAPPED.load(core::sync::atomic::Ordering::Acquire)
            && QUP0_CORE_CLKS_ON.load(core::sync::atomic::Ordering::Acquire)
        {
            let ver = unsafe { raw_read(QUPV3_0_WRAPPER_BASE + QUPV3_HW_VER_REG) };
            if ver != 0 && ver != 0xFFFF_FFFF && ver < QUP_SE_VERSION_2_5 {
                return 32;
            }
        }
    }
    16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeniUartError {
    NotMapped,
    ClockGated,
    WrongProtocol(u32),
    ZeroFifo,
    TxTimeout,
    RxEmpty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeniUartHwInfo {
    pub fw_rev: u32,
    pub proto: u32,
    pub tx_fifo_depth: u32,
    pub rx_fifo_depth: u32,
    pub ios_raw: u32,
    pub clk_m_ahb_on: bool,
    pub clk_s_ahb_on: bool,
    pub clk_se3_on: bool,
    pub initialized: bool,
    pub last_tx_m_irq: u32,
    pub last_tx_status: u32,
}

impl GeniUartHwInfo {
    pub const fn empty() -> Self {
        Self {
            fw_rev: 0,
            proto: 0,
            tx_fifo_depth: 0,
            rx_fifo_depth: 0,
            ios_raw: 0,
            clk_m_ahb_on: false,
            clk_s_ahb_on: false,
            clk_se3_on: false,
            initialized: false,
            last_tx_m_irq: 0,
            last_tx_status: 0,
        }
    }
}

/// Computes `SE_GENI_{TX,RX}_PACKING_CFG{0,1}` for 8-bit 4-bytes-per-word LSB-first packing.
/// Matches `qcom-geni-se.c` `geni_se_config_packing(..., 8, 4, false)` (`0x0004_380E`, `0x000C_3E0E`).
pub const fn uart_8bit_packing_cfg() -> (u32, u32) {
    // 4 vectors per 32-bit word: idx = 0, 8, 16, 24; msb_to_lsb = 0; len = 7; last stop bit = 1
    let v0 = (0u32 << 5) | (7u32 << 1);
    let v1 = (8u32 << 5) | (7u32 << 1);
    let v2 = (16u32 << 5) | (7u32 << 1);
    let v3 = (24u32 << 5) | (7u32 << 1) | 1;
    let cfg0 = v0 | (v1 << 10);
    let cfg1 = v2 | (v3 << 10);
    (cfg0, cfg1)
}

pub trait GeniUartBus {
    fn read32(&self, offset: usize) -> u32;
    fn write32(&mut self, offset: usize, val: u32);
    fn fence(&self);
}

#[cfg(not(test))]
pub static SE3_UART_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static SE3_TLMM_MAPPED: AtomicBool = AtomicBool::new(false);

#[cfg(not(test))]
pub struct Sm7150Se3UartBus;

#[cfg(not(test))]
impl GeniUartBus for Sm7150Se3UartBus {
    #[inline]
    fn read32(&self, offset: usize) -> u32 {
        unsafe { core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + QUPV3_SE3_UART_BASE + offset) as *const u32) }
    }

    #[inline]
    fn write32(&mut self, offset: usize, val: u32) {
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + QUPV3_SE3_UART_BASE + offset) as *mut u32, val);
        }
    }

    #[inline]
    fn fence(&self) {
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
}

#[cfg(not(test))]
#[inline]
unsafe fn raw_read(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

#[cfg(not(test))]
#[inline]
unsafe fn raw_write(phys: usize, val: u32) {
    core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
}

/// Enables SM7150 GCC Wrap 0 M/S AHB + SE3 serial clocks and configures `TLMM_SOUTH` GPIO 38..=41 (`qup03`).
#[cfg(not(test))]
pub fn enable_se3_clocks_and_pins() -> (bool, bool, bool) {
    // Configure SE3 RCG2 root clock BEFORE voting/polling CBCR so cold-booted `DFS_EN == 0`
    // transitions cleanly out of `CLK_OFF` instead of deadlocking without an active root clock.
    let _ = configure_se3_rcg2_mnd(384, 15625);

    unsafe {
        let vote = raw_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1);
        raw_write(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1, vote | GCC_WRAP0_SE3_VOTE_MASK);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }

    let mut m_on = false;
    let mut s_on = false;
    let mut core_on = false;
    let mut core2x_on = false;
    let mut se3_on = false;
    let mut kicked_rcg_retry = false;
    for i in 0..8000 {
        unsafe {
            m_on = (raw_read(GCC_WRAP0_M_AHB_CBCR) & CBCR_CLK_OFF) == 0;
            s_on = (raw_read(GCC_WRAP0_S_AHB_CBCR) & CBCR_CLK_OFF) == 0;
            core_on = (raw_read(GCC_WRAP0_CORE_CBCR) & CBCR_CLK_OFF) == 0;
            core2x_on = (raw_read(GCC_WRAP0_CORE_2X_CBCR) & CBCR_CLK_OFF) == 0;
            se3_on = (raw_read(GCC_WRAP0_S3_CBCR) & CBCR_CLK_OFF) == 0;
        }
        if m_on && s_on && core_on && core2x_on && se3_on {
            break;
        }
        if i == 2000 && !se3_on && !kicked_rcg_retry {
            kicked_rcg_retry = true;
            let _ = configure_se3_rcg2_mnd(384, 15625);
        }
    }
    QUP0_CORE_CLKS_ON.store(
        m_on && s_on && core_on && core2x_on,
        core::sync::atomic::Ordering::Release,
    );

    if SE3_TLMM_MAPPED.load(Ordering::Acquire) {
        // TLMM_CTL layout: [1:0]=pull, [5:2]=func_sel(1=qup03), [8:6]=drv_strength
        const PIN_CFGS: [(usize, u32); 4] = [
            (GPIO_BT_UART_CTS, (1 << 2) | 0x00), // CTS: qup03, no-pull, 2mA
            (GPIO_BT_UART_RFR, (1 << 2) | 0x01), // RFR: qup03, pull-down, 2mA
            (GPIO_BT_UART_TX, (1 << 2) | 0x03),  // TX:  qup03, pull-up, 2mA
            (GPIO_BT_UART_RX, (1 << 2) | 0x00),  // RX:  qup03, no-pull, 2mA
        ];
        unsafe {
            for &(gpio, val) in PIN_CFGS.iter() {
                raw_write(TLMM_SOUTH_BASE + gpio * 0x1000, val);
            }
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
    (m_on, s_on, se3_on)
}

/// Computes QTI RCG2 M, !(N-M), !(2D) register encodings and applies cleanly when DFS lock isn't fixed.
pub const fn rcg2_mnd_values(m: u16, n: u16) -> (u32, u32, u32) {
    if n == 0 || m == n {
        return (0, 0, 0);
    }
    let m_reg = (m as u32) & 0xFFFF;
    let not_n_m = (!(n.saturating_sub(m))) as u32 & 0xFFFF;
    let not_2d = (!n) as u32 & 0xFFFF;
    (m_reg, not_n_m, not_2d)
}

/// Computes exact RCG2 / DFSR slot output frequency in Hz using SM7150 GCC parent map 0 (`clk-rcg2.c::calc_rate`).
pub const fn calc_rcg2_rate_hz(cfg: u32, m_reg: u32, n_reg: u32) -> u32 {
    let src_sel = (cfg >> 8) & 0x7;
    let parent_hz: u64 = match src_sel {
        0 => 19_200_000,   // BI_TCXO
        1 => 600_000_000,  // GPLL0_OUT_MAIN
        6 => 300_000_000,  // GPLL0_OUT_EVEN
        _ => 0,
    };
    if parent_hz == 0 {
        return 0;
    }
    let hid_div = cfg & 0x1F;
    let mut rate = if hid_div != 0 {
        (parent_hz * 2) / (hid_div as u64 + 1)
    } else {
        parent_hz
    };
    let mode = (cfg >> 12) & 0x3;
    if mode != 0 {
        let m = (m_reg & 0xFFFF) as u64;
        let n_inv = (!n_reg) & 0xFFFF;
        let n = (n_inv as u64) + m;
        if n > 0 {
            rate = (rate * m) / n;
        }
    }
    rate as u32
}

/// Selects the best DFS slot (`SE_GENI_CLK_SEL` 0..7) and SER divider (`1..=4095`) for `target_ser_hz` (`baud * 16`).
pub fn select_dfsr_clk_sel_and_div(rates: &[u32; 8], target_ser_hz: u32) -> Option<(u32, u32)> {
    if target_ser_hz == 0 {
        return None;
    }
    let mut best: Option<(u32, u32, u32, u32)> = None; // (err_hz, div, sel, actual)
    for (idx, &rate) in rates.iter().enumerate() {
        if rate < target_ser_hz / 2 {
            continue;
        }
        let div = ((rate as u64 + (target_ser_hz as u64 / 2)) / target_ser_hz as u64).clamp(1, 4095) as u32;
        let actual = rate / div;
        let err = actual.abs_diff(target_ser_hz);
        // Reject deviations > 3% (outside UART framing tolerance)
        if (err as u64) * 100 > (target_ser_hz as u64) * 3 {
            continue;
        }
        let sel = idx as u32;
        let better = match best {
            None => true,
            Some((b_err, b_div, _, _)) => err < b_err || (err == b_err && div < b_div),
        };
        if better {
            best = Some((err, div, sel, actual));
        }
    }
    best.map(|(_, div, sel, _)| (sel, div))
}

#[cfg(not(test))]
pub fn read_se3_dfsr_rates() -> Option<[u32; 8]> {
    unsafe {
        if (raw_read(GCC_WRAP0_S3_DFSR) & 1) == 0 {
            return None;
        }
        let mut rates = [0u32; 8];
        for l in 0..8 {
            let cfg = raw_read(GCC_WRAP0_S3_PERF_DFSR0 + l * 4);
            let m_reg = raw_read(GCC_WRAP0_S3_PERF_M_DFSR0 + l * 4);
            let n_reg = raw_read(GCC_WRAP0_S3_PERF_N_DFSR0 + l * 4);
            rates[l] = calc_rcg2_rate_hz(cfg, m_reg, n_reg);
        }
        Some(rates)
    }
}

#[cfg(not(test))]
pub fn configure_se3_rcg2_mnd(m: u16, n: u16) -> bool {
    unsafe {
        if (raw_read(GCC_WRAP0_S3_DFSR) & 1) != 0 {
            return true; // Hardware DFS controls RCG levels dynamically
        }
        let (mv, nv, dv) = rcg2_mnd_values(m, n);
        raw_write(GCC_WRAP0_S3_M_REG, mv);
        raw_write(GCC_WRAP0_S3_N_REG, nv);
        raw_write(GCC_WRAP0_S3_D_REG, dv);
        let mode = if n > 0 { RCG2_MODE_DUAL_EDGE } else { 0 };
        // src=6 (GPLL0_OUT_EVEN 300 MHz), div=1 (hid=0 => /1 -> bypass or 0x1 => /1 in QTI 2*hid-1: hid=1 => /1)
        raw_write(GCC_WRAP0_S3_CFG_RCGR, RCG2_SRC_GPLL0_EVEN | mode | 0x01);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        raw_write(GCC_WRAP0_S3_CMD_RCGR, RCG2_CMD_UPDATE);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        for _ in 0..4000 {
            if (raw_read(GCC_WRAP0_S3_CMD_RCGR) & RCG2_CMD_UPDATE) == 0 {
                return true;
            }
        }
    }
    false
}

/// Core GENI SE3 UART controller over FIFO polling mode (`qcom_geni_serial`).
pub struct GeniSeUart<B: GeniUartBus> {
    pub bus: B,
    pub info: GeniUartHwInfo,
    rx_stash: [u8; 4],
    rx_stash_len: usize,
    rx_stash_pos: usize,
}

impl<B: GeniUartBus> GeniSeUart<B> {
    pub const fn new(bus: B) -> Self {
        Self {
            bus,
            info: GeniUartHwInfo::empty(),
            rx_stash: [0; 4],
            rx_stash_len: 0,
            rx_stash_pos: 0,
        }
    }

    pub fn init_uart_8n1(&mut self, clk_m_ahb_on: bool, clk_s_ahb_on: bool, clk_se3_on: bool) -> Result<GeniUartHwInfo, GeniUartError> {
        self.info.clk_m_ahb_on = clk_m_ahb_on;
        self.info.clk_s_ahb_on = clk_s_ahb_on;
        self.info.clk_se3_on = clk_se3_on;
        if !clk_m_ahb_on || !clk_s_ahb_on || !clk_se3_on {
            return Err(GeniUartError::ClockGated);
        }

        let fw_rev = self.bus.read32(GENI_FW_REVISION_RO);
        let proto = (fw_rev >> 8) & 0xFF;
        self.info.fw_rev = fw_rev;
        self.info.proto = proto;
        self.info.ios_raw = self.bus.read32(SE_GENI_IOS);
        if fw_rev == 0 || fw_rev == u32::MAX || proto != GENI_PROTO_UART {
            return Err(GeniUartError::WrongProtocol(proto));
        }

        let hp0 = self.bus.read32(SE_HW_PARAM_0);
        let hp1 = self.bus.read32(SE_HW_PARAM_1);
        self.info.tx_fifo_depth = (hp0 >> 16) & 0x3F;
        self.info.rx_fifo_depth = (hp1 >> 16) & 0x3F;
        if self.info.tx_fifo_depth == 0 || self.info.rx_fifo_depth == 0 {
            return Err(GeniUartError::ZeroFifo);
        }

        // Reset/quiesce any stale ABL GENI engine state cleanly per `qcom-geni-se.c`
        self.bus.write32(SE_GENI_M_IRQ_EN, 0);
        self.bus.write32(SE_GENI_S_IRQ_EN, 0);
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_GENI_S_IRQ_CLEAR, u32::MAX);
        let st = self.bus.read32(SE_GENI_STATUS);
        if (st & M_GENI_CMD_ACTIVE) != 0 {
            self.bus.write32(SE_GENI_M_CMD_CTRL_REG, CMD_CANCEL_EN);
            self.bus.fence();
            for _ in 0..256 {
                if (self.bus.read32(SE_GENI_STATUS) & M_GENI_CMD_ACTIVE) == 0 {
                    break;
                }
            }
            if (self.bus.read32(SE_GENI_STATUS) & M_GENI_CMD_ACTIVE) != 0 {
                self.bus.write32(SE_GENI_M_CMD_CTRL_REG, CMD_ABORT_EN);
            }
        }
        if (st & S_GENI_CMD_ACTIVE) != 0 {
            self.bus.write32(SE_GENI_S_CMD_CTRL_REG, CMD_CANCEL_EN);
            self.bus.fence();
            for _ in 0..256 {
                if (self.bus.read32(SE_GENI_STATUS) & S_GENI_CMD_ACTIVE) == 0 {
                    break;
                }
            }
            if (self.bus.read32(SE_GENI_STATUS) & S_GENI_CMD_ACTIVE) != 0 {
                self.bus.write32(SE_GENI_S_CMD_CTRL_REG, CMD_ABORT_EN);
            }
        }
        self.bus.fence();
        for _ in 0..256 {
            if (self.bus.read32(SE_GENI_STATUS) & (M_GENI_CMD_ACTIVE | S_GENI_CMD_ACTIVE)) == 0 {
                break;
            }
        }
        // Enable GENI + DMA CGC clock gates, default IO mux, and FIFO IRQ visibility (`qcom-geni-se.c`)
        let cgc = self.bus.read32(SE_GENI_CGC_CTRL);
        self.bus.write32(SE_GENI_CGC_CTRL, cgc | DEFAULT_CGC_EN_MSK);
        let dgc = self.bus.read32(SE_DMA_GENERAL_CFG);
        self.bus.write32(SE_DMA_GENERAL_CFG, dgc | DMA_GEN_CGC_EN_MSK);
        self.bus.write32(GENI_OUTPUT_CTRL, 0x7F);
        self.bus.write32(GENI_FORCE_DEFAULT_REG, FORCE_DEFAULT_BIT);
        self.bus.fence();
        #[cfg(not(test))]
        let (clk_sel, clk_div) = {
            let sampling = detect_qup0_sampling_rate();
            let target_ser_hz = 115_200u32.saturating_mul(sampling);
            read_se3_dfsr_rates()
                .and_then(|r| select_dfsr_clk_sel_and_div(&r, target_ser_hz))
                .unwrap_or((0, (7_372_800 / target_ser_hz).clamp(1, 4095)))
        };
        #[cfg(test)]
        let (clk_sel, clk_div) = (0u32, 4u32);

        self.bus.write32(SE_GSI_EVENT_EN, 0);
        self.bus.write32(SE_IRQ_EN, SE_IRQ_EN_ALL_MSK);
        self.bus.write32(SE_GENI_CLK_SEL, clk_sel);
        self.bus.fence();

        // Drain any stale bootloader bytes left in RX FIFO
        for _ in 0..64 {
            let rxs = self.bus.read32(SE_GENI_RX_FIFO_STATUS);
            if (rxs & RX_FIFO_WC_MASK) == 0 {
                break;
            }
            let _ = self.bus.read32(SE_GENI_RX_FIFO0);
        }

        // Disable DMA mode (use FIFO polling), configure 8N1 4-bytes/word packing (`SE_GENI_BYTE_GRAN = 0`)
        self.bus.write32(SE_GENI_DMA_MODE_EN, 0);
        self.bus.write32(SE_GENI_BYTE_GRAN, 0);
        let (cfg0, cfg1) = uart_8bit_packing_cfg();
        self.bus.write32(SE_GENI_TX_PACKING_CFG0, cfg0);
        self.bus.write32(SE_GENI_TX_PACKING_CFG1, cfg1);
        self.bus.write32(SE_GENI_RX_PACKING_CFG0, cfg0);
        self.bus.write32(SE_GENI_RX_PACKING_CFG1, cfg1);
        self.bus.write32(SE_UART_TX_WORD_LEN, 8);
        self.bus.write32(SE_UART_RX_WORD_LEN, 8);
        self.bus.write32(SE_UART_TX_STOP_BIT_LEN, 0); // 1 stop bit
        self.bus.write32(SE_UART_TX_PARITY_CFG, 0);
        self.bus.write32(SE_UART_RX_PARITY_CFG, 0);
        // Disable CTS gating initially (`UART_CTS_MASK = BIT(1)`) at 115200 bps during WCN3990 wakeup
        self.bus.write32(SE_UART_TX_TRANS_CFG, 0x02);
        self.bus.write32(SE_UART_RX_TRANS_CFG, 0x00);
        self.bus.write32(SE_UART_RX_STALE_CNT, 0x16 * 10);
        self.bus.write32(SE_GENI_TX_WATERMARK_REG, 1);
        self.bus.write32(SE_GENI_RX_WATERMARK_REG, 1);
        self.bus.write32(SE_GENI_RX_RFR_WATERMARK_REG, self.info.rx_fifo_depth.saturating_sub(2).max(1));
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_GENI_S_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_GENI_M_IRQ_EN, M_COMMON_GENI_M_IRQ_EN);
        self.bus.write32(SE_GENI_S_IRQ_EN, S_COMMON_GENI_S_IRQ_EN);
        // Program serial clock divider (`target = 1.8432 MHz => 115200 bps @ 16x oversampling`)
        let ser_cfg = SER_CLK_EN | ((clk_div & 0x0FFF) << SER_CLK_DIV_SHIFT);
        self.bus.write32(GENI_SER_M_CLK_CFG, ser_cfg);
        self.bus.write32(GENI_SER_S_CLK_CFG, ser_cfg);
        self.bus.write32(SE_UART_MANUAL_RFR, 0); // Release manual RFR so HW flow control manages RTS
        self.bus.fence();

        // Start continuous RX state machine (`S_CMD0 = UART_START_READ`)
        self.bus.write32(SE_GENI_S_CMD0, S_CMD_OPCODE_UART_START_READ);
        self.bus.fence();

        self.info.initialized = true;
        Ok(self.info)
    }

    pub fn set_cts_flow_control(&mut self, enable: bool) {
        // Bit 1 = UART_CTS_MASK (1 = ignore CTS, 0 = honor HW CTS)
        self.bus.write32(SE_UART_TX_TRANS_CFG, if enable { 0x00 } else { 0x02 });
        self.bus.fence();
    }

    /// Waits until any active TX transaction finishes shifting out of `SE_GENI_TX_FIFO0`.
    pub fn wait_tx_idle(&self) {
        let (t0, dt) = Self::tx_wait_budget_start();
        let mut wait = 0usize;
        loop {
            let geni_st = self.bus.read32(SE_GENI_STATUS);
            let tx_wc = self.bus.read32(SE_GENI_TX_FIFO_STATUS) & RX_FIFO_WC_MASK;
            if (geni_st & M_GENI_CMD_ACTIVE) == 0 && tx_wc == 0 {
                break;
            }
            wait += 1;
            if Self::tx_wait_expired(t0, dt, wait) {
                break;
            }
        }
    }

    /// Changes SE3 serial clock divider while cleanly pausing/restarting GENI RX (`UART_START_READ`)
    /// so the RX state machine locks onto the new baud clock edge (`qcom_geni_serial_set_termios`).
    pub fn set_baud_divider(&mut self, clk_div: u32) {
        self.wait_tx_idle();
        self.bus.write32(SE_UART_MANUAL_RFR, UART_MANUAL_RFR_NOT_READY);
        self.bus.fence();

        if self.info.initialized {
            let st = self.bus.read32(SE_GENI_STATUS);
            if (st & S_GENI_CMD_ACTIVE) != 0 {
                self.bus.write32(SE_GENI_S_CMD_CTRL_REG, CMD_CANCEL_EN);
                self.bus.fence();
                for _ in 0..256 {
                    if (self.bus.read32(SE_GENI_STATUS) & S_GENI_CMD_ACTIVE) == 0 {
                        break;
                    }
                }
                if (self.bus.read32(SE_GENI_STATUS) & S_GENI_CMD_ACTIVE) != 0 {
                    self.bus.write32(SE_GENI_S_CMD_CTRL_REG, CMD_ABORT_EN);
                    self.bus.fence();
                    for _ in 0..128 {
                        if (self.bus.read32(SE_GENI_STATUS) & S_GENI_CMD_ACTIVE) == 0 {
                            break;
                        }
                    }
                }
            }
            for _ in 0..64 {
                if (self.bus.read32(SE_GENI_RX_FIFO_STATUS) & RX_FIFO_WC_MASK) == 0 {
                    break;
                }
                let _ = self.bus.read32(SE_GENI_RX_FIFO0);
            }
            self.rx_stash_len = 0;
            self.rx_stash_pos = 0;
            self.bus.write32(SE_GENI_S_IRQ_CLEAR, u32::MAX);
        }

        let cfg = SER_CLK_EN | ((clk_div & 0x0FFF) << SER_CLK_DIV_SHIFT);
        self.bus.write32(GENI_SER_M_CLK_CFG, cfg);
        self.bus.write32(GENI_SER_S_CLK_CFG, cfg);
        self.bus.fence();

        if self.info.initialized {
            self.bus.write32(SE_GENI_S_CMD0, S_CMD_OPCODE_UART_START_READ);
            self.bus.fence();
        }
        self.bus.write32(SE_UART_MANUAL_RFR, 0);
        self.bus.fence();
    }

    /// Changes SE3 UART baud rate (`2400`, `115_200`, `3_000_000` bps @ 16x oversampling)
    /// selecting the best hardware DFSR slot or programming GCC RCG2 when DFS is off.
    pub fn set_baud_rate_hz(&mut self, baud_hz: u32) -> bool {
        if baud_hz == 0 {
            return false;
        }
        self.wait_tx_idle();
        let sampling_rate = detect_qup0_sampling_rate();
        let target_ser_hz = baud_hz.saturating_mul(sampling_rate);
        self.bus.write32(SE_UART_MANUAL_RFR, UART_MANUAL_RFR_NOT_READY);
        self.bus.fence();
        #[cfg(not(test))]
        let (clk_ok, clk_sel, clk_div) = if let Some(rates) = read_se3_dfsr_rates() {
            if let Some((sel, div)) = select_dfsr_clk_sel_and_div(&rates, target_ser_hz) {
                (true, sel, div)
            } else {
                (false, 0, 4)
            }
        } else if baud_hz >= 2_000_000 {
            let clk_hz = if target_ser_hz > 64_000_000 { 96_000_000 } else { 48_000_000 };
            let (m, n) = if clk_hz == 96_000_000 { (8, 25) } else { (4, 25) };
            let div = (clk_hz / target_ser_hz).clamp(1, 4095);
            (configure_se3_rcg2_mnd(m, n), 0, div)
        } else {
            let div = (7_372_800 / target_ser_hz).clamp(1, 4095);
            (configure_se3_rcg2_mnd(384, 15625), 0, div)
        };
        #[cfg(test)]
        let (clk_ok, clk_sel, clk_div) = (
            true,
            0u32,
            if baud_hz >= 2_000_000 { 1 } else { (7_372_800 / target_ser_hz).clamp(1, 4095) },
        );
        if !clk_ok {
            self.bus.write32(SE_UART_MANUAL_RFR, 0);
            self.bus.fence();
            return false;
        }
        self.bus.write32(SE_GENI_CLK_SEL, clk_sel);
        self.bus.fence();
        self.set_baud_divider(clk_div);
        clk_ok
    }

    /// Switches SE3 UART from initial 115200 bps (`7.3728 MHz / 4`) to 3 Mbps (`48 MHz / 1` -> `3_000_000 * 16`).
    pub fn set_high_speed_3mbps(&mut self) -> bool {
        self.set_baud_rate_hz(3_000_000)
    }

    pub fn set_manual_rfr(&mut self, asserted: bool) {
        self.bus.write32(
            SE_UART_MANUAL_RFR,
            if asserted { UART_MANUAL_RFR_NOT_READY } else { 0 },
        );
        self.bus.fence();
    }

    /// Reads GENI `SE_GENI_IOS` CTS line state (low = clear to send).
    pub fn is_cts_clear(&self) -> bool {
        (self.bus.read32(SE_GENI_IOS) & (1 << 1)) == 0
    }

    /// Waits up to `max_ms` for peer RTS/CTS (`SE_GENI_IOS` bit 1) to assert clear (low).
    pub fn wait_cts_clear_ms(&self, max_ms: u32) -> bool {
        if self.is_cts_clear() {
            return true;
        }
        #[cfg(all(not(test), target_arch = "aarch64"))]
        if max_ms > 0 {
            let freq: u64;
            let start: u64;
            // SAFETY: Read-only timer query on AArch64.
            unsafe {
                core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
            }
            let budget = freq.saturating_mul(max_ms as u64) / 1000;
            for _ in 0..100_000 {
                if self.is_cts_clear() {
                    return true;
                }
                let now: u64;
                unsafe { core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack)) };
                if now.wrapping_sub(start) >= budget {
                    break;
                }
                core::hint::spin_loop();
            }
        }
        let _ = max_ms;
        self.is_cts_clear()
    }

    #[inline]
    fn tx_wait_budget_start() -> (u64, u64) {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        unsafe {
            let freq: u64;
            let start: u64;
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
            let ticks = if freq >= 1_000 { (freq * 3) / 20 } else { 0 }; // 150 ms for HW CTS pacing
            return (start, ticks);
        }
        #[cfg(any(test, not(target_arch = "aarch64")))]
        (0, 0)
    }

    #[inline]
    fn tx_wait_expired(start: u64, ticks: u64, spins: usize) -> bool {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        if ticks > 0 {
            let now: u64;
            // SAFETY: Read-only timer query.
            unsafe { core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack)) };
            return now.wrapping_sub(start) >= ticks;
        }
        let _ = (start, ticks);
        spins >= UART_POLL_LIMIT
    }

    pub fn write_bytes(&mut self, data: &[u8]) -> Result<(), GeniUartError> {
        if !self.info.initialized {
            return Err(GeniUartError::NotMapped);
        }
        if data.is_empty() {
            return Ok(());
        }
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_UART_TX_TRANS_LEN, data.len() as u32);
        self.bus.write32(SE_GENI_M_CMD0, M_CMD_OPCODE_UART_START_TX);
        self.bus.fence();

        let (t0, dt) = Self::tx_wait_budget_start();
        let mut i = 0usize;
        while i < data.len() {
            let mut word = 0u32;
            let chunk = (data.len() - i).min(4);
            for b in 0..chunk {
                word |= (data[i + b] as u32) << (b * 8);
            }
            let mut wait = 0usize;
            while (self.bus.read32(SE_GENI_TX_FIFO_STATUS) & RX_FIFO_WC_MASK) >= self.info.tx_fifo_depth {
                wait += 1;
                if Self::tx_wait_expired(t0, dt, wait) {
                    self.info.last_tx_m_irq = self.bus.read32(SE_GENI_M_IRQ_STATUS);
                    self.info.last_tx_status = self.bus.read32(SE_GENI_STATUS);
                    return Err(GeniUartError::TxTimeout);
                }
            }
            self.bus.write32(SE_GENI_TX_FIFO0, word);
            i += chunk;
        }
        self.bus.fence();

        let (d0, ddt) = Self::tx_wait_budget_start();
        let mut done_wait = 0usize;
        loop {
            let m_irq = self.bus.read32(SE_GENI_M_IRQ_STATUS);
            let geni_st = self.bus.read32(SE_GENI_STATUS);
            let tx_wc = self.bus.read32(SE_GENI_TX_FIFO_STATUS) & RX_FIFO_WC_MASK;
            if (m_irq & M_CMD_DONE_IRQ) != 0 || ((geni_st & M_GENI_CMD_ACTIVE) == 0 && tx_wc == 0) {
                break;
            }
            done_wait += 1;
            if Self::tx_wait_expired(d0, ddt, done_wait) {
                self.info.last_tx_m_irq = m_irq;
                self.info.last_tx_status = geni_st;
                return Err(GeniUartError::TxTimeout);
            }
        }
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, M_CMD_DONE_IRQ);
        Ok(())
    }

    /// Drains any bytes currently sitting in `SE_GENI_RX_FIFO0` or internal stash with ZERO busy-wait.
    #[inline]
    pub fn read_bytes_nonblocking(&mut self, out: &mut [u8]) -> usize {
        self.read_bytes_polled(out, 0)
    }

    /// Reads up to `out.len()` bytes currently queued in `SE_GENI_RX_FIFO0`, polling up to `max_polls`
    /// (with bounded microsecond wait on AArch64 hardware when `max_polls > 0`).
    pub fn read_bytes_polled(&mut self, out: &mut [u8], max_polls: usize) -> usize {
        if !self.info.initialized || out.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        // Drain leftover bytes from partially-read 32-bit word first
        while count < out.len() && self.rx_stash_pos < self.rx_stash_len {
            out[count] = self.rx_stash[self.rx_stash_pos];
            self.rx_stash_pos += 1;
            count += 1;
        }

        #[cfg(all(not(test), target_arch = "aarch64"))]
        let (rx_freq, mut rx_last_t, wait_ticks_per_byte) = if max_polls > 0 {
            let f: u64;
            let c: u64;
            // SAFETY: Read-only timer query.
            unsafe {
                core::arch::asm!("mrs {}, cntfrq_el0", out(reg) f, options(nomem, nostack));
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) c, options(nomem, nostack));
            }
            let us = ((max_polls as u64).saturating_mul(15)).clamp(500, 30_000);
            let ticks = (f as u128 * us as u128 / 1_000_000u128) as u64;
            (f, c, ticks)
        } else {
            (0, 0, 0)
        };

        let mut polls = 0usize;
        while count < out.len() && polls <= max_polls {
            let st = self.bus.read32(SE_GENI_RX_FIFO_STATUS);
            let wc = (st & RX_FIFO_WC_MASK) as usize;
            if wc == 0 {
                if max_polls == 0 {
                    break;
                }
                #[cfg(all(not(test), target_arch = "aarch64"))]
                if rx_freq > 0 && wait_ticks_per_byte > 0 {
                    let now: u64;
                    // SAFETY: Read-only timer query.
                    unsafe {
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
                    }
                    if now.wrapping_sub(rx_last_t) >= wait_ticks_per_byte {
                        break;
                    }
                    continue;
                }
                polls += 1;
                continue;
            }
            let last_valid = ((st & RX_LAST_VALID_MASK) >> RX_LAST_VALID_SHIFT) as usize;
            let bytes_in_word = if wc == 1 && last_valid > 0 && last_valid <= 4 {
                last_valid
            } else {
                4
            };
            let word = self.bus.read32(SE_GENI_RX_FIFO0);
            self.rx_stash = word.to_le_bytes();
            self.rx_stash_len = bytes_in_word;
            self.rx_stash_pos = 0;
            while count < out.len() && self.rx_stash_pos < self.rx_stash_len {
                out[count] = self.rx_stash[self.rx_stash_pos];
                self.rx_stash_pos += 1;
                count += 1;
            }
            polls = 0;
            #[cfg(all(not(test), target_arch = "aarch64"))]
            if max_polls > 0 && rx_freq > 0 {
                // SAFETY: Read-only timer query.
                unsafe {
                    core::arch::asm!("mrs {}, cntpct_el0", out(reg) rx_last_t, options(nomem, nostack));
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    struct MockGeniUartBus {
        regs: [u32; 0x1000 / 4],
        tx_log: [u8; 64],
        tx_len: usize,
        rx_fifo: [u32; 8],
        rx_wc: usize,
        rx_last_valid: usize,
        rx_idx: Cell<usize>,
    }

    impl MockGeniUartBus {
        fn new_hanoip() -> Self {
            let mut b = Self {
                regs: [0; 0x1000 / 4],
                tx_log: [0; 64],
                tx_len: 0,
                rx_fifo: [0; 8],
                rx_wc: 0,
                rx_last_valid: 0,
                rx_idx: Cell::new(0),
            };
            b.regs[GENI_FW_REVISION_RO / 4] = (GENI_PROTO_UART << 8) | 0x0002_0001;
            b.regs[SE_HW_PARAM_0 / 4] = 16 << 16; // 16-word TX FIFO
            b.regs[SE_HW_PARAM_1 / 4] = 16 << 16; // 16-word RX FIFO
            b.regs[SE_GENI_IOS / 4] = 0x05;
            b
        }

        fn push_rx_bytes(&mut self, bytes: &[u8]) {
            let mut i = 0;
            while i < bytes.len() && self.rx_wc < self.rx_fifo.len() {
                let mut w = 0u32;
                let n = (bytes.len() - i).min(4);
                for k in 0..n {
                    w |= (bytes[i + k] as u32) << (k * 8);
                }
                self.rx_fifo[self.rx_wc] = w;
                self.rx_wc += 1;
                self.rx_last_valid = n;
                i += n;
            }
        }
    }

    impl GeniUartBus for MockGeniUartBus {
        fn read32(&self, offset: usize) -> u32 {
            let idx = self.rx_idx.get();
            if offset == SE_GENI_RX_FIFO_STATUS {
                let rem = self.rx_wc.saturating_sub(idx);
                if rem == 0 {
                    0
                } else {
                    (rem as u32) | (((self.rx_last_valid as u32) & 0x7) << 28)
                }
            } else if offset == SE_GENI_RX_FIFO0 {
                if idx < self.rx_wc {
                    let v = self.rx_fifo[idx];
                    self.rx_idx.set(idx + 1);
                    v
                } else {
                    0
                }
            } else {
                self.regs[offset / 4]
            }
        }

        fn write32(&mut self, offset: usize, val: u32) {
            if offset == SE_GENI_RX_FIFO0 {
                return;
            }
            if offset == SE_GENI_M_IRQ_CLEAR {
                self.regs[SE_GENI_M_IRQ_STATUS / 4] &= !val;
                return;
            }
            self.regs[offset / 4] = val;
            if offset == SE_GENI_TX_FIFO0 {
                let target_len = self.regs[SE_UART_TX_TRANS_LEN / 4] as usize;
                let bytes = val.to_le_bytes();
                for b in bytes {
                    if self.tx_len < target_len && self.tx_len < self.tx_log.len() {
                        self.tx_log[self.tx_len] = b;
                        self.tx_len += 1;
                    }
                }
                if self.tx_len >= target_len {
                    self.regs[SE_GENI_M_IRQ_STATUS / 4] |= M_CMD_DONE_IRQ;
                }
            }
        }

        fn fence(&self) {}
    }

    #[test]
    fn geni_se3_uart_init_packing_tx_and_rx() {
        let mut bus = MockGeniUartBus::new_hanoip();
        bus.push_rx_bytes(&[0xDE, 0xAD]); // Stale bootloader RX byte drained during init_uart_8n1

        let mut uart = GeniSeUart::new(bus);
        assert_eq!(uart.init_uart_8n1(true, true, false), Err(GeniUartError::ClockGated));
        assert_eq!(uart_8bit_packing_cfg(), (0x0004_380E, 0x000C_3E0E));
        let info = uart.init_uart_8n1(true, true, true).expect("UART init");
        assert_eq!(info.proto, GENI_PROTO_UART);
        assert_eq!(info.tx_fifo_depth, 16);

        let hci_reset = [0x01, 0x03, 0x0C, 0x00];
        uart.write_bytes(&hci_reset).expect("TX HCI_RESET");
        assert_eq!(&uart.bus.tx_log[..4], &hci_reset);

        // Simulate H4 HCI_RESET Command Complete arriving after command TX
        uart.bus.rx_wc = 0;
        uart.bus.rx_idx.set(0);
        uart.bus.push_rx_bytes(&[0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]);
        let mut out = [0u8; 7];
        let got = uart.read_bytes_polled(&mut out, 0);
        assert_eq!(got, 7);
        assert_eq!(out, [0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]);
    }

    #[test]
    fn sm7150_se3_dfsr_rate_decode_and_baud_slot_selection() {
        // 7.3728 MHz from GPLL0_OUT_EVEN (src=6, mode=2 dual-edge, hid=1, M=384, N=15625)
        let (mv, nv, _) = rcg2_mnd_values(384, 15625);
        let cfg_7m3728 = RCG2_SRC_GPLL0_EVEN | RCG2_MODE_DUAL_EDGE | 0x01;
        assert_eq!(calc_rcg2_rate_hz(cfg_7m3728, mv, nv), 7_372_800);

        // 19.2 MHz BI_TCXO (src=0, mode=0 bypass, hid=1)
        assert_eq!(calc_rcg2_rate_hz(0x01, 0, 0), 19_200_000);

        // 48.0 MHz from GPLL0_OUT_EVEN (src=6, mode=2, hid=1, M=4, N=25)
        let (mv48, nv48, _) = rcg2_mnd_values(4, 25);
        assert_eq!(calc_rcg2_rate_hz(cfg_7m3728, mv48, nv48), 48_000_000);

        // When DFSR slot 0 is 19.2 MHz and slots 1/4 hold 7.3728 MHz and 48 MHz:
        let dfsr_rates = [19_200_000, 7_372_800, 14_745_600, 32_000_000, 48_000_000, 64_000_000, 96_000_000, 100_000_000];
        assert_eq!(select_dfsr_clk_sel_and_div(&dfsr_rates, 2400 * 16), Some((1, 192)));
        assert_eq!(select_dfsr_clk_sel_and_div(&dfsr_rates, 1_843_200), Some((1, 4)));
        assert_eq!(select_dfsr_clk_sel_and_div(&dfsr_rates, 48_000_000), Some((4, 1)));
    }
}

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
pub const GCC_WRAP0_S3_CBCR: usize = SM7150_GCC_BASE + 0x173C0;
pub const GCC_WRAP0_S3_CMD_RCGR: usize = SM7150_GCC_BASE + 0x173C4;
pub const GCC_WRAP0_S3_CFG_RCGR: usize = SM7150_GCC_BASE + 0x173C8;
pub const GCC_WRAP0_S3_M_REG: usize = SM7150_GCC_BASE + 0x173CC;
pub const GCC_WRAP0_S3_N_REG: usize = SM7150_GCC_BASE + 0x173D0;
pub const GCC_WRAP0_S3_D_REG: usize = SM7150_GCC_BASE + 0x173D4;
pub const GCC_WRAP0_S3_DFSR: usize = SM7150_GCC_BASE + 0x173D8;

pub const RCG2_CMD_UPDATE: u32 = 1 << 0;
pub const RCG2_SRC_GPLL0_EVEN: u32 = 6 << 8;
pub const RCG2_MODE_DUAL_EDGE: u32 = 2 << 12;
pub const SER_CLK_EN: u32 = 1 << 0;
pub const SER_CLK_DIV_SHIFT: u32 = 4;

// Vote bits in GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1 (`0x5200C`) from `gcc-sm7150.c`
pub const GCC_WRAP0_SE3_VOTE_MASK: u32 = (1 << 6) | (1 << 7) | (1 << 13);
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
pub const SE_HW_PARAM_0: usize = 0x0E24;
pub const SE_HW_PARAM_1: usize = 0x0E28;

pub const GENI_PROTO_UART: u32 = 2;
const M_CMD_OPCODE_UART_START_TX: u32 = 1 << 27;
const S_CMD_OPCODE_UART_START_READ: u32 = 1 << 27;
const M_CMD_DONE_IRQ: u32 = 1 << 0;
const RX_FIFO_WC_MASK: u32 = 0x0FFF_FFFF;
const RX_LAST_VALID_SHIFT: u32 = 28;
const RX_LAST_VALID_MASK: u32 = 0x7 << 28;
const UART_POLL_LIMIT: usize = 80_000;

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
        }
    }
}

/// Computes `SE_GENI_{TX,RX}_PACKING_CFG{0,1}` for 8-bit 4-bytes-per-word LSB-first packing.
/// Matches `qcom-geni-se.c` `geni_se_config_packing(..., 8, 4, false)`.
pub const fn uart_8bit_packing_cfg() -> (u32, u32) {
    // 4 vectors per 32-bit word: idx = 7, 15, 23, 31; msb_to_lsb = 0; len = 7; last stop bit = 1
    let v0 = (7u32 << 5) | (7u32 << 1);
    let v1 = (15u32 << 5) | (7u32 << 1);
    let v2 = (23u32 << 5) | (7u32 << 1);
    let v3 = (31u32 << 5) | (7u32 << 1) | 1;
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
    unsafe {
        let vote = raw_read(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1);
        raw_write(GCC_APCS_CLOCK_BRANCH_ENA_VOTE_1, vote | GCC_WRAP0_SE3_VOTE_MASK);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }

    let mut m_on = false;
    let mut s_on = false;
    let mut se3_on = false;
    for _ in 0..8000 {
        unsafe {
            m_on = (raw_read(GCC_WRAP0_M_AHB_CBCR) & CBCR_CLK_OFF) == 0;
            s_on = (raw_read(GCC_WRAP0_S_AHB_CBCR) & CBCR_CLK_OFF) == 0;
            se3_on = (raw_read(GCC_WRAP0_S3_CBCR) & CBCR_CLK_OFF) == 0;
        }
        if m_on && s_on && se3_on {
            break;
        }
    }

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
    if se3_on {
        // Program GCC SE3 RCG2 to exact 7.3728 MHz (GPLL0_OUT_EVEN, M=384, N=15625 -> 115200 bps / 4)
        // when non-DFS mode is active (`DFS_EN == 0`).
        let _ = configure_se3_rcg2_mnd(384, 15625);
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

        // Disable DMA mode (use FIFO polling), configure 8N1 4-bytes/word packing
        self.bus.write32(SE_GENI_DMA_MODE_EN, 0);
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
        // Enable 4-wire CTS hardware flow control on TX & RX
        self.bus.write32(SE_UART_TX_TRANS_CFG, 0x02); // TX_CTS_MASK off/on clean
        self.bus.write32(SE_UART_RX_TRANS_CFG, 0x00);
        self.bus.write32(SE_UART_RX_STALE_CNT, 0x16 * 10);
        self.bus.write32(SE_GENI_TX_WATERMARK_REG, 1);
        self.bus.write32(SE_GENI_RX_WATERMARK_REG, 1);
        self.bus.write32(SE_GENI_RX_RFR_WATERMARK_REG, self.info.rx_fifo_depth.saturating_sub(2).max(1));
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_GENI_S_IRQ_CLEAR, u32::MAX);
        self.bus.write32(SE_GENI_M_IRQ_EN, 0);
        self.bus.write32(SE_GENI_S_IRQ_EN, 0);
        // Release manual RFR so hardware auto-RTS controls peer flow
        self.bus.write32(GENI_SER_M_CLK_CFG, SER_CLK_EN | (4 << SER_CLK_DIV_SHIFT));
        self.bus.write32(GENI_SER_S_CLK_CFG, SER_CLK_EN | (4 << SER_CLK_DIV_SHIFT));
        self.bus.write32(GENI_OUTPUT_CTRL, 0x7F);
        self.bus.write32(SE_UART_MANUAL_RFR, 0); // Release manual RFR so HW flow control manages RTS
        self.bus.fence();

        // Start continuous RX state machine (`S_CMD0 = UART_START_READ`)
        self.bus.write32(SE_GENI_S_CMD0, S_CMD_OPCODE_UART_START_READ);
        self.bus.fence();

        self.info.initialized = true;
        Ok(self.info)
    }

    /// Configures GENI SE divider for target baud (`115_200` on 7.3728 MHz, `3_000_000` on 48 MHz) and updates flow RFR.
    pub fn set_baud_divider(&mut self, clk_div: u32) {
        let cfg = SER_CLK_EN | ((clk_div & 0x0FFF) << SER_CLK_DIV_SHIFT);
        self.bus.write32(SE_UART_MANUAL_RFR, 1); // Assert RFR (stop peer TX during clock switch)
        self.bus.write32(GENI_SER_M_CLK_CFG, cfg);
        self.bus.write32(GENI_SER_S_CLK_CFG, cfg);
        self.bus.fence();
        self.bus.write32(SE_UART_MANUAL_RFR, 0);
        self.bus.fence();
    }

    pub fn set_manual_rfr(&mut self, asserted: bool) {
        self.bus.write32(SE_UART_MANUAL_RFR, u32::from(asserted));
        self.bus.fence();
    }

    /// Reads GENI `SE_GENI_IOS` CTS line state (low = clear to send).
    pub fn is_cts_clear(&self) -> bool {
        (self.bus.read32(SE_GENI_IOS) & (1 << 1)) == 0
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

        let mut i = 0usize;
        while i < data.len() {
            let mut word = 0u32;
            let chunk = (data.len() - i).min(4);
            for b in 0..chunk {
                word |= (data[i + b] as u32) << (b * 8);
            }
            let mut wait = 0usize;
            while (self.bus.read32(SE_GENI_TX_FIFO_STATUS) & 0x3F) >= self.info.tx_fifo_depth {
                wait += 1;
                if wait >= UART_POLL_LIMIT {
                    return Err(GeniUartError::TxTimeout);
                }
            }
            self.bus.write32(SE_GENI_TX_FIFO0, word);
            i += chunk;
        }
        self.bus.fence();

        let mut done_wait = 0usize;
        while (self.bus.read32(SE_GENI_M_IRQ_STATUS) & M_CMD_DONE_IRQ) == 0 {
            done_wait += 1;
            if done_wait >= UART_POLL_LIMIT {
                return Err(GeniUartError::TxTimeout);
            }
        }
        self.bus.write32(SE_GENI_M_IRQ_CLEAR, M_CMD_DONE_IRQ);
        Ok(())
    }

    /// Reads up to `out.len()` bytes currently queued in `SE_GENI_RX_FIFO0`, polling up to `max_polls`.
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

        let mut polls = 0usize;
        while count < out.len() && polls <= max_polls {
            let st = self.bus.read32(SE_GENI_RX_FIFO_STATUS);
            let wc = (st & RX_FIFO_WC_MASK) as usize;
            if wc == 0 {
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
        bus.push_rx_bytes(&[0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]); // H4 HCI_RESET Command Complete

        let mut uart = GeniSeUart::new(bus);
        assert_eq!(uart.init_uart_8n1(true, true, false), Err(GeniUartError::ClockGated));
        let info = uart.init_uart_8n1(true, true, true).expect("UART init");
        assert_eq!(info.proto, GENI_PROTO_UART);
        assert_eq!(info.tx_fifo_depth, 16);

        let hci_reset = [0x01, 0x03, 0x0C, 0x00];
        uart.write_bytes(&hci_reset).expect("TX HCI_RESET");
        assert_eq!(&uart.bus.tx_log[..4], &hci_reset);

        let mut out = [0u8; 7];
        let got = uart.read_bytes_polled(&mut out, 0);
        assert_eq!(got, 7);
        assert_eq!(out, [0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]);
    }
}

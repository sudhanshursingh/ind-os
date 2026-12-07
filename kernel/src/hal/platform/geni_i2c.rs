//! Qualcomm SM7150 QUPv3 GENI I2C Master Driver (FIFO Polling Mode).
//!
//! Hardware register layout & pinmux grounded directly in:
//! - `tools/hanoip_assets/hanoip.dts`:
//!   - Bus 0: `i2c@0x888000` (`Wrap0Se2`, `IRQ 603 / INTID 635`, `GPIO 34/35` SOUTH `qup02` -> AW882xx `0x34`)
//!   - Bus 1: `i2c@0xa84000` (`Wrap1Se1`, `IRQ 354 / INTID 386`, `GPIO 6/7` NORTH `qup11` -> SX933x)
//!   - Bus 2: `i2c@0xa8c000` (`Wrap1Se3`, `IRQ 356 / INTID 388`, `GPIO 46/47` NORTH `qup13` -> FSA4480 `0x43`)
//! - `tools/hanoip_assets/linux_ref/gcc-sm7150.c`, `pinctrl-sm7150.c`, `geni-se.h`, `qcom-geni-se.c`
//! - Never touches Touch (`GPIO 8/9/59..62`, `0xA8_0000`), BT UART (`GPIO 38..41`, `0x88_C000`), or Keys (`58/88/89`).

#![allow(dead_code)]

use crate::hal::platform::hanoip_resources::{
    claim_gpio_exclusive, enable_managed_clock, is_qup0_mapped, is_tlmm_south_mapped,
    record_device_state, ClockId, DeviceId, DeviceLifecycle, GpioOwner, HANOIP_GCC_FULL_BASE,
    HANOIP_TLMM_NORTH_BASE, HANOIP_TLMM_SOUTH_BASE,
};
use crate::sync::Spinlock;

pub const QUPV3_I2C0_BASE: usize = 0x0088_8000; // Wrap0 SE2 (i2c-0, AW882xx@0x34)
pub const QUPV3_I2C1_BASE: usize = 0x00A8_4000; // Wrap1 SE1 (i2c-1)
pub const QUPV3_I2C2_BASE: usize = 0x00A8_C000; // Wrap1 SE3 (i2c-2, FSA4480@0x43)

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
const SE_I2C_TX_TRANS_LEN: usize = 0x026C;
const SE_I2C_RX_TRANS_LEN: usize = 0x0270;
const SE_I2C_SCL_COUNTERS: usize = 0x0278;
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
const SE_GENI_IOS: usize = 0x0908;
const SE_DMA_TX_IRQ_CLR: usize = 0x0C44;
const SE_DMA_RX_IRQ_CLR: usize = 0x0D44;
const SE_GSI_EVENT_EN: usize = 0x0E18;
const SE_IRQ_EN: usize = 0x0E1C;
const SE_HW_PARAM_0: usize = 0x0E24;
const SE_DMA_GENERAL_CFG: usize = 0x0E30;

pub const GENI_PROTO_I2C: u32 = 3;

const M_CMD_ACTIVE: u32 = 1 << 0;
const M_CMD_DONE: u32 = 1 << 0;
const M_CMD_OVERRUN: u32 = 1 << 1;
const M_ILLEGAL_CMD: u32 = 1 << 2;
const M_CMD_FAILURE: u32 = 1 << 3;
const M_CMD_CANCEL: u32 = 1 << 4;
const M_CMD_ABORT: u32 = 1 << 5;
const M_GP_IRQ_1_NACK: u32 = 1 << 10;
const M_GP_IRQ_3_ARB_LOST: u32 = 1 << 12;
const M_GP_IRQ_4_BUS_PROTO: u32 = 1 << 13;
const M_RX_FIFO_WATERMARK: u32 = 1 << 26;
const M_RX_FIFO_LAST: u32 = 1 << 27;
const M_TX_FIFO_WATERMARK: u32 = 1 << 30;
const RX_FIFO_WC_MASK: u32 = 0x01FF_FFFF;
const TX_FIFO_WC_MASK: u32 = 0x0FFF_FFFF;

const I2C_OPCODE_WRITE: u32 = 1;
const I2C_OPCODE_READ: u32 = 2;
const STOP_STRETCH_BIT: u32 = 1 << 2;

/// 100 kHz Standard-Mode SCL timing on 19.2 MHz serial input (`i2c-qcom-geni.c` SM7150 table):
/// `clk_div = 7` -> `2.743 MHz`, `t_high = 10`, `t_low = 11`, `t_cycle = 26` -> `~105.5 kHz`.
pub const I2C_100K_SER_DIV: u32 = 7;
pub const I2C_100K_SCL_COUNTERS: u32 = (10 << 20) | (11 << 10) | 26;

/// Canonical 8-bit LSB-first 4-byte-per-word GENI FIFO packing (`geni_se_config_packing(8, 4, false)`).
pub const fn i2c_packing_cfg_4x8_lsb() -> (u32, u32) {
    let v0 = (0u32 << 5) | (7u32 << 1);
    let v1 = (8u32 << 5) | (7u32 << 1);
    let v2 = (16u32 << 5) | (7u32 << 1);
    let v3 = (24u32 << 5) | (7u32 << 1) | 1;
    (v0 | (v1 << 10), v2 | (v3 << 10))
}

#[inline]
pub const fn encode_i2c_m_cmd0(opcode: u32, addr_7bit: u8, stretch_stop: bool) -> u32 {
    ((opcode & 0x1F) << 27)
        | (((addr_7bit as u32) & 0x7F) << 9)
        | if stretch_stop { STOP_STRETCH_BIT } else { 0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I2cBusId {
    Bus0Wrap0Se2 = 0, // 0x0088_8000 (GPIO 34/35 SOUTH, AW882xx@0x34)
    Bus1Wrap1Se1 = 1, // 0x00A8_4000 (GPIO 6/7 NORTH)
    Bus2Wrap1Se3 = 2, // 0x00A8_C000 (GPIO 46/47 NORTH, FSA4480@0x43)
}

#[derive(Debug, Clone, Copy)]
pub struct I2cBusSpec {
    pub id: I2cBusId,
    pub label: &'static str,
    pub base_phys: usize,
    pub cmd_rcgr_phys: usize,
    pub tlmm_base_phys: usize,
    pub sda_gpio: usize,
    pub scl_gpio: usize,
    pub pin_func: u8,
    pub clks: [ClockId; 5],
}

impl I2cBusId {
    pub const ALL: [I2cBusId; 3] = [
        I2cBusId::Bus0Wrap0Se2,
        I2cBusId::Bus1Wrap1Se1,
        I2cBusId::Bus2Wrap1Se3,
    ];

    pub const fn spec(self) -> I2cBusSpec {
        match self {
            Self::Bus0Wrap0Se2 => I2cBusSpec {
                id: self,
                label: "i2c0-888000",
                base_phys: QUPV3_I2C0_BASE,
                cmd_rcgr_phys: HANOIP_GCC_FULL_BASE + 0x17294,
                tlmm_base_phys: HANOIP_TLMM_SOUTH_BASE,
                sda_gpio: 34,
                scl_gpio: 35,
                pin_func: 1,
                clks: [
                    ClockId::Wrap0MAhb,
                    ClockId::Wrap0SAhb,
                    ClockId::Wrap0Core,
                    ClockId::Wrap0Core2x,
                    ClockId::Wrap0Se2,
                ],
            },
            Self::Bus1Wrap1Se1 => I2cBusSpec {
                id: self,
                label: "i2c1-a84000",
                base_phys: QUPV3_I2C1_BASE,
                cmd_rcgr_phys: HANOIP_GCC_FULL_BASE + 0x18148,
                tlmm_base_phys: HANOIP_TLMM_NORTH_BASE,
                sda_gpio: 6,
                scl_gpio: 7,
                pin_func: 1,
                clks: [
                    ClockId::Wrap1Core2x,
                    ClockId::Wrap1Core,
                    ClockId::Wrap1MAhb,
                    ClockId::Wrap1SAhb,
                    ClockId::Wrap1Se1,
                ],
            },
            Self::Bus2Wrap1Se3 => I2cBusSpec {
                id: self,
                label: "i2c2-a8c000",
                base_phys: QUPV3_I2C2_BASE,
                cmd_rcgr_phys: HANOIP_GCC_FULL_BASE + 0x183A8,
                tlmm_base_phys: HANOIP_TLMM_NORTH_BASE,
                sda_gpio: 46,
                scl_gpio: 47,
                pin_func: 1,
                clks: [
                    ClockId::Wrap1Core2x,
                    ClockId::Wrap1Core,
                    ClockId::Wrap1MAhb,
                    ClockId::Wrap1SAhb,
                    ClockId::Wrap1Se3,
                ],
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeniI2cError {
    NotMapped,
    GpioConflict,
    ClockTimeout,
    UnsupportedProto(u32),
    InvalidLength,
    Busy,
    Nack,
    ArbLost,
    BusProto,
    Timeout,
    HardwareError(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct I2cBusReport {
    pub initialized: bool,
    pub fw_rev: u32,
    pub proto: u32,
    pub if_disable: u32,
    pub found_count: u8,
    pub found_addrs: [u8; 16],
    pub err_code: u32,
    pub status_label: &'static str,
}

impl I2cBusReport {
    pub const fn empty() -> Self {
        Self {
            initialized: false,
            fw_rev: 0,
            proto: 0,
            if_disable: 0,
            found_count: 0,
            found_addrs: [0; 16],
            err_code: 0,
            status_label: "UNPROBED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HanoipI2cProbeReport {
    pub executed: bool,
    pub buses: [I2cBusReport; 3],
    pub total_devices_found: u8,
    pub aw882xx_chip_id: Option<u16>,
    pub fsa4480_dev_id: Option<u8>,
}

impl HanoipI2cProbeReport {
    pub const fn empty() -> Self {
        Self {
            executed: false,
            buses: [I2cBusReport::empty(); 3],
            total_devices_found: 0,
            aw882xx_chip_id: None,
            fsa4480_dev_id: None,
        }
    }
}

static I2C_REPORT: Spinlock<HanoipI2cProbeReport> = Spinlock::new(HanoipI2cProbeReport::empty());

pub fn report() -> HanoipI2cProbeReport {
    *I2C_REPORT.lock()
}

pub fn decode_i2c_irq_error(irq_status: u32) -> Option<GeniI2cError> {
    if (irq_status & M_GP_IRQ_1_NACK) != 0 {
        Some(GeniI2cError::Nack)
    } else if (irq_status & M_GP_IRQ_3_ARB_LOST) != 0 {
        Some(GeniI2cError::ArbLost)
    } else if (irq_status & M_GP_IRQ_4_BUS_PROTO) != 0 {
        Some(GeniI2cError::BusProto)
    } else if (irq_status & (M_CMD_FAILURE | M_ILLEGAL_CMD | M_CMD_OVERRUN)) != 0 {
        Some(GeniI2cError::HardwareError(irq_status))
    } else {
        None
    }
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
fn configure_se_rcg2_tcxo(cmd_rcgr_phys: usize) {
    let cmd_dfsr = unsafe { mmio_read(cmd_rcgr_phys + 0x14) };
    if (cmd_dfsr & 1) != 0 {
        // DFS-enabled SE selects BI_TCXO slot via SE_GENI_CLK_SEL later.
        return;
    }
    let cfg_rcgr = cmd_rcgr_phys + 0x04;
    let m_reg = cmd_rcgr_phys + 0x08;
    let n_reg = cmd_rcgr_phys + 0x0C;
    let d_reg = cmd_rcgr_phys + 0x10;
    unsafe {
        mmio_write(m_reg, 0);
        mmio_write(n_reg, 0);
        mmio_write(d_reg, 0);
        mmio_write(cfg_rcgr, 0); // BI_TCXO (19.2 MHz), div=1, bypass MND
        mmio_write(cmd_rcgr_phys, 1); // UPDATE
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }
    for _ in 0..1000 {
        if unsafe { mmio_read(cmd_rcgr_phys) & 1 } == 0 {
            break;
        }
        core::hint::spin_loop();
    }
}

#[cfg(not(test))]
fn select_tcxo_dfsr_slot(cmd_rcgr_phys: usize) -> u32 {
    let cmd_dfsr = unsafe { mmio_read(cmd_rcgr_phys + 0x14) };
    if (cmd_dfsr & 1) == 0 {
        return 0;
    }
    for idx in 0..8usize {
        let perf = unsafe { mmio_read(cmd_rcgr_phys + 0x1C + idx * 4) };
        if ((perf >> 8) & 0x7) == 0 {
            return idx as u32;
        }
    }
    0
}

#[cfg(not(test))]
pub fn init_bus(bus: I2cBusId) -> Result<I2cBusReport, GeniI2cError> {
    let spec = bus.spec();
    let mut rep = I2cBusReport::empty();

    if matches!(bus, I2cBusId::Bus0Wrap0Se2) && (!is_qup0_mapped() || !is_tlmm_south_mapped()) {
        rep.err_code = 1;
        rep.status_label = "MMIO_UNMAPPED";
        return Err(GeniI2cError::NotMapped);
    }

    if claim_gpio_exclusive(spec.sda_gpio, GpioOwner::GeniI2c, spec.pin_func).is_err()
        || claim_gpio_exclusive(spec.scl_gpio, GpioOwner::GeniI2c, spec.pin_func).is_err()
    {
        rep.err_code = 2;
        rep.status_label = "GPIO_CONFLICT";
        return Err(GeniI2cError::GpioConflict);
    }

    configure_se_rcg2_tcxo(spec.cmd_rcgr_phys);
    for &clk in spec.clks.iter() {
        if enable_managed_clock(clk as u32).is_err() {
            rep.err_code = 3;
            rep.status_label = "CLOCK_TIMEOUT";
            return Err(GeniI2cError::ClockTimeout);
        }
    }

    // Configure TLMM I2C pins (`func_sel = 1`, 2mA drive, bias-disable matching DT)
    unsafe {
        let pin_val = ((spec.pin_func as u32) & 0xF) << 2;
        mmio_write(spec.tlmm_base_phys + spec.sda_gpio * 0x1000, pin_val);
        mmio_write(spec.tlmm_base_phys + spec.scl_gpio * 0x1000, pin_val);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }

    let se = spec.base_phys;
    let fw_rev = unsafe { mmio_read(se + GENI_FW_REVISION_RO) };
    let if_dis = unsafe { mmio_read(se + GENI_IF_DISABLE_RO) };
    let proto = (fw_rev >> 8) & 0xFF;
    rep.fw_rev = fw_rev;
    rep.proto = proto;
    rep.if_disable = if_dis;

    if proto != GENI_PROTO_I2C {
        rep.err_code = proto;
        rep.status_label = if proto == 0 || proto == 0xFF {
            "NO_I2C_SE_FW_TZ"
        } else {
            "NON_I2C_PROTO"
        };
        return Err(GeniI2cError::UnsupportedProto(proto));
    }

    unsafe {
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1);
            for _ in 0..2000 {
                if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) == 0 {
                    break;
                }
                core::hint::spin_loop();
            }
        }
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

        let hw0 = mmio_read(se + SE_HW_PARAM_0);
        let depth = ((hw0 >> 16) & 0x3F).max(16);
        mmio_write(se + SE_GENI_RX_WATERMARK_REG, depth.saturating_sub(3));
        mmio_write(se + SE_GENI_RX_RFR_WATERMARK_REG, depth.saturating_sub(2));
        mmio_write(se + SE_GENI_TX_WATERMARK_REG, 0);

        mmio_write(se + SE_GENI_DMA_MODE_EN, 0); // FIFO mode
        let (cfg0, cfg1) = i2c_packing_cfg_4x8_lsb();
        mmio_write(se + SE_GENI_TX_PACKING_CFG0, cfg0);
        mmio_write(se + SE_GENI_TX_PACKING_CFG1, cfg1);
        mmio_write(se + SE_GENI_RX_PACKING_CFG0, cfg0);
        mmio_write(se + SE_GENI_RX_PACKING_CFG1, cfg1);
        mmio_write(se + SE_GENI_BYTE_GRAN, 0);

        mmio_write(
            se + SE_GENI_M_IRQ_EN,
            M_CMD_DONE
                | M_CMD_OVERRUN
                | M_ILLEGAL_CMD
                | M_CMD_FAILURE
                | M_CMD_CANCEL
                | M_CMD_ABORT
                | M_GP_IRQ_1_NACK
                | M_GP_IRQ_3_ARB_LOST
                | M_GP_IRQ_4_BUS_PROTO
                | M_RX_FIFO_WATERMARK
                | M_RX_FIFO_LAST
                | M_TX_FIFO_WATERMARK,
        );

        let clk_sel = select_tcxo_dfsr_slot(spec.cmd_rcgr_phys);
        mmio_write(se + SE_GENI_CLK_SEL, clk_sel & 0x7);
        mmio_write(se + GENI_SER_M_CLK_CFG, ((I2C_100K_SER_DIV & 0xFFF) << 4) | 1);
        mmio_write(se + SE_I2C_SCL_COUNTERS, I2C_100K_SCL_COUNTERS);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }

    rep.initialized = true;
    rep.status_label = "I2C_FIFO_READY";
    Ok(rep)
}

#[cfg(not(test))]
fn abort_active_cmd(se: usize) {
    unsafe {
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
            mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 2); // CANCEL
            for _ in 0..4000 {
                let irq = mmio_read(se + SE_GENI_M_IRQ_STATUS);
                if (irq & (M_CMD_CANCEL | M_CMD_DONE | M_CMD_ABORT)) != 0
                    || (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) == 0
                {
                    break;
                }
                core::hint::spin_loop();
            }
            if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
                mmio_write(se + SE_GENI_M_CMD_CTRL_REG, 1 << 1); // ABORT
                for _ in 0..4000 {
                    if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) == 0 {
                        break;
                    }
                    core::hint::spin_loop();
                }
            }
        }
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
    }
}

#[cfg(not(test))]
fn wait_cmd_completion(se: usize) -> Result<u32, GeniI2cError> {
    let mut irq_acc = 0u32;
    for _ in 0..25_000 {
        let irq = unsafe { mmio_read(se + SE_GENI_M_IRQ_STATUS) };
        if irq != 0 {
            irq_acc |= irq;
            unsafe { mmio_write(se + SE_GENI_M_IRQ_CLEAR, irq) };
            if let Some(err) = decode_i2c_irq_error(irq_acc) {
                // Wait briefly for hardware STOP/DONE on NACK before returning
                if (irq_acc & (M_CMD_DONE | M_CMD_ABORT | M_CMD_CANCEL)) != 0 {
                    return Err(err);
                }
            }
            if (irq_acc & (M_CMD_DONE | M_CMD_ABORT | M_CMD_CANCEL)) != 0 {
                if let Some(err) = decode_i2c_irq_error(irq_acc) {
                    return Err(err);
                }
                return Ok(irq_acc);
            }
        }
        core::hint::spin_loop();
    }
    abort_active_cmd(se);
    Err(GeniI2cError::Timeout)
}

#[cfg(not(test))]
pub fn i2c_read_raw(bus: I2cBusId, addr_7bit: u8, out: &mut [u8]) -> Result<(), GeniI2cError> {
    if out.is_empty() || out.len() > 64 {
        return Err(GeniI2cError::InvalidLength);
    }
    let se = bus.spec().base_phys;
    unsafe {
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            abort_active_cmd(se);
        }
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
        mmio_write(se + SE_I2C_RX_TRANS_LEN, out.len() as u32);
        mmio_write(se + SE_GENI_M_CMD0, encode_i2c_m_cmd0(I2C_OPCODE_READ, addr_7bit, false));
    }

    let mut read_idx = 0usize;
    let mut irq_acc = 0u32;
    for _ in 0..25_000 {
        let irq = unsafe { mmio_read(se + SE_GENI_M_IRQ_STATUS) };
        if irq != 0 {
            irq_acc |= irq;
            unsafe { mmio_write(se + SE_GENI_M_IRQ_CLEAR, irq) };
        }
        if (irq & (M_RX_FIFO_WATERMARK | M_RX_FIFO_LAST)) != 0 {
            let st = unsafe { mmio_read(se + SE_GENI_RX_FIFO_STATUS) };
            let wc = (st & RX_FIFO_WC_MASK) as usize;
            for _ in 0..wc {
                let w = unsafe { mmio_read(se + SE_GENI_RX_FIFO0) };
                for byte_idx in 0..4 {
                    if read_idx < out.len() {
                        out[read_idx] = ((w >> (byte_idx * 8)) & 0xFF) as u8;
                        read_idx += 1;
                    }
                }
            }
        }
        if (irq_acc & (M_CMD_DONE | M_CMD_ABORT | M_CMD_CANCEL)) != 0 {
            // Drain any residual RX bytes
            let st = unsafe { mmio_read(se + SE_GENI_RX_FIFO_STATUS) };
            let wc = (st & RX_FIFO_WC_MASK) as usize;
            for _ in 0..wc {
                let w = unsafe { mmio_read(se + SE_GENI_RX_FIFO0) };
                for byte_idx in 0..4 {
                    if read_idx < out.len() {
                        out[read_idx] = ((w >> (byte_idx * 8)) & 0xFF) as u8;
                        read_idx += 1;
                    }
                }
            }
            if let Some(err) = decode_i2c_irq_error(irq_acc) {
                abort_active_cmd(se);
                return Err(err);
            }
            return Ok(());
        }
        core::hint::spin_loop();
    }
    abort_active_cmd(se);
    Err(GeniI2cError::Timeout)
}

#[cfg(not(test))]
pub fn i2c_write_read(
    bus: I2cBusId,
    addr_7bit: u8,
    tx: &[u8],
    rx: &mut [u8],
) -> Result<(), GeniI2cError> {
    if tx.is_empty() || tx.len() > 32 || rx.is_empty() || rx.len() > 64 {
        return Err(GeniI2cError::InvalidLength);
    }
    let se = bus.spec().base_phys;
    unsafe {
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            abort_active_cmd(se);
        }
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
        mmio_write(se + SE_I2C_TX_TRANS_LEN, tx.len() as u32);
        mmio_write(se + SE_GENI_M_CMD0, encode_i2c_m_cmd0(I2C_OPCODE_WRITE, addr_7bit, true));
        for chunk in tx.chunks(4) {
            let mut w = 0u32;
            for (i, &b) in chunk.iter().enumerate() {
                w |= (b as u32) << (i * 8);
            }
            mmio_write(se + SE_GENI_TX_FIFO0, w);
        }
        let _ = (mmio_read(se + SE_GENI_TX_FIFO_STATUS) & TX_FIFO_WC_MASK,);
    }
    if let Err(e) = wait_cmd_completion(se) {
        abort_active_cmd(se);
        return Err(e);
    }
    i2c_read_raw(bus, addr_7bit, rx)
}

#[cfg(not(test))]
pub fn i2c_write(bus: I2cBusId, addr_7bit: u8, tx: &[u8]) -> Result<(), GeniI2cError> {
    if tx.is_empty() || tx.len() > 32 {
        return Err(GeniI2cError::InvalidLength);
    }
    let se = bus.spec().base_phys;
    // SAFETY: `se` is a validated QUPv3 Serial Engine MMIO base from `I2cBusId::spec()`.
    unsafe {
        if (mmio_read(se + SE_GENI_STATUS) & M_CMD_ACTIVE) != 0 {
            abort_active_cmd(se);
        }
        mmio_write(se + SE_GENI_M_IRQ_CLEAR, 0xFFFF_FFFF);
        mmio_write(se + SE_I2C_TX_TRANS_LEN, tx.len() as u32);
        mmio_write(se + SE_GENI_M_CMD0, encode_i2c_m_cmd0(I2C_OPCODE_WRITE, addr_7bit, false));
        for chunk in tx.chunks(4) {
            let mut w = 0u32;
            for (i, &b) in chunk.iter().enumerate() {
                w |= (b as u32) << (i * 8);
            }
            mmio_write(se + SE_GENI_TX_FIFO0, w);
        }
        let _ = mmio_read(se + SE_GENI_TX_FIFO_STATUS) & TX_FIFO_WC_MASK;
    }
    if let Err(e) = wait_cmd_completion(se) {
        abort_active_cmd(se);
        return Err(e);
    }
    Ok(())
}

/// Pure helper packing up to 4 I2C TX bytes into a little-endian GENI TX FIFO word.
pub const fn pack_i2c_tx_word(bytes: &[u8]) -> u32 {
    let mut w = 0u32;
    let mut i = 0usize;
    while i < bytes.len() && i < 4 {
        w |= (bytes[i] as u32) << (i * 8);
        i += 1;
    }
    w
}

#[cfg(not(test))]
pub fn probe_all_buses() -> HanoipI2cProbeReport {
    let mut rep = HanoipI2cProbeReport::empty();
    rep.executed = true;

    let mut ready_buses = 0u8;
    let mut first_err = 0u32;

    for (idx, &bus_id) in I2cBusId::ALL.iter().enumerate() {
        crate::hal::platform::qcom_watchdog::pet();
        match init_bus(bus_id) {
            Ok(mut bus_rep) => {
                ready_buses += 1;
                // Check SDA/SCL electrical idle high (SE_GENI_IOS bits [1:0] == 3) before scanning 112 addresses.
                let ios = unsafe { mmio_read(bus_id.spec().base_phys + SE_GENI_IOS) };
                if (ios & 0x3) != 0x3 {
                    bus_rep.status_label = "I2C_LINES_LOW";
                    rep.buses[idx] = bus_rep;
                    continue;
                }
                let mut bus_faults = 0u8;
                for addr in 0x08u8..=0x77u8 {
                    if (addr & 0x0F) == 0 {
                        crate::hal::platform::qcom_watchdog::pet();
                    }
                    let mut b = [0u8; 1];
                    match i2c_read_raw(bus_id, addr, &mut b) {
                        Ok(()) => {
                            bus_faults = 0;
                            let cnt = bus_rep.found_count as usize;
                            if cnt < bus_rep.found_addrs.len() {
                                bus_rep.found_addrs[cnt] = addr;
                            }
                            bus_rep.found_count = bus_rep.found_count.saturating_add(1);
                            rep.total_devices_found = rep.total_devices_found.saturating_add(1);
                        }
                        Err(GeniI2cError::Nack) => {
                            bus_faults = 0;
                        }
                        Err(_) => {
                            bus_faults += 1;
                            if bus_faults >= 2 {
                                bus_rep.status_label = "I2C_BUS_TIMEOUT";
                                break;
                            }
                        }
                    }
                }
                // Identify known Moto G60 devices non-destructively (read-only)
                if bus_id == I2cBusId::Bus0Wrap0Se2 && bus_rep.found_addrs.contains(&0x34) {
                    let mut id_be = [0u8; 2];
                    if i2c_write_read(bus_id, 0x34, &[0x00], &mut id_be).is_ok() {
                        rep.aw882xx_chip_id = Some(u16::from_be_bytes(id_be));
                    }
                }
                if bus_id == I2cBusId::Bus2Wrap1Se3 && bus_rep.found_addrs.contains(&0x43) {
                    let mut dev_id = [0u8; 1];
                    if i2c_write_read(bus_id, 0x43, &[0x00], &mut dev_id).is_ok() {
                        rep.fsa4480_dev_id = Some(dev_id[0]);
                    }
                }
                rep.buses[idx] = bus_rep;
            }
            Err(e) => {
                let mut bus_rep = I2cBusReport::empty();
                bus_rep.err_code = match e {
                    GeniI2cError::UnsupportedProto(p) => {
                        bus_rep.proto = p;
                        bus_rep.status_label = if p == 0 || p == 0xFF {
                            "NO_SE_FW_TZ"
                        } else {
                            "NON_I2C_PROTO"
                        };
                        p
                    }
                    GeniI2cError::GpioConflict => {
                        bus_rep.status_label = "GPIO_CONFLICT";
                        2
                    }
                    GeniI2cError::ClockTimeout => {
                        bus_rep.status_label = "CLK_TIMEOUT";
                        3
                    }
                    _ => {
                        bus_rep.status_label = "INIT_ERR";
                        4
                    }
                };
                if first_err == 0 {
                    first_err = bus_rep.err_code.max(1);
                }
                rep.buses[idx] = bus_rep;
            }
        }
    }

    let state = if ready_buses > 0 {
        DeviceLifecycle::Operational
    } else {
        DeviceLifecycle::Unavailable
    };
    let detail = ((ready_buses as u32) << 16)
        | ((rep.total_devices_found as u32) << 8)
        | (first_err & 0xFF);
    record_device_state(DeviceId::GeniI2c, state, detail);
    if let Some(cid) = rep.aw882xx_chip_id {
        // I2C codec discovery proves SmartPA reachability only; ADSP APR/PCM remains pending.
        record_device_state(DeviceId::AudioLpass, DeviceLifecycle::Initializing, cid as u32);
    }

    *I2C_REPORT.lock() = rep;
    rep
}

#[cfg(test)]
pub fn probe_all_buses() -> HanoipI2cProbeReport {
    HanoipI2cProbeReport::empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geni_i2c_packing_and_command_encoding_match_qcom_hw() {
        let (cfg0, cfg1) = i2c_packing_cfg_4x8_lsb();
        // Vector 0 = (0<<5)|(7<<1)=0xE, Vector 1 = (8<<5)|(7<<1)=0x10E => cfg0 = 0x10E<<10 | 0xE = 0x0004_380E
        assert_eq!(cfg0, 0x0004_380E);
        // Vector 2 = (16<<5)|(7<<1)=0x20E, Vector 3 = (24<<5)|(7<<1)|1=0x30F => cfg1 = 0x30F<<10 | 0x20E = 0x000C_3E0E
        assert_eq!(cfg1, 0x000C_3E0E);
        assert_eq!(encode_i2c_m_cmd0(I2C_OPCODE_WRITE, 0x34, true), (1 << 27) | (0x34 << 9) | (1 << 2));
        assert_eq!(encode_i2c_m_cmd0(I2C_OPCODE_READ, 0x43, false), (2 << 27) | (0x43 << 9));
        assert_eq!(decode_i2c_irq_error(M_GP_IRQ_1_NACK | M_CMD_DONE), Some(GeniI2cError::Nack));
        assert_eq!(decode_i2c_irq_error(M_CMD_DONE), None);
        assert_eq!(pack_i2c_tx_word(&[0x04, 0x10]), 0x0000_1004);
        assert_eq!(pack_i2c_tx_word(&[0x06, 0x03, 0x4A, 0xFF]), 0xFF4A_0306);
        assert_eq!(encode_i2c_m_cmd0(I2C_OPCODE_WRITE, 0x34, false), (1 << 27) | (0x34 << 9));
    }

    #[test]
    fn geni_i2c_buses_never_touch_touchscreen_or_uart_pins() {
        let protected = [8usize, 9, 59, 60, 61, 62, 38, 39, 40, 41, 58, 88, 89];
        for bus in I2cBusId::ALL {
            let s = bus.spec();
            assert!(!protected.contains(&s.sda_gpio));
            assert!(!protected.contains(&s.scl_gpio));
        }
    }
}

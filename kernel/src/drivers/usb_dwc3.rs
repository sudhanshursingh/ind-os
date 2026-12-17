//! Qualcomm SM7150 Synopsys DWC3 USB 2.0 High-Speed CDC-ACM Gadget Driver (`dwc3@a600000`)
//!
//! Brings up Moto G60 (`hanoip`) QUSB2 PHY (`0x088E_2000`) and Synopsys DesignWare Core 3
//! (`0x0A60_0000`) in Device/Peripheral mode (`GCTL.PRTCAPDIR = 2`) with:
//! - GCC `USB30_PRIM` GDSC + BCR + `MASTER`/`SLEEP`/`MOCK_UTMI`/`AGGRE`/`CFG_NOC`/`AHB2PHY` clocks
//! - DT `qcom,qusb-phy-init-seq` register programming + `TCSR 0x0078_0200` efuse tune
//! - Coherent DMA `GEVNT` ring, EP0 Control state machine, Bulk IN/OUT (`0x81`/`0x01`) CDC-ACM Serial
//! - Bidirectional host telemetry & command shell (`/dev/cu.usbmodem*` on macOS, zero extra host drivers)
//! - Clean IMEM + PSCI `REBOOT_BOOTLOADER` recovery path into `fastboot`

#![allow(dead_code)]

use core::sync::atomic::{AtomicBool, AtomicU32};
#[cfg(not(test))]
use core::sync::atomic::Ordering;

#[cfg(not(test))]
use crate::hal::platform::hanoip_resources::{
    alloc_coherent_dma, clean_dcache_phys_range, flush_inv_dcache_phys_range,
    gcc_cbcr_enable_phys, gcc_gdsc_enable_phys, is_gcc_full_mapped, is_qscratch_mapped,
    is_tcsr_hsusb_mapped, is_usb_phy_mapped, mmio_read_u32_phys_checked,
    mmio_write_u32_phys_checked, record_device_state, DeviceId, DeviceLifecycle,
    HANOIP_GCC_FULL_BASE, HANOIP_QSCRATCH_BASE,
};

pub const HANOIP_DWC3_BASE: usize = 0x0A60_0000;
pub const HANOIP_QUSB2_PHY_BASE: usize = 0x088E_2000;
pub const HANOIP_REFGEN_NORTH_BG_PHYS: usize = 0x088E_7014;
pub const HANOIP_TCSR_QUSB_EFUSE_PHYS: usize = 0x0078_0200;
pub const HANOIP_DWC3_SPI_INDEX: u32 = 133; // <0x0 0x85 0x0> -> GIC INTID 165

// Qualcomm QSCRATCH USB3 Wrapper Registers (`0x0A6F_8800`, `dwc3-msm.c`)
const QSCRATCH_GENERAL_CFG: usize = 0x08;
const QSCRATCH_HS_PHY_CTRL: usize = 0x10;
const QSCRATCH_PIPE_UTMI_CLK_SEL: u32 = 1 << 0;
const QSCRATCH_PIPE3_PHYSTATUS_SW: u32 = 1 << 3;
const QSCRATCH_PIPE_UTMI_CLK_DIS: u32 = 1 << 8;
const QSCRATCH_HS_PHY_COMMONONN: u32 = 1 << 11;
const QSCRATCH_HS_PHY_UTMI_OTG_VBUS_VALID: u32 = 1 << 20;
const QSCRATCH_HS_PHY_SW_SESSVLD_SEL: u32 = 1 << 28;
const DWC3_GUSB3PIPECTL_SUSPENDENABLE: u32 = 1 << 17;
const DWC3_GUSB3PIPECTL_PHYSOFTRST: u32 = 1 << 31;

// SM7150 GCC USB clock / reset offsets (verified in `drivers/clk/qcom/gcc-sm7150.c`)
const GCC_CFG_NOC_USB3_PRIM_AXI_CBCR: usize = 0x502C;
const GCC_USB30_PRIM_BCR: usize = 0xF000;
const GCC_USB30_PRIM_GDSCR: usize = 0xF004;
const GCC_USB30_PRIM_MASTER_CBCR: usize = 0xF010;
const GCC_USB30_PRIM_SLEEP_CBCR: usize = 0xF014;
const GCC_USB30_PRIM_MOCK_UTMI_CBCR: usize = 0xF018;
const GCC_USB3_PRIM_PHY_AUX_CBCR: usize = 0xF050;
const GCC_USB3_PRIM_PHY_COM_AUX_CBCR: usize = 0xF054;
const GCC_USB3_PRIM_PHY_PIPE_CBCR: usize = 0xF058;
const GCC_QUSB2PHY_PRIM_BCR: usize = 0x26000;
const GCC_USB_PHY_CFG_AHB2PHY_CBCR: usize = 0x6A004;
const GCC_AGGRE_USB3_PRIM_AXI_CBCR: usize = 0x8201C;
const GCC_USB3_PRIM_CLKREF_CBCR: usize = 0x8C010;

// Moto G60 DT `qcom,qusb-phy-init-seq` from `tools/hanoip_assets/hanoip.dts:11907` `(val, reg_off)`
#[cfg(not(test))]
const QUSB2_HANOIP_INIT_SEQ: &[(u32, usize)] = &[
    (0x23, 0x210),
    (0x03, 0x004),
    (0x7C, 0x18C),
    (0x80, 0x02C),
    (0x0A, 0x184),
    (0x19, 0x0B4),
    (0x40, 0x194),
    (0x22, 0x198),
    (0x21, 0x214),
    (0x08, 0x220),
    (0x58, 0x224),
    (0x45, 0x240),
    (0x29, 0x244),
    (0xCA, 0x248),
    (0x04, 0x24C),
    (0x03, 0x250),
    (0x30, 0x23C),
    (0x22, 0x210),
];

// Synopsys DWC3 Core & Device Registers (`drivers/usb/dwc3/core.h`)
const DWC3_GSBUSCFG0: usize = 0xC100;
const DWC3_GCTL: usize = 0xC110;
const DWC3_GSNPSID: usize = 0xC120;
const DWC3_GHWPARAMS0: usize = 0xC140;
const DWC3_GHWPARAMS1: usize = 0xC144;
const DWC3_GUSB2PHYCFG0: usize = 0xC200;
const DWC3_GUSB3PIPECTL0: usize = 0xC2C0;
const DWC3_GEVNTADRLO0: usize = 0xC400;
const DWC3_GEVNTADRHI0: usize = 0xC404;
const DWC3_GEVNTSIZ0: usize = 0xC408;
const DWC3_GEVNTCOUNT0: usize = 0xC40C;
const DWC3_DCFG: usize = 0xC700;
const DWC3_DCTL: usize = 0xC704;
const DWC3_DEVTEN: usize = 0xC708;
const DWC3_DSTS: usize = 0xC70C;
const DWC3_DALEPENA: usize = 0xC720;

const fn dwc3_depcmdpar2(ep: usize) -> usize {
    0xC800 + ep * 0x10
}
const fn dwc3_depcmdpar1(ep: usize) -> usize {
    0xC804 + ep * 0x10
}
const fn dwc3_depcmdpar0(ep: usize) -> usize {
    0xC808 + ep * 0x10
}
const fn dwc3_depcmd(ep: usize) -> usize {
    0xC80C + ep * 0x10
}

// DWC3 Bitfields
const DWC3_GCTL_U2RSTECN: u32 = 1 << 16;
const DWC3_GCTL_PRTCAP_MASK: u32 = 3 << 12;
const DWC3_GCTL_PRTCAP_DEVICE: u32 = 2 << 12;
const DWC3_GCTL_SCALEDOWN_MASK: u32 = 3 << 4;
const DWC3_GCTL_DSBLCLKGTNG: u32 = 1 << 0;

const DWC3_GUSB2PHYCFG_PHYSOFTRST: u32 = 1 << 31;
const DWC3_GUSB2PHYCFG_USBTRDTIM_SHIFT: u32 = 10;
const DWC3_GUSB2PHYCFG_USBTRDTIM_MASK: u32 = 0xF << 10;
const DWC3_GUSB2PHYCFG_ENBLSLPM: u32 = 1 << 8;
const DWC3_GUSB2PHYCFG_SUSPHY: u32 = 1 << 6;
const DWC3_GUSB2PHYCFG_ULPI_UTMI: u32 = 1 << 4;
const DWC3_GUSB2PHYCFG_PHYIF_16BIT: u32 = 1 << 3;

const DWC3_DCFG_HIGHSPEED: u32 = 0;
const DWC3_DCFG_SPEED_MASK: u32 = 0x7;
const DWC3_DCFG_DEVADDR_MASK: u32 = 0x7F << 3;
const DWC3_DCFG_NUMP_SHIFT: u32 = 17;
const DWC3_DCFG_LPM_CAP: u32 = 1 << 22;

const DWC3_DCTL_RUN_STOP: u32 = 1 << 31;
const DWC3_DCTL_CSFTRST: u32 = 1 << 30;
const DWC3_DCTL_HIRD_THRES_MASK: u32 = 0x1F << 24;

const DWC3_DEVTEN_DISCONN: u32 = 1 << 0;
const DWC3_DEVTEN_USBRST: u32 = 1 << 1;
const DWC3_DEVTEN_CONNDONE: u32 = 1 << 2;
const DWC3_DEVTEN_ERRATIC: u32 = 1 << 9;

const DWC3_DEPCMD_SETEPCONFIG: u32 = 0x01;
const DWC3_DEPCMD_SETTRANSFRESOURCE: u32 = 0x02;
const DWC3_DEPCMD_SETSTALL: u32 = 0x04;
const DWC3_DEPCMD_CLEARSTALL: u32 = 0x05;
const DWC3_DEPCMD_STARTTRANSFER: u32 = 0x06;
const DWC3_DEPCMD_ENDTRANSFER: u32 = 0x08;
const DWC3_DEPCMD_DEPSTARTCFG: u32 = 0x09;
const DWC3_DEPCMD_CMDACT: u32 = 1 << 10;
const DWC3_DEPCMD_CMDIOC: u32 = 1 << 8;

const DWC3_DEPCFG_XFER_COMPLETE_EN: u32 = 1 << 8;
const DWC3_DEPCFG_XFER_NOT_READY_EN: u32 = 1 << 10;
const DWC3_DEPCFG_ACTION_INIT: u32 = 0 << 30;
const DWC3_DEPCFG_ACTION_MODIFY: u32 = 2 << 30;

// TRB Control bits
const TRB_HWO: u32 = 1 << 0;
const TRB_LST: u32 = 1 << 1;
const TRB_IOC: u32 = 1 << 11;
const TRBCTL_NORMAL: u32 = 1 << 4;
const TRBCTL_CONTROL_SETUP: u32 = 2 << 4;
const TRBCTL_CONTROL_STATUS2: u32 = 3 << 4;
const TRBCTL_CONTROL_STATUS3: u32 = 4 << 4;
const TRBCTL_CONTROL_DATA: u32 = 5 << 4;

// DWC3 Events
pub const DEPEVT_XFERCOMPLETE: u8 = 0x01;
pub const DEPEVT_XFERINPROGRESS: u8 = 0x02;
pub const DEPEVT_XFERNOTREADY: u8 = 0x03;
pub const DEPEVT_EPCMDCMPLT: u8 = 0x07;

pub const DEVT_DISCONNECT: u8 = 0;
pub const DEVT_RESET: u8 = 1;
pub const DEVT_CONNECT_DONE: u8 = 2;

const DEPEVT_STATUS_CONTROL_DATA: u8 = 1;
const DEPEVT_STATUS_CONTROL_STATUS: u8 = 2;

const DWC3_MAX_POLL_ITERS: usize = 25_000;
const GEVNT_BUF_SIZE: usize = 4096;
const EP_DMA_BUF_SIZE: usize = 512;

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default)]
pub struct Dwc3Trb {
    pub bpl: u32,
    pub bph: u32,
    pub size: u32,
    pub ctrl: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dwc3Event {
    Endpoint {
        ep_num: u8,
        evt_type: u8,
        status: u8,
        params: u16,
    },
    Device {
        evt_type: u8,
        info: u16,
    },
    Other(u32),
}

#[inline]
pub const fn decode_dwc3_event(raw: u32) -> Dwc3Event {
    if (raw & 1) == 0 {
        Dwc3Event::Endpoint {
            ep_num: ((raw >> 1) & 0x1F) as u8,
            evt_type: ((raw >> 6) & 0x0F) as u8,
            status: ((raw >> 12) & 0x0F) as u8,
            params: ((raw >> 16) & 0xFFFF) as u16,
        }
    } else if (raw & 0xFE) == 0 {
        Dwc3Event::Device {
            evt_type: ((raw >> 8) & 0x0F) as u8,
            info: ((raw >> 16) & 0x01FF) as u16,
        }
    } else {
        Dwc3Event::Other(raw)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbSetupPacket {
    pub bm_request_type: u8,
    pub b_request: u8,
    pub w_value: u16,
    pub w_index: u16,
    pub w_length: u16,
}

impl UsbSetupPacket {
    pub const fn from_bytes(b: &[u8; 8]) -> Self {
        Self {
            bm_request_type: b[0],
            b_request: b[1],
            w_value: u16::from_le_bytes([b[2], b[3]]),
            w_index: u16::from_le_bytes([b[4], b[5]]),
            w_length: u16::from_le_bytes([b[6], b[7]]),
        }
    }

    pub const fn is_dir_in(self) -> bool {
        (self.bm_request_type & 0x80) != 0
    }
}

/// Standard USB 2.0 Device Descriptor (CDC-ACM over Composite IAD `0xEF/0x02/0x01`, VID `0x18D1`, PID `0x4EE7`).
pub const USB_DEVICE_DESC: [u8; 18] = [
    18, 0x01, // bLength, bDescriptorType (Device)
    0x00, 0x02, // bcdUSB 2.00
    0xEF, 0x02, 0x01, // bDeviceClass (Misc), bDeviceSubClass (Common), bDeviceProtocol (IAD)
    64, // bMaxPacketSize0
    0xD1, 0x18, // idVendor = 0x18D1
    0xE7, 0x4E, // idProduct = 0x4EE7
    0x00, 0x01, // bcdDevice 1.00
    1, // iManufacturer
    2, // iProduct
    3, // iSerialNumber
    1, // bNumConfigurations
];

pub const USB_DEVICE_QUALIFIER_DESC: [u8; 10] = [
    10, 0x06, // bLength, Device Qualifier
    0x00, 0x02, // bcdUSB 2.00
    0xEF, 0x02, 0x01,
    64, 1, 0,
];

/// USB 2.0 CDC-ACM Configuration Descriptor (`75` bytes):
/// IAD (8) + IF0 CDC Comm (9) + Header (5) + CM (5) + ACM (4) + Union (5) + EP2 IN 0x82 (7)
/// + IF1 CDC Data (9) + EP1 IN 0x81 (7) + EP1 OUT 0x01 (7) + ZLP safety? Wait: total 66 or 75 bytes:
/// Let's sum carefully: 9 (Cfg) + 8 (IAD) + 9 (IF0) + 5 + 5 + 4 + 5 + 7 (EP82) + 9 (IF1) + 7 (EP81) + 7 (EP01) = 75!
pub const USB_CONFIG_DESC_TEMPLATE: [u8; 75] = [
    // Configuration Descriptor (9)
    9, 0x02, 75, 0x00, 2, 1, 0, 0x80, 250,
    // Interface Association Descriptor (8) - associates IF0 + IF1 as CDC-ACM
    8, 0x0B, 0, 2, 0x02, 0x02, 0x01, 0,
    // Interface 0: CDC Communication (9)
    9, 0x04, 0, 0, 1, 0x02, 0x02, 0x01, 0,
    // CDC Header Functional Descriptor (5)
    5, 0x24, 0x00, 0x10, 0x01,
    // CDC Call Management Functional Descriptor (5)
    5, 0x24, 0x01, 0x00, 1,
    // CDC ACM Functional Descriptor (4)
    4, 0x24, 0x02, 0x02,
    // CDC Union Functional Descriptor (5)
    5, 0x24, 0x06, 0, 1,
    // Endpoint 0x82: Interrupt IN 16 bytes (7)
    7, 0x05, 0x82, 0x03, 16, 0x00, 16,
    // Interface 1: CDC Data (9)
    9, 0x04, 1, 0, 2, 0x0A, 0x00, 0x00, 0,
    // Endpoint 0x81: Bulk IN 512 bytes (pathed dynamically if FS 64B) (7)
    7, 0x05, 0x81, 0x02, 0x00, 0x02, 0,
    // Endpoint 0x01: Bulk OUT 512 bytes (pathed dynamically if FS 64B) (7)
    7, 0x05, 0x01, 0x02, 0x00, 0x02, 0,
];

pub fn encode_usb_string_desc(s: &str, out: &mut [u8; 128]) -> usize {
    let mut len = 2usize;
    for b in s.bytes() {
        if len + 2 > out.len() {
            break;
        }
        out[len] = b;
        out[len + 1] = 0;
        len += 2;
    }
    out[0] = len as u8;
    out[1] = 0x03;
    len
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ep0Stage {
    Setup,
    DataIn,
    DataOut,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbHostCommand {
    Ping,
    Info,
    Diag,
    UfsStat,
    I2cStat,
    SubsysStat,
    WirelessStat,
    Perf,
    Kmsg,
    TouchDbg,
    SetBrightness(u8),
    VibratorPulseMs(u16),
    RebootBootloader,
    RebootNormal,
    Unknown,
}

pub fn parse_host_command(line: &str) -> UsbHostCommand {
    let trimmed = line.trim();
    if trimmed.eq_ignore_ascii_case("PING") {
        UsbHostCommand::Ping
    } else if trimmed.eq_ignore_ascii_case("INFO") {
        UsbHostCommand::Info
    } else if trimmed.eq_ignore_ascii_case("DIAG") {
        UsbHostCommand::Diag
    } else if trimmed.eq_ignore_ascii_case("UFS_STAT") {
        UsbHostCommand::UfsStat
    } else if trimmed.eq_ignore_ascii_case("I2C") {
        UsbHostCommand::I2cStat
    } else if trimmed.eq_ignore_ascii_case("SUBSYS") {
        UsbHostCommand::SubsysStat
    } else if trimmed.eq_ignore_ascii_case("WSTAT") {
        UsbHostCommand::WirelessStat
    } else if trimmed.eq_ignore_ascii_case("PERF") {
        UsbHostCommand::Perf
    } else if trimmed.eq_ignore_ascii_case("KMSG") {
        UsbHostCommand::Kmsg
    } else if trimmed.eq_ignore_ascii_case("TOUCH_DBG") {
        UsbHostCommand::TouchDbg
    } else if trimmed.eq_ignore_ascii_case("REBOOT_BOOTLOADER")
        || trimmed.eq_ignore_ascii_case("FASTBOOT")
    {
        UsbHostCommand::RebootBootloader
    } else if trimmed.eq_ignore_ascii_case("REBOOT") {
        UsbHostCommand::RebootNormal
    } else if let Some(rest) = trimmed.strip_prefix("BL ").or_else(|| trimmed.strip_prefix("bl ")) {
        if let Some(v) = parse_u16_ascii(rest.trim()) {
            UsbHostCommand::SetBrightness(v.min(100) as u8)
        } else {
            UsbHostCommand::Unknown
        }
    } else if let Some(rest) = trimmed.strip_prefix("VIB ").or_else(|| trimmed.strip_prefix("vib ")) {
        if let Some(v) = parse_u16_ascii(rest.trim()) {
            UsbHostCommand::VibratorPulseMs(v.clamp(10, 2000))
        } else {
            UsbHostCommand::Unknown
        }
    } else {
        UsbHostCommand::Unknown
    }
}

fn parse_u16_ascii(s: &str) -> Option<u16> {
    if s.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add((b - b'0') as u32);
        if acc > u16::MAX as u32 {
            return Some(u16::MAX);
        }
    }
    Some(acc as u16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbDwc3Report {
    pub initialized: bool,
    pub gsnpsid: u32,
    pub configured: bool,
    pub high_speed: bool,
    pub dtr_active: bool,
    pub irq_count: u32,
    pub event_count: u32,
    pub setup_count: u32,
    pub rx_bytes: u32,
    pub tx_bytes: u32,
    pub tx_dropped_bytes: u32,
    pub dsts_raw: u32,
    pub dctl_raw: u32,
    pub qcfg_raw: u32,
    pub hspy_raw: u32,
    pub last_error: &'static str,
}

impl UsbDwc3Report {
    pub const fn empty() -> Self {
        Self {
            initialized: false,
            gsnpsid: 0,
            configured: false,
            high_speed: false,
            dtr_active: false,
            irq_count: 0,
            event_count: 0,
            setup_count: 0,
            rx_bytes: 0,
            tx_bytes: 0,
            tx_dropped_bytes: 0,
            dsts_raw: 0,
            dctl_raw: 0,
            qcfg_raw: 0,
            hspy_raw: 0,
            last_error: "UNINIT",
        }
    }
}

static USB_IRQ_PENDING: AtomicBool = AtomicBool::new(false);
static USB_IRQ_TOTAL: AtomicU32 = AtomicU32::new(0);

#[cfg(not(test))]
fn usb_dwc3_spi_isr(_intid: u32) {
    USB_IRQ_PENDING.store(true, Ordering::Release);
    USB_IRQ_TOTAL.fetch_add(1, Ordering::Relaxed);
    // Mask DWC3 event interrupt line until main-loop worker drains GEVNTCOUNT
    let sz = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTSIZ0);
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTSIZ0, sz | (1 << 31));
}

#[cfg(not(test))]
struct UsbDwc3Runtime {
    report: UsbDwc3Report,
    // Single 16KB coherent DMA block partitioned cleanly into non-overlapping 64B-aligned regions:
    // +0x0000..+0x1000: GEVNT ring (4096 B)
    // +0x1000..+0x1100: TRBs (EP0_OUT @+0x1000, EP0_IN @+0x1040, EP1_OUT @+0x1080, EP1_IN @+0x10C0)
    // +0x1200..+0x1240: setup_pkt (8 B)
    // +0x1400..+0x1600: ep0_buf (512 B)
    // +0x1800..+0x1A00: bulk_out_buf (512 B)
    // +0x1C00..+0x1E00: bulk_in_buf (512 B)
    dma_pa: u64,
    dma_va: usize,
    gevnt_head: usize,
    ep0_stage: Ep0Stage,
    ep0_three_stage: bool,
    ep0_expect_in: bool,
    ep0_rsc_out: u8,
    ep0_rsc_in: u8,
    ep1_rsc_out: u8,
    ep1_rsc_in: u8,
    ep1_out_busy: bool,
    ep1_in_busy: bool,
    dev_addr: u8,
    config_val: u8,
    line_coding: [u8; 7],
    pending_brightness: Option<u8>,
    pending_reboot_bootloader: bool,
    pending_reboot_normal: bool,
    tx_ring: [u8; 4096],
    tx_head: usize,
    tx_tail: usize,
    rx_line: [u8; 256],
    rx_len: usize,
}

#[cfg(not(test))]
impl UsbDwc3Runtime {
    const fn new() -> Self {
        Self {
            report: UsbDwc3Report::empty(),
            dma_pa: 0,
            dma_va: 0,
            gevnt_head: 0,
            ep0_stage: Ep0Stage::Setup,
            ep0_three_stage: false,
            ep0_expect_in: false,
            ep0_rsc_out: 0,
            ep0_rsc_in: 0,
            ep1_rsc_out: 0,
            ep1_rsc_in: 0,
            ep1_out_busy: false,
            ep1_in_busy: false,
            dev_addr: 0,
            config_val: 0,
            // Default 115200 8N1
            line_coding: [0x00, 0xC2, 0x01, 0x00, 0x00, 0x00, 0x08],
            pending_brightness: None,
            pending_reboot_bootloader: false,
            pending_reboot_normal: false,
            tx_ring: [0; 4096],
            tx_head: 0,
            tx_tail: 0,
            rx_line: [0; 256],
            rx_len: 0,
        }
    }

    const fn trb_pa(&self, ep_slot: usize) -> u64 {
        self.dma_pa + 0x1000 + (ep_slot as u64) * 64
    }
    const fn trb_va(&self, ep_slot: usize) -> usize {
        self.dma_va + 0x1000 + ep_slot * 64
    }
    const fn setup_pa(&self) -> u64 {
        self.dma_pa + 0x1200
    }
    const fn setup_va(&self) -> usize {
        self.dma_va + 0x1200
    }
    const fn ep0_buf_pa(&self) -> u64 {
        self.dma_pa + 0x1400
    }
    const fn ep0_buf_va(&self) -> usize {
        self.dma_va + 0x1400
    }
    const fn bulk_out_pa(&self) -> u64 {
        self.dma_pa + 0x1800
    }
    const fn bulk_out_va(&self) -> usize {
        self.dma_va + 0x1800
    }
    const fn bulk_in_pa(&self) -> u64 {
        self.dma_pa + 0x1C00
    }
    const fn bulk_in_va(&self) -> usize {
        self.dma_va + 0x1C00
    }

    fn push_tx_bytes(&mut self, data: &[u8]) {
        for &b in data {
            let next = (self.tx_head + 1) % self.tx_ring.len();
            if next == self.tx_tail {
                self.tx_tail = (self.tx_tail + 1) % self.tx_ring.len();
                self.report.tx_dropped_bytes = self.report.tx_dropped_bytes.saturating_add(1);
            }
            self.tx_ring[self.tx_head] = b;
            self.tx_head = next;
        }
    }

    fn push_tx_str(&mut self, s: &str) {
        self.push_tx_bytes(s.as_bytes());
    }

    fn pop_tx_chunk(&mut self, out: &mut [u8], max_len: usize) -> usize {
        let mut n = 0usize;
        let cap = max_len.min(out.len());
        while n < cap && self.tx_tail != self.tx_head {
            out[n] = self.tx_ring[self.tx_tail];
            self.tx_tail = (self.tx_tail + 1) % self.tx_ring.len();
            n += 1;
        }
        n
    }

    fn dep_cmd(&self, ep: usize, cmd: u32, par0: u32, par1: u32, par2: u32) -> Result<u32, &'static str> {
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + dwc3_depcmdpar2(ep), par2);
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + dwc3_depcmdpar1(ep), par1);
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + dwc3_depcmdpar0(ep), par0);
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + dwc3_depcmd(ep), cmd | DWC3_DEPCMD_CMDACT);
        for _ in 0..DWC3_MAX_POLL_ITERS {
            let v = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + dwc3_depcmd(ep));
            if (v & DWC3_DEPCMD_CMDACT) == 0 {
                return Ok(v);
            }
            core::hint::spin_loop();
        }
        Err("DEPCMD_TIMEOUT")
    }

    fn start_trb(&self, ep: usize, ep_slot: usize, buf_pa: u64, len: u32, ctrl: u32) -> Result<u8, &'static str> {
        let trb_ptr = self.trb_va(ep_slot) as *mut Dwc3Trb;
        let trb_pa = self.trb_pa(ep_slot);
        // SAFETY: `trb_ptr` is 16-byte aligned inside coherent DMA page.
        unsafe {
            core::ptr::write_volatile(
                trb_ptr,
                Dwc3Trb {
                    bpl: buf_pa as u32,
                    bph: (buf_pa >> 32) as u32,
                    size: len & 0x00FF_FFFF,
                    ctrl: ctrl | TRB_HWO | TRB_LST | TRB_IOC,
                },
            );
        }
        let _ = clean_dcache_phys_range(trb_pa, 64);
        let cmd_ret = self.dep_cmd(
            ep,
            DWC3_DEPCMD_STARTTRANSFER,
            trb_pa as u32,
            (trb_pa >> 32) as u32,
            0,
        )?;
        Ok(((cmd_ret >> 16) & 0x7F) as u8)
    }

    fn arm_ep0_setup(&mut self) {
        self.ep0_stage = Ep0Stage::Setup;
        self.ep0_three_stage = false;
        self.ep0_expect_in = false;
        if let Ok(rsc) = self.start_trb(0, 0, self.setup_pa(), 8, TRBCTL_CONTROL_SETUP) {
            self.ep0_rsc_out = rsc;
        }
    }

    fn configure_ep0(&mut self, max_pkt: u32, modify: bool) -> Result<(), &'static str> {
        if !modify {
            self.dep_cmd(0, DWC3_DEPCMD_DEPSTARTCFG, 0, 0, 0)?;
        }
        let action = if modify { DWC3_DEPCFG_ACTION_MODIFY } else { DWC3_DEPCFG_ACTION_INIT };
        let par0 = (0 << 1) | ((max_pkt & 0x7FF) << 3) | action;
        let par1_out = DWC3_DEPCFG_XFER_COMPLETE_EN | DWC3_DEPCFG_XFER_NOT_READY_EN | (0 << 25);
        let par1_in = DWC3_DEPCFG_XFER_COMPLETE_EN | DWC3_DEPCFG_XFER_NOT_READY_EN | (1 << 25);

        self.dep_cmd(0, DWC3_DEPCMD_SETEPCONFIG, par0, par1_out, 0)?;
        self.dep_cmd(1, DWC3_DEPCMD_SETEPCONFIG, par0, par1_in, 0)?;
        if !modify {
            self.dep_cmd(0, DWC3_DEPCMD_SETTRANSFRESOURCE, 1, 0, 0)?;
            self.dep_cmd(1, DWC3_DEPCMD_SETTRANSFRESOURCE, 1, 0, 0)?;
            let dal = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DALEPENA);
            mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DALEPENA, dal | 0x3);
        }
        Ok(())
    }

    fn configure_bulk_eps(&mut self, high_speed: bool) {
        let max_pkt = if high_speed { 512u32 } else { 64u32 };
        // End any active transfers cleanly on EP 2/3 before reconfiguring
        if self.ep1_out_busy && self.ep1_rsc_out != 0 {
            let _ = self.dep_cmd(2, DWC3_DEPCMD_ENDTRANSFER | (self.ep1_rsc_out as u32) << 16, 0, 0, 0);
            self.ep1_out_busy = false;
        }
        if self.ep1_in_busy && self.ep1_rsc_in != 0 {
            let _ = self.dep_cmd(3, DWC3_DEPCMD_ENDTRANSFER | (self.ep1_rsc_in as u32) << 16, 0, 0, 0);
            self.ep1_in_busy = false;
        }
        // Re-initialize transfer resource allocation starting at physical EP 2
        let _ = self.dep_cmd(0, DWC3_DEPCMD_DEPSTARTCFG | (2 << 16), 0, 0, 0);
        // EP 2: USB EP 0x01 Bulk OUT (type = 2)
        let par0_out = (2 << 1) | (max_pkt << 3) | DWC3_DEPCFG_ACTION_INIT;
        let par1_out = DWC3_DEPCFG_XFER_COMPLETE_EN | (2 << 25);
        let _ = self.dep_cmd(2, DWC3_DEPCMD_SETEPCONFIG, par0_out, par1_out, 0);
        let _ = self.dep_cmd(2, DWC3_DEPCMD_SETTRANSFRESOURCE, 1, 0, 0);

        // EP 3: USB EP 0x81 Bulk IN (type = 2, FIFO 1)
        let par0_in = (2 << 1) | (max_pkt << 3) | (1 << 17) | DWC3_DEPCFG_ACTION_INIT;
        let par1_in = DWC3_DEPCFG_XFER_COMPLETE_EN | (3 << 25);
        let _ = self.dep_cmd(3, DWC3_DEPCMD_SETEPCONFIG, par0_in, par1_in, 0);
        let _ = self.dep_cmd(3, DWC3_DEPCMD_SETTRANSFRESOURCE, 1, 0, 0);

        // EP 5: USB EP 0x82 Interrupt IN (type = 3, max_pkt = 16, FIFO 2)
        let par0_int = (3 << 1) | (16 << 3) | (2 << 17) | DWC3_DEPCFG_ACTION_INIT;
        let par1_int = DWC3_DEPCFG_XFER_COMPLETE_EN | (4 << 16) | (5 << 25);
        let _ = self.dep_cmd(5, DWC3_DEPCMD_SETEPCONFIG, par0_int, par1_int, 0);
        let _ = self.dep_cmd(5, DWC3_DEPCMD_SETTRANSFRESOURCE, 1, 0, 0);

        let dal = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DALEPENA);
        mmio_write_u32_phys_checked(
            HANOIP_DWC3_BASE + DWC3_DALEPENA,
            dal | (1 << 2) | (1 << 3) | (1 << 5),
        );
        self.arm_bulk_out();
    }

    fn arm_bulk_out(&mut self) {
        if self.config_val == 0 || self.ep1_out_busy {
            return;
        }
        let max_pkt = if self.report.high_speed { 512 } else { 64 };
        if let Ok(rsc) = self.start_trb(2, 2, self.bulk_out_pa(), max_pkt, TRBCTL_NORMAL) {
            self.ep1_rsc_out = rsc;
            self.ep1_out_busy = true;
        }
    }

    fn kick_bulk_in(&mut self) {
        if self.config_val == 0 || self.ep1_in_busy || self.tx_tail == self.tx_head {
            return;
        }
        let max_pkt = if self.report.high_speed { 512 } else { 64 };
        let mut tmp = [0u8; 512];
        let n = self.pop_tx_chunk(&mut tmp, max_pkt);
        if n == 0 {
            return;
        }
        let dst = self.bulk_in_va() as *mut u8;
        // SAFETY: `n <= 512` inside coherent `bulk_in_va` slice.
        unsafe {
            core::ptr::copy_nonoverlapping(tmp.as_ptr(), dst, n);
        }
        let _ = clean_dcache_phys_range(self.bulk_in_pa(), 512);
        if let Ok(rsc) = self.start_trb(3, 3, self.bulk_in_pa(), n as u32, TRBCTL_NORMAL) {
            self.ep1_rsc_in = rsc;
            self.ep1_in_busy = true;
            self.report.tx_bytes = self.report.tx_bytes.saturating_add(n as u32);
        }
    }

    fn handle_setup_packet(&mut self) {
        let _ = flush_inv_dcache_phys_range(self.setup_pa(), 64);
        let mut raw = [0u8; 8];
        // SAFETY: `setup_va` holds the DMA-written 8-byte USB Setup packet.
        unsafe {
            core::ptr::copy_nonoverlapping(self.setup_va() as *const u8, raw.as_mut_ptr(), 8);
        }
        let req = UsbSetupPacket::from_bytes(&raw);
        self.report.setup_count = self.report.setup_count.saturating_add(1);

        if req.w_length == 0 {
            self.ep0_three_stage = false;
            self.ep0_expect_in = true;
            self.ep0_stage = Ep0Stage::Status;
            let req_type = req.bm_request_type & 0x60;
            if req_type == 0x00 {
                // Standard device/ep requests without Data stage
                match req.b_request {
                    0x05 => {
                        // SET_ADDRESS
                        let addr = (req.w_value & 0x7F) as u8;
                        self.dev_addr = addr;
                        let mut dcfg = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG);
                        dcfg = (dcfg & !DWC3_DCFG_DEVADDR_MASK) | ((addr as u32) << 3);
                        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG, dcfg);
                    }
                    0x09 => {
                        // SET_CONFIGURATION
                        let cfg = (req.w_value & 0xFF) as u8;
                        self.config_val = cfg;
                        self.report.configured = cfg != 0;
                        if cfg != 0 {
                            self.configure_bulk_eps(self.report.high_speed);
                            self.push_tx_str("INDOS USB-CDC ONLINE (hanoip SM7150)\r\n");
                        }
                    }
                    0x01 | 0x03 | 0x0B => {
                        // CLEAR_FEATURE / SET_FEATURE / SET_INTERFACE
                        if req.b_request == 0x01 && (req.bm_request_type & 0x1F) == 0x02 {
                            let idx = req.w_index;
                            let ep = (((idx & 0x0F) << 1) | if (idx & 0x80) != 0 { 1 } else { 0 }) as usize;
                            if ep < 6 {
                                let _ = self.dep_cmd(ep, DWC3_DEPCMD_CLEARSTALL, 0, 0, 0);
                            }
                        }
                    }
                    _ => {}
                }
            } else if req_type == 0x20 && req.b_request == 0x22 {
                // CDC SET_CONTROL_LINE_STATE (DTR = bit 0)
                let dtr = (req.w_value & 0x01) != 0;
                self.report.dtr_active = dtr;
                if dtr {
                    self.push_tx_str("INDOS> Connected. Commands: PING | INFO | DIAG | BL <10..100> | VIB <ms> | REBOOT_BOOTLOADER\r\n");
                }
            }
            return;
        }

        // Three-stage transfer (`w_length > 0`)
        self.ep0_three_stage = true;
        if req.is_dir_in() {
            let mut reply_buf = [0u8; 128];
            let mut reply_len = 0usize;
            let mut ok = true;
            if (req.bm_request_type & 0x60) == 0x00 && req.b_request == 0x06 {
                // GET_DESCRIPTOR
                let desc_type = (req.w_value >> 8) as u8;
                let desc_idx = (req.w_value & 0xFF) as u8;
                match desc_type {
                    0x01 => {
                        reply_buf[..18].copy_from_slice(&USB_DEVICE_DESC);
                        reply_len = 18;
                    }
                    0x02 => {
                        let mut cfg = USB_CONFIG_DESC_TEMPLATE;
                        if !self.report.high_speed {
                            // Full-Speed Bulk MPS = 64
                            cfg[65] = 64;
                            cfg[66] = 0;
                            cfg[72] = 64;
                            cfg[73] = 0;
                        }
                        reply_buf[..75].copy_from_slice(&cfg);
                        reply_len = 75;
                    }
                    0x06 => {
                        reply_buf[..10].copy_from_slice(&USB_DEVICE_QUALIFIER_DESC);
                        reply_len = 10;
                    }
                    0x03 => match desc_idx {
                        0 => {
                            reply_buf[..4].copy_from_slice(&[4, 0x03, 0x09, 0x04]);
                            reply_len = 4;
                        }
                        1 => reply_len = encode_usb_string_desc("Ind OS", &mut reply_buf),
                        2 => reply_len = encode_usb_string_desc("Moto G60 Telemetry Bridge", &mut reply_buf),
                        3 => reply_len = encode_usb_string_desc("ZD2225QGHM-INDOS", &mut reply_buf),
                        _ => ok = false,
                    },
                    _ => ok = false,
                }
            } else if (req.bm_request_type & 0x60) == 0x00 && req.b_request == 0x00 {
                // GET_STATUS (2 zero bytes)
                reply_buf[0] = 0;
                reply_buf[1] = 0;
                reply_len = 2;
            } else if (req.bm_request_type & 0x60) == 0x00 && req.b_request == 0x08 {
                reply_buf[0] = self.config_val;
                reply_len = 1;
            } else if (req.bm_request_type & 0x60) == 0x20 && req.b_request == 0x21 {
                // CDC GET_LINE_CODING
                reply_buf[..7].copy_from_slice(&self.line_coding);
                reply_len = 7;
            } else {
                ok = false;
            }

            if !ok {
                let _ = self.dep_cmd(0, DWC3_DEPCMD_SETSTALL, 0, 0, 0);
                self.arm_ep0_setup();
                return;
            }
            let xfer_len = reply_len.min(req.w_length as usize).min(EP_DMA_BUF_SIZE);
            // SAFETY: `ep0_buf_va` is valid coherent slice of 512 bytes.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    reply_buf.as_ptr(),
                    self.ep0_buf_va() as *mut u8,
                    xfer_len,
                );
            }
            let _ = clean_dcache_phys_range(self.ep0_buf_pa(), 512);
            self.ep0_stage = Ep0Stage::DataIn;
            self.ep0_expect_in = true;
            if let Ok(rsc) = self.start_trb(1, 1, self.ep0_buf_pa(), xfer_len as u32, TRBCTL_CONTROL_DATA) {
                self.ep0_rsc_in = rsc;
            }
        } else {
            // Host-to-Device Data OUT (e.g., CDC SET_LINE_CODING 7 bytes -> round up to MPS 64)
            self.ep0_stage = Ep0Stage::DataOut;
            self.ep0_expect_in = false;
            if let Ok(rsc) = self.start_trb(0, 0, self.ep0_buf_pa(), 64, TRBCTL_CONTROL_DATA) {
                self.ep0_rsc_out = rsc;
            }
        }
    }

    fn handle_ep0_event(&mut self, ep_num: u8, evt_type: u8, status: u8) {
        match evt_type {
            DEPEVT_XFERCOMPLETE => {
                match self.ep0_stage {
                    Ep0Stage::Setup => {
                        self.ep0_rsc_out = 0;
                        self.handle_setup_packet();
                    }
                    Ep0Stage::DataIn => {
                        self.ep0_rsc_in = 0;
                        self.ep0_stage = Ep0Stage::Status;
                        self.ep0_expect_in = false;
                    }
                    Ep0Stage::DataOut => {
                        self.ep0_rsc_out = 0;
                        let _ = flush_inv_dcache_phys_range(self.ep0_buf_pa(), 64);
                        // Capture CDC line coding cleanly
                        unsafe {
                            core::ptr::copy_nonoverlapping(
                                self.ep0_buf_va() as *const u8,
                                self.line_coding.as_mut_ptr(),
                                7,
                            );
                        }
                        self.ep0_stage = Ep0Stage::Status;
                        self.ep0_expect_in = true;
                    }
                    Ep0Stage::Status => {
                        if ep_num == 0 {
                            self.ep0_rsc_out = 0;
                        } else {
                            self.ep0_rsc_in = 0;
                        }
                        self.arm_ep0_setup();
                    }
                }
            }
            DEPEVT_XFERNOTREADY => {
                let phase = status & 0x3;
                if phase == DEPEVT_STATUS_CONTROL_STATUS && self.ep0_stage == Ep0Stage::Status {
                    let trb_ctl = if self.ep0_three_stage {
                        TRBCTL_CONTROL_STATUS3
                    } else {
                        TRBCTL_CONTROL_STATUS2
                    };
                    if let Ok(rsc) = self.start_trb(ep_num as usize, ep_num as usize, self.trb_pa(0), 0, trb_ctl) {
                        if ep_num == 0 {
                            self.ep0_rsc_out = rsc;
                        } else {
                            self.ep0_rsc_in = rsc;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn process_rx_command(&mut self, cmd_bytes: &[u8]) {
        if let Ok(s) = core::str::from_utf8(cmd_bytes) {
            match parse_host_command(s) {
                UsbHostCommand::Ping => {
                    self.push_tx_str("OK INDOS PONG\r\n");
                }
                UsbHostCommand::Info => {
                    let dp = crate::hal::platform::display_panel::display_panel_report();
                    let tp = crate::hal::platform::ilitek_tddi::get_report();
                    let probes = crate::hal::platform::hanoip_probes::hanoip_probes_report();
                    self.push_tx_str("INFO:");
                    self.push_tx_str(" USB=");
                    self.push_tx_str(if self.report.high_speed { "HS" } else { "FS" });
                    self.push_tx_str(" BL_PCT=");
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str(fmt_u32(dp.last_applied_pct as u32, &mut num_buf));
                    self.push_tx_str("%(");
                    self.push_tx_str(dp.backlight_hw_status.as_label());
                    self.push_tx_str(") WLED_EE=");
                    self.push_tx_str(fmt_u32(dp.wled_write_ee as u32, &mut num_buf));
                    self.push_tx_str(" TP=");
                    self.push_tx_str(if tp.ap_ready { "OK" } else { "NO" });
                    self.push_tx_str(" SPMI_APIDS=");
                    self.push_tx_str(fmt_u32(probes.spmi.mapped_apids as u32, &mut num_buf));
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::Diag => {
                    let probes = crate::hal::platform::hanoip_probes::hanoip_probes_report();
                    let dp = crate::hal::platform::display_panel::display_panel_report();
                    let pmic = crate::hal::platform::hanoip_pmic::report();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("DIAG: TSENS0=");
                    self.push_tx_str(fmt_i32_tenths(pmic.tsens0_deci_c.or(probes.tsens.tsens0.temp_deci_c), &mut num_buf));
                    self.push_tx_str("C TSENS1=");
                    self.push_tx_str(fmt_i32_tenths(pmic.tsens1_deci_c.or(probes.tsens.tsens1.temp_deci_c), &mut num_buf));
                    self.push_tx_str("C VBAT=");
                    if let Some(mv) = pmic.vbat_mv {
                        self.push_tx_str(fmt_u32(mv, &mut num_buf));
                        self.push_tx_str("mV(");
                        self.push_tx_str(fmt_u32(pmic.battery_soc_pct.unwrap_or(0) as u32, &mut num_buf));
                        self.push_tx_str("%)");
                    } else {
                        self.push_tx_str("EE_LOCKED");
                    }
                    self.push_tx_str(" VIB_EE=");
                    self.push_tx_str(fmt_u32(pmic.vib_ee_owner as u32, &mut num_buf));
                    self.push_tx_str("(");
                    self.push_tx_str(pmic.vib_last_status);
                    self.push_tx_str(") SHADOW=");
                    self.push_tx_str(if dp.shadow_fb_active { "ON" } else { "OFF" });
                    self.push_tx_str(" IRQS=");
                    self.push_tx_str(fmt_u32(crate::hal::platform::hanoip_resources::hardware_irqs_serviced_count(), &mut num_buf));
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::UfsStat => {
                    let ufs_rep = crate::hal::platform::ufs_hanoip::ufs_report();
                    let active = crate::fs::is_persistent_active();
                    let boots = crate::fs::persist::persisted_boot_count();
                    let restored = crate::fs::persist::persistent_restored_existing();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("UFS: HANDOFF=");
                    self.push_tx_str(ufs_rep.handoff_state.as_label());
                    self.push_tx_str(" MOUNT=");
                    self.push_tx_str(if active { "INDFS_RW" } else { "RAM_ONLY" });
                    self.push_tx_str(" RESTORED=");
                    self.push_tx_str(if restored { "YES" } else { "FRESH_OR_NO" });
                    self.push_tx_str(" BOOTS=");
                    self.push_tx_str(fmt_u32(boots as u32, &mut num_buf));
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::I2cStat => {
                    let i2c = crate::hal::platform::geni_i2c::report();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("I2C: TOT=");
                    self.push_tx_str(fmt_u32(i2c.total_devices_found as u32, &mut num_buf));
                    for (idx, b) in i2c.buses.iter().enumerate() {
                        self.push_tx_str(" B");
                        self.push_tx_str(fmt_u32(idx as u32, &mut num_buf));
                        self.push_tx_str("=");
                        self.push_tx_str(b.status_label);
                        self.push_tx_str("(p");
                        self.push_tx_str(fmt_u32(b.proto, &mut num_buf));
                        self.push_tx_str(",n=");
                        self.push_tx_str(fmt_u32(b.found_count as u32, &mut num_buf));
                        if b.found_count > 0 {
                            self.push_tx_str(":");
                            let show = (b.found_count as usize).min(4);
                            for j in 0..show {
                                if j > 0 {
                                    self.push_tx_str(",");
                                }
                                let a = b.found_addrs[j];
                                let hex = b"0123456789ABCDEF";
                                let s = [hex[(a >> 4) as usize], hex[(a & 0xF) as usize]];
                                self.push_tx_str(core::str::from_utf8(&s).unwrap_or("00"));
                            }
                        }
                        self.push_tx_str(")");
                    }
                    if let Some(cid) = i2c.aw882xx_chip_id {
                        self.push_tx_str(" AW882=");
                        self.push_tx_str(fmt_u32(cid as u32, &mut num_buf));
                    }
                    if let Some(fid) = i2c.fsa4480_dev_id {
                        self.push_tx_str(" FSA=");
                        self.push_tx_str(fmt_u32(fid as u32, &mut num_buf));
                    }
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::SubsysStat => {
                    let sdhci = crate::hal::platform::sdhci_hanoip::report();
                    let hw = crate::hal::platform::hanoip_subsystems_hw::report();
                    let (dms_ok, dms_rev, dms_len, uim_ok, sim_mask, svcs) =
                        crate::hal::platform::hanoip_wireless::modem_qmi_summary();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("SUBSYS: SD=");
                    self.push_tx_str(sdhci.status_label);
                    self.push_tx_str(" CAM=");
                    self.push_tx_str(hw.camera.status_label);
                    self.push_tx_str(" AUD=");
                    self.push_tx_str(hw.audio.status_label);
                    self.push_tx_str(" SENS=");
                    self.push_tx_str(hw.sensors.status_label);
                    self.push_tx_str(" FW(M=");
                    self.push_tx_str(fmt_u32(hw.fw.modem_mdt_bytes, &mut num_buf));
                    self.push_tx_str(",A=");
                    self.push_tx_str(fmt_u32(hw.fw.adsp_mdt_bytes, &mut num_buf));
                    self.push_tx_str(",C=");
                    self.push_tx_str(fmt_u32(hw.fw.cdsp_mdt_bytes, &mut num_buf));
                    self.push_tx_str(" PAS=");
                    self.push_tx_str(if hw.fw.adsp_pas_supported { "A1" } else { "A0" });
                    self.push_tx_str(if hw.fw.modem_pas_supported { "M1" } else { "M0" });
                    self.push_tx_str(") QMI(S=");
                    self.push_tx_str(fmt_u32(svcs as u32, &mut num_buf));
                    self.push_tx_str(",SIM=");
                    self.push_tx_str(if uim_ok { fmt_u32(sim_mask as u32, &mut num_buf) } else { "NA" });
                    if dms_ok && dms_len > 0 {
                        self.push_tx_str(",REV=");
                        let rev = core::str::from_utf8(&dms_rev[..(dms_len as usize).min(24)]).unwrap_or("");
                        self.push_tx_str(rev);
                    }
                    self.push_tx_str(")\r\n");
                }
                UsbHostCommand::WirelessStat => {
                    let ws = crate::hal::platform::hanoip_wireless::wireless_snapshot();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("WSTAT: WF=");
                    self.push_tx_str(ws.wifi_stage_label);
                    self.push_tx_str("(");
                    self.push_tx_str(ws.wifi_detail_label);
                    self.push_tx_str(") BT=");
                    self.push_tx_str(ws.bt_stage_label);
                    self.push_tx_str("(soc=");
                    self.push_tx_str(fmt_u32(ws.bt_edl_soc_id, &mut num_buf));
                    self.push_tx_str(") MDM=");
                    self.push_tx_str(ws.modem_boot_action_label);
                    self.push_tx_str(" MDM_RT=");
                    self.push_tx_str(ws.modem_runtime_label);
                    self.push_tx_str(" WLFW=");
                    self.push_tx_str(ws.wlfw_stage_label);
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::Perf => {
                    let c = &crate::hal::platform::ramoops::PROC_COUNTERS;
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("PERF: F=");
                    self.push_tx_str(fmt_u32(c.frame_count.load(core::sync::atomic::Ordering::Relaxed) as u32, &mut num_buf));
                    self.push_tx_str(" FULL=");
                    self.push_tx_str(fmt_u32(c.full_frames.load(core::sync::atomic::Ordering::Relaxed) as u32, &mut num_buf));
                    self.push_tx_str(" REG=");
                    self.push_tx_str(fmt_u32(c.region_frames.load(core::sync::atomic::Ordering::Relaxed) as u32, &mut num_buf));
                    self.push_tx_str(" US=");
                    self.push_tx_str(fmt_u32(c.last_frame_us.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str("/");
                    self.push_tx_str(fmt_u32(c.max_frame_us.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str(" DIRTY=");
                    self.push_tx_str(fmt_u32(c.last_dirty_pct.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str("% AVG=");
                    self.push_tx_str(fmt_u32(c.avg_dirty_pct(), &mut num_buf));
                    self.push_tx_str("% VSYNC=");
                    self.push_tx_str(if c.vsync_locked.load(core::sync::atomic::Ordering::Relaxed) { "ON(" } else { "WAIT(" });
                    self.push_tx_str(fmt_u32(c.vsync_wait_us.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str("us,to=");
                    self.push_tx_str(fmt_u32(c.vsync_timeouts.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str(") DB=");
                    self.push_tx_str(if c.double_buffered.load(core::sync::atomic::Ordering::Relaxed) { "1" } else { "0" });
                    self.push_tx_str(" TP_HZ=");
                    self.push_tx_str(fmt_u32(c.touch_rate_hz.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str(" EDGE_DROP=");
                    self.push_tx_str(fmt_u32(c.touch_edge_dropped.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str(" BL_US=");
                    self.push_tx_str(fmt_u32(c.last_bl_write_us.load(core::sync::atomic::Ordering::Relaxed), &mut num_buf));
                    self.push_tx_str(" HW_FLAG=");
                    self.push_tx_str(if crate::hal::platform::hanoip::hanoip_hw_enabled() { "1" } else { "0" });
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::Kmsg => {
                    let rs = crate::hal::platform::ramoops::status();
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("KMSG: BOOT=");
                    self.push_tx_str(fmt_u32(rs.boot_seq, &mut num_buf));
                    self.push_tx_str(" PREV=");
                    self.push_tx_str(fmt_u32(rs.prev_boot_seq, &mut num_buf));
                    self.push_tx_str(" PREV_PANIC=");
                    self.push_tx_str(if rs.prev_panic { "1" } else { "0" });
                    self.push_tx_str("\r\n");
                    let mut buf = [0u8; 768];
                    let (_, n) = crate::hal::platform::ramoops::copy_last_kmsg(&mut buf);
                    if let Ok(s) = core::str::from_utf8(&buf[..n]) {
                        self.push_tx_str(s);
                        self.push_tx_str("\r\n");
                    }
                }
                UsbHostCommand::TouchDbg => {
                    let cur = crate::hal::platform::ramoops::PROC_COUNTERS
                        .touch_debug_overlay
                        .load(core::sync::atomic::Ordering::Relaxed);
                    let next = !cur;
                    crate::hal::platform::ramoops::PROC_COUNTERS
                        .touch_debug_overlay
                        .store(next, core::sync::atomic::Ordering::Relaxed);
                    self.push_tx_str(if next { "OK TOUCH_DBG=ON\r\n" } else { "OK TOUCH_DBG=OFF\r\n" });
                }
                UsbHostCommand::SetBrightness(pct) => {
                    let st = crate::hal::platform::display_panel::apply_display_brightness(pct);
                    self.pending_brightness = Some(pct);
                    let mut num_buf = [0u8; 16];
                    self.push_tx_str("OK BL=");
                    self.push_tx_str(fmt_u32(pct as u32, &mut num_buf));
                    self.push_tx_str("% STATUS=");
                    self.push_tx_str(st.as_label());
                    self.push_tx_str("\r\n");
                }
                UsbHostCommand::VibratorPulseMs(ms) => {
                    let mono_ms = crate::time::snapshot_now().monotonic_ms;
                    let mut num_buf = [0u8; 16];
                    match crate::hal::platform::hanoip_pmic::trigger_vibrator_pulse(ms, mono_ms) {
                        Ok(lbl) => {
                            self.push_tx_str("OK VIB_MS=");
                            self.push_tx_str(fmt_u32(ms as u32, &mut num_buf));
                            self.push_tx_str(" ");
                            self.push_tx_str(lbl);
                            self.push_tx_str("\r\n");
                        }
                        Err(err) => {
                            self.push_tx_str("ERR VIB_MS=");
                            self.push_tx_str(fmt_u32(ms as u32, &mut num_buf));
                            self.push_tx_str(" REASON=");
                            self.push_tx_str(err);
                            self.push_tx_str("\r\n");
                        }
                    }
                }
                UsbHostCommand::RebootBootloader => {
                    self.push_tx_str("OK REBOOT_BOOTLOADER\r\n");
                    self.pending_reboot_bootloader = true;
                }
                UsbHostCommand::RebootNormal => {
                    self.push_tx_str("OK REBOOT\r\n");
                    self.pending_reboot_normal = true;
                }
                UsbHostCommand::Unknown => {
                    self.push_tx_str("ERR UNKNOWN_CMD\r\n");
                }
            }
        }
    }
}

#[cfg(not(test))]
static USB_DWC3_STATE: crate::sync::Spinlock<UsbDwc3Runtime> =
    crate::sync::Spinlock::new(UsbDwc3Runtime::new());

#[cfg(not(test))]
fn fmt_u32<'a>(mut v: u32, buf: &'a mut [u8; 16]) -> &'a str {
    if v == 0 {
        buf[15] = b'0';
        return core::str::from_utf8(&buf[15..]).unwrap_or("0");
    }
    let mut i = 16;
    while v > 0 && i > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("0")
}

#[cfg(not(test))]
fn fmt_i32_tenths<'a>(v: Option<i32>, buf: &'a mut [u8; 16]) -> &'a str {
    let Some(val) = v else {
        return "NA";
    };
    let mut n_buf = [0u8; 16];
    let whole = fmt_u32((val / 10).unsigned_abs(), &mut n_buf);
    let mut len = 0usize;
    if val < 0 {
        buf[len] = b'-';
        len += 1;
    }
    for &b in whole.as_bytes() {
        if len < 14 {
            buf[len] = b;
            len += 1;
        }
    }
    buf[len] = b'.';
    buf[len + 1] = b'0' + (val.unsigned_abs() % 10) as u8;
    core::str::from_utf8(&buf[..len + 2]).unwrap_or("0.0")
}

#[cfg(not(test))]
fn cntpct_delay_us(us: u64) {
    #[cfg(target_arch = "aarch64")]
    {
        let freq: u64;
        let start: u64;
        // SAFETY: Read-only CNTFREQ/CNTPCT EL0 query.
        unsafe {
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
        }
        if freq >= 1_000_000 {
            let ticks = ((freq / 1_000_000).max(1)).saturating_mul(us);
            let mut spins = 0usize;
            while spins < 2_000_000 {
                let now: u64;
                // SAFETY: Read-only CNTPCT query.
                unsafe { core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack)) };
                if now.wrapping_sub(start) >= ticks {
                    return;
                }
                spins += 1;
                core::hint::spin_loop();
            }
        }
    }
    for _ in 0..(us as usize).saturating_mul(250).min(500_000) {
        core::hint::spin_loop();
    }
}

#[cfg(not(test))]
fn short_delay_spins(spins: usize) {
    for _ in 0..spins {
        core::hint::spin_loop();
    }
}

/// Initialize Qualcomm SM7150 QUSB2 PHY + Synopsys DWC3 Controller in USB 2.0 HS CDC-ACM mode.
#[cfg(not(test))]
pub fn init() -> UsbDwc3Report {
    if !is_gcc_full_mapped() || !is_usb_phy_mapped() || !crate::hal::platform::hanoip_probes::probe_aperture_map_status().usb_dwc3_mapped {
        let mut st = USB_DWC3_STATE.lock();
        st.report.last_error = "MMIO_UNMAPPED";
        return st.report;
    }

    // 1. Enable GCC USB clocks and USB30_PRIM GDSC
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_CFG_NOC_USB3_PRIM_AXI_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_AGGRE_USB3_PRIM_AXI_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB_PHY_CFG_AHB2PHY_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB3_PRIM_CLKREF_CBCR);
    if gcc_gdsc_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_GDSCR).is_err() {
        let mut st = USB_DWC3_STATE.lock();
        st.report.last_error = "USB30_GDSC_FAIL";
        record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Error, 1);
        return st.report;
    }

    // Capture ABL fastboot PHY/QSCRATCH/GUSB2PHYCFG settings before pulsing BCR reset.
    let abl_refgen = mmio_read_u32_phys_checked(HANOIP_REFGEN_NORTH_BG_PHYS);
    let abl_gusb2 = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB2PHYCFG0);
    let abl_hs_phy = if is_qscratch_mapped() {
        mmio_read_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_HS_PHY_CTRL)
    } else {
        0
    };

    // Pulse BCR resets cleanly for QUSB2 PHY & USB30 controller
    mmio_write_u32_phys_checked(HANOIP_GCC_FULL_BASE + GCC_QUSB2PHY_PRIM_BCR, 1);
    mmio_write_u32_phys_checked(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_BCR, 1);
    cntpct_delay_us(150);
    mmio_write_u32_phys_checked(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_BCR, 0);
    mmio_write_u32_phys_checked(HANOIP_GCC_FULL_BASE + GCC_QUSB2PHY_PRIM_BCR, 0);
    cntpct_delay_us(150);

    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_MASTER_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_SLEEP_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB30_PRIM_MOCK_UTMI_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB3_PRIM_PHY_AUX_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB3_PRIM_PHY_COM_AUX_CBCR);
    let _ = gcc_cbcr_enable_phys(HANOIP_GCC_FULL_BASE + GCC_USB3_PRIM_PHY_PIPE_CBCR);

    // Ensure REFGEN_NORTH bandgap stays enabled for QUSB2 PLL (`0x088E_7014`)
    mmio_write_u32_phys_checked(HANOIP_REFGEN_NORTH_BG_PHYS, abl_refgen | 0x01);
    cntpct_delay_us(100);

    // 2. Run DT `qusb-phy-init-seq` on `0x088E_2000` before DWC3 core reset
    for &(val, reg_off) in QUSB2_HANOIP_INIT_SEQ {
        mmio_write_u32_phys_checked(HANOIP_QUSB2_PHY_BASE + reg_off, val);
    }
    if is_tcsr_hsusb_mapped() {
        let efuse = mmio_read_u32_phys_checked(HANOIP_TCSR_QUSB_EFUSE_PHYS);
        let trim = (efuse >> 25) & 0x7;
        if trim != 0 {
            let cur_t2 = mmio_read_u32_phys_checked(HANOIP_QUSB2_PHY_BASE + 0x1A0);
            mmio_write_u32_phys_checked(HANOIP_QUSB2_PHY_BASE + 0x1A0, (cur_t2 & !0x70) | (trim << 4));
        }
    }
    cntpct_delay_us(500);
    record_device_state(DeviceId::Qusb2Phy, DeviceLifecycle::Operational, 0x088E_2000);

    // 2B. Configure Qualcomm QSCRATCH wrapper (`0x0A6F_8800`) for HS-only UTMI clock + VBUS valid override
    // (`dwc3-msm.c` glitchless PIPE->UTMI switch: keep PIPE_UTMI_CLK_DIS set across mux change).
    let (mut qcfg_raw, mut hspy_raw) = (0u32, 0u32);
    if is_qscratch_mapped() {
        let gcfg = mmio_read_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_GENERAL_CFG);
        mmio_write_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_GENERAL_CFG, gcfg | QSCRATCH_PIPE_UTMI_CLK_DIS);
        cntpct_delay_us(100);
        let gcfg_mux = gcfg | QSCRATCH_PIPE_UTMI_CLK_DIS | QSCRATCH_PIPE_UTMI_CLK_SEL | QSCRATCH_PIPE3_PHYSTATUS_SW;
        mmio_write_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_GENERAL_CFG, gcfg_mux);
        cntpct_delay_us(100);
        mmio_write_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_GENERAL_CFG, gcfg_mux & !QSCRATCH_PIPE_UTMI_CLK_DIS);
        cntpct_delay_us(100);

        let cur_hs = mmio_read_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_HS_PHY_CTRL);
        let merged_hs = ((cur_hs | abl_hs_phy) & !QSCRATCH_HS_PHY_COMMONONN)
            | QSCRATCH_HS_PHY_UTMI_OTG_VBUS_VALID
            | QSCRATCH_HS_PHY_SW_SESSVLD_SEL;
        mmio_write_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_HS_PHY_CTRL, merged_hs);
        cntpct_delay_us(150);
        qcfg_raw = mmio_read_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_GENERAL_CFG);
        hspy_raw = mmio_read_u32_phys_checked(HANOIP_QSCRATCH_BASE + QSCRATCH_HS_PHY_CTRL);
    }

    // 3. Allocate 16KB coherent DMA block for GEVNT + TRBs + EP buffers
    let Ok((dma_pa, _)) = alloc_coherent_dma(16_384, 16_384) else {
        let mut st = USB_DWC3_STATE.lock();
        st.report.qcfg_raw = qcfg_raw;
        st.report.hspy_raw = hspy_raw;
        st.report.last_error = "DMA_ALLOC_FAIL";
        record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Error, 2);
        return st.report;
    };
    let dma_va = crate::mm::PHYS_DIRECT_MAP + (dma_pa as usize);

    // 4. Verify GSNPSID (`0x5533_xxxx`) and soft-reset DWC3 core via `DCTL.CSFTRST`
    let gsnpsid = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GSNPSID);
    if (gsnpsid >> 16) != 0x5533 && (gsnpsid >> 16) != 0x3331 {
        let mut st = USB_DWC3_STATE.lock();
        st.report.gsnpsid = gsnpsid;
        st.report.qcfg_raw = qcfg_raw;
        st.report.hspy_raw = hspy_raw;
        st.report.last_error = "INVALID_GSNPSID";
        record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Error, gsnpsid);
        return st.report;
    }

    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL, DWC3_DCTL_CSFTRST);
    let mut reset_ok = false;
    for _ in 0..500 {
        if (mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL) & DWC3_DCTL_CSFTRST) == 0 {
            reset_ok = true;
            break;
        }
        cntpct_delay_us(100);
    }
    if !reset_ok {
        let mut st = USB_DWC3_STATE.lock();
        st.report.gsnpsid = gsnpsid;
        st.report.qcfg_raw = qcfg_raw;
        st.report.hspy_raw = hspy_raw;
        st.report.last_error = "CSFTRST_TIMEOUT";
        record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Error, 3);
        return st.report;
    }
    cntpct_delay_us(500);

    // 5. Configure UTMI+ USB 2.0 PHY, disable SS pipe suspend, & set GCTL Device + DisableClkGating (DT quirk)
    let mut phy_cfg = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB2PHYCFG0);
    phy_cfg |= DWC3_GUSB2PHYCFG_PHYSOFTRST;
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB2PHYCFG0, phy_cfg);
    cntpct_delay_us(200);
    phy_cfg &= !(DWC3_GUSB2PHYCFG_PHYSOFTRST
        | DWC3_GUSB2PHYCFG_SUSPHY
        | DWC3_GUSB2PHYCFG_ENBLSLPM
        | DWC3_GUSB2PHYCFG_ULPI_UTMI
        | DWC3_GUSB2PHYCFG_PHYIF_16BIT
        | DWC3_GUSB2PHYCFG_USBTRDTIM_MASK);
    if (abl_gusb2 & DWC3_GUSB2PHYCFG_PHYIF_16BIT) != 0 {
        phy_cfg |= DWC3_GUSB2PHYCFG_PHYIF_16BIT | (5 << DWC3_GUSB2PHYCFG_USBTRDTIM_SHIFT);
    } else {
        phy_cfg |= 9 << DWC3_GUSB2PHYCFG_USBTRDTIM_SHIFT;
    }
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB2PHYCFG0, phy_cfg);
    cntpct_delay_us(200);

    let pipe_ctl = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB3PIPECTL0);
    mmio_write_u32_phys_checked(
        HANOIP_DWC3_BASE + DWC3_GUSB3PIPECTL0,
        pipe_ctl & !(DWC3_GUSB3PIPECTL_SUSPENDENABLE | DWC3_GUSB3PIPECTL_PHYSOFTRST),
    );

    let mut gctl = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GCTL);
    gctl &= !(DWC3_GCTL_PRTCAP_MASK | DWC3_GCTL_SCALEDOWN_MASK);
    gctl |= DWC3_GCTL_PRTCAP_DEVICE | DWC3_GCTL_U2RSTECN | DWC3_GCTL_DSBLCLKGTNG;
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GCTL, gctl);

    let _ = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GHWPARAMS0);
    let _ = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GHWPARAMS1);
    let _ = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GSBUSCFG0);
    let _ = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GUSB3PIPECTL0);

    // 6. Initialize Event Buffer (4096 B), DCFG (USB 2.0 HS), EP0, DEVTEN, and RUN_STOP
    let pending_cnt = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0) & 0xFFFC;
    if pending_cnt != 0 {
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0, pending_cnt);
    }
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTADRLO0, dma_pa as u32);
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTADRHI0, (dma_pa >> 32) as u32);
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTSIZ0, GEVNT_BUF_SIZE as u32);
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0, 0);

    let mut dcfg = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG);
    dcfg &= !(DWC3_DCFG_SPEED_MASK | DWC3_DCFG_DEVADDR_MASK | DWC3_DCFG_LPM_CAP | (0x1F << DWC3_DCFG_NUMP_SHIFT));
    dcfg |= DWC3_DCFG_HIGHSPEED | (4 << DWC3_DCFG_NUMP_SHIFT);
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG, dcfg);

    let mut st = USB_DWC3_STATE.lock();
    st.dma_pa = dma_pa;
    st.dma_va = dma_va;
    st.gevnt_head = 0;
    st.report.gsnpsid = gsnpsid;

    if let Err(e) = st.configure_ep0(64, false) {
        st.report.last_error = e;
        record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Error, 4);
        return st.report;
    }
    st.arm_ep0_setup();

    mmio_write_u32_phys_checked(
        HANOIP_DWC3_BASE + DWC3_DEVTEN,
        DWC3_DEVTEN_DISCONN | DWC3_DEVTEN_USBRST | DWC3_DEVTEN_CONNDONE | DWC3_DEVTEN_ERRATIC,
    );
    let mut dctl = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL);
    dctl = (dctl & !DWC3_DCTL_HIRD_THRES_MASK) | (0x10 << 24) | DWC3_DCTL_RUN_STOP;
    mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL, dctl);

    let irq_ok = crate::drivers::gicv3::register_spi_handler(
        crate::drivers::gicv3::spi_to_intid(HANOIP_DWC3_SPI_INDEX),
        true,
        usb_dwc3_spi_isr,
    )
    .is_ok();
    let _ = irq_ok;

    st.report.qcfg_raw = qcfg_raw;
    st.report.hspy_raw = hspy_raw;
    st.report.dctl_raw = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL);
    st.report.dsts_raw = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DSTS);
    st.report.initialized = true;
    st.report.last_error = "NONE";
    record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Operational, gsnpsid);
    st.report
}

/// Queue a log line non-blockingly for USB CDC-ACM Bulk IN (`0x81`).
/// When USB is not yet configured or disconnected, buffers safely into `logger`'s deferred ring without blocking.
#[cfg(not(test))]
pub fn log_line(msg: &str) {
    if let Some(mut st) = USB_DWC3_STATE.try_lock() {
        if st.report.initialized && st.report.configured {
            st.push_tx_str(msg);
            st.push_tx_str("\r\n");
            return;
        }
    }
    crate::logger::push_usb_deferred(msg.as_bytes());
    crate::logger::push_usb_deferred(b"\r\n");
}

/// Drain DWC3 event ring, service EP0/Bulk IN+OUT endpoints, and execute pending host commands.
#[cfg(not(test))]
pub fn poll() -> UsbDwc3Report {
    let mut st = USB_DWC3_STATE.lock();
    if !st.report.initialized {
        return st.report;
    }
    st.report.irq_count = USB_IRQ_TOTAL.load(Ordering::Relaxed);
    st.report.dsts_raw = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DSTS);
    st.report.dctl_raw = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCTL);
    USB_IRQ_PENDING.store(false, Ordering::Release);

    let cnt = (mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0) & 0xFFFC) as usize;
    if cnt > 0 {
        let _ = flush_inv_dcache_phys_range(st.dma_pa, GEVNT_BUF_SIZE);
        let words = (cnt / 4).min(GEVNT_BUF_SIZE / 4);
        for _ in 0..words {
            // SAFETY: `st.dma_va + gevnt_head` is inside the 4KB GEVNT ring.
            let raw = unsafe {
                core::ptr::read_volatile((st.dma_va + st.gevnt_head) as *const u32)
            };
            st.gevnt_head = (st.gevnt_head + 4) % GEVNT_BUF_SIZE;
            st.report.event_count = st.report.event_count.saturating_add(1);

            match decode_dwc3_event(raw) {
                Dwc3Event::Device { evt_type, .. } => match evt_type {
                    DEVT_RESET => {
                        st.report.configured = false;
                        st.report.dtr_active = false;
                        st.config_val = 0;
                        st.dev_addr = 0;
                        st.ep1_out_busy = false;
                        st.ep1_in_busy = false;
                        let mut dcfg = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG);
                        dcfg &= !DWC3_DCFG_DEVADDR_MASK;
                        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DCFG, dcfg);
                        if st.ep0_stage != Ep0Stage::Setup {
                            st.arm_ep0_setup();
                        }
                    }
                    DEVT_CONNECT_DONE => {
                        let dsts = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_DSTS);
                        let speed = dsts & 0x7;
                        st.report.high_speed = speed == 0;
                        let max_pkt0 = if speed == 1 || speed == 3 { 64 } else { 64 };
                        let _ = st.configure_ep0(max_pkt0, true);
                    }
                    DEVT_DISCONNECT => {
                        st.report.configured = false;
                        st.report.dtr_active = false;
                        st.config_val = 0;
                        st.ep1_out_busy = false;
                        st.ep1_in_busy = false;
                    }
                    _ => {}
                },
                Dwc3Event::Endpoint { ep_num, evt_type, status, .. } => {
                    if ep_num <= 1 {
                        st.handle_ep0_event(ep_num, evt_type, status);
                    } else if ep_num == 2 && evt_type == DEPEVT_XFERCOMPLETE {
                        st.ep1_out_busy = false;
                        let _ = flush_inv_dcache_phys_range(st.bulk_out_pa(), 512);
                        // SAFETY: TRB0 size[23:0] contains remaining unreceived bytes!
                        let trb_rem = unsafe {
                            core::ptr::read_volatile(st.trb_va(2) as *const Dwc3Trb).size & 0x00FF_FFFF
                        } as usize;
                        let max_pkt: usize = if st.report.high_speed { 512 } else { 64 };
                        let rx_n = max_pkt.saturating_sub(trb_rem);
                        st.report.rx_bytes = st.report.rx_bytes.saturating_add(rx_n as u32);
                        for i in 0..rx_n {
                            // SAFETY: `i < rx_n <= 512` inside `bulk_out_va`.
                            let b = unsafe { core::ptr::read_volatile((st.bulk_out_va() + i) as *const u8) };
                            if b == b'\n' || b == b'\r' {
                                if st.rx_len > 0 {
                                    let mut cmd_copy = [0u8; 256];
                                    let clen = st.rx_len;
                                    cmd_copy[..clen].copy_from_slice(&st.rx_line[..clen]);
                                    st.rx_len = 0;
                                    st.process_rx_command(&cmd_copy[..clen]);
                                }
                            } else if st.rx_len < st.rx_line.len() {
                                let idx = st.rx_len;
                                st.rx_line[idx] = b;
                                st.rx_len += 1;
                            }
                        }
                        st.arm_bulk_out();
                    } else if ep_num == 3 && evt_type == DEPEVT_XFERCOMPLETE {
                        st.ep1_in_busy = false;
                    }
                }
                Dwc3Event::Other(_) => {}
            }
        }
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0, (words * 4) as u32);
    }

    if st.report.configured && !st.ep1_in_busy {
        let mut deferred = [0u8; 512];
        let n = crate::logger::drain_usb_deferred(&mut deferred);
        if n > 0 {
            st.push_tx_bytes(&deferred[..n]);
        }
    }

    st.kick_bulk_in();

    // Unmask DWC3 GEVNTSIZ.INTMASK cleanly once drained
    let sz = mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTSIZ0);
    if (sz & (1 << 31)) != 0 {
        mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTSIZ0, sz & !(1 << 31));
    }

    let has_reboot = st.pending_reboot_bootloader || st.pending_reboot_normal;
    let out_rep = st.report;
    drop(st);

    if has_reboot {
        // Wait up to ~80 ms for Bulk IN ACK ("OK REBOOT...") to flush to host before main loop flushes IndFS & resets SoC
        for _ in 0..40 {
            short_delay_spins(40_000);
            let cnt_flush = (mmio_read_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0) & 0xFFFC) as usize;
            if cnt_flush > 0 {
                mmio_write_u32_phys_checked(HANOIP_DWC3_BASE + DWC3_GEVNTCOUNT0, cnt_flush as u32);
                break;
            }
        }
    }

    out_rep
}

/// Consume any brightness percentage command sent from the USB host so UI & IndFS persist it.
#[cfg(not(test))]
pub fn take_pending_brightness() -> Option<u8> {
    USB_DWC3_STATE.lock().pending_brightness.take()
}

/// Consume pending host reboot request (`Some(true)` = bootloader/fastboot, `Some(false)` = normal).
#[cfg(not(test))]
pub fn take_pending_reboot() -> Option<bool> {
    let mut st = USB_DWC3_STATE.lock();
    if st.pending_reboot_bootloader {
        st.pending_reboot_bootloader = false;
        Some(true)
    } else if st.pending_reboot_normal {
        st.pending_reboot_normal = false;
        Some(false)
    } else {
        None
    }
}

#[cfg(not(test))]
pub fn mark_deferred(reason: &'static str) -> UsbDwc3Report {
    let mut st = USB_DWC3_STATE.lock();
    st.report.initialized = false;
    st.report.configured = false;
    st.report.last_error = reason;
    record_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Unavailable, 0);
    st.report
}

#[cfg(not(test))]
pub fn report() -> UsbDwc3Report {
    USB_DWC3_STATE.lock().report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwc3_event_decoder_distinguishes_ep_and_dev_events() {
        // Endpoint event: one_bit=0, ep=3, evt=XferComplete(1), status=4, params=0x1234
        let raw_ep = (0x1234u32 << 16) | (4 << 12) | (1 << 6) | (3 << 1);
        assert_eq!(
            decode_dwc3_event(raw_ep),
            Dwc3Event::Endpoint {
                ep_num: 3,
                evt_type: DEPEVT_XFERCOMPLETE,
                status: 4,
                params: 0x1234,
            }
        );

        // Device event: one_bit=1, devt=0, type=ConnectDone(2), info=0x04
        let raw_dev = (0x04u32 << 16) | (2 << 8) | 1;
        assert_eq!(
            decode_dwc3_event(raw_dev),
            Dwc3Event::Device {
                evt_type: DEVT_CONNECT_DONE,
                info: 0x04,
            }
        );
    }

    #[test]
    fn usb_cdc_descriptors_and_host_commands_are_well_formed() {
        let total = u16::from_le_bytes([USB_CONFIG_DESC_TEMPLATE[2], USB_CONFIG_DESC_TEMPLATE[3]]);
        assert_eq!(total as usize, USB_CONFIG_DESC_TEMPLATE.len());

        let mut str_buf = [0u8; 128];
        let slen = encode_usb_string_desc("Ind OS", &mut str_buf);
        assert_eq!(slen, 14);
        assert_eq!(str_buf[0], 14);
        assert_eq!(str_buf[1], 0x03);
        assert_eq!(str_buf[2], b'I');
        assert_eq!(str_buf[3], 0);

        assert_eq!(parse_host_command("PING\r\n"), UsbHostCommand::Ping);
        assert_eq!(parse_host_command("INFO"), UsbHostCommand::Info);
        assert_eq!(parse_host_command("UFS_STAT"), UsbHostCommand::UfsStat);
        assert_eq!(parse_host_command("I2C"), UsbHostCommand::I2cStat);
        assert_eq!(parse_host_command("SUBSYS"), UsbHostCommand::SubsysStat);
        assert_eq!(parse_host_command("WSTAT"), UsbHostCommand::WirelessStat);
        assert_eq!(parse_host_command("BL 75"), UsbHostCommand::SetBrightness(75));
        assert_eq!(parse_host_command("BL 200"), UsbHostCommand::SetBrightness(100));
        assert_eq!(parse_host_command("VIB 120"), UsbHostCommand::VibratorPulseMs(120));
        assert_eq!(parse_host_command("REBOOT_BOOTLOADER"), UsbHostCommand::RebootBootloader);
        assert_eq!(parse_host_command("BOGUS"), UsbHostCommand::Unknown);

        let r_empty = UsbDwc3Report::empty();
        assert_eq!(r_empty.tx_dropped_bytes, 0);
        let raw_rst = (DEVT_RESET as u32) << 8 | 1;
        let raw_disc = (DEVT_DISCONNECT as u32) << 8 | 1;
        assert_eq!(decode_dwc3_event(raw_rst), Dwc3Event::Device { evt_type: DEVT_RESET, info: 0 });
        assert_eq!(decode_dwc3_event(raw_disc), Dwc3Event::Device { evt_type: DEVT_DISCONNECT, info: 0 });
    }
}

//! Common Hardware Integration & Resource Coordination Layer for Moto G60 (`hanoip`, SM7150).
//!
//! Centralizes shared platform infrastructure required before subsystem bring-up:
//! - Unified device lifecycle registry (`Discovered -> Initializing -> Operational | Error | Unavailable`)
//! - Conflict-free SM7150 TLMM GPIO ownership table protecting working boot touch/key pins
//! - Reference-counted GCC / DISP_CC clock branches and GDSCs with bounded polling
//! - Real `FRAME_ALLOCATOR`-backed coherent DMA buffer pool + AArch64 `dc cvac` / `dc civac` maintenance
//! - Page-by-page idempotent MMIO mapping for MDSS, DSI0, DISP_CC, SPMI `chnls`, USB PHYs, QUP0, IMEM, SDHCI
//!
//! No fabricated hardware states: drivers must explicitly confirm physical hardware responses
//! before transitioning a `DeviceId` to `DeviceLifecycle::Operational`.

#![allow(dead_code)]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::hal::traits::{HalError, PowerState};
use crate::sync::Spinlock;

#[cfg(not(test))]
use crate::mm::{MmioMapError, PAGE_SIZE, PAGE_SIZE_16K, PHYS_DIRECT_MAP, PageTableManager16K, PhysFrame};

/// Canonical SM7150 MMIO regions managed by the common hardware integration layer.
pub const HANOIP_GCC_FULL_BASE: usize = 0x0010_0000;
pub const HANOIP_GCC_FULL_SIZE: usize = 0x000A_0000;
pub const HANOIP_TCSR_HSUSB_BASE: usize = 0x0078_0000;
pub const HANOIP_TCSR_HSUSB_SIZE: usize = 0x4000;
pub const HANOIP_QUP0_BASE: usize = 0x0088_0000;
pub const HANOIP_QUP0_SIZE: usize = 0x0002_0000;
pub const HANOIP_TLMM_WEST_BASE: usize = 0x0350_0000;
pub const HANOIP_TLMM_NORTH_BASE: usize = 0x0390_0000;
pub const HANOIP_TLMM_SOUTH_BASE: usize = 0x03D0_0000;
pub const HANOIP_TLMM_SOUTH_SIZE: usize = 0x0008_0000;
pub const HANOIP_SDHCI2_BASE: usize = 0x0880_4000;
pub const HANOIP_SDHCI2_SIZE: usize = 0x4000;
pub const HANOIP_QUSB2_PHY_MAP_BASE: usize = 0x088E_0000;
pub const HANOIP_QUSB2_PHY_MAP_SIZE: usize = 0x0001_0000;
pub const HANOIP_QSCRATCH_MAP_BASE: usize = 0x0A6F_8000;
pub const HANOIP_QSCRATCH_MAP_SIZE: usize = 0x4000;
pub const HANOIP_QSCRATCH_BASE: usize = 0x0A6F_8800;
pub const HANOIP_CAM_CCI_MAP_BASE: usize = 0x0AC4_8000;
pub const HANOIP_CAM_CCI_MAP_SIZE: usize = 0x4000;
pub const HANOIP_CAM_CCI0_BASE: usize = 0x0AC4_A000;
pub const HANOIP_CAM_CCI1_BASE: usize = 0x0AC4_B000;
pub const HANOIP_CAM_CC_BASE: usize = 0x0AD0_0000;
pub const HANOIP_CAM_CC_SIZE: usize = 0x0001_0000;
pub const HANOIP_MDSS_MDP_BASE: usize = 0x0AE0_0000;
pub const HANOIP_MDSS_MDP_SIZE: usize = 0x0008_8000;
pub const HANOIP_MDSS_DSI0_BASE: usize = 0x0AE9_4000;
pub const HANOIP_MDSS_DSI0_SIZE: usize = 0x4000;
pub const HANOIP_MDSS_VBIF_BASE: usize = 0x0AEB_0000;
pub const HANOIP_MDSS_VBIF_SIZE: usize = 0x4000;
pub const HANOIP_DISP_CC_BASE: usize = 0x0AF0_0000;
pub const HANOIP_DISP_CC_SIZE: usize = 0x0002_0000;
pub const HANOIP_SPMI_CNFG_FULL_BASE: usize = 0x0C40_8000;
pub const HANOIP_SPMI_CNFG_FULL_SIZE: usize = 0x0002_8000;
pub const HANOIP_SPMI_CHNLS_BASE: usize = 0x0C60_0000;
pub const HANOIP_SPMI_CHNLS_SIZE: usize = 0x0200_0000;
pub const HANOIP_IMEM_MAP_BASE: usize = 0x146A_8000;
pub const HANOIP_IMEM_MAP_SIZE: usize = 0x4000;
pub const HANOIP_IMEM_RESTART_REASON_PHYS: usize = 0x146A_A65C;
pub const HANOIP_PSHOLD_BASE: usize = 0x0C26_4000;
pub const HANOIP_PSHOLD_SIZE: usize = 0x4000;
pub const QCOM_RESTART_REASON_BOOTLOADER: u32 = 0x7766_5500;
pub const QCOM_RESTART_REASON_RECOVERY: u32 = 0x7766_5502;

/// Bounded hardware register polling ceiling (`Rule N-02` / zero unbounded loops).
pub const GCC_MAX_POLL_ITERS: usize = 10_000;
const GCC_CBCR_CLK_ENABLE_BIT: u32 = 1 << 0;
const GCC_CBCR_CLK_OFF_BIT: u32 = 1 << 31;
const GCC_GDSCR_SW_COLLAPSE_BIT: u32 = 1 << 0;
const GCC_GDSCR_PWR_ON_BIT: u32 = 1 << 31;

/// Maximum coherent DMA allocations tracked simultaneously.
pub const MAX_DMA_ALLOCS: usize = 64;
/// Maximum SM7150 TLMM GPIOs tracked by ownership coordinator.
pub const MAX_TLMM_PINS: usize = 160;
/// Maximum managed clocks tracked by refcount.
pub const MAX_MANAGED_CLOCKS: usize = 32;
/// Maximum managed power domains (GDSCs) tracked by refcount.
pub const MAX_MANAGED_DOMAINS: usize = 8;
/// Total `DeviceId` entries.
pub const MAX_MANAGED_DEVICES: usize = 24;

// Common MMIO aperture mapping state flags (read-lock-free atomics).
static MMIO_GCC_FULL_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_QUP0_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_TCSR_HSUSB_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_USB_PHY_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_SDHCI2_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_MDSS_FULL_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_DSI0_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_DISP_CC_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_SPMI_CHNLS_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_IMEM_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_TLMM_SOUTH_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_CAM_CC_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_CAM_CCI_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_QSCRATCH_MAPPED: AtomicBool = AtomicBool::new(false);
static MMIO_PSHOLD_MAPPED: AtomicBool = AtomicBool::new(false);

pub fn is_gcc_full_mapped() -> bool {
    MMIO_GCC_FULL_MAPPED.load(Ordering::Acquire)
}
pub fn is_qup0_mapped() -> bool {
    MMIO_QUP0_MAPPED.load(Ordering::Acquire)
}
pub fn is_tcsr_hsusb_mapped() -> bool {
    MMIO_TCSR_HSUSB_MAPPED.load(Ordering::Acquire)
}
pub fn is_usb_phy_mapped() -> bool {
    MMIO_USB_PHY_MAPPED.load(Ordering::Acquire)
}
pub fn is_sdhci2_mapped() -> bool {
    MMIO_SDHCI2_MAPPED.load(Ordering::Acquire)
}
pub fn is_mdss_full_mapped() -> bool {
    MMIO_MDSS_FULL_MAPPED.load(Ordering::Acquire)
}
pub fn is_dsi0_mapped() -> bool {
    MMIO_DSI0_MAPPED.load(Ordering::Acquire)
}
pub fn is_disp_cc_mapped() -> bool {
    MMIO_DISP_CC_MAPPED.load(Ordering::Acquire)
}
pub fn is_spmi_chnls_mapped() -> bool {
    MMIO_SPMI_CHNLS_MAPPED.load(Ordering::Acquire)
}
pub fn is_imem_mapped() -> bool {
    MMIO_IMEM_MAPPED.load(Ordering::Acquire)
}
pub fn is_tlmm_south_mapped() -> bool {
    MMIO_TLMM_SOUTH_MAPPED.load(Ordering::Acquire)
}
pub fn is_cam_cc_mapped() -> bool {
    MMIO_CAM_CC_MAPPED.load(Ordering::Acquire)
}
pub fn is_cam_cci_mapped() -> bool {
    MMIO_CAM_CCI_MAPPED.load(Ordering::Acquire)
}
pub fn is_qscratch_mapped() -> bool {
    MMIO_QSCRATCH_MAPPED.load(Ordering::Acquire)
}
pub fn is_pshold_mapped() -> bool {
    MMIO_PSHOLD_MAPPED.load(Ordering::Acquire)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HanoipMmioMapReport {
    pub newly_mapped_pages: usize,
    pub already_mapped_pages: usize,
    pub spmi_chnls_mapped: bool,
    pub disp_cc_mapped: bool,
    pub mdss_full_mapped: bool,
    pub dsi0_mapped: bool,
    pub usb_phy_mapped: bool,
    pub imem_mapped: bool,
    pub qup0_mapped: bool,
    pub sdhci2_mapped: bool,
    pub cam_cc_mapped: bool,
    pub cam_cci_mapped: bool,
}

/// Logical hardware devices on `hanoip`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceId {
    GicV3 = 0,
    ArchTimer = 1,
    Tlmm = 2,
    Rpmh = 3,
    Spmi = 4,
    Mdss = 5,
    Dsi0 = 6,
    Backlight = 7,
    TouchIli7807s = 8,
    Ufshci = 9,
    UsbDwc3 = 10,
    Qusb2Phy = 11,
    PmicPower = 12,
    PmicVibrator = 13,
    Tsens = 14,
    Wcn3990Bt = 15,
    Wcn3990Wifi = 16,
    GeniI2c = 17,
    ModemQmi = 18,
    AudioLpass = 19,
    CameraCci = 20,
    Sensors = 21,
    SdHci = 22,
    PowerKeys = 23,
}

impl DeviceId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GicV3 => "gicv3",
            Self::ArchTimer => "arch-timer",
            Self::Tlmm => "tlmm-pinctrl",
            Self::Rpmh => "rpmh-rsc",
            Self::Spmi => "spmi-arb-v5",
            Self::Mdss => "mdss-mdp",
            Self::Dsi0 => "mdss-dsi0",
            Self::Backlight => "backlight",
            Self::TouchIli7807s => "touch-ili7807s",
            Self::Ufshci => "ufshci-2.1",
            Self::UsbDwc3 => "usb-dwc3",
            Self::Qusb2Phy => "qusb2-ssphy",
            Self::PmicPower => "pm6150-power",
            Self::PmicVibrator => "pm6150-vib",
            Self::Tsens => "tsens",
            Self::Wcn3990Bt => "wcn3990-bt",
            Self::Wcn3990Wifi => "wcn3990-wifi",
            Self::GeniI2c => "geni-i2c",
            Self::ModemQmi => "modem-qmi",
            Self::AudioLpass => "audio-lpass",
            Self::CameraCci => "camera-cci",
            Self::Sensors => "sensors-i2c",
            Self::SdHci => "sdhci2",
            Self::PowerKeys => "hw-keys",
        }
    }

    pub const fn dependency(self) -> Option<DeviceId> {
        match self {
            Self::Dsi0 => Some(Self::Mdss),
            Self::Backlight => Some(Self::Dsi0),
            Self::TouchIli7807s => Some(Self::Tlmm),
            Self::UsbDwc3 => Some(Self::Qusb2Phy),
            Self::PmicPower => Some(Self::Spmi),
            Self::PmicVibrator => Some(Self::Spmi),
            Self::Wcn3990Wifi => Some(Self::Rpmh),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceLifecycle {
    Discovered = 0,
    Initializing = 1,
    Operational = 2,
    Unavailable = 3,
    Error = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceEntry {
    pub state: DeviceLifecycle,
    pub detail_code: u32,
}

impl DeviceEntry {
    pub const fn new() -> Self {
        Self {
            state: DeviceLifecycle::Discovered,
            detail_code: 0,
        }
    }
}

/// Subsystem owners for SM7150 TLMM GPIO pins.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpioOwner {
    Unowned = 0,
    Touchscreen = 1,
    PhysicalKeys = 2,
    DisplayPanel = 3,
    WirelessBt = 4,
    WirelessWifi = 5,
    SdCard = 6,
    Nfc = 7,
    Sensors = 8,
    Audio = 9,
    Modem = 10,
    Usb = 11,
    GeniI2c = 12,
    Camera = 13,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpioSlot {
    pub owner: GpioOwner,
    pub claimed: bool,
    pub function: u8,
}

impl GpioSlot {
    pub const fn unowned() -> Self {
        Self {
            owner: GpioOwner::Unowned,
            claimed: false,
            function: 0,
        }
    }
}

/// Verified SM7150 TLMM tile apertures (`pinctrl@3400000`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlmmTile {
    West = 0,
    North = 1,
    South = 2,
}

impl TlmmTile {
    pub const fn base_phys(self) -> usize {
        match self {
            Self::West => HANOIP_TLMM_WEST_BASE,
            Self::North => HANOIP_TLMM_NORTH_BASE,
            Self::South => HANOIP_TLMM_SOUTH_BASE,
        }
    }
}

/// Physical clock branches exposed through `HanoipClockReset`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockId {
    Wrap0MAhb = 0,
    Wrap0SAhb = 1,
    Wrap0Se0 = 2,
    Wrap0Se1 = 3,
    Wrap0Se2 = 4,
    Wrap0Se3Uart = 5,
    Wrap0Se4 = 6,
    Wrap1MAhb = 7,
    Wrap1SAhb = 8,
    Wrap1Se0Spi = 9,
    Usb30PrimMaster = 10,
    Usb30PrimSleep = 11,
    Usb30PrimMockUtmi = 12,
    Usb3PhyAux = 13,
    Usb3PhyPipe = 14,
    Sdhc2Apps = 15,
    Wrap0Core = 16,
    Wrap0Core2x = 17,
    Wrap1Core = 18,
    Wrap1Core2x = 19,
    Wrap1Se1 = 20,
    Wrap1Se2 = 21,
    Wrap1Se3 = 22,
    Sdhc2Ahb = 23,
}

impl ClockId {
    pub const fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Wrap0MAhb),
            1 => Some(Self::Wrap0SAhb),
            2 => Some(Self::Wrap0Se0),
            3 => Some(Self::Wrap0Se1),
            4 => Some(Self::Wrap0Se2),
            5 => Some(Self::Wrap0Se3Uart),
            6 => Some(Self::Wrap0Se4),
            7 => Some(Self::Wrap1MAhb),
            8 => Some(Self::Wrap1SAhb),
            9 => Some(Self::Wrap1Se0Spi),
            10 => Some(Self::Usb30PrimMaster),
            11 => Some(Self::Usb30PrimSleep),
            12 => Some(Self::Usb30PrimMockUtmi),
            13 => Some(Self::Usb3PhyAux),
            14 => Some(Self::Usb3PhyPipe),
            15 => Some(Self::Sdhc2Apps),
            16 => Some(Self::Wrap0Core),
            17 => Some(Self::Wrap0Core2x),
            18 => Some(Self::Wrap1Core),
            19 => Some(Self::Wrap1Core2x),
            20 => Some(Self::Wrap1Se1),
            21 => Some(Self::Wrap1Se2),
            22 => Some(Self::Wrap1Se3),
            23 => Some(Self::Sdhc2Ahb),
            _ => None,
        }
    }

    pub const fn spec(self) -> ClockSpec {
        const GCC: usize = HANOIP_GCC_FULL_BASE;
        const VOTE1: usize = GCC + 0x5200C;
        match self {
            // Verified SM7150 GCC QUPv3 Wrap0/Wrap1, SDCC2 & USB30 offsets (gcc-sm7150.c / hanoip.dts)
            Self::Wrap0MAhb => ClockSpec { cbcr_phys: GCC + 0x17004, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 6, rate_hz: 100_000_000, always_on: true },
            Self::Wrap0SAhb => ClockSpec { cbcr_phys: GCC + 0x17008, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 7, rate_hz: 100_000_000, always_on: true },
            Self::Wrap0Core => ClockSpec { cbcr_phys: GCC + 0x1700C, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 8, rate_hz: 100_000_000, always_on: true },
            Self::Wrap0Core2x => ClockSpec { cbcr_phys: GCC + 0x17014, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 9, rate_hz: 200_000_000, always_on: true },
            Self::Wrap0Se0 => ClockSpec { cbcr_phys: GCC + 0x17030, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 10, rate_hz: 19_200_000, always_on: false },
            Self::Wrap0Se1 => ClockSpec { cbcr_phys: GCC + 0x17160, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 11, rate_hz: 19_200_000, always_on: false },
            Self::Wrap0Se2 => ClockSpec { cbcr_phys: GCC + 0x17290, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 12, rate_hz: 19_200_000, always_on: false },
            Self::Wrap0Se3Uart => ClockSpec { cbcr_phys: GCC + 0x173C0, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 13, rate_hz: 19_200_000, always_on: false },
            Self::Wrap0Se4 => ClockSpec { cbcr_phys: GCC + 0x174F0, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 14, rate_hz: 19_200_000, always_on: false },
            Self::Wrap1Core2x => ClockSpec { cbcr_phys: GCC + 0x18004, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 18, rate_hz: 200_000_000, always_on: true },
            Self::Wrap1Core => ClockSpec { cbcr_phys: GCC + 0x18008, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 19, rate_hz: 100_000_000, always_on: true },
            Self::Wrap1MAhb => ClockSpec { cbcr_phys: GCC + 0x1800C, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 20, rate_hz: 100_000_000, always_on: true },
            Self::Wrap1SAhb => ClockSpec { cbcr_phys: GCC + 0x18010, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 21, rate_hz: 100_000_000, always_on: true },
            Self::Wrap1Se0Spi => ClockSpec { cbcr_phys: GCC + 0x18014, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 22, rate_hz: 50_000_000, always_on: true },
            Self::Wrap1Se1 => ClockSpec { cbcr_phys: GCC + 0x18144, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 23, rate_hz: 19_200_000, always_on: false },
            Self::Wrap1Se2 => ClockSpec { cbcr_phys: GCC + 0x18274, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 24, rate_hz: 19_200_000, always_on: false },
            Self::Wrap1Se3 => ClockSpec { cbcr_phys: GCC + 0x183A4, bcr_phys: 0, vote_reg_phys: VOTE1, vote_bit: 1 << 25, rate_hz: 19_200_000, always_on: false },
            Self::Usb30PrimMaster => ClockSpec { cbcr_phys: GCC + 0xF010, bcr_phys: GCC + 0xF000, vote_reg_phys: 0, vote_bit: 0, rate_hz: 200_000_000, always_on: false },
            Self::Usb30PrimSleep => ClockSpec { cbcr_phys: GCC + 0xF014, bcr_phys: 0, vote_reg_phys: 0, vote_bit: 0, rate_hz: 32_768, always_on: false },
            Self::Usb30PrimMockUtmi => ClockSpec { cbcr_phys: GCC + 0xF018, bcr_phys: 0, vote_reg_phys: 0, vote_bit: 0, rate_hz: 19_200_000, always_on: false },
            Self::Usb3PhyAux => ClockSpec { cbcr_phys: GCC + 0x50008, bcr_phys: GCC + 0x50000, vote_reg_phys: 0, vote_bit: 0, rate_hz: 19_200_000, always_on: false },
            Self::Usb3PhyPipe => ClockSpec { cbcr_phys: GCC + 0x50014, bcr_phys: 0, vote_reg_phys: 0, vote_bit: 0, rate_hz: 125_000_000, always_on: false },
            Self::Sdhc2Apps => ClockSpec { cbcr_phys: GCC + 0x14004, bcr_phys: GCC + 0x14000, vote_reg_phys: 0, vote_bit: 0, rate_hz: 400_000, always_on: false },
            Self::Sdhc2Ahb => ClockSpec { cbcr_phys: GCC + 0x14008, bcr_phys: 0, vote_reg_phys: 0, vote_bit: 0, rate_hz: 100_000_000, always_on: false },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ClockSpec {
    pub cbcr_phys: usize,
    pub bcr_phys: usize,
    pub vote_reg_phys: usize,
    pub vote_bit: u32,
    pub rate_hz: u64,
    pub always_on: bool,
}

/// Physical power domains (GDSCs) exposed through `HanoipPower`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerDomainId {
    Usb30Prim = 0,
    UfsPhy = 1,
    Mdss = 2,
}

impl PowerDomainId {
    pub const fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Usb30Prim),
            1 => Some(Self::UfsPhy),
            2 => Some(Self::Mdss),
            _ => None,
        }
    }

    pub const fn gdscr_phys(self) -> usize {
        match self {
            Self::Usb30Prim => HANOIP_GCC_FULL_BASE + 0xF004,
            Self::UfsPhy => HANOIP_GCC_FULL_BASE + 0x77004,
            Self::Mdss => HANOIP_DISP_CC_BASE + 0x3000,
        }
    }

    pub fn is_mapped(self) -> bool {
        match self {
            Self::Usb30Prim => true, // Inside GCC static 0x0010_0000..0x0016_0000
            Self::UfsPhy => is_gcc_full_mapped(),
            Self::Mdss => is_disp_cc_mapped(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaAllocEntry {
    pub paddr: u64,
    pub pages_16k: usize,
    pub size_bytes: usize,
    pub in_use: bool,
}

impl DmaAllocEntry {
    pub const fn empty() -> Self {
        Self {
            paddr: 0,
            pages_16k: 0,
            size_bytes: 0,
            in_use: false,
        }
    }
}

pub struct HanoipResourceState {
    pub devices: [DeviceEntry; MAX_MANAGED_DEVICES],
    pub gpios: [GpioSlot; MAX_TLMM_PINS],
    pub clk_refs: [u16; MAX_MANAGED_CLOCKS],
    pub domain_refs: [u16; MAX_MANAGED_DOMAINS],
    pub dma_pool: [DmaAllocEntry; MAX_DMA_ALLOCS],
    pub dma_alloc_count: u32,
    pub dma_free_count: u32,
    #[cfg(test)]
    test_dma_next_paddr: u64,
}

impl HanoipResourceState {
    pub const fn new() -> Self {
        let mut gpios = [GpioSlot::unowned(); MAX_TLMM_PINS];
        // Pre-claim working boot hardware pins so subsequent bring-up cannot clobber them:
        // Touch (`ILI7807S`): RST=8, INT=9, SE6 SPI MISO=59, MOSI=60, CLK=61, CS0=62
        gpios[8] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 0 };
        gpios[9] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 0 };
        gpios[59] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 1 };
        gpios[60] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 1 };
        gpios[61] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 1 };
        gpios[62] = GpioSlot { owner: GpioOwner::Touchscreen, claimed: true, function: 1 };
        // Physical hardware keys: K58 (Assistant), K88 (Vol-), K89 (Vol+)
        gpios[58] = GpioSlot { owner: GpioOwner::PhysicalKeys, claimed: true, function: 0 };
        gpios[88] = GpioSlot { owner: GpioOwner::PhysicalKeys, claimed: true, function: 0 };
        gpios[89] = GpioSlot { owner: GpioOwner::PhysicalKeys, claimed: true, function: 0 };

        Self {
            devices: [DeviceEntry::new(); MAX_MANAGED_DEVICES],
            gpios,
            clk_refs: [0; MAX_MANAGED_CLOCKS],
            domain_refs: [0; MAX_MANAGED_DOMAINS],
            dma_pool: [DmaAllocEntry::empty(); MAX_DMA_ALLOCS],
            dma_alloc_count: 0,
            dma_free_count: 0,
            #[cfg(test)]
            test_dma_next_paddr: 0x8200_0000,
        }
    }

    pub fn set_device_state(
        &mut self,
        id: DeviceId,
        state: DeviceLifecycle,
        detail_code: u32,
    ) {
        let idx = id as usize;
        if idx < MAX_MANAGED_DEVICES {
            self.devices[idx] = DeviceEntry { state, detail_code };
        }
    }

    pub fn get_device_entry(&self, id: DeviceId) -> DeviceEntry {
        self.devices[id as usize]
    }

    pub fn claim_gpio(
        &mut self,
        pin: usize,
        owner: GpioOwner,
        function: u8,
        allow_idempotent: bool,
    ) -> Result<(), HalError> {
        if pin >= MAX_TLMM_PINS || owner == GpioOwner::Unowned {
            return Err(HalError::InvalidOffset);
        }
        let slot = &mut self.gpios[pin];
        if slot.claimed {
            if allow_idempotent && slot.owner == owner {
                slot.function = function;
                return Ok(());
            }
            return Err(HalError::PermissionDenied);
        }
        *slot = GpioSlot {
            owner,
            claimed: true,
            function,
        };
        Ok(())
    }

    pub fn release_gpio(&mut self, pin: usize, owner: GpioOwner) -> Result<(), HalError> {
        if pin >= MAX_TLMM_PINS {
            return Err(HalError::InvalidOffset);
        }
        let slot = &mut self.gpios[pin];
        if !slot.claimed {
            return Ok(());
        }
        if slot.owner != owner {
            return Err(HalError::PermissionDenied);
        }
        *slot = GpioSlot::unowned();
        Ok(())
    }
}

pub static HANOIP_RESOURCES: Spinlock<HanoipResourceState> =
    Spinlock::new(HanoipResourceState::new());

static TOTAL_HARDWARE_IRQS_SERVICED: AtomicU32 = AtomicU32::new(0);

pub fn record_device_state(id: DeviceId, state: DeviceLifecycle, detail_code: u32) {
    HANOIP_RESOURCES.lock().set_device_state(id, state, detail_code);
}

pub fn get_device_entry(id: DeviceId) -> DeviceEntry {
    HANOIP_RESOURCES.lock().get_device_entry(id)
}

pub fn claim_gpio(pin: usize, owner: GpioOwner, function: u8) -> Result<(), HalError> {
    HANOIP_RESOURCES.lock().claim_gpio(pin, owner, function, true)
}

pub fn claim_gpio_exclusive(pin: usize, owner: GpioOwner, function: u8) -> Result<(), HalError> {
    HANOIP_RESOURCES.lock().claim_gpio(pin, owner, function, false)
}

pub fn release_gpio(pin: usize, owner: GpioOwner) -> Result<(), HalError> {
    HANOIP_RESOURCES.lock().release_gpio(pin, owner)
}

pub fn record_hardware_irq_serviced() {
    TOTAL_HARDWARE_IRQS_SERVICED.fetch_add(1, Ordering::Relaxed);
}

pub fn hardware_irqs_serviced_count() -> u32 {
    TOTAL_HARDWARE_IRQS_SERVICED.load(Ordering::Relaxed)
}

#[cfg(not(test))]
#[inline]
pub fn mmio_read_u32_phys_checked(phys_addr: usize) -> u32 {
    let va = PHYS_DIRECT_MAP.wrapping_add(phys_addr);
    // SAFETY: Caller only passes mapped TTBR1 DEVICE_MMIO physical addresses inside SM7150 apertures.
    unsafe { core::ptr::read_volatile(va as *const u32) }
}

#[cfg(not(test))]
#[inline]
pub fn mmio_write_u32_phys_checked(phys_addr: usize, val: u32) {
    let va = PHYS_DIRECT_MAP.wrapping_add(phys_addr);
    // SAFETY: Caller only passes mapped TTBR1 DEVICE_MMIO physical addresses inside SM7150 apertures.
    unsafe { core::ptr::write_volatile(va as *mut u32, val) }
}

/// Enable a voted GCC CBCR branch clock (`GCC_APCS_CLOCK_BRANCH_ENA_VOTE*`), polling `CLK_OFF == 0`.
#[cfg(not(test))]
pub fn gcc_voted_cbcr_enable_phys(
    vote_reg_phys: usize,
    vote_bit: u32,
    halt_cbcr_phys: usize,
) -> Result<(), HalError> {
    if vote_reg_phys == 0 || vote_bit == 0 || halt_cbcr_phys == 0 {
        return Err(HalError::InvalidOffset);
    }
    let cur = mmio_read_u32_phys_checked(vote_reg_phys);
    mmio_write_u32_phys_checked(vote_reg_phys, cur | vote_bit);
    for _ in 0..GCC_MAX_POLL_ITERS {
        let v = mmio_read_u32_phys_checked(halt_cbcr_phys);
        if v != 0xFFFF_FFFF && (v & GCC_CBCR_CLK_OFF_BIT) == 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err(HalError::ClockDisabled)
}

/// Enable a GCC/DISP_CC CBCR branch clock and wait for `CLK_OFF == 0` within `GCC_MAX_POLL_ITERS`.
#[cfg(not(test))]
pub fn gcc_cbcr_enable_phys(cbcr_phys: usize) -> Result<(), HalError> {
    if cbcr_phys == 0 {
        return Err(HalError::InvalidOffset);
    }
    let cur = mmio_read_u32_phys_checked(cbcr_phys);
    if (cur & GCC_CBCR_CLK_ENABLE_BIT) == 0 {
        mmio_write_u32_phys_checked(cbcr_phys, cur | GCC_CBCR_CLK_ENABLE_BIT);
    }
    for _ in 0..GCC_MAX_POLL_ITERS {
        let v = mmio_read_u32_phys_checked(cbcr_phys);
        if (v & GCC_CBCR_CLK_ENABLE_BIT) != 0 && (v & GCC_CBCR_CLK_OFF_BIT) == 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err(HalError::ClockDisabled)
}

/// Disable a non-always-on GCC/DISP_CC CBCR branch clock.
#[cfg(not(test))]
pub fn gcc_cbcr_disable_phys(cbcr_phys: usize) -> Result<(), HalError> {
    if cbcr_phys == 0 {
        return Err(HalError::InvalidOffset);
    }
    let cur = mmio_read_u32_phys_checked(cbcr_phys);
    mmio_write_u32_phys_checked(cbcr_phys, cur & !GCC_CBCR_CLK_ENABLE_BIT);
    Ok(())
}

/// Power on a Qualcomm GDSC by clearing `SW_COLLAPSE` and polling `PWR_ON == 1`.
#[cfg(not(test))]
pub fn gcc_gdsc_enable_phys(gdscr_phys: usize) -> Result<(), HalError> {
    if gdscr_phys == 0 {
        return Err(HalError::InvalidOffset);
    }
    let cur = mmio_read_u32_phys_checked(gdscr_phys);
    if (cur & GCC_GDSCR_PWR_ON_BIT) != 0 && (cur & GCC_GDSCR_SW_COLLAPSE_BIT) == 0 {
        return Ok(());
    }
    mmio_write_u32_phys_checked(gdscr_phys, cur & !GCC_GDSCR_SW_COLLAPSE_BIT);
    for _ in 0..GCC_MAX_POLL_ITERS {
        let v = mmio_read_u32_phys_checked(gdscr_phys);
        if (v & GCC_GDSCR_PWR_ON_BIT) != 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err(HalError::HardwareFault)
}

/// Power down a Qualcomm GDSC by setting `SW_COLLAPSE`.
#[cfg(not(test))]
pub fn gcc_gdsc_disable_phys(gdscr_phys: usize) -> Result<(), HalError> {
    if gdscr_phys == 0 {
        return Err(HalError::InvalidOffset);
    }
    let cur = mmio_read_u32_phys_checked(gdscr_phys);
    mmio_write_u32_phys_checked(gdscr_phys, cur | GCC_GDSCR_SW_COLLAPSE_BIT);
    Ok(())
}

/// Query whether a GDSC is currently powered on cleanly.
#[cfg(not(test))]
pub fn gcc_gdsc_is_on_phys(gdscr_phys: usize) -> bool {
    if gdscr_phys == 0 {
        return false;
    }
    let v = mmio_read_u32_phys_checked(gdscr_phys);
    v != 0xFFFF_FFFF && (v & GCC_GDSCR_PWR_ON_BIT) != 0
}

/// Enable a managed clock by `clock_id`, updating its refcount and hardware CBCR on `0 -> 1`.
pub fn enable_managed_clock(clock_id: u32) -> Result<(), HalError> {
    let clk = ClockId::from_u32(clock_id).ok_or(HalError::DeviceNotFound)?;
    let spec = clk.spec();
    let idx = clk as usize;
    let should_hw_enable = {
        let mut st = HANOIP_RESOURCES.lock();
        let prev = st.clk_refs[idx];
        st.clk_refs[idx] = prev.saturating_add(1);
        prev == 0
    };
    if should_hw_enable {
        #[cfg(not(test))]
        {
            if spec.cbcr_phys >= HANOIP_GCC_FULL_BASE + 0x6_0000 && !is_gcc_full_mapped() {
                HANOIP_RESOURCES.lock().clk_refs[idx] -= 1;
                return Err(HalError::ClockDisabled);
            }
            if let Err(e) = if spec.vote_reg_phys != 0 {
                gcc_voted_cbcr_enable_phys(spec.vote_reg_phys, spec.vote_bit, spec.cbcr_phys)
            } else {
                gcc_cbcr_enable_phys(spec.cbcr_phys)
            } {
                HANOIP_RESOURCES.lock().clk_refs[idx] = 0;
                return Err(e);
            }
        }
        let _ = spec;
    }
    Ok(())
}

/// Decrement refcount for a managed clock, gating hardware CBCR only on `1 -> 0` if non-`always_on`.
pub fn disable_managed_clock(clock_id: u32) -> Result<(), HalError> {
    let clk = ClockId::from_u32(clock_id).ok_or(HalError::DeviceNotFound)?;
    let spec = clk.spec();
    let idx = clk as usize;
    let should_hw_disable = {
        let mut st = HANOIP_RESOURCES.lock();
        let cur = st.clk_refs[idx];
        if cur == 0 {
            return Ok(());
        }
        st.clk_refs[idx] = cur - 1;
        cur == 1 && !spec.always_on
    };
    if should_hw_disable {
        #[cfg(not(test))]
        {
            if spec.cbcr_phys < HANOIP_GCC_FULL_BASE + 0x6_0000 || is_gcc_full_mapped() {
                if spec.vote_reg_phys != 0 {
                    let cur = mmio_read_u32_phys_checked(spec.vote_reg_phys);
                    mmio_write_u32_phys_checked(spec.vote_reg_phys, cur & !spec.vote_bit);
                } else {
                    let _ = gcc_cbcr_disable_phys(spec.cbcr_phys);
                }
            }
        }
        let _ = spec;
    }
    Ok(())
}

pub fn reset_managed_block(reset_id: u32, assert: bool) -> Result<(), HalError> {
    let clk = ClockId::from_u32(reset_id).ok_or(HalError::DeviceNotFound)?;
    let spec = clk.spec();
    if spec.bcr_phys == 0 {
        return Err(HalError::UnsupportedPowerState);
    }
    #[cfg(not(test))]
    {
        if spec.bcr_phys >= HANOIP_GCC_FULL_BASE + 0x6_0000 && !is_gcc_full_mapped() {
            return Err(HalError::ClockDisabled);
        }
        let cur = mmio_read_u32_phys_checked(spec.bcr_phys);
        let next = if assert { cur | 0x1 } else { cur & !0x1 };
        mmio_write_u32_phys_checked(spec.bcr_phys, next);
    }
    let _ = assert;
    Ok(())
}

pub fn get_managed_clock_rate_hz(clock_id: u32) -> Result<u64, HalError> {
    let clk = ClockId::from_u32(clock_id).ok_or(HalError::DeviceNotFound)?;
    Ok(clk.spec().rate_hz)
}

pub fn set_managed_power_domain(domain_id: u32, state: PowerState) -> Result<(), HalError> {
    let dom = PowerDomainId::from_u32(domain_id).ok_or(HalError::DeviceNotFound)?;
    let idx = dom as usize;
    match state {
        PowerState::Active => {
            let need_hw = {
                let mut st = HANOIP_RESOURCES.lock();
                let prev = st.domain_refs[idx];
                st.domain_refs[idx] = prev.saturating_add(1);
                prev == 0
            };
            if need_hw {
                #[cfg(not(test))]
                {
                    if !dom.is_mapped() {
                        HANOIP_RESOURCES.lock().domain_refs[idx] -= 1;
                        return Err(HalError::HardwareFault);
                    }
                    if let Err(e) = gcc_gdsc_enable_phys(dom.gdscr_phys()) {
                        HANOIP_RESOURCES.lock().domain_refs[idx] = 0;
                        return Err(e);
                    }
                }
            }
            Ok(())
        }
        PowerState::PoweredOff | PowerState::Standby | PowerState::Retention => {
            let need_off = {
                let mut st = HANOIP_RESOURCES.lock();
                let cur = st.domain_refs[idx];
                if cur > 0 {
                    st.domain_refs[idx] = cur - 1;
                    cur == 1
                } else {
                    false
                }
            };
            if need_off && state == PowerState::PoweredOff {
                #[cfg(not(test))]
                if dom.is_mapped() {
                    let _ = gcc_gdsc_disable_phys(dom.gdscr_phys());
                }
            }
            let _ = dom;
            Ok(())
        }
    }
}

pub fn get_managed_power_domain(domain_id: u32) -> Result<PowerState, HalError> {
    let dom = PowerDomainId::from_u32(domain_id).ok_or(HalError::DeviceNotFound)?;
    #[cfg(not(test))]
    {
        if dom.is_mapped() && gcc_gdsc_is_on_phys(dom.gdscr_phys()) {
            return Ok(PowerState::Active);
        }
        return Ok(PowerState::PoweredOff);
    }
    #[cfg(test)]
    {
        let st = HANOIP_RESOURCES.lock();
        if st.domain_refs[dom as usize] > 0 {
            Ok(PowerState::Active)
        } else {
            Ok(PowerState::PoweredOff)
        }
    }
}

/// Detect AArch64 data-cache minimum line size dynamically from `CTR_EL0.DminLine`.
#[inline]
pub fn dcache_line_size() -> usize {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let ctr: u64;
        // SAFETY: Reading read-only architectural cache type register `CTR_EL0` at EL1.
        unsafe {
            core::arch::asm!("mrs {}, ctr_el0", out(reg) ctr, options(nomem, nostack, preserves_flags));
        }
        let shift = ((ctr >> 16) & 0xF) as u32;
        let line = 4usize.checked_shl(shift).unwrap_or(64);
        if line >= 16 && line <= 256 {
            line
        } else {
            64
        }
    }
    #[cfg(not(all(not(test), target_arch = "aarch64")))]
    {
        64
    }
}

/// Clean D-cache to Point of Coherency (`dc cvac`) over `[paddr .. paddr + size_bytes)` before device TX DMA.
pub fn clean_dcache_phys_range(paddr: u64, size_bytes: usize) -> Result<(), HalError> {
    if paddr == 0 || size_bytes == 0 {
        return Err(HalError::DmaAlignmentError);
    }
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let stride = dcache_line_size();
        let va_start = (PHYS_DIRECT_MAP as u64).checked_add(paddr).ok_or(HalError::InvalidOffset)?;
        let va_end = va_start.checked_add(size_bytes as u64).ok_or(HalError::InvalidOffset)?;
        let mut line = (va_start as usize) & !(stride - 1);
        let end = va_end as usize;
        while line < end {
            // SAFETY: VA is mapped Normal-WB inside PHYS_DIRECT_MAP over an allocated DMA buffer.
            unsafe {
                core::arch::asm!("dc cvac, {}", in(reg) line, options(nostack, preserves_flags));
            }
            line += stride;
        }
        // SAFETY: Drain write buffers before handing DMA ownership to peripheral engine.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
    let _ = (paddr, size_bytes);
    Ok(())
}

/// Clean & invalidate D-cache (`dc civac`) over `[paddr .. paddr + size_bytes)` before CPU reads RX DMA.
pub fn flush_inv_dcache_phys_range(paddr: u64, size_bytes: usize) -> Result<(), HalError> {
    if paddr == 0 || size_bytes == 0 {
        return Err(HalError::DmaAlignmentError);
    }
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let stride = dcache_line_size();
        let va_start = (PHYS_DIRECT_MAP as u64).checked_add(paddr).ok_or(HalError::InvalidOffset)?;
        let va_end = va_start.checked_add(size_bytes as u64).ok_or(HalError::InvalidOffset)?;
        let mut line = (va_start as usize) & !(stride - 1);
        let end = va_end as usize;
        while line < end {
            // SAFETY: `dc civac` safely writes back any non-DMA adjacent dirty bytes then invalidates.
            unsafe {
                core::arch::asm!("dc civac, {}", in(reg) line, options(nostack, preserves_flags));
            }
            line += stride;
        }
        // SAFETY: Ensure cache invalidation completes before subsequent CPU loads.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
    let _ = (paddr, size_bytes);
    Ok(())
}

/// Allocate contiguous physical DMA frames backed by `FRAME_ALLOCATOR` (zeroed and D-cache cleaned).
pub fn alloc_coherent_dma(size_bytes: usize, alignment: usize) -> Result<(u64, usize), HalError> {
    if size_bytes == 0 || alignment == 0 || !alignment.is_power_of_two() {
        return Err(HalError::DmaAlignmentError);
    }
    #[cfg(not(test))]
    let page_size = PAGE_SIZE;
    #[cfg(test)]
    let page_size = 16_384usize;

    if alignment > page_size {
        return Err(HalError::DmaAlignmentError);
    }
    let pages = (size_bytes + page_size - 1) / page_size;
    let total_bytes = pages.checked_mul(page_size).ok_or(HalError::DmaOutOfMemory)?;

    #[cfg(not(test))]
    let paddr = {
        let slot_ok = HANOIP_RESOURCES.lock().dma_pool.iter().any(|e| !e.in_use);
        if !slot_ok {
            return Err(HalError::DmaOutOfMemory);
        }
        let frame = crate::mm::FRAME_ALLOCATOR
            .lock()
            .alloc_contiguous_frames(pages)
            .map_err(|_| HalError::DmaOutOfMemory)?;
        let pa = frame.addr() as u64;
        let va = PHYS_DIRECT_MAP.checked_add(frame.addr()).ok_or(HalError::DmaOutOfMemory)?;
        // SAFETY: Freshly allocated physical frames are identity/linearly mapped in TTBR1.
        unsafe {
            core::ptr::write_bytes(va as *mut u8, 0, total_bytes);
        }
        clean_dcache_phys_range(pa, total_bytes)?;
        let mut st = HANOIP_RESOURCES.lock();
        if let Some(slot) = st.dma_pool.iter_mut().find(|e| !e.in_use) {
            *slot = DmaAllocEntry {
                paddr: pa,
                pages_16k: pages,
                size_bytes: total_bytes,
                in_use: true,
            };
            st.dma_alloc_count = st.dma_alloc_count.saturating_add(1);
        } else {
            let mut fa = crate::mm::FRAME_ALLOCATOR.lock();
            for i in 0..pages {
                let _ = fa.free_frame(PhysFrame(frame.addr() + i * page_size));
            }
            return Err(HalError::DmaOutOfMemory);
        }
        pa
    };

    #[cfg(test)]
    let paddr = {
        let mut st = HANOIP_RESOURCES.lock();
        let next = st.test_dma_next_paddr;
        let end = next.checked_add(total_bytes as u64).ok_or(HalError::DmaOutOfMemory)?;
        if end > 0x9000_0000 {
            return Err(HalError::DmaOutOfMemory);
        }
        let Some(idx) = st.dma_pool.iter().position(|e| !e.in_use) else {
            return Err(HalError::DmaOutOfMemory);
        };
        st.test_dma_next_paddr = end;
        st.dma_pool[idx] = DmaAllocEntry {
            paddr: next,
            pages_16k: pages,
            size_bytes: total_bytes,
            in_use: true,
        };
        st.dma_alloc_count = st.dma_alloc_count.saturating_add(1);
        next
    };

    Ok((paddr, total_bytes))
}

/// Free a previously allocated coherent DMA buffer back to `FRAME_ALLOCATOR`.
pub fn free_coherent_dma(paddr: u64, size_bytes: usize) -> Result<(), HalError> {
    let mut st = HANOIP_RESOURCES.lock();
    let Some(idx) = st.dma_pool.iter().position(|e| e.in_use && e.paddr == paddr) else {
        return Err(HalError::InvalidOffset);
    };
    let entry = st.dma_pool[idx];
    if size_bytes > 0 && size_bytes > entry.size_bytes {
        return Err(HalError::InvalidOffset);
    }
    st.dma_pool[idx] = DmaAllocEntry::empty();
    st.dma_free_count = st.dma_free_count.saturating_add(1);
    drop(st);

    #[cfg(not(test))]
    {
        let mut fa = crate::mm::FRAME_ALLOCATOR.lock();
        for i in 0..entry.pages_16k {
            let _ = fa.free_frame(PhysFrame((entry.paddr as usize) + i * PAGE_SIZE));
        }
    }
    Ok(())
}

/// Return current DMA allocation statistics `(active_buffers, alloc_ops, free_ops)`.
pub fn dma_pool_stats() -> (usize, u32, u32) {
    let st = HANOIP_RESOURCES.lock();
    let active = st.dma_pool.iter().filter(|e| e.in_use).count();
    (active, st.dma_alloc_count, st.dma_free_count)
}

/// Write `QCOM_RESTART_REASON_BOOTLOADER` into Qualcomm MSM IMEM (`0x146AA65C`) if mapped.
#[cfg(not(test))]
pub fn arm_imem_reboot_bootloader() -> bool {
    if !is_imem_mapped() {
        return false;
    }
    mmio_write_u32_phys_checked(HANOIP_IMEM_RESTART_REASON_PHYS, QCOM_RESTART_REASON_BOOTLOADER);
    // SAFETY: Synchronize IMEM write before PSCI SYSTEM_RESET traps to TZ/ABL.
    unsafe {
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
    true
}

/// Clear Qualcomm MSM IMEM restart reason (`0x146AA65C`) for clean normal reboot/power-off.
#[cfg(not(test))]
pub fn clear_imem_restart_reason() {
    if is_imem_mapped() {
        mmio_write_u32_phys_checked(HANOIP_IMEM_RESTART_REASON_PHYS, 0);
        // SAFETY: Synchronize IMEM write before PSCI/PS_HOLD power sequence.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
}

/// Deassert `MPM_PS_HOLD` (`0x0C26_4000 = 0`) as SM7150 hardware shutdown/reset fallback after PSCI.
#[cfg(not(test))]
pub fn deassert_ps_hold() {
    if is_pshold_mapped() {
        mmio_write_u32_phys_checked(HANOIP_PSHOLD_BASE, 0);
        // SAFETY: Barrier + short spin after PS_HOLD drop.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
}

/// Map a 16KB-aligned physical MMIO span idempotently page-by-page without failing on overlaps.
#[cfg(not(test))]
pub fn map_mmio_pages_idempotent(
    pt_mgr: &mut PageTableManager16K,
    phys_base: usize,
    size: usize,
) -> Result<(usize, usize), MmioMapError> {
    if phys_base == 0 || size == 0 {
        return Err(MmioMapError::EmptyOrZeroRange);
    }
    if phys_base % PAGE_SIZE_16K != 0 || size % PAGE_SIZE_16K != 0 {
        return Err(MmioMapError::Unaligned16K);
    }
    let end = phys_base.checked_add(size).ok_or(MmioMapError::AddressOverflow)?;
    let mut newly = 0usize;
    let mut already = 0usize;
    let mut cur = phys_base;
    while cur < end {
        let va = PHYS_DIRECT_MAP.checked_add(cur).ok_or(MmioMapError::AddressOverflow)?;
        if let Some((pa, _flags)) = pt_mgr.translate(va) {
            if pa == cur {
                already += 1;
                cur += PAGE_SIZE_16K;
                continue;
            }
            return Err(MmioMapError::MappingConflict);
        }
        pt_mgr.map_device_mmio_region(cur, PAGE_SIZE_16K)?;
        newly += 1;
        cur += PAGE_SIZE_16K;
    }
    Ok((newly, already))
}

/// Map all shared SM7150 MMIO apertures required by hardware drivers in Phase 1-8.
#[cfg(not(test))]
pub fn map_common_hanoip_mmio(pt_mgr: &mut PageTableManager16K) -> HanoipMmioMapReport {
    let mut rep = HanoipMmioMapReport::default();

    let mut acc = |res: Result<(usize, usize), MmioMapError>| -> bool {
        match res {
            Ok((n, a)) => {
                rep.newly_mapped_pages += n;
                rep.already_mapped_pages += a;
                true
            }
            Err(_) => false,
        }
    };

    let gcc_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_GCC_FULL_BASE, HANOIP_GCC_FULL_SIZE));
    MMIO_GCC_FULL_MAPPED.store(gcc_ok, Ordering::Release);

    let tlmm_south_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_TLMM_SOUTH_BASE, HANOIP_TLMM_SOUTH_SIZE));
    MMIO_TLMM_SOUTH_MAPPED.store(tlmm_south_ok, Ordering::Release);

    let qup0_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_QUP0_BASE, HANOIP_QUP0_SIZE));
    MMIO_QUP0_MAPPED.store(qup0_ok, Ordering::Release);
    rep.qup0_mapped = qup0_ok;

    let tcsr_usb_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_TCSR_HSUSB_BASE, HANOIP_TCSR_HSUSB_SIZE));
    MMIO_TCSR_HSUSB_MAPPED.store(tcsr_usb_ok, Ordering::Release);

    let usb_phy_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_QUSB2_PHY_MAP_BASE, HANOIP_QUSB2_PHY_MAP_SIZE));
    MMIO_USB_PHY_MAPPED.store(usb_phy_ok, Ordering::Release);
    rep.usb_phy_mapped = usb_phy_ok;

    let sdhci2_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_SDHCI2_BASE, HANOIP_SDHCI2_SIZE));
    MMIO_SDHCI2_MAPPED.store(sdhci2_ok, Ordering::Release);
    rep.sdhci2_mapped = sdhci2_ok;

    let mdss_mdp_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_MDSS_MDP_BASE, HANOIP_MDSS_MDP_SIZE));
    let mdss_vbif_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_MDSS_VBIF_BASE, HANOIP_MDSS_VBIF_SIZE));
    let mdss_ok = mdss_mdp_ok && mdss_vbif_ok;
    MMIO_MDSS_FULL_MAPPED.store(mdss_ok, Ordering::Release);
    rep.mdss_full_mapped = mdss_ok;

    let dsi0_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_MDSS_DSI0_BASE, HANOIP_MDSS_DSI0_SIZE));
    MMIO_DSI0_MAPPED.store(dsi0_ok, Ordering::Release);
    rep.dsi0_mapped = dsi0_ok;

    let disp_cc_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_DISP_CC_BASE, HANOIP_DISP_CC_SIZE));
    MMIO_DISP_CC_MAPPED.store(disp_cc_ok, Ordering::Release);
    rep.disp_cc_mapped = disp_cc_ok;

    let _ = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_SPMI_CNFG_FULL_BASE, HANOIP_SPMI_CNFG_FULL_SIZE));
    let spmi_chnls_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_SPMI_CHNLS_BASE, HANOIP_SPMI_CHNLS_SIZE));
    MMIO_SPMI_CHNLS_MAPPED.store(spmi_chnls_ok, Ordering::Release);
    rep.spmi_chnls_mapped = spmi_chnls_ok;

    let imem_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_IMEM_MAP_BASE, HANOIP_IMEM_MAP_SIZE));
    MMIO_IMEM_MAPPED.store(imem_ok, Ordering::Release);
    rep.imem_mapped = imem_ok;

    let cam_cci_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_CAM_CCI_MAP_BASE, HANOIP_CAM_CCI_MAP_SIZE));
    MMIO_CAM_CCI_MAPPED.store(cam_cci_ok, Ordering::Release);
    rep.cam_cci_mapped = cam_cci_ok;

    let cam_cc_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_CAM_CC_BASE, HANOIP_CAM_CC_SIZE));
    MMIO_CAM_CC_MAPPED.store(cam_cc_ok, Ordering::Release);
    rep.cam_cc_mapped = cam_cc_ok;

    let qscratch_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_QSCRATCH_MAP_BASE, HANOIP_QSCRATCH_MAP_SIZE));
    MMIO_QSCRATCH_MAPPED.store(qscratch_ok, Ordering::Release);

    let pshold_ok = acc(map_mmio_pages_idempotent(pt_mgr, HANOIP_PSHOLD_BASE, HANOIP_PSHOLD_SIZE));
    MMIO_PSHOLD_MAPPED.store(pshold_ok, Ordering::Release);

    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpio_ownership_protects_touch_and_keys() {
        let mut st = HanoipResourceState::new();
        // Touch RST (GPIO 8) and K58 cannot be stolen by another driver.
        assert_eq!(st.claim_gpio(8, GpioOwner::DisplayPanel, 0, true), Err(HalError::PermissionDenied));
        assert_eq!(st.claim_gpio(58, GpioOwner::Sensors, 0, true), Err(HalError::PermissionDenied));
        // Same owner can idempotently reaffirm when allowed, or reject when exclusive.
        assert_eq!(st.claim_gpio(8, GpioOwner::Touchscreen, 0, true), Ok(()));
        assert_eq!(st.claim_gpio(8, GpioOwner::Touchscreen, 0, false), Err(HalError::PermissionDenied));
        // Unowned pin can be claimed cleanly, released by owner, and blocked for non-owner release.
        assert_eq!(st.claim_gpio(37, GpioOwner::Nfc, 0, false), Ok(()));
        assert_eq!(st.release_gpio(37, GpioOwner::Sensors), Err(HalError::PermissionDenied));
        assert_eq!(st.release_gpio(37, GpioOwner::Nfc), Ok(()));
        assert_eq!(st.claim_gpio(37, GpioOwner::GeniI2c, 1, false), Ok(()));
    }

    #[test]
    fn clock_and_power_refcounts_are_balanced() {
        assert_eq!(enable_managed_clock(999), Err(HalError::DeviceNotFound));
        assert_eq!(set_managed_power_domain(999, PowerState::Active), Err(HalError::DeviceNotFound));

        assert_eq!(enable_managed_clock(ClockId::Wrap0Se2 as u32), Ok(()));
        assert_eq!(enable_managed_clock(ClockId::Wrap0Se2 as u32), Ok(()));
        assert_eq!(get_managed_clock_rate_hz(ClockId::Wrap0Se2 as u32), Ok(19_200_000));
        assert_eq!(disable_managed_clock(ClockId::Wrap0Se2 as u32), Ok(()));
        assert_eq!(disable_managed_clock(ClockId::Wrap0Se2 as u32), Ok(()));

        assert_eq!(set_managed_power_domain(PowerDomainId::Usb30Prim as u32, PowerState::Active), Ok(()));
        assert_eq!(get_managed_power_domain(PowerDomainId::Usb30Prim as u32), Ok(PowerState::Active));
        assert_eq!(set_managed_power_domain(PowerDomainId::Usb30Prim as u32, PowerState::PoweredOff), Ok(()));
        assert_eq!(get_managed_power_domain(PowerDomainId::Usb30Prim as u32), Ok(PowerState::PoweredOff));
    }

    #[test]
    fn dma_pool_validates_alignment_and_double_free() {
        assert_eq!(alloc_coherent_dma(0, 64), Err(HalError::DmaAlignmentError));
        assert_eq!(alloc_coherent_dma(128, 3), Err(HalError::DmaAlignmentError));
        assert_eq!(alloc_coherent_dma(128, 32768), Err(HalError::DmaAlignmentError));

        let (pa1, sz1) = alloc_coherent_dma(4096, 64).expect("dma alloc 1");
        let (pa2, sz2) = alloc_coherent_dma(20_000, 4096).expect("dma alloc 2");
        assert_eq!(sz1, 16_384);
        assert_eq!(sz2, 32_768);
        assert_ne!(pa1, pa2);
        assert_eq!(pa2, pa1 + sz1 as u64);

        assert_eq!(free_coherent_dma(pa1, sz1), Ok(()));
        assert_eq!(free_coherent_dma(pa1, sz1), Err(HalError::InvalidOffset));
        assert_eq!(free_coherent_dma(pa2, sz2), Ok(()));
    }

    #[test]
    fn device_lifecycle_transitions_track_dependencies() {
        let mut st = HanoipResourceState::new();
        assert_eq!(DeviceId::Dsi0.dependency(), Some(DeviceId::Mdss));
        assert_eq!(DeviceId::PmicVibrator.dependency(), Some(DeviceId::Spmi));
        st.set_device_state(DeviceId::UsbDwc3, DeviceLifecycle::Operational, 0x5533_320A);
        let e = st.get_device_entry(DeviceId::UsbDwc3);
        assert_eq!(e.state, DeviceLifecycle::Operational);
        assert_eq!(e.detail_code, 0x5533_320A);
    }
}

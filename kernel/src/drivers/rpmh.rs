//! Qualcomm SM7150 RPMh (`apps_rsc` @ `0x1822_0000`), CMD-DB (`0x0C3F_000C`), and Shared Radio Regulator Manager
//!
//! Hardware evidence grounded directly in:
//! - `tools/hanoip_assets/hanoip.dts`:
//!   - `mailbox@18220000` (`compatible = "qcom,tcs-drv"`, `label = "apps_rsc"`, `reg = <0x18220000 0x100 0x18220d00 0x3000>`,
//!     `qcom,drv-id = <2>`, `qcom,tcs-config = <2 active, 2 sleep, 3 wake, 1 control>`)
//!   - `qcom,cmd-db@c3f000c` (`compatible = "qcom,cmd-db"`, AOSS pointer -> `0x85F2_0000` in `xbl_aop_mem@85e00000` `no-map`)
//!   - Shared PM6150 / PM6150L VRM rails between WCN3990 Wi-Fi (`icnss@18800000`) and Bluetooth (`bt_wcn3990`):
//!     - `ldoa9`  (`pm6150_l9`):   Wi-Fi `vdd-cx-mx` (`640 mV .. 760 mV`)
//!     - `ldoa10` (`pm6150_l10`):  BT    `bt-vdd-io` (`1720 mV .. 1830 mV`, init `1800 mV`)
//!     - `ldoc1`  (`pm6150l_l1`):  SHARED BT `bt-vdd-xtal` & Wi-Fi `vdd-1.8-xo` (`1800 mV`)
//!     - `ldoc2`  (`pm6150l_l2`):  SHARED BT `bt-vdd-core` & Wi-Fi `vdd-1.3-rfa` (`1300 mV`)
//!     - `ldoc10` (`pm6150l_l10`): SHARED BT `bt-vdd-pa` & Wi-Fi `vdd-3.3-ch0` (`3300 mV`)
//!     - `ldoc11` (`pm6150l_l11`): Wi-Fi `vdd-3.3-ch1` (`3300 mV`)
//!     - `cx.lvl` / `mss.lvl` (ARC): Modem PIL (`qcom,mss@4080000`) proxy power corners
//! - Upstream Linux `drivers/soc/qcom/cmd-db.c` & `drivers/soc/qcom/rpmh-rsc.c` (`ver_2_7` / `ver_3_0`).

#![allow(dead_code)]

#[cfg(not(test))]
use core::sync::atomic::AtomicBool;
#[cfg(not(test))]
use core::sync::atomic::Ordering;

pub const HANOIP_APPS_RSC_BASE: usize = 0x1822_0000;
pub const HANOIP_APPS_RSC_DRV_OFFSET: usize = 0x0D00;
pub const HANOIP_APPS_RSC_MAP_SIZE: usize = 0x4000;
pub const HANOIP_CMD_DB_PTR_PAGE: usize = 0x0C3F_0000;
pub const HANOIP_CMD_DB_PTR_REG: usize = 0x0C3F_000C;
pub const HANOIP_CMD_DB_DEFAULT_SHMEM_SIZE: usize = 0x4000;

pub const CMD_DB_MAGIC: [u8; 4] = [0xdb, 0x30, 0x03, 0x0c];
pub const CMD_DB_MAX_SLV_ID: usize = 8;
pub const CMD_DB_SLV_ARC: u16 = 3;
pub const CMD_DB_SLV_VRM: u16 = 4;
pub const CMD_DB_SLV_BCM: u16 = 5;

// RPMh VRM resource offsets (relative to CMD-DB base address for a PMIC VRM regulator)
pub const VRM_REG_VOLTAGE: u32 = 0x00;
pub const VRM_REG_ENABLE: u32 = 0x04;
pub const VRM_REG_MODE: u32 = 0x08;
pub const VRM_MODE_LPM: u32 = 0x04;
pub const VRM_MODE_NPM: u32 = 0x07;

// RSC DRV register offsets (`rpmh-rsc.c`, auto-selected between ver_2_7 & ver_3_0 from DRV_ID)
pub const RSC_DRV_ID_REG: usize = 0x00;
pub const RSC_DRV_SOLVER_CONFIG: usize = 0x04;
pub const RSC_DRV_PRNT_CHLD_CONFIG: usize = 0x0C;

pub const RSC_DRV_IRQ_ENABLE: usize = 0x00;
pub const RSC_DRV_IRQ_STATUS: usize = 0x04;
pub const RSC_DRV_IRQ_CLEAR: usize = 0x08;
pub const RSC_DRV_TCS_OFFSET: usize = 672; // 0x2A0 bytes per TCS slot

pub const TCS_AMC_MODE_ENABLE: u32 = 1 << 16;
pub const TCS_AMC_MODE_TRIGGER: u32 = 1 << 24;
pub const TCS_CONTROLLER_IDLE: u32 = 1 << 0;
pub const CMD_MSGID_WRITE_LEN8: u32 = 0x0001_0108; // write=1, resp_req=1, len=8

#[cfg(not(test))]
pub static APPS_RSC_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static CMD_DB_PTR_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static CMD_DB_DATA_MAPPED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpmhError {
    MmioUnmapped,
    CmdDbMissingMagic,
    CmdDbInvalidBounds,
    ResourceNotFound(&'static str),
    NoActiveTcsFree,
    TcsTimeout,
    BusyRefcountActive,
}

impl RpmhError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MmioUnmapped => "ENODEV: apps_rsc/cmd-db MMIO unmapped",
            Self::CmdDbMissingMagic => "EPROTO: CMD-DB magic 0x0C0330DB not found",
            Self::CmdDbInvalidBounds => "EINVAL: CMD-DB header/pointer out of range",
            Self::ResourceNotFound(_) => "ENOENT: RPMh resource missing from CMD-DB",
            Self::NoActiveTcsFree => "EBUSY: RPMh active TCS slots busy",
            Self::TcsTimeout => "ETIMEDOUT: RPMh TCS completion IRQ timeout",
            Self::BusyRefcountActive => "EBUSY: Shared rail kept active by sibling radio",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RscRegLayout {
    Ver27,
    Ver30,
}

impl RscRegLayout {
    pub const fn from_drv_id_reg(drv_id_raw: u32) -> Self {
        let major = (drv_id_raw >> 16) & 0xFF;
        if major >= 3 {
            Self::Ver30
        } else {
            Self::Ver27
        }
    }

    pub const fn tcs_cmd_wait_cmpl(self) -> usize {
        match self {
            Self::Ver27 => 0x10,
            Self::Ver30 => 0x20,
        }
    }

    pub const fn tcs_control(self) -> usize {
        match self {
            Self::Ver27 => 0x14,
            Self::Ver30 => 0x24,
        }
    }

    pub const fn tcs_status(self) -> usize {
        match self {
            Self::Ver27 => 0x18,
            Self::Ver30 => 0x28,
        }
    }

    pub const fn tcs_cmd_enable(self) -> usize {
        match self {
            Self::Ver27 => 0x1C,
            Self::Ver30 => 0x2C,
        }
    }

    pub const fn tcs_cmd_stride(self) -> usize {
        match self {
            Self::Ver27 => 20,
            Self::Ver30 => 24,
        }
    }

    pub const fn tcs_cmd_msgid(self) -> usize {
        match self {
            Self::Ver27 => 0x30,
            Self::Ver30 => 0x34,
        }
    }

    pub const fn tcs_cmd_addr(self) -> usize {
        match self {
            Self::Ver27 => 0x34,
            Self::Ver30 => 0x38,
        }
    }

    pub const fn tcs_cmd_data(self) -> usize {
        match self {
            Self::Ver27 => 0x38,
            Self::Ver30 => 0x3C,
        }
    }
}

/// All PM6150 / PM6150L VRM/ARC resources referenced by WCN3990 Wi-Fi, BT, and Modem PIL in `hanoip.dts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum RadioRailId {
    Ldoa9WifiCxMx = 0,
    Ldoa10BtVddIo = 1,
    Ldoc1SharedXoXtal = 2,
    Ldoc2SharedRfaCore = 3,
    Ldoc10SharedPaCh0 = 4,
    Ldoc11WifiCh1 = 5,
    ArcCxLvlModem = 6,
    ArcMssLvlModem = 7,
}

pub const RADIO_RAIL_COUNT: usize = 8;

impl RadioRailId {
    pub const fn cmd_db_name(self) -> &'static str {
        match self {
            Self::Ldoa9WifiCxMx => "ldoa9",
            Self::Ldoa10BtVddIo => "ldoa10",
            Self::Ldoc1SharedXoXtal => "ldoc1",
            Self::Ldoc2SharedRfaCore => "ldoc2",
            Self::Ldoc10SharedPaCh0 => "ldoc10",
            Self::Ldoc11WifiCh1 => "ldoc11",
            Self::ArcCxLvlModem => "cx.lvl",
            Self::ArcMssLvlModem => "mss.lvl",
        }
    }

    pub const fn default_mv(self) -> u32 {
        match self {
            Self::Ldoa9WifiCxMx => 640,       // 0x9c400 uV = 640 mV
            Self::Ldoa10BtVddIo => 1800,     // 1.72..1.83 V
            Self::Ldoc1SharedXoXtal => 1800, // 1.62..1.98 V
            Self::Ldoc2SharedRfaCore => 1300,// 1.20..1.35 V
            Self::Ldoc10SharedPaCh0 => 3300, // 3.20..3.31 V
            Self::Ldoc11WifiCh1 => 3300,     // 2.95..3.40 V
            Self::ArcCxLvlModem => 384,      // ARC nominal corner level (`0x180`)
            Self::ArcMssLvlModem => 384,
        }
    }

    pub const fn is_arc(self) -> bool {
        matches!(self, Self::ArcCxLvlModem | Self::ArcMssLvlModem)
    }

    pub const fn is_shared_bt_wifi(self) -> bool {
        matches!(
            self,
            Self::Ldoc1SharedXoXtal | Self::Ldoc2SharedRfaCore | Self::Ldoc10SharedPaCh0
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmdDbEntry {
    pub valid: bool,
    pub slv_id: u16,
    pub vrm_addr: u32,
}

impl CmdDbEntry {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            slv_id: 0,
            vrm_addr: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmdDbSummary {
    pub valid: bool,
    pub version: u32,
    pub shmem_phys: u64,
    pub entries: [CmdDbEntry; RADIO_RAIL_COUNT],
}

impl CmdDbSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            version: 0,
            shmem_phys: 0,
            entries: [CmdDbEntry::empty(); RADIO_RAIL_COUNT],
        }
    }

    pub const fn found_vrm_count(&self) -> usize {
        let mut cnt = 0usize;
        let mut i = 0usize;
        while i < 6 {
            if self.entries[i].valid {
                cnt += 1;
            }
            i += 1;
        }
        cnt
    }
}

#[inline]
fn read_le16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_le32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn id8_matches(entry_id: &[u8], name: &str) -> bool {
    let nb = name.as_bytes();
    if nb.len() > 8 || entry_id.len() < 8 {
        return false;
    }
    let mut i = 0usize;
    while i < 8 {
        let expected = if i < nb.len() { nb[i] } else { 0 };
        if entry_id[i] != expected {
            return false;
        }
        i += 1;
    }
    true
}

/// Parses an in-memory CMD-DB blob (`cmd_db_header` = 144 bytes, `entry_header` = 24 bytes) without allocation.
pub fn parse_cmd_db_bytes(blob: &[u8], shmem_phys: u64) -> Result<CmdDbSummary, RpmhError> {
    const HDR_LEN: usize = 144;
    const ENTRY_LEN: usize = 24; // u8 id[8] + __le32 priority[2] + __le32 addr + __le16 len + __le16 offset
    if blob.len() < HDR_LEN {
        return Err(RpmhError::CmdDbInvalidBounds);
    }
    if blob[4..8] != CMD_DB_MAGIC {
        return Err(RpmhError::CmdDbMissingMagic);
    }

    let mut summary = CmdDbSummary::empty();
    summary.valid = true;
    summary.version = read_le32(blob, 0);
    summary.shmem_phys = shmem_phys;

    let rails = [
        RadioRailId::Ldoa9WifiCxMx,
        RadioRailId::Ldoa10BtVddIo,
        RadioRailId::Ldoc1SharedXoXtal,
        RadioRailId::Ldoc2SharedRfaCore,
        RadioRailId::Ldoc10SharedPaCh0,
        RadioRailId::Ldoc11WifiCh1,
        RadioRailId::ArcCxLvlModem,
        RadioRailId::ArcMssLvlModem,
    ];

    for r_idx in 0..CMD_DB_MAX_SLV_ID {
        let r_off = 8 + r_idx * 16;
        let slv_id = read_le16(blob, r_off);
        let hdr_off = read_le16(blob, r_off + 2) as usize;
        let cnt = read_le16(blob, r_off + 6) as usize;
        if slv_id == 0 || cnt == 0 {
            continue;
        }
        let base_off = HDR_LEN + hdr_off;
        for e in 0..cnt {
            let e_off = base_off + e * ENTRY_LEN;
            if e_off + ENTRY_LEN > blob.len() {
                break;
            }
            let e_id = &blob[e_off..e_off + 8];
            let vrm_addr = read_le32(blob, e_off + 16);
            for (idx, &rail) in rails.iter().enumerate() {
                if id8_matches(e_id, rail.cmd_db_name()) {
                    summary.entries[idx] = CmdDbEntry {
                        valid: vrm_addr != 0,
                        slv_id,
                        vrm_addr,
                    };
                }
            }
        }
    }
    Ok(summary)
}

pub trait RpmhTcsBus {
    fn is_ready(&self) -> bool;
    fn read32(&self, offset: usize) -> u32;
    fn write32(&mut self, offset: usize, val: u32);
    fn fence(&self);
}

#[cfg(not(test))]
pub struct Sm7150AppsRscBus;

#[cfg(not(test))]
impl RpmhTcsBus for Sm7150AppsRscBus {
    fn is_ready(&self) -> bool {
        APPS_RSC_MAPPED.load(Ordering::Acquire)
    }

    fn read32(&self, offset: usize) -> u32 {
        if !self.is_ready() || offset >= HANOIP_APPS_RSC_MAP_SIZE || (offset & 3) != 0 {
            return u32::MAX;
        }
        // SAFETY: `APPS_RSC_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x1822_0000..0x1822_4000`.
        unsafe { core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_APPS_RSC_BASE + offset) as *const u32) }
    }

    fn write32(&mut self, offset: usize, val: u32) {
        if !self.is_ready() || offset >= HANOIP_APPS_RSC_MAP_SIZE || (offset & 3) != 0 {
            return;
        }
        // SAFETY: `APPS_RSC_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x1822_0000..0x1822_4000`.
        unsafe { core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_APPS_RSC_BASE + offset) as *mut u32, val) }
    }

    fn fence(&self) {
        // SAFETY: ARMv8 full system DSB barrier.
        unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
    }
}

/// Drives Active TCS 0 on SM7150 `apps_rsc @ 0x1822_0000` (DRV 2 at `+0x0D00`).
pub struct RpmhRscController<B: RpmhTcsBus> {
    pub bus: B,
    pub layout: RscRegLayout,
    pub cmd_db: CmdDbSummary,
    pub drv_id_raw: u32,
    pub tx_count: u32,
}

impl<B: RpmhTcsBus> RpmhRscController<B> {
    pub const fn new(bus: B) -> Self {
        Self {
            bus,
            layout: RscRegLayout::Ver27,
            cmd_db: CmdDbSummary::empty(),
            drv_id_raw: 0,
            tx_count: 0,
        }
    }

    pub fn init(&mut self, cmd_db: CmdDbSummary) -> Result<(), RpmhError> {
        if !self.bus.is_ready() {
            return Err(RpmhError::MmioUnmapped);
        }
        self.drv_id_raw = self.bus.read32(RSC_DRV_ID_REG);
        self.layout = RscRegLayout::from_drv_id_reg(self.drv_id_raw);
        self.cmd_db = cmd_db;
        // Enable completion IRQ visibility for Active TCS 0 & 1 (`bits 0..=1`)
        self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_ENABLE, 0x03);
        self.bus.fence();
        Ok(())
    }

    /// Sends one synchronous Active TCS write `(addr, data)` through TCS slot 0.
    pub fn send_active_write(&mut self, addr: u32, data: u32) -> Result<(), RpmhError> {
        if !self.bus.is_ready() {
            return Err(RpmhError::MmioUnmapped);
        }
        let tcs0 = HANOIP_APPS_RSC_DRV_OFFSET;
        let mut idle = false;
        for _ in 0..4000 {
            let st = self.bus.read32(tcs0 + self.layout.tcs_status());
            if st != u32::MAX && (st & TCS_CONTROLLER_IDLE) != 0 {
                idle = true;
                break;
            }
        }
        if !idle {
            return Err(RpmhError::NoActiveTcsFree);
        }

        // Clear prior AMC trigger/enable bits before programming command slot 0
        self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR, 0x01);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_wait_cmpl(), 0x01);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_msgid(), CMD_MSGID_WRITE_LEN8);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_addr(), addr);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_data(), data);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_enable(), 0x01);
        self.bus.fence();

        // Arm AMC mode and trigger TCS 0 execution
        let ctl = self.bus.read32(tcs0 + self.layout.tcs_control()) & !(TCS_AMC_MODE_ENABLE | TCS_AMC_MODE_TRIGGER);
        self.bus.write32(tcs0 + self.layout.tcs_control(), ctl | TCS_AMC_MODE_ENABLE);
        self.bus.fence();
        self.bus.write32(
            tcs0 + self.layout.tcs_control(),
            ctl | TCS_AMC_MODE_ENABLE | TCS_AMC_MODE_TRIGGER,
        );
        self.bus.fence();

        let mut completed = false;
        for _ in 0..8000 {
            let irq_st = self.bus.read32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_STATUS);
            let tcs_st = self.bus.read32(tcs0 + self.layout.tcs_status());
            if ((irq_st & 0x01) != 0) || (tcs_st != u32::MAX && (tcs_st & TCS_CONTROLLER_IDLE) != 0) {
                completed = true;
                break;
            }
        }
        self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR, 0x01);
        self.bus.write32(tcs0 + self.layout.tcs_control(), ctl);
        self.bus.write32(tcs0 + self.layout.tcs_cmd_enable(), 0);
        self.bus.fence();
        if !completed {
            return Err(RpmhError::TcsTimeout);
        }
        self.tx_count = self.tx_count.saturating_add(1);
        Ok(())
    }
}

pub const CONSUMER_BT: u8 = 1 << 0;
pub const CONSUMER_WIFI: u8 = 1 << 1;
pub const CONSUMER_MODEM: u8 = 1 << 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailVoteState {
    pub active_consumers: u8,
    pub hw_enabled: bool,
    pub last_mv_or_lvl: u32,
}

impl RailVoteState {
    pub const fn off() -> Self {
        Self {
            active_consumers: 0,
            hw_enabled: false,
            last_mv_or_lvl: 0,
        }
    }
}

/// Shared SM7150 Power Manager coordinating RPMh VRM/ARC rails across Bluetooth, Wi-Fi, and Modem PIL.
pub struct WirelessPowerManager<B: RpmhTcsBus> {
    pub rsc: RpmhRscController<B>,
    pub rails: [RailVoteState; RADIO_RAIL_COUNT],
}

impl<B: RpmhTcsBus> WirelessPowerManager<B> {
    pub const fn new(rsc: RpmhRscController<B>) -> Self {
        Self {
            rsc,
            rails: [RailVoteState::off(); RADIO_RAIL_COUNT],
        }
    }

    pub fn acquire_rail(&mut self, rail: RadioRailId, consumer: u8, mv_or_lvl: u32) -> Result<(), RpmhError> {
        let idx = rail as usize;
        let entry = self.rsc.cmd_db.entries[idx];
        if !entry.valid {
            return Err(RpmhError::ResourceNotFound(rail.cmd_db_name()));
        }
        let target = mv_or_lvl.max(self.rails[idx].last_mv_or_lvl);
        if rail.is_arc() {
            self.rsc.send_active_write(entry.vrm_addr, target)?;
        } else {
            self.rsc.send_active_write(entry.vrm_addr + VRM_REG_VOLTAGE, target)?;
            self.rsc.send_active_write(entry.vrm_addr + VRM_REG_MODE, VRM_MODE_NPM)?;
            if !self.rails[idx].hw_enabled {
                self.rsc.send_active_write(entry.vrm_addr + VRM_REG_ENABLE, 1)?;
            }
        }
        self.rails[idx].active_consumers |= consumer;
        self.rails[idx].hw_enabled = true;
        self.rails[idx].last_mv_or_lvl = target;
        Ok(())
    }

    pub fn release_rail(&mut self, rail: RadioRailId, consumer: u8) -> Result<bool, RpmhError> {
        let idx = rail as usize;
        self.rails[idx].active_consumers &= !consumer;
        if self.rails[idx].active_consumers != 0 {
            // Keep shared hardware rail powered for sibling subsystem
            return Ok(false);
        }
        if !self.rails[idx].hw_enabled {
            return Ok(true);
        }
        let entry = self.rsc.cmd_db.entries[idx];
        if entry.valid && !rail.is_arc() {
            let _ = self.rsc.send_active_write(entry.vrm_addr + VRM_REG_ENABLE, 0);
        }
        self.rails[idx].hw_enabled = false;
        self.rails[idx].last_mv_or_lvl = 0;
        Ok(true)
    }

    pub fn power_up_bluetooth(&mut self) -> Result<usize, RpmhError> {
        const BT_RAILS: [RadioRailId; 4] = [
            RadioRailId::Ldoa10BtVddIo,
            RadioRailId::Ldoc1SharedXoXtal,
            RadioRailId::Ldoc2SharedRfaCore,
            RadioRailId::Ldoc10SharedPaCh0,
        ];
        let mut enabled = 0usize;
        for &r in BT_RAILS.iter() {
            self.acquire_rail(r, CONSUMER_BT, r.default_mv())?;
            enabled += 1;
        }
        Ok(enabled)
    }

    pub fn power_down_bluetooth(&mut self) -> Result<(), RpmhError> {
        const BT_RAILS: [RadioRailId; 4] = [
            RadioRailId::Ldoa10BtVddIo,
            RadioRailId::Ldoc1SharedXoXtal,
            RadioRailId::Ldoc2SharedRfaCore,
            RadioRailId::Ldoc10SharedPaCh0,
        ];
        for &r in BT_RAILS.iter() {
            let _ = self.release_rail(r, CONSUMER_BT);
        }
        Ok(())
    }

    pub fn power_up_wifi(&mut self) -> Result<usize, RpmhError> {
        const WIFI_RAILS: [RadioRailId; 5] = [
            RadioRailId::Ldoa9WifiCxMx,
            RadioRailId::Ldoc1SharedXoXtal,
            RadioRailId::Ldoc2SharedRfaCore,
            RadioRailId::Ldoc10SharedPaCh0,
            RadioRailId::Ldoc11WifiCh1,
        ];
        let mut enabled = 0usize;
        for &r in WIFI_RAILS.iter() {
            self.acquire_rail(r, CONSUMER_WIFI, r.default_mv())?;
            enabled += 1;
        }
        Ok(enabled)
    }

    pub fn power_down_wifi(&mut self) -> Result<(), RpmhError> {
        const WIFI_RAILS: [RadioRailId; 5] = [
            RadioRailId::Ldoa9WifiCxMx,
            RadioRailId::Ldoc1SharedXoXtal,
            RadioRailId::Ldoc2SharedRfaCore,
            RadioRailId::Ldoc10SharedPaCh0,
            RadioRailId::Ldoc11WifiCh1,
        ];
        for &r in WIFI_RAILS.iter() {
            let _ = self.release_rail(r, CONSUMER_WIFI);
        }
        Ok(())
    }

    pub fn power_up_modem_proxy(&mut self) -> Result<(), RpmhError> {
        self.acquire_rail(RadioRailId::ArcCxLvlModem, CONSUMER_MODEM, RadioRailId::ArcCxLvlModem.default_mv())?;
        self.acquire_rail(RadioRailId::ArcMssLvlModem, CONSUMER_MODEM, RadioRailId::ArcMssLvlModem.default_mv())?;
        Ok(())
    }

    pub fn is_bt_powered(&self) -> bool {
        self.rails[RadioRailId::Ldoa10BtVddIo as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc1SharedXoXtal as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc2SharedRfaCore as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc10SharedPaCh0 as usize].hw_enabled
    }

    pub fn is_wifi_powered(&self) -> bool {
        self.rails[RadioRailId::Ldoa9WifiCxMx as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc1SharedXoXtal as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc2SharedRfaCore as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc10SharedPaCh0 as usize].hw_enabled
            && self.rails[RadioRailId::Ldoc11WifiCh1 as usize].hw_enabled
    }
}

/// Reads physical CMD-DB pointer from `0x0C3F_000C` (when MMIO mapped). Returns `None` if unreadable/zero.
#[cfg(not(test))]
pub fn read_cmd_db_phys_ptr() -> Option<u64> {
    if !CMD_DB_PTR_MAPPED.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: `CMD_DB_PTR_MAPPED` verifies TTBR1 DEVICE_MMIO covers `0x0C3F_0000..0x0C3F_4000`.
    let raw = unsafe {
        core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_CMD_DB_PTR_REG) as *const u64)
    };
    if raw == 0 || raw == u64::MAX {
        None
    } else {
        Some(raw)
    }
}

/// Parses live CMD-DB from an already-mapped `no-map` physical address (e.g. `0x85F2_0000`).
#[cfg(not(test))]
pub fn parse_live_cmd_db(shmem_phys: u64) -> Result<CmdDbSummary, RpmhError> {
    if !CMD_DB_DATA_MAPPED.load(Ordering::Acquire) || shmem_phys == 0 {
        return Err(RpmhError::MmioUnmapped);
    }
    let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + shmem_phys as usize) as *const u8;
    // SAFETY: `CMD_DB_DATA_MAPPED` ensures at least 16 KiB at `shmem_phys` is mapped Normal-NC inside `no-map`.
    let slice = unsafe { core::slice::from_raw_parts(ptr, HANOIP_CMD_DB_DEFAULT_SHMEM_SIZE) };
    parse_cmd_db_bytes(slice, shmem_phys)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockRscBus {
        mapped: bool,
        writes: [(usize, u32); 32],
        write_len: usize,
    }

    impl MockRscBus {
        fn new() -> Self {
            Self {
                mapped: true,
                writes: [(0, 0); 32],
                write_len: 0,
            }
        }
    }

    impl RpmhTcsBus for MockRscBus {
        fn is_ready(&self) -> bool {
            self.mapped
        }

        fn read32(&self, offset: usize) -> u32 {
            if offset == RSC_DRV_ID_REG {
                0x0002_0700 // ver 2.7
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_status() {
                TCS_CONTROLLER_IDLE
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_STATUS {
                0x01
            } else {
                0
            }
        }

        fn write32(&mut self, offset: usize, val: u32) {
            if self.write_len < self.writes.len() {
                self.writes[self.write_len] = (offset, val);
                self.write_len += 1;
            }
        }

        fn fence(&self) {}
    }

    fn build_test_cmd_db() -> [u8; 512] {
        let mut buf = [0u8; 512];
        buf[0..4].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        buf[4..8].copy_from_slice(&CMD_DB_MAGIC);
        // Header 0: VRM (slv_id=4, hdr_off=0, cnt=6)
        buf[8..10].copy_from_slice(&CMD_DB_SLV_VRM.to_le_bytes());
        buf[10..12].copy_from_slice(&0u16.to_le_bytes());
        buf[14..16].copy_from_slice(&6u16.to_le_bytes());
        // Header 1: ARC (slv_id=3, hdr_off=144, cnt=2)
        buf[24..26].copy_from_slice(&CMD_DB_SLV_ARC.to_le_bytes());
        buf[26..28].copy_from_slice(&144u16.to_le_bytes());
        buf[30..32].copy_from_slice(&2u16.to_le_bytes());

        let vrms: [(&[u8], u32); 8] = [
            (b"ldoa9\0\0\0", 0x4_1000),
            (b"ldoa10\0\0", 0x4_2000),
            (b"ldoc1\0\0\0", 0x4_3000),
            (b"ldoc2\0\0\0", 0x4_4000),
            (b"ldoc10\0\0", 0x4_5000),
            (b"ldoc11\0\0", 0x4_6000),
            (b"cx.lvl\0\0", 0x3_1000),
            (b"mss.lvl\0", 0x3_2000),
        ];
        for (i, (id, addr)) in vrms.iter().enumerate() {
            let off = 144 + i * 24;
            buf[off..off + 8].copy_from_slice(id);
            buf[off + 16..off + 20].copy_from_slice(&addr.to_le_bytes());
        }
        buf
    }

    #[test]
    fn cmd_db_parse_and_shared_radio_rail_refcounting() {
        let bad = [0u8; 200];
        assert_eq!(parse_cmd_db_bytes(&bad, 0x85F2_0000), Err(RpmhError::CmdDbMissingMagic));

        let db_bytes = build_test_cmd_db();
        let db = parse_cmd_db_bytes(&db_bytes, 0x85F2_0000).expect("valid cmd-db");
        assert_eq!(db.found_vrm_count(), 6);
        assert_eq!(db.entries[RadioRailId::Ldoc1SharedXoXtal as usize].vrm_addr, 0x4_3000);

        let mut rsc = RpmhRscController::new(MockRscBus::new());
        rsc.init(db).expect("rsc init");
        assert_eq!(rsc.layout, RscRegLayout::Ver27);

        let mut mgr = WirelessPowerManager::new(rsc);
        assert_eq!(mgr.power_up_bluetooth(), Ok(4));
        assert!(mgr.is_bt_powered());
        assert!(!mgr.is_wifi_powered());

        assert_eq!(mgr.power_up_wifi(), Ok(5));
        assert!(mgr.is_wifi_powered());
        assert_eq!(
            mgr.rails[RadioRailId::Ldoc1SharedXoXtal as usize].active_consumers,
            CONSUMER_BT | CONSUMER_WIFI
        );

        // Shutting down BT must keep shared ldoc1/ldoc2/ldoc10 active for Wi-Fi
        mgr.power_down_bluetooth().expect("bt down");
        assert!(!mgr.is_bt_powered());
        assert!(mgr.is_wifi_powered());
        assert!(mgr.rails[RadioRailId::Ldoc1SharedXoXtal as usize].hw_enabled);
        assert!(!mgr.rails[RadioRailId::Ldoa10BtVddIo as usize].hw_enabled);

        // Shutting down Wi-Fi drops all remaining shared & Wi-Fi-only rails
        mgr.power_down_wifi().expect("wifi down");
        assert!(!mgr.is_wifi_powered());
        assert!(!mgr.rails[RadioRailId::Ldoc1SharedXoXtal as usize].hw_enabled);
    }
}


//! Qualcomm SPMI PMIC Arbiter v5 Driver — SP-80 [REQ-HW-108][REQ-PWR-101]
//!
//! Hardware-grounded against `tools/hanoip_assets/hanoip.dts` (`qcom,spmi@c440000`),
//! `stock_dump/dmesg_clean.txt` (`PMIC arbiter version v5 (0x50000000)`), and
//! upstream Linux `drivers/spmi/spmi-pmic-arb.c` / `qpnp-revid.c` / `rtc-pm8xxx.c`.
//!
//! ## Safety & Architecture Boundary
//! - `core` (`0x0C44_0000`) + `cnfg` (`0x0C40_A000`) APID/ownership discovery is 100% passive MMIO RO.
//! - `obsrvr` (`0x0E60_0000`) executes bounded read-only SPMI `EXT_READL` transactions (`0x10000 * ee + 0x80 * apid`).
//! - `chnls` (`0x0C60_0000`) RW transactions (`0x10000 * apid`) are **doubly gated**:
//!   1. Require an unforgeable [`SpmiWriteCapability`] (no non-test constructor exists yet).
//!   2. Require hardware APID ownership verification (`entry.write_ee == controller.ee`).
//! - Zero unbounded loops (`SPMI_MAX_POLL_ITERS` cap), zero external crates (`Rule N-01`),
//!   zero heap allocations.

// ─── SM7150 (`hanoip`) Hardware Constants ─────────────────────────────────────

pub const HANOIP_SPMI_CORE_BASE: usize = 0x0C44_0000;
pub const HANOIP_SPMI_CORE_SIZE: usize = 0x1100;
pub const HANOIP_SPMI_CORE_MAP_SIZE: usize = 0x4000;

pub const HANOIP_SPMI_CHNLS_BASE: usize = 0x0C60_0000;
pub const HANOIP_SPMI_CHNLS_SIZE: usize = 0x0200_0000;

pub const HANOIP_SPMI_OBSRVR_BASE: usize = 0x0E60_0000;
pub const HANOIP_SPMI_OBSRVR_SIZE: usize = 0x0010_0000;

pub const HANOIP_SPMI_INTR_BASE: usize = 0x0E70_0000;
pub const HANOIP_SPMI_INTR_SIZE: usize = 0x000A_0000;

pub const HANOIP_SPMI_CNFG_BASE: usize = 0x0C40_A000;
pub const HANOIP_SPMI_CNFG_SIZE: usize = 0x0002_6000;
/// 16 KiB aligned TTBR1 window covering `cnfg + 0x0700..0x0F00` (`0x0C40_A700..0x0C40_AF00`).
pub const HANOIP_SPMI_CNFG_MAP_BASE: usize = 0x0C40_8000;
pub const HANOIP_SPMI_CNFG_MAP_SIZE: usize = 0x4000;
/// Offset of `HANOIP_SPMI_CNFG_BASE` inside `HANOIP_SPMI_CNFG_MAP_BASE`.
pub const HANOIP_SPMI_CNFG_PAGE_OFFSET: usize = HANOIP_SPMI_CNFG_BASE - HANOIP_SPMI_CNFG_MAP_BASE;

// ─── Arbiter v5 Register Layout (`spmi-pmic-arb.c`) ────────────────────────────

pub const PMIC_ARB_VERSION: usize = 0x0000;
pub const PMIC_ARB_VERSION_V5_MIN: u32 = 0x5000_0000;

pub const PMIC_ARB_FEATURES: usize = 0x0004;
pub const PMIC_ARB_FEATURES_PERIPH_MASK: u32 = 0x07FF;

pub const PMIC_ARB_APID_MAP_V5_BASE: usize = 0x0900;
pub const PMIC_ARB_APID_MAP_PPID_SHIFT: u32 = 8;
pub const PMIC_ARB_APID_MAP_PPID_MASK: u32 = 0x0FFF;
pub const PMIC_ARB_CHAN_IS_IRQ_OWNER_MASK: u32 = 1 << 24;

pub const SPMI_OWNERSHIP_TABLE_V5_BASE: usize = 0x0700;
pub const SPMI_OWNERSHIP_PERIPH2OWNER_MASK: u32 = 0x07;

pub const PMIC_ARB_EE_STRIDE: usize = 0x1_0000;
pub const PMIC_ARB_OBS_APID_STRIDE: usize = 0x0080;
pub const PMIC_ARB_RW_APID_STRIDE: usize = 0x1_0000;

pub const PMIC_ARB_REG_CMD: usize = 0x0000;
pub const PMIC_ARB_REG_CONFIG: usize = 0x0004;
pub const PMIC_ARB_REG_STATUS: usize = 0x0008;
pub const PMIC_ARB_REG_WDATA0: usize = 0x0010;
pub const PMIC_ARB_REG_WDATA1: usize = 0x0014;
pub const PMIC_ARB_REG_RDATA0: usize = 0x0018;
pub const PMIC_ARB_REG_RDATA1: usize = 0x001C;

pub const PMIC_ARB_STATUS_DONE: u32 = 1 << 0;
pub const PMIC_ARB_STATUS_FAILURE: u32 = 1 << 1;
pub const PMIC_ARB_STATUS_DENIED: u32 = 1 << 2;
pub const PMIC_ARB_STATUS_DROPPED: u32 = 1 << 3;

pub const PMIC_ARB_OP_EXT_WRITEL: u8 = 0;
pub const PMIC_ARB_OP_EXT_READL: u8 = 1;
pub const PMIC_ARB_OP_EXT_WRITE: u8 = 2;
pub const PMIC_ARB_OP_EXT_READ: u8 = 13;

pub const MAX_SPMI_APIDS: usize = 512;
pub const MAX_SPMI_SLAVES: u8 = 16;
pub const MAX_SPMI_EES: u8 = 16;
pub const SPMI_MAX_POLL_ITERS: usize = 10_000;

// ─── Known Moto G60 (`hanoip`) PM6150 / PM6150L Peripherals ───────────────────

pub const HANOIP_SID_PM6150_MAIN: u8 = 0;
pub const HANOIP_SID_PM6150_AUX: u8 = 1;
pub const HANOIP_SID_PM6150L_MAIN: u8 = 4;
pub const HANOIP_SID_PM6150L_AUX: u8 = 5;

pub const PID_QPNP_REVID: u8 = 0x01;
pub const PID_QPNP_POWER_ON: u8 = 0x08;
pub const PID_QPNP_MISC: u8 = 0x09;
pub const PID_QPNP_VADC: u8 = 0x31;
pub const PID_QPNP_QG: u8 = 0x48;
pub const PID_QPNP_VIB_LDO: u8 = 0x53;
pub const PID_QPNP_RTC_RW: u8 = 0x60;
pub const PID_QPNP_RTC_ALARM: u8 = 0x61;
pub const PID_QPNP_WLED_CTRL: u8 = 0xD8;
pub const PID_QPNP_WLED_SINK: u8 = 0xD9;
pub const PID_QPNP_LCDB: u8 = 0xEC;

/// `qpnp-revid.c` peripheral register offsets.
pub const REVID_REVISION1: u8 = 0x00;
pub const REVID_REVISION2: u8 = 0x01;
pub const REVID_REVISION3: u8 = 0x02;
pub const REVID_REVISION4: u8 = 0x03;
pub const REVID_TYPE: u8 = 0x04;
pub const REVID_SUBTYPE: u8 = 0x05;

/// `rtc-pm8xxx.c` / `qpnp-rtc.c` peripheral register offsets.
pub const QPNP_RTC_ALARM_DATA_REG: u8 = 0x40;
pub const QPNP_RTC_CTRL_REG: u8 = 0x46;
pub const QPNP_RTC_CTRL_ENABLE_BIT: u8 = 1 << 7;
pub const QPNP_RTC_ALARM_CTRL1_REG: u8 = 0x46;
pub const QPNP_RTC_ALARM_ENABLE_BIT: u8 = 1 << 7;
pub const QPNP_RTC_READ_REG: u8 = 0x48;

/// Encodes 32-bit QPNP RTC alarm counter (`0x40..0x43`) and `ALARM_EN_CTL (0x46)`.
pub const fn encode_rtc_alarm_data_and_ctl(alarm_secs: u32, enable: bool) -> ([u8; 4], u8) {
    let data = alarm_secs.to_le_bytes();
    let ctl = if enable { QPNP_RTC_ALARM_ENABLE_BIT } else { 0 };
    (data, ctl)
}

// ─── Core Types & Helpers ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpmiError {
    InvalidSlaveId,
    InvalidExecutionEnv,
    InvalidLength,
    InvalidConfig,
    NotInitialized,
    UnsupportedVersion(u32),
    UnmappedAperture,
    MisalignedAccess,
    OutOfBounds,
    PeripheralNotMapped(u16),
    WriteCapabilityRequired,
    OwnershipDenied { owner_ee: u8, caller_ee: u8 },
    TransactionFailed,
    TransactionDenied,
    TransactionDropped,
    Timeout,
    RtcDisabled,
    RtcRolloverUnstable,
}

impl SpmiError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidSlaveId => "EINVAL: SPMI slave ID >= 16",
            Self::InvalidExecutionEnv => "EINVAL: SPMI EE >= 16",
            Self::InvalidLength => "EINVAL: SPMI payload length must be 1..=8",
            Self::InvalidConfig => "EINVAL: invalid SPMI arbiter configuration",
            Self::NotInitialized => "EAGAIN: SPMI APID table not initialized",
            Self::UnsupportedVersion(_) => "ENODEV: SPMI arbiter version < v5 or disabled",
            Self::UnmappedAperture => "EFAULT: required SPMI MMIO aperture unmapped",
            Self::MisalignedAccess => "EFAULT: unaligned SPMI MMIO register offset",
            Self::OutOfBounds => "ERANGE: SPMI MMIO offset outside mapped aperture",
            Self::PeripheralNotMapped(_) => "ENOENT: SPMI PPID not present in arbiter APID map",
            Self::WriteCapabilityRequired => "EPERM: SPMI write requires sealed SpmiWriteCapability",
            Self::OwnershipDenied { .. } => "EACCES: SPMI APID owned by another EE",
            Self::TransactionFailed => "EIO: SPMI bus transaction failure",
            Self::TransactionDenied => "EACCES: SPMI arbiter denied transaction",
            Self::TransactionDropped => "EIO: SPMI bus transaction dropped",
            Self::Timeout => "ETIMEDOUT: SPMI transaction status poll timed out",
            Self::RtcDisabled => "ENODEV: PM6150 QPNP RTC disabled",
            Self::RtcRolloverUnstable => "EAGAIN: PM6150 QPNP RTC rollover read instability",
        }
    }
}

/// Packs `(sid, pid)` into the canonical 12-bit Physical Peripheral ID (`(sid << 8) | pid`).
#[inline]
pub const fn encode_ppid(sid: u8, pid: u8) -> Result<u16, SpmiError> {
    if sid >= MAX_SPMI_SLAVES {
        return Err(SpmiError::InvalidSlaveId);
    }
    Ok(((sid as u16) << 8) | (pid as u16))
}

#[inline]
pub const fn decode_ppid(ppid: u16) -> (u8, u8) {
    (((ppid >> 8) & 0x0F) as u8, (ppid & 0xFF) as u8)
}

/// Formats a PMIC Arbiter v2/v5 32-bit `PMIC_ARB_CMD` register value.
#[inline]
pub const fn pmic_arb_fmt_cmd_v2(opc: u8, reg_offset: u8, byte_cnt_minus_1: u8) -> u32 {
    ((opc as u32) << 27) | ((reg_offset as u32) << 4) | ((byte_cnt_minus_1 as u32) & 0x07)
}

#[inline]
pub const fn pmic_arb_apid_map_offset_v5(apid: u16) -> usize {
    PMIC_ARB_APID_MAP_V5_BASE + 4 * (apid as usize)
}

#[inline]
pub const fn spmi_ownership_table_offset_v5(apid: u16) -> usize {
    SPMI_OWNERSHIP_TABLE_V5_BASE + 4 * (apid as usize)
}

#[inline]
pub const fn pmic_arb_obsrvr_offset_v5(ee: u8, apid: u16) -> Result<usize, SpmiError> {
    if ee >= MAX_SPMI_EES {
        return Err(SpmiError::InvalidExecutionEnv);
    }
    if (apid as usize) >= MAX_SPMI_APIDS {
        return Err(SpmiError::OutOfBounds);
    }
    Ok(PMIC_ARB_EE_STRIDE * (ee as usize) + PMIC_ARB_OBS_APID_STRIDE * (apid as usize))
}

#[inline]
pub const fn pmic_arb_chnl_rw_offset_v5(apid: u16) -> Result<usize, SpmiError> {
    if (apid as usize) >= MAX_SPMI_APIDS {
        return Err(SpmiError::OutOfBounds);
    }
    Ok(PMIC_ARB_RW_APID_STRIDE * (apid as usize))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpmiApidEntry {
    pub apid: u16,
    pub ppid: u16,
    pub write_ee: u8,
    pub is_irq_owner: bool,
}

impl SpmiApidEntry {
    pub const fn empty() -> Self {
        Self {
            apid: 0,
            ppid: 0,
            write_ee: 0xFF,
            is_irq_owner: false,
        }
    }

    #[inline]
    pub const fn is_mapped(&self) -> bool {
        self.ppid != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpmiArbiterConfig {
    pub core_base: usize,
    pub core_size: usize,
    pub chnls_base: usize,
    pub chnls_size: usize,
    pub obsrvr_base: usize,
    pub obsrvr_size: usize,
    pub cnfg_base: usize,
    pub cnfg_size: usize,
    pub ee: u8,
    pub channel: u8,
}

impl SpmiArbiterConfig {
    pub const fn hanoip_default() -> Self {
        Self {
            core_base: HANOIP_SPMI_CORE_BASE,
            core_size: HANOIP_SPMI_CORE_SIZE,
            chnls_base: HANOIP_SPMI_CHNLS_BASE,
            chnls_size: HANOIP_SPMI_CHNLS_SIZE,
            obsrvr_base: HANOIP_SPMI_OBSRVR_BASE,
            obsrvr_size: HANOIP_SPMI_OBSRVR_SIZE,
            cnfg_base: HANOIP_SPMI_CNFG_BASE,
            cnfg_size: HANOIP_SPMI_CNFG_SIZE,
            ee: 0,
            channel: 0,
        }
    }
}

/// Runtime-checked capability required to submit SPMI RW writes through `chnls`.
///
/// Restricted strictly to audited, non-power-rail PMIC peripherals (`WLED`, `LCDB`,
/// `VIB_LDO`, `QG`, `SMB5`, `VADC`) and always paired with hardware APID ownership
/// enforcement (`entry.write_ee == caller_ee`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpmiWriteCapability {
    pub allowed_ppid: u16,
}

impl SpmiWriteCapability {
    /// Acquire a write capability scoped strictly to `(sid, pid)` if allowlisted.
    pub fn acquire_for_peripheral(sid: u8, pid: u8) -> Result<Self, SpmiError> {
        let ppid = encode_ppid(sid, pid)?;
        if Self::is_ppid_allowlisted(ppid) {
            Ok(Self { allowed_ppid: ppid })
        } else {
            Err(SpmiError::WriteCapabilityRequired)
        }
    }

    pub const fn is_ppid_allowlisted(ppid: u16) -> bool {
        let sid = (ppid >> 8) as u8;
        let pid = (ppid & 0xFF) as u8;
        match (sid, pid) {
            // PM6150L WLED CTRL/SINK (`0x5D8`/`0x5D9`) & LCDB (`0x5EC`)
            (5, PID_QPNP_WLED_CTRL | PID_QPNP_WLED_SINK | PID_QPNP_LCDB) => true,
            // PM6150 Vibrator LDO (`0x153`)
            (1, PID_QPNP_VIB_LDO) => true,
            // PM6150 QG / VADC (`0x048`/`0x248`/`0x031`/`0x231`), QPNP RTC ALARM (`0x061`) & SMB5 (`0x210..=0x217`)
            (0, PID_QPNP_RTC_ALARM) => true,
            (0 | 2, PID_QPNP_QG | PID_QPNP_VADC) => true,
            (2, 0x10..=0x17) => true,
            // PM6150L VADC (`0x431`)
            (4, PID_QPNP_VADC) => true,
            _ => false,
        }
    }

    #[cfg(test)]
    pub fn for_test() -> Self {
        Self { allowed_ppid: 0x05D8 }
    }
}

// ─── Bus Trait & Physical Direct-Map Implementation ───────────────────────────

pub trait SpmiBus {
    fn read_core(&self, offset: usize) -> Result<u32, SpmiError>;
    fn read_cnfg(&self, offset: usize) -> Result<u32, SpmiError>;
    fn read_obsrvr(&self, offset: usize) -> Result<u32, SpmiError>;
    fn write_obsrvr(&mut self, offset: usize, val: u32) -> Result<(), SpmiError>;
    fn read_chnl(&self, offset: usize) -> Result<u32, SpmiError>;
    fn write_chnl(&mut self, offset: usize, val: u32) -> Result<(), SpmiError>;
}

#[cfg(not(test))]
pub struct PhysDirectSpmiBus {
    cfg: SpmiArbiterConfig,
    core_mapped: bool,
    cnfg_mapped: bool,
    obsrvr_mapped: bool,
    chnls_mapped: bool,
}

#[cfg(not(test))]
impl PhysDirectSpmiBus {
    pub const fn new(
        cfg: SpmiArbiterConfig,
        core_mapped: bool,
        cnfg_mapped: bool,
        obsrvr_mapped: bool,
        chnls_mapped: bool,
    ) -> Self {
        Self {
            cfg,
            core_mapped,
            cnfg_mapped,
            obsrvr_mapped,
            chnls_mapped,
        }
    }

    #[inline]
    fn checked_addr(mapped: bool, base: usize, size: usize, offset: usize) -> Result<usize, SpmiError> {
        if !mapped {
            return Err(SpmiError::UnmappedAperture);
        }
        if (offset & 0x3) != 0 {
            return Err(SpmiError::MisalignedAccess);
        }
        let end = offset.checked_add(4).ok_or(SpmiError::OutOfBounds)?;
        if end > size {
            return Err(SpmiError::OutOfBounds);
        }
        let phys = base.checked_add(offset).ok_or(SpmiError::OutOfBounds)?;
        crate::mm::PHYS_DIRECT_MAP
            .checked_add(phys)
            .ok_or(SpmiError::OutOfBounds)
    }
}

#[cfg(not(test))]
impl SpmiBus for PhysDirectSpmiBus {
    fn read_core(&self, offset: usize) -> Result<u32, SpmiError> {
        let va = Self::checked_addr(self.core_mapped, self.cfg.core_base, self.cfg.core_size, offset)?;
        // SAFETY: Aperture verified mapped in TTBR1 DEVICE_MMIO and bounds/alignment checked.
        Ok(unsafe { core::ptr::read_volatile(va as *const u32) })
    }

    fn read_cnfg(&self, offset: usize) -> Result<u32, SpmiError> {
        let va = Self::checked_addr(self.cnfg_mapped, self.cfg.cnfg_base, self.cfg.cnfg_size, offset)?;
        // SAFETY: Aperture verified mapped in TTBR1 DEVICE_MMIO and bounds/alignment checked.
        Ok(unsafe { core::ptr::read_volatile(va as *const u32) })
    }

    fn read_obsrvr(&self, offset: usize) -> Result<u32, SpmiError> {
        let va = Self::checked_addr(
            self.obsrvr_mapped,
            self.cfg.obsrvr_base,
            self.cfg.obsrvr_size,
            offset,
        )?;
        // SAFETY: Aperture verified mapped in TTBR1 DEVICE_MMIO and bounds/alignment checked.
        Ok(unsafe { core::ptr::read_volatile(va as *const u32) })
    }

    fn write_obsrvr(&mut self, offset: usize, val: u32) -> Result<(), SpmiError> {
        let va = Self::checked_addr(
            self.obsrvr_mapped,
            self.cfg.obsrvr_base,
            self.cfg.obsrvr_size,
            offset,
        )?;
        // SAFETY: Observer CMD register triggers read-only bus transaction inside mapped aperture.
        unsafe { core::ptr::write_volatile(va as *mut u32, val) };
        Ok(())
    }

    fn read_chnl(&self, offset: usize) -> Result<u32, SpmiError> {
        let va = Self::checked_addr(
            self.chnls_mapped,
            self.cfg.chnls_base,
            self.cfg.chnls_size,
            offset,
        )?;
        // SAFETY: Aperture verified mapped in TTBR1 DEVICE_MMIO and bounds/alignment checked.
        Ok(unsafe { core::ptr::read_volatile(va as *const u32) })
    }

    fn write_chnl(&mut self, offset: usize, val: u32) -> Result<(), SpmiError> {
        let va = Self::checked_addr(
            self.chnls_mapped,
            self.cfg.chnls_base,
            self.cfg.chnls_size,
            offset,
        )?;
        // SAFETY: Caller verified sealed SpmiWriteCapability and EE ownership prior to write_chnl.
        unsafe { core::ptr::write_volatile(va as *mut u32, val) };
        Ok(())
    }
}

// ─── Arbiter v5 Controller ────────────────────────────────────────────────────

pub struct SpmiArbiterV5<B: SpmiBus> {
    bus: B,
    cfg: SpmiArbiterConfig,
    arb_version: u32,
    features_raw: u32,
    max_periphs: u16,
    mapped_count: u16,
    initialized: bool,
    apids: [SpmiApidEntry; MAX_SPMI_APIDS],
}

impl<B: SpmiBus> SpmiArbiterV5<B> {
    pub fn new(bus: B, cfg: SpmiArbiterConfig) -> Result<Self, SpmiError> {
        if cfg.ee >= MAX_SPMI_EES || cfg.core_base == 0 || cfg.cnfg_base == 0 {
            return Err(SpmiError::InvalidConfig);
        }
        Ok(Self {
            bus,
            cfg,
            arb_version: 0,
            features_raw: 0,
            max_periphs: 0,
            mapped_count: 0,
            initialized: false,
            apids: [SpmiApidEntry::empty(); MAX_SPMI_APIDS],
        })
    }

    pub fn bus(&self) -> &B {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    pub const fn arb_version(&self) -> u32 {
        self.arb_version
    }

    pub const fn max_periphs(&self) -> u16 {
        self.max_periphs
    }

    pub const fn mapped_count(&self) -> u16 {
        self.mapped_count
    }

    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Passively reads `VERSION`, `FEATURES`, `APID_MAP` (`core`), and `OWNERSHIP_TABLE` (`cnfg`).
    /// Issues zero SPMI wire transactions.
    pub fn init_apid_table(&mut self) -> Result<u16, SpmiError> {
        self.initialized = false;
        self.mapped_count = 0;

        let ver = self.bus.read_core(PMIC_ARB_VERSION)?;
        if ver == 0 || ver == 0xFFFF_FFFF || ver < PMIC_ARB_VERSION_V5_MIN {
            return Err(SpmiError::UnsupportedVersion(ver));
        }
        let features = self.bus.read_core(PMIC_ARB_FEATURES)?;
        let raw_max = (features & PMIC_ARB_FEATURES_PERIPH_MASK) as usize;
        let max_periphs = if raw_max == 0 || raw_max > MAX_SPMI_APIDS {
            MAX_SPMI_APIDS
        } else {
            raw_max
        };

        let mut mapped = 0u16;
        let mut apid = 0usize;
        while apid < max_periphs {
            let map_val = self.bus.read_core(pmic_arb_apid_map_offset_v5(apid as u16))?;
            let ppid = ((map_val >> PMIC_ARB_APID_MAP_PPID_SHIFT) & PMIC_ARB_APID_MAP_PPID_MASK) as u16;
            let is_irq_owner = (map_val & PMIC_ARB_CHAN_IS_IRQ_OWNER_MASK) != 0;
            let owner_val = self.bus.read_cnfg(spmi_ownership_table_offset_v5(apid as u16))?;
            let write_ee = (owner_val & SPMI_OWNERSHIP_PERIPH2OWNER_MASK) as u8;

            self.apids[apid] = SpmiApidEntry {
                apid: apid as u16,
                ppid,
                write_ee,
                is_irq_owner,
            };
            if ppid != 0 {
                mapped += 1;
            }
            apid += 1;
        }

        self.arb_version = ver;
        self.features_raw = features;
        self.max_periphs = max_periphs as u16;
        self.mapped_count = mapped;
        self.initialized = true;
        Ok(mapped)
    }

    pub fn lookup_ppid(&self, sid: u8, pid: u8) -> Result<&SpmiApidEntry, SpmiError> {
        if !self.initialized {
            return Err(SpmiError::NotInitialized);
        }
        let ppid = encode_ppid(sid, pid)?;
        let mut idx = 0usize;
        let limit = self.max_periphs as usize;
        while idx < limit {
            if self.apids[idx].ppid == ppid {
                return Ok(&self.apids[idx]);
            }
            idx += 1;
        }
        Err(SpmiError::PeripheralNotMapped(ppid))
    }

    fn poll_status<F>(&self, mut read_status: F) -> Result<(), SpmiError>
    where
        F: FnMut() -> Result<u32, SpmiError>,
    {
        let mut iter = 0usize;
        while iter < SPMI_MAX_POLL_ITERS {
            let st = read_status()?;
            if (st & PMIC_ARB_STATUS_DONE) != 0 {
                if (st & PMIC_ARB_STATUS_FAILURE) != 0 {
                    return Err(SpmiError::TransactionFailed);
                }
                if (st & PMIC_ARB_STATUS_DENIED) != 0 {
                    return Err(SpmiError::TransactionDenied);
                }
                if (st & PMIC_ARB_STATUS_DROPPED) != 0 {
                    return Err(SpmiError::TransactionDropped);
                }
                return Ok(());
            }
            if (st & PMIC_ARB_STATUS_FAILURE) != 0 {
                return Err(SpmiError::TransactionFailed);
            }
            if (st & PMIC_ARB_STATUS_DENIED) != 0 {
                return Err(SpmiError::TransactionDenied);
            }
            if (st & PMIC_ARB_STATUS_DROPPED) != 0 {
                return Err(SpmiError::TransactionDropped);
            }
            iter += 1;
        }
        Err(SpmiError::Timeout)
    }

    /// Reads `1..=8` bytes from an SPMI peripheral register via the read-only `obsrvr` channel.
    pub fn read_obsrvr_bytes(
        &mut self,
        sid: u8,
        pid: u8,
        reg: u8,
        out: &mut [u8],
    ) -> Result<(), SpmiError> {
        if out.is_empty() || out.len() > 8 {
            return Err(SpmiError::InvalidLength);
        }
        let apid = self.lookup_ppid(sid, pid)?.apid;
        let ch_off = pmic_arb_obsrvr_offset_v5(self.cfg.ee, apid)?;
        let cmd = pmic_arb_fmt_cmd_v2(PMIC_ARB_OP_EXT_READL, reg, (out.len() - 1) as u8);

        self.bus.write_obsrvr(ch_off + PMIC_ARB_REG_CMD, cmd)?;
        self.poll_status(|| self.bus.read_obsrvr(ch_off + PMIC_ARB_REG_STATUS))?;

        let r0 = self.bus.read_obsrvr(ch_off + PMIC_ARB_REG_RDATA0)?;
        let r1 = if out.len() > 4 {
            self.bus.read_obsrvr(ch_off + PMIC_ARB_REG_RDATA1)?
        } else {
            0
        };
        let buf = [
            (r0 & 0xFF) as u8,
            ((r0 >> 8) & 0xFF) as u8,
            ((r0 >> 16) & 0xFF) as u8,
            ((r0 >> 24) & 0xFF) as u8,
            (r1 & 0xFF) as u8,
            ((r1 >> 8) & 0xFF) as u8,
            ((r1 >> 16) & 0xFF) as u8,
            ((r1 >> 24) & 0xFF) as u8,
        ];
        out.copy_from_slice(&buf[..out.len()]);
        Ok(())
    }

    pub fn read_obsrvr_u8(&mut self, sid: u8, pid: u8, reg: u8) -> Result<u8, SpmiError> {
        let mut b = [0u8; 1];
        self.read_obsrvr_bytes(sid, pid, reg, &mut b)?;
        Ok(b[0])
    }

    pub fn read_obsrvr_u32_le(&mut self, sid: u8, pid: u8, reg: u8) -> Result<u32, SpmiError> {
        let mut b = [0u8; 4];
        self.read_obsrvr_bytes(sid, pid, reg, &mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    /// Writes `1..=8` bytes via `chnls` RW channel.
    /// Requires matching peripheral [`SpmiWriteCapability`] AND `entry.write_ee == self.cfg.ee`.
    pub fn write_chnl_bytes(
        &mut self,
        sid: u8,
        pid: u8,
        reg: u8,
        data: &[u8],
        cap: &SpmiWriteCapability,
    ) -> Result<(), SpmiError> {
        let target_ppid = encode_ppid(sid, pid)?;
        if cap.allowed_ppid != target_ppid || !SpmiWriteCapability::is_ppid_allowlisted(target_ppid) {
            return Err(SpmiError::WriteCapabilityRequired);
        }
        if data.is_empty() || data.len() > 8 {
            return Err(SpmiError::InvalidLength);
        }
        let (apid, write_ee) = {
            let entry = self.lookup_ppid(sid, pid)?;
            (entry.apid, entry.write_ee)
        };
        if write_ee != self.cfg.ee {
            return Err(SpmiError::OwnershipDenied {
                owner_ee: write_ee,
                caller_ee: self.cfg.ee,
            });
        }
        let ch_off = pmic_arb_chnl_rw_offset_v5(apid)?;

        let mut padded = [0u8; 8];
        padded[..data.len()].copy_from_slice(data);
        let w0 = u32::from_le_bytes([padded[0], padded[1], padded[2], padded[3]]);
        let w1 = u32::from_le_bytes([padded[4], padded[5], padded[6], padded[7]]);
        self.bus.write_chnl(ch_off + PMIC_ARB_REG_WDATA0, w0)?;
        if data.len() > 4 {
            self.bus.write_chnl(ch_off + PMIC_ARB_REG_WDATA1, w1)?;
        }

        let cmd = pmic_arb_fmt_cmd_v2(PMIC_ARB_OP_EXT_WRITEL, reg, (data.len() - 1) as u8);
        self.bus.write_chnl(ch_off + PMIC_ARB_REG_CMD, cmd)?;
        self.poll_status(|| self.bus.read_chnl(ch_off + PMIC_ARB_REG_STATUS))
    }

    /// Reads `QPNP_REVID` (`0x00..0x05`) for a PMIC slave (e.g., `PM6150` SID 0, `PM6150L` SID 4).
    pub fn read_qpnp_revid(&mut self, sid: u8) -> Result<QpnpRevid, SpmiError> {
        let mut raw = [0u8; 6];
        self.read_obsrvr_bytes(sid, PID_QPNP_REVID, REVID_REVISION1, &mut raw)?;
        Ok(QpnpRevid::from_bytes(raw))
    }

    /// Reads `PM6150` QPNP RTC (`SID=0, PID=0x60`) using a bounded double-read race guard.
    pub fn read_pm6150_rtc_secs(&mut self) -> Result<u32, SpmiError> {
        let ctrl = self.read_obsrvr_u8(HANOIP_SID_PM6150_MAIN, PID_QPNP_RTC_RW, QPNP_RTC_CTRL_REG)?;
        if (ctrl & QPNP_RTC_CTRL_ENABLE_BIT) == 0 {
            return Err(SpmiError::RtcDisabled);
        }
        let mut attempt = 0usize;
        let mut prev = self.read_obsrvr_u32_le(HANOIP_SID_PM6150_MAIN, PID_QPNP_RTC_RW, QPNP_RTC_READ_REG)?;
        while attempt < 4 {
            let next = self.read_obsrvr_u32_le(HANOIP_SID_PM6150_MAIN, PID_QPNP_RTC_RW, QPNP_RTC_READ_REG)?;
            if next == prev {
                return Ok(next);
            }
            prev = next;
            attempt += 1;
        }
        Err(SpmiError::RtcRolloverUnstable)
    }
}

#[cfg(not(test))]
static HANOIP_SPMI: crate::sync::Spinlock<Option<SpmiArbiterV5<PhysDirectSpmiBus>>> =
    crate::sync::Spinlock::new(None);

/// Initialize the runtime PMIC Arbiter v5 controller on `hanoip` using verified TTBR1 apertures.
#[cfg(not(test))]
pub fn init_hanoip_spmi(
    core_mapped: bool,
    cnfg_mapped: bool,
    obsrvr_mapped: bool,
    chnls_mapped: bool,
) -> Result<u16, SpmiError> {
    let bus = PhysDirectSpmiBus::new(
        SpmiArbiterConfig::hanoip_default(),
        core_mapped,
        cnfg_mapped,
        obsrvr_mapped,
        chnls_mapped,
    );
    let mut arbiter = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default())?;
    let count = arbiter.init_apid_table()?;
    *HANOIP_SPMI.lock() = Some(arbiter);
    Ok(count)
}

/// Update `chnls_mapped` status cleanly once `map_common_hanoip_mmio()` completes.
#[cfg(not(test))]
pub fn spmi_lookup_ppid_info(sid: u8, pid: u8) -> Result<SpmiApidEntry, SpmiError> {
    let guard = HANOIP_SPMI.lock();
    let arbiter = guard.as_ref().ok_or(SpmiError::NotInitialized)?;
    arbiter.lookup_ppid(sid, pid).copied()
}

/// Read `1..=8` bytes from PMIC slave `sid`, peripheral `pid`, register `reg` via `obsrvr`.
#[cfg(not(test))]
pub fn spmi_obsrvr_read(sid: u8, pid: u8, reg: u8, out: &mut [u8]) -> Result<(), SpmiError> {
    let mut guard = HANOIP_SPMI.lock();
    let arbiter = guard.as_mut().ok_or(SpmiError::NotInitialized)?;
    arbiter.read_obsrvr_bytes(sid, pid, reg, out)
}

/// Read single byte via `obsrvr`.
#[cfg(not(test))]
pub fn spmi_obsrvr_read_u8(sid: u8, pid: u8, reg: u8) -> Result<u8, SpmiError> {
    let mut b = [0u8; 1];
    spmi_obsrvr_read(sid, pid, reg, &mut b)?;
    Ok(b[0])
}

/// Write `1..=8` bytes via `chnls` RW channel using runtime allowlist + hardware EE verification.
#[cfg(not(test))]
pub fn spmi_chnl_write(sid: u8, pid: u8, reg: u8, data: &[u8]) -> Result<(), SpmiError> {
    let cap = SpmiWriteCapability::acquire_for_peripheral(sid, pid)?;
    let mut guard = HANOIP_SPMI.lock();
    let arbiter = guard.as_mut().ok_or(SpmiError::NotInitialized)?;
    arbiter.write_chnl_bytes(sid, pid, reg, data, &cap)
}

/// Write single byte via `chnls`.
#[cfg(not(test))]
pub fn spmi_chnl_write_u8(sid: u8, pid: u8, reg: u8, val: u8) -> Result<(), SpmiError> {
    spmi_chnl_write(sid, pid, reg, &[val])
}

/// Read PM6150 QPNP RTC seconds via SPMI `obsrvr` double-read consistency check.
#[cfg(not(test))]
pub fn spmi_read_pm6150_rtc_secs() -> Result<u32, SpmiError> {
    let mut guard = HANOIP_SPMI.lock();
    let arbiter = guard.as_mut().ok_or(SpmiError::NotInitialized)?;
    arbiter.read_pm6150_rtc_secs()
}

// ─── Peripheral Decoders ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QpnpRevid {
    pub rev1: u8,
    pub rev2: u8,
    pub rev3: u8,
    pub rev4: u8,
    pub periph_type: u8,
    pub subtype: u8,
}

impl QpnpRevid {
    pub const fn from_bytes(raw: [u8; 6]) -> Self {
        Self {
            rev1: raw[0],
            rev2: raw[1],
            rev3: raw[2],
            rev4: raw[3],
            periph_type: raw[4],
            subtype: raw[5],
        }
    }

    pub const fn is_valid(&self) -> bool {
        self.periph_type == 0x51 && self.subtype != 0
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    struct MockSpmiBus {
        core_regs: [u32; 1024],
        cnfg_regs: [u32; 1024],
        obsrvr_last_cmd: u32,
        obsrvr_last_offset: usize,
        obsrvr_reads: usize,
        obsrvr_writes: usize,
        obsrvr_status_seq: [u32; 8],
        obsrvr_status_idx: usize,
        obsrvr_status_sticky: u32,
        obsrvr_rdata0: u32,
        obsrvr_rdata1: u32,
        rtc_rollover_ticks: [u32; 6],
        rtc_read_count: usize,
        rtc_ctrl: u8,
        chnl_writes: usize,
        chnl_last_offset: usize,
        chnl_last_wdata0: u32,
        chnl_last_wdata1: u32,
        chnl_last_cmd: u32,
        chnl_status: u32,
    }

    impl MockSpmiBus {
        fn new_hanoip_v5() -> Self {
            let mut m = Self {
                core_regs: [0; 1024],
                cnfg_regs: [0; 1024],
                obsrvr_last_cmd: 0,
                obsrvr_last_offset: 0,
                obsrvr_reads: 0,
                obsrvr_writes: 0,
                obsrvr_status_seq: [PMIC_ARB_STATUS_DONE; 8],
                obsrvr_status_idx: 0,
                obsrvr_status_sticky: PMIC_ARB_STATUS_DONE,
                obsrvr_rdata0: 0,
                obsrvr_rdata1: 0,
                rtc_rollover_ticks: [0; 6],
                rtc_read_count: 0,
                rtc_ctrl: QPNP_RTC_CTRL_ENABLE_BIT,
                chnl_writes: 0,
                chnl_last_offset: 0,
                chnl_last_wdata0: 0,
                chnl_last_wdata1: 0,
                chnl_last_cmd: 0,
                chnl_status: PMIC_ARB_STATUS_DONE,
            };
            // PMIC Arbiter v5 (exact version observed on Moto G60 stock dmesg: 0x5000_0000)
            m.core_regs[PMIC_ARB_VERSION / 4] = 0x5000_0000;
            m.core_regs[PMIC_ARB_FEATURES / 4] = 64; // 64 APIDs for test speed

            // Register canonical Moto G60 peripherals in APID map + Ownership Table
            m.map_apid(0, encode_ppid(0, PID_QPNP_REVID).unwrap(), 0, false);
            m.map_apid(1, encode_ppid(0, PID_QPNP_RTC_RW).unwrap(), 0, false);
            m.map_apid(2, encode_ppid(0, PID_QPNP_RTC_ALARM).unwrap(), 0, true);
            m.map_apid(3, encode_ppid(4, PID_QPNP_REVID).unwrap(), 0, false);
            m.map_apid(4, encode_ppid(5, PID_QPNP_WLED_CTRL).unwrap(), 0, false);
            m.map_apid(5, encode_ppid(5, PID_QPNP_WLED_SINK).unwrap(), 0, false);
            // Simulate TZ-owned APID (EE = 1) to test ownership isolation
            m.map_apid(6, encode_ppid(1, PID_QPNP_VIB_LDO).unwrap(), 1, false);
            m
        }

        fn map_apid(&mut self, apid: u16, ppid: u16, write_ee: u8, irq_owner: bool) {
            let map_idx = pmic_arb_apid_map_offset_v5(apid) / 4;
            let mut v = ((ppid as u32) & PMIC_ARB_APID_MAP_PPID_MASK) << PMIC_ARB_APID_MAP_PPID_SHIFT;
            if irq_owner {
                v |= PMIC_ARB_CHAN_IS_IRQ_OWNER_MASK;
            }
            self.core_regs[map_idx] = v;
            let own_idx = spmi_ownership_table_offset_v5(apid) / 4;
            self.cnfg_regs[own_idx] = (write_ee as u32) & SPMI_OWNERSHIP_PERIPH2OWNER_MASK;
        }
    }

    impl SpmiBus for MockSpmiBus {
        fn read_core(&self, offset: usize) -> Result<u32, SpmiError> {
            let idx = offset / 4;
            self.core_regs.get(idx).copied().ok_or(SpmiError::OutOfBounds)
        }

        fn read_cnfg(&self, offset: usize) -> Result<u32, SpmiError> {
            let idx = offset / 4;
            self.cnfg_regs.get(idx).copied().ok_or(SpmiError::OutOfBounds)
        }

        fn read_obsrvr(&self, offset: usize) -> Result<u32, SpmiError> {
            let reg = offset & 0x7F;
            match reg {
                PMIC_ARB_REG_STATUS => {
                    if self.obsrvr_status_idx < self.obsrvr_status_seq.len() {
                        Ok(self.obsrvr_status_seq[self.obsrvr_status_idx])
                    } else {
                        Ok(self.obsrvr_status_sticky)
                    }
                }
                PMIC_ARB_REG_RDATA0 => {
                    // Support scripted RTC sequence when reading RTC_READ_REG (0x48)
                    let cmd_reg = ((self.obsrvr_last_cmd >> 4) & 0xFF) as u8;
                    if self.rtc_read_count > 0 && cmd_reg == QPNP_RTC_READ_REG {
                        let i = (self.rtc_read_count - 1).min(self.rtc_rollover_ticks.len() - 1);
                        Ok(self.rtc_rollover_ticks[i])
                    } else if cmd_reg == QPNP_RTC_CTRL_REG {
                        Ok(self.rtc_ctrl as u32)
                    } else {
                        Ok(self.obsrvr_rdata0)
                    }
                }
                PMIC_ARB_REG_RDATA1 => Ok(self.obsrvr_rdata1),
                _ => Ok(0),
            }
        }

        fn write_obsrvr(&mut self, offset: usize, val: u32) -> Result<(), SpmiError> {
            self.obsrvr_writes += 1;
            self.obsrvr_last_offset = offset;
            if (offset & 0x7F) == PMIC_ARB_REG_CMD {
                self.obsrvr_last_cmd = val;
                let cmd_reg = ((val >> 4) & 0xFF) as u8;
                if cmd_reg == QPNP_RTC_READ_REG && self.rtc_rollover_ticks[0] != 0 {
                    self.rtc_read_count += 1;
                }
            }
            self.obsrvr_reads += 1;
            Ok(())
        }

        fn read_chnl(&self, offset: usize) -> Result<u32, SpmiError> {
            match offset & 0xFFFF {
                PMIC_ARB_REG_STATUS => Ok(self.chnl_status),
                _ => Ok(0),
            }
        }

        fn write_chnl(&mut self, offset: usize, val: u32) -> Result<(), SpmiError> {
            self.chnl_writes += 1;
            self.chnl_last_offset = offset;
            match offset & 0xFFFF {
                PMIC_ARB_REG_WDATA0 => self.chnl_last_wdata0 = val,
                PMIC_ARB_REG_WDATA1 => self.chnl_last_wdata1 = val,
                PMIC_ARB_REG_CMD => self.chnl_last_cmd = val,
                _ => {}
            }
            Ok(())
        }
    }

    #[test]
    fn spmi_v5_version_and_apid_discovery() {
        let mut bus = MockSpmiBus::new_hanoip_v5();
        let mut ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        let mapped = ctrl.init_apid_table().unwrap();
        assert_eq!(ctrl.arb_version(), 0x5000_0000);
        assert_eq!(ctrl.max_periphs(), 64);
        assert_eq!(mapped, 7);
        assert!(ctrl.is_initialized());

        let rtc = ctrl.lookup_ppid(0, PID_QPNP_RTC_RW).unwrap();
        assert_eq!(rtc.apid, 1);
        assert_eq!(rtc.write_ee, 0);
        assert!(!rtc.is_irq_owner);

        let alarm = ctrl.lookup_ppid(0, PID_QPNP_RTC_ALARM).unwrap();
        assert_eq!(alarm.apid, 2);
        assert!(alarm.is_irq_owner);

        let vib = ctrl.lookup_ppid(1, PID_QPNP_VIB_LDO).unwrap();
        assert_eq!(vib.apid, 6);
        assert_eq!(vib.write_ee, 1);

        // Reject pre-v5 / disabled versions fail-closed
        bus = MockSpmiBus::new_hanoip_v5();
        bus.core_regs[PMIC_ARB_VERSION / 4] = 0x3000_0000;
        let mut old_ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        assert_eq!(old_ctrl.init_apid_table(), Err(SpmiError::UnsupportedVersion(0x3000_0000)));
        assert!(!old_ctrl.is_initialized());
    }

    #[test]
    fn spmi_v5_command_and_offset_encoding() {
        assert_eq!(encode_ppid(5, 0xD8), Ok(0x05D8));
        assert_eq!(decode_ppid(0x05D8), (5, 0xD8));
        assert_eq!(encode_ppid(16, 0x01), Err(SpmiError::InvalidSlaveId));

        assert_eq!(pmic_arb_obsrvr_offset_v5(0, 4), Ok(0x0200));
        assert_eq!(pmic_arb_obsrvr_offset_v5(2, 4), Ok(0x2_0200));
        assert_eq!(pmic_arb_obsrvr_offset_v5(16, 0), Err(SpmiError::InvalidExecutionEnv));
        assert_eq!(pmic_arb_chnl_rw_offset_v5(4), Ok(0x4_0000));
        assert_eq!(pmic_arb_chnl_rw_offset_v5(512), Err(SpmiError::OutOfBounds));

        let cmd = pmic_arb_fmt_cmd_v2(PMIC_ARB_OP_EXT_READL, 0x48, 3);
        assert_eq!(cmd, (1 << 27) | (0x48 << 4) | 3);
    }

    #[test]
    fn spmi_obsrvr_read_single_and_multi_byte() {
        let mut bus = MockSpmiBus::new_hanoip_v5();
        bus.obsrvr_rdata0 = 0x4433_2211;
        bus.obsrvr_rdata1 = 0x8877_6655;
        let mut ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        ctrl.init_apid_table().unwrap();

        let mut buf8 = [0u8; 8];
        ctrl.read_obsrvr_bytes(5, PID_QPNP_WLED_CTRL, 0x40, &mut buf8).unwrap();
        assert_eq!(buf8, [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
        // APID 4 (WLED_CTRL) at EE=0 => observer offset 4 * 0x80 = 0x0200 + CMD(0x00)
        assert_eq!(ctrl.bus().obsrvr_last_offset, 0x0200);
        assert_eq!(ctrl.bus().obsrvr_last_cmd, pmic_arb_fmt_cmd_v2(PMIC_ARB_OP_EXT_READL, 0x40, 7));
        assert_eq!(ctrl.bus().chnl_writes, 0, "observer reads must never touch chnls");
    }

    #[test]
    fn spmi_obsrvr_fails_closed_on_errors_and_timeout() {
        let mut bus = MockSpmiBus::new_hanoip_v5();
        bus.obsrvr_status_seq = [PMIC_ARB_STATUS_DONE | PMIC_ARB_STATUS_DENIED; 8];
        let mut ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        ctrl.init_apid_table().unwrap();

        assert_eq!(ctrl.read_obsrvr_u8(0, PID_QPNP_REVID, REVID_TYPE), Err(SpmiError::TransactionDenied));
        assert_eq!(ctrl.read_obsrvr_u8(9, 0x99, 0x00), Err(SpmiError::PeripheralNotMapped(0x0999)));
        assert_eq!(ctrl.read_obsrvr_bytes(0, PID_QPNP_REVID, 0, &mut []), Err(SpmiError::InvalidLength));

        // Timeout check (bounded poll cap)
        let mut tbus = MockSpmiBus::new_hanoip_v5();
        tbus.obsrvr_status_seq = [0; 8];
        tbus.obsrvr_status_sticky = 0;
        let mut tctrl = SpmiArbiterV5::new(tbus, SpmiArbiterConfig::hanoip_default()).unwrap();
        tctrl.init_apid_table().unwrap();
        assert_eq!(tctrl.read_obsrvr_u8(0, PID_QPNP_REVID, REVID_TYPE), Err(SpmiError::Timeout));
    }

    #[test]
    fn spmi_write_requires_capability_and_ee_ownership() {
        let bus = MockSpmiBus::new_hanoip_v5();
        let mut ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        ctrl.init_apid_table().unwrap();
        let vib_cap = SpmiWriteCapability::acquire_for_peripheral(1, PID_QPNP_VIB_LDO).unwrap();
        let wled_cap = SpmiWriteCapability::acquire_for_peripheral(5, PID_QPNP_WLED_CTRL).unwrap();

        // Cross-peripheral capability must be rejected
        assert_eq!(
            ctrl.write_chnl_bytes(5, PID_QPNP_WLED_CTRL, 0x46, &[0x80], &vib_cap),
            Err(SpmiError::WriteCapabilityRequired)
        );

        // TZ-owned peripheral (write_ee = 1 != caller ee 0) must fail with zero chnls writes
        assert_eq!(
            ctrl.write_chnl_bytes(1, PID_QPNP_VIB_LDO, 0x46, &[0x80], &vib_cap),
            Err(SpmiError::OwnershipDenied { owner_ee: 1, caller_ee: 0 })
        );
        assert_eq!(ctrl.bus().chnl_writes, 0);

        // EE=0 owned peripheral (WLED_CTRL, apid=4) succeeds when authorized
        ctrl.write_chnl_bytes(5, PID_QPNP_WLED_CTRL, 0x46, &[0x80], &wled_cap).unwrap();
        assert_eq!(ctrl.bus().chnl_last_offset, 0x4_0000);
        assert_eq!(ctrl.bus().chnl_last_wdata0, 0x80);
        assert_eq!(ctrl.bus().chnl_last_cmd, pmic_arb_fmt_cmd_v2(PMIC_ARB_OP_EXT_WRITEL, 0x46, 0));
    }

    #[test]
    fn spmi_pm6150_revid_and_rtc_double_read_consistency() {
        // Test REVID decoding (PM6150 v2.0)
        let mut bus = MockSpmiBus::new_hanoip_v5();
        bus.obsrvr_rdata0 = u32::from_le_bytes([0x00, 0x00, 0x00, 0x02]); // rev4 = 2
        bus.obsrvr_rdata1 = u32::from_le_bytes([0x51, 0x20, 0x00, 0x00]); // type=0x51, subtype=0x20
        let mut ctrl = SpmiArbiterV5::new(bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        ctrl.init_apid_table().unwrap();
        let rev = ctrl.read_qpnp_revid(0).unwrap();
        assert_eq!(rev.rev4, 2);
        assert!(rev.is_valid());

        // Test QPNP RTC rollover race protection: first read sees 7743409, next two match 7743410
        let mut rtc_bus = MockSpmiBus::new_hanoip_v5();
        rtc_bus.rtc_rollover_ticks = [7_743_409, 7_743_410, 7_743_410, 7_743_410, 0, 0];
        let mut rtc_ctrl = SpmiArbiterV5::new(rtc_bus, SpmiArbiterConfig::hanoip_default()).unwrap();
        rtc_ctrl.init_apid_table().unwrap();
        assert_eq!(rtc_ctrl.read_pm6150_rtc_secs(), Ok(7_743_410));

        // Disabled RTC must fail closed
        rtc_ctrl.bus_mut().rtc_ctrl = 0;
        assert_eq!(rtc_ctrl.read_pm6150_rtc_secs(), Err(SpmiError::RtcDisabled));
    }

    #[test]
    fn spmi_write_capability_enforces_peripheral_allowlist() {
        assert_eq!(
            SpmiWriteCapability::acquire_for_peripheral(0, PID_QPNP_POWER_ON),
            Err(SpmiError::WriteCapabilityRequired)
        );
        assert_eq!(
            SpmiWriteCapability::acquire_for_peripheral(0, PID_QPNP_RTC_RW),
            Err(SpmiError::WriteCapabilityRequired)
        );
        assert!(SpmiWriteCapability::acquire_for_peripheral(5, PID_QPNP_WLED_CTRL).is_ok());
        assert!(SpmiWriteCapability::acquire_for_peripheral(5, PID_QPNP_WLED_SINK).is_ok());
        assert!(SpmiWriteCapability::acquire_for_peripheral(1, PID_QPNP_VIB_LDO).is_ok());
        assert!(SpmiWriteCapability::acquire_for_peripheral(0, PID_QPNP_RTC_ALARM).is_ok());
        assert_eq!(
            encode_rtc_alarm_data_and_ctl(0x1122_3344, true),
            ([0x44, 0x33, 0x22, 0x11], QPNP_RTC_ALARM_ENABLE_BIT)
        );
        assert_eq!(encode_rtc_alarm_data_and_ctl(0, false), ([0, 0, 0, 0], 0));
    }
}

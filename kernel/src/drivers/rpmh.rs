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
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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
pub const CMD_MSGID_READ_LEN8: u32 = 0x0000_0108;  // write=0, resp_req=1, len=8
pub const CMD_STATUS_ISSUED: u32 = 1 << 8;
pub const CMD_STATUS_COMPL: u32 = 1 << 16;
pub const HANOIP_ACTIVE_TCS_MASK: u32 = 0x03; // `qcom,tcs-config = <ACTIVE(2) 2, SLEEP(0) 3, WAKE(1) 3, CTRL(3) 1>`
pub const HANOIP_ACTIVE_TCS_COUNT: usize = 2;

#[cfg(not(test))]
pub static APPS_RSC_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static CMD_DB_PTR_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static CMD_DB_DATA_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static CMD_DB_MAPPED_BASE: AtomicU64 = AtomicU64::new(0);
#[cfg(not(test))]
pub static CMD_DB_MAPPED_END: AtomicU64 = AtomicU64::new(0);

#[cfg(not(test))]
pub fn set_cmd_db_mapped_range(base: u64, size: u64) {
    let end = base.saturating_add(size);
    CMD_DB_MAPPED_BASE.store(base, Ordering::Release);
    CMD_DB_MAPPED_END.store(end, Ordering::Release);
}

#[inline(always)]
fn rpmh_timer_start() -> Option<(u64, u64)> {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let cnt: u64;
        let freq: u64;
        // SAFETY: Read-only access to AArch64 architectural timer counter and frequency.
        unsafe {
            core::arch::asm!(
                "isb",
                "mrs {cnt}, cntpct_el0",
                "mrs {freq}, cntfrq_el0",
                cnt = out(reg) cnt,
                freq = out(reg) freq,
                options(nomem, nostack)
            );
        }
        if freq > 0 {
            return Some((cnt, freq));
        }
    }
    None
}

#[inline(always)]
fn rpmh_timed_out(
    start: Option<(u64, u64)>,
    timeout_us: u64,
    iter: usize,
    fallback_iters: usize,
) -> bool {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    if let Some((start_cnt, freq)) = start {
        let now: u64;
        // SAFETY: Read-only access to AArch64 physical counter register.
        unsafe {
            core::arch::asm!(
                "isb",
                "mrs {cnt}, cntpct_el0",
                cnt = out(reg) now,
                options(nomem, nostack)
            );
        }
        let elapsed_ticks = now.wrapping_sub(start_cnt);
        let limit_ticks = (freq as u128 * timeout_us as u128) / 1_000_000u128;
        return (elapsed_ticks as u128) >= limit_ticks;
    }
    let _ = (start, timeout_us);
    iter >= fallback_iters
}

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
            Self::ResourceNotFound(name) => match name.as_bytes() {
                b"cx.lvl" => "ENOENT: cx.lvl missing from CMD-DB",
                b"mss.lvl" => "ENOENT: mss.lvl missing from CMD-DB",
                b"ldoa9" => "ENOENT: ldoa9 missing from CMD-DB",
                b"ldoa10" => "ENOENT: ldoa10 missing from CMD-DB",
                b"ldoc1" => "ENOENT: ldoc1 missing from CMD-DB",
                b"ldoc2" => "ENOENT: ldoc2 missing from CMD-DB",
                b"ldoc10" => "ENOENT: ldoc10 missing from CMD-DB",
                b"ldoc11" => "ENOENT: ldoc11 missing from CMD-DB",
                _ => "ENOENT: RPMh resource missing from CMD-DB",
            },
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

    pub const fn tcs_cmd_status(self) -> usize {
        match self {
            Self::Ver27 => 0x3C,
            Self::Ver30 => 0x40,
        }
    }

    pub const fn tcs_cmd_resp_data(self) -> usize {
        match self {
            Self::Ver27 => 0x40,
            Self::Ver30 => 0x44,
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
    XoLvlModem = 8,
}

pub const RADIO_RAIL_COUNT: usize = 9;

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
            Self::XoLvlModem => "xo.lvl",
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
            Self::ArcCxLvlModem => 0x181,    // ARC NOM_L1 virtual level (`385` in hanoip.dts)
            Self::ArcMssLvlModem => 0x181,
            Self::XoLvlModem => 3,           // ARC `RPMH_CXO_CLK` ON (`xo.lvl`)
        }
    }

    pub const fn is_arc(self) -> bool {
        matches!(self, Self::ArcCxLvlModem | Self::ArcMssLvlModem | Self::XoLvlModem)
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
    pub aux_vlvls: [u16; 16],
    pub aux_cnt: u8,
}

impl CmdDbEntry {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            slv_id: 0,
            vrm_addr: 0,
            aux_vlvls: [0; 16],
            aux_cnt: 0,
        }
    }

    /// Translates a virtual RPMh ARC corner level (`vlvl`, e.g. `0x181`) to hardware index (`hlvl` `0..15`).
    pub fn arc_hlvl_for_vlvl(&self, target_vlvl: u32) -> u32 {
        let cnt = (self.aux_cnt as usize).min(16);
        if cnt == 0 {
            return if target_vlvl <= 15 { target_vlvl } else { 8 };
        }
        let mut best_idx = 0usize;
        for i in 0..cnt {
            let v = self.aux_vlvls[i] as u32;
            if v == 0 && i > 0 {
                break;
            }
            best_idx = i;
            if v >= target_vlvl {
                return i as u32;
            }
        }
        best_idx as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmdDbSummary {
    pub valid: bool,
    pub version: u32,
    pub shmem_phys: u64,
    pub diag_r0: u32,
    pub diag_e0: u32,
    pub arc_bcm_mask: u8,
    pub ce0_addr: u32,
    pub entries: [CmdDbEntry; RADIO_RAIL_COUNT],
}

impl CmdDbSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            version: 0,
            shmem_phys: 0,
            diag_r0: 0,
            diag_e0: 0,
            arc_bcm_mask: 0,
            ce0_addr: 0,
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
        if i < nb.len() {
            if entry_id[i].to_ascii_lowercase() != nb[i].to_ascii_lowercase() {
                return false;
            }
        } else if entry_id[i] != 0 && entry_id[i] != b' ' {
            return false;
        }
        i += 1;
    }
    true
}

pub const CMD_DB_HEADER_LEN: usize = 144; // version(4) + magic(4) + rsc_hdr[8](8*16=128) + checksum(4) + reserved(4)
pub const CMD_DB_RSC_HDR_LEN: usize = 16; // __le16 slv_id, header_offset, data_offset, cnt, version, reserved[3]
pub const CMD_DB_ENTRY_LEN: usize = 24;   // u8 id[8] + __le32 priority[2] + __le32 addr + __le16 len + __le16 offset

fn scan_cmd_db_slaves(blob: &[u8], base_mode_abs: bool, summary: &mut CmdDbSummary) {
    let rails = [
        RadioRailId::Ldoa9WifiCxMx,
        RadioRailId::Ldoa10BtVddIo,
        RadioRailId::Ldoc1SharedXoXtal,
        RadioRailId::Ldoc2SharedRfaCore,
        RadioRailId::Ldoc10SharedPaCh0,
        RadioRailId::Ldoc11WifiCh1,
        RadioRailId::ArcCxLvlModem,
        RadioRailId::ArcMssLvlModem,
        RadioRailId::XoLvlModem,
    ];
    for r_idx in 0..CMD_DB_MAX_SLV_ID {
        let r_off = 8 + r_idx * CMD_DB_RSC_HDR_LEN;
        if r_off + CMD_DB_RSC_HDR_LEN > CMD_DB_HEADER_LEN {
            break;
        }
        let slv_id = read_le16(blob, r_off);
        let hdr_off = read_le16(blob, r_off + 2) as usize;
        let data_off = read_le16(blob, r_off + 4) as usize;
        let cnt = read_le16(blob, r_off + 6) as usize;
        if r_idx == 0 {
            summary.diag_r0 = ((slv_id as u32) << 16) | (cnt as u32 & 0xFFFF);
        }
        if slv_id == 0 {
            break;
        }
        if cnt == 0 {
            continue;
        }
        let base_off = if base_mode_abs {
            if hdr_off < CMD_DB_HEADER_LEN {
                continue;
            }
            hdr_off
        } else {
            let Some(off) = CMD_DB_HEADER_LEN.checked_add(hdr_off) else {
                break;
            };
            off
        };
        if summary.diag_e0 == 0 && base_off + 4 <= blob.len() {
            summary.diag_e0 = read_le32(blob, base_off);
        }
        for e in 0..cnt {
            let Some(e_off) = e.checked_mul(CMD_DB_ENTRY_LEN).and_then(|d| base_off.checked_add(d)) else {
                break;
            };
            if e_off.checked_add(CMD_DB_ENTRY_LEN).map_or(true, |end| end > blob.len()) {
                break;
            }
            let e_id = &blob[e_off..e_off + 8];
            let vrm_addr = read_le32(blob, e_off + 16);
            let aux_len = read_le16(blob, e_off + 20) as usize;
            let aux_off = read_le16(blob, e_off + 22) as usize;
            if id8_matches(e_id, "CE0") && vrm_addr != 0 {
                summary.arc_bcm_mask |= 1 << 2;
                summary.ce0_addr = vrm_addr;
            } else if id8_matches(e_id, "CN0") && vrm_addr != 0 {
                summary.arc_bcm_mask |= 1 << 3;
            }
            for (idx, &rail) in rails.iter().enumerate() {
                if id8_matches(e_id, rail.cmd_db_name()) {
                    let mut aux_vlvls = [0u16; 16];
                    let mut aux_cnt = 0u8;
                    if slv_id == CMD_DB_SLV_ARC && aux_len >= 2 {
                        let d_base = if base_mode_abs { data_off } else { CMD_DB_HEADER_LEN + data_off };
                        if let Some(a_start) = d_base.checked_add(aux_off) {
                            if let Some(a_end) = a_start.checked_add(aux_len) {
                                if a_end <= blob.len() {
                                    let n = (aux_len / 2).min(16);
                                    for k in 0..n {
                                        aux_vlvls[k] = read_le16(blob, a_start + k * 2);
                                    }
                                    aux_cnt = n as u8;
                                }
                            }
                        }
                    }
                    if vrm_addr != 0 {
                        if matches!(rail, RadioRailId::ArcCxLvlModem) {
                            summary.arc_bcm_mask |= 1 << 0;
                        } else if matches!(rail, RadioRailId::ArcMssLvlModem) {
                            summary.arc_bcm_mask |= 1 << 1;
                        }
                    }
                    summary.entries[idx] = CmdDbEntry {
                        valid: vrm_addr != 0,
                        slv_id,
                        vrm_addr,
                        aux_vlvls,
                        aux_cnt,
                    };
                }
            }
        }
    }
}

/// Parses an in-memory CMD-DB blob (`cmd_db_header` = 144 bytes: `version(4) + magic(4) + rsc_hdr[8](8*16=128) + checksum(4) + reserved(4)`,
/// `entry_header` = 24 bytes) without allocation (`drivers/soc/qcom/cmd-db.c`).
pub fn parse_cmd_db_bytes(blob: &[u8], shmem_phys: u64) -> Result<CmdDbSummary, RpmhError> {
    if blob.len() < CMD_DB_HEADER_LEN {
        return Err(RpmhError::CmdDbInvalidBounds);
    }
    if blob[4..8] != CMD_DB_MAGIC {
        return Err(RpmhError::CmdDbMissingMagic);
    }

    let mut summary = CmdDbSummary::empty();
    summary.valid = true;
    summary.version = read_le32(blob, 0);
    summary.shmem_phys = shmem_phys;

    scan_cmd_db_slaves(blob, false, &mut summary);
    if summary.found_vrm_count() == 0 {
        scan_cmd_db_slaves(blob, true, &mut summary);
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

/// Drives Active TCS 0 & 1 on SM7150 `apps_rsc @ 0x1822_0000` (DRV 2, `tcs_base` at `+0x0D00`).
pub struct RpmhRscController<B: RpmhTcsBus> {
    pub bus: B,
    pub layout: RscRegLayout,
    pub cmd_db: CmdDbSummary,
    pub drv_id_raw: u32,
    pub prnt_chld_cfg: u32,
    pub tx_count: u32,
    pub last_tcs0_st: u32,
    pub last_exec_diag: u32,
}

impl<B: RpmhTcsBus> RpmhRscController<B> {
    pub const fn new(bus: B) -> Self {
        Self {
            bus,
            layout: RscRegLayout::Ver27,
            cmd_db: CmdDbSummary::empty(),
            drv_id_raw: 0,
            prnt_chld_cfg: 0,
            tx_count: 0,
            last_tcs0_st: 0,
            last_exec_diag: 0,
        }
    }

    pub fn init(&mut self, cmd_db: CmdDbSummary) -> Result<(), RpmhError> {
        if !self.bus.is_ready() {
            return Err(RpmhError::MmioUnmapped);
        }
        self.drv_id_raw = self.bus.read32(RSC_DRV_ID_REG);
        self.prnt_chld_cfg = self.bus.read32(RSC_DRV_PRNT_CHLD_CONFIG);
        self.layout = RscRegLayout::from_drv_id_reg(self.drv_id_raw);
        self.last_tcs0_st = self.bus.read32(HANOIP_APPS_RSC_DRV_OFFSET + self.layout.tcs_status());
        self.cmd_db = cmd_db;
        // Clear any stale active TCS completion IRQs left by bootloader before arming IRQ visibility.
        self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR, HANOIP_ACTIVE_TCS_MASK);
        self.bus.fence();
        // Enable completion IRQ status visibility for Active TCS 0 & 1 (`qcom,tcs-config = <ACTIVE(2) 2, ...>`)
        self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_ENABLE, HANOIP_ACTIVE_TCS_MASK);
        self.bus.fence();
        Ok(())
    }

    fn write_tcs_ctrl_sync(&mut self, tcs_off: usize, val: u32) {
        let reg = tcs_off + self.layout.tcs_control();
        let mask = TCS_AMC_MODE_ENABLE | TCS_AMC_MODE_TRIGGER;
        self.bus.write32(reg, val);
        self.bus.fence();
        let start = rpmh_timer_start();
        let mut iter = 0usize;
        loop {
            let cur = self.bus.read32(reg);
            if cur != u32::MAX && (cur & mask) == (val & mask) {
                return;
            }
            iter += 1;
            if rpmh_timed_out(start, 200, iter, 100) {
                return;
            }
        }
    }

    fn clear_amc_trigger_enable(&mut self, tcs_off: usize) {
        let reg = tcs_off + self.layout.tcs_control();
        let mut ctl = self.bus.read32(reg);
        if ctl == u32::MAX {
            ctl = 0;
        }
        ctl &= !TCS_AMC_MODE_TRIGGER;
        self.write_tcs_ctrl_sync(tcs_off, ctl);
        ctl &= !TCS_AMC_MODE_ENABLE;
        self.write_tcs_ctrl_sync(tcs_off, ctl);
    }

    fn pick_idle_active_tcs(&self) -> Result<(usize, usize), RpmhError> {
        let start = rpmh_timer_start();
        let mut iter = 0usize;
        loop {
            for tcs_id in 0..HANOIP_ACTIVE_TCS_COUNT {
                let off = HANOIP_APPS_RSC_DRV_OFFSET + tcs_id * RSC_DRV_TCS_OFFSET;
                let st = self.bus.read32(off + self.layout.tcs_status());
                if st != u32::MAX && (st & TCS_CONTROLLER_IDLE) != 0 {
                    return Ok((tcs_id, off));
                }
            }
            iter += 1;
            if rpmh_timed_out(start, 500, iter, 200) {
                return Err(RpmhError::NoActiveTcsFree);
            }
        }
    }

    fn exec_active_cmd(&mut self, msgid: u32, addr: u32, data: Option<u32>) -> Result<u32, RpmhError> {
        if !self.bus.is_ready() {
            return Err(RpmhError::MmioUnmapped);
        }
        for attempt in 0..2 {
            let (tcs_id, tcs_off) = self.pick_idle_active_tcs()?;
            let irq_bit = 1u32 << tcs_id;

            // Per Linux `rpmh-rsc.c` (`__tcs_set_trigger`): clear trigger then enable with readback sync
            self.clear_amc_trigger_enable(tcs_off);
            self.bus.write32(tcs_off + self.layout.tcs_cmd_enable(), 0);
            self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR, irq_bit);
            self.bus.write32(tcs_off + self.layout.tcs_cmd_wait_cmpl(), 0x01);
            self.bus.write32(tcs_off + self.layout.tcs_cmd_msgid(), msgid);
            self.bus.write32(tcs_off + self.layout.tcs_cmd_addr(), addr);
            if let Some(val) = data {
                self.bus.write32(tcs_off + self.layout.tcs_cmd_data(), val);
            }
            self.bus.write32(tcs_off + self.layout.tcs_cmd_enable(), 0x01);
            self.bus.fence();

            // Arm AMC mode (synced readback), then trigger TCS execution
            self.write_tcs_ctrl_sync(tcs_off, TCS_AMC_MODE_ENABLE);
            self.bus.write32(
                tcs_off + self.layout.tcs_control(),
                TCS_AMC_MODE_ENABLE | TCS_AMC_MODE_TRIGGER,
            );
            self.bus.fence();

            // Wait up to 20,000 us (20 ms) per attempt for cold PMIC/AOP ramp completion, with 1 clean retry.
            let mut completed = false;
            let start = rpmh_timer_start();
            let mut iter = 0usize;
            loop {
                let irq_st = self.bus.read32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_STATUS);
                if irq_st != u32::MAX && (irq_st & irq_bit) != 0 {
                    completed = true;
                    break;
                }
                let cmd_st = self.bus.read32(tcs_off + self.layout.tcs_cmd_status());
                let tcs_st = self.bus.read32(tcs_off + self.layout.tcs_status());
                if cmd_st != u32::MAX
                    && tcs_st != u32::MAX
                    && (cmd_st & CMD_STATUS_COMPL) != 0
                    && (tcs_st & TCS_CONTROLLER_IDLE) != 0
                {
                    completed = true;
                    break;
                }
                iter += 1;
                if rpmh_timed_out(start, 20_000, iter, 10_000) {
                    let retry_flag = if attempt > 0 { 0x8000_0000 } else { 0 };
                    self.last_exec_diag = retry_flag
                        | (cmd_st & 0x7FFF_FF00)
                        | ((tcs_st & 0x0F) << 4)
                        | (irq_st & 0x0F);
                    break;
                }
            }

            let resp = if completed && data.is_none() {
                self.bus.read32(tcs_off + self.layout.tcs_cmd_resp_data())
            } else {
                0
            };

            // Reclaim TCS per `tcs_tx_done()`: clear trigger -> enable -> CMD_ENABLE=0 -> IRQ_CLEAR
            self.clear_amc_trigger_enable(tcs_off);
            self.bus.write32(tcs_off + self.layout.tcs_cmd_enable(), 0);
            self.bus.write32(HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR, irq_bit);
            self.bus.fence();

            if completed {
                self.tx_count = self.tx_count.saturating_add(1);
                return Ok(resp);
            }
            if attempt == 1 {
                return Err(RpmhError::TcsTimeout);
            }
        }
        Err(RpmhError::TcsTimeout)
    }

    /// Sends one synchronous Active TCS write `(addr, data)` through an idle Active TCS slot.
    pub fn send_active_write(&mut self, addr: u32, data: u32) -> Result<(), RpmhError> {
        let _ = self.exec_active_cmd(CMD_MSGID_WRITE_LEN8, addr, Some(data))?;
        Ok(())
    }

    /// Sends one synchronous Active TCS read (`addr`) and returns `RSC_DRV_CMD_RESP_DATA`.
    pub fn send_active_read(&mut self, addr: u32) -> Result<u32, RpmhError> {
        self.exec_active_cmd(CMD_MSGID_READ_LEN8, addr, None)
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
            let hlvl = entry.arc_hlvl_for_vlvl(target);
            self.rsc.send_active_write(entry.vrm_addr, hlvl)?;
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
        if entry.valid {
            if rail.is_arc() {
                let _ = self.rsc.send_active_write(entry.vrm_addr, entry.arc_hlvl_for_vlvl(0));
            } else {
                let _ = self.rsc.send_active_write(entry.vrm_addr + VRM_REG_ENABLE, 0);
            }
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
        // `mss.lvl` may be managed internally by AOP when omitted from CMD-DB on some SM7150 boots;
        // vote it whenever present in CMD-DB without aborting modem PIL if only `cx.lvl` is exposed.
        if self.rsc.cmd_db.entries[RadioRailId::ArcMssLvlModem as usize].valid {
            self.acquire_rail(RadioRailId::ArcMssLvlModem, CONSUMER_MODEM, RadioRailId::ArcMssLvlModem.default_mv())?;
        }
        if self.rsc.cmd_db.entries[RadioRailId::XoLvlModem as usize].valid {
            let _ = self.acquire_rail(RadioRailId::XoLvlModem, CONSUMER_MODEM, RadioRailId::XoLvlModem.default_mv());
        }
        Ok(())
    }

    pub fn power_down_modem_proxy(&mut self) -> Result<(), RpmhError> {
        let _ = self.release_rail(RadioRailId::XoLvlModem, CONSUMER_MODEM);
        let _ = self.release_rail(RadioRailId::ArcMssLvlModem, CONSUMER_MODEM);
        let _ = self.release_rail(RadioRailId::ArcCxLvlModem, CONSUMER_MODEM);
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

/// Reads raw `(lo, hi)` dwords at `0x0C3F_000C` for hardware diagnostics.
#[cfg(not(test))]
pub fn read_cmd_db_ptr_pair() -> (u32, u32) {
    if !CMD_DB_PTR_MAPPED.load(Ordering::Acquire) {
        return (0xDEAD_0001, 0xDEAD_0001);
    }
    // SAFETY: `CMD_DB_PTR_MAPPED` verifies TTBR1 DEVICE_MMIO covers `0x0C3F_0000..0x0C3F_4000`.
    unsafe {
        (
            core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_CMD_DB_PTR_REG) as *const u32),
            core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_CMD_DB_PTR_REG + 4) as *const u32),
        )
    }
}

/// Reads physical CMD-DB pointer from `0x0C3F_000C` using two 32-bit aligned reads.
/// Handles both 64-bit PA `(lo, hi=0)` and QTI IMEM `(u32 addr, u32 size)` pairs.
#[cfg(not(test))]
pub fn read_cmd_db_phys_ptr() -> Option<u64> {
    if !CMD_DB_PTR_MAPPED.load(Ordering::Acquire) {
        return None;
    }
    let (lo_u32, hi_u32) = read_cmd_db_ptr_pair();
    let (lo, hi) = (lo_u32 as u64, hi_u32 as u64);
    let raw = if hi == 0 || (lo >= XBL_AOP_MEM_PHYS_BASE && lo < XBL_AOP_MEM_MAP_END) {
        lo
    } else {
        lo | (hi << 32)
    };
    if raw == 0 || raw == u64::MAX {
        None
    } else {
        Some(raw)
    }
}

pub const XBL_AOP_MEM_PHYS_BASE: u64 = 0x85E0_0000;
pub const XBL_AOP_MEM_MAP_END: u64 = 0x85FF_C000;

/// Parses live CMD-DB from an already-mapped `no-map` physical address inside `xbl_aop_mem@85e00000`.
#[cfg(not(test))]
pub fn parse_live_cmd_db(shmem_phys: u64) -> Result<CmdDbSummary, RpmhError> {
    if !CMD_DB_DATA_MAPPED.load(Ordering::Acquire) {
        return Err(RpmhError::MmioUnmapped);
    }
    let map_base = CMD_DB_MAPPED_BASE.load(Ordering::Acquire);
    let map_end = CMD_DB_MAPPED_END.load(Ordering::Acquire);
    if map_end <= map_base
        || shmem_phys < map_base
        || shmem_phys.saturating_add(512) > map_end
    {
        return Err(RpmhError::CmdDbInvalidBounds);
    }
    let slice_len = ((map_end - shmem_phys) as usize).min(0x2_0000);
    let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + shmem_phys as usize) as *const u8;
    // SAFETY: `CMD_DB_DATA_MAPPED` and `[map_base, map_end)` guarantee this slice is mapped Normal-NC.
    let slice = unsafe { core::slice::from_raw_parts(ptr, slice_len) };
    parse_cmd_db_bytes(slice, shmem_phys)
}

/// Resolves live CMD-DB via `0x0C3F_000C`, then known SM7150 bases `0x85F2_0000` / `0x85FE_0000`
/// without blindly scanning private XPU-protected AOP ranges inside `xbl_aop_mem@85e00000`.
#[cfg(not(test))]
pub fn find_and_parse_live_cmd_db() -> Result<CmdDbSummary, RpmhError> {
    if !CMD_DB_DATA_MAPPED.load(Ordering::Acquire) {
        return Err(RpmhError::MmioUnmapped);
    }
    let map_base = CMD_DB_MAPPED_BASE.load(Ordering::Acquire);
    let map_end = CMD_DB_MAPPED_END.load(Ordering::Acquire);
    if map_end <= map_base {
        return Err(RpmhError::MmioUnmapped);
    }
    let mut last_err = RpmhError::CmdDbMissingMagic;
    if let Some(ptr) = read_cmd_db_phys_ptr() {
        match parse_live_cmd_db(ptr) {
            Ok(db) => return Ok(db),
            Err(e) => last_err = e,
        }
    }
    for &cand in &[0x85F2_0000u64, 0x85FE_0000u64] {
        match parse_live_cmd_db(cand) {
            Ok(db) => return Ok(db),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockRscBus {
        mapped: bool,
        tcs0_ctrl: u32,
        irq_status: u32,
        cmd_status: u32,
        vrm_enable_mock: u32,
        writes: [(usize, u32); 64],
        write_len: usize,
    }

    impl MockRscBus {
        fn new() -> Self {
            Self {
                mapped: true,
                tcs0_ctrl: 0,
                irq_status: 0,
                cmd_status: 0,
                vrm_enable_mock: 1,
                writes: [(0, 0); 64],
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
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_control() {
                self.tcs0_ctrl
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_status() {
                TCS_CONTROLLER_IDLE
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_STATUS {
                self.irq_status
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_cmd_status() {
                self.cmd_status
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_cmd_resp_data() {
                self.vrm_enable_mock
            } else {
                0
            }
        }

        fn write32(&mut self, offset: usize, val: u32) {
            if self.write_len < self.writes.len() {
                self.writes[self.write_len] = (offset, val);
                self.write_len += 1;
            }
            if offset == HANOIP_APPS_RSC_DRV_OFFSET + RscRegLayout::Ver27.tcs_control() {
                self.tcs0_ctrl = val;
                if (val & TCS_AMC_MODE_TRIGGER) != 0 {
                    self.irq_status = 0x01;
                    self.cmd_status = CMD_STATUS_ISSUED | CMD_STATUS_COMPL;
                }
            } else if offset == HANOIP_APPS_RSC_DRV_OFFSET + RSC_DRV_IRQ_CLEAR {
                self.irq_status &= !val;
            }
        }

        fn fence(&self) {}
    }

    fn build_test_cmd_db() -> [u8; 512] {
        let mut buf = [0u8; 512];
        buf[0..4].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        buf[4..8].copy_from_slice(&CMD_DB_MAGIC);
        // Header 0 (`rsc_hdr` at +8, stride 16 per `cmd-db.c`): VRM (slv_id=4, hdr_off=0, cnt=6)
        buf[8..10].copy_from_slice(&CMD_DB_SLV_VRM.to_le_bytes());
        buf[10..12].copy_from_slice(&0u16.to_le_bytes());
        buf[14..16].copy_from_slice(&6u16.to_le_bytes());
        // Header 1 (`rsc_hdr` at +24, stride 16 per `cmd-db.c`): ARC (slv_id=3, hdr_off=144, cnt=2)
        buf[24..26].copy_from_slice(&CMD_DB_SLV_ARC.to_le_bytes());
        buf[26..28].copy_from_slice(&144u16.to_le_bytes());
        buf[28..30].copy_from_slice(&0u16.to_le_bytes());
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
            // `cmd_db_header` = 144 bytes, so `data[]` starts at byte offset 144 (`0x90`)
            let off = CMD_DB_HEADER_LEN + i * CMD_DB_ENTRY_LEN;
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

        assert_eq!(RpmhError::ResourceNotFound("cx.lvl").as_str(), "ENOENT: cx.lvl missing from CMD-DB");
        assert_eq!(RpmhError::ResourceNotFound("mss.lvl").as_str(), "ENOENT: mss.lvl missing from CMD-DB");
        assert_eq!(mgr.power_up_modem_proxy(), Ok(()));
        assert!(mgr.rails[RadioRailId::ArcCxLvlModem as usize].hw_enabled);
        assert_eq!(mgr.power_down_modem_proxy(), Ok(()));
        assert!(!mgr.rails[RadioRailId::ArcCxLvlModem as usize].hw_enabled);
        assert!(!mgr.rails[RadioRailId::ArcMssLvlModem as usize].hw_enabled);
    }
}


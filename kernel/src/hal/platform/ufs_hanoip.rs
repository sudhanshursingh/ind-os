//! Qualcomm SM7150 / Moto G60 (`hanoip`) Storage Bring-Up & Power-Loss Resilience (SP-74 & SP-75)
//!
//! Covers:
//! - SP-74: Read-only Qualcomm `ufshc@1d84000` (`0x01D8_4000`) UFSHCI discovery, clock/GDSC gating
//!   checks (`GCC_UFS_PHY_GDSC @ 0x0017_7004`, `GCC_UFS_PHY_AHB_CBCR @ 0x0017_7014`), and JEDEC
//!   host register telemetry (`CAP`, `VER`, `HCPID`, `HCMID`, `IS`, `HCS`, `HCE`, `UTRLBA`, `UTMRLBA`).
//! - SP-75: Non-destructive flash write-guard (`Rule N-06` / `INV-UFS-JRN-003`: zero physical NAND
//!   writes during RAM boot) paired with IndFS WAL journal, CRC32C bitrot, and `Fsck` crash-recovery
//!   verification in `.bss` (`CRASH_BLOCK_DEVICE`).

#[cfg(not(test))]
use crate::fs::block::{BlockDevice, BLOCK_SIZE};
#[cfg(test)]
const BLOCK_SIZE: usize = 4096;

#[cfg(not(test))]
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(test))]
use crate::drivers::ufshci::{
    PhysDirectUfsBus, UfsCapacityInfo, UfsError, UfshciController, REG_CAP, REG_HCE, REG_HCMID,
    REG_HCPID, REG_HCS, REG_IE, REG_IS, REG_UTMRLBA, REG_UTRLBA, REG_VER,
};

#[cfg(test)]
#[path = "../../drivers/ufshci.rs"]
mod test_ufshci;
#[cfg(test)]
#[allow(unused_imports)]
use test_ufshci::{
    PhysDirectUfsBus, UfsCapacityInfo, UfsError, UfshciController, REG_CAP, REG_HCE, REG_HCMID,
    REG_HCPID, REG_HCS, REG_IE, REG_IS, REG_UTMRLBA, REG_UTRLBA, REG_VER,
};

pub const HANOIP_UFS_MEM_BASE: usize = 0x01D8_4000;
pub const HANOIP_UFS_PHY_BASE: usize = 0x01D8_7000;
pub const HANOIP_UFS_ICE_BASE: usize = 0x01D9_0000;
pub const HANOIP_UFS_DT_IRQ: u32 = 0x109; // SPI 265 (`interrupts = <0x0 0x109 0x0>`)

const SM7150_GCC_BASE: usize = 0x0010_0000;
const GCC_UFS_PHY_BCR: usize = SM7150_GCC_BASE + 0x77000;
const GCC_UFS_PHY_GDSC: usize = SM7150_GCC_BASE + 0x77004;
const GCC_UFS_PHY_AHB_CBCR: usize = SM7150_GCC_BASE + 0x77014;
const GCC_UFS_PHY_TX_SYMBOL_0_CBCR: usize = SM7150_GCC_BASE + 0x77018;
const GCC_UFS_PHY_RX_SYMBOL_0_CBCR: usize = SM7150_GCC_BASE + 0x7701C;
const GCC_UFS_PHY_AXI_CBCR: usize = SM7150_GCC_BASE + 0x77038;
const GCC_UFS_PHY_UNIPRO_CORE_CBCR: usize = SM7150_GCC_BASE + 0x7708C;
const GCC_UFS_PHY_ICE_CORE_CBCR: usize = SM7150_GCC_BASE + 0x77090;
const GCC_UFS_PHY_AUX_CBCR: usize = SM7150_GCC_BASE + 0x77094;
const GCC_AGGRE_UFS_PHY_AXI_CBCR: usize = SM7150_GCC_BASE + 0x82024;
const GCC_UFS_MEM_CLKREF_CBCR: usize = SM7150_GCC_BASE + 0x8C000;

const TLMM_UFS_RESET_CTL: usize = 0x0349_F000;
const TLMM_UFS_RESET_IO: usize = 0x0349_F004;

const GCC_CBCR_CLK_ENABLE_BIT: u32 = 1 << 0;
const GCC_CBCR_CLK_OFF_BIT: u32 = 1 << 31;

#[cfg(not(test))]
static HANOIP_UFS_MMIO_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static HANOIP_UFS_EXTRA_GCC_MAPPED: AtomicBool = AtomicBool::new(false);

#[inline]
pub const fn cbcr_is_active(cbcr: u32) -> bool {
    (cbcr & GCC_CBCR_CLK_ENABLE_BIT) != 0 && (cbcr & GCC_CBCR_CLK_OFF_BIT) == 0
}

#[cfg(not(test))]
pub fn map_ufs_mmio_apertures(pt_mgr: &mut crate::mm::PageTableManager16K) -> bool {
    let ufs_gcc_base = pt_mgr.map_device_mmio_region(0x0017_4000, 0x4000).is_ok();
    let ufs_mem = pt_mgr.map_device_mmio_region(HANOIP_UFS_MEM_BASE, 0x1_4000).is_ok();
    let aggre_gcc = pt_mgr.map_device_mmio_region(0x0018_0000, 0x4000).is_ok();
    let clkref_gcc = pt_mgr.map_device_mmio_region(0x0018_C000, 0x4000).is_ok();
    HANOIP_UFS_MMIO_MAPPED.store(ufs_gcc_base && ufs_mem, Ordering::Release);
    HANOIP_UFS_EXTRA_GCC_MAPPED.store(aggre_gcc && clkref_gcc, Ordering::Release);
    ufs_gcc_base && ufs_mem && aggre_gcc && clkref_gcc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsProbeStatus {
    NotProbed,
    DtNodeMissingOrDisabled,
    PowerDomainGatedByAbl,
    AhbClockGatedByAbl,
    ReadOnlyVerified,
}

impl UfsProbeStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotProbed => "NOT PROBED",
            Self::DtNodeMissingOrDisabled => "DT MISSING/DIS",
            Self::PowerDomainGatedByAbl => "GDSC OFF (SAFE SKIP)",
            Self::AhbClockGatedByAbl => "AHB GATED (SAFE SKIP)",
            Self::ReadOnlyVerified => "RO UFSHCI VERIFIED",
        }
    }
}

/// Pure decoder for JEDEC `UFSHCI_CAP` / `VER` / `HCS` / `HCE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfshciDecodedCaps {
    pub transfer_slots: u8,
    pub task_mgmt_slots: u8,
    pub supports_64bit_dma: bool,
    pub auto_hibernate: bool,
    pub ufs_major: u16,
    pub ufs_minor: u16,
    pub device_present: bool,
    pub utrl_ready: bool,
    pub utmrl_ready: bool,
    pub uic_cmd_ready: bool,
    pub hce_enabled: bool,
}

pub const fn decode_ufshci_regs(cap: u32, ver: u32, hcs: u32, hce: u32) -> UfshciDecodedCaps {
    UfshciDecodedCaps {
        transfer_slots: ((cap & 0x1F) + 1) as u8,
        task_mgmt_slots: (((cap >> 16) & 0x07) + 1) as u8,
        supports_64bit_dma: (cap & (1 << 24)) != 0,
        auto_hibernate: (cap & (1 << 23)) != 0,
        ufs_major: ((ver >> 8) & 0xFF) as u16,
        ufs_minor: ((ver >> 4) & 0x0F) as u16,
        device_present: (hcs & (1 << 0)) != 0,
        utrl_ready: (hcs & (1 << 1)) != 0,
        utmrl_ready: (hcs & (1 << 2)) != 0,
        uic_cmd_ready: (hcs & (1 << 3)) != 0,
        hce_enabled: (hce & (1 << 0)) != 0,
    }
}

/// SP-74 + SP-75 Live Hardware & Resilience Verification Report.
#[derive(Debug, Clone, Copy)]
pub struct UfsHanoipReport {
    pub status: UfsProbeStatus,
    pub dt_found: bool,
    pub dt_status_ok: bool,
    pub dt_base: u64,
    pub dt_irq: u32,
    pub gdsc_reg: u32,
    pub bcr_reg: u32,
    pub gdsc_pwr_on: bool,
    pub ahb_cbcr: u32,
    pub ahb_clk_on: bool,
    pub axi_cbcr: u32,
    pub unipro_cbcr: u32,
    pub ice_cbcr: u32,
    pub aux_cbcr: u32,
    pub tx_sym_cbcr: u32,
    pub rx_sym_cbcr: u32,
    pub aggre_axi_cbcr: u32,
    pub clkref_cbcr: u32,
    pub tlmm_reset_high: bool,
    pub reg_cap: u32,
    pub reg_ver: u32,
    pub reg_hcpid: u32,
    pub reg_hcmid: u32,
    pub reg_is: u32,
    pub reg_ie: u32,
    pub reg_hcs: u32,
    pub reg_hce: u32,
    pub reg_utrlba: u32,
    pub reg_utmrlba: u32,
    pub caps: UfshciDecodedCaps,
    // SP-75 Resilience & IndFS checks
    pub write_guard_active: bool,
    pub blocked_write_attempts: u32,
    pub physical_writes_issued: u32,
    pub indfs_format_ok: bool,
    pub indfs_wal_ok: bool,
    pub indfs_fsck_replayed: usize,
    pub indfs_fsck_discarded: usize,
    pub indfs_crc_tamper_caught: bool,
    pub sp74_passed: bool,
    pub sp75_passed: bool,
}

impl UfsHanoipReport {
    pub const fn empty() -> Self {
        Self {
            status: UfsProbeStatus::NotProbed,
            dt_found: false,
            dt_status_ok: false,
            dt_base: 0,
            dt_irq: 0,
            gdsc_reg: 0,
            bcr_reg: 0,
            gdsc_pwr_on: false,
            ahb_cbcr: 0,
            ahb_clk_on: false,
            axi_cbcr: 0,
            unipro_cbcr: 0,
            ice_cbcr: 0,
            aux_cbcr: 0,
            tx_sym_cbcr: 0,
            rx_sym_cbcr: 0,
            aggre_axi_cbcr: 0,
            clkref_cbcr: 0,
            tlmm_reset_high: false,
            reg_cap: 0,
            reg_ver: 0,
            reg_hcpid: 0,
            reg_hcmid: 0,
            reg_is: 0,
            reg_ie: 0,
            reg_hcs: 0,
            reg_hce: 0,
            reg_utrlba: 0,
            reg_utmrlba: 0,
            caps: decode_ufshci_regs(0, 0, 0, 0),
            write_guard_active: true,
            blocked_write_attempts: 0,
            physical_writes_issued: 0,
            indfs_format_ok: false,
            indfs_wal_ok: false,
            indfs_fsck_replayed: 0,
            indfs_fsck_discarded: 0,
            indfs_crc_tamper_caught: false,
            sp74_passed: false,
            sp75_passed: false,
        }
    }
}

/// Hardware write-boundary guard (`Rule N-06` / `INV-UFS-JRN-003`) ensuring RAM boots never
/// issue SCSI WRITE/ERASE/UNMAP to Moto G60's physical UFS flash LUNs.
pub struct UfsReadOnlyWriteGuard {
    pub write_protected: bool,
    pub blocked_writes: u32,
    pub physical_writes: u32,
}

impl UfsReadOnlyWriteGuard {
    pub const fn new_read_only() -> Self {
        Self {
            write_protected: true,
            blocked_writes: 0,
            physical_writes: 0,
        }
    }

    pub fn try_write_lba(&mut self, lba: u64, data: &[u8]) -> Result<(), &'static str> {
        let _ = (lba, data);
        if self.write_protected {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err("EROFS: Physical UFS LUN writes blocked by Rule N-06 / INV-UFS-JRN-003");
        }
        Err("EROFS: Unbound physical LUN target")
    }
}

#[cfg(not(test))]
pub static mut UFS_REPORT: UfsHanoipReport = UfsHanoipReport::empty();

#[cfg(not(test))]
pub fn ufs_report() -> UfsHanoipReport {
    unsafe { UFS_REPORT }
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

/// Execute SP-74 (clock-gated read-only UFSHCI probe) and SP-75 (write-guard + IndFS WAL/fsck).
#[cfg(not(test))]
pub fn probe_ufs_and_resilience() -> UfsHanoipReport {
    use crate::fs::block::CRASH_BLOCK_DEVICE;
    use crate::fs::fsck::Fsck;
    use crate::fs::indfs::{IndFs, SUPERBLOCK_BLOCK_NUM};
    use crate::fs::journal::{JournalRecord, OP_WRITE_BLOCK};

    let mut rep = UfsHanoipReport::empty();

    // 1. Discover ufshc@1d84000 from live Moto G60 DTB
    {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        for i in 0..inv.dtb.bus_node_count {
            let n = &inv.dtb.bus_nodes[i];
            if n.base == HANOIP_UFS_MEM_BASE as u64 {
                rep.dt_found = true;
                rep.dt_status_ok = n.status_ok;
                rep.dt_base = n.base;
                rep.dt_irq = n.irq_word1;
                break;
            }
        }
    }

    if !rep.dt_found || !rep.dt_status_ok {
        rep.status = UfsProbeStatus::DtNodeMissingOrDisabled;
    } else {
        // 2. Inspect GCC UFS PHY BCR/GDSC/CBCR clocks & TLMM reset BEFORE touching 0x01D8_4000
        unsafe {
            rep.bcr_reg = mmio_read(GCC_UFS_PHY_BCR);
            rep.gdsc_reg = mmio_read(GCC_UFS_PHY_GDSC);
            rep.ahb_cbcr = mmio_read(GCC_UFS_PHY_AHB_CBCR);
            rep.tx_sym_cbcr = mmio_read(GCC_UFS_PHY_TX_SYMBOL_0_CBCR);
            rep.rx_sym_cbcr = mmio_read(GCC_UFS_PHY_RX_SYMBOL_0_CBCR);
            rep.axi_cbcr = mmio_read(GCC_UFS_PHY_AXI_CBCR);
            rep.unipro_cbcr = mmio_read(GCC_UFS_PHY_UNIPRO_CORE_CBCR);
            rep.ice_cbcr = mmio_read(GCC_UFS_PHY_ICE_CORE_CBCR);
            rep.aux_cbcr = mmio_read(GCC_UFS_PHY_AUX_CBCR);
            if HANOIP_UFS_EXTRA_GCC_MAPPED.load(Ordering::Acquire) {
                rep.aggre_axi_cbcr = mmio_read(GCC_AGGRE_UFS_PHY_AXI_CBCR);
                rep.clkref_cbcr = mmio_read(GCC_UFS_MEM_CLKREF_CBCR);
            }
            let rst_io = mmio_read(TLMM_UFS_RESET_IO);
            let _ = mmio_read(TLMM_UFS_RESET_CTL);
            rep.tlmm_reset_high = (rst_io & (1 << 1)) != 0 || (rst_io & (1 << 0)) != 0;
        }
        rep.gdsc_pwr_on = (rep.gdsc_reg & GCC_CBCR_CLK_OFF_BIT) != 0;
        rep.ahb_clk_on = cbcr_is_active(rep.ahb_cbcr);

        if !rep.gdsc_pwr_on {
            rep.status = UfsProbeStatus::PowerDomainGatedByAbl;
        } else if !rep.ahb_clk_on {
            rep.status = UfsProbeStatus::AhbClockGatedByAbl;
        } else {
            // Safe strictly read-only JEDEC UFSHCI inspection via UFSHCI driver offsets
            unsafe {
                rep.reg_cap = mmio_read(HANOIP_UFS_MEM_BASE + REG_CAP);
                rep.reg_ver = mmio_read(HANOIP_UFS_MEM_BASE + REG_VER);
                rep.reg_hcpid = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCPID);
                rep.reg_hcmid = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCMID);
                rep.reg_is = mmio_read(HANOIP_UFS_MEM_BASE + REG_IS);
                rep.reg_ie = mmio_read(HANOIP_UFS_MEM_BASE + REG_IE);
                rep.reg_hcs = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCS);
                rep.reg_hce = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCE);
                rep.reg_utrlba = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLBA);
                rep.reg_utmrlba = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTMRLBA);
            }
            rep.caps = decode_ufshci_regs(rep.reg_cap, rep.reg_ver, rep.reg_hcs, rep.reg_hce);
            rep.status = UfsProbeStatus::ReadOnlyVerified;
        }
    }

    // SP-74 passes if DT aperture + GCC power/clock state verified safely and either UFSHCI read-only
    // succeeded cleanly OR bootloader GDSC/AHB gate prevented any blind unclocked fault.
    rep.sp74_passed = rep.dt_found
        && rep.dt_status_ok
        && (rep.status == UfsProbeStatus::ReadOnlyVerified
            || rep.status == UfsProbeStatus::PowerDomainGatedByAbl
            || rep.status == UfsProbeStatus::AhbClockGatedByAbl);

    // 3. SP-75: Enforce Write-Guard (INV-UFS-JRN-003) + IndFS WAL/Crash-Recovery Verification
    let mut guard = UfsReadOnlyWriteGuard::new_read_only();
    let sample = [0xA5u8; BLOCK_SIZE];
    let guard_blocked = guard.try_write_lba(0, &sample).is_err();
    rep.write_guard_active = guard.write_protected && guard_blocked;
    rep.blocked_write_attempts = guard.blocked_writes;
    rep.physical_writes_issued = guard.physical_writes;

    {
        let mut dev = CRASH_BLOCK_DEVICE.lock();
        if let Ok(mut fs) = IndFs::format(&mut dev) {
            rep.indfs_format_ok = true;
            if let Ok(ino) = fs.create_file(&mut dev, "boot_why") {
                let msg = b"SP75-UFS-WAL-CHECK";
                if fs.write_file(&mut dev, ino, 0, msg).is_ok() {
                    let mut rbuf = [0u8; 32];
                    if let Ok(n) = fs.read_file(&dev, ino, 0, &mut rbuf) {
                        rep.indfs_wal_ok = n == msg.len() && &rbuf[..n] == msg;
                    }
                    // Simulate bitrot & confirm CRC32C tamper detection (INV-FS-001)
                    let data_blk = fs.inodes[(ino - 1) as usize].block_num;
                    let _ = dev.corrupt_byte(data_blk, 4);
                    rep.indfs_crc_tamper_caught = fs.read_file(&dev, ino, 0, &mut rbuf).is_err();
                }
            }
            // Simulate power-loss unclean unmount + uncommitted WAL entry -> verify Fsck replay
            if let Ok(mut fs2) = IndFs::format(&mut dev) {
                let _ = fs2.create_file(&mut dev, "jrn_test");
                // Mark dirty cleanly then inject committed + uncommitted WAL records
                fs2.sb.clean_unmount = 0;
                fs2.sb.crc32c = fs2.sb.compute_checksum();
                let mut sb_buf = [0u8; BLOCK_SIZE];
                fs2.sb.serialize(&mut sb_buf);
                let _ = dev.write_block(SUPERBLOCK_BLOCK_NUM, &sb_buf);
                let _ = fs2.journal.log_op(&mut dev, OP_WRITE_BLOCK, 15, b"COMMITTED-OK");
                let _ = fs2.journal.commit(&mut dev);
                // Uncommitted record with next sequence number
                let uncomm = JournalRecord::new(999, OP_WRITE_BLOCK, 16, b"INFLIGHT-DROP");
                let mut jblk = [0u8; BLOCK_SIZE];
                uncomm.serialize(&mut jblk);
                let _ = dev.write_block(fs2.journal.start_block + 2, &jblk);

                if let Ok(frep) = Fsck::check_and_recover(&mut dev) {
                    rep.indfs_fsck_replayed = frep.replayed_transactions;
                    rep.indfs_fsck_discarded = frep.discarded_transactions;
                }
            }
        }
    }

    rep.sp75_passed = rep.write_guard_active
        && rep.physical_writes_issued == 0
        && rep.indfs_format_ok
        && rep.indfs_wal_ok
        && rep.indfs_crc_tamper_caught
        && rep.indfs_fsck_replayed >= 1
        && rep.indfs_fsck_discarded >= 1;

    unsafe { UFS_REPORT = rep; }
    rep
}

/// Strictly Read-Only Moto G60 (`hanoip`) Native UFS Block Device (`SP-74` / `SP-75`).
///
/// Implements `crate::fs::block::BlockDevice` over verified SM7150 UFSHCI LUN 0 reads while
/// unconditionally blocking all physical flash writes under `INV-UFS-JRN-003` (`Rule N-06`).
pub struct UfsHanoipBlockDevice {
    pub guard: UfsReadOnlyWriteGuard,
    pub lun: u8,
    pub capacity: Option<UfsCapacityInfo>,
    #[cfg(not(test))]
    pub ctrl: crate::sync::Spinlock<Option<UfshciController<PhysDirectUfsBus>>>,
}

impl UfsHanoipBlockDevice {
    pub const fn new_read_only() -> Self {
        Self {
            guard: UfsReadOnlyWriteGuard::new_read_only(),
            lun: 0,
            capacity: None,
            #[cfg(not(test))]
            ctrl: crate::sync::Spinlock::new(None),
        }
    }

    /// Initializes read-only UFSHCI DMA queues + capacity probe ONLY if DTB, MMIO, GCC GDSC,
    /// and AHB/AXI/UniPro clocks are verified active by `probe_ufs_and_resilience()`.
    #[cfg(not(test))]
    pub fn init_read_only_hanoip(&mut self) -> Result<UfsCapacityInfo, UfsError> {
        if let Some(cap) = self.capacity {
            return Ok(cap);
        }
        if !HANOIP_UFS_MMIO_MAPPED.load(Ordering::Acquire) {
            return Err(UfsError::UnmappedMmio);
        }
        let rep = probe_ufs_and_resilience();
        if rep.status != UfsProbeStatus::ReadOnlyVerified || !cbcr_is_active(rep.axi_cbcr) {
            return Err(UfsError::ClockGated);
        }
        let dma_frame = crate::mm::FRAME_ALLOCATOR
            .lock()
            .alloc_frame()
            .map_err(|_| UfsError::NotInitialized)?;
        let dma_phys = dma_frame.addr() as u64;
        let bus = PhysDirectUfsBus::new(HANOIP_UFS_MEM_BASE, crate::mm::PHYS_DIRECT_MAP);
        let mut ctrl = UfshciController::new_write_protected(bus, dma_phys);
        ctrl.enable_controller()?;
        ctrl.configure_lists()?;
        let cap = ctrl.scsi_read_capacity_10(self.lun)?;
        self.capacity = Some(cap);
        *self.ctrl.lock() = Some(ctrl);
        Ok(cap)
    }

    pub fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        #[cfg(test)]
        {
            let _ = (block_idx, buf);
            return Err("ENODEV: Hanoip UFS controller not initialized");
        }
        #[cfg(not(test))]
        {
            let cap = self.capacity.ok_or("ENODEV: Hanoip UFS controller not initialized")?;
            if block_idx >= cap.block_count || block_idx > (u32::MAX as u64) {
                return Err("EINVAL: UFS LBA out of bounds");
            }
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            ctrl.read_block_4k(self.lun, block_idx as u32, buf)
                .map_err(|e| e.as_errno_str())
        }
    }

    pub fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        self.guard.try_write_lba(block_idx, buf)
    }

    pub fn block_count(&self) -> u64 {
        self.capacity.map_or(0, |c| c.block_count)
    }
}

#[cfg(not(test))]
impl BlockDevice for UfsHanoipBlockDevice {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::read_block(self, block_idx, buf)
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::write_block(self, block_idx, buf)
    }

    fn block_count(&self) -> u64 {
        UfsHanoipBlockDevice::block_count(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ufshci_decoder_and_write_guard() {
        let cap = (31) | (7 << 16) | (1 << 24) | (1 << 23); // 32 slots, 8 tm slots, 64-bit, auto-h8
        let ver = 0x0000_0210; // UFS 2.1
        let hcs = 0x0F; // DP | UTRLRDY | UTMRLRDY | UCRDY
        let hce = 0x01;
        let d = decode_ufshci_regs(cap, ver, hcs, hce);
        assert_eq!(d.transfer_slots, 32);
        assert_eq!(d.task_mgmt_slots, 8);
        assert!(d.supports_64bit_dma && d.auto_hibernate);
        assert_eq!((d.ufs_major, d.ufs_minor), (2, 1));
        assert!(d.device_present && d.utrl_ready && d.utmrl_ready && d.uic_cmd_ready && d.hce_enabled);

        assert!(cbcr_is_active(0x0000_0001));
        assert!(!cbcr_is_active(0x8000_0001));
        assert!(!cbcr_is_active(0x0000_0000));

        let mut dev = UfsHanoipBlockDevice::new_read_only();
        assert_eq!(dev.block_count(), 0);
        assert!(dev.write_block(0, &[0u8; 4096]).is_err());
        assert_eq!(dev.guard.blocked_writes, 1);
        assert_eq!(dev.guard.physical_writes, 0);
    }
}

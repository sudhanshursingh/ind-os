//! Read-Only ARM GICv3 Architectural Preflight & Hardware Identification for IndK (SP-71B)
//!
//! Strictly READ-ONLY:
//! - Maps nothing on its own (consumes validated TTBR1 DEVICE_MMIO mappings).
//! - Writes ZERO GICD, GICR, GICR_WAKER, or ICC_* registers.
//! - Keeps hardware IRQs masked (`DAIF.I = 1`).
//! - Host-testable decoding helpers for MPIDR/GICR_TYPER affinity & GICD_TYPER fields.

use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
#[cfg(not(test))]
use core::sync::atomic::{AtomicBool, AtomicU64};
#[cfg(not(test))]
use crate::mm::dtb::{DtbGicInfo, MAX_GICR_REGIONS};
#[cfg(not(test))]
use crate::mm::page_table::MmioMapError;
#[cfg(not(test))]
use crate::sync::{LockRank, Spinlock};

#[cfg(test)]
mod test_stubs {
    pub const MAX_GICR_REGIONS: usize = 4;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DtbError {
        InvalidMemoryRegion,
        ArithmeticOverflow,
        OverlappingRegions,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DtbGicRegion {
        pub base: u64,
        pub size: u64,
    }

    impl DtbGicRegion {
        pub const fn empty() -> Self {
            Self { base: 0, size: 0 }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DtbGicInfo {
        pub found: bool,
        pub status_ok: bool,
        pub gicd_base: u64,
        pub gicd_size: u64,
        pub gicr_regions: [DtbGicRegion; MAX_GICR_REGIONS],
        pub gicr_region_count: usize,
        pub redistributor_stride: u64,
        pub dt_redistributor_regions: u32,
        pub interrupt_cells: u32,
        pub has_interrupt_cells: bool,
        pub phandle: u32,
        pub range_error: Option<DtbError>,
    }

    impl DtbGicInfo {
        pub const fn empty() -> Self {
            Self {
                found: false,
                status_ok: false,
                gicd_base: 0,
                gicd_size: 0,
                gicr_regions: [DtbGicRegion::empty(); MAX_GICR_REGIONS],
                gicr_region_count: 0,
                redistributor_stride: 0,
                dt_redistributor_regions: 0,
                interrupt_cells: 0,
                has_interrupt_cells: false,
                phandle: 0,
                range_error: None,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MmioMapError {
        EmptyOrZeroRange,
        Unaligned16K,
        AddressOverflow,
        DisallowedDramAlias,
        MappingConflict,
        TranslationVerificationFailed,
    }
}

#[cfg(test)]
use test_stubs::{DtbGicInfo, MmioMapError, MAX_GICR_REGIONS};

pub const MAX_GICR_FRAMES: usize = 16;

// Read-only & control GIC Distributor register offsets (ARM IHI 0069)
#[cfg(not(test))]
const GICD_CTLR_OFFSET: usize = 0x0000;
#[cfg(not(test))]
const GICD_TYPER_OFFSET: usize = 0x0004;
#[cfg(not(test))]
const GICD_IIDR_OFFSET: usize = 0x0008;
#[cfg(not(test))]
const GICD_IGROUPR_OFFSET: usize = 0x0080;
#[cfg(not(test))]
const GICD_ISENABLER_OFFSET: usize = 0x0100;
#[cfg(not(test))]
const GICD_ICENABLER_OFFSET: usize = 0x0180;
#[cfg(not(test))]
const GICD_ICPENDR_OFFSET: usize = 0x0280;
#[cfg(not(test))]
const GICD_IPRIORITYR_OFFSET: usize = 0x0400;
#[cfg(not(test))]
const GICD_ICFGR_OFFSET: usize = 0x0C00;
#[cfg(not(test))]
const GICD_IROUTER_OFFSET: usize = 0x6000;
#[cfg(not(test))]
const GICD_PIDR2_OFFSET: usize = 0xFFE8;

const GICD_CTLR_ENABLE_G1: u32 = 1 << 0;
const GICD_CTLR_ENABLE_G1A: u32 = 1 << 1;
const GICD_CTLR_ARE_NS: u32 = 1 << 4;
#[cfg(not(test))]
const GICD_CTLR_RWP: u32 = 1 << 31;

// GIC Redistributor RD_base and SGI_base (+0x1_0000) register offsets (ARM IHI 0069)
#[cfg(not(test))]
const GICR_TYPER_LO_OFFSET: usize = 0x0008;
#[cfg(not(test))]
const GICR_TYPER_HI_OFFSET: usize = 0x000C;
#[cfg(not(test))]
const GICR_WAKER_OFFSET: usize = 0x0014;
#[cfg(not(test))]
const GICR_PIDR2_OFFSET: usize = 0xFFE8;

#[cfg(not(test))]
const GICR_WAKER_PROCESSOR_SLEEP: u32 = 1 << 1;
#[cfg(not(test))]
const GICR_WAKER_CHILDREN_ASLEEP: u32 = 1 << 2;

#[cfg(not(test))]
const GICR_SGI_BASE_DELTA: usize = 0x1_0000;
#[cfg(not(test))]
const GICR_IGROUPR0_OFFSET: usize = 0x0080;
#[cfg(not(test))]
const GICR_ISENABLER0_OFFSET: usize = 0x0100;
#[cfg(not(test))]
const GICR_ICENABLER0_OFFSET: usize = 0x0180;
#[cfg(not(test))]
const GICR_ISPENDR0_OFFSET: usize = 0x0200;
#[cfg(not(test))]
const GICR_ICPENDR0_OFFSET: usize = 0x0280;
#[cfg(not(test))]
const GICR_IPRIORITYR_OFFSET: usize = 0x0400;
#[cfg(not(test))]
const GICR_ICFGR1_OFFSET: usize = 0x0C04;
#[cfg(not(test))]
const GICR_IGRPMODR0_OFFSET: usize = 0x0D00;

const DEFAULT_GICR_STRIDE_BASE: u64 = 0x2_0000; // 128 KB (RD_base + SGI_base)
const DEFAULT_GICR_STRIDE_VLPI: u64 = 0x4_0000; // 256 KB when VLPIS=1

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GicIdentVerdict {
    NotRun,
    Pass,
    PartialPass,
    Blocked,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuGicPreflight {
    pub entry_el: u8,
    pub entry_sre_el2_valid: bool,
    pub entry_sre_el2: u64,
    pub entry_sre_el2_post: u64,
    pub entry_sre_el2_enable_ok: bool,
    pub current_el: u8,
    pub mpidr_el1: u64,
    pub mpidr_affinity: u32,
    pub id_aa64pfr0_gic: u8,
    pub daif: u64,
    pub irq_masked: bool,
    pub icc_sre_el1_probed: bool,
    pub icc_sre_el1: u64,
    pub icc_sre_el1_post: u64,
    pub icc_probe_note: &'static str,
}

impl CpuGicPreflight {
    pub const fn empty() -> Self {
        Self {
            entry_el: 0,
            entry_sre_el2_valid: false,
            entry_sre_el2: 0,
            entry_sre_el2_post: 0,
            entry_sre_el2_enable_ok: false,
            current_el: 0,
            mpidr_el1: 0,
            mpidr_affinity: 0,
            id_aa64pfr0_gic: 0,
            daif: 0,
            irq_masked: true,
            icc_sre_el1_probed: false,
            icc_sre_el1: 0,
            icc_sre_el1_post: 0,
            icc_probe_note: "NOT PROBED",
        }
    }
}

/// Pure host-testable classifier for EL2/EL1 `ICC_SRE_*` accessibility without trapping.
pub const fn classify_icc_sre_access(
    entry_el: u8,
    pfr0_gic: u8,
    el2_valid: bool,
    _el2_pre: u64,
    el2_post: u64,
    el1_probed: bool,
    el1_val: u64,
) -> &'static str {
    if pfr0_gic == 0 {
        "NO GIC SYSREG (PFR0.GIC=0)"
    } else if entry_el == 2 && (!el2_valid || (el2_post & (1 << 3)) == 0) {
        "SKIP EL1 ICC_SRE (EL2 ENABLE=0)"
    } else if !el1_probed {
        "EL1 ICC_SRE UNPROBED"
    } else if (el1_val & 1) != 0 {
        if entry_el == 2 && (el2_post & 0x9) == 0x9 {
            "EL2 SRE|ENABLE -> ICC_SRE_EL1.SRE=1"
        } else {
            "ICC_SRE_EL1.SRE=1"
        }
    } else {
        "ICC_SRE_EL1.SRE=0"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GicrFrameInfo {
    pub index: usize,
    pub phys_base: u64,
    pub typer: u64,
    pub affinity_value: u32,
    pub proc_num: u16,
    pub last: bool,
    pub vlpis: bool,
    pub pidr2: u32,
    pub arch_rev: u8,
    pub matches_boot_cpu: bool,
}

impl GicrFrameInfo {
    pub const fn empty() -> Self {
        Self {
            index: 0,
            phys_base: 0,
            typer: 0,
            affinity_value: 0,
            proc_num: 0,
            last: false,
            vlpis: false,
            pidr2: 0,
            arch_rev: 0,
            matches_boot_cpu: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GicV3IdentificationReport {
    pub preflight: CpuGicPreflight,
    pub dtb_gic: DtbGicInfo,
    pub gicd_mapped: bool,
    pub gicd_pages: usize,
    pub gicd_map_err: Option<MmioMapError>,
    pub gicr_mapped: bool,
    pub gicr_pages: usize,
    pub gicr_map_err: Option<MmioMapError>,
    pub hw_probed: bool,
    pub gicd_typer: u32,
    pub gicd_iidr: u32,
    pub gicd_pidr2: u32,
    pub gicd_arch_rev: u8,
    pub gicd_max_intids: u32,
    pub gicd_security_extn: bool,
    pub gicd_a3v: bool,
    pub gicr_frames: [GicrFrameInfo; MAX_GICR_FRAMES],
    pub gicr_count: usize,
    pub gicr_last_seen: bool,
    pub effective_stride: u64,
    pub matched_gicr_index: Option<usize>,
    pub verdict: GicIdentVerdict,
    // SP-71C activation telemetry
    pub activated: bool,
    pub gicd_ctlr_before: u32,
    pub gicd_ctlr_after: u32,
    pub gicd_rwp_ok: bool,
    pub gicr_waker_before: u32,
    pub gicr_waker_after: u32,
    pub gicr_wake_ok: bool,
    pub icc_pmr_el1: u64,
    pub icc_bpr1_el1: u64,
    pub icc_ctlr_el1: u64,
    pub icc_igrpen1_el1: u64,
    pub activation_note: &'static str,
    // SP-71D empirical timer PPI telemetry
    pub timer_ppi_probed: bool,
    pub timer_ispendr0_before: u32,
    pub timer_ispendr0: u32,
    pub timer_ispendr0_delta: u32,
    pub timer_icfgr1: u32,
    pub timer_dt_hint: Option<u32>,
    pub timer_irq_resolved: Option<u32>,
    pub timer_ppi_count: u32,
    pub irq_live_verified: bool,
    pub timer_probe_note: &'static str,
}

impl GicV3IdentificationReport {
    pub const fn empty() -> Self {
        Self {
            preflight: CpuGicPreflight::empty(),
            dtb_gic: DtbGicInfo::empty(),
            gicd_mapped: false,
            gicd_pages: 0,
            gicd_map_err: None,
            gicr_mapped: false,
            gicr_pages: 0,
            gicr_map_err: None,
            hw_probed: false,
            gicd_typer: 0,
            gicd_iidr: 0,
            gicd_pidr2: 0,
            gicd_arch_rev: 0,
            gicd_max_intids: 0,
            gicd_security_extn: false,
            gicd_a3v: false,
            gicr_frames: [GicrFrameInfo::empty(); MAX_GICR_FRAMES],
            gicr_count: 0,
            gicr_last_seen: false,
            effective_stride: 0,
            matched_gicr_index: None,
            verdict: GicIdentVerdict::NotRun,
            activated: false,
            gicd_ctlr_before: 0,
            gicd_ctlr_after: 0,
            gicd_rwp_ok: false,
            gicr_waker_before: 0,
            gicr_waker_after: 0,
            gicr_wake_ok: false,
            icc_pmr_el1: 0,
            icc_bpr1_el1: 0,
            icc_ctlr_el1: 0,
            icc_igrpen1_el1: 0,
            activation_note: "NOT ACTIVATED",
            timer_ppi_probed: false,
            timer_ispendr0_before: 0,
            timer_ispendr0: 0,
            timer_ispendr0_delta: 0,
            timer_icfgr1: 0,
            timer_dt_hint: None,
            timer_irq_resolved: None,
            timer_ppi_count: 0,
            irq_live_verified: false,
            timer_probe_note: "NOT PROBED",
        }
    }
}

#[cfg(not(test))]
pub static GICV3_REPORT: Spinlock<GicV3IdentificationReport> =
    Spinlock::new_ranked(GicV3IdentificationReport::empty(), LockRank::Gic, true);

#[cfg(not(test))]
static GICV3_DTB_MODE: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static IRQ_DISPATCH_READY: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static ACTIVE_GICD_BASE: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static ACTIVE_GICR_SGI_BASE: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static ACTIVE_GICR_SGI_BASES: [AtomicUsize; 8] = [const { AtomicUsize::new(0) }; 8];
#[cfg(not(test))]
static ACTIVE_GICD_MAX_INTIDS: AtomicU32 = AtomicU32::new(0);
#[cfg(not(test))]
static ACTIVE_TIMER_IRQ: AtomicU32 = AtomicU32::new(30);
#[cfg(not(test))]
static LAST_LIVE_DAIF: AtomicU64 = AtomicU64::new(0);

/// Pure helper: compute two-step or single-step NS Group 1 GICD_CTLR value `(needs_are_first, target)`.
#[inline]
pub const fn compute_gicd_ctlr_ns_target(current: u32) -> (bool, u32) {
    let target = (current & !0x3F) | GICD_CTLR_ARE_NS | GICD_CTLR_ENABLE_G1A | GICD_CTLR_ENABLE_G1;
    let needs_are_prestep = (current & GICD_CTLR_ARE_NS) == 0;
    (needs_are_prestep, target)
}

/// Pure helper: decode `GICR_ISPENDR0` PPI bits `[31:16]`.
/// Returns `(asserted_ppi_count, unique_intid_if_exact_one)`.
#[inline]
pub const fn extract_active_ppi_intids(ispendr0: u32) -> (u32, Option<u32>) {
    let ppi_mask = (ispendr0 >> 16) & 0xFFFF;
    let count = ppi_mask.count_ones();
    if count == 1 {
        let bit = ppi_mask.trailing_zeros();
        (1, Some(16 + bit))
    } else {
        (count, None)
    }
}

/// Pure helper: resolve NS physical timer PPI from before/after `GICR_ISPENDR0` snapshots
/// and an optional DTB NS-phys PPI hint (`16..32`).
/// Returns `(selected_ppi, delta_mask, count, diagnostic_note)`.
#[inline]
pub const fn resolve_timer_ppi_from_ispendr0(
    before: u32,
    after: u32,
    dt_ns_phys_ppi: Option<u32>,
) -> (Option<u32>, u32, u32, &'static str) {
    let delta = after & !before;
    let (delta_cnt, delta_uniq) = extract_active_ppi_intids(delta);
    let (after_cnt, after_uniq) = extract_active_ppi_intids(after);

    if let Some(id) = delta_uniq {
        return (Some(id), delta, delta_cnt, "DELTA PPI CONFIRMED BY SILICON");
    }

    if let Some(dt_id) = dt_ns_phys_ppi {
        if dt_id >= 16 && dt_id < 32 && (after & (1u32 << dt_id)) != 0 {
            return (
                Some(dt_id),
                delta,
                after_cnt,
                "DTB+SILICON PPI CONFIRMED IN ISPENDR0",
            );
        }
    }

    if let Some(id) = after_uniq {
        return (Some(id), delta, after_cnt, "UNIQUE PPI BIT CONFIRMED BY SILICON");
    }

    if after_cnt > 1 && dt_ns_phys_ppi.is_none() && (after & (1u32 << 30)) != 0 {
        return (Some(30), delta, after_cnt, "MULTI PPI (BIT 30 SELECTED)");
    }

    if after_cnt == 0 {
        (None, delta, 0, "NO ASSERTED PPI IN ISPENDR0")
    } else {
        (None, delta, after_cnt, "AMBIGUOUS ISPENDR0 WITHOUT DT MATCH")
    }
}

/// Encode AArch64 MPIDR_EL1 affinity bytes (`Aff3:Aff2:Aff1:Aff0`) to match `GICR_TYPER[63:32]`.
#[inline]
pub const fn decode_mpidr_affinity(mpidr_el1: u64) -> u32 {
    let aff3 = ((mpidr_el1 >> 32) & 0xFF) as u32;
    let aff2 = ((mpidr_el1 >> 16) & 0xFF) as u32;
    let aff1 = ((mpidr_el1 >> 8) & 0xFF) as u32;
    let aff0 = (mpidr_el1 & 0xFF) as u32;
    (aff3 << 24) | (aff2 << 16) | (aff1 << 8) | aff0
}

/// Decode `GICR_TYPER` 64-bit register -> `(affinity_value, processor_number, last, vlpis)`.
#[inline]
pub const fn decode_gicr_typer(typer: u64) -> (u32, u16, bool, bool) {
    let affinity_value = (typer >> 32) as u32;
    let proc_num = ((typer >> 8) & 0xFFFF) as u16;
    let last = ((typer >> 4) & 1) != 0;
    let vlpis = ((typer >> 1) & 1) != 0;
    (affinity_value, proc_num, last, vlpis)
}

/// Decode `GICD_TYPER` -> `(max_intids, cpu_number, security_extn, a3v)`.
#[inline]
pub const fn decode_gicd_typer(typer: u32) -> (u32, u32, bool, bool) {
    let it_lines = typer & 0x1F;
    let raw_max = (it_lines + 1) * 32;
    let max_intids = if raw_max > 1020 { 1020 } else { raw_max };
    let cpu_number = ((typer >> 5) & 0x7) + 1;
    let security_extn = ((typer >> 10) & 1) != 0;
    let a3v = ((typer >> 24) & 1) != 0;
    (max_intids, cpu_number, security_extn, a3v)
}

/// Walk redistributor regions dynamically using runtime-DTB bounds and a caller-supplied
/// read-only RD_base accessor returning `(gicr_typer_u64, gicr_pidr2_u32)`.
/// Never assumes 8 redistributors from CPU DT nodes; stops at `GICR_TYPER.Last` or region end.
pub fn collect_gicr_frames_with_reader<F>(
    dtb_gic: &DtbGicInfo,
    boot_affinity: u32,
    mut read_rd: F,
) -> ([GicrFrameInfo; MAX_GICR_FRAMES], usize, bool, u64, Option<usize>)
where
    F: FnMut(u64) -> (u64, u32),
{
    let mut frames = [GicrFrameInfo::empty(); MAX_GICR_FRAMES];
    let region_count = if dtb_gic.gicr_region_count > MAX_GICR_REGIONS {
        MAX_GICR_REGIONS
    } else {
        dtb_gic.gicr_region_count
    };
    let dt_stride = dtb_gic.redistributor_stride;
    let mut idx = 0usize;
    let mut last_seen = false;
    let mut recorded_stride = dt_stride;
    let mut matched_idx = None;

    for r_i in 0..region_count {
        if last_seen {
            break;
        }
        let region = dtb_gic.gicr_regions[r_i];
        let mut offset = 0u64;

        while offset
            .checked_add(DEFAULT_GICR_STRIDE_BASE)
            .map_or(false, |e| e <= region.size)
        {
            let rd_phys = region.base + offset;
            let (r_typer, r_pidr2) = read_rd(rd_phys);
            let r_arch = ((r_pidr2 >> 4) & 0xF) as u8;

            let (aff, proc_num, is_last, vlpis) = decode_gicr_typer(r_typer);
            let step = if dt_stride >= DEFAULT_GICR_STRIDE_BASE {
                dt_stride
            } else if vlpis {
                DEFAULT_GICR_STRIDE_VLPI
            } else {
                DEFAULT_GICR_STRIDE_BASE
            };
            if recorded_stride == 0 {
                recorded_stride = step;
            }

            let matches = aff == boot_affinity;
            if matches && matched_idx.is_none() && idx < MAX_GICR_FRAMES {
                matched_idx = Some(idx);
            }

            if idx < MAX_GICR_FRAMES {
                frames[idx] = GicrFrameInfo {
                    index: idx,
                    phys_base: rd_phys,
                    typer: r_typer,
                    affinity_value: aff,
                    proc_num,
                    last: is_last,
                    vlpis,
                    pidr2: r_pidr2,
                    arch_rev: r_arch,
                    matches_boot_cpu: matches,
                };
                idx += 1;
            }

            if is_last {
                last_seen = true;
                break;
            }

            match offset.checked_add(step) {
                Some(next) if next < region.size => offset = next,
                _ => break,
            }
        }
    }

    (frames, idx, last_seen, recorded_stride, matched_idx)
}

/// Read-only CPU architectural preflight check (does NOT modify `ICC_SRE_ELx` or `DAIF`).
#[cfg(not(test))]
pub fn probe_cpu_preflight() -> CpuGicPreflight {
    let mut pre = CpuGicPreflight::empty();

    #[cfg(target_arch = "aarch64")]
    unsafe {
        let entry_el_raw = core::ptr::read_volatile(core::ptr::addr_of!(
            crate::arch::aarch64::INDK_ENTRY_CURRENT_EL
        ));
        let entry_sre_el2 = core::ptr::read_volatile(core::ptr::addr_of!(
            crate::arch::aarch64::INDK_ENTRY_ICC_SRE_EL2
        ));
        let entry_sre_el2_post = core::ptr::read_volatile(core::ptr::addr_of!(
            crate::arch::aarch64::INDK_ENTRY_ICC_SRE_EL2_POST
        ));
        let entry_sre_valid = core::ptr::read_volatile(core::ptr::addr_of!(
            crate::arch::aarch64::INDK_ENTRY_ICC_SRE_EL2_VALID
        )) != 0;

        let cur_el_raw: u64;
        let mpidr: u64;
        let pfr0: u64;
        let daif: u64;
        core::arch::asm!("mrs {}, CurrentEL", out(reg) cur_el_raw, options(nomem, nostack));
        core::arch::asm!("mrs {}, mpidr_el1", out(reg) mpidr, options(nomem, nostack));
        core::arch::asm!("mrs {}, id_aa64pfr0_el1", out(reg) pfr0, options(nomem, nostack));
        core::arch::asm!("mrs {}, daif", out(reg) daif, options(nomem, nostack));

        pre.entry_el = ((entry_el_raw >> 2) & 0x3) as u8;
        pre.entry_sre_el2_valid = entry_sre_valid;
        pre.entry_sre_el2 = entry_sre_el2;
        pre.entry_sre_el2_post = entry_sre_el2_post;
        pre.current_el = ((cur_el_raw >> 2) & 0x3) as u8;
        pre.mpidr_el1 = mpidr;
        pre.mpidr_affinity = decode_mpidr_affinity(mpidr);
        pre.id_aa64pfr0_gic = ((pfr0 >> 24) & 0xF) as u8;
        pre.entry_sre_el2_enable_ok = pre.id_aa64pfr0_gic == 0
            || pre.entry_el != 2
            || (entry_sre_valid && (entry_sre_el2_post & 0x9) == 0x9);
        pre.daif = daif;
        pre.irq_masked = (daif & (1 << 7)) != 0;

        if pre.id_aa64pfr0_gic != 0
            && !(pre.entry_el == 2 && (!entry_sre_valid || (entry_sre_el2_post & (1 << 3)) == 0))
        {
            let sre_el1: u64;
            core::arch::asm!("mrs {}, s3_0_c12_c12_5", out(reg) sre_el1, options(nomem, nostack));
            pre.icc_sre_el1_probed = true;
            pre.icc_sre_el1 = sre_el1;
            pre.icc_sre_el1_post = sre_el1;
        }
        pre.icc_probe_note = classify_icc_sre_access(
            pre.entry_el,
            pre.id_aa64pfr0_gic,
            pre.entry_sre_el2_valid,
            pre.entry_sre_el2,
            pre.entry_sre_el2_post,
            pre.icc_sre_el1_probed,
            pre.icc_sre_el1,
        );
    }

    pre
}

/// Record runtime DTB GIC metadata and mapping outcome before/during early bootstrap.
#[cfg(not(test))]
pub fn record_mapping_outcome(
    dtb_gic: DtbGicInfo,
    gicd_res: Result<usize, MmioMapError>,
    gicr_res: Result<usize, MmioMapError>,
) {
    let mut rep = GICV3_REPORT.lock_irqsave();
    *rep = GicV3IdentificationReport::empty();
    rep.dtb_gic = dtb_gic;
    match gicd_res {
        Ok(pages) => {
            rep.gicd_mapped = true;
            rep.gicd_pages = pages;
        }
        Err(e) => {
            rep.gicd_mapped = false;
            rep.gicd_map_err = Some(e);
        }
    }
    match gicr_res {
        Ok(pages) => {
            rep.gicr_mapped = true;
            rep.gicr_pages = pages;
        }
        Err(e) => {
            rep.gicr_mapped = false;
            rep.gicr_map_err = Some(e);
        }
    }
}

#[cfg(not(test))]
fn map_gic_mmio_pages_16k(
    pt_mgr: &mut crate::mm::PageTableManager16K,
    phys_base: usize,
    size: usize,
) -> Result<usize, MmioMapError> {
    if phys_base == 0 || size == 0 {
        return Err(MmioMapError::EmptyOrZeroRange);
    }
    if phys_base % crate::mm::PAGE_SIZE_16K != 0 || size % crate::mm::PAGE_SIZE_16K != 0 {
        return Err(MmioMapError::Unaligned16K);
    }
    let mut off = 0usize;
    let mut mapped = 0usize;
    while off < size {
        let phys = phys_base + off;
        let virt = crate::mm::PHYS_DIRECT_MAP + phys;
        if let Some((t_phys, t_flags)) = pt_mgr.translate(virt) {
            if t_phys == phys
                && t_flags.contains(crate::mm::page_table::PTE_PXN)
                && t_flags.contains(crate::mm::page_table::PTE_UXN)
                && t_flags.is_writable()
                && !t_flags.is_user()
            {
                mapped += 1;
                off += crate::mm::PAGE_SIZE_16K;
                continue;
            }
            return Err(MmioMapError::MappingConflict);
        }
        mapped += pt_mgr.map_device_mmio_region(phys, crate::mm::PAGE_SIZE_16K)?;
        off += crate::mm::PAGE_SIZE_16K;
    }
    Ok(mapped)
}

/// Map runtime-DTB-validated GICD and GICR apertures into `TTBR1_EL1` (`PageTableManager16K`).
/// Does NOT write any hardware registers and does NOT modify the physical allocator window.
#[cfg(not(test))]
pub fn map_gicv3_from_dtb(
    pt_mgr: &mut crate::mm::PageTableManager16K,
    dtb_gic: DtbGicInfo,
) {
    if !dtb_gic.found {
        record_mapping_outcome(
            dtb_gic,
            Err(MmioMapError::EmptyOrZeroRange),
            Err(MmioMapError::EmptyOrZeroRange),
        );
        return;
    }

    if let Some(_err) = dtb_gic.range_error {
        record_mapping_outcome(
            dtb_gic,
            Err(MmioMapError::AddressOverflow),
            Err(MmioMapError::AddressOverflow),
        );
        return;
    }

    let gicd_res = if dtb_gic.gicd_base <= usize::MAX as u64 && dtb_gic.gicd_size <= usize::MAX as u64 {
        map_gic_mmio_pages_16k(pt_mgr, dtb_gic.gicd_base as usize, dtb_gic.gicd_size as usize)
    } else {
        Err(MmioMapError::AddressOverflow)
    };

    let gicr_res = if dtb_gic.gicr_region_count == 0 {
        Err(MmioMapError::EmptyOrZeroRange)
    } else {
        let mut total_pages = 0usize;
        let mut err_opt: Option<MmioMapError> = None;
        let count = if dtb_gic.gicr_region_count > MAX_GICR_REGIONS {
            MAX_GICR_REGIONS
        } else {
            dtb_gic.gicr_region_count
        };
        let mut i = 0;
        while i < count {
            let reg = dtb_gic.gicr_regions[i];
            if reg.base <= usize::MAX as u64 && reg.size <= usize::MAX as u64 {
                match map_gic_mmio_pages_16k(pt_mgr, reg.base as usize, reg.size as usize) {
                    Ok(p) => total_pages = total_pages.saturating_add(p),
                    Err(e) => {
                        err_opt = Some(e);
                        break;
                    }
                }
            } else {
                err_opt = Some(MmioMapError::AddressOverflow);
                break;
            }
            i += 1;
        }
        match err_opt {
            Some(e) => Err(e),
            None => Ok(total_pages),
        }
    };

    record_mapping_outcome(dtb_gic, gicd_res, gicr_res);
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn read_ro_u32(phys: usize) -> u32 {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(phys);
    core::ptr::read_volatile(ptr)
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn write_mmio_u32(phys: usize, val: u32) {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(phys);
    core::ptr::write_volatile(ptr, val);
}

#[cfg(all(not(test), target_arch = "aarch64"))]
unsafe fn wait_gicd_rwp(gicd_base: usize) -> bool {
    for _ in 0..200_000 {
        if (read_ro_u32(gicd_base + GICD_CTLR_OFFSET) & GICD_CTLR_RWP) == 0 {
            return true;
        }
        crate::hal::platform::qcom_watchdog::pet();
        core::hint::spin_loop();
    }
    (read_ro_u32(gicd_base + GICD_CTLR_OFFSET) & GICD_CTLR_RWP) == 0
}

#[cfg(all(not(test), target_arch = "aarch64"))]
unsafe fn set_priority_byte_aligned32(prio_base: usize, index: usize, prio: u8) {
    let reg_addr = prio_base + (index & !3);
    let shift = (index & 3) * 8;
    let cur = read_ro_u32(reg_addr);
    let next = (cur & !(0xFFu32 << shift)) | ((prio as u32) << shift);
    write_mmio_u32(reg_addr, next);
}

/// Marks DTB-discovered GICv3 dispatch mode active for QEMU `-machine virt,gic-version=3`.
#[cfg(not(test))]
#[inline]
pub fn set_gicv3_dtb_mode(active: bool) {
    GICV3_DTB_MODE.store(active, Ordering::Release);
}

/// Returns true when the platform is configured for DTB-driven GICv3 dispatch.
#[cfg(not(test))]
#[inline(always)]
pub fn is_gicv3_dtb_mode() -> bool {
    GICV3_DTB_MODE.load(Ordering::Acquire)
}

/// Lock-free query: returns true only once SP-71C GICv3 activation and SP-71D timer PPI verification succeeded.
#[cfg(not(test))]
#[inline(always)]
pub fn is_irq_dispatch_ready() -> bool {
    IRQ_DISPATCH_READY.load(Ordering::Acquire)
}

/// Lock-free query: returns the empirically verified active Generic Timer INTID (PPI).
#[cfg(not(test))]
#[inline(always)]
pub fn active_timer_irq() -> u32 {
    ACTIVE_TIMER_IRQ.load(Ordering::Relaxed)
}

/// Lock-free acknowledge of active Non-secure Group 1 IRQ via `ICC_IAR1_EL1`.
#[cfg(not(test))]
#[inline(always)]
pub fn acknowledge_irq_ns() -> u32 {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let iar: u64;
        core::arch::asm!("mrs {}, s3_0_c12_c12_0", out(reg) iar, options(nomem, nostack));
        (iar as u32) & 0x00FF_FFFF
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        1023
    }
}

/// Lock-free End-of-Interrupt / deactivate via `ICC_EOIR1_EL1` (assuming `EOImode == 0`).
#[cfg(not(test))]
#[inline(always)]
pub fn end_of_interrupt_ns(intid: u32) {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let val = (intid & 0x00FF_FFFF) as u64;
        core::arch::asm!("msr s3_0_c12_c12_1, {}", "isb", in(reg) val, options(nomem, nostack));
    }
    #[cfg(not(test))]
    let _ = intid;
}

/// Lock-free emergency quiesce for any unexpected non-timer INTID inside IRQ context.
#[cfg(not(test))]
#[inline]
pub fn disable_irq_lockfree(intid: u32) {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        if intid < 32 {
            let cpu = crate::arch::aarch64::percpu::current_cpu_id();
            let mut sgi = ACTIVE_GICR_SGI_BASES
                .get(cpu)
                .map_or(0, |a| a.load(Ordering::Relaxed));
            if sgi == 0 {
                sgi = ACTIVE_GICR_SGI_BASE.load(Ordering::Relaxed);
            }
            if sgi != 0 {
                write_mmio_u32(sgi + GICR_ICENABLER0_OFFSET, 1u32 << intid);
                core::arch::asm!("dsb sy", "isb", options(nostack));
            }
        } else {
            let max_i = ACTIVE_GICD_MAX_INTIDS.load(Ordering::Relaxed);
            let gicd = ACTIVE_GICD_BASE.load(Ordering::Relaxed);
            if gicd != 0 && intid < max_i {
                let reg_off = GICD_ICENABLER_OFFSET + ((intid as usize / 32) * 4);
                write_mmio_u32(gicd + reg_off, 1u32 << (intid % 32));
                core::arch::asm!("dsb sy", "isb", options(nostack));
            }
        }
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = intid;
}

pub const MAX_SPI_HANDLERS: usize = 32;
const SPI_SLOT_CLAIMING: u32 = u32::MAX;

static SPI_HANDLER_IRQ: [AtomicU32; MAX_SPI_HANDLERS] = [const { AtomicU32::new(0) }; MAX_SPI_HANDLERS];
static SPI_HANDLER_FN: [AtomicUsize; MAX_SPI_HANDLERS] = [const { AtomicUsize::new(0) }; MAX_SPI_HANDLERS];

/// Convert a DTB GIC SPI index (`<0x0 spi flags>`) into its architectural GIC INTID (`32 + spi`).
#[inline]
pub const fn spi_to_intid(spi: u32) -> u32 {
    32 + spi
}

/// Encode `MPIDR_EL1` affinity bits `[Aff3:0]` into a GICv3 `GICD_IROUTER` value (`IRM = 0`).
#[inline]
pub const fn mpidr_to_irouter(mpidr_el1: u64) -> u64 {
    let aff0_2 = mpidr_el1 & 0x00FF_FFFF;
    let aff3 = (mpidr_el1 >> 32) & 0xFF;
    aff0_2 | (aff3 << 32)
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn write_mmio_u64(phys: usize, val: u64) {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u64>(phys);
    core::ptr::write_volatile(ptr, val);
}

/// Register a lock-free handler for a GICv3 SPI (`intid >= 32`) and route/enable it in GICD.
pub fn register_spi_handler(
    intid: u32,
    level_triggered: bool,
    handler: fn(u32),
) -> Result<(), &'static str> {
    if intid < 32 || intid >= 1020 {
        return Err("INVALID_SPI_INTID");
    }

    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let gicd = ACTIVE_GICD_BASE.load(Ordering::Acquire);
        let max_i = ACTIVE_GICD_MAX_INTIDS.load(Ordering::Acquire);
        if gicd == 0 {
            return Err("GICV3_NOT_ACTIVE");
        }
        if intid >= max_i {
            return Err("SPI_EXCEEDS_GICD_ITLINES");
        }
    }

    // Update existing slot or acquire a free slot via lock-free CAS using `SPI_SLOT_CLAIMING`.
    let mut chosen_slot: Option<usize> = None;
    for (idx, irq_slot) in SPI_HANDLER_IRQ.iter().enumerate() {
        if irq_slot.load(Ordering::Acquire) == intid
            && irq_slot
                .compare_exchange(intid, SPI_SLOT_CLAIMING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            chosen_slot = Some(idx);
            break;
        }
    }
    if chosen_slot.is_none() {
        for (idx, irq_slot) in SPI_HANDLER_IRQ.iter().enumerate() {
            if irq_slot
                .compare_exchange(0, SPI_SLOT_CLAIMING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                chosen_slot = Some(idx);
                break;
            }
        }
    }
    let slot = chosen_slot.ok_or("SPI_HANDLER_TABLE_FULL")?;

    SPI_HANDLER_FN[slot].store(handler as usize, Ordering::Release);
    SPI_HANDLER_IRQ[slot].store(intid, Ordering::Release);

    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let gicd = ACTIVE_GICD_BASE.load(Ordering::Acquire);
        let reg_word = (intid as usize / 32) * 4;
        let bit = 1u32 << (intid % 32);

        // 1. Mask during reconfiguration
        write_mmio_u32(gicd + GICD_ICENABLER_OFFSET + reg_word, bit);
        let _ = wait_gicd_rwp(gicd);

        // 2. Assign NS Group 1
        let grp = read_ro_u32(gicd + GICD_IGROUPR_OFFSET + reg_word);
        write_mmio_u32(gicd + GICD_IGROUPR_OFFSET + reg_word, grp | bit);

        // 3. Edge (`0b10`) vs level (`0b00`) in GICD_ICFGR
        let cfg_off = GICD_ICFGR_OFFSET + ((intid as usize / 16) * 4);
        let cfg_shift = (intid % 16) * 2;
        let mut icfgr = read_ro_u32(gicd + cfg_off);
        icfgr &= !(0b11 << cfg_shift);
        if !level_triggered {
            icfgr |= 0b10 << cfg_shift;
        }
        write_mmio_u32(gicd + cfg_off, icfgr);

        // 4. Priority 0xA0 + Route to boot CPU affinity via GICD_IROUTER(intid)
        set_priority_byte_aligned32(gicd + GICD_IPRIORITYR_OFFSET, intid as usize, 0xA0);
        let mpidr: u64;
        core::arch::asm!("mrs {}, mpidr_el1", out(reg) mpidr, options(nomem, nostack));
        write_mmio_u64(gicd + GICD_IROUTER_OFFSET + (intid as usize) * 8, mpidr_to_irouter(mpidr));

        // 5. Clear stale pending and unmask SPI
        write_mmio_u32(gicd + GICD_ICPENDR_OFFSET + reg_word, bit);
        write_mmio_u32(gicd + GICD_ISENABLER_OFFSET + reg_word, bit);
        let _ = wait_gicd_rwp(gicd);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }

    let _ = level_triggered;
    Ok(())
}

/// Mask `intid` in GICv3 and clear its registered dispatch entry.
pub fn unregister_spi_handler(intid: u32) {
    if intid < 32 {
        return;
    }
    #[cfg(not(test))]
    disable_irq_lockfree(intid);
    for (idx, irq_slot) in SPI_HANDLER_IRQ.iter().enumerate() {
        if irq_slot.load(Ordering::Acquire) == intid
            && irq_slot
                .compare_exchange(intid, SPI_SLOT_CLAIMING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            SPI_HANDLER_FN[idx].store(0, Ordering::Release);
            irq_slot.store(0, Ordering::Release);
        }
    }
}

/// Lock-free IRQ-context dispatcher for registered GICv3 SPI handlers.
#[inline]
pub fn dispatch_registered_spi(intid: u32) -> bool {
    if intid < 32 || intid >= 1020 {
        return false;
    }
    for (idx, irq_slot) in SPI_HANDLER_IRQ.iter().enumerate() {
        if irq_slot.load(Ordering::Acquire) == intid {
            let fn_addr = SPI_HANDLER_FN[idx].load(Ordering::Acquire);
            if fn_addr != 0 && irq_slot.load(Ordering::Acquire) == intid {
                // SAFETY: `register_spi_handler` only writes valid `fn(u32)` pointers before publishing `intid`.
                let handler: fn(u32) = unsafe { core::mem::transmute(fn_addr) };
                handler(intid);
                return true;
            }
        }
    }
    false
}

/// SP-71C: Activate Non-secure Group 1 GICv3 Distributor, CPU0 Redistributor (`GICR_WAKER`),
/// and CPU Interface (`ICC_PMR_EL1`, `ICC_BPR1_EL1`, `ICC_CTLR_EL1`, `ICC_IGRPEN1_EL1`)
/// while `DAIF.I` remains masked (`1`) and all PPI/SPI sources stay disabled.
#[cfg(not(test))]
pub fn activate_gicv3_ns_group1() -> Result<(), &'static str> {
    let (gicd_base, rd_base, max_intids, pre_gic, el2_enable_ok) = {
        let rep = GICV3_REPORT.lock_irqsave();
        if !rep.preflight.irq_masked {
            return Err("BLOCKED: DAIF.I UNMASKED AT SP-71C ENTRY");
        }
        if rep.verdict != GicIdentVerdict::Pass || !rep.gicd_mapped || !rep.gicr_mapped {
            return Err("BLOCKED: SP-71B IDENTIFICATION NOT PASSED");
        }
        if !rep.preflight.entry_sre_el2_enable_ok {
            return Err("BLOCKED: EL2 ICC_SRE_EL2.ENABLE=0");
        }
        let m_idx = match rep.matched_gicr_index {
            Some(i) if i < rep.gicr_count => i,
            _ => return Err("BLOCKED: NO BOOT CPU GICR MATCH"),
        };
        (
            rep.dtb_gic.gicd_base as usize,
            rep.gicr_frames[m_idx].phys_base as usize,
            rep.gicd_max_intids,
            rep.preflight.id_aa64pfr0_gic,
            rep.preflight.entry_sre_el2_enable_ok,
        )
    };

    if pre_gic == 0 {
        return Err("BLOCKED: PFR0.GIC=0");
    }
    if !el2_enable_ok {
        return Err("BLOCKED: EL2 ICC_SRE_EL2.ENABLE=0");
    }

    #[cfg(target_arch = "aarch64")]
    unsafe {
        // 1. Verify ICC_SRE_EL1.SRE == 1 safely (EL2 Enable was verified above)
        let mut sre: u64;
        core::arch::asm!("mrs {}, s3_0_c12_c12_5", out(reg) sre, options(nomem, nostack));
        if (sre & 1) == 0 {
            core::arch::asm!("msr s3_0_c12_c12_5, {}", "isb", in(reg) sre | 1u64, options(nomem, nostack));
            core::arch::asm!("mrs {}, s3_0_c12_c12_5", out(reg) sre, options(nomem, nostack));
            if (sre & 1) == 0 {
                return Err("BLOCKED: ICC_SRE_EL1.SRE STUCK 0");
            }
        }

        // 2. Wake boot CPU redistributor via GICR_WAKER (`ProcessorSleep=0` -> wait `ChildrenAsleep==0`)
        let waker_before = read_ro_u32(rd_base + GICR_WAKER_OFFSET);
        write_mmio_u32(rd_base + GICR_WAKER_OFFSET, waker_before & !GICR_WAKER_PROCESSOR_SLEEP);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        let mut wake_ok = false;
        for _ in 0..200_000 {
            if (read_ro_u32(rd_base + GICR_WAKER_OFFSET) & GICR_WAKER_CHILDREN_ASLEEP) == 0 {
                wake_ok = true;
                break;
            }
            crate::hal::platform::qcom_watchdog::pet();
            core::hint::spin_loop();
        }
        let waker_after = read_ro_u32(rd_base + GICR_WAKER_OFFSET);
        if !wake_ok {
            let mut rep = GICV3_REPORT.lock_irqsave();
            rep.gicr_waker_before = waker_before;
            rep.gicr_waker_after = waker_after;
            rep.gicr_wake_ok = false;
            rep.activation_note = "FAIL: GICR_WAKER CHILDRENASLEEP=1";
            return Err("FAIL: GICR_WAKER TIMEOUT");
        }

        // 3. Configure SGI_base (`RD_base + 0x1_0000`): disable & clear all SGIs/PPIs, Group 1 NS, default prio 0xA0
        let sgi_base = rd_base + GICR_SGI_BASE_DELTA;
        write_mmio_u32(sgi_base + GICR_ICENABLER0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_IGROUPR0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_IGRPMODR0_OFFSET, 0x0000_0000);
        for w in 0..8 {
            write_mmio_u32(sgi_base + GICR_IPRIORITYR_OFFSET + w * 4, 0xA0A0_A0A0);
        }
        core::arch::asm!("dsb sy", "isb", options(nostack));

        // 4. Configure GICD: disable/clear SPIs, Group 1 NS, default prio 0xA0, then ARE_NS + EnableGrp1/1A
        let num_regs = (max_intids as usize + 31) / 32;
        for r in 1..num_regs {
            write_mmio_u32(gicd_base + GICD_ICENABLER_OFFSET + r * 4, 0xFFFF_FFFF);
            write_mmio_u32(gicd_base + GICD_ICPENDR_OFFSET + r * 4, 0xFFFF_FFFF);
            write_mmio_u32(gicd_base + GICD_IGROUPR_OFFSET + r * 4, 0xFFFF_FFFF);
        }
        for r in 8..(max_intids as usize / 4) {
            write_mmio_u32(gicd_base + GICD_IPRIORITYR_OFFSET + r * 4, 0xA0A0_A0A0);
        }

        let ctlr_before = read_ro_u32(gicd_base + GICD_CTLR_OFFSET);
        let rwp0 = wait_gicd_rwp(gicd_base);
        let (need_are_step, ctlr_target) = compute_gicd_ctlr_ns_target(ctlr_before);
        let mut rwp_ok = rwp0;
        if need_are_step {
            write_mmio_u32(gicd_base + GICD_CTLR_OFFSET, ctlr_before & !(GICD_CTLR_ENABLE_G1 | GICD_CTLR_ENABLE_G1A));
            rwp_ok &= wait_gicd_rwp(gicd_base);
            write_mmio_u32(gicd_base + GICD_CTLR_OFFSET, (ctlr_before & !(GICD_CTLR_ENABLE_G1 | GICD_CTLR_ENABLE_G1A)) | GICD_CTLR_ARE_NS);
            rwp_ok &= wait_gicd_rwp(gicd_base);
        }
        write_mmio_u32(gicd_base + GICD_CTLR_OFFSET, ctlr_target);
        core::arch::asm!("dsb sy", "isb", options(nostack));
        rwp_ok &= wait_gicd_rwp(gicd_base);
        let ctlr_after = read_ro_u32(gicd_base + GICD_CTLR_OFFSET);

        // 5. Configure CPU Interface system registers (EOImode = 0, PMR = 0xFF, BPR1 = 0, IGRPEN1 = 1)
        let mut ctlr_el1: u64;
        core::arch::asm!("mrs {}, s3_0_c12_c12_4", out(reg) ctlr_el1, options(nomem, nostack));
        let new_ctlr_el1 = ctlr_el1 & !(1u64 << 1); // Clear EOImode (combined priority drop + deactivate)
        core::arch::asm!("msr s3_0_c12_c12_4, {}", "isb", in(reg) new_ctlr_el1, options(nomem, nostack));
        core::arch::asm!("msr s3_0_c4_c6_0, {}", "isb", in(reg) 0xFFu64, options(nomem, nostack));   // ICC_PMR_EL1
        core::arch::asm!("msr s3_0_c12_c12_3, {}", "isb", in(reg) 0x0u64, options(nomem, nostack));  // ICC_BPR1_EL1
        core::arch::asm!("msr s3_0_c12_c12_7, {}", "isb", in(reg) 0x1u64, options(nomem, nostack));  // ICC_IGRPEN1_EL1

        let (pmr_rb, bpr1_rb, ctlr_el1_rb, igrpen1_rb): (u64, u64, u64, u64);
        core::arch::asm!("mrs {}, s3_0_c4_c6_0", out(reg) pmr_rb, options(nomem, nostack));
        core::arch::asm!("mrs {}, s3_0_c12_c12_3", out(reg) bpr1_rb, options(nomem, nostack));
        core::arch::asm!("mrs {}, s3_0_c12_c12_4", out(reg) ctlr_el1_rb, options(nomem, nostack));
        core::arch::asm!("mrs {}, s3_0_c12_c12_7", out(reg) igrpen1_rb, options(nomem, nostack));

        ACTIVE_GICD_BASE.store(gicd_base, Ordering::Release);
        ACTIVE_GICR_SGI_BASE.store(sgi_base, Ordering::Release);
        ACTIVE_GICR_SGI_BASES[0].store(sgi_base, Ordering::Release);
        ACTIVE_GICD_MAX_INTIDS.store(max_intids, Ordering::Release);

        let mut rep = GICV3_REPORT.lock_irqsave();
        rep.preflight.icc_sre_el1_post = sre;
        rep.activated = (igrpen1_rb & 1) != 0 && (ctlr_after & GICD_CTLR_ARE_NS) != 0;
        rep.gicd_ctlr_before = ctlr_before;
        rep.gicd_ctlr_after = ctlr_after;
        rep.gicd_rwp_ok = rwp_ok;
        rep.gicr_waker_before = waker_before;
        rep.gicr_waker_after = waker_after;
        rep.gicr_wake_ok = wake_ok;
        rep.icc_pmr_el1 = pmr_rb;
        rep.icc_bpr1_el1 = bpr1_rb;
        rep.icc_ctlr_el1 = ctlr_el1_rb;
        rep.icc_igrpen1_el1 = igrpen1_rb;
        rep.activation_note = if rep.activated {
            "GICD+GICR_WAKER+ICC_EL1 ACTIVE (IRQ MASKED)"
        } else {
            "WARN: CHECK GICD_CTLR/IGRPEN1 BITS"
        };
    }

    Ok(())
}

/// SP-71D Step 1: Empirically identify which PPI bit in `GICR_ISPENDR0` (`16..=31`) asserts when
/// ARM NS EL1 Physical Timer (`CNTP_CTL_EL0`) expires while `DAIF.I` stays masked and PPIs are disabled.
#[cfg(not(test))]
pub fn probe_timer_ppi_via_ispendr0(dt_ns_phys_ppi: Option<u32>) -> Option<u32> {
    let sgi_base = ACTIVE_GICR_SGI_BASE.load(Ordering::Acquire);
    if sgi_base == 0 {
        return None;
    }

    #[cfg(target_arch = "aarch64")]
    unsafe {
        // Ensure both timers are disabled, disable & clear all PPIs before baseline snapshot
        core::arch::asm!("msr cntv_ctl_el0, xzr", "msr cntp_ctl_el0, xzr", "isb", options(nomem, nostack));
        write_mmio_u32(sgi_base + GICR_ICENABLER0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, 0xFFFF_FFFF);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        let ispendr0_before = read_ro_u32(sgi_base + GICR_ISPENDR0_OFFSET);

        let freq = crate::drivers::timer::read_frequency();
        let shot = if freq >= 1000 { freq / 500 } else { 4096 }; // ~2 ms test shot

        core::arch::asm!("msr cntp_tval_el0, {}", "isb", in(reg) shot, options(nomem, nostack));
        core::arch::asm!("msr cntp_ctl_el0, {}", "isb", in(reg) 1u64, options(nomem, nostack));

        let mut istatus = false;
        for _ in 0..2_000_000 {
            let ctl: u64;
            core::arch::asm!("mrs {}, cntp_ctl_el0", out(reg) ctl, options(nomem, nostack));
            if (ctl & (1 << 2)) != 0 {
                istatus = true;
                break;
            }
            crate::hal::platform::qcom_watchdog::pet();
            core::hint::spin_loop();
        }

        core::arch::asm!("dsb sy", "isb", options(nostack));
        let ispendr0_after = read_ro_u32(sgi_base + GICR_ISPENDR0_OFFSET);
        let icfgr1 = read_ro_u32(sgi_base + GICR_ICFGR1_OFFSET);

        // Immediately silence timer before clearing pending status
        core::arch::asm!("msr cntp_ctl_el0, xzr", "isb", options(nomem, nostack));
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, 0xFFFF_FFFF);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        let (selected, delta, count, resolved_note) =
            resolve_timer_ppi_from_ispendr0(ispendr0_before, ispendr0_after, dt_ns_phys_ppi);

        if let Some(id) = selected {
            ACTIVE_TIMER_IRQ.store(id, Ordering::Release);
        }

        let mut rep = GICV3_REPORT.lock_irqsave();
        rep.timer_ppi_probed = true;
        rep.timer_ispendr0_before = ispendr0_before;
        rep.timer_ispendr0 = ispendr0_after;
        rep.timer_ispendr0_delta = delta;
        rep.timer_icfgr1 = icfgr1;
        rep.timer_dt_hint = dt_ns_phys_ppi;
        rep.timer_irq_resolved = selected;
        rep.timer_ppi_count = count;
        rep.timer_probe_note = if !istatus {
            "FAIL: CNTP ISTATUS TIMEOUT"
        } else {
            resolved_note
        };

        selected
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = dt_ns_phys_ppi;
        None
    }
}

/// SP-71D Step 2: Enable verified Generic Timer PPI, arm 100 Hz timer, unmask `DAIF.I`,
/// and verify live IRQ ticks arrive cleanly via `handle_irq_dispatch`.
#[cfg(not(test))]
pub fn arm_verified_timer_and_unmask(timer_ppi: u32) -> bool {
    let sgi_base = ACTIVE_GICR_SGI_BASE.load(Ordering::Acquire);
    if sgi_base == 0 || !(16..32).contains(&timer_ppi) {
        return false;
    }

    #[cfg(target_arch = "aarch64")]
    unsafe {
        // Set level-sensitive (0b00) in GICR_ICFGR1 if writable, priority 0x80, clear pending, enable single PPI
        let ppi_idx = (timer_ppi - 16) as usize;
        let shift = ppi_idx * 2;
        let icfgr1 = read_ro_u32(sgi_base + GICR_ICFGR1_OFFSET);
        write_mmio_u32(sgi_base + GICR_ICFGR1_OFFSET, icfgr1 & !(0b11 << shift));

        for sgi_id in 0..4usize {
            set_priority_byte_aligned32(sgi_base + GICR_IPRIORITYR_OFFSET, sgi_id, 0x80);
        }
        set_priority_byte_aligned32(sgi_base + GICR_IPRIORITYR_OFFSET, timer_ppi as usize, 0x80);
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, (1u32 << timer_ppi) | 0x0F);
        write_mmio_u32(sgi_base + GICR_ISENABLER0_OFFSET, (1u32 << timer_ppi) | 0x0F);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        ACTIVE_TIMER_IRQ.store(timer_ppi, Ordering::Release);
        IRQ_DISPATCH_READY.store(true, Ordering::Release);

        let ticks_before = crate::interrupts::get_ticks();
        crate::drivers::timer::init_timer(crate::drivers::timer::DEFAULT_TICK_HZ);
        crate::interrupts::enable_interrupts();

        // Wait bounded window (~120 ms max) for >= 2 hardware IRQ ticks
        let freq = crate::drivers::timer::read_frequency();
        let t_start: u64;
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) t_start, options(nomem, nostack));
        let deadline = if freq >= 1000 { (freq / 1000) * 120 } else { 0 };

        let mut verified = false;
        for _ in 0..3_000_000 {
            crate::hal::platform::qcom_watchdog::pet();
            if crate::interrupts::get_ticks() >= ticks_before.saturating_add(2) {
                verified = true;
                break;
            }
            if deadline > 0 {
                let t_now: u64;
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) t_now, options(nomem, nostack));
                if t_now.wrapping_sub(t_start) >= deadline {
                    break;
                }
            }
            core::hint::spin_loop();
        }

        let live_daif: u64;
        core::arch::asm!("mrs {}, daif", out(reg) live_daif, options(nomem, nostack));
        LAST_LIVE_DAIF.store(live_daif, Ordering::Relaxed);

        let mut rep = GICV3_REPORT.lock_irqsave();
        rep.preflight.daif = live_daif;
        rep.preflight.irq_masked = (live_daif & (1 << 7)) != 0;
        rep.irq_live_verified = verified;
        if verified {
            rep.timer_probe_note = "LIVE 100HZ IRQ TICKS VERIFIED (GICV3)";
        } else {
            rep.timer_probe_note = "WARN: NO IRQ TICKS IN 120MS";
        }
        verified
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        false
    }
}

/// Encodes an `ICC_SGI1R_EL1` (`S3_0_C12_C11_5`) targeted SGI operand (`IRM = 0`).
#[inline]
pub const fn encode_icc_sgi1r(target_mpidr: u64, sgi_id: u32) -> u64 {
    let aff3 = (target_mpidr >> 32) & 0xFF;
    let aff2 = (target_mpidr >> 16) & 0xFF;
    let aff1 = (target_mpidr >> 8) & 0xFF;
    let aff0 = target_mpidr & 0xFF;
    let rs = (aff0 >> 4) & 0x0F;
    let tlist = 1u64 << (aff0 & 0x0F);
    let intid = (sgi_id as u64) & 0x0F;
    (aff3 << 48) | (rs << 44) | (aff2 << 32) | (intid << 24) | (aff1 << 16) | tlist
}

/// Dispatches a Group 1 Non-Secure hardware SGI (`0..=15`) to `target_mpidr` via `ICC_SGI1R_EL1`.
#[cfg(not(test))]
#[inline]
pub fn send_sgi_to_mpidr(target_mpidr: u64, sgi_id: u32) {
    if sgi_id >= 16 {
        return;
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let val = encode_icc_sgi1r(target_mpidr, sgi_id);
        core::arch::asm!(
            "dsb ishst",
            "msr s3_0_c12_c11_5, {}",
            "isb",
            in(reg) val,
            options(nomem, nostack)
        );
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = target_mpidr;
}

/// Initializes a secondary CPU's GICv3 Redistributor (`GICR_WAKER` + `SGI_base`)
/// and CPU Interface system registers (`ICC_SRE_EL1`, `ICC_PMR_EL1`, `ICC_BPR1_EL1`, `ICC_IGRPEN1_EL1`).
#[cfg(not(test))]
pub fn init_secondary_gicv3_cpu(cpu_id: usize, mpidr_el1: u64, timer_ppi: u32) -> Result<(), &'static str> {
    let aff = decode_mpidr_affinity(mpidr_el1);
    let rd_base = {
        let rep = GICV3_REPORT.lock_irqsave();
        let mut found = 0usize;
        for i in 0..rep.gicr_count.min(MAX_GICR_FRAMES) {
            if rep.gicr_frames[i].affinity_value == aff {
                found = rep.gicr_frames[i].phys_base as usize;
                break;
            }
        }
        found
    };
    if rd_base == 0 {
        return Err("BLOCKED: NO MATCHING GICR FRAME FOR SECONDARY MPIDR");
    }

    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut sre: u64;
        core::arch::asm!("mrs {}, s3_0_c12_c12_5", out(reg) sre, options(nomem, nostack));
        if (sre & 1) == 0 {
            core::arch::asm!("msr s3_0_c12_c12_5, {}", "isb", in(reg) sre | 1u64, options(nomem, nostack));
            core::arch::asm!("mrs {}, s3_0_c12_c12_5", out(reg) sre, options(nomem, nostack));
            if (sre & 1) == 0 {
                return Err("BLOCKED: SECONDARY ICC_SRE_EL1.SRE STUCK 0");
            }
        }

        // Wake this core's GICR redistributor (`ProcessorSleep=0` -> wait `ChildrenAsleep==0`)
        let waker_before = read_ro_u32(rd_base + GICR_WAKER_OFFSET);
        write_mmio_u32(rd_base + GICR_WAKER_OFFSET, waker_before & !GICR_WAKER_PROCESSOR_SLEEP);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        let mut wake_ok = false;
        for _ in 0..200_000 {
            if (read_ro_u32(rd_base + GICR_WAKER_OFFSET) & GICR_WAKER_CHILDREN_ASLEEP) == 0 {
                wake_ok = true;
                break;
            }
            core::hint::spin_loop();
        }
        if !wake_ok {
            return Err("FAIL: SECONDARY GICR_WAKER TIMEOUT");
        }

        // Configure SGI_base for this core
        let sgi_base = rd_base + GICR_SGI_BASE_DELTA;
        write_mmio_u32(sgi_base + GICR_ICENABLER0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_IGROUPR0_OFFSET, 0xFFFF_FFFF);
        write_mmio_u32(sgi_base + GICR_IGRPMODR0_OFFSET, 0x0000_0000);
        for w in 0..8 {
            write_mmio_u32(sgi_base + GICR_IPRIORITYR_OFFSET + w * 4, 0xA0A0_A0A0);
        }
        for sgi_id in 0..4usize {
            set_priority_byte_aligned32(sgi_base + GICR_IPRIORITYR_OFFSET, sgi_id, 0x80);
        }
        let mut enable_mask = 0x0Fu32;
        if (16..32).contains(&timer_ppi) {
            let ppi_idx = (timer_ppi - 16) as usize;
            let shift = ppi_idx * 2;
            let icfgr1 = read_ro_u32(sgi_base + GICR_ICFGR1_OFFSET);
            write_mmio_u32(sgi_base + GICR_ICFGR1_OFFSET, icfgr1 & !(0b11 << shift));
            set_priority_byte_aligned32(sgi_base + GICR_IPRIORITYR_OFFSET, timer_ppi as usize, 0x80);
            enable_mask |= 1u32 << timer_ppi;
        }
        write_mmio_u32(sgi_base + GICR_ICPENDR0_OFFSET, enable_mask);
        write_mmio_u32(sgi_base + GICR_ISENABLER0_OFFSET, enable_mask);
        core::arch::asm!("dsb sy", "isb", options(nostack));

        if cpu_id < ACTIVE_GICR_SGI_BASES.len() {
            ACTIVE_GICR_SGI_BASES[cpu_id].store(sgi_base, Ordering::Release);
        }

        // Enable CPU interface (EOImode = 0, PMR = 0xFF, BPR1 = 0, IGRPEN1 = 1)
        let mut ctlr_el1: u64;
        core::arch::asm!("mrs {}, s3_0_c12_c12_4", out(reg) ctlr_el1, options(nomem, nostack));
        core::arch::asm!("msr s3_0_c12_c12_4, {}", "isb", in(reg) ctlr_el1 & !(1u64 << 1), options(nomem, nostack));
        core::arch::asm!("msr s3_0_c4_c6_0, {}", "isb", in(reg) 0xFFu64, options(nomem, nostack));
        core::arch::asm!("msr s3_0_c12_c12_3, {}", "isb", in(reg) 0x0u64, options(nomem, nostack));
        core::arch::asm!("msr s3_0_c12_c12_7, {}", "isb", in(reg) 0x1u64, options(nomem, nostack));
        Ok(())
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (cpu_id, timer_ppi);
        Ok(())
    }
}

/// Execute strictly READ-ONLY hardware GICv3 identification in higher-half `TTBR1_EL1` mode.
/// Must only be called while `DAIF.I` is masked and after `map_gicv3_from_dtb()` ran pre-MMU.
#[cfg(not(test))]
pub fn run_readonly_identification() {
    let pre = probe_cpu_preflight();
    let mut rep = GICV3_REPORT.lock_irqsave();
    rep.preflight = pre;

    if !pre.irq_masked {
        rep.verdict = GicIdentVerdict::Blocked;
        return;
    }

    if !rep.dtb_gic.found || !rep.gicd_mapped || !rep.gicr_mapped {
        rep.verdict = if !rep.dtb_gic.found {
            GicIdentVerdict::Blocked
        } else {
            GicIdentVerdict::Fail
        };
        return;
    }

    #[cfg(target_arch = "aarch64")]
    unsafe {
        let gicd_base = rep.dtb_gic.gicd_base as usize;
        let typer = read_ro_u32(gicd_base + GICD_TYPER_OFFSET);
        let iidr = read_ro_u32(gicd_base + GICD_IIDR_OFFSET);
        let pidr2 = read_ro_u32(gicd_base + GICD_PIDR2_OFFSET);
        let arch_rev = ((pidr2 >> 4) & 0xF) as u8;
        let (max_intids, _cpus, sec_extn, a3v) = decode_gicd_typer(typer);

        rep.hw_probed = true;
        rep.gicd_typer = typer;
        rep.gicd_iidr = iidr;
        rep.gicd_pidr2 = pidr2;
        rep.gicd_arch_rev = arch_rev;
        rep.gicd_max_intids = max_intids;
        rep.gicd_security_extn = sec_extn;
        rep.gicd_a3v = a3v;

        let dtb_gic = rep.dtb_gic;
        let (frames, gicr_count, last_seen, eff_stride, matched) =
            collect_gicr_frames_with_reader(&dtb_gic, pre.mpidr_affinity, |rd_phys| {
                let p = rd_phys as usize;
                let lo = read_ro_u32(p + GICR_TYPER_LO_OFFSET) as u64;
                let hi = read_ro_u32(p + GICR_TYPER_HI_OFFSET) as u64;
                let r_pidr2 = read_ro_u32(p + GICR_PIDR2_OFFSET);
                ((hi << 32) | lo, r_pidr2)
            });

        rep.gicr_frames = frames;
        rep.gicr_count = gicr_count;
        rep.gicr_last_seen = last_seen;
        rep.effective_stride = eff_stride;
        rep.matched_gicr_index = matched;

        if rep.gicd_arch_rev == 3 && rep.gicr_count > 0 && rep.matched_gicr_index.is_some() {
            rep.verdict = GicIdentVerdict::Pass;
        } else if rep.gicd_arch_rev == 3 && rep.gicr_count > 0 {
            rep.verdict = GicIdentVerdict::PartialPass;
        } else {
            rep.verdict = GicIdentVerdict::Fail;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mpidr_and_typer_decoders() {
        // SM7150 cluster-encoded MPIDR_EL1: Aff1 changes across cores (0x000, 0x100, ..., 0x700)
        assert_eq!(decode_mpidr_affinity(0x0000_0000_8100_0000), 0x0000_0000);
        assert_eq!(decode_mpidr_affinity(0x0000_0000_8100_0300), 0x0000_0300);
        assert_eq!(decode_mpidr_affinity(0x0000_0001_8002_0401), 0x0102_0401);

        // GICR_TYPER: Affinity=[63:32], ProcNum=[23:8], Last=[4], VLPIS=[1]
        let typer = (0x0000_0500u64 << 32) | (5u64 << 8) | (1u64 << 4) | (1u64 << 1);
        assert_eq!(decode_gicr_typer(typer), (0x0000_0500, 5, true, true));

        // GICD_TYPER: ITLinesNumber=15 -> (15+1)*32=512 INTIDs, SecurityExtn=1, A3V=1
        let d_typer = 15 | (1 << 10) | (1 << 24);
        assert_eq!(decode_gicd_typer(d_typer), (512, 1, true, true));

        // Max cap at 1020 INTIDs when ITLinesNumber=31
        assert_eq!(decode_gicd_typer(31), (1020, 1, false, false));
    }

    #[test]
    fn test_collect_gicr_frames_stops_on_last_and_matches_affinity() {
        let mut dtb_gic = DtbGicInfo::empty();
        dtb_gic.found = true;
        dtb_gic.gicd_base = 0x17a0_0000;
        dtb_gic.gicd_size = 0x1_0000;
        dtb_gic.gicr_region_count = 1;
        dtb_gic.gicr_regions[0] = test_region(0x17a6_0000, 0x10_0000);
        dtb_gic.redistributor_stride = 0x2_0000;

        let boot_aff = decode_mpidr_affinity(0x8100_0300);
        // Simulate only 6 redistributors present inside a 1 MB region (`Last=1` on #5)
        let (frames, count, last_seen, eff_stride, matched) =
            collect_gicr_frames_with_reader(&dtb_gic, boot_aff, |rd_phys| {
                let idx = ((rd_phys - 0x17a6_0000) / 0x2_0000) as u64;
                let aff = idx << 8;
                let last_bit = if idx == 5 { 1u64 << 4 } else { 0 };
                let typer = (aff << 32) | (idx << 8) | last_bit;
                (typer, 0x3b) // ArchRev = 3
            });

        assert_eq!(count, 6);
        assert!(last_seen);
        assert_eq!(eff_stride, 0x2_0000);
        assert_eq!(matched, Some(3));
        assert_eq!(frames[3].phys_base, 0x17ac_0000);
        assert!(frames[3].matches_boot_cpu);
        assert!(frames[5].last);
    }

    #[test]
    fn test_collect_gicr_frames_vlpi_stride_and_multi_region() {
        let mut dtb_gic = DtbGicInfo::empty();
        dtb_gic.found = true;
        dtb_gic.gicr_region_count = 2;
        dtb_gic.gicr_regions[0] = test_region(0x17a6_0000, 0x8_0000); // 2x 256KB VLPIS frames
        dtb_gic.gicr_regions[1] = test_region(0x17c0_0000, 0x4_0000); // 1x frame with Last=1
        dtb_gic.redistributor_stride = 0; // force dynamic VLPIS detection

        let boot_aff = 0x0000_0200;
        let (frames, count, last_seen, eff_stride, matched) =
            collect_gicr_frames_with_reader(&dtb_gic, boot_aff, |rd_phys| match rd_phys {
                0x17a6_0000 => ((0x0000_0000u64 << 32) | (1 << 1), 0x30),
                0x17aa_0000 => ((0x0000_0100u64 << 32) | (1 << 8) | (1 << 1), 0x30),
                0x17c0_0000 => ((0x0000_0200u64 << 32) | (2 << 8) | (1 << 4) | (1 << 1), 0x30),
                other => panic!("unexpected redistributor probe address {:#x}", other),
            });

        assert_eq!(count, 3);
        assert!(last_seen);
        assert_eq!(eff_stride, 0x4_0000);
        assert_eq!(matched, Some(2));
        assert_eq!(frames[1].phys_base, 0x17aa_0000);
        assert_eq!(frames[2].phys_base, 0x17c0_0000);
    }

    #[test]
    fn test_activation_and_ppi_ispendr0_helpers() {
        // Need 2-step ARE_NS transition when ARE_NS (bit 4) starts 0
        assert_eq!(
            compute_gicd_ctlr_ns_target(0x0000_0000),
            (true, GICD_CTLR_ARE_NS | GICD_CTLR_ENABLE_G1A | GICD_CTLR_ENABLE_G1)
        );
        // Preserve upper flags when ARE_NS already 1
        assert_eq!(
            compute_gicd_ctlr_ns_target(0x8000_0010),
            (false, 0x8000_0000 | GICD_CTLR_ARE_NS | GICD_CTLR_ENABLE_G1A | GICD_CTLR_ENABLE_G1)
        );

        // Unique PPI bit 30 (SBSA)
        assert_eq!(extract_active_ppi_intids(1 << 30), (1, Some(30)));
        // Unique PPI bit 18 (DTB PPI #2)
        assert_eq!(extract_active_ppi_intids(1 << 18), (1, Some(18)));
        // SGIs in low 16 bits ignored for PPI scan
        assert_eq!(extract_active_ppi_intids(0x0000_FFFF), (0, None));
        // Ambiguous multiple PPIs rejected as non-unique
        assert_eq!(extract_active_ppi_intids((1 << 18) | (1 << 30)), (2, None));

        // SM7150 Moto G60 scenario: bit 28 pre-pending before CNTP shot, bit 18 asserts cleanly in delta
        assert_eq!(
            resolve_timer_ppi_from_ispendr0(1 << 28, (1 << 28) | (1 << 18), Some(18)),
            (Some(18), 1 << 18, 1, "DELTA PPI CONFIRMED BY SILICON")
        );
        // Even if bit 18 was already sticky-pending in before, DT hint + ISPENDR0 resolves 18 cleanly
        assert_eq!(
            resolve_timer_ppi_from_ispendr0((1 << 28) | (1 << 18), (1 << 28) | (1 << 18), Some(18)),
            (Some(18), 0, 2, "DTB+SILICON PPI CONFIRMED IN ISPENDR0")
        );
        // Without DT match on ambiguous static pending bits, refuse to guess blindly
        assert_eq!(
            resolve_timer_ppi_from_ispendr0((1 << 28) | (1 << 18), (1 << 28) | (1 << 18), None).0,
            None
        );
    }

    #[cfg(test)]
    fn test_region(base: u64, size: u64) -> test_stubs::DtbGicRegion {
        test_stubs::DtbGicRegion { base, size }
    }

    static TEST_SPI_DISPATCHED: AtomicU32 = AtomicU32::new(0);

    fn dummy_spi_handler(irq: u32) {
        TEST_SPI_DISPATCHED.store(irq, Ordering::SeqCst);
    }

    #[test]
    fn spi_registry_routes_and_unregisters_lockfree() {
        assert_eq!(mpidr_to_irouter(0x0000_0001_8002_0401), 0x0000_0001_0002_0401);
        assert_eq!(spi_to_intid(133), 165);
        assert_eq!(register_spi_handler(18, true, dummy_spi_handler), Err("INVALID_SPI_INTID"));

        TEST_SPI_DISPATCHED.store(0, Ordering::SeqCst);
        register_spi_handler(165, true, dummy_spi_handler).expect("register usb dwc3 spi");
        assert!(dispatch_registered_spi(165));
        assert_eq!(TEST_SPI_DISPATCHED.load(Ordering::SeqCst), 165);
        assert!(!dispatch_registered_spi(166));

        unregister_spi_handler(165);
        assert!(!dispatch_registered_spi(165));
    }

    #[test]
    fn m1d_icc_sre_classification_guards_el2_traps() {
        assert_eq!(
            classify_icc_sre_access(1, 0, false, 0, 0, false, 0),
            "NO GIC SYSREG (PFR0.GIC=0)"
        );
        assert_eq!(
            classify_icc_sre_access(2, 1, true, 0x0, 0x0, false, 0),
            "SKIP EL1 ICC_SRE (EL2 ENABLE=0)"
        );
        assert_eq!(
            classify_icc_sre_access(2, 1, false, 0x0, 0x9, false, 0),
            "SKIP EL1 ICC_SRE (EL2 ENABLE=0)"
        );
        assert_eq!(
            classify_icc_sre_access(2, 1, true, 0x0, 0x9, true, 0x1),
            "EL2 SRE|ENABLE -> ICC_SRE_EL1.SRE=1"
        );
        assert_eq!(
            classify_icc_sre_access(1, 1, false, 0x0, 0x0, true, 0x7),
            "ICC_SRE_EL1.SRE=1"
        );
        assert_eq!(
            classify_icc_sre_access(1, 1, false, 0x0, 0x0, true, 0x0),
            "ICC_SRE_EL1.SRE=0"
        );
    }
}

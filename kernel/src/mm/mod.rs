//! Memory Management Subsystem for IndK
//! Includes DTB discovery, 16KB page frame allocator, address space layout, and kernel heap.

pub mod address_space;
pub mod asid;
pub mod dtb;
pub mod frame;
pub mod heap;
pub mod layout;
pub mod mmu_tests;
pub mod oom;
pub mod page_table;
pub mod pressure;
pub mod shm;
pub mod slab;
pub mod tlb;

pub use address_space::*;
pub use asid::{AsidAllocator, ASID_ALLOCATOR};
pub use dtb::{
    DtbBusNode, DtbError, DtbGicInfo, DtbGicRegion, DtbInventory, DtbMmioDevice, DtbParser,
    DtbRamBank, DtbReservedRegion, DtbTimerInfo, DtbTouchCandidate, MmioCategory,
    PhysicalMemoryRegion, RamDiscoveryStatus, MAX_DTB_BUS_NODES, MAX_DTB_CPUS,
    MAX_DTB_TOUCH_CANDIDATES, MAX_GICR_REGIONS, MAX_MMIO_DEVICES, MAX_RAM_BANKS,
    MAX_RESERVED_REGIONS, MAX_TIMER_INT_WORDS,
};
pub use frame::{
    FrameOwner, FrameOwnershipStats, MemoryError, PageFrameAllocator, PhysFrame, ZoneFlags,
    ZoneStats, MAX_ZONES, PAGE_SIZE, SUBFRAMES_PER_FRAME, SUBPAGE_SIZE_4K,
};
pub use heap::{
    HeapError, LockedHeap, DEFAULT_HEAP_CEILING_BYTES, DEFAULT_HEAP_SIZE, MAX_HEAP_REGIONS,
};
pub use layout::{
    build_conservative_fallback_plan, try_build_dtb_memory_plan, KernelMemoryPlan,
    MemoryAccounting, MemoryPlanError, MemoryPlanSource, MemoryZonePlan, PhysicalRange64,
    FALLBACK_HIGH_DRAM_BASE, FALLBACK_HIGH_DRAM_SIZE, FALLBACK_LOW_DRAM_BASE,
    FALLBACK_LOW_DRAM_SIZE, HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE,
    MAX_BOOTSTRAP_DRAM_WINDOW_BYTES, MAX_MANAGED_DRAM_WINDOW_BYTES, MAX_MEMORY_ZONES,
};
pub use oom::{OomCandidate, OomImmunityReason, OomKiller};
pub use page_table::{
    CowResolution, MmioMapError, PageTable, PageTable16K, PageTable4K, PageTableEntry,
    PageTableFlags, PageTableManager, PageTableManager16K, PageTableManager4K,
    map_cross_granule_shared, teardown_cross_granule_shared, enable_dual_granule_mmu, enable_mmu,
    PAGE_SIZE_16K, PAGE_SIZE_4K, BLOCK_SIZE_32M, PTE_PXN, PTE_UXN,
};
pub use pressure::{MemoryPressureLevel, MemoryPressureManager, ReclamationType};
pub use shm::{ShmId, ShmMapping, ShmObject, ShmRegistry, MAX_SHM_SIZE_BYTES, SHM_REGISTRY};
pub use slab::{SubPageAllocator, SLAB_ALLOCATOR, AisMemoryHint, ais_mem_hint, AllocContext};

use crate::sync::{LockRank, Spinlock};

extern "C" {
    static __text_start: u8;
    static __kernel_image_end: u8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtbStatus {
    NotPresent,
    Valid,
    Invalid(DtbError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryDiscoverySource {
    DtbValidated,
    FallbackNoDtb,
    FallbackPlaceholderMemoryNode,
    FallbackDtbError(DtbError),
    FallbackContradictoryDtb(MemoryPlanError),
}

#[derive(Debug, Clone, Copy)]
pub struct HardwareDiscoveryReport {
    pub dtb_addr: usize,
    pub dtb_size: usize,
    pub dtb_status: DtbStatus,
    pub memory_source: MemoryDiscoverySource,
    pub dtb: DtbInventory,
    pub kernel_reserved_start: usize,
    pub kernel_reserved_end: usize,
    pub allocator_window_base: usize,
    pub allocator_window_size: usize,
    pub direct_map_dram_base: usize,
    pub direct_map_dram_end: usize,
    pub direct_map_covers_allocator: bool,
    pub memory_plan: KernelMemoryPlan,
    pub heap_base: usize,
    pub heap_size: usize,
    pub unreserved_safe_ceiling: usize,
    pub allocator_reserved_overlaps: usize,
}

impl HardwareDiscoveryReport {
    pub const fn empty() -> Self {
        Self {
            dtb_addr: 0,
            dtb_size: 0,
            dtb_status: DtbStatus::NotPresent,
            memory_source: MemoryDiscoverySource::FallbackNoDtb,
            dtb: DtbInventory::empty(),
            kernel_reserved_start: 0,
            kernel_reserved_end: 0,
            allocator_window_base: 0,
            allocator_window_size: 0,
            direct_map_dram_base: 0,
            direct_map_dram_end: 0,
            direct_map_covers_allocator: false,
            memory_plan: KernelMemoryPlan::empty(),
            heap_base: 0,
            heap_size: 0,
            unreserved_safe_ceiling: 0,
            allocator_reserved_overlaps: 0,
        }
    }
}

pub static FRAME_ALLOCATOR: Spinlock<PageFrameAllocator> =
    Spinlock::new_ranked(PageFrameAllocator::new(), LockRank::FrameAllocator, true);
pub static HARDWARE_INVENTORY: Spinlock<HardwareDiscoveryReport> = Spinlock::new_ranked(
    HardwareDiscoveryReport::empty(),
    LockRank::HardwareInventory,
    false,
);
pub static PRESSURE_MANAGER: Spinlock<MemoryPressureManager> = Spinlock::new(MemoryPressureManager::new());
pub static OOM_KILLER: Spinlock<OomKiller> = Spinlock::new(OomKiller::new());

#[global_allocator]
pub static HEAP: LockedHeap = LockedHeap::empty();

/// Applies a validated multi-bank `KernelMemoryPlan` to `PageFrameAllocator`,
/// carving bootstrap metadata from a guaranteed exclusion-free region in Zone 0
/// before releasing any allocatable frames across all validated zones (`M3`).
pub fn apply_plan_to_allocator(allocator: &mut PageFrameAllocator, plan: &KernelMemoryPlan) {
    let mut zone_specs = [(0usize, 0usize, false); MAX_MEMORY_ZONES];
    let mut z_cnt = 0usize;
    if plan.zone_count > 0 {
        while z_cnt < plan.zone_count && z_cnt < MAX_MEMORY_ZONES {
            let z = plan.zones[z_cnt];
            zone_specs[z_cnt] = (z.base, z.size, z.contains_kernel);
            z_cnt += 1;
        }
    } else if plan.allocator_window.size > 0 {
        zone_specs[0] = (plan.allocator_window.base, plan.allocator_window.size, true);
        z_cnt = 1;
    }

    let mut exclusions = [(0usize, 0usize); MAX_RESERVED_REGIONS + 6];
    let mut ex_cnt = 0usize;
    let mut push_ex = |base: usize, size: usize| {
        if size > 0 && ex_cnt < exclusions.len() {
            exclusions[ex_cnt] = (base, size);
            ex_cnt += 1;
        }
    };

    // Reserve region below kernel image inside primary window
    if plan.allocator_window.base < plan.kernel_start {
        push_ex(plan.allocator_window.base, plan.kernel_start - plan.allocator_window.base);
    }
    // Reserve kernel text, vectors, rodata, data, bss, stack
    if plan.kernel_end > plan.kernel_start {
        push_ex(plan.kernel_start, plan.kernel_end - plan.kernel_start);
    }
    // Reserve active bootloader DTB if present
    if plan.dtb_end > plan.dtb_start {
        push_ex(plan.dtb_start, plan.dtb_end - plan.dtb_start);
    }
    // Reserve framebuffer scanout region if present
    if plan.fb_end > plan.fb_start {
        push_ex(plan.fb_start, plan.fb_end - plan.fb_start);
    }
    // Exclude ALL DTB `/memreserve/` and `/reserved-memory/` regions (including `no-map` and pools)
    let mut r_idx = 0;
    while r_idx < plan.all_reserved_count {
        let r = plan.all_reserved_ranges[r_idx];
        if r.size > 0 && r.base <= usize::MAX as u64 {
            let r_size = core::cmp::min(r.size, usize::MAX as u64) as usize;
            push_ex(r.base as usize, r_size);
        }
        r_idx += 1;
    }

    let bootstrap_cap = plan.bootstrap_dram_end().saturating_sub(plan.direct_map_dram_base);
    allocator.init_zones(&zone_specs[..z_cnt], &exclusions[..ex_cnt], bootstrap_cap);
}

/// Initialize memory management and record the read-only DTB hardware inventory & unified plan.
pub fn init_memory(dtb_ptr: usize) -> Result<PhysicalMemoryRegion, DtbError> {
    let mut kernel_start = core::ptr::addr_of!(__text_start) as usize;
    let mut kernel_end = core::ptr::addr_of!(__kernel_image_end) as usize;
    if kernel_start >= PHYS_DIRECT_MAP {
        kernel_start = virt_to_phys(kernel_start);
    }
    if kernel_end >= PHYS_DIRECT_MAP {
        kernel_end = virt_to_phys(kernel_end);
    }
    let fb_span = if kernel_start >= FALLBACK_HIGH_DRAM_BASE {
        Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE))
    } else {
        None
    };

    init_memory_with_bounds(dtb_ptr, kernel_start, kernel_end, fb_span)
}

/// Bounds-explicit memory initialization helper used by kernel boot and verification tests.
pub fn init_memory_with_bounds(
    dtb_ptr: usize,
    kernel_start: usize,
    kernel_end: usize,
    fb_span: Option<(usize, usize)>,
) -> Result<PhysicalMemoryRegion, DtbError> {
    let mut report = HARDWARE_INVENTORY.lock();
    *report = HardwareDiscoveryReport::empty();
    report.dtb_addr = dtb_ptr;

    let mut plan = if dtb_ptr != 0 {
        match unsafe { DtbParser::from_raw(dtb_ptr) } {
            Ok(parser) => {
                report.dtb_size = parser.total_size();
                match parser.discover_inventory_into(&mut report.dtb) {
                    Ok(()) => {
                        report.dtb_status = DtbStatus::Valid;
                        if report.dtb.ram_bank_count > 0 {
                            match try_build_dtb_memory_plan(
                                &report.dtb,
                                kernel_start,
                                kernel_end,
                                dtb_ptr,
                                report.dtb_size,
                                fb_span,
                            ) {
                                Ok(p) => {
                                    report.memory_source = MemoryDiscoverySource::DtbValidated;
                                    p
                                }
                                Err(plan_err) => {
                                    report.memory_source =
                                        MemoryDiscoverySource::FallbackContradictoryDtb(plan_err);
                                    build_conservative_fallback_plan(
                                        MemoryPlanSource::FallbackContradictoryDtb,
                                        Some(&report.dtb),
                                        kernel_start,
                                        kernel_end,
                                        dtb_ptr,
                                        report.dtb_size,
                                        fb_span,
                                    )
                                }
                            }
                        } else {
                            report.memory_source =
                                MemoryDiscoverySource::FallbackPlaceholderMemoryNode;
                            build_conservative_fallback_plan(
                                MemoryPlanSource::FallbackPlaceholderMemoryNode,
                                Some(&report.dtb),
                                kernel_start,
                                kernel_end,
                                dtb_ptr,
                                report.dtb_size,
                                fb_span,
                            )
                        }
                    }
                    Err(e) => {
                        report.dtb_status = DtbStatus::Invalid(e);
                        report.memory_source = MemoryDiscoverySource::FallbackDtbError(e);
                        build_conservative_fallback_plan(
                            MemoryPlanSource::FallbackDtbError(e),
                            None,
                            kernel_start,
                            kernel_end,
                            dtb_ptr,
                            report.dtb_size,
                            fb_span,
                        )
                    }
                }
            }
            Err(e) => {
                report.dtb_status = DtbStatus::Invalid(e);
                report.memory_source = MemoryDiscoverySource::FallbackDtbError(e);
                build_conservative_fallback_plan(
                    MemoryPlanSource::FallbackDtbError(e),
                    None,
                    kernel_start,
                    kernel_end,
                    dtb_ptr,
                    0,
                    fb_span,
                )
            }
        }
    } else {
        report.dtb_status = DtbStatus::NotPresent;
        report.memory_source = MemoryDiscoverySource::FallbackNoDtb;
        build_conservative_fallback_plan(
            MemoryPlanSource::FallbackNoDtb,
            None,
            kernel_start,
            kernel_end,
            0,
            0,
            fb_span,
        )
    };
    drop(report);

    let (meta_bytes, usable_free_bytes) = {
        let mut allocator = FRAME_ALLOCATOR.lock_irqsave();
        apply_plan_to_allocator(&mut allocator, &plan);
        (
            allocator.bootstrap_meta_bytes() as u64,
            (allocator.free_frames().saturating_mul(PAGE_SIZE)) as u64,
        )
    };
    plan.accounting.bootstrap_meta_bytes = meta_bytes;
    plan.accounting.allocatable_bytes = usable_free_bytes;
    plan.accounting.free_bytes = usable_free_bytes;

    let mut report = HARDWARE_INVENTORY.lock();
    let win_start = plan.allocator_window.base as u64;
    let win_end = plan.allocator_window_end() as u64;
    report.kernel_reserved_start = plan.kernel_start;
    report.kernel_reserved_end = plan.kernel_end;
    report.allocator_window_base = plan.allocator_window.base;
    report.allocator_window_size = plan.allocator_window.size;
    report.direct_map_dram_base = plan.direct_map_dram_base;
    report.direct_map_dram_end = plan.direct_map_dram_end;
    report.direct_map_covers_allocator = plan.direct_map_covers_allocator();
    report.memory_plan = plan;
    report.allocator_reserved_overlaps = report
        .dtb
        .count_overlapping_reserved(win_start, win_end);
    report.unreserved_safe_ceiling = report
        .dtb
        .lowest_reserved_above(plan.kernel_end as u64, win_end)
        .unwrap_or(win_end) as usize;

    Ok(plan.allocator_window)
}

/// Initialize the dynamic kernel heap, tagging backing frames `FrameOwner::KernelHeap`,
/// configuring an explicit RAM-bounded growth ceiling, and wiring discontiguous multi-region growth
/// + memory-pressure reclamation callbacks.
pub fn init_heap() -> usize {
    let frame_count = DEFAULT_HEAP_SIZE / PAGE_SIZE; // 64 frames (1 MiB initial arena)
    let (heap_start, win_size) = {
        let mut allocator = FRAME_ALLOCATOR.lock_irqsave();
        let first_frame = allocator
            .alloc_contiguous_frames_owned(frame_count, FrameOwner::KernelHeap)
            .expect("Failed to allocate initial heap frames");
        (first_frame.addr(), allocator.total_frames().saturating_mul(PAGE_SIZE))
    };

    let safe_ceiling = core::cmp::max(
        DEFAULT_HEAP_SIZE,
        core::cmp::min(win_size / 2, DEFAULT_HEAP_CEILING_BYTES),
    );

    // SAFETY: Frames allocated from validated RAM and dedicated solely to KernelHeap.
    unsafe {
        HEAP.init(heap_start, DEFAULT_HEAP_SIZE);
    }
    HEAP.set_ceiling_bytes(safe_ceiling);
    HEAP.set_grow_fn(Some(grow_kernel_heap_backing));

    if let Some(mut pm) = PRESSURE_MANAGER.try_lock() {
        if pm.reclaimer_count() == 0 {
            let _ = pm.register_reclaimer(crate::mm::slab::reclaim_empty_slab_pages);
        }
    }

    {
        let mut report = HARDWARE_INVENTORY.lock();
        report.heap_base = heap_start;
        report.heap_size = DEFAULT_HEAP_SIZE;
    }

    heap_start
}

/// Non-recursive memory-pressure check & safe cache reclamation (never holds `PRESSURE_MANAGER`
/// or allocator locks while invoking reclaimer callbacks).
pub fn service_memory_pressure_nonrecursive() -> (MemoryPressureLevel, usize) {
    let (free_frames, total_frames) = {
        let fa = FRAME_ALLOCATOR.lock_irqsave();
        (fa.free_frames(), fa.total_frames())
    };
    let level = MemoryPressureManager::compute_level(free_frames, total_frames);
    let mut freed = 0usize;

    if level >= MemoryPressureLevel::Warning {
        let snap = PRESSURE_MANAGER
            .try_lock()
            .map(|pm| pm.snapshot_reclaimers(level));
        if let Some((Some(rtype), cbs, count)) = snap {
            // Reclaim deferred retired address spaces first, outside any pressure/allocator lock.
            freed += address_space::reap_retired_address_spaces() * 4;
            for i in 0..count {
                if let Some(cb) = cbs[i] {
                    freed += cb(rtype);
                }
            }
        }
    }

    let (post_free, post_total) = {
        let fa = FRAME_ALLOCATOR.lock_irqsave();
        (fa.free_frames(), fa.total_frames())
    };
    let post_level = MemoryPressureManager::compute_level(post_free, post_total);
    if let Some(mut pm) = PRESSURE_MANAGER.try_lock() {
        pm.record_pass(post_level, freed);
    }
    (post_level, freed)
}

/// Evaluates memory pressure over usable allocatable RAM, runs cache reclaimers first,
/// and invokes the deterministic `OomKiller` ONLY if memory remains in `MemoryPressureLevel::Oom`.
/// Never kills PID `<= 1`, `Realtime` tasks, or explicitly protected services.
pub fn service_memory_pressure_and_oom() -> (MemoryPressureLevel, usize, Option<OomCandidate>) {
    let (post_level, freed) = service_memory_pressure_nonrecursive();
    if post_level != MemoryPressureLevel::Oom {
        return (post_level, freed, None);
    }

    let total_frames = FRAME_ALLOCATOR.lock_irqsave().total_frames();
    let mut live_buf = alloc::vec::Vec::new();
    {
        let sched = crate::task::SCHEDULER.lock_irqsave();
        sched.collect_process_footprints(&mut live_buf);
    }

    let victim = {
        let mut oom = OOM_KILLER.lock_irqsave();
        for c in &live_buf {
            let _ = oom.register_candidate(*c);
        }
        oom.kill_victim(total_frames)
    };

    if let Some(v) = victim {
        let killed = crate::task::SCHEDULER
            .lock_irqsave()
            .terminate_process_by_pid(v.pid, -9);
        if let Some((parent_pid, mut proc)) = killed {
            proc.address_space.destroy();
            crate::task::PROCESS_MANAGER
                .lock_irqsave()
                .record_oom_kill(v.pid, parent_pid, -9);
            let _ = slab::reclaim_empty_slab_pages(ReclamationType::Involuntary);
        }
    }

    let (final_free, final_tot) = {
        let fa = FRAME_ALLOCATOR.lock_irqsave();
        (fa.free_frames(), fa.total_frames())
    };
    let final_level = MemoryPressureManager::compute_level(final_free, final_tot);
    if let Some(mut pm) = PRESSURE_MANAGER.try_lock() {
        pm.record_pass(final_level, 0);
    }
    (final_level, freed, victim)
}

/// Dynamic growth backend for `HEAP`: provisions discontiguous `>= 64 KiB` regions from `FRAME_ALLOCATOR`.
fn grow_kernel_heap_backing(min_bytes: usize) -> Option<(usize, usize)> {
    let min_frames = (min_bytes + PAGE_SIZE - 1) / PAGE_SIZE;
    let want_frames = core::cmp::max(4, min_frames);

    let try_alloc = |cnt: usize| -> Option<(usize, usize)> {
        let mut fa = FRAME_ALLOCATOR.lock_irqsave();
        if let Ok(frame) = fa.alloc_contiguous_frames_owned(cnt, FrameOwner::KernelHeap) {
            return Some((frame.addr(), cnt * PAGE_SIZE));
        }
        None
    };

    let (phys_base, bytes) = try_alloc(want_frames).or_else(|| {
        let _ = service_memory_pressure_nonrecursive();
        try_alloc(want_frames).or_else(|| if min_frames <= 1 { try_alloc(1) } else { None })
    })?;

    let mapped_base = if HEAP.is_higher_half() {
        address_space::phys_to_virt(phys_base)
    } else {
        phys_base
    };
    Some((mapped_base, bytes))
}

#[derive(Debug, Clone, Copy)]
pub struct MemorySubsystemStats {
    pub accounting: MemoryAccounting,
    pub zone_stats: [ZoneStats; MAX_ZONES],
    pub zone_count: usize,
    pub heap_used_bytes: usize,
    pub heap_capacity_bytes: usize,
    pub heap_regions: usize,
    pub heap_growths: usize,
    pub heap_alloc_failures: usize,
    pub frame_alloc_failures: usize,
    pub frames_free: usize,
    pub frames_allocated: usize,
    pub frames_total: usize,
    pub subframes_4k_allocated: usize,
    pub subframes_4k_total_refs: usize,
    pub subframes_4k_shared: usize,
    pub cow_pages: usize,
    pub ownership: FrameOwnershipStats,
    pub slab_active_objects: usize,
    pub slab_active_pages: usize,
    pub slab_reclaimed_pages: usize,
    pub asid_active: usize,
    pub asid_generation: u64,
    pub asid_rollovers: u64,
    pub retired_pending_reap: usize,
    pub oom_kills: usize,
    pub pressure_reclaimed_frames: usize,
    pub pressure_level: MemoryPressureLevel,
}

pub fn collect_memory_stats() -> MemorySubsystemStats {
    let (h_used, h_cap, h_reg, h_grow, h_fail, _, _) = HEAP.detailed_stats();
    let (
        f_free,
        f_alloc,
        f_tot,
        f_fail,
        ownership,
        sub_alloc,
        sub_refs,
        sub_shared,
        zone_count,
        zone_stats,
    ) = {
        let fa = FRAME_ALLOCATOR.lock_irqsave();
        let (sa, sr, ss) = fa.subframe_stats();
        let mut zs = [ZoneStats::empty(); MAX_ZONES];
        let zc = core::cmp::min(fa.zone_count(), MAX_ZONES);
        for i in 0..zc {
            if let Some(st) = fa.zone_stats(i) {
                zs[i] = st;
            }
        }
        (
            fa.free_frames(),
            fa.allocated_frames(),
            fa.total_frames(),
            fa.allocation_failures(),
            fa.ownership_stats(),
            sa,
            sr,
            ss,
            zc,
            zs,
        )
    };
    let mut accounting = HARDWARE_INVENTORY
        .try_lock()
        .map(|inv| inv.memory_plan.accounting)
        .unwrap_or_default();
    if accounting.allocatable_bytes == 0 && f_tot > 0 {
        accounting.allocatable_bytes = (f_tot as u64).saturating_mul(PAGE_SIZE as u64);
    }
    accounting.free_bytes = (f_free as u64).saturating_mul(PAGE_SIZE as u64);

    let (s_obj, s_pg, _, s_rec) = SLAB_ALLOCATOR.lock_irqsave().summary();
    let (asid_active, asid_generation, asid_rollovers) = {
        let aa = ASID_ALLOCATOR.lock_irqsave();
        (aa.active_count(), aa.generation(), aa.rollovers())
    };
    let retired_pending_reap = address_space::pending_reap_count();
    let cow_pages = crate::task::SCHEDULER
        .try_lock()
        .map(|s| s.total_cow_pages())
        .unwrap_or(0);
    let oom_kills = OOM_KILLER.try_lock().map(|o| o.total_kills()).unwrap_or(0);
    let pressure_reclaimed_frames = PRESSURE_MANAGER
        .try_lock()
        .map(|p| p.total_reclaimed_frames())
        .unwrap_or(0);
    let pressure_level = MemoryPressureManager::compute_level(f_free, f_tot);
    MemorySubsystemStats {
        accounting,
        zone_stats,
        zone_count,
        heap_used_bytes: h_used,
        heap_capacity_bytes: h_cap,
        heap_regions: h_reg,
        heap_growths: h_grow,
        heap_alloc_failures: h_fail,
        frame_alloc_failures: f_fail,
        frames_free: f_free,
        frames_allocated: f_alloc,
        frames_total: f_tot,
        subframes_4k_allocated: sub_alloc,
        subframes_4k_total_refs: sub_refs,
        subframes_4k_shared: sub_shared,
        cow_pages,
        ownership,
        slab_active_objects: s_obj,
        slab_active_pages: s_pg,
        slab_reclaimed_pages: s_rec,
        asid_active,
        asid_generation,
        asid_rollovers,
        retired_pending_reap,
        oom_kills,
        pressure_reclaimed_frames,
        pressure_level,
    }
}

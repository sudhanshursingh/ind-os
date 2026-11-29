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
pub mod slab;

pub use address_space::*;
pub use asid::{AsidAllocator, ASID_ALLOCATOR};
pub use dtb::{
    DtbBusNode, DtbError, DtbGicInfo, DtbGicRegion, DtbInventory, DtbMmioDevice, DtbParser,
    DtbRamBank, DtbReservedRegion, DtbTimerInfo, DtbTouchCandidate, MmioCategory,
    PhysicalMemoryRegion, RamDiscoveryStatus, MAX_DTB_BUS_NODES, MAX_DTB_CPUS,
    MAX_DTB_TOUCH_CANDIDATES, MAX_GICR_REGIONS, MAX_MMIO_DEVICES, MAX_RAM_BANKS,
    MAX_RESERVED_REGIONS, MAX_TIMER_INT_WORDS,
};
pub use frame::{MemoryError, PageFrameAllocator, PhysFrame, PAGE_SIZE};
pub use heap::{LockedHeap, DEFAULT_HEAP_SIZE};
pub use layout::{
    build_conservative_fallback_plan, try_build_dtb_memory_plan, KernelMemoryPlan,
    MemoryPlanError, MemoryPlanSource, PhysicalRange64, FALLBACK_HIGH_DRAM_BASE,
    FALLBACK_HIGH_DRAM_SIZE, FALLBACK_LOW_DRAM_BASE, FALLBACK_LOW_DRAM_SIZE, HANOIP_FB_PHYS_BASE,
    HANOIP_FB_PHYS_SIZE, MAX_MANAGED_DRAM_WINDOW_BYTES,
};
pub use oom::{OomCandidate, OomImmunityReason, OomKiller};
pub use page_table::{
    MmioMapError, PageTable, PageTable16K, PageTable4K, PageTableEntry, PageTableFlags,
    PageTableManager, PageTableManager16K, PageTableManager4K,
    map_cross_granule_shared, teardown_cross_granule_shared, enable_dual_granule_mmu, enable_mmu,
    PAGE_SIZE_16K, PAGE_SIZE_4K, BLOCK_SIZE_32M, PTE_PXN, PTE_UXN,
};
pub use pressure::{MemoryPressureLevel, MemoryPressureManager, ReclamationType};
pub use slab::{SubPageAllocator, SLAB_ALLOCATOR, AisMemoryHint, ais_mem_hint, AllocContext};

use crate::sync::Spinlock;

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

pub static FRAME_ALLOCATOR: Spinlock<PageFrameAllocator> = Spinlock::new(PageFrameAllocator::new());
pub static HARDWARE_INVENTORY: Spinlock<HardwareDiscoveryReport> =
    Spinlock::new(HardwareDiscoveryReport::empty());
pub static PRESSURE_MANAGER: Spinlock<MemoryPressureManager> = Spinlock::new(MemoryPressureManager::new());
pub static OOM_KILLER: Spinlock<OomKiller> = Spinlock::new(OomKiller::new());

#[global_allocator]
pub static HEAP: LockedHeap = LockedHeap::empty();

/// Applies a validated `KernelMemoryPlan` to `PageFrameAllocator`, guaranteeing every
/// allocatable frame sits inside the mapped RAM window and outside kernel, DTB,
/// framebuffer, `/memreserve/`, `no-map`, and `/reserved-memory/` boundaries.
pub fn apply_plan_to_allocator(allocator: &mut PageFrameAllocator, plan: &KernelMemoryPlan) {
    allocator.init(plan.allocator_window.base, plan.allocator_window.size);

    // Reserve region below kernel image inside the managed window
    if plan.allocator_window.base < plan.kernel_start {
        allocator.mark_reserved(
            plan.allocator_window.base,
            plan.kernel_start - plan.allocator_window.base,
        );
    }

    // Reserve kernel text, vectors, rodata, data, bss, stack
    if plan.kernel_end > plan.kernel_start {
        allocator.mark_reserved(plan.kernel_start, plan.kernel_end - plan.kernel_start);
    }

    // Reserve active bootloader DTB if present
    if plan.dtb_end > plan.dtb_start {
        allocator.mark_reserved(plan.dtb_start, plan.dtb_end - plan.dtb_start);
    }

    // Reserve framebuffer scanout region if present
    if plan.fb_end > plan.fb_start {
        allocator.mark_reserved(plan.fb_start, plan.fb_end - plan.fb_start);
    }

    // Exclude ALL DTB `/memreserve/` and `/reserved-memory/` regions (including `no-map` and pools)
    let mut r_idx = 0;
    while r_idx < plan.all_reserved_count {
        let r = plan.all_reserved_ranges[r_idx];
        if r.size > 0 && r.base <= usize::MAX as u64 {
            let r_size = core::cmp::min(r.size, usize::MAX as u64) as usize;
            allocator.mark_reserved(r.base as usize, r_size);
        }
        r_idx += 1;
    }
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

    let plan = if dtb_ptr != 0 {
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

    let mut allocator = FRAME_ALLOCATOR.lock();
    apply_plan_to_allocator(&mut allocator, &plan);
    drop(allocator);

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

/// Initialize the dynamic kernel heap by allocating contiguous frames
pub fn init_heap() -> usize {
    let frame_count = DEFAULT_HEAP_SIZE / PAGE_SIZE; // 64 frames (1 MB)
    let mut allocator = FRAME_ALLOCATOR.lock();

    // Allocate the first frame to anchor the heap arena
    let first_frame = allocator.alloc_frame().expect("Failed to allocate initial heap frame");
    let heap_start = first_frame.addr();

    // Allocate the remaining contiguous frames
    for i in 1..frame_count {
        let expected_addr = heap_start + (i * PAGE_SIZE);
        let f = allocator.alloc_frame().expect("Failed to allocate contiguous heap frame");
        assert_eq!(f.addr(), expected_addr, "Heap frames must be physically contiguous in early bootstrap");
    }
    drop(allocator);

    // SAFETY: The frames are allocated from physical RAM and reserved exclusively for the heap arena.
    unsafe {
        HEAP.init(heap_start, DEFAULT_HEAP_SIZE);
    }

    {
        let mut report = HARDWARE_INVENTORY.lock();
        report.heap_base = heap_start;
        report.heap_size = DEFAULT_HEAP_SIZE;
    }

    heap_start
}

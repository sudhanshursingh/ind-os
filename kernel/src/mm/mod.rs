//! Memory Management Subsystem for IndK
//! Includes DTB discovery, 16KB page frame allocator, address space layout, and kernel heap.

pub mod address_space;
pub mod asid;
pub mod dtb;
pub mod frame;
pub mod heap;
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
    static __kernel_image_end: u8;
}

const HANOIP_SAFE_FALLBACK_BASE: usize = 0x8000_0000;
const HANOIP_SAFE_FALLBACK_SIZE: usize = 256 * 1024 * 1024;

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

/// Clamp a DTB-discovered RAM bank so IndOS never expands the SP-70A proven allocator window.
fn select_safe_allocator_window(inv: &DtbInventory) -> PhysicalMemoryRegion {
    if inv.ram_bank_count == 0 {
        return PhysicalMemoryRegion {
            base: HANOIP_SAFE_FALLBACK_BASE,
            size: HANOIP_SAFE_FALLBACK_SIZE,
        };
    }

    let mut chosen = inv.ram_banks[0];
    let mut i = 0;
    while i < inv.ram_bank_count {
        let bank = inv.ram_banks[i];
        if let Some(end) = bank.end() {
            if bank.base <= 0x8008_0000 && end > 0x8008_0000 {
                chosen = bank;
                break;
            }
        }
        i += 1;
    }

    let base = chosen.base as usize;
    let raw_size = chosen.size as usize;
    let safe_size = if base >= HANOIP_SAFE_FALLBACK_BASE {
        core::cmp::min(raw_size, HANOIP_SAFE_FALLBACK_SIZE)
    } else {
        raw_size
    };

    PhysicalMemoryRegion {
        base,
        size: safe_size,
    }
}

/// Initialize memory management and record the read-only DTB hardware inventory.
pub fn init_memory(dtb_ptr: usize) -> Result<PhysicalMemoryRegion, DtbError> {
    let mut report = HARDWARE_INVENTORY.lock();
    *report = HardwareDiscoveryReport::empty();
    report.dtb_addr = dtb_ptr;

    let mem_region = if dtb_ptr != 0 {
        match unsafe { DtbParser::from_raw(dtb_ptr) } {
            Ok(parser) => {
                report.dtb_size = parser.total_size();
                match parser.discover_inventory_into(&mut report.dtb) {
                    Ok(()) => {
                        report.dtb_status = DtbStatus::Valid;
                        if report.dtb.ram_bank_count > 0 {
                            report.memory_source = MemoryDiscoverySource::DtbValidated;
                            select_safe_allocator_window(&report.dtb)
                        } else {
                            report.memory_source =
                                MemoryDiscoverySource::FallbackPlaceholderMemoryNode;
                            PhysicalMemoryRegion {
                                base: HANOIP_SAFE_FALLBACK_BASE,
                                size: HANOIP_SAFE_FALLBACK_SIZE,
                            }
                        }
                    }
                    Err(e) => {
                        report.dtb_status = DtbStatus::Invalid(e);
                        report.memory_source = MemoryDiscoverySource::FallbackDtbError(e);
                        PhysicalMemoryRegion {
                            base: HANOIP_SAFE_FALLBACK_BASE,
                            size: HANOIP_SAFE_FALLBACK_SIZE,
                        }
                    }
                }
            }
            Err(e) => {
                report.dtb_status = DtbStatus::Invalid(e);
                report.memory_source = MemoryDiscoverySource::FallbackDtbError(e);
                PhysicalMemoryRegion {
                    base: HANOIP_SAFE_FALLBACK_BASE,
                    size: HANOIP_SAFE_FALLBACK_SIZE,
                }
            }
        }
    } else {
        report.dtb_status = DtbStatus::NotPresent;
        report.memory_source = MemoryDiscoverySource::FallbackNoDtb;
        PhysicalMemoryRegion {
            base: HANOIP_SAFE_FALLBACK_BASE,
            size: HANOIP_SAFE_FALLBACK_SIZE,
        }
    };

    let mut allocator = FRAME_ALLOCATOR.lock();
    allocator.init(mem_region.base, mem_region.size);

    // Dynamic kernel start detection based on DRAM base
    let kernel_start = if mem_region.base >= 0x80000000 {
        0x80080000
    } else {
        0x40080000
    };

    // Reserve physical region below kernel image start
    if mem_region.base < kernel_start {
        allocator.mark_reserved(mem_region.base, kernel_start - mem_region.base);
    }

    // Reserve kernel image text, rodata, data, bss, stack
    let kernel_end = unsafe { &__kernel_image_end as *const u8 as usize };
    if kernel_end > kernel_start {
        allocator.mark_reserved(kernel_start, kernel_end - kernel_start);
    }

    // Reserve Device Tree Blob if present and size known
    if dtb_ptr != 0 && report.dtb_size != 0 {
        allocator.mark_reserved(dtb_ptr, report.dtb_size);
    }

    // Conservatively reserve all static DTB /memreserve/ and /reserved-memory regions
    // that intersect the allocator window so allocations never enter firmware zones.
    let win_start = mem_region.base as u64;
    let win_end = (mem_region.base.saturating_add(mem_region.size)) as u64;
    let mut r_idx = 0;
    while r_idx < report.dtb.reserved_count {
        let r = report.dtb.reserved_regions[r_idx];
        if r.size > 0 && r.base <= usize::MAX as u64 {
            let r_size = core::cmp::min(r.size, usize::MAX as u64) as usize;
            allocator.mark_reserved(r.base as usize, r_size);
        }
        r_idx += 1;
    }

    report.kernel_reserved_start = kernel_start;
    report.kernel_reserved_end = kernel_end;
    report.allocator_window_base = mem_region.base;
    report.allocator_window_size = mem_region.size;
    report.allocator_reserved_overlaps = report
        .dtb
        .count_overlapping_reserved(win_start, win_end);
    report.unreserved_safe_ceiling = report
        .dtb
        .lowest_reserved_above(kernel_end as u64, win_end)
        .unwrap_or(win_end) as usize;

    Ok(mem_region)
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

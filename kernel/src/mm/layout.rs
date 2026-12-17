//! Unified Physical Memory Boundary, Reservation, and Mapping Planner (`#![no_std]`)
//!
//! Establishes a single validated source of truth connecting:
//! - Bootloader DTB `/memory` bank discovery, `/reserved-memory`, and `/memreserve/`
//! - 16 KiB `PageFrameAllocator` usable bounds
//! - `TTBR1_EL1` (`16 KiB` pages / `32 MiB` blocks) and `TTBR0_EL1` (`4 KiB` / `2 MiB`) mappings
//!
//! Key safety invariants:
//! 1. Every frame in the allocator lies inside a validated (or conservative fallback) physical
//!    RAM window that is also 1:1 covered by the kernel direct map.
//! 2. Firmware `no-map` and `/memreserve/` regions are excluded from BOTH allocation and ordinary
//!    Normal cacheable mappings; large `32 MiB` / `2 MiB` blocks are never used across holes, W^X
//!    boundaries, or `Normal NC` framebuffer regions.
//! 3. Non-`no-map` reserved pools, kernel image, DTB, and framebuffer ranges are excluded from
//!    allocation without creating conflicting Normal WB vs Normal NC attribute aliases.

#[cfg(not(test))]
use crate::mm::dtb::{
    ranges_overlap, DtbError, DtbInventory, PhysicalMemoryRegion, MAX_RESERVED_REGIONS,
};

#[cfg(test)]
#[path = "dtb.rs"]
pub mod test_dtb;
#[cfg(test)]
use test_dtb::{ranges_overlap, DtbError, DtbInventory, PhysicalMemoryRegion, MAX_RESERVED_REGIONS};

pub const PAGE_SIZE_4K: usize = 4096;
pub const PAGE_SIZE_16K: usize = 16384;
pub const BLOCK_SIZE_2M: usize = 2 * 1024 * 1024;
pub const BLOCK_SIZE_32M: usize = 32 * 1024 * 1024;

/// Maximum independently tracked usable memory zones (matches `MAX_RAM_BANKS = 16`).
pub const MAX_MEMORY_ZONES: usize = 16;

/// Upper bound per 16 KiB frame zone for compact static bitmaps (when used) vs dynamic metadata (`6 GiB`+).
pub const MAX_ALLOCATOR_FRAMES: usize = 65_536;

/// Compact early `TTBR0` bootstrap identity cap (`256 MiB`) prior to `TTBR1_EL1` handover;
/// usable runtime allocation & `TTBR1_EL1` direct-map span ALL validated DTB banks without this cap (`M3`).
pub const MAX_BOOTSTRAP_DRAM_WINDOW_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_MANAGED_DRAM_WINDOW_BYTES: usize = MAX_BOOTSTRAP_DRAM_WINDOW_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryZonePlan {
    pub base: usize,
    pub size: usize,
    pub dtb_bank_index: usize,
    pub contains_kernel: bool,
    pub bootstrap_capped_size: usize,
}

impl MemoryZonePlan {
    pub const fn empty() -> Self {
        Self {
            base: 0,
            size: 0,
            dtb_bank_index: 0,
            contains_kernel: false,
            bootstrap_capped_size: 0,
        }
    }

    #[inline]
    pub const fn end(&self) -> usize {
        self.base.saturating_add(self.size)
    }

    #[inline]
    pub fn contains_range(&self, start: usize, end: usize) -> bool {
        self.size > 0 && start >= self.base && end <= self.end()
    }
}

/// Integrated physical DRAM discovery & reservation accounting (`M3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryAccounting {
    pub installed_ram_bytes: u64,
    pub dtb_described_bytes: u64,
    pub reserved_bytes: u64,
    pub no_map_bytes: u64,
    pub kernel_reserved_bytes: u64,
    pub fb_reserved_bytes: u64,
    pub bootstrap_meta_bytes: u64,
    pub allocatable_bytes: u64,
    pub allocated_bytes: u64,
    pub free_bytes: u64,
}

/// Conservative fallback windows used ONLY when DTB `/memory` is absent, placeholder, malformed,
/// or contradicts the running kernel physical image.
/// On low-DRAM QEMU targets (`< 0x8000_0000`), only the proven 32 MiB boot window is assumed.
pub const FALLBACK_LOW_DRAM_BASE: usize = 0x4000_0000;
pub const FALLBACK_LOW_DRAM_SIZE: usize = 32 * 1024 * 1024;

/// On high-DRAM SM7150 (`hanoip`) targets without valid DTB banks, bound fallback strictly to
/// 64 MiB (`0x8000_0000..0x8400_0000`), staying well below known `hyp_region@85700000`.
pub const FALLBACK_HIGH_DRAM_BASE: usize = 0x8000_0000;
pub const FALLBACK_HIGH_DRAM_SIZE: usize = 64 * 1024 * 1024;

/// SM7150 bootloader continuous splash framebuffer aperture (`32 MiB`, `Normal Non-Cacheable`).
pub const HANOIP_FB_PHYS_BASE: usize = 0x9C00_0000;
pub const HANOIP_FB_PHYS_SIZE: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRange64 {
    pub base: u64,
    pub size: u64,
    pub no_map: bool,
    pub from_memreserve: bool,
}

impl PhysicalRange64 {
    pub const fn empty() -> Self {
        Self {
            base: 0,
            size: 0,
            no_map: false,
            from_memreserve: false,
        }
    }

    #[inline]
    pub fn end(&self) -> Option<u64> {
        self.base.checked_add(self.size)
    }

    #[inline]
    pub fn overlaps(&self, start: u64, end: u64) -> bool {
        if let Some(r_end) = self.end() {
            self.size > 0 && ranges_overlap(start, end, self.base, r_end)
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryPlanSource {
    DtbValidatedBank,
    FallbackNoDtb,
    FallbackPlaceholderMemoryNode,
    FallbackDtbError(DtbError),
    FallbackContradictoryDtb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryPlanError {
    InvalidKernelRange,
    AddressOverflow,
    EmptyMemoryBanks,
    ReservedTableOverflow,
    KernelOutsideValidatedBanks,
    InsufficientAlignedRam,
    ReservedRegionOverlapsKernel,
    FramebufferOverlapsKernel,
}

#[inline(always)]
pub const fn align_up_16k(addr: usize) -> Option<usize> {
    match addr.checked_add(PAGE_SIZE_16K - 1) {
        Some(v) => Some(v & !(PAGE_SIZE_16K - 1)),
        None => None,
    }
}

#[inline(always)]
pub const fn align_down_16k(addr: usize) -> usize {
    addr & !(PAGE_SIZE_16K - 1)
}

#[inline(always)]
pub const fn align_up_16k_u64(addr: u64) -> Option<u64> {
    match addr.checked_add((PAGE_SIZE_16K - 1) as u64) {
        Some(v) => Some(v & !((PAGE_SIZE_16K - 1) as u64)),
        None => None,
    }
}

#[inline(always)]
pub const fn align_down_16k_u64(addr: u64) -> u64 {
    addr & !((PAGE_SIZE_16K - 1) as u64)
}

/// Complete, consistent memory & mapping specification shared by `FRAME_ALLOCATOR`,
/// `PageTableManager16K` (`TTBR1_EL1`), and `PageTableManager4K` (`TTBR0_EL1`).
#[derive(Debug, Clone, Copy)]
pub struct KernelMemoryPlan {
    pub source: MemoryPlanSource,
    /// Primary validated RAM bank containing the resident kernel (`16 KiB` inward aligned).
    pub selected_bank: PhysicalRange64,
    /// Primary bank allocator & kernel DRAM direct-map window (`<= selected_bank`).
    pub allocator_window: PhysicalMemoryRegion,
    pub direct_map_dram_base: usize,
    pub direct_map_dram_end: usize,
    /// Complete list of up to 16 validated DTB memory zones mapped in `TTBR1_EL1` and managed by `FRAME_ALLOCATOR`.
    pub zones: [MemoryZonePlan; MAX_MEMORY_ZONES],
    pub zone_count: usize,
    pub accounting: MemoryAccounting,
    pub kernel_start: usize,
    pub kernel_end: usize,
    pub dtb_start: usize,
    pub dtb_end: usize,
    pub fb_start: usize,
    pub fb_end: usize,
    pub no_map_ranges: [PhysicalRange64; MAX_RESERVED_REGIONS],
    pub no_map_count: usize,
    pub all_reserved_ranges: [PhysicalRange64; MAX_RESERVED_REGIONS],
    pub all_reserved_count: usize,
}

impl KernelMemoryPlan {
    pub const fn empty() -> Self {
        Self {
            source: MemoryPlanSource::FallbackNoDtb,
            selected_bank: PhysicalRange64::empty(),
            allocator_window: PhysicalMemoryRegion { base: 0, size: 0 },
            direct_map_dram_base: 0,
            direct_map_dram_end: 0,
            zones: [MemoryZonePlan::empty(); MAX_MEMORY_ZONES],
            zone_count: 0,
            accounting: MemoryAccounting {
                installed_ram_bytes: 0,
                dtb_described_bytes: 0,
                reserved_bytes: 0,
                no_map_bytes: 0,
                kernel_reserved_bytes: 0,
                fb_reserved_bytes: 0,
                bootstrap_meta_bytes: 0,
                allocatable_bytes: 0,
                allocated_bytes: 0,
                free_bytes: 0,
            },
            kernel_start: 0,
            kernel_end: 0,
            dtb_start: 0,
            dtb_end: 0,
            fb_start: 0,
            fb_end: 0,
            no_map_ranges: [PhysicalRange64::empty(); MAX_RESERVED_REGIONS],
            no_map_count: 0,
            all_reserved_ranges: [PhysicalRange64::empty(); MAX_RESERVED_REGIONS],
            all_reserved_count: 0,
        }
    }

    #[inline]
    pub const fn allocator_window_end(&self) -> usize {
        self.allocator_window.base.saturating_add(self.allocator_window.size)
    }

    #[inline]
    pub fn bootstrap_dram_end(&self) -> usize {
        core::cmp::min(
            self.direct_map_dram_end,
            self.direct_map_dram_base.saturating_add(MAX_BOOTSTRAP_DRAM_WINDOW_BYTES),
        )
    }

    #[inline]
    pub fn direct_map_covers_allocator(&self) -> bool {
        if self.allocator_window.size == 0
            || (self.allocator_window.base % PAGE_SIZE_16K) != 0
            || (self.allocator_window.size % PAGE_SIZE_16K) != 0
            || self.direct_map_dram_base > self.allocator_window.base
            || self.direct_map_dram_end < self.allocator_window_end()
        {
            return false;
        }
        let mut i = 0;
        while i < self.zone_count {
            let z = self.zones[i];
            if z.size == 0 || (z.base % PAGE_SIZE_16K) != 0 || (z.size % PAGE_SIZE_16K) != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    #[inline]
    pub fn overlaps_no_map(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return false;
        }
        let mut i = 0;
        while i < self.no_map_count {
            if self.no_map_ranges[i].overlaps(start, end) {
                return true;
            }
            i += 1;
        }
        false
    }

    #[inline]
    pub fn overlaps_any_reserved(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return false;
        }
        let mut i = 0;
        while i < self.all_reserved_count {
            if self.all_reserved_ranges[i].overlaps(start, end) {
                return true;
            }
            i += 1;
        }
        false
    }

    #[inline]
    pub fn overlaps_framebuffer(&self, start: u64, end: u64) -> bool {
        self.fb_end > self.fb_start
            && ranges_overlap(start, end, self.fb_start as u64, self.fb_end as u64)
    }

    #[inline]
    pub fn overlaps_dram_window(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return false;
        }
        if self.zone_count > 0 {
            let mut i = 0;
            while i < self.zone_count {
                let z = self.zones[i];
                if z.size > 0 && ranges_overlap(start, end, z.base as u64, z.end() as u64) {
                    return true;
                }
                i += 1;
            }
            return false;
        }
        self.direct_map_dram_end > self.direct_map_dram_base
            && ranges_overlap(
                start,
                end,
                self.direct_map_dram_base as u64,
                self.direct_map_dram_end as u64,
            )
    }

    #[inline]
    pub fn range_inside_any_zone(&self, start: usize, end: usize) -> bool {
        if start >= end {
            return false;
        }
        if self.zone_count > 0 {
            let mut i = 0;
            while i < self.zone_count {
                if self.zones[i].contains_range(start, end) {
                    return true;
                }
                i += 1;
            }
            return false;
        }
        start >= self.direct_map_dram_base && end <= self.direct_map_dram_end
    }

    /// Returns true ONLY when the entire `32 MiB` block `[blk_start, blk_start + 32 MiB)`
    /// lies inside a validated DRAM zone and contains ZERO `no-map` holes,
    /// ZERO framebuffer attributes (`Normal NC`), and ZERO kernel W^X `.text`/`.rodata` pages.
    #[inline]
    pub fn can_use_block_32m(&self, blk_start: usize, wx_start: usize, wx_end: usize) -> bool {
        if (blk_start % BLOCK_SIZE_32M) != 0 {
            return false;
        }
        let blk_end = match blk_start.checked_add(BLOCK_SIZE_32M) {
            Some(e) => e,
            None => return false,
        };
        if !self.range_inside_any_zone(blk_start, blk_end) {
            return false;
        }
        let s64 = blk_start as u64;
        let e64 = blk_end as u64;
        if self.overlaps_no_map(s64, e64) || self.overlaps_framebuffer(s64, e64) {
            return false;
        }
        if wx_end > wx_start && ranges_overlap(s64, e64, wx_start as u64, wx_end as u64) {
            return false;
        }
        true
    }

    /// Returns true ONLY when the entire `2 MiB` bootstrap L2 block can be mapped uniformly
    /// as `KERNEL_BOOT` within the compact bootstrap DRAM window without crossing `no-map` holes or `Normal NC` FB.
    #[inline]
    pub fn can_use_bootstrap_block_2m(&self, blk_start: usize) -> bool {
        if (blk_start % BLOCK_SIZE_2M) != 0 {
            return false;
        }
        let blk_end = match blk_start.checked_add(BLOCK_SIZE_2M) {
            Some(e) => e,
            None => return false,
        };
        if blk_start < self.direct_map_dram_base || blk_end > self.bootstrap_dram_end() {
            return false;
        }
        let s64 = blk_start as u64;
        let e64 = blk_end as u64;
        !self.overlaps_no_map(s64, e64) && !self.overlaps_framebuffer(s64, e64)
    }

    /// Returns true ONLY when the entire `32 MiB` framebuffer aperture can be mapped with one
    /// `FRAMEBUFFER_BLOCK_32M` descriptor without colliding with `no-map` holes.
    /// (Normal WB DRAM loops explicitly skip `fb_span`, preventing WB/NC attribute aliasing.)
    #[inline]
    pub fn can_use_fb_block_32m(&self, blk_start: usize) -> bool {
        if self.fb_end <= self.fb_start || (blk_start % BLOCK_SIZE_32M) != 0 {
            return false;
        }
        let blk_end = match blk_start.checked_add(BLOCK_SIZE_32M) {
            Some(e) => e,
            None => return false,
        };
        if blk_start < self.fb_start || blk_end > self.fb_end {
            return false;
        }
        let s64 = blk_start as u64;
        let e64 = blk_end as u64;
        !self.overlaps_no_map(s64, e64)
    }

    /// Returns true ONLY when a `2 MiB` framebuffer block (`TTBR0` bootstrap Tail/Split) is
    /// completely contained inside `fb_span` and avoids `no-map` holes.
    #[inline]
    pub fn can_use_fb_block_2m(&self, blk_start: usize) -> bool {
        if self.fb_end <= self.fb_start || (blk_start % BLOCK_SIZE_2M) != 0 {
            return false;
        }
        let blk_end = match blk_start.checked_add(BLOCK_SIZE_2M) {
            Some(e) => e,
            None => return false,
        };
        if blk_start < self.fb_start || blk_end > self.fb_end {
            return false;
        }
        let s64 = blk_start as u64;
        let e64 = blk_end as u64;
        !self.overlaps_no_map(s64, e64)
    }

    /// Returns true if the given `16 KiB` physical page should be present in `TTBR1_EL1`'s
    /// Normal WB direct-map (inside ANY validated DRAM zone, and outside `no-map` and `fb_span`).
    #[inline]
    pub fn should_direct_map_dram_page_16k(&self, page_phys: usize) -> bool {
        if (page_phys % PAGE_SIZE_16K) != 0 {
            return false;
        }
        let page_end = match page_phys.checked_add(PAGE_SIZE_16K) {
            Some(e) => e,
            None => return false,
        };
        if !self.range_inside_any_zone(page_phys, page_end) {
            return false;
        }
        let s64 = page_phys as u64;
        let e64 = page_end as u64;
        !self.overlaps_no_map(s64, e64) && !self.overlaps_framebuffer(s64, e64)
    }

    /// Returns true if the given `4 KiB` physical page should be identity-mapped in `TTBR0_EL1`.
    #[inline]
    pub fn should_bootstrap_map_dram_page_4k(&self, page_phys: usize) -> bool {
        if (page_phys % PAGE_SIZE_4K) != 0 {
            return false;
        }
        let page_end = match page_phys.checked_add(PAGE_SIZE_4K) {
            Some(e) => e,
            None => return false,
        };
        if page_phys < self.direct_map_dram_base || page_end > self.bootstrap_dram_end() {
            return false;
        }
        let s64 = page_phys as u64;
        let e64 = page_end as u64;
        !self.overlaps_no_map(s64, e64) && !self.overlaps_framebuffer(s64, e64)
    }

    /// Returns true when `[start, start + size)` may safely contain an out-of-window external DTB.
    pub fn is_safe_external_dtb_page_16k(&self, page_phys: usize) -> bool {
        if self.dtb_end <= self.dtb_start || (page_phys % PAGE_SIZE_16K) != 0 {
            return false;
        }
        let page_end = match page_phys.checked_add(PAGE_SIZE_16K) {
            Some(e) => e,
            None => return false,
        };
        if self.should_direct_map_dram_page_16k(page_phys) {
            return true;
        }
        let dtb_a_start = align_down_16k(self.dtb_start);
        let dtb_a_end = match align_up_16k(self.dtb_end) {
            Some(v) => v,
            None => return false,
        };
        if page_phys < dtb_a_start || page_end > dtb_a_end {
            return false;
        }
        let s64 = page_phys as u64;
        let e64 = page_end as u64;
        !self.overlaps_no_map(s64, e64) && !self.overlaps_framebuffer(s64, e64)
    }

    /// Verifies that `[phys, phys + span_bytes)` is a valid, direct-mapped, unreserved kernel/DMA
    /// allocation inside a validated DRAM zone and never touches `no-map`, firmware, kernel, DTB,
    /// or framebuffer zones.
    pub fn validate_kernel_accessible_range(&self, phys: u64, span_bytes: usize) -> Result<(), &'static str> {
        if phys == 0 || span_bytes == 0 {
            return Err("EINVAL: Zero physical address or empty range");
        }
        let end = phys
            .checked_add(span_bytes as u64)
            .ok_or("EOVERFLOW: Physical range arithmetic overflow")?;
        if !self.direct_map_covers_allocator() {
            return Err("EFAULT: Allocator window does not match TTBR1 direct map");
        }
        let phys_u = usize::try_from(phys).map_err(|_| "ERANGE: Physical address overflows usize")?;
        let end_u = usize::try_from(end).map_err(|_| "ERANGE: Physical end overflows usize")?;
        if !self.range_inside_any_zone(phys_u, end_u) {
            return Err("ERANGE: Physical range outside validated DTB memory zones");
        }
        if self.overlaps_no_map(phys, end) {
            return Err("EACCES: Range overlaps firmware no-map or memreserve region");
        }
        if self.overlaps_any_reserved(phys, end) {
            return Err("EACCES: Range overlaps DTB reserved memory region");
        }
        if self.kernel_end > self.kernel_start
            && ranges_overlap(phys, end, self.kernel_start as u64, self.kernel_end as u64)
        {
            return Err("EACCES: Range overlaps resident kernel image");
        }
        if self.dtb_end > self.dtb_start
            && ranges_overlap(phys, end, self.dtb_start as u64, self.dtb_end as u64)
        {
            return Err("EACCES: Range overlaps active bootloader DTB");
        }
        if self.overlaps_framebuffer(phys, end) {
            return Err("EACCES: Range overlaps framebuffer scanout aperture");
        }
        Ok(())
    }
}

/// Validates and selects the primary kernel-containing RAM bank from DTB inventory and constructs
/// a completely consistent `KernelMemoryPlan`.
///
/// Rejects invalid, overflowing, empty, or kernel-contradicting DTB banks rather than silently
/// producing out-of-bounds allocator or unmapped windows.
pub fn try_build_dtb_memory_plan(
    inv: &DtbInventory,
    kernel_start: usize,
    kernel_end: usize,
    dtb_ptr: usize,
    dtb_size: usize,
    fb_span: Option<(usize, usize)>,
) -> Result<KernelMemoryPlan, MemoryPlanError> {
    if kernel_start >= kernel_end {
        return Err(MemoryPlanError::InvalidKernelRange);
    }
    if inv.reserved_overflow {
        return Err(MemoryPlanError::ReservedTableOverflow);
    }
    if inv.ram_bank_count == 0 {
        return Err(MemoryPlanError::EmptyMemoryBanks);
    }

    let dtb_end = if dtb_ptr != 0 && dtb_size > 0 {
        dtb_ptr.checked_add(dtb_size).ok_or(MemoryPlanError::AddressOverflow)?
    } else {
        dtb_ptr
    };

    let (fb_start, fb_end) = match fb_span {
        Some((b, s)) if s > 0 => (b, b.checked_add(s).ok_or(MemoryPlanError::AddressOverflow)?),
        Some((b, _)) => (b, b),
        None => (0, 0),
    };

    // Validate and register ALL non-empty DTB memory banks (up to MAX_MEMORY_ZONES = 16)
    // WITHOUT the legacy 256 MiB window truncation, and locate the primary kernel bank.
    let mut plan = KernelMemoryPlan::empty();
    plan.source = MemoryPlanSource::DtbValidatedBank;
    plan.kernel_start = kernel_start;
    plan.kernel_end = kernel_end;
    plan.dtb_start = if dtb_size > 0 { dtb_ptr } else { 0 };
    plan.dtb_end = if dtb_size > 0 { dtb_end } else { 0 };
    plan.fb_start = fb_start;
    plan.fb_end = fb_end;

    let mut chosen: Option<(usize, usize)> = None;
    let mut raw_dtb_sum: u64 = 0;
    let mut i = 0;
    while i < inv.ram_bank_count && i < MAX_MEMORY_ZONES {
        let b = inv.ram_banks[i];
        let b_end = b.end().ok_or(MemoryPlanError::AddressOverflow)?;
        if b.size == 0 {
            return Err(MemoryPlanError::EmptyMemoryBanks);
        }
        raw_dtb_sum = raw_dtb_sum.saturating_add(b.size);

        // Align bank inward to exact 16 KiB boundaries.
        let aligned_base64 = align_up_16k_u64(b.base).ok_or(MemoryPlanError::AddressOverflow)?;
        let aligned_end64 = align_down_16k_u64(b_end);
        if aligned_base64 < aligned_end64 {
            let z_base = usize::try_from(aligned_base64).map_err(|_| MemoryPlanError::AddressOverflow)?;
            let z_end = usize::try_from(aligned_end64).map_err(|_| MemoryPlanError::AddressOverflow)?;
            let z_size = z_end.saturating_sub(z_base);
            if z_size > 0 && plan.zone_count < MAX_MEMORY_ZONES {
                let k_s = kernel_start as u64;
                let k_e = kernel_end as u64;
                let has_kernel = k_s >= aligned_base64 && k_e <= aligned_end64;
                if has_kernel && chosen.is_none() {
                    chosen = Some((z_base, z_end));
                }
                plan.zones[plan.zone_count] = MemoryZonePlan {
                    base: z_base,
                    size: z_size,
                    dtb_bank_index: i,
                    contains_kernel: has_kernel,
                    bootstrap_capped_size: core::cmp::min(z_size, MAX_BOOTSTRAP_DRAM_WINDOW_BYTES),
                };
                plan.zone_count += 1;
            }
        }
        i += 1;
    }

    let (win_base, win_end) = chosen.ok_or(MemoryPlanError::KernelOutsideValidatedBanks)?;
    if kernel_end > win_end || win_end <= win_base {
        return Err(MemoryPlanError::InsufficientAlignedRam);
    }

    plan.selected_bank = PhysicalRange64 {
        base: win_base as u64,
        size: (win_end - win_base) as u64,
        no_map: false,
        from_memreserve: false,
    };
    plan.allocator_window = PhysicalMemoryRegion {
        base: win_base,
        size: win_end - win_base,
    };
    let mut dm_base = win_base;
    let mut dm_end = win_end;
    let mut zi = 0;
    while zi < plan.zone_count {
        let z = plan.zones[zi];
        if z.base < dm_base {
            dm_base = z.base;
        }
        if z.end() > dm_end {
            dm_end = z.end();
        }
        zi += 1;
    }
    plan.direct_map_dram_base = dm_base;
    plan.direct_map_dram_end = dm_end;

    // Populate reserved / no-map exclusion tables from validated DTB inventory.
    let mut r_idx = 0;
    while r_idx < inv.reserved_count {
        let r = inv.reserved_regions[r_idx];
        let r_end = r.end().ok_or(MemoryPlanError::AddressOverflow)?;
        if r.size > 0 {
            let entry = PhysicalRange64 {
                base: r.base,
                size: r.size,
                no_map: r.no_map || r.from_memreserve,
                from_memreserve: r.from_memreserve,
            };
            if plan.all_reserved_count < MAX_RESERVED_REGIONS {
                plan.all_reserved_ranges[plan.all_reserved_count] = entry;
                plan.all_reserved_count += 1;
            }
            if entry.no_map {
                if ranges_overlap(
                    r.base,
                    r_end,
                    kernel_start as u64,
                    kernel_end as u64,
                ) {
                    return Err(MemoryPlanError::ReservedRegionOverlapsKernel);
                }
                if plan.no_map_count < MAX_RESERVED_REGIONS {
                    plan.no_map_ranges[plan.no_map_count] = entry;
                    plan.no_map_count += 1;
                }
            }
        }
        r_idx += 1;
    }

    if plan.overlaps_framebuffer(kernel_start as u64, kernel_end as u64) {
        return Err(MemoryPlanError::FramebufferOverlapsKernel);
    }

    compute_plan_accounting(&mut plan, raw_dtb_sum);
    Ok(plan)
}

fn union_clipped_bytes(zones: &[MemoryZonePlan], zone_count: usize, intervals: &[(u64, u64)]) -> u64 {
    let mut total: u64 = 0;
    let mut z_i = 0;
    while z_i < zone_count {
        let z = zones[z_i];
        let zb = z.base as u64;
        let ze = z.end() as u64;
        let mut clipped = [(0u64, 0u64); MAX_RESERVED_REGIONS + 8];
        let mut c_len = 0usize;
        for &(s, e) in intervals {
            let cs = core::cmp::max(s, zb);
            let ce = core::cmp::min(e, ze);
            if cs < ce && c_len < clipped.len() {
                clipped[c_len] = (cs, ce);
                c_len += 1;
            }
        }
        // Insertion sort by interval start
        for i in 1..c_len {
            let key = clipped[i];
            let mut j = i;
            while j > 0 && clipped[j - 1].0 > key.0 {
                clipped[j] = clipped[j - 1];
                j -= 1;
            }
            clipped[j] = key;
        }
        if c_len > 0 {
            let mut cur_s = clipped[0].0;
            let mut cur_e = clipped[0].1;
            for &(s, e) in &clipped[1..c_len] {
                if s <= cur_e {
                    if e > cur_e {
                        cur_e = e;
                    }
                } else {
                    total = total.saturating_add(cur_e - cur_s);
                    cur_s = s;
                    cur_e = e;
                }
            }
            total = total.saturating_add(cur_e - cur_s);
        }
        z_i += 1;
    }
    total
}

fn compute_plan_accounting(plan: &mut KernelMemoryPlan, raw_dtb_sum: u64) {
    let mut zone_sum: u64 = 0;
    for i in 0..plan.zone_count {
        zone_sum = zone_sum.saturating_add(plan.zones[i].size as u64);
    }

    let mut no_map_ivs = [(0u64, 0u64); MAX_RESERVED_REGIONS];
    for i in 0..plan.no_map_count {
        let r = plan.no_map_ranges[i];
        no_map_ivs[i] = (r.base, r.base.saturating_add(r.size));
    }

    let mut res_ivs = [(0u64, 0u64); MAX_RESERVED_REGIONS];
    for i in 0..plan.all_reserved_count {
        let r = plan.all_reserved_ranges[i];
        res_ivs[i] = (r.base, r.base.saturating_add(r.size));
    }

    let mut total_ex = [(0u64, 0u64); MAX_RESERVED_REGIONS + 6];
    let mut tex_len = 0usize;
    for i in 0..plan.all_reserved_count {
        let r = plan.all_reserved_ranges[i];
        total_ex[tex_len] = (r.base, r.base.saturating_add(r.size));
        tex_len += 1;
    }
    let mut kern_ivs = [(0u64, 0u64); 2];
    let mut kern_len = 0usize;
    if plan.kernel_end > plan.kernel_start {
        kern_ivs[0] = (plan.kernel_start as u64, plan.kernel_end as u64);
        kern_len = 1;
        total_ex[tex_len] = kern_ivs[0];
        tex_len += 1;
    }
    if plan.dtb_end > plan.dtb_start {
        total_ex[tex_len] = (plan.dtb_start as u64, plan.dtb_end as u64);
        tex_len += 1;
    }
    let mut fb_ivs = [(0u64, 0u64); 1];
    let mut fb_len = 0usize;
    if plan.fb_end > plan.fb_start {
        fb_ivs[0] = (plan.fb_start as u64, plan.fb_end as u64);
        fb_len = 1;
        total_ex[tex_len] = fb_ivs[0];
        tex_len += 1;
    }

    let no_map_bytes = union_clipped_bytes(&plan.zones, plan.zone_count, &no_map_ivs[..plan.no_map_count]);
    let reserved_bytes = union_clipped_bytes(&plan.zones, plan.zone_count, &res_ivs[..plan.all_reserved_count]);
    let kernel_bytes = union_clipped_bytes(&plan.zones, plan.zone_count, &kern_ivs[..kern_len]);
    let fb_bytes = union_clipped_bytes(&plan.zones, plan.zone_count, &fb_ivs[..fb_len]);
    let total_excluded = union_clipped_bytes(&plan.zones, plan.zone_count, &total_ex[..tex_len]);
    let allocatable = zone_sum.saturating_sub(total_excluded);

    plan.accounting = MemoryAccounting {
        installed_ram_bytes: raw_dtb_sum,
        dtb_described_bytes: raw_dtb_sum,
        reserved_bytes,
        no_map_bytes,
        kernel_reserved_bytes: kernel_bytes,
        fb_reserved_bytes: fb_bytes,
        bootstrap_meta_bytes: 0,
        allocatable_bytes: allocatable,
        allocated_bytes: 0,
        free_bytes: allocatable,
    };
}

/// Builds a conservative, self-consistent fallback `KernelMemoryPlan` matched to the running
/// kernel image base when DTB `/memory` discovery is absent, placeholder, malformed, or
/// contradictory. Allocator bounds strictly equal direct-map bounds and never span SM7150
/// `hyp_region@85700000`+.
pub fn build_conservative_fallback_plan(
    source: MemoryPlanSource,
    inv_opt: Option<&DtbInventory>,
    kernel_start: usize,
    kernel_end: usize,
    dtb_ptr: usize,
    dtb_size: usize,
    fb_span: Option<(usize, usize)>,
) -> KernelMemoryPlan {
    let (fb_base, fb_end) = match fb_span {
        Some((b, s)) if s > 0 => (b, b.saturating_add(s)),
        Some((b, _)) => (b, b),
        None => (0, 0),
    };

    let (base, min_size) = if kernel_start >= FALLBACK_HIGH_DRAM_BASE {
        (FALLBACK_HIGH_DRAM_BASE, FALLBACK_HIGH_DRAM_SIZE)
    } else {
        (FALLBACK_LOW_DRAM_BASE, FALLBACK_LOW_DRAM_SIZE)
    };
    let k_end_aligned = align_up_16k(kernel_end).unwrap_or(kernel_end);
    let win_end = core::cmp::max(
        base.saturating_add(min_size),
        align_up_16k(k_end_aligned.saturating_add(2 * 1024 * 1024)).unwrap_or(base + min_size),
    );
    // Keep high-DRAM fallback strictly below SM7150 hypervisor carveout (`0x8570_0000`) unless kernel itself extends past it.
    let bounded_end = if base >= FALLBACK_HIGH_DRAM_BASE && win_end > 0x8570_0000 && k_end_aligned <= 0x8570_0000 {
        0x8570_0000
    } else {
        win_end
    };
    let safe_size = align_down_16k(bounded_end.saturating_sub(base));

    let mut plan = KernelMemoryPlan::empty();
    plan.source = source;
    plan.selected_bank = PhysicalRange64 {
        base: base as u64,
        size: safe_size as u64,
        no_map: false,
        from_memreserve: false,
    };
    plan.allocator_window = PhysicalMemoryRegion {
        base,
        size: safe_size,
    };
    plan.direct_map_dram_base = base;
    plan.direct_map_dram_end = base.saturating_add(safe_size);
    plan.zones[0] = MemoryZonePlan {
        base,
        size: safe_size,
        dtb_bank_index: 0,
        contains_kernel: true,
        bootstrap_capped_size: core::cmp::min(safe_size, MAX_BOOTSTRAP_DRAM_WINDOW_BYTES),
    };
    plan.zone_count = 1;
    plan.kernel_start = kernel_start;
    plan.kernel_end = kernel_end;
    plan.dtb_start = if dtb_size > 0 { dtb_ptr } else { 0 };
    plan.dtb_end = if dtb_size > 0 {
        dtb_ptr.saturating_add(dtb_size)
    } else {
        0
    };
    plan.fb_start = fb_base;
    plan.fb_end = fb_end;

    // Even in fallback mode, honor any valid `/memreserve/` or `/reserved-memory/` already parsed!
    if let Some(inv) = inv_opt {
        let mut r_idx = 0;
        while r_idx < inv.reserved_count {
            let r = inv.reserved_regions[r_idx];
            if r.size > 0 && r.end().is_some() {
                let entry = PhysicalRange64 {
                    base: r.base,
                    size: r.size,
                    no_map: r.no_map || r.from_memreserve,
                    from_memreserve: r.from_memreserve,
                };
                if plan.all_reserved_count < MAX_RESERVED_REGIONS {
                    plan.all_reserved_ranges[plan.all_reserved_count] = entry;
                    plan.all_reserved_count += 1;
                }
                if entry.no_map && plan.no_map_count < MAX_RESERVED_REGIONS {
                    plan.no_map_ranges[plan.no_map_count] = entry;
                    plan.no_map_count += 1;
                }
            }
            r_idx += 1;
        }
    }

    compute_plan_accounting(&mut plan, safe_size as u64);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_dtb::{DtbParser, DtbRamBank, DtbReservedRegion, RamDiscoveryStatus};

    fn make_base_hanoip_bank_inv() -> DtbInventory {
        let mut inv = DtbInventory::empty();
        inv.ram_status = RamDiscoveryStatus::Populated;
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 0x8000_0000, // 2 GiB bank starting at 0x8000_0000
        };
        inv.ram_bank_count = 1;
        inv.total_ram_bytes = 0x8000_0000;
        inv
    }

    #[test]
    fn test_plan_derives_bounds_from_validated_bank_never_exceeds_bank() {
        let mut inv = DtbInventory::empty();
        inv.ram_status = RamDiscoveryStatus::Populated;
        // Small 64 MiB bank starting at 0x8000_0000 -> window MUST clamp to 64 MiB, NOT 256 MiB or 128 MiB!
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 64 * 1024 * 1024,
        };
        inv.ram_bank_count = 1;

        let plan = try_build_dtb_memory_plan(
            &inv,
            0x8008_0000,
            0x8040_0000,
            0x81F0_0000,
            0x5_4000,
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        )
        .expect("Valid 64 MiB bank must succeed");

        assert_eq!(plan.allocator_window.base, 0x8000_0000);
        assert_eq!(plan.allocator_window.size, 64 * 1024 * 1024);
        assert!(plan.direct_map_covers_allocator());
        assert_eq!(plan.direct_map_dram_base, 0x8000_0000);
        assert_eq!(plan.direct_map_dram_end, 0x8400_0000);
        assert!(plan.can_use_block_32m(0x8200_0000, 0x8008_0000, 0x8018_0000));
        assert!(!plan.can_use_block_32m(0x8400_0000, 0x8008_0000, 0x8018_0000));
    }

    #[test]
    fn test_unaligned_ram_bank_aligns_inward_to_16k() {
        let mut inv = DtbInventory::empty();
        inv.ram_status = RamDiscoveryStatus::Populated;
        // Misaligned start (+4 KiB) and tail (+8 KiB) around 0x8000_0000 .. 0x8200_2000
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_1000,
            size: 0x0200_2000, // ends at 0x8200_3000 -> aligned inward to 0x8000_4000 .. 0x8200_0000
        };
        inv.ram_bank_count = 1;

        let plan = try_build_dtb_memory_plan(
            &inv,
            0x8008_0000,
            0x8020_0000,
            0,
            0,
            None,
        )
        .expect("Inward aligned bank should succeed");

        assert_eq!(plan.allocator_window.base, 0x8000_4000);
        assert_eq!(plan.allocator_window_end(), 0x8200_0000);
        assert_eq!(plan.allocator_window.base % PAGE_SIZE_16K, 0);
        assert_eq!(plan.allocator_window.size % PAGE_SIZE_16K, 0);
        assert!(plan.direct_map_covers_allocator());
        // Cannot use a 32 MiB block when base is 0x8000_4000 or when kernel text/rodata overlaps!
        assert!(!plan.can_use_block_32m(0x8000_0000, 0x8008_0000, 0x8010_0000));
    }

    #[test]
    fn test_real_hanoip_dtb_with_sm7150_bank_excludes_all_nomap_and_splits_32m_blocks() {
        let dtb = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let mut inv = DtbParser::from_bytes(dtb).unwrap().discover_inventory().unwrap();
        // Inject SM7150 bootloader `/memory` bank (`reg` is empty in pre-DTBO hanoip.dtb)
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 0x1_0000_0000, // 4 GiB
        };
        inv.ram_bank_count = 1;
        inv.ram_status = RamDiscoveryStatus::Populated;

        let text_start = 0x8008_0000;
        let rodata_end = 0x8018_0000;
        let kernel_end = 0x8040_0000;
        let plan = try_build_dtb_memory_plan(
            &inv,
            text_start,
            kernel_end,
            0x81F0_0000,
            dtb.len(),
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        )
        .expect("SM7150 hanoip.dtb plan must build");

        assert_eq!(plan.allocator_window.base, 0x8000_0000);
        assert_eq!(plan.allocator_window.size, 0x1_0000_0000);
        assert_eq!(plan.zone_count, 1);
        assert_eq!(plan.zones[0].size, 0x1_0000_0000);
        assert!(plan.accounting.allocatable_bytes < 0x1_0000_0000);
        assert!(plan.direct_map_covers_allocator());

        // Block 0 (0x8000_0000..0x8200_0000): holds kernel text/rodata -> MUST split for W^X!
        assert!(!plan.can_use_block_32m(0x8000_0000, text_start, rodata_end));
        // Block 1 (0x8200_0000..0x8400_0000): completely free of holes & W^X -> safe for 32M block!
        assert!(plan.can_use_block_32m(0x8200_0000, text_start, rodata_end));
        assert!(plan.should_direct_map_dram_page_16k(0x83FF_C000));

        // Block 2 (0x8400_0000..0x8600_0000): crossed by hyp_region@85700000, xbl_aop_mem@85e00000, sec_apps@85fff000!
        // MUST NEVER be mapped as a 32 MiB block, NOR as a 2 MiB block over 0x8560_0000..0x8580_0000!
        assert!(!plan.can_use_block_32m(0x8400_0000, text_start, rodata_end));
        assert!(plan.can_use_bootstrap_block_2m(0x8540_0000));
        assert!(!plan.can_use_bootstrap_block_2m(0x8560_0000));
        // 0x856F_C000 is before hyp_region -> mapped; 0x8570_0000..0x85D0_0000 -> MUST NOT be mapped!
        assert!(plan.should_direct_map_dram_page_16k(0x856F_C000));
        assert!(!plan.should_direct_map_dram_page_16k(0x8570_0000));
        assert!(!plan.should_direct_map_dram_page_16k(0x85CF_C000));
        // Unaligned 4 KiB sec_apps_region@85fff000 poisons the entire enclosing 16 KiB frame 0x85FFC000!
        assert!(!plan.should_direct_map_dram_page_16k(0x85FF_C000));
        assert!(!plan.should_bootstrap_map_dram_page_4k(0x85FF_F000));
        // Block 3+ (0x8600_0000..0x8A30_0000): smem + removed_region -> MUST remain UNMAPPED!
        assert!(!plan.can_use_block_32m(0x8600_0000, text_start, rodata_end));
        assert!(!plan.should_direct_map_dram_page_16k(0x8600_0000));
        assert!(!plan.should_direct_map_dram_page_16k(0x87FF_C000));
        // Gap 0x8A30_0000..0x8AB0_0000 between removed_region and camera_region is non-no-map DRAM!
        assert!(!plan.can_use_block_32m(0x8A00_0000, text_start, rodata_end));
        assert!(plan.should_direct_map_dram_page_16k(0x8A30_0000));
        assert!(!plan.should_direct_map_dram_page_16k(0x8AB0_0000));

        // Framebuffer 0x9C00_0000..0x9E00_0000: hole-free in hanoip.dtb, disjoint from Normal WB 0x8000_0000..0x9000_0000
        assert!(plan.can_use_fb_block_32m(HANOIP_FB_PHYS_BASE));

        // Future DMA range validation rejects kernel, DTB, FB, no-map, unmapped > window!
        assert!(plan.validate_kernel_accessible_range(0x8200_0000, 16384).is_ok());
        assert!(plan.validate_kernel_accessible_range(0x8008_0000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x81F0_0000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x8570_0000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x85FF_F000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x8600_0000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x1_9000_0000, 4096).is_err());
        assert!(plan.validate_kernel_accessible_range(0x9C00_0000, 4096).is_err());
    }

    #[test]
    fn test_memreserve_and_fb_nomap_hole_prevent_large_blocks() {
        let mut inv = make_base_hanoip_bank_inv();
        // Inject a /memreserve/ right inside otherwise-clean 0x8200_0000..0x8400_0000
        let mut mr = DtbReservedRegion::empty();
        mr.base = 0x8310_0000;
        mr.size = 0x2_0000;
        mr.no_map = true;
        mr.from_memreserve = true;
        inv.reserved_regions[0] = mr;

        // Inject a no-map inside framebuffer tail 0x9DE0_0000..0x9DF0_0000
        let mut fb_hole = DtbReservedRegion::empty();
        fb_hole.base = 0x9DE0_0000;
        fb_hole.size = 0x10_0000;
        fb_hole.no_map = true;
        inv.reserved_regions[1] = fb_hole;
        inv.reserved_count = 2;

        let plan = try_build_dtb_memory_plan(
            &inv,
            0x8008_0000,
            0x8020_0000,
            0,
            0,
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        )
        .unwrap();

        assert!(!plan.can_use_block_32m(0x8200_0000, 0x8008_0000, 0x8010_0000));
        assert!(plan.should_direct_map_dram_page_16k(0x830F_C000));
        assert!(!plan.should_direct_map_dram_page_16k(0x8310_0000));
        assert!(plan.should_direct_map_dram_page_16k(0x8312_0000));
        // Framebuffer 32 MiB block must ALSO be disallowed because of 0x9DE0_0000 no-map hole!
        assert!(!plan.can_use_fb_block_32m(HANOIP_FB_PHYS_BASE));
        assert!(plan.can_use_fb_block_2m(HANOIP_FB_PHYS_BASE));
        assert!(!plan.can_use_fb_block_2m(0x9DE0_0000));
    }

    #[test]
    fn test_rejects_contradictory_overflowing_and_overlapping_kernel_plans() {
        // 1. Kernel outside DTB RAM bank
        let mut inv = DtbInventory::empty();
        inv.ram_banks[0] = DtbRamBank {
            base: 0x4000_0000,
            size: 0x2000_0000,
        };
        inv.ram_bank_count = 1;
        assert_eq!(
            try_build_dtb_memory_plan(&inv, 0x8008_0000, 0x8020_0000, 0, 0, None).unwrap_err(),
            MemoryPlanError::KernelOutsideValidatedBanks
        );

        // 2. Arithmetic overflow in bank
        let mut inv_ovf = DtbInventory::empty();
        inv_ovf.ram_banks[0] = DtbRamBank {
            base: u64::MAX - 0x4000,
            size: 0x1_0000,
        };
        inv_ovf.ram_bank_count = 1;
        assert_eq!(
            try_build_dtb_memory_plan(&inv_ovf, 0x8008_0000, 0x8020_0000, 0, 0, None).unwrap_err(),
            MemoryPlanError::AddressOverflow
        );

        // 3. Reserved no-map overlapping kernel image
        let mut inv_k = make_base_hanoip_bank_inv();
        inv_k.reserved_regions[0] = DtbReservedRegion {
            base: 0x8010_0000,
            size: 0x1_0000,
            no_map: true,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv_k.reserved_count = 1;
        assert_eq!(
            try_build_dtb_memory_plan(&inv_k, 0x8008_0000, 0x8020_0000, 0, 0, None).unwrap_err(),
            MemoryPlanError::ReservedRegionOverlapsKernel
        );

        // 4. Invalid / inverted kernel range
        assert_eq!(
            try_build_dtb_memory_plan(&inv_k, 0x8020_0000, 0x8008_0000, 0, 0, None).unwrap_err(),
            MemoryPlanError::InvalidKernelRange
        );

        // 5. Fallback keeps allocator & direct-map consistent and below hyp_region@85700000
        let fb_high = build_conservative_fallback_plan(
            MemoryPlanSource::FallbackNoDtb,
            None,
            0x8008_0000,
            0x8030_0000,
            0,
            0,
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        );
        assert!(fb_high.direct_map_covers_allocator());
        assert_eq!(fb_high.allocator_window.base, 0x8000_0000);
        assert!(fb_high.allocator_window_end() <= 0x8570_0000);

        let fb_low = build_conservative_fallback_plan(
            MemoryPlanSource::FallbackNoDtb,
            None,
            0x4008_0000,
            0x4030_0000,
            0,
            0,
            None,
        );
        assert!(fb_low.direct_map_covers_allocator());
        assert_eq!(fb_low.allocator_window.base, 0x4000_0000);
        assert_eq!(fb_low.allocator_window.size, 32 * 1024 * 1024);
    }
}

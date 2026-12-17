//! Kernel Heap Allocator for IndK Microkernel (`M2` Recovered)
//!
//! Features:
//! - Multi-region coalescing free-list allocator supporting discontiguous physical backing regions (`MAX_HEAP_REGIONS = 64`)
//! - Arbitrary power-of-2 `Layout::align()` support (`16 B` .. `64 KiB+`) with prefix-splitting & 16-byte metadata backtag
//! - Dynamic growth up to configurable ceiling (`DEFAULT_HEAP_CEILING_BYTES`) without recursive lock inversion
//! - Double-free, invalid-pointer, integer-overflow, zero-sized-layout, and exhaustion resilience

use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use crate::sync::{held_ranks_mask, LockRank, Spinlock};

pub const DEFAULT_HEAP_SIZE: usize = 1024 * 1024; // 1 MiB bootstrap kernel heap
pub const DEFAULT_HEAP_CEILING_BYTES: usize = 32 * 1024 * 1024; // 32 MiB ceiling inside managed RAM
pub const MAX_HEAP_REGIONS: usize = 64;

const HEAP_MAGIC_ALLOC: u32 = 0x4841_5041; // "HAPA"
const HEAP_MAGIC_FREE: u32 = 0x4846_5245;  // "HFRE"
const PTR_BACKTAG_MAGIC: u64 = 0x424B_5447_494E_444B; // "BKTGINDK"

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeapError {
    InvalidPointer,
    InvalidLayout,
    CorruptHeader,
    DoubleFree,
    CapacityExhausted,
}

#[repr(C, align(16))]
struct BlockHeader {
    magic: u32,
    region_idx: u16,
    is_free: bool,
    size: usize, // Bytes from end of this BlockHeader to end of block (includes alignment padding + usable)
    next: *mut BlockHeader,
    prev: *mut BlockHeader,
}

const HDR_SIZE: usize = core::mem::size_of::<BlockHeader>(); // 32 bytes (multiple of 16)
const BACKTAG_BYTES: usize = 16; // [user_ptr - 16] = PTR_BACKTAG_MAGIC, [user_ptr - 8] = header ptr

#[derive(Clone, Copy)]
struct HeapRegion {
    active: bool,
    start: usize,
    size: usize,
    head: *mut BlockHeader,
}

impl HeapRegion {
    const fn empty() -> Self {
        Self {
            active: false,
            start: 0,
            size: 0,
            head: ptr::null_mut(),
        }
    }
}

#[inline(always)]
const fn align_up(val: usize, align: usize) -> Option<usize> {
    if align == 0 || !align.is_power_of_two() {
        return None;
    }
    let mask = align - 1;
    match val.checked_add(mask) {
        Some(sum) => Some(sum & !mask),
        None => None,
    }
}

/// Optional callback invoked WITHOUT holding `HEAP` lock to obtain an additional backing region
/// `(virt_or_phys_start, region_byte_size)` for `needed_bytes`.
pub type HeapGrowFn = fn(usize) -> Option<(usize, usize)>;

pub struct HeapAllocatorInner {
    regions: [HeapRegion; MAX_HEAP_REGIONS],
    region_count: usize,
    total_capacity: usize,
    ceiling_bytes: usize,
    used_bytes: usize,
    alloc_count: usize,
    dealloc_count: usize,
    growth_count: usize,
    alloc_failures: usize,
    invalid_frees: usize,
    double_free_count: usize,
    higher_half_shifted: bool,
    grow_fn: Option<HeapGrowFn>,
}

unsafe impl Send for HeapAllocatorInner {}

impl HeapAllocatorInner {
    pub const fn empty() -> Self {
        Self {
            regions: [HeapRegion::empty(); MAX_HEAP_REGIONS],
            region_count: 0,
            total_capacity: 0,
            ceiling_bytes: DEFAULT_HEAP_CEILING_BYTES,
            used_bytes: 0,
            alloc_count: 0,
            dealloc_count: 0,
            growth_count: 0,
            alloc_failures: 0,
            invalid_frees: 0,
            double_free_count: 0,
            higher_half_shifted: false,
            grow_fn: None,
        }
    }

    /// Initializes the heap with its primary bootstrap arena (clearing any prior test state).
    pub unsafe fn init(&mut self, start: usize, size: usize) {
        self.regions = [HeapRegion::empty(); MAX_HEAP_REGIONS];
        self.region_count = 0;
        self.total_capacity = 0;
        self.used_bytes = 0;
        self.alloc_count = 0;
        self.dealloc_count = 0;
        self.growth_count = 0;
        self.alloc_failures = 0;
        self.invalid_frees = 0;
        self.double_free_count = 0;
        self.higher_half_shifted = start >= crate::mm::address_space::PHYS_DIRECT_MAP;
        let _ = self.add_region(start, size);
    }

    pub fn set_ceiling_bytes(&mut self, ceiling: usize) {
        self.ceiling_bytes = ceiling.max(self.total_capacity);
    }

    pub fn ceiling_bytes(&self) -> usize {
        self.ceiling_bytes
    }

    pub fn set_grow_fn(&mut self, grow: Option<HeapGrowFn>) {
        self.grow_fn = grow;
    }

    pub fn is_higher_half(&self) -> bool {
        self.higher_half_shifted
    }

    pub fn region_count(&self) -> usize {
        self.region_count
    }

    pub fn total_capacity(&self) -> usize {
        self.total_capacity
    }

    pub fn growth_count(&self) -> usize {
        self.growth_count
    }

    pub fn alloc_failures(&self) -> usize {
        self.alloc_failures
    }

    pub fn invalid_frees(&self) -> usize {
        self.invalid_frees
    }

    pub fn double_free_count(&self) -> usize {
        self.double_free_count
    }

    /// Appends a discontiguous memory region `[start, start + size)` into the kernel heap.
    /// Rejects overlaps with existing regions, integer overflow, and ceiling violations.
    pub unsafe fn add_region(&mut self, start: usize, size: usize) -> Result<usize, HeapError> {
        if self.region_count >= MAX_HEAP_REGIONS {
            return Err(HeapError::CapacityExhausted);
        }
        let aligned_start = align_up(start, 16).ok_or(HeapError::InvalidLayout)?;
        let raw_end = start.checked_add(size).ok_or(HeapError::InvalidLayout)?;
        let aligned_end = raw_end & !15;
        let effective_size = aligned_end.saturating_sub(aligned_start);

        if effective_size <= HDR_SIZE + BACKTAG_BYTES + 16 {
            return Err(HeapError::InvalidLayout);
        }
        if self.total_capacity.checked_add(effective_size).is_none_or(|t| t > self.ceiling_bytes) {
            return Err(HeapError::CapacityExhausted);
        }

        for r in self.regions.iter().take(self.region_count) {
            if !r.active {
                continue;
            }
            let r_end = r.start + r.size;
            if aligned_start < r_end && aligned_end > r.start {
                return Err(HeapError::InvalidLayout);
            }
        }

        let reg_idx = self.region_count;
        let blk = aligned_start as *mut BlockHeader;
        (*blk).magic = HEAP_MAGIC_FREE;
        (*blk).region_idx = reg_idx as u16;
        (*blk).is_free = true;
        (*blk).size = effective_size - HDR_SIZE;
        (*blk).next = ptr::null_mut();
        (*blk).prev = ptr::null_mut();

        self.regions[reg_idx] = HeapRegion {
            active: true,
            start: aligned_start,
            size: effective_size,
            head: blk,
        };
        self.region_count += 1;
        self.total_capacity += effective_size;
        if self.region_count > 1 {
            self.growth_count += 1;
        }
        Ok(reg_idx)
    }

    pub fn alloc(&mut self, layout: Layout) -> *mut u8 {
        if !layout.align().is_power_of_two() {
            self.alloc_failures += 1;
            return ptr::null_mut();
        }
        if layout.size() == 0 {
            return layout.align() as *mut u8;
        }
        let Some(req_size) = align_up(layout.size(), 16) else {
            self.alloc_failures += 1;
            return ptr::null_mut();
        };
        if req_size > self.ceiling_bytes {
            self.alloc_failures += 1;
            return ptr::null_mut();
        }
        let req_align = layout.align().max(16);

        for r_idx in 0..self.region_count {
            let mut curr = self.regions[r_idx].head;
            while !curr.is_null() {
                // SAFETY: `curr` points inside an initialized `HeapRegion` owned by `self`.
                unsafe {
                    if (*curr).is_free && (*curr).magic == HEAP_MAGIC_FREE {
                        let b_addr = curr as usize;
                        let Some(b_end) = b_addr.checked_add(HDR_SIZE).and_then(|v| v.checked_add((*curr).size)) else {
                            curr = (*curr).next;
                            continue;
                        };
                        let Some(after_hdr_tag) = b_addr.checked_add(HDR_SIZE + BACKTAG_BYTES) else {
                            curr = (*curr).next;
                            continue;
                        };
                        let Some(user_addr) = align_up(after_hdr_tag, req_align) else {
                            curr = (*curr).next;
                            continue;
                        };
                        let Some(alloc_end) = user_addr.checked_add(req_size) else {
                            curr = (*curr).next;
                            continue;
                        };

                        if alloc_end <= b_end {
                            // If alignment skipped a large prefix (>= HDR_SIZE + BACKTAG_BYTES + 16), split leading prefix cleanly
                            let mut alloc_blk = curr;
                            let target_hdr_addr = user_addr - BACKTAG_BYTES - HDR_SIZE;
                            if target_hdr_addr >= b_addr + HDR_SIZE + BACKTAG_BYTES + 16 {
                                let mid_blk = target_hdr_addr as *mut BlockHeader;
                                let orig_next = (*curr).next;
                                (*curr).size = target_hdr_addr - (b_addr + HDR_SIZE);
                                (*curr).next = mid_blk;

                                (*mid_blk).magic = HEAP_MAGIC_FREE;
                                (*mid_blk).region_idx = (*curr).region_idx;
                                (*mid_blk).is_free = true;
                                (*mid_blk).size = b_end - (target_hdr_addr + HDR_SIZE);
                                (*mid_blk).prev = curr;
                                (*mid_blk).next = orig_next;
                                if !orig_next.is_null() {
                                    (*orig_next).prev = mid_blk;
                                }
                                alloc_blk = mid_blk;
                            }

                            let alloc_hdr_addr = alloc_blk as usize;
                            let blk_end = alloc_hdr_addr + HDR_SIZE + (*alloc_blk).size;
                            let trailing = blk_end - alloc_end;
                            if trailing >= HDR_SIZE + BACKTAG_BYTES + 16 {
                                let tail_blk = alloc_end as *mut BlockHeader;
                                (*tail_blk).magic = HEAP_MAGIC_FREE;
                                (*tail_blk).region_idx = (*alloc_blk).region_idx;
                                (*tail_blk).is_free = true;
                                (*tail_blk).size = trailing - HDR_SIZE;
                                (*tail_blk).next = (*alloc_blk).next;
                                (*tail_blk).prev = alloc_blk;
                                if !(*alloc_blk).next.is_null() {
                                    (*(*alloc_blk).next).prev = tail_blk;
                                }
                                (*alloc_blk).next = tail_blk;
                                (*alloc_blk).size = alloc_end - (alloc_hdr_addr + HDR_SIZE);
                            }

                            (*alloc_blk).magic = HEAP_MAGIC_ALLOC;
                            (*alloc_blk).is_free = false;
                            let user_ptr = user_addr as *mut u8;
                            // Write 16-byte backtag directly preceding `user_ptr`: `[tag, hdr_ptr]`.
                            let meta_slot = (user_addr - BACKTAG_BYTES) as *mut usize;
                            meta_slot.write(PTR_BACKTAG_MAGIC as usize);
                            meta_slot.add(1).write(alloc_hdr_addr);

                            self.used_bytes += HDR_SIZE + (*alloc_blk).size;
                            self.alloc_count += 1;
                            return user_ptr;
                        }
                    }
                    curr = (*curr).next;
                }
            }
        }

        ptr::null_mut()
    }

    pub fn try_dealloc_checked(&mut self, ptr: *mut u8, layout: Layout) -> Result<(), HeapError> {
        if ptr.is_null() || layout.size() == 0 {
            return Ok(());
        }
        let user_addr = ptr as usize;
        let mut hdr_opt: Option<(usize, *mut BlockHeader)> = None;

        for (idx, r) in self.regions.iter().take(self.region_count).enumerate() {
            if !r.active {
                continue;
            }
            if user_addr >= r.start + HDR_SIZE + BACKTAG_BYTES && user_addr < r.start + r.size {
                // SAFETY: `user_addr` lies strictly inside `r` >= HDR_SIZE + BACKTAG_BYTES above `r.start`.
                let meta_slot = (user_addr - BACKTAG_BYTES) as *const usize;
                let tag = unsafe { meta_slot.read() };
                if tag != PTR_BACKTAG_MAGIC as usize {
                    self.invalid_frees += 1;
                    return Err(HeapError::InvalidPointer);
                }
                let mut hdr_addr = unsafe { meta_slot.add(1).read() };
                if self.higher_half_shifted && hdr_addr < crate::mm::address_space::PHYS_DIRECT_MAP {
                    hdr_addr = hdr_addr.saturating_add(crate::mm::address_space::PHYS_DIRECT_MAP);
                }
                if hdr_addr < r.start || hdr_addr >= user_addr || (hdr_addr & 15) != 0 {
                    self.invalid_frees += 1;
                    return Err(HeapError::InvalidPointer);
                }
                hdr_opt = Some((idx, hdr_addr as *mut BlockHeader));
                break;
            }
        }

        let Some((reg_idx, hdr)) = hdr_opt else {
            self.invalid_frees += 1;
            return Err(HeapError::InvalidPointer);
        };

        unsafe {
            if (*hdr).region_idx as usize != reg_idx {
                self.invalid_frees += 1;
                return Err(HeapError::CorruptHeader);
            }
            if (*hdr).magic == HEAP_MAGIC_FREE || (*hdr).is_free {
                self.double_free_count += 1;
                return Err(HeapError::DoubleFree);
            }
            if (*hdr).magic != HEAP_MAGIC_ALLOC {
                self.invalid_frees += 1;
                return Err(HeapError::CorruptHeader);
            }

            (*hdr).magic = HEAP_MAGIC_FREE;
            (*hdr).is_free = true;
            self.used_bytes = self.used_bytes.saturating_sub(HDR_SIZE + (*hdr).size);
            self.dealloc_count += 1;

            // Coalesce with next block within the SAME region
            let next = (*hdr).next;
            if !next.is_null() && (*next).is_free && (*next).magic == HEAP_MAGIC_FREE {
                (*hdr).size += HDR_SIZE + (*next).size;
                (*hdr).next = (*next).next;
                if !(*next).next.is_null() {
                    (*(*next).next).prev = hdr;
                }
                (*next).magic = 0;
            }

            // Coalesce with prev block within the SAME region
            let prev = (*hdr).prev;
            if !prev.is_null() && (*prev).is_free && (*prev).magic == HEAP_MAGIC_FREE {
                (*prev).size += HDR_SIZE + (*hdr).size;
                (*prev).next = (*hdr).next;
                if !(*hdr).next.is_null() {
                    (*(*hdr).next).prev = prev;
                }
                (*hdr).magic = 0;
            }
        }
        Ok(())
    }

    pub fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        if let Err(HeapError::DoubleFree) = self.try_dealloc_checked(ptr, layout) {
            panic!("INV-MEM-003 VIOLATION: Double-free detected on kernel heap at 0x{:08x}!", ptr as usize);
        }
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn free_bytes(&self) -> usize {
        self.total_capacity.saturating_sub(self.used_bytes)
    }

    pub fn alloc_count(&self) -> usize {
        self.alloc_count
    }

    pub fn dealloc_count(&self) -> usize {
        self.dealloc_count
    }

    /// Shifts all region descriptors and intra-region doubly linked lists into `TTBR1_EL1` direct map.
    pub unsafe fn shift_to_higher_half(&mut self) {
        let base_off = crate::mm::address_space::PHYS_DIRECT_MAP;
        for r in self.regions.iter_mut().take(self.region_count) {
            if !r.active {
                continue;
            }
            if r.start < base_off {
                r.start += base_off;
            }
            if !r.head.is_null() && (r.head as usize) < base_off {
                r.head = ((r.head as usize) + base_off) as *mut BlockHeader;
            }
            let mut curr = r.head;
            while !curr.is_null() {
                if !(*curr).next.is_null() && ((*curr).next as usize) < base_off {
                    (*curr).next = (((*curr).next as usize) + base_off) as *mut BlockHeader;
                }
                if !(*curr).prev.is_null() && ((*curr).prev as usize) < base_off {
                    (*curr).prev = (((*curr).prev as usize) + base_off) as *mut BlockHeader;
                }
                curr = (*curr).next;
            }
        }
        self.higher_half_shifted = true;
    }

    /// Verifies free-list invariants across every active heap region (test/audit helper).
    pub unsafe fn audit_integrity(&self) -> bool {
        for (idx, r) in self.regions.iter().take(self.region_count).enumerate() {
            if !r.active || r.head.is_null() {
                return false;
            }
            let mut curr = r.head;
            let mut prev = ptr::null_mut();
            let mut covered = 0usize;
            while !curr.is_null() {
                if (*curr).region_idx as usize != idx {
                    return false;
                }
                if (*curr).prev != prev {
                    return false;
                }
                if (*curr).is_free {
                    if (*curr).magic != HEAP_MAGIC_FREE {
                        return false;
                    }
                    if !(*curr).next.is_null() && (*(*curr).next).is_free {
                        return false; // Missed forward coalesce
                    }
                } else if (*curr).magic != HEAP_MAGIC_ALLOC {
                    return false;
                }
                covered += HDR_SIZE + (*curr).size;
                prev = curr;
                curr = (*curr).next;
            }
            if covered != r.size {
                return false;
            }
        }
        true
    }
}

static HEAP_GROW_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Global thread-safe Kernel Heap Allocator
pub struct LockedHeap(Spinlock<HeapAllocatorInner>);

impl LockedHeap {
    pub const fn empty() -> Self {
        Self(Spinlock::new_ranked(
            HeapAllocatorInner::empty(),
            LockRank::Heap,
            true,
        ))
    }

    pub unsafe fn init(&self, start: usize, size: usize) {
        self.0.lock_irqsave().init(start, size);
    }

    pub fn set_grow_fn(&self, grow: Option<HeapGrowFn>) {
        self.0.lock_irqsave().set_grow_fn(grow);
    }

    pub fn set_ceiling_bytes(&self, ceiling: usize) {
        self.0.lock_irqsave().set_ceiling_bytes(ceiling);
    }

    pub unsafe fn add_region(&self, start: usize, size: usize) -> Result<usize, HeapError> {
        self.0.lock_irqsave().add_region(start, size)
    }

    pub unsafe fn shift_to_higher_half(&self) {
        self.0.lock_irqsave().shift_to_higher_half();
    }

    pub fn is_higher_half(&self) -> bool {
        self.0.lock_irqsave().is_higher_half()
    }

    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let h = self.0.lock_irqsave();
        (h.used_bytes(), h.free_bytes(), h.alloc_count(), h.dealloc_count())
    }

    pub fn detailed_stats(&self) -> (usize, usize, usize, usize, usize, usize, usize) {
        let h = self.0.lock_irqsave();
        (
            h.used_bytes(),
            h.total_capacity(),
            h.region_count(),
            h.growth_count(),
            h.alloc_failures(),
            h.double_free_count(),
            h.invalid_frees(),
        )
    }

    pub fn try_dealloc_checked(&self, ptr: *mut u8, layout: Layout) -> Result<(), HeapError> {
        self.0.lock_irqsave().try_dealloc_checked(ptr, layout)
    }

    pub unsafe fn audit_integrity(&self) -> bool {
        self.0.lock_irqsave().audit_integrity()
    }
}

unsafe impl GlobalAlloc for LockedHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // 1. Fast path under Heap lock
        let (ptr_fast, grow_fn, shifted, can_try_grow) = {
            let mut h = self.0.lock_irqsave();
            let p = h.alloc(layout);
            if !p.is_null() {
                return p;
            }
            let gf = h.grow_fn;
            let hi = h.higher_half_shifted;
            let within_ceil = h.total_capacity < h.ceiling_bytes && h.region_count < MAX_HEAP_REGIONS;
            (p, gf, hi, gf.is_some() && within_ceil)
        };
        let _ = (ptr_fast, shifted);

        // 2. Non-recursive, rank-safe growth outside Heap lock (SlabAllocator=12, FrameAllocator=13 < Heap=20)
        if can_try_grow {
            let held = held_ranks_mask();
            // Do not acquire SlabAllocator/FrameAllocator (12..13) if a rank >= 12 lock is already held!
            let safe_rank = (held >> (LockRank::SlabAllocator as u32)) == 0;
            if safe_rank && HEAP_GROW_ACTIVE.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                let req = layout.size().saturating_add(layout.align().max(16)).saturating_add(HDR_SIZE + BACKTAG_BYTES);
                if let Some(grow) = grow_fn {
                    if let Some((reg_start, reg_size)) = grow(req) {
                        let _ = self.0.lock_irqsave().add_region(reg_start, reg_size);
                        let p2 = self.0.lock_irqsave().alloc(layout);
                        HEAP_GROW_ACTIVE.store(false, Ordering::Release);
                        if !p2.is_null() {
                            return p2;
                        }
                    }
                }
                HEAP_GROW_ACTIVE.store(false, Ordering::Release);
            }
        }

        let mut h = self.0.lock_irqsave();
        h.alloc_failures += 1;
        ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.0.lock_irqsave().dealloc(ptr, layout);
    }
}

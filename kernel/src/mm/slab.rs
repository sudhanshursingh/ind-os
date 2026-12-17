//! Sub-Page, 4 KiB Subframe & Slab Allocator for IndK (`M3`)
//! - Removes fixed `MAX_SLAB_FRAMES` bucket caps via dynamically expanding `Vec<SlabPage>`
//! - Routes 4 KiB allocations (`User4K` / `PageTable`) directly through `FRAME_ALLOCATOR`
//!   4 KiB subframe reference counting so parent 16 KiB frames stay pinned until all
//!   subframe references reach zero.

extern crate alloc;
use alloc::vec::Vec;
use crate::mm::frame::{FrameOwner, MemoryError, PhysFrame, PAGE_SIZE};
use crate::mm::FRAME_ALLOCATOR;
use crate::sync::{LockRank, Spinlock};

pub const SLAB_SIZES: [usize; 10] = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 12288];

/// Maximum slots per 16KB page for 32-byte chunks = 16384 / 32 = 512 slots.
/// 512 bits = 8 * u64 words.
pub const MAX_SLOTS_PER_PAGE: usize = 512;
pub const BITMAP_WORDS_PER_PAGE: usize = MAX_SLOTS_PER_PAGE / 64; // 8

/// Execution context policy for memory allocation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocContext {
    /// Normal task/thread context: may lock or spin
    Normal,
    /// Hardware ISR/IRQ context: must never block or cause self-deadlock
    Interrupt,
}

/// A single 16KB frame carved into fixed-size slots with multi-word bitmap
#[derive(Clone, Copy)]
struct SlabPage {
    frame_addr: usize,
    free_bitmap: [u64; BITMAP_WORDS_PER_PAGE], // bit = 1 if free, 0 if allocated
    slots_total: usize,
    slots_free: usize,
}

impl SlabPage {
    fn new(frame_addr: usize, object_size: usize) -> Self {
        let slots_total = PAGE_SIZE / object_size;
        let mut free_bitmap = [0u64; BITMAP_WORDS_PER_PAGE];
        let full_words = slots_total / 64;
        let remainder = slots_total % 64;

        for i in 0..core::cmp::min(full_words, BITMAP_WORDS_PER_PAGE) {
            free_bitmap[i] = !0u64;
        }
        if remainder > 0 && full_words < BITMAP_WORDS_PER_PAGE {
            free_bitmap[full_words] = (1u64 << remainder) - 1;
        }

        Self {
            frame_addr,
            free_bitmap,
            slots_total,
            slots_free: slots_total,
        }
    }

    fn alloc_slot(&mut self, object_size: usize) -> Option<usize> {
        if self.slots_free == 0 {
            return None;
        }

        for word_idx in 0..BITMAP_WORDS_PER_PAGE {
            if self.free_bitmap[word_idx] != 0 {
                let bit_idx = self.free_bitmap[word_idx].trailing_zeros() as usize;
                let slot_idx = (word_idx * 64) + bit_idx;
                if slot_idx >= self.slots_total {
                    return None;
                }

                self.free_bitmap[word_idx] &= !(1u64 << bit_idx);
                self.slots_free -= 1;

                return Some(self.frame_addr + (slot_idx * object_size));
            }
        }

        None
    }

    fn free_slot(&mut self, addr: usize, object_size: usize) -> Result<(), MemoryError> {
        if addr < self.frame_addr || addr >= self.frame_addr + PAGE_SIZE {
            return Err(MemoryError::InvalidFrameAddress(addr));
        }

        let offset = addr - self.frame_addr;
        if offset % object_size != 0 {
            return Err(MemoryError::InvalidFrameAddress(addr));
        }

        let slot_idx = offset / object_size;
        if slot_idx >= self.slots_total {
            return Err(MemoryError::InvalidFrameAddress(addr));
        }

        let word_idx = slot_idx / 64;
        let bit_idx = slot_idx % 64;

        if (self.free_bitmap[word_idx] & (1u64 << bit_idx)) != 0 {
            return Err(MemoryError::DoubleFree(addr));
        }

        self.free_bitmap[word_idx] |= 1u64 << bit_idx;
        self.slots_free += 1;

        Ok(())
    }

    fn contains(&self, addr: usize) -> bool {
        addr >= self.frame_addr && addr < self.frame_addr + PAGE_SIZE
    }
}

/// Slab cache for a specific object size (dynamically scalable across all zones)
pub struct SlabCache {
    pub object_size: usize,
    pages: Vec<SlabPage>,
    pub total_allocations: usize,
    pub total_deallocations: usize,
    pub reclaimed_pages: usize,
}

impl SlabCache {
    pub const fn new(object_size: usize) -> Self {
        Self {
            object_size,
            pages: Vec::new(),
            total_allocations: 0,
            total_deallocations: 0,
            reclaimed_pages: 0,
        }
    }

    pub fn allocate(&mut self) -> Result<usize, MemoryError> {
        // 1. Try existing pages with free slots
        for page in self.pages.iter_mut() {
            if let Some(addr) = page.alloc_slot(self.object_size) {
                self.total_allocations += 1;
                return Ok(addr);
            }
        }

        // 2. Allocate new 16KB frame from physical allocator using IRQ-safe spinlock
        let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
        let frame = frame_alloc.alloc_frame_owned(FrameOwner::SlabPage)?;
        drop(frame_alloc);

        let frame_addr = frame.addr();

        // Zero out the frame
        unsafe {
            core::ptr::write_bytes(crate::mm::page_table::phys_to_kernel_ptr::<u8>(frame_addr), 0, PAGE_SIZE);
        }

        let mut new_page = SlabPage::new(frame_addr, self.object_size);
        let addr = new_page.alloc_slot(self.object_size).expect("New slab page must have free slots");

        self.pages.push(new_page);
        self.total_allocations += 1;
        Ok(addr)
    }

    /// Checked deallocation returning `Err(DoubleFree(addr))` instead of panicking.
    pub fn deallocate_checked(&mut self, addr: usize) -> Result<(), MemoryError> {
        for idx in 0..self.pages.len() {
            if self.pages[idx].contains(addr) {
                self.pages[idx].free_slot(addr, self.object_size)?;
                self.total_deallocations += 1;

                // Reclaim extra completely empty slab pages eagerly when more than 1 page exists.
                if self.pages[idx].slots_free == self.pages[idx].slots_total && self.pages.len() > 1 {
                    let frame_addr = self.pages[idx].frame_addr;
                    self.pages.swap_remove(idx);
                    self.reclaimed_pages += 1;
                    let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
                    let _ = frame_alloc.try_free_frame(PhysFrame(frame_addr));
                }

                return Ok(());
            }
        }

        Err(MemoryError::InvalidFrameAddress(addr))
    }

    /// Deallocates slot enforcing `INV-MEM-003` double-free panic semantics.
    pub fn deallocate(&mut self, addr: usize) -> Result<(), MemoryError> {
        match self.deallocate_checked(addr) {
            Err(MemoryError::DoubleFree(bad)) => {
                panic!("INV-MEM-003 VIOLATION: Double-free in slab page at 0x{:08x}!", bad);
            }
            other => other,
        }
    }

    /// Explicitly reclaims all completely unused slab backing frames (including the final empty page).
    pub fn reclaim_empty_pages(&mut self) -> usize {
        let mut freed = 0usize;
        let mut i = 0usize;
        while i < self.pages.len() {
            if self.pages[i].slots_free == self.pages[i].slots_total {
                let frame_addr = self.pages[i].frame_addr;
                self.pages.swap_remove(i);
                self.reclaimed_pages += 1;
                let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
                if frame_alloc.try_free_frame(PhysFrame(frame_addr)).is_ok() {
                    freed += 1;
                }
            } else {
                i += 1;
            }
        }
        freed
    }

    pub fn active_pages(&self) -> usize {
        self.pages.len()
    }

    pub fn empty_pages(&self) -> usize {
        self.pages
            .iter()
            .filter(|p| p.slots_free == p.slots_total)
            .count()
    }

    pub fn active_objects(&self) -> usize {
        self.total_allocations.saturating_sub(self.total_deallocations)
    }

    pub fn slots_per_page(&self) -> usize {
        PAGE_SIZE / self.object_size
    }
}

/// Global Sub-Page Slab Allocator managing all bucket caches
pub struct SubPageAllocator {
    cache_32: SlabCache,
    cache_64: SlabCache,
    cache_128: SlabCache,
    cache_256: SlabCache,
    cache_512: SlabCache,
    cache_1024: SlabCache,
    cache_2048: SlabCache,
    cache_4096: SlabCache,
    cache_8192: SlabCache,
    cache_12288: SlabCache,
}

impl SubPageAllocator {
    pub const fn new() -> Self {
        Self {
            cache_32: SlabCache::new(32),
            cache_64: SlabCache::new(64),
            cache_128: SlabCache::new(128),
            cache_256: SlabCache::new(256),
            cache_512: SlabCache::new(512),
            cache_1024: SlabCache::new(1024),
            cache_2048: SlabCache::new(2048),
            cache_4096: SlabCache::new(4096),
            cache_8192: SlabCache::new(8192),
            cache_12288: SlabCache::new(12288),
        }
    }

    /// Allocate sub-page chunk of requested size
    pub fn allocate(&mut self, size: usize) -> Result<usize, MemoryError> {
        if size <= 32 {
            self.cache_32.allocate()
        } else if size <= 64 {
            self.cache_64.allocate()
        } else if size <= 128 {
            self.cache_128.allocate()
        } else if size <= 256 {
            self.cache_256.allocate()
        } else if size <= 512 {
            self.cache_512.allocate()
        } else if size <= 1024 {
            self.cache_1024.allocate()
        } else if size <= 2048 {
            self.cache_2048.allocate()
        } else if size <= 4096 {
            FRAME_ALLOCATOR.lock_irqsave().alloc_4k_subframe(FrameOwner::User4K)
        } else if size <= 8192 {
            self.cache_8192.allocate()
        } else if size <= 12288 {
            self.cache_12288.allocate()
        } else if size <= PAGE_SIZE {
            // Direct 16KB frame
            let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
            let frame = frame_alloc.alloc_frame()?;
            Ok(frame.addr())
        } else {
            Err(MemoryError::OutOfMemory)
        }
    }

    /// Deallocate sub-page chunk (checked variant returns `Err(DoubleFree)` instead of panicking).
    pub fn deallocate_checked(&mut self, addr: usize, size: usize) -> Result<(), MemoryError> {
        if size <= 32 {
            self.cache_32.deallocate_checked(addr)
        } else if size <= 64 {
            self.cache_64.deallocate_checked(addr)
        } else if size <= 128 {
            self.cache_128.deallocate_checked(addr)
        } else if size <= 256 {
            self.cache_256.deallocate_checked(addr)
        } else if size <= 512 {
            self.cache_512.deallocate_checked(addr)
        } else if size <= 1024 {
            self.cache_1024.deallocate_checked(addr)
        } else if size <= 2048 {
            self.cache_2048.deallocate_checked(addr)
        } else if size <= 4096 {
            FRAME_ALLOCATOR.lock_irqsave().release_4k(addr).map(|_| ())
        } else if size <= 8192 {
            self.cache_8192.deallocate_checked(addr)
        } else if size <= 12288 {
            self.cache_12288.deallocate_checked(addr)
        } else if size <= PAGE_SIZE {
            let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
            frame_alloc.try_free_frame(PhysFrame(addr))
        } else {
            Err(MemoryError::InvalidFrameAddress(addr))
        }
    }

    /// Deallocate sub-page chunk (`INV-MEM-003` double-free violation panics).
    pub fn deallocate(&mut self, addr: usize, size: usize) -> Result<(), MemoryError> {
        match self.deallocate_checked(addr, size) {
            Err(MemoryError::DoubleFree(bad)) => {
                panic!("INV-MEM-003 VIOLATION: Double-free in slab at 0x{:08x}!", bad);
            }
            other => other,
        }
    }

    /// Reclaims all completely unused slab pages across all 10 size buckets back to `FRAME_ALLOCATOR`.
    pub fn reclaim_empty_pages(&mut self) -> usize {
        self.cache_32.reclaim_empty_pages()
            + self.cache_64.reclaim_empty_pages()
            + self.cache_128.reclaim_empty_pages()
            + self.cache_256.reclaim_empty_pages()
            + self.cache_512.reclaim_empty_pages()
            + self.cache_1024.reclaim_empty_pages()
            + self.cache_2048.reclaim_empty_pages()
            + self.cache_4096.reclaim_empty_pages()
            + self.cache_8192.reclaim_empty_pages()
            + self.cache_12288.reclaim_empty_pages()
    }

    pub fn summary(&self) -> (usize, usize, usize, usize) {
        let caches = [
            &self.cache_32, &self.cache_64, &self.cache_128, &self.cache_256, &self.cache_512,
            &self.cache_1024, &self.cache_2048, &self.cache_8192, &self.cache_12288,
        ];
        let mut active_obj = 0usize;
        let mut active_pg = 0usize;
        let mut empty_pg = 0usize;
        let mut reclaimed = 0usize;
        for c in caches {
            active_obj += c.active_objects();
            active_pg += c.active_pages();
            empty_pg += c.empty_pages();
            reclaimed += c.reclaimed_pages;
        }
        let (sub_4k, _, _) = FRAME_ALLOCATOR.lock_irqsave().subframe_stats();
        active_obj += sub_4k;
        (active_obj, active_pg, empty_pg, reclaimed)
    }

    /// Allocate specifically a 4KB-aligned buffer for a 4KB page table (tracked as `FrameOwner::PageTable`)
    pub fn alloc_4k_table(&mut self) -> Result<usize, MemoryError> {
        let addr = FRAME_ALLOCATOR.lock_irqsave().alloc_4k_subframe(FrameOwner::PageTable)?;
        assert!(addr % 4096 == 0, "4KB page table must be 4096-byte aligned");
        unsafe {
            core::ptr::write_bytes(crate::mm::page_table::phys_to_kernel_ptr::<u8>(addr), 0, 4096);
        }
        Ok(addr)
    }

    /// Free a 4KB page table buffer
    pub fn free_4k_table(&mut self, addr: usize) -> Result<(), MemoryError> {
        match FRAME_ALLOCATOR.lock_irqsave().release_4k(addr) {
            Err(MemoryError::DoubleFree(bad)) => {
                panic!("INV-MEM-003 VIOLATION: Double-free in 4K page table at 0x{:08x}!", bad);
            }
            Ok(_) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Returns the cache reference for a given size for introspection
    pub fn cache_for_size(&self, size: usize) -> Option<&SlabCache> {
        match size {
            32 => Some(&self.cache_32),
            64 => Some(&self.cache_64),
            128 => Some(&self.cache_128),
            256 => Some(&self.cache_256),
            512 => Some(&self.cache_512),
            1024 => Some(&self.cache_1024),
            2048 => Some(&self.cache_2048),
            4096 => Some(&self.cache_4096),
            8192 => Some(&self.cache_8192),
            12288 => Some(&self.cache_12288),
            _ => None,
        }
    }
}

pub static SLAB_ALLOCATOR: Spinlock<SubPageAllocator> =
    Spinlock::new_ranked(SubPageAllocator::new(), LockRank::SlabAllocator, true);

/// Non-recursive memory-pressure reclamation callback for unused slab backing frames.
pub fn reclaim_empty_slab_pages(_reclaim_type: crate::mm::pressure::ReclamationType) -> usize {
    if let Some(mut slab) = SLAB_ALLOCATOR.try_lock() {
        slab.reclaim_empty_pages()
    } else {
        0
    }
}

/// Advisory AIS Memory Hint
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisMemoryHint {
    PreWarmPageTables { count: usize },
    ConserveMemory { level: u8 },
    NormalPacing,
}

/// Advisory AIS memory hint dispatch (Rule: zero hot-path presence, no mutation of page tables)
pub fn ais_mem_hint(hint: AisMemoryHint) {
    match hint {
        AisMemoryHint::PreWarmPageTables { count } => {
            let _ = count;
            crate::log_debug!("ais", "Advisory: AIS requested pre-warming {} 4KB table slots", count);
        }
        AisMemoryHint::ConserveMemory { level } => {
            let _ = level;
            crate::log_warn!("ais", "Advisory: AIS signaled memory pressure level {}", level);
        }
        AisMemoryHint::NormalPacing => {}
    }
}

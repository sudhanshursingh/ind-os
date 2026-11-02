//! Sub-Page & Slab Allocator for IndK
//! Provides fine-grained physical memory allocations (32B up to 12KB) from 16KB native frames.
//! Eliminates frame wastage and provisions 4KB-aligned physical frames for Userspace 4KB Page Tables.
//! Multi-word bitmap removes single-u64 limitation and supports 100% capacity (up to 512 slots/page).
//! AIS participation: Strictly advisory via `mem_hint` (zero hot-path presence, no page table mutation).

use crate::mm::frame::{MemoryError, PAGE_SIZE};
use crate::mm::FRAME_ALLOCATOR;
use crate::sync::Spinlock;

pub const SLAB_SIZES: [usize; 10] = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 12288];

/// Maximum slabs per bucket in early bootstrap
const MAX_SLAB_FRAMES: usize = 64;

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
            panic!("INV-MEM-003 VIOLATION: Double-free in slab page at 0x{:08x}!", addr);
        }

        self.free_bitmap[word_idx] |= 1u64 << bit_idx;
        self.slots_free += 1;

        Ok(())
    }

    fn contains(&self, addr: usize) -> bool {
        addr >= self.frame_addr && addr < self.frame_addr + PAGE_SIZE
    }
}

/// Slab cache for a specific object size
pub struct SlabCache {
    pub object_size: usize,
    pages: [Option<SlabPage>; MAX_SLAB_FRAMES],
    page_count: usize,
    pub total_allocations: usize,
    pub total_deallocations: usize,
}

impl SlabCache {
    pub const fn new(object_size: usize) -> Self {
        const NONE_PAGE: Option<SlabPage> = None;
        Self {
            object_size,
            pages: [NONE_PAGE; MAX_SLAB_FRAMES],
            page_count: 0,
            total_allocations: 0,
            total_deallocations: 0,
        }
    }

    pub fn allocate(&mut self) -> Result<usize, MemoryError> {
        // 1. Try existing pages with free slots
        for page_opt in self.pages.iter_mut() {
            if let Some(ref mut page) = page_opt {
                if let Some(addr) = page.alloc_slot(self.object_size) {
                    self.total_allocations += 1;
                    return Ok(addr);
                }
            }
        }

        // 2. Allocate new 16KB frame from physical allocator using IRQ-safe spinlock
        if self.page_count >= MAX_SLAB_FRAMES {
            return Err(MemoryError::OutOfMemory);
        }

        let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
        let frame = frame_alloc.alloc_frame()?;
        drop(frame_alloc);

        let frame_addr = frame.addr();

        // Zero out the frame
        unsafe {
            core::ptr::write_bytes(crate::mm::page_table::phys_to_kernel_ptr::<u8>(frame_addr), 0, PAGE_SIZE);
        }

        let mut new_page = SlabPage::new(frame_addr, self.object_size);
        let addr = new_page.alloc_slot(self.object_size).expect("New slab page must have free slots");

        // Find empty slot in pages array
        for page_opt in self.pages.iter_mut() {
            if page_opt.is_none() {
                *page_opt = Some(new_page);
                self.page_count += 1;
                self.total_allocations += 1;
                return Ok(addr);
            }
        }

        Err(MemoryError::OutOfMemory)
    }

    pub fn deallocate(&mut self, addr: usize) -> Result<(), MemoryError> {
        for page_opt in self.pages.iter_mut() {
            if let Some(ref mut page) = page_opt {
                if page.contains(addr) {
                    page.free_slot(addr, self.object_size)?;
                    self.total_deallocations += 1;

                    // If page is completely empty and we have multiple pages, release frame
                    if page.slots_free == page.slots_total && self.page_count > 1 {
                        let frame_addr = page.frame_addr;
                        *page_opt = None;
                        self.page_count -= 1;
                        let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
                        let _ = frame_alloc.free_frame(crate::mm::PhysFrame(frame_addr));
                    }

                    return Ok(());
                }
            }
        }

        Err(MemoryError::InvalidFrameAddress(addr))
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
            self.cache_4096.allocate()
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

    /// Deallocate sub-page chunk
    pub fn deallocate(&mut self, addr: usize, size: usize) -> Result<(), MemoryError> {
        if size <= 32 {
            self.cache_32.deallocate(addr)
        } else if size <= 64 {
            self.cache_64.deallocate(addr)
        } else if size <= 128 {
            self.cache_128.deallocate(addr)
        } else if size <= 256 {
            self.cache_256.deallocate(addr)
        } else if size <= 512 {
            self.cache_512.deallocate(addr)
        } else if size <= 1024 {
            self.cache_1024.deallocate(addr)
        } else if size <= 2048 {
            self.cache_2048.deallocate(addr)
        } else if size <= 4096 {
            self.cache_4096.deallocate(addr)
        } else if size <= 8192 {
            self.cache_8192.deallocate(addr)
        } else if size <= 12288 {
            self.cache_12288.deallocate(addr)
        } else if size <= PAGE_SIZE {
            let mut frame_alloc = FRAME_ALLOCATOR.lock_irqsave();
            frame_alloc.free_frame(crate::mm::PhysFrame(addr))
        } else {
            Err(MemoryError::InvalidFrameAddress(addr))
        }
    }

    /// Allocate specifically a 4KB-aligned buffer for a 4KB page table
    pub fn alloc_4k_table(&mut self) -> Result<usize, MemoryError> {
        let addr = self.cache_4096.allocate()?;
        assert!(addr % 4096 == 0, "4KB page table must be 4096-byte aligned");
        // Zero out table contents
        unsafe {
            core::ptr::write_bytes(crate::mm::page_table::phys_to_kernel_ptr::<u8>(addr), 0, 4096);
        }
        Ok(addr)
    }

    /// Free a 4KB page table buffer
    pub fn free_4k_table(&mut self, addr: usize) -> Result<(), MemoryError> {
        self.cache_4096.deallocate(addr)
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

pub static SLAB_ALLOCATOR: Spinlock<SubPageAllocator> = Spinlock::new(SubPageAllocator::new());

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
            crate::log_debug!("ais", "Advisory: AIS requested pre-warming {} 4KB table slots", count);
        }
        AisMemoryHint::ConserveMemory { level } => {
            crate::log_warn!("ais", "Advisory: AIS signaled memory pressure level {}", level);
        }
        AisMemoryHint::NormalPacing => {}
    }
}

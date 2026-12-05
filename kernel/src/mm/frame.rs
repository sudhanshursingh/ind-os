//! 16 KB Page Frame Allocator for IndK
//! Implements INV-MEM-001 and INV-MEM-003 from docs/architecture/memory-spec.md

pub const PAGE_SIZE: usize = 16384;
const MAX_FRAMES: usize = 65_536; // Manages up to 1 GB RAM (65,536 * 16KB)
const BITMAP_WORDS: usize = MAX_FRAMES / 64; // 1,024 u64 words = 8 KB

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PhysFrame(pub usize);

impl PhysFrame {
    #[inline(always)]
    pub const fn from_addr(addr: usize) -> Self {
        Self(addr & !(PAGE_SIZE - 1))
    }

    #[inline(always)]
    pub const fn addr(&self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    OutOfMemory,
    InvalidFrameAddress(usize),
    DoubleFree(usize),
    FrameNotAllocated(usize),
    PageNotMapped,
    PermissionDenied,
}

/// Early Page Frame Allocator using a flat bitmask
pub struct PageFrameAllocator {
    ram_base: usize,
    ram_size: usize,
    total_frames: usize,
    allocated_count: usize,
    bitmap: [u64; BITMAP_WORDS],
}

impl PageFrameAllocator {
    pub const fn new() -> Self {
        Self {
            ram_base: 0,
            ram_size: 0,
            total_frames: 0,
            allocated_count: 0,
            bitmap: [!0u64; BITMAP_WORDS], // Initially marked unavailable until init
        }
    }

    /// Initialize the allocator with discovered physical RAM topology.
    /// Aligns `[ram_base, ram_base + ram_size)` inward to whole 16 KiB frames so
    /// every returned `PhysFrame` is strictly 16 KiB aligned and within validated bounds.
    pub fn init(&mut self, ram_base: usize, ram_size: usize) {
        let aligned_base = match ram_base.checked_add(PAGE_SIZE - 1) {
            Some(v) => v & !(PAGE_SIZE - 1),
            None => {
                self.ram_base = 0;
                self.ram_size = 0;
                self.total_frames = 0;
                self.allocated_count = 0;
                for w in self.bitmap.iter_mut() {
                    *w = !0u64;
                }
                return;
            }
        };
        let raw_end = ram_base.saturating_add(ram_size);
        let aligned_end = raw_end & !(PAGE_SIZE - 1);
        let aligned_size = aligned_end.saturating_sub(aligned_base);

        self.ram_base = aligned_base;
        self.ram_size = aligned_size;
        self.total_frames = core::cmp::min(aligned_size / PAGE_SIZE, MAX_FRAMES);
        self.allocated_count = 0;

        // Clear bits for all usable frames within RAM bounds
        let full_words = self.total_frames / 64;
        let remainder = self.total_frames % 64;

        for i in 0..full_words {
            self.bitmap[i] = 0;
        }
        if remainder > 0 {
            // Unused bits in the partial word marked 1 (unavailable)
            self.bitmap[full_words] = !0u64 << remainder;
        }
        for i in (full_words + if remainder > 0 { 1 } else { 0 })..BITMAP_WORDS {
            self.bitmap[i] = !0u64;
        }
    }

    #[inline(always)]
    fn addr_to_frame_idx(&self, addr: usize) -> Option<usize> {
        if addr < self.ram_base || addr >= self.ram_base + (self.total_frames * PAGE_SIZE) {
            None
        } else {
            Some((addr - self.ram_base) / PAGE_SIZE)
        }
    }

    /// Mark an explicit physical memory range as reserved/unavailable
    pub fn mark_reserved(&mut self, start_addr: usize, size: usize) {
        if size == 0 || self.total_frames == 0 {
            return;
        }
        let ram_end = self.ram_base.saturating_add(self.total_frames.saturating_mul(PAGE_SIZE));
        let req_end = start_addr.saturating_add(size);
        let clip_start = core::cmp::max(start_addr, self.ram_base);
        let clip_end = core::cmp::min(req_end, ram_end);
        if clip_start >= clip_end {
            return;
        }

        let start_idx = (clip_start - self.ram_base) / PAGE_SIZE;
        let end_idx = core::cmp::min(
            ((clip_end - self.ram_base).saturating_add(PAGE_SIZE - 1)) / PAGE_SIZE,
            self.total_frames,
        );

        for idx in start_idx..end_idx {
            let word = idx / 64;
            let bit = idx % 64;
            if (self.bitmap[word] & (1 << bit)) == 0 {
                self.bitmap[word] |= 1 << bit;
                self.allocated_count += 1;
            }
        }
    }

    /// Allocate a single 16 KB physical frame
    pub fn alloc_frame(&mut self) -> Result<PhysFrame, MemoryError> {
        for word_idx in 0..BITMAP_WORDS {
            if self.bitmap[word_idx] != !0u64 {
                let free_bit = self.bitmap[word_idx].trailing_ones() as usize;
                let frame_idx = (word_idx * 64) + free_bit;
                if frame_idx >= self.total_frames {
                    return Err(MemoryError::OutOfMemory);
                }

                // Mark frame allocated
                self.bitmap[word_idx] |= 1 << free_bit;
                self.allocated_count += 1;

                let phys_addr = self.ram_base + (frame_idx * PAGE_SIZE);
                return Ok(PhysFrame(phys_addr));
            }
        }

        Err(MemoryError::OutOfMemory)
    }

    /// Free an allocated physical frame
    /// INV-MEM-003: Double-free or freeing an unallocated frame triggers an immediate panic
    pub fn free_frame(&mut self, frame: PhysFrame) -> Result<(), MemoryError> {
        let addr = frame.addr();
        let frame_idx = match self.addr_to_frame_idx(addr) {
            Some(idx) => idx,
            None => return Err(MemoryError::InvalidFrameAddress(addr)),
        };

        let word = frame_idx / 64;
        let bit = frame_idx % 64;

        if (self.bitmap[word] & (1 << bit)) == 0 {
            // INV-MEM-003 Violation!
            panic!("INV-MEM-003 VIOLATION: Double-free or freeing unallocated physical frame at 0x{:08x}!", addr);
        }

        // Mark frame free
        self.bitmap[word] &= !(1 << bit);
        self.allocated_count -= 1;

        Ok(())
    }

    pub fn ram_base(&self) -> usize {
        self.ram_base
    }

    pub fn ram_end(&self) -> usize {
        self.ram_base.saturating_add(self.total_frames.saturating_mul(PAGE_SIZE))
    }

    pub fn total_frames(&self) -> usize {
        self.total_frames
    }

    pub fn allocated_frames(&self) -> usize {
        self.allocated_count
    }

    pub fn free_frames(&self) -> usize {
        self.total_frames.saturating_sub(self.allocated_count)
    }

    /// Allocate `count` physically contiguous 16 KB frames cleanly from the bitmap.
    pub fn alloc_contiguous_frames(&mut self, count: usize) -> Result<PhysFrame, MemoryError> {
        if count == 0 {
            return Err(MemoryError::InvalidFrameAddress(0));
        }
        if count == 1 {
            return self.alloc_frame();
        }
        if count > self.total_frames {
            return Err(MemoryError::OutOfMemory);
        }

        let mut run = 0usize;
        let mut run_start = 0usize;
        for idx in 0..self.total_frames {
            let word = idx / 64;
            let bit = idx % 64;
            if (self.bitmap[word] & (1 << bit)) == 0 {
                if run == 0 {
                    run_start = idx;
                }
                run += 1;
                if run == count {
                    for mark_idx in run_start..run_start + count {
                        self.bitmap[mark_idx / 64] |= 1 << (mark_idx % 64);
                    }
                    self.allocated_count += count;
                    return Ok(PhysFrame(self.ram_base + (run_start * PAGE_SIZE)));
                }
            } else {
                run = 0;
            }
        }

        Err(MemoryError::OutOfMemory)
    }

    pub fn is_frame_allocated(&self, frame: PhysFrame) -> bool {
        if let Some(idx) = self.addr_to_frame_idx(frame.addr()) {
            let word = idx / 64;
            let bit = idx % 64;
            (self.bitmap[word] & (1 << bit)) != 0
        } else {
            true
        }
    }

    /// Returns true if every 16 KiB frame overlapping `[start, start + size)` lies inside the
    /// initialized pool AND is currently marked free (unreserved, unallocated).
    pub fn is_range_allocatable(&self, start: usize, size: usize) -> bool {
        if size == 0 || self.total_frames == 0 {
            return false;
        }
        let end = match start.checked_add(size) {
            Some(e) => e,
            None => return false,
        };
        if start < self.ram_base || end > self.ram_end() {
            return false;
        }
        let first_idx = (start - self.ram_base) / PAGE_SIZE;
        let last_idx = (end - 1 - self.ram_base) / PAGE_SIZE;
        let mut idx = first_idx;
        while idx <= last_idx {
            let word = idx / 64;
            let bit = idx % 64;
            if (self.bitmap[word] & (1 << bit)) != 0 {
                return false;
            }
            idx += 1;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mark_reserved_clips_disjoint_and_overlapping_ranges() {
        let mut alloc = PageFrameAllocator::new();
        // 16 MB pool at 0x8000_0000 .. 0x8100_0000 (1024 frames)
        alloc.init(0x8000_0000, 16 * 1024 * 1024);
        assert_eq!(alloc.total_frames(), 1024);
        assert_eq!(alloc.allocated_frames(), 0);

        // Disjoint range completely ABOVE pool (e.g. 0x9c00_0000 cont_splash_region) must reserve 0 frames
        alloc.mark_reserved(0x9c00_0000, 0x0170_0000);
        assert_eq!(alloc.allocated_frames(), 0);

        // Disjoint range completely BELOW pool must reserve 0 frames
        alloc.mark_reserved(0x4000_0000, 0x1000_0000);
        assert_eq!(alloc.allocated_frames(), 0);

        // Partial overlap at upper tail (0x80f0_0000 .. 0x8200_0000 -> clips to 1 MB = 64 frames)
        alloc.mark_reserved(0x80f0_0000, 0x0110_0000);
        assert_eq!(alloc.allocated_frames(), 64);

        // Partial overlap at lower head (0x7f00_0000 .. 0x8008_0000 -> clips to 512 KB = 32 frames)
        alloc.mark_reserved(0x7f00_0000, 0x0108_0000);
        assert_eq!(alloc.allocated_frames(), 96);
    }

    #[test]
    fn test_inward_16k_alignment_and_subpage_reservation_exclusion() {
        let mut alloc = PageFrameAllocator::new();
        // Misaligned bank [0x8000_1000, 0x8002_3000) -> inward 16 KiB aligned is [0x8000_4000, 0x8002_0000) = 7 frames
        alloc.init(0x8000_1000, 0x0002_2000);
        assert_eq!(alloc.ram_base(), 0x8000_4000);
        assert_eq!(alloc.ram_end(), 0x8002_0000);
        assert_eq!(alloc.total_frames(), 7);

        // 4 KiB unaligned reservation (like SM7150 sec_apps_region@85fff000) inside frame 0x8000_8000..0x8000_C000
        alloc.mark_reserved(0x8000_B000, 0x1000);
        assert!(!alloc.is_range_allocatable(0x8000_8000, PAGE_SIZE));
        assert!(!alloc.is_range_allocatable(0x8000_B000, 0x1000));
        assert!(alloc.is_range_allocatable(0x8000_4000, PAGE_SIZE));
        assert!(alloc.is_range_allocatable(0x8000_C000, PAGE_SIZE));

        // Exhaust all 6 usable frames and ensure 0x8000_8000 is NEVER returned and every frame is 16K aligned
        let mut got = [0usize; 6];
        for i in 0..6 {
            let f = alloc.alloc_frame().expect("frame should be available");
            assert_eq!(f.addr() % PAGE_SIZE, 0);
            assert!(f.addr() >= 0x8000_4000 && f.addr() < 0x8002_0000);
            assert_ne!(f.addr(), 0x8000_8000);
            got[i] = f.addr();
        }
        assert_eq!(alloc.alloc_frame(), Err(MemoryError::OutOfMemory));
        // Tail padding / overflow range check
        assert!(!alloc.is_range_allocatable(0x8002_0000, PAGE_SIZE));
        assert!(!alloc.is_range_allocatable(usize::MAX - 0x100, 0x200));
    }

    #[test]
    fn test_alloc_contiguous_frames_skips_reserved_holes() {
        let mut alloc = PageFrameAllocator::new();
        // 8 frames: [0x8040_0000 .. 0x8042_0000)
        alloc.init(0x8040_0000, 8 * PAGE_SIZE);
        // Reserve frame #1 -> single hole leaves frame #0 isolated, contiguous run of 3 must start at frame #2 (0x8040_8000)
        alloc.mark_reserved(0x8040_4000, PAGE_SIZE);
        let run3 = alloc.alloc_contiguous_frames(3).expect("contiguous 3 frames should succeed");
        assert_eq!(run3.addr(), 0x8040_8000);
        assert!(alloc.is_frame_allocated(PhysFrame::from_addr(0x8040_8000)));
        assert!(alloc.is_frame_allocated(PhysFrame::from_addr(0x8040_C000)));
        assert!(alloc.is_frame_allocated(PhysFrame::from_addr(0x8041_0000)));
        // Only 3 contiguous frames remain (#5..#7), so asking for 4 fails cleanly
        assert_eq!(alloc.alloc_contiguous_frames(4), Err(MemoryError::OutOfMemory));
        // Free middle frame #3 -> max contiguous left at #5..#7 is still 3
        alloc.free_frame(PhysFrame::from_addr(0x8040_C000)).unwrap();
        let tail3 = alloc.alloc_contiguous_frames(3).expect("tail 3 frames should succeed");
        assert_eq!(tail3.addr(), 0x8041_4000);
    }
}

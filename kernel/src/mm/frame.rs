//! Multi-Zone 16 KiB Physical Frame & 4 KiB Subframe Allocator for IndK (`M3`)
//! Implements multi-bank DTB zones (up to `MAX_ZONES = 16`), dynamically carved bootstrap metadata,
//! explicit `FrameOwner` classification, per-frame / per-4K-subframe reference counting,
//! and strict `INV-MEM-001` / `INV-MEM-003` safety.

pub const PAGE_SIZE: usize = 16384;
pub const SUBPAGE_SIZE_4K: usize = 4096;
pub const SUBFRAMES_PER_FRAME: usize = PAGE_SIZE / SUBPAGE_SIZE_4K; // 4
pub const MAX_ZONES: usize = 16;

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
    RefcountOverflow,
}

/// Explicit physical frame ownership category for M2/M3 lifecycle accounting.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOwner {
    Free = 0,
    ReservedOrKernel = 1,
    Kernel16K = 2,
    KernelHeap = 3,
    User4K = 4,
    PageTable = 5,
    SharedMemory = 6,
    DmaBuffer = 7,
    SlabPage = 8,
}

impl FrameOwner {
    #[inline(always)]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Free,
            1 => Self::ReservedOrKernel,
            2 => Self::Kernel16K,
            3 => Self::KernelHeap,
            4 => Self::User4K,
            5 => Self::PageTable,
            6 => Self::SharedMemory,
            7 => Self::DmaBuffer,
            8 => Self::SlabPage,
            _ => Self::ReservedOrKernel,
        }
    }
}

/// Per-zone capability flags describing physical characteristics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZoneFlags {
    pub usable: bool,
    pub high_mem: bool,
    pub primary_kernel: bool,
    pub fragmented: bool,
}

/// Per-zone statistics snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZoneStats {
    pub zone_index: usize,
    pub ram_base: usize,
    pub total_frames: usize,
    pub allocated_frames: usize,
    pub free_frames: usize,
    pub subframes_allocated: usize,
    pub flags: ZoneFlags,
}

impl ZoneStats {
    pub const fn empty() -> Self {
        Self {
            zone_index: 0,
            ram_base: 0,
            total_frames: 0,
            allocated_frames: 0,
            free_frames: 0,
            subframes_allocated: 0,
            flags: ZoneFlags {
                usable: false,
                high_mem: false,
                primary_kernel: false,
                fragmented: false,
            },
        }
    }
}

/// Summary of allocated physical frames broken down by owner class across all zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameOwnershipStats {
    pub free: usize,
    pub reserved_or_kernel: usize,
    pub kernel_16k: usize,
    pub kernel_heap: usize,
    pub user_4k: usize,
    pub page_table: usize,
    pub shared_memory: usize,
    pub dma_buffer: usize,
    pub slab_page: usize,
}

#[derive(Clone, Copy)]
struct ZoneMetaOffsets {
    bitmap_off: usize,
    bitmap_words: usize,
    refcounts_off: usize,
    sub_refcounts_off: usize,
    owners_off: usize,
    sub_mask_off: usize,
    sub_owners_off: usize,
    total_bytes: usize,
}

impl ZoneMetaOffsets {
    const fn compute(total_frames: usize) -> Self {
        let bitmap_words = (total_frames + 63) / 64;
        let mut cur = 0usize;
        let bitmap_off = cur;
        cur += bitmap_words * 8;
        let refcounts_off = cur;
        cur += ((total_frames * 2) + 7) & !7;
        let sub_refcounts_off = cur;
        cur += total_frames * SUBFRAMES_PER_FRAME * 2; // 8 bytes per 16K frame
        let owners_off = cur;
        cur += (total_frames + 7) & !7;
        let sub_mask_off = cur;
        cur += (total_frames + 7) & !7;
        let sub_owners_off = cur;
        cur += (total_frames * SUBFRAMES_PER_FRAME + 7) & !7;
        let total_bytes = (cur + 15) & !15;
        Self {
            bitmap_off,
            bitmap_words,
            refcounts_off,
            sub_refcounts_off,
            owners_off,
            sub_mask_off,
            sub_owners_off,
            total_bytes,
        }
    }
}

struct MemoryZone {
    ram_base: usize,
    ram_size: usize,
    total_frames: usize,
    allocated_count: usize,
    subframes_allocated: usize,
    flags: ZoneFlags,
    meta_phys: usize,
    offsets: ZoneMetaOffsets,
    #[cfg(test)]
    host_buf: std::vec::Vec<u8>,
}

impl MemoryZone {
    const fn empty() -> Self {
        Self {
            ram_base: 0,
            ram_size: 0,
            total_frames: 0,
            allocated_count: 0,
            subframes_allocated: 0,
            flags: ZoneFlags {
                usable: false,
                high_mem: false,
                primary_kernel: false,
                fragmented: false,
            },
            meta_phys: 0,
            offsets: ZoneMetaOffsets::compute(0),
            #[cfg(test)]
            host_buf: std::vec::Vec::new(),
        }
    }

    #[inline(always)]
    fn base_ptr_mut(&mut self) -> *mut u8 {
        #[cfg(test)]
        {
            self.host_buf.as_mut_ptr()
        }
        #[cfg(not(test))]
        {
            crate::mm::page_table::phys_to_kernel_ptr::<u8>(self.meta_phys)
        }
    }

    #[inline(always)]
    fn base_ptr(&self) -> *const u8 {
        #[cfg(test)]
        {
            self.host_buf.as_ptr()
        }
        #[cfg(not(test))]
        {
            crate::mm::page_table::phys_to_kernel_ptr::<u8>(self.meta_phys)
        }
    }

    #[inline(always)]
    fn bitmap_word(&self, word_idx: usize) -> u64 {
        debug_assert!(word_idx < self.offsets.bitmap_words);
        // SAFETY: `meta_phys` / `host_buf` is valid, zeroed, 8-byte aligned for `bitmap_words`.
        unsafe {
            let p = self.base_ptr().add(self.offsets.bitmap_off) as *const u64;
            *p.add(word_idx)
        }
    }

    #[inline(always)]
    fn set_bitmap_word(&mut self, word_idx: usize, val: u64) {
        debug_assert!(word_idx < self.offsets.bitmap_words);
        unsafe {
            let p = self.base_ptr_mut().add(self.offsets.bitmap_off) as *mut u64;
            *p.add(word_idx) = val;
        }
    }

    #[inline(always)]
    fn owner(&self, idx: usize) -> u8 {
        unsafe { *self.base_ptr().add(self.offsets.owners_off + idx) }
    }

    #[inline(always)]
    fn set_owner(&mut self, idx: usize, val: u8) {
        unsafe { *self.base_ptr_mut().add(self.offsets.owners_off + idx) = val };
    }

    #[inline(always)]
    fn refcount(&self, idx: usize) -> u16 {
        unsafe { *(self.base_ptr().add(self.offsets.refcounts_off) as *const u16).add(idx) }
    }

    #[inline(always)]
    fn set_refcount(&mut self, idx: usize, val: u16) {
        unsafe { *(self.base_ptr_mut().add(self.offsets.refcounts_off) as *mut u16).add(idx) = val };
    }

    #[inline(always)]
    fn sub_mask(&self, idx: usize) -> u8 {
        unsafe { *self.base_ptr().add(self.offsets.sub_mask_off + idx) }
    }

    #[inline(always)]
    fn set_sub_mask(&mut self, idx: usize, val: u8) {
        unsafe { *self.base_ptr_mut().add(self.offsets.sub_mask_off + idx) = val };
    }

    #[inline(always)]
    fn sub_owner(&self, idx: usize, sub: usize) -> u8 {
        unsafe { *self.base_ptr().add(self.offsets.sub_owners_off + (idx * 4) + sub) }
    }

    #[inline(always)]
    fn set_sub_owner(&mut self, idx: usize, sub: usize, val: u8) {
        unsafe { *self.base_ptr_mut().add(self.offsets.sub_owners_off + (idx * 4) + sub) = val };
    }

    #[inline(always)]
    fn sub_ref(&self, idx: usize, sub: usize) -> u16 {
        unsafe {
            *(self.base_ptr().add(self.offsets.sub_refcounts_off) as *const u16)
                .add((idx * 4) + sub)
        }
    }

    #[inline(always)]
    fn set_sub_ref(&mut self, idx: usize, sub: usize, val: u16) {
        unsafe {
            *(self.base_ptr_mut().add(self.offsets.sub_refcounts_off) as *mut u16)
                .add((idx * 4) + sub) = val;
        }
    }

    #[inline(always)]
    fn addr_to_frame_idx(&self, addr: usize) -> Option<usize> {
        if self.total_frames == 0 {
            return None;
        }
        let end = self.ram_base.saturating_add(self.total_frames.saturating_mul(PAGE_SIZE));
        if addr < self.ram_base || addr >= end {
            None
        } else {
            Some((addr - self.ram_base) / PAGE_SIZE)
        }
    }

    #[inline(always)]
    fn ram_end(&self) -> usize {
        self.ram_base.saturating_add(self.total_frames.saturating_mul(PAGE_SIZE))
    }

    fn init_with_meta(&mut self, aligned_base: usize, total_frames: usize, flags: ZoneFlags, meta_phys: usize) {
        self.ram_base = aligned_base;
        self.ram_size = total_frames * PAGE_SIZE;
        self.total_frames = total_frames;
        self.allocated_count = 0;
        self.subframes_allocated = 0;
        self.flags = flags;
        self.meta_phys = meta_phys;
        self.offsets = ZoneMetaOffsets::compute(total_frames);

        #[cfg(test)]
        {
            self.host_buf = std::vec![0u8; self.offsets.total_bytes];
        }
        #[cfg(not(test))]
        {
            // SAFETY: Caller guaranteed `[meta_phys, meta_phys + total_bytes)` is reserved & mapped.
            unsafe {
                core::ptr::write_bytes(
                    crate::mm::page_table::phys_to_kernel_ptr::<u8>(meta_phys),
                    0,
                    self.offsets.total_bytes,
                );
            }
        }

        // Mask off unused tail bits in the last bitmap word.
        let full_words = total_frames / 64;
        let remainder = total_frames % 64;
        if remainder > 0 && full_words < self.offsets.bitmap_words {
            self.set_bitmap_word(full_words, !0u64 << remainder);
        }
    }

    fn mark_reserved(&mut self, start_addr: usize, size: usize) {
        if size == 0 || self.total_frames == 0 {
            return;
        }
        let ram_end = self.ram_end();
        let req_end = start_addr.saturating_add(size);
        let clip_start = core::cmp::max(start_addr, self.ram_base);
        let clip_end = core::cmp::min(req_end, ram_end);
        if clip_start >= clip_end {
            return;
        }

        self.flags.fragmented = true;
        let start_idx = (clip_start - self.ram_base) / PAGE_SIZE;
        let end_idx = core::cmp::min(
            ((clip_end - self.ram_base).saturating_add(PAGE_SIZE - 1)) / PAGE_SIZE,
            self.total_frames,
        );

        for idx in start_idx..end_idx {
            let word = idx / 64;
            let bit = idx % 64;
            let w = self.bitmap_word(word);
            if (w & (1 << bit)) == 0 {
                self.set_bitmap_word(word, w | (1 << bit));
                self.allocated_count += 1;
            }
            self.set_owner(idx, FrameOwner::ReservedOrKernel as u8);
            if self.refcount(idx) == 0 {
                self.set_refcount(idx, 1);
            }
        }
    }

    fn alloc_frame_from_idx(&mut self, min_idx: usize, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        if self.total_frames == 0 || self.allocated_count >= self.total_frames || min_idx >= self.total_frames {
            return Err(MemoryError::OutOfMemory);
        }
        let start_word = min_idx / 64;
        for word_idx in start_word..self.offsets.bitmap_words {
            let mut w = self.bitmap_word(word_idx);
            if word_idx == start_word && (min_idx % 64) != 0 {
                w |= (1u64 << (min_idx % 64)) - 1;
            }
            if w != !0u64 {
                let free_bit = w.trailing_ones() as usize;
                let frame_idx = (word_idx * 64) + free_bit;
                if frame_idx >= self.total_frames {
                    return Err(MemoryError::OutOfMemory);
                }
                let raw = self.bitmap_word(word_idx);
                self.set_bitmap_word(word_idx, raw | (1 << free_bit));
                self.allocated_count += 1;
                self.set_owner(frame_idx, owner as u8);
                self.set_refcount(frame_idx, 1);
                return Ok(PhysFrame(self.ram_base + (frame_idx * PAGE_SIZE)));
            }
        }
        Err(MemoryError::OutOfMemory)
    }

    fn alloc_frame_owned(&mut self, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        self.alloc_frame_from_idx(0, owner)
    }

    fn alloc_contiguous_frames_owned(&mut self, count: usize, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        if count == 0 || count > self.total_frames.saturating_sub(self.allocated_count) {
            return Err(MemoryError::OutOfMemory);
        }
        if count == 1 {
            return self.alloc_frame_owned(owner);
        }

        let mut run = 0usize;
        let mut run_start = 0usize;
        for idx in 0..self.total_frames {
            let w = self.bitmap_word(idx / 64);
            if (w & (1 << (idx % 64))) == 0 {
                if run == 0 {
                    run_start = idx;
                }
                run += 1;
                if run == count {
                    for mark_idx in run_start..run_start + count {
                        let mw = self.bitmap_word(mark_idx / 64);
                        self.set_bitmap_word(mark_idx / 64, mw | (1 << (mark_idx % 64)));
                        self.set_owner(mark_idx, owner as u8);
                        self.set_refcount(mark_idx, 1);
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

    fn alloc_4k_subframe(&mut self, owner: FrameOwner) -> Result<usize, MemoryError> {
        if owner == FrameOwner::Free || owner == FrameOwner::ReservedOrKernel {
            return Err(MemoryError::PermissionDenied);
        }
        // 1. Reuse an existing partially populated 16 KiB subframe pool frame in this zone.
        for idx in 0..self.total_frames {
            let mask = self.sub_mask(idx);
            if mask != 0 && mask != 0x0F {
                let sub = ((!mask) & 0x0F).trailing_zeros() as usize;
                self.set_sub_mask(idx, mask | (1 << sub));
                self.set_sub_owner(idx, sub, owner as u8);
                self.set_sub_ref(idx, sub, 1);
                self.subframes_allocated += 1;
                let parent_phys = self.ram_base + (idx * PAGE_SIZE);
                return Ok(parent_phys + (sub * SUBPAGE_SIZE_4K));
            }
        }

        // 2. Otherwise allocate a fresh 16 KiB parent frame from this zone.
        let parent = self.alloc_frame_owned(owner)?;
        let idx = (parent.addr() - self.ram_base) / PAGE_SIZE;
        self.set_sub_mask(idx, 0b0001);
        self.set_sub_owner(idx, 0, owner as u8);
        self.set_sub_ref(idx, 0, 1);
        self.subframes_allocated += 1;
        Ok(parent.addr())
    }
}

/// Multi-Zone Page Frame & 4 KiB Subframe Allocator (`MAX_ZONES = 16`).
pub struct PageFrameAllocator {
    zones: [MemoryZone; MAX_ZONES],
    zone_count: usize,
    bootstrap_meta_bytes: usize,
    allocation_failures: usize,
}

impl PageFrameAllocator {
    pub const fn new() -> Self {
        const EMPTY_ZONE: MemoryZone = MemoryZone::empty();
        Self {
            zones: [EMPTY_ZONE; MAX_ZONES],
            zone_count: 0,
            bootstrap_meta_bytes: 0,
            allocation_failures: 0,
        }
    }

    /// Initializes a single contiguous physical RAM pool (`Zone 0`).
    /// Under `#[cfg(test)]`, metadata is host-backed cleanly so synthetic banks don't reserve pool frames.
    /// Under `#[cfg(not(test))]`, metadata is carved from Zone 0 itself and marked reserved before returning.
    pub fn init(&mut self, ram_base: usize, ram_size: usize) {
        self.reset();
        let Some(aligned_base) = ram_base.checked_add(PAGE_SIZE - 1).map(|v| v & !(PAGE_SIZE - 1)) else {
            return;
        };
        let aligned_end = ram_base.saturating_add(ram_size) & !(PAGE_SIZE - 1);
        if aligned_end <= aligned_base {
            return;
        }
        let total_frames = (aligned_end - aligned_base) / PAGE_SIZE;
        if total_frames == 0 {
            return;
        }
        let offsets = ZoneMetaOffsets::compute(total_frames);
        let meta_frames = (offsets.total_bytes + PAGE_SIZE - 1) / PAGE_SIZE;
        #[cfg(not(test))]
        if meta_frames >= total_frames {
            return;
        }
        let flags = ZoneFlags {
            usable: true,
            high_mem: aligned_base >= 0x1_0000_0000,
            primary_kernel: true,
            fragmented: false,
        };
        let meta_phys = aligned_base;
        self.zones[0].init_with_meta(aligned_base, total_frames, flags, meta_phys);
        self.zone_count = 1;
        self.bootstrap_meta_bytes = meta_frames * PAGE_SIZE;

        #[cfg(not(test))]
        {
            self.zones[0].mark_reserved(meta_phys, meta_frames * PAGE_SIZE);
        }
    }

    /// Initializes all validated memory zones (`zones[0..zone_count]`, up to `MAX_ZONES = 16`)
    /// with a dynamically carved & pre-reserved metadata arena in Zone 0 (`#[cfg(not(test))]`) or host vectors (`#[cfg(test)]`).
    /// Reserved ranges (`[(usize, usize)]`) MUST be provided upfront on non-test ARM64 hardware so
    /// carved metadata NEVER overlaps kernel, DTB, framebuffer, or `no-map`/reserved regions.
    pub fn init_zones(
        &mut self,
        zone_specs: &[(usize, usize, bool)],
        reserved_exclusions: &[(usize, usize)],
        bootstrap_search_cap_bytes: usize,
    ) -> usize {
        self.reset();
        let count = core::cmp::min(zone_specs.len(), MAX_ZONES);
        if count == 0 {
            return 0;
        }

        // 1. Validate alignment & compute cumulative metadata size across all zones.
        let mut parsed: [(usize, usize, bool, usize, ZoneMetaOffsets); MAX_ZONES] =
            [(0, 0, false, 0, ZoneMetaOffsets::compute(0)); MAX_ZONES];
        let mut p_cnt = 0usize;
        let mut total_meta_bytes = 0usize;
        let mut primary_idx = 0usize;

        for &(base, size, is_primary) in &zone_specs[..count] {
            let Some(a_base) = base.checked_add(PAGE_SIZE - 1).map(|v| v & !(PAGE_SIZE - 1)) else {
                continue;
            };
            let a_end = base.saturating_add(size) & !(PAGE_SIZE - 1);
            if a_end <= a_base {
                continue;
            }
            let frames = (a_end - a_base) / PAGE_SIZE;
            if frames == 0 {
                continue;
            }
            let offs = ZoneMetaOffsets::compute(frames);
            if is_primary {
                primary_idx = p_cnt;
            }
            let aligned_meta = (offs.total_bytes + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
            total_meta_bytes = total_meta_bytes.saturating_add(aligned_meta);
            parsed[p_cnt] = (a_base, a_end - a_base, is_primary, frames, offs);
            p_cnt += 1;
        }
        if p_cnt == 0 {
            return 0;
        }

        // Ensure Zone 0 in allocator is always the primary kernel zone when possible.
        if primary_idx != 0 {
            parsed.swap(0, primary_idx);
        }

        let meta_carve_bytes = (total_meta_bytes + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        self.bootstrap_meta_bytes = meta_carve_bytes;

        // 2. On real ARM64 hardware (`not(test)`), locate an exclusion-free carveout inside Zone 0's bootstrap window.
        #[cfg(not(test))]
        let carve_phys = {
            let (z0_base, z0_size, _, _, _) = parsed[0];
            let search_end = core::cmp::min(
                z0_base.saturating_add(z0_size),
                z0_base.saturating_add(core::cmp::max(bootstrap_search_cap_bytes, meta_carve_bytes)),
            );
            find_clean_carveout(z0_base, search_end, meta_carve_bytes, reserved_exclusions)
                .expect("CRITICAL: Unable to carve reserved metadata buffer inside Zone 0")
        };
        #[cfg(test)]
        let carve_phys = {
            let _ = (reserved_exclusions, bootstrap_search_cap_bytes);
            0usize
        };

        // 3. Initialize all zones and reserve carved metadata + exclusions cleanly.
        let mut meta_cursor = carve_phys;
        for i in 0..p_cnt {
            let (z_base, z_size, is_prim, z_frames, offs) = parsed[i];
            let flags = ZoneFlags {
                usable: true,
                high_mem: z_base >= 0x1_0000_0000,
                primary_kernel: is_prim,
                fragmented: false,
            };
            self.zones[i].init_with_meta(z_base, z_frames, flags, meta_cursor);
            meta_cursor = meta_cursor.saturating_add((offs.total_bytes + PAGE_SIZE - 1) & !(PAGE_SIZE - 1));
            let _ = z_size;
        }
        self.zone_count = p_cnt;

        for &(ex_start, ex_size) in reserved_exclusions {
            self.mark_reserved(ex_start, ex_size);
        }
        #[cfg(not(test))]
        if carve_phys != 0 && meta_carve_bytes > 0 {
            self.mark_reserved(carve_phys, meta_carve_bytes);
        }
        carve_phys
    }

    fn reset(&mut self) {
        const EMPTY_ZONE: MemoryZone = MemoryZone::empty();
        self.zones = [EMPTY_ZONE; MAX_ZONES];
        self.zone_count = 0;
        self.bootstrap_meta_bytes = 0;
        self.allocation_failures = 0;
    }

    pub fn mark_reserved(&mut self, start_addr: usize, size: usize) {
        if size == 0 {
            return;
        }
        for i in 0..self.zone_count {
            self.zones[i].mark_reserved(start_addr, size);
        }
    }

    #[inline]
    fn locate_16k(&self, phys: usize) -> Option<(usize, usize)> {
        if (phys & (PAGE_SIZE - 1)) != 0 {
            return None;
        }
        for z in 0..self.zone_count {
            if let Some(idx) = self.zones[z].addr_to_frame_idx(phys) {
                return Some((z, idx));
            }
        }
        None
    }

    #[inline]
    fn locate_4k(&self, phys_4k: usize) -> Option<(usize, usize, usize)> {
        if (phys_4k & (SUBPAGE_SIZE_4K - 1)) != 0 {
            return None;
        }
        let parent = PhysFrame::from_addr(phys_4k).addr();
        let (z, idx) = self.locate_16k(parent)?;
        let sub = (phys_4k - parent) / SUBPAGE_SIZE_4K;
        Some((z, idx, sub))
    }

    pub fn alloc_frame(&mut self) -> Result<PhysFrame, MemoryError> {
        self.alloc_frame_owned(FrameOwner::Kernel16K)
    }

    pub fn alloc_frame_owned(&mut self, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        if owner == FrameOwner::Free {
            return Err(MemoryError::PermissionDenied);
        }
        for z in 0..self.zone_count {
            if let Ok(frame) = self.zones[z].alloc_frame_owned(owner) {
                return Ok(frame);
            }
        }
        self.allocation_failures += 1;
        Err(MemoryError::OutOfMemory)
    }

    /// Allocates a `16 KiB` frame at physical address `>= min_phys` across validated zones.
    pub fn alloc_frame_above(&mut self, min_phys: usize, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        if owner == FrameOwner::Free {
            return Err(MemoryError::PermissionDenied);
        }
        for z in 0..self.zone_count {
            let z_end = self.zones[z].ram_end();
            if z_end <= min_phys {
                continue;
            }
            let min_idx = if min_phys <= self.zones[z].ram_base {
                0
            } else {
                (min_phys - self.zones[z].ram_base + PAGE_SIZE - 1) / PAGE_SIZE
            };
            if let Ok(f) = self.zones[z].alloc_frame_from_idx(min_idx, owner) {
                return Ok(f);
            }
        }
        self.allocation_failures += 1;
        Err(MemoryError::OutOfMemory)
    }

    pub fn alloc_frame_in_zone(&mut self, zone_idx: usize, owner: FrameOwner) -> Result<PhysFrame, MemoryError> {
        if owner == FrameOwner::Free {
            return Err(MemoryError::PermissionDenied);
        }
        if zone_idx >= self.zone_count {
            return Err(MemoryError::InvalidFrameAddress(zone_idx));
        }
        match self.zones[zone_idx].alloc_frame_owned(owner) {
            Ok(f) => Ok(f),
            Err(e) => {
                self.allocation_failures += 1;
                Err(e)
            }
        }
    }

    pub fn alloc_contiguous_frames(&mut self, count: usize) -> Result<PhysFrame, MemoryError> {
        self.alloc_contiguous_frames_owned(count, FrameOwner::Kernel16K)
    }

    pub fn alloc_contiguous_frames_owned(
        &mut self,
        count: usize,
        owner: FrameOwner,
    ) -> Result<PhysFrame, MemoryError> {
        if count == 0 {
            return Err(MemoryError::InvalidFrameAddress(0));
        }
        if owner == FrameOwner::Free {
            return Err(MemoryError::PermissionDenied);
        }
        for z in 0..self.zone_count {
            if let Ok(f) = self.zones[z].alloc_contiguous_frames_owned(count, owner) {
                return Ok(f);
            }
        }
        self.allocation_failures += 1;
        Err(MemoryError::OutOfMemory)
    }

    /// Allocates an individual `4 KiB` subframe tracked with independent ownership and refcount `1`.
    pub fn alloc_4k_subframe(&mut self, owner: FrameOwner) -> Result<usize, MemoryError> {
        if owner == FrameOwner::Free || owner == FrameOwner::ReservedOrKernel {
            return Err(MemoryError::PermissionDenied);
        }
        for z in 0..self.zone_count {
            if let Ok(addr) = self.zones[z].alloc_4k_subframe(owner) {
                return Ok(addr);
            }
        }
        self.allocation_failures += 1;
        Err(MemoryError::OutOfMemory)
    }

    /// Allocates an individual `4 KiB` subframe specifically inside `zone_idx`.
    pub fn alloc_4k_subframe_in_zone(&mut self, zone_idx: usize, owner: FrameOwner) -> Result<usize, MemoryError> {
        if zone_idx >= self.zone_count {
            return Err(MemoryError::InvalidFrameAddress(zone_idx));
        }
        match self.zones[zone_idx].alloc_4k_subframe(owner) {
            Ok(addr) => Ok(addr),
            Err(e) => {
                self.allocation_failures += 1;
                Err(e)
            }
        }
    }

    /// Increments the reference count of an allocated `4 KiB` subframe (`CoW` / shared mapping).
    pub fn retain_4k(&mut self, phys_4k: usize) -> Result<u16, MemoryError> {
        let Some((z, idx, sub)) = self.locate_4k(phys_4k) else {
            return Err(MemoryError::InvalidFrameAddress(phys_4k));
        };
        let mask = self.zones[z].sub_mask(idx);
        if (mask & (1 << sub)) == 0 {
            return Err(MemoryError::FrameNotAllocated(phys_4k));
        }
        let cur = self.zones[z].sub_ref(idx, sub);
        let next = cur.checked_add(1).ok_or(MemoryError::RefcountOverflow)?;
        self.zones[z].set_sub_ref(idx, sub, next);
        Ok(next)
    }

    /// Decrements a `4 KiB` subframe reference; frees the parent 16 KiB frame ONLY when all 4 subframes reach `0`.
    pub fn release_4k(&mut self, phys_4k: usize) -> Result<u16, MemoryError> {
        let Some((z, idx, sub)) = self.locate_4k(phys_4k) else {
            return Err(MemoryError::InvalidFrameAddress(phys_4k));
        };
        let mask = self.zones[z].sub_mask(idx);
        let cur = self.zones[z].sub_ref(idx, sub);
        if (mask & (1 << sub)) == 0 || cur == 0 {
            return Err(MemoryError::DoubleFree(phys_4k));
        }
        let next = cur - 1;
        self.zones[z].set_sub_ref(idx, sub, next);
        if next > 0 {
            return Ok(next);
        }

        // Final reference to this 4K subframe disappeared: clear subframe slot.
        let new_mask = mask & !(1 << sub);
        self.zones[z].set_sub_mask(idx, new_mask);
        self.zones[z].set_sub_owner(idx, sub, FrameOwner::Free as u8);
        self.zones[z].subframes_allocated = self.zones[z].subframes_allocated.saturating_sub(1);

        // Parent 16 KiB frame is reclaimed ONLY when ZERO subframes remain active!
        if new_mask == 0 {
            let word = idx / 64;
            let bit = idx % 64;
            let w = self.zones[z].bitmap_word(word);
            if (w & (1 << bit)) != 0 {
                self.zones[z].set_bitmap_word(word, w & !(1 << bit));
                self.zones[z].allocated_count = self.zones[z].allocated_count.saturating_sub(1);
                self.zones[z].set_owner(idx, FrameOwner::Free as u8);
                self.zones[z].set_refcount(idx, 0);
            }
        }
        Ok(0)
    }

    pub fn refcount_4k(&self, phys_4k: usize) -> u16 {
        let Some((z, idx, sub)) = self.locate_4k(phys_4k) else {
            return 0;
        };
        self.zones[z].sub_ref(idx, sub)
    }

    pub fn owner_4k(&self, phys_4k: usize) -> FrameOwner {
        let Some((z, idx, sub)) = self.locate_4k(phys_4k) else {
            return FrameOwner::ReservedOrKernel;
        };
        FrameOwner::from_u8(self.zones[z].sub_owner(idx, sub))
    }

    pub fn is_16k_parent_busy_by_subframes(&self, frame: PhysFrame) -> bool {
        let Some((z, idx)) = self.locate_16k(frame.addr()) else {
            return false;
        };
        self.zones[z].sub_mask(idx) != 0
    }

    pub fn try_free_frame(&mut self, frame: PhysFrame) -> Result<(), MemoryError> {
        let addr = frame.addr();
        let Some((z, idx)) = self.locate_16k(addr) else {
            return Err(MemoryError::InvalidFrameAddress(addr));
        };
        let word = idx / 64;
        let bit = idx % 64;
        let w = self.zones[z].bitmap_word(word);
        if (w & (1 << bit)) == 0 {
            return Err(MemoryError::DoubleFree(addr));
        }
        if self.zones[z].sub_mask(idx) != 0 {
            // Never reclaim a 16 KiB parent frame while any 4 KiB subframe remains allocated/referenced!
            return Err(MemoryError::PermissionDenied);
        }
        let rc = self.zones[z].refcount(idx);
        if rc > 1 {
            self.zones[z].set_refcount(idx, rc - 1);
            return Ok(());
        }
        self.zones[z].set_bitmap_word(word, w & !(1 << bit));
        self.zones[z].allocated_count -= 1;
        self.zones[z].set_owner(idx, FrameOwner::Free as u8);
        self.zones[z].set_refcount(idx, 0);
        Ok(())
    }

    pub fn free_frame(&mut self, frame: PhysFrame) -> Result<(), MemoryError> {
        match self.try_free_frame(frame) {
            Err(MemoryError::DoubleFree(addr)) => {
                panic!("INV-MEM-003 VIOLATION: Double-free or freeing unallocated physical frame at 0x{:08x}!", addr);
            }
            other => other,
        }
    }

    pub fn inc_frame_ref(&mut self, frame: PhysFrame) -> Result<u16, MemoryError> {
        let Some((z, idx)) = self.locate_16k(frame.addr()) else {
            return Err(MemoryError::InvalidFrameAddress(frame.addr()));
        };
        let w = self.zones[z].bitmap_word(idx / 64);
        if (w & (1 << (idx % 64))) == 0 {
            return Err(MemoryError::FrameNotAllocated(frame.addr()));
        }
        let next = self.zones[z]
            .refcount(idx)
            .max(1)
            .checked_add(1)
            .ok_or(MemoryError::RefcountOverflow)?;
        self.zones[z].set_refcount(idx, next);
        Ok(next)
    }

    pub fn frame_refcount(&self, frame: PhysFrame) -> u16 {
        let Some((z, idx)) = self.locate_16k(frame.addr()) else {
            return 0;
        };
        self.zones[z].refcount(idx)
    }

    pub fn frame_owner(&self, frame: PhysFrame) -> FrameOwner {
        let Some((z, idx)) = self.locate_16k(frame.addr()) else {
            return FrameOwner::ReservedOrKernel;
        };
        FrameOwner::from_u8(self.zones[z].owner(idx))
    }

    pub fn transfer_frame_owner(&mut self, frame: PhysFrame, new_owner: FrameOwner) -> Result<(), MemoryError> {
        let Some((z, idx)) = self.locate_16k(frame.addr()) else {
            return Err(MemoryError::InvalidFrameAddress(frame.addr()));
        };
        if (self.zones[z].bitmap_word(idx / 64) & (1 << (idx % 64))) == 0 {
            return Err(MemoryError::FrameNotAllocated(frame.addr()));
        }
        self.zones[z].set_owner(idx, new_owner as u8);
        Ok(())
    }

    pub fn ram_base(&self) -> usize {
        if self.zone_count == 0 { 0 } else { self.zones[0].ram_base }
    }

    pub fn ram_end(&self) -> usize {
        if self.zone_count == 0 { 0 } else { self.zones[0].ram_end() }
    }

    pub fn zone_count(&self) -> usize {
        self.zone_count
    }

    pub fn bootstrap_meta_bytes(&self) -> usize {
        self.bootstrap_meta_bytes
    }

    pub fn allocation_failures(&self) -> usize {
        self.allocation_failures
    }

    pub fn total_frames(&self) -> usize {
        let mut s = 0;
        for z in 0..self.zone_count {
            s += self.zones[z].total_frames;
        }
        s
    }

    pub fn allocated_frames(&self) -> usize {
        let mut s = 0;
        for z in 0..self.zone_count {
            s += self.zones[z].allocated_count;
        }
        s
    }

    pub fn free_frames(&self) -> usize {
        self.total_frames().saturating_sub(self.allocated_frames())
    }

    pub fn zone_stats(&self, zone_idx: usize) -> Option<ZoneStats> {
        if zone_idx >= self.zone_count {
            return None;
        }
        let z = &self.zones[zone_idx];
        Some(ZoneStats {
            zone_index: zone_idx,
            ram_base: z.ram_base,
            total_frames: z.total_frames,
            allocated_frames: z.allocated_count,
            free_frames: z.total_frames.saturating_sub(z.allocated_count),
            subframes_allocated: z.subframes_allocated,
            flags: z.flags,
        })
    }

    pub fn subframe_stats(&self) -> (usize, usize, usize) {
        let mut alloc_4k = 0usize;
        let mut total_refs = 0usize;
        let mut shared_4k = 0usize;
        for z in 0..self.zone_count {
            let zone = &self.zones[z];
            for idx in 0..zone.total_frames {
                let mask = zone.sub_mask(idx);
                if mask != 0 {
                    for sub in 0..SUBFRAMES_PER_FRAME {
                        if (mask & (1 << sub)) != 0 {
                            let rc = zone.sub_ref(idx, sub) as usize;
                            alloc_4k += 1;
                            total_refs += rc;
                            if rc > 1 {
                                shared_4k += 1;
                            }
                        }
                    }
                }
            }
        }
        (alloc_4k, total_refs, shared_4k)
    }

    pub fn ownership_stats(&self) -> FrameOwnershipStats {
        let mut s = FrameOwnershipStats::default();
        for z in 0..self.zone_count {
            let zone = &self.zones[z];
            for idx in 0..zone.total_frames {
                match FrameOwner::from_u8(zone.owner(idx)) {
                    FrameOwner::Free => s.free += 1,
                    FrameOwner::ReservedOrKernel => s.reserved_or_kernel += 1,
                    FrameOwner::Kernel16K => s.kernel_16k += 1,
                    FrameOwner::KernelHeap => s.kernel_heap += 1,
                    FrameOwner::User4K => s.user_4k += 1,
                    FrameOwner::PageTable => s.page_table += 1,
                    FrameOwner::SharedMemory => s.shared_memory += 1,
                    FrameOwner::DmaBuffer => s.dma_buffer += 1,
                    FrameOwner::SlabPage => s.slab_page += 1,
                }
            }
        }
        s
    }

    pub fn is_frame_allocated(&self, frame: PhysFrame) -> bool {
        if let Some((z, idx)) = self.locate_16k(frame.addr()) {
            (self.zones[z].bitmap_word(idx / 64) & (1 << (idx % 64))) != 0
        } else {
            true
        }
    }

    pub fn is_range_allocatable(&self, start: usize, size: usize) -> bool {
        if size == 0 {
            return false;
        }
        let Some(end) = start.checked_add(size) else {
            return false;
        };
        for z in 0..self.zone_count {
            let zone = &self.zones[z];
            if zone.total_frames > 0 && start >= zone.ram_base && end <= zone.ram_end() {
                let first_idx = (start - zone.ram_base) / PAGE_SIZE;
                let last_idx = (end - 1 - zone.ram_base) / PAGE_SIZE;
                for idx in first_idx..=last_idx {
                    if (zone.bitmap_word(idx / 64) & (1 << (idx % 64))) != 0 {
                        return false;
                    }
                }
                return true;
            }
        }
        false
    }
}

#[allow(dead_code)]
fn find_clean_carveout(
    range_start: usize,
    range_end: usize,
    need_bytes: usize,
    exclusions: &[(usize, usize)],
) -> Option<usize> {
    if need_bytes == 0 || range_end <= range_start {
        return None;
    }
    let mut cur = (range_start + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    while cur.saturating_add(need_bytes) <= range_end {
        let cand_end = cur + need_bytes;
        let mut collided_end = 0usize;
        for &(ex_s, ex_sz) in exclusions {
            if ex_sz == 0 {
                continue;
            }
            let ex_e = ex_s.saturating_add(ex_sz);
            if cur < ex_e && cand_end > ex_s {
                collided_end = core::cmp::max(collided_end, ex_e);
            }
        }
        if collided_end == 0 {
            return Some(cur);
        }
        cur = (collided_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mark_reserved_clips_disjoint_and_overlapping_ranges() {
        let mut alloc = PageFrameAllocator::new();
        alloc.init(0x8000_0000, 16 * 1024 * 1024);
        assert_eq!(alloc.total_frames(), 1024);
        assert_eq!(alloc.allocated_frames(), 0);

        alloc.mark_reserved(0x9c00_0000, 0x0170_0000);
        assert_eq!(alloc.allocated_frames(), 0);

        alloc.mark_reserved(0x4000_0000, 0x1000_0000);
        assert_eq!(alloc.allocated_frames(), 0);

        alloc.mark_reserved(0x80f0_0000, 0x0110_0000);
        assert_eq!(alloc.allocated_frames(), 64);

        alloc.mark_reserved(0x7f00_0000, 0x0108_0000);
        assert_eq!(alloc.allocated_frames(), 96);
    }

    #[test]
    fn test_inward_16k_alignment_and_subpage_reservation_exclusion() {
        let mut alloc = PageFrameAllocator::new();
        alloc.init(0x8000_1000, 0x0002_2000);
        assert_eq!(alloc.ram_base(), 0x8000_4000);
        assert_eq!(alloc.ram_end(), 0x8002_0000);
        assert_eq!(alloc.total_frames(), 7);

        alloc.mark_reserved(0x8000_B000, 0x1000);
        assert!(!alloc.is_range_allocatable(0x8000_8000, PAGE_SIZE));
        assert!(!alloc.is_range_allocatable(0x8000_B000, 0x1000));
        assert!(alloc.is_range_allocatable(0x8000_4000, PAGE_SIZE));
        assert!(alloc.is_range_allocatable(0x8000_C000, PAGE_SIZE));

        for _ in 0..6 {
            let f = alloc.alloc_frame().expect("frame should be available");
            assert_eq!(f.addr() % PAGE_SIZE, 0);
            assert!(f.addr() >= 0x8000_4000 && f.addr() < 0x8002_0000);
            assert_ne!(f.addr(), 0x8000_8000);
        }
        assert_eq!(alloc.alloc_frame(), Err(MemoryError::OutOfMemory));
        assert!(!alloc.is_range_allocatable(0x8002_0000, PAGE_SIZE));
        assert!(!alloc.is_range_allocatable(usize::MAX - 0x100, 0x200));
    }

    #[test]
    fn test_alloc_contiguous_frames_skips_reserved_holes() {
        let mut alloc = PageFrameAllocator::new();
        alloc.init(0x8040_0000, 8 * PAGE_SIZE);
        alloc.mark_reserved(0x8040_4000, PAGE_SIZE);
        let run3 = alloc.alloc_contiguous_frames(3).expect("contiguous 3 frames should succeed");
        assert_eq!(run3.addr(), 0x8040_8000);
        alloc.free_frame(PhysFrame::from_addr(0x8040_C000)).unwrap();
        let tail3 = alloc.alloc_contiguous_frames(3).expect("tail 3 frames should succeed");
        assert_eq!(tail3.addr(), 0x8041_4000);
    }

    #[test]
    fn test_multi_zone_6gb_and_4k_subframe_refcounting() {
        let mut alloc = PageFrameAllocator::new();
        // Two high-memory DRAM banks totaling 6 GiB (> 1 GiB old limit!)
        let zones = [
            (0x8000_0000usize, 2usize * 1024 * 1024 * 1024, true),
            (0x1_0000_0000usize, 4usize * 1024 * 1024 * 1024, false),
        ];
        let excl = [(0x8008_0000usize, 0x0040_0000usize)];
        alloc.init_zones(&zones, &excl, 256 * 1024 * 1024);
        assert_eq!(alloc.zone_count(), 2);
        assert_eq!(alloc.total_frames(), 393_216);

        // Allocate a 4K subframe specifically from Zone 1 (> 4 GiB high physical address!)
        let sub0 = alloc.alloc_4k_subframe_in_zone(1, FrameOwner::User4K).unwrap();
        let sub1 = alloc.alloc_4k_subframe_in_zone(1, FrameOwner::PageTable).unwrap();
        assert!(sub0 >= 0x1_0000_0000);
        let parent = PhysFrame::from_addr(sub0);
        assert_eq!(PhysFrame::from_addr(sub1), parent);
        assert!(alloc.is_16k_parent_busy_by_subframes(parent));
        assert_eq!(alloc.try_free_frame(parent), Err(MemoryError::PermissionDenied));

        // Retain & release sub0 (1 -> 2 -> 1 -> 0): parent stays allocated because sub1 is live!
        assert_eq!(alloc.retain_4k(sub0).unwrap(), 2);
        assert_eq!(alloc.release_4k(sub0).unwrap(), 1);
        assert!(alloc.is_16k_parent_busy_by_subframes(parent));
        assert_eq!(alloc.release_4k(sub0).unwrap(), 0);
        assert!(alloc.is_frame_allocated(parent));

        // Final release of sub1 reclaims the 16 KiB parent frame cleanly!
        assert_eq!(alloc.release_4k(sub1).unwrap(), 0);
        assert!(!alloc.is_frame_allocated(parent));
        assert_eq!(alloc.release_4k(sub1), Err(MemoryError::DoubleFree(sub1)));
    }
}

//! Dedicated ASID (Address Space Identifier) Lifecycle Manager
//! Enforces hardware ASID allocation, tracking, TLB invalidation, and rollover.
//! Compliant with ARMv8-A architecture (ARM DDI 0487) and DEF-MMU-002 requirements.

use core::arch::asm;
use crate::mm::frame::MemoryError;
use crate::sync::Spinlock;

/// Maximum number of tracked concurrent ASIDs in the hardware allocation bitmap (full 16-bit range)
pub const MAX_TRACKED_ASIDS: usize = 65536;
const BITMAP_WORDS: usize = MAX_TRACKED_ASIDS / 64;

/// Dedicated ASID Allocator managing lifecycle, active ownership, and rollover
pub struct AsidAllocator {
    bitmap: [u64; BITMAP_WORDS],
    generation: u64,
    asid_16bit: bool,
    active_count: usize,
}

impl AsidAllocator {
    pub const fn new() -> Self {
        let mut bitmap = [0u64; BITMAP_WORDS];
        // Mark ASID 0 as reserved (kernel / bootstrap)
        bitmap[0] = 1;
        Self {
            bitmap,
            generation: 1,
            asid_16bit: false,
            active_count: 0,
        }
    }

    /// Configures ASID width based on CPU feature detection (ID_AA64MMFR0_EL1.ASIDBits)
    pub fn set_asid_width(&mut self, asid_16bit: bool) {
        self.asid_16bit = asid_16bit;
    }

    pub fn is_16bit(&self) -> bool {
        self.asid_16bit
    }

    /// Returns the maximum allowable ASID according to configured hardware width:
    /// - 8-bit ASID: max 255 (respects hardware width strictly)
    /// - 16-bit ASID: max 65535 (full 16-bit hardware capacity)
    #[inline(always)]
    pub fn max_asid(&self) -> u16 {
        if self.asid_16bit {
            (MAX_TRACKED_ASIDS - 1) as u16
        } else {
            255
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn active_count(&self) -> usize {
        self.active_count
    }

    /// Checks if a specific ASID is currently allocated to an active address space
    pub fn is_allocated(&self, asid: u16) -> bool {
        if asid == 0 || asid > self.max_asid() {
            return false;
        }
        let word_idx = (asid as usize) / 64;
        let bit_idx = (asid as usize) % 64;
        (self.bitmap[word_idx] & (1 << bit_idx)) != 0
    }

    /// Allocates a unique hardware ASID with lifecycle and rollover protection.
    /// Strictly guarantees ASIDs outside configured hardware width (8-bit vs 16-bit)
    /// are never issued.
    /// Guarantees active ASIDs held by live address spaces are NEVER recycled or corrupted.
    pub fn alloc_asid(&mut self) -> Result<u16, MemoryError> {
        let max_val = self.max_asid();
        let max_words = ((max_val as usize) + 64) / 64;

        for word_idx in 0..max_words {
            let word = self.bitmap[word_idx];
            if word != u64::MAX {
                let bit_idx = (!word).trailing_zeros() as usize;
                let asid = (word_idx * 64 + bit_idx) as u16;
                if asid <= max_val {
                    self.bitmap[word_idx] |= 1 << bit_idx;
                    self.active_count += 1;
                    return Ok(asid);
                }
            }
        }

        Err(MemoryError::OutOfMemory)
    }

    /// Releases an allocated ASID and performs architectural ASID TLB invalidation
    pub fn free_asid(&mut self, asid: u16) {
        if asid == 0 || asid > self.max_asid() {
            return;
        }

        let word_idx = (asid as usize) / 64;
        let bit_idx = (asid as usize) % 64;

        if (self.bitmap[word_idx] & (1 << bit_idx)) != 0 {
            self.bitmap[word_idx] &= !(1 << bit_idx);
            self.active_count = self.active_count.saturating_sub(1);

            // Canonical TLB invalidation for the released ASID to prevent stale translations
            Self::invalidate_asid_tlb(asid);
        }
    }

    /// Triggers an ASID generation rollover: invalidates all non-global TLB entries
    /// across the Inner Shareable domain and resets allocation scan pointer.
    /// Invariant: Live address spaces retain their ASIDs; active allocation bits are preserved.
    pub fn trigger_rollover(&mut self) {
        self.generation = self.generation.wrapping_add(1);

        // Architectural full inner-shareable non-global TLB invalidation
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vmalle1is",
                "dsb ish",
                "isb",
                options(nostack)
            );
        }
    }

    /// Broadcasts an ASID TLB invalidation across all CPU cores
    #[inline(always)]
    pub fn invalidate_asid_tlb(asid: u16) {
        let asid_val = (asid as u64) << 48;
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi aside1is, {}",
                "dsb ish",
                "isb",
                in(reg) asid_val,
                options(nostack)
            );
        }
    }
}

/// Global Thread-Safe ASID Allocator
pub static ASID_ALLOCATOR: Spinlock<AsidAllocator> = Spinlock::new(AsidAllocator::new());


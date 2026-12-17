//! Dedicated ASID (Address Space Identifier) Lifecycle Manager
//! Enforces hardware ASID allocation, tracking, TLB invalidation, and rollover.
//! Compliant with ARMv8-A architecture (ARM DDI 0487) and DEF-MMU-002 requirements.

use crate::mm::frame::MemoryError;
use crate::sync::{LockRank, Spinlock};

/// Maximum number of tracked concurrent ASIDs in the hardware allocation bitmap (full 16-bit range)
pub const MAX_TRACKED_ASIDS: usize = 65536;
const BITMAP_WORDS: usize = MAX_TRACKED_ASIDS / 64;

/// Dedicated ASID Allocator managing lifecycle, active ownership, and rollover
pub struct AsidAllocator {
    bitmap: [u64; BITMAP_WORDS],
    generation: u64,
    rollovers: u64,
    next_cursor: u16,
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
            rollovers: 0,
            next_cursor: 1,
            asid_16bit: false,
            active_count: 0,
        }
    }

    /// Configures ASID width based on CPU feature detection (ID_AA64MMFR0_EL1.ASIDBits)
    pub fn set_asid_width(&mut self, asid_16bit: bool) {
        self.asid_16bit = asid_16bit;
        if !asid_16bit && self.next_cursor > 255 {
            self.next_cursor = 1;
        }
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

    pub fn rollovers(&self) -> u64 {
        self.rollovers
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

    /// Allocates an ASID along with its active generation using a monotonic round-robin cursor.
    /// When the cursor reaches the end of the hardware ASID range (`255` or `65535`), triggers an
    /// ASID generation rollover (`generation += 1`, `rollovers += 1`, global `TLBI`) before wrapping
    /// back to `1`, while strictly skipping all bits held by live address spaces (`bitmap`).
    pub fn alloc_asid_generational(&mut self) -> Result<(u16, u64), MemoryError> {
        let max_val = self.max_asid();
        if self.active_count >= max_val as usize {
            return Err(MemoryError::OutOfMemory);
        }

        let start = if self.next_cursor == 0 || self.next_cursor > max_val {
            self.trigger_rollover();
            1u16
        } else {
            self.next_cursor
        };

        for cand in start..=max_val {
            let word_idx = (cand as usize) / 64;
            let bit_idx = (cand as usize) % 64;
            if (self.bitmap[word_idx] & (1u64 << bit_idx)) == 0 {
                self.bitmap[word_idx] |= 1u64 << bit_idx;
                self.active_count += 1;
                self.next_cursor = cand.saturating_add(1);
                return Ok((cand, self.generation));
            }
        }

        // Remaining ASIDs above `start` were all held live: roll generation over cleanly.
        self.trigger_rollover();
        for cand in 1..=max_val {
            let word_idx = (cand as usize) / 64;
            let bit_idx = (cand as usize) % 64;
            if (self.bitmap[word_idx] & (1u64 << bit_idx)) == 0 {
                self.bitmap[word_idx] |= 1u64 << bit_idx;
                self.active_count += 1;
                self.next_cursor = cand.saturating_add(1);
                return Ok((cand, self.generation));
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
        self.rollovers = self.rollovers.wrapping_add(1);
        self.next_cursor = 1;
        crate::mm::tlb::invalidate_all();
    }

    /// Broadcasts an ASID TLB invalidation across all CPU cores
    #[inline(always)]
    pub fn invalidate_asid_tlb(asid: u16) {
        crate::mm::tlb::invalidate_asid(asid);
    }
}

/// Global Thread-Safe ASID Allocator
pub static ASID_ALLOCATOR: Spinlock<AsidAllocator> =
    Spinlock::new_ranked(AsidAllocator::new(), LockRank::AsidAllocator, true);

/// Allocates a generational ASID safely under SMP without holding `ASID_ALLOCATOR`
/// across remote-CPU TLB shootdown acknowledgements when generation rollover occurs.
pub fn alloc_asid_generational_smp() -> Result<(u16, u64), MemoryError> {
    let (asid, gen, rolled_over) = {
        let mut guard = ASID_ALLOCATOR.lock_irqsave();
        let before = guard.rollovers();
        let (a, g) = guard.alloc_asid_generational()?;
        let rolled = guard.rollovers() > before;
        (a, g, rolled)
    };
    if rolled_over {
        #[cfg(all(not(test), target_os = "none"))]
        {
            let cur_cpu = crate::arch::aarch64::percpu::current_cpu_id();
            let online = crate::smp::hw_online_cpu_mask();
            if online.count_ones() > 1 {
                let _ = crate::mm::tlb::shootdown_remote_cpus(online, None, cur_cpu);
            }
        }
    }
    Ok((asid, gen))
}


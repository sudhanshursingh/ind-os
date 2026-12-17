//! Freestanding Spinlock for IndK Microkernel
//! Implements mutual exclusion, IRQ-safe locking, and lock-rank tracking without heap allocation.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Acyclic kernel lock hierarchy ranks (1 = outermost, 20 = innermost/leaf).
/// Any ranked lock acquired while holding a lock of equal or higher rank indicates
/// either recursive acquisition or lock-order inversion.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LockRank {
    Unranked = 0,
    Scheduler = 1,
    ProcessManager = 2,
    CurrentProcess = 3,
    IrqBroker = 4,
    NotificationRegistry = 5,
    EndpointRegistry = 6,
    ShmRegistry = 7,
    NamespaceRegistry = 8,
    ObjectTable = 9,
    ConsentBroker = 10,
    PolicyEngine = 11,
    AuditLog = 12,
    Filesystem = 13,
    Storage = 14,
    SlabAllocator = 15,
    FrameAllocator = 16,
    AsidAllocator = 17,
    HardwareInventory = 18,
    Gic = 19,
    InputQueue = 20,
    Ramoops = 21,
    Console = 22,
    Heap = 23,
}

const MAX_RANK_CPUS: usize = 8;
static HELD_RANKS: [AtomicU64; MAX_RANK_CPUS] = [const { AtomicU64::new(0) }; MAX_RANK_CPUS];
static LOCK_ORDER_VIOLATIONS: AtomicU64 = AtomicU64::new(0);
static IRQ_SAFETY_VIOLATIONS: AtomicU64 = AtomicU64::new(0);
static PANIC_ON_RANK_VIOLATION: AtomicBool = AtomicBool::new(true);

#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
static HOST_RANK_SLOT_FN: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
pub fn register_host_rank_slot_fn(f: fn() -> usize) {
    HOST_RANK_SLOT_FN.store(f as usize, Ordering::Release);
}

#[inline]
fn current_cpu_slot() -> usize {
    #[cfg(all(target_arch = "aarch64", target_os = "none"))]
    {
        crate::arch::aarch64::percpu::current_cpu_id() % MAX_RANK_CPUS
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
    {
        let raw = HOST_RANK_SLOT_FN.load(Ordering::Acquire);
        if raw != 0 {
            // SAFETY: Registered pure `fn() -> usize` host thread-slot provider.
            let f: fn() -> usize = unsafe { core::mem::transmute(raw) };
            return f() % MAX_RANK_CPUS;
        }
        0
    }
}

#[inline]
pub fn lock_order_violations() -> u64 {
    LOCK_ORDER_VIOLATIONS.load(Ordering::Acquire)
}

#[inline]
pub fn irq_safety_violations() -> u64 {
    IRQ_SAFETY_VIOLATIONS.load(Ordering::Acquire)
}

#[inline]
pub fn held_ranks_mask() -> u64 {
    HELD_RANKS[current_cpu_slot()].load(Ordering::Acquire)
}

#[inline]
pub fn set_panic_on_rank_violation(panic: bool) {
    PANIC_ON_RANK_VIOLATION.store(panic, Ordering::Release);
}

#[inline]
pub fn reset_lock_tracker_for_test() {
    for cpu in &HELD_RANKS {
        cpu.store(0, Ordering::Release);
    }
    LOCK_ORDER_VIOLATIONS.store(0, Ordering::Release);
    IRQ_SAFETY_VIOLATIONS.store(0, Ordering::Release);
}

#[inline]
fn check_and_push_rank(rank: LockRank, using_irqsave: bool, irq_shared: bool) -> u64 {
    #[cfg(target_os = "none")]
    if irq_shared && !using_irqsave && crate::interrupts::are_interrupts_enabled() {
        IRQ_SAFETY_VIOLATIONS.fetch_add(1, Ordering::Relaxed);
    }
    let _ = (using_irqsave, irq_shared);

    let r = rank as u32;
    if r == 0 || r >= 64 {
        return 0;
    }

    let bit = 1u64 << r;
    let slot_idx = current_cpu_slot();
    let slot = &HELD_RANKS[slot_idx];
    let prev = slot.load(Ordering::Acquire);
    if (prev >> r) != 0 {
        LOCK_ORDER_VIOLATIONS.fetch_add(1, Ordering::Relaxed);
        #[cfg(any(debug_assertions, test))]
        if PANIC_ON_RANK_VIOLATION.load(Ordering::Acquire) {
            #[cfg(target_os = "none")]
            crate::println!(
                "[LOCK-RANK] violation acquiring LockRank::{:?} (rank={}, held_mask={:#x}, slot={})",
                rank, r, prev, slot_idx
            );
            panic!(
                "Lock order violation acquiring LockRank::{:?} (rank={}, held_mask={:#x})",
                rank, r, prev
            );
        }
    }

    if (prev & bit) != 0 {
        // Recursive acquisition when panic-on-violation is disabled: do not clear outer bit on Drop.
        return 0;
    }

    slot.fetch_or(bit, Ordering::AcqRel);
    bit
}

#[inline]
fn pop_rank_bit(bit: u64) {
    if bit != 0 {
        HELD_RANKS[current_cpu_slot()].fetch_and(!bit, Ordering::AcqRel);
    }
}

#[repr(C)]
pub struct Spinlock<T> {
    locked: AtomicBool,
    rank: LockRank,
    irq_shared: bool,
    data: UnsafeCell<T>,
}

// SAFETY: Spinlock provides synchronized mutual exclusion across threads/cores.
unsafe impl<T: Send> Sync for Spinlock<T> {}
// SAFETY: Spinlock provides synchronized mutual exclusion across threads/cores.
unsafe impl<T: Send> Send for Spinlock<T> {}

impl<T> Spinlock<T> {
    pub const fn new(data: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            rank: LockRank::Unranked,
            irq_shared: false,
            data: UnsafeCell::new(data),
        }
    }

    /// Creates a ranked spinlock participating in global lock-order & IRQ-safety verification.
    pub const fn new_ranked(data: T, rank: LockRank, irq_shared: bool) -> Self {
        Self {
            locked: AtomicBool::new(false),
            rank,
            irq_shared,
            data: UnsafeCell::new(data),
        }
    }

    #[inline]
    pub const fn rank(&self) -> LockRank {
        self.rank
    }

    #[inline]
    pub const fn is_irq_shared(&self) -> bool {
        self.irq_shared
    }

    pub fn lock(&self) -> SpinlockGuard<'_, T> {
        let rank_bit = check_and_push_rank(self.rank, false, self.irq_shared);
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        SpinlockGuard {
            lock: self,
            rank_bit,
        }
    }

    pub fn try_lock(&self) -> Option<SpinlockGuard<'_, T>> {
        let rank_bit = check_and_push_rank(self.rank, false, self.irq_shared);
        if self
            .locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            Some(SpinlockGuard {
                lock: self,
                rank_bit,
            })
        } else {
            pop_rank_bit(rank_bit);
            None
        }
    }

    /// Acquires lock while masking local IRQs and saving prior DAIF state (INV-INT-002).
    pub fn lock_irqsave(&self) -> IrqSafeSpinlockGuard<'_, T> {
        let prev_daif = crate::interrupts::disable_interrupts_save();
        let rank_bit = check_and_push_rank(self.rank, true, self.irq_shared);
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        IrqSafeSpinlockGuard {
            lock: self,
            prev_daif,
            rank_bit,
        }
    }

    /// Non-blocking IRQ-safe acquisition attempt; restores DAIF immediately on contention.
    pub fn try_lock_irqsave(&self) -> Option<IrqSafeSpinlockGuard<'_, T>> {
        let prev_daif = crate::interrupts::disable_interrupts_save();
        let rank_bit = check_and_push_rank(self.rank, true, self.irq_shared);
        if self
            .locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            Some(IrqSafeSpinlockGuard {
                lock: self,
                prev_daif,
                rank_bit,
            })
        } else {
            pop_rank_bit(rank_bit);
            crate::interrupts::restore_interrupts(prev_daif);
            None
        }
    }
}

pub struct SpinlockGuard<'a, T> {
    lock: &'a Spinlock<T>,
    rank_bit: u64,
}

impl<T> Deref for SpinlockGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        // SAFETY: Lock is held via atomic acquire barrier.
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinlockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: Lock is held exclusively via atomic acquire barrier.
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinlockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
        pop_rank_bit(self.rank_bit);
    }
}

/// Guard that restores previous interrupt mask state when released (INV-INT-002)
pub struct IrqSafeSpinlockGuard<'a, T> {
    lock: &'a Spinlock<T>,
    prev_daif: u64,
    rank_bit: u64,
}

impl<T> Deref for IrqSafeSpinlockGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        // SAFETY: Lock is held exclusively and interrupts are disabled.
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for IrqSafeSpinlockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: Lock is held exclusively and interrupts are disabled.
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for IrqSafeSpinlockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
        pop_rank_bit(self.rank_bit);
        crate::interrupts::restore_interrupts(self.prev_daif);
    }
}

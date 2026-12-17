//! M1-C Host Verification Suite (`DEF-P0-02`):
//! Exercises the real kernel `Spinlock` + `LockRank` implementation from
//! `kernel/src/sync/spinlock.rs` with a virtual AArch64 `DAIF` interrupt-mask register.
//!
//! Run with:
//! `rustc --edition 2021 --test tools/m1c_sync_host_test.rs -o /tmp/indos_m1c_test && /tmp/indos_m1c_test --test-threads=1`

#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, Ordering};

const PSR_I_BIT: u64 = 1 << 7;

/// Simulated AArch64 DAIF register (bit 7 = I-bit IRQ mask).
static SIM_DAIF: AtomicU64 = AtomicU64::new(0);

mod interrupts {
    use super::{Ordering, PSR_I_BIT, SIM_DAIF};

    #[inline]
    pub fn set_simulated_daif(val: u64) {
        SIM_DAIF.store(val, Ordering::SeqCst);
    }

    #[inline]
    pub fn simulated_daif() -> u64 {
        SIM_DAIF.load(Ordering::SeqCst)
    }

    #[inline]
    pub fn are_interrupts_enabled() -> bool {
        (SIM_DAIF.load(Ordering::SeqCst) & PSR_I_BIT) == 0
    }

    #[inline]
    pub fn disable_interrupts_save() -> u64 {
        SIM_DAIF.fetch_or(PSR_I_BIT, Ordering::SeqCst)
    }

    #[inline]
    pub fn restore_interrupts(prev_daif: u64) {
        if (prev_daif & PSR_I_BIT) == 0 {
            SIM_DAIF.fetch_and(!PSR_I_BIT, Ordering::SeqCst);
        }
    }
}

#[path = "../kernel/src/sync/spinlock.rs"]
mod spinlock;

#[cfg(test)]
mod tests {
    use super::interrupts;
    use super::spinlock::{
        held_ranks_mask, lock_order_violations, reset_lock_tracker_for_test,
        set_panic_on_rank_violation, LockRank, Spinlock,
    };
    use std::sync::Mutex;

    // Serialize tests sharing global CPU0 simulated DAIF/rank state.
    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn init_sim(initial_daif: u64) -> std::sync::MutexGuard<'static, ()> {
        let g = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        interrupts::set_simulated_daif(initial_daif);
        reset_lock_tracker_for_test();
        set_panic_on_rank_violation(true);
        g
    }

    #[test]
    fn test_a_daif_preservation_enabled_disabled_nested_and_early_return() {
        let _serial = init_sim(0x0); // IRQs enabled (I = 0)
        static SCHED: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::Scheduler, true);
        static IPC: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::EndpointRegistry, true);
        static CON: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::Console, true);

        // 1. Acquire with IRQs enabled -> masks I bit; drop restores I = 0.
        assert!(interrupts::are_interrupts_enabled());
        {
            let mut g = SCHED.lock_irqsave();
            *g = 11;
            assert!(!interrupts::are_interrupts_enabled(), "IRQs must be masked while lock held");
        }
        assert!(interrupts::are_interrupts_enabled(), "IRQs must be restored after release");

        // 2. Acquire with IRQs already masked (plus D/A/F bits 0x140 preserved).
        interrupts::set_simulated_daif(0x140 | (1 << 7));
        {
            let _g = IPC.lock_irqsave();
            assert!(!interrupts::are_interrupts_enabled());
        }
        assert_eq!(
            interrupts::simulated_daif(),
            0x140 | (1 << 7),
            "Prior masked DAIF and D/A/F bits must remain intact"
        );

        // 3. Nested IRQ-safe guards must not prematurely re-enable IRQs on inner drop.
        interrupts::set_simulated_daif(0x0);
        {
            let _outer = SCHED.lock_irqsave();
            assert!(!interrupts::are_interrupts_enabled());
            {
                let _inner = IPC.lock_irqsave();
                assert!(!interrupts::are_interrupts_enabled());
                {
                    let _leaf = CON.lock_irqsave();
                    assert!(!interrupts::are_interrupts_enabled());
                }
                assert!(!interrupts::are_interrupts_enabled(), "Leaf drop must not unmask under inner");
            }
            assert!(!interrupts::are_interrupts_enabled(), "Inner drop must not unmask under outer");
        }
        assert!(interrupts::are_interrupts_enabled(), "Outermost drop must restore enabled IRQs");

        // 4. Early-return RAII restoration.
        fn early_exit(lock: &Spinlock<u32>) -> Result<(), &'static str> {
            let mut v = lock.lock_irqsave();
            *v += 1;
            assert!(!interrupts::are_interrupts_enabled());
            Err("bail_early")
        }
        assert_eq!(early_exit(&SCHED), Err("bail_early"));
        assert!(interrupts::are_interrupts_enabled(), "Early return must drop guard & restore DAIF");
    }

    #[test]
    fn test_a2_try_lock_irqsave_restores_daif_and_rank_on_contention() {
        let _serial = init_sim(0x0);
        static LOCK_UNRANKED: Spinlock<u32> = Spinlock::new(7);

        let g = LOCK_UNRANKED.try_lock_irqsave().expect("uncontended try_lock_irqsave succeeds");
        assert!(!interrupts::are_interrupts_enabled());

        // Contended attempt inside IRQ-disabled critical section leaves IRQs disabled cleanly.
        assert!(LOCK_UNRANKED.try_lock_irqsave().is_none());
        assert!(!interrupts::are_interrupts_enabled());
        drop(g);
        assert!(interrupts::are_interrupts_enabled());
    }

    #[test]
    fn test_b_mutual_exclusion_contention_and_memory_ordering() {
        let _serial = init_sim(0x0);
        static SHARED: Spinlock<(u64, u64)> = Spinlock::new((0, 0));

        assert!(SHARED.try_lock().is_some());
        {
            let _held = SHARED.lock();
            assert!(SHARED.try_lock().is_none(), "Contended try_lock must return None");
        }
        assert!(SHARED.try_lock().is_some(), "RAII drop must release lock");

        std::thread::scope(|s| {
            for t in 0..4u64 {
                s.spawn(move || {
                    for i in 0..2_000u64 {
                        let mut guard = SHARED.lock();
                        guard.0 += 1;
                        guard.1 ^= t.wrapping_add(i);
                    }
                });
            }
        });

        let final_val = SHARED.lock();
        assert_eq!(final_val.0, 8_000, "Mutual exclusion lost increments");
        assert_eq!(held_ranks_mask(), 0);
    }

    #[test]
    fn test_c_valid_hierarchy_and_allocator_rank_order() {
        let _serial = init_sim(0x0);
        static SCHED: Spinlock<u32> = Spinlock::new_ranked(1, LockRank::Scheduler, true);
        static PROCMGR: Spinlock<u32> = Spinlock::new_ranked(2, LockRank::ProcessManager, true);
        static EP: Spinlock<u32> = Spinlock::new_ranked(3, LockRank::EndpointRegistry, true);
        static OBJ: Spinlock<u32> = Spinlock::new_ranked(4, LockRank::ObjectTable, true);
        static SLAB: Spinlock<u32> = Spinlock::new_ranked(5, LockRank::SlabAllocator, true);
        static FRAME: Spinlock<u32> = Spinlock::new_ranked(6, LockRank::FrameAllocator, true);
        static CON: Spinlock<u32> = Spinlock::new_ranked(7, LockRank::Console, true);
        static HEAP: Spinlock<u32> = Spinlock::new_ranked(8, LockRank::Heap, true);

        {
            let _s = SCHED.lock_irqsave();
            let _p = PROCMGR.lock_irqsave();
            let _e = EP.lock_irqsave();
            let _o = OBJ.lock_irqsave();
            let _sl = SLAB.lock_irqsave();
            let _fr = FRAME.lock_irqsave();
            let _c = CON.lock_irqsave();
            let _h = HEAP.lock_irqsave();
            assert_ne!(held_ranks_mask(), 0);
            assert_eq!(lock_order_violations(), 0);
        }
        assert_eq!(held_ranks_mask(), 0, "All rank bits must clear on drop");
        assert!(interrupts::are_interrupts_enabled());
    }

    #[test]
    fn test_c2_detects_allocator_inversion_and_recursive_deadlock() {
        let _serial = init_sim(0x0);
        static SLAB: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::SlabAllocator, true);
        static FRAME: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::FrameAllocator, true);
        static SCHED: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::Scheduler, true);

        // 1. Allocator lock inversion: holding FRAME_ALLOCATOR then acquiring SLAB_ALLOCATOR must trip.
        let res_inv = std::panic::catch_unwind(|| {
            let _fr = FRAME.lock_irqsave();
            let _sl = SLAB.lock_irqsave();
        });
        assert!(res_inv.is_err(), "FRAME -> SLAB lock inversion must panic in debug/test");
        assert!(lock_order_violations() >= 1);

        // Clean up after unwind before next case
        reset_lock_tracker_for_test();
        interrupts::set_simulated_daif(0x0);

        // 2. Recursive same-rank acquisition must be caught BEFORE spinning forever.
        let res_rec = std::panic::catch_unwind(|| {
            let _s1 = SCHED.lock_irqsave();
            let _s2 = SCHED.lock_irqsave();
        });
        assert!(res_rec.is_err(), "Recursive SCHEDULER acquire must be caught immediately");
        assert!(lock_order_violations() >= 1);
    }

    #[test]
    fn test_d_simulated_irq_reentry_blocked_by_lock_irqsave() {
        let _serial = init_sim(0x0);
        static SCHED: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::Scheduler, true);
        static GIC: Spinlock<u32> = Spinlock::new_ranked(0, LockRank::Gic, true);
        let mut irq_preempted_while_sched_held = false;
        let mut ticks = 0u32;

        // Syscall holds SCHEDULER via lock_irqsave; pending timer IRQ only runs when IRQs unmask.
        {
            let mut s = SCHED.lock_irqsave();
            *s += 1;

            // Simulate pending timer interrupt check on the same CPU:
            if interrupts::are_interrupts_enabled() {
                irq_preempted_while_sched_held = true;
                let _g = GIC.lock_irqsave();
                let _s_irq = SCHED.lock_irqsave(); // would deadlock on same core if delivered here!
            }
        }
        assert!(
            !irq_preempted_while_sched_held,
            "Same-core timer IRQ must stay deferred while SCHEDULER irqsave lock is held"
        );

        // Once outermost lock drops, DAIF.I is restored and deferred IRQ fires safely.
        assert!(interrupts::are_interrupts_enabled());
        {
            let _g = GIC.lock_irqsave();
            ticks += 1;
        }
        {
            let mut s_irq = SCHED.lock_irqsave();
            *s_irq += 1;
        }
        assert_eq!(ticks, 1);
        assert_eq!(*SCHED.lock_irqsave(), 2);
        assert_eq!(lock_order_violations(), 0);
    }
}

//! Interrupt & Exception Management Subsystem for IndK
//! Implements IRQ dispatch, critical section discipline, and timer tick tracking.
//! Compliant with INDOS-SPEC-IRQ-01 and machine invariants INV-INT-001..004.

use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};
use crate::drivers::{gicv2::{GIC, SPURIOUS_IRQ}, gicv3, timer::{self, TIMER_IRQ, DEFAULT_TICK_HZ}};

const PLATFORM: &str = env!("INDK_PLATFORM");

/// Global monotonic timer tick counter (100 Hz / 10ms per tick)
static SYSTEM_TICKS: AtomicU64 = AtomicU64::new(0);

/// Spurious interrupt counter (INV-INT-001 / INV-IRQ-003)
static SPURIOUS_INTERRUPTS: AtomicU64 = AtomicU64::new(0);

/// Unexpected (non-timer) interrupt counter on hardware path
static UNEXPECTED_INTERRUPTS: AtomicU64 = AtomicU64::new(0);

/// Checks whether IRQ interrupts are currently unmasked on this core
#[inline]
pub fn are_interrupts_enabled() -> bool {
    let daif: u64;
    // SAFETY: Reading DAIF is architecturally defined and side-effect free.
    unsafe {
        asm!("mrs {}, daif", out(reg) daif, options(nomem, nostack));
    }
    // Bit 7 is the IRQ mask bit (1 = masked/disabled, 0 = unmasked/enabled)
    (daif & (1 << 7)) == 0
}

#[inline]
fn use_gicv3_dispatch() -> bool {
    PLATFORM == "hanoip" || gicv3::is_gicv3_dtb_mode()
}

/// Unmasks IRQ interrupts on current core (msr daifclr, #2)
#[inline]
pub fn enable_interrupts() {
    if use_gicv3_dispatch() && !gicv3::is_irq_dispatch_ready() {
        return;
    }
    // SAFETY: Modifying DAIF to clear IRQ mask enables hardware interrupt delivery.
    unsafe {
        asm!("msr daifclr, #2", "isb", options(nomem, nostack));
    }
}

/// Masks IRQ interrupts on current core (msr daifset, #2)
#[inline]
pub fn disable_interrupts() {
    // SAFETY: Modifying DAIF to set IRQ mask enters a critical section.
    unsafe {
        asm!("msr daifset, #2", "isb", options(nomem, nostack));
    }
}

/// Disables interrupts and returns the previous DAIF register state
#[inline]
pub fn disable_interrupts_save() -> u64 {
    let daif: u64;
    // SAFETY: Reading DAIF and setting IRQ mask bit (#2) in one asm block prevents reordering.
    unsafe {
        asm!(
            "mrs {}, daif",
            "msr daifset, #2",
            "isb",
            out(reg) daif,
            options(nomem, nostack)
        );
    }
    daif
}

/// Restores interrupts to the previous state specified by `daif`
#[inline]
pub fn restore_interrupts(prev_daif: u64) {
    if use_gicv3_dispatch() && !gicv3::is_irq_dispatch_ready() {
        return;
    }
    // If the IRQ mask bit (bit 7) was 0 previously, re-enable interrupts
    if (prev_daif & (1 << 7)) == 0 {
        enable_interrupts();
    }
}

/// RAII Guard for scoped critical sections (INV-INT-002)
pub struct CriticalSectionGuard {
    prev_daif: u64,
}

impl Drop for CriticalSectionGuard {
    fn drop(&mut self) {
        restore_interrupts(self.prev_daif);
    }
}

/// Executes closure `f` inside an interrupt-disabled critical section (INV-INT-002)
#[inline]
pub fn without_interrupts<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    let guard = CriticalSectionGuard {
        prev_daif: disable_interrupts_save(),
    };
    let result = f();
    drop(guard);
    result
}

/// Initializes GICv2 on QEMU virt; on hanoip / DTB GICv3 defers to post-MMU GICv3 activation.
pub fn init_interrupts() {
    if use_gicv3_dispatch() {
        return;
    }

    // Initialize GICv2 distributor and CPU interface cleanly with IRQs masked.
    {
        let mut gic = GIC.lock_irqsave();
        gic.init();
        gic.enable_irq(TIMER_IRQ);
    }

    // Configure Generic Timer for 100 Hz ticks
    timer::init_timer(DEFAULT_TICK_HZ);
}

/// Returns the current monotonic system tick count
#[inline]
pub fn get_ticks() -> u64 {
    SYSTEM_TICKS.load(Ordering::Relaxed)
}

/// Returns the count of spurious interrupts handled
#[inline]
pub fn get_spurious_count() -> u64 {
    SPURIOUS_INTERRUPTS.load(Ordering::Relaxed)
}

/// Returns the count of unexpected non-timer interrupts safely quiesced
#[inline]
pub fn get_unexpected_count() -> u64 {
    UNEXPECTED_INTERRUPTS.load(Ordering::Relaxed)
}

/// Top-level IRQ dispatcher called from assembly `vec_curr_el_spx_irq` and `handle_lower_el_irq`
#[no_mangle]
pub extern "C" fn handle_irq_dispatch() -> bool {
    // Machine Invariant INV-INT-004: Verify execution on valid aligned kernel stack
    let sp: u64;
    // SAFETY: Reading SP register is side-effect free.
    unsafe {
        asm!("mov {}, sp", out(reg) sp, options(nomem, nostack));
    }
    assert!(sp % 16 == 0, "INV-INT-004 Violation: Interrupt stack unaligned");

    if use_gicv3_dispatch() {
        if !gicv3::is_irq_dispatch_ready() {
            SPURIOUS_INTERRUPTS.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let irq = gicv3::acknowledge_irq_ns();
        if irq >= 1020 {
            SPURIOUS_INTERRUPTS.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let cpu_id = crate::arch::aarch64::percpu::current_cpu_id();
        if irq < 16 {
            let _ = crate::smp::ipi::handle_hw_sgi_irq(cpu_id, irq);
            gicv3::end_of_interrupt_ns(irq);
            return false;
        }
        if irq == gicv3::active_timer_irq() {
            timer::reload_timer();
            crate::arch::aarch64::percpu::record_local_tick(cpu_id);
            if cpu_id == 0 {
                SYSTEM_TICKS.fetch_add(1, Ordering::Relaxed);
            }
            gicv3::end_of_interrupt_ns(irq);
            return true;
        }
        if gicv3::dispatch_registered_spi(irq) {
            crate::hal::platform::hanoip_resources::record_hardware_irq_serviced();
            gicv3::end_of_interrupt_ns(irq);
            return true;
        }
        // Quiesce any unexpected active source before EOI to prevent IRQ storms
        UNEXPECTED_INTERRUPTS.fetch_add(1, Ordering::Relaxed);
        gicv3::disable_irq_lockfree(irq);
        gicv3::end_of_interrupt_ns(irq);
        return false;
    }

    // Lock-free acknowledge via banked GICv2 CPU interface (`GICC_IAR` is per-CPU hardware banked).
    let irq = crate::drivers::gicv2::acknowledge_irq_lockfree();

    // Machine Invariant INV-INT-001: Handle spurious interrupt IDs (1020..=1023)
    if irq >= 1020 || irq == SPURIOUS_IRQ {
        SPURIOUS_INTERRUPTS.fetch_add(1, Ordering::Relaxed);
        return false;
    }

    let cpu_id = crate::arch::aarch64::percpu::current_cpu_id();

    // Hardware SGI inter-processor interrupts (0..15)
    if irq < 16 {
        let _ = crate::smp::ipi::handle_hw_sgi_irq(cpu_id, irq);
        crate::drivers::gicv2::end_of_interrupt_lockfree(irq);
        return false;
    }

    // Handle per-CPU timer interrupt (Global monotonic SYSTEM_TICKS only on Core 0)
    if irq == TIMER_IRQ {
        // Reload countdown timer to de-assert interrupt line
        timer::reload_timer();
        crate::arch::aarch64::percpu::record_local_tick(cpu_id);
        if cpu_id == 0 {
            SYSTEM_TICKS.fetch_add(1, Ordering::Relaxed);
        }

        // Signal End of Interrupt (EOI) to banked GICv2 CPU interface (INV-INT-003)
        crate::drivers::gicv2::end_of_interrupt_lockfree(irq);
        return true;
    }

    // Quiesce unexpected peripheral IRQ line before EOI to prevent level-triggered storms.
    UNEXPECTED_INTERRUPTS.fetch_add(1, Ordering::Relaxed);
    {
        let gic = GIC.lock_irqsave();
        gic.disable_irq(irq);
    }
    crate::drivers::gicv2::end_of_interrupt_lockfree(irq);
    false
}

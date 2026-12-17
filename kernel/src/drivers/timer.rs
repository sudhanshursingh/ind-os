//! ARM Generic Physical Timer Driver for IndK
//! Configures CNTP_*_EL0 system registers for periodic quantum ticks (INV-IRQ-004).

use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

/// Non-secure EL1 Physical Timer PPI IRQ Number
pub const TIMER_IRQ: u32 = 30;

/// Default scheduler tick rate: 100 Hz (10ms quantum)
pub const DEFAULT_TICK_HZ: u64 = 100;

static TIMER_INTERVAL: AtomicU64 = AtomicU64::new(0);

/// Reads the counter-timer frequency register (CNTFRQ_EL0) in Hz
#[inline]
pub fn read_frequency() -> u64 {
    let freq: u64;
    // SAFETY: Reading CNTFRQ_EL0 is architecturally defined and side-effect free.
    unsafe {
        asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
    }
    freq
}

/// Reads the 64-bit physical count register (CNTPCT_EL0)
#[inline]
pub fn read_count() -> u64 {
    let count: u64;
    // SAFETY: Reading CNTPCT_EL0 is architecturally defined and side-effect free.
    unsafe {
        asm!("mrs {}, cntpct_el0", out(reg) count, options(nomem, nostack));
    }
    count
}

/// Reads CNTPCT_EL0 with instruction synchronization barriers before and after
/// to prevent out-of-order speculative counter sampling around timed regions.
#[inline]
pub fn read_count_serialized() -> u64 {
    let count: u64;
    // SAFETY: ISB + reading CNTPCT_EL0 is side-effect free and architecturally serializes counter reads.
    unsafe {
        asm!(
            "isb",
            "mrs {}, cntpct_el0",
            "isb",
            out(reg) count,
            options(nomem, nostack)
        );
    }
    count
}

/// Validates CNTFRQ_EL0 is non-zero before converting raw timer ticks to wall time.
#[inline]
pub fn validate_cntfrq_hz() -> Option<u64> {
    let hz = read_frequency();
    if hz == 0 {
        None
    } else {
        Some(hz)
    }
}

/// Converts raw `CNTPCT_EL0` ticks into nanoseconds for a validated non-zero frequency.
#[inline]
pub fn ticks_to_ns(ticks: u64, freq_hz: u64) -> Option<u64> {
    if freq_hz == 0 {
        return None;
    }
    let ns = (ticks as u128).saturating_mul(1_000_000_000) / (freq_hz as u128);
    Some(ns.min(u64::MAX as u128) as u64)
}

/// Configures the ARM Generic Timer for periodic ticks at `hz` frequency
pub fn init_timer(hz: u64) {
    let freq = read_frequency();
    let interval = freq / hz;
    TIMER_INTERVAL.store(interval, Ordering::Release);

    // Disable timer before reprogramming
    // SAFETY: Disabling CNTP_CTL_EL0 ensures atomic reload of timer parameters.
    unsafe {
        asm!("msr cntp_ctl_el0, {}", "isb", in(reg) 0u64, options(nomem, nostack));
    }

    // Set initial down-counter value
    // SAFETY: Loading CNTP_TVAL_EL0 programs the compare value relative to CNTPCT_EL0.
    unsafe {
        asm!("msr cntp_tval_el0, {}", "isb", in(reg) interval, options(nomem, nostack));
    }

    // Enable timer with interrupt unmasked (ENABLE=1, IMASK=0)
    // SAFETY: Enabling physical timer activates timer IRQ assertion on countdown expiry.
    unsafe {
        asm!("msr cntp_ctl_el0, {}", "isb", in(reg) 1u64, options(nomem, nostack));
    }
}

#[inline]
pub fn read_interval() -> u64 {
    TIMER_INTERVAL.load(Ordering::Relaxed)
}

/// Reloads the down-counter with the configured quantum interval
#[inline]
pub fn reload_timer() {
    let interval = TIMER_INTERVAL.load(Ordering::Relaxed);
    // SAFETY: Writing CNTP_TVAL_EL0 resets countdown and ISB ensures line de-asserts before EOI.
    unsafe {
        asm!("msr cntp_tval_el0, {}", "isb", in(reg) interval, options(nomem, nostack));
    }
}

/// Disables the physical timer
pub fn disable_timer() {
    // SAFETY: Clearing CNTP_CTL_EL0 deactivates timer and stops generation.
    unsafe {
        asm!("msr cntp_ctl_el0, {}", "isb", in(reg) 0u64, options(nomem, nostack));
    }
}

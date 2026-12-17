//! Centralized AArch64 TLB Invalidation & Break-Before-Make (BBM) Helpers (`ADR-R09`)
//!
//! Enforces exact ARM DDI 0487 operand encodings for 48-bit VA regimes (`T0SZ=16`, `T1SZ=16`):
//! - `TLBI VAE1IS, Xt`  : bits `[63:48] = ASID`, bits `[43:0] = VA[55:12]` (`TTL=0` at `[47:44]`)
//! - `TLBI VAAE1IS, Xt` : bits `[63:44] = 0` (`RES0`/`TTL`), bits `[43:0] = VA[55:12]`
//! - `TLBI ASIDE1IS, Xt`: bits `[63:48] = ASID`, bits `[47:0] = 0`
//! - `TLBI VMALLE1IS`   : invalidates all EL1&0 stage-1 translations across Inner Shareable domain
//!
//! Coordinates M1-E errata workarounds (#2441007 / #1286807) and SMP-ready shootdown interfaces
//! without holding allocator or scheduler spinlocks across remote acknowledgements.

#[cfg(not(test))]
use core::arch::asm;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const MAX_SHOOTDOWN_CPUS: usize = 8;
const SHOOTDOWN_ASID_ALL: u32 = u32::MAX;

static SHOOTDOWN_TARGET_ASID: [AtomicU32; MAX_SHOOTDOWN_CPUS] =
    [const { AtomicU32::new(SHOOTDOWN_ASID_ALL) }; MAX_SHOOTDOWN_CPUS];
static SHOOTDOWN_REQ_SEQ: [AtomicU64; MAX_SHOOTDOWN_CPUS] =
    [const { AtomicU64::new(0) }; MAX_SHOOTDOWN_CPUS];
static SHOOTDOWN_ACK_SEQ: [AtomicU64; MAX_SHOOTDOWN_CPUS] =
    [const { AtomicU64::new(0) }; MAX_SHOOTDOWN_CPUS];
static SHOOTDOWN_REMOTE_ACK_TOTAL: AtomicU64 = AtomicU64::new(0);

/// Exact 44-bit VA[55:12] mask (`bits[43:0]`) for `TLBI VAAE1IS` / `VAE1IS` (ARM DDI 0487).
/// Prevents upper higher-half bits `VA[63:56]` from leaking into `[51:44]` (`TTL`/`RES0`).
pub const TLBI_VA_MASK: u64 = 0x0000_0FFF_FFFF_FFFF;

/// Encodes operand for `tlbi vaae1is` / `tlbi vaae1` (`bits[43:0] = VA[55:12]`, `[63:44] = 0`).
#[inline(always)]
pub const fn encode_va_operand(virt: usize) -> u64 {
    ((virt as u64) >> 12) & TLBI_VA_MASK
}

/// Encodes operand for `tlbi vae1is` / `tlbi vae1` (`bits[63:48] = ASID`, `bits[43:0] = VA[55:12]`).
#[inline(always)]
pub const fn encode_asid_va_operand(asid: u16, virt: usize) -> u64 {
    ((asid as u64) << 48) | encode_va_operand(virt)
}

/// Encodes operand for `tlbi aside1is` / `tlbi aside1` (`bits[63:48] = ASID`, `[47:0] = 0`).
#[inline(always)]
pub const fn encode_asid_operand(asid: u16) -> u64 {
    (asid as u64) << 48
}

#[inline(always)]
fn dsb_ishst() {
    #[cfg(not(test))]
    // SAFETY: Architectural store barrier before TLB maintenance on AArch64.
    unsafe {
        asm!("dsb ishst", options(nostack));
    }
}

#[inline(always)]
fn dsb_ish() {
    #[cfg(not(test))]
    // SAFETY: Architectural Inner Shareable barrier after TLB maintenance on AArch64.
    unsafe {
        asm!("dsb ish", options(nostack));
    }
}

#[inline(always)]
fn isb_barrier() {
    #[cfg(not(test))]
    // SAFETY: Context synchronization barrier after TLB/translation changes on AArch64.
    unsafe {
        asm!("isb", options(nostack));
    }
}

/// Invalidates a single VA across all ASIDs (`tlbi vaae1is`) with masked operand + M1-E errata check.
#[inline]
pub fn invalidate_page_va_all_asids(virt: usize) {
    let op = encode_va_operand(virt);
    dsb_ishst();
    #[cfg(not(test))]
    {
        // SAFETY: Masked 44-bit VA operand preserves RES0/TTL bits[63:44]=0.
        unsafe {
            asm!("tlbi vaae1is, {}", in(reg) op, options(nostack));
        }
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                asm!("tlbi vaae1is, {}", in(reg) op, options(nostack));
            },
        );
    }
    let _ = op;
    dsb_ish();
    isb_barrier();
}

/// Invalidates a single VA scoped to `asid` (`tlbi vae1is`) or global if `asid == 0`,
/// with masked 44-bit VA operand, canonical barriers, and M1-E errata repeat.
#[inline]
pub fn invalidate_page_asid(asid: u16, virt: usize) {
    if asid == 0 {
        invalidate_page_va_all_asids(virt);
        return;
    }
    let op = encode_asid_va_operand(asid, virt);
    dsb_ishst();
    #[cfg(not(test))]
    {
        // SAFETY: Valid ASID + masked 44-bit VA operand for EL1&0 Inner Shareable TLBI.
        unsafe {
            asm!("tlbi vae1is, {}", in(reg) op, options(nostack));
        }
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                asm!("tlbi vae1is, {}", in(reg) op, options(nostack));
            },
        );
    }
    let _ = op;
    dsb_ish();
    isb_barrier();
}

/// Broadcasts ASID-wide TLB invalidation (`tlbi aside1is`) across the Inner Shareable domain.
#[inline]
pub fn invalidate_asid(asid: u16) {
    if asid == 0 {
        return;
    }
    let op = encode_asid_operand(asid);
    dsb_ishst();
    #[cfg(not(test))]
    {
        // SAFETY: Valid non-zero ASID operand shifted to bits[63:48].
        unsafe {
            asm!("tlbi aside1is, {}", in(reg) op, options(nostack));
        }
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                asm!("tlbi aside1is, {}", in(reg) op, options(nostack));
            },
        );
    }
    let _ = op;
    dsb_ish();
    isb_barrier();
}

/// Invalidates all stage-1 EL1&0 TLB entries across the Inner Shareable domain (`tlbi vmalle1is`).
#[inline]
pub fn invalidate_all() {
    dsb_ishst();
    #[cfg(not(test))]
    {
        // SAFETY: Full stage-1 TLB invalidation with completion barriers.
        unsafe {
            asm!("tlbi vmalle1is", options(nostack));
        }
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                asm!("tlbi vmalle1is", options(nostack));
            },
        );
    }
    dsb_ish();
    isb_barrier();
}

/// Canonical AArch64 Break-Before-Make (BBM) transition on a descriptor slot:
/// 1. Clear old descriptor (`write_volatile(0)`), `dsb ish`
/// 2. `invalidate_page_asid(asid, virt)` (with M1-E errata repeat + `dsb ish` + `isb`)
/// 3. Write optional `new_raw_pte` (`Some(raw)`), `dsb ish`, `isb`
///
/// # Safety
/// `pte_ptr` must point to a valid, aligned 8-byte page table entry in writable memory.
#[inline]
pub unsafe fn bbm_replace_pte(
    pte_ptr: *mut u64,
    virt: usize,
    asid: u16,
    new_raw_pte: Option<u64>,
) {
    core::ptr::write_volatile(pte_ptr, 0);
    dsb_ish();
    invalidate_page_asid(asid, virt);
    if let Some(new_val) = new_raw_pte {
        core::ptr::write_volatile(pte_ptr, new_val);
        dsb_ish();
        isb_barrier();
    }
}

/// Executes any pending cross-core TLB shootdown targeting `cpu_id` and records completion ACK.
/// Safe to invoke lock-free from IRQ context (`IpiKind::TlbFlush`) and shootdown wait loops.
pub fn service_pending_local_shootdown(cpu_id: usize) -> bool {
    if cpu_id >= MAX_SHOOTDOWN_CPUS {
        return false;
    }
    let req = SHOOTDOWN_REQ_SEQ[cpu_id].load(Ordering::Acquire);
    let ack = SHOOTDOWN_ACK_SEQ[cpu_id].load(Ordering::Acquire);
    if req <= ack {
        return false;
    }
    let target = SHOOTDOWN_TARGET_ASID[cpu_id].load(Ordering::Acquire);
    #[cfg(all(not(test), target_os = "none"))]
    {
        if target == SHOOTDOWN_ASID_ALL || target == 0 {
            crate::arch::aarch64::cpu::local_tlbi_all();
        } else {
            crate::arch::aarch64::cpu::local_tlbi_asid(target as u16);
        }
    }
    #[cfg(not(all(not(test), target_os = "none")))]
    let _ = target;

    SHOOTDOWN_ACK_SEQ[cpu_id].store(req, Ordering::Release);
    SHOOTDOWN_REMOTE_ACK_TOTAL.fetch_add(1, Ordering::Relaxed);
    true
}

#[inline]
pub fn total_remote_shootdown_acks() -> u64 {
    SHOOTDOWN_REMOTE_ACK_TOTAL.load(Ordering::Acquire)
}

/// Broadcasts synchronous cross-core TLB invalidation to online CPUs in `target_mask` (except
/// `current_cpu_id`) via hardware `IpiKind::TlbFlush` and waits for remote acknowledgements
/// without holding any allocator or scheduler spinlocks.
pub fn shootdown_remote_cpus(
    target_mask: u8,
    asid: Option<u16>,
    current_cpu_id: usize,
) -> usize {
    match asid {
        Some(a) if a != 0 => invalidate_asid(a),
        _ => invalidate_all(),
    }

    #[cfg(all(not(test), target_os = "none"))]
    {
        let online_mask = crate::smp::hw_online_cpu_mask();
        let eff_mask = target_mask & online_mask & !(1u8 << (current_cpu_id & 7));
        if eff_mask == 0 {
            return 0;
        }
        let target_val = match asid {
            Some(a) if a != 0 => a as u32,
            _ => SHOOTDOWN_ASID_ALL,
        };
        let asid_arg = asid.unwrap_or(0) as u64;
        let mut expected = [0u64; MAX_SHOOTDOWN_CPUS];

        for t in 0..MAX_SHOOTDOWN_CPUS {
            if (eff_mask & (1u8 << t)) != 0 {
                SHOOTDOWN_TARGET_ASID[t].store(target_val, Ordering::Release);
                let seq = SHOOTDOWN_REQ_SEQ[t].fetch_add(1, Ordering::AcqRel) + 1;
                expected[t] = seq;
                let _ = crate::smp::ipi::send_hw_ipi(
                    current_cpu_id as u8,
                    t as u8,
                    crate::smp::IpiKind::TlbFlush,
                    asid_arg,
                );
            }
        }

        let mut acked = 0usize;
        for spin in 0..500_000usize {
            let mut all_done = true;
            for t in 0..MAX_SHOOTDOWN_CPUS {
                if (eff_mask & (1u8 << t)) != 0
                    && SHOOTDOWN_ACK_SEQ[t].load(Ordering::Acquire) < expected[t]
                {
                    all_done = false;
                }
            }
            if all_done {
                break;
            }
            service_pending_local_shootdown(current_cpu_id);
            if (spin & 0xFF) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            core::hint::spin_loop();
        }
        for t in 0..MAX_SHOOTDOWN_CPUS {
            if (eff_mask & (1u8 << t)) != 0
                && SHOOTDOWN_ACK_SEQ[t].load(Ordering::Acquire) >= expected[t]
            {
                acked += 1;
            }
        }
        acked
    }
    #[cfg(not(all(not(test), target_os = "none")))]
    {
        let _ = (target_mask, current_cpu_id);
        0
    }
}

/// SMP-ready synchronous ASID TLB shootdown helper used before reclaiming address-space frames.
/// Executes hardware `tlbi aside1is` + lock-free remote SGI shootdown acknowledgement across online CPUs.
#[inline]
pub fn flush_aspace_tlb_for_reclaim(asid: u16, active_cpu_mask: u64, current_cpu_id: usize) {
    let asid_opt = if asid != 0 { Some(asid) } else { None };
    #[cfg(all(not(test), target_os = "none"))]
    let target_mask = if active_cpu_mask != 0 {
        (active_cpu_mask as u8) | crate::smp::hw_online_cpu_mask()
    } else {
        crate::smp::hw_online_cpu_mask()
    };
    #[cfg(not(all(not(test), target_os = "none")))]
    let target_mask = active_cpu_mask as u8;

    let _ = shootdown_remote_cpus(target_mask, asid_opt, current_cpu_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tlb_operand_encodings_mask_upper_bits_and_place_asid() {
        // Higher-half TTBR1 VA must mask [63:44] cleanly to zero (TTL=0, RES0=0)
        let hi_va: usize = 0xFFFF_8000_4000_0000usize;
        let op = encode_va_operand(hi_va);
        assert_eq!(op >> 44, 0, "bits[63:44] must be 0 in VAAE1IS operand");
        assert_eq!(op, 0x0000_0FF8_0004_0000);

        let user_va: usize = 0x0000_0000_0040_2000usize;
        let vae_op = encode_asid_va_operand(0x1234, user_va);
        assert_eq!(vae_op >> 48, 0x1234);
        assert_eq!(vae_op & TLBI_VA_MASK, 0x402);

        let asid_op = encode_asid_operand(0xABCD);
        assert_eq!(asid_op, 0xABCD_0000_0000_0000);
    }
}

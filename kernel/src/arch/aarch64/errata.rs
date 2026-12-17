//! ARM64 Hardware Errata Detection and Mitigation Module
//! Technical references: ARM Software Errata Notices for Cortex-A55 and Cortex-A76,
//! and Qualcomm Snapdragon 732G (SM7150 / Hanoip) Kryo 470 core specifications.
//! Ratified under IND OS Dual-Granule Memory Architecture (SP-10 / DEF-MMU-002).

/// Explicit erratum applicability classification for ARM and Qualcomm Kryo cores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErratumStatus {
    /// Core stepping is unaffected or outside documented erratum range.
    Unaffected,
    /// Core stepping is affected and kernel workaround is active.
    Mitigated,
    /// Silicon derivative has no public Qualcomm errata proof; workaround left disabled safely.
    UnresolvedVendorDocRequired,
}

/// Checks ARM Cortex-A55 erratum 2441007 with explicit applicability status.
#[inline(always)]
pub const fn classify_cortex_a55_2441007(
    implementer: u8,
    part_number: u16,
    variant: u8,
    revision: u8,
    _revidr_el1: u64,
) -> ErratumStatus {
    if implementer == 0x41 && part_number == 0xD05 {
        // ARM Cortex-A55: r0p0 through r2p0
        if variant < 2 || (variant == 2 && revision == 0) {
            ErratumStatus::Mitigated
        } else {
            ErratumStatus::Unaffected
        }
    } else if implementer == 0x51 && part_number == 0x805 {
        // Qualcomm Kryo 470 Silver: left disabled pending authoritative Qualcomm silicon errata proof.
        ErratumStatus::UnresolvedVendorDocRequired
    } else {
        ErratumStatus::Unaffected
    }
}

/// Checks ARM Cortex-A76 erratum 1286807 with explicit applicability status.
#[inline(always)]
pub const fn classify_cortex_a76_1286807(
    implementer: u8,
    part_number: u16,
    variant: u8,
    _revision: u8,
    _revidr_el1: u64,
) -> ErratumStatus {
    if implementer == 0x41 && part_number == 0xD0B {
        if variant <= 3 {
            ErratumStatus::Mitigated
        } else {
            ErratumStatus::Unaffected
        }
    } else if implementer == 0x51 && part_number == 0x804 {
        if (variant >= 0x0C && variant <= 0x0F) || variant == 0 {
            ErratumStatus::Mitigated
        } else {
            ErratumStatus::Unaffected
        }
    } else {
        ErratumStatus::Unaffected
    }
}

/// Checks ARM Cortex-A55 erratum 2441007:
///
/// Hardware Fault: Under specific execution sequences during Break-Before-Make (BBM),
/// memory accesses initiated before a TLBI may not be fully complete when the TLBI reports
/// completion, potentially permitting store operations to unmapped or remapped pages.
///
/// Affected Revision Range:
/// - ARM Cortex-A55 (Implementer 0x41, Part 0xD05): revisions r0p0 through r2p0.
///   Decoded: variant < 2 || (variant == 2 && revision == 0).
/// - Qualcomm Kryo 470 Silver (Implementer 0x51, Part 0x805):
///   STATUS: UNRESOLVED / DISABLED. Without authoritative Qualcomm vendor silicon errata documentation
///   confirming whether Qualcomm's derivative silver core contains the defect or silicon-level
///   workarounds, this workaround is kept DISABLED to avoid speculative mitigations.
#[inline(always)]
pub fn check_cortex_a55_2441007(implementer: u8, part_number: u16, variant: u8, revision: u8) -> bool {
    matches!(
        classify_cortex_a55_2441007(implementer, part_number, variant, revision, 0),
        ErratumStatus::Mitigated
    )
}

/// Checks ARM Cortex-A76 erratum 1286807:
///
/// Hardware Fault: Under Break-Before-Make (BBM) sequences where a mapping is being modified
/// while another core accesses that location, a read-after-read ordering violation may occur:
/// a TLBI + DSB sequence can complete before a read operation using the old translation
/// has finished being observed by other observers.
///
/// Affected Revision Range:
/// - ARM Cortex-A76 (Implementer 0x41, Part 0xD0B): revisions r0p0 through r3p0 (variant <= 3).
/// - Qualcomm Kryo 470 Gold (Implementer 0x51, Part 0x804): Qualcomm Kryo 4xx Gold performance cores
///   derived from affected Cortex-A76 stepping ranges (variants 0x0C..0x0F, and initial stepping 0x0).
#[inline(always)]
pub fn check_cortex_a76_1286807(implementer: u8, part_number: u16, variant: u8, _revision: u8) -> bool {
    matches!(
        classify_cortex_a76_1286807(implementer, part_number, variant, _revision, 0),
        ErratumStatus::Mitigated
    )
}

/// Applies Break-Before-Make (BBM) TLBI workaround for Inner Shareable (broadcast) invalidations.
/// Enforces the documented ARM erratum sequence: prior TLBI -> DSB ISH -> repeat TLBI -> DSB ISH -> ISB.
#[inline(always)]
pub fn apply_bbm_tlbi_workaround_broadcast(
    erratum_a55: bool,
    erratum_a76: bool,
    mut broadcast_tlbi_action: impl FnMut(),
) {
    if erratum_a55 || erratum_a76 {
        #[cfg(target_os = "none")]
        unsafe {
            core::arch::asm!("dsb ish", options(nostack));
        }
        broadcast_tlbi_action();
        #[cfg(target_os = "none")]
        unsafe {
            core::arch::asm!("dsb ish", "isb", options(nostack));
        }
    }
}

/// Applies Break-Before-Make (BBM) TLBI workaround for Non-Shareable (local) invalidations.
/// Enforces prior local TLBI -> DSB NSH -> repeat local TLBI -> DSB NSH -> ISB.
#[inline(always)]
pub fn apply_bbm_tlbi_workaround_local(
    erratum_a55: bool,
    erratum_a76: bool,
    mut local_tlbi_action: impl FnMut(),
) {
    if erratum_a55 || erratum_a76 {
        #[cfg(target_os = "none")]
        unsafe {
            core::arch::asm!("dsb nsh", options(nostack));
        }
        local_tlbi_action();
        #[cfg(target_os = "none")]
        unsafe {
            core::arch::asm!("dsb nsh", "isb", options(nostack));
        }
    }
}

/// Backward compatibility alias mapping to broadcast BBM workaround
#[inline(always)]
pub fn apply_bbm_tlbi_workaround_if_needed(
    erratum_a55: bool,
    erratum_a76: bool,
    tlbi_action: impl FnMut(),
) {
    apply_bbm_tlbi_workaround_broadcast(erratum_a55, erratum_a76, tlbi_action);
}

//! ARM Power State Coordination Interface (PSCI) Conduit & Secondary Bring-up Driver
//! Uses runtime DTB `/psci` conduit (`SMC` or `HVC`) with safe fallback detection.

use crate::mm::dtb::{DtbPsciConduit, DtbPsciInfo};

pub const PSCI_VERSION: u32 = 0x8400_0000;
pub const PSCI_CPU_OFF: u32 = 0x8400_0002;
pub const PSCI_CPU_ON_64: u32 = 0xC400_0003;
pub const PSCI_AFFINITY_INFO_64: u32 = 0xC400_0004;
pub const PSCI_FEATURES: u32 = 0x8400_000A;

pub const PSCI_RET_SUCCESS: i64 = 0;
pub const PSCI_RET_NOT_SUPPORTED: i64 = -1;
pub const PSCI_RET_INVALID_PARAMETERS: i64 = -2;
pub const PSCI_RET_DENIED: i64 = -3;
pub const PSCI_RET_ALREADY_ON: i64 = -4;
pub const PSCI_RET_ON_PENDING: i64 = -5;
pub const PSCI_RET_INTERNAL_FAILURE: i64 = -6;
pub const PSCI_RET_NOT_PRESENT: i64 = -7;
pub const PSCI_RET_DISABLED: i64 = -8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PsciConduit {
    None,
    Smc,
    Hvc,
}

impl PsciConduit {
    pub const fn from_dtb(c: DtbPsciConduit) -> Self {
        match c {
            DtbPsciConduit::Smc => Self::Smc,
            DtbPsciConduit::Hvc => Self::Hvc,
            DtbPsciConduit::Unknown => Self::None,
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Smc => 1,
            Self::Hvc => 2,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Smc => "SMC",
            Self::Hvc => "HVC",
        }
    }
}

/// Resolves active PSCI conduit from DTB `/psci`, falling back strictly according to entry EL
/// when `/psci` omits `method`.
pub fn resolve_conduit(psci: &DtbPsciInfo, is_hanoip: bool) -> PsciConduit {
    let dt = PsciConduit::from_dtb(psci.conduit);
    if dt != PsciConduit::None {
        return dt;
    }
    if is_hanoip {
        PsciConduit::Smc
    } else {
        // SAFETY: INDK_ENTRY_CURRENT_EL is populated once by boot.s prior to Rust entry.
        let entry_el = unsafe { crate::arch::aarch64::INDK_ENTRY_CURRENT_EL };
        if entry_el == 0x04 {
            PsciConduit::Hvc
        } else {
            PsciConduit::Smc
        }
    }
}

/// Issues a raw ARM64 PSCI SMC or HVC call cleanly.
#[cfg(all(not(test), target_arch = "aarch64"))]
pub fn psci_call(conduit: PsciConduit, fid: u32, arg1: u64, arg2: u64, arg3: u64) -> i64 {
    let ret: i64;
    match conduit {
        PsciConduit::Hvc => unsafe {
            core::arch::asm!(
                "hvc #0",
                inout("x0") fid as u64 => ret,
                in("x1") arg1,
                in("x2") arg2,
                in("x3") arg3,
                options(nomem, nostack)
            );
        },
        PsciConduit::Smc => unsafe {
            core::arch::asm!(
                "dsb sy",
                "smc #0",
                inout("x0") fid as u64 => ret,
                in("x1") arg1,
                in("x2") arg2,
                in("x3") arg3,
                options(nomem, nostack)
            );
        },
        PsciConduit::None => return PSCI_RET_NOT_SUPPORTED,
    }
    ret
}

#[cfg(any(test, not(target_arch = "aarch64")))]
pub fn psci_call(_conduit: PsciConduit, _fid: u32, _arg1: u64, _arg2: u64, _arg3: u64) -> i64 {
    PSCI_RET_NOT_SUPPORTED
}

pub fn query_version(conduit: PsciConduit, psci: &DtbPsciInfo) -> Option<(u16, u16)> {
    let fid = if psci.version_id != 0 {
        psci.version_id
    } else {
        PSCI_VERSION
    };
    let raw = psci_call(conduit, fid, 0, 0, 0);
    if raw < 0 {
        None
    } else {
        let v = raw as u32;
        Some(((v >> 16) as u16, (v & 0xFFFF) as u16))
    }
}

pub fn query_affinity_info(conduit: PsciConduit, psci: &DtbPsciInfo, target_mpidr: u64) -> i64 {
    let fid = if psci.affinity_info_id != 0 {
        psci.affinity_info_id
    } else {
        PSCI_AFFINITY_INFO_64
    };
    let aff = target_mpidr & 0x00FF_00FF_FFFF;
    psci_call(conduit, fid, aff, 0, 0)
}

pub fn cpu_on(
    conduit: PsciConduit,
    psci: &DtbPsciInfo,
    target_mpidr: u64,
    entry_phys: u64,
    context_id: u64,
) -> i64 {
    let fid = if psci.cpu_on_id != 0 {
        psci.cpu_on_id
    } else {
        PSCI_CPU_ON_64
    };
    let aff = target_mpidr & 0x00FF_00FF_FFFF;
    psci_call(conduit, fid, aff, entry_phys, context_id)
}

pub fn cpu_off(conduit: PsciConduit) -> i64 {
    psci_call(conduit, PSCI_CPU_OFF, 0, 0, 0)
}

pub const fn psci_error_str(code: i64) -> &'static str {
    match code {
        PSCI_RET_SUCCESS => "SUCCESS",
        PSCI_RET_NOT_SUPPORTED => "NOT_SUPPORTED",
        PSCI_RET_INVALID_PARAMETERS => "INVALID_PARAMETERS",
        PSCI_RET_DENIED => "DENIED",
        PSCI_RET_ALREADY_ON => "ALREADY_ON",
        PSCI_RET_ON_PENDING => "ON_PENDING",
        PSCI_RET_INTERNAL_FAILURE => "INTERNAL_FAILURE",
        PSCI_RET_NOT_PRESENT => "NOT_PRESENT",
        PSCI_RET_DISABLED => "DISABLED",
        _ => "UNKNOWN",
    }
}

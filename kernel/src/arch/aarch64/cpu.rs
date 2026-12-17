//! ARM64 CPU Capability & Memory Feature Detection
//! Reads ID_AA64MMFR0_EL1, MIDR_EL1, and detects translation granules, ASID width, and errata.
//! Enforces hardware validation for Dual-Granule MMU (16KB Kernel + 4KB Userspace).
//! Supports both standard ARM (0x41) and Qualcomm Kryo (0x51) MIDR representations.

use core::arch::asm;
use super::errata::{
    check_cortex_a55_2441007, check_cortex_a76_1286807, classify_cortex_a55_2441007,
    classify_cortex_a76_1286807, ErratumStatus,
};

/// Decoded MMU Granule Support Status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GranuleSupport {
    Unsupported,
    Supported,
    SupportedLpa2,
}

impl GranuleSupport {
    #[inline(always)]
    pub fn is_supported(&self) -> bool {
        matches!(self, Self::Supported | Self::SupportedLpa2)
    }
}

/// Decoded Physical Address Range
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalAddressRange {
    Bits32, // 4 GB
    Bits36, // 64 GB
    Bits40, // 1 TB (SM7150 / Cortex-A76 standard)
    Bits42, // 4 TB
    Bits44, // 16 TB
    Bits48, // 256 TB
    Bits52, // 4 PB (LPA2)
    Unknown(u8),
}

impl PhysicalAddressRange {
    pub fn bits(&self) -> u32 {
        match self {
            Self::Bits32 => 32,
            Self::Bits36 => 36,
            Self::Bits40 => 40,
            Self::Bits42 => 42,
            Self::Bits44 => 44,
            Self::Bits48 => 48,
            Self::Bits52 => 52,
            Self::Unknown(_) => 40, // safe default
        }
    }

    pub fn tcr_ips_bits(&self) -> u64 {
        match self {
            Self::Bits32 => 0b000,
            Self::Bits36 => 0b001,
            Self::Bits40 => 0b010,
            Self::Bits42 => 0b011,
            Self::Bits44 => 0b100,
            Self::Bits48 => 0b101,
            Self::Bits52 => 0b110,
            Self::Unknown(_) => 0b010,
        }
    }
}

/// Decoded CPU Implementer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuImplementer {
    Arm,        // 0x41 ('A')
    Qualcomm,   // 0x51 ('Q')
    Unknown(u8),
}

impl CpuImplementer {
    pub const fn from_raw(code: u8) -> Self {
        match code {
            0x41 => Self::Arm,
            0x51 => Self::Qualcomm,
            other => Self::Unknown(other),
        }
    }
}

/// Decoded CPU Core Part Number
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuPart {
    CortexA55,      // ARM 0xD05
    CortexA76,      // ARM 0xD0B
    Kryo470Silver,  // Qualcomm 0x805 (SM7150 Efficiency Core)
    Kryo470Gold,    // Qualcomm 0x804 (SM7150 Performance Core)
    CortexA53,      // ARM 0xD03
    CortexA57,      // ARM 0xD07
    CortexA72,      // ARM 0xD08
    CortexA73,      // ARM 0xD09
    CortexA75,      // ARM 0xD0A
    NeoverseN1,     // ARM 0xD0C
    Unknown(u16),
}

impl CpuPart {
    pub const fn from_raw(implementer: u8, part: u16) -> Self {
        match (implementer, part) {
            (0x41, 0xD05) => Self::CortexA55,
            (0x41, 0xD0B) => Self::CortexA76,
            (0x51, 0x805) => Self::Kryo470Silver,
            (0x51, 0x804) => Self::Kryo470Gold,
            (0x41, 0xD03) => Self::CortexA53,
            (0x41, 0xD07) => Self::CortexA57,
            (0x41, 0xD08) => Self::CortexA72,
            (0x41, 0xD09) => Self::CortexA73,
            (0x41, 0xD0A) => Self::CortexA75,
            (0x41, 0xD0C) => Self::NeoverseN1,
            (_, other) => Self::Unknown(other),
        }
    }
}

/// CPU Hardware Identification and Memory Features
#[derive(Debug, Clone, Copy)]
pub struct CpuFeatures {
    pub midr_raw: u64,
    pub revidr_raw: u64,
    pub mpidr_raw: u64,
    pub mpidr_aff0: u8,
    pub mpidr_aff1: u8,
    pub mpidr_mt: bool,
    pub implementer: u8,
    pub variant: u8,
    pub part_number: u16,
    pub revision: u8,

    pub decoded_implementer: CpuImplementer,
    pub decoded_part: CpuPart,

    pub mmfr0_raw: u64,
    pub pa_range: PhysicalAddressRange,
    pub asid_16bit: bool,
    pub tgran4: GranuleSupport,
    pub tgran16: GranuleSupport,
    pub tgran64: GranuleSupport,

    pub erratum_a76_1286807: bool,
    pub erratum_a55_2441007: bool,
    pub erratum_a76_1286807_status: ErratumStatus,
    pub erratum_a55_2441007_status: ErratumStatus,
}

impl CpuFeatures {
    pub const fn empty() -> Self {
        Self {
            midr_raw: 0,
            revidr_raw: 0,
            mpidr_raw: 0,
            mpidr_aff0: 0,
            mpidr_aff1: 0,
            mpidr_mt: false,
            implementer: 0,
            variant: 0,
            part_number: 0,
            revision: 0,
            decoded_implementer: CpuImplementer::Unknown(0),
            decoded_part: CpuPart::Unknown(0),
            mmfr0_raw: 0,
            pa_range: PhysicalAddressRange::Bits40,
            asid_16bit: false,
            tgran4: GranuleSupport::Unsupported,
            tgran16: GranuleSupport::Unsupported,
            tgran64: GranuleSupport::Unsupported,
            erratum_a76_1286807: false,
            erratum_a55_2441007: false,
            erratum_a76_1286807_status: ErratumStatus::Unaffected,
            erratum_a55_2441007_status: ErratumStatus::Unaffected,
        }
    }

    /// Probe the current CPU core's hardware capabilities (MIDR_EL1, REVIDR_EL1, MPIDR_EL1, MMFR0_EL1)
    pub fn probe() -> Self {
        let mut midr: u64;
        let mut revidr: u64;
        let mut mpidr: u64;
        let mut mmfr0: u64;

        // SAFETY: Reading architectural read-only feature registers at EL1 is always valid.
        unsafe {
            asm!("mrs {}, midr_el1", out(reg) midr, options(nomem, nostack));
            asm!("mrs {}, revidr_el1", out(reg) revidr, options(nomem, nostack));
            asm!("mrs {}, mpidr_el1", out(reg) mpidr, options(nomem, nostack));
            asm!("mrs {}, id_aa64mmfr0_el1", out(reg) mmfr0, options(nomem, nostack));
        }

        Self::from_full_regs(midr, revidr, mpidr, mmfr0)
    }

    /// Decodes CPU features and errata independently from MIDR_EL1 and ID_AA64MMFR0_EL1.
    pub fn from_regs(midr: u64, mmfr0: u64) -> Self {
        Self::from_full_regs(midr, 0, 0, mmfr0)
    }

    /// Decodes CPU features, topology affinity, revision ID, and errata from full system registers.
    pub fn from_full_regs(midr: u64, revidr: u64, mpidr: u64, mmfr0: u64) -> Self {
        let implementer = ((midr >> 24) & 0xFF) as u8;
        let variant = ((midr >> 20) & 0x0F) as u8;
        let part_number = ((midr >> 4) & 0x0FFF) as u16;
        let revision = (midr & 0x0F) as u8;
        let mpidr_aff0 = (mpidr & 0xFF) as u8;
        let mpidr_aff1 = ((mpidr >> 8) & 0xFF) as u8;
        let mpidr_mt = ((mpidr >> 24) & 1) != 0;

        let decoded_implementer = CpuImplementer::from_raw(implementer);
        let decoded_part = CpuPart::from_raw(implementer, part_number);

        // PARange: bits 3:0
        let pa_raw = (mmfr0 & 0x0F) as u8;
        let pa_range = match pa_raw {
            0b0000 => PhysicalAddressRange::Bits32,
            0b0001 => PhysicalAddressRange::Bits36,
            0b0010 => PhysicalAddressRange::Bits40,
            0b0011 => PhysicalAddressRange::Bits42,
            0b0100 => PhysicalAddressRange::Bits44,
            0b0101 => PhysicalAddressRange::Bits48,
            0b0110 => PhysicalAddressRange::Bits52,
            other => PhysicalAddressRange::Unknown(other),
        };

        // ASIDBits: bits 7:4 (0b0000 = 8-bit, 0b0010 = 16-bit)
        let asid_raw = (mmfr0 >> 4) & 0x0F;
        let asid_16bit = asid_raw >= 0b0010;

        // TGran16: bits 23:20 (0b0000 = unsupported, 0b0001 = supported, 0b0010 = LPA2 supported)
        let tgran16_raw = (mmfr0 >> 20) & 0x0F;
        let tgran16 = match tgran16_raw {
            0b0001 => GranuleSupport::Supported,
            0b0010 => GranuleSupport::SupportedLpa2,
            _ => GranuleSupport::Unsupported,
        };

        // TGran64: bits 27:24 (0b0000 = supported, 0b1111 = unsupported)
        let tgran64_raw = (mmfr0 >> 24) & 0x0F;
        let tgran64 = if tgran64_raw == 0b1111 {
            GranuleSupport::Unsupported
        } else {
            GranuleSupport::Supported
        };

        // TGran4: bits 31:28 (0b0000 = supported, 0b0001 = LPA2, 0b1111 = unsupported)
        let tgran4_raw = (mmfr0 >> 28) & 0x0F;
        let tgran4 = match tgran4_raw {
            0b0000 => GranuleSupport::Supported,
            0b0001 => GranuleSupport::SupportedLpa2,
            0b1111 => GranuleSupport::Unsupported,
            _ => GranuleSupport::Supported,
        };

        // Hardware Errata detection (isolated via errata module):
        // Cortex-A76 / Kryo 470 Gold erratum 1286807
        let erratum_a76_1286807_status =
            classify_cortex_a76_1286807(implementer, part_number, variant, revision, revidr);
        let erratum_a76_1286807 =
            check_cortex_a76_1286807(implementer, part_number, variant, revision);

        // Cortex-A55 / Kryo 470 Silver erratum 2441007
        let erratum_a55_2441007_status =
            classify_cortex_a55_2441007(implementer, part_number, variant, revision, revidr);
        let erratum_a55_2441007 =
            check_cortex_a55_2441007(implementer, part_number, variant, revision);

        Self {
            midr_raw: midr,
            revidr_raw: revidr,
            mpidr_raw: mpidr,
            mpidr_aff0,
            mpidr_aff1,
            mpidr_mt,
            implementer,
            variant,
            part_number,
            revision,
            decoded_implementer,
            decoded_part,
            mmfr0_raw: mmfr0,
            pa_range,
            asid_16bit,
            tgran4,
            tgran16,
            tgran64,
            erratum_a76_1286807,
            erratum_a55_2441007,
            erratum_a76_1286807_status,
            erratum_a55_2441007_status,
        }
    }

    /// Whether this CPU core requires the Break-Before-Make (BBM) TLBI workaround
    #[inline(always)]
    pub fn has_bbm_tlbi_erratum(&self) -> bool {
        self.erratum_a55_2441007 || self.erratum_a76_1286807
    }

    /// Validates whether the CPU core satisfies Ind OS Dual-Granule requirements:
    /// - TGran16 supported (for Kernel TTBR1_EL1)
    /// - TGran4 supported (for Userspace TTBR0_EL1)
    pub fn validate_dual_granule_support(&self) -> Result<(), &'static str> {
        if !self.tgran16.is_supported() {
            return Err("Hardware CPU does not support 16KB translation granule (TGran16)");
        }
        if !self.tgran4.is_supported() {
            return Err("Hardware CPU does not support 4KB translation granule (TGran4)");
        }
        Ok(())
    }

    /// Identifies the core architecture name
    pub fn core_name(&self) -> &'static str {
        match (self.implementer, self.part_number) {
            (0x41, 0xD0B) => "ARM Cortex-A76",
            (0x41, 0xD05) => "ARM Cortex-A55",
            (0x51, 0x804) => "Qualcomm Kryo 470 Gold",
            (0x51, 0x805) => "Qualcomm Kryo 470 Silver",
            (0x41, 0xD03) => "ARM Cortex-A53",
            (0x41, 0xD07) => "ARM Cortex-A57",
            (0x41, 0xD08) => "ARM Cortex-A72",
            (0x41, 0xD09) => "ARM Cortex-A73",
            (0x41, 0xD0A) => "ARM Cortex-A75",
            (0x41, 0xD0C) => "ARM Neoverse N1",
            (0x51, _) => "Qualcomm Custom Core",
            _ => "Generic ARM64 Core",
        }
    }
}

/// Executes local non-shareable TLB invalidation by ASID on the current core
#[inline(always)]
pub fn local_tlbi_asid(asid: u16) {
    #[cfg(all(not(test), target_os = "none"))]
    {
        let asid_val = (asid as u64) << 48;
        unsafe {
            core::arch::asm!(
                "dsb nshst",
                "tlbi aside1, {}",
                "dsb nsh",
                "isb",
                in(reg) asid_val,
                options(nostack)
            );
        }
    }
    #[cfg(not(all(not(test), target_os = "none")))]
    let _ = asid;
}

/// Executes local non-shareable complete TLB invalidation on the current core
#[inline(always)]
pub fn local_tlbi_all() {
    #[cfg(all(not(test), target_os = "none"))]
    unsafe {
        core::arch::asm!(
            "dsb nshst",
            "tlbi vmalle1",
            "dsb nsh",
            "isb",
            options(nostack)
        );
    }
}

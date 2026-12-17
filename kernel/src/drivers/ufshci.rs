//! JEDEC UFSHCI v2.1+ Native Host Controller Driver & SM7150 Transport (`SP-74` / `SP-75`)
//!
//! Architecture & Compliance:
//! - Grounded against JEDEC JESD223C/D UFSHCI and Qualcomm SM7150 `/soc/ufshc@1d84000` (`hanoip.dts`).
//! - Hardware Safety Lock (`Rule N-06` / `INV-UFS-JRN-003`): Enforces an immutable read-only
//!   SCSI/Query opcode allow-list inside the transport submission engine; any write, erase, format,
//!   unmap, or persistent descriptor-mutation request is refused prior to `REG_UTRLDBR`.
//! - Non-Coherent DMA Safe: Explicitly maintains ARM64 data caches (`dsb sy` + `dc civac`) across
//!   `UTRL`, `UTMRL`, `UCD` command descriptors, `PRDT` scatter-gather entries, and 4 KiB DMA buffers.
//! - Zero-heap `#![no_std]` design with full `UfsMmioBus` trait separation for host unit testing.

use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{compiler_fence, Ordering};

/// Logical block size for UFS mass storage LUNs on SM7150 (`SKhynix H9HQ15AECMBDAR`).
pub const UFS_BLOCK_SIZE: usize = 4096;

/// Bounded MMIO poll iterations before surfacing `UfsError::Timeout`.
pub const UFS_POLL_LIMIT: usize = 200_000;

/// Single 16 KiB `FRAME_ALLOCATOR` DMA frame layout (`1:1` PA on SM7150; no IOMMU).
pub const UFS_DMA_OFF_UTRL: usize = 0x0000; // 32 * 32 B = 1024 B (1 KiB aligned)
pub const UFS_DMA_OFF_UTMRL: usize = 0x0400; // 8 * 80 B = 640 B (1 KiB aligned)
pub const UFS_DMA_OFF_UCD: usize = 0x0800; // 128 B aligned Command/Response UPIU + PRDT
pub const UFS_DMA_OFF_BOUNCE: usize = 0x1000; // 4096 B page-aligned data bounce buffer (12 KiB = 3 blocks)
pub const UFS_DMA_BOUNCE_BLOCKS: usize = 3; // Max 4 KiB blocks per SCSI transfer within one 16 KiB frame
pub const UFS_DMA_ARENA_SPAN: usize = 0x2000; // Minimum 8 KiB (1 block); 16 KiB frame yields 3 bounce blocks

// ============================================================================
// JEDEC UFSHCI Register Offsets (ufs_mem @ 0x01D8_4000)
// ============================================================================
pub const REG_CAP: usize = 0x00;
pub const REG_VER: usize = 0x08;
pub const REG_HCPID: usize = 0x10;
pub const REG_HCMID: usize = 0x14;
pub const REG_AHIT: usize = 0x18;

pub const REG_IS: usize = 0x20;
pub const REG_IE: usize = 0x24;
pub const REG_HCS: usize = 0x30;
pub const REG_HCE: usize = 0x34;
pub const REG_UECPA: usize = 0x38;
pub const REG_UECDL: usize = 0x3C;
pub const REG_UECN: usize = 0x40;
pub const REG_UECT: usize = 0x44;
pub const REG_UECDME: usize = 0x48;
pub const REG_UTRIACR: usize = 0x4C;

pub const REG_UTRLBA: usize = 0x50;
pub const REG_UTRLBAU: usize = 0x54;
pub const REG_UTRLDBR: usize = 0x58;
pub const REG_UTRLCLR: usize = 0x5C;
pub const REG_UTRLRSR: usize = 0x60;
/// UTP Transfer Request List Completion Notification Register (UFSHCI >= 3.0 / JESD223D).
/// Offset `0x64` is Reserved in UFSHCI 2.1 (`VER = 0x0000_0210`) and must be version-gated.
pub const REG_UTRLCNR: usize = 0x64;
pub const UFSHCI_VER_3_0: u32 = 0x0000_0300;

/// Returns true only when UFSHCI major version is `>= 3` (`UTRLCNR` @ `0x64` exists).
/// On UFSHCI 2.1 (`0x0000_0210`), slot completion uses `IS.UTRCS` + `UTRLDBR` + `UTRD.OCS`.
#[inline]
pub const fn ufshci_supports_utrlcnr(ver: u32) -> bool {
    ((ver >> 8) & 0xFF) >= 3
}

pub const REG_UTMRLBA: usize = 0x70;
pub const REG_UTMRLBAU: usize = 0x74;
pub const REG_UTMRLDBR: usize = 0x78;
pub const REG_UTMRLCLR: usize = 0x7C;
pub const REG_UTMRLRSR: usize = 0x80;

pub const REG_UICCMD: usize = 0x90;
pub const REG_UICCMDARG1: usize = 0x94;
pub const REG_UICCMDARG2: usize = 0x98;
pub const REG_UICCMDARG3: usize = 0x9C;

// Qualcomm SM7150 Vendor-Specific Host Registers
pub const REG_VS_UFS_SYS1CLK_1US: usize = 0xC0;
pub const REG_VS_UFS_TX_SYMBOL_CLK_NS_US: usize = 0xC4;
pub const REG_VS_UFS_CLK_NS_REG: usize = 0xD0;
pub const REG_VS_UFS_CFG1: usize = 0xDC;
pub const REG_VS_UFS_CFG2: usize = 0xE0;
pub const REG_VS_UFS_DBG: usize = 0xE8;

// Register Bit Masks
pub const HCE_ENABLE: u32 = 1 << 0;
pub const HCE_CRYPTO_GENERAL_EN: u32 = 1 << 1;

pub const HCS_DP: u32 = 1 << 0; // Device Present
pub const HCS_UTRLRDY: u32 = 1 << 1;
pub const HCS_UTMRLRDY: u32 = 1 << 2;
pub const HCS_UCRDY: u32 = 1 << 3;
pub const HCS_UPMCRS_MASK: u32 = 0x7 << 8;
pub const HCS_UPMCRS_PWR_LOCAL: u32 = 0x1 << 8;

pub const IS_UTRCS: u32 = 1 << 0; // UTP Transfer Request Completion Status
pub const IS_UDEPRI: u32 = 1 << 1;
pub const IS_UE: u32 = 1 << 2; // UIC Error
pub const IS_UTMS: u32 = 1 << 3;
pub const IS_UPMS: u32 = 1 << 4;
pub const IS_UHXS: u32 = 1 << 5;
pub const IS_UHES: u32 = 1 << 6;
pub const IS_ULLS: u32 = 1 << 7;
pub const IS_ULSS: u32 = 1 << 8;
pub const IS_UTMRCS: u32 = 1 << 9;
pub const IS_UCCS: u32 = 1 << 10; // UIC Command Completion Status
pub const IS_DFES: u32 = 1 << 11; // Device Fatal Error
pub const IS_UTPES: u32 = 1 << 12;
pub const IS_HCFES: u32 = 1 << 16; // Host Controller Fatal Error
pub const IS_SBFES: u32 = 1 << 17; // System Bus Fatal Error
pub const IS_FATAL_ERR_MASK: u32 = IS_DFES | IS_HCFES | IS_SBFES | IS_UTPES;

pub const UTRLRSR_EN: u32 = 1 << 0;
pub const UTMRLRSR_EN: u32 = 1 << 0;

// UIC DME Opcodes
pub const UIC_CMD_DME_GET: u32 = 0x01;
pub const UIC_CMD_DME_SET: u32 = 0x02;
pub const UIC_CMD_DME_PEER_GET: u32 = 0x03;
pub const UIC_CMD_DME_PEER_SET: u32 = 0x04;
pub const UIC_CMD_DME_RESET: u32 = 0x14;
pub const UIC_CMD_DME_LINKSTARTUP: u32 = 0x16;
pub const UIC_CMD_DME_HIBERNATE_ENTER: u32 = 0x17;
pub const UIC_CMD_DME_HIBERNATE_EXIT: u32 = 0x18;

// Common UniPro MIB Attribute IDs
pub const MIB_PA_ACTIVETXDATALANES: u16 = 0x1560;
pub const MIB_PA_TXGEAR: u16 = 0x1568;
pub const MIB_PA_PWRMODE: u16 = 0x1571;
pub const MIB_PA_ACTIVERXDATALANES: u16 = 0x1580;
pub const MIB_PA_RXGEAR: u16 = 0x1583;
pub const MIB_PA_MAXRXHSGEAR: u16 = 0x1587;

// UPIU Transaction Opcodes
pub const UPIU_OP_NOP_OUT: u8 = 0x00;
pub const UPIU_OP_COMMAND: u8 = 0x01;
pub const UPIU_OP_TASK_MGMT_REQ: u8 = 0x04;
pub const UPIU_OP_QUERY_REQ: u8 = 0x16;
pub const UPIU_OP_NOP_IN: u8 = 0x20;
pub const UPIU_OP_RESPONSE: u8 = 0x21;
pub const UPIU_OP_QUERY_RSP: u8 = 0x36;
pub const UPIU_OP_REJECT: u8 = 0x3F;

// Query Function & Opcodes
pub const QUERY_FN_STANDARD_READ: u8 = 0x01;
pub const QUERY_FN_STANDARD_WRITE: u8 = 0x81;
pub const QUERY_OP_NOP: u8 = 0x00;
pub const QUERY_OP_READ_DESC: u8 = 0x01;
pub const QUERY_OP_WRITE_DESC: u8 = 0x02;
pub const QUERY_OP_READ_ATTR: u8 = 0x03;
pub const QUERY_OP_WRITE_ATTR: u8 = 0x04;
pub const QUERY_OP_READ_FLAG: u8 = 0x05;
pub const QUERY_OP_SET_FLAG: u8 = 0x06;
pub const QUERY_OP_CLEAR_FLAG: u8 = 0x07;
pub const QUERY_OP_TOGGLE_FLAG: u8 = 0x08;

pub const UFS_DESC_IDN_DEVICE: u8 = 0x00;
pub const UFS_DESC_IDN_CONFIGURATION: u8 = 0x01;
pub const UFS_DESC_IDN_UNIT: u8 = 0x02;
pub const UFS_DESC_IDN_GEOMETRY: u8 = 0x07;
pub const UFS_DESC_IDN_HEALTH: u8 = 0x09;

// Task Management Functions (JESD220 §10.7.7)
pub const UFS_TM_ABORT_TASK: u8 = 0x01;
pub const UFS_TM_ABORT_TASK_SET: u8 = 0x02;
pub const UFS_TM_CLEAR_TASK_SET: u8 = 0x04;
pub const UFS_TM_LOGICAL_UNIT_RESET: u8 = 0x08;
pub const UFS_TM_QUERY_TASK: u8 = 0x80;
pub const UPIU_OP_TASK_MGMT_RSP: u8 = 0x24;

// SCSI Service Actions
pub const SCSI_SA_READ_CAPACITY_16: u8 = 0x10;

// SCSI Opcodes (SBC / SPC)
pub const SCSI_OP_TEST_UNIT_READY: u8 = 0x00;
pub const SCSI_OP_REQUEST_SENSE: u8 = 0x03;
pub const SCSI_OP_INQUIRY: u8 = 0x12;
pub const SCSI_OP_READ_CAPACITY_10: u8 = 0x25;
pub const SCSI_OP_READ_10: u8 = 0x28;
pub const SCSI_OP_WRITE_10: u8 = 0x2A;
pub const SCSI_OP_SYNCHRONIZE_CACHE_10: u8 = 0x35;
pub const SCSI_OP_UNMAP: u8 = 0x42;
pub const SCSI_OP_READ_16: u8 = 0x88;
pub const SCSI_OP_WRITE_16: u8 = 0x8A;
pub const SCSI_OP_SERVICE_ACTION_IN_16: u8 = 0x9E;

// Transfer Descriptor Command Types & Data Direction
pub const UTRD_CT_UFS_STORAGE: u32 = 0x1 << 28;
pub const UTRD_DD_NO_DATA: u32 = 0x0 << 25;
pub const UTRD_DD_SYS_TO_DEV: u32 = 0x1 << 25;
pub const UTRD_DD_DEV_TO_SYS: u32 = 0x2 << 25;
pub const UTRD_OCS_SUCCESS: u8 = 0x00;
pub const UTRD_OCS_INVALID: u8 = 0x0F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsError {
    NotInitialized,
    UnmappedMmio,
    ClockGated,
    WriteProtected,
    UnsafeOpcodeBlocked,
    ControllerDisabled,
    OwnershipDenied(UfsOwnershipVerdict),
    LinkStartupFailed,
    UicError(u32),
    FatalControllerError(u32),
    CommandStatusError(u8),
    ScsiCheckCondition(u8),
    InvalidResponse,
    InvalidAlignment,
    Timeout,
    OutOfBounds,
}

impl UfsError {
    pub const fn as_errno_str(self) -> &'static str {
        match self {
            Self::NotInitialized => "ENODEV: UFS controller not initialized",
            Self::UnmappedMmio => "EFAULT: UFS MMIO aperture unmapped",
            Self::ClockGated => "EAGAIN: UFS GCC/GDSC clock or power domain gated",
            Self::WriteProtected | Self::UnsafeOpcodeBlocked => {
                "EROFS: Physical UFS writes locked by INV-UFS-JRN-003"
            }
            Self::ControllerDisabled => "EIO: UFS host controller disabled (HCE=0)",
            Self::OwnershipDenied(verdict) => verdict.as_diagnostic_str(),
            Self::LinkStartupFailed => "EIO: UFS UniPro DME_LINKSTARTUP failed",
            Self::UicError(_) => "EIO: UFS UIC DME command error",
            Self::FatalControllerError(_) => "EIO: UFS fatal host/bus error",
            Self::CommandStatusError(_) => "EIO: UFSHCI UTRD OCS failure",
            Self::ScsiCheckCondition(_) => "EIO: SCSI target status non-zero",
            Self::InvalidResponse => "EPROTO: Malformed UFS UPIU/GPT response",
            Self::InvalidAlignment => "EINVAL: UFS DMA descriptor alignment violation",
            Self::Timeout => "ETIMEDOUT: UFS command completion timeout",
            Self::OutOfBounds => "EINVAL: UFS LBA out of bounds",
        }
    }
}

// ============================================================================
// Sealed Fail-Closed Controller & Queue Ownership Capability Model (MMIO-Free)
// ============================================================================

/// Unforgeable seal protecting `OwnershipOriginHint::IndOsExclusiveHandoff`.
/// Only private internal constructors (none present in non-test builds) can create this token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealedExclusiveHandoff {
    _private: (),
}

/// Unforgeable token required by `UfsMmioBus` methods so raw MMIO/DMA writes cannot bypass `UfshciController`.
pub struct MmioBusCap {
    _private: (),
}

/// Provenance hint classifying who initialized/retains the UFSHCI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipOriginHint {
    /// Ownership provenance is unknown or unverified (fail closed).
    Unknown,
    /// Bootloader / firmware retained controller initialization or queues.
    FirmwareRetained,
    /// Exclusive handoff proven via an unforgeable `SealedExclusiveHandoff`.
    IndOsExclusiveHandoff(SealedExclusiveHandoff),
}

/// Concrete parsed & validated DTB binding state for the UFSHCI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsDtbProvenance {
    Unverified,
    MissingOrDisabled,
    Validated {
        ram_populated: bool,
        dt_source_validated: bool,
        hc_mem_base: u64,
        hc_mem_size: u64,
        phy_ready: bool,
    },
}

/// Concrete kernel page-table mapping state for the UFSHCI controller MMIO aperture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsMmioMappingProvenance {
    Unmapped,
    Mapped {
        mmio_phys: usize,
        aperture_bytes: usize,
    },
}

/// Concrete raw GCC power-domain and clock-branch register observations (no boolean claims).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsPowerClockProvenance {
    Unprobed,
    Sampled {
        gdsc_reg: u32,
        ahb_cbcr: u32,
        axi_cbcr: u32,
        unipro_cbcr: u32,
    },
}

impl UfsPowerClockProvenance {
    #[inline]
    pub const fn is_active(self) -> bool {
        match self {
            Self::Unprobed => false,
            Self::Sampled {
                gdsc_reg,
                ahb_cbcr,
                axi_cbcr,
                unipro_cbcr,
            } => {
                let gdsc_on = (gdsc_reg & (1 << 31)) != 0 && (gdsc_reg & 1) == 0;
                let ahb_on = (ahb_cbcr & 1) != 0 && (ahb_cbcr & (1 << 31)) == 0;
                let axi_on = (axi_cbcr & 1) != 0 && (axi_cbcr & (1 << 31)) == 0;
                let unipro_on = (unipro_cbcr & 1) != 0 && (unipro_cbcr & (1 << 31)) == 0;
                gdsc_on && ahb_on && axi_on && unipro_on
            }
        }
    }
}

/// Concrete IOMMU/SMMU resolution provenance for UFS DMA transactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsIommuProvenance {
    Unknown,
    PresentInDtb,
    AbsentInValidatedDtb { hc_iommus_prop_present: bool },
}

/// Concrete physical DMA arena provenance resolved against RAM banks, allocator bounds, and direct map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsDmaProvenance {
    Unproven,
    RejectedUnsafe,
    VerifiedDirectMapArena {
        arena_phys: u64,
        arena_bytes: usize,
        ram_bank_base: u64,
        ram_bank_size: u64,
        allocator_base: u64,
        allocator_size: u64,
        direct_map_end: u64,
        overlaps_reserved_count: usize,
    },
}

/// Concrete platform, DTB, clock/power, IOMMU, and DMA provenance bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsPlatformProvenance {
    pub observation_complete: bool,
    pub observation_fresh: bool,
    pub dtb: UfsDtbProvenance,
    pub mmio: UfsMmioMappingProvenance,
    pub power_clock: UfsPowerClockProvenance,
    pub iommu: UfsIommuProvenance,
    pub dma: UfsDmaProvenance,
    pub origin: OwnershipOriginHint,
}

impl UfsPlatformProvenance {
    pub const fn fail_closed() -> Self {
        Self {
            observation_complete: false,
            observation_fresh: false,
            dtb: UfsDtbProvenance::Unverified,
            mmio: UfsMmioMappingProvenance::Unmapped,
            power_clock: UfsPowerClockProvenance::Unprobed,
            iommu: UfsIommuProvenance::Unknown,
            dma: UfsDmaProvenance::Unproven,
            origin: OwnershipOriginHint::Unknown,
        }
    }
}

/// Opaque, non-forgeable authorization capability proving platform provenance and exclusive UFS handoff.
/// Has NO public or `pub(crate)` constructors; unavailable in non-test production builds until
/// genuine SMMU/handoff prerequisites exist.
#[derive(Debug)]
pub struct UfsOwnershipCapability {
    _private: (),
    provenance: UfsPlatformProvenance,
    bound_dma_phys: u64,
    bound_mmio_phys: usize,
    bound_dma_len: usize,
}

/// Fail-closed ownership verdict returned by [`evaluate_ufs_ownership`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsOwnershipVerdict {
    Unverified,
    IncompleteObservation,
    StaleObservation,
    ContradictoryRegisters,
    PlatformNotReady,
    IommuTranslationUnresolved,
    DmaNotProven,
    TransferDoorbellBusy,
    TaskMgmtDoorbellBusy,
    FirmwareQueuesActive,
    FirmwareRetained,
    OwnershipUnknown,
    ControllerNotReady,
    ControllerReadyUnowned,
    OwnedCleanForSetup,
    OwnedReadyForQueues,
    OwnedActiveQueues,
}

impl UfsOwnershipVerdict {
    #[inline]
    pub const fn is_owned(self) -> bool {
        matches!(
            self,
            Self::OwnedCleanForSetup | Self::OwnedReadyForQueues | Self::OwnedActiveQueues
        )
    }

    #[inline]
    pub const fn can_enable_controller(self) -> bool {
        matches!(self, Self::OwnedCleanForSetup | Self::OwnedReadyForQueues)
    }

    #[inline]
    pub const fn can_configure_lists(self) -> bool {
        matches!(self, Self::OwnedReadyForQueues)
    }

    #[inline]
    pub const fn can_send_uic(self) -> bool {
        matches!(self, Self::OwnedReadyForQueues | Self::OwnedActiveQueues)
    }

    #[inline]
    pub const fn can_submit_transfers(self) -> bool {
        matches!(self, Self::OwnedActiveQueues)
    }

    pub const fn as_diagnostic_str(self) -> &'static str {
        match self {
            Self::Unverified => "EPERM: UFS ownership unverified; controller writes blocked",
            Self::IncompleteObservation => {
                "EAGAIN: UFS ownership denied due to incomplete observation or zero CAP/VER"
            }
            Self::StaleObservation => {
                "EAGAIN: UFS ownership denied because cached snapshot is stale"
            }
            Self::ContradictoryRegisters => {
                "EIO: UFS ownership denied due to contradictory UFSHCI registers"
            }
            Self::PlatformNotReady => {
                "EAGAIN: UFS ownership denied; DTB, MMIO, power domain, or clocks not ready"
            }
            Self::IommuTranslationUnresolved => {
                "EPERM: UFS ownership denied; IOMMU/SMMU state unresolved or present in DTB"
            }
            Self::DmaNotProven => {
                "EINVAL: UFS ownership denied; DMA ring provenance or alignment unproven"
            }
            Self::TransferDoorbellBusy => {
                "EBUSY: UFS ownership denied; UTRLDBR has in-flight transfer requests"
            }
            Self::TaskMgmtDoorbellBusy => {
                "EBUSY: UFS ownership denied; UTMRLDBR has in-flight task-mgmt requests"
            }
            Self::FirmwareQueuesActive => {
                "EPERM: UFS ownership denied; firmware already configured UTRL/UTMRL queues"
            }
            Self::FirmwareRetained => {
                "EPERM: UFS ownership denied; controller retained by firmware"
            }
            Self::OwnershipUnknown => {
                "EPERM: UFS ownership denied; controller ownership provenance unknown"
            }
            Self::ControllerNotReady => {
                "EAGAIN: UFS ownership denied; HCS ready bits not asserted"
            }
            Self::ControllerReadyUnowned => {
                "EPERM: UFS ownership denied; HCE=1 and DBR=0 alone do not prove ownership"
            }
            Self::OwnedCleanForSetup => "OK: Exclusive IndOS UFS ownership proven (clean pre-HCE)",
            Self::OwnedReadyForQueues => {
                "OK: Exclusive IndOS UFS ownership proven (HCE enabled, awaiting lists)"
            }
            Self::OwnedActiveQueues => "OK: Exclusive IndOS UFS ownership proven (active lists)",
        }
    }

    pub const fn as_short_label(self) -> &'static str {
        match self {
            Self::Unverified | Self::IncompleteObservation | Self::StaleObservation
            | Self::PlatformNotReady => "GATED / UNPROBED",
            Self::ContradictoryRegisters => "CONTRADICTORY REGS (HALT)",
            Self::IommuTranslationUnresolved => "IOMMU UNRESOLVED (NO TAKEOVER)",
            Self::DmaNotProven => "DMA UNPROVEN (NO TAKEOVER)",
            Self::TransferDoorbellBusy => "IN-FLIGHT CMD (DBR!=0)",
            Self::TaskMgmtDoorbellBusy => "TM QUEUE BUSY (UTMRL!=0)",
            Self::FirmwareQueuesActive => "FW QUEUE RETAINED (LOCK)",
            Self::FirmwareRetained => "FW RETAINED (NO TAKEOVER)",
            Self::OwnershipUnknown => "OWNERSHIP UNKNOWN (LOCK)",
            Self::ControllerNotReady => "CTRL NOT READY (RDY=0)",
            Self::ControllerReadyUnowned => "UNOWNED HCE=1/DBR=0 (LOCK)",
            Self::OwnedCleanForSetup => "INDOS OWNED (SETUP)",
            Self::OwnedReadyForQueues => "INDOS OWNED (HCE=1)",
            Self::OwnedActiveQueues => "INDOS OWNED QUEUE",
        }
    }
}

/// Platform, DTB, clock, DMA, and origin attestation supplied to hardware ownership verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsOwnershipAttestation {
    pub observation_complete: bool,
    pub observation_fresh: bool,
    pub dt_ready: bool,
    pub mmio_mapped: bool,
    pub power_domain_on: bool,
    pub clocks_active: bool,
    pub dt_iommus_present: bool,
    pub indos_dma_proven: bool,
    pub origin: OwnershipOriginHint,
}

impl UfsOwnershipAttestation {
    pub const fn fail_closed() -> Self {
        Self {
            observation_complete: false,
            observation_fresh: false,
            dt_ready: false,
            mmio_mapped: false,
            power_domain_on: false,
            clocks_active: false,
            dt_iommus_present: true,
            indos_dma_proven: false,
            origin: OwnershipOriginHint::Unknown,
        }
    }
}

/// Complete pure snapshot combining concrete platform provenance, IndOS expectations, and registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsOwnershipObservation {
    pub provenance: UfsPlatformProvenance,
    pub expected_utrl_base: u64,
    pub expected_utmrl_base: u64,
    pub indos_claimed_hce: bool,
    pub indos_claimed_queues: bool,
    pub cap: u32,
    pub ver: u32,
    pub hce: u32,
    pub hcs: u32,
    pub utrlba: u32,
    pub utrlbau: u32,
    pub utrlrsr: u32,
    pub utrldbr: u32,
    pub utmrlba: u32,
    pub utmrlbau: u32,
    pub utmrlrsr: u32,
    pub utmrldbr: u32,
}

/// Verifies alignment, non-nullity, non-overlap, and 32/64-bit capability bounds of DMA ring bases.
pub const fn valid_indos_dma_layout(utrl_base: u64, utmrl_base: u64, cap_64bit: bool) -> bool {
    if utrl_base == 0 || utmrl_base == 0 {
        return false;
    }
    if (utrl_base & 0x3FF) != 0 || (utmrl_base & 0x3FF) != 0 {
        return false;
    }
    let diff = if utrl_base >= utmrl_base {
        utrl_base - utmrl_base
    } else {
        utmrl_base - utrl_base
    };
    if diff < 1024 {
        return false;
    }
    cap_64bit || ((utrl_base >> 32) == 0 && (utmrl_base >> 32) == 0)
}

#[inline]
const fn platform_provenance_ready(prov: &UfsPlatformProvenance) -> bool {
    let (hc_base, dt_ok) = match prov.dtb {
        UfsDtbProvenance::Validated {
            ram_populated,
            dt_source_validated,
            hc_mem_base,
            hc_mem_size,
            phy_ready,
        } => (
            hc_mem_base,
            ram_populated
                && dt_source_validated
                && phy_ready
                && hc_mem_base != 0
                && hc_mem_size >= 0x3000,
        ),
        _ => (0, false),
    };
    let mmio_ok = match prov.mmio {
        UfsMmioMappingProvenance::Mapped {
            mmio_phys,
            aperture_bytes,
        } => mmio_phys != 0 && aperture_bytes >= 0x3000 && (mmio_phys as u64) == hc_base,
        UfsMmioMappingProvenance::Unmapped => false,
    };
    dt_ok && mmio_ok && prov.power_clock.is_active()
}

#[inline]
const fn iommu_allows_direct_dma(iommu: UfsIommuProvenance) -> bool {
    matches!(
        iommu,
        UfsIommuProvenance::AbsentInValidatedDtb {
            hc_iommus_prop_present: false
        }
    )
}

#[inline]
const fn dma_provenance_valid(
    dma: UfsDmaProvenance,
    expected_utrl_base: u64,
    expected_utmrl_base: u64,
    cap_64bit: bool,
) -> bool {
    match dma {
        UfsDmaProvenance::VerifiedDirectMapArena {
            arena_phys,
            arena_bytes,
            ram_bank_base,
            ram_bank_size,
            allocator_base,
            allocator_size,
            direct_map_end,
            overlaps_reserved_count,
        } => {
            if overlaps_reserved_count != 0
                || arena_phys == 0
                || arena_bytes < UFS_DMA_ARENA_SPAN
                || (arena_phys & 0xFFF) != 0
            {
                return false;
            }
            let Some(arena_end) = arena_phys.checked_add(arena_bytes as u64) else {
                return false;
            };
            let Some(ram_end) = ram_bank_base.checked_add(ram_bank_size) else {
                return false;
            };
            let Some(alloc_end) = allocator_base.checked_add(allocator_size) else {
                return false;
            };
            if arena_phys < ram_bank_base
                || arena_end > ram_end
                || arena_phys < allocator_base
                || arena_end > alloc_end
                || arena_end > direct_map_end
            {
                return false;
            }
            if expected_utrl_base != arena_phys + (UFS_DMA_OFF_UTRL as u64)
                || expected_utmrl_base != arena_phys + (UFS_DMA_OFF_UTMRL as u64)
            {
                return false;
            }
            valid_indos_dma_layout(expected_utrl_base, expected_utmrl_base, cap_64bit)
        }
        _ => false,
    }
}

/// Pure fail-closed UFSHCI controller/queue ownership evaluator (decoupled from MMIO hardware).
pub const fn evaluate_ufs_ownership(obs: &UfsOwnershipObservation) -> UfsOwnershipVerdict {
    if !obs.provenance.observation_complete {
        return UfsOwnershipVerdict::IncompleteObservation;
    }
    if !obs.provenance.observation_fresh {
        return UfsOwnershipVerdict::StaleObservation;
    }
    if !platform_provenance_ready(&obs.provenance) {
        return UfsOwnershipVerdict::PlatformNotReady;
    }
    if obs.cap == u32::MAX || obs.ver == u32::MAX || obs.hce == u32::MAX || obs.hcs == u32::MAX {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if obs.cap == 0 || obs.ver == 0 {
        return UfsOwnershipVerdict::IncompleteObservation;
    }

    let hce_en = (obs.hce & HCE_ENABLE) != 0;
    let dp = (obs.hcs & HCS_DP) != 0;
    let utrl_rdy = (obs.hcs & HCS_UTRLRDY) != 0;
    let utmrl_rdy = (obs.hcs & HCS_UTMRLRDY) != 0;
    let uc_rdy = (obs.hcs & HCS_UCRDY) != 0;
    let utrl_run = (obs.utrlrsr & UTRLRSR_EN) != 0;
    let utmrl_run = (obs.utmrlrsr & UTMRLRSR_EN) != 0;
    let utrl_addr = ((obs.utrlbau as u64) << 32) | (obs.utrlba as u64);
    let utmrl_addr = ((obs.utmrlbau as u64) << 32) | (obs.utmrlba as u64);
    let cap_64bit = (obs.cap & (1 << 24)) != 0;

    // 1. Reject UFSHCI hardware invariant contradictions immediately.
    if !hce_en && (dp || utrl_rdy || utmrl_rdy || uc_rdy || utrl_run || utmrl_run || obs.utrldbr != 0 || obs.utmrldbr != 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if (utrl_run && utrl_addr == 0) || (utmrl_run && utmrl_addr == 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if (utrl_addr != 0 && (utrl_addr & 0x3FF) != 0) || (utmrl_addr != 0 && (utmrl_addr & 0x3FF) != 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if !cap_64bit && (obs.utrlbau != 0 || obs.utmrlbau != 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if obs.utrldbr != 0 && (!hce_en || !utrl_run || !utrl_rdy || utrl_addr == 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if obs.utmrldbr != 0 && (!hce_en || !utmrl_run || !utmrl_rdy || utmrl_addr == 0) {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if obs.indos_claimed_hce && !hce_en {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }
    if obs.indos_claimed_queues
        && (!obs.indos_claimed_hce
            || !utrl_run
            || !utmrl_run
            || utrl_addr != obs.expected_utrl_base
            || utmrl_addr != obs.expected_utmrl_base)
    {
        return UfsOwnershipVerdict::ContradictoryRegisters;
    }

    // 2. Reject any active hardware doorbells across both queues.
    if obs.utrldbr != 0 {
        return UfsOwnershipVerdict::TransferDoorbellBusy;
    }
    if obs.utmrldbr != 0 {
        return UfsOwnershipVerdict::TaskMgmtDoorbellBusy;
    }

    // 3. Previously established active IndOS queues must still satisfy all invariants.
    if obs.indos_claimed_queues {
        if !matches!(obs.provenance.origin, OwnershipOriginHint::IndOsExclusiveHandoff(_)) {
            return UfsOwnershipVerdict::ControllerReadyUnowned;
        }
        if !iommu_allows_direct_dma(obs.provenance.iommu) {
            return UfsOwnershipVerdict::IommuTranslationUnresolved;
        }
        if !dma_provenance_valid(
            obs.provenance.dma,
            obs.expected_utrl_base,
            obs.expected_utmrl_base,
            cap_64bit,
        ) {
            return UfsOwnershipVerdict::DmaNotProven;
        }
        if !utrl_rdy || !utmrl_rdy {
            return UfsOwnershipVerdict::ControllerNotReady;
        }
        return UfsOwnershipVerdict::OwnedActiveQueues;
    }

    // 4. Never overwrite pre-existing / firmware-configured queue bases or active run bits.
    if utrl_addr != 0 || utrl_run || utmrl_addr != 0 || utmrl_run {
        return UfsOwnershipVerdict::FirmwareQueuesActive;
    }

    // 5. Controller enabled by IndOS awaiting queue list configuration.
    if obs.indos_claimed_hce {
        if !matches!(obs.provenance.origin, OwnershipOriginHint::IndOsExclusiveHandoff(_)) {
            return UfsOwnershipVerdict::ControllerReadyUnowned;
        }
        if !iommu_allows_direct_dma(obs.provenance.iommu) {
            return UfsOwnershipVerdict::IommuTranslationUnresolved;
        }
        if !dma_provenance_valid(
            obs.provenance.dma,
            obs.expected_utrl_base,
            obs.expected_utmrl_base,
            cap_64bit,
        ) {
            return UfsOwnershipVerdict::DmaNotProven;
        }
        if !utrl_rdy || !utmrl_rdy || !uc_rdy {
            return UfsOwnershipVerdict::ControllerNotReady;
        }
        return UfsOwnershipVerdict::OwnedReadyForQueues;
    }

    // 6. Unclaimed controller: HCE=1 or DBR=0 alone NEVER proves ownership.
    if hce_en {
        return match obs.provenance.origin {
            OwnershipOriginHint::FirmwareRetained => UfsOwnershipVerdict::FirmwareRetained,
            OwnershipOriginHint::Unknown | OwnershipOriginHint::IndOsExclusiveHandoff(_) => {
                if !utrl_rdy || !utmrl_rdy || !uc_rdy {
                    UfsOwnershipVerdict::ControllerNotReady
                } else {
                    UfsOwnershipVerdict::ControllerReadyUnowned
                }
            }
        };
    }

    match obs.provenance.origin {
        OwnershipOriginHint::Unknown => UfsOwnershipVerdict::OwnershipUnknown,
        OwnershipOriginHint::FirmwareRetained => UfsOwnershipVerdict::FirmwareRetained,
        OwnershipOriginHint::IndOsExclusiveHandoff(_) => {
            if !iommu_allows_direct_dma(obs.provenance.iommu) {
                return UfsOwnershipVerdict::IommuTranslationUnresolved;
            }
            if !dma_provenance_valid(
                obs.provenance.dma,
                obs.expected_utrl_base,
                obs.expected_utmrl_base,
                cap_64bit,
            ) {
                return UfsOwnershipVerdict::DmaNotProven;
            }
            UfsOwnershipVerdict::OwnedCleanForSetup
        }
    }
}

/// Hardware Transfer Request Descriptor (UFSHCI §6.1.1 — 32 bytes, 8-byte aligned).
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtrdDescriptor {
    pub dword0_ctrl: u32,
    pub dword1_reserved: u32,
    pub dword2_ocs: u32,
    pub dword3_reserved: u32,
    pub ucdba: u32,
    pub ucdbau: u32,
    pub resp_upiu_len_off: u16,
    pub resp_upiu_off: u16,
    pub prdt_len: u16,
    pub prdt_off: u16,
}

impl UtrdDescriptor {
    pub const fn zero() -> Self {
        Self {
            dword0_ctrl: 0,
            dword1_reserved: 0,
            dword2_ocs: UTRD_OCS_INVALID as u32,
            dword3_reserved: 0,
            ucdba: 0,
            ucdbau: 0,
            resp_upiu_len_off: 0,
            resp_upiu_off: 0,
            prdt_len: 0,
            prdt_off: 0,
        }
    }

    pub const fn new_read_command(
        ucd_phys: u64,
        data_dir: u32,
        resp_offset_dwords: u16,
        resp_len_dwords: u16,
        prdt_offset_dwords: u16,
        prdt_entries: u16,
    ) -> Self {
        Self {
            dword0_ctrl: UTRD_CT_UFS_STORAGE | data_dir,
            dword1_reserved: 0,
            dword2_ocs: UTRD_OCS_INVALID as u32,
            dword3_reserved: 0,
            ucdba: (ucd_phys & 0xFFFF_FFFF) as u32,
            ucdbau: (ucd_phys >> 32) as u32,
            resp_upiu_len_off: resp_len_dwords,
            resp_upiu_off: resp_offset_dwords,
            prdt_len: prdt_entries,
            prdt_off: prdt_offset_dwords,
        }
    }

    #[inline]
    pub const fn ocs(self) -> u8 {
        (self.dword2_ocs & 0xFF) as u8
    }
}

/// Hardware Task Management Request Descriptor (UFSHCI §6.2.1 — 80 bytes).
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtmrdDescriptor {
    pub words: [u32; 20],
}

impl UtmrdDescriptor {
    pub const fn zero() -> Self {
        Self { words: [0u32; 20] }
    }
}

/// Physical Region Description Table Entry (UFSHCI §6.1.2 — 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrdtEntry {
    pub base_addr: u32,
    pub upper_addr: u32,
    pub reserved: u32,
    pub data_byte_count: u32,
}

impl PrdtEntry {
    pub const fn new(phys_addr: u64, byte_len: u32) -> Self {
        let clamped = if byte_len == 0 {
            0
        } else {
            (byte_len - 1) & 0x0003_FFFF
        };
        Self {
            base_addr: (phys_addr & 0xFFFF_FFFF) as u32,
            upper_addr: (phys_addr >> 32) as u32,
            reserved: 0,
            data_byte_count: clamped,
        }
    }
}

/// UFS Command Descriptor layout (128-byte aligned for UTRD `UCDBA[6:0] == 0`).
#[repr(C, align(128))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsCommandDescriptor {
    pub cmd_upiu: [u8; 32],
    pub reserved_cmd: [u8; 96],
    pub resp_upiu: [u8; 32],
    pub reserved_resp: [u8; 96],
    pub prdt: [PrdtEntry; 4],
}

impl UfsCommandDescriptor {
    pub const CMD_OFF: usize = 0x000;
    pub const RESP_OFF: usize = 0x080;
    pub const PRDT_OFF: usize = 0x100;

    pub const fn zero() -> Self {
        Self {
            cmd_upiu: [0u8; 32],
            reserved_cmd: [0u8; 96],
            resp_upiu: [0u8; 32],
            reserved_resp: [0u8; 96],
            prdt: [PrdtEntry {
                base_addr: 0,
                upper_addr: 0,
                reserved: 0,
                data_byte_count: 0,
            }; 4],
        }
    }
}

/// Read-Only Opcode Gate (`INV-UFS-JRN-003` / `Rule N-06`).
#[inline]
pub const fn is_scsi_opcode_read_only_safe(opcode: u8) -> bool {
    matches!(
        opcode,
        SCSI_OP_TEST_UNIT_READY
            | SCSI_OP_REQUEST_SENSE
            | SCSI_OP_INQUIRY
            | SCSI_OP_READ_CAPACITY_10
            | SCSI_OP_READ_10
            | SCSI_OP_READ_16
            | SCSI_OP_SERVICE_ACTION_IN_16
    )
}

/// Read-Only Query Function/Opcode Gate (`INV-UFS-JRN-003`).
#[inline]
pub const fn is_query_op_read_only_safe(query_fn: u8, query_opcode: u8) -> bool {
    query_fn == QUERY_FN_STANDARD_READ
        && matches!(
            query_opcode,
            QUERY_OP_NOP | QUERY_OP_READ_DESC | QUERY_OP_READ_ATTR | QUERY_OP_READ_FLAG
        )
}

/// Read-Write Partition-Scoped Opcode Gate (only permitted when `arm_partition_write_scope` is active).
#[inline]
pub const fn is_scsi_opcode_partition_rw_safe(opcode: u8) -> bool {
    is_scsi_opcode_read_only_safe(opcode)
        || matches!(opcode, SCSI_OP_WRITE_10 | SCSI_OP_SYNCHRONIZE_CACHE_10)
}

/// Pure Big-Endian UFS UPIU Builders & Decoders.
pub fn encode_nop_out_upiu(task_tag: u8) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0] = UPIU_OP_NOP_OUT;
    out[3] = task_tag;
    out
}

pub fn encode_query_read_desc_upiu(task_tag: u8, desc_idn: u8, index: u8, read_len: u16) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0] = UPIU_OP_QUERY_REQ;
    out[3] = task_tag;
    out[4] = QUERY_FN_STANDARD_READ;
    // OSF bytes [12..28] hold TSR[0..16] per UFSHCI Query UPIU layout
    out[12] = QUERY_OP_READ_DESC;
    out[13] = desc_idn;
    out[14] = index;
    out[18] = (read_len >> 8) as u8;
    out[19] = (read_len & 0xFF) as u8;
    out
}

fn encode_scsi_cmd_upiu_checked(
    lun: u8,
    task_tag: u8,
    read_from_device: bool,
    expected_xfer_bytes: u32,
    cdb: &[u8; 16],
    allow_partition_writes: bool,
) -> Result<[u8; 32], UfsError> {
    let allowed = if allow_partition_writes {
        is_scsi_opcode_partition_rw_safe(cdb[0])
    } else {
        is_scsi_opcode_read_only_safe(cdb[0])
    };
    if !allowed {
        return Err(UfsError::UnsafeOpcodeBlocked);
    }
    let mut out = [0u8; 32];
    out[0] = UPIU_OP_COMMAND;
    out[1] = if expected_xfer_bytes == 0 {
        0
    } else if read_from_device {
        1 << 6 // R (Read) flag
    } else {
        1 << 5 // W (Write) flag
    };
    out[2] = lun;
    out[3] = task_tag;
    out[4] = 0x00; // Command Set Type = SCSI
    out[12..16].copy_from_slice(&expected_xfer_bytes.to_be_bytes());
    out[16..32].copy_from_slice(cdb);
    Ok(out)
}

pub fn encode_scsi_cmd_upiu(
    lun: u8,
    task_tag: u8,
    read_from_device: bool,
    expected_xfer_bytes: u32,
    cdb: &[u8; 16],
) -> Result<[u8; 32], UfsError> {
    encode_scsi_cmd_upiu_checked(lun, task_tag, read_from_device, expected_xfer_bytes, cdb, false)
}

pub fn cdb_test_unit_ready() -> [u8; 16] {
    [0u8; 16]
}

pub fn cdb_inquiry(alloc_len: u8) -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_INQUIRY;
    cdb[4] = alloc_len;
    cdb
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScsiSenseInfo {
    pub response_code: u8,
    pub sense_key: u8,
    pub asc: u8,
    pub ascq: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsDeviceDescriptor {
    pub b_length: u8,
    pub b_number_lu: u8,
    pub b_number_wlu: u8,
    pub b_device_sub_class: u8,
    pub w_spec_version: u16,
    pub w_manufacturer_id: u16,
    pub i_manufacturer_name: u8,
    pub i_product_name: u8,
    pub d_ext_ufs_features_support: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsGeometryDescriptor {
    pub b_length: u8,
    pub q_raw_device_capacity_512b: u64,
    pub b_max_number_lu: u8,
    pub d_segment_size: u32,
    pub b_allocation_unit_size: u8,
}

impl UfsGeometryDescriptor {
    #[inline]
    pub const fn raw_device_bytes(&self) -> u64 {
        self.q_raw_device_capacity_512b.saturating_mul(512)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsUnitDescriptor {
    pub lun: u8,
    pub b_lu_enable: u8,
    pub b_boot_lun_id: u8,
    pub b_lu_write_protect: u8,
    pub b_logical_block_size: u8,
    pub q_logical_block_count: u64,
    pub b_provisioning_type: u8,
}

impl UfsUnitDescriptor {
    #[inline]
    pub const fn is_enabled(&self) -> bool {
        self.b_lu_enable != 0
    }

    #[inline]
    pub const fn block_size_bytes(&self) -> u32 {
        if self.b_logical_block_size >= 9 && self.b_logical_block_size <= 16 {
            1u32 << (self.b_logical_block_size as u32)
        } else {
            4096
        }
    }

    #[inline]
    pub const fn total_bytes(&self) -> u64 {
        self.q_logical_block_count.saturating_mul(self.block_size_bytes() as u64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsHealthDescriptor {
    pub b_length: u8,
    pub b_pre_eol_info: u8,
    pub b_device_life_time_est_a: u8,
    pub b_device_life_time_est_b: u8,
}

pub fn cdb_read_capacity_16() -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_SERVICE_ACTION_IN_16;
    cdb[1] = SCSI_SA_READ_CAPACITY_16;
    cdb[13] = 32; // Allocation length
    cdb
}

pub fn cdb_request_sense() -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_REQUEST_SENSE;
    cdb[4] = 18;
    cdb
}

pub fn parse_read_capacity_16(buf: &[u8]) -> Result<UfsCapacityInfo, UfsError> {
    if buf.len() < 12 {
        return Err(UfsError::InvalidResponse);
    }
    let last_lba = u64::from_be_bytes(buf[0..8].try_into().map_err(|_| UfsError::InvalidResponse)?);
    let blk_sz = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
    if blk_sz == 0 {
        return Err(UfsError::InvalidResponse);
    }
    let count = last_lba.saturating_add(1);
    Ok(UfsCapacityInfo {
        block_count: count,
        block_size: blk_sz,
        total_bytes: count.saturating_mul(blk_sz as u64),
    })
}

pub fn parse_upiu_sense(resp_full: &[u8]) -> Option<ScsiSenseInfo> {
    if resp_full.len() < 48 {
        return None;
    }
    let sense_len = u16::from_be_bytes([resp_full[32], resp_full[33]]) as usize;
    if sense_len < 14 || 34 + sense_len > resp_full.len() {
        return None;
    }
    let s = &resp_full[34..34 + sense_len];
    let code = s[0] & 0x7F;
    if code == 0x72 || code == 0x73 {
        Some(ScsiSenseInfo {
            response_code: code,
            sense_key: s[1] & 0x0F,
            asc: s[2],
            ascq: s[3],
        })
    } else {
        Some(ScsiSenseInfo {
            response_code: code,
            sense_key: s[2] & 0x0F,
            asc: s[12],
            ascq: s[13],
        })
    }
}

pub fn parse_device_descriptor(desc: &[u8]) -> Result<UfsDeviceDescriptor, UfsError> {
    if desc.len() < 0x1A || desc[1] != UFS_DESC_IDN_DEVICE {
        return Err(UfsError::InvalidResponse);
    }
    let ext = if desc.len() >= 0x53 {
        u32::from_be_bytes([desc[0x4F], desc[0x50], desc[0x51], desc[0x52]])
    } else {
        0
    };
    Ok(UfsDeviceDescriptor {
        b_length: desc[0],
        b_number_lu: desc[0x06],
        b_number_wlu: desc[0x07],
        b_device_sub_class: desc[0x05],
        w_spec_version: u16::from_be_bytes([desc[0x10], desc[0x11]]),
        w_manufacturer_id: u16::from_be_bytes([desc[0x18], desc[0x19]]),
        i_manufacturer_name: desc[0x14],
        i_product_name: desc[0x15],
        d_ext_ufs_features_support: ext,
    })
}

pub fn parse_geometry_descriptor(desc: &[u8]) -> Result<UfsGeometryDescriptor, UfsError> {
    if desc.len() < 0x10 || desc[1] != UFS_DESC_IDN_GEOMETRY {
        return Err(UfsError::InvalidResponse);
    }
    let raw_cap = u64::from_be_bytes([
        desc[0x04], desc[0x05], desc[0x06], desc[0x07], desc[0x08], desc[0x09], desc[0x0A], desc[0x0B],
    ]);
    let seg_sz = if desc.len() >= 0x11 {
        u32::from_be_bytes([desc[0x0D], desc[0x0E], desc[0x0F], desc[0x10]])
    } else {
        0
    };
    let alloc_unit = if desc.len() > 0x11 { desc[0x11] } else { 0 };
    Ok(UfsGeometryDescriptor {
        b_length: desc[0],
        q_raw_device_capacity_512b: raw_cap,
        b_max_number_lu: desc[0x0C],
        d_segment_size: seg_sz,
        b_allocation_unit_size: alloc_unit,
    })
}

pub fn parse_unit_descriptor(lun: u8, desc: &[u8]) -> Result<UfsUnitDescriptor, UfsError> {
    if desc.len() < 0x13 || desc[1] != UFS_DESC_IDN_UNIT {
        return Err(UfsError::InvalidResponse);
    }
    let blk_cnt = u64::from_be_bytes([
        desc[0x0B], desc[0x0C], desc[0x0D], desc[0x0E], desc[0x0F], desc[0x10], desc[0x11], desc[0x12],
    ]);
    let prov = if desc.len() > 0x14 { desc[0x14] } else { 0 };
    Ok(UfsUnitDescriptor {
        lun,
        b_lu_enable: desc[0x03],
        b_boot_lun_id: desc[0x04],
        b_lu_write_protect: desc[0x05],
        b_logical_block_size: desc[0x0A],
        q_logical_block_count: blk_cnt,
        b_provisioning_type: prov,
    })
}

pub fn parse_health_descriptor(desc: &[u8]) -> Result<UfsHealthDescriptor, UfsError> {
    if desc.len() < 0x06 || desc[1] != UFS_DESC_IDN_HEALTH {
        return Err(UfsError::InvalidResponse);
    }
    Ok(UfsHealthDescriptor {
        b_length: desc[0],
        b_pre_eol_info: desc[0x02],
        b_device_life_time_est_a: desc[0x03],
        b_device_life_time_est_b: desc[0x04],
    })
}

pub fn cdb_read_capacity_10() -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_READ_CAPACITY_10;
    cdb
}

pub fn cdb_read_10(lba: u32, block_count: u16) -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_READ_10;
    cdb[2..6].copy_from_slice(&lba.to_be_bytes());
    cdb[7..9].copy_from_slice(&block_count.to_be_bytes());
    cdb
}

pub fn cdb_write_10(lba: u32, block_count: u16) -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_WRITE_10;
    cdb[2..6].copy_from_slice(&lba.to_be_bytes());
    cdb[7..9].copy_from_slice(&block_count.to_be_bytes());
    cdb
}

pub fn cdb_synchronize_cache_10(lba: u32, block_count: u16) -> [u8; 16] {
    let mut cdb = [0u8; 16];
    cdb[0] = SCSI_OP_SYNCHRONIZE_CACHE_10;
    cdb[2..6].copy_from_slice(&lba.to_be_bytes());
    cdb[7..9].copy_from_slice(&block_count.to_be_bytes());
    cdb
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsCapacityInfo {
    pub block_count: u64,
    pub block_size: u32,
    pub total_bytes: u64,
}

pub fn parse_read_capacity_10(buf: &[u8]) -> Result<UfsCapacityInfo, UfsError> {
    if buf.len() < 8 {
        return Err(UfsError::InvalidResponse);
    }
    let last_lba = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as u64;
    let blk_sz = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
    if blk_sz == 0 {
        return Err(UfsError::InvalidResponse);
    }
    let count = last_lba.saturating_add(1);
    Ok(UfsCapacityInfo {
        block_count: count,
        block_size: blk_sz,
        total_bytes: count.saturating_mul(blk_sz as u64),
    })
}

/// SCSI Inquiry Identification Summary (SPC-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScsiInquiryInfo {
    pub peripheral_device_type: u8,
    pub vendor: [u8; 8],
    pub product: [u8; 16],
    pub revision: [u8; 4],
}

pub fn parse_scsi_inquiry(buf: &[u8]) -> Result<ScsiInquiryInfo, UfsError> {
    if buf.len() < 36 {
        return Err(UfsError::InvalidResponse);
    }
    let mut vendor = [0u8; 8];
    let mut product = [0u8; 16];
    let mut revision = [0u8; 4];
    vendor.copy_from_slice(&buf[8..16]);
    product.copy_from_slice(&buf[16..32]);
    revision.copy_from_slice(&buf[32..36]);
    Ok(ScsiInquiryInfo {
        peripheral_device_type: buf[0] & 0x1F,
        vendor,
        product,
        revision,
    })
}

const UFSHCI_MMIO_APERTURE_BYTES: usize = 0x3000;

/// Abstract UFSHCI Register & DMA Coherency Bus Trait.
/// All MMIO/DMA methods require an internal `MmioBusCap` token so external callers cannot
/// invoke raw `write32()` or `dma_write_bytes()` directly on `PhysDirectUfsBus`.
pub trait UfsMmioBus {
    fn read32(&self, offset: usize, _cap: &MmioBusCap) -> u32;
    fn write32(&mut self, offset: usize, val: u32, _cap: &MmioBusCap);
    fn fence(&self, _cap: &MmioBusCap);
    fn dma_sync_to_device(&self, phys: u64, len: usize, _cap: &MmioBusCap);
    fn dma_sync_from_device(&self, phys: u64, len: usize, _cap: &MmioBusCap);
    fn dma_write_bytes(&mut self, phys: u64, data: &[u8], _cap: &MmioBusCap);
    fn dma_read_bytes(&self, phys: u64, out: &mut [u8], _cap: &MmioBusCap);
}

/// Direct `PHYS_DIRECT_MAP` ARM64 MMIO + non-coherent DMA bus (`dc civac` + `dsb sy`).
/// Construction and fields are private/capability-gated to prevent raw MMIO or DMA bypasses.
pub struct PhysDirectUfsBus {
    _sealed: (),
    mmio_phys: usize,
    direct_map_base: usize,
    dma_base: u64,
    dma_len: usize,
}

impl PhysDirectUfsBus {
    /// Constructs a `PhysDirectUfsBus` ONLY from an unforgeable `UfsOwnershipCapability`,
    /// binding both the MMIO aperture and bounded physical DMA window directly from proven facts.
    pub fn new_with_capability(
        cap: &UfsOwnershipCapability,
        direct_map_base: usize,
    ) -> Result<Self, UfsError> {
        if direct_map_base == 0 || !platform_provenance_ready(&cap.provenance) {
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::PlatformNotReady));
        }
        if !iommu_allows_direct_dma(cap.provenance.iommu) {
            return Err(UfsError::OwnershipDenied(
                UfsOwnershipVerdict::IommuTranslationUnresolved,
            ));
        }
        let utrl = cap.bound_dma_phys.wrapping_add(UFS_DMA_OFF_UTRL as u64);
        let utmrl = cap.bound_dma_phys.wrapping_add(UFS_DMA_OFF_UTMRL as u64);
        if cap.bound_mmio_phys == 0
            || cap.bound_dma_len < UFS_DMA_ARENA_SPAN
            || !dma_provenance_valid(cap.provenance.dma, utrl, utmrl, true)
        {
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven));
        }
        Ok(Self {
            _sealed: (),
            mmio_phys: cap.bound_mmio_phys,
            direct_map_base,
            dma_base: cap.bound_dma_phys,
            dma_len: cap.bound_dma_len,
        })
    }

    #[inline]
    pub const fn mmio_phys(&self) -> usize {
        self.mmio_phys
    }

    #[inline]
    pub const fn dma_base(&self) -> u64 {
        self.dma_base
    }

    #[inline]
    pub const fn dma_len(&self) -> usize {
        self.dma_len
    }

    #[inline]
    fn assert_mmio_offset(&self, offset: usize) {
        assert!(
            (offset & 3) == 0 && offset <= UFSHCI_MMIO_APERTURE_BYTES - 4,
            "PhysDirectUfsBus out-of-bounds MMIO offset"
        );
    }

    #[inline]
    fn assert_dma_bounds(&self, phys: u64, len: usize) {
        let end = phys.checked_add(len as u64).expect("DMA physical range overflow");
        let bound_end = self
            .dma_base
            .checked_add(self.dma_len as u64)
            .expect("DMA bound overflow");
        assert!(
            phys >= self.dma_base && end <= bound_end,
            "PhysDirectUfsBus DMA access outside proven arena"
        );
    }

    #[cfg(target_arch = "aarch64")]
    fn cache_clean_invalidate(virt_start: usize, len: usize) {
        let mut addr = virt_start & !63usize;
        let end = virt_start.saturating_add(len);
        // SAFETY: Caller supplies kernel direct-mapped RAM within an owned DMA frame.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            while addr < end {
                core::arch::asm!("dc civac, {}", in(reg) addr, options(nostack, preserves_flags));
                addr += 64;
            }
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    fn cache_clean_invalidate(_virt_start: usize, _len: usize) {
        compiler_fence(Ordering::SeqCst);
    }
}

impl UfsMmioBus for PhysDirectUfsBus {
    #[inline]
    fn read32(&self, offset: usize, _cap: &MmioBusCap) -> u32 {
        self.assert_mmio_offset(offset);
        let virt = self.direct_map_base + self.mmio_phys + offset;
        // SAFETY: Mapped `DEVICE_MMIO` UFSHCI aperture verified before bus construction.
        unsafe { read_volatile(virt as *const u32) }
    }

    #[inline]
    fn write32(&mut self, offset: usize, val: u32, _cap: &MmioBusCap) {
        self.assert_mmio_offset(offset);
        let virt = self.direct_map_base + self.mmio_phys + offset;
        // SAFETY: Same mapped `DEVICE_MMIO` UFSHCI aperture as `read32`.
        unsafe { write_volatile(virt as *mut u32, val) }
    }

    #[inline]
    fn fence(&self, _cap: &MmioBusCap) {
        compiler_fence(Ordering::SeqCst);
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }

    #[inline]
    fn dma_sync_to_device(&self, phys: u64, len: usize, _cap: &MmioBusCap) {
        self.assert_dma_bounds(phys, len);
        Self::cache_clean_invalidate(self.direct_map_base + (phys as usize), len);
    }

    #[inline]
    fn dma_sync_from_device(&self, phys: u64, len: usize, _cap: &MmioBusCap) {
        self.assert_dma_bounds(phys, len);
        Self::cache_clean_invalidate(self.direct_map_base + (phys as usize), len);
    }

    #[inline]
    fn dma_write_bytes(&mut self, phys: u64, data: &[u8], _cap: &MmioBusCap) {
        self.assert_dma_bounds(phys, data.len());
        let virt = self.direct_map_base + (phys as usize);
        // SAFETY: `phys..phys+data.len()` lies inside the capability-bounded DMA arena.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), virt as *mut u8, data.len());
        }
    }

    #[inline]
    fn dma_read_bytes(&self, phys: u64, out: &mut [u8], _cap: &MmioBusCap) {
        self.assert_dma_bounds(phys, out.len());
        let virt = self.direct_map_base + (phys as usize);
        // SAFETY: `phys..phys+out.len()` lies inside the capability-bounded DMA arena.
        unsafe {
            core::ptr::copy_nonoverlapping(virt as *const u8, out.as_mut_ptr(), out.len());
        }
    }
}

/// Core JEDEC UFSHCI Controller Engine with Immutable `INV-UFS-JRN-003` Write Protection
/// and Sealed Capability-Gated Controller/Queue Ownership Enforcement.
pub struct UfshciController<B: UfsMmioBus> {
    bus: B,
    dma_phys: u64,
    write_protected: bool,
    blocked_writes: u32,
    successful_writes: u32,
    rw_partition_bounds: Option<(u8, u64, u64)>,
    cap: u32,
    ver: u32,
    next_tag: u8,
    ownership_capability: Option<UfsOwnershipCapability>,
    last_verdict: UfsOwnershipVerdict,
    indos_enabled_hce: bool,
    indos_queues_configured: bool,
    last_sense: Option<ScsiSenseInfo>,
}

impl<B: UfsMmioBus> UfshciController<B> {
    pub const fn new_write_protected(bus: B, dma_phys: u64) -> Self {
        Self {
            bus,
            dma_phys,
            write_protected: true,
            blocked_writes: 0,
            successful_writes: 0,
            rw_partition_bounds: None,
            cap: 0,
            ver: 0,
            next_tag: 1,
            ownership_capability: None,
            last_verdict: UfsOwnershipVerdict::Unverified,
            indos_enabled_hce: false,
            indos_queues_configured: false,
            last_sense: None,
        }
    }

    #[inline]
    pub const fn last_sense(&self) -> Option<ScsiSenseInfo> {
        self.last_sense
    }

    #[inline]
    pub const fn successful_writes(&self) -> u32 {
        self.successful_writes
    }

    #[inline]
    pub const fn rw_partition_bounds(&self) -> Option<(u8, u64, u64)> {
        self.rw_partition_bounds
    }

    #[inline]
    const fn bus_cap() -> MmioBusCap {
        MmioBusCap { _private: () }
    }

    #[inline]
    pub const fn ownership_verdict(&self) -> UfsOwnershipVerdict {
        self.last_verdict
    }

    #[inline]
    pub const fn is_write_protected(&self) -> bool {
        self.write_protected
    }

    #[inline]
    pub const fn blocked_writes(&self) -> u32 {
        self.blocked_writes
    }

    #[inline]
    pub const fn cap(&self) -> u32 {
        self.cap
    }

    #[inline]
    pub const fn ver(&self) -> u32 {
        self.ver
    }

    fn alloc_tag(&mut self) -> u8 {
        let t = self.next_tag;
        self.next_tag = self.next_tag.wrapping_add(1).max(1);
        t
    }

    #[inline]
    pub const fn utrl_phys(&self) -> u64 {
        self.dma_phys.wrapping_add(UFS_DMA_OFF_UTRL as u64)
    }

    #[inline]
    pub const fn utmrl_phys(&self) -> u64 {
        self.dma_phys.wrapping_add(UFS_DMA_OFF_UTMRL as u64)
    }

    #[inline]
    pub const fn ucd_phys(&self) -> u64 {
        self.dma_phys.wrapping_add(UFS_DMA_OFF_UCD as u64)
    }

    #[inline]
    pub const fn bounce_phys(&self) -> u64 {
        self.dma_phys.wrapping_add(UFS_DMA_OFF_BOUNCE as u64)
    }

    #[inline]
    const fn dma_arena_valid(&self) -> bool {
        if self.dma_phys == 0 || self.dma_phys.checked_add(UFS_DMA_ARENA_SPAN as u64).is_none() {
            return false;
        }
        (self.utrl_phys() & 0x3FF) == 0
            && (self.utmrl_phys() & 0x3FF) == 0
            && (self.ucd_phys() & 0x7F) == 0
            && (self.bounce_phys() & 0xFFF) == 0
    }

    /// Captures a pure ownership observation without issuing MMIO reads unless concrete provenance passes.
    fn capture_live_observation(&self, prov: UfsPlatformProvenance) -> UfsOwnershipObservation {
        let bus_cap = Self::bus_cap();
        let can_touch_mmio =
            prov.observation_complete && prov.observation_fresh && platform_provenance_ready(&prov);

        let (cap, ver, hce, hcs, utrlba, utrlbau, utrlrsr, utrldbr, utmrlba, utmrlbau, utmrlrsr, utmrldbr) =
            if can_touch_mmio {
                (
                    self.bus.read32(REG_CAP, &bus_cap),
                    self.bus.read32(REG_VER, &bus_cap),
                    self.bus.read32(REG_HCE, &bus_cap),
                    self.bus.read32(REG_HCS, &bus_cap),
                    self.bus.read32(REG_UTRLBA, &bus_cap),
                    self.bus.read32(REG_UTRLBAU, &bus_cap),
                    self.bus.read32(REG_UTRLRSR, &bus_cap),
                    self.bus.read32(REG_UTRLDBR, &bus_cap),
                    self.bus.read32(REG_UTMRLBA, &bus_cap),
                    self.bus.read32(REG_UTMRLBAU, &bus_cap),
                    self.bus.read32(REG_UTMRLRSR, &bus_cap),
                    self.bus.read32(REG_UTMRLDBR, &bus_cap),
                )
            } else {
                (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
            };

        UfsOwnershipObservation {
            provenance: prov,
            expected_utrl_base: self.utrl_phys(),
            expected_utmrl_base: self.utmrl_phys(),
            indos_claimed_hce: self.indos_enabled_hce,
            indos_claimed_queues: self.indos_queues_configured,
            cap,
            ver,
            hce,
            hcs,
            utrlba,
            utrlbau,
            utrlrsr,
            utrldbr,
            utmrlba,
            utmrlbau,
            utmrlrsr,
            utmrldbr,
        }
    }

    /// Consumes an opaque `UfsOwnershipCapability` and verifies live registers before granting setup access.
    /// Never modifies controller or queue registers.
    pub fn authorize_ownership(
        &mut self,
        cap: UfsOwnershipCapability,
    ) -> Result<UfsOwnershipVerdict, UfsError> {
        if cap.bound_dma_phys != self.dma_phys || !self.dma_arena_valid() {
            self.ownership_capability = None;
            self.last_verdict = UfsOwnershipVerdict::DmaNotProven;
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven));
        }
        let obs = self.capture_live_observation(cap.provenance);
        let verdict = evaluate_ufs_ownership(&obs);
        self.last_verdict = verdict;
        if verdict.is_owned() {
            self.cap = obs.cap;
            self.ver = obs.ver;
            self.ownership_capability = Some(cap);
            Ok(verdict)
        } else {
            self.ownership_capability = None;
            Err(UfsError::OwnershipDenied(verdict))
        }
    }

    /// Re-verifies opaque capability and live register invariants before every MMIO or DMA mutation.
    fn reverify_live_ownership(&mut self) -> Result<UfsOwnershipVerdict, UfsError> {
        let Some(ref cap) = self.ownership_capability else {
            self.last_verdict = UfsOwnershipVerdict::Unverified;
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified));
        };
        if cap.bound_dma_phys != self.dma_phys || !self.dma_arena_valid() {
            self.ownership_capability = None;
            self.last_verdict = UfsOwnershipVerdict::DmaNotProven;
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven));
        }
        let prov = cap.provenance;
        let obs = self.capture_live_observation(prov);
        let verdict = evaluate_ufs_ownership(&obs);
        self.last_verdict = verdict;
        if !verdict.is_owned() {
            self.ownership_capability = None;
            return Err(UfsError::OwnershipDenied(verdict));
        }
        self.cap = obs.cap;
        self.ver = obs.ver;
        Ok(verdict)
    }

    /// Enables Host Controller Enable (`HCE=1`) only after proving exclusive IndOS ownership.
    pub fn enable_controller(&mut self) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_enable_controller() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();

        let hce = self.bus.read32(REG_HCE, &bus_cap);
        if (hce & HCE_ENABLE) == 0 {
            self.bus.write32(REG_HCE, HCE_ENABLE, &bus_cap);
            self.bus.fence(&bus_cap);
            let mut waited = 0usize;
            while (self.bus.read32(REG_HCE, &bus_cap) & HCE_ENABLE) == 0 {
                waited += 1;
                if waited >= UFS_POLL_LIMIT {
                    return Err(UfsError::Timeout);
                }
            }
        }
        // Clear pending stale interrupt flags non-destructively (W1C) on owned controller.
        let stale_is = self.bus.read32(REG_IS, &bus_cap);
        if stale_is != 0 {
            self.bus.write32(REG_IS, stale_is, &bus_cap);
            self.bus.fence(&bus_cap);
        }
        self.indos_enabled_hce = true;
        self.cap = self.bus.read32(REG_CAP, &bus_cap);
        self.ver = self.bus.read32(REG_VER, &bus_cap);
        let _ = self.reverify_live_ownership();
        Ok(())
    }

    #[inline]
    pub const fn supports_utrlcnr(&self) -> bool {
        ufshci_supports_utrlcnr(self.ver)
    }

    /// Reads `UTRLCNR` (`0x64`) only on owned UFSHCI >= 3.0 controllers; returns `None` on 2.1 or unverified.
    pub fn read_utrlcnr_if_supported(&self) -> Option<u32> {
        if self.ownership_capability.is_some() && self.supports_utrlcnr() {
            let bus_cap = Self::bus_cap();
            Some(self.bus.read32(REG_UTRLCNR, &bus_cap))
        } else {
            None
        }
    }

    /// Acknowledges completed transfer slots cleanly per controller specification version.
    /// Never writes Reserved offset `0x64` on UFSHCI 2.1 (`VER < 0x0000_0300`), and refuses
    /// execution unless IndOS actively owns configured queues.
    pub fn clear_utrl_completion(&mut self, slot_mask: u32) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_submit_transfers() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();
        self.bus.write32(REG_IS, IS_UTRCS, &bus_cap);
        if self.supports_utrlcnr() && slot_mask != 0 {
            self.bus.write32(REG_UTRLCNR, slot_mask, &bus_cap);
        }
        self.bus.fence(&bus_cap);
        Ok(())
    }

    /// Programs 1 KiB-aligned UTRL and UTMRL descriptor bases and enables Run-Stop bits ONLY
    /// when IndOS holds exclusive pre-queue ownership and hardware lists are clean and ready.
    pub fn configure_lists(&mut self) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if verdict == UfsOwnershipVerdict::OwnedCleanForSetup {
            return Err(UfsError::ControllerDisabled);
        }
        if !verdict.can_configure_lists() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        if !self.dma_arena_valid() {
            return Err(UfsError::InvalidAlignment);
        }
        let bus_cap = Self::bus_cap();

        let utrl = self.utrl_phys();
        let utmrl = self.utmrl_phys();

        // Zero all 32 UTRD slots (1024 B) and all 8 UTMRD slots (640 B) before
        // programming hardware bases, ensuring no stale data persists in any slot.
        // Previously only slot 0 of each ring was zeroed — this left slots 1–31 (UTRL)
        // and 1–7 (UTMRL) containing stale allocation data, and the UTMRL cache-sync
        // was using the wrong length (1024 instead of 640).
        const UTRL_RING_BYTES: usize = 32 * core::mem::size_of::<UtrdDescriptor>(); // 1024 B
        const UTMRL_RING_BYTES: usize = 8 * core::mem::size_of::<UtmrdDescriptor>(); // 640 B
        let zero_utrl = [0u8; UTRL_RING_BYTES];
        let zero_utmrl = [0u8; UTMRL_RING_BYTES];
        self.bus.dma_write_bytes(utrl, &zero_utrl, &bus_cap);
        self.bus.dma_write_bytes(utmrl, &zero_utmrl, &bus_cap);
        self.bus.dma_sync_to_device(utrl, UTRL_RING_BYTES, &bus_cap);
        self.bus.dma_sync_to_device(utmrl, UTMRL_RING_BYTES, &bus_cap);

        self.bus.write32(REG_UTRLBA, (utrl & 0xFFFF_FFFF) as u32, &bus_cap);
        self.bus.write32(REG_UTRLBAU, (utrl >> 32) as u32, &bus_cap);
        self.bus.write32(REG_UTMRLBA, (utmrl & 0xFFFF_FFFF) as u32, &bus_cap);
        self.bus.write32(REG_UTMRLBAU, (utmrl >> 32) as u32, &bus_cap);
        self.bus.fence(&bus_cap);

        self.bus.write32(REG_UTRLRSR, UTRLRSR_EN, &bus_cap);
        self.bus.write32(REG_UTMRLRSR, UTMRLRSR_EN, &bus_cap);
        self.bus.fence(&bus_cap);
        self.indos_queues_configured = true;
        let _ = self.reverify_live_ownership();
        Ok(())
    }

    fn send_uic_command_inner(
        &mut self,
        cmd_opcode: u32,
        arg1: u32,
        arg2: u32,
        arg3: u32,
    ) -> Result<u32, UfsError> {
        let bus_cap = Self::bus_cap();
        self.bus.write32(REG_IS, IS_UCCS | IS_UE, &bus_cap);
        self.bus.write32(REG_UICCMDARG1, arg1, &bus_cap);
        self.bus.write32(REG_UICCMDARG2, arg2, &bus_cap);
        self.bus.write32(REG_UICCMDARG3, arg3, &bus_cap);
        self.bus.fence(&bus_cap);
        self.bus.write32(REG_UICCMD, cmd_opcode, &bus_cap);
        self.bus.fence(&bus_cap);

        let mut waited = 0usize;
        loop {
            let is = self.bus.read32(REG_IS, &bus_cap);
            if (is & IS_UCCS) != 0 {
                self.bus.write32(REG_IS, IS_UCCS, &bus_cap);
                let result_code = self.bus.read32(REG_UICCMDARG2, &bus_cap) & 0xFF;
                if result_code != 0 {
                    return Err(UfsError::UicError(result_code));
                }
                return Ok(self.bus.read32(REG_UICCMDARG3, &bus_cap));
            }
            if (is & IS_FATAL_ERR_MASK) != 0 {
                return Err(UfsError::FatalControllerError(is));
            }
            waited += 1;
            if waited >= UFS_POLL_LIMIT {
                return Err(UfsError::Timeout);
            }
        }
    }

    /// Executes a synchronous UIC DME command (`DME_GET`, `DME_LINKSTARTUP`, etc.)
    /// only after proving active IndOS controller ownership.
    pub fn send_uic_command(
        &mut self,
        cmd_opcode: u32,
        arg1: u32,
        arg2: u32,
        arg3: u32,
    ) -> Result<u32, UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if verdict == UfsOwnershipVerdict::OwnedCleanForSetup {
            return Err(UfsError::ControllerDisabled);
        }
        if !verdict.can_send_uic() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();
        let hcs = self.bus.read32(REG_HCS, &bus_cap);
        if (hcs & HCS_UCRDY) == 0 {
            return Err(UfsError::ControllerDisabled);
        }
        self.send_uic_command_inner(cmd_opcode, arg1, arg2, arg3)
    }

    pub fn dme_get(&mut self, attr_id: u16, gen_sel_idx: u16) -> Result<u32, UfsError> {
        let arg1 = ((attr_id as u32) << 16) | (gen_sel_idx as u32);
        self.send_uic_command(UIC_CMD_DME_GET, arg1, 0, 0)
    }

    pub fn dme_link_status(&mut self) -> (u32, u32, u32, u32, u32) {
        (
            self.dme_get(MIB_PA_ACTIVETXDATALANES, 0).unwrap_or(0),
            self.dme_get(MIB_PA_ACTIVERXDATALANES, 0).unwrap_or(0),
            self.dme_get(MIB_PA_TXGEAR, 0).unwrap_or(0),
            self.dme_get(MIB_PA_RXGEAR, 0).unwrap_or(0),
            self.dme_get(MIB_PA_PWRMODE, 0).unwrap_or(0),
        )
    }

    pub fn hibernate_exit(&mut self) -> Result<(), UfsError> {
        self.send_uic_command(UIC_CMD_DME_HIBERNATE_EXIT, 0, 0, 0)?;
        Ok(())
    }

    pub fn link_startup(&mut self) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if verdict == UfsOwnershipVerdict::OwnedCleanForSetup {
            return Err(UfsError::ControllerDisabled);
        }
        if !verdict.can_send_uic() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();
        let hcs = self.bus.read32(REG_HCS, &bus_cap);
        if (hcs & HCS_UCRDY) == 0 {
            return Err(UfsError::ControllerDisabled);
        }
        self.send_uic_command_inner(UIC_CMD_DME_LINKSTARTUP, 0, 0, 0)
            .map_err(|_| UfsError::LinkStartupFailed)?;
        let hcs = self.bus.read32(REG_HCS, &bus_cap);
        if (hcs & HCS_DP) == 0 {
            return Err(UfsError::LinkStartupFailed);
        }
        Ok(())
    }

    fn submit_slot0_inner_full(
        &mut self,
        cmd_upiu: &[u8; 32],
        prdt_opt: Option<PrdtEntry>,
        data_dir: u32,
        xfer_len: usize,
        allow_write: bool,
    ) -> Result<[u8; 128], UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_submit_transfers() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();

        let txn = cmd_upiu[0] & 0x3F;
        match txn {
            UPIU_OP_NOP_OUT => {}
            UPIU_OP_QUERY_REQ => {
                if !is_query_op_read_only_safe(cmd_upiu[4], cmd_upiu[12]) {
                    self.blocked_writes = self.blocked_writes.saturating_add(1);
                    return Err(UfsError::WriteProtected);
                }
            }
            UPIU_OP_COMMAND => {
                let opcode = cmd_upiu[16];
                if !allow_write {
                    if !is_scsi_opcode_read_only_safe(opcode) || data_dir == UTRD_DD_SYS_TO_DEV {
                        self.blocked_writes = self.blocked_writes.saturating_add(1);
                        return Err(UfsError::WriteProtected);
                    }
                } else {
                    if self.write_protected {
                        self.blocked_writes = self.blocked_writes.saturating_add(1);
                        return Err(UfsError::WriteProtected);
                    }
                    let Some((bound_lun, bound_start, bound_blocks)) = self.rw_partition_bounds else {
                        self.blocked_writes = self.blocked_writes.saturating_add(1);
                        return Err(UfsError::WriteProtected);
                    };
                    if cmd_upiu[2] != bound_lun {
                        self.blocked_writes = self.blocked_writes.saturating_add(1);
                        return Err(UfsError::OutOfBounds);
                    }
                    if opcode == SCSI_OP_WRITE_10 {
                        let req_lba = u32::from_be_bytes([
                            cmd_upiu[18],
                            cmd_upiu[19],
                            cmd_upiu[20],
                            cmd_upiu[21],
                        ]) as u64;
                        let req_cnt = u16::from_be_bytes([cmd_upiu[23], cmd_upiu[24]]) as u64;
                        let bound_end = bound_start.saturating_add(bound_blocks);
                        let req_end = req_lba.checked_add(req_cnt).ok_or(UfsError::OutOfBounds)?;
                        if data_dir != UTRD_DD_SYS_TO_DEV
                            || req_cnt == 0
                            || req_lba < bound_start
                            || req_end > bound_end
                        {
                            self.blocked_writes = self.blocked_writes.saturating_add(1);
                            return Err(UfsError::OutOfBounds);
                        }
                    } else if opcode == SCSI_OP_SYNCHRONIZE_CACHE_10 {
                        if data_dir != UTRD_DD_NO_DATA {
                            return Err(UfsError::InvalidAlignment);
                        }
                    } else if !is_scsi_opcode_read_only_safe(opcode) {
                        self.blocked_writes = self.blocked_writes.saturating_add(1);
                        return Err(UfsError::UnsafeOpcodeBlocked);
                    }
                }
            }
            _ => {
                self.blocked_writes = self.blocked_writes.saturating_add(1);
                return Err(UfsError::UnsafeOpcodeBlocked);
            }
        }

        let mut ucd = UfsCommandDescriptor::zero();
        ucd.cmd_upiu.copy_from_slice(cmd_upiu);
        let prdt_entries = if let Some(entry) = prdt_opt {
            ucd.prdt[0] = entry;
            1u16
        } else {
            0u16
        };

        let ucd_bytes = unsafe_struct_as_bytes(&ucd);
        self.bus.dma_write_bytes(self.ucd_phys(), ucd_bytes, &bus_cap);
        self.bus.dma_sync_to_device(self.ucd_phys(), ucd_bytes.len(), &bus_cap);

        let utrd = UtrdDescriptor::new_read_command(
            self.ucd_phys(),
            data_dir,
            (UfsCommandDescriptor::RESP_OFF / 4) as u16,
            32, // 128 bytes = 32 dwords (header + Query data segment / SCSI sense data)
            (UfsCommandDescriptor::PRDT_OFF / 4) as u16,
            prdt_entries,
        );
        self.bus
            .dma_write_bytes(self.utrl_phys(), unsafe_struct_as_bytes(&utrd), &bus_cap);
        self.bus
            .dma_sync_to_device(self.utrl_phys(), core::mem::size_of::<UtrdDescriptor>(), &bus_cap);

        if xfer_len > 0 {
            self.bus.dma_sync_to_device(self.bounce_phys(), xfer_len, &bus_cap);
        }

        // Clear completion status and ring Slot 0 doorbell.
        // UFSHCI 2.1 completion uses IS.UTRCS (`REG_IS` bit 0) + `UTRLDBR` bit `0 == 0` + `UTRD.OCS`
        // (never reading or writing UFSHCI >= 3.0 `REG_UTRLCNR` at Reserved offset `0x64`).
        self.bus.write32(REG_IS, IS_UTRCS, &bus_cap);
        self.bus.fence(&bus_cap);
        self.bus.write32(REG_UTRLDBR, 1 << 0, &bus_cap);
        self.bus.fence(&bus_cap);

        let mut waited = 0usize;
        loop {
            let is = self.bus.read32(REG_IS, &bus_cap);
            let dbr = self.bus.read32(REG_UTRLDBR, &bus_cap);
            if ((is & IS_UTRCS) != 0) && ((dbr & 1) == 0) {
                self.bus.write32(REG_IS, IS_UTRCS, &bus_cap);
                break;
            }
            if (dbr & 1) == 0 {
                break;
            }
            if (is & IS_FATAL_ERR_MASK) != 0 {
                return Err(UfsError::FatalControllerError(is));
            }
            waited += 1;
            if waited >= UFS_POLL_LIMIT {
                return Err(UfsError::Timeout);
            }
        }

        self.bus
            .dma_sync_from_device(self.utrl_phys(), core::mem::size_of::<UtrdDescriptor>(), &bus_cap);
        let mut utrd_raw = [0u8; core::mem::size_of::<UtrdDescriptor>()];
        self.bus.dma_read_bytes(self.utrl_phys(), &mut utrd_raw, &bus_cap);
        let ocs = utrd_raw[8]; // dword2 byte 0
        if ocs != UTRD_OCS_SUCCESS {
            return Err(UfsError::CommandStatusError(ocs));
        }

        let resp_phys = self.ucd_phys() + UfsCommandDescriptor::RESP_OFF as u64;
        self.bus.dma_sync_from_device(resp_phys, 128, &bus_cap);
        let mut resp = [0u8; 128];
        self.bus.dma_read_bytes(resp_phys, &mut resp, &bus_cap);

        if (resp[0] & 0x3F) == UPIU_OP_RESPONSE && resp[7] != 0 {
            self.last_sense = parse_upiu_sense(&resp);
        }

        if data_dir == UTRD_DD_DEV_TO_SYS && xfer_len > 0 {
            self.bus.dma_sync_from_device(self.bounce_phys(), xfer_len, &bus_cap);
        }
        Ok(resp)
    }

    fn submit_slot0_inner(
        &mut self,
        cmd_upiu: &[u8; 32],
        prdt_opt: Option<PrdtEntry>,
        data_dir: u32,
        xfer_len: usize,
        allow_write: bool,
    ) -> Result<[u8; 32], UfsError> {
        let full = self.submit_slot0_inner_full(cmd_upiu, prdt_opt, data_dir, xfer_len, allow_write)?;
        let mut head = [0u8; 32];
        head.copy_from_slice(&full[..32]);
        Ok(head)
    }

    fn submit_slot0_transfer(
        &mut self,
        cmd_upiu: &[u8; 32],
        prdt_opt: Option<PrdtEntry>,
        data_dir: u32,
        read_len: usize,
    ) -> Result<[u8; 32], UfsError> {
        self.submit_slot0_inner(cmd_upiu, prdt_opt, data_dir, read_len, false)
    }

    /// Verifies live transport path with JEDEC `NOP OUT` -> `NOP IN`.
    pub fn probe_nop(&mut self) -> Result<(), UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_nop_out_upiu(tag);
        let resp = self.submit_slot0_transfer(&cmd, None, UTRD_DD_NO_DATA, 0)?;
        if (resp[0] & 0x3F) != UPIU_OP_NOP_IN || resp[3] != tag {
            return Err(UfsError::InvalidResponse);
        }
        Ok(())
    }

    pub fn query_read_descriptor(&mut self, desc_idn: u8, index: u8) -> Result<[u8; 32], UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_query_read_desc_upiu(tag, desc_idn, index, 32);
        let resp = self.submit_slot0_transfer(&cmd, None, UTRD_DD_NO_DATA, 0)?;
        if (resp[0] & 0x3F) != UPIU_OP_QUERY_RSP || resp[6] != 0 {
            return Err(UfsError::InvalidResponse);
        }
        Ok(resp)
    }

    pub fn query_read_descriptor_full(&mut self, desc_idn: u8, index: u8, read_len: u16) -> Result<([u8; 96], usize), UfsError> {
        let req_len = read_len.min(96).max(8);
        let tag = self.alloc_tag();
        let cmd = encode_query_read_desc_upiu(tag, desc_idn, index, req_len);
        let full = self.submit_slot0_inner_full(&cmd, None, UTRD_DD_NO_DATA, 0, false)?;
        if (full[0] & 0x3F) != UPIU_OP_QUERY_RSP || full[6] != 0 {
            return Err(UfsError::InvalidResponse);
        }
        let data_seg_len = (u16::from_be_bytes([full[10], full[11]]) as usize).min(96);
        let mut payload = [0u8; 96];
        if data_seg_len > 0 {
            payload[..data_seg_len].copy_from_slice(&full[32..32 + data_seg_len]);
        }
        Ok((payload, data_seg_len))
    }

    pub fn read_device_descriptor(&mut self) -> Result<UfsDeviceDescriptor, UfsError> {
        let (buf, n) = self.query_read_descriptor_full(UFS_DESC_IDN_DEVICE, 0, 0x59)?;
        parse_device_descriptor(&buf[..n])
    }

    pub fn read_geometry_descriptor(&mut self) -> Result<UfsGeometryDescriptor, UfsError> {
        let (buf, n) = self.query_read_descriptor_full(UFS_DESC_IDN_GEOMETRY, 0, 0x48)?;
        parse_geometry_descriptor(&buf[..n])
    }

    pub fn read_unit_descriptor(&mut self, lun: u8) -> Result<UfsUnitDescriptor, UfsError> {
        let (buf, n) = self.query_read_descriptor_full(UFS_DESC_IDN_UNIT, lun, 0x2D)?;
        parse_unit_descriptor(lun, &buf[..n])
    }

    pub fn read_health_descriptor(&mut self) -> Result<UfsHealthDescriptor, UfsError> {
        let (buf, n) = self.query_read_descriptor_full(UFS_DESC_IDN_HEALTH, 0, 0x25)?;
        parse_health_descriptor(&buf[..n])
    }

    /// Issues Task Management Request via `UTMRL` Slot 0 (e.g. `UFS_TM_ABORT_TASK`, `UFS_TM_LOGICAL_UNIT_RESET`).
    pub fn task_mgmt_request(&mut self, lun: u8, tm_func: u8, task_tag: u8) -> Result<u8, UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_submit_transfers() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let bus_cap = Self::bus_cap();
        let mut utmrd = UtmrdDescriptor::zero();
        // DW0: intr=1 (bit 24)
        utmrd.words[0] = 1 << 24;
        // DW2: OCS = INVALID (0x0F)
        utmrd.words[2] = UTRD_OCS_INVALID as u32;
        // Request UPIU (8 dwords starting at word 4): Task Mgmt Request (0x04)
        let tag = self.alloc_tag();
        let req_w0 = (UPIU_OP_TASK_MGMT_REQ as u32)
            | ((tm_func as u32) << 8)
            | ((lun as u32) << 16)
            | ((tag as u32) << 24);
        let req_w1 = (lun as u32) | ((task_tag as u32) << 8);
        utmrd.words[4] = req_w0;
        utmrd.words[5] = req_w1;

        self.bus
            .dma_write_bytes(self.utmrl_phys(), unsafe_struct_as_bytes(&utmrd), &bus_cap);
        self.bus
            .dma_sync_to_device(self.utmrl_phys(), core::mem::size_of::<UtmrdDescriptor>(), &bus_cap);

        self.bus.write32(REG_IS, IS_UTMRCS, &bus_cap);
        self.bus.fence(&bus_cap);
        self.bus.write32(REG_UTMRLDBR, 1 << 0, &bus_cap);
        self.bus.fence(&bus_cap);

        let mut waited = 0usize;
        while (self.bus.read32(REG_UTMRLDBR, &bus_cap) & 1) != 0 {
            let is = self.bus.read32(REG_IS, &bus_cap);
            if (is & IS_FATAL_ERR_MASK) != 0 {
                return Err(UfsError::FatalControllerError(is));
            }
            waited += 1;
            if waited >= UFS_POLL_LIMIT {
                return Err(UfsError::Timeout);
            }
        }
        self.bus.write32(REG_IS, IS_UTMRCS, &bus_cap);
        self.bus
            .dma_sync_from_device(self.utmrl_phys(), core::mem::size_of::<UtmrdDescriptor>(), &bus_cap);
        let mut raw = [0u8; core::mem::size_of::<UtmrdDescriptor>()];
        self.bus.dma_read_bytes(self.utmrl_phys(), &mut raw, &bus_cap);
        if raw[8] != UTRD_OCS_SUCCESS {
            return Err(UfsError::CommandStatusError(raw[8]));
        }
        Ok(raw[48 + 4]) // Response parameter / Task Mgmt service response
    }

    pub fn scsi_test_unit_ready(&mut self, lun: u8) -> Result<(), UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, false, 0, &cdb_test_unit_ready())?;
        let resp = self.submit_slot0_transfer(&cmd, None, UTRD_DD_NO_DATA, 0)?;
        let scsi_status = resp[7];
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || scsi_status != 0 {
            return Err(UfsError::ScsiCheckCondition(scsi_status));
        }
        Ok(())
    }

    pub fn scsi_inquiry(&mut self, lun: u8) -> Result<ScsiInquiryInfo, UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, true, 36, &cdb_inquiry(36))?;
        let prdt = PrdtEntry::new(self.bounce_phys(), 36);
        let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, 36)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        let mut raw = [0u8; 36];
        let bus_cap = Self::bus_cap();
        self.bus.dma_read_bytes(self.bounce_phys(), &mut raw, &bus_cap);
        parse_scsi_inquiry(&raw)
    }

    pub fn scsi_read_capacity_10(&mut self, lun: u8) -> Result<UfsCapacityInfo, UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, true, 8, &cdb_read_capacity_10())?;
        let prdt = PrdtEntry::new(self.bounce_phys(), 8);
        let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, 8)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        let mut raw = [0u8; 8];
        let bus_cap = Self::bus_cap();
        self.bus.dma_read_bytes(self.bounce_phys(), &mut raw, &bus_cap);
        parse_read_capacity_10(&raw)
    }

    pub fn scsi_read_capacity_16(&mut self, lun: u8) -> Result<UfsCapacityInfo, UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, true, 32, &cdb_read_capacity_16())?;
        let prdt = PrdtEntry::new(self.bounce_phys(), 32);
        let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, 32)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        let mut raw = [0u8; 32];
        let bus_cap = Self::bus_cap();
        self.bus.dma_read_bytes(self.bounce_phys(), &mut raw, &bus_cap);
        parse_read_capacity_16(&raw)
    }

    /// Reads capacity via `READ CAPACITY(10)` and upgrades to `READ CAPACITY(16)` when 32-bit saturated.
    pub fn read_capacity_best(&mut self, lun: u8) -> Result<UfsCapacityInfo, UfsError> {
        match self.scsi_read_capacity_10(lun) {
            Ok(cap10) if cap10.block_count <= (u32::MAX as u64) => Ok(cap10),
            Ok(cap10) => self.scsi_read_capacity_16(lun).or(Ok(cap10)),
            Err(_) => self.scsi_read_capacity_16(lun),
        }
    }

    pub fn read_block_4k(&mut self, lun: u8, lba: u32, buf: &mut [u8; UFS_BLOCK_SIZE]) -> Result<(), UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, true, UFS_BLOCK_SIZE as u32, &cdb_read_10(lba, 1))?;
        let prdt = PrdtEntry::new(self.bounce_phys(), UFS_BLOCK_SIZE as u32);
        let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, UFS_BLOCK_SIZE)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        let bus_cap = Self::bus_cap();
        self.bus.dma_read_bytes(self.bounce_phys(), buf, &bus_cap);
        Ok(())
    }

    /// Reads `count` contiguous 4 KiB blocks safely using bounded DMA multi-block chunks (`<= UFS_DMA_BOUNCE_BLOCKS`).
    pub fn read_blocks_4k(&mut self, lun: u8, start_lba: u32, count: usize, out: &mut [u8]) -> Result<(), UfsError> {
        let need_bytes = count.checked_mul(UFS_BLOCK_SIZE).ok_or(UfsError::OutOfBounds)?;
        if out.len() < need_bytes {
            return Err(UfsError::InvalidAlignment);
        }
        if count == 0 {
            return Ok(());
        }
        let mut done = 0usize;
        while done < count {
            let chunk = (count - done).min(UFS_DMA_BOUNCE_BLOCKS);
            let lba = start_lba.checked_add(done as u32).ok_or(UfsError::OutOfBounds)?;
            let xfer_bytes = chunk * UFS_BLOCK_SIZE;
            if chunk == 1 {
                let off = done * UFS_BLOCK_SIZE;
                let mut tmp = [0u8; UFS_BLOCK_SIZE];
                self.read_block_4k(lun, lba, &mut tmp)?;
                out[off..off + UFS_BLOCK_SIZE].copy_from_slice(&tmp);
            } else {
                let tag = self.alloc_tag();
                let cmd = encode_scsi_cmd_upiu(
                    lun,
                    tag,
                    true,
                    xfer_bytes as u32,
                    &cdb_read_10(lba, chunk as u16),
                )?;
                let prdt = PrdtEntry::new(self.bounce_phys(), xfer_bytes as u32);
                let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, xfer_bytes)?;
                if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
                    return Err(UfsError::ScsiCheckCondition(resp[7]));
                }
                let bus_cap = Self::bus_cap();
                let off = done * UFS_BLOCK_SIZE;
                self.bus.dma_read_bytes(self.bounce_phys(), &mut out[off..off + xfer_bytes], &bus_cap);
            }
            done += chunk;
        }
        Ok(())
    }

    /// Physical flash writes are strictly locked (`INV-UFS-JRN-003` / `Rule N-06`) unless
    /// an explicitly partition-scoped write window is armed via `arm_partition_write_scope`.
    pub fn write_block_guarded(&mut self, _lun: u8, _lba: u64, _buf: &[u8; UFS_BLOCK_SIZE]) -> Result<(), UfsError> {
        self.blocked_writes = self.blocked_writes.saturating_add(1);
        Err(UfsError::WriteProtected)
    }

    /// Arms partition-scoped `WRITE(10)` + `SYNCHRONIZE CACHE(10)` execution strictly bounded to
    /// `[start_lba .. start_lba + block_count)` on `lun` after proving active IndOS ownership.
    pub fn arm_partition_write_scope(
        &mut self,
        lun: u8,
        start_lba: u64,
        block_count: u64,
    ) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_submit_transfers() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        if block_count == 0 || start_lba.checked_add(block_count).is_none() {
            return Err(UfsError::OutOfBounds);
        }
        self.rw_partition_bounds = Some((lun, start_lba, block_count));
        self.write_protected = false;
        Ok(())
    }

    /// Writes one 4 KiB sector at absolute `lba` on `lun` using SCSI `WRITE(10)`, enforcing
    /// partition-scoped ownership bounds (`arm_partition_write_scope`).
    pub fn write_block_4k_scoped(
        &mut self,
        lun: u8,
        lba: u32,
        buf: &[u8; UFS_BLOCK_SIZE],
    ) -> Result<(), UfsError> {
        if self.write_protected {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::WriteProtected);
        }
        let Some((bound_lun, bound_start, bound_blocks)) = self.rw_partition_bounds else {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::WriteProtected);
        };
        let lba64 = lba as u64;
        if lun != bound_lun || lba64 < bound_start || lba64 >= bound_start.saturating_add(bound_blocks) {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::OutOfBounds);
        }
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu_checked(
            lun,
            tag,
            false,
            UFS_BLOCK_SIZE as u32,
            &cdb_write_10(lba, 1),
            true,
        )?;
        let bus_cap = Self::bus_cap();
        self.bus.dma_write_bytes(self.bounce_phys(), buf, &bus_cap);
        let prdt = PrdtEntry::new(self.bounce_phys(), UFS_BLOCK_SIZE as u32);
        let resp = self.submit_slot0_inner(&cmd, Some(prdt), UTRD_DD_SYS_TO_DEV, UFS_BLOCK_SIZE, true)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        self.successful_writes = self.successful_writes.saturating_add(1);
        Ok(())
    }

    /// Writes `count` contiguous 4 KiB blocks inside the armed partition scope (`<= UFS_DMA_BOUNCE_BLOCKS` per CDB).
    pub fn write_blocks_4k_scoped(
        &mut self,
        lun: u8,
        start_lba: u32,
        count: usize,
        data: &[u8],
    ) -> Result<(), UfsError> {
        let need_bytes = count.checked_mul(UFS_BLOCK_SIZE).ok_or(UfsError::OutOfBounds)?;
        if data.len() < need_bytes {
            return Err(UfsError::InvalidAlignment);
        }
        if count == 0 {
            return Ok(());
        }
        if self.write_protected {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::WriteProtected);
        }
        let Some((bound_lun, bound_start, bound_blocks)) = self.rw_partition_bounds else {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::WriteProtected);
        };
        let end_lba = (start_lba as u64).checked_add(count as u64).ok_or(UfsError::OutOfBounds)?;
        if lun != bound_lun || (start_lba as u64) < bound_start || end_lba > bound_start.saturating_add(bound_blocks) {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::OutOfBounds);
        }
        let mut done = 0usize;
        while done < count {
            let chunk = (count - done).min(UFS_DMA_BOUNCE_BLOCKS);
            let lba = start_lba.checked_add(done as u32).ok_or(UfsError::OutOfBounds)?;
            let xfer_bytes = chunk * UFS_BLOCK_SIZE;
            let off = done * UFS_BLOCK_SIZE;
            let tag = self.alloc_tag();
            let cmd = encode_scsi_cmd_upiu_checked(
                lun,
                tag,
                false,
                xfer_bytes as u32,
                &cdb_write_10(lba, chunk as u16),
                true,
            )?;
            let bus_cap = Self::bus_cap();
            self.bus
                .dma_write_bytes(self.bounce_phys(), &data[off..off + xfer_bytes], &bus_cap);
            let prdt = PrdtEntry::new(self.bounce_phys(), xfer_bytes as u32);
            let resp = self.submit_slot0_inner(&cmd, Some(prdt), UTRD_DD_SYS_TO_DEV, xfer_bytes, true)?;
            if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
                return Err(UfsError::ScsiCheckCondition(resp[7]));
            }
            self.successful_writes = self.successful_writes.saturating_add(1);
            done += chunk;
        }
        Ok(())
    }

    /// Issues SCSI `SYNCHRONIZE CACHE(10)` on the armed persistent partition to flush volatile UFS cache to NAND.
    pub fn synchronize_cache_10(&mut self, lun: u8, start_lba: u32, block_count: u16) -> Result<(), UfsError> {
        if self.write_protected {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err(UfsError::WriteProtected);
        }
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu_checked(
            lun,
            tag,
            false,
            0,
            &cdb_synchronize_cache_10(start_lba, block_count),
            true,
        )?;
        let resp = self.submit_slot0_inner(&cmd, None, UTRD_DD_NO_DATA, 0, true)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        Ok(())
    }
}

/// Quiesces active firmware UFSHCI queues cleanly (draining doorbells, clearing `UTRLRSR`/`UTMRLRSR`,
/// zeroing firmware queue bases, and preserving PHY/UniPro link `HCE=1`).
fn quiesce_active_queues_on_bus<B: UfsMmioBus>(bus: &mut B, bus_cap: &MmioBusCap) -> Result<(), UfsError> {
    let cap = bus.read32(REG_CAP, bus_cap);
    let ver = bus.read32(REG_VER, bus_cap);
    let hce = bus.read32(REG_HCE, bus_cap);
    let hcs = bus.read32(REG_HCS, bus_cap);
    if cap == u32::MAX || ver == u32::MAX || hce == u32::MAX || hcs == u32::MAX {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::ContradictoryRegisters));
    }
    if cap == 0 || ver == 0 {
        return Err(UfsError::NotInitialized);
    }
    if (hce & HCE_ENABLE) == 0 {
        return Err(UfsError::ControllerDisabled);
    }

    let mut waited = 0usize;
    while bus.read32(REG_UTRLDBR, bus_cap) != 0 {
        waited += 1;
        if waited >= UFS_POLL_LIMIT {
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TransferDoorbellBusy));
        }
    }
    waited = 0;
    while bus.read32(REG_UTMRLDBR, bus_cap) != 0 {
        waited += 1;
        if waited >= UFS_POLL_LIMIT {
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TaskMgmtDoorbellBusy));
        }
    }

    if (bus.read32(REG_UTRLRSR, bus_cap) & UTRLRSR_EN) != 0 {
        bus.write32(REG_UTRLRSR, 0, bus_cap);
        bus.fence(bus_cap);
        let mut stop_wait = 0usize;
        while (bus.read32(REG_UTRLRSR, bus_cap) & UTRLRSR_EN) != 0 {
            stop_wait += 1;
            if stop_wait >= UFS_POLL_LIMIT {
                return Err(UfsError::Timeout);
            }
        }
    }
    if (bus.read32(REG_UTMRLRSR, bus_cap) & UTMRLRSR_EN) != 0 {
        bus.write32(REG_UTMRLRSR, 0, bus_cap);
        bus.fence(bus_cap);
        let mut stop_wait = 0usize;
        while (bus.read32(REG_UTMRLRSR, bus_cap) & UTMRLRSR_EN) != 0 {
            stop_wait += 1;
            if stop_wait >= UFS_POLL_LIMIT {
                return Err(UfsError::Timeout);
            }
        }
    }

    if bus.read32(REG_UTRLDBR, bus_cap) != 0 {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TransferDoorbellBusy));
    }
    if bus.read32(REG_UTMRLDBR, bus_cap) != 0 {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TaskMgmtDoorbellBusy));
    }

    bus.write32(REG_IE, 0, bus_cap);
    bus.write32(REG_UTRLBA, 0, bus_cap);
    bus.write32(REG_UTRLBAU, 0, bus_cap);
    bus.write32(REG_UTMRLBA, 0, bus_cap);
    bus.write32(REG_UTMRLBAU, 0, bus_cap);
    bus.fence(bus_cap);

    let stale_is = bus.read32(REG_IS, bus_cap);
    if stale_is != 0 {
        bus.write32(REG_IS, stale_is, bus_cap);
        bus.fence(bus_cap);
    }

    let post_hcs = bus.read32(REG_HCS, bus_cap);
    let required = HCS_DP | HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
    if (post_hcs & required) != required {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::ControllerNotReady));
    }
    Ok(())
}

/// Acquires exclusive IndOS ownership over the SM7150 UFSHCI controller ONLY after verifying
/// concrete DTB/MMIO/GCC/IOMMU/DMA provenance, quiescing firmware queue state cleanly, and
/// programming IndOS's own zeroed 32-slot UTRL / 8-slot UTMRL rings.
pub fn acquire_quiesced_hanoip_controller(
    provenance: UfsPlatformProvenance,
    direct_map_base: usize,
    mmio_phys: usize,
    dma_phys: u64,
    dma_len: usize,
) -> Result<UfshciController<PhysDirectUfsBus>, UfsError> {
    if !provenance.observation_complete || !provenance.observation_fresh {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::IncompleteObservation));
    }
    if direct_map_base == 0 || mmio_phys == 0 || !platform_provenance_ready(&provenance) {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::PlatformNotReady));
    }
    if !iommu_allows_direct_dma(provenance.iommu) {
        return Err(UfsError::OwnershipDenied(
            UfsOwnershipVerdict::IommuTranslationUnresolved,
        ));
    }
    let utrl = dma_phys.wrapping_add(UFS_DMA_OFF_UTRL as u64);
    let utmrl = dma_phys.wrapping_add(UFS_DMA_OFF_UTMRL as u64);
    if dma_len < UFS_DMA_ARENA_SPAN || !dma_provenance_valid(provenance.dma, utrl, utmrl, true) {
        return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven));
    }

    let handed_off_prov = UfsPlatformProvenance {
        origin: OwnershipOriginHint::IndOsExclusiveHandoff(SealedExclusiveHandoff { _private: () }),
        ..provenance
    };
    let cap = UfsOwnershipCapability {
        _private: (),
        provenance: handed_off_prov,
        bound_dma_phys: dma_phys,
        bound_mmio_phys: mmio_phys,
        bound_dma_len: dma_len,
    };

    let mut bus = PhysDirectUfsBus::new_with_capability(&cap, direct_map_base)?;
    let bus_cap = MmioBusCap { _private: () };
    quiesce_active_queues_on_bus(&mut bus, &bus_cap)?;

    let mut ctrl = UfshciController::new_write_protected(bus, dma_phys);
    ctrl.indos_enabled_hce = true;
    ctrl.authorize_ownership(cap)?;
    ctrl.configure_lists()?;
    Ok(ctrl)
}

fn unsafe_struct_as_bytes<T: Sized>(val: &T) -> &[u8] {
    let ptr = (val as *const T) as *const u8;
    // SAFETY: Caller supplies stack-owned `#[repr(C)]` plain-old-data descriptor without padding invariants broken.
    unsafe { core::slice::from_raw_parts(ptr, core::mem::size_of::<T>()) }
}

// ============================================================================
// Read-Only EFI GPT Header & Partition Discovery (Zero-Heap)
// ============================================================================

pub const GPT_SIGNATURE: [u8; 8] = *b"EFI PART";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptHeader {
    pub revision: u32,
    pub header_size: u32,
    pub current_lba: u64,
    pub backup_lba: u64,
    pub first_usable_lba: u64,
    pub last_usable_lba: u64,
    pub disk_guid: [u8; 16],
    pub part_entry_lba: u64,
    pub num_part_entries: u32,
    pub part_entry_size: u32,
    pub part_array_crc32: u32,
}

#[inline]
pub fn ieee_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn parse_gpt_header(sector: &[u8; UFS_BLOCK_SIZE]) -> Result<GptHeader, UfsError> {
    if sector[0..8] != GPT_SIGNATURE {
        return Err(UfsError::InvalidResponse);
    }
    let header_size = u32::from_le_bytes([sector[12], sector[13], sector[14], sector[15]]);
    if header_size < 92 || header_size as usize > UFS_BLOCK_SIZE {
        return Err(UfsError::InvalidResponse);
    }
    let stored_crc = u32::from_le_bytes([sector[16], sector[17], sector[18], sector[19]]);
    let mut hdr_copy = [0u8; 512];
    if header_size as usize > hdr_copy.len() {
        return Err(UfsError::InvalidResponse);
    }
    hdr_copy[..header_size as usize].copy_from_slice(&sector[..header_size as usize]);
    hdr_copy[16..20].fill(0);
    if ieee_crc32(&hdr_copy[..header_size as usize]) != stored_crc {
        return Err(UfsError::InvalidResponse);
    }
    let mut disk_guid = [0u8; 16];
    disk_guid.copy_from_slice(&sector[56..72]);

    Ok(GptHeader {
        revision: u32::from_le_bytes([sector[8], sector[9], sector[10], sector[11]]),
        header_size,
        current_lba: u64::from_le_bytes(sector[24..32].try_into().unwrap_or([0; 8])),
        backup_lba: u64::from_le_bytes(sector[32..40].try_into().unwrap_or([0; 8])),
        first_usable_lba: u64::from_le_bytes(sector[40..48].try_into().unwrap_or([0; 8])),
        last_usable_lba: u64::from_le_bytes(sector[48..56].try_into().unwrap_or([0; 8])),
        disk_guid,
        part_entry_lba: u64::from_le_bytes(sector[72..80].try_into().unwrap_or([0; 8])),
        num_part_entries: u32::from_le_bytes([sector[80], sector[81], sector[82], sector[83]]),
        part_entry_size: u32::from_le_bytes([sector[84], sector[85], sector[86], sector[87]]),
        part_array_crc32: u32::from_le_bytes([sector[88], sector[89], sector[90], sector[91]]),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptPartitionSummary {
    pub type_guid: [u8; 16],
    pub first_lba: u64,
    pub last_lba: u64,
    pub attributes: u64,
    pub name_ascii: [u8; 36],
    pub name_len: usize,
}

impl GptPartitionSummary {
    pub fn matches_ascii(&self, target: &str) -> bool {
        self.name_len == target.len() && &self.name_ascii[..self.name_len] == target.as_bytes()
    }
}

pub fn parse_gpt_entry(entry: &[u8]) -> Option<GptPartitionSummary> {
    if entry.len() < 128 {
        return None;
    }
    if entry[0..16].iter().all(|&b| b == 0) {
        return None;
    }
    let mut type_guid = [0u8; 16];
    type_guid.copy_from_slice(&entry[0..16]);
    let first_lba = u64::from_le_bytes(entry[32..40].try_into().ok()?);
    let last_lba = u64::from_le_bytes(entry[40..48].try_into().ok()?);
    let attributes = u64::from_le_bytes(entry[48..56].try_into().ok()?);
    let mut name_ascii = [0u8; 36];
    let mut name_len = 0usize;
    for chunk in entry[56..128].chunks_exact(2) {
        let code = u16::from_le_bytes([chunk[0], chunk[1]]);
        if code == 0 {
            break;
        }
        if name_len < name_ascii.len() {
            name_ascii[name_len] = if code < 128 { code as u8 } else { b'?' };
            name_len += 1;
        }
    }
    Some(GptPartitionSummary {
        type_guid,
        first_lba,
        last_lba,
        attributes,
        name_ascii,
        name_len,
    })
}

/// Checks whether any two valid GPT partition intervals overlap `[first_lba..=last_lba]`.
pub fn gpt_partitions_have_overlap(parts: &[GptPartitionSummary]) -> bool {
    let mut i = 0;
    while i < parts.len() {
        let a = &parts[i];
        let mut j = i + 1;
        while j < parts.len() {
            let b = &parts[j];
            if a.first_lba <= b.last_lba && b.first_lba <= a.last_lba {
                return true;
            }
            j += 1;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    struct MockUfsBus {
        regs: [u32; 64],
        dma: [u8; 0x4000],
        dma_base: u64,
        mock_sector0: [u8; UFS_BLOCK_SIZE],
        mmio_reads: Cell<u32>,
        mmio_writes: u32,
        dma_writes: u32,
        doorbells_rung: u32,
        allow_partition_rw: bool,
        sync_cache_count: u32,
        tm_requests: u32,
        mock_blocks: [[u8; UFS_BLOCK_SIZE]; 8],
    }

    impl MockUfsBus {
        fn new(dma_base: u64) -> Self {
            let mut s = Self {
                regs: [0u32; 64],
                dma: [0u8; 0x4000],
                dma_base,
                mock_sector0: [0u8; UFS_BLOCK_SIZE],
                mmio_reads: Cell::new(0),
                mmio_writes: 0,
                dma_writes: 0,
                doorbells_rung: 0,
                allow_partition_rw: false,
                sync_cache_count: 0,
                tm_requests: 0,
                mock_blocks: [[0u8; UFS_BLOCK_SIZE]; 8],
            };
            s.regs[REG_CAP / 4] = 0x0100_071F; // 64-bit, 32 UTRD slots, 8 TM slots
            s.regs[REG_VER / 4] = 0x0000_0210; // UFSHCI 2.1
            s.regs[REG_HCE / 4] = 0;
            s.regs[REG_HCS / 4] = 0; // Spec-clean while HCE=0
            s.mock_sector0[0..8].copy_from_slice(b"INDS_GPT");
            s
        }

        fn read_count(&self) -> u32 {
            self.mmio_reads.get()
        }
    }

    fn test_provenance_for_arena(dma_base: u64) -> UfsPlatformProvenance {
        UfsPlatformProvenance {
            observation_complete: true,
            observation_fresh: true,
            dtb: UfsDtbProvenance::Validated {
                ram_populated: true,
                dt_source_validated: true,
                hc_mem_base: 0x01D8_4000,
                hc_mem_size: 0x3000,
                phy_ready: true,
            },
            mmio: UfsMmioMappingProvenance::Mapped {
                mmio_phys: 0x01D8_4000,
                aperture_bytes: 0x3000,
            },
            power_clock: UfsPowerClockProvenance::Sampled {
                gdsc_reg: 0x8000_0000,
                ahb_cbcr: 1,
                axi_cbcr: 1,
                unipro_cbcr: 1,
            },
            iommu: UfsIommuProvenance::AbsentInValidatedDtb {
                hc_iommus_prop_present: false,
            },
            dma: UfsDmaProvenance::VerifiedDirectMapArena {
                arena_phys: dma_base,
                arena_bytes: 0x4000,
                ram_bank_base: dma_base & !0x0FFF_FFFFu64,
                ram_bank_size: 0x2000_0000,
                allocator_base: dma_base,
                allocator_size: 0x0100_0000,
                direct_map_end: dma_base + 0x0800_0000,
                overlaps_reserved_count: 0,
            },
            origin: OwnershipOriginHint::IndOsExclusiveHandoff(SealedExclusiveHandoff {
                _private: (),
            }),
        }
    }

    /// Test-only capability minting helper. Compiled strictly under `#[cfg(test)]` inside
    /// `drivers::ufshci::tests` and completely absent from non-test builds and external modules.
    fn issue_test_capability(dma_base: u64) -> UfsOwnershipCapability {
        issue_test_capability_with_prov(dma_base, test_provenance_for_arena(dma_base))
    }

    fn issue_test_capability_with_prov(
        dma_base: u64,
        prov: UfsPlatformProvenance,
    ) -> UfsOwnershipCapability {
        UfsOwnershipCapability {
            _private: (),
            provenance: prov,
            bound_dma_phys: dma_base,
            bound_mmio_phys: 0x01D8_4000,
            bound_dma_len: 0x4000,
        }
    }

    fn clean_observation(dma_base: u64) -> UfsOwnershipObservation {
        UfsOwnershipObservation {
            provenance: test_provenance_for_arena(dma_base),
            expected_utrl_base: dma_base + UFS_DMA_OFF_UTRL as u64,
            expected_utmrl_base: dma_base + UFS_DMA_OFF_UTMRL as u64,
            indos_claimed_hce: false,
            indos_claimed_queues: false,
            cap: 0x0100_071F,
            ver: 0x0000_0210,
            hce: 0,
            hcs: 0,
            utrlba: 0,
            utrlbau: 0,
            utrlrsr: 0,
            utrldbr: 0,
            utmrlba: 0,
            utmrlbau: 0,
            utmrlrsr: 0,
            utmrldbr: 0,
        }
    }

    impl UfsMmioBus for MockUfsBus {
        fn read32(&self, offset: usize, _cap: &MmioBusCap) -> u32 {
            self.mmio_reads.set(self.mmio_reads.get().saturating_add(1));
            let ver = self.regs[REG_VER / 4];
            if ver != 0 && !ufshci_supports_utrlcnr(ver) {
                assert_ne!(
                    offset, REG_UTRLCNR,
                    "Forbidden read of Reserved offset 0x64 (UTRLCNR) on UFSHCI < 3.0"
                );
            }
            self.regs.get(offset / 4).copied().unwrap_or(0)
        }

        fn write32(&mut self, offset: usize, val: u32, _cap: &MmioBusCap) {
            self.mmio_writes = self.mmio_writes.saturating_add(1);
            let ver = self.regs[REG_VER / 4];
            if ver != 0 && !ufshci_supports_utrlcnr(ver) {
                assert_ne!(
                    offset, REG_UTRLCNR,
                    "Forbidden write to Reserved offset 0x64 (UTRLCNR) on UFSHCI < 3.0"
                );
            }
            let idx = offset / 4;
            if idx < self.regs.len() {
                if offset == REG_IS {
                    self.regs[idx] &= !val; // W1C
                    return;
                }
                self.regs[idx] = val;
            }
            if offset == REG_HCE && (val & HCE_ENABLE) != 0 {
                self.regs[REG_HCS / 4] |= HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
            } else if offset == REG_UICCMD {
                self.regs[REG_UICCMDARG2 / 4] = 0;
                if val == UIC_CMD_DME_GET {
                    self.regs[REG_UICCMDARG3 / 4] = 3; // e.g. HS-G3
                } else if val == UIC_CMD_DME_LINKSTARTUP {
                    self.regs[REG_HCS / 4] |= HCS_DP;
                }
                self.regs[REG_IS / 4] |= IS_UCCS;
            } else if offset == REG_UTRLDBR && (val & 1) != 0 {
                self.doorbells_rung += 1;
                let ucd_off = (self.dma_base + UFS_DMA_OFF_UCD as u64 - self.dma_base) as usize;
                let utrl_off = UFS_DMA_OFF_UTRL;
                let resp_off = ucd_off + UfsCommandDescriptor::RESP_OFF;
                let txn = self.dma[ucd_off] & 0x3F;
                let tag = self.dma[ucd_off + 3];

                self.dma[utrl_off + 8] = UTRD_OCS_SUCCESS;
                match txn {
                    UPIU_OP_NOP_OUT => {
                        self.dma[resp_off] = UPIU_OP_NOP_IN;
                        self.dma[resp_off + 3] = tag;
                    }
                    UPIU_OP_QUERY_REQ => {
                        self.dma[resp_off] = UPIU_OP_QUERY_RSP;
                        self.dma[resp_off + 3] = tag;
                        self.dma[resp_off + 6] = 0; // Query Response = Success
                        let idn = self.dma[ucd_off + 13];
                        if idn == UFS_DESC_IDN_GEOMETRY {
                            let mut d = [0u8; 0x48];
                            d[0] = 0x48;
                            d[1] = UFS_DESC_IDN_GEOMETRY;
                            d[4..12].copy_from_slice(&250_085_376u64.to_be_bytes());
                            d[12] = 8;
                            self.dma[resp_off + 10] = 0;
                            self.dma[resp_off + 11] = d.len() as u8;
                            self.dma[resp_off + 32..resp_off + 32 + d.len()].copy_from_slice(&d);
                        } else if idn == UFS_DESC_IDN_UNIT {
                            let mut d = [0u8; 0x23];
                            d[0] = 0x23;
                            d[1] = UFS_DESC_IDN_UNIT;
                            d[3] = 1;
                            d[10] = 12;
                            d[11..19].copy_from_slice(&31_250_001u64.to_be_bytes());
                            self.dma[resp_off + 10] = 0;
                            self.dma[resp_off + 11] = d.len() as u8;
                            self.dma[resp_off + 32..resp_off + 32 + d.len()].copy_from_slice(&d);
                        } else if idn == UFS_DESC_IDN_HEALTH {
                            let mut d = [0u8; 16];
                            d[0] = 16;
                            d[1] = UFS_DESC_IDN_HEALTH;
                            d[2] = 1;
                            d[3] = 1;
                            d[4] = 2;
                            self.dma[resp_off + 10] = 0;
                            self.dma[resp_off + 11] = 16;
                            self.dma[resp_off + 32..resp_off + 48].copy_from_slice(&d);
                        }
                    }
                    UPIU_OP_COMMAND => {
                        let scsi_op = self.dma[ucd_off + 16];
                        let allowed = if self.allow_partition_rw {
                            is_scsi_opcode_partition_rw_safe(scsi_op)
                        } else {
                            is_scsi_opcode_read_only_safe(scsi_op)
                        };
                        assert!(
                            allowed,
                            "Hardware fault test: unsafe write opcode reached doorbell!"
                        );
                        self.dma[resp_off] = UPIU_OP_RESPONSE;
                        self.dma[resp_off + 3] = tag;
                        self.dma[resp_off + 7] = 0; // GOOD
                        if scsi_op == SCSI_OP_INQUIRY {
                            self.dma[UFS_DMA_OFF_BOUNCE + 8..UFS_DMA_OFF_BOUNCE + 16].copy_from_slice(b"SKhynix ");
                            self.dma[UFS_DMA_OFF_BOUNCE + 16..UFS_DMA_OFF_BOUNCE + 32].copy_from_slice(b"H9HQ15AECMBDAR  ");
                            self.dma[UFS_DMA_OFF_BOUNCE + 32..UFS_DMA_OFF_BOUNCE + 36].copy_from_slice(b"A004");
                        } else if scsi_op == SCSI_OP_READ_CAPACITY_10 {
                            let last_lba: u32 = 31_250_000;
                            self.dma[UFS_DMA_OFF_BOUNCE..UFS_DMA_OFF_BOUNCE + 4].copy_from_slice(&last_lba.to_be_bytes());
                            self.dma[UFS_DMA_OFF_BOUNCE + 4..UFS_DMA_OFF_BOUNCE + 8].copy_from_slice(&(UFS_BLOCK_SIZE as u32).to_be_bytes());
                        } else if scsi_op == SCSI_OP_SERVICE_ACTION_IN_16
                            && (self.dma[ucd_off + 17] & 0x1F) == SCSI_SA_READ_CAPACITY_16
                        {
                            let last_lba: u64 = 31_250_000;
                            self.dma[UFS_DMA_OFF_BOUNCE..UFS_DMA_OFF_BOUNCE + 8].copy_from_slice(&last_lba.to_be_bytes());
                            self.dma[UFS_DMA_OFF_BOUNCE + 8..UFS_DMA_OFF_BOUNCE + 12].copy_from_slice(&(UFS_BLOCK_SIZE as u32).to_be_bytes());
                        } else if scsi_op == SCSI_OP_READ_10 {
                            let lba = u32::from_be_bytes([
                                self.dma[ucd_off + 18],
                                self.dma[ucd_off + 19],
                                self.dma[ucd_off + 20],
                                self.dma[ucd_off + 21],
                            ]);
                            let cnt = u16::from_be_bytes([self.dma[ucd_off + 23], self.dma[ucd_off + 24]]) as usize;
                            for i in 0..cnt.min(UFS_DMA_BOUNCE_BLOCKS) {
                                let off = UFS_DMA_OFF_BOUNCE + i * UFS_BLOCK_SIZE;
                                if lba >= 2000 && ((lba - 2000) as usize + i) < self.mock_blocks.len() {
                                    self.dma[off..off + UFS_BLOCK_SIZE]
                                        .copy_from_slice(&self.mock_blocks[(lba - 2000) as usize + i]);
                                } else {
                                    self.dma[off..off + UFS_BLOCK_SIZE].copy_from_slice(&self.mock_sector0);
                                }
                            }
                        } else if scsi_op == SCSI_OP_WRITE_10 {
                            let lba = u32::from_be_bytes([
                                self.dma[ucd_off + 18],
                                self.dma[ucd_off + 19],
                                self.dma[ucd_off + 20],
                                self.dma[ucd_off + 21],
                            ]);
                            let cnt = u16::from_be_bytes([self.dma[ucd_off + 23], self.dma[ucd_off + 24]]) as usize;
                            for i in 0..cnt.min(UFS_DMA_BOUNCE_BLOCKS) {
                                let off = UFS_DMA_OFF_BOUNCE + i * UFS_BLOCK_SIZE;
                                if lba >= 2000 && ((lba - 2000) as usize + i) < self.mock_blocks.len() {
                                    self.mock_blocks[(lba - 2000) as usize + i]
                                        .copy_from_slice(&self.dma[off..off + UFS_BLOCK_SIZE]);
                                } else {
                                    self.mock_sector0
                                        .copy_from_slice(&self.dma[off..off + UFS_BLOCK_SIZE]);
                                }
                            }
                        } else if scsi_op == SCSI_OP_SYNCHRONIZE_CACHE_10 {
                            self.sync_cache_count = self.sync_cache_count.saturating_add(1);
                        }
                    }
                    _ => panic!("Unexpected txn 0x{:02x}", txn),
                }
                self.regs[REG_UTRLDBR / 4] = 0;
                self.regs[REG_IS / 4] |= IS_UTRCS;
            } else if offset == REG_UTMRLDBR && (val & 1) != 0 {
                self.tm_requests = self.tm_requests.saturating_add(1);
                let utm_off = UFS_DMA_OFF_UTMRL;
                self.dma[utm_off + 8] = UTRD_OCS_SUCCESS;
                self.dma[utm_off + 48] = 0x25; // TASK MGMT RESPONSE
                self.dma[utm_off + 60..utm_off + 64].copy_from_slice(&0u32.to_be_bytes());
                self.regs[REG_UTMRLDBR / 4] = 0;
                self.regs[REG_IS / 4] |= IS_UTMRCS;
            }
        }

        fn fence(&self, _cap: &MmioBusCap) {}
        fn dma_sync_to_device(&self, _phys: u64, _len: usize, _cap: &MmioBusCap) {}
        fn dma_sync_from_device(&self, _phys: u64, _len: usize, _cap: &MmioBusCap) {}

        fn dma_write_bytes(&mut self, phys: u64, data: &[u8], _cap: &MmioBusCap) {
            self.dma_writes = self.dma_writes.saturating_add(1);
            let off = (phys - self.dma_base) as usize;
            self.dma[off..off + data.len()].copy_from_slice(data);
        }

        fn dma_read_bytes(&self, phys: u64, out: &mut [u8], _cap: &MmioBusCap) {
            let off = (phys - self.dma_base) as usize;
            out.copy_from_slice(&self.dma[off..off + out.len()]);
        }
    }

    #[test]
    fn ufshci_controller_init_inquiry_capacity_read_and_write_lock() {
        let dma_base = 0x9000_0000u64;
        let bus = MockUfsBus::new(dma_base);
        let mut ctrl = UfshciController::new_write_protected(bus, dma_base);

        assert_eq!(
            ctrl.authorize_ownership(issue_test_capability(dma_base)),
            Ok(UfsOwnershipVerdict::OwnedCleanForSetup)
        );
        ctrl.enable_controller().expect("HCE enable");
        assert_eq!(ctrl.ownership_verdict(), UfsOwnershipVerdict::OwnedReadyForQueues);
        ctrl.configure_lists().expect("UTRL/UTMRL config");
        assert_eq!(ctrl.ownership_verdict(), UfsOwnershipVerdict::OwnedActiveQueues);
        ctrl.link_startup().expect("DME_LINKSTARTUP");
        assert_eq!(ctrl.dme_get(MIB_PA_TXGEAR, 0).expect("DME_GET"), 3);

        ctrl.probe_nop().expect("NOP OUT/IN");
        ctrl.scsi_test_unit_ready(0).expect("TUR");

        let inq = ctrl.scsi_inquiry(0).expect("INQUIRY");
        assert_eq!(&inq.vendor, b"SKhynix ");
        assert_eq!(&inq.product[..14], b"H9HQ15AECMBDAR");

        let cap = ctrl.scsi_read_capacity_10(0).expect("READ CAPACITY 10");
        assert_eq!(cap.block_size, 4096);
        assert_eq!(cap.block_count, 31_250_001);

        let mut blk = [0u8; UFS_BLOCK_SIZE];
        ctrl.read_block_4k(0, 0, &mut blk).expect("READ(10) 4KB block");
        assert_eq!(&blk[0..8], b"INDS_GPT");

        let doorbells_before = ctrl.bus.doorbells_rung;
        assert_eq!(ctrl.write_block_guarded(0, 10, &blk), Err(UfsError::WriteProtected));
        let mut write_cdb = [0u8; 16];
        write_cdb[0] = SCSI_OP_WRITE_10;
        assert_eq!(
            encode_scsi_cmd_upiu(0, 9, false, 4096, &write_cdb),
            Err(UfsError::UnsafeOpcodeBlocked)
        );
        assert_eq!(ctrl.bus.doorbells_rung, doorbells_before, "No doorbell may ever ring for blocked write");
        assert!(!is_scsi_opcode_read_only_safe(SCSI_OP_WRITE_10));
        assert!(!is_scsi_opcode_read_only_safe(SCSI_OP_WRITE_16));
        assert!(!is_scsi_opcode_read_only_safe(SCSI_OP_UNMAP));
        assert!(!is_query_op_read_only_safe(QUERY_FN_STANDARD_WRITE, QUERY_OP_WRITE_DESC));
    }

    #[test]
    fn gpt_header_crc32_and_partition_lookup() {
        let mut sector = [0u8; UFS_BLOCK_SIZE];
        sector[0..8].copy_from_slice(&GPT_SIGNATURE);
        sector[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        sector[12..16].copy_from_slice(&92u32.to_le_bytes());
        sector[24..32].copy_from_slice(&1u64.to_le_bytes());
        sector[40..48].copy_from_slice(&6u64.to_le_bytes());
        sector[48..56].copy_from_slice(&31_249_990u64.to_le_bytes());
        sector[72..80].copy_from_slice(&2u64.to_le_bytes());
        sector[80..84].copy_from_slice(&64u32.to_le_bytes());
        sector[84..88].copy_from_slice(&128u32.to_le_bytes());
        let crc = ieee_crc32(&sector[..92]);
        sector[16..20].copy_from_slice(&crc.to_le_bytes());

        let hdr = parse_gpt_header(&sector).expect("valid GPT header");
        assert_eq!(hdr.part_entry_lba, 2);
        assert_eq!(hdr.num_part_entries, 64);

        let mut ent = [0u8; 128];
        ent[0] = 0xAF; // non-zero type GUID
        ent[32..40].copy_from_slice(&1024u64.to_le_bytes());
        ent[40..48].copy_from_slice(&66559u64.to_le_bytes());
        for (i, ch) in "indos_persist".encode_utf16().enumerate() {
            ent[56 + i * 2..58 + i * 2].copy_from_slice(&ch.to_le_bytes());
        }
        let parsed = parse_gpt_entry(&ent).expect("GPT entry");
        assert!(parsed.matches_ascii("indos_persist"));
        assert_eq!((parsed.first_lba, parsed.last_lba), (1024, 66559));
    }

    #[test]
    fn ufshci_2_1_version_gates_utrlcnr_and_uses_is_dbr() {
        assert!(!ufshci_supports_utrlcnr(0x0000_0210));
        assert!(!ufshci_supports_utrlcnr(0x0000_0220));
        assert!(ufshci_supports_utrlcnr(UFSHCI_VER_3_0));

        let mut bus21 = MockUfsBus::new(0x9000_0000);
        bus21.regs[REG_VER / 4] = 0x0000_0210;
        let mut ctrl21 = UfshciController::new_write_protected(bus21, 0x9000_0000);
        // Unverified 3.0+ controller must not touch MMIO in read_utrlcnr_if_supported either.
        assert_eq!(ctrl21.read_utrlcnr_if_supported(), None);
        ctrl21.authorize_ownership(issue_test_capability(0x9000_0000)).expect("auth 2.1");
        ctrl21.enable_controller().expect("enable 2.1");
        assert!(!ctrl21.supports_utrlcnr());
        assert_eq!(ctrl21.read_utrlcnr_if_supported(), None);
        ctrl21.configure_lists().expect("config 2.1");
        ctrl21.clear_utrl_completion(1).expect("clear 2.1 IS.UTRCS without 0x64");

        let mut bus30 = MockUfsBus::new(0x9000_0000);
        bus30.regs[REG_VER / 4] = UFSHCI_VER_3_0;
        bus30.regs[REG_UTRLCNR / 4] = 0x0000_0005;
        let mut ctrl30 = UfshciController::new_write_protected(bus30, 0x9000_0000);
        assert_eq!(ctrl30.read_utrlcnr_if_supported(), None);
        ctrl30.authorize_ownership(issue_test_capability(0x9000_0000)).expect("auth 3.0");
        ctrl30.enable_controller().expect("enable 3.0");
        assert!(ctrl30.supports_utrlcnr());
        assert_eq!(ctrl30.read_utrlcnr_if_supported(), Some(0x0000_0005));
        ctrl30.configure_lists().expect("config 3.0");
        ctrl30.clear_utrl_completion(1).expect("clear 3.0");
    }

    #[test]
    fn ownership_decision_matrix_covers_all_fail_closed_and_valid_states() {
        let dma = 0x9000_0000u64;

        // 1. Unknown ownership
        let mut obs = clean_observation(dma);
        obs.provenance.origin = OwnershipOriginHint::Unknown;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::OwnershipUnknown);
        assert!(!evaluate_ufs_ownership(&obs).is_owned());

        // 2. Firmware-retained ownership (HCE=1 and HCE=0)
        obs = clean_observation(dma);
        obs.provenance.origin = OwnershipOriginHint::FirmwareRetained;
        obs.hce = HCE_ENABLE;
        obs.hcs = HCS_DP | HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareRetained);
        obs.hce = 0;
        obs.hcs = 0;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareRetained);

        // 3. Invalid concrete platform provenance (non-validated DTB, gated GDSC/CBCR, MMIO mismatch)
        obs = clean_observation(dma);
        obs.provenance.dtb = UfsDtbProvenance::Validated {
            ram_populated: true,
            dt_source_validated: false,
            hc_mem_base: 0x01D8_4000,
            hc_mem_size: 0x3000,
            phy_ready: true,
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(dma);
        obs.provenance.power_clock = UfsPowerClockProvenance::Sampled {
            gdsc_reg: 0x8000_0001, // sw_collapse asserted -> powered down!
            ahb_cbcr: 1,
            axi_cbcr: 1,
            unipro_cbcr: 1,
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(dma);
        obs.provenance.power_clock = UfsPowerClockProvenance::Sampled {
            gdsc_reg: 0x8000_0000,
            ahb_cbcr: 1,
            axi_cbcr: 0x8000_0001, // CLK_OFF asserted!
            unipro_cbcr: 1,
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(dma);
        obs.provenance.mmio = UfsMmioMappingProvenance::Mapped {
            mmio_phys: 0x01D9_0000, // does not match DTB hc_mem_base
            aperture_bytes: 0x3000,
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(dma);
        obs.indos_claimed_hce = true;
        obs.hce = HCE_ENABLE;
        obs.hcs = HCS_UTMRLRDY | HCS_UCRDY; // UTRLRDY missing
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerNotReady);

        // 4. UTRL / UTMRL already configured by firmware (even with DBR == 0!)
        obs = clean_observation(dma);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utrlba = 0x9999_1000;
        obs.utrlrsr = UTRLRSR_EN;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareQueuesActive);

        obs = clean_observation(dma);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utmrlba = 0x9999_2000;
        obs.utmrlrsr = UTMRLRSR_EN;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareQueuesActive);

        // 5. Transfer doorbell busy
        obs = clean_observation(dma);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utrlba = 0x9999_1000;
        obs.utrlrsr = UTRLRSR_EN;
        obs.utrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::TransferDoorbellBusy);

        // 6. Task-management queue busy
        obs = clean_observation(dma);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utmrlba = 0x9999_2000;
        obs.utmrlrsr = UTMRLRSR_EN;
        obs.utmrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::TaskMgmtDoorbellBusy);

        // 7. Contradictory register observations
        let mut c = clean_observation(dma);
        c.hce = 0;
        c.hcs = HCS_DP | HCS_UTRLRDY;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrlrsr = UTRLRSR_EN;
        c.utrlba = 0;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrlba = 0x9999_1004;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utmrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.cap &= !(1 << 24);
        c.utrlbau = 1;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(dma);
        c.ver = u32::MAX;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        // 8. Incomplete & stale observations
        let mut inc = clean_observation(dma);
        inc.provenance.observation_complete = false;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::IncompleteObservation);

        inc = clean_observation(dma);
        inc.ver = 0;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::IncompleteObservation);

        inc = clean_observation(dma);
        inc.provenance.observation_fresh = false;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::StaleObservation);

        // 9. Controller ready without proven ownership (DBR == 0 alone), IOMMU, & invalid DMA bounds
        obs = clean_observation(dma);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.provenance.origin = OwnershipOriginHint::Unknown;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerReadyUnowned);

        obs.provenance.origin = OwnershipOriginHint::IndOsExclusiveHandoff(SealedExclusiveHandoff {
            _private: (),
        });
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerReadyUnowned);

        obs = clean_observation(dma);
        obs.provenance.iommu = UfsIommuProvenance::PresentInDtb;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::IommuTranslationUnresolved);

        obs = clean_observation(dma);
        obs.provenance.iommu = UfsIommuProvenance::Unknown;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::IommuTranslationUnresolved);

        obs = clean_observation(dma);
        obs.provenance.dma = UfsDmaProvenance::VerifiedDirectMapArena {
            arena_phys: dma,
            arena_bytes: 0x4000,
            ram_bank_base: dma & !0x0FFF_FFFFu64,
            ram_bank_size: 0x2000_0000,
            allocator_base: dma,
            allocator_size: 0x0100_0000,
            direct_map_end: dma + 0x0800_0000,
            overlaps_reserved_count: 1, // Overlaps reserved no-map region!
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::DmaNotProven);

        obs = clean_observation(dma);
        obs.provenance.dma = UfsDmaProvenance::VerifiedDirectMapArena {
            arena_phys: dma,
            arena_bytes: 0x4000,
            ram_bank_base: dma & !0x0FFF_FFFFu64,
            ram_bank_size: 0x2000_0000,
            allocator_base: dma,
            allocator_size: 0x0100_0000,
            direct_map_end: dma + 0x1000, // Exceeds direct-map end!
            overlaps_reserved_count: 0,
        };
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::DmaNotProven);

        // 10. Valid ownership progression (setup -> ready for queues -> active queues)
        obs = clean_observation(dma);
        let v1 = evaluate_ufs_ownership(&obs);
        assert_eq!(v1, UfsOwnershipVerdict::OwnedCleanForSetup);
        assert!(v1.can_enable_controller() && !v1.can_configure_lists() && !v1.can_submit_transfers());

        obs.indos_claimed_hce = true;
        obs.hce = HCE_ENABLE;
        obs.hcs = HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
        let v2 = evaluate_ufs_ownership(&obs);
        assert_eq!(v2, UfsOwnershipVerdict::OwnedReadyForQueues);
        assert!(v2.can_configure_lists() && v2.can_send_uic() && !v2.can_submit_transfers());

        obs.indos_claimed_queues = true;
        obs.utrlba = obs.expected_utrl_base as u32;
        obs.utrlrsr = UTRLRSR_EN;
        obs.utmrlba = obs.expected_utmrl_base as u32;
        obs.utmrlrsr = UTMRLRSR_EN;
        let v3 = evaluate_ufs_ownership(&obs);
        assert_eq!(v3, UfsOwnershipVerdict::OwnedActiveQueues);
        assert!(v3.can_submit_transfers() && v3.can_send_uic() && !v3.can_configure_lists());
    }

    #[test]
    fn bypass_attempts_fail_closed_with_zero_mmio_and_dma_writes() {
        let dma_base = 0x9000_0000u64;

        // A. Direct calls on an unverified controller perform 0 MMIO reads/writes & 0 DMA writes.
        let mut unverified = UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base);
        assert_eq!(
            unverified.enable_controller(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.configure_lists(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.send_uic_command(UIC_CMD_DME_GET, 0, 0, 0),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.dme_get(MIB_PA_TXGEAR, 0),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.link_startup(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.scsi_read_capacity_10(0),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        let mut blk = [0u8; UFS_BLOCK_SIZE];
        assert_eq!(
            unverified.read_block_4k(0, 0, &mut blk),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(
            unverified.clear_utrl_completion(1),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(unverified.bus.read_count(), 0);
        assert_eq!(unverified.bus.mmio_writes, 0);
        assert_eq!(unverified.bus.dma_writes, 0);
        assert_eq!(unverified.bus.doorbells_rung, 0);

        // B. Firmware queues remain untouched even under test capability.
        let mut fw_bus = MockUfsBus::new(dma_base);
        fw_bus.regs[REG_HCE / 4] = HCE_ENABLE;
        fw_bus.regs[REG_HCS / 4] = 0x0000_010F;
        fw_bus.regs[REG_UTRLBA / 4] = 0x9999_1000;
        fw_bus.regs[REG_UTRLRSR / 4] = UTRLRSR_EN;
        let mut fw_ctrl = UfshciController::new_write_protected(fw_bus, dma_base);
        assert_eq!(
            fw_ctrl.authorize_ownership(issue_test_capability(dma_base)),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::FirmwareQueuesActive))
        );
        assert_eq!(
            fw_ctrl.configure_lists(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(fw_ctrl.bus.mmio_writes, 0);
        assert_eq!(fw_ctrl.bus.dma_writes, 0);
        assert_eq!(fw_ctrl.bus.regs[REG_UTRLBA / 4], 0x9999_1000);
        assert_eq!(fw_ctrl.bus.regs[REG_UTRLRSR / 4], UTRLRSR_EN);

        // C. Capability bound to a different DMA arena is rejected without touching MMIO.
        let mut mismatch_ctrl =
            UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base + 0x4000);
        assert_eq!(
            mismatch_ctrl.authorize_ownership(issue_test_capability(dma_base)),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven))
        );
        assert_eq!(mismatch_ctrl.bus.read_count(), 0);
        assert_eq!(mismatch_ctrl.bus.mmio_writes, 0);

        // D. Invalid PhysDirectUfsBus capability provenance rejects bus construction cleanly.
        let mut bad_prov = test_provenance_for_arena(dma_base);
        bad_prov.iommu = UfsIommuProvenance::PresentInDtb;
        let bad_cap = issue_test_capability_with_prov(dma_base, bad_prov);
        assert_eq!(
            PhysDirectUfsBus::new_with_capability(&bad_cap, 0xFFFF_0000_0000_0000).err(),
            Some(UfsError::OwnershipDenied(
                UfsOwnershipVerdict::IommuTranslationUnresolved
            ))
        );
        let ok_cap = issue_test_capability(dma_base);
        assert_eq!(
            PhysDirectUfsBus::new_with_capability(&ok_cap, 0).err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::PlatformNotReady))
        );
        let phys_bus = PhysDirectUfsBus::new_with_capability(&ok_cap, 0xFFFF_0000_0000_0000)
            .expect("valid test capability constructs bounded bus");
        assert_eq!(phys_bus.mmio_phys(), 0x01D8_4000);
        assert_eq!(phys_bus.dma_base(), dma_base);
        assert_eq!(phys_bus.dma_len(), 0x4000);

        // E. Out-of-order setup and post-auth hardware mutation both fail closed.
        let mut ctrl = UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base);
        ctrl.authorize_ownership(issue_test_capability(dma_base)).expect("clean auth");
        assert_eq!(ctrl.configure_lists(), Err(UfsError::ControllerDisabled));
        assert_eq!(ctrl.link_startup(), Err(UfsError::ControllerDisabled));
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedCleanForSetup))
        );
        assert_eq!(ctrl.bus.mmio_writes, 0);

        ctrl.enable_controller().expect("enable HCE");
        let writes_after_enable = ctrl.bus.mmio_writes;
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedReadyForQueues))
        );
        assert_eq!(ctrl.bus.dma_writes, 0);
        assert_eq!(ctrl.bus.mmio_writes, writes_after_enable);

        ctrl.configure_lists().expect("config lists");
        let writes_after_cfg = ctrl.bus.mmio_writes;
        let dma_after_cfg = ctrl.bus.dma_writes;
        assert_eq!(
            ctrl.configure_lists(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedActiveQueues))
        );
        assert_eq!(ctrl.bus.mmio_writes, writes_after_cfg);
        assert_eq!(ctrl.bus.dma_writes, dma_after_cfg);

        ctrl.bus.regs[REG_UTMRLDBR / 4] = 1;
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TaskMgmtDoorbellBusy))
        );
        assert_eq!(ctrl.bus.dma_writes, dma_after_cfg);
        assert_eq!(ctrl.bus.doorbells_rung, 0);

        // F. Gated clock/power provenance causes zero MMIO reads and zero writes.
        let mut gated_prov = test_provenance_for_arena(dma_base);
        gated_prov.power_clock = UfsPowerClockProvenance::Unprobed;
        let gated_cap = issue_test_capability_with_prov(dma_base, gated_prov);
        let mut gated_ctrl =
            UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base);
        assert_eq!(
            gated_ctrl.authorize_ownership(gated_cap),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::PlatformNotReady))
        );
        assert_eq!(gated_ctrl.bus.read_count(), 0);
        assert_eq!(gated_ctrl.bus.mmio_writes, 0);
    }

    #[test]
    fn compile_time_visibility_locks_prevent_capability_and_mmio_forgery() {
        use std::fs;
        use std::path::PathBuf;
        use std::process::Command;

        struct TempDirGuard(PathBuf);
        impl Drop for TempDirGuard {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let src_path = PathBuf::from(file!())
            .canonicalize()
            .expect("canonical path to ufshci.rs");
        let work_dir = std::env::temp_dir().join(format!("indos_ufs_priv_{}", std::process::id()));
        let _ = fs::remove_dir_all(&work_dir);
        fs::create_dir_all(&work_dir).expect("create temp compile dir");
        let _guard = TempDirGuard(work_dir.clone());

        // Compile production (`#[cfg(not(test))]`) ufshci library crate.
        let rlib_path = work_dir.join("libufshci.rlib");
        let lib_out = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "lib",
                "--crate-name",
                "ufshci",
            ])
            .arg(&src_path)
            .arg("-o")
            .arg(&rlib_path)
            .output()
            .expect("invoke rustc on production ufshci lib");
        assert!(
            lib_out.status.success(),
            "Production ufshci library compilation failed:\n{}",
            String::from_utf8_lossy(&lib_out.stderr)
        );

        let compile_external = |name: &str, code: &str| {
            let rs = work_dir.join(format!("{name}.rs"));
            let out_bin = work_dir.join(format!("lib{name}.rlib"));
            fs::write(&rs, code).expect("write external fixture");
            Command::new("rustc")
                .args(["--edition", "2021", "--crate-type", "lib", "--extern"])
                .arg(format!("ufshci={}", rlib_path.display()))
                .arg(&rs)
                .arg("-o")
                .arg(&out_bin)
                .output()
                .expect("invoke rustc external fixture")
        };

        // 0. Sanity: non-forging read-only consumer compiles cleanly against production rlib.
        let ok_ext = compile_external(
            "ext_ok",
            r#"
            use ufshci::{
                evaluate_ufs_ownership, OwnershipOriginHint, UfsDmaProvenance, UfsDtbProvenance,
                UfsIommuProvenance, UfsMmioMappingProvenance, UfsOwnershipObservation,
                UfsOwnershipVerdict, UfsPlatformProvenance, UfsPowerClockProvenance,
            };
            pub fn check() -> UfsOwnershipVerdict {
                let obs = UfsOwnershipObservation {
                    provenance: UfsPlatformProvenance {
                        observation_complete: false,
                        observation_fresh: true,
                        dtb: UfsDtbProvenance::Unverified,
                        mmio: UfsMmioMappingProvenance::Unmapped,
                        power_clock: UfsPowerClockProvenance::Unprobed,
                        iommu: UfsIommuProvenance::Unknown,
                        dma: UfsDmaProvenance::Unproven,
                        origin: OwnershipOriginHint::Unknown,
                    },
                    expected_utrl_base: 0,
                    expected_utmrl_base: 0,
                    indos_claimed_hce: false,
                    indos_claimed_queues: false,
                    cap: 0, ver: 0, hce: 0, hcs: 0,
                    utrlba: 0, utrlbau: 0, utrlrsr: 0, utrldbr: 0,
                    utmrlba: 0, utmrlbau: 0, utmrlrsr: 0, utmrldbr: 0,
                };
                evaluate_ufs_ownership(&obs)
            }
            "#,
        );
        assert!(
            ok_ext.status.success(),
            "Baseline public API fixture must compile cleanly:\n{}",
            String::from_utf8_lossy(&ok_ext.stderr)
        );

        let negative_external_cases = [
            (
                "forge_handoff_seal",
                r#"
                use ufshci::{OwnershipOriginHint, SealedExclusiveHandoff};
                pub fn forge() -> OwnershipOriginHint {
                    OwnershipOriginHint::IndOsExclusiveHandoff(SealedExclusiveHandoff { _private: () })
                }
                "#,
            ),
            (
                "forge_capability_struct",
                r#"
                use ufshci::{UfsOwnershipCapability, UfsPlatformProvenance};
                pub fn forge() -> UfsOwnershipCapability {
                    UfsOwnershipCapability {
                        _private: (),
                        provenance: UfsPlatformProvenance::fail_closed(),
                        bound_dma_phys: 0x9000_0000,
                        bound_mmio_phys: 0x01D8_4000,
                        bound_dma_len: 0x4000,
                    }
                }
                "#,
            ),
            (
                "leak_test_capability_issuer",
                r#"
                use ufshci::issue_test_capability;
                pub fn leak() { let _ = issue_test_capability(0x9000_0000); }
                "#,
            ),
            (
                "forge_phys_bus_struct",
                r#"
                use ufshci::PhysDirectUfsBus;
                pub fn forge() -> PhysDirectUfsBus {
                    PhysDirectUfsBus {
                        _sealed: (),
                        mmio_phys: 0x01D8_4000,
                        direct_map_base: 0,
                        dma_base: 0x9000_0000,
                        dma_len: 0x4000,
                    }
                }
                "#,
            ),
            (
                "call_removed_phys_bus_new",
                r#"
                use ufshci::PhysDirectUfsBus;
                pub fn forge() -> PhysDirectUfsBus {
                    PhysDirectUfsBus::new(0x01D8_4000, 0xFFFF_0000_0000_0000)
                }
                "#,
            ),
            (
                "forge_mmio_bus_write32",
                r#"
                use ufshci::{MmioBusCap, PhysDirectUfsBus, UfsMmioBus};
                pub fn bypass(bus: &mut PhysDirectUfsBus) {
                    let cap = MmioBusCap { _private: () };
                    bus.write32(0x50, 0x9000_0000, &cap);
                }
                "#,
            ),
            (
                "mutate_controller_private_fields",
                r#"
                use ufshci::{PhysDirectUfsBus, UfshciController};
                pub fn bypass(ctrl: &mut UfshciController<PhysDirectUfsBus>) {
                    let _ = &mut ctrl.bus;
                    ctrl.ownership_capability = None;
                }
                "#,
            ),
        ];

        for (name, snippet) in negative_external_cases {
            let out = compile_external(name, snippet);
            assert!(
                !out.status.success(),
                "Security regression: external forgery fixture `{name}` compiled unexpectedly!"
            );
        }

        // Intra-crate sibling-module privacy test (non-test crate embedding ufshci):
        // proves zero `pub(crate)` backdoors exist for sibling modules!
        let intra_src = src_path.display().to_string();
        let compile_intra = |name: &str, sibling_body: &str| {
            let rs = work_dir.join(format!("intra_{name}.rs"));
            let out_bin = work_dir.join(format!("libintra_{name}.rlib"));
            let full = format!(
                r#"
                mod drivers {{
                    #[path = "{intra_src}"]
                    pub mod ufshci;
                }}
                mod sibling {{
                    {sibling_body}
                }}
                "#
            );
            fs::write(&rs, full).expect("write intra fixture");
            Command::new("rustc")
                .args(["--edition", "2021", "--crate-type", "lib"])
                .arg(&rs)
                .arg("-o")
                .arg(&out_bin)
                .output()
                .expect("invoke rustc intra-crate fixture")
        };

        let ok_intra = compile_intra(
            "ok",
            "pub fn ok() -> crate::drivers::ufshci::UfsOwnershipVerdict { crate::drivers::ufshci::UfsOwnershipVerdict::Unverified }",
        );
        assert!(
            ok_intra.status.success(),
            "Baseline intra-crate sibling fixture failed:\n{}",
            String::from_utf8_lossy(&ok_intra.stderr)
        );

        let negative_intra_cases = [
            (
                "handoff_seal",
                "pub fn f() -> crate::drivers::ufshci::OwnershipOriginHint { crate::drivers::ufshci::OwnershipOriginHint::IndOsExclusiveHandoff(crate::drivers::ufshci::SealedExclusiveHandoff { _private: () }) }",
            ),
            (
                "cap_struct",
                "pub fn f() -> crate::drivers::ufshci::UfsOwnershipCapability { crate::drivers::ufshci::UfsOwnershipCapability { _private: (), provenance: crate::drivers::ufshci::UfsPlatformProvenance::fail_closed(), bound_dma_phys: 0, bound_mmio_phys: 0, bound_dma_len: 0 } }",
            ),
            (
                "mmio_cap",
                "pub fn f() -> crate::drivers::ufshci::MmioBusCap { crate::drivers::ufshci::MmioBusCap { _private: () } }",
            ),
            (
                "phys_bus",
                "pub fn f() -> crate::drivers::ufshci::PhysDirectUfsBus { crate::drivers::ufshci::PhysDirectUfsBus { _sealed: (), mmio_phys: 0, direct_map_base: 0, dma_base: 0, dma_len: 0 } }",
            ),
            (
                "ctrl_bus_field",
                "pub fn f<B: crate::drivers::ufshci::UfsMmioBus>(c: &mut crate::drivers::ufshci::UfshciController<B>) { let _ = &c.bus; }",
            ),
            (
                "intra_leak_test_issuer",
                "pub fn f() { let _ = crate::drivers::ufshci::issue_test_capability(0x9000_0000); }",
            ),
            (
                "intra_phys_bus_new",
                "pub fn f() { let _ = crate::drivers::ufshci::PhysDirectUfsBus::new(0x01D8_4000, 0xFFFF_0000_0000_0000); }",
            ),
            (
                "intra_raw_write32",
                "pub fn f(b: &mut crate::drivers::ufshci::PhysDirectUfsBus) { let cap = crate::drivers::ufshci::MmioBusCap { _private: () }; crate::drivers::ufshci::UfsMmioBus::write32(b, 0x50, 0, &cap); }",
            ),
        ];

        for (name, body) in negative_intra_cases {
            let out = compile_intra(name, body);
            assert!(
                !out.status.success(),
                "Security regression: intra-crate sibling fixture `{name}` compiled unexpectedly (possible pub(crate) leak)!"
            );
        }
    }

    // ── Task 1 / Task 2 regression: full descriptor-ring initialization ────────
    //
    // Verifies that configure_lists() zeroes ALL 32 UTRD slots (1024 B) and ALL
    // 8 UTMRD slots (640 B), not just slot 0 of each ring, and that it does not
    // write beyond the two rings into the UCD area.
    //
    // Memory layout (DMA arena, one 16 KiB frame):
    //   0x0000 – 0x03FF  UTRL ring  (32 × 32 B = 1024 B)
    //   0x0400 – 0x067F  UTMRL ring ( 8 × 80 B =  640 B)
    //   0x0800 – …       UCD / bounce (must NOT be touched by configure_lists)
    #[test]
    fn configure_lists_zeroes_all_descriptor_slots() {
        const DMA_BASE: u64 = 0x9000_0000;
        const UTRL_START: usize = UFS_DMA_OFF_UTRL;
        const UTRL_LEN: usize = 1024; // 32 × sizeof(UtrdDescriptor)
        const UTMRL_START: usize = UFS_DMA_OFF_UTMRL;
        const UTMRL_LEN: usize = 640; // 8 × sizeof(UtmrdDescriptor)
        const UCD_START: usize = UFS_DMA_OFF_UCD;

        // ── Sub-test A: sentinel-fill then full-ring zeroing ──────────────────
        {
            let mut bus = MockUfsBus::new(DMA_BASE);
            // Pre-fill both rings with sentinel bytes so we can detect partial zeroing.
            bus.dma[UTRL_START..UTRL_START + UTRL_LEN].fill(0xAB);
            bus.dma[UTMRL_START..UTMRL_START + UTMRL_LEN].fill(0xCD);
            // Mark the first byte of UCD to detect unintended write-past-ring.
            bus.dma[UCD_START] = 0xEF;

            let mut ctrl = UfshciController::new_write_protected(bus, DMA_BASE);
            ctrl.authorize_ownership(issue_test_capability(DMA_BASE))
                .expect("ownership auth");
            ctrl.enable_controller().expect("enable HCE");
            ctrl.configure_lists().expect("configure UTRL/UTMRL");

            // All 32 UTRD slots must be zero.
            assert!(
                ctrl.bus.dma[UTRL_START..UTRL_START + UTRL_LEN]
                    .iter()
                    .all(|&b| b == 0),
                "configure_lists must zero all 32 UTRD slots (1024 B); stale data remains"
            );
            // All 8 UTMRD slots must be zero.
            assert!(
                ctrl.bus.dma[UTMRL_START..UTMRL_START + UTMRL_LEN]
                    .iter()
                    .all(|&b| b == 0),
                "configure_lists must zero all 8 UTMRD slots (640 B); stale data remains"
            );
            // UCD area must be untouched by configure_lists.
            assert_eq!(
                ctrl.bus.dma[UCD_START], 0xEF,
                "configure_lists must not write into the UCD area"
            );
        }

        // ── Sub-test B: ownership denial — no DMA write without capability ────
        {
            let bus = MockUfsBus::new(DMA_BASE);
            let mut ctrl = UfshciController::new_write_protected(bus, DMA_BASE);
            // Do NOT call authorize_ownership.
            let result = ctrl.configure_lists();
            assert!(
                matches!(
                    result,
                    Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
                        | Err(UfsError::ControllerDisabled)
                ),
                "configure_lists on unowned controller must fail closed: {result:?}"
            );
            assert_eq!(
                ctrl.bus.dma_writes, 0,
                "No DMA write may occur when ownership is unproven"
            );
        }

        // ── Sub-test C: misaligned DMA base is rejected at authorization (not tested
        //    again in configure_lists since the alignment path is exercised upstream
        //    by authorize_ownership and covered by existing
        //    bypass_attempts_fail_closed_with_zero_mmio_and_dma_writes).
        //    Verify here that dma_arena_valid() returns false for +1 offset,
        //    confirming the guard works at the struct level.
        {
            let bus = MockUfsBus::new(DMA_BASE + 1);
            let ctrl = UfshciController::new_write_protected(bus, DMA_BASE + 1);
            // A +1 offset breaks the 1 KiB UTRL alignment requirement.
            // The arena-valid check must report false before any MMIO or DMA.
            // We confirm via authorize_ownership returning DmaNotProven — the ownership
            // layer rejects before configure_lists can even be called.
            let cap = issue_test_capability(DMA_BASE + 1);
            let mut ctrl = ctrl;
            let result = ctrl.authorize_ownership(cap);
            assert!(
                matches!(
                    result,
                    Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven))
                ),
                "Misaligned DMA base must be rejected at authorization boundary: {result:?}"
            );
            assert_eq!(
                ctrl.bus.dma_writes, 0,
                "No DMA write may occur when arena is misaligned"
            );
        }

        // ── Sub-test D: second call after active queues returns error, no DMA ─
        {
            let bus = MockUfsBus::new(DMA_BASE);
            let mut ctrl = UfshciController::new_write_protected(bus, DMA_BASE);
            ctrl.authorize_ownership(issue_test_capability(DMA_BASE))
                .expect("auth");
            ctrl.enable_controller().expect("enable");
            ctrl.configure_lists().expect("first configure");
            let dma_after_first = ctrl.bus.dma_writes;
            // Second call: queues already active — must fail closed.
            let result = ctrl.configure_lists();
            assert!(
                matches!(
                    result,
                    Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedActiveQueues))
                ),
                "Second configure_lists call must fail with OwnedActiveQueues: {result:?}"
            );
            assert_eq!(
                ctrl.bus.dma_writes, dma_after_first,
                "Second configure_lists must not issue any additional DMA writes"
            );
        }
    }

    #[test]
    fn quiesce_drains_abl_queues_and_denies_busy_doorbells() {
        const DMA_BASE: u64 = 0x9000_0000;
        let bus_cap = MmioBusCap { _private: () };

        // 1. Busy transfer doorbell must fail closed without stopping lists.
        let mut busy_bus = MockUfsBus::new(DMA_BASE);
        busy_bus.regs[REG_HCE / 4] = HCE_ENABLE;
        busy_bus.regs[REG_HCS / 4] = HCS_DP | HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
        busy_bus.regs[REG_UTRLRSR / 4] = UTRLRSR_EN;
        busy_bus.regs[REG_UTRLDBR / 4] = 1;
        assert_eq!(
            quiesce_active_queues_on_bus(&mut busy_bus, &bus_cap),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TransferDoorbellBusy))
        );
        assert_eq!(busy_bus.regs[REG_UTRLRSR / 4], UTRLRSR_EN);

        // 2. Clean idle ABL queues (DBR=0, UTRLRSR=1, UTRLBA=0x99991000) quiesce cleanly into OwnedReadyForQueues.
        let mut abl_bus = MockUfsBus::new(DMA_BASE);
        abl_bus.regs[REG_HCE / 4] = HCE_ENABLE;
        abl_bus.regs[REG_HCS / 4] = HCS_DP | HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
        abl_bus.regs[REG_UTRLBA / 4] = 0x9999_1000;
        abl_bus.regs[REG_UTRLRSR / 4] = UTRLRSR_EN;
        abl_bus.regs[REG_UTMRLRSR / 4] = UTMRLRSR_EN;
        abl_bus.regs[REG_IS / 4] = IS_UTRCS;

        quiesce_active_queues_on_bus(&mut abl_bus, &bus_cap).expect("ABL quiesce");
        assert_eq!(abl_bus.regs[REG_UTRLRSR / 4], 0);
        assert_eq!(abl_bus.regs[REG_UTMRLRSR / 4], 0);
        assert_eq!(abl_bus.regs[REG_UTRLBA / 4], 0);
        assert_eq!(abl_bus.regs[REG_UTMRLBA / 4], 0);
        assert_eq!(abl_bus.regs[REG_IS / 4], 0);

        let mut ctrl = UfshciController::new_write_protected(abl_bus, DMA_BASE);
        ctrl.indos_enabled_hce = true;
        let verdict = ctrl
            .authorize_ownership(issue_test_capability(DMA_BASE))
            .expect("quiesced handoff auth");
        assert_eq!(verdict, UfsOwnershipVerdict::OwnedReadyForQueues);
        ctrl.configure_lists().expect("reconfigure after quiesce");
        ctrl.probe_nop().expect("NOP after quiesce");
    }

    #[test]
    fn partition_scoped_rw_write_sync_and_bounds_check() {
        const DMA_BASE: u64 = 0x9000_0000;
        let mut bus = MockUfsBus::new(DMA_BASE);
        bus.allow_partition_rw = true;
        let mut ctrl = UfshciController::new_write_protected(bus, DMA_BASE);
        ctrl.authorize_ownership(issue_test_capability(DMA_BASE))
            .expect("auth");
        ctrl.enable_controller().expect("enable");
        ctrl.configure_lists().expect("configure");

        let payload = [0x5Au8; UFS_BLOCK_SIZE];
        // Write before arming partition scope must still be denied.
        assert_eq!(
            ctrl.write_block_4k_scoped(0, 500, &payload),
            Err(UfsError::WriteProtected)
        );
        // Arm partition scope on LUN 0, LBA [1000..3048).
        ctrl.arm_partition_write_scope(0, 1000, 2048).expect("arm scope");

        // Out-of-bounds LBA or wrong LUN must fail closed without ringing doorbell.
        let doorbells_before = ctrl.bus.doorbells_rung;
        assert_eq!(
            ctrl.write_block_4k_scoped(0, 999, &payload),
            Err(UfsError::OutOfBounds)
        );
        assert_eq!(
            ctrl.write_block_4k_scoped(0, 3048, &payload),
            Err(UfsError::OutOfBounds)
        );
        assert_eq!(
            ctrl.write_block_4k_scoped(4, 1005, &payload),
            Err(UfsError::OutOfBounds)
        );
        assert_eq!(ctrl.bus.doorbells_rung, doorbells_before);

        // Valid write & readback + cache sync within scoped partition.
        ctrl.write_block_4k_scoped(0, 1005, &payload).expect("scoped write");
        ctrl.synchronize_cache_10(0, 1000, 2048).expect("sync cache");
        assert_eq!(ctrl.successful_writes(), 1);
        assert_eq!(ctrl.bus.sync_cache_count, 1);

        let mut readback = [0u8; UFS_BLOCK_SIZE];
        ctrl.read_block_4k(0, 1005, &mut readback).expect("readback");
        assert_eq!(readback, payload);
    }

    #[test]
    fn m7_multiblock_descriptors_rc16_and_tm_abort() {
        const DMA_BASE: u64 = 0x9000_0000;
        let mut bus = MockUfsBus::new(DMA_BASE);
        bus.allow_partition_rw = true;
        let mut ctrl = UfshciController::new_write_protected(bus, DMA_BASE);
        ctrl.authorize_ownership(issue_test_capability(DMA_BASE)).expect("auth");
        ctrl.enable_controller().expect("enable");
        ctrl.configure_lists().expect("configure");
        ctrl.arm_partition_write_scope(0, 2000, 64).expect("scope");

        let geom = ctrl.read_geometry_descriptor().expect("geometry");
        assert_eq!(geom.raw_device_bytes(), 128_043_712_512);
        let unit = ctrl.read_unit_descriptor(0).expect("unit0");
        assert_eq!(unit.block_size_bytes(), 4096);
        let health = ctrl.read_health_descriptor().expect("health");
        assert_eq!(health.b_pre_eol_info, 1);
        let rc16 = ctrl.scsi_read_capacity_16(0).expect("rc16");
        assert_eq!(rc16.block_count, 31_250_001);

        // 5-block transfer (> UFS_DMA_BOUNCE_BLOCKS=3 chunking boundary)
        let mut payload = [0u8; 5 * UFS_BLOCK_SIZE];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = ((i * 5 + 17) & 0xFF) as u8;
        }
        ctrl.write_blocks_4k_scoped(0, 2000, 5, &payload).expect("5-blk write");
        let mut rb = [0u8; 5 * UFS_BLOCK_SIZE];
        ctrl.read_blocks_4k(0, 2000, 5, &mut rb).expect("5-blk read");
        assert_eq!(rb, payload);

        let tm_resp = ctrl.task_mgmt_request(0, UFS_TM_ABORT_TASK, 0).expect("tm abort");
        assert_eq!(tm_resp, 0);
        assert_eq!(ctrl.bus.tm_requests, 1);
    }
}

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
pub const UFS_DMA_OFF_BOUNCE: usize = 0x1000; // 4096 B page-aligned data bounce buffer
pub const UFS_DMA_ARENA_SPAN: usize = 0x2000; // Fits cleanly in one 16 KiB frame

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
// Pure Fail-Closed Controller & Queue Ownership Decision Model (MMIO-Free)
// ============================================================================

/// Provenance hint classifying who initialized/retains the UFSHCI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipOriginHint {
    /// Ownership provenance is unknown or unverified (fail closed).
    Unknown,
    /// Bootloader / firmware retained controller initialization or queues.
    FirmwareRetained,
    /// Platform explicitly verified clean exclusive controller handoff to IndOS.
    IndOsExclusiveHandoff,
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
                "EPERM: UFS ownership denied; DTB iommus present without SMMU DMA mapping"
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

/// Complete pure snapshot combining platform attestation, IndOS expectations, and live registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfsOwnershipObservation {
    pub attestation: UfsOwnershipAttestation,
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

/// Pure fail-closed UFSHCI controller/queue ownership evaluator (decoupled from MMIO hardware).
pub const fn evaluate_ufs_ownership(obs: &UfsOwnershipObservation) -> UfsOwnershipVerdict {
    if !obs.attestation.observation_complete {
        return UfsOwnershipVerdict::IncompleteObservation;
    }
    if !obs.attestation.observation_fresh {
        return UfsOwnershipVerdict::StaleObservation;
    }
    if !obs.attestation.dt_ready
        || !obs.attestation.mmio_mapped
        || !obs.attestation.power_domain_on
        || !obs.attestation.clocks_active
    {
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
        if !matches!(obs.attestation.origin, OwnershipOriginHint::IndOsExclusiveHandoff) {
            return UfsOwnershipVerdict::ControllerReadyUnowned;
        }
        if obs.attestation.dt_iommus_present {
            return UfsOwnershipVerdict::IommuTranslationUnresolved;
        }
        if !obs.attestation.indos_dma_proven
            || !valid_indos_dma_layout(obs.expected_utrl_base, obs.expected_utmrl_base, cap_64bit)
        {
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
        if !matches!(obs.attestation.origin, OwnershipOriginHint::IndOsExclusiveHandoff) {
            return UfsOwnershipVerdict::ControllerReadyUnowned;
        }
        if obs.attestation.dt_iommus_present {
            return UfsOwnershipVerdict::IommuTranslationUnresolved;
        }
        if !obs.attestation.indos_dma_proven
            || !valid_indos_dma_layout(obs.expected_utrl_base, obs.expected_utmrl_base, cap_64bit)
        {
            return UfsOwnershipVerdict::DmaNotProven;
        }
        if !utrl_rdy || !utmrl_rdy || !uc_rdy {
            return UfsOwnershipVerdict::ControllerNotReady;
        }
        return UfsOwnershipVerdict::OwnedReadyForQueues;
    }

    // 6. Unclaimed controller: HCE=1 or DBR=0 alone NEVER proves ownership.
    if hce_en {
        return match obs.attestation.origin {
            OwnershipOriginHint::FirmwareRetained => UfsOwnershipVerdict::FirmwareRetained,
            OwnershipOriginHint::Unknown | OwnershipOriginHint::IndOsExclusiveHandoff => {
                if !utrl_rdy || !utmrl_rdy || !uc_rdy {
                    UfsOwnershipVerdict::ControllerNotReady
                } else {
                    UfsOwnershipVerdict::ControllerReadyUnowned
                }
            }
        };
    }

    match obs.attestation.origin {
        OwnershipOriginHint::Unknown => UfsOwnershipVerdict::OwnershipUnknown,
        OwnershipOriginHint::FirmwareRetained => UfsOwnershipVerdict::FirmwareRetained,
        OwnershipOriginHint::IndOsExclusiveHandoff => {
            if obs.attestation.dt_iommus_present {
                return UfsOwnershipVerdict::IommuTranslationUnresolved;
            }
            if !obs.attestation.indos_dma_proven
                || !valid_indos_dma_layout(
                    obs.expected_utrl_base,
                    obs.expected_utmrl_base,
                    cap_64bit,
                )
            {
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

pub fn encode_scsi_cmd_upiu(
    lun: u8,
    task_tag: u8,
    read_from_device: bool,
    expected_xfer_bytes: u32,
    cdb: &[u8; 16],
) -> Result<[u8; 32], UfsError> {
    if !is_scsi_opcode_read_only_safe(cdb[0]) {
        return Err(UfsError::UnsafeOpcodeBlocked);
    }
    let mut out = [0u8; 32];
    out[0] = UPIU_OP_COMMAND;
    out[1] = if read_from_device && expected_xfer_bytes > 0 {
        1 << 6 // R (Read) flag
    } else {
        0
    };
    out[2] = lun;
    out[3] = task_tag;
    out[4] = 0x00; // Command Set Type = SCSI
    out[12..16].copy_from_slice(&expected_xfer_bytes.to_be_bytes());
    out[16..32].copy_from_slice(cdb);
    Ok(out)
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

/// Abstract UFSHCI Register & DMA Coherency Bus Trait.
pub trait UfsMmioBus {
    fn read32(&self, offset: usize) -> u32;
    fn write32(&mut self, offset: usize, val: u32);
    fn fence(&self);
    fn dma_sync_to_device(&self, phys: u64, len: usize);
    fn dma_sync_from_device(&self, phys: u64, len: usize);
    fn dma_write_bytes(&mut self, phys: u64, data: &[u8]);
    fn dma_read_bytes(&self, phys: u64, out: &mut [u8]);
}

/// Direct `PHYS_DIRECT_MAP` ARM64 MMIO + non-coherent DMA bus (`dc civac` + `dsb sy`).
pub struct PhysDirectUfsBus {
    pub mmio_phys: usize,
    pub direct_map_base: usize,
}

impl PhysDirectUfsBus {
    pub const fn new(mmio_phys: usize, direct_map_base: usize) -> Self {
        Self {
            mmio_phys,
            direct_map_base,
        }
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
    fn read32(&self, offset: usize) -> u32 {
        let virt = self.direct_map_base + self.mmio_phys + offset;
        // SAFETY: Mapped `DEVICE_MMIO` UFSHCI aperture verified before bus construction.
        unsafe { read_volatile(virt as *const u32) }
    }

    #[inline]
    fn write32(&mut self, offset: usize, val: u32) {
        let virt = self.direct_map_base + self.mmio_phys + offset;
        // SAFETY: Same mapped `DEVICE_MMIO` UFSHCI aperture as `read32`.
        unsafe { write_volatile(virt as *mut u32, val) }
    }

    #[inline]
    fn fence(&self) {
        compiler_fence(Ordering::SeqCst);
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }

    #[inline]
    fn dma_sync_to_device(&self, phys: u64, len: usize) {
        Self::cache_clean_invalidate(self.direct_map_base + (phys as usize), len);
    }

    #[inline]
    fn dma_sync_from_device(&self, phys: u64, len: usize) {
        Self::cache_clean_invalidate(self.direct_map_base + (phys as usize), len);
    }

    #[inline]
    fn dma_write_bytes(&mut self, phys: u64, data: &[u8]) {
        let virt = self.direct_map_base + (phys as usize);
        // SAFETY: `phys..phys+data.len()` lies inside the allocated 16 KiB DMA frame.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), virt as *mut u8, data.len());
        }
    }

    #[inline]
    fn dma_read_bytes(&self, phys: u64, out: &mut [u8]) {
        let virt = self.direct_map_base + (phys as usize);
        // SAFETY: `phys..phys+out.len()` lies inside the allocated 16 KiB DMA frame.
        unsafe {
            core::ptr::copy_nonoverlapping(virt as *const u8, out.as_mut_ptr(), out.len());
        }
    }
}

/// Core JEDEC UFSHCI Controller Engine with Immutable `INV-UFS-JRN-003` Write Protection
/// and Fail-Closed Controller/Queue Ownership Enforcement.
pub struct UfshciController<B: UfsMmioBus> {
    bus: B,
    dma_phys: u64,
    write_protected: bool,
    blocked_writes: u32,
    cap: u32,
    ver: u32,
    next_tag: u8,
    ownership_attestation: Option<UfsOwnershipAttestation>,
    last_verdict: UfsOwnershipVerdict,
    indos_enabled_hce: bool,
    indos_queues_configured: bool,
}

impl<B: UfsMmioBus> UfshciController<B> {
    pub const fn new_write_protected(bus: B, dma_phys: u64) -> Self {
        Self {
            bus,
            dma_phys,
            write_protected: true,
            blocked_writes: 0,
            cap: 0,
            ver: 0,
            next_tag: 1,
            ownership_attestation: None,
            last_verdict: UfsOwnershipVerdict::Unverified,
            indos_enabled_hce: false,
            indos_queues_configured: false,
        }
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

    #[cfg(test)]
    pub(crate) fn bus_ref(&self) -> &B {
        &self.bus
    }

    #[cfg(test)]
    pub(crate) fn bus_mut_for_fault_test(&mut self) -> &mut B {
        &mut self.bus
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

    /// Captures a pure ownership observation without issuing MMIO reads unless platform gates pass.
    fn capture_live_observation(&self, mut att: UfsOwnershipAttestation) -> UfsOwnershipObservation {
        att.indos_dma_proven = att.indos_dma_proven && self.dma_arena_valid();
        let can_touch_mmio = att.observation_complete
            && att.observation_fresh
            && att.dt_ready
            && att.mmio_mapped
            && att.power_domain_on
            && att.clocks_active;

        let (cap, ver, hce, hcs, utrlba, utrlbau, utrlrsr, utrldbr, utmrlba, utmrlbau, utmrlrsr, utmrldbr) =
            if can_touch_mmio {
                (
                    self.bus.read32(REG_CAP),
                    self.bus.read32(REG_VER),
                    self.bus.read32(REG_HCE),
                    self.bus.read32(REG_HCS),
                    self.bus.read32(REG_UTRLBA),
                    self.bus.read32(REG_UTRLBAU),
                    self.bus.read32(REG_UTRLRSR),
                    self.bus.read32(REG_UTRLDBR),
                    self.bus.read32(REG_UTMRLBA),
                    self.bus.read32(REG_UTMRLBAU),
                    self.bus.read32(REG_UTMRLRSR),
                    self.bus.read32(REG_UTMRLDBR),
                )
            } else {
                (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
            };

        UfsOwnershipObservation {
            attestation: att,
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

    /// Evaluates fail-closed controller ownership from live hardware registers and platform attestation.
    /// Never modifies controller or queue registers.
    pub fn authorize_ownership(
        &mut self,
        attestation: UfsOwnershipAttestation,
    ) -> Result<UfsOwnershipVerdict, UfsError> {
        let obs = self.capture_live_observation(attestation);
        let verdict = evaluate_ufs_ownership(&obs);
        self.last_verdict = verdict;
        if verdict.is_owned() {
            self.cap = obs.cap;
            self.ver = obs.ver;
            self.ownership_attestation = Some(attestation);
            Ok(verdict)
        } else {
            self.ownership_attestation = None;
            Err(UfsError::OwnershipDenied(verdict))
        }
    }

    /// Re-verifies live register invariants before every MMIO or DMA mutation path.
    fn reverify_live_ownership(&mut self) -> Result<UfsOwnershipVerdict, UfsError> {
        let Some(att) = self.ownership_attestation else {
            self.last_verdict = UfsOwnershipVerdict::Unverified;
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified));
        };
        let obs = self.capture_live_observation(att);
        let verdict = evaluate_ufs_ownership(&obs);
        self.last_verdict = verdict;
        if !verdict.is_owned() {
            self.ownership_attestation = None;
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

        let hce = self.bus.read32(REG_HCE);
        if (hce & HCE_ENABLE) == 0 {
            self.bus.write32(REG_HCE, HCE_ENABLE);
            self.bus.fence();
            let mut waited = 0usize;
            while (self.bus.read32(REG_HCE) & HCE_ENABLE) == 0 {
                waited += 1;
                if waited >= UFS_POLL_LIMIT {
                    return Err(UfsError::Timeout);
                }
            }
        }
        // Clear pending stale interrupt flags non-destructively (W1C) on owned controller.
        let stale_is = self.bus.read32(REG_IS);
        if stale_is != 0 {
            self.bus.write32(REG_IS, stale_is);
            self.bus.fence();
        }
        self.indos_enabled_hce = true;
        self.cap = self.bus.read32(REG_CAP);
        self.ver = self.bus.read32(REG_VER);
        let _ = self.reverify_live_ownership();
        Ok(())
    }

    #[inline]
    pub const fn supports_utrlcnr(&self) -> bool {
        ufshci_supports_utrlcnr(self.ver)
    }

    /// Reads `UTRLCNR` (`0x64`) only on UFSHCI >= 3.0 controllers; returns `None` on 2.1.
    pub fn read_utrlcnr_if_supported(&self) -> Option<u32> {
        if self.supports_utrlcnr() {
            Some(self.bus.read32(REG_UTRLCNR))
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
        self.bus.write32(REG_IS, IS_UTRCS);
        if self.supports_utrlcnr() && slot_mask != 0 {
            self.bus.write32(REG_UTRLCNR, slot_mask);
        }
        self.bus.fence();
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

        let utrl = self.utrl_phys();
        let utmrl = self.utmrl_phys();

        // Zero UTRL (slot 0) and UTMRL (slot 0) prior to programming hardware bases.
        let zero_utrd = [0u8; core::mem::size_of::<UtrdDescriptor>()];
        let zero_utmrd = [0u8; core::mem::size_of::<UtmrdDescriptor>()];
        self.bus.dma_write_bytes(utrl, &zero_utrd);
        self.bus.dma_write_bytes(utmrl, &zero_utmrd);
        self.bus.dma_sync_to_device(utrl, 1024);
        self.bus.dma_sync_to_device(utmrl, 1024);

        self.bus.write32(REG_UTRLBA, (utrl & 0xFFFF_FFFF) as u32);
        self.bus.write32(REG_UTRLBAU, (utrl >> 32) as u32);
        self.bus.write32(REG_UTMRLBA, (utmrl & 0xFFFF_FFFF) as u32);
        self.bus.write32(REG_UTMRLBAU, (utmrl >> 32) as u32);
        self.bus.fence();

        self.bus.write32(REG_UTRLRSR, UTRLRSR_EN);
        self.bus.write32(REG_UTMRLRSR, UTMRLRSR_EN);
        self.bus.fence();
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
        self.bus.write32(REG_IS, IS_UCCS | IS_UE);
        self.bus.write32(REG_UICCMDARG1, arg1);
        self.bus.write32(REG_UICCMDARG2, arg2);
        self.bus.write32(REG_UICCMDARG3, arg3);
        self.bus.fence();
        self.bus.write32(REG_UICCMD, cmd_opcode);
        self.bus.fence();

        let mut waited = 0usize;
        loop {
            let is = self.bus.read32(REG_IS);
            if (is & IS_UCCS) != 0 {
                self.bus.write32(REG_IS, IS_UCCS);
                let result_code = self.bus.read32(REG_UICCMDARG2) & 0xFF;
                if result_code != 0 {
                    return Err(UfsError::UicError(result_code));
                }
                return Ok(self.bus.read32(REG_UICCMDARG3));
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
        let hcs = self.bus.read32(REG_HCS);
        if (hcs & HCS_UCRDY) == 0 {
            return Err(UfsError::ControllerDisabled);
        }
        self.send_uic_command_inner(cmd_opcode, arg1, arg2, arg3)
    }

    pub fn dme_get(&mut self, attr_id: u16, gen_sel_idx: u16) -> Result<u32, UfsError> {
        let arg1 = ((attr_id as u32) << 16) | (gen_sel_idx as u32);
        self.send_uic_command(UIC_CMD_DME_GET, arg1, 0, 0)
    }

    pub fn link_startup(&mut self) -> Result<(), UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if verdict == UfsOwnershipVerdict::OwnedCleanForSetup {
            return Err(UfsError::ControllerDisabled);
        }
        if !verdict.can_send_uic() {
            return Err(UfsError::OwnershipDenied(verdict));
        }
        let hcs = self.bus.read32(REG_HCS);
        if (hcs & HCS_UCRDY) == 0 {
            return Err(UfsError::ControllerDisabled);
        }
        self.send_uic_command_inner(UIC_CMD_DME_LINKSTARTUP, 0, 0, 0)
            .map_err(|_| UfsError::LinkStartupFailed)?;
        let hcs = self.bus.read32(REG_HCS);
        if (hcs & HCS_DP) == 0 {
            return Err(UfsError::LinkStartupFailed);
        }
        Ok(())
    }

    /// Submits a slot-0 UTRD transfer after verifying both active IndOS queue ownership
    /// and read-only safety invariants.
    fn submit_slot0_transfer(
        &mut self,
        cmd_upiu: &[u8; 32],
        prdt_opt: Option<PrdtEntry>,
        data_dir: u32,
        read_len: usize,
    ) -> Result<[u8; 32], UfsError> {
        let verdict = self.reverify_live_ownership()?;
        if !verdict.can_submit_transfers() {
            return Err(UfsError::OwnershipDenied(verdict));
        }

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
                if !is_scsi_opcode_read_only_safe(cmd_upiu[16]) || data_dir == UTRD_DD_SYS_TO_DEV {
                    self.blocked_writes = self.blocked_writes.saturating_add(1);
                    return Err(UfsError::WriteProtected);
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
        self.bus.dma_write_bytes(self.ucd_phys(), ucd_bytes);
        self.bus.dma_sync_to_device(self.ucd_phys(), ucd_bytes.len());

        let utrd = UtrdDescriptor::new_read_command(
            self.ucd_phys(),
            data_dir,
            (UfsCommandDescriptor::RESP_OFF / 4) as u16,
            8, // 32 bytes = 8 dwords
            (UfsCommandDescriptor::PRDT_OFF / 4) as u16,
            prdt_entries,
        );
        self.bus.dma_write_bytes(self.utrl_phys(), unsafe_struct_as_bytes(&utrd));
        self.bus.dma_sync_to_device(self.utrl_phys(), core::mem::size_of::<UtrdDescriptor>());

        if read_len > 0 {
            self.bus.dma_sync_to_device(self.bounce_phys(), read_len);
        }

        // Clear completion status and ring Slot 0 doorbell.
        // UFSHCI 2.1 completion uses IS.UTRCS (`REG_IS` bit 0) + `UTRLDBR` bit `0 == 0` + `UTRD.OCS`
        // (never reading or writing UFSHCI >= 3.0 `REG_UTRLCNR` at Reserved offset `0x64`).
        self.bus.write32(REG_IS, IS_UTRCS);
        self.bus.fence();
        self.bus.write32(REG_UTRLDBR, 1 << 0);
        self.bus.fence();

        let mut waited = 0usize;
        loop {
            let is = self.bus.read32(REG_IS);
            let dbr = self.bus.read32(REG_UTRLDBR);
            if ((is & IS_UTRCS) != 0) && ((dbr & 1) == 0) {
                self.bus.write32(REG_IS, IS_UTRCS);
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

        self.bus.dma_sync_from_device(self.utrl_phys(), core::mem::size_of::<UtrdDescriptor>());
        let mut utrd_raw = [0u8; core::mem::size_of::<UtrdDescriptor>()];
        self.bus.dma_read_bytes(self.utrl_phys(), &mut utrd_raw);
        let ocs = utrd_raw[8]; // dword2 byte 0
        if ocs != UTRD_OCS_SUCCESS {
            return Err(UfsError::CommandStatusError(ocs));
        }

        let resp_phys = self.ucd_phys() + UfsCommandDescriptor::RESP_OFF as u64;
        self.bus.dma_sync_from_device(resp_phys, 32);
        let mut resp = [0u8; 32];
        self.bus.dma_read_bytes(resp_phys, &mut resp);

        if read_len > 0 {
            self.bus.dma_sync_from_device(self.bounce_phys(), read_len);
        }
        Ok(resp)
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
        self.bus.dma_read_bytes(self.bounce_phys(), &mut raw);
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
        self.bus.dma_read_bytes(self.bounce_phys(), &mut raw);
        parse_read_capacity_10(&raw)
    }

    pub fn read_block_4k(&mut self, lun: u8, lba: u32, buf: &mut [u8; UFS_BLOCK_SIZE]) -> Result<(), UfsError> {
        let tag = self.alloc_tag();
        let cmd = encode_scsi_cmd_upiu(lun, tag, true, UFS_BLOCK_SIZE as u32, &cdb_read_10(lba, 1))?;
        let prdt = PrdtEntry::new(self.bounce_phys(), UFS_BLOCK_SIZE as u32);
        let resp = self.submit_slot0_transfer(&cmd, Some(prdt), UTRD_DD_DEV_TO_SYS, UFS_BLOCK_SIZE)?;
        if (resp[0] & 0x3F) != UPIU_OP_RESPONSE || resp[7] != 0 {
            return Err(UfsError::ScsiCheckCondition(resp[7]));
        }
        self.bus.dma_read_bytes(self.bounce_phys(), buf);
        Ok(())
    }

    /// Physical flash writes are strictly locked (`INV-UFS-JRN-003` / `Rule N-06`).
    pub fn write_block_guarded(&mut self, _lun: u8, _lba: u64, _buf: &[u8; UFS_BLOCK_SIZE]) -> Result<(), UfsError> {
        self.blocked_writes = self.blocked_writes.saturating_add(1);
        Err(UfsError::WriteProtected)
    }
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
    pub part_entry_lba: u64,
    pub num_part_entries: u32,
    pub part_entry_size: u32,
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

    Ok(GptHeader {
        revision: u32::from_le_bytes([sector[8], sector[9], sector[10], sector[11]]),
        header_size,
        current_lba: u64::from_le_bytes(sector[24..32].try_into().unwrap_or([0; 8])),
        backup_lba: u64::from_le_bytes(sector[32..40].try_into().unwrap_or([0; 8])),
        first_usable_lba: u64::from_le_bytes(sector[40..48].try_into().unwrap_or([0; 8])),
        last_usable_lba: u64::from_le_bytes(sector[48..56].try_into().unwrap_or([0; 8])),
        part_entry_lba: u64::from_le_bytes(sector[72..80].try_into().unwrap_or([0; 8])),
        num_part_entries: u32::from_le_bytes([sector[80], sector[81], sector[82], sector[83]]),
        part_entry_size: u32::from_le_bytes([sector[84], sector[85], sector[86], sector[87]]),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptPartitionSummary {
    pub first_lba: u64,
    pub last_lba: u64,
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
    let first_lba = u64::from_le_bytes(entry[32..40].try_into().ok()?);
    let last_lba = u64::from_le_bytes(entry[40..48].try_into().ok()?);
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
        first_lba,
        last_lba,
        name_ascii,
        name_len,
    })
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

    fn valid_owned_attestation() -> UfsOwnershipAttestation {
        UfsOwnershipAttestation {
            observation_complete: true,
            observation_fresh: true,
            dt_ready: true,
            mmio_mapped: true,
            power_domain_on: true,
            clocks_active: true,
            dt_iommus_present: false,
            indos_dma_proven: true,
            origin: OwnershipOriginHint::IndOsExclusiveHandoff,
        }
    }

    fn clean_observation(utrl_base: u64, utmrl_base: u64) -> UfsOwnershipObservation {
        UfsOwnershipObservation {
            attestation: valid_owned_attestation(),
            expected_utrl_base: utrl_base,
            expected_utmrl_base: utmrl_base,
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
        fn read32(&self, offset: usize) -> u32 {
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

        fn write32(&mut self, offset: usize, val: u32) {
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
                    }
                    UPIU_OP_COMMAND => {
                        let scsi_op = self.dma[ucd_off + 16];
                        assert!(
                            is_scsi_opcode_read_only_safe(scsi_op),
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
                        } else if scsi_op == SCSI_OP_READ_10 {
                            self.dma[UFS_DMA_OFF_BOUNCE..UFS_DMA_OFF_BOUNCE + UFS_BLOCK_SIZE]
                                .copy_from_slice(&self.mock_sector0);
                        }
                    }
                    _ => panic!("Unexpected txn 0x{:02x}", txn),
                }
                self.regs[REG_UTRLDBR / 4] = 0;
                self.regs[REG_IS / 4] |= IS_UTRCS;
            }
        }

        fn fence(&self) {}
        fn dma_sync_to_device(&self, _phys: u64, _len: usize) {}
        fn dma_sync_from_device(&self, _phys: u64, _len: usize) {}

        fn dma_write_bytes(&mut self, phys: u64, data: &[u8]) {
            self.dma_writes = self.dma_writes.saturating_add(1);
            let off = (phys - self.dma_base) as usize;
            self.dma[off..off + data.len()].copy_from_slice(data);
        }

        fn dma_read_bytes(&self, phys: u64, out: &mut [u8]) {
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
            ctrl.authorize_ownership(valid_owned_attestation()),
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

        let doorbells_before = ctrl.bus_ref().doorbells_rung;
        assert_eq!(ctrl.write_block_guarded(0, 10, &blk), Err(UfsError::WriteProtected));
        let mut write_cdb = [0u8; 16];
        write_cdb[0] = SCSI_OP_WRITE_10;
        assert_eq!(
            encode_scsi_cmd_upiu(0, 9, false, 4096, &write_cdb),
            Err(UfsError::UnsafeOpcodeBlocked)
        );
        assert_eq!(ctrl.bus_ref().doorbells_rung, doorbells_before, "No doorbell may ever ring for blocked write");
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
        ctrl21.authorize_ownership(valid_owned_attestation()).expect("auth 2.1");
        ctrl21.enable_controller().expect("enable 2.1");
        assert!(!ctrl21.supports_utrlcnr());
        assert_eq!(ctrl21.read_utrlcnr_if_supported(), None);
        ctrl21.configure_lists().expect("config 2.1");
        ctrl21.clear_utrl_completion(1).expect("clear 2.1 IS.UTRCS without 0x64");

        let mut bus30 = MockUfsBus::new(0x9000_0000);
        bus30.regs[REG_VER / 4] = UFSHCI_VER_3_0;
        bus30.regs[REG_UTRLCNR / 4] = 0x0000_0005;
        let mut ctrl30 = UfshciController::new_write_protected(bus30, 0x9000_0000);
        ctrl30.authorize_ownership(valid_owned_attestation()).expect("auth 3.0");
        ctrl30.enable_controller().expect("enable 3.0");
        assert!(ctrl30.supports_utrlcnr());
        assert_eq!(ctrl30.read_utrlcnr_if_supported(), Some(0x0000_0005));
        ctrl30.configure_lists().expect("config 3.0");
        ctrl30.clear_utrl_completion(1).expect("clear 3.0");
    }

    #[test]
    fn ownership_decision_matrix_covers_all_fail_closed_and_valid_states() {
        let utrl = 0x9000_0000u64;
        let utmrl = 0x9000_0400u64;

        // 1. Unknown ownership
        let mut obs = clean_observation(utrl, utmrl);
        obs.attestation.origin = OwnershipOriginHint::Unknown;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::OwnershipUnknown);
        assert!(!evaluate_ufs_ownership(&obs).is_owned());

        // 2. Firmware-retained ownership (both HCE=1 and HCE=0)
        obs = clean_observation(utrl, utmrl);
        obs.attestation.origin = OwnershipOriginHint::FirmwareRetained;
        obs.hce = HCE_ENABLE;
        obs.hcs = HCS_DP | HCS_UTRLRDY | HCS_UTMRLRDY | HCS_UCRDY;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareRetained);
        obs.hce = 0;
        obs.hcs = 0;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareRetained);

        // 3. Disabled / unready controller or platform
        obs = clean_observation(utrl, utmrl);
        obs.attestation.power_domain_on = false;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(utrl, utmrl);
        obs.attestation.clocks_active = false;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::PlatformNotReady);

        obs = clean_observation(utrl, utmrl);
        obs.indos_claimed_hce = true;
        obs.hce = HCE_ENABLE;
        obs.hcs = HCS_UTMRLRDY | HCS_UCRDY; // UTRLRDY missing
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerNotReady);

        // 4. UTRL / UTMRL already configured by firmware (even with DBR == 0!)
        obs = clean_observation(utrl, utmrl);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utrlba = 0x9999_1000;
        obs.utrlrsr = UTRLRSR_EN;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareQueuesActive);

        obs = clean_observation(utrl, utmrl);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utmrlba = 0x9999_2000;
        obs.utmrlrsr = UTMRLRSR_EN;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::FirmwareQueuesActive);

        // 5. Transfer doorbell busy
        obs = clean_observation(utrl, utmrl);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utrlba = 0x9999_1000;
        obs.utrlrsr = UTRLRSR_EN;
        obs.utrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::TransferDoorbellBusy);

        // 6. Task-management queue busy
        obs = clean_observation(utrl, utmrl);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.utmrlba = 0x9999_2000;
        obs.utmrlrsr = UTMRLRSR_EN;
        obs.utmrldbr = 1;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::TaskMgmtDoorbellBusy);

        // 7. Contradictory register observations
        let mut c = clean_observation(utrl, utmrl);
        c.hce = 0;
        c.hcs = HCS_DP | HCS_UTRLRDY;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrlrsr = UTRLRSR_EN;
        c.utrlba = 0; // Running on null PA
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrlba = 0x9999_1004; // Unaligned
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utrldbr = 1; // Doorbell set with stopped queue
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.hce = HCE_ENABLE;
        c.hcs = 0x10F;
        c.utmrldbr = 1; // TM doorbell set with stopped queue
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.cap &= !(1 << 24); // 32-bit only
        c.utrlbau = 1;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        c = clean_observation(utrl, utmrl);
        c.ver = u32::MAX;
        assert_eq!(evaluate_ufs_ownership(&c), UfsOwnershipVerdict::ContradictoryRegisters);

        // 8. Incomplete & stale observations
        let mut inc = clean_observation(utrl, utmrl);
        inc.attestation.observation_complete = false;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::IncompleteObservation);

        inc = clean_observation(utrl, utmrl);
        inc.ver = 0;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::IncompleteObservation);

        inc = clean_observation(utrl, utmrl);
        inc.attestation.observation_fresh = false;
        assert_eq!(evaluate_ufs_ownership(&inc), UfsOwnershipVerdict::StaleObservation);

        // 9. Controller ready without proven ownership (DBR == 0 alone MUST fail closed!)
        obs = clean_observation(utrl, utmrl);
        obs.hce = HCE_ENABLE;
        obs.hcs = 0x10F;
        obs.attestation.origin = OwnershipOriginHint::Unknown;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerReadyUnowned);

        // Even if caller claims handoff, hardware already having HCE=1 before IndOS setup fails closed.
        obs.attestation.origin = OwnershipOriginHint::IndOsExclusiveHandoff;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::ControllerReadyUnowned);

        // IOMMU present or unproven DMA also fails closed.
        obs = clean_observation(utrl, utmrl);
        obs.attestation.dt_iommus_present = true;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::IommuTranslationUnresolved);

        obs = clean_observation(utrl, utmrl);
        obs.attestation.indos_dma_proven = false;
        assert_eq!(evaluate_ufs_ownership(&obs), UfsOwnershipVerdict::DmaNotProven);

        // 10. Valid ownership progression (setup -> ready for queues -> active queues)
        obs = clean_observation(utrl, utmrl);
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
        obs.utrlba = utrl as u32;
        obs.utrlrsr = UTRLRSR_EN;
        obs.utmrlba = utmrl as u32;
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
        assert_eq!(unverified.bus_ref().read_count(), 0);
        assert_eq!(unverified.bus_ref().mmio_writes, 0);
        assert_eq!(unverified.bus_ref().dma_writes, 0);
        assert_eq!(unverified.bus_ref().doorbells_rung, 0);

        // B. Even with IndOsExclusiveHandoff attestation, firmware queues are NEVER overwritten.
        let mut fw_bus = MockUfsBus::new(dma_base);
        fw_bus.regs[REG_HCE / 4] = HCE_ENABLE;
        fw_bus.regs[REG_HCS / 4] = 0x0000_010F;
        fw_bus.regs[REG_UTRLBA / 4] = 0x9999_1000;
        fw_bus.regs[REG_UTRLRSR / 4] = UTRLRSR_EN;
        let mut fw_ctrl = UfshciController::new_write_protected(fw_bus, dma_base);
        assert_eq!(
            fw_ctrl.authorize_ownership(valid_owned_attestation()),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::FirmwareQueuesActive))
        );
        assert_eq!(
            fw_ctrl.configure_lists(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::Unverified))
        );
        assert_eq!(fw_ctrl.bus_ref().mmio_writes, 0);
        assert_eq!(fw_ctrl.bus_ref().dma_writes, 0);
        assert_eq!(fw_ctrl.bus_ref().regs[REG_UTRLBA / 4], 0x9999_1000);
        assert_eq!(fw_ctrl.bus_ref().regs[REG_UTRLRSR / 4], UTRLRSR_EN);

        // C. Out-of-order setup and post-auth hardware mutation both fail closed.
        let mut ctrl = UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base);
        ctrl.authorize_ownership(valid_owned_attestation()).expect("clean auth");
        // Calling configure_lists or link_startup or transfer before enable_controller fails closed!
        assert_eq!(ctrl.configure_lists(), Err(UfsError::ControllerDisabled));
        assert_eq!(ctrl.link_startup(), Err(UfsError::ControllerDisabled));
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedCleanForSetup))
        );
        assert_eq!(ctrl.bus_ref().mmio_writes, 0);

        // Enable HCE=1, then verify transfer still blocked prior to configure_lists().
        ctrl.enable_controller().expect("enable HCE");
        let writes_after_enable = ctrl.bus_ref().mmio_writes;
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedReadyForQueues))
        );
        assert_eq!(ctrl.bus_ref().dma_writes, 0);
        assert_eq!(ctrl.bus_ref().mmio_writes, writes_after_enable);

        // Configure lists, then ensure double-configure cannot re-zero/overwrite active lists,
        // and external register mutation revokes submission before doorbell write.
        ctrl.configure_lists().expect("config lists");
        let writes_after_cfg = ctrl.bus_ref().mmio_writes;
        let dma_after_cfg = ctrl.bus_ref().dma_writes;
        assert_eq!(
            ctrl.configure_lists(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnedActiveQueues))
        );
        assert_eq!(ctrl.bus_ref().mmio_writes, writes_after_cfg);
        assert_eq!(ctrl.bus_ref().dma_writes, dma_after_cfg);

        // Simulate external tampering with UTMRLDBR busy bit -> transfer aborted cleanly before DMA write.
        ctrl.bus_mut_for_fault_test().regs[REG_UTMRLDBR / 4] = 1;
        assert_eq!(
            ctrl.probe_nop(),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::TaskMgmtDoorbellBusy))
        );
        assert_eq!(ctrl.bus_ref().dma_writes, dma_after_cfg);
        assert_eq!(ctrl.bus_ref().doorbells_rung, 0);

        // D. Gated clock/power attestation causes zero MMIO reads and zero writes.
        let mut gated_att = valid_owned_attestation();
        gated_att.clocks_active = false;
        let mut gated_ctrl = UfshciController::new_write_protected(MockUfsBus::new(dma_base), dma_base);
        assert_eq!(
            gated_ctrl.authorize_ownership(gated_att),
            Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::PlatformNotReady))
        );
        assert_eq!(gated_ctrl.bus_ref().read_count(), 0);
        assert_eq!(gated_ctrl.bus_ref().mmio_writes, 0);
    }
}

//! Qualcomm SM7150 / Moto G60 (`hanoip`) Storage Bring-Up & Power-Loss Resilience (SP-74 & SP-75)
//!
//! Covers:
//! - SP-74: Read-only Qualcomm `ufshc@1d84000` (`0x01D8_4000`) UFSHCI discovery, clock/GDSC gating
//!   checks (`GCC_UFS_PHY_GDSC @ 0x0017_7004`, `GCC_UFS_PHY_AHB_CBCR @ 0x0017_7014`), and JEDEC
//!   host register telemetry (`CAP`, `VER`, `HCPID`, `HCMID`, `IS`, `HCS`, `HCE`, `UTRLBA`, `UTMRLBA`).
//! - SP-75: Non-destructive flash write-guard (`Rule N-06` / `INV-UFS-JRN-003`: zero physical NAND
//!   writes during RAM boot) paired with IndFS WAL journal, CRC32C bitrot, and `Fsck` crash-recovery
//!   verification in `.bss` (`CRASH_BLOCK_DEVICE`).

#[cfg(not(test))]
use crate::fs::block::{BlockDevice, BLOCK_SIZE};
#[cfg(test)]
const BLOCK_SIZE: usize = 4096;

#[cfg(not(test))]
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(test))]
use crate::drivers::ufshci::{
    acquire_quiesced_hanoip_controller, evaluate_ufs_ownership, gpt_partitions_have_overlap,
    ieee_crc32, parse_gpt_entry, parse_gpt_header, ufshci_supports_utrlcnr, GptPartitionSummary,
    OwnershipOriginHint, PhysDirectUfsBus, UfsCapacityInfo, UfsDeviceDescriptor,
    UfsDmaProvenance, UfsDtbProvenance, UfsError, UfsGeometryDescriptor, UfsHealthDescriptor,
    UfsIommuProvenance, UfsMmioBus, UfsMmioMappingProvenance, UfsOwnershipObservation,
    UfsOwnershipVerdict, UfsPlatformProvenance, UfsPowerClockProvenance,
    UfshciController, HCE_ENABLE, REG_CAP, REG_HCE, REG_HCMID, REG_HCPID, REG_HCS, REG_IE,
    REG_IS, REG_UECDL, REG_UECDME, REG_UECN, REG_UECPA, REG_UECT, REG_UTMRLBA, REG_UTMRLBAU,
    REG_UTMRLDBR, REG_UTMRLRSR, REG_UTRLBA, REG_UTRLBAU, REG_UTRLCNR, REG_UTRLDBR, REG_UTRLRSR,
    REG_VER, REG_VS_UFS_CFG1, REG_VS_UFS_DBG, REG_VS_UFS_SYS1CLK_1US, UFS_TM_ABORT_TASK,
    UTMRLRSR_EN, UTRLRSR_EN,
};
#[cfg(not(test))]
use crate::mm::dtb::{DmaAddressResolution, DtbRamBank, RamDiscoveryStatus};

#[cfg(test)]
#[path = "../../drivers/ufshci.rs"]
mod test_ufshci;
#[cfg(test)]
#[allow(unused_imports)]
use test_ufshci::{
    evaluate_ufs_ownership, ufshci_supports_utrlcnr, MmioBusCap, OwnershipOriginHint,
    PhysDirectUfsBus, UfsCapacityInfo, UfsDeviceDescriptor, UfsDmaProvenance, UfsDtbProvenance,
    UfsError, UfsGeometryDescriptor, UfsHealthDescriptor, UfsIommuProvenance, UfsMmioBus,
    UfsMmioMappingProvenance, UfsOwnershipObservation, UfsOwnershipVerdict, UfsPlatformProvenance,
    UfsPowerClockProvenance, UfsUnitDescriptor, UfshciController, HCE_ENABLE, REG_CAP, REG_HCE,
    REG_HCMID, REG_HCPID, REG_HCS, REG_IE, REG_IS, REG_UECDL, REG_UECDME, REG_UECN, REG_UECPA,
    REG_UECT, REG_UTMRLBA, REG_UTMRLBAU, REG_UTMRLDBR, REG_UTMRLRSR, REG_UTRLBA, REG_UTRLBAU,
    REG_UTRLCNR, REG_UTRLDBR, REG_UTRLRSR, REG_VER, REG_VS_UFS_CFG1, REG_VS_UFS_DBG,
    REG_VS_UFS_SYS1CLK_1US, UTMRLRSR_EN, UTRLRSR_EN,
};
#[cfg(test)]
#[path = "../../mm/dtb.rs"]
mod test_dtb;
#[cfg(test)]
#[allow(unused_imports)]
use test_dtb::{
    DmaAddressClass, DmaAddressResolution, DtbRamBank, DtbReservedRegion, RamDiscoveryStatus,
};

/// End of IndOS's current TTBR1 `PHYS_DIRECT_MAP` DRAM window (`0x8000_0000..0x8800_0000`).
pub const INDOS_KERNEL_RAM_LIMIT: u64 = 0x8800_0000;

pub const HANOIP_UFS_MEM_BASE: usize = 0x01D8_4000;
pub const HANOIP_UFS_PHY_BASE: usize = 0x01D8_7000;
pub const HANOIP_UFS_ICE_BASE: usize = 0x01D9_0000;
pub const HANOIP_UFS_DT_IRQ: u32 = 0x109; // SPI 265 (`interrupts = <0x0 0x109 0x0>`)

const SM7150_GCC_BASE: usize = 0x0010_0000;
const GCC_UFS_PHY_BCR: usize = SM7150_GCC_BASE + 0x77000;
const GCC_UFS_PHY_GDSC: usize = SM7150_GCC_BASE + 0x77004;
const GCC_UFS_PHY_AHB_CBCR: usize = SM7150_GCC_BASE + 0x77014;
const GCC_UFS_PHY_TX_SYMBOL_0_CBCR: usize = SM7150_GCC_BASE + 0x77018;
const GCC_UFS_PHY_RX_SYMBOL_0_CBCR: usize = SM7150_GCC_BASE + 0x7701C;
const GCC_UFS_PHY_AXI_CBCR: usize = SM7150_GCC_BASE + 0x77038;
const GCC_UFS_PHY_UNIPRO_CORE_CBCR: usize = SM7150_GCC_BASE + 0x7708C;
const GCC_UFS_PHY_ICE_CORE_CBCR: usize = SM7150_GCC_BASE + 0x77090;
const GCC_UFS_PHY_AUX_CBCR: usize = SM7150_GCC_BASE + 0x77094;
const GCC_AGGRE_UFS_PHY_AXI_CBCR: usize = SM7150_GCC_BASE + 0x82024;
const GCC_UFS_MEM_CLKREF_CBCR: usize = SM7150_GCC_BASE + 0x8C000;

const TLMM_UFS_RESET_CTL: usize = 0x0349_F000;
const TLMM_UFS_RESET_IO: usize = 0x0349_F004;

const GCC_GDSCR_PWR_ON_BIT: u32 = 1 << 31;
const GCC_GDSCR_SW_COLLAPSE_BIT: u32 = 1 << 0;
const GCC_CBCR_CLK_ENABLE_BIT: u32 = 1 << 0;
const GCC_CBCR_CLK_OFF_BIT: u32 = 1 << 31;

#[cfg(not(test))]
static HANOIP_UFS_MMIO_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static HANOIP_UFS_EXTRA_GCC_MAPPED: AtomicBool = AtomicBool::new(false);

#[inline]
pub const fn cbcr_is_active(cbcr: u32) -> bool {
    (cbcr & GCC_CBCR_CLK_ENABLE_BIT) != 0 && (cbcr & GCC_CBCR_CLK_OFF_BIT) == 0
}

#[inline]
pub const fn gdsc_is_powered(gdscr: u32) -> bool {
    (gdscr & GCC_GDSCR_PWR_ON_BIT) != 0 && (gdscr & GCC_GDSCR_SW_COLLAPSE_BIT) == 0
}

#[allow(clippy::too_many_arguments)]
pub const fn encode_ufs_clk_mask(
    ahb: u32,
    axi: u32,
    unipro: u32,
    ice: u32,
    aux: u32,
    tx_sym: u32,
    rx_sym: u32,
    aggre_axi: u32,
    clkref: u32,
) -> u16 {
    let mut mask = 0u16;
    if cbcr_is_active(ahb) { mask |= 1 << 0; }
    if cbcr_is_active(axi) { mask |= 1 << 1; }
    if cbcr_is_active(unipro) { mask |= 1 << 2; }
    if cbcr_is_active(ice) { mask |= 1 << 3; }
    if cbcr_is_active(aux) { mask |= 1 << 4; }
    if cbcr_is_active(tx_sym) { mask |= 1 << 5; }
    if cbcr_is_active(rx_sym) { mask |= 1 << 6; }
    if cbcr_is_active(aggre_axi) { mask |= 1 << 7; }
    if cbcr_is_active(clkref) { mask |= 1 << 8; }
    mask
}

#[cfg(not(test))]
pub fn map_ufs_mmio_apertures(pt_mgr: &mut crate::mm::PageTableManager16K) -> bool {
    let ufs_gcc_base = pt_mgr.map_device_mmio_region(0x0017_4000, 0x4000).is_ok();
    let ufs_mem = pt_mgr.map_device_mmio_region(HANOIP_UFS_MEM_BASE, 0x1_4000).is_ok();
    let aggre_gcc = pt_mgr.map_device_mmio_region(0x0018_0000, 0x4000).is_ok();
    let clkref_gcc = pt_mgr.map_device_mmio_region(0x0018_C000, 0x4000).is_ok();
    HANOIP_UFS_MMIO_MAPPED.store(ufs_gcc_base && ufs_mem, Ordering::Release);
    HANOIP_UFS_EXTRA_GCC_MAPPED.store(aggre_gcc && clkref_gcc, Ordering::Release);
    ufs_gcc_base && ufs_mem && aggre_gcc && clkref_gcc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsProbeStatus {
    NotProbed,
    MmioUnmapped,
    DtNodeMissingOrDisabled,
    PowerDomainGatedByAbl,
    AhbClockGatedByAbl,
    ReadOnlyVerified,
}

impl UfsProbeStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotProbed => "NOT PROBED",
            Self::MmioUnmapped => "MMIO UNMAPPED (SKIP)",
            Self::DtNodeMissingOrDisabled => "DT MISSING/DISABLED",
            Self::PowerDomainGatedByAbl => "GDSC OFF (SAFE SKIP)",
            Self::AhbClockGatedByAbl => "AHB GATED (SAFE SKIP)",
            Self::ReadOnlyVerified => "RO UFSHCI VERIFIED",
        }
    }
}

/// Post-ABL U0 Runtime Handoff State classification (`SP-74`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsAblHandoffState {
    Unprobed,
    MmioUnmapped,
    DtBaseDisabled,
    GatedByAbl,
    ControllerDisabledHce0,
    InitializedNoLinkOrH8,
    InitializedLinkUp,
}

impl UfsAblHandoffState {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED (NOT EXECUTED)",
            Self::MmioUnmapped => "UNAVAILABLE (MMIO UNMAPPED)",
            Self::DtBaseDisabled => "DT DISABLED (BASE / NO DTBO)",
            Self::GatedByAbl => "GATED BY ABL (GDSC/AHB OFF)",
            Self::ControllerDisabledHce0 => "ABL LEFT HCE=0 (UNINIT)",
            Self::InitializedNoLinkOrH8 => "HCE=1 LINK/DP=0 (UNLINKED/H8)",
            Self::InitializedLinkUp => "ABL INITIALIZED (HCE=1 DP=1)",
        }
    }
}

pub const fn classify_abl_handoff(
    status: UfsProbeStatus,
    caps: UfshciDecodedCaps,
) -> UfsAblHandoffState {
    match status {
        UfsProbeStatus::NotProbed => UfsAblHandoffState::Unprobed,
        UfsProbeStatus::MmioUnmapped => UfsAblHandoffState::MmioUnmapped,
        UfsProbeStatus::DtNodeMissingOrDisabled => UfsAblHandoffState::DtBaseDisabled,
        UfsProbeStatus::PowerDomainGatedByAbl | UfsProbeStatus::AhbClockGatedByAbl => {
            UfsAblHandoffState::GatedByAbl
        }
        UfsProbeStatus::ReadOnlyVerified => {
            if !caps.hce_enabled {
                UfsAblHandoffState::ControllerDisabledHce0
            } else if !caps.device_present {
                UfsAblHandoffState::InitializedNoLinkOrH8
            } else {
                UfsAblHandoffState::InitializedLinkUp
            }
        }
    }
}

/// Fail-closed U0-B classification of ABL/controller queue ownership.
/// Zero-doorbell (`DBR == 0`) NEVER implies IndOS owns or may overwrite existing queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UfsQueueOwnership {
    GatedOrUnprobed,
    ContradictoryState,
    ControllerNotReady,
    FirmwareQueueRetained,
    FirmwareRetainedNoQueues,
    RequestsInFlight,
    TaskMgmtBusy,
    OwnershipNotProven,
    IndOsOwnedActive,
}

impl UfsQueueOwnership {
    pub const fn from_verdict(verdict: UfsOwnershipVerdict) -> Self {
        match verdict {
            UfsOwnershipVerdict::Unverified
            | UfsOwnershipVerdict::IncompleteObservation
            | UfsOwnershipVerdict::StaleObservation
            | UfsOwnershipVerdict::PlatformNotReady => Self::GatedOrUnprobed,
            UfsOwnershipVerdict::ContradictoryRegisters => Self::ContradictoryState,
            UfsOwnershipVerdict::ControllerNotReady => Self::ControllerNotReady,
            UfsOwnershipVerdict::FirmwareQueuesActive => Self::FirmwareQueueRetained,
            UfsOwnershipVerdict::FirmwareRetained => Self::FirmwareRetainedNoQueues,
            UfsOwnershipVerdict::TransferDoorbellBusy => Self::RequestsInFlight,
            UfsOwnershipVerdict::TaskMgmtDoorbellBusy => Self::TaskMgmtBusy,
            UfsOwnershipVerdict::IommuTranslationUnresolved
            | UfsOwnershipVerdict::DmaNotProven
            | UfsOwnershipVerdict::OwnershipUnknown
            | UfsOwnershipVerdict::ControllerReadyUnowned => Self::OwnershipNotProven,
            UfsOwnershipVerdict::OwnedCleanForSetup
            | UfsOwnershipVerdict::OwnedReadyForQueues
            | UfsOwnershipVerdict::OwnedActiveQueues => Self::IndOsOwnedActive,
        }
    }

    pub const fn as_label(self) -> &'static str {
        match self {
            Self::GatedOrUnprobed => "GATED / UNPROBED",
            Self::ContradictoryState => "CONTRADICTORY REGS (HALT)",
            Self::ControllerNotReady => "CTRL NOT READY (RDY=0)",
            Self::FirmwareQueueRetained => "FW QUEUE RETAINED (LOCK)",
            Self::FirmwareRetainedNoQueues => "FW RETAINED (NO TAKEOVER)",
            Self::RequestsInFlight => "IN-FLIGHT CMD (DBR!=0)",
            Self::TaskMgmtBusy => "TM QUEUE BUSY (UTMRL!=0)",
            Self::OwnershipNotProven => "UNOWNED (NO TAKEOVER)",
            Self::IndOsOwnedActive => "INDOS OWNED QUEUE",
        }
    }
}

/// Infers platform controller ownership provenance on `hanoip` without assuming ownership.
/// Under current architecture, ABL retains control or handoff provenance is unknown — never `IndOsExclusiveHandoff`.
pub const fn infer_hanoip_origin(
    hce: u32,
    utrlba: u32,
    utrlbau: u32,
    utrlrsr: u32,
    utmrlba: u32,
    utmrlbau: u32,
    utmrlrsr: u32,
) -> OwnershipOriginHint {
    if (hce & HCE_ENABLE) != 0
        || utrlba != 0
        || utrlbau != 0
        || (utrlrsr & UTRLRSR_EN) != 0
        || utmrlba != 0
        || utmrlbau != 0
        || (utmrlrsr & UTMRLRSR_EN) != 0
    {
        OwnershipOriginHint::FirmwareRetained
    } else {
        OwnershipOriginHint::Unknown
    }
}

/// Builds a pure fail-closed ownership observation from concrete `hanoip` probe/DTB/memory facts.
/// Never synthesizes `IndOsExclusiveHandoff` or boolean bypass claims.
pub const fn build_hanoip_ownership_observation(
    rep: &UfsHanoipReport,
    dma: UfsDmaProvenance,
    observation_fresh: bool,
) -> UfsOwnershipObservation {
    let observation_complete = match rep.status {
        UfsProbeStatus::NotProbed => false,
        UfsProbeStatus::ReadOnlyVerified => rep.reg_cap != 0 && rep.reg_ver != 0,
        _ => true,
    };
    let origin = infer_hanoip_origin(
        rep.reg_hce,
        rep.reg_utrlba,
        rep.reg_utrlbau,
        rep.reg_utrlrsr,
        rep.reg_utmrlba,
        rep.reg_utmrlbau,
        rep.reg_utmrlrsr,
    );
    let provenance =
        build_hanoip_platform_provenance(rep, dma, observation_complete, observation_fresh, origin);
    let (expected_utrl_base, expected_utmrl_base) = match dma {
        UfsDmaProvenance::VerifiedDirectMapArena { arena_phys, .. } => (
            arena_phys.wrapping_add(0),
            arena_phys.wrapping_add(0x400),
        ),
        _ => (0, 0),
    };

    UfsOwnershipObservation {
        provenance,
        expected_utrl_base,
        expected_utmrl_base,
        indos_claimed_hce: false,
        indos_claimed_queues: false,
        cap: rep.reg_cap,
        ver: rep.reg_ver,
        hce: rep.reg_hce,
        hcs: rep.reg_hcs,
        utrlba: rep.reg_utrlba,
        utrlbau: rep.reg_utrlbau,
        utrlrsr: rep.reg_utrlrsr,
        utrldbr: rep.reg_utrldbr,
        utmrlba: rep.reg_utmrlba,
        utmrlbau: rep.reg_utmrlbau,
        utmrlrsr: rep.reg_utmrlrsr,
        utmrldbr: rep.reg_utmrldbr,
    }
}

/// Builds concrete `UfsPlatformProvenance` from `hanoip` probe/DTB/allocator facts.
pub const fn build_hanoip_platform_provenance(
    rep: &UfsHanoipReport,
    dma: UfsDmaProvenance,
    observation_complete: bool,
    observation_fresh: bool,
    origin: OwnershipOriginHint,
) -> UfsPlatformProvenance {
    let dtb = if rep.dt_found && rep.dt_status_ok {
        UfsDtbProvenance::Validated {
            ram_populated: rep.dt_ram_populated,
            dt_source_validated: rep.dt_source_validated,
            hc_mem_base: rep.dt_base,
            hc_mem_size: rep.dt_hc_mem_size,
            phy_ready: rep.dt_phy_found && rep.dt_phy_status_ok,
        }
    } else if matches!(rep.status, UfsProbeStatus::NotProbed) {
        UfsDtbProvenance::Unverified
    } else {
        UfsDtbProvenance::MissingOrDisabled
    };
    let mmio = match rep.status {
        UfsProbeStatus::NotProbed
        | UfsProbeStatus::MmioUnmapped
        | UfsProbeStatus::DtNodeMissingOrDisabled => UfsMmioMappingProvenance::Unmapped,
        _ => UfsMmioMappingProvenance::Mapped {
            mmio_phys: HANOIP_UFS_MEM_BASE,
            aperture_bytes: 0x3000,
        },
    };
    let power_clock = match rep.status {
        UfsProbeStatus::PowerDomainGatedByAbl
        | UfsProbeStatus::AhbClockGatedByAbl
        | UfsProbeStatus::ReadOnlyVerified => UfsPowerClockProvenance::Sampled {
            gdsc_reg: rep.gdsc_reg,
            ahb_cbcr: rep.ahb_cbcr,
            axi_cbcr: rep.axi_cbcr,
            unipro_cbcr: rep.unipro_cbcr,
        },
        _ => UfsPowerClockProvenance::Unprobed,
    };
    let iommu = if !rep.dt_found || !rep.dt_status_ok || !rep.dt_source_validated {
        UfsIommuProvenance::Unknown
    } else if rep.dt_iommus_present {
        UfsIommuProvenance::PresentInDtb
    } else {
        UfsIommuProvenance::AbsentInValidatedDtb {
            hc_iommus_prop_present: false,
        }
    };
    UfsPlatformProvenance {
        observation_complete,
        observation_fresh,
        dtb,
        mmio,
        power_clock,
        iommu,
        dma,
        origin,
    }
}

/// Evaluates whether a discovered GPT partition name is safe for IndOS persistent IndFS storage.
/// Returns `Some(priority)` (0 = highest preference) ONLY for dedicated or scratch partitions;
/// unconditionally denies Slot B Android, firmware, EFS/modem, FBE metadata, and userdata volumes.
pub fn persistent_partition_priority(name: &str) -> Option<u8> {
    if name == "indos_persist" || name == "indos" {
        Some(0)
    } else if name == "kpan" {
        Some(1)
    } else if name.starts_with("last_parti") {
        Some(2)
    } else {
        None
    }
}

/// Evaluates `hanoip` probe report through the shared pure fail-closed ownership guard.
pub const fn classify_hanoip_report_ownership(
    rep: &UfsHanoipReport,
    observation_fresh: bool,
) -> (UfsOwnershipVerdict, UfsQueueOwnership) {
    let obs = build_hanoip_ownership_observation(rep, UfsDmaProvenance::Unproven, observation_fresh);
    let verdict = evaluate_ufs_ownership(&obs);
    (verdict, UfsQueueOwnership::from_verdict(verdict))
}

/// Pure decoder for JEDEC `UFSHCI_CAP` / `VER` / `HCS` / `HCE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UfshciDecodedCaps {
    pub transfer_slots: u8,
    pub task_mgmt_slots: u8,
    pub supports_64bit_dma: bool,
    pub crypto_supported: bool,
    pub auto_hibernate: bool,
    pub ufs_major: u16,
    pub ufs_minor: u16,
    pub device_present: bool,
    pub utrl_ready: bool,
    pub utmrl_ready: bool,
    pub uic_cmd_ready: bool,
    pub upmcrs: u8,
    pub hce_enabled: bool,
    pub crypto_general_en: bool,
}

pub const fn decode_ufshci_regs(cap: u32, ver: u32, hcs: u32, hce: u32) -> UfshciDecodedCaps {
    UfshciDecodedCaps {
        transfer_slots: ((cap & 0x1F) + 1) as u8,
        task_mgmt_slots: (((cap >> 16) & 0x07) + 1) as u8,
        supports_64bit_dma: (cap & (1 << 24)) != 0,
        crypto_supported: (cap & (1 << 28)) != 0,
        auto_hibernate: (cap & (1 << 23)) != 0,
        ufs_major: ((ver >> 8) & 0xFF) as u16,
        ufs_minor: ((ver >> 4) & 0x0F) as u16,
        device_present: (hcs & (1 << 0)) != 0,
        utrl_ready: (hcs & (1 << 1)) != 0,
        utmrl_ready: (hcs & (1 << 2)) != 0,
        uic_cmd_ready: (hcs & (1 << 3)) != 0,
        upmcrs: ((hcs >> 8) & 0x07) as u8,
        hce_enabled: (hce & (1 << 0)) != 0,
        crypto_general_en: (hce & (1 << 1)) != 0,
    }
}

/// SP-74 + SP-75 Live Hardware & Resilience Verification Report.
#[derive(Debug, Clone, Copy)]
pub struct UfsHanoipReport {
    pub status: UfsProbeStatus,
    pub handoff_state: UfsAblHandoffState,
    pub ownership_verdict: UfsOwnershipVerdict,
    pub queue_ownership: UfsQueueOwnership,
    pub dt_found: bool,
    pub dt_status_ok: bool,
    pub dt_ram_populated: bool,
    pub dt_source_validated: bool,
    pub dt_base: u64,
    pub dt_hc_mem_size: u64,
    pub dt_irq: u32,
    pub dt_runtime_dtbo_merged: bool,
    pub dt_phy_found: bool,
    pub dt_phy_status_ok: bool,
    pub dt_phy_has_compat: bool,
    pub dt_ice_found: bool,
    pub dt_ice_status_ok: bool,
    pub dt_iommus_present: bool,
    pub dt_vcc_supply: bool,
    pub dt_vccq2_supply: bool,
    pub dt_vdd_hba_supply: bool,
    pub dt_bootargs_ufshc: bool,
    pub dt_bootargs_dtbo_idx: i16,
    pub gdsc_reg: u32,
    pub bcr_reg: u32,
    pub gdsc_pwr_on: bool,
    pub ahb_cbcr: u32,
    pub ahb_clk_on: bool,
    pub axi_cbcr: u32,
    pub unipro_cbcr: u32,
    pub ice_cbcr: u32,
    pub aux_cbcr: u32,
    pub tx_sym_cbcr: u32,
    pub rx_sym_cbcr: u32,
    pub aggre_axi_cbcr: u32,
    pub clkref_cbcr: u32,
    pub ufs_clk_mask: u16,
    pub tlmm_reset_ctl: u32,
    pub tlmm_reset_io: u32,
    pub tlmm_reset_high: bool,
    pub reg_cap: u32,
    pub reg_ver: u32,
    pub reg_hcpid: u32,
    pub reg_hcmid: u32,
    pub reg_is: u32,
    pub reg_ie: u32,
    pub reg_hcs: u32,
    pub reg_hce: u32,
    pub reg_uecpa: u32,
    pub reg_uecdl: u32,
    pub reg_uecn: u32,
    pub reg_uect: u32,
    pub reg_uecdme: u32,
    pub reg_utrlba: u32,
    pub reg_utrlbau: u32,
    pub reg_utrldbr: u32,
    pub utrlcnr_supported: bool,
    pub reg_utrlcnr: u32,
    pub reg_utrlrsr: u32,
    pub reg_utmrlba: u32,
    pub reg_utmrlbau: u32,
    pub reg_utmrldbr: u32,
    pub reg_utmrlrsr: u32,
    pub reg_vs_sys1clk_1us: u32,
    pub reg_vs_cfg1: u32,
    pub reg_vs_dbg: u32,
    pub caps: UfshciDecodedCaps,
    // U0-B DMA address & runtime memory resolution
    pub utrl_resolution: DmaAddressResolution,
    pub utmrl_resolution: DmaAddressResolution,
    pub alloc_window_base: u64,
    pub alloc_window_size: u64,
    pub safe_ceiling: u64,
    pub dtb_addr: u64,
    pub dtb_size: u64,
    pub dtb_ram_banks: [DtbRamBank; 16],
    pub dtb_ram_bank_count: u8,
    pub dtb_reserved_count: u8,
    pub dtb_memreserve_count: u8,
    // SP-75 Resilience & IndFS checks
    pub write_guard_active: bool,
    pub blocked_write_attempts: u32,
    pub physical_writes_issued: u32,
    pub indfs_format_ok: bool,
    pub indfs_wal_ok: bool,
    pub indfs_fsck_replayed: usize,
    pub indfs_fsck_discarded: usize,
    pub indfs_crc_tamper_caught: bool,
    pub sp74_passed: bool,
    pub sp75_passed: bool,
    // Persistent GPT-scoped IndOS UFS storage state
    pub persistent_rw_active: bool,
    pub persistent_lun: u8,
    pub persistent_part_start_lba: u64,
    pub persistent_part_blocks: u64,
    pub persistent_part_name: [u8; 36],
    pub persistent_part_name_len: usize,
    pub persistent_writes_issued: u32,
    pub persistent_syncs_issued: u32,
    pub persistent_stage_note: &'static str,
}

impl UfsHanoipReport {
    pub const fn empty() -> Self {
        Self {
            status: UfsProbeStatus::NotProbed,
            handoff_state: UfsAblHandoffState::Unprobed,
            ownership_verdict: UfsOwnershipVerdict::Unverified,
            queue_ownership: UfsQueueOwnership::GatedOrUnprobed,
            dt_found: false,
            dt_status_ok: false,
            dt_ram_populated: false,
            dt_source_validated: false,
            dt_base: 0,
            dt_hc_mem_size: 0,
            dt_irq: 0,
            dt_runtime_dtbo_merged: false,
            dt_phy_found: false,
            dt_phy_status_ok: false,
            dt_phy_has_compat: false,
            dt_ice_found: false,
            dt_ice_status_ok: false,
            dt_iommus_present: false,
            dt_vcc_supply: false,
            dt_vccq2_supply: false,
            dt_vdd_hba_supply: false,
            dt_bootargs_ufshc: false,
            dt_bootargs_dtbo_idx: -1,
            gdsc_reg: 0,
            bcr_reg: 0,
            gdsc_pwr_on: false,
            ahb_cbcr: 0,
            ahb_clk_on: false,
            axi_cbcr: 0,
            unipro_cbcr: 0,
            ice_cbcr: 0,
            aux_cbcr: 0,
            tx_sym_cbcr: 0,
            rx_sym_cbcr: 0,
            aggre_axi_cbcr: 0,
            clkref_cbcr: 0,
            ufs_clk_mask: 0,
            tlmm_reset_ctl: 0,
            tlmm_reset_io: 0,
            tlmm_reset_high: false,
            reg_cap: 0,
            reg_ver: 0,
            reg_hcpid: 0,
            reg_hcmid: 0,
            reg_is: 0,
            reg_ie: 0,
            reg_hcs: 0,
            reg_hce: 0,
            reg_uecpa: 0,
            reg_uecdl: 0,
            reg_uecn: 0,
            reg_uect: 0,
            reg_uecdme: 0,
            reg_utrlba: 0,
            reg_utrlbau: 0,
            reg_utrldbr: 0,
            utrlcnr_supported: false,
            reg_utrlcnr: 0,
            reg_utrlrsr: 0,
            reg_utmrlba: 0,
            reg_utmrlbau: 0,
            reg_utmrldbr: 0,
            reg_utmrlrsr: 0,
            reg_vs_sys1clk_1us: 0,
            reg_vs_cfg1: 0,
            reg_vs_dbg: 0,
            caps: decode_ufshci_regs(0, 0, 0, 0),
            utrl_resolution: DmaAddressResolution::empty(),
            utmrl_resolution: DmaAddressResolution::empty(),
            alloc_window_base: 0,
            alloc_window_size: 0,
            safe_ceiling: 0,
            dtb_addr: 0,
            dtb_size: 0,
            dtb_ram_banks: [DtbRamBank::empty(); 16],
            dtb_ram_bank_count: 0,
            dtb_reserved_count: 0,
            dtb_memreserve_count: 0,
            write_guard_active: true,
            blocked_write_attempts: 0,
            physical_writes_issued: 0,
            indfs_format_ok: false,
            indfs_wal_ok: false,
            indfs_fsck_replayed: 0,
            indfs_fsck_discarded: 0,
            indfs_crc_tamper_caught: false,
            sp74_passed: false,
            sp75_passed: false,
            persistent_rw_active: false,
            persistent_lun: 0,
            persistent_part_start_lba: 0,
            persistent_part_blocks: 0,
            persistent_part_name: [0u8; 36],
            persistent_part_name_len: 0,
            persistent_writes_issued: 0,
            persistent_syncs_issued: 0,
            persistent_stage_note: "UNPROBED",
        }
    }

    pub const fn bootloader_left_ufs_initialized(&self) -> bool {
        matches!(self.handoff_state, UfsAblHandoffState::InitializedLinkUp)
    }

    pub const fn utrl_addr64(&self) -> u64 {
        ((self.reg_utrlbau as u64) << 32) | (self.reg_utrlba as u64)
    }

    pub const fn utmrl_addr64(&self) -> u64 {
        ((self.reg_utmrlbau as u64) << 32) | (self.reg_utmrlba as u64)
    }

    pub const fn completion_mode_label(&self) -> &'static str {
        if !matches!(self.status, UfsProbeStatus::ReadOnlyVerified) {
            "UNPROBED"
        } else if self.utrlcnr_supported {
            "UFSHCI>=3.0: IS+DBR+CNR"
        } else {
            "UFSHCI 2.1: IS.UTRCS+DBR"
        }
    }
}

/// Hardware write-boundary guard (`Rule N-06` / `INV-UFS-JRN-003`) ensuring RAM boots never
/// issue SCSI WRITE/ERASE/UNMAP to Moto G60's physical UFS flash LUNs.
pub struct UfsReadOnlyWriteGuard {
    pub write_protected: bool,
    pub blocked_writes: u32,
    pub physical_writes: u32,
}

impl UfsReadOnlyWriteGuard {
    pub const fn new_read_only() -> Self {
        Self {
            write_protected: true,
            blocked_writes: 0,
            physical_writes: 0,
        }
    }

    pub fn try_write_lba(&mut self, lba: u64, data: &[u8]) -> Result<(), &'static str> {
        let _ = (lba, data);
        if self.write_protected {
            self.blocked_writes = self.blocked_writes.saturating_add(1);
            return Err("EROFS: Physical UFS LUN writes blocked by Rule N-06 / INV-UFS-JRN-003");
        }
        Err("EROFS: Unbound physical LUN target")
    }
}

pub const MAX_UFS_LUNS: usize = 8;
pub const MAX_GPT_INVENTORY_PARTS: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct UfsLunInfo {
    pub lun: u8,
    pub enabled: bool,
    pub unit_ready: bool,
    pub write_protected: bool,
    pub block_size: u32,
    pub block_count: u64,
    pub total_bytes: u64,
    pub gpt_primary_valid: bool,
    pub gpt_backup_valid: bool,
    pub gpt_array_crc_ok: bool,
    pub gpt_overlap_detected: bool,
    pub partition_count: u16,
}

impl UfsLunInfo {
    pub const fn empty(lun: u8) -> Self {
        Self {
            lun,
            enabled: false,
            unit_ready: false,
            write_protected: false,
            block_size: 0,
            block_count: 0,
            total_bytes: 0,
            gpt_primary_valid: false,
            gpt_backup_valid: false,
            gpt_array_crc_ok: false,
            gpt_overlap_detected: false,
            partition_count: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GptPartitionRecord {
    pub lun: u8,
    pub first_lba: u64,
    pub last_lba: u64,
    pub block_count: u64,
    pub type_guid: [u8; 16],
    pub name_ascii: [u8; 36],
    pub name_len: u8,
    pub writable_allowlisted: bool,
}

impl GptPartitionRecord {
    pub const fn empty() -> Self {
        Self {
            lun: 0,
            first_lba: 0,
            last_lba: 0,
            block_count: 0,
            type_guid: [0u8; 16],
            name_ascii: [0u8; 36],
            name_len: 0,
            writable_allowlisted: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UfsFullInventoryReport {
    pub initialized: bool,
    pub controller_ready: bool,
    pub link_up: bool,
    pub tx_lanes: u32,
    pub rx_lanes: u32,
    pub tx_gear: u32,
    pub rx_gear: u32,
    pub pwr_mode: u32,
    pub device_desc: Option<UfsDeviceDescriptor>,
    pub geometry_desc: Option<UfsGeometryDescriptor>,
    pub health_desc: Option<UfsHealthDescriptor>,
    pub geometry_raw_bytes: u64,
    pub total_lun_bytes: u64,
    pub luns: [UfsLunInfo; MAX_UFS_LUNS],
    pub partition_count: usize,
    pub partitions: [GptPartitionRecord; MAX_GPT_INVENTORY_PARTS],
}

impl UfsFullInventoryReport {
    pub const fn empty() -> Self {
        Self {
            initialized: false,
            controller_ready: false,
            link_up: false,
            tx_lanes: 0,
            rx_lanes: 0,
            tx_gear: 0,
            rx_gear: 0,
            pwr_mode: 0,
            device_desc: None,
            geometry_desc: None,
            health_desc: None,
            geometry_raw_bytes: 0,
            total_lun_bytes: 0,
            luns: [
                UfsLunInfo::empty(0),
                UfsLunInfo::empty(1),
                UfsLunInfo::empty(2),
                UfsLunInfo::empty(3),
                UfsLunInfo::empty(4),
                UfsLunInfo::empty(5),
                UfsLunInfo::empty(6),
                UfsLunInfo::empty(7),
            ],
            partition_count: 0,
            partitions: [GptPartitionRecord::empty(); MAX_GPT_INVENTORY_PARTS],
        }
    }
}

#[cfg(not(test))]
pub static mut UFS_REPORT: UfsHanoipReport = UfsHanoipReport::empty();
#[cfg(not(test))]
pub static mut UFS_FULL_INVENTORY: UfsFullInventoryReport = UfsFullInventoryReport::empty();

#[cfg(not(test))]
pub fn ufs_report() -> UfsHanoipReport {
    unsafe { UFS_REPORT }
}

#[cfg(not(test))]
pub fn ufs_full_inventory() -> UfsFullInventoryReport {
    unsafe { UFS_FULL_INVENTORY }
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_write(phys: usize, val: u32) {
    core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
    core::arch::asm!("dsb sy", options(nostack, preserves_flags));
}

#[cfg(not(test))]
fn try_enable_hanoip_ufs_power_and_clocks() {
    if !HANOIP_UFS_MMIO_MAPPED.load(Ordering::Acquire) {
        return;
    }
    unsafe {
        let mut gdsc = mmio_read(GCC_UFS_PHY_GDSC);
        if !gdsc_is_powered(gdsc) {
            mmio_write(GCC_UFS_PHY_GDSC, gdsc & !GCC_GDSCR_SW_COLLAPSE_BIT);
            for i in 0..5000usize {
                if (i & 0x3F) == 0 {
                    super::qcom_watchdog::pet();
                }
                gdsc = mmio_read(GCC_UFS_PHY_GDSC);
                if gdsc_is_powered(gdsc) {
                    break;
                }
            }
        }
        let clks = [
            GCC_UFS_PHY_AHB_CBCR,
            GCC_UFS_PHY_AXI_CBCR,
            GCC_UFS_PHY_UNIPRO_CORE_CBCR,
            GCC_UFS_PHY_ICE_CORE_CBCR,
            GCC_UFS_PHY_AUX_CBCR,
            GCC_UFS_PHY_TX_SYMBOL_0_CBCR,
            GCC_UFS_PHY_RX_SYMBOL_0_CBCR,
        ];
        for addr in clks {
            let v = mmio_read(addr);
            if !cbcr_is_active(v) {
                mmio_write(addr, v | GCC_CBCR_CLK_ENABLE_BIT);
            }
        }
        if HANOIP_UFS_EXTRA_GCC_MAPPED.load(Ordering::Acquire) {
            for addr in [GCC_AGGRE_UFS_PHY_AXI_CBCR, GCC_UFS_MEM_CLKREF_CBCR] {
                let v = mmio_read(addr);
                if !cbcr_is_active(v) {
                    mmio_write(addr, v | GCC_CBCR_CLK_ENABLE_BIT);
                }
            }
        }
    }
}

/// Execute SP-74 (clock-gated read-only UFSHCI probe) and SP-75 (write-guard + IndFS WAL/fsck).
#[cfg(not(test))]
pub fn probe_ufs_and_resilience() -> UfsHanoipReport {
    use crate::fs::block::CRASH_BLOCK_DEVICE;
    use crate::fs::fsck::Fsck;
    use crate::fs::indfs::{IndFs, SUPERBLOCK_BLOCK_NUM};
    use crate::fs::journal::{JournalRecord, OP_WRITE_BLOCK};

    let mut rep = UfsHanoipReport::empty();

    // 1. Discover ufshc@1d84000, ufsphy_mem@1d87000, ufsice@1d90000, & bootargs from live DTB
    {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        let u = &inv.dtb.ufs;
        rep.dt_found = u.hc_found;
        rep.dt_status_ok = u.hc_status_ok;
        rep.dt_ram_populated = inv.dtb.ram_status == RamDiscoveryStatus::Populated;
        rep.dt_source_validated = inv.memory_source == crate::mm::MemoryDiscoverySource::DtbValidated;
        rep.dt_base = u.hc_mem_base;
        rep.dt_hc_mem_size = u.hc_mem_size;
        rep.dt_irq = u.hc_irq_spi;
        rep.dt_runtime_dtbo_merged = u.is_runtime_dtbo_merged();
        rep.dt_phy_found = u.phy_found;
        rep.dt_phy_status_ok = u.phy_status_ok;
        rep.dt_phy_has_compat = u.phy_has_compat;
        rep.dt_ice_found = u.ice_found;
        rep.dt_ice_status_ok = u.ice_status_ok;
        rep.dt_iommus_present = u.hc_iommus_present;
        rep.dt_vcc_supply = u.hc_vcc_supply;
        rep.dt_vccq2_supply = u.hc_vccq2_supply;
        rep.dt_vdd_hba_supply = u.hc_vdd_hba_supply;
        rep.dt_bootargs_ufshc = u.bootargs_bootdevice_ufshc;
        rep.dt_bootargs_dtbo_idx = u.bootargs_dtbo_idx;
        rep.alloc_window_base = inv.allocator_window_base as u64;
        rep.alloc_window_size = inv.allocator_window_size as u64;
        rep.safe_ceiling = inv.unreserved_safe_ceiling as u64;
        rep.dtb_addr = inv.dtb_addr as u64;
        rep.dtb_size = inv.dtb_size as u64;
        rep.dtb_ram_bank_count = inv.dtb.ram_bank_count.min(16) as u8;
        let mut bi = 0;
        while bi < rep.dtb_ram_bank_count as usize {
            rep.dtb_ram_banks[bi] = inv.dtb.ram_banks[bi];
            bi += 1;
        }
        rep.dtb_reserved_count = inv.dtb.reserved_count.min(255) as u8;
        rep.dtb_memreserve_count = inv.dtb.memreserve_count.min(255) as u8;
    }

    if !rep.dt_found || !rep.dt_status_ok {
        rep.status = UfsProbeStatus::DtNodeMissingOrDisabled;
    } else if !HANOIP_UFS_MMIO_MAPPED.load(Ordering::Acquire) {
        rep.status = UfsProbeStatus::MmioUnmapped;
    } else {
        // 2. Inspect GCC UFS PHY BCR/GDSC/CBCR clocks & TLMM reset BEFORE touching 0x01D8_4000
        unsafe {
            rep.bcr_reg = mmio_read(GCC_UFS_PHY_BCR);
            rep.gdsc_reg = mmio_read(GCC_UFS_PHY_GDSC);
            rep.ahb_cbcr = mmio_read(GCC_UFS_PHY_AHB_CBCR);
            rep.tx_sym_cbcr = mmio_read(GCC_UFS_PHY_TX_SYMBOL_0_CBCR);
            rep.rx_sym_cbcr = mmio_read(GCC_UFS_PHY_RX_SYMBOL_0_CBCR);
            rep.axi_cbcr = mmio_read(GCC_UFS_PHY_AXI_CBCR);
            rep.unipro_cbcr = mmio_read(GCC_UFS_PHY_UNIPRO_CORE_CBCR);
            rep.ice_cbcr = mmio_read(GCC_UFS_PHY_ICE_CORE_CBCR);
            rep.aux_cbcr = mmio_read(GCC_UFS_PHY_AUX_CBCR);
            if HANOIP_UFS_EXTRA_GCC_MAPPED.load(Ordering::Acquire) {
                rep.aggre_axi_cbcr = mmio_read(GCC_AGGRE_UFS_PHY_AXI_CBCR);
                rep.clkref_cbcr = mmio_read(GCC_UFS_MEM_CLKREF_CBCR);
            }
            rep.tlmm_reset_ctl = mmio_read(TLMM_UFS_RESET_CTL);
            rep.tlmm_reset_io = mmio_read(TLMM_UFS_RESET_IO);
            rep.tlmm_reset_high =
                (rep.tlmm_reset_io & (1 << 1)) != 0 || (rep.tlmm_reset_io & (1 << 0)) != 0;
        }
        rep.ufs_clk_mask = encode_ufs_clk_mask(
            rep.ahb_cbcr,
            rep.axi_cbcr,
            rep.unipro_cbcr,
            rep.ice_cbcr,
            rep.aux_cbcr,
            rep.tx_sym_cbcr,
            rep.rx_sym_cbcr,
            rep.aggre_axi_cbcr,
            rep.clkref_cbcr,
        );
        rep.gdsc_pwr_on = gdsc_is_powered(rep.gdsc_reg);
        rep.ahb_clk_on = cbcr_is_active(rep.ahb_cbcr);

        if !rep.gdsc_pwr_on {
            rep.status = UfsProbeStatus::PowerDomainGatedByAbl;
        } else if !rep.ahb_clk_on {
            rep.status = UfsProbeStatus::AhbClockGatedByAbl;
        } else {
            // Strictly read-only U0 post-ABL UFSHCI handoff inspection (0 writes).
            unsafe {
                rep.reg_cap = mmio_read(HANOIP_UFS_MEM_BASE + REG_CAP);
                rep.reg_ver = mmio_read(HANOIP_UFS_MEM_BASE + REG_VER);
                rep.utrlcnr_supported = ufshci_supports_utrlcnr(rep.reg_ver);
                rep.reg_hcpid = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCPID);
                rep.reg_hcmid = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCMID);
                rep.reg_is = mmio_read(HANOIP_UFS_MEM_BASE + REG_IS);
                rep.reg_ie = mmio_read(HANOIP_UFS_MEM_BASE + REG_IE);
                rep.reg_hcs = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCS);
                rep.reg_hce = mmio_read(HANOIP_UFS_MEM_BASE + REG_HCE);
                rep.reg_uecpa = mmio_read(HANOIP_UFS_MEM_BASE + REG_UECPA);
                rep.reg_uecdl = mmio_read(HANOIP_UFS_MEM_BASE + REG_UECDL);
                rep.reg_uecn = mmio_read(HANOIP_UFS_MEM_BASE + REG_UECN);
                rep.reg_uect = mmio_read(HANOIP_UFS_MEM_BASE + REG_UECT);
                rep.reg_uecdme = mmio_read(HANOIP_UFS_MEM_BASE + REG_UECDME);
                rep.reg_utrlba = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLBA);
                rep.reg_utrlbau = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLBAU);
                rep.reg_utrldbr = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLDBR);
                if rep.utrlcnr_supported {
                    rep.reg_utrlcnr = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLCNR);
                }
                rep.reg_utrlrsr = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTRLRSR);
                rep.reg_utmrlba = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTMRLBA);
                rep.reg_utmrlbau = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTMRLBAU);
                rep.reg_utmrldbr = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTMRLDBR);
                rep.reg_utmrlrsr = mmio_read(HANOIP_UFS_MEM_BASE + REG_UTMRLRSR);
                rep.reg_vs_sys1clk_1us = mmio_read(HANOIP_UFS_MEM_BASE + REG_VS_UFS_SYS1CLK_1US);
                rep.reg_vs_cfg1 = mmio_read(HANOIP_UFS_MEM_BASE + REG_VS_UFS_CFG1);
                rep.reg_vs_dbg = mmio_read(HANOIP_UFS_MEM_BASE + REG_VS_UFS_DBG);
            }
            rep.caps = decode_ufshci_regs(rep.reg_cap, rep.reg_ver, rep.reg_hcs, rep.reg_hce);
            rep.status = UfsProbeStatus::ReadOnlyVerified;
            {
                let inv = crate::mm::HARDWARE_INVENTORY.lock();
                let direct_map_limit = inv.direct_map_dram_end as u64;
                rep.utrl_resolution = inv.dtb.resolve_dma_address(
                    rep.utrl_addr64(),
                    (rep.caps.transfer_slots as u64).saturating_mul(32),
                    rep.alloc_window_base,
                    rep.alloc_window_size,
                    direct_map_limit,
                    rep.dt_iommus_present,
                );
                rep.utmrl_resolution = inv.dtb.resolve_dma_address(
                    rep.utmrl_addr64(),
                    (rep.caps.task_mgmt_slots as u64).saturating_mul(80),
                    rep.alloc_window_base,
                    rep.alloc_window_size,
                    direct_map_limit,
                    rep.dt_iommus_present,
                );
            }
        }
    }

    rep.handoff_state = classify_abl_handoff(rep.status, rep.caps);
    let (ownership_verdict, queue_ownership) = classify_hanoip_report_ownership(&rep, true);
    rep.ownership_verdict = ownership_verdict;
    rep.queue_ownership = queue_ownership;

    // SP-74 hardware probe passes ONLY when DT runtime node is active, GDSC/AHB clocks are live,
    // and UFSHCI registers prove host enable + device presence.
    rep.sp74_passed = rep.dt_found
        && rep.dt_status_ok
        && rep.status == UfsProbeStatus::ReadOnlyVerified
        && rep.caps.hce_enabled
        && rep.caps.device_present;

    // 3. SP-75: Enforce Write-Guard (INV-UFS-JRN-003) + IndFS WAL/Crash-Recovery Verification
    let mut guard = UfsReadOnlyWriteGuard::new_read_only();
    let sample = [0xA5u8; BLOCK_SIZE];
    let guard_blocked = guard.try_write_lba(0, &sample).is_err();
    rep.write_guard_active = guard.write_protected && guard_blocked;
    rep.blocked_write_attempts = guard.blocked_writes;
    rep.physical_writes_issued = guard.physical_writes;

    {
        let mut dev = CRASH_BLOCK_DEVICE.lock();
        if let Ok(mut fs) = IndFs::format(&mut dev) {
            rep.indfs_format_ok = true;
            if let Ok(ino) = fs.create_file(&mut dev, "boot_why") {
                let msg = b"SP75-UFS-WAL-CHECK";
                if fs.write_file(&mut dev, ino, 0, msg).is_ok() {
                    let mut rbuf = [0u8; 32];
                    if let Ok(n) = fs.read_file(&dev, ino, 0, &mut rbuf) {
                        rep.indfs_wal_ok = n == msg.len() && &rbuf[..n] == msg;
                    }
                    // Simulate bitrot & confirm CRC32C tamper detection (INV-FS-001)
                    let data_blk = fs.inodes[(ino - 1) as usize].block_num;
                    let _ = dev.corrupt_byte(data_blk, 4);
                    rep.indfs_crc_tamper_caught = fs.read_file(&dev, ino, 0, &mut rbuf).is_err();
                }
            }
            // Simulate power-loss unclean unmount + uncommitted WAL entry -> verify Fsck replay
            if let Ok(mut fs2) = IndFs::format(&mut dev) {
                let _ = fs2.create_file(&mut dev, "jrn_test");
                // Mark dirty cleanly then inject committed + uncommitted WAL records
                fs2.sb.clean_unmount = 0;
                fs2.sb.crc32c = fs2.sb.compute_checksum();
                let mut sb_buf = [0u8; BLOCK_SIZE];
                fs2.sb.serialize(&mut sb_buf);
                let _ = dev.write_block(SUPERBLOCK_BLOCK_NUM, &sb_buf);
                let _ = fs2.journal.log_op(&mut dev, OP_WRITE_BLOCK, 15, b"COMMITTED-OK");
                let _ = fs2.journal.commit(&mut dev);
                // Uncommitted record with next sequence number
                let uncomm = JournalRecord::new(999, OP_WRITE_BLOCK, 16, b"INFLIGHT-DROP");
                let mut jblk = [0u8; BLOCK_SIZE];
                uncomm.serialize(&mut jblk);
                let _ = dev.write_block(fs2.journal.start_block + 2, &jblk);

                if let Ok(frep) = Fsck::check_and_recover(&mut dev) {
                    rep.indfs_fsck_replayed = frep.replayed_transactions;
                    rep.indfs_fsck_discarded = frep.discarded_transactions;
                }
            }
        }
    }

    rep.sp75_passed = rep.write_guard_active
        && rep.physical_writes_issued == 0
        && rep.indfs_format_ok
        && rep.indfs_wal_ok
        && rep.indfs_crc_tamper_caught
        && rep.indfs_fsck_replayed >= 1
        && rep.indfs_fsck_discarded >= 1;

    unsafe { UFS_REPORT = rep; }
    rep
}

/// Moto G60 (`hanoip`) Native UFS Block Device (`SP-74` / `SP-75` + Persistent IndFS Partition).
///
/// Implements `crate::fs::block::BlockDevice` either in strict read-only fail-closed mode OR
/// after acquiring quiesced controller ownership and bounding all I/O to a verified GPT
/// partition (`indos_persist`, `kpan`, or `last_parti*`).
pub struct UfsHanoipBlockDevice {
    pub guard: UfsReadOnlyWriteGuard,
    pub lun: u8,
    pub capacity: Option<UfsCapacityInfo>,
    pub part_start_lba: u64,
    pub part_block_count: u64,
    pub part_name: [u8; 36],
    pub part_name_len: usize,
    pub persistent_rw_enabled: bool,
    pub successful_writes: u32,
    ownership_verdict: UfsOwnershipVerdict,
    #[cfg(not(test))]
    ctrl_dma_phys: u64,
    #[cfg(not(test))]
    ctrl: crate::sync::Spinlock<Option<UfshciController<PhysDirectUfsBus>>>,
}

#[cfg(not(test))]
pub static UFS_HANOIP_PERSIST_DEVICE: crate::sync::Spinlock<UfsHanoipBlockDevice> =
    crate::sync::Spinlock::new_ranked(
        UfsHanoipBlockDevice::new_read_only(),
        crate::sync::LockRank::Storage,
        false,
    );

impl UfsHanoipBlockDevice {
    pub const fn new_read_only() -> Self {
        Self {
            guard: UfsReadOnlyWriteGuard::new_read_only(),
            lun: 0,
            capacity: None,
            part_start_lba: 0,
            part_block_count: 0,
            part_name: [0u8; 36],
            part_name_len: 0,
            persistent_rw_enabled: false,
            successful_writes: 0,
            ownership_verdict: UfsOwnershipVerdict::Unverified,
            #[cfg(not(test))]
            ctrl_dma_phys: 0,
            #[cfg(not(test))]
            ctrl: crate::sync::Spinlock::new(None),
        }
    }

    #[inline]
    pub const fn ownership_verdict(&self) -> UfsOwnershipVerdict {
        self.ownership_verdict
    }

    #[inline]
    pub const fn translate_partition_lba(&self, rel_block_idx: u64) -> Result<u32, &'static str> {
        if self.persistent_rw_enabled {
            if rel_block_idx >= self.part_block_count {
                return Err("EINVAL: Partition block index out of bounds");
            }
            let Some(abs_lba) = self.part_start_lba.checked_add(rel_block_idx) else {
                return Err("EINVAL: UFS partition LBA overflow");
            };
            if abs_lba > (u32::MAX as u64) {
                return Err("EINVAL: UFS LBA exceeds 32-bit CDB");
            }
            Ok(abs_lba as u32)
        } else {
            let Some(cap) = self.capacity else {
                return Err("ENODEV: Hanoip UFS controller not initialized");
            };
            if rel_block_idx >= cap.block_count || rel_block_idx > (u32::MAX as u64) {
                return Err("EINVAL: UFS LBA out of bounds");
            }
            Ok(rel_block_idx as u32)
        }
    }

    /// Initializes shared read-only quiesced UFSHCI controller ownership without arming writes.
    /// Decouples stock `bt_firmware`/`modem` RO partition reads from RW persistence mounting.
    #[cfg(not(test))]
    pub fn ensure_ro_controller_initialized(&mut self) -> Result<UfsHanoipReport, UfsError> {
        if self.ctrl.lock().is_some() {
            return Ok(unsafe { UFS_REPORT });
        }
        if !HANOIP_UFS_MMIO_MAPPED.load(Ordering::Acquire) {
            self.ownership_verdict = UfsOwnershipVerdict::PlatformNotReady;
            unsafe {
                UFS_REPORT.persistent_stage_note = "MMIO UNMAPPED";
            }
            return Err(UfsError::UnmappedMmio);
        }

        super::qcom_watchdog::pet();
        let mut rep = probe_ufs_and_resilience();
        if !rep.sp74_passed {
            try_enable_hanoip_ufs_power_and_clocks();
            rep = probe_ufs_and_resilience();
        }
        if !rep.sp74_passed {
            self.ownership_verdict = rep.ownership_verdict;
            rep.persistent_stage_note = match rep.status {
                UfsProbeStatus::DtNodeMissingOrDisabled => "DTB NODE MISSING/DISABLED",
                UfsProbeStatus::PowerDomainGatedByAbl => "UFS GDSC POWER GATED",
                UfsProbeStatus::AhbClockGatedByAbl => "UFS AHB CLK GATED",
                _ => "SP74 PROBE INCOMPLETE",
            };
            unsafe {
                UFS_REPORT = rep;
            }
            return Err(UfsError::ClockGated);
        }

        super::qcom_watchdog::pet();
        let dma_frame = crate::mm::FRAME_ALLOCATOR
            .lock()
            .alloc_frame()
            .map_err(|_| {
                rep.persistent_stage_note = "DMA ALLOC FAILED";
                unsafe {
                    UFS_REPORT = rep;
                }
                UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven)
            })?;
        let dma_phys = dma_frame.addr() as u64;

        let dma_prov = {
            let inv = crate::mm::HARDWARE_INVENTORY.lock();
            let direct_map_end = inv.direct_map_dram_end as u64;
            let res = inv.dtb.resolve_dma_address(
                dma_phys,
                crate::mm::PAGE_SIZE as u64,
                inv.allocator_window_base as u64,
                inv.allocator_window_size as u64,
                direct_map_end,
                rep.dt_iommus_present,
            );
            if !res.in_ram_bank || !res.in_frame_allocator || res.in_reserved || !res.aligned_1k {
                UfsDmaProvenance::RejectedUnsafe
            } else {
                UfsDmaProvenance::VerifiedDirectMapArena {
                    arena_phys: dma_phys,
                    arena_bytes: crate::mm::PAGE_SIZE,
                    ram_bank_base: res.ram_bank.base,
                    ram_bank_size: res.ram_bank.size,
                    allocator_base: inv.allocator_window_base as u64,
                    allocator_size: inv.allocator_window_size as u64,
                    direct_map_end,
                    overlaps_reserved_count: if res.in_reserved { 1 } else { 0 },
                }
            }
        };

        if matches!(dma_prov, UfsDmaProvenance::RejectedUnsafe) {
            let _ = crate::mm::FRAME_ALLOCATOR.lock().free_frame(dma_frame);
            self.ownership_verdict = UfsOwnershipVerdict::DmaNotProven;
            rep.persistent_stage_note = "DMA OUTSIDE SAFE WINDOW";
            unsafe {
                UFS_REPORT = rep;
            }
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::DmaNotProven));
        }

        unsafe {
            core::ptr::write_bytes(
                (crate::mm::PHYS_DIRECT_MAP + dma_phys as usize) as *mut u8,
                0,
                crate::mm::PAGE_SIZE,
            );
        }

        let prov = build_hanoip_platform_provenance(
            &rep,
            dma_prov,
            true,
            true,
            OwnershipOriginHint::FirmwareRetained,
        );
        let mut ctrl = match acquire_quiesced_hanoip_controller(
            prov,
            crate::mm::PHYS_DIRECT_MAP,
            HANOIP_UFS_MEM_BASE,
            dma_phys,
            crate::mm::PAGE_SIZE,
        ) {
            Ok(c) => c,
            Err(e) => {
                let _ = crate::mm::FRAME_ALLOCATOR.lock().free_frame(dma_frame);
                self.ownership_verdict = match e {
                    UfsError::OwnershipDenied(v) => v,
                    _ => UfsOwnershipVerdict::ControllerNotReady,
                };
                rep.ownership_verdict = self.ownership_verdict;
                rep.persistent_stage_note = e.as_errno_str();
                unsafe {
                    UFS_REPORT = rep;
                }
                return Err(e);
            }
        };

        let mut nop_ok = false;
        for _ in 0..3 {
            if ctrl.probe_nop().is_ok() {
                nop_ok = true;
                break;
            }
            let _ = ctrl.hibernate_exit();
            let _ = ctrl.link_startup();
        }
        if !nop_ok {
            let _ = crate::mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(dma_frame);
            rep.persistent_stage_note = "UFS NOP/LINK FAILED";
            unsafe {
                UFS_REPORT = rep;
            }
            return Err(UfsError::InvalidResponse);
        }

        let full_inv = discover_full_ufs_inventory(&mut ctrl);
        unsafe {
            UFS_FULL_INVENTORY = full_inv;
        }
        if self.capacity.is_none() {
            for l in &full_inv.luns {
                if l.enabled && l.unit_ready && l.block_count > 0 {
                    self.capacity = Some(UfsCapacityInfo {
                        block_count: l.block_count,
                        block_size: l.block_size,
                        total_bytes: l.total_bytes,
                    });
                    break;
                }
            }
        }

        let verdict = ctrl.ownership_verdict();
        self.ctrl_dma_phys = dma_phys;
        self.ownership_verdict = verdict;
        *self.ctrl.lock() = Some(ctrl);
        super::qcom_watchdog::pet();
        rep.ownership_verdict = verdict;
        rep.queue_ownership = UfsQueueOwnership::IndOsOwnedActive;
        rep.reg_utrlba = (dma_phys & 0xFFFF_FFFF) as u32;
        rep.reg_utrlbau = (dma_phys >> 32) as u32;
        rep.reg_utrlrsr = UTRLRSR_EN;
        rep.persistent_stage_note = "RO CONTROLLER READY";
        unsafe {
            UFS_REPORT = rep;
        }
        Ok(rep)
    }

    /// Acquires exclusive quiesced SM7150 UFSHCI ownership, scans GPT across ready LUNs (`0..=5`)
    /// for a safe IndOS partition (`indos_persist` -> `kpan` -> `last_parti*`), and arms
    /// partition-scoped R/W for IndFS WAL persistence.
    #[cfg(not(test))]
    pub fn init_persistent_hanoip(&mut self) -> Result<UfsCapacityInfo, UfsError> {
        if self.persistent_rw_enabled {
            if let Some(cap) = self.capacity {
                return Ok(cap);
            }
        }
        let mut rep = self.ensure_ro_controller_initialized()?;

        let mut guard_ctrl = self.ctrl.lock();
        let Some(ctrl) = guard_ctrl.as_mut() else {
            return Err(UfsError::OwnershipDenied(UfsOwnershipVerdict::ControllerNotReady));
        };

        let mut best: Option<(u8, u8, crate::drivers::ufshci::GptPartitionSummary, u64)> = None;
        scan_gpt_luns_all(ctrl, 5, |lun, part, blocks| {
            if blocks < 512 || part.last_lba > (u32::MAX as u64) {
                return false;
            }
            let Ok(name_str) = core::str::from_utf8(&part.name_ascii[..part.name_len]) else {
                return false;
            };
            let Some(prio) = persistent_partition_priority(name_str) else {
                return false;
            };
            let replace = match best {
                None => true,
                Some((cur_prio, _, _, _)) => prio < cur_prio,
            };
            if replace {
                best = Some((prio, lun, part, blocks));
            }
            false
        });

        let Some((_, target_lun, target_part, target_blocks)) = best else {
            rep.persistent_stage_note = "NO SAFE GPT PARTITION";
            unsafe {
                UFS_REPORT = rep;
            }
            return Err(UfsError::OutOfBounds);
        };

        if let Err(e) = ctrl.arm_partition_write_scope(target_lun, target_part.first_lba, target_blocks) {
            rep.persistent_stage_note = e.as_errno_str();
            unsafe {
                UFS_REPORT = rep;
            }
            return Err(e);
        }

        let cap_info = UfsCapacityInfo {
            block_count: target_blocks,
            block_size: BLOCK_SIZE as u32,
            total_bytes: target_blocks.saturating_mul(BLOCK_SIZE as u64),
        };
        let verdict = ctrl.ownership_verdict();
        let dma_phys = self.ctrl_dma_phys;
        drop(guard_ctrl);
        super::qcom_watchdog::pet();

        self.lun = target_lun;
        self.capacity = Some(cap_info);
        self.part_start_lba = target_part.first_lba;
        self.part_block_count = target_blocks;
        self.part_name = target_part.name_ascii;
        self.part_name_len = target_part.name_len;
        self.persistent_rw_enabled = true;
        self.guard.write_protected = false;
        self.ownership_verdict = verdict;

        rep.ownership_verdict = verdict;
        rep.queue_ownership = UfsQueueOwnership::IndOsOwnedActive;
        rep.write_guard_active = false;
        rep.persistent_rw_active = true;
        rep.persistent_lun = target_lun;
        rep.persistent_part_start_lba = target_part.first_lba;
        rep.persistent_part_blocks = target_blocks;
        rep.persistent_part_name = target_part.name_ascii;
        rep.persistent_part_name_len = target_part.name_len;
        rep.reg_utrlba = (dma_phys & 0xFFFF_FFFF) as u32;
        rep.reg_utrlbau = (dma_phys >> 32) as u32;
        rep.reg_utrlrsr = UTRLRSR_EN;
        rep.persistent_stage_note = "GPT SCOPED RW ACTIVE";
        unsafe {
            UFS_REPORT = rep;
        }
        Ok(cap_info)
    }

    /// Evaluates fail-closed `hanoip` controller ownership against concrete platform provenance.
    /// Because no production `UfsOwnershipCapability` issuer exists under current architecture,
    /// queue writes and DMA setup remain unavailable and fail closed without touching hardware.
    pub fn try_init_from_probe_with_bus<B: UfsMmioBus>(
        &mut self,
        _bus: B,
        dma: UfsDmaProvenance,
        rep: &UfsHanoipReport,
        observation_fresh: bool,
    ) -> Result<UfshciController<B>, UfsError> {
        let obs = build_hanoip_ownership_observation(rep, dma, observation_fresh);
        let verdict = evaluate_ufs_ownership(&obs);
        let denied = if verdict.is_owned() {
            UfsOwnershipVerdict::Unverified
        } else {
            verdict
        };
        self.ownership_verdict = denied;
        Err(UfsError::OwnershipDenied(denied))
    }

    /// Fail-closed initialization path for Moto G60 (`hanoip`):
    /// inspects live probe state read-only and refuses controller/queue takeover because no
    /// exclusive ownership capability is issuable under the current architecture.
    #[cfg(not(test))]
    pub fn init_read_only_hanoip(&mut self) -> Result<UfsCapacityInfo, UfsError> {
        if let Some(cap) = self.capacity {
            return Ok(cap);
        }
        if !HANOIP_UFS_MMIO_MAPPED.load(Ordering::Acquire) {
            self.ownership_verdict = UfsOwnershipVerdict::PlatformNotReady;
            return Err(UfsError::UnmappedMmio);
        }
        let rep = probe_ufs_and_resilience();
        let obs = build_hanoip_ownership_observation(&rep, UfsDmaProvenance::Unproven, true);
        let verdict = evaluate_ufs_ownership(&obs);
        let denied = if verdict.is_owned() {
            UfsOwnershipVerdict::Unverified
        } else {
            verdict
        };
        self.ownership_verdict = denied;
        Err(UfsError::OwnershipDenied(denied))
    }

    pub fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        #[cfg(test)]
        {
            let _ = self.translate_partition_lba(block_idx)?;
            let _ = buf;
            return Err("ENODEV: Hanoip UFS controller not initialized");
        }
        #[cfg(not(test))]
        {
            super::qcom_watchdog::pet();
            let abs_lba = self.translate_partition_lba(block_idx)?;
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            let mut res = ctrl.read_block_4k(self.lun, abs_lba, buf);
            if matches!(res, Err(UfsError::Timeout) | Err(UfsError::ScsiCheckCondition(_))) {
                let _ = ctrl.task_mgmt_request(self.lun, UFS_TM_ABORT_TASK, 0);
                res = ctrl.read_block_4k(self.lun, abs_lba, buf);
            }
            super::qcom_watchdog::pet();
            res.map_err(|e| e.as_errno_str())
        }
    }

    pub fn read_blocks(&self, block_idx: u64, count: usize, out: &mut [u8]) -> Result<(), &'static str> {
        let need_bytes = count.checked_mul(BLOCK_SIZE).ok_or("EINVAL: Byte length overflow")?;
        if out.len() < need_bytes {
            return Err("EINVAL: Output buffer too small");
        }
        if count == 0 {
            return Ok(());
        }
        let abs_start = self.translate_partition_lba(block_idx)?;
        let _ = self.translate_partition_lba(block_idx.saturating_add(count as u64).saturating_sub(1))?;
        #[cfg(test)]
        {
            let _ = (abs_start, out);
            return Err("ENODEV: Hanoip UFS controller not initialized");
        }
        #[cfg(not(test))]
        {
            super::qcom_watchdog::pet();
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            let mut res = ctrl.read_blocks_4k(self.lun, abs_start, count, out);
            if matches!(res, Err(UfsError::Timeout) | Err(UfsError::ScsiCheckCondition(_))) {
                let _ = ctrl.task_mgmt_request(self.lun, UFS_TM_ABORT_TASK, 0);
                res = ctrl.read_blocks_4k(self.lun, abs_start, count, out);
            }
            super::qcom_watchdog::pet();
            res.map_err(|e| e.as_errno_str())
        }
    }

    pub fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        if !self.persistent_rw_enabled {
            return self.guard.try_write_lba(block_idx, buf);
        }
        #[cfg(test)]
        {
            let _ = self.translate_partition_lba(block_idx)?;
            let _ = buf;
            return Err("ENODEV: Hanoip UFS controller not initialized");
        }
        #[cfg(not(test))]
        {
            super::qcom_watchdog::pet();
            let abs_lba = self.translate_partition_lba(block_idx)?;
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            let mut wres = ctrl.write_block_4k_scoped(self.lun, abs_lba, buf);
            if matches!(wres, Err(UfsError::Timeout) | Err(UfsError::ScsiCheckCondition(_))) {
                let _ = ctrl.task_mgmt_request(self.lun, UFS_TM_ABORT_TASK, 0);
                wres = ctrl.write_block_4k_scoped(self.lun, abs_lba, buf);
            }
            wres.map_err(|e| e.as_errno_str())?;
            super::qcom_watchdog::pet();
            self.successful_writes = self.successful_writes.saturating_add(1);
            unsafe {
                UFS_REPORT.persistent_writes_issued = self.successful_writes;
                UFS_REPORT.physical_writes_issued = self.successful_writes;
            }
            Ok(())
        }
    }

    pub fn write_blocks(&mut self, block_idx: u64, count: usize, data: &[u8]) -> Result<(), &'static str> {
        let need_bytes = count.checked_mul(BLOCK_SIZE).ok_or("EINVAL: Byte length overflow")?;
        if data.len() < need_bytes {
            return Err("EINVAL: Input buffer too small");
        }
        if count == 0 {
            return Ok(());
        }
        if !self.persistent_rw_enabled {
            return Err("EROFS: Physical UFS writes locked by INV-UFS-JRN-003");
        }
        let abs_start = self.translate_partition_lba(block_idx)?;
        let _ = self.translate_partition_lba(block_idx.saturating_add(count as u64).saturating_sub(1))?;
        #[cfg(test)]
        {
            let _ = (abs_start, data);
            return Err("ENODEV: Hanoip UFS controller not initialized");
        }
        #[cfg(not(test))]
        {
            super::qcom_watchdog::pet();
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            let mut wres = ctrl.write_blocks_4k_scoped(self.lun, abs_start, count, data);
            if matches!(wres, Err(UfsError::Timeout) | Err(UfsError::ScsiCheckCondition(_))) {
                let _ = ctrl.task_mgmt_request(self.lun, UFS_TM_ABORT_TASK, 0);
                wres = ctrl.write_blocks_4k_scoped(self.lun, abs_start, count, data);
            }
            wres.map_err(|e| e.as_errno_str())?;
            super::qcom_watchdog::pet();
            self.successful_writes = self.successful_writes.saturating_add(count as u32);
            unsafe {
                UFS_REPORT.persistent_writes_issued = self.successful_writes;
                UFS_REPORT.physical_writes_issued = self.successful_writes;
            }
            Ok(())
        }
    }

    pub fn flush(&mut self) -> Result<(), &'static str> {
        if !self.persistent_rw_enabled {
            return Ok(());
        }
        #[cfg(test)]
        {
            return Ok(());
        }
        #[cfg(not(test))]
        {
            let mut guard_ctrl = self.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            ctrl.synchronize_cache_10(
                self.lun,
                self.part_start_lba as u32,
                self.part_block_count.min(u16::MAX as u64) as u16,
            )
            .map_err(|e| e.as_errno_str())?;
            unsafe {
                UFS_REPORT.persistent_syncs_issued =
                    UFS_REPORT.persistent_syncs_issued.saturating_add(1);
            }
            Ok(())
        }
    }

    #[inline]
    pub const fn is_read_only(&self) -> bool {
        !self.persistent_rw_enabled
    }

    pub fn block_count(&self) -> u64 {
        if self.persistent_rw_enabled {
            self.part_block_count
        } else {
            self.capacity.map_or(0, |c| c.block_count)
        }
    }
}

#[cfg(not(test))]
impl BlockDevice for UfsHanoipBlockDevice {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::read_block(self, block_idx, buf)
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::write_block(self, block_idx, buf)
    }

    fn block_count(&self) -> u64 {
        UfsHanoipBlockDevice::block_count(self)
    }

    fn read_blocks(&self, block_idx: u64, count: usize, out: &mut [u8]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::read_blocks(self, block_idx, count, out)
    }

    fn write_blocks(&mut self, block_idx: u64, count: usize, data: &[u8]) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::write_blocks(self, block_idx, count, data)
    }

    fn is_ready(&self) -> bool {
        self.capacity.is_some()
    }

    fn is_read_only(&self) -> bool {
        !self.persistent_rw_enabled
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        UfsHanoipBlockDevice::flush(self)
    }
}

#[cfg(not(test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoFirmwarePartition {
    pub lun: u8,
    pub first_lba: u64,
    pub block_count: u64,
    pub name: [u8; 36],
    pub name_len: u8,
}

#[cfg(not(test))]
fn ascii_eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

/// Strictly read-only UFS hardware, descriptor, LUN, and GPT inventory discovery (`0..=7`).
#[cfg(not(test))]
fn discover_full_ufs_inventory(ctrl: &mut UfshciController<PhysDirectUfsBus>) -> UfsFullInventoryReport {
    let mut inv = UfsFullInventoryReport::empty();
    inv.initialized = true;
    inv.controller_ready = true;
    inv.link_up = true;
    let (txl, rxl, txg, rxg, pm) = ctrl.dme_link_status();
    inv.tx_lanes = txl;
    inv.rx_lanes = rxl;
    inv.tx_gear = txg;
    inv.rx_gear = rxg;
    inv.pwr_mode = pm;

    inv.device_desc = ctrl.read_device_descriptor().ok();
    inv.geometry_desc = ctrl.read_geometry_descriptor().ok();
    inv.geometry_raw_bytes = inv.geometry_desc.map_or(0, |g| g.raw_device_bytes());
    inv.health_desc = ctrl.read_health_descriptor().ok();

    let mut sector = [0u8; BLOCK_SIZE];
    let mut tmp_parts = [GptPartitionSummary {
        type_guid: [0u8; 16],
        first_lba: 0,
        last_lba: 0,
        attributes: 0,
        name_ascii: [0u8; 36],
        name_len: 0,
    }; 32];

    for lun in 0..MAX_UFS_LUNS as u8 {
        super::qcom_watchdog::pet();
        let unit_desc = ctrl.read_unit_descriptor(lun).ok();
        let mut linfo = UfsLunInfo::empty(lun);
        if let Some(ud) = unit_desc {
            linfo.enabled = ud.is_enabled();
            linfo.write_protected = ud.b_lu_write_protect != 0;
            linfo.block_size = ud.block_size_bytes();
            linfo.block_count = ud.q_logical_block_count;
            linfo.total_bytes = ud.total_bytes();
        }

        let mut tur_ok = false;
        for _ in 0..3 {
            match ctrl.scsi_test_unit_ready(lun) {
                Ok(()) => {
                    tur_ok = true;
                    break;
                }
                Err(UfsError::ScsiCheckCondition(_)) => continue,
                Err(_) => break,
            }
        }
        linfo.unit_ready = tur_ok;
        if tur_ok {
            if let Ok(cap) = ctrl.read_capacity_best(lun) {
                linfo.enabled = true;
                linfo.block_size = cap.block_size;
                linfo.block_count = cap.block_count;
                linfo.total_bytes = cap.total_bytes;
            }
        }
        if linfo.enabled {
            inv.total_lun_bytes = inv.total_lun_bytes.saturating_add(linfo.total_bytes);
        }

        if tur_ok && linfo.block_size == BLOCK_SIZE as u32 && linfo.block_count >= 34 {
            if ctrl.read_block_4k(lun, 1, &mut sector).is_ok() {
                if let Ok(hdr) = parse_gpt_header(&sector) {
                    linfo.gpt_primary_valid = true;
                    if hdr.backup_lba > 1 && hdr.backup_lba < linfo.block_count && hdr.backup_lba <= (u32::MAX as u64) {
                        let mut bak = [0u8; BLOCK_SIZE];
                        if ctrl.read_block_4k(lun, hdr.backup_lba as u32, &mut bak).is_ok() {
                            linfo.gpt_backup_valid = parse_gpt_header(&bak).is_ok();
                        }
                    }
                    let entry_sz = (hdr.part_entry_size as usize).max(128);
                    if entry_sz <= BLOCK_SIZE && (BLOCK_SIZE % entry_sz) == 0 {
                        let entries_per_blk = BLOCK_SIZE / entry_sz;
                        let total_entries = (hdr.num_part_entries as usize).min(256);
                        let num_blks = total_entries.div_ceil(entries_per_blk);
                        let mut array_crc = 0xFFFF_FFFFu32;
                        let mut crc_active = hdr.part_entry_lba <= (u32::MAX as u64);
                        let mut rem_crc_bytes = (hdr.num_part_entries as usize).saturating_mul(entry_sz);
                        let mut parsed = 0usize;
                        let mut lun_part_cnt = 0usize;

                        for blk_off in 0..num_blks {
                            super::qcom_watchdog::pet();
                            let Some(lba) = hdr.part_entry_lba.checked_add(blk_off as u64) else {
                                crc_active = false;
                                break;
                            };
                            if lba > (u32::MAX as u64) || ctrl.read_block_4k(lun, lba as u32, &mut sector).is_err() {
                                crc_active = false;
                                break;
                            }
                            if crc_active && rem_crc_bytes > 0 {
                                let take = rem_crc_bytes.min(BLOCK_SIZE);
                                for &b in &sector[..take] {
                                    array_crc ^= b as u32;
                                    for _ in 0..8 {
                                        let m = (array_crc & 1).wrapping_neg();
                                        array_crc = (array_crc >> 1) ^ (0xEDB8_8320 & m);
                                    }
                                }
                                rem_crc_bytes -= take;
                            }
                            for slot in 0..entries_per_blk {
                                if parsed >= total_entries {
                                    break;
                                }
                                parsed += 1;
                                let s = slot * entry_sz;
                                if let Some(part) = parse_gpt_entry(&sector[s..s + entry_sz]) {
                                    if part.last_lba >= part.first_lba && part.last_lba < linfo.block_count {
                                        if lun_part_cnt < tmp_parts.len() {
                                            tmp_parts[lun_part_cnt] = part;
                                        }
                                        lun_part_cnt += 1;
                                        linfo.partition_count = linfo.partition_count.saturating_add(1);
                                        if inv.partition_count < MAX_GPT_INVENTORY_PARTS {
                                            let writable = core::str::from_utf8(&part.name_ascii[..part.name_len])
                                                .ok()
                                                .and_then(persistent_partition_priority)
                                                .is_some();
                                            let mut nm = [0u8; 36];
                                            let nl = part.name_len.min(36);
                                            nm[..nl].copy_from_slice(&part.name_ascii[..nl]);
                                            inv.partitions[inv.partition_count] = GptPartitionRecord {
                                                lun,
                                                first_lba: part.first_lba,
                                                last_lba: part.last_lba,
                                                block_count: part.last_lba - part.first_lba + 1,
                                                type_guid: part.type_guid,
                                                name_ascii: nm,
                                                name_len: nl as u8,
                                                writable_allowlisted: writable,
                                            };
                                            inv.partition_count += 1;
                                        }
                                    }
                                }
                            }
                        }
                        linfo.gpt_array_crc_ok = crc_active && rem_crc_bytes == 0 && (!array_crc == hdr.part_array_crc32);
                        let chk_n = lun_part_cnt.min(tmp_parts.len());
                        linfo.gpt_overlap_detected = gpt_partitions_have_overlap(&tmp_parts[..chk_n]);
                    }
                }
            }
        }
        inv.luns[lun as usize] = linfo;
    }
    let _ = ieee_crc32;
    inv
}

/// Shared read-only GPT scanner across ready LUNs `0..=7`, invoking `visit(lun, part, blocks)`.
/// Stops early if `visit` returns `true`.
#[cfg(not(test))]
fn scan_gpt_luns_all<F>(
    ctrl: &mut UfshciController<PhysDirectUfsBus>,
    tur_retries: usize,
    mut visit: F,
) where
    F: FnMut(u8, crate::drivers::ufshci::GptPartitionSummary, u64) -> bool,
{
    let mut sector = [0u8; BLOCK_SIZE];
    for lun in 0..MAX_UFS_LUNS as u8 {
        super::qcom_watchdog::pet();
        let mut tur_ok = false;
        for _ in 0..tur_retries {
            match ctrl.scsi_test_unit_ready(lun) {
                Ok(()) => {
                    tur_ok = true;
                    break;
                }
                Err(UfsError::ScsiCheckCondition(0x02)) => continue,
                Err(_) => break,
            }
        }
        if !tur_ok {
            continue;
        }
        let Ok(lun_cap) = ctrl.scsi_read_capacity_10(lun) else {
            continue;
        };
        if lun_cap.block_size != BLOCK_SIZE as u32 || lun_cap.block_count < 34 {
            continue;
        }
        if ctrl.read_block_4k(lun, 1, &mut sector).is_err() {
            continue;
        }
        let Ok(gpt_hdr) = parse_gpt_header(&sector) else {
            continue;
        };
        let entry_sz = (gpt_hdr.part_entry_size as usize).max(128);
        if entry_sz > BLOCK_SIZE || (BLOCK_SIZE % entry_sz) != 0 {
            continue;
        }
        let entries_per_blk = BLOCK_SIZE / entry_sz;
        let total_entries = (gpt_hdr.num_part_entries as usize).min(256);
        let num_blks = total_entries.div_ceil(entries_per_blk);
        let mut parsed_entries = 0usize;
        for blk_off in 0..num_blks {
            super::qcom_watchdog::pet();
            let Some(lba) = gpt_hdr.part_entry_lba.checked_add(blk_off as u64) else {
                break;
            };
            if lba > (u32::MAX as u64) || ctrl.read_block_4k(lun, lba as u32, &mut sector).is_err() {
                break;
            }
            for slot in 0..entries_per_blk {
                if parsed_entries >= total_entries {
                    break;
                }
                parsed_entries += 1;
                let start = slot * entry_sz;
                let Some(part) = parse_gpt_entry(&sector[start..start + entry_sz]) else {
                    continue;
                };
                if part.last_lba < part.first_lba || part.last_lba >= lun_cap.block_count {
                    continue;
                }
                let blocks = part.last_lba - part.first_lba + 1;
                if visit(lun, part, blocks) {
                    return;
                }
            }
        }
    }
}

/// Strictly read-only GPT scanner locating stock QTI firmware partitions (`bt_firmware_a`, `modem_a`, etc.).
/// Ensures read-only controller access even if RW persistence failed or has not mounted yet, and never
/// alters write-protection state or `flash_guard`.
#[cfg(not(test))]
pub fn find_ro_firmware_partition(candidates: &[&str]) -> Option<RoFirmwarePartition> {
    let mut dev = UFS_HANOIP_PERSIST_DEVICE.lock();
    let needs_init = dev.ctrl.lock().is_none();
    if needs_init && dev.ensure_ro_controller_initialized().is_err() {
        return None;
    }
    let mut guard_ctrl = dev.ctrl.lock();
    let ctrl = guard_ctrl.as_mut()?;

    let mut best: Option<(usize, RoFirmwarePartition)> = None;
    scan_gpt_luns_all(ctrl, 3, |lun, part, blocks| {
        for (prio, &cand) in candidates.iter().enumerate() {
            if ascii_eq_ignore_case(&part.name_ascii[..part.name_len], cand.as_bytes()) {
                let replace = best.map_or(true, |(cur_prio, _)| prio < cur_prio);
                if replace {
                    let mut nm = [0u8; 36];
                    let n = part.name_len.min(36);
                    nm[..n].copy_from_slice(&part.name_ascii[..n]);
                    best = Some((
                        prio,
                        RoFirmwarePartition {
                            lun,
                            first_lba: part.first_lba,
                            block_count: blocks,
                            name: nm,
                            name_len: n as u8,
                        },
                    ));
                    if prio == 0 {
                        return true;
                    }
                }
                break;
            }
        }
        false
    });
    best.map(|(_, p)| p)
}

#[cfg(not(test))]
const RO_FW_CACHE_SLOTS: usize = 32;

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct RoFwCacheEntry {
    valid: bool,
    lun: u8,
    abs_lba: u64,
    data: [u8; BLOCK_SIZE],
}

#[cfg(not(test))]
impl RoFwCacheEntry {
    const fn empty() -> Self {
        Self {
            valid: false,
            lun: 0,
            abs_lba: 0,
            data: [0u8; BLOCK_SIZE],
        }
    }
}

#[cfg(not(test))]
static RO_FW_CACHE: crate::sync::Spinlock<[RoFwCacheEntry; RO_FW_CACHE_SLOTS]> =
    crate::sync::Spinlock::new([RoFwCacheEntry::empty(); RO_FW_CACHE_SLOTS]);

#[cfg(not(test))]
pub struct UfsRoFirmwareReader {
    pub part: RoFirmwarePartition,
}

#[cfg(not(test))]
impl crate::fs::vfat_ro::RoBlockReader for UfsRoFirmwareReader {
    fn total_blocks_4k(&self) -> u64 {
        self.part.block_count
    }

    fn read_block_4k(&mut self, block_idx: u64, out: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        if block_idx >= self.part.block_count {
            return Err("EINVAL: RO firmware partition read OOB");
        }
        let abs = self
            .part
            .first_lba
            .checked_add(block_idx)
            .ok_or("EINVAL: LBA overflow")?;
        if abs > (u32::MAX as u64) {
            return Err("EINVAL: LBA exceeds u32");
        }
        let slot_idx = (abs as usize) & (RO_FW_CACHE_SLOTS - 1);
        {
            let cache = RO_FW_CACHE.lock();
            let e = &cache[slot_idx];
            if e.valid && e.lun == self.part.lun && e.abs_lba == abs {
                out.copy_from_slice(&e.data);
                return Ok(());
            }
        }
        {
            let dev = UFS_HANOIP_PERSIST_DEVICE.lock();
            let mut guard_ctrl = dev.ctrl.lock();
            let ctrl = guard_ctrl
                .as_mut()
                .ok_or("ENODEV: Hanoip UFS controller unavailable")?;
            ctrl.read_block_4k(self.part.lun, abs as u32, out)
                .map_err(|e| e.as_errno_str())?;
        }
        let mut cache = RO_FW_CACHE.lock();
        let e = &mut cache[slot_idx];
        e.valid = true;
        e.lun = self.part.lun;
        e.abs_lba = abs;
        e.data.copy_from_slice(out);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ufshci_decoder_and_write_guard() {
        let cap = (31) | (7 << 16) | (1 << 24) | (1 << 23) | (1 << 28); // 32 slots, 8 tm slots, 64-bit, auto-h8, crypto
        let ver = 0x0000_0210; // UFS 2.1
        let hcs = 0x0F | (1 << 8); // DP | UTRLRDY | UTMRLRDY | UCRDY | UPMCRS=1
        let hce = 0x03; // HCE | CGE
        let d = decode_ufshci_regs(cap, ver, hcs, hce);
        assert_eq!(d.transfer_slots, 32);
        assert_eq!(d.task_mgmt_slots, 8);
        assert!(d.supports_64bit_dma && d.crypto_supported && d.auto_hibernate);
        assert_eq!((d.ufs_major, d.ufs_minor), (2, 1));
        assert!(
            d.device_present
                && d.utrl_ready
                && d.utmrl_ready
                && d.uic_cmd_ready
                && d.upmcrs == 1
                && d.hce_enabled
                && d.crypto_general_en
        );

        assert!(cbcr_is_active(0x0000_0001));
        assert!(!cbcr_is_active(0x8000_0001));
        assert!(!cbcr_is_active(0x0000_0000));
        assert!(gdsc_is_powered(0x8000_0000));
        assert!(!gdsc_is_powered(0x0000_0000));
        assert!(!gdsc_is_powered(0x8000_0001));

        let mask = encode_ufs_clk_mask(1, 1, 1, 0x8000_0001, 1, 0, 1, 1, 1);
        assert_eq!(mask, 0b1_1101_0111);

        assert_eq!(
            classify_abl_handoff(UfsProbeStatus::ReadOnlyVerified, d),
            UfsAblHandoffState::InitializedLinkUp
        );
        let d_h8 = decode_ufshci_regs(cap, ver, 0x0E, 0x01);
        assert_eq!(
            classify_abl_handoff(UfsProbeStatus::ReadOnlyVerified, d_h8),
            UfsAblHandoffState::InitializedNoLinkOrH8
        );
        let d_off = decode_ufshci_regs(cap, ver, 0, 0);
        assert_eq!(
            classify_abl_handoff(UfsProbeStatus::ReadOnlyVerified, d_off),
            UfsAblHandoffState::ControllerDisabledHce0
        );
        assert_eq!(
            classify_abl_handoff(UfsProbeStatus::PowerDomainGatedByAbl, d_off),
            UfsAblHandoffState::GatedByAbl
        );

        let mut dev = UfsHanoipBlockDevice::new_read_only();
        assert_eq!(dev.block_count(), 0);
        assert!(dev.write_block(0, &[0u8; 4096]).is_err());
        assert_eq!(dev.guard.blocked_writes, 1);
        assert_eq!(dev.guard.physical_writes, 0);
    }

    #[test]
    fn u0b_queue_ownership_and_utrlcnr_offset_verification() {
        assert_eq!(REG_UTRLCNR, 0x64);
        assert!(!ufshci_supports_utrlcnr(0x0000_0210));
        assert!(ufshci_supports_utrlcnr(0x0000_0300));
        let d = decode_ufshci_regs(0x1587_031F, 0x0000_0210, 0x0000_010F, 0x0000_0001);
        assert_eq!(d.transfer_slots, 32);
        assert_eq!(d.task_mgmt_slots, 8);

        let mut rep = UfsHanoipReport::empty();
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (UfsOwnershipVerdict::IncompleteObservation, UfsQueueOwnership::GatedOrUnprobed)
        );

        rep.status = UfsProbeStatus::ReadOnlyVerified;
        rep.dt_found = true;
        rep.dt_status_ok = true;
        rep.dt_ram_populated = true;
        rep.dt_source_validated = true;
        rep.dt_base = HANOIP_UFS_MEM_BASE as u64;
        rep.dt_hc_mem_size = 0x3000;
        rep.dt_phy_found = true;
        rep.dt_phy_status_ok = true;
        rep.gdsc_reg = 0xF822_2000;
        rep.gdsc_pwr_on = true;
        rep.ahb_cbcr = 1;
        rep.ahb_clk_on = true;
        rep.axi_cbcr = 1;
        rep.unipro_cbcr = 1;
        rep.reg_cap = 0x1587_031F;
        rep.reg_ver = 0x0000_0210;
        rep.reg_hce = 0x0000_0001;
        rep.reg_hcs = 0x0000_010F;
        rep.reg_utrlba = 0x9999_1000;
        rep.reg_utrlbau = 0;
        rep.reg_utrlrsr = UTRLRSR_EN;
        rep.reg_utrldbr = 0;
        rep.reg_utmrlba = 0;
        rep.reg_utmrlbau = 0;
        rep.reg_utmrlrsr = 0;
        rep.reg_utmrldbr = 0;
        rep.utrlcnr_supported = ufshci_supports_utrlcnr(rep.reg_ver);
        assert!(!rep.utrlcnr_supported);
        assert_eq!(rep.completion_mode_label(), "UFSHCI 2.1: IS.UTRCS+DBR");
        assert_eq!(rep.utrl_addr64(), 0x0000_0000_9999_1000);

        // Moto G60 U0 evidence: DBR == 0 NEVER implies IndOS owns ABL's configured UTRL queue.
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (
                UfsOwnershipVerdict::FirmwareQueuesActive,
                UfsQueueOwnership::FirmwareQueueRetained
            )
        );
        // Stale snapshot must always fail closed.
        assert_eq!(
            classify_hanoip_report_ownership(&rep, false),
            (UfsOwnershipVerdict::StaleObservation, UfsQueueOwnership::GatedOrUnprobed)
        );

        // In-flight transfer & task-mgmt requests.
        rep.reg_utrldbr = 1;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (
                UfsOwnershipVerdict::TransferDoorbellBusy,
                UfsQueueOwnership::RequestsInFlight
            )
        );
        rep.reg_utrldbr = 0;
        rep.reg_utmrlba = 0x9999_2000;
        rep.reg_utmrlrsr = UTMRLRSR_EN;
        rep.reg_utmrldbr = 1;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (UfsOwnershipVerdict::TaskMgmtDoorbellBusy, UfsQueueOwnership::TaskMgmtBusy)
        );

        // Even with queues == 0 and DBR == 0, HCE=1 or HCE=0 on hanoip cannot claim IndOS ownership.
        rep.reg_utrlba = 0;
        rep.reg_utrlrsr = 0;
        rep.reg_utmrlba = 0;
        rep.reg_utmrlrsr = 0;
        rep.reg_utmrldbr = 0;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (
                UfsOwnershipVerdict::FirmwareRetained,
                UfsQueueOwnership::FirmwareRetainedNoQueues
            )
        );
        rep.reg_hce = 0;
        rep.reg_hcs = 0;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (
                UfsOwnershipVerdict::OwnershipUnknown,
                UfsQueueOwnership::OwnershipNotProven
            )
        );

        // Invalid provenance (non-validated DTB fallback) must reject cleanly.
        rep.dt_source_validated = false;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (UfsOwnershipVerdict::PlatformNotReady, UfsQueueOwnership::GatedOrUnprobed)
        );
        rep.dt_source_validated = true;

        // Runtime DTBO-merged IOMMU presence still stays denied cleanly under fail-closed model.
        rep.dt_iommus_present = true;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (
                UfsOwnershipVerdict::OwnershipUnknown,
                UfsQueueOwnership::OwnershipNotProven
            )
        );
        rep.dt_iommus_present = false;

        // Gated / not-ready controller checks (including raw gdsc_reg collapsed).
        rep.reg_hce = 1;
        rep.reg_hcs = 0x0000_0109;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (UfsOwnershipVerdict::FirmwareRetained, UfsQueueOwnership::FirmwareRetainedNoQueues)
        );
        rep.status = UfsProbeStatus::PowerDomainGatedByAbl;
        rep.gdsc_reg = 0;
        rep.gdsc_pwr_on = false;
        assert_eq!(
            classify_hanoip_report_ownership(&rep, true),
            (UfsOwnershipVerdict::PlatformNotReady, UfsQueueOwnership::GatedOrUnprobed)
        );
        rep.utmrl_addr64();
    }

    struct SpyHanoipBus<'a> {
        writes: &'a core::cell::Cell<u32>,
        dma_writes: &'a core::cell::Cell<u32>,
        utrlba: u32,
        utrlrsr: u32,
    }

    impl<'a> SpyHanoipBus<'a> {
        const fn new(
            writes: &'a core::cell::Cell<u32>,
            dma_writes: &'a core::cell::Cell<u32>,
            utrlba: u32,
            utrlrsr: u32,
        ) -> Self {
            Self {
                writes,
                dma_writes,
                utrlba,
                utrlrsr,
            }
        }
    }

    impl<'a> UfsMmioBus for SpyHanoipBus<'a> {
        fn read32(&self, offset: usize, _cap: &MmioBusCap) -> u32 {
            assert_ne!(
                offset, REG_UTRLCNR,
                "Forbidden read of Reserved offset 0x64 (UTRLCNR) on UFSHCI 2.1"
            );
            match offset {
                REG_CAP => 0x1587_031F,
                REG_VER => 0x0000_0210,
                REG_HCE => HCE_ENABLE,
                REG_HCS => 0x0000_010F,
                REG_UTRLBA => self.utrlba,
                REG_UTRLRSR => self.utrlrsr,
                _ => 0,
            }
        }
        fn write32(&mut self, offset: usize, _val: u32, _cap: &MmioBusCap) {
            assert_ne!(
                offset, REG_UTRLCNR,
                "Forbidden write to Reserved offset 0x64 (UTRLCNR) on UFSHCI 2.1"
            );
            self.writes.set(self.writes.get().saturating_add(1));
        }
        fn fence(&self, _cap: &MmioBusCap) {}
        fn dma_sync_to_device(&self, _phys: u64, _len: usize, _cap: &MmioBusCap) {}
        fn dma_sync_from_device(&self, _phys: u64, _len: usize, _cap: &MmioBusCap) {}
        fn dma_write_bytes(&mut self, _phys: u64, _data: &[u8], _cap: &MmioBusCap) {
            self.dma_writes.set(self.dma_writes.get().saturating_add(1));
        }
        fn dma_read_bytes(&self, _phys: u64, _out: &mut [u8], _cap: &MmioBusCap) {}
    }

    #[test]
    fn hanoip_block_device_init_fails_closed_against_abl_and_unowned_states() {
        let mut dev = UfsHanoipBlockDevice::new_read_only();
        assert_eq!(dev.ownership_verdict(), UfsOwnershipVerdict::Unverified);
        let writes = core::cell::Cell::new(0);
        let dma_writes = core::cell::Cell::new(0);

        let proven_dma = UfsDmaProvenance::VerifiedDirectMapArena {
            arena_phys: 0x8400_0000,
            arena_bytes: 0x4000,
            ram_bank_base: 0x8000_0000,
            ram_bank_size: 0x0800_0000,
            allocator_base: 0x8200_0000,
            allocator_size: 0x0400_0000,
            direct_map_end: 0x8800_0000,
            overlaps_reserved_count: 0,
        };

        let mut rep = UfsHanoipReport::empty();
        rep.status = UfsProbeStatus::ReadOnlyVerified;
        rep.dt_found = true;
        rep.dt_status_ok = true;
        rep.dt_ram_populated = true;
        rep.dt_source_validated = true;
        rep.dt_base = HANOIP_UFS_MEM_BASE as u64;
        rep.dt_hc_mem_size = 0x3000;
        rep.dt_phy_found = true;
        rep.dt_phy_status_ok = true;
        rep.gdsc_reg = 0xF822_2000;
        rep.gdsc_pwr_on = true;
        rep.ahb_cbcr = 1;
        rep.ahb_clk_on = true;
        rep.axi_cbcr = 1;
        rep.unipro_cbcr = 1;
        rep.reg_cap = 0x1587_031F;
        rep.reg_ver = 0x0000_0210;
        rep.reg_hce = 0x0000_0001;
        rep.reg_hcs = 0x0000_010F;
        rep.reg_utrlba = 0x9999_1000;
        rep.reg_utrlrsr = UTRLRSR_EN;

        // 1. Live ABL queue configuration fails closed with 0 MMIO/DMA writes.
        let bus = SpyHanoipBus::new(&writes, &dma_writes, 0x9999_1000, UTRLRSR_EN);
        let res = dev.try_init_from_probe_with_bus(bus, proven_dma, &rep, true);
        assert_eq!(
            res.err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::FirmwareQueuesActive))
        );
        assert_eq!(dev.ownership_verdict(), UfsOwnershipVerdict::FirmwareQueuesActive);
        assert_eq!(dev.capacity, None);

        // 2. Stale observation fails closed immediately.
        let bus_stale = SpyHanoipBus::new(&writes, &dma_writes, 0x9999_1000, UTRLRSR_EN);
        let res_stale = dev.try_init_from_probe_with_bus(bus_stale, proven_dma, &rep, false);
        assert_eq!(
            res_stale.err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::StaleObservation))
        );

        // 3. Even DBR=0 and zeroed queues on hanoip cannot claim ownership.
        rep.reg_utrlba = 0;
        rep.reg_utrlrsr = 0;
        let bus_idle = SpyHanoipBus::new(&writes, &dma_writes, 0, 0);
        let res_idle = dev.try_init_from_probe_with_bus(bus_idle, proven_dma, &rep, true);
        assert_eq!(
            res_idle.err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::FirmwareRetained))
        );
        assert_eq!(dev.ownership_verdict(), UfsOwnershipVerdict::FirmwareRetained);

        // 4. HCE=0 with unknown provenance on hanoip still stays denied (never IndOsExclusiveHandoff).
        rep.reg_hce = 0;
        rep.reg_hcs = 0;
        let bus_unk = SpyHanoipBus::new(&writes, &dma_writes, 0, 0);
        let res_unk = dev.try_init_from_probe_with_bus(bus_unk, proven_dma, &rep, true);
        assert_eq!(
            res_unk.err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::OwnershipUnknown))
        );

        // 5. Contradictory HCE=0 with HCS=0x10F fails closed immediately.
        rep.reg_hcs = 0x0000_010F;
        let bus_contra = SpyHanoipBus::new(&writes, &dma_writes, 0, 0);
        let res_contra = dev.try_init_from_probe_with_bus(bus_contra, proven_dma, &rep, true);
        assert_eq!(
            res_contra.err(),
            Some(UfsError::OwnershipDenied(UfsOwnershipVerdict::ContradictoryRegisters))
        );
        assert_eq!(dev.capacity, None);
        assert_eq!(writes.get(), 0, "Fail-closed init must issue 0 MMIO writes");
        assert_eq!(dma_writes.get(), 0, "Fail-closed init must issue 0 DMA writes");
    }

    #[test]
    fn persistent_partition_allowlist_and_lba_translation() {
        assert_eq!(persistent_partition_priority("indos_persist"), Some(0));
        assert_eq!(persistent_partition_priority("indos"), Some(0));
        assert_eq!(persistent_partition_priority("kpan"), Some(1));
        assert_eq!(persistent_partition_priority("last_parti4"), Some(2));

        // Slot B, EFS, modem, FBE metadata, and userdata must NEVER be selected
        for forbidden in [
            "boot_b",
            "boot_a",
            "vendor_boot_b",
            "super",
            "userdata",
            "metadata",
            "persist",
            "modemst1",
            "modemst2",
            "fsc",
            "fsg",
            "xbl_b",
            "abl_b",
            "utags",
            "misc",
            "logfs",
        ] {
            assert_eq!(
                persistent_partition_priority(forbidden),
                None,
                "Critical partition {} must remain excluded",
                forbidden
            );
        }

        let mut dev = UfsHanoipBlockDevice::new_read_only();
        dev.persistent_rw_enabled = true;
        dev.part_start_lba = 15200;
        dev.part_block_count = 2048;
        assert_eq!(dev.block_count(), 2048);
        assert_eq!(dev.translate_partition_lba(0), Ok(15200));
        assert_eq!(dev.translate_partition_lba(255), Ok(15455));
        assert_eq!(dev.translate_partition_lba(2047), Ok(17247));
        assert!(dev.translate_partition_lba(2048).is_err());
    }
}

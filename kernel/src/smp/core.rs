//! IndOS Multicore Topology, State Machine & Firmware Discovery
//! Compliant with Bible §8.10 (SP-28), INDOS-SPEC-SMP-01, INV-SMP-001, and M6 SMP.

use crate::arch::aarch64::cpu::{CpuFeatures, CpuImplementer, CpuPart};
use crate::mm::dtb::{DtbCpuEnableMethod, DtbInventory};

pub type CpuId = u8;
pub const MAX_CPUS: usize = 8;

/// Operational lifecycle state of a CPU core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuState {
    Discovered,
    Starting,
    Online,
    Offline,
    Failed,
}

/// Heterogeneous microarchitecture cluster role (SM7150 Kryo 470 Silver/Gold or homogeneous).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuClusterKind {
    Unknown,
    Homogeneous,
    Little,
    Big,
}

/// CPU Core Descriptor mapping physical hardware identity (`MPIDR_EL1`) to logical CPU ID.
#[derive(Clone, Copy)]
pub struct CpuDescriptor {
    pub cpu_id: CpuId,
    pub mpidr: u64,
    pub state: CpuState,
    pub is_primary: bool,
    pub features: Option<CpuFeatures>,
    pub cluster: CpuClusterKind,
    pub hw_online: bool,
    pub psci_enabled: bool,
    pub startup_error: i64,
}

impl CpuDescriptor {
    pub const fn empty(id: CpuId) -> Self {
        Self {
            cpu_id: id,
            mpidr: 0,
            state: CpuState::Offline,
            is_primary: false,
            features: None,
            cluster: CpuClusterKind::Unknown,
            hw_online: false,
            psci_enabled: false,
            startup_error: 0,
        }
    }
}

#[inline]
const fn mask_mpidr_affinity(mpidr: u64) -> u64 {
    mpidr & 0x00FF_00FF_FFFF
}

/// Infers cluster role cleanly from DTB compatible string, SM7150 cluster conventions, or MIDR.
fn infer_cluster_from_dtb(compat: &str, mpidr: u64, total_cpus: usize, has_hetero_compat: bool) -> CpuClusterKind {
    if compat.contains("a76") || compat.contains("gold") || compat.contains("prime") {
        return CpuClusterKind::Big;
    }
    if compat.contains("a55") || compat.contains("silver") || compat.contains("little") {
        return CpuClusterKind::Little;
    }
    if compat.contains("kryo470") && total_cpus == 8 {
        let aff0 = mpidr & 0xFF;
        let aff1 = (mpidr >> 8) & 0xFF;
        let idx = if (mpidr & (1 << 24)) != 0 || (aff0 == 0 && aff1 > 0) {
            aff1
        } else {
            aff0
        };
        if idx >= 6 {
            return CpuClusterKind::Big;
        }
        return CpuClusterKind::Little;
    }
    if has_hetero_compat {
        CpuClusterKind::Little
    } else {
        CpuClusterKind::Homogeneous
    }
}

/// Global Multicore Management Controller
pub struct CpuManager {
    pub cpus: [CpuDescriptor; MAX_CPUS],
    pub online_count: usize,
    pub discovered_count: usize,
    pub available_mask: u8,
    pub online_mask: u8,
    pub primary_cpu_id: CpuId,
    pub psci_conduit: u8,
    pub psci_version: u32,
}

impl CpuManager {
    pub const fn new() -> Self {
        Self {
            cpus: [
                CpuDescriptor::empty(0),
                CpuDescriptor::empty(1),
                CpuDescriptor::empty(2),
                CpuDescriptor::empty(3),
                CpuDescriptor::empty(4),
                CpuDescriptor::empty(5),
                CpuDescriptor::empty(6),
                CpuDescriptor::empty(7),
            ],
            online_count: 0,
            discovered_count: 0,
            available_mask: 0,
            online_mask: 0,
            primary_cpu_id: 0,
            psci_conduit: 0,
            psci_version: 0,
        }
    }

    /// Resets manager completely before building live DTB hardware topology.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Initializes the primary boot CPU (CPU 0)
    pub fn init_primary(&mut self, mpidr: u64) {
        self.cpus[0].cpu_id = 0;
        self.cpus[0].mpidr = mpidr;
        self.cpus[0].state = CpuState::Online;
        self.cpus[0].is_primary = true;
        self.cpus[0].hw_online = true;
        self.cpus[0].psci_enabled = true;
        self.cpus[0].startup_error = 0;
        self.primary_cpu_id = 0;
        self.online_mask |= 1 << 0;
        self.available_mask |= 1 << 0;
        self.online_count = self.online_mask.count_ones() as usize;
        if self.discovered_count == 0 {
            self.discovered_count = 1;
        }
    }

    /// Builds actual CPU topology from DTB `/cpus/cpu@*` and `/psci` without assuming 8 cores exist.
    /// Ensures the executing boot CPU is mapped to logical ID `0`.
    pub fn init_from_dtb_topology(
        &mut self,
        inv: &DtbInventory,
        boot_mpidr: u64,
        conduit: u8,
        psci_version: u32,
        boot_features: CpuFeatures,
    ) {
        self.reset();
        self.psci_conduit = conduit;
        self.psci_version = psci_version;

        let dt_count = inv.cpu_count.min(MAX_CPUS);
        if dt_count == 0 {
            self.init_primary(boot_mpidr);
            self.cpus[0].features = Some(boot_features);
            self.cpus[0].cluster = match boot_features.decoded_part {
                CpuPart::CortexA76 | CpuPart::Kryo470Gold => CpuClusterKind::Big,
                CpuPart::CortexA55 | CpuPart::Kryo470Silver => CpuClusterKind::Little,
                _ => CpuClusterKind::Homogeneous,
            };
            return;
        }

        let boot_aff = mask_mpidr_affinity(boot_mpidr);
        let has_hetero_compat = (0..dt_count).any(|i| {
            let c = inv.cpus[i].compat_str();
            c.contains("kryo470") || c.contains("a76") || c.contains("a55")
        });

        // Locate boot CPU in DTB entries so logical CPU 0 always corresponds to boot CPU
        let boot_dt_idx = (0..dt_count)
            .find(|&i| mask_mpidr_affinity(inv.cpus[i].mpidr) == boot_aff)
            .unwrap_or(0);

        let mut logical_order = [0usize; MAX_CPUS];
        logical_order[0] = boot_dt_idx;
        let mut slot = 1usize;
        for i in 0..dt_count {
            if i != boot_dt_idx && slot < MAX_CPUS {
                logical_order[slot] = i;
                slot += 1;
            }
        }

        for lid in 0..dt_count {
            let dt_i = logical_order[lid];
            let entry = &inv.cpus[dt_i];
            let is_boot = lid == 0;
            let raw_mpidr = if is_boot { boot_mpidr } else { entry.mpidr };
            let psci_ok = entry.enable_method == DtbCpuEnableMethod::Psci
                || (entry.enable_method == DtbCpuEnableMethod::Unspecified && inv.psci.found);

            let mut desc = CpuDescriptor::empty(lid as u8);
            desc.mpidr = raw_mpidr;
            desc.is_primary = is_boot;
            desc.psci_enabled = psci_ok;
            desc.cluster = infer_cluster_from_dtb(
                entry.compat_str(),
                raw_mpidr,
                dt_count,
                has_hetero_compat,
            );
            if is_boot {
                desc.state = CpuState::Online;
                desc.hw_online = true;
                desc.features = Some(boot_features);
                self.available_mask |= 1u8 << lid;
                self.online_mask |= 1u8 << lid;
            } else if !entry.status_ok {
                desc.state = CpuState::Offline;
            } else {
                desc.state = CpuState::Discovered;
                self.available_mask |= 1u8 << lid;
            }
            self.cpus[lid] = desc;
        }

        self.discovered_count = dt_count;
        self.primary_cpu_id = 0;
        self.online_count = self.online_mask.count_ones() as usize;
    }

    pub fn mark_starting(&mut self, cpu_id: CpuId) -> Result<(), &'static str> {
        let id = cpu_id as usize;
        if id >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID");
        }
        if matches!(self.cpus[id].state, CpuState::Offline | CpuState::Failed) {
            return Err("EINVAL: CPU disabled or failed");
        }
        self.cpus[id].state = CpuState::Starting;
        self.cpus[id].startup_error = 0;
        Ok(())
    }

    pub fn mark_hw_online(&mut self, cpu_id: CpuId, mpidr: u64, features: CpuFeatures) -> Result<(), &'static str> {
        let id = cpu_id as usize;
        if id >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID");
        }
        self.cpus[id].mpidr = mpidr;
        self.cpus[id].state = CpuState::Online;
        self.cpus[id].hw_online = true;
        self.cpus[id].startup_error = 0;
        self.cpus[id].features = Some(features);
        self.cpus[id].cluster = match (features.decoded_implementer, features.decoded_part) {
            (CpuImplementer::Qualcomm, CpuPart::Kryo470Gold)
            | (CpuImplementer::Arm, CpuPart::CortexA76) => CpuClusterKind::Big,
            (CpuImplementer::Qualcomm, CpuPart::Kryo470Silver)
            | (CpuImplementer::Arm, CpuPart::CortexA55) => CpuClusterKind::Little,
            _ => {
                if self.cpus[id].cluster == CpuClusterKind::Unknown {
                    CpuClusterKind::Homogeneous
                } else {
                    self.cpus[id].cluster
                }
            }
        };
        self.available_mask |= 1u8 << id;
        self.online_mask |= 1u8 << id;
        self.online_count = self.online_mask.count_ones() as usize;
        if id + 1 > self.discovered_count {
            self.discovered_count = id + 1;
        }
        Ok(())
    }

    pub fn mark_failed(&mut self, cpu_id: CpuId, error_code: i64) {
        let id = cpu_id as usize;
        if id < MAX_CPUS {
            self.cpus[id].state = CpuState::Failed;
            self.cpus[id].hw_online = false;
            self.cpus[id].startup_error = error_code;
            self.online_mask &= !(1u8 << id);
            self.online_count = self.online_mask.count_ones() as usize;
        }
    }

    pub fn mark_offline(&mut self, cpu_id: CpuId) {
        let id = cpu_id as usize;
        if id < MAX_CPUS && id != 0 {
            self.cpus[id].state = CpuState::Offline;
            self.cpus[id].hw_online = false;
            self.online_mask &= !(1u8 << id);
            self.online_count = self.online_mask.count_ones() as usize;
        }
    }

    /// Software secondary bringup helper preserved for Stage 85 / host state-machine unit verification.
    pub fn bringup_secondary(&mut self, cpu_id: CpuId, mpidr: u64) -> Result<(), &'static str> {
        let id = cpu_id as usize;
        if id >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID (exceeds MAX_CPUS)");
        }
        if self.cpus[id].state == CpuState::Online {
            return Err("EALREADY: CPU core already Online");
        }
        if id == 0 {
            return Err("EINVAL: Cannot bringup primary CPU 0 as secondary");
        }

        self.cpus[id].cpu_id = cpu_id;
        self.cpus[id].mpidr = mpidr;
        self.cpus[id].state = CpuState::Starting;
        self.cpus[id].is_primary = false;

        self.cpus[id].state = CpuState::Online;
        self.online_mask |= 1u8 << id;
        self.available_mask |= 1u8 << id;
        self.online_count = self.online_mask.count_ones() as usize;
        if id + 1 > self.discovered_count {
            self.discovered_count = id + 1;
        }

        Ok(())
    }

    /// Records and validates CPU capabilities (`CpuFeatures`) for the specified core.
    pub fn set_features(&mut self, cpu_id: CpuId, features: CpuFeatures) -> Result<(), &'static str> {
        let id = cpu_id as usize;
        if id >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID");
        }
        features.validate_dual_granule_support()?;
        self.cpus[id].features = Some(features);
        Ok(())
    }

    #[inline]
    pub fn is_online(&self, cpu_id: CpuId) -> bool {
        let id = cpu_id as usize;
        if id < MAX_CPUS {
            self.cpus[id].state == CpuState::Online
        } else {
            false
        }
    }

    #[inline]
    pub fn logical_id_for_mpidr(&self, mpidr: u64) -> Option<CpuId> {
        let target_aff = mask_mpidr_affinity(mpidr);
        for id in 0..self.discovered_count.min(MAX_CPUS) {
            if mask_mpidr_affinity(self.cpus[id].mpidr) == target_aff {
                return Some(id as CpuId);
            }
        }
        None
    }

    #[inline]
    pub const fn online_cpu_mask(&self) -> u8 {
        self.online_mask
    }

    #[inline]
    pub const fn available_cpu_mask(&self) -> u8 {
        self.available_mask
    }

    pub fn get_cpu(&self, cpu_id: CpuId) -> Option<&CpuDescriptor> {
        let id = cpu_id as usize;
        if id < MAX_CPUS {
            Some(&self.cpus[id])
        } else {
            None
        }
    }

    pub fn get_features(&self, cpu_id: CpuId) -> Option<&CpuFeatures> {
        let id = cpu_id as usize;
        if id < MAX_CPUS {
            self.cpus[id].features.as_ref()
        } else {
            None
        }
    }
}

//! Per-Process Capability Table and Slot Management for IndK
//! Compliant with Bible §8.8 / §10 and Machine Invariants INV-CAP-001 & INV-CAP-002.

use crate::capability::rights::CapRights;
use crate::object::{KObjectId, KObjectTable};
use crate::syscall::{EBADF, EINVAL, ENOMEM, EPERM};
use crate::task::ProcessId;

pub type CapHandle = u32;
pub const MAX_CAPABILITIES: usize = 64;

/// Unpacks the 16-bit slot index from a capability handle
pub const fn cap_handle_index(handle: CapHandle) -> usize {
    (handle & 0xFFFF) as usize
}

/// Unpacks the 16-bit generation from a capability handle (0 if unversioned)
pub const fn cap_handle_generation(handle: CapHandle) -> u16 {
    ((handle >> 16) & 0xFFFF) as u16
}

/// Constructs an unforgeable capability handle encoding slot index and generation
pub const fn make_cap_handle(index: usize, generation: u16) -> CapHandle {
    ((generation as u32) << 16) | (index as u32 & 0xFFFF)
}

/// Typed kernel object references guarded by capabilities
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapType {
    Empty,
    Object(KObjectId), // Typed first-class kernel object handle (INV-CAP-003)
    Endpoint(u32),     // Synchronous IPC Endpoint ID
    Notification(u32), // Asynchronous notification ID
    Process(ProcessId),
    MemoryRegion { base: usize, size: usize },
    Shm(u32),          // Kernel-managed refcounted shared memory object (`ShmId`)
    SyscallBitmap(u64),
    File(u64),         // Capability-mediated VFS node ID (REQ-KRN-106)
    Device(u32),       // Capability-governed device binding (REQ-KRN-107, INV-DRV-001)
    Interrupt(u32),    // Capability-authenticated IRQ subscription & ACK (INV-DRV-002)
    DmaWindow(u32),    // Capability-bounded DMA/IOMMU memory window (INV-DRV-003)
}

/// Unforgeable capability access control token
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capability {
    pub cap_type: CapType,
    pub rights: CapRights,
    pub badge: u64,
    pub is_valid: bool,
    pub parent_slot: Option<u32>, // Lineage tracking within table (INV-CAP-002)
    pub parent_pid: Option<ProcessId>, // Process ID of parent capability (INV-CAP-002)
    pub parent_handle: Option<CapHandle>, // Handle in parent's namespace (INV-CAP-002)
}

impl Capability {
    pub const fn empty() -> Self {
        Self {
            cap_type: CapType::Empty,
            rights: CapRights::NONE,
            badge: 0,
            is_valid: false,
            parent_slot: None,
            parent_pid: None,
            parent_handle: None,
        }
    }

    pub const fn new(cap_type: CapType, rights: CapRights, badge: u64) -> Self {
        Self {
            cap_type,
            rights,
            badge,
            is_valid: true,
            parent_slot: None,
            parent_pid: None,
            parent_handle: None,
        }
    }

    /// Checks if this capability wraps a first-class KObject
    pub fn is_object(&self) -> bool {
        matches!(self.cap_type, CapType::Object(_))
    }

    /// Returns the underlying KObjectId if this is an object capability
    pub fn kobject_id(&self) -> Option<KObjectId> {
        match self.cap_type {
            CapType::Object(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapTable {
    pub slots: [Capability; MAX_CAPABILITIES],
    pub generations: [u16; MAX_CAPABILITIES],
}

impl CapTable {
    pub const fn new() -> Self {
        Self {
            slots: [Capability::empty(); MAX_CAPABILITIES],
            generations: [1; MAX_CAPABILITIES],
        }
    }

    /// Allocates the first available empty slot and stores the capability, returning an unforgeable handle
    pub fn insert(&mut self, cap: Capability) -> Result<CapHandle, i64> {
        for i in 0..MAX_CAPABILITIES {
            if !self.slots[i].is_valid {
                self.slots[i] = cap;
                let gen = self.generations[i];
                return Ok(make_cap_handle(i, gen));
            }
        }
        Err(ENOMEM)
    }

    /// Inserts a capability into a designated slot index
    pub fn insert_at(&mut self, slot_idx: usize, cap: Capability) -> Result<CapHandle, i64> {
        if slot_idx >= MAX_CAPABILITIES {
            return Err(EINVAL);
        }
        self.slots[slot_idx] = cap;
        let gen = self.generations[slot_idx];
        Ok(make_cap_handle(slot_idx, gen))
    }

    /// Looks up a capability by handle, verifying slot bounds and non-zero generation match (anti-forgery & anti-ABA)
    pub fn get(&self, handle: CapHandle) -> Result<&Capability, i64> {
        let idx = cap_handle_index(handle);
        let gen = cap_handle_generation(handle);
        if idx >= MAX_CAPABILITIES || gen == 0 || self.generations[idx] != gen {
            return Err(EBADF);
        }
        let cap = &self.slots[idx];
        if !cap.is_valid {
            return Err(EBADF);
        }
        Ok(cap)
    }

    /// Looks up a capability by handle mutably, verifying slot bounds and non-zero generation match
    pub fn get_mut(&mut self, handle: CapHandle) -> Result<&mut Capability, i64> {
        let idx = cap_handle_index(handle);
        let gen = cap_handle_generation(handle);
        if idx >= MAX_CAPABILITIES || gen == 0 || self.generations[idx] != gen {
            return Err(EBADF);
        }
        let cap = &mut self.slots[idx];
        if !cap.is_valid {
            return Err(EBADF);
        }
        Ok(cap)
    }

    /// Mints a derived capability with attenuated rights (INV-CAP-001)
    /// Monotonic Attenuation: target_rights MUST be a subset of parent rights.
    pub fn mint(
        &mut self,
        src_handle: CapHandle,
        target_rights: CapRights,
        badge: u64,
    ) -> Result<CapHandle, i64> {
        let cap_type = {
            let src = self.get(src_handle)?;
            // Check that source capability has GRANT authority
            if !src.rights.contains(CapRights::GRANT) {
                return Err(EPERM);
            }
            // Enforce Monotonic Attenuation (INV-CAP-001):
            // Cannot grant rights not possessed by source capability!
            if !src.rights.can_attenuate_to(target_rights) {
                return Err(EPERM);
            }
            src.cap_type
        };

        let mut derived_cap = Capability::new(cap_type, target_rights, badge);
        derived_cap.parent_slot = Some(cap_handle_index(src_handle) as u32);
        derived_cap.parent_handle = Some(src_handle);

        self.insert(derived_cap)
    }

    /// Mints a derived capability with monotonic rights attenuation and object reference tracking (INV-CAP-001, INV-CAP-003)
    pub fn mint_object_cap(
        &mut self,
        src_handle: CapHandle,
        target_rights: CapRights,
        badge: u64,
        obj_table: &mut KObjectTable,
    ) -> Result<CapHandle, i64> {
        let cap_type = {
            let src = self.get(src_handle)?;
            if !src.rights.contains(CapRights::GRANT) {
                return Err(EPERM);
            }
            if !src.rights.can_attenuate_to(target_rights) {
                return Err(EPERM);
            }
            src.cap_type
        };

        if let CapType::Object(kobj_id) = cap_type {
            obj_table.retain(kobj_id)?;
        }

        let mut derived_cap = Capability::new(cap_type, target_rights, badge);
        derived_cap.parent_slot = Some(cap_handle_index(src_handle) as u32);

        match self.insert(derived_cap) {
            Ok(h) => Ok(h),
            Err(e) => {
                if let CapType::Object(kobj_id) = cap_type {
                    let _ = obj_table.release(kobj_id);
                }
                Err(e)
            }
        }
    }

    /// Revokes a capability and recursively invalidates all derived child capabilities (INV-CAP-002)
    /// Returns the total number of capability slots invalidated.
    pub fn revoke(&mut self, handle: CapHandle) -> Result<usize, i64> {
        let idx = cap_handle_index(handle);
        let gen = cap_handle_generation(handle);
        if idx >= MAX_CAPABILITIES || !self.slots[idx].is_valid || gen == 0 || self.generations[idx] != gen {
            return Err(EBADF);
        }

        // Invalidate root slot and advance generation counter
        self.slots[idx].is_valid = false;
        self.slots[idx].cap_type = CapType::Empty;
        self.slots[idx].rights = CapRights::NONE;
        self.generations[idx] = self.generations[idx].wrapping_add(1);
        if self.generations[idx] == 0 {
            self.generations[idx] = 1;
        }
        let mut revoked_count = 1;

        // Cascade revocation to all child slots (INV-CAP-002 Revocation Soundness)
        let mut cascade = true;
        while cascade {
            cascade = false;
            for i in 0..MAX_CAPABILITIES {
                if self.slots[i].is_valid {
                    if let Some(parent) = self.slots[i].parent_slot {
                        let parent_idx = cap_handle_index(parent);
                        if parent_idx < MAX_CAPABILITIES && !self.slots[parent_idx].is_valid {
                            self.slots[i].is_valid = false;
                            self.slots[i].cap_type = CapType::Empty;
                            self.slots[i].rights = CapRights::NONE;
                            self.generations[i] = self.generations[i].wrapping_add(1);
                            if self.generations[i] == 0 {
                                self.generations[i] = 1;
                            }
                            revoked_count += 1;
                            cascade = true; // continue checking downstream dependencies
                        }
                    }
                }
            }
        }

        Ok(revoked_count)
    }

    /// Checks if the table contains a valid capability matching the predicate
    pub fn has_capability<F>(&self, predicate: F) -> bool
    where
        F: Fn(&Capability) -> bool,
    {
        for slot in self.slots.iter() {
            if slot.is_valid && predicate(slot) {
                return true;
            }
        }
        false
    }

    /// Revokes any capability matching a specific badge, invalidating the slot
    pub fn revoke_by_badge(&mut self, badge: u64) -> usize {
        let mut count = 0;
        for i in 0..MAX_CAPABILITIES {
            if self.slots[i].is_valid && self.slots[i].badge == badge {
                self.slots[i].is_valid = false;
                self.slots[i].cap_type = CapType::Empty;
                self.slots[i].rights = CapRights::NONE;
                self.generations[i] = self.generations[i].wrapping_add(1);
                if self.generations[i] == 0 {
                    self.generations[i] = 1;
                }
                count += 1;
            }
        }
        count
    }

    /// Drops a single capability slot cleanly without cascading parent/sibling authorities.
    pub fn drop_slot(&mut self, handle: CapHandle) -> Result<Capability, i64> {
        let idx = cap_handle_index(handle);
        let gen = cap_handle_generation(handle);
        if idx >= MAX_CAPABILITIES || !self.slots[idx].is_valid || gen == 0 || self.generations[idx] != gen {
            return Err(EBADF);
        }
        let prev = self.slots[idx];
        self.slots[idx] = Capability::empty();
        self.generations[idx] = self.generations[idx].wrapping_add(1);
        if self.generations[idx] == 0 {
            self.generations[idx] = 1;
        }
        Ok(prev)
    }

    /// Revokes a capability and recursively invalidates all derived child capabilities (INV-CAP-002),
    /// releasing KObject references in KObjectTable (INV-CAP-003).
    /// Returns the total number of capability slots invalidated.
    pub fn revoke_with_objects(
        &mut self,
        handle: CapHandle,
        obj_table: &mut KObjectTable,
    ) -> Result<usize, i64> {
        let idx = cap_handle_index(handle);
        let gen = cap_handle_generation(handle);
        if idx >= MAX_CAPABILITIES || !self.slots[idx].is_valid || gen == 0 || self.generations[idx] != gen {
            return Err(EBADF);
        }

        let mut to_revoke = [false; MAX_CAPABILITIES];
        to_revoke[idx] = true;

        let mut cascade = true;
        while cascade {
            cascade = false;
            for i in 0..MAX_CAPABILITIES {
                if !to_revoke[i] && self.slots[i].is_valid {
                    if let Some(parent) = self.slots[i].parent_slot {
                        let parent_idx = cap_handle_index(parent);
                        if parent_idx < MAX_CAPABILITIES && to_revoke[parent_idx] {
                            to_revoke[i] = true;
                            cascade = true;
                        }
                    }
                }
            }
        }

        let mut revoked_count = 0;
        for i in 0..MAX_CAPABILITIES {
            if to_revoke[i] && self.slots[i].is_valid {
                let old_type = self.slots[i].cap_type;
                self.slots[i].is_valid = false;
                self.slots[i].cap_type = CapType::Empty;
                self.slots[i].rights = CapRights::NONE;
                self.slots[i].parent_slot = None;
                self.slots[i].parent_pid = None;
                self.slots[i].parent_handle = None;
                self.generations[i] = self.generations[i].wrapping_add(1);
                if self.generations[i] == 0 {
                    self.generations[i] = 1;
                }
                revoked_count += 1;

                if let CapType::Object(kobj_id) = old_type {
                    let _ = obj_table.release(kobj_id);
                }
            }
        }

        Ok(revoked_count)
    }

    /// Delegates a capability to another process's capability table with monotonic rights attenuation
    pub fn delegate_to(
        &self,
        src_handle: CapHandle,
        target_rights: CapRights,
        target_table: &mut CapTable,
    ) -> Result<CapHandle, i64> {
        let src = self.get(src_handle)?;
        if !src.rights.contains(CapRights::GRANT) {
            return Err(EPERM);
        }
        if !src.rights.can_attenuate_to(target_rights) {
            return Err(EPERM);
        }

        let delegated_cap = Capability::new(src.cap_type, target_rights, src.badge);
        target_table.insert(delegated_cap)
    }

    /// Delegates an object capability to another capability table with monotonic rights attenuation
    /// and object reference count increment (INV-CAP-001, INV-CAP-003)
    pub fn delegate_object_to(
        &self,
        src_handle: CapHandle,
        target_rights: CapRights,
        target_table: &mut CapTable,
        obj_table: &mut KObjectTable,
    ) -> Result<CapHandle, i64> {
        let src = self.get(src_handle)?;
        if !src.rights.contains(CapRights::GRANT) {
            return Err(EPERM);
        }
        if !src.rights.can_attenuate_to(target_rights) {
            return Err(EPERM);
        }

        if let CapType::Object(kobj_id) = src.cap_type {
            obj_table.retain(kobj_id)?;
        }

        let delegated_cap = Capability::new(src.cap_type, target_rights, src.badge);
        match target_table.insert(delegated_cap) {
            Ok(h) => Ok(h),
            Err(e) => {
                if let CapType::Object(kobj_id) = src.cap_type {
                    let _ = obj_table.release(kobj_id);
                }
                Err(e)
            }
        }
    }

    /// Returns the number of currently active capability slots
    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_valid).count()
    }
}

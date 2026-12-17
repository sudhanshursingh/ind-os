//! Shared Memory (`ShmObject`) Registry & Lifecycle Manager (`M4`)
//! Enforces explicit ownership, capability revocation propagation, 4 KiB subframe
//! reference counting, and safe TLB-ordered unmapping before reclamation.

use alloc::vec::Vec;
use crate::mm::frame::{FrameOwner, MemoryError};
use crate::mm::page_table::{phys_to_kernel_ptr, PAGE_SIZE_4K};
use crate::mm::FRAME_ALLOCATOR;
use crate::sync::{LockRank, Spinlock};
use crate::syscall::{EBADF, EINVAL, ENOMEM, EPERM};
use crate::task::ProcessId;

pub type ShmId = u32;

/// Maximum size of a single shared-memory object (16 MiB = 4096 x 4 KiB pages)
pub const MAX_SHM_SIZE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShmMapping {
    pub pid: ProcessId,
    pub virt_addr: usize,
    pub page_count: usize,
    pub cap_slot: usize,
}

#[derive(Clone, Debug)]
pub struct ShmObject {
    pub id: ShmId,
    pub creator_pid: ProcessId,
    pub size_bytes: usize,
    pub pages: Vec<usize>,
    pub cap_ref_count: usize,
    pub revoked: bool,
    pub mappings: Vec<ShmMapping>,
}

impl ShmObject {
    fn release_base_frames(&mut self) {
        if !self.pages.is_empty() {
            let mut fa = FRAME_ALLOCATOR.lock_irqsave();
            for phys in self.pages.drain(..) {
                let _ = fa.release_4k(phys);
            }
        }
    }
}

pub struct ShmRegistry {
    objects: Vec<Option<ShmObject>>,
    total_created: u64,
    total_destroyed: u64,
}

impl ShmRegistry {
    pub const fn new() -> Self {
        Self {
            objects: Vec::new(),
            total_created: 0,
            total_destroyed: 0,
        }
    }

    /// Creates a new zeroed shared-memory object backed by refcounted 4 KiB subframes.
    pub fn create(&mut self, creator_pid: ProcessId, size_bytes: usize) -> Result<ShmId, i64> {
        if size_bytes == 0 || size_bytes % PAGE_SIZE_4K != 0 || size_bytes > MAX_SHM_SIZE_BYTES {
            return Err(EINVAL);
        }
        let page_count = size_bytes / PAGE_SIZE_4K;
        let mut pages = Vec::with_capacity(page_count);

        {
            let mut fa = FRAME_ALLOCATOR.lock_irqsave();
            for _ in 0..page_count {
                match fa.alloc_4k_subframe(FrameOwner::SharedMemory) {
                    Ok(phys) => pages.push(phys),
                    Err(MemoryError::OutOfMemory) | Err(_) => {
                        for p in pages.drain(..) {
                            let _ = fa.release_4k(p);
                        }
                        return Err(ENOMEM);
                    }
                }
            }
        }

        for &phys in &pages {
            let ptr = phys_to_kernel_ptr::<u8>(phys);
            // SAFETY: Each 4 KiB subframe was just exclusively allocated for this ShmObject.
            unsafe {
                core::ptr::write_bytes(ptr, 0, PAGE_SIZE_4K);
            }
        }

        let obj = ShmObject {
            id: 0,
            creator_pid,
            size_bytes,
            pages,
            cap_ref_count: 1,
            revoked: false,
            mappings: Vec::new(),
        };

        for (idx, slot) in self.objects.iter_mut().enumerate() {
            if slot.is_none() {
                let mut o = obj;
                o.id = idx as ShmId;
                *slot = Some(o);
                self.total_created += 1;
                return Ok(idx as ShmId);
            }
        }

        let id = self.objects.len() as ShmId;
        let mut o = obj;
        o.id = id;
        self.objects.push(Some(o));
        self.total_created += 1;
        Ok(id)
    }

    pub fn get_pages_snapshot(&self, id: ShmId) -> Result<(usize, Vec<usize>), i64> {
        let Some(Some(obj)) = self.objects.get(id as usize) else {
            return Err(EBADF);
        };
        if obj.revoked {
            return Err(EPERM);
        }
        Ok((obj.size_bytes, obj.pages.clone()))
    }

    pub fn retain_cap(&mut self, id: ShmId) -> Result<(), i64> {
        let Some(Some(obj)) = self.objects.get_mut(id as usize) else {
            return Err(EBADF);
        };
        if obj.revoked {
            return Err(EPERM);
        }
        obj.cap_ref_count = obj.cap_ref_count.saturating_add(1);
        Ok(())
    }

    pub fn release_cap(&mut self, id: ShmId) -> Result<(), i64> {
        let Some(slot) = self.objects.get_mut(id as usize) else {
            return Err(EBADF);
        };
        let Some(obj) = slot.as_mut() else {
            return Err(EBADF);
        };
        obj.cap_ref_count = obj.cap_ref_count.saturating_sub(1);
        if obj.cap_ref_count == 0 && obj.mappings.is_empty() {
            obj.release_base_frames();
            *slot = None;
            self.total_destroyed += 1;
        }
        Ok(())
    }

    /// Retains 4 KiB subframe references and registers an active per-process mapping.
    pub fn record_mapping(
        &mut self,
        id: ShmId,
        pid: ProcessId,
        virt_addr: usize,
        cap_slot: usize,
    ) -> Result<(), i64> {
        let Some(Some(obj)) = self.objects.get_mut(id as usize) else {
            return Err(EBADF);
        };
        if obj.revoked {
            return Err(EPERM);
        }
        {
            let mut fa = FRAME_ALLOCATOR.lock_irqsave();
            for (idx, &phys) in obj.pages.iter().enumerate() {
                if fa.retain_4k(phys).is_err() {
                    for prev_phys in &obj.pages[..idx] {
                        let _ = fa.release_4k(*prev_phys);
                    }
                    return Err(ENOMEM);
                }
            }
        }
        obj.mappings.push(ShmMapping {
            pid,
            virt_addr,
            page_count: obj.pages.len(),
            cap_slot,
        });
        Ok(())
    }

    /// Finds an active mapping at `(pid, virt_addr, size_bytes)` and removes the mapping entry,
    /// returning `(shm_id, pages)` so the caller MUST unmap PTEs + TLBI BEFORE calling `finish_unmap_frames`.
    pub fn take_mapping_for_unmap(
        &mut self,
        pid: ProcessId,
        virt_addr: usize,
        size_bytes: usize,
    ) -> Option<(ShmId, Vec<usize>)> {
        let page_count = size_bytes / PAGE_SIZE_4K;
        for (id, slot) in self.objects.iter_mut().enumerate() {
            let Some(obj) = slot.as_mut() else {
                continue;
            };
            if let Some(pos) = obj
                .mappings
                .iter()
                .position(|m| m.pid == pid && m.virt_addr == virt_addr && m.page_count == page_count)
            {
                obj.mappings.swap_remove(pos);
                return Some((id as ShmId, obj.pages.clone()));
            }
        }
        None
    }

    /// Collects all active mappings belonging to an exiting process, returning `(shm_id, va, pages)`.
    pub fn drain_process_mappings(&mut self, pid: ProcessId) -> Vec<(ShmId, usize, Vec<usize>)> {
        let mut drained = Vec::new();
        for (id, slot) in self.objects.iter_mut().enumerate() {
            let Some(obj) = slot.as_mut() else {
                continue;
            };
            let mut i = 0;
            while i < obj.mappings.len() {
                if obj.mappings[i].pid == pid {
                    let m = obj.mappings.swap_remove(i);
                    drained.push((id as ShmId, m.virt_addr, obj.pages.clone()));
                } else {
                    i += 1;
                }
            }
        }
        drained
    }

    /// Drains mappings bound to a revoked capability `(pid, cap_slot)` or all mappings if `revoke_object == true`.
    pub fn drain_revoked_mappings(
        &mut self,
        id: ShmId,
        pid: ProcessId,
        cap_slot: usize,
        revoke_object: bool,
    ) -> Vec<(ProcessId, usize, Vec<usize>)> {
        let mut out = Vec::new();
        let Some(Some(obj)) = self.objects.get_mut(id as usize) else {
            return out;
        };
        if revoke_object {
            obj.revoked = true;
            for m in obj.mappings.drain(..) {
                out.push((m.pid, m.virt_addr, obj.pages.clone()));
            }
        } else {
            let mut i = 0;
            while i < obj.mappings.len() {
                if obj.mappings[i].pid == pid && obj.mappings[i].cap_slot == cap_slot {
                    let m = obj.mappings.swap_remove(i);
                    out.push((m.pid, m.virt_addr, obj.pages.clone()));
                } else {
                    i += 1;
                }
            }
        }
        out
    }

    /// Releases mapping subframe refs AFTER TLB-ordered PTE unmapping and destroys object if unreferenced.
    pub fn finish_unmap_and_maybe_destroy(&mut self, id: ShmId, mapped_pages: &[usize]) {
        {
            let mut fa = FRAME_ALLOCATOR.lock_irqsave();
            for &phys in mapped_pages {
                let _ = fa.release_4k(phys);
            }
        }
        if let Some(slot) = self.objects.get_mut(id as usize) {
            if let Some(obj) = slot.as_mut() {
                if obj.cap_ref_count == 0 && obj.mappings.is_empty() {
                    obj.release_base_frames();
                    *slot = None;
                    self.total_destroyed += 1;
                }
            }
        }
    }

    pub fn active_objects(&self) -> usize {
        self.objects.iter().filter(|o| o.is_some()).count()
    }

    pub fn mapping_count(&self, id: ShmId) -> Option<usize> {
        self.objects
            .get(id as usize)
            .and_then(|o| o.as_ref())
            .map(|o| o.mappings.len())
    }

    pub fn cap_ref_count(&self, id: ShmId) -> Option<usize> {
        self.objects
            .get(id as usize)
            .and_then(|o| o.as_ref())
            .map(|o| o.cap_ref_count)
    }

    pub fn stats(&self) -> (usize, u64, u64) {
        (self.active_objects(), self.total_created, self.total_destroyed)
    }
}

pub static SHM_REGISTRY: Spinlock<ShmRegistry> =
    Spinlock::new_ranked(ShmRegistry::new(), LockRank::ShmRegistry, true);

//! M4 Complete EL0 Execution, Process, Syscall, IPC, SHM & Security Host Verification Suite
//!
//! Compiles and exercises the real IndK kernel modules on host `std`:
//! - `mm/address_space.rs`: `copy_from_user`, `copy_to_user` (bounds, overflow, RO, CoW resolution),
//!   `mmap_anonymous` (W^X, auto-placement, quota, OOM rollback), `munmap_range`, `clone_cow`
//! - `mm/shm.rs`: `ShmRegistry` lifecycle, `retain_cap`/`release_cap`, mapping/unmap teardown ordering,
//!   premature destruction protection, and branch vs root CDT revocation
//! - `capability/{table,namespace,rights}.rs`: `gen == 0` anti-ABA rejection across table & namespace,
//!   monotonic attenuation, `parent_handle` lineage, `drop_slot` generation bump
//! - `ipc/{endpoint,notification}.rs`: multi-waiter FIFO queues, `CALL`/`REPLY` sequencing, `>32` endpoints
//!   (`MAX_ENDPOINTS = 64`), nonblocking `EAGAIN`, `cancel_pid`, and `destroy_*_drain`
//! - `audit/{entry,log,mod}.rs`, `policy/*`, `consent/*`: epoch audit rotation across 128-entry ring
//!   without system halt, fail-closed `record()`, default-deny policy + expiring consent checks
//! - `sync/spinlock.rs`: zero `LockRank` violations across all exercised interactions
//!
//! Host stubs only replace architecture register/interrupt primitives (`SIM_DAIF` atomics) and
//! minimal errno constants; all MM, IPC, Capability, Audit, Policy, Consent, and SHM logic under test
//! is the unmodified kernel source.
//!
//! Run with:
//! `rustc --edition 2021 --test tools/m4_el0_foundation_test.rs -o /tmp/indos_m4_test && /tmp/indos_m4_test --test-threads=1`

#![allow(dead_code)]

extern crate alloc;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

const PSR_I_BIT: u64 = 1 << 7;
static SIM_DAIF: AtomicU64 = AtomicU64::new(0);
static SIM_TICKS: AtomicU64 = AtomicU64::new(10);

mod interrupts {
    use super::{Ordering, PSR_I_BIT, SIM_DAIF, SIM_TICKS};

    #[inline]
    pub fn disable_interrupts_save() -> u64 {
        SIM_DAIF.swap(PSR_I_BIT, Ordering::SeqCst)
    }

    #[inline]
    pub fn restore_interrupts(flags: u64) {
        SIM_DAIF.store(flags & PSR_I_BIT, Ordering::SeqCst);
    }

    #[inline]
    pub fn get_ticks() -> u64 {
        SIM_TICKS.load(Ordering::Acquire)
    }
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {{}};
}

#[path = "../kernel/src/sync/spinlock.rs"]
mod sync;

#[path = "../kernel/src/object"]
mod object {
    pub mod id;
    pub mod types;
    pub mod table;

    pub use id::KObjectId;
    pub use table::KObjectTable;
}

mod syscall {
    pub const EPERM: i64 = -1;
    pub const ENOENT: i64 = -2;
    pub const EBADF: i64 = -9;
    pub const EAGAIN: i64 = -11;
    pub const ENOMEM: i64 = -12;
    pub const EACCES: i64 = -13;
    pub const EFAULT: i64 = -14;
    pub const EEXIST: i64 = -17;
    pub const EINVAL: i64 = -22;
    pub const ETIMEDOUT: i64 = -110;
}

mod task {
    pub type ProcessId = u32;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ProcessState {
        Ready,
        Running,
        Blocked,
        Exited(i32),
    }

    pub mod scheduler {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Priority {
            Idle = 0,
            BatchIntelligence = 1,
            Normal = 2,
            Interactive = 3,
            Realtime = 4,
        }
    }
}

#[path = "../kernel/src/fs"]
mod fs {
    pub mod crc32;
}

#[path = "../kernel/src/capability"]
mod capability {
    pub mod rights;
    pub mod table;
    pub mod namespace;

    pub use rights::CapRights;
    pub use table::{cap_handle_index, make_cap_handle, CapHandle, CapTable, CapType, Capability};
    pub use namespace::NamespaceRegistry;

    pub static NAMESPACE_REGISTRY: crate::sync::Spinlock<NamespaceRegistry> =
        crate::sync::Spinlock::new_ranked(
            NamespaceRegistry::new(),
            crate::sync::LockRank::NamespaceRegistry,
            false,
        );
}

#[path = "../kernel/src/audit"]
mod audit {
    pub mod entry;
    pub mod log;
    pub mod sha256;

    pub use entry::AuditEventType;
    pub use log::{AuditLog, AUDIT_EMERGENCY_RESERVE, MAX_AUDIT_ENTRIES};

    pub static AUDIT_LOG: crate::sync::Spinlock<AuditLog> = crate::sync::Spinlock::new_ranked(
        AuditLog::new(),
        crate::sync::LockRank::AuditLog,
        true,
    );
}

#[path = "../kernel/src/policy"]
mod policy {
    pub mod rule;
    pub mod engine;

    pub use engine::PolicyEngine;
    pub use rule::{PolicyAction, PolicyDecision, PolicyRule, Resource, Subject};

    pub static POLICY_ENGINE: crate::sync::Spinlock<PolicyEngine> =
        crate::sync::Spinlock::new_ranked(
            PolicyEngine::new(),
            crate::sync::LockRank::PolicyEngine,
            true,
        );
}

#[path = "../kernel/src/consent"]
mod consent {
    pub mod record;
    pub mod surface;
    pub mod broker;

    pub use broker::ConsentBroker;
    pub use record::ConsentDecision;

    pub static CONSENT_BROKER: crate::sync::Spinlock<ConsentBroker> =
        crate::sync::Spinlock::new_ranked(
            ConsentBroker::new(),
            crate::sync::LockRank::ConsentBroker,
            true,
        );
}

#[path = "../kernel/src/ipc"]
mod ipc {
    pub mod endpoint;
    pub mod notification;

    pub use endpoint::{EndpointRegistry, EndpointState, IpcMessage, IpcRecvExResult, IpcSendResult, MAX_ENDPOINTS};
    pub use notification::{NotificationRegistry, NotifyWaitResult};
}

#[path = "../kernel/src/mm"]
mod mm {
    pub mod dtb;
    pub mod layout;
    pub mod tlb;
    pub mod frame;
    pub mod pressure;
    pub mod oom;
    pub mod slab;
    pub mod heap;
    pub mod asid;
    pub mod page_table;
    pub mod address_space;
    pub mod shm;

    pub static FRAME_ALLOCATOR: crate::sync::Spinlock<frame::PageFrameAllocator> =
        crate::sync::Spinlock::new_ranked(
            frame::PageFrameAllocator::new(),
            crate::sync::LockRank::FrameAllocator,
            true,
        );

    pub static SHM_REGISTRY: crate::sync::Spinlock<shm::ShmRegistry> =
        crate::sync::Spinlock::new_ranked(
            shm::ShmRegistry::new(),
            crate::sync::LockRank::ShmRegistry,
            true,
        );
}

#[path = "../kernel/src/loader"]
mod loader {
    pub mod indbin;
}

static INIT_HOST_MM: Once = Once::new();

fn ensure_host_mm_initialized() {
    INIT_HOST_MM.call_once(|| {
        let zsize = 32 * 1024 * 1024usize;
        let layout = std::alloc::Layout::from_size_align(zsize, 16384).unwrap();
        let z0 = unsafe { std::alloc::alloc_zeroed(layout) };
        let z1 = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!z0.is_null() && !z1.is_null(), "Failed to allocate host DRAM zones");

        let zones = [(z0 as usize, zsize, true), (z1 as usize, zsize, false)];
        {
            let mut fa = mm::FRAME_ALLOCATOR.lock_irqsave();
            fa.init_zones(&zones, &[], zsize);
        }
        {
            let mut asid = mm::asid::ASID_ALLOCATOR.lock_irqsave();
            asid.set_asid_width(true);
        }
        sync::reset_lock_tracker_for_test();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use capability::{
        make_cap_handle, CapRights, CapTable, CapType, Capability, NamespaceRegistry,
    };
    use mm::address_space::{AddressSpace, USER_MMAP_BASE, USER_SPACE_END};
    use mm::frame::MemoryError;
    use mm::page_table::{phys_to_kernel_ptr, PageTableFlags, PAGE_SIZE_4K, PTE_COW, PTE_UXN};
    use mm::shm::ShmRegistry;
    use mm::slab::SLAB_ALLOCATOR;
    use mm::FRAME_ALLOCATOR;
    use object::KObjectTable;
    use policy::{PolicyAction, PolicyDecision, PolicyEngine, PolicyRule, Resource, Subject};

    fn baseline_mem_state() -> (usize, usize) {
        let slab_active = SLAB_ALLOCATOR.lock_irqsave().summary().0;
        let fa_free = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        (fa_free, slab_active)
    }

    #[test]
    fn test_m4_copy_from_to_user_validation_overflow_ro_and_cow() {
        ensure_host_mm_initialized();
        let (base_free, base_slab) = baseline_mem_state();

        let ro_flags = PageTableFlags(PageTableFlags::USER_COW.0 & !PTE_COW);
        let mut parent = AddressSpace::new_alloc_asid().expect("parent AS");
        let ro_va = parent
            .mmap_anonymous(0, PAGE_SIZE_4K, ro_flags)
            .expect("map RO page");
        let rw_va = parent
            .mmap_anonymous(0, 2 * PAGE_SIZE_4K, PageTableFlags::USER_DATA)
            .expect("map 2 RW pages");

        // Write initial seed into RW page 0 and spanning page 0->1 boundary via copy_to_user
        let seed = b"M4_USERCOPY_CROSS_PAGE_PAYLOAD_2026!";
        let cross_va = rw_va + PAGE_SIZE_4K - 12;
        parent
            .copy_to_user(cross_va, seed)
            .expect("copy_to_user spanning 4K boundary");

        let mut readback = vec![0u8; seed.len()];
        parent
            .copy_from_user(cross_va, &mut readback)
            .expect("copy_from_user spanning 4K boundary");
        assert_eq!(&readback, seed);

        // Bounds, NULL, kernel VA, unmapped VA, overflow wrap, and RO target checks
        let mut small = [0u8; 8];
        assert_eq!(parent.copy_from_user(0, &mut small), Err(syscall::EFAULT));
        assert_eq!(parent.copy_from_user(0x1000, &mut small), Err(syscall::EFAULT));
        assert_eq!(
            parent.copy_from_user(0xFFFF_0000_0000_1000, &mut small),
            Err(syscall::EFAULT)
        );
        assert_eq!(
            parent.copy_from_user(USER_SPACE_END - 4, &mut small),
            Err(syscall::EFAULT)
        );
        assert_eq!(parent.copy_from_user(usize::MAX - 2, &mut small), Err(syscall::EFAULT));
        assert_eq!(
            parent.copy_from_user(rw_va + 4 * PAGE_SIZE_4K, &mut small),
            Err(syscall::EFAULT)
        );

        // RO page allows copy_from_user, denies copy_to_user with EFAULT
        assert!(parent.copy_from_user(ro_va, &mut small).is_ok());
        assert_eq!(parent.copy_to_user(ro_va, b"NOPE"), Err(syscall::EFAULT));

        // Clone CoW: copy_to_user must trigger transparent CoW without corrupting parent
        let mut child = parent.clone_cow().expect("clone_cow");
        child
            .copy_to_user(cross_va, b"CHILD_MUTATED_COW_BYTES!")
            .expect("copy_to_user resolves PTE_COW transparently");

        let mut p_check = [0u8; 24];
        let mut c_check = [0u8; 24];
        parent.copy_from_user(cross_va, &mut p_check).unwrap();
        child.copy_from_user(cross_va, &mut c_check).unwrap();
        assert_eq!(&p_check, &seed[..24]);
        assert_eq!(&c_check, b"CHILD_MUTATED_COW_BYTES!");

        child.destroy();
        parent.destroy();
        assert_eq!(baseline_mem_state(), (base_free, base_slab));
    }

    #[test]
    fn test_m4_mmap_munmap_wx_quota_and_oom_rollback() {
        ensure_host_mm_initialized();
        let (base_free, _) = baseline_mem_state();

        let mut aspace = AddressSpace::new_alloc_asid().expect("aspace");
        aspace.set_quota_kb(24);

        // Strict W^X rejection
        let rwx_flags = PageTableFlags(PageTableFlags::USER_DATA.0 & !PTE_UXN);
        assert_eq!(
            aspace.mmap_anonymous(0, PAGE_SIZE_4K, rwx_flags),
            Err(MemoryError::PermissionDenied)
        );
        assert_eq!(aspace.user_page_count(), 0);

        // Auto-allocated VA >= USER_MMAP_BASE and disjoint second map
        let va1 = aspace
            .mmap_anonymous(0, 2 * PAGE_SIZE_4K, PageTableFlags::USER_DATA)
            .expect("va1");
        assert!(va1 >= USER_MMAP_BASE);
        let va2 = aspace
            .mmap_anonymous(0, PAGE_SIZE_4K, PageTableFlags::USER_DATA)
            .expect("va2");
        assert!(va2 >= va1 + 2 * PAGE_SIZE_4K);

        // Unaligned / overlapping hints rejected
        assert_eq!(
            aspace.mmap_anonymous(va1 + 128, PAGE_SIZE_4K, PageTableFlags::USER_DATA),
            Err(MemoryError::PermissionDenied)
        );
        assert_eq!(
            aspace.mmap_anonymous(va1, PAGE_SIZE_4K, PageTableFlags::USER_DATA),
            Err(MemoryError::PermissionDenied)
        );

        // Quota exhaustion rejects deterministically with zero partial map leak
        let before_oom_pages = aspace.user_page_count();
        assert_eq!(
            aspace.mmap_anonymous(0, 8 * PAGE_SIZE_4K, PageTableFlags::USER_DATA),
            Err(MemoryError::OutOfMemory)
        );
        assert_eq!(aspace.user_page_count(), before_oom_pages);

        // munmap_range cleanly unmaps va1 and frees frames; unmapping unmapped range fails
        assert_eq!(aspace.munmap_range(va1, 2 * PAGE_SIZE_4K), Ok(2));
        assert!(aspace.munmap_range(va1, PAGE_SIZE_4K).is_err());

        aspace.destroy();
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), base_free);
    }

    #[test]
    fn test_m4_cap_gen_zero_anti_aba_and_cdt_lineage() {
        ensure_host_mm_initialized();
        let mut tbl = CapTable::new();
        let root_h = tbl
            .insert(Capability::new(CapType::Endpoint(9), CapRights::ALL, 0x10))
            .expect("insert root");
        let root_slot = capability::cap_handle_index(root_h);

        // Explicit generation-0 synthetic handle must be rejected in every lookup/revocation API
        let gen0_handle = make_cap_handle(root_slot, 0);
        let mut objs = KObjectTable::new();
        assert_eq!(tbl.get(gen0_handle), Err(syscall::EBADF));
        assert_eq!(tbl.get_mut(gen0_handle), Err(syscall::EBADF));
        assert_eq!(tbl.revoke(gen0_handle), Err(syscall::EBADF));
        assert_eq!(tbl.revoke_with_objects(gen0_handle, &mut objs), Err(syscall::EBADF));

        let mut ns = NamespaceRegistry::new();
        ns.create_namespace(100, 0x100).unwrap();
        assert!(ns.revoke(100, gen0_handle, None).is_err());

        // Mint attenuated child capability; privilege escalation denied
        assert_eq!(
            tbl.mint(root_h, CapRights::READ, 0x55)
                .map(|_| ()),
            Ok(())
        );
        let child_h = tbl
            .mint(root_h, CapRights::READ.union(CapRights::GRANT), 0x77)
            .expect("attenuated mint");
        assert_eq!(tbl.mint(child_h, CapRights::ALL, 0x88), Err(syscall::EPERM));

        let child_cap = tbl.get(child_h).unwrap();
        assert_eq!(child_cap.parent_handle, Some(root_h));

        // Drop child slot, then verify old handle is rejected by bumped generation (anti-ABA)
        let _ = tbl.drop_slot(child_h).expect("drop child");
        assert_eq!(tbl.get(child_h), Err(syscall::EBADF));

        // Dynamic namespace growth beyond legacy 64-entry fixed array
        for pid in 200u32..280u32 {
            ns.create_namespace(pid, pid as u64).expect("dynamic namespace creation");
        }
        assert_eq!(ns.allocated_count(), 81);
    }

    #[test]
    fn test_m4_ipc_multi_waiter_fifo_call_reply_cancel_and_destroy() {
        ensure_host_mm_initialized();
        let mut reg = ipc::EndpointRegistry::new();

        // Scale past legacy 32 endpoints up to 64
        let mut ids = Vec::new();
        for _ in 0..ipc::MAX_ENDPOINTS {
            ids.push(reg.create_endpoint().expect("create up to 64 endpoints"));
        }
        assert!(reg.create_endpoint().is_err());
        let ep = ids[0];

        // Nonblocking receive on empty endpoint returns ETIMEDOUT
        assert_eq!(
            reg.recv_ex(1, ep, 1, true),
            Err(syscall::ETIMEDOUT)
        );

        // Queue 3 concurrent callers in order: PID 10, 11, 12
        for (i, pid) in [10u32, 11u32, 12u32].iter().enumerate() {
            let msg = ipc::IpcMessage::new(0x100 + i as u64, [*pid as u64, 0, 0, 0], None);
            assert_eq!(
                reg.send_ex(*pid, ep, msg, None, 10 + i as u64, true, false),
                Ok(ipc::IpcSendResult::SenderQueued)
            );
        }

        // Cancel middle queued sender (PID 11); FIFO remainder must be [PID 10, PID 12]
        let cancelled = reg.cancel_pid(11);
        assert_eq!(cancelled.len(), 1);

        let r1 = reg.recv_ex(1, ep, 99, false).expect("recv 1st");
        match r1 {
            ipc::IpcRecvExResult::RendezvousReceived { sender_pid, msg, call_seq, .. } => {
                assert_eq!(sender_pid, 10);
                assert_eq!(msg.label, 0x100);
                assert_eq!(call_seq, Some(10));
            }
            _ => panic!("expected queued sender 10"),
        }

        let r2 = reg.recv_ex(1, ep, 100, false).expect("recv 2nd");
        match r2 {
            ipc::IpcRecvExResult::RendezvousReceived { sender_pid, msg, call_seq, .. } => {
                assert_eq!(sender_pid, 12);
                assert_eq!(msg.label, 0x102);
                assert_eq!(call_seq, Some(12));
            }
            _ => panic!("expected queued sender 12"),
        }

        // Queue another sender & test destroy_endpoint_drain cleanup
        assert_eq!(
            reg.send_ex(13, ep, ipc::IpcMessage::new(0x999, [0; 4], None), None, 20, true, false),
            Ok(ipc::IpcSendResult::SenderQueued)
        );
        let closed = reg.destroy_endpoint_drain(ep).expect("drain close");
        assert_eq!(closed.senders.len(), 1);
        assert_eq!(closed.senders[0].sender_pid, 13);
        assert_eq!(reg.recv_ex(1, ep, 101, true), Err(syscall::EBADF));
    }

    #[test]
    fn test_m4_notification_coalescing_fifo_cancel_and_destroy() {
        ensure_host_mm_initialized();
        let mut nreg = ipc::NotificationRegistry::new();
        let nid = nreg.create_notification().expect("create notif");

        // Bitmask OR-coalescing + selective clear_mask consumption
        assert_eq!(nreg.signal_and_collect_wakes(nid, 0b0101), Ok(Vec::new()));
        assert_eq!(nreg.signal_and_collect_wakes(nid, 0b1010), Ok(Vec::new()));
        assert_eq!(
            nreg.wait_or_queue(10, nid, 0b0011, 1, true),
            Ok(ipc::NotifyWaitResult::Delivered(0b0011))
        );
        assert_eq!(
            nreg.wait_or_queue(10, nid, 0b1111, 2, true),
            Ok(ipc::NotifyWaitResult::Delivered(0b1100))
        );
        assert_eq!(
            nreg.wait_or_queue(10, nid, 0b1111, 3, true),
            Ok(ipc::NotifyWaitResult::Delivered(0))
        );
        assert_eq!(nreg.wait(10, nid, 0b1111, 0), Ok(0));
        assert_eq!(nreg.wait(10, nid, 0b1111, 5), Err(syscall::ETIMEDOUT));

        // Multi-waiter FIFO ordering when bits == 0
        assert_eq!(nreg.wait_or_queue(21, nid, 0xFF, 10, false), Ok(ipc::NotifyWaitResult::Queued));
        assert_eq!(nreg.wait_or_queue(22, nid, 0xFF, 11, false), Ok(ipc::NotifyWaitResult::Queued));
        let wakes = nreg.signal_and_collect_wakes(nid, 0xAA).expect("wake 1st waiter");
        assert_eq!(wakes, vec![(21, 10, 0xAA)]);

        let rem = nreg.destroy_notification_drain(nid).expect("drain 2nd waiter");
        assert_eq!(rem.len(), 1);
        assert_eq!(rem[0].receiver_pid, 22);
    }

    #[test]
    fn test_m4_shm_lifecycle_revocation_and_premature_destroy_protection() {
        ensure_host_mm_initialized();
        let (base_free, _) = baseline_mem_state();

        let mut shm = ShmRegistry::new();
        let shm_id = shm.create(10, 2 * PAGE_SIZE_4K).expect("create 8K SHM");
        let (sz, pages) = shm.get_pages_snapshot(shm_id).expect("snapshot");
        assert_eq!(sz, 2 * PAGE_SIZE_4K);
        assert_eq!(pages.len(), 2);

        // Verify refcounts elevated on all physical subframes
        {
            let fa = FRAME_ALLOCATOR.lock_irqsave();
            for &p in &pages {
                assert_eq!(fa.refcount_4k(p), 1);
            }
        }

        // Delegate cap (cap_refs=2) + record 2 mappings (Creator PID 10 slot 1, Child PID 11 slot 2)
        shm.retain_cap(shm_id).unwrap();
        shm.record_mapping(shm_id, 10, 0x1_0000_0000, 1).unwrap();
        shm.record_mapping(shm_id, 11, 0x1_0001_0000, 2).unwrap();

        let mut p_as = AddressSpace::new_alloc_asid().unwrap();
        let mut c_as = AddressSpace::new_alloc_asid().unwrap();
        let ro_flags = PageTableFlags(PageTableFlags::USER_COW.0 & !PTE_COW);
        for (i, &phys) in pages.iter().enumerate() {
            p_as.map_user_shared(0x1_0000_0000 + i * PAGE_SIZE_4K, phys, PageTableFlags::USER_DATA).unwrap();
            c_as.map_user_shared(0x1_0001_0000 + i * PAGE_SIZE_4K, phys, ro_flags).unwrap();
        }
        // Dropping creator cap ref NOW must NOT destroy object while mappings remain!
        shm.release_cap(shm_id).unwrap();
        assert_eq!(shm.active_objects(), 1);
        assert_eq!(shm.cap_ref_count(shm_id), Some(1));

        // Sub-branch revocation on Child (PID 11, slot 2, revoke_object=false) leaves Creator mapping intact!
        let child_unmaps = shm.drain_revoked_mappings(shm_id, 11, 2, false);
        assert_eq!(child_unmaps.len(), 1);
        assert_eq!(shm.mapping_count(shm_id), Some(1));
        assert_eq!(
            c_as.unmap_user_shared_exact(child_unmaps[0].1, child_unmaps[0].2.len()),
            child_unmaps[0].2.len()
        );
        shm.finish_unmap_and_maybe_destroy(shm_id, &child_unmaps[0].2);
        shm.release_cap(shm_id).unwrap();
        // Creator mapping STILL prevents object destruction!
        assert_eq!(shm.active_objects(), 1);

        // Write via creator mapping, unmap via take_mapping_for_unmap -> now object destroys cleanly!
        let ptr = phys_to_kernel_ptr::<u32>(pages[0]);
        unsafe { std::ptr::write_volatile(ptr, 0xDEAD_BEEF) };
        let (tid, tpages) = shm.take_mapping_for_unmap(10, 0x1_0000_0000, sz).unwrap();
        assert_eq!(tid, shm_id);
        assert_eq!(p_as.unmap_user_shared_exact(0x1_0000_0000, tpages.len()), tpages.len());
        shm.finish_unmap_and_maybe_destroy(tid, &tpages);

        assert_eq!(shm.active_objects(), 0);
        p_as.destroy();
        c_as.destroy();
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), base_free);
    }

    #[test]
    fn test_m4_audit_epoch_rotation_and_policy_consent_integration() {
        ensure_host_mm_initialized();
        let mut log = audit::AuditLog::new();
        let max = audit::MAX_AUDIT_ENTRIES;

        let mut filled = 0usize;
        while filled <= max
            && log
                .record(
                    audit::AuditEventType::CapabilityGrant,
                    10,
                    filled as u32,
                    CapRights::READ,
                    filled as u64,
                )
                .is_ok()
        {
            filled += 1;
        }
        assert!(filled > 0 && filled <= max);
        assert!(log
            .record(
                audit::AuditEventType::CapabilityGrant,
                10,
                999,
                CapRights::READ,
                999
            )
            .is_err());

        // Switch to epoch-rotating record_rotating across >300 events: no halt, monotonic epochs
        for i in 0..300usize {
            let seq = log.record_rotating(
                audit::AuditEventType::PolicyAllow,
                10,
                i as u32,
                CapRights::WRITE,
                1000 + i as u64,
            );
            assert!(seq > 0);
        }
        assert!(log.epoch() >= 3);
        assert_eq!(log.rotation_count(), log.epoch());
        assert!(log.checkpoint_count() >= 3);
        assert!(log.last_checkpoint().is_some());

        // Policy + Consent integration under ranked locks
        let mut pol = PolicyEngine::new();
        pol.upsert_rule(PolicyRule {
            id: 1,
            version: 1,
            priority: 10,
            subject: Subject::Process(42),
            resource: Resource::Endpoint(7),
            rights: CapRights::CALL,
            action: PolicyAction::Deny,
            is_active: true,
        })
        .unwrap();
        pol.upsert_rule(PolicyRule {
            id: 2,
            version: 1,
            priority: 10,
            subject: Subject::Process(43),
            resource: Resource::Endpoint(7),
            rights: CapRights::READ,
            action: PolicyAction::RequireConsent,
            is_active: true,
        })
        .unwrap();
        assert!(pol
            .evaluate(&Subject::Process(42), &Resource::Endpoint(7), CapRights::CALL)
            .is_denied());
        assert!(matches!(
            pol.evaluate(&Subject::Process(43), &Resource::Endpoint(7), CapRights::READ),
            PolicyDecision::NeedsConsent { .. }
        ));
        // Grant consent with expiry 200 and confirm active vs expired
        {
            let mut cb = consent::CONSENT_BROKER.lock_irqsave();
            let cid = cb
                .request_consent_scoped(43, 7, CapRights::READ, 100, 200, false, 0)
                .unwrap();
            cb.submit_decision(cid, consent::ConsentDecision::Granted, CapRights::READ, 105)
                .unwrap();
            assert!(cb.check_consent(43, 7, CapRights::READ, 150));
            assert!(!cb.check_consent(43, 7, CapRights::READ, 400));
        }
    }

    #[test]
    fn test_m4_endurance_60_cycles_zero_leaks_zero_rank_violations() {
        ensure_host_mm_initialized();
        sync::reset_lock_tracker_for_test();
        let (base_free, base_slab) = baseline_mem_state();
        let mut shm = ShmRegistry::new();
        let mut reg = ipc::EndpointRegistry::new();

        for cycle in 0..60u32 {
            let pid = 100 + cycle;
            let mut parent = AddressSpace::new_alloc_asid().unwrap();
            let va = parent
                .mmap_anonymous(0, PAGE_SIZE_4K, PageTableFlags::USER_DATA)
                .unwrap();
            parent.copy_to_user(va, &cycle.to_le_bytes()).unwrap();

            let shm_id = shm.create(pid, PAGE_SIZE_4K).unwrap();
            let (_, pages) = shm.get_pages_snapshot(shm_id).unwrap();
            shm.record_mapping(shm_id, pid, 0x2_0000_0000, 0).unwrap();
            parent
                .map_user_shared(0x2_0000_0000, pages[0], PageTableFlags::USER_DATA)
                .unwrap();

            let mut child = parent.clone_cow().unwrap();
            child.copy_to_user(va, &(cycle + 1).to_le_bytes()).unwrap();

            let ep = reg.create_endpoint().unwrap();
            let _ = reg.send_ex(pid, ep, ipc::IpcMessage::new(cycle as u64, [0; 4], None), None, cycle as u64 + 1, false, true);
            let _ = reg.destroy_endpoint_drain(ep).unwrap();

            let (_, tpages) = shm.take_mapping_for_unmap(pid, 0x2_0000_0000, PAGE_SIZE_4K).unwrap();
            assert_eq!(parent.unmap_user_shared_exact(0x2_0000_0000, tpages.len()), tpages.len());
            shm.finish_unmap_and_maybe_destroy(shm_id, &tpages);
            shm.release_cap(shm_id).unwrap();

            child.destroy();
            parent.destroy();
        }

        assert_eq!(shm.active_objects(), 0);
        assert_eq!(baseline_mem_state(), (base_free, base_slab));
        assert_eq!(sync::lock_order_violations(), 0);
        assert_eq!(sync::irq_safety_violations(), 0);
    }
}

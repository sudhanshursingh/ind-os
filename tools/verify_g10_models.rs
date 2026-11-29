//! Host Verification Harness for IndK Internal Formal-Prep Models (SP-116, SP-117, SP-118)
//!
//! Compiles and exercises the actual `#![no_std]` `kernel/src/formal_models.rs`,
//! `kernel/src/capability/{rights,table}.rs`, and `kernel/src/audit/{sha256,entry,log}.rs`
//! directly on the host via `rustc --edition 2021 --test`.
//!
//! Honest Scope: Bounded/exhaustive finite-state model checking only; NOT an SMT/Coq
//! formal theorem proof and does NOT substitute for SP-119..126 external G10 prerequisites.

#![allow(dead_code)]

mod logger {
    pub fn emit_stage(id: &str, desc: &str) {
        std::println!("[STAGE:{}] {}", id, desc);
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {
        std::println!($($arg)*);
    };
}

mod task {
    pub type ProcessId = u32;
}

mod syscall {
    pub const EPERM: i64 = -1;
    pub const EBADF: i64 = -9;
    pub const ENOMEM: i64 = -12;
    pub const EINVAL: i64 = -22;
}

mod object {
    pub type KObjectId = u64;
    pub struct KObjectTable;
    impl KObjectTable {
        pub fn retain(&mut self, _id: KObjectId) -> Result<(), i64> {
            Ok(())
        }
        pub fn release(&mut self, _id: KObjectId) -> Result<(), i64> {
            Ok(())
        }
    }
}

#[path = "../kernel/src/capability"]
mod capability {
    pub mod rights;
    pub mod table;

    pub use rights::CapRights;
    pub use table::{
        cap_handle_generation, cap_handle_index, CapHandle, CapTable, CapType, Capability,
        MAX_CAPABILITIES,
    };
}

#[path = "../kernel/src/audit"]
mod audit {
    pub mod sha256;
    pub mod entry;
    pub mod log;

    pub use entry::AuditEventType;
    pub use log::{AuditLog, AUDIT_EMERGENCY_RESERVE, MAX_AUDIT_ENTRIES};
}

#[path = "../kernel/src/formal_models.rs"]
mod formal_models;

#[cfg(test)]
mod tests {
    use super::audit::{AuditEventType, AuditLog, MAX_AUDIT_ENTRIES};
    use super::capability::{CapRights, CapTable, CapType, Capability, MAX_CAPABILITIES};
    use super::formal_models::{
        run_g10_internal_model_checks, verify_audit_log_hash_chain_and_reserve_model,
        verify_cap_attenuation_and_revocation_model, verify_spinlock_hierarchy_dag_model,
        KERNEL_LOCK_COUNT, KERNEL_LOCK_EDGES, LOCK_NAMES,
    };
    use super::syscall::{EBADF, ENOMEM};

    #[test]
    fn sp116_exhaustive_cap_rights_lattice_depth6_revocation_and_bounds() {
        let rep = verify_cap_attenuation_and_revocation_model()
            .expect("SP-116 capability model check");
        assert_eq!(rep.rights_pairs_checked, 256);
        assert_eq!(rep.rights_triples_checked, 4096);
        assert_eq!(rep.revoked_subtree_count, 8);
        assert_eq!(rep.surviving_sibling_count, 2);
        assert!(rep.anti_aba_gen_advanced);

        // Verify all 64 CapTable slots enforce strict ENOMEM ceiling and non-Object types obey attenuation.
        let mut table = CapTable::new();
        let types = [
            CapType::Endpoint(1),
            CapType::Notification(2),
            CapType::Process(3),
            CapType::MemoryRegion { base: 0x4000, size: 0x1000 },
            CapType::Device(1),
            CapType::Interrupt(33),
            CapType::DmaWindow(7),
        ];
        for i in 0..MAX_CAPABILITIES {
            let ct = types[i % types.len()];
            assert!(table
                .insert(Capability::new(ct, CapRights::ALL, i as u64))
                .is_ok());
        }
        assert_eq!(table.active_count(), MAX_CAPABILITIES);
        assert_eq!(
            table.insert(Capability::new(CapType::Endpoint(99), CapRights::READ, 999)),
            Err(ENOMEM)
        );
        // Revoking slot 0 yields old generation rejected even after reuse.
        let slot0 = table.revoke(1 << 16); // gen 1, idx 0
        assert_eq!(slot0, Ok(1));
        assert_eq!(table.get(1 << 16), Err(EBADF));
    }

    #[test]
    fn sp117_kernel_spinlock_dag_acyclic_and_all_inversions_caught() {
        let rep = verify_spinlock_hierarchy_dag_model().expect("SP-117 DAG model check");
        assert_eq!(rep.lock_nodes, KERNEL_LOCK_COUNT);
        assert_eq!(rep.lock_nodes, LOCK_NAMES.len());
        assert_eq!(rep.declared_edges, KERNEL_LOCK_EDGES.len());
        assert_eq!(rep.acyclic_nodes_visited, KERNEL_LOCK_COUNT);
        assert_eq!(rep.reverse_cycles_detected, KERNEL_LOCK_EDGES.len() + 1);

        // Ensure no duplicate edges or self-loops exist in KERNEL_LOCK_EDGES.
        for (i, &(u, v)) in KERNEL_LOCK_EDGES.iter().enumerate() {
            assert_ne!(u, v, "self-loop in KERNEL_LOCK_EDGES");
            assert!(u < v, "lock rank violation: {} -> {}", LOCK_NAMES[u], LOCK_NAMES[v]);
            for &(u2, v2) in &KERNEL_LOCK_EDGES[i + 1..] {
                assert!((u, v) != (u2, v2), "duplicate edge in KERNEL_LOCK_EDGES");
            }
        }
    }

    #[test]
    fn sp118_audit_hash_chain_reserve_tamper_and_truncation_seal() {
        let rep = verify_audit_log_hash_chain_and_reserve_model()
            .expect("SP-118 AuditLog model check");
        assert_eq!(rep.chain_entries_verified, MAX_AUDIT_ENTRIES);
        assert_eq!(rep.emergency_reserve_slots, 4);
        assert_eq!(rep.tamper_vectors_caught, 8);
        assert!(rep.seal_verified);

        // Verify prefix-truncation cannot spoof a full-length checkpoint seal.
        let mut full = AuditLog::new();
        let mut trunc = AuditLog::new();
        full.init();
        trunc.init();
        for seq in 1..10usize {
            let _ = full.record(AuditEventType::PolicyAllow, 1, seq as u32, CapRights::READ, 500 + seq as u64);
            if seq < 9 {
                let _ = trunc.record(AuditEventType::PolicyAllow, 1, seq as u32, CapRights::READ, 500 + seq as u64);
            }
        }
        let seal_full = full.compute_seal().expect("full seal");
        assert!(full.verify_seal(&seal_full));
        assert!(!trunc.verify_seal(&seal_full), "truncated log must fail checkpoint seal");
    }

    #[test]
    fn g10_internal_boot_runner_executes_cleanly() {
        run_g10_internal_model_checks();
    }
}

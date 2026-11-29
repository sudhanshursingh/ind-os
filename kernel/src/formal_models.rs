//! Bounded & Exhaustive Internal Model Verification Suites (SP-116, SP-117, SP-118)
//!
//! Honest Scope Notice:
//! - SP-116 exhaustively checks all 256 `(a, b)` pairs and 4,096 `(a, b, c)` triples
//!   across the finite 4-bit `CapRights` lattice plus bounded depth-6 `CapTable` revocation
//!   and generation anti-ABA properties in kernel code.
//! - SP-117 verifies acyclicity of the declared 13-lock global kernel Spinlock DAG via
//!   Kahn topological sort and confirms rejection of cyclic lock-order inversions.
//! - SP-118 verifies the full `MAX_AUDIT_ENTRIES = 128` SHA-256 chain, `AUDIT_EMERGENCY_RESERVE = 4`
//!   capacity boundary, pointwise tamper localization, and checkpoint seal binding.
//! - These bounded/exhaustive internal model checks support Gate G10 preparation ONLY; they
//!   do NOT constitute SMT/Coq formal theorem proving or satisfy external prereqs (SP-119..126).

#![forbid(unsafe_code)]

use crate::audit::{AuditEventType, AuditLog, AUDIT_EMERGENCY_RESERVE, MAX_AUDIT_ENTRIES};
use crate::capability::{
    cap_handle_generation, cap_handle_index, CapHandle, CapRights, CapTable, CapType, Capability,
    MAX_CAPABILITIES,
};
use crate::syscall::EBADF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapModelReport {
    pub rights_pairs_checked: usize,
    pub rights_triples_checked: usize,
    pub revoked_subtree_count: usize,
    pub surviving_sibling_count: usize,
    pub anti_aba_gen_advanced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockDagReport {
    pub lock_nodes: usize,
    pub declared_edges: usize,
    pub acyclic_nodes_visited: usize,
    pub reverse_cycles_detected: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuditModelReport {
    pub chain_entries_verified: usize,
    pub emergency_reserve_slots: usize,
    pub tamper_vectors_caught: usize,
    pub seal_verified: bool,
}

/// Global kernel Spinlock domains used to model lock nesting order (SP-117).
pub const KERNEL_LOCK_COUNT: usize = 14;

pub const LOCK_NAMES: [&str; KERNEL_LOCK_COUNT] = [
    "SCHEDULER",           // 0
    "CURRENT_PROCESS",     // 1
    "PROCESS_MANAGER",     // 2
    "ENDPOINT_REGISTRY",   // 3
    "NAMESPACE_REGISTRY",  // 4
    "OBJECT_TABLE",        // 5
    "CONSENT_BROKER",      // 6
    "POLICY_ENGINE",       // 7
    "AUDIT_LOG",           // 8
    "SLAB_ALLOCATOR",      // 9
    "HARDWARE_INVENTORY",  // 10
    "FRAME_ALLOCATOR",     // 11
    "UX_INPUT_QUEUE",      // 12
    "WALL_CLOCK",          // 13
];

/// Verified `(outer_lock, inner_lock)` nesting edges present in IndK kernel code.
pub const KERNEL_LOCK_EDGES: [(usize, usize); 9] = [
    (0, 2),  // SCHEDULER -> PROCESS_MANAGER (scheduler exit)
    (0, 3),  // SCHEDULER -> ENDPOINT_REGISTRY (IPC send/recv block)
    (0, 4),  // SCHEDULER -> NAMESPACE_REGISTRY (capability transfer)
    (4, 5),  // NAMESPACE_REGISTRY -> OBJECT_TABLE (namespace teardown/cleanup)
    (6, 7),  // CONSENT_BROKER -> POLICY_ENGINE (ui_bridge evaluation)
    (7, 8),  // POLICY_ENGINE -> AUDIT_LOG (ui_bridge audit trail)
    (6, 8),  // CONSENT_BROKER -> AUDIT_LOG (consent mutation fail-closed audit)
    (9, 11), // SLAB_ALLOCATOR -> FRAME_ALLOCATOR (slab refill)
    (10, 11), // HARDWARE_INVENTORY -> FRAME_ALLOCATOR (init_memory early reserve)
];

fn kahn_is_acyclic(node_count: usize, edges: &[(usize, usize)]) -> Result<usize, ()> {
    let mut indeg = [0u16; KERNEL_LOCK_COUNT];
    for &(u, v) in edges {
        if u >= node_count || v >= node_count || u == v {
            return Err(());
        }
        indeg[v] = indeg[v].saturating_add(1);
    }

    let mut queue = [0usize; KERNEL_LOCK_COUNT];
    let mut q_head = 0usize;
    let mut q_tail = 0usize;
    for node in 0..node_count {
        if indeg[node] == 0 {
            queue[q_tail] = node;
            q_tail += 1;
        }
    }

    let mut visited = 0usize;
    while q_head < q_tail {
        let u = queue[q_head];
        q_head += 1;
        visited += 1;
        for &(eu, ev) in edges {
            if eu == u && indeg[ev] > 0 {
                indeg[ev] -= 1;
                if indeg[ev] == 0 {
                    queue[q_tail] = ev;
                    q_tail += 1;
                }
            }
        }
    }

    if visited == node_count {
        Ok(visited)
    } else {
        Err(())
    }
}

/// SP-116: Exhaustive `CapRights` 4-bit partial order + bounded `CapTable` cascading revocation & anti-ABA model.
#[inline(never)]
pub fn verify_cap_attenuation_and_revocation_model() -> Result<CapModelReport, &'static str> {
    let mut pairs = 0usize;
    let mut triples = 0usize;

    // 1. Exhaustive partial-order check over all 256 pairs of 4-bit rights.
    for a_bits in 0u32..16 {
        let a = CapRights::from_bits(a_bits);
        if !a.can_attenuate_to(a) {
            return Err("CapRights reflexivity failed");
        }
        for b_bits in 0u32..16 {
            let b = CapRights::from_bits(b_bits);
            pairs += 1;
            let expected = (b_bits & !a_bits) == 0;
            if a.can_attenuate_to(b) != expected {
                return Err("CapRights monotonicity subset check mismatch");
            }
            if expected && b.can_attenuate_to(a) && a_bits != b_bits {
                return Err("CapRights antisymmetry violated");
            }
            for c_bits in 0u32..16 {
                let c = CapRights::from_bits(c_bits);
                triples += 1;
                if a.can_attenuate_to(b) && b.can_attenuate_to(c) && !a.can_attenuate_to(c) {
                    return Err("CapRights transitivity violated");
                }
            }
        }
    }

    // 2. Bounded depth-6 multi-branch CapTable derivation, escalation rejection,
    // cascading revocation, sibling isolation, and generation anti-ABA check.
    let mut table = CapTable::new();
    let no_grant = table
        .insert(Capability::new(CapType::Endpoint(99), CapRights::READ, 0x10))
        .map_err(|_| "insert no_grant failed")?;
    if table.mint(no_grant, CapRights::READ, 0x11).is_ok() {
        return Err("mint succeeded without GRANT right");
    }
    let _ = table.revoke(no_grant);

    let root_a = table
        .insert(Capability::new(CapType::Endpoint(1), CapRights::ALL, 0xAA00))
        .map_err(|_| "insert root_a failed")?;
    // Escalation via mint: removing GRANT or attempting invalid bit must remain strictly monotonic.
    let no_write = CapRights::from_bits(CapRights::READ.bits() | CapRights::GRANT.bits());
    let a1 = table
        .mint(root_a, no_write, 0xAA01)
        .map_err(|_| "mint a1 failed")?;
    if table.mint(a1, CapRights::WRITE, 0xBAD).is_ok() {
        return Err("mint escalated dropped WRITE right");
    }

    // Build depth-6 chain: root_a -> a1 -> a2 -> a3 -> a4 -> a5 -> a6 plus side children.
    let a2 = table.mint(a1, no_write, 0xAA02).map_err(|_| "mint a2 failed")?;
    let a3 = table.mint(a2, no_write, 0xAA03).map_err(|_| "mint a3 failed")?;
    let a4 = table.mint(a3, no_write, 0xAA04).map_err(|_| "mint a4 failed")?;
    let a5 = table.mint(a4, no_write, 0xAA05).map_err(|_| "mint a5 failed")?;
    let a6 = table.mint(a5, CapRights::READ, 0xAA06).map_err(|_| "mint a6 failed")?;
    let a1_sib = table.mint(a1, CapRights::READ, 0xAA11).map_err(|_| "mint a1_sib failed")?;
    let a2_sib = table.mint(a2, CapRights::READ, 0xAA22).map_err(|_| "mint a2_sib failed")?;

    // Isolated sibling Branch B that must remain completely untouched by Branch A revocation.
    let root_b = table
        .insert(Capability::new(CapType::Notification(2), no_write, 0xBB00))
        .map_err(|_| "insert root_b failed")?;
    let b1 = table.mint(root_b, CapRights::READ, 0xBB01).map_err(|_| "mint b1 failed")?;

    let a1_slot = cap_handle_index(a1);
    let a1_gen_before = cap_handle_generation(a1);
    let expected_dead: [CapHandle; 8] = [a1, a2, a3, a4, a5, a6, a1_sib, a2_sib];

    let revoked = table.revoke(a1).map_err(|_| "revoke a1 failed")?;
    if revoked != expected_dead.len() {
        return Err("cascading revoke count mismatch");
    }
    for &h in &expected_dead {
        if table.get(h) != Err(EBADF) {
            return Err("revoked descendant still resolvable");
        }
        if table.revoke(h).is_ok() {
            return Err("double revoke succeeded on dead handle");
        }
    }

    // Sibling Branch B + root_a must still be intact.
    if table.get(root_a).is_err() || table.get(root_b).is_err() || table.get(b1).is_err() {
        return Err("isolated root/sibling lost during subtree revoke");
    }

    // Anti-ABA: refill freed slots until a1_slot is reused and verify generation bumped.
    let mut new_a1_handle = 0;
    for i in 0..MAX_CAPABILITIES {
        let h = table
            .insert(Capability::new(CapType::Endpoint(50), CapRights::READ, 0xCC00 + i as u64))
            .map_err(|_| "refill insert failed")?;
        if cap_handle_index(h) == a1_slot {
            new_a1_handle = h;
            break;
        }
    }
    if new_a1_handle == 0 {
        return Err("failed to reallocate revoked slot for anti-ABA check");
    }
    let a1_gen_after = cap_handle_generation(new_a1_handle);
    if a1_gen_after != a1_gen_before.wrapping_add(1) {
        return Err("slot reuse did not increment generation");
    }
    if table.get(a1) != Err(EBADF) || table.get(new_a1_handle).is_err() {
        return Err("anti-ABA handle separation failed");
    }

    // Clean up remaining Branch A entries and verify Branch B intact.
    let _ = table.revoke(root_a);
    if table.get(root_b).is_err() || table.get(b1).is_err() {
        return Err("Branch B disturbed by root_a cleanup");
    }

    Ok(CapModelReport {
        rights_pairs_checked: pairs,
        rights_triples_checked: triples,
        revoked_subtree_count: revoked,
        surviving_sibling_count: 2,
        anti_aba_gen_advanced: true,
    })
}

/// SP-117: Global kernel Spinlock hierarchy DAG topological acyclicity and inversion detection.
#[inline(never)]
pub fn verify_spinlock_hierarchy_dag_model() -> Result<LockDagReport, &'static str> {
    for &(u, v) in &KERNEL_LOCK_EDGES {
        if u >= v {
            return Err("lock rank invariant u < v violated");
        }
    }

    let visited = kahn_is_acyclic(KERNEL_LOCK_COUNT, &KERNEL_LOCK_EDGES)
        .map_err(|_| "kernel lock hierarchy contains cycle")?;

    // Negative soundness checks: inverting any declared edge creates a cycle that must be rejected.
    let mut cycles_caught = 0usize;
    let mut adv_edges = [(0usize, 0usize); KERNEL_LOCK_EDGES.len() + 1];
    adv_edges[..KERNEL_LOCK_EDGES.len()].copy_from_slice(&KERNEL_LOCK_EDGES);

    for &(u, v) in &KERNEL_LOCK_EDGES {
        adv_edges[KERNEL_LOCK_EDGES.len()] = (v, u);
        if kahn_is_acyclic(KERNEL_LOCK_COUNT, &adv_edges).is_err() {
            cycles_caught += 1;
        } else {
            return Err("Kahn detector missed injected lock cycle");
        }
    }

    // Also test transitive multi-hop inversion (AUDIT_LOG -> CONSENT_BROKER closes 6->7->8->6).
    adv_edges[KERNEL_LOCK_EDGES.len()] = (8, 6);
    if kahn_is_acyclic(KERNEL_LOCK_COUNT, &adv_edges).is_err() {
        cycles_caught += 1;
    } else {
        return Err("Kahn detector missed transitive lock cycle");
    }

    Ok(LockDagReport {
        lock_nodes: KERNEL_LOCK_COUNT,
        declared_edges: KERNEL_LOCK_EDGES.len(),
        acyclic_nodes_visited: visited,
        reverse_cycles_detected: cycles_caught,
    })
}

/// SP-118: AuditLog 128-entry SHA-256 chain, reserve boundary, tamper localization & seal model.
#[inline(never)]
pub fn verify_audit_log_hash_chain_and_reserve_model() -> Result<AuditModelReport, &'static str> {
    let mut log = AuditLog::new();
    log.init();
    if log.remaining_capacity() != MAX_AUDIT_ENTRIES - 1 {
        return Err("unexpected initial AuditLog remaining capacity");
    }

    // Fill normal operational entries until only AUDIT_EMERGENCY_RESERVE (4) slots remain.
    let normal_limit = MAX_AUDIT_ENTRIES - AUDIT_EMERGENCY_RESERVE;
    for seq in 1..normal_limit {
        log.record(
            AuditEventType::PolicyAllow,
            (seq % 7 + 1) as u32,
            seq as u32,
            CapRights::READ,
            1000 + seq as u64,
        )
        .map_err(|_| "normal audit record failed before reserve boundary")?;
    }

    if log.can_record_with_reserve(1, AUDIT_EMERGENCY_RESERVE) {
        return Err("reserve boundary check allowed normal write into emergency reserve");
    }
    if !log.can_record(1) || log.remaining_capacity() != AUDIT_EMERGENCY_RESERVE {
        return Err("emergency reserve count mismatch");
    }

    // Fill the final 4 reserved security slots, then verify fail-closed overflow rejection.
    for k in 0..AUDIT_EMERGENCY_RESERVE {
        log.record(
            AuditEventType::CapabilityRevoke,
            1,
            0xE000 + k as u32,
            CapRights::NONE,
            2000 + k as u64,
        )
        .map_err(|_| "emergency reserve slot record failed")?;
    }
    if log.len() != MAX_AUDIT_ENTRIES || log.remaining_capacity() != 0 {
        return Err("full AuditLog length mismatch");
    }
    if log
        .record(AuditEventType::PolicyDeny, 1, 0xFFFF, CapRights::NONE, 9999)
        .is_ok()
    {
        return Err("AuditLog allowed overflow past MAX_AUDIT_ENTRIES");
    }

    log.verify_integrity()
        .map_err(|_| "pristine 128-entry AuditLog failed integrity check")?;

    let seal = log.compute_seal().ok_or("seal missing on non-empty log")?;
    if !log.verify_seal(&seal) {
        return Err("seal verification failed on pristine log");
    }

    // Pointwise tamper tests at genesis (0), midpoint (64), and tip (127).
    let mut tamper_caught = 0usize;
    let probe_indices = [0usize, 64usize, MAX_AUDIT_ENTRIES - 1];
    for &idx in &probe_indices {
        let orig = *log.get_entry(idx).ok_or("missing probe entry")?;

        log.tamper_flip_byte(idx, 0)
            .map_err(|_| "tamper_flip_byte setup failed")?;
        if log.verify_integrity().is_err() {
            tamper_caught += 1;
        } else {
            return Err("entry_hash tamper undetected");
        }
        if idx == MAX_AUDIT_ENTRIES - 1 && log.verify_seal(&seal) {
            return Err("seal verified tampered tip entry hash");
        }
        log.restore_entry(idx, orig)
            .map_err(|_| "restore after byte flip failed")?;

        log.tamper_flip_payload(idx)
            .map_err(|_| "tamper_flip_payload setup failed")?;
        if log.verify_integrity().is_err() {
            tamper_caught += 1;
        } else {
            return Err("payload tamper undetected");
        }
        log.restore_entry(idx, orig)
            .map_err(|_| "restore after payload flip failed")?;

        if idx > 0 {
            log.tamper_flip_prev_hash(idx, 0)
                .map_err(|_| "tamper_flip_prev_hash setup failed")?;
            if log.verify_integrity().is_err() {
                tamper_caught += 1;
            } else {
                return Err("prev_hash tamper undetected");
            }
            log.restore_entry(idx, orig)
                .map_err(|_| "restore after prev_hash flip failed")?;
        }
    }

    log.verify_integrity()
        .map_err(|_| "restored AuditLog failed final integrity check")?;
    if !log.verify_seal(&seal) {
        return Err("restored AuditLog failed final seal check");
    }

    Ok(AuditModelReport {
        chain_entries_verified: log.len(),
        emergency_reserve_slots: AUDIT_EMERGENCY_RESERVE,
        tamper_vectors_caught: tamper_caught,
        seal_verified: true,
    })
}

/// Runs all SP-116..118 internal bounded/exhaustive verification models inside IndK boot verification.
pub fn run_g10_internal_model_checks() {
    let cap = verify_cap_attenuation_and_revocation_model()
        .expect("SP-116 capability lattice/revocation model failure");
    let lock = verify_spinlock_hierarchy_dag_model()
        .expect("SP-117 kernel Spinlock DAG acyclicity model failure");
    let aud = verify_audit_log_hash_chain_and_reserve_model()
        .expect("SP-118 AuditLog SHA-256 chain/reserve/seal model failure");

    crate::println!(
        "  [SP-116] CapRights lattice={}p/{}t | depth-6 revoke={} siblings={} anti-ABA={}",
        cap.rights_pairs_checked,
        cap.rights_triples_checked,
        cap.revoked_subtree_count,
        cap.surviving_sibling_count,
        cap.anti_aba_gen_advanced
    );
    crate::println!(
        "  [SP-117] Spinlock DAG nodes={} edges={} visited={} cyclic_inversions_caught={}",
        lock.lock_nodes,
        lock.declared_edges,
        lock.acyclic_nodes_visited,
        lock.reverse_cycles_detected
    );
    crate::println!(
        "  [SP-118] AuditLog chain={}/{} reserve={} tamper_vectors_caught={} seal={}",
        aud.chain_entries_verified,
        MAX_AUDIT_ENTRIES,
        aud.emergency_reserve_slots,
        aud.tamper_vectors_caught,
        aud.seal_verified
    );
    crate::logger::emit_stage(
        "156_G10_INTERNAL_MODELS_PASS",
        "SP-116..118 bounded/exhaustive internal models verified (Gate G10 remains blocked on SP-119..126)",
    );
}

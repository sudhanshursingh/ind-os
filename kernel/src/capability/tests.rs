//! In-Kernel Test Suite for Capability Subsystem (Sprint SP-17: Capabilities I)
//! Compliant with Bible §8.9 / §10 / §14, INDOS-SPEC-CAP-02, and Machine Invariants:
//! - INV-CAP-001: Monotonic Rights Attenuation
//! - INV-CAP-002: Revocation Soundness & Cascading Lineage Tracking
//! - INV-CAP-003: Object-Table Reference Coherence & Lifecycle Binding
//! - INV-CAP-004: Strict Per-Process Namespace Isolation
//! - Anti-ABA Generation Checking & Token Unforgeability
//! 100% Pure Safe Rust (Zero Unsafe Blocks).

use crate::capability::namespace::NamespaceRegistry;
use crate::capability::rights::CapRights;
use crate::capability::table::{
    cap_handle_generation, cap_handle_index, make_cap_handle, CapTable, CapType, Capability,
};
use crate::ipc::endpoint::CapFastCache;
use crate::log_info;
use crate::object::types::KObjectType;
use crate::object::KObjectTable;
use crate::syscall::{EBADF, EPERM};

/// Test 1: Token Forgery and Invalid-Token Rejection
pub fn test_token_forgery_and_invalid_token_rejection() {
    let mut table = CapTable::new();

    // 1. Unallocated slot lookup fails
    assert_eq!(table.get(0), Err(EBADF), "Unallocated handle must return EBADF");
    assert_eq!(table.get(63), Err(EBADF), "Unallocated handle must return EBADF");

    // 2. Out-of-bounds slot index fails
    assert_eq!(table.get(64), Err(EBADF), "Index 64 must return EBADF");
    assert_eq!(table.get(0xFFFF), Err(EBADF), "Index 0xFFFF must return EBADF");
    assert_eq!(table.get(0xFFFF_0000), Err(EBADF), "OOB handle must return EBADF");

    // 3. Install a valid capability into slot 0
    let cap = Capability::new(CapType::Endpoint(1), CapRights::READ, 0x1111);
    let valid_handle = table.insert(cap).expect("Insert failed");
    assert_eq!(cap_handle_index(valid_handle), 0);
    let valid_gen = cap_handle_generation(valid_handle);
    assert!(valid_gen >= 1);

    // Valid lookup succeeds
    assert!(table.get(valid_handle).is_ok());

    // Forgery Case A: Correct index, but forged generation
    let forged_gen_handle = make_cap_handle(0, valid_gen + 10);
    assert_eq!(
        table.get(forged_gen_handle),
        Err(EBADF),
        "Handle with forged generation must be rejected with EBADF"
    );

    // Forgery Case B: Inverted generation bits
    let forged_inv_handle = make_cap_handle(0, !valid_gen);
    assert_eq!(
        table.get(forged_inv_handle),
        Err(EBADF),
        "Handle with inverted generation bits must return EBADF"
    );

    // Forgery Case C: Forged out-of-range index with valid generation
    let forged_oob_handle = make_cap_handle(64, valid_gen);
    assert_eq!(
        table.get(forged_oob_handle),
        Err(EBADF),
        "Handle with OOB index must return EBADF"
    );

    log_info!("cap", "Test 1 Passed: Token forgery & invalid-token rejection verified");
}

/// Test 2: Cross-Process Capability Isolation (INV-CAP-004)
pub fn test_cross_process_capability_isolation() {
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(10, 0xFF00_0010).expect("Create NS 10");
    reg.create_namespace(20, 0xFF00_0020).expect("Create NS 20");

    let cap_p10 = Capability::new(CapType::Endpoint(99), CapRights::ALL, 0xCAFE);
    let h10 = reg.get_mut(10).unwrap().install(cap_p10).expect("Install in P10");

    // P10 can look up its capability
    assert!(reg.get(10).unwrap().lookup(h10).is_ok());

    // P20 attempts to present P10's handle directly in P20's namespace -> fails with EBADF
    let p20_ns = reg.get(20).unwrap();
    assert_eq!(
        p20_ns.lookup(h10),
        Err(EBADF),
        "Process 20 must NOT be able to access Process 10's handle without delegation"
    );

    // Verify unallocated PID lookup fails with EBADF
    assert_eq!(reg.get(999), Err(EBADF), "Unallocated PID must return EBADF");

    log_info!("cap", "Test 2 Passed: Cross-process capability isolation verified (INV-CAP-004)");
}

/// Test 3: Authorized and Unauthorized Minting
pub fn test_authorized_and_unauthorized_minting() {
    let mut table = CapTable::new();

    // Source capability with READ, WRITE, GRANT
    let root_cap = Capability::new(
        CapType::Endpoint(1),
        CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT),
        0x1000,
    );
    let root_handle = table.insert(root_cap).expect("Insert root");

    // Authorized mint: Attenuate to READ | WRITE (subset of parent)
    let child_handle = table
        .mint(root_handle, CapRights::READ.union(CapRights::WRITE), 0x1001)
        .expect("Authorized mint failed");
    let child = table.get(child_handle).expect("Lookup child");
    assert_eq!(child.rights, CapRights::READ.union(CapRights::WRITE));

    // Unauthorized mint A: Child lacks GRANT right; attempting to mint must fail with EPERM
    let unauthorized_child_mint = table.mint(child_handle, CapRights::READ, 0x1002);
    assert_eq!(
        unauthorized_child_mint,
        Err(EPERM),
        "Minting without GRANT right must return EPERM"
    );

    // Unauthorized mint B: Parent has READ|WRITE|GRANT (lacks CALL); attempting to mint CALL must fail
    let expanding_mint = table.mint(root_handle, CapRights::CALL, 0x1003);
    assert_eq!(
        expanding_mint,
        Err(EPERM),
        "Minting expanding rights not held by parent must return EPERM (INV-CAP-001)"
    );

    log_info!("cap", "Test 3 Passed: Authorized and unauthorized minting verified");
}

/// Test 4: Authorized Granting and Monotonic Rights Attenuation (INV-CAP-001)
pub fn test_authorized_granting_and_rights_attenuation() {
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(1, 0x01).expect("NS 1");
    reg.create_namespace(2, 0x02).expect("NS 2");
    reg.create_namespace(3, 0x03).expect("NS 3");

    // Install ALL rights into P1
    let cap = Capability::new(CapType::Endpoint(10), CapRights::ALL, 0x5555);
    let h1 = reg.get_mut(1).unwrap().install(cap).expect("Install in P1");

    // Hop 1: P1 delegates to P2, attenuating ALL -> READ | WRITE | GRANT
    let r2 = CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT);
    let h2 = reg.delegate(1, h1, 2, r2, None).expect("Delegate P1 -> P2");
    let cap2 = reg.get(2).unwrap().lookup(h2).expect("Lookup in P2");
    assert_eq!(cap2.rights, r2);

    // Hop 2: P2 delegates to P3, attenuating -> READ only (drops WRITE and GRANT)
    let r3 = CapRights::READ;
    let h3 = reg.delegate(2, h2, 3, r3, None).expect("Delegate P2 -> P3");
    let cap3 = reg.get(3).unwrap().lookup(h3).expect("Lookup in P3");
    assert_eq!(cap3.rights, r3);

    // Hop 3: P3 attempts to delegate to P1 -> fails with EPERM because P3 lacks GRANT
    let unauthorized_hop = reg.delegate(3, h3, 1, CapRights::READ, None);
    assert_eq!(
        unauthorized_hop,
        Err(EPERM),
        "Delegation without GRANT right must be rejected with EPERM"
    );

    log_info!("cap", "Test 4 Passed: Authorized granting & monotonic attenuation verified (INV-CAP-001)");
}

/// Test 5: Rights Escalation Rejection (INV-CAP-001 Adversarial Cases)
pub fn test_rights_escalation_rejection() {
    let mut table = CapTable::new();

    // Parent has READ only
    let read_only = Capability::new(CapType::Endpoint(1), CapRights::READ, 0x7777);
    let h_ro = table.insert(read_only).expect("Insert read only");

    // Escalation 1: READ -> READ | WRITE
    assert_eq!(table.mint(h_ro, CapRights::READ.union(CapRights::WRITE), 0), Err(EPERM));

    // Escalation 2: READ -> ALL
    assert_eq!(table.mint(h_ro, CapRights::ALL, 0), Err(EPERM));

    // Escalation 3: READ -> GRANT
    assert_eq!(table.mint(h_ro, CapRights::GRANT, 0), Err(EPERM));

    // Escalation 4: Parent with GRANT, but lacking CALL, trying to mint CALL
    let grant_write = Capability::new(
        CapType::Endpoint(2),
        CapRights::WRITE.union(CapRights::GRANT),
        0x8888,
    );
    let h_gw = table.insert(grant_write).expect("Insert grant write");
    assert_eq!(table.mint(h_gw, CapRights::CALL, 0), Err(EPERM));
    assert_eq!(table.mint(h_gw, CapRights::READ, 0), Err(EPERM));

    log_info!("cap", "Test 5 Passed: Adversarial rights escalation strictly rejected (INV-CAP-001)");
}

/// Test 6: Recursive Revocation Across Delegated Capabilities (INV-CAP-002)
pub fn test_recursive_revocation_across_delegated_capabilities() {
    let mut reg = NamespaceRegistry::new();
    for pid in 1..=5 {
        reg.create_namespace(pid, pid as u64).expect("Create NS");
    }

    // Root cap in P1
    let root = Capability::new(CapType::Endpoint(50), CapRights::ALL, 0x9000);
    let h_root = reg.get_mut(1).unwrap().install(root).expect("Install root");

    // P1 delegates to P2
    let h_p2 = reg
        .delegate(1, h_root, 2, CapRights::READ.union(CapRights::GRANT), None)
        .expect("P1 -> P2");

    // P2 delegates to P3
    let h_p3 = reg
        .delegate(2, h_p2, 3, CapRights::READ.union(CapRights::GRANT), None)
        .expect("P2 -> P3");

    // P3 delegates to P4
    let h_p4 = reg
        .delegate(3, h_p3, 4, CapRights::READ, None)
        .expect("P3 -> P4");

    // Independent branch: P1 also delegates directly to P5
    let h_p5 = reg
        .delegate(1, h_root, 5, CapRights::READ, None)
        .expect("P1 -> P5");

    // Revoke at P2: must cascade to P2, P3, and P4 (3 slots revoked)
    let revoked = reg.revoke(2, h_p2, None).expect("Revoke at P2");
    assert_eq!(revoked, 3, "Revocation at P2 must cascade to P2, P3, and P4");

    // P2, P3, P4 handles are invalidated
    assert_eq!(reg.get(2).unwrap().lookup(h_p2), Err(EBADF));
    assert_eq!(reg.get(3).unwrap().lookup(h_p3), Err(EBADF));
    assert_eq!(reg.get(4).unwrap().lookup(h_p4), Err(EBADF));

    // Ancestor (P1) and independent branch (P5) remain valid
    assert!(reg.get(1).unwrap().lookup(h_root).is_ok());
    assert!(reg.get(5).unwrap().lookup(h_p5).is_ok());

    log_info!("cap", "Test 6 Passed: Recursive revocation across delegation trees verified (INV-CAP-002)");
}

/// Test 7: Revocation and Fast-Cache Invalidation
pub fn test_revocation_and_fast_cache_invalidation() {
    let mut table = CapTable::new();
    let cap = Capability::new(CapType::Endpoint(1), CapRights::READ.union(CapRights::CALL), 0xF00D);
    let handle = table.insert(cap).expect("Insert");

    let mut cache = CapFastCache::empty();

    // Cache miss loads entry
    let b1 = cache.validate_and_cache(handle, CapRights::CALL, &table).expect("Cache miss load");
    assert_eq!(b1, 0xF00D);

    // Cache hit
    let b2 = cache.validate_and_cache(handle, CapRights::CALL, &table).expect("Cache hit");
    assert_eq!(b2, 0xF00D);

    // Revoke capability
    table.revoke(handle).expect("Revoke");
    assert_eq!(table.get(handle), Err(EBADF));

    // Invalidate fast cache
    cache.invalidate_handle(handle);

    // Subsequent validation must query table and fail with EBADF
    assert_eq!(
        cache.validate_and_cache(handle, CapRights::CALL, &table),
        Err(EBADF),
        "Validation after revocation & cache invalidation must return EBADF"
    );

    log_info!("cap", "Test 7 Passed: Revocation & fast-cache invalidation verified");
}

/// Test 8: Stale-Generation Handle Rejection (Anti-ABA Protection)
pub fn test_stale_generation_handle_rejection() {
    let mut table = CapTable::new();

    // Slot 0: Initial allocation
    let cap1 = Capability::new(CapType::Endpoint(1), CapRights::READ, 0x1111);
    let handle_gen1 = table.insert(cap1).expect("Insert 1");
    assert_eq!(cap_handle_index(handle_gen1), 0);
    let gen1 = cap_handle_generation(handle_gen1);

    // Valid lookup
    assert!(table.get(handle_gen1).is_ok());

    // Revoke slot 0
    table.revoke(handle_gen1).expect("Revoke 1");

    // Old handle is rejected
    assert_eq!(table.get(handle_gen1), Err(EBADF));

    // Reallocate slot 0 with a completely different object
    let cap2 = Capability::new(CapType::Endpoint(2), CapRights::WRITE, 0x2222);
    let handle_gen2 = table.insert(cap2).expect("Insert 2");
    assert_eq!(cap_handle_index(handle_gen2), 0, "Should re-use slot 0");
    let gen2 = cap_handle_generation(handle_gen2);
    assert!(gen2 > gen1, "Generation must advance on slot reallocation");

    // New handle works
    let looked_up = table.get(handle_gen2).expect("Lookup with new handle");
    assert_eq!(looked_up.badge, 0x2222);
    assert_eq!(looked_up.rights, CapRights::WRITE);

    // Stale handle pointing to slot 0 with gen1 MUST STILL FAIL with EBADF!
    assert_eq!(
        table.get(handle_gen1),
        Err(EBADF),
        "Stale generation handle must be rejected with EBADF despite slot reallocation (Anti-ABA)"
    );

    log_info!("cap", "Test 8 Passed: Stale-generation handle rejection (Anti-ABA protection verified)");
}

/// Test 9: Object Reference-Count Correctness (INV-CAP-003 Lifecycle Integration)
pub fn test_object_reference_count_correctness() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(1, 0x01).expect("NS 1");
    reg.create_namespace(2, 0x02).expect("NS 2");
    reg.create_namespace(3, 0x03).expect("NS 3");

    // 1. Create MemoryRegion KObject in KObjectTable (initial ref_count = 1)
    let kobj_id = objs
        .create_memory_region(0x1000_0000, 0x4000, false, true, false)
        .expect("Create KObject");
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 1);

    // 2. Install object capability in P1 (ref_count -> 2)
    let h1 = reg
        .get_mut(1)
        .unwrap()
        .install_object(kobj_id, CapRights::ALL, 0xAA, &mut objs)
        .expect("Install in P1");
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 2);

    // 3. Mint derived capability in P1 (ref_count -> 3)
    let h1_child = reg
        .get_mut(1)
        .unwrap()
        .mint(h1, CapRights::READ.union(CapRights::GRANT), 0xBB, Some(&mut objs))
        .expect("Mint in P1");
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 3);

    // 4. Delegate to P2 (ref_count -> 4)
    let h2 = reg
        .delegate(1, h1_child, 2, CapRights::READ.union(CapRights::GRANT), Some(&mut objs))
        .expect("Delegate to P2");
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 4);

    // 5. Delegate to P3 (ref_count -> 5)
    let h3 = reg
        .delegate(2, h2, 3, CapRights::READ, Some(&mut objs))
        .expect("Delegate to P3");
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 5);

    // 6. Unified object lookup: lookup from P3 verifies capability and underlying KObject
    let (cap3, kobj3) = reg
        .lookup_process_object(3, h3, Some(KObjectType::MemoryRegion), &objs)
        .expect("Lookup process object in P3");
    assert_eq!(cap3.rights, CapRights::READ);
    assert_eq!(kobj3.obj_type(), KObjectType::MemoryRegion);

    // 7. Revoke in P2: cascades to P2 and P3 -> 2 slots revoked (ref_count 5 -> 3)
    let rev_p2 = reg.revoke(2, h2, Some(&mut objs)).expect("Revoke P2");
    assert_eq!(rev_p2, 2);
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 3);

    // 8. Revoke in P1: cascades h1 and h1_child -> 2 slots revoked (ref_count 3 -> 1)
    let rev_p1 = reg.revoke(1, h1, Some(&mut objs)).expect("Revoke P1");
    assert_eq!(rev_p1, 2);
    assert_eq!(objs.get_ref_count(kobj_id).unwrap(), 1);

    // 9. Release creator reference from KObjectTable -> ref_count reaches 0 -> object destroyed!
    let destroyed = objs.release(kobj_id).expect("Release creator");
    assert!(destroyed, "KObject must be destroyed on ref_count == 0");
    assert_eq!(objs.get(kobj_id), Err(EBADF), "Subsequent lookup on destroyed KObject must fail");

    log_info!("cap", "Test 9 Passed: KObject reference-count coherence verified (INV-CAP-003)");
}

/// Test 10: Namespace Destruction and Process Teardown
pub fn test_namespace_destruction_and_process_teardown() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(42, 0x42).expect("Create NS 42");

    let kobj1 = objs.create_endpoint(1).expect("Create EP 1");
    let kobj2 = objs.create_endpoint(2).expect("Create EP 2");

    // Install multiple capabilities into process 42
    reg.get_mut(42)
        .unwrap()
        .install_object(kobj1, CapRights::ALL, 0x1, &mut objs)
        .expect("Install 1");
    reg.get_mut(42)
        .unwrap()
        .install_object(kobj2, CapRights::ALL, 0x2, &mut objs)
        .expect("Install 2");

    assert_eq!(objs.get_ref_count(kobj1).unwrap(), 2);
    assert_eq!(objs.get_ref_count(kobj2).unwrap(), 2);

    // Process exits: destroy namespace
    let revoked = reg.destroy_namespace(42, Some(&mut objs)).expect("Destroy NS 42");
    assert_eq!(revoked, 2, "Namespace teardown must revoke all owned capability slots");

    // Namespace is gone
    assert_eq!(reg.get(42), Err(EBADF));

    // KObject reference counts decremented
    assert_eq!(objs.get_ref_count(kobj1).unwrap(), 1);
    assert_eq!(objs.get_ref_count(kobj2).unwrap(), 1);

    // Namespace slot can be reallocated for a new process
    reg.create_namespace(43, 0x43).expect("Reallocate NS slot");
    assert!(reg.get(43).is_ok());

    log_info!("cap", "Test 10 Passed: Namespace destruction & process teardown verified");
}

/// Test 11: Concurrent Capability Operations and IPC Interaction (SP-16/17 Consolidation)
pub fn test_concurrent_capability_operations_and_ipc_interaction() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(100, 0x100).expect("NS 100");
    reg.create_namespace(200, 0x200).expect("NS 200");

    let ep_kobj = objs.create_endpoint(300).expect("Create EP KObject");

    // P100 owns root capability with GRANT authority
    let h_sender = reg
        .get_mut(100)
        .unwrap()
        .install_object(ep_kobj, CapRights::ALL, 0xABCD, &mut objs)
        .expect("Install sender cap");

    // IPC Transfer during rendezvous: transfers attenuated capability to P200
    let h_receiver = reg
        .ipc_transfer_capability(
            100,
            h_sender,
            200,
            Some(CapRights::READ.union(CapRights::CALL)),
            Some(&mut objs),
        )
        .expect("IPC capability transfer failed");

    // Receiver verifies transferred capability
    let (recv_cap, recv_obj) = reg
        .lookup_process_object(200, h_receiver, Some(KObjectType::Endpoint), &objs)
        .expect("Receiver lookup failed");
    assert_eq!(recv_cap.rights, CapRights::READ.union(CapRights::CALL));
    assert_eq!(recv_obj.obj_type(), KObjectType::Endpoint);

    // Revoking sender's capability revokes receiver's transferred capability
    let revoked = reg.revoke(100, h_sender, Some(&mut objs)).expect("Revoke sender cap");
    assert_eq!(revoked, 2, "Revocation must cascade to transferred capability in P200");

    // Receiver's handle is now revoked
    assert_eq!(reg.get(200).unwrap().lookup(h_receiver), Err(EBADF));

    log_info!("cap", "Test 11 Passed: IPC capability transfer & revocation interaction verified");
}

/// Runs the complete, focused SP-17 Capabilities I test suite (11/11 categories)
pub fn run_capability_tests() {
    log_info!("cap", "==================================================");
    log_info!("cap", "Beginning focused SP-17 Capabilities I test suite...");
    test_token_forgery_and_invalid_token_rejection();
    test_cross_process_capability_isolation();
    test_authorized_and_unauthorized_minting();
    test_authorized_granting_and_rights_attenuation();
    test_rights_escalation_rejection();
    test_recursive_revocation_across_delegated_capabilities();
    test_revocation_and_fast_cache_invalidation();
    test_stale_generation_handle_rejection();
    test_object_reference_count_correctness();
    test_namespace_destruction_and_process_teardown();
    test_concurrent_capability_operations_and_ipc_interaction();
    log_info!("cap", "All focused SP-17 Capabilities I tests PASSED (11/11 categories successful)");
    log_info!("cap", "==================================================");
}

/// SP-18 Test 1: Deep Multi-Hop Delegation Chain with Monotonic Attenuation
pub fn test_sp18_deep_delegation_chain_attenuation() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    for pid in 1..=5 {
        reg.create_namespace(pid, pid as u64).expect("Create NS");
    }

    // 1. Allocate typed Endpoint KObject
    let ep_kobj = objs.create_endpoint(501).expect("Create EP");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 1);

    // 2. Install root in P1 with ALL rights
    let h1 = reg
        .get_mut(1)
        .unwrap()
        .install_object(ep_kobj, CapRights::ALL, 0x1000, &mut objs)
        .expect("Install P1");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 2);

    // 3. Hop 1: P1 -> P2 (attenuate ALL -> READ | WRITE | GRANT | CALL)
    let r2 = CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT).union(CapRights::CALL);
    let h2 = reg.delegate(1, h1, 2, r2, Some(&mut objs)).expect("P1 -> P2");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 3);
    assert_eq!(reg.get(2).unwrap().lookup(h2).unwrap().rights, r2);

    // 4. Hop 2: P2 -> P3 (attenuate -> READ | WRITE | GRANT, drop CALL)
    let r3 = CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT);
    let h3 = reg.delegate(2, h2, 3, r3, Some(&mut objs)).expect("P2 -> P3");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 4);
    assert_eq!(reg.get(3).unwrap().lookup(h3).unwrap().rights, r3);

    // Adversarial Check: P3 attempting to expand rights (add CALL back) must fail with EPERM
    let bad_expand = reg.delegate(3, h3, 4, r2, Some(&mut objs));
    assert_eq!(bad_expand, Err(EPERM), "Rights expansion along chain must fail with EPERM");

    // 5. Hop 3: P3 -> P4 (attenuate -> READ | GRANT, drop WRITE)
    let r4 = CapRights::READ.union(CapRights::GRANT);
    let h4 = reg.delegate(3, h3, 4, r4, Some(&mut objs)).expect("P3 -> P4");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 5);
    assert_eq!(reg.get(4).unwrap().lookup(h4).unwrap().rights, r4);

    // 6. Hop 4: P4 -> P5 (attenuate -> READ only, drop GRANT)
    let r5 = CapRights::READ;
    let h5 = reg.delegate(4, h4, 5, r5, Some(&mut objs)).expect("P4 -> P5");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 6);
    assert_eq!(reg.get(5).unwrap().lookup(h5).unwrap().rights, r5);

    // Adversarial Check: P5 attempting to delegate without GRANT must fail with EPERM
    let no_grant_delegate = reg.delegate(5, h5, 1, CapRights::READ, Some(&mut objs));
    assert_eq!(no_grant_delegate, Err(EPERM), "Delegation without GRANT must fail with EPERM");

    // Clean up: revoke root in P1 (cascades all 5 slots)
    let revoked = reg.revoke(1, h1, Some(&mut objs)).expect("Revoke root");
    assert_eq!(revoked, 5, "Root revocation must cascade through all 5 delegation hops");
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 1);

    objs.release(ep_kobj).expect("Release creator");
    log_info!("cap", "SP-18 Test 1 Passed: Deep multi-hop delegation chain with monotonic attenuation verified");
}

/// SP-18 Test 2: Branching Delegation Tree with Selective Subtree Revocation
pub fn test_sp18_branching_tree_revocation() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    for pid in 1..=6 {
        reg.create_namespace(pid, pid as u64).expect("Create NS");
    }

    let mem_kobj = objs.create_memory_region(0x2000_0000, 0x8000, false, true, false).expect("Create Mem");
    assert_eq!(objs.get_ref_count(mem_kobj).unwrap(), 1);

    // P1 owns root
    let h1 = reg.get_mut(1).unwrap().install_object(mem_kobj, CapRights::ALL, 0x2001, &mut objs).expect("Install P1");

    // P1 delegates Branch A to P2 and Branch B to P3
    let r_grant = CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT);
    let h2 = reg.delegate(1, h1, 2, r_grant, Some(&mut objs)).expect("P1 -> P2");
    let h3 = reg.delegate(1, h1, 3, r_grant, Some(&mut objs)).expect("P1 -> P3");

    // Branch A sub-delegations: P2 delegates to P4 and P5
    let h4 = reg.delegate(2, h2, 4, CapRights::READ, Some(&mut objs)).expect("P2 -> P4");
    let h5 = reg.delegate(2, h2, 5, CapRights::READ, Some(&mut objs)).expect("P2 -> P5");

    // Branch B sub-delegation: P3 delegates to P6
    let h6 = reg.delegate(3, h3, 6, CapRights::READ, Some(&mut objs)).expect("P3 -> P6");

    // 1 creator ref + 1 root (P1) + 5 delegations (P2, P3, P4, P5, P6) = 7 total refs
    assert_eq!(objs.get_ref_count(mem_kobj).unwrap(), 7);

    // Revoke at P2 (Branch A root): must invalidate P2, P4, and P5 (3 slots)
    let revoked_branch_a = reg.revoke(2, h2, Some(&mut objs)).expect("Revoke Branch A");
    assert_eq!(revoked_branch_a, 3, "Branch A revocation must invalidate exactly 3 slots (P2, P4, P5)");

    // Branch A slots must be invalidated
    assert_eq!(reg.get(2).unwrap().lookup(h2), Err(EBADF));
    assert_eq!(reg.get(4).unwrap().lookup(h4), Err(EBADF));
    assert_eq!(reg.get(5).unwrap().lookup(h5), Err(EBADF));

    // Root (P1) and Branch B (P3, P6) MUST remain completely intact and valid
    assert!(reg.get(1).unwrap().lookup(h1).is_ok());
    assert!(reg.get(3).unwrap().lookup(h3).is_ok());
    assert!(reg.get(6).unwrap().lookup(h6).is_ok());
    assert_eq!(objs.get_ref_count(mem_kobj).unwrap(), 4, "Ref count must drop to 4 (creator, P1, P3, P6)");

    // Now revoke P1 (Root): must invalidate P1, P3, and P6 (3 slots)
    let revoked_root = reg.revoke(1, h1, Some(&mut objs)).expect("Revoke Root");
    assert_eq!(revoked_root, 3, "Root revocation must invalidate remaining 3 slots (P1, P3, P6)");

    assert_eq!(reg.get(1).unwrap().lookup(h1), Err(EBADF));
    assert_eq!(reg.get(3).unwrap().lookup(h3), Err(EBADF));
    assert_eq!(reg.get(6).unwrap().lookup(h6), Err(EBADF));

    // Object ref count must drop to creator only (1), and release destroys it
    assert_eq!(objs.get_ref_count(mem_kobj).unwrap(), 1);
    let destroyed = objs.release(mem_kobj).expect("Release creator");
    assert!(destroyed, "KObject must be destroyed on final release");

    log_info!("cap", "SP-18 Test 2 Passed: Branching delegation tree with selective subtree revocation verified");
}

/// SP-18 Test 3: Zero-Leak Invariant Under High Churn and Process Termination (INV-CAP-LEAK-001)
pub fn test_sp18_capability_leak_stress_soak() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();

    let baseline_caps = reg.total_active_capabilities();
    let baseline_objs = objs.active_count();

    for iter in 0..20 {
        let p_base = 10;
        let p1 = p_base + 1;
        let p2 = p_base + 2;
        let p3 = p_base + 3;

        let _ = reg.create_namespace(p1, 0x11);
        let _ = reg.create_namespace(p2, 0x22);
        let _ = reg.create_namespace(p3, 0x33);

        let kobj = objs.create_endpoint((iter + 100) as u32).expect("Create EP");
        let h1 = reg.get_mut(p1).unwrap().install_object(kobj, CapRights::ALL, 0x1, &mut objs).expect("Install");
        let h1_child = reg.get_mut(p1).unwrap().mint(h1, CapRights::READ.union(CapRights::GRANT), 0x2, Some(&mut objs)).expect("Mint");
        let h2 = reg.delegate(p1, h1_child, p2, CapRights::READ.union(CapRights::GRANT), Some(&mut objs)).expect("Delegate P2");
        let _h3 = reg.delegate(p2, h2, p3, CapRights::READ, Some(&mut objs)).expect("Delegate P3");

        // Destroy p1 namespace: must transitively clean up p1, p2, and p3's delegated capabilities
        let _ = reg.destroy_namespace(p1, Some(&mut objs));
        let _ = reg.destroy_namespace(p2, Some(&mut objs));
        let _ = reg.destroy_namespace(p3, Some(&mut objs));
        let _ = objs.release(kobj);
    }

    assert_eq!(
        reg.total_active_capabilities(),
        baseline_caps,
        "Active capabilities must strictly return to baseline (INV-CAP-LEAK-001)"
    );
    assert_eq!(
        objs.active_count(),
        baseline_objs,
        "Active objects must strictly return to baseline (INV-CAP-LEAK-001)"
    );

    log_info!("cap", "SP-18 Test 3 Passed: Zero-leak invariant under high churn and process termination verified");
}

/// SP-18 Test 4: IPC Capability Transfer with Multi-Hop Delegation and Revocation Soundness
pub fn test_sp18_ipc_delegation_and_revocation_soundness() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(10, 0x10).expect("NS 10");
    reg.create_namespace(20, 0x20).expect("NS 20");
    reg.create_namespace(30, 0x30).expect("NS 30");

    let ep_kobj = objs.create_endpoint(777).expect("Create EP");

    // P10 installs root capability
    let h_root = reg
        .get_mut(10)
        .unwrap()
        .install_object(ep_kobj, CapRights::ALL, 0xAAAA, &mut objs)
        .expect("Install in P10");

    // IPC Transfer from P10 to P20 with rights attenuation
    let h_recv = reg
        .ipc_transfer_capability(
            10,
            h_root,
            20,
            Some(CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT)),
            Some(&mut objs),
        )
        .expect("IPC transfer failed");

    // P20 delegates further to P30
    let h_p30 = reg
        .delegate(20, h_recv, 30, CapRights::READ, Some(&mut objs))
        .expect("P20 -> P30 delegation failed");

    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 4);

    // Fast-path cache validation in P30
    let mut cache = CapFastCache::empty();
    let cap_table_p30 = &reg.get(30).unwrap().table;
    let badge = cache
        .validate_and_cache(h_p30, CapRights::READ, cap_table_p30)
        .expect("Cache validate");
    assert_eq!(badge, 0xAAAA);

    // Revoke at P10 (IPC sender): must cascade through IPC transfer and downstream delegation (3 slots revoked)
    let revoked = reg.revoke(10, h_root, Some(&mut objs)).expect("Revoke root");
    assert_eq!(revoked, 3, "Revocation at IPC sender must cascade to IPC receiver and sub-delegatee");

    // All slots invalidated
    assert_eq!(reg.get(10).unwrap().lookup(h_root), Err(EBADF));
    assert_eq!(reg.get(20).unwrap().lookup(h_recv), Err(EBADF));
    assert_eq!(reg.get(30).unwrap().lookup(h_p30), Err(EBADF));

    // Cache invalidation
    cache.invalidate_handle(h_p30);
    assert_eq!(
        cache.validate_and_cache(h_p30, CapRights::READ, &reg.get(30).unwrap().table),
        Err(EBADF)
    );

    // Object ref count returns to 1, release destroys
    assert_eq!(objs.get_ref_count(ep_kobj).unwrap(), 1);
    let destroyed = objs.release(ep_kobj).expect("Release creator");
    assert!(destroyed);

    log_info!("cap", "SP-18 Test 4 Passed: IPC capability transfer with multi-hop delegation & revocation verified");
}

/// Runs the complete, focused SP-18 Capabilities II test suite (4/4 comprehensive suites)
pub fn run_sp18_delegation_tests() {
    log_info!("cap", "==================================================");
    log_info!("cap", "Beginning focused SP-18 Capabilities II test suite...");
    test_sp18_deep_delegation_chain_attenuation();
    test_sp18_branching_tree_revocation();
    test_sp18_capability_leak_stress_soak();
    test_sp18_ipc_delegation_and_revocation_soundness();
    log_info!("cap", "All focused SP-18 Capabilities II tests PASSED (4/4 suites successful)");
    log_info!("cap", "==================================================");
}

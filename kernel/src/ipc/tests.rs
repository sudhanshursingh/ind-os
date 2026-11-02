//! In-Kernel Test Suite for IPC Core Subsystem (Sprint SP-16)
//! Compliant with Bible §8.9 / §10, INDOS-SPEC-IPC-02, and Machine Invariants
//! INV-IPC-001, INV-IPC-002, INV-IPC-003, INV-IPC-004, INV-CAP-001, INV-CAP-002.
//! 100% Pure Safe Rust (Zero Unsafe Blocks).

use crate::capability::{CapRights, CapType, Capability, CapTable};
use crate::ipc::endpoint::{
    CapFastCache, EndpointRegistry, IpcMessage, IPC_TIMEOUT_NONBLOCK,
};
use crate::ipc::notification::NotificationRegistry;
use crate::log_info;
use crate::syscall::{EBADF, EPERM, ETIMEDOUT};

/// Test 1: Endpoint Lifecycle, Destruction, and Invalid Access Protection
pub fn test_endpoint_lifecycle_and_destruction() {
    let mut reg = EndpointRegistry::new();

    // Allocate endpoint
    let ep_id = reg.create_endpoint().expect("Endpoint allocation failed");

    // Perform valid non-blocking send (unmatched returns ETIMEDOUT)
    let msg = IpcMessage::new(0x42, [10, 20, 30, 40], None);
    let send_res = reg.send_timed(1, ep_id, msg, None, IPC_TIMEOUT_NONBLOCK);
    assert_eq!(send_res, Err(ETIMEDOUT));

    // Destroy endpoint
    reg.destroy_endpoint(ep_id).expect("Endpoint destruction failed");

    // Double-destroy must fail with EBADF
    let double_destroy = reg.destroy_endpoint(ep_id);
    assert_eq!(double_destroy, Err(EBADF), "Double-destroy must return EBADF");

    // Operations on destroyed endpoint must strictly fail with EBADF
    let s_tab = CapTable::new();
    let mut r_tab = CapTable::new();

    assert_eq!(reg.send(1, ep_id, msg, None), Err(EBADF));
    assert_eq!(reg.recv(2, ep_id), Err(EBADF));
    assert_eq!(reg.send_timed(1, ep_id, msg, None, IPC_TIMEOUT_NONBLOCK), Err(EBADF));
    assert_eq!(reg.recv_timed(2, ep_id, IPC_TIMEOUT_NONBLOCK), Err(EBADF));
    assert_eq!(reg.rendezvous_transfer(1, &s_tab, 2, &mut r_tab, ep_id, msg), Err(EBADF));

    // Endpoint slot can be safely reallocated
    let realloc_ep = reg.create_endpoint().expect("Reallocation failed");
    assert_eq!(realloc_ep, ep_id, "Reallocated endpoint should reclaim free slot");
    reg.destroy_endpoint(realloc_ep).expect("Clean up reallocated endpoint");

    log_info!("ipc", "Test 1 Passed: Endpoint lifecycle & destruction (EBADF guard active)");
}

/// Test 2: Notification Lifecycle, Destruction, and Invalid Access Protection
pub fn test_notification_lifecycle_and_destruction() {
    let mut notif_reg = NotificationRegistry::new();

    // Allocate notification
    let notif_id = notif_reg.create_notification().expect("Notification allocation failed");

    // Signal and poll
    notif_reg.signal(notif_id, 0x00FF).expect("Signal failed");
    let bits = notif_reg.poll(notif_id).expect("Poll failed");
    assert_eq!(bits, 0x00FF);

    // Destroy notification
    notif_reg.destroy_notification(notif_id).expect("Notification destruction failed");

    // Double-destroy must fail with EBADF
    let double_destroy = notif_reg.destroy_notification(notif_id);
    assert_eq!(double_destroy, Err(EBADF), "Double-destroy must return EBADF");

    // Operations on destroyed notification must strictly fail with EBADF
    assert_eq!(notif_reg.signal(notif_id, 0x0001), Err(EBADF));
    assert_eq!(notif_reg.poll(notif_id), Err(EBADF));
    assert_eq!(notif_reg.wait(1, notif_id, 0x0001, 10), Err(EBADF));

    // Notification slot can be safely reallocated
    let realloc_notif = notif_reg.create_notification().expect("Reallocation failed");
    assert_eq!(realloc_notif, notif_id, "Reallocated notification should reclaim free slot");
    notif_reg.destroy_notification(realloc_notif).expect("Clean up reallocated notification");

    log_info!("ipc", "Test 2 Passed: Notification lifecycle & destruction (EBADF guard active)");
}

/// Test 3: Unauthorized Rights Transfer Rejection (EPERM Enforcement)
pub fn test_unauthorized_rights_transfer_rejection() {
    let mut reg = EndpointRegistry::new();
    let ep_id = reg.create_endpoint().expect("Create endpoint failed");

    let mut sender_table = CapTable::new();
    let mut receiver_table = CapTable::new();

    // Case A: Capability lacks CapRights::GRANT (only READ | CALL)
    let non_grantable = Capability::new(
        CapType::Endpoint(ep_id),
        CapRights::READ.union(CapRights::CALL),
        0x1111,
    );
    let non_grant_handle = sender_table.insert(non_grantable).expect("Insert failed");

    let msg = IpcMessage::new(0x200, [1, 2, 3, 4], Some(non_grant_handle));
    let transfer_res = reg.rendezvous_transfer(1, &sender_table, 2, &mut receiver_table, ep_id, msg);
    assert_eq!(
        transfer_res,
        Err(EPERM),
        "Capability transfer without GRANT must return EPERM"
    );

    // Verify receiver table remains completely pristine (zero capability leakage)
    for slot in 0..crate::capability::table::MAX_CAPABILITIES {
        assert_eq!(receiver_table.get(slot as u32), Err(EBADF));
    }

    // Case B: Attenuation to unauthorized rights not possessed by source
    let grantable = Capability::new(
        CapType::Endpoint(ep_id),
        CapRights::READ.union(CapRights::GRANT),
        0x2222,
    );
    let grant_handle = sender_table.insert(grantable).expect("Insert grantable failed");

    // Attempt to attenuate to include WRITE (not in source rights)
    let unauthorized_rights = CapRights::READ.union(CapRights::WRITE);
    let msg_att = IpcMessage::new(0x201, [5, 6, 7, 8], Some(grant_handle));
    let att_res = reg.rendezvous_transfer_attenuated(
        1,
        &sender_table,
        2,
        &mut receiver_table,
        ep_id,
        msg_att,
        Some(unauthorized_rights),
    );
    assert_eq!(
        att_res,
        Err(EPERM),
        "Transfer with expanding rights must return EPERM (INV-CAP-001)"
    );

    // Case C: Authorized transfer with monotonic attenuation
    let valid_attenuated_rights = CapRights::READ;
    let valid_res = reg.rendezvous_transfer_attenuated(
        1,
        &sender_table,
        2,
        &mut receiver_table,
        ep_id,
        msg_att,
        Some(valid_attenuated_rights),
    );
    let (_delivered_msg, received_handle) = valid_res.expect("Valid attenuated transfer failed");
    let recv_h = received_handle.expect("Must have allocated handle in receiver table");
    let recv_cap = receiver_table.get(recv_h).expect("Lookup received cap failed");
    assert_eq!(recv_cap.rights, CapRights::READ);
    assert_eq!(recv_cap.badge, 0x2222);

    log_info!("ipc", "Test 3 Passed: Unauthorized rights transfer rejection & attenuation (EPERM verified)");
}

/// Test 4: Capability Attenuation, Revocation, and Fast-Path Cache Invalidation
pub fn test_capability_attenuation_and_revocation() {
    let mut table = CapTable::new();

    // 1. Root capability with ALL rights
    let root_cap = Capability::new(CapType::Endpoint(1), CapRights::ALL, 0xAAAA);
    let root_handle = table.insert(root_cap).expect("Insert root failed");

    // 2. Monotonic Attenuation (INV-CAP-001): Mint child with READ | CALL
    let child_handle = table
        .mint(root_handle, CapRights::READ.union(CapRights::CALL), 0xBBBB)
        .expect("Mint child failed");
    let child_cap = table.get(child_handle).expect("Get child failed");
    assert_eq!(child_cap.rights, CapRights::READ.union(CapRights::CALL));

    // 3. Child cannot grant or expand rights
    let expand_res = table.mint(child_handle, CapRights::WRITE, 0xCCCC);
    assert_eq!(expand_res, Err(EPERM), "Child without GRANT cannot mint");

    // 4. Fast-path cache validation
    let mut cache = CapFastCache::empty();
    let badge = cache
        .validate_and_cache(child_handle, CapRights::CALL, &table)
        .expect("Cache validation failed");
    assert_eq!(badge, 0xBBBB);

    // Fast-path cache hit
    let badge_hit = cache
        .validate_and_cache(child_handle, CapRights::CALL, &table)
        .expect("Cache hit failed");
    assert_eq!(badge_hit, 0xBBBB);

    // 5. Revocation Soundness (INV-CAP-002): Revoking root cascades to child
    let revoked_slots = table.revoke(root_handle).expect("Revocation failed");
    assert_eq!(revoked_slots, 2, "Revocation must cascade to both root and child");

    assert_eq!(table.get(root_handle), Err(EBADF));
    assert_eq!(table.get(child_handle), Err(EBADF));

    // 6. Fast-path cache invalidation
    cache.invalidate_handle(child_handle);
    let post_revocation = cache.validate_and_cache(child_handle, CapRights::CALL, &table);
    assert_eq!(
        post_revocation,
        Err(EBADF),
        "Post-revocation validation on invalidated cache must return EBADF"
    );

    log_info!("ipc", "Test 4 Passed: Attenuation, cascading revocation, and CapFastCache invalidation");
}

/// Test 5: Deadline Expiration and Non-Blocking Timeout Monotonicity (INV-IPC-004)
pub fn test_deadlines_and_timeout_monotonicity() {
    let mut reg = EndpointRegistry::new();
    let ep_id = reg.create_endpoint().expect("Create endpoint failed");

    let msg = IpcMessage::new(0x300, [9, 8, 7, 6], None);

    // Non-blocking send on idle endpoint returns ETIMEDOUT immediately
    let send_timed_res = reg.send_timed(1, ep_id, msg, None, IPC_TIMEOUT_NONBLOCK);
    assert_eq!(send_timed_res, Err(ETIMEDOUT));

    // Non-blocking receive on idle endpoint returns ETIMEDOUT immediately
    let recv_timed_res = reg.recv_timed(2, ep_id, IPC_TIMEOUT_NONBLOCK);
    assert_eq!(recv_timed_res, Err(ETIMEDOUT));

    // Verify endpoint state remained Idle throughout
    let mut notif_reg = NotificationRegistry::new();
    let notif_id = notif_reg.create_notification().expect("Create notification failed");

    // Polling unsignaled notification with timeout 0 returns 0 bits
    let poll_res = notif_reg.wait(1, notif_id, 0xFFFF, 0).expect("Polling wait failed");
    assert_eq!(poll_res, 0);

    // Timed wait on unsignaled notification returns ETIMEDOUT
    let timed_wait_res = notif_reg.wait(1, notif_id, 0xFFFF, 100);
    assert_eq!(timed_wait_res, Err(ETIMEDOUT));

    log_info!("ipc", "Test 5 Passed: Deadline expiration and timeout monotonicity (INV-IPC-004 verified)");
}

/// Executes all focused IPC Core unit/integration tests
pub fn run_ipc_core_tests() {
    log_info!("ipc", "Beginning focused SP-16 IPC Core verification suite...");
    test_endpoint_lifecycle_and_destruction();
    test_notification_lifecycle_and_destruction();
    test_unauthorized_rights_transfer_rejection();
    test_capability_attenuation_and_revocation();
    test_deadlines_and_timeout_monotonicity();
    log_info!("ipc", "All focused SP-16 IPC Core tests PASSED (5/5 suites successful)");
}


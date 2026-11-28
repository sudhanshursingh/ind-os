//! In-Kernel Test Suite for Consent Broker Subsystem (Sprint SP-21: Consent Broker v1)
//! Compliant with Bible §8.9, §10, §14, Rule N-01, Rule N-04, and Invariant INV-CON-001.
//! 100% Pure Safe Rust (Zero Un-Safe Operations).

use crate::capability::rights::CapRights;
use crate::consent::broker::ConsentBroker;
use crate::consent::record::ConsentDecision;
use crate::log_info;

/// Test 1: Full Consent Request & Grant Lifecycle with Audit Linkage
pub fn test_con_001_consent_request_grant_lifecycle() {
    let mut broker = ConsentBroker::new();
    assert!(!broker.is_prompt_active());

    // Request consent for PID 10 accessing resource 300
    let cid = broker
        .request_consent(10, 300, CapRights::READ.union(CapRights::WRITE), 1000)
        .expect("Request consent");
    assert_eq!(cid, 1);
    assert!(broker.is_prompt_active(), "Prompt must be active after request");

    let rec_pending = broker.get_record(cid).expect("Record 1 exists");
    assert_eq!(rec_pending.decision, ConsentDecision::Pending);
    assert_eq!(rec_pending.requesting_pid, 10);
    assert_eq!(rec_pending.resource_id, 300);

    // Explicit user decision: Granted with READ only (attenuation at consent surface)
    let rec_granted = broker
        .submit_decision(cid, ConsentDecision::Granted, CapRights::READ, 1050)
        .expect("Submit decision");
    assert_eq!(rec_granted.decision, ConsentDecision::Granted);
    assert_eq!(rec_granted.granted_rights, CapRights::READ);
    assert!(!broker.is_prompt_active(), "Prompt must deactivate upon decision");
    assert!(rec_granted.audit_seq > 0, "Audit sequence must be non-zero");

    log_info!("consent", "Test 1 Passed: Consent request & grant lifecycle verified (INV-CON-001)");
}

/// Test 2: User Denial Fails Closed
pub fn test_con_002_consent_denial_fail_closed() {
    let mut broker = ConsentBroker::new();

    let cid = broker
        .request_consent(11, 301, CapRights::ALL, 2000)
        .expect("Request consent");
    assert!(broker.is_prompt_active());

    // User explicitly denies the request
    let rec_denied = broker
        .submit_decision(cid, ConsentDecision::Denied, CapRights::NONE, 2050)
        .expect("Submit denial");
    assert_eq!(rec_denied.decision, ConsentDecision::Denied);
    assert_eq!(rec_denied.granted_rights, CapRights::NONE, "Denied consent must have zero rights");
    assert!(!broker.is_prompt_active(), "Prompt must deactivate after denial");

    // Verification check: check_consent must fail closed
    assert!(
        !broker.check_consent(11, 301, CapRights::READ, 2100),
        "Denied consent must return false on permission check"
    );

    log_info!("consent", "Test 2 Passed: User denial strictly fails closed (INV-CON-001)");
}

/// Test 3: Consent Expiration & Timeout Fails Closed
pub fn test_con_003_consent_expiration_timeout() {
    let mut broker = ConsentBroker::new();

    // Request with 50-tick timeout
    let cid = broker
        .request_consent_scoped(12, 302, CapRights::READ, 3000, 50, false, 0)
        .expect("Request scoped consent");
    assert!(broker.is_prompt_active());

    // Timeout triggers at timestamp 3060 (> 3050 deadline)
    broker.handle_timeout(cid, 3060).expect("Handle timeout");
    assert!(!broker.is_prompt_active(), "Prompt must deactivate on timeout");

    let rec = broker.get_record(cid).expect("Record exists");
    assert_eq!(rec.decision, ConsentDecision::TimedOut);
    assert_eq!(rec.granted_rights, CapRights::NONE);

    // Permission check after timeout must fail closed
    assert!(!broker.check_consent(12, 302, CapRights::READ, 3070));

    log_info!("consent", "Test 3 Passed: Consent expiration & timeout fails closed (INV-CON-001)");
}

/// Test 4: One-Time Scoped Authorization Enforcement
pub fn test_con_004_one_time_scoped_authorization() {
    let mut broker = ConsentBroker::new();

    // Request 1-time scoped consent (max_uses = 1)
    let cid = broker
        .request_consent_scoped(14, 303, CapRights::READ, 4000, 100, true, 1)
        .expect("Request 1-time consent");

    broker
        .submit_decision(cid, ConsentDecision::Granted, CapRights::READ, 4010)
        .expect("Grant 1-time consent");

    // First consumption: must succeed
    let rights1 = broker.consume_consent(cid, 4020).expect("First use must succeed");
    assert_eq!(rights1, CapRights::READ);

    // Second consumption: must fail closed (one-time authorization exhausted)
    let rights2 = broker.consume_consent(cid, 4030);
    assert!(rights2.is_err(), "Second use of one-time consent must fail closed");

    // check_consent must also fail closed after consumption
    assert!(!broker.check_consent(14, 303, CapRights::READ, 4035));

    log_info!("consent", "Test 4 Passed: One-time scoped authorization exhausted & fails closed (INV-CON-001)");
}

/// Test 5: Hardware-Isolated Display Surface Anti-Spoofing & Input Rejection
pub fn test_con_005_isolated_surface_anti_spoofing() {
    let mut broker = ConsentBroker::new();

    let _cid = broker
        .request_consent(15, 304, CapRights::ALL, 5000)
        .expect("Request consent");
    assert!(broker.is_prompt_active());

    // Untrusted PID 9 attempts to draw overlay over consent surface
    let overlay_res = broker.attempt_untrusted_overlay(9);
    assert!(overlay_res.is_err(), "Untrusted overlay must be blocked during active consent prompt");

    // Untrusted PID 9 attempts synthetic touch/keyboard injection
    let input_res = broker.attempt_untrusted_input(9);
    assert!(input_res.is_err(), "Synthetic input injection must be blocked during active consent prompt");

    // Kernel/Broker PID 0 is permitted
    assert!(broker.attempt_untrusted_overlay(0).is_ok());
    assert!(broker.attempt_untrusted_input(0).is_ok());

    log_info!("consent", "Test 5 Passed: Hardware-isolated surface anti-spoofing & input injection verified (INV-CON-001)");
}

/// Test 6: Capability Revocation Invalidates Outstanding Consent
pub fn test_con_006_revocation_invalidates_outstanding_consent() {
    let mut broker = ConsentBroker::new();

    let cid = broker
        .request_consent(16, 305, CapRights::READ.union(CapRights::WRITE), 6000)
        .expect("Request consent");

    broker
        .submit_decision(cid, ConsentDecision::Granted, CapRights::READ.union(CapRights::WRITE), 6010)
        .expect("Grant consent");

    assert!(broker.check_consent(16, 305, CapRights::READ, 6020));

    // Underlying capability is revoked: Consent Broker revokes linked consent
    let count = broker.revoke_consent_for_resource(16, 305, 6030).expect("Revoke consent");
    assert_eq!(count, 1, "Exactly one consent record revoked");

    let rec = broker.get_record(cid).expect("Record exists");
    assert_eq!(rec.decision, ConsentDecision::Revoked);
    assert_eq!(rec.granted_rights, CapRights::NONE);

    // Permission check after revocation must return false
    assert!(!broker.check_consent(16, 305, CapRights::READ, 6040));

    log_info!("consent", "Test 6 Passed: Capability revocation invalidates outstanding consent (INV-CON-001)");
}

/// Test 7: UI Security Spine Alignment (`DEBT-03` — `ConsentBroker` + `PolicyEngine` + `AuditLog` mediation)
pub fn test_con_007_ui_security_spine_alignment() {
    crate::consent::ui_bridge::run_ui_bridge_invariant_checks();
    log_info!("consent", "Test 7 Passed: UI privacy consent & AIS kill-switch Security Spine alignment verified (DEBT-03)");
}

/// Test 8: Fail-Closed Audit Exhaustion & Clock Regression Defense (`HIGH-01`, `MEDIUM-02`)
pub fn test_con_008_audit_exhaustion_and_clock_regression() {
    let mut broker = ConsentBroker::new();
    let mut audit = crate::audit::AuditLog::new();
    audit.init();

    // Grant timed consent expiring at t=150, then advance broker time to t=200
    let cid = broker
        .request_consent_scoped_with_audit(&mut audit, 21, 401, CapRights::READ, 100, 50, false, 0)
        .expect("Request consent");
    broker
        .submit_decision_with_audit(&mut audit, cid, ConsentDecision::Granted, CapRights::READ, 110)
        .expect("Grant");
    assert!(broker.check_consent(21, 401, CapRights::READ, 140));
    assert!(broker.consume_consent(cid, 200).is_err(), "Expired consent at t=200 must fail");

    // Simulate clock regression back to t=10: monotonic high-water clamp must NOT un-expire consent!
    assert!(!broker.check_consent(21, 401, CapRights::READ, 10));
    assert!(broker.consume_consent(cid, 10).is_err());
    assert!(broker.has_clock_regressed());

    // Exhaust AuditLog to capacity and verify request/grant fails closed cleanly without leaving Pending/surface active
    while !audit.is_exhausted() {
        audit
            .record(crate::audit::AuditEventType::PolicyAllow, 1, 1, CapRights::READ, 300)
            .unwrap();
    }
    let fail_req = broker.request_consent_scoped_with_audit(&mut audit, 22, 402, CapRights::READ, 301, 0, false, 0);
    assert!(fail_req.is_err());
    assert!(!broker.is_prompt_active(), "Failed request must leave isolated surface inactive");
    assert!(!broker.has_record_for(22, 402), "Failed audit write must NOT leave consent record");

    log_info!("consent", "Test 8 Passed: Audit exhaustion & clock regression fail-closed defenses verified");
}

/// Master dispatcher executing all focused SP-21 Consent Broker v1 invariant test suites
pub fn run_consent_tests() {
    log_info!("consent", "==================================================");
    log_info!("consent", "Beginning focused SP-21 Consent Broker v1 test suite...");
    test_con_001_consent_request_grant_lifecycle();
    test_con_002_consent_denial_fail_closed();
    test_con_003_consent_expiration_timeout();
    test_con_004_one_time_scoped_authorization();
    test_con_005_isolated_surface_anti_spoofing();
    test_con_006_revocation_invalidates_outstanding_consent();
    test_con_007_ui_security_spine_alignment();
    test_con_008_audit_exhaustion_and_clock_regression();
    log_info!("consent", "All focused SP-21 Consent Broker v1 tests PASSED (8/8 invariant suites successful)");
    log_info!("consent", "==================================================");
}

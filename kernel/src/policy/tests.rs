//! In-Kernel Test Suite for Policy Engine (Sprint SP-19: Policy Engine v1 / ENF)
//! Compliant with Bible §6.3, §8.9, and Mandatory Machine Invariants:
//! - INV-ENF-001: Default Deny
//! - INV-ENF-002: No Privilege Escalation (effective_permission = capability AND policy)
//! - INV-ENF-003: Version-Pinned Decisions (no silent mixing of rules)
//! - INV-ENF-004: Deterministic Evaluation (consistent total precedence)
//! - INV-ENF-005: Fail Closed (malformed declarations rejected atomically)
//! - INV-ENF-006: Authority / Policy Separation (independent state machines)
//! 100% Pure Safe Rust (Zero Unsafe Blocks).

use crate::capability::namespace::NamespaceRegistry;
use crate::capability::rights::CapRights;
use crate::capability::table::{CapType, Capability};
use crate::log_info;
use crate::object::KObjectTable;
use crate::policy::engine::PolicyEngine;
use crate::policy::rule::{PolicyDecision, PolicyRule, Resource, Subject};
use crate::syscall::{EINVAL, EPERM};

/// Invariant INV-ENF-001: Default Deny
/// Absence of matching allow rule MUST yield deterministic denial
pub fn test_enf_001_default_deny() {
    let mut engine = PolicyEngine::new();

    // 1. Completely empty engine must deny all access
    assert_eq!(engine.active_count(), 0);
    let empty_dec = engine.evaluate(
        &Subject::Process(1),
        &Resource::Endpoint(10),
        CapRights::READ,
    );
    match empty_dec {
        PolicyDecision::Denied { rule_id, version, reason } => {
            assert!(rule_id.is_none());
            assert_eq!(version, 1);
            assert!(reason.contains("Default-Deny"));
        }
        _ => panic!("Empty policy engine must return default-deny"),
    }

    // 2. Load rule for PID 1 on Endpoint 100
    let decls = ["ALLOW sub:pid:1 res:ep:100 rights:READ prio:10 id:1 v:1"];
    engine.load_declarations(1, &decls).expect("Load rule failed");

    // Check A: Unmatched subject (PID 2) -> Denied
    let dec_bad_sub = engine.evaluate(
        &Subject::Process(2),
        &Resource::Endpoint(100),
        CapRights::READ,
    );
    assert!(dec_bad_sub.is_denied(), "Unmatched subject must be denied");

    // Check B: Unmatched resource (Endpoint 200) -> Denied
    let dec_bad_res = engine.evaluate(
        &Subject::Process(1),
        &Resource::Endpoint(200),
        CapRights::READ,
    );
    assert!(dec_bad_res.is_denied(), "Unmatched resource must be denied");

    // Check C: Unmatched rights (Requests WRITE when only READ allowed) -> Denied
    let dec_bad_rights = engine.evaluate(
        &Subject::Process(1),
        &Resource::Endpoint(100),
        CapRights::WRITE,
    );
    assert!(dec_bad_rights.is_denied(), "Unmatched rights must be denied");

    log_info!("enf", "Test 1 Passed: Default-Deny verified across all unmatched domains (INV-ENF-001)");
}

/// Invariant INV-ENF-002: No Privilege Escalation
/// Policy ALLOW cannot grant rights absent from capability token.
/// effective_permission = capability_authority AND policy_permission.
pub fn test_enf_002_no_privilege_escalation() {
    let mut engine = PolicyEngine::new();

    // Policy permits ALL rights to PID 1 on Endpoint 50
    let decls = ["ALLOW sub:pid:1 res:ep:50 rights:ALL prio:10 id:10 v:1"];
    engine.load_declarations(1, &decls).expect("Load rule failed");

    // Process 1 holds a restricted capability possessing ONLY READ authority
    let cap_read_only = Capability::new(CapType::Endpoint(50), CapRights::READ, 0x1111);

    // 1. Process 1 attempts WRITE: Policy ALLOW exists, BUT capability lacks WRITE!
    // Dual-check must strictly fail with EPERM. Policy ALLOW cannot create authority!
    let write_check = engine.check_capability_access(1, &cap_read_only, CapRights::WRITE);
    assert_eq!(
        write_check,
        Err(EPERM),
        "Policy ALLOW must NOT grant authority absent from capability token (INV-ENF-002)"
    );

    // 2. Process 1 attempts CALL: Fails with EPERM
    let call_check = engine.check_capability_access(1, &cap_read_only, CapRights::CALL);
    assert_eq!(call_check, Err(EPERM));

    // 3. Process 1 attempts READ: Capability has READ AND policy allows READ -> OK!
    let read_check = engine.check_capability_access(1, &cap_read_only, CapRights::READ);
    assert!(read_check.is_ok(), "Access holding both capability and policy must succeed");

    // 4. Verify effective rights computation:
    // effective_rights returns exactly CapRights::READ, never expanding to CapRights::ALL
    let eff = engine.effective_rights(1, &cap_read_only, CapRights::READ).expect("Effective rights");
    assert_eq!(eff, CapRights::READ);

    log_info!("enf", "Test 2 Passed: No privilege escalation verified (INV-ENF-002)");
}

/// Invariant INV-ENF-003: Version-Pinned Decisions
/// Every decision is attributable to an immutable version; no silent mixing of rules.
pub fn test_enf_003_version_pinned_decisions() {
    let mut engine = PolicyEngine::new();

    // 1. Load Version 1 ruleset
    let v1_decls = [
        "ALLOW sub:pid:10 res:ep:1 rights:READ prio:10 id:1 v:1",
    ];
    engine.load_declarations(1, &v1_decls).expect("Load V1");
    assert_eq!(engine.active_version, 1);

    let dec_v1 = engine.evaluate(&Subject::Process(10), &Resource::Endpoint(1), CapRights::READ);
    match dec_v1 {
        PolicyDecision::Allowed { rule_id, version } => {
            assert_eq!(rule_id, 1);
            assert_eq!(version, 1, "Decision must be explicitly pinned to version 1");
        }
        _ => panic!("Expected V1 allow"),
    }

    // 2. Upgrade to Version 2 ruleset with different policy: PID 10 now DENIED
    let v2_decls = [
        "DENY sub:pid:10 res:ep:1 rights:READ prio:10 id:2 v:2",
    ];
    engine.load_declarations(2, &v2_decls).expect("Load V2");
    assert_eq!(engine.active_version, 2);

    let dec_v2 = engine.evaluate(&Subject::Process(10), &Resource::Endpoint(1), CapRights::READ);
    match dec_v2 {
        PolicyDecision::Denied { rule_id, version, .. } => {
            assert_eq!(rule_id, Some(2));
            assert_eq!(version, 2, "Decision must be explicitly pinned to version 2");
        }
        _ => panic!("Expected V2 deny"),
    }

    // 3. Evaluation at inactive version 1 must fail closed (version mismatch)
    let dec_mismatch = engine.evaluate_at_version(1, &Subject::Process(10), &Resource::Endpoint(1), CapRights::READ);
    match dec_mismatch {
        PolicyDecision::Denied { version, reason, .. } => {
            assert_eq!(version, 1);
            assert!(reason.contains("Version Mismatch"));
        }
        _ => panic!("Evaluating against inactive version must fail closed"),
    }

    log_info!("enf", "Test 3 Passed: Version-pinned decisions verified (INV-ENF-003)");
}

/// Invariant INV-ENF-004: Deterministic Evaluation & Conflict Resolution
/// Total precedence ordering: Deny >= Allow/Consent; tie-breaking by lower rule ID.
pub fn test_enf_004_deterministic_evaluation() {
    let mut engine = PolicyEngine::new();

    // Conflict Scenario A: Equal priority Deny and Allow (prio 10) -> Deny MUST win!
    let conflict_a = [
        "ALLOW sub:pid:5 res:ep:20 rights:READ prio:10 id:101 v:1",
        "DENY sub:pid:5 res:ep:20 rights:READ prio:10 id:102 v:1",
    ];
    engine.load_declarations(1, &conflict_a).expect("Load conflict A");
    let dec_a = engine.evaluate(&Subject::Process(5), &Resource::Endpoint(20), CapRights::READ);
    match dec_a {
        PolicyDecision::Denied { rule_id, reason, .. } => {
            assert_eq!(rule_id, Some(102));
            assert!(reason.contains("Explicit Deny Rule Precedence"));
        }
        _ => panic!("Deny must win over Allow at equal priority (INV-ENF-004)"),
    }

    // Conflict Scenario B: Higher priority Allow overrides lower priority Deny
    let conflict_b = [
        "DENY sub:pid:5 res:ep:20 rights:READ prio:10 id:201 v:1",
        "ALLOW sub:pid:5 res:ep:20 rights:READ prio:20 id:202 v:1",
    ];
    engine.load_declarations(1, &conflict_b).expect("Load conflict B");
    let dec_b = engine.evaluate(&Subject::Process(5), &Resource::Endpoint(20), CapRights::READ);
    match dec_b {
        PolicyDecision::Allowed { rule_id, .. } => {
            assert_eq!(rule_id, 202);
        }
        _ => panic!("Higher priority Allow must override lower priority Deny"),
    }

    // Conflict Scenario C: Deterministic repeat evaluation (100 iterations)
    for _ in 0..100 {
        let repeat_dec = engine.evaluate(&Subject::Process(5), &Resource::Endpoint(20), CapRights::READ);
        assert_eq!(repeat_dec.rule_id(), Some(202));
        assert_eq!(repeat_dec.version(), 1);
    }

    log_info!("enf", "Test 4 Passed: Deterministic evaluation & conflict resolution verified (INV-ENF-004)");
}

/// Invariant INV-ENF-005: Fail Closed & Malformed Input Rejection
/// Malformed syntax, invalid tokens, or partial load failures abort cleanly.
pub fn test_enf_005_fail_closed_and_malformed_input() {
    // 1. Parsing unit negative tests
    assert_eq!(PolicyRule::parse_declaration(""), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("UNKNOWN sub:any res:any"), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("ALLOW sub:invalid res:any"), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("ALLOW sub:any res:invalid"), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("ALLOW sub:any res:any rights:BAD_RIGHT"), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("ALLOW sub:any res:any garbage:token"), Err(EINVAL));
    assert_eq!(PolicyRule::parse_declaration("ALLOW sub:any res:any prio:notanumber"), Err(EINVAL));

    // 2. Atomic loading: engine state MUST NOT be partially mutated on error
    let mut engine = PolicyEngine::new();
    let initial_rules = [
        "ALLOW sub:pid:1 res:any rights:READ prio:10 id:1 v:1",
        "ALLOW sub:pid:2 res:any rights:READ prio:10 id:2 v:1",
    ];
    engine.load_declarations(1, &initial_rules).expect("Initial load");
    assert_eq!(engine.active_count(), 2);
    assert_eq!(engine.active_version, 1);

    // Attempt to load a batch containing 2 valid rules and 1 corrupted rule
    let corrupted_batch = [
        "ALLOW sub:pid:3 res:any rights:READ prio:10 id:3 v:2",
        "MALFORMED_ACTION sub:pid:4 res:any",
        "ALLOW sub:pid:5 res:any rights:READ prio:10 id:5 v:2",
    ];
    let load_res = engine.load_declarations(2, &corrupted_batch);
    assert_eq!(load_res, Err(EINVAL), "Corrupted batch must be rejected with EINVAL");

    // Engine must preserve previous valid state and version (INV-ENF-005)
    assert_eq!(engine.active_count(), 2);
    assert_eq!(engine.active_version, 1);
    assert!(engine.evaluate(&Subject::Process(1), &Resource::Any, CapRights::READ).is_allowed());

    log_info!("enf", "Test 5 Passed: Fail-closed & malformed input rejection verified (INV-ENF-005)");
}

/// Invariant INV-ENF-006: Authority / Policy Separation
/// Policy installation or version upgrades must NOT mutate capability tables or objects.
pub fn test_enf_006_authority_policy_separation() {
    let mut objs = KObjectTable::new();
    let mut reg = NamespaceRegistry::new();
    reg.create_namespace(10, 0x10).expect("Create NS");

    // Allocate an object and install capability in PID 10
    let kobj = objs.create_endpoint(900).expect("Create EP");
    let h = reg
        .get_mut(10)
        .unwrap()
        .install_object(kobj, CapRights::ALL, 0xCAFE, &mut objs)
        .expect("Install cap");

    let baseline_active_caps = reg.total_active_capabilities();
    let baseline_ref_count = objs.get_ref_count(kobj).unwrap();

    // Instantiate and heavily churn policy engine across multiple versions
    let mut engine = PolicyEngine::new();
    for v in 1..=5 {
        let decls = [
            "ALLOW sub:pid:10 res:any rights:READ prio:10 id:1 v:1",
            "DENY sub:pid:20 res:any rights:WRITE prio:20 id:2 v:1",
        ];
        engine.load_declarations(v, &decls).expect("Load declarations");
        let _ = engine.evaluate(&Subject::Process(10), &Resource::Any, CapRights::READ);
    }

    // Authority state verification:
    // 1. Total active capability count is unchanged
    assert_eq!(reg.total_active_capabilities(), baseline_active_caps);

    // 2. Object reference count is unchanged
    assert_eq!(objs.get_ref_count(kobj).unwrap(), baseline_ref_count);

    // 3. Capability slot in PID 10 retains identical rights, badge, and validity
    let cap = reg.get(10).unwrap().lookup(h).expect("Lookup cap");
    assert_eq!(cap.rights, CapRights::ALL);
    assert_eq!(cap.badge, 0xCAFE);
    assert!(cap.is_valid);

    // Clean up
    let _ = reg.destroy_namespace(10, Some(&mut objs));
    let _ = objs.release(kobj);

    log_info!("enf", "Test 6 Passed: Authority / Policy separation verified (INV-ENF-006)");
}

/// Runs the complete, focused SP-19 Policy Engine v1 test suite (6/6 invariant tests)
pub fn run_policy_tests() {
    log_info!("enf", "==================================================");
    log_info!("enf", "Beginning focused SP-19 Policy Engine v1 test suite...");
    test_enf_001_default_deny();
    test_enf_002_no_privilege_escalation();
    test_enf_003_version_pinned_decisions();
    test_enf_004_deterministic_evaluation();
    test_enf_005_fail_closed_and_malformed_input();
    test_enf_006_authority_policy_separation();
    log_info!("enf", "All focused SP-19 Policy Engine v1 tests PASSED (6/6 invariant suites successful)");
    log_info!("enf", "==================================================");
}

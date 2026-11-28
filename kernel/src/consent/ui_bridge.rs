//! Kernel Security Spine Bridge for EL1 UI Consent & AIS Safety Controls (`DEBT-03`, `SP-20`/`SP-21`).
//!
//! Mediates every UI consent grant/revocation, AIS kill-switch / mode transition, and settings
//! reset atomically and fail-closed through:
//! - `CONSENT_BROKER` (`INV-CON-001`)
//! - `POLICY_ENGINE` (`INV-ENF-001..005`)
//! - SHA-256 hash-chained `AUDIT_LOG` (`INV-AUD-001`)
//!
//! Strict global lock order (`LOW-01`): `CONSENT_BROKER -> POLICY_ENGINE -> AUDIT_LOG` via `lock_irqsave()`.

use crate::audit::{AuditEventType, AuditLog, AUDIT_EMERGENCY_RESERVE, AUDIT_LOG};
use crate::capability::rights::CapRights;
use crate::consent::{ConsentBroker, CONSENT_BROKER};
use crate::policy::rule::{PolicyAction, PolicyRule, Resource, Subject};
use crate::policy::{PolicyEngine, POLICY_ENGINE};
use crate::task::ProcessId;
use crate::ui::notifications::AisSafetyMode;
use crate::ui::security::{UiSecurityHooks, UiSecuritySyncResult};
use crate::ui::settings_store::ConsentScope;

pub const UI_SHELL_SUBJECT_PID: ProcessId = 1;
pub const UI_AIS_SUBJECT_PID: ProcessId = 2;

pub const RES_UI_TOUCH_INPUT: u32 = 0x1001;
pub const RES_UI_DISPLAY_OVERLAY: u32 = 0x1002;
pub const RES_UI_AIS_ADVISORY: u32 = 0x1003;
pub const RES_UI_DEV_DIAGNOSTICS: u32 = 0x1004;
pub const RES_AIS_EXECUTION_GATE: u32 = 0x1005;
pub const RES_UI_SETTINGS_RESET: u32 = 0x1000;

/// Policy rule IDs reserved for UI Security Spine (`>= 0x1001`, disjoint from Stage 45 `id:1..4`).
pub const RULE_UI_TOUCH_INPUT: u32 = 0x1001;
pub const RULE_UI_DISPLAY_OVERLAY: u32 = 0x1002;
pub const RULE_UI_AIS_ADVISORY: u32 = 0x1003;
pub const RULE_UI_DEV_DIAGNOSTICS: u32 = 0x1004;
pub const RULE_AIS_EXECUTION_GATE: u32 = 0x1005;
pub const RULE_AIS_CALL_DENY_GUARD: u32 = 0x1105;

/// Uniform table mapping UI `ConsentScope` to kernel `(resource_id, CapRights)`.
pub const fn scope_resource_spec(scope: ConsentScope) -> (u32, CapRights) {
    match scope {
        ConsentScope::TouchInput => (RES_UI_TOUCH_INPUT, CapRights::READ),
        ConsentScope::DisplayOverlay => (RES_UI_DISPLAY_OVERLAY, CapRights::WRITE),
        ConsentScope::AisAdvisory => (RES_UI_AIS_ADVISORY, CapRights::CALL),
        ConsentScope::DevDiagnostics => (RES_UI_DEV_DIAGNOSTICS, CapRights::READ),
    }
}

/// Uniform rights mapping for `AisSafetyMode` on `RES_AIS_EXECUTION_GATE` (`INV-CAP-001`).
pub const fn ais_mode_rights(mode: AisSafetyMode) -> CapRights {
    match mode {
        AisSafetyMode::Active => CapRights::from_bits(CapRights::READ.bits() | CapRights::CALL.bits()),
        AisSafetyMode::Restricted => CapRights::READ,
        AisSafetyMode::Killed => CapRights::NONE,
    }
}

fn upsert_scope_policy_rule(
    policy: &mut PolicyEngine,
    res_id: u32,
    rights: CapRights,
    granted: bool,
) -> Result<(), &'static str> {
    let rule = if granted {
        PolicyRule::allow(
            res_id,
            policy.active_version,
            50,
            Subject::Process(UI_SHELL_SUBJECT_PID),
            Resource::Endpoint(res_id),
            rights,
        )
    } else {
        PolicyRule::deny(
            res_id,
            policy.active_version,
            100,
            Subject::Process(UI_SHELL_SUBJECT_PID),
            Resource::Endpoint(res_id),
            CapRights::ALL,
        )
    };
    policy.upsert_rule(rule).map(|_| ()).map_err(|_| "Policy rule table full")
}

fn can_upsert_ais_policy_rules(policy: &PolicyEngine) -> bool {
    policy.can_upsert_rule(RULE_AIS_EXECUTION_GATE)
        && policy.can_upsert_rule(RULE_AIS_CALL_DENY_GUARD)
        && policy.can_upsert_rule(RULE_UI_AIS_ADVISORY)
}

fn sync_ais_policy_rules(
    policy: &mut PolicyEngine,
    mode: AisSafetyMode,
) -> Result<(), &'static str> {
    let ver = policy.active_version;
    match mode {
        AisSafetyMode::Active => {
            policy
                .upsert_rule(PolicyRule::allow(
                    RULE_AIS_EXECUTION_GATE,
                    ver,
                    50,
                    Subject::Process(UI_AIS_SUBJECT_PID),
                    Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                    CapRights::from_bits(CapRights::READ.bits() | CapRights::CALL.bits()),
                ))
                .map_err(|_| "Policy rule table full")?;
            let _ = policy.remove_rule(RULE_AIS_CALL_DENY_GUARD);
            upsert_scope_policy_rule(policy, RES_UI_AIS_ADVISORY, CapRights::CALL, true)?;
        }
        AisSafetyMode::Restricted => {
            policy
                .upsert_rule(PolicyRule::allow(
                    RULE_AIS_EXECUTION_GATE,
                    ver,
                    50,
                    Subject::Process(UI_AIS_SUBJECT_PID),
                    Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                    CapRights::READ,
                ))
                .map_err(|_| "Policy rule table full")?;
            policy
                .upsert_rule(PolicyRule::deny(
                    RULE_AIS_CALL_DENY_GUARD,
                    ver,
                    100,
                    Subject::Process(UI_AIS_SUBJECT_PID),
                    Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                    CapRights::CALL,
                ))
                .map_err(|_| "Policy rule table full")?;
            upsert_scope_policy_rule(policy, RES_UI_AIS_ADVISORY, CapRights::CALL, true)?;
        }
        AisSafetyMode::Killed => {
            policy
                .upsert_rule(PolicyRule::deny(
                    RULE_AIS_EXECUTION_GATE,
                    ver,
                    100,
                    Subject::Process(UI_AIS_SUBJECT_PID),
                    Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                    CapRights::ALL,
                ))
                .map_err(|_| "Policy rule table full")?;
            let _ = policy.remove_rule(RULE_AIS_CALL_DENY_GUARD);
            upsert_scope_policy_rule(policy, RES_UI_AIS_ADVISORY, CapRights::CALL, false)?;
        }
    }
    Ok(())
}

/// Derives the authoritative `AisSafetyMode` currently in effect across `ConsentBroker` & `PolicyEngine`.
pub fn current_authoritative_ais_mode(
    broker: &ConsentBroker,
    policy: &PolicyEngine,
    timestamp_sec: u32,
) -> AisSafetyMode {
    let ts = timestamp_sec as u64;
    let adv_ok = broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_SHELL_SUBJECT_PID),
                &Resource::Endpoint(RES_UI_AIS_ADVISORY),
                CapRights::CALL,
            )
            .is_allowed();
    if !adv_ok {
        return AisSafetyMode::Killed;
    }
    let read_ok = broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_AIS_SUBJECT_PID),
                &Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                CapRights::READ,
            )
            .is_allowed();
    if !read_ok {
        return AisSafetyMode::Killed;
    }
    let call_ok = broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_AIS_SUBJECT_PID),
                &Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                CapRights::CALL,
            )
            .is_allowed();
    if call_ok {
        AisSafetyMode::Active
    } else {
        AisSafetyMode::Restricted
    }
}

/// Checks whether a UI `ConsentScope` is genuinely permitted by BOTH `ConsentBroker` & `PolicyEngine`.
pub fn check_scope_with(
    broker: &ConsentBroker,
    policy: &PolicyEngine,
    audit: &AuditLog,
    scope: ConsentScope,
    timestamp_sec: u32,
) -> bool {
    let ts = timestamp_sec as u64;
    if scope == ConsentScope::AisAdvisory {
        return check_ais_with(broker, policy, audit, false, timestamp_sec);
    }
    let (res_id, rights) = scope_resource_spec(scope);
    broker.check_consent(UI_SHELL_SUBJECT_PID, res_id, rights, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_SHELL_SUBJECT_PID),
                &Resource::Endpoint(res_id),
                rights,
            )
            .is_allowed()
}

/// Checks whether AIS advisory (`requires_execution_call=false`) or autonomous execution (`true`) is permitted.
/// Fails closed if `AuditLog` is exhausted or if `ConsentBroker` / `PolicyEngine` disagree or deny (`HIGH-01..03`).
pub fn check_ais_with(
    broker: &ConsentBroker,
    policy: &PolicyEngine,
    audit: &AuditLog,
    requires_execution_call: bool,
    timestamp_sec: u32,
) -> bool {
    if audit.is_exhausted() {
        return false;
    }
    let ts = timestamp_sec as u64;
    let adv_ok = broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_SHELL_SUBJECT_PID),
                &Resource::Endpoint(RES_UI_AIS_ADVISORY),
                CapRights::CALL,
            )
            .is_allowed();
    if !adv_ok {
        return false;
    }
    let req_rights = if requires_execution_call {
        CapRights::from_bits(CapRights::READ.bits() | CapRights::CALL.bits())
    } else {
        CapRights::READ
    };
    broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, req_rights, ts)
        && policy
            .evaluate(
                &Subject::Process(UI_AIS_SUBJECT_PID),
                &Resource::Endpoint(RES_AIS_EXECUTION_GATE),
                req_rights,
            )
            .is_allowed()
}

/// Idempotently synchronizes initial UI consent grants and AIS baseline atomically into broker, policy, and audit.
pub fn sync_ui_baseline_with(
    broker: &mut ConsentBroker,
    policy: &mut PolicyEngine,
    audit: &mut AuditLog,
    touch_granted: bool,
    overlay_granted: bool,
    ais_consent_granted: bool,
    diag_granted: bool,
    ais_mode: AisSafetyMode,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;

    // Reconcile AIS mode & advisory flag cleanly (`HIGH-03`): if either is off, both converge to Killed.
    let eff_ais_mode = if !ais_consent_granted || ais_mode == AisSafetyMode::Killed {
        AisSafetyMode::Killed
    } else {
        ais_mode
    };
    let eff_ais_advisory = eff_ais_mode != AisSafetyMode::Killed;

    let initial = [
        (ConsentScope::TouchInput, touch_granted),
        (ConsentScope::DisplayOverlay, overlay_granted),
        (ConsentScope::AisAdvisory, eff_ais_advisory),
        (ConsentScope::DevDiagnostics, diag_granted),
    ];

    let mut missing_slots = 0usize;
    let base_targets = [
        (UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT),
        (UI_SHELL_SUBJECT_PID, RES_UI_DISPLAY_OVERLAY),
        (UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY),
        (UI_SHELL_SUBJECT_PID, RES_UI_DEV_DIAGNOSTICS),
        (UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE),
    ];
    if !broker.can_store_targets(&base_targets, ts_u64) {
        return UiSecuritySyncResult::denied(
            "Consent broker table full on baseline sync",
            current_authoritative_ais_mode(broker, policy, timestamp_sec),
        );
    }
    for &(scope, _) in initial.iter() {
        let (res_id, _) = scope_resource_spec(scope);
        if !broker.has_record_for(UI_SHELL_SUBJECT_PID, res_id) {
            missing_slots += 1;
        }
        if !policy.can_upsert_rule(res_id) {
            return UiSecuritySyncResult::denied(
                "Policy table full on baseline sync",
                current_authoritative_ais_mode(broker, policy, timestamp_sec),
            );
        }
    }
    let need_ais_gate = !broker.has_record_for(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE);
    if need_ais_gate {
        missing_slots += 1;
        if !can_upsert_ais_policy_rules(policy) {
            return UiSecuritySyncResult::denied(
                "Policy table full for AIS gate",
                current_authoritative_ais_mode(broker, policy, timestamp_sec),
            );
        }
    }

    if missing_slots == 0 {
        let cur_mode = current_authoritative_ais_mode(broker, policy, timestamp_sec);
        return UiSecuritySyncResult {
            applied: true,
            audit_seq: None, // Idempotent no-op never attributes stale sequence (`HIGH-01`)
            consent_id: None,
            broker_active: true,
            policy_enforced: true,
            effective_ais_mode: cur_mode,
            effective_ais_advisory: cur_mode != AisSafetyMode::Killed,
            status_message: "",
        };
    }

    if !audit.can_record_with_reserve(missing_slots, AUDIT_EMERGENCY_RESERVE) {
        return UiSecuritySyncResult::denied(
            "Audit log full on baseline sync (fail-closed)",
            current_authoritative_ais_mode(broker, policy, timestamp_sec),
        );
    }

    let mut last_seq = None;
    let mut last_cid = None;

    for &(scope, granted) in initial.iter() {
        let (res_id, rights) = scope_resource_spec(scope);
        if !broker.has_record_for(UI_SHELL_SUBJECT_PID, res_id) {
            let ev = if granted {
                AuditEventType::CapabilityGrant
            } else {
                AuditEventType::CapabilityRevoke
            };
            match broker.set_policy_consent_with_audit(
                audit,
                UI_SHELL_SUBJECT_PID,
                res_id,
                granted,
                rights,
                ts_u64,
                ev,
                false,
            ) {
                Ok((seq, cid)) => {
                    let _ = upsert_scope_policy_rule(policy, res_id, rights, granted);
                    last_seq = Some(seq);
                    last_cid = Some(cid);
                }
                Err(e) => {
                    return UiSecuritySyncResult::denied(
                        e,
                        current_authoritative_ais_mode(broker, policy, timestamp_sec),
                    );
                }
            }
        }
    }

    if need_ais_gate {
        let target_rights = ais_mode_rights(eff_ais_mode);
        let ev = if eff_ais_mode == AisSafetyMode::Killed {
            AuditEventType::PolicyDeny
        } else {
            AuditEventType::PolicyUpdate
        };
        match broker.set_policy_consent_with_audit(
            audit,
            UI_AIS_SUBJECT_PID,
            RES_AIS_EXECUTION_GATE,
            eff_ais_mode != AisSafetyMode::Killed,
            target_rights,
            ts_u64,
            ev,
            false,
        ) {
            Ok((seq, cid)) => {
                let _ = sync_ais_policy_rules(policy, eff_ais_mode);
                last_seq = Some(seq);
                last_cid = Some(cid);
            }
            Err(e) => {
                return UiSecuritySyncResult::denied(
                    e,
                    current_authoritative_ais_mode(broker, policy, timestamp_sec),
                );
            }
        }
    }

    let cur_mode = current_authoritative_ais_mode(broker, policy, timestamp_sec);
    UiSecuritySyncResult {
        applied: true,
        audit_seq: last_seq,
        consent_id: last_cid,
        broker_active: true,
        policy_enforced: true,
        effective_ais_mode: cur_mode,
        effective_ais_advisory: cur_mode != AisSafetyMode::Killed,
        status_message: "",
    }
}

/// Mediates a Privacy Settings `ConsentScope` grant/revocation atomically across broker, policy, and audit.
pub fn sync_ui_consent_with(
    broker: &mut ConsentBroker,
    policy: &mut PolicyEngine,
    audit: &mut AuditLog,
    scope: ConsentScope,
    granted: bool,
    current_ais_mode: AisSafetyMode,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let cur_mode = current_authoritative_ais_mode(broker, policy, timestamp_sec);

    if scope == ConsentScope::AisAdvisory {
        // Reconcile AIS Advisory privacy switch with AIS Execution Gate atomically (`HIGH-03`).
        let target_mode = if granted {
            if current_ais_mode == AisSafetyMode::Killed {
                AisSafetyMode::Active
            } else {
                current_ais_mode
            }
        } else {
            AisSafetyMode::Killed
        };
        let allow_emergency = !granted;
        let reserve = if allow_emergency { 0 } else { AUDIT_EMERGENCY_RESERVE };
        if !can_upsert_ais_policy_rules(policy) {
            return UiSecuritySyncResult::denied("Policy rule table full", cur_mode);
        }
        if !broker.can_store_targets(
            &[
                (UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY),
                (UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE),
            ],
            ts_u64,
        ) {
            return UiSecuritySyncResult::denied("Consent broker table full", cur_mode);
        }
        if !audit.can_record_with_reserve(2, reserve) {
            return UiSecuritySyncResult::denied(
                "Audit log full: AIS consent unchanged (fail-closed)",
                cur_mode,
            );
        }

        let adv_ev = if granted {
            AuditEventType::CapabilityGrant
        } else {
            AuditEventType::CapabilityRevoke
        };
        let gate_ev = if granted {
            AuditEventType::PolicyUpdate
        } else {
            AuditEventType::PolicyDeny
        };

        let (_, adv_cid) = match broker.set_policy_consent_with_audit(
            audit,
            UI_SHELL_SUBJECT_PID,
            RES_UI_AIS_ADVISORY,
            granted,
            CapRights::CALL,
            ts_u64,
            adv_ev,
            allow_emergency,
        ) {
            Ok(v) => v,
            Err(e) => return UiSecuritySyncResult::denied(e, cur_mode),
        };

        let (gate_seq, gate_cid) = match broker.set_policy_consent_with_audit(
            audit,
            UI_AIS_SUBJECT_PID,
            RES_AIS_EXECUTION_GATE,
            granted,
            ais_mode_rights(target_mode),
            ts_u64,
            gate_ev,
            allow_emergency,
        ) {
            Ok(v) => v,
            Err(e) => return UiSecuritySyncResult::denied(e, cur_mode),
        };

        let _ = sync_ais_policy_rules(policy, target_mode);
        let reconciled = current_authoritative_ais_mode(broker, policy, timestamp_sec);
        return UiSecuritySyncResult {
            applied: true,
            audit_seq: Some(gate_seq),
            consent_id: Some(if gate_cid > 0 { gate_cid } else { adv_cid }),
            broker_active: true,
            policy_enforced: true,
            effective_ais_mode: reconciled,
            effective_ais_advisory: reconciled != AisSafetyMode::Killed,
            status_message: "",
        };
    }

    let (res_id, rights) = scope_resource_spec(scope);
    let allow_emergency = !granted;
    let reserve = if allow_emergency { 0 } else { AUDIT_EMERGENCY_RESERVE };
    if !policy.can_upsert_rule(res_id) {
        return UiSecuritySyncResult::denied("Policy rule table full", cur_mode);
    }
    if !audit.can_record_with_reserve(1, reserve) {
        return UiSecuritySyncResult::denied(
            "Audit log full: consent change rejected (fail-closed)",
            cur_mode,
        );
    }

    let ev = if granted {
        AuditEventType::CapabilityGrant
    } else {
        AuditEventType::CapabilityRevoke
    };
    match broker.set_policy_consent_with_audit(
        audit,
        UI_SHELL_SUBJECT_PID,
        res_id,
        granted,
        rights,
        ts_u64,
        ev,
        allow_emergency,
    ) {
        Ok((seq, cid)) => {
            let _ = upsert_scope_policy_rule(policy, res_id, rights, granted);
            UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(seq),
                consent_id: Some(cid),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: cur_mode,
                effective_ais_advisory: cur_mode != AisSafetyMode::Killed,
                status_message: "",
            }
        }
        Err(e) => UiSecuritySyncResult::denied(e, cur_mode),
    }
}

/// Mediates `AisSafetyMode` & AIS Kill Switch transitions atomically with `RES_UI_AIS_ADVISORY`.
pub fn sync_ui_ais_mode_with(
    broker: &mut ConsentBroker,
    policy: &mut PolicyEngine,
    audit: &mut AuditLog,
    mode: AisSafetyMode,
    manual_kill_switch: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let cur_mode = current_authoritative_ais_mode(broker, policy, timestamp_sec);

    if !can_upsert_ais_policy_rules(policy) {
        return UiSecuritySyncResult::denied("Policy rule table full", cur_mode);
    }
    if !broker.can_store_targets(
        &[
            (UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY),
            (UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE),
        ],
        ts_u64,
    ) {
        return UiSecuritySyncResult::denied("Consent broker table full", cur_mode);
    }

    let target_advisory = mode != AisSafetyMode::Killed;
    let adv_currently = broker.check_consent(
        UI_SHELL_SUBJECT_PID,
        RES_UI_AIS_ADVISORY,
        CapRights::CALL,
        ts_u64,
    );
    let need_adv_update = !broker.has_record_for(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY)
        || adv_currently != target_advisory;
    let needed_audit = 1 + if need_adv_update { 1 } else { 0 };
    let allow_emergency = mode == AisSafetyMode::Killed;
    let reserve = if allow_emergency { 0 } else { AUDIT_EMERGENCY_RESERVE };

    if !audit.can_record_with_reserve(needed_audit, reserve) {
        return UiSecuritySyncResult::denied(
            "Audit log full: AIS policy unchanged (fail-closed)",
            cur_mode,
        );
    }

    if need_adv_update {
        let adv_ev = if target_advisory {
            AuditEventType::CapabilityGrant
        } else {
            AuditEventType::CapabilityRevoke
        };
        if let Err(e) = broker.set_policy_consent_with_audit(
            audit,
            UI_SHELL_SUBJECT_PID,
            RES_UI_AIS_ADVISORY,
            target_advisory,
            CapRights::CALL,
            ts_u64,
            adv_ev,
            allow_emergency,
        ) {
            return UiSecuritySyncResult::denied(e, cur_mode);
        }
    }

    let target_rights = ais_mode_rights(mode);
    let gate_ev = if mode == AisSafetyMode::Killed {
        if manual_kill_switch {
            AuditEventType::PolicyDeny
        } else {
            AuditEventType::CapabilityRevoke
        }
    } else {
        AuditEventType::PolicyUpdate
    };

    let (seq, cid) = match broker.set_policy_consent_with_audit(
        audit,
        UI_AIS_SUBJECT_PID,
        RES_AIS_EXECUTION_GATE,
        mode != AisSafetyMode::Killed,
        target_rights,
        ts_u64,
        gate_ev,
        allow_emergency,
    ) {
        Ok(v) => v,
        Err(e) => return UiSecuritySyncResult::denied(e, cur_mode),
    };

    let _ = sync_ais_policy_rules(policy, mode);
    let reconciled = current_authoritative_ais_mode(broker, policy, timestamp_sec);
    UiSecuritySyncResult {
        applied: true,
        audit_seq: Some(seq),
        consent_id: Some(cid),
        broker_active: true,
        policy_enforced: true,
        effective_ais_mode: reconciled,
        effective_ais_advisory: reconciled != AisSafetyMode::Killed,
        status_message: "",
    }
}

/// Restores default permissions atomically while NEVER reactivating a `Killed` AIS state (`HIGH-03`).
pub fn sync_ui_settings_reset_with(
    broker: &mut ConsentBroker,
    policy: &mut PolicyEngine,
    audit: &mut AuditLog,
    preserve_ais_kill: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let cur_mode = current_authoritative_ais_mode(broker, policy, timestamp_sec);
    // Preserve kill if caller requests OR if authoritative kernel state is already Killed (`HIGH-03` defense-in-depth).
    let keep_killed = preserve_ais_kill || cur_mode == AisSafetyMode::Killed;

    let mut needed = 1usize; // Final PolicyUpdate(RES_UI_SETTINGS_RESET)
    for scope in [
        ConsentScope::TouchInput,
        ConsentScope::DisplayOverlay,
        ConsentScope::DevDiagnostics,
    ] {
        let (res_id, rights) = scope_resource_spec(scope);
        if !policy.can_upsert_rule(res_id) {
            return UiSecuritySyncResult::denied("Policy rule table full on reset", cur_mode);
        }
        if !broker.check_consent(UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64) {
            needed += 1;
        }
    }

    if !can_upsert_ais_policy_rules(policy) {
        return UiSecuritySyncResult::denied("Policy rule table full on reset", cur_mode);
    }
    if !broker.can_store_targets(
        &[
            (UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT),
            (UI_SHELL_SUBJECT_PID, RES_UI_DISPLAY_OVERLAY),
            (UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY),
            (UI_SHELL_SUBJECT_PID, RES_UI_DEV_DIAGNOSTICS),
            (UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE),
        ],
        ts_u64,
    ) {
        return UiSecuritySyncResult::denied("Consent broker table full on reset", cur_mode);
    }

    if keep_killed {
        if broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, ts_u64) {
            needed += 1;
        }
        if broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, ts_u64) {
            needed += 1;
        }
    } else {
        if !broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, ts_u64) {
            needed += 1;
        }
        let active_rights = ais_mode_rights(AisSafetyMode::Active);
        if !broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, active_rights, ts_u64) {
            needed += 1;
        }
    }

    let reserve = if keep_killed { 0 } else { AUDIT_EMERGENCY_RESERVE };
    if !audit.can_record_with_reserve(needed, reserve) {
        return UiSecuritySyncResult::denied(
            "Audit log full: reset aborted (fail-closed)",
            cur_mode,
        );
    }

    let mut last_cid = None;
    for scope in [
        ConsentScope::TouchInput,
        ConsentScope::DisplayOverlay,
        ConsentScope::DevDiagnostics,
    ] {
        let (res_id, rights) = scope_resource_spec(scope);
        if !broker.check_consent(UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64) {
            match broker.set_policy_consent_with_audit(
                audit,
                UI_SHELL_SUBJECT_PID,
                res_id,
                true,
                rights,
                ts_u64,
                AuditEventType::CapabilityGrant,
                keep_killed,
            ) {
                Ok((_, cid)) => last_cid = Some(cid),
                Err(e) => return UiSecuritySyncResult::denied(e, cur_mode),
            }
        }
        let _ = upsert_scope_policy_rule(policy, res_id, rights, true);
    }

    let target_ais = if keep_killed {
        AisSafetyMode::Killed
    } else {
        AisSafetyMode::Active
    };
    let adv_wanted = !keep_killed;
    if broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, ts_u64)
        != adv_wanted
    {
        let ev = if adv_wanted {
            AuditEventType::CapabilityGrant
        } else {
            AuditEventType::CapabilityRevoke
        };
        if let Err(e) = broker.set_policy_consent_with_audit(
            audit,
            UI_SHELL_SUBJECT_PID,
            RES_UI_AIS_ADVISORY,
            adv_wanted,
            CapRights::CALL,
            ts_u64,
            ev,
            keep_killed,
        ) {
            return UiSecuritySyncResult::denied(e, cur_mode);
        }
    }

    let target_gate_rights = ais_mode_rights(target_ais);
    let gate_matches = if keep_killed {
        !broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, ts_u64)
    } else {
        broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, target_gate_rights, ts_u64)
    };
    if !gate_matches {
        let ev = if keep_killed {
            AuditEventType::PolicyDeny
        } else {
            AuditEventType::PolicyUpdate
        };
        if let Err(e) = broker.set_policy_consent_with_audit(
            audit,
            UI_AIS_SUBJECT_PID,
            RES_AIS_EXECUTION_GATE,
            !keep_killed,
            target_gate_rights,
            ts_u64,
            ev,
            keep_killed,
        ) {
            return UiSecuritySyncResult::denied(e, cur_mode);
        }
    }
    let _ = sync_ais_policy_rules(policy, target_ais);

    let seq = match audit.record(
        AuditEventType::PolicyUpdate,
        UI_SHELL_SUBJECT_PID,
        RES_UI_SETTINGS_RESET,
        if keep_killed {
            CapRights::from_bits(CapRights::READ.bits() | CapRights::WRITE.bits())
        } else {
            CapRights::ALL
        },
        ts_u64,
    ) {
        Ok(s) => s,
        Err(_) => return UiSecuritySyncResult::denied("Audit log write failed", cur_mode),
    };

    let reconciled = current_authoritative_ais_mode(broker, policy, timestamp_sec);
    UiSecuritySyncResult {
        applied: true,
        audit_seq: Some(seq),
        consent_id: last_cid,
        broker_active: true,
        policy_enforced: true,
        effective_ais_mode: reconciled,
        effective_ais_advisory: reconciled != AisSafetyMode::Killed,
        status_message: "",
    }
}

fn kernel_sync_baseline(
    touch_granted: bool,
    overlay_granted: bool,
    ais_consent_granted: bool,
    diag_granted: bool,
    ais_mode: AisSafetyMode,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock_irqsave();
    let mut policy = POLICY_ENGINE.lock_irqsave();
    let mut audit = AUDIT_LOG.lock_irqsave();
    sync_ui_baseline_with(
        &mut broker,
        &mut policy,
        &mut audit,
        touch_granted,
        overlay_granted,
        ais_consent_granted,
        diag_granted,
        ais_mode,
        timestamp_sec,
    )
}

fn kernel_sync_consent(
    scope: ConsentScope,
    granted: bool,
    current_ais_mode: AisSafetyMode,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock_irqsave();
    let mut policy = POLICY_ENGINE.lock_irqsave();
    let mut audit = AUDIT_LOG.lock_irqsave();
    sync_ui_consent_with(
        &mut broker,
        &mut policy,
        &mut audit,
        scope,
        granted,
        current_ais_mode,
        timestamp_sec,
    )
}

fn kernel_sync_ais_mode(
    mode: AisSafetyMode,
    manual_kill_switch: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock_irqsave();
    let mut policy = POLICY_ENGINE.lock_irqsave();
    let mut audit = AUDIT_LOG.lock_irqsave();
    sync_ui_ais_mode_with(&mut broker, &mut policy, &mut audit, mode, manual_kill_switch, timestamp_sec)
}

fn kernel_sync_settings_reset(preserve_ais_kill: bool, timestamp_sec: u32) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock_irqsave();
    let mut policy = POLICY_ENGINE.lock_irqsave();
    let mut audit = AUDIT_LOG.lock_irqsave();
    sync_ui_settings_reset_with(&mut broker, &mut policy, &mut audit, preserve_ais_kill, timestamp_sec)
}

fn kernel_check_scope_permitted(scope: ConsentScope, timestamp_sec: u32) -> bool {
    let broker = CONSENT_BROKER.lock_irqsave();
    let policy = POLICY_ENGINE.lock_irqsave();
    let audit = AUDIT_LOG.lock_irqsave();
    check_scope_with(&broker, &policy, &audit, scope, timestamp_sec)
}

fn kernel_check_ais_permitted(requires_execution_call: bool, timestamp_sec: u32) -> bool {
    let broker = CONSENT_BROKER.lock_irqsave();
    let policy = POLICY_ENGINE.lock_irqsave();
    let audit = AUDIT_LOG.lock_irqsave();
    check_ais_with(&broker, &policy, &audit, requires_execution_call, timestamp_sec)
}

fn kernel_query_audit_count() -> usize {
    AUDIT_LOG.lock_irqsave().len()
}

/// Authoritative kernel Security Spine hooks bound by EL1 display/UI loops.
pub static KERNEL_UI_SECURITY_HOOKS: UiSecurityHooks = UiSecurityHooks {
    sync_baseline: kernel_sync_baseline,
    sync_consent: kernel_sync_consent,
    sync_ais_mode: kernel_sync_ais_mode,
    sync_settings_reset: kernel_sync_settings_reset,
    check_scope_permitted: kernel_check_scope_permitted,
    check_ais_permitted: kernel_check_ais_permitted,
    query_audit_count: kernel_query_audit_count,
};

/// Verifies remediated `SP-20`/`SP-21` invariants cleanly over isolated instances.
pub fn run_ui_bridge_invariant_checks() {
    let mut broker = ConsentBroker::new();
    let mut policy = PolicyEngine::new();
    let mut audit = AuditLog::new();

    let base = sync_ui_baseline_with(
        &mut broker,
        &mut policy,
        &mut audit,
        true,
        true,
        true,
        true,
        AisSafetyMode::Active,
        1,
    );
    assert!(base.applied && base.broker_active && base.audit_seq.is_some());
    assert!(check_scope_with(&broker, &policy, &audit, ConsentScope::TouchInput, 2));
    assert!(check_ais_with(&broker, &policy, &audit, true, 2));

    // Idempotent re-sync writes 0 audit entries and returns audit_seq=None (no stale attribution).
    let len_before_noop = audit.len();
    let noop = sync_ui_baseline_with(
        &mut broker,
        &mut policy,
        &mut audit,
        true,
        true,
        true,
        true,
        AisSafetyMode::Active,
        2,
    );
    assert!(noop.applied && noop.audit_seq.is_none());
    assert_eq!(audit.len(), len_before_noop);

    // Revoking AisAdvisory reconciles AIS to Killed across BOTH resources & policy engine.
    let rev = sync_ui_consent_with(
        &mut broker,
        &mut policy,
        &mut audit,
        ConsentScope::AisAdvisory,
        false,
        AisSafetyMode::Active,
        3,
    );
    assert!(rev.applied && rev.audit_seq.is_some());
    assert_eq!(rev.effective_ais_mode, AisSafetyMode::Killed);
    assert!(!rev.effective_ais_advisory);
    assert!(!check_ais_with(&broker, &policy, &audit, false, 4));
    assert!(!check_ais_with(&broker, &policy, &audit, true, 4));

    // ResetSettingsDefaults with preserve_ais_kill=true MUST NOT reactivate Killed AIS.
    let rst_killed = sync_ui_settings_reset_with(&mut broker, &mut policy, &mut audit, true, 5);
    assert!(rst_killed.applied);
    assert_eq!(rst_killed.effective_ais_mode, AisSafetyMode::Killed);
    assert!(!check_ais_with(&broker, &policy, &audit, false, 6));

    // Explicit user transition to Restricted enforces READ-only AIS, denying CALL.
    let rest = sync_ui_ais_mode_with(&mut broker, &mut policy, &mut audit, AisSafetyMode::Restricted, false, 7);
    assert!(rest.applied && rest.audit_seq.is_some());
    assert_eq!(rest.effective_ais_mode, AisSafetyMode::Restricted);
    assert!(check_ais_with(&broker, &policy, &audit, false, 8));
    assert!(!check_ais_with(&broker, &policy, &audit, true, 8));

    // ResetSettingsDefaults when NOT killed restores Active cleanly.
    let rst_active = sync_ui_settings_reset_with(&mut broker, &mut policy, &mut audit, false, 9);
    assert!(rst_active.applied);
    assert_eq!(rst_active.effective_ais_mode, AisSafetyMode::Active);
    assert!(check_ais_with(&broker, &policy, &audit, true, 10));

    // Audit exhaustion must fail closed with zero unaudited mutations and audit_seq=None.
    while !audit.is_exhausted() {
        audit
            .record(AuditEventType::PolicyAllow, 9, 99, CapRights::READ, 20)
            .unwrap();
    }
    let denied = sync_ui_consent_with(
        &mut broker,
        &mut policy,
        &mut audit,
        ConsentScope::TouchInput,
        false,
        AisSafetyMode::Active,
        21,
    );
    assert!(!denied.applied && denied.audit_seq.is_none());
    assert!(
        broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 21),
        "Failed audit write must NOT leave unrecorded revocation"
    );
    assert!(!check_ais_with(&broker, &policy, &audit, false, 21));
    assert!(audit.verify_integrity().is_ok());

    let _ = PolicyAction::Deny;
}

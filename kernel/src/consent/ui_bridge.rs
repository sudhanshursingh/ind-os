//! Kernel Security Spine Bridge for EL1 UI Consent & AIS Safety Controls (`DEBT-03`, `SP-20`/`SP-21`).
//!
//! Mediates every UI consent grant/revocation, AIS kill-switch / mode transition, and settings
//! reset directly through `CONSENT_BROKER` (`INV-CON-001`) and SHA-256 hash-chained `AUDIT_LOG`
//! (`INV-AUD-001`).

use crate::audit::{AuditEventType, AuditLog, AUDIT_LOG};
use crate::capability::rights::CapRights;
use crate::consent::{ConsentBroker, ConsentDecision, CONSENT_BROKER};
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

fn grant_via_broker(
    broker: &mut ConsentBroker,
    audit: &mut AuditLog,
    pid: ProcessId,
    resource_id: u32,
    rights: CapRights,
    ts_u64: u64,
) -> (Option<u64>, Option<u64>) {
    let _ = broker.revoke_consent_for_resource_with_audit(audit, pid, resource_id, ts_u64);
    let Ok(cid) = broker.request_consent_scoped_with_audit(audit, pid, resource_id, rights, ts_u64, 0, false, 0) else {
        return (audit.last_entry().map(|e| e.sequence), None);
    };
    match broker.submit_decision_with_audit(audit, cid, ConsentDecision::Granted, rights, ts_u64) {
        Ok(rec) => (
            if rec.audit_seq > 0 { Some(rec.audit_seq) } else { audit.last_entry().map(|e| e.sequence) },
            Some(cid),
        ),
        Err(_) => (audit.last_entry().map(|e| e.sequence), None),
    }
}

fn revoke_or_record_via_broker(
    broker: &mut ConsentBroker,
    audit: &mut AuditLog,
    pid: ProcessId,
    resource_id: u32,
    ts_u64: u64,
) -> Option<u64> {
    let revoked = broker.revoke_consent_for_resource_with_audit(audit, pid, resource_id, ts_u64);
    if revoked == 0 {
        let _ = audit.record(AuditEventType::CapabilityRevoke, pid, resource_id, CapRights::NONE, ts_u64);
    }
    audit.last_entry().map(|e| e.sequence)
}

/// Idempotently synchronizes initial UI consent grants and AIS baseline into `broker` and `audit`.
pub fn sync_ui_baseline_with(
    broker: &mut ConsentBroker,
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
    let initial = [
        (ConsentScope::TouchInput, touch_granted),
        (ConsentScope::DisplayOverlay, overlay_granted),
        (ConsentScope::AisAdvisory, ais_consent_granted),
        (ConsentScope::DevDiagnostics, diag_granted),
    ];

    let mut last_seq = audit.last_entry().map(|e| e.sequence);
    let mut last_cid = None;

    for (scope, granted) in initial {
        let (res_id, rights) = scope_resource_spec(scope);
        if !broker.has_record_for(UI_SHELL_SUBJECT_PID, res_id) {
            if granted {
                let (seq, cid) = grant_via_broker(broker, audit, UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64);
                last_seq = seq.or(last_seq);
                last_cid = cid.or(last_cid);
            } else {
                last_seq = revoke_or_record_via_broker(broker, audit, UI_SHELL_SUBJECT_PID, res_id, ts_u64).or(last_seq);
            }
        }
    }

    if !broker.has_record_for(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE) {
        let ais_res = sync_ui_ais_mode_with(broker, audit, ais_mode, false, timestamp_sec);
        last_seq = ais_res.audit_seq.or(last_seq);
        last_cid = ais_res.consent_id.or(last_cid);
    }

    UiSecuritySyncResult {
        audit_seq: last_seq,
        consent_id: last_cid,
        broker_active: true,
    }
}

/// Mediates a Privacy Settings `ConsentScope` grant or revocation through `ConsentBroker` & `AuditLog`.
pub fn sync_ui_consent_with(
    broker: &mut ConsentBroker,
    audit: &mut AuditLog,
    scope: ConsentScope,
    granted: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let (res_id, rights) = scope_resource_spec(scope);

    let (audit_seq, consent_id) = if granted {
        grant_via_broker(broker, audit, UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64)
    } else {
        let seq = revoke_or_record_via_broker(broker, audit, UI_SHELL_SUBJECT_PID, res_id, ts_u64);
        (seq, None)
    };

    UiSecuritySyncResult {
        audit_seq,
        consent_id,
        broker_active: true,
    }
}

/// Mediates `AisSafetyMode` & AIS Kill Switch transitions through `ConsentBroker` & `AuditLog`.
pub fn sync_ui_ais_mode_with(
    broker: &mut ConsentBroker,
    audit: &mut AuditLog,
    mode: AisSafetyMode,
    manual_kill_switch: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let target_rights = ais_mode_rights(mode);

    let (mut seq, cid) = if mode == AisSafetyMode::Killed {
        let r_seq = revoke_or_record_via_broker(broker, audit, UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, ts_u64);
        if manual_kill_switch {
            if let Ok(p_seq) = audit.record(
                AuditEventType::PolicyDeny,
                UI_AIS_SUBJECT_PID,
                RES_AIS_EXECUTION_GATE,
                CapRights::NONE,
                ts_u64,
            ) {
                (Some(p_seq), None)
            } else {
                (r_seq, None)
            }
        } else {
            (r_seq, None)
        }
    } else {
        let grant_res = grant_via_broker(
            broker,
            audit,
            UI_AIS_SUBJECT_PID,
            RES_AIS_EXECUTION_GATE,
            target_rights,
            ts_u64,
        );
        if let Ok(u_seq) = audit.record(
            AuditEventType::PolicyUpdate,
            UI_AIS_SUBJECT_PID,
            RES_AIS_EXECUTION_GATE,
            target_rights,
            ts_u64,
        ) {
            (Some(u_seq), grant_res.1)
        } else {
            grant_res
        }
    };

    if seq.is_none() {
        seq = audit.last_entry().map(|e| e.sequence);
    }

    UiSecuritySyncResult {
        audit_seq: seq,
        consent_id: cid,
        broker_active: true,
    }
}

/// Re-synchronizes default consent grants in `ConsentBroker` after settings reset and records `PolicyUpdate`.
pub fn sync_ui_settings_reset_with(
    broker: &mut ConsentBroker,
    audit: &mut AuditLog,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    audit.init();
    let ts_u64 = timestamp_sec as u64;
    let mut last_cid = None;

    for scope in ConsentScope::ALL {
        let (res_id, rights) = scope_resource_spec(scope);
        if !broker.check_consent(UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64) {
            let (_, cid) = grant_via_broker(broker, audit, UI_SHELL_SUBJECT_PID, res_id, rights, ts_u64);
            last_cid = cid.or(last_cid);
        }
    }

    let seq = audit
        .record(
            AuditEventType::PolicyUpdate,
            UI_SHELL_SUBJECT_PID,
            RES_UI_SETTINGS_RESET,
            CapRights::ALL,
            ts_u64,
        )
        .ok()
        .or_else(|| audit.last_entry().map(|e| e.sequence));

    UiSecuritySyncResult {
        audit_seq: seq,
        consent_id: last_cid,
        broker_active: true,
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
    // Strict lock ordering: always acquire CONSENT_BROKER before AUDIT_LOG (matches ConsentBroker methods).
    let mut broker = CONSENT_BROKER.lock();
    let mut audit = AUDIT_LOG.lock();
    sync_ui_baseline_with(
        &mut broker,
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
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock();
    let mut audit = AUDIT_LOG.lock();
    sync_ui_consent_with(&mut broker, &mut audit, scope, granted, timestamp_sec)
}

fn kernel_sync_ais_mode(
    mode: AisSafetyMode,
    manual_kill_switch: bool,
    timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock();
    let mut audit = AUDIT_LOG.lock();
    sync_ui_ais_mode_with(&mut broker, &mut audit, mode, manual_kill_switch, timestamp_sec)
}

fn kernel_sync_settings_reset(timestamp_sec: u32) -> UiSecuritySyncResult {
    let mut broker = CONSENT_BROKER.lock();
    let mut audit = AUDIT_LOG.lock();
    sync_ui_settings_reset_with(&mut broker, &mut audit, timestamp_sec)
}

fn kernel_query_audit_count() -> usize {
    AUDIT_LOG.lock().len()
}

/// Authoritative kernel Security Spine hooks bound by EL1 display/UI loops.
pub static KERNEL_UI_SECURITY_HOOKS: UiSecurityHooks = UiSecurityHooks {
    sync_baseline: kernel_sync_baseline,
    sync_consent: kernel_sync_consent,
    sync_ais_mode: kernel_sync_ais_mode,
    sync_settings_reset: kernel_sync_settings_reset,
    query_audit_count: kernel_query_audit_count,
};

/// Verifies `DEBT-03` invariants cleanly over isolated `ConsentBroker` + `AuditLog` instances.
pub fn run_ui_bridge_invariant_checks() {
    let mut broker = ConsentBroker::new();
    let mut audit = AuditLog::new();

    let base = sync_ui_baseline_with(&mut broker, &mut audit, true, true, true, true, AisSafetyMode::Active, 1);
    assert!(base.broker_active && base.audit_seq.is_some());
    assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, 2));
    assert!(broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 2));

    let rev = sync_ui_consent_with(&mut broker, &mut audit, ConsentScope::AisAdvisory, false, 3);
    assert!(rev.audit_seq.is_some());
    assert!(!broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, 4));

    let killed = sync_ui_ais_mode_with(&mut broker, &mut audit, AisSafetyMode::Killed, true, 5);
    assert!(killed.audit_seq.is_some());
    assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 6));
    assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 6));

    let rest = sync_ui_ais_mode_with(&mut broker, &mut audit, AisSafetyMode::Restricted, false, 7);
    assert!(rest.audit_seq.is_some());
    assert!(broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 8));
    assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 8));

    let rst = sync_ui_settings_reset_with(&mut broker, &mut audit, 9);
    assert!(rst.audit_seq.is_some());
    assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, 10));
    assert!(audit.verify_integrity().is_ok(), "UI security transitions must keep unbroken SHA-256 chain");
}

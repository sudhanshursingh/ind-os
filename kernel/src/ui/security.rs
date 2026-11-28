//! Safe, Zero-Heap Bridge Contract Between UI Controls and Kernel Security Spine (`SP-20` / `SP-21`).
//!
//! Keeps `kernel/src/ui/` `#[forbid(unsafe_code)]` and standalone-testable while allowing kernel
//! builds (`hanoip` and QEMU) to mediate UI consent changes, AIS kill-switch state transitions, and
//! runtime downstream enforcement synchronously through `CONSENT_BROKER`, `POLICY_ENGINE`, and `AUDIT_LOG`.

use crate::ui::notifications::AisSafetyMode;
use crate::ui::settings_store::ConsentScope;

/// Result returned synchronously by kernel `CONSENT_BROKER` / `POLICY_ENGINE` / `AUDIT_LOG` mediation hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiSecuritySyncResult {
    /// True iff the requested state transition succeeded and was hash-chained in `AUDIT_LOG`.
    pub applied: bool,
    /// Exact sequence number written during *this* transition (never a stale prior sequence).
    pub audit_seq: Option<u64>,
    pub consent_id: Option<u64>,
    pub broker_active: bool,
    pub policy_enforced: bool,
    /// Effective AIS mode reconciled with `CONSENT_BROKER` and `POLICY_ENGINE`.
    pub effective_ais_mode: AisSafetyMode,
    /// Effective `ConsentScope::AisAdvisory` synchronized with `effective_ais_mode`.
    pub effective_ais_advisory: bool,
    pub status_message: &'static str,
}

impl UiSecuritySyncResult {
    pub const fn empty() -> Self {
        Self {
            applied: true,
            audit_seq: None,
            consent_id: None,
            broker_active: false,
            policy_enforced: false,
            effective_ais_mode: AisSafetyMode::Active,
            effective_ais_advisory: true,
            status_message: "",
        }
    }

    pub const fn denied(msg: &'static str, effective_ais_mode: AisSafetyMode) -> Self {
        Self {
            applied: false,
            audit_seq: None,
            consent_id: None,
            broker_active: true,
            policy_enforced: true,
            effective_ais_mode,
            effective_ais_advisory: !matches!(effective_ais_mode, AisSafetyMode::Killed),
            status_message: msg,
        }
    }
}

/// Safe function-pointer hooks binding EL1 UI actions and enforcement gates to kernel security spine primitives.
#[derive(Clone, Copy)]
pub struct UiSecurityHooks {
    pub sync_baseline: fn(
        touch_granted: bool,
        overlay_granted: bool,
        ais_consent_granted: bool,
        diag_granted: bool,
        ais_mode: AisSafetyMode,
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub sync_consent: fn(
        scope: ConsentScope,
        granted: bool,
        current_ais_mode: AisSafetyMode,
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub sync_ais_mode: fn(
        mode: AisSafetyMode,
        manual_kill_switch: bool,
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub sync_settings_reset: fn(
        preserve_ais_kill: bool,
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub check_scope_permitted: fn(scope: ConsentScope, timestamp_sec: u32) -> bool,
    pub check_ais_permitted: fn(requires_execution_call: bool, timestamp_sec: u32) -> bool,
    pub query_audit_count: fn() -> usize,
}

fn noop_sync_baseline(
    _touch_granted: bool,
    _overlay_granted: bool,
    ais_consent_granted: bool,
    _diag_granted: bool,
    ais_mode: AisSafetyMode,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let eff_mode = if !ais_consent_granted {
        AisSafetyMode::Killed
    } else {
        ais_mode
    };
    UiSecuritySyncResult {
        effective_ais_mode: eff_mode,
        effective_ais_advisory: eff_mode != AisSafetyMode::Killed,
        ..UiSecuritySyncResult::empty()
    }
}

fn noop_sync_consent(
    scope: ConsentScope,
    granted: bool,
    current_ais_mode: AisSafetyMode,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let eff_mode = if scope == ConsentScope::AisAdvisory {
        if granted {
            if current_ais_mode == AisSafetyMode::Killed {
                AisSafetyMode::Active
            } else {
                current_ais_mode
            }
        } else {
            AisSafetyMode::Killed
        }
    } else {
        current_ais_mode
    };
    UiSecuritySyncResult {
        effective_ais_mode: eff_mode,
        effective_ais_advisory: eff_mode != AisSafetyMode::Killed,
        ..UiSecuritySyncResult::empty()
    }
}

fn noop_sync_ais_mode(
    mode: AisSafetyMode,
    _manual_kill_switch: bool,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    UiSecuritySyncResult {
        effective_ais_mode: mode,
        effective_ais_advisory: mode != AisSafetyMode::Killed,
        ..UiSecuritySyncResult::empty()
    }
}

fn noop_sync_settings_reset(
    preserve_ais_kill: bool,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    let eff_mode = if preserve_ais_kill {
        AisSafetyMode::Killed
    } else {
        AisSafetyMode::Active
    };
    UiSecuritySyncResult {
        effective_ais_mode: eff_mode,
        effective_ais_advisory: !preserve_ais_kill,
        ..UiSecuritySyncResult::empty()
    }
}

fn noop_check_scope_permitted(_scope: ConsentScope, _timestamp_sec: u32) -> bool {
    true
}

fn noop_check_ais_permitted(_requires_execution_call: bool, _timestamp_sec: u32) -> bool {
    true
}

fn noop_query_audit_count() -> usize {
    0
}

impl UiSecurityHooks {
    pub const fn noop() -> Self {
        Self {
            sync_baseline: noop_sync_baseline,
            sync_consent: noop_sync_consent,
            sync_ais_mode: noop_sync_ais_mode,
            sync_settings_reset: noop_sync_settings_reset,
            check_scope_permitted: noop_check_scope_permitted,
            check_ais_permitted: noop_check_ais_permitted,
            query_audit_count: noop_query_audit_count,
        }
    }
}

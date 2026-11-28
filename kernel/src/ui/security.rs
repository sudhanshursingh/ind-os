//! Safe, Zero-Heap Bridge Contract Between UI Controls and Kernel Security Spine (`SP-20` / `SP-21`).
//!
//! Keeps `kernel/src/ui/` `#[forbid(unsafe_code)]` and standalone-testable while allowing kernel
//! builds (`hanoip` and QEMU) to mediate UI consent changes and AIS kill-switch state transitions
//! through `CONSENT_BROKER` and `AUDIT_LOG`.

use crate::ui::notifications::AisSafetyMode;
use crate::ui::settings_store::ConsentScope;

/// Result returned synchronously by kernel `CONSENT_BROKER` / `AUDIT_LOG` mediation hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiSecuritySyncResult {
    pub audit_seq: Option<u64>,
    pub consent_id: Option<u64>,
    pub broker_active: bool,
}

impl UiSecuritySyncResult {
    pub const fn empty() -> Self {
        Self {
            audit_seq: None,
            consent_id: None,
            broker_active: false,
        }
    }
}

/// Safe function-pointer hooks binding EL1 UI actions to kernel security spine primitives.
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
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub sync_ais_mode: fn(
        mode: AisSafetyMode,
        manual_kill_switch: bool,
        timestamp_sec: u32,
    ) -> UiSecuritySyncResult,
    pub sync_settings_reset: fn(timestamp_sec: u32) -> UiSecuritySyncResult,
    pub query_audit_count: fn() -> usize,
}

fn noop_sync_baseline(
    _touch_granted: bool,
    _overlay_granted: bool,
    _ais_consent_granted: bool,
    _diag_granted: bool,
    _ais_mode: AisSafetyMode,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    UiSecuritySyncResult::empty()
}

fn noop_sync_consent(
    _scope: ConsentScope,
    _granted: bool,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    UiSecuritySyncResult::empty()
}

fn noop_sync_ais_mode(
    _mode: AisSafetyMode,
    _manual_kill_switch: bool,
    _timestamp_sec: u32,
) -> UiSecuritySyncResult {
    UiSecuritySyncResult::empty()
}

fn noop_sync_settings_reset(_timestamp_sec: u32) -> UiSecuritySyncResult {
    UiSecuritySyncResult::empty()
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
            query_audit_count: noop_query_audit_count,
        }
    }
}

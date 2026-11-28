//! Host Security Spine Integration Suite (`SP-20` / `SP-21`, `DEBT-03`).
//!
//! Compiles and exercises the EXACT shared production kernel code without emulation bypass:
//! - `kernel/src/audit/{entry,log,sha256,tests,mod}.rs`
//! - `kernel/src/consent/{record,surface,broker,tests,ui_bridge,mod}.rs`
//! - `kernel/src/capability/rights.rs`
//! - `kernel/src/ui/*`

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {{}};
}

mod interrupts {
    pub fn disable_interrupts_save() -> u64 {
        0
    }
    pub fn restore_interrupts(_prev: u64) {}
}

mod task {
    pub type ProcessId = u32;
}

#[path = "../kernel/src/capability/rights.rs"]
pub mod _kernel_rights;
#[path = "../kernel/src/sync/spinlock.rs"]
pub mod _kernel_spinlock;

mod capability {
    pub use crate::_kernel_rights as rights;
}

mod sync {
    pub use crate::_kernel_spinlock as spinlock;
}

#[path = "../kernel/src/audit/mod.rs"]
mod audit;

#[path = "../kernel/src/consent/mod.rs"]
mod consent;

#[path = "../kernel/src/ui/mod.rs"]
mod ui;

#[cfg(test)]
mod security_spine_ui_tests {
    use crate::audit::{run_audit_tests, AuditEventType, AuditLog, AUDIT_LOG, MAX_AUDIT_ENTRIES};
    use crate::capability::rights::CapRights;
    use crate::consent::ui_bridge::{
        run_ui_bridge_invariant_checks, sync_ui_ais_mode_with, sync_ui_baseline_with,
        sync_ui_consent_with, sync_ui_settings_reset_with, RES_AIS_EXECUTION_GATE,
        RES_UI_AIS_ADVISORY, RES_UI_DEV_DIAGNOSTICS, RES_UI_DISPLAY_OVERLAY,
        RES_UI_SETTINGS_RESET, RES_UI_TOUCH_INPUT, UI_AIS_SUBJECT_PID, UI_SHELL_SUBJECT_PID,
    };
    use crate::consent::{run_consent_tests, ConsentBroker, CONSENT_BROKER, KERNEL_UI_SECURITY_HOOKS};
    use crate::ui::notifications::MAX_RECEIPTS;
    use crate::ui::shell::execute_ui_action;
    use crate::ui::{AisSafetyMode, ConsentReceiptEntry, ConsentScope, IndosShellState, UiAction};
    use std::sync::Mutex;

    static GLOBAL_SPINE_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn sp20_sp21_kernel_unit_and_bridge_suites_pass() {
        let _guard = GLOBAL_SPINE_LOCK.lock().unwrap();
        run_audit_tests();
        run_consent_tests();
        run_ui_bridge_invariant_checks();
    }

    #[test]
    fn debt03_ui_shell_actions_drive_real_consent_broker_and_sha256_audit_chain() {
        let _guard = GLOBAL_SPINE_LOCK.lock().unwrap();
        let audit_start_len = AUDIT_LOG.lock().len();

        let mut ui = IndosShellState::with_security_hooks(KERNEL_UI_SECURITY_HOOKS);
        ui.clock_sec = 100;
        ui.sync_security_baseline();
        // Idempotent second sync must not duplicate records
        ui.sync_security_baseline();

        let audit_after_base = AUDIT_LOG.lock().len();
        assert!(audit_after_base > audit_start_len, "baseline sync must append audit records");
        assert!(AUDIT_LOG.lock().verify_integrity().is_ok());

        {
            let broker = CONSENT_BROKER.lock();
            assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 100));
            assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_DISPLAY_OVERLAY, CapRights::WRITE, 100));
            assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, 100));
            assert!(broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_DEV_DIAGNOSTICS, CapRights::READ, 100));
            assert!(broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 100));
        }

        let mut noop_reprobe = || {};
        // 1. Revoke TouchInput via real shell action -> Settings + ConsentBroker + AuditLog + Receipt
        ui.clock_sec = 105;
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::TouchInput), true, &mut noop_reprobe);
        assert!(!ui.settings.is_consent_granted(ConsentScope::TouchInput));
        assert!(!CONSENT_BROKER.lock().check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 105));
        let seq_revoke = ui.last_audit_seq.expect("audit seq on revoke");

        let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
        let rcnt = ui.notifications.collect_active_receipts(&mut recs);
        assert!(rcnt >= 1);
        assert_eq!(recs[0].kernel_audit_seq, Some(seq_revoke));

        // 2. Manual AIS Kill Switch via real shell action -> halts AIS READ & CALL in ConsentBroker
        ui.clock_sec = 110;
        execute_ui_action(&mut ui, UiAction::ToggleAisKillSwitch, true, &mut noop_reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        {
            let broker = CONSENT_BROKER.lock();
            assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 110));
            assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 110));
        }

        // 3. Cycle AIS Mode from Killed -> Active -> Restricted -> verify monotonic attenuation (`INV-CAP-001`)
        ui.clock_sec = 115;
        execute_ui_action(&mut ui, UiAction::CycleAisMode, true, &mut noop_reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Active);
        assert!(CONSENT_BROKER.lock().check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 115));

        ui.clock_sec = 120;
        execute_ui_action(&mut ui, UiAction::CycleAisMode, true, &mut noop_reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Restricted);
        {
            let broker = CONSENT_BROKER.lock();
            assert!(broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 120));
            assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::CALL, 120));
        }

        // 4. ResetSettingsDefaults restores TouchInput in Settings AND ConsentBroker + writes PolicyUpdate
        ui.clock_sec = 125;
        execute_ui_action(&mut ui, UiAction::ResetSettingsDefaults, true, &mut noop_reprobe);
        assert!(ui.settings.is_consent_granted(ConsentScope::TouchInput));
        assert!(CONSENT_BROKER.lock().check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 125));

        let audit = AUDIT_LOG.lock();
        assert!(audit.verify_integrity().is_ok());
        let last = audit.last_entry().expect("last audit entry");
        assert_eq!(last.event_type, AuditEventType::PolicyUpdate);
        assert_eq!(last.target_id, RES_UI_SETTINGS_RESET);
        let seal = audit.compute_seal().expect("seal computed");
        assert!(audit.verify_seal(&seal));
    }

    #[test]
    fn debt03_repeated_50x_consent_toggles_recycle_slots_and_saturation_fails_closed() {
        let mut broker = ConsentBroker::new();
        let mut audit = AuditLog::new();
        sync_ui_baseline_with(&mut broker, &mut audit, true, true, true, true, AisSafetyMode::Active, 1);

        // Toggle 50 times (> MAX_CONSENT_RECORDS = 32): slot recycling must prevent broker capacity failure
        let mut granted = true;
        for step in 2u32..52u32 {
            granted = !granted;
            let res = sync_ui_consent_with(&mut broker, &mut audit, ConsentScope::DisplayOverlay, granted, step);
            assert!(res.broker_active);
            assert_eq!(
                broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_DISPLAY_OVERLAY, CapRights::WRITE, step as u64),
                granted
            );
        }
        assert!(audit.verify_integrity().is_ok());

        // Saturate audit log to MAX_AUDIT_ENTRIES (128) and ensure further UI transitions fail closed without panic
        while audit.len() < MAX_AUDIT_ENTRIES {
            audit
                .record(AuditEventType::PolicyAllow, 9, 99, CapRights::READ, 100)
                .unwrap();
        }
        assert_eq!(audit.len(), MAX_AUDIT_ENTRIES);

        let ov = sync_ui_ais_mode_with(&mut broker, &mut audit, AisSafetyMode::Killed, true, 999);
        assert!(ov.broker_active);
        assert!(!broker.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 999));
        assert_eq!(audit.len(), MAX_AUDIT_ENTRIES, "AuditLog must stay capped at 128 on overflow");
        assert!(audit.verify_integrity().is_ok());

        // Reset defaults remains safe even when audit capacity is full
        let rst = sync_ui_settings_reset_with(&mut broker, &mut audit, 1000);
        assert!(rst.broker_active);
        assert!(audit.verify_integrity().is_ok());
    }
}

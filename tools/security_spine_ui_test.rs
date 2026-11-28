//! Host Security Spine Integration Suite (`SP-20` / `SP-21`, `DEBT-03`).
//!
//! EXPLICIT SCOPE & LIMITATIONS (`MEDIUM-03`):
//! Compiles shared kernel modules (`audit`, `consent`, `policy`, and `ui`) on the host `std`
//! test target against lightweight stubs for `interrupts::disable_interrupts_save` (no-op `0`),
//! `interrupts::restore_interrupts`, `task::ProcessId`, `object::KObjectId`, and `syscall` errnos.
//! Host `Mutex` serializes tests within this host binary and does NOT exercise real ARM64
//! `DAIF.I` interrupt masking, SMP spinlock contention across physical cores, GIC/timer IRQs,
//! or Moto G60 (`hanoip`) MMIO (`GENI_SPI`, `ILI7807S`, `simplefb`). Kernel AArch64 hardware/QEMU
//! execution is required separately to validate runtime interrupts and device hardware paths.

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {{}};
}

mod interrupts {
    // Host-test stub: real ARM64 DAIF masking is NOT tested here (`MEDIUM-03`).
    pub fn disable_interrupts_save() -> u64 {
        0
    }
    pub fn restore_interrupts(_prev: u64) {}
}

mod task {
    pub type ProcessId = u32;
}

mod object {
    pub type KObjectId = u64;
}

mod syscall {
    pub const EPERM: i64 = -1;
    pub const EBADF: i64 = -9;
    pub const ENOMEM: i64 = -12;
    pub const EINVAL: i64 = -22;
}

#[path = "../kernel/src/capability/rights.rs"]
pub mod _kernel_rights;
#[path = "../kernel/src/sync/spinlock.rs"]
pub mod _kernel_spinlock;
#[path = "../kernel/src/policy/rule.rs"]
pub mod _kernel_policy_rule;
#[path = "../kernel/src/policy/engine.rs"]
pub mod _kernel_policy_engine;

mod capability {
    pub use crate::_kernel_rights as rights;
    pub mod table {
        use crate::_kernel_rights::CapRights;
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum CapType {
            Empty,
            Object(u64),
            Endpoint(u32),
            MemoryRegion { base: usize, size: usize },
        }
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Capability {
            pub cap_type: CapType,
            pub rights: CapRights,
            pub is_valid: bool,
        }
    }
}

mod sync {
    pub use crate::_kernel_spinlock as spinlock;
    pub use crate::_kernel_spinlock::Spinlock;
}

mod policy {
    pub use crate::_kernel_policy_rule as rule;
    pub use crate::_kernel_policy_engine as engine;

    use crate::sync::Spinlock;
    pub use engine::PolicyEngine;
    pub static POLICY_ENGINE: Spinlock<PolicyEngine> = Spinlock::new(PolicyEngine::new());
}

#[path = "../kernel/src/audit/mod.rs"]
mod audit;

#[path = "../kernel/src/consent/mod.rs"]
mod consent;

#[path = "../kernel/src/ui/mod.rs"]
mod ui;

#[cfg(test)]
mod security_spine_ui_tests {
    use crate::audit::{
        run_audit_tests, AuditEventType, AuditLog, AUDIT_EMERGENCY_RESERVE, AUDIT_LOG,
    };
    use crate::capability::rights::CapRights;
    use crate::consent::ui_bridge::{
        check_ais_with, run_ui_bridge_invariant_checks, sync_ui_ais_mode_with,
        sync_ui_baseline_with, sync_ui_consent_with, RES_AIS_EXECUTION_GATE, RES_UI_AIS_ADVISORY,
        RES_UI_DEV_DIAGNOSTICS, RES_UI_SETTINGS_RESET, RES_UI_TOUCH_INPUT, UI_AIS_SUBJECT_PID,
        UI_SHELL_SUBJECT_PID,
    };
    use crate::consent::{run_consent_tests, ConsentBroker, CONSENT_BROKER, KERNEL_UI_SECURITY_HOOKS};
    use crate::policy::rule::{Resource, Subject};
    use crate::policy::{PolicyEngine, POLICY_ENGINE};
    use crate::ui::notifications::MAX_RECEIPTS;
    use crate::ui::shell::{execute_ui_action, handle_pointer_input, render_shell_frame, PointerInputKind};
    use crate::ui::tokens::{TextScale, HANOIP_HEIGHT, HANOIP_WIDTH};
    use crate::ui::{
        AisSafetyMode, ConsentReceiptEntry, ConsentScope, IndosShellState, PixelSurface,
        SettingsCategory, ShellScreen, SystemSnapshot, UiAction,
    };
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;

    static GLOBAL_SPINE_LOCK: Mutex<()> = Mutex::new(());

    struct TestSurface {
        pixels: Vec<u32>,
    }

    impl TestSurface {
        fn new() -> Self {
            Self {
                pixels: vec![0u32; HANOIP_WIDTH * HANOIP_HEIGHT],
            }
        }

        fn get_pixel(&self, x: usize, y: usize) -> u32 {
            if x < HANOIP_WIDTH && y < HANOIP_HEIGHT {
                self.pixels[y * HANOIP_WIDTH + x]
            } else {
                0
            }
        }
    }

    impl PixelSurface for TestSurface {
        fn width(&self) -> usize {
            HANOIP_WIDTH
        }
        fn height(&self) -> usize {
            HANOIP_HEIGHT
        }
        fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
            let x_end = (x + w).min(HANOIP_WIDTH);
            let y_end = (y + h).min(HANOIP_HEIGHT);
            for yy in y..y_end {
                let row = yy * HANOIP_WIDTH;
                for xx in x..x_end {
                    self.pixels[row + xx] = color;
                }
            }
        }
        fn draw_char(&mut self, x: usize, y: usize, ch: u8, color: u32, scale: usize) {
            self.fill_rect(x, y, 4 * scale.max(1), 6 * scale.max(1), color);
        }
    }

    #[test]
    fn sp20_sp21_kernel_unit_and_bridge_suites_pass() {
        let _guard = GLOBAL_SPINE_LOCK.lock().unwrap();
        run_audit_tests();
        run_consent_tests();
        run_ui_bridge_invariant_checks();
    }

    #[test]
    fn debt03_remediated_ui_enforces_broker_policy_and_reconciles_ais_across_reset() {
        let _guard = GLOBAL_SPINE_LOCK.lock().unwrap();
        let mut ui = IndosShellState::with_security_hooks(KERNEL_UI_SECURITY_HOOKS);
        ui.clock_sec = 100;
        ui.sync_security_baseline();
        let baseline_seq = ui.last_audit_seq;
        // Idempotent repeat baseline sync must write zero records and NOT invent a seq.
        let len_before = ui.audit_log_len();
        ui.sync_security_baseline();
        assert_eq!(ui.audit_log_len(), len_before);
        assert_eq!(ui.last_audit_seq, baseline_seq);

        assert!(ui.is_scope_enforced(ConsentScope::TouchInput));
        assert!(ui.is_scope_enforced(ConsentScope::DisplayOverlay));
        assert!(ui.is_scope_enforced(ConsentScope::AisAdvisory));
        assert!(ui.is_scope_enforced(ConsentScope::DevDiagnostics));
        assert!(ui.is_ais_action_permitted(true));

        let reprobe_count = AtomicU32::new(0);
        let mut reprobe = || {
            reprobe_count.fetch_add(1, Ordering::SeqCst);
        };

        // 1. Revoke TouchInput -> broker + policy revoked AND touch pointer rejected while K58 stays usable (`HIGH-02`)
        ui.clock_sec = 105;
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::TouchInput), true, &mut reprobe);
        assert!(!ui.is_scope_enforced(ConsentScope::TouchInput));
        assert!(!CONSENT_BROKER.lock_irqsave().check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 105));
        let before_screen = ui.screen;
        handle_pointer_input(&mut ui, 500, 500, PointerInputKind::Down, true, false, &mut reprobe);
        handle_pointer_input(&mut ui, 500, 500, PointerInputKind::Up, true, false, &mut reprobe);
        assert_eq!(ui.screen, before_screen);
        assert!(ui.status_banner.contains("Touch blocked"));

        // Re-grant via physical K58 path
        ui.clock_sec = 106;
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::TouchInput), false, &mut reprobe);
        assert!(ui.is_scope_enforced(ConsentScope::TouchInput));

        // 2. Revoke DisplayOverlay -> reticle & magnifier fail closed AND reticle disappears from rendered pixels (`HIGH-02`)
        ui.clock_sec = 107;
        execute_ui_action(&mut ui, UiAction::ToggleReticle, true, &mut reprobe);
        let mut s_on = TestSurface::new();
        let snap = SystemSnapshot::empty();
        render_shell_frame(&mut s_on, &ui, &snap);
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::DisplayOverlay), true, &mut reprobe);
        assert!(!ui.is_scope_enforced(ConsentScope::DisplayOverlay));
        execute_ui_action(&mut ui, UiAction::CycleMagnifier, true, &mut reprobe);
        assert_eq!(ui.magnifier_viewport().zoom_percent, 100);
        let mut s_off = TestSurface::new();
        render_shell_frame(&mut s_off, &ui, &snap);
        assert_ne!(
            s_on.pixels, s_off.pixels,
            "Revoking DisplayOverlay must actually disable rendered reticle overlay"
        );

        // 3. Revoke DevDiagnostics -> HardwareDiagnostics navigation & HW reprobe callback blocked (`HIGH-02`)
        ui.clock_sec = 108;
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::DevDiagnostics), true, &mut reprobe);
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::HardwareDiagnostics), true, &mut reprobe);
        assert_ne!(ui.screen, ShellScreen::HardwareDiagnostics);
        execute_ui_action(&mut ui, UiAction::ReprobeTouchIc, true, &mut reprobe);
        assert_eq!(reprobe_count.load(Ordering::SeqCst), 0, "HW reprobe callback MUST NOT run when DevDiagnostics revoked");
        assert!(POLICY_ENGINE.lock_irqsave().evaluate(&Subject::Process(UI_SHELL_SUBJECT_PID), &Resource::Endpoint(RES_UI_DEV_DIAGNOSTICS), CapRights::READ).is_denied());

        // 4. AIS Kill Switch reconciles BOTH AIS gate AND AisAdvisory (`HIGH-03`)
        ui.clock_sec = 110;
        execute_ui_action(&mut ui, UiAction::ToggleAisKillSwitch, true, &mut reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        assert!(!ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(!ui.is_ais_action_permitted(false));
        assert!(!ui.is_ais_action_permitted(true));
        {
            let b = CONSENT_BROKER.lock_irqsave();
            assert!(!b.check_consent(UI_AIS_SUBJECT_PID, RES_AIS_EXECUTION_GATE, CapRights::READ, 110));
            assert!(!b.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_AIS_ADVISORY, CapRights::CALL, 110));
        }

        // 5. ResetSettingsDefaults MUST NOT silently reactivate a Killed AIS (`HIGH-03`)
        ui.clock_sec = 112;
        execute_ui_action(&mut ui, UiAction::ResetSettingsDefaults, true, &mut reprobe);
        assert!(ui.is_scope_enforced(ConsentScope::TouchInput));
        assert!(ui.is_scope_enforced(ConsentScope::DisplayOverlay));
        assert!(ui.is_scope_enforced(ConsentScope::DevDiagnostics));
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        assert!(!ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(!ui.is_ais_action_permitted(false));

        // 6. Explicit recovery Active -> Restricted -> Reset restores Active cleanly
        ui.clock_sec = 115;
        execute_ui_action(&mut ui, UiAction::CycleAisMode, true, &mut reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Active);
        assert!(ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(ui.is_ais_action_permitted(true));

        ui.clock_sec = 120;
        execute_ui_action(&mut ui, UiAction::CycleAisMode, true, &mut reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Restricted);
        assert!(ui.is_ais_action_permitted(false), "Restricted permits READ advisory");
        assert!(!ui.is_ais_action_permitted(true), "Restricted denies autonomous CALL");

        ui.clock_sec = 125;
        execute_ui_action(&mut ui, UiAction::ResetSettingsDefaults, true, &mut reprobe);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Active);
        assert!(ui.is_ais_action_permitted(true));
        let audit = AUDIT_LOG.lock_irqsave();
        assert!(audit.verify_integrity().is_ok());
        assert_eq!(audit.last_entry().unwrap().target_id, RES_UI_SETTINGS_RESET);
    }

    #[test]
    fn high01_high02_audit_exhaustion_reserve_and_atomic_rejection() {
        let mut broker = ConsentBroker::new();
        let mut policy = PolicyEngine::new();
        let mut audit = AuditLog::new();
        sync_ui_baseline_with(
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

        // Fill up to emergency reserve threshold (`MAX_AUDIT_ENTRIES - AUDIT_EMERGENCY_RESERVE`)
        while audit.remaining_capacity() > AUDIT_EMERGENCY_RESERVE {
            audit
                .record(AuditEventType::PolicyAllow, 9, 99, CapRights::READ, 50)
                .unwrap();
        }
        let len_at_reserve = audit.len();

        // Non-emergency grant / mode enable must FAIL CLOSED leaving reserve intact
        let non_em = sync_ui_ais_mode_with(&mut broker, &mut policy, &mut audit, AisSafetyMode::Restricted, false, 60);
        assert!(!non_em.applied && non_em.audit_seq.is_none());
        assert_eq!(audit.len(), len_at_reserve);
        assert!(check_ais_with(&broker, &policy, &audit, true, 60));

        // Emergency Kill Switch consumes 2 reserve slots and succeeds with real audit_seq!
        let em_kill = sync_ui_ais_mode_with(&mut broker, &mut policy, &mut audit, AisSafetyMode::Killed, true, 61);
        assert!(em_kill.applied && em_kill.audit_seq.is_some());
        assert!(!check_ais_with(&broker, &policy, &audit, false, 61));

        // Drain final reserve slots -> completely exhausted (`128/128`)
        while !audit.is_exhausted() {
            audit
                .record(AuditEventType::PolicyAllow, 9, 99, CapRights::READ, 70)
                .unwrap();
        }
        let before_touch = broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 71);
        let fail_revoke = sync_ui_consent_with(
            &mut broker,
            &mut policy,
            &mut audit,
            ConsentScope::TouchInput,
            !before_touch,
            AisSafetyMode::Killed,
            72,
        );
        assert!(!fail_revoke.applied && fail_revoke.audit_seq.is_none());
        assert_eq!(
            broker.check_consent(UI_SHELL_SUBJECT_PID, RES_UI_TOUCH_INPUT, CapRights::READ, 72),
            before_touch,
            "Failed audit write must NOT alter ConsentBroker"
        );
        assert!(audit.verify_integrity().is_ok());

        // Verify fresh ConsentBroker + saturated AuditLog rejects baseline sync cleanly without mutating slots.
        let mut fresh_broker = ConsentBroker::new();
        let mut fresh_policy = PolicyEngine::new();
        let base_fail = sync_ui_baseline_with(
            &mut fresh_broker,
            &mut fresh_policy,
            &mut audit,
            true,
            true,
            true,
            true,
            AisSafetyMode::Active,
            79,
        );
        assert!(!base_fail.applied && base_fail.audit_seq.is_none());
        assert_eq!(fresh_broker.len(), 0, "Failed baseline sync must allocate 0 broker slots");
        assert!(!check_ais_with(&fresh_broker, &fresh_policy, &audit, false, 80));

        // Adversarial break check: even if shell baseline sync returns `applied=false`
        // (`security_baseline_synced` stays false), enforcement gates MUST consult hooks & fail closed!
        fn deny_base(
            _: bool,
            _: bool,
            _: bool,
            _: bool,
            m: AisSafetyMode,
            _: u32,
        ) -> crate::ui::UiSecuritySyncResult {
            crate::ui::UiSecuritySyncResult::denied("Audit exhausted at boot", m)
        }
        fn deny_consent(
            _: ConsentScope,
            _: bool,
            m: AisSafetyMode,
            _: u32,
        ) -> crate::ui::UiSecuritySyncResult {
            crate::ui::UiSecuritySyncResult::denied("Audit exhausted", m)
        }
        fn deny_ais(m: AisSafetyMode, _: bool, _: u32) -> crate::ui::UiSecuritySyncResult {
            crate::ui::UiSecuritySyncResult::denied("Audit exhausted", m)
        }
        fn deny_reset(_: bool, _: u32) -> crate::ui::UiSecuritySyncResult {
            crate::ui::UiSecuritySyncResult::denied("Audit exhausted", AisSafetyMode::Active)
        }
        fn deny_scope(_: ConsentScope, _: u32) -> bool {
            false
        }
        fn deny_ais_perm(_: bool, _: u32) -> bool {
            false
        }
        fn zero_cnt() -> usize {
            128
        }
        let fail_hooks = crate::ui::UiSecurityHooks {
            sync_baseline: deny_base,
            sync_consent: deny_consent,
            sync_ais_mode: deny_ais,
            sync_settings_reset: deny_reset,
            check_scope_permitted: deny_scope,
            check_ais_permitted: deny_ais_perm,
            query_audit_count: zero_cnt,
        };
        let mut fresh_ui = IndosShellState::with_security_hooks(fail_hooks);
        fresh_ui.clock_sec = 81;
        fresh_ui.sync_security_baseline();
        assert!(!fresh_ui.security_baseline_synced, "Baseline sync must stay false when rejected");
        assert!(!fresh_ui.is_ais_action_permitted(false), "AIS must fail closed even before baseline sync");
        assert!(!fresh_ui.is_ais_action_permitted(true), "AIS CALL must fail closed even before baseline sync");
        assert!(!fresh_ui.is_scope_enforced(ConsentScope::DevDiagnostics), "Scopes must fail closed");
    }

    #[test]
    fn medium01_medium02_receipt_determinism_slot_conservation_and_clock_regression() {
        // 1. `MEDIUM-01`: Saturate MAX_RECEIPTS (16) -> next action must NEVER overwrite #16's kernel_audit_seq
        let mut ui = IndosShellState::with_security_hooks(KERNEL_UI_SECURITY_HOOKS);
        let _guard = GLOBAL_SPINE_LOCK.lock().unwrap();
        ui.clock_sec = 200;
        ui.sync_security_baseline();
        for i in 0..MAX_RECEIPTS {
            let _ = ui.notifications.post_with_audit(
                crate::ui::CAP_NOTIFY_POST,
                "ind.test.rcpt",
                "Test",
                crate::ui::NotifPriority::Normal,
                200 + i as u32,
                "Receipt",
                "Existing",
                Some("Original receipt"),
                Some(5000 + i as u64),
            );
        }
        assert_eq!(ui.notifications.active_receipt_count(), MAX_RECEIPTS);
        let mut dummy = || {};
        ui.clock_sec = 250;
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::DevDiagnostics), true, &mut dummy);
        let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
        let n = ui.notifications.collect_active_receipts(&mut recs);
        assert_eq!(n, MAX_RECEIPTS);
        for r in recs.iter() {
            let seq = r.kernel_audit_seq.expect("original receipt seq preserved");
            assert!(
                (5000..5000 + MAX_RECEIPTS as u64).contains(&seq),
                "Original receipt audit_seq overwritten with {seq}"
            );
        }

        // 2. `MEDIUM-02`: 50+ toggles reuse same 5 UI slots instead of consuming all 32 slots; unrelated app record survives!
        let mut broker = ConsentBroker::new();
        let mut policy = PolicyEngine::new();
        let mut audit = AuditLog::new();
        let app_cid = broker
            .request_consent_scoped_with_audit(&mut audit, 99, 0x9999, CapRights::READ, 10, 60, false, 0)
            .unwrap();
        broker
            .submit_decision_with_audit(&mut audit, app_cid, crate::consent::ConsentDecision::Granted, CapRights::READ, 11)
            .unwrap();
        sync_ui_baseline_with(&mut broker, &mut policy, &mut audit, true, true, true, true, AisSafetyMode::Active, 12);
        let mut granted = true;
        for step in 13u32..70u32 {
            granted = !granted;
            let res = sync_ui_consent_with(
                &mut broker,
                &mut policy,
                &mut audit,
                ConsentScope::DisplayOverlay,
                granted,
                AisSafetyMode::Active,
                step,
            );
            assert!(res.applied);
            assert!(res.audit_seq.is_some());
        }
        assert!(broker.len() <= 6, "UI toggles must reuse existing slots without table churn");
        assert!(
            broker.check_consent(99, 0x9999, CapRights::READ, 70),
            "Unrelated app grant at t=10..70 must survive 57 UI toggles"
        );
        // After t=71 (> exp=70), rolling clock backwards to t=15 MUST NOT revive expired app consent!
        let _ = broker.consume_consent(app_cid, 71);
        assert!(!broker.check_consent(99, 0x9999, CapRights::READ, 71));
        assert!(!broker.check_consent(99, 0x9999, CapRights::READ, 15));
        assert!(audit.verify_integrity().is_ok());
    }

    #[test]
    fn low02_privacy_header_and_badges_render_without_clipping_or_overlap() {
        let mut ui = IndosShellState::new();
        ui.screen = ShellScreen::Settings;
        ui.settings_category = SettingsCategory::Privacy;
        ui.last_audit_seq = Some(127);
        let snap = SystemSnapshot::empty();
        for &scale in [TextScale::Standard, TextScale::Large, TextScale::ExtraLarge].iter() {
            let mut d = || {};
            while ui.text_scale() != scale {
                execute_ui_action(&mut ui, UiAction::CycleTextScale, false, &mut d);
            }
            let mut surf = TestSurface::new();
            render_shell_frame(&mut surf, &ui, &snap);
            // Verify margin outside CONTENT_W remains uniform base0 (`0x0E0F14` or palette base0) inside header rows `y=304..400`
            let base0 = ui.settings.effective_palette().base0;
            for yy in 304..400 {
                assert_eq!(
                    surf.get_pixel(HANOIP_WIDTH - 10, yy),
                    base0,
                    "Privacy badge overflowed screen margin on right at scale {:?}",
                    scale
                );
            }
        }
    }
}

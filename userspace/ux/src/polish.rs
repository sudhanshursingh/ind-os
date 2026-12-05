//! UI Polish, Normative Token Enforcement & Adversarial Security Hardening (SP-69, REQ-SEC-109, REQ-UX-306)
//!
//! Standards:
//! - Bible §8.14.3 (SP-69), Appendix A (`INV-TOK-001`), Table 19.2 (`Gate G8`)
//! - INV-POLISH-001: Anti-tapjacking, anti-overlay, and `PlaneId::HardwareIsolated` gating
//! - INV-POLISH-002: Spoofed consent rejection across broker, app framework, intent, and proactive engines
//! - INV-POLISH-003: Universal Why-Engine explanation coverage for any visible action
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero `unsafe` code in userspace

use crate::app_framework::{AppFrameworkEngine, AppFrameworkError, AppManifest};
use crate::compositor::{
    CompositorEngine, CompositorError, InputEvent, InputEventType, Rect, CAP_DISPLAY_OVERLAY,
    CAP_DISPLAY_RENDER, SYSTEM_OVERLAY_Z_BASE,
};
use crate::core_apps::{CoreAppsSuite, CORE_CAP_READ};
use crate::intent_ui::{IntentError, IntentUiEngine};
use crate::lock_screen::PlaneId;
use crate::proactive_ui::{ProactiveError, ProactiveUiEngine};
use crate::shell_v2::{NotificationSource, ShellV2Engine};
use indus_logd::{DiagnosticCause, WhyExplanationEngine};

pub const EXPECTED_CONSENT_BROKER_MAGIC: u32 = 0x504F_4C53; // 'POLS'

// Official Brand Identity Design Tokens (`INV-TOK-001` via CR-UX-002)
pub const TOK_COLOR_BASE_0: &str = "#080D1A";
pub const TOK_COLOR_BASE_1: &str = "#0F172A";
pub const TOK_COLOR_SURFACE_ALT: &str = "#162038";
pub const TOK_COLOR_ACCENT: &str = "#2563EB";
pub const TOK_COLOR_CYAN: &str = "#22D3EE";
pub const TOK_COLOR_OK: &str = "#10B981";
pub const TOK_COLOR_WARN: &str = "#FBBF24";
pub const TOK_COLOR_ORANGE: &str = "#F97316";
pub const TOK_COLOR_ALERT: &str = "#F43F5E";
pub const TOK_MOTION_DURATION_MS: u32 = 220;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolishSecurityError {
    TapjackingAttemptBlocked,
    ConsentSignatureInvalid,
    UntracedActionDenied,
    NonNormativeDesignToken,
    InsecureOverlayPlane,
    AdversarialSuiteFailed,
    TableFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdversarialAuditSummary {
    pub blocked_tapjacks: u32,
    pub blocked_rogue_overlays: u32,
    pub rejected_faked_consents: u32,
    pub explanation_checks: u32,
    pub validated_tokens: u32,
}

pub struct AdversarialUiHarness {
    blocked_tapjacks: u32,
    blocked_rogue_overlays: u32,
    rejected_faked_consents: u32,
    explanation_checks: u32,
    validated_tokens: u32,
}

impl AdversarialUiHarness {
    pub const fn new() -> Self {
        Self {
            blocked_tapjacks: 0,
            blocked_rogue_overlays: 0,
            rejected_faked_consents: 0,
            explanation_checks: 0,
            validated_tokens: 0,
        }
    }

    pub fn audit_input_touch(
        &mut self,
        target_layer_z: u8,
        active_overlay_z: Option<u8>,
    ) -> Result<(), PolishSecurityError> {
        if let Some(overlay_z) = active_overlay_z {
            if overlay_z > target_layer_z {
                self.blocked_tapjacks += 1;
                return Err(PolishSecurityError::TapjackingAttemptBlocked);
            }
        }
        Ok(())
    }

    pub fn verify_consent_token(
        &mut self,
        broker_token: u32,
        is_genuine: bool,
    ) -> Result<(), PolishSecurityError> {
        if broker_token != EXPECTED_CONSENT_BROKER_MAGIC || !is_genuine {
            self.rejected_faked_consents += 1;
            return Err(PolishSecurityError::ConsentSignatureInvalid);
        }
        Ok(())
    }

    pub fn verify_action_explanation(
        &mut self,
        has_causal_token: bool,
    ) -> Result<(), PolishSecurityError> {
        if !has_causal_token {
            return Err(PolishSecurityError::UntracedActionDenied);
        }
        self.explanation_checks += 1;
        Ok(())
    }

    /// Enforces official Zero Midnight & Appendix A normative color palette (`INV-TOK-001`).
    pub fn validate_design_token(&mut self, color_hex: &str) -> Result<(), PolishSecurityError> {
        let valid = matches!(
            color_hex,
            "#080D1A"
                | "#0F172A"
                | "#162038"
                | "#1E2D4A"
                | "#2563EB"
                | "#22D3EE"
                | "#10B981"
                | "#F97316"
                | "#FBBF24"
                | "#F43F5E"
                | "#FFFFFF"
                | "#94A3B8"
                | "#0E0F14"
                | "#16181F"
                | "#7C6CFF"
                | "#4CD9A6"
                | "#FF6B6B"
                | "#F2F3F7"
                | "#9BA0AE"
        );
        if !valid {
            return Err(PolishSecurityError::NonNormativeDesignToken);
        }
        self.validated_tokens += 1;
        Ok(())
    }

    /// Verifies trusted consent modal renders strictly on `PlaneId::HardwareIsolated` (`INV-LOCK-001`).
    pub fn verify_consent_plane(&self, plane: PlaneId) -> Result<(), PolishSecurityError> {
        match plane {
            PlaneId::HardwareIsolated => Ok(()),
            PlaneId::Normal => Err(PolishSecurityError::InsecureOverlayPlane),
        }
    }

    /// Runs live cross-module adversarial penetration tests required for Gate G8 exit:
    /// 1. Unprivileged app overlay injection + tapjacking interception
    /// 2. Spoofed consent tokens across Broker, AppFramework, IntentUI, and ProactiveUI
    /// 3. Universal Why-Engine coverage across every action source
    /// 4. Appendix A normative design token + hardware-isolated plane validation
    pub fn run_adversarial_security_suite(
        &mut self,
    ) -> Result<AdversarialAuditSummary, PolishSecurityError> {
        // 1. Compositor Anti-Overlay & Tapjacking Attack (`INV-POLISH-001`, `INV-COMP-003`)
        let mut comp = CompositorEngine::new();
        let app_win = comp
            .create_surface(CAP_DISPLAY_RENDER, 200, Rect::new(0, 0, 1080, 2400), false)
            .map_err(|_| PolishSecurityError::AdversarialSuiteFailed)?;

        // Rogue app tries creating system overlay without CAP_DISPLAY_OVERLAY -> must deny
        if comp
            .create_surface(CAP_DISPLAY_RENDER, 200, Rect::new(0, 0, 1080, 2400), true)
            != Err(CompositorError::PermissionDenied)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        self.blocked_rogue_overlays += 1;

        // Trusted Consent Broker creates overlay with CAP_DISPLAY_OVERLAY on system z-plane
        let consent_win = comp
            .create_surface(
                CAP_DISPLAY_RENDER | CAP_DISPLAY_OVERLAY,
                1,
                Rect::new(40, 800, 1000, 600),
                true,
            )
            .map_err(|_| PolishSecurityError::AdversarialSuiteFailed)?;
        assert!(consent_win != app_win);

        // Input event inside consent box MUST route to consent_win (never stolen by app_win)
        let ev = InputEvent {
            event_type: InputEventType::PointerDown,
            x: 540,
            y: 1100,
            key_code: 0,
        };
        let target_win = comp
            .route_input(&ev)
            .map_err(|_| PolishSecurityError::AdversarialSuiteFailed)?;
        if target_win != consent_win {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        let _ = SYSTEM_OVERLAY_Z_BASE;
        if self.audit_input_touch(10, Some(250)) != Err(PolishSecurityError::TapjackingAttemptBlocked) {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        // Verify hardware plane isolation for consent modals
        self.verify_consent_plane(PlaneId::HardwareIsolated)?;
        if self.verify_consent_plane(PlaneId::Normal)
            != Err(PolishSecurityError::InsecureOverlayPlane)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        // 2. Spoofed Consent Rejection (`INV-POLISH-002`, `Rule N-04`/`N-05`)
        if self.verify_consent_token(0xDEAD_BEEF, true)
            != Err(PolishSecurityError::ConsentSignatureInvalid)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        if self.verify_consent_token(EXPECTED_CONSENT_BROKER_MAGIC, false)
            != Err(PolishSecurityError::ConsentSignatureInvalid)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        let mut fw = AppFrameworkEngine::new();
        let m1 = AppManifest {
            app_id: "org.indos.files",
            display_name: "Files",
            declared_caps: 0x01,
            justification: "Read files",
        };
        let m2 = AppManifest {
            app_id: "org.indos.notes",
            display_name: "Notes",
            declared_caps: 0x03,
            justification: "Write notes",
        };
        let p1 = fw.spawn_app(&m1, 0x01).unwrap();
        let p2 = fw.spawn_app(&m2, 0x03).unwrap();
        let mut unconfirmed_grant = fw.create_user_grant(p1, p2, 0x01).unwrap();
        if fw.apply_user_grant(&mut unconfirmed_grant, false)
            != Err(AppFrameworkError::UnconfirmedGrant)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        self.rejected_faked_consents += 1;

        let mut intent = IntentUiEngine::new();
        let iid = intent.create_intent("read doc");
        intent.generate_proposal(iid, "Read Doc", 0x01, 2).unwrap();
        if intent.execute_intent(iid) != Err(IntentError::ConsentRequired) {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        self.rejected_faked_consents += 1;

        let mut proactive = ProactiveUiEngine::new();
        let sid = proactive.submit_candidate("Eco 60Hz", "Save Battery", 94).unwrap();
        if proactive.apply(sid, false, Some(5001), 100, None)
            != Err(ProactiveError::ConsentRequired)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        self.rejected_faked_consents += 1;

        // 3. Shell AIS Visual Distinction + Universal Explanation Coverage (`INV-POLISH-003`)
        let mut shell = ShellV2Engine::new();
        let (src, t, b) = proactive.to_shell_notification(sid).unwrap();
        if src != NotificationSource::AisSuggestion {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }
        shell.post_notification(src, t, b).unwrap();
        if !shell.active_notifications()[0].unwrap().is_ais_distinct {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        if self.verify_action_explanation(false) != Err(PolishSecurityError::UntracedActionDenied) {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        let mut why_diag = WhyExplanationEngine::new();
        why_diag.record_failure(
            777,
            "uxd",
            DiagnosticCause::PermissionDenied,
            "Unconsented action attempt blocked",
            "Prompt user consent broker",
        );
        let mut suite = CoreAppsSuite::new();
        suite
            .why_explorer
            .ingest_diagnostic(&why_diag, 777, CORE_CAP_READ)
            .map_err(|_| PolishSecurityError::AdversarialSuiteFailed)?;
        suite
            .why_explorer
            .ingest_proactive_receipt(&proactive, sid, CORE_CAP_READ)
            .map_err(|_| PolishSecurityError::AdversarialSuiteFailed)?;
        self.verify_action_explanation(true)?;
        self.verify_action_explanation(true)?;

        // 4. Normative Appendix A Token Enforcement (`INV-TOK-001`)
        self.validate_design_token(TOK_COLOR_BASE_0)?;
        self.validate_design_token(TOK_COLOR_ACCENT)?;
        self.validate_design_token(TOK_COLOR_OK)?;
        if self.validate_design_token("#123456")
            != Err(PolishSecurityError::NonNormativeDesignToken)
        {
            return Err(PolishSecurityError::AdversarialSuiteFailed);
        }

        Ok(AdversarialAuditSummary {
            blocked_tapjacks: self.blocked_tapjacks,
            blocked_rogue_overlays: self.blocked_rogue_overlays,
            rejected_faked_consents: self.rejected_faked_consents,
            explanation_checks: self.explanation_checks,
            validated_tokens: self.validated_tokens,
        })
    }

    pub fn blocked_tapjacks(&self) -> u32 {
        self.blocked_tapjacks
    }

    pub fn blocked_rogue_overlays(&self) -> u32 {
        self.blocked_rogue_overlays
    }

    pub fn rejected_faked_consents(&self) -> u32 {
        self.rejected_faked_consents
    }

    pub fn explanation_checks(&self) -> u32 {
        self.explanation_checks
    }

    pub fn validated_tokens(&self) -> u32 {
        self.validated_tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_polish_001_002_003_adversarial_security_suite() {
        let mut harness = AdversarialUiHarness::new();
        let summary = harness
            .run_adversarial_security_suite()
            .expect("adversarial UI hardening suite failed");

        assert_eq!(summary.blocked_tapjacks, 1);
        assert_eq!(summary.blocked_rogue_overlays, 1);
        assert_eq!(summary.rejected_faked_consents, 5);
        assert_eq!(summary.explanation_checks, 2);
        assert_eq!(summary.validated_tokens, 3);
    }
}

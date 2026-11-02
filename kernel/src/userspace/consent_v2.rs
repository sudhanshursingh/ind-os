//! Kernel Consent Broker v2 Subsystem (SP-44)
//!
//! Constitutional References:
//! - Bible §6.3, §8.12: Consent UX + broker v2 (plain-language narratives, AIS proposals, decision audit trail)
//! - REQ-UX-301: Plain-language narratives for consent UX
//! - REQ-AI-102: Typed proposal presentation and interactive consent cards
//! - INV-CONSENT-001: Plain-language narrative generation
//! - INV-CONSENT-002: Immutable audit binding for decisions
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

use crate::println;
use crate::sync::Spinlock;
use crate::userspace::intent_broker::{KernelActionCategory, KernelTypedProposal};
use crate::userspace::logd::{KernelLogBus, KernelLogLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelConsentRiskTier {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelUserConsentDecision {
    Pending,
    GrantOnce,
    GrantAlways,
    DenyOnce,
    DenyAlways,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelConsentTokenState {
    Pending,
    GrantedOnce,
    GrantedAlways,
    DeniedOnce,
    DeniedAlways,
    Expired,
    Revoked,
    Consumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelConsentError {
    InvalidReference,
    InvalidState,
    Expired,
    Revoked,
    ExplicitlyDenied,
    PolicyDenied,
    AlreadyConsumed,
    UnauthorizedCaller,
    CapacityExceeded,
    PendingDecision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelConsentCard {
    pub card_id: u32,
    pub proposal_id: u32,
    pub caller_pid: u32,
    pub category: KernelActionCategory,
    pub action_code: u32,
    pub risk_tier: KernelConsentRiskTier,
    pub title: &'static str,
    pub narrative: &'static str,
    pub resource_summary: &'static str,
    pub decision: KernelUserConsentDecision,
    pub state: KernelConsentTokenState,
    pub created_tick: u64,
    pub expiry_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelConsentDryRunReport {
    pub would_permit: bool,
    pub requires_prompt: bool,
    pub risk_tier: KernelConsentRiskTier,
    pub conflict_with_standing_policy: bool,
}

pub const MAX_PENDING_CONSENT_CARDS: usize = 16;

pub struct KernelConsentBrokerV2 {
    cards: [Option<KernelConsentCard>; MAX_PENDING_CONSENT_CARDS],
    count: usize,
    next_card_id: u32,
}

impl KernelConsentBrokerV2 {
    pub const fn new() -> Self {
        Self {
            cards: [None; MAX_PENDING_CONSENT_CARDS],
            count: 0,
            next_card_id: 5001,
        }
    }

    pub fn generate_narrative(
        category: KernelActionCategory,
        action_code: u32,
    ) -> (&'static str, &'static str, KernelConsentRiskTier) {
        match category {
            KernelActionCategory::FileOperation => {
                if action_code == 0x0002 {
                    (
                        "Write File Request",
                        "An assistant would like to write data to storage. This will modify file contents.",
                        KernelConsentRiskTier::High,
                    )
                } else {
                    (
                        "Read File Request",
                        "An assistant would like to read a document from your files.",
                        KernelConsentRiskTier::Medium,
                    )
                }
            }
            KernelActionCategory::NetworkTransfer => (
                "Network Request",
                "An assistant requests outbound network communication to fetch information.",
                KernelConsentRiskTier::High,
            ),
            KernelActionCategory::SystemSetting => (
                "System Setting Modification",
                "An assistant is requesting permission to alter system preferences or security policies.",
                KernelConsentRiskTier::Critical,
            ),
            KernelActionCategory::DeviceControl => (
                "Device Control",
                "An assistant would like to interact with a hardware device.",
                KernelConsentRiskTier::Medium,
            ),
            KernelActionCategory::Notification => (
                "Post Notification",
                "An assistant requests displaying a user notification.",
                KernelConsentRiskTier::Low,
            ),
        }
    }

    /// Primary proposal-to-card binding compatible with baseline verification
    pub fn create_card_for_proposal(
        &mut self,
        proposal: &KernelTypedProposal,
        resource_summary: &'static str,
    ) -> Result<u32, ()> {
        self.request_consent(1, proposal, resource_summary, 0, 0)
            .map_err(|_| ())
    }

    /// Full-featured consent request with caller binding, policy check, and timeout
    pub fn request_consent(
        &mut self,
        caller_pid: u32,
        proposal: &KernelTypedProposal,
        resource_summary: &'static str,
        timeout_ticks: u64,
        current_tick: u64,
    ) -> Result<u32, KernelConsentError> {
        // 1. Conflict resolution with standing policies (INV-POL-002)
        // If an explicit standing Deny policy exists, reject proposal without prompting
        {
            let policy = crate::userspace::GLOBAL_POLICY_V2.lock();
            let sim = policy.simulate_dry_run(proposal.category, proposal.action_code);
            if !sim.would_allow && sim.firing_rule_id.is_some() {
                return Err(KernelConsentError::PolicyDenied);
            }
        }

        // 2. Capacity check
        if self.count >= MAX_PENDING_CONSENT_CARDS {
            return Err(KernelConsentError::CapacityExceeded);
        }

        // 3. Plain-language narrative synthesis (REQ-UX-301, INV-CONSENT-001)
        let (title, narrative, risk_tier) =
            Self::generate_narrative(proposal.category, proposal.action_code);
        let id = self.next_card_id;
        self.next_card_id += 1;

        let expiry = if timeout_ticks > 0 {
            current_tick.saturating_add(timeout_ticks)
        } else {
            0
        };

        let card = KernelConsentCard {
            card_id: id,
            proposal_id: proposal.proposal_id,
            caller_pid,
            category: proposal.category,
            action_code: proposal.action_code,
            risk_tier,
            title,
            narrative,
            resource_summary,
            decision: KernelUserConsentDecision::Pending,
            state: KernelConsentTokenState::Pending,
            created_tick: current_tick,
            expiry_tick: expiry,
        };

        self.cards[self.count] = Some(card);
        self.count += 1;
        Ok(id)
    }

    pub fn get_card(&self, card_id: u32) -> Option<&KernelConsentCard> {
        for i in 0..self.count {
            if let Some(ref c) = self.cards[i] {
                if c.card_id == card_id {
                    return Some(c);
                }
            }
        }
        None
    }

    /// Legacy record_decision interface for compatibility
    pub fn record_decision(
        &mut self,
        card_id: u32,
        decision: KernelUserConsentDecision,
        log_bus: &mut KernelLogBus,
    ) -> Result<KernelConsentCard, ()> {
        self.respond_consent(card_id, decision, 0, log_bus)
            .map_err(|_| ())
    }

    /// Interactive user response to a pending consent card
    pub fn respond_consent(
        &mut self,
        card_id: u32,
        decision: KernelUserConsentDecision,
        current_tick: u64,
        log_bus: &mut KernelLogBus,
    ) -> Result<KernelConsentCard, KernelConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    // Check timeout expiration
                    if c.expiry_tick > 0 && current_tick > c.expiry_tick {
                        c.state = KernelConsentTokenState::Expired;
                        log_bus.ingest(
                            1000,
                            KernelLogLevel::SecurityAudit,
                            7,
                            card_id,
                            "Consent request expired before decision",
                        );
                        return Err(KernelConsentError::Expired);
                    }

                    if c.state != KernelConsentTokenState::Pending {
                        return Err(KernelConsentError::InvalidState);
                    }

                    c.decision = decision;
                    c.state = match decision {
                        KernelUserConsentDecision::GrantOnce => KernelConsentTokenState::GrantedOnce,
                        KernelUserConsentDecision::GrantAlways => KernelConsentTokenState::GrantedAlways,
                        KernelUserConsentDecision::DenyOnce => KernelConsentTokenState::DeniedOnce,
                        KernelUserConsentDecision::DenyAlways => KernelConsentTokenState::DeniedAlways,
                        KernelUserConsentDecision::Pending => KernelConsentTokenState::Pending,
                    };

                    // Immutable audit trail logging (INV-CONSENT-002)
                    let msg = match decision {
                        KernelUserConsentDecision::GrantOnce => "User granted single execution",
                        KernelUserConsentDecision::GrantAlways => "User granted permanent execution",
                        KernelUserConsentDecision::DenyOnce => "User denied single execution",
                        KernelUserConsentDecision::DenyAlways => {
                            "User denied and blacklisted execution"
                        }
                        KernelUserConsentDecision::Pending => "Consent decision pending",
                    };
                    log_bus.ingest(1000, KernelLogLevel::SecurityAudit, 7, card_id, msg);
                    return Ok(*c);
                }
            }
        }
        Err(KernelConsentError::InvalidReference)
    }

    /// Dispatch action guarded by an explicit consent card
    pub fn execute_with_consent(
        &mut self,
        card_id: u32,
        caller_pid: u32,
        category: KernelActionCategory,
        action_code: u32,
        current_tick: u64,
        log_bus: &mut KernelLogBus,
    ) -> Result<(), KernelConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    // 1. Caller PID authorization check
                    if c.caller_pid != 0 && c.caller_pid != caller_pid {
                        return Err(KernelConsentError::UnauthorizedCaller);
                    }

                    // 2. Action and category binding check
                    if c.category != category || c.action_code != action_code {
                        return Err(KernelConsentError::InvalidReference);
                    }

                    // 3. Expiry check
                    if c.expiry_tick > 0 && current_tick > c.expiry_tick {
                        c.state = KernelConsentTokenState::Expired;
                        log_bus.ingest(
                            1000,
                            KernelLogLevel::SecurityAudit,
                            7,
                            card_id,
                            "Consent token expired at execution attempt",
                        );
                        return Err(KernelConsentError::Expired);
                    }

                    // 4. Standing policy override check (Deny strictly overrides active consent)
                    {
                        let policy = crate::userspace::GLOBAL_POLICY_V2.lock();
                        let sim = policy.simulate_dry_run(category, action_code);
                        if !sim.would_allow && sim.firing_rule_id.is_some() {
                            return Err(KernelConsentError::PolicyDenied);
                        }
                    }

                    // 5. State dispatch
                    match c.state {
                        KernelConsentTokenState::GrantedOnce => {
                            // Single-use token is immediately consumed
                            c.state = KernelConsentTokenState::Consumed;
                            log_bus.ingest(
                                1000,
                                KernelLogLevel::SecurityAudit,
                                7,
                                card_id,
                                "Action executed with single-use consent token; token consumed",
                            );
                            return Ok(());
                        }
                        KernelConsentTokenState::GrantedAlways => {
                            log_bus.ingest(
                                1000,
                                KernelLogLevel::SecurityAudit,
                                7,
                                card_id,
                                "Action executed with permanent consent authorization",
                            );
                            return Ok(());
                        }
                        KernelConsentTokenState::DeniedOnce | KernelConsentTokenState::DeniedAlways => {
                            return Err(KernelConsentError::ExplicitlyDenied);
                        }
                        KernelConsentTokenState::Revoked => {
                            return Err(KernelConsentError::Revoked);
                        }
                        KernelConsentTokenState::Consumed => {
                            return Err(KernelConsentError::AlreadyConsumed);
                        }
                        KernelConsentTokenState::Pending => {
                            return Err(KernelConsentError::PendingDecision);
                        }
                        KernelConsentTokenState::Expired => {
                            return Err(KernelConsentError::Expired);
                        }
                    }
                }
            }
        }
        Err(KernelConsentError::InvalidReference)
    }

    /// Dynamic user revocation of a consent token
    pub fn revoke_consent(
        &mut self,
        card_id: u32,
        _current_tick: u64,
        log_bus: &mut KernelLogBus,
    ) -> Result<(), KernelConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    c.state = KernelConsentTokenState::Revoked;
                    log_bus.ingest(
                        1000,
                        KernelLogLevel::SecurityAudit,
                        7,
                        card_id,
                        "Consent token revoked by user",
                    );
                    return Ok(());
                }
            }
        }
        Err(KernelConsentError::InvalidReference)
    }

    /// Side-effect-free dry-run simulation of consent requirements (INV-CONSENT-003)
    pub fn dry_run_query(
        &self,
        category: KernelActionCategory,
        action_code: u32,
        card_id_opt: Option<u32>,
        current_tick: u64,
    ) -> KernelConsentDryRunReport {
        let (_, _, risk_tier) = Self::generate_narrative(category, action_code);

        // Check standing policy
        let policy = crate::userspace::GLOBAL_POLICY_V2.lock();
        let sim = policy.simulate_dry_run(category, action_code);
        let conflict_with_standing = !sim.would_allow && sim.firing_rule_id.is_some();

        if conflict_with_standing {
            return KernelConsentDryRunReport {
                would_permit: false,
                requires_prompt: false,
                risk_tier,
                conflict_with_standing_policy: true,
            };
        }

        if let Some(card_id) = card_id_opt {
            if let Some(card) = self.get_card(card_id) {
                if card.category == category && card.action_code == action_code {
                    let is_expired = card.expiry_tick > 0 && current_tick > card.expiry_tick;
                    let would_permit = !is_expired
                        && (card.state == KernelConsentTokenState::GrantedOnce
                            || card.state == KernelConsentTokenState::GrantedAlways);
                    return KernelConsentDryRunReport {
                        would_permit,
                        requires_prompt: false,
                        risk_tier,
                        conflict_with_standing_policy: false,
                    };
                }
            }
        }

        // Without an active granted token, consent prompt is required
        KernelConsentDryRunReport {
            would_permit: false,
            requires_prompt: true,
            risk_tier,
            conflict_with_standing_policy: false,
        }
    }

    pub fn reset(&mut self) {
        self.cards = [None; MAX_PENDING_CONSENT_CARDS];
        self.count = 0;
        self.next_card_id = 5001;
    }
}

pub static GLOBAL_CONSENT_V2: Spinlock<KernelConsentBrokerV2> =
    Spinlock::new(KernelConsentBrokerV2::new());

/// Kernel Boot Stages 167–171 Verification & Acceptance Routine
pub fn run_consent_v2_verification() {
    println!("--------------------------------------------------");
    println!("[STAGE:167_CONSENT_V2_INIT] Consent broker v2 initialized with narrative synthesizer");
    let mut broker = GLOBAL_CONSENT_V2.lock();
    broker.reset();
    println!("[INFO ] consent: Consent Broker v2 online: structured cards & plain-language generator ready");

    // Stage 168: Plain-language narrative generation (REQ-UX-301, INV-CONSENT-001)
    println!("[STAGE:168_CONSENT_V2_PLAIN_NARRATIVE] Plain-language narrative generation verified");
    let (title, narrative, risk) =
        KernelConsentBrokerV2::generate_narrative(KernelActionCategory::FileOperation, 0x0002);
    assert_eq!(title, "Write File Request");
    assert!(narrative.contains("write data to storage"));
    assert_eq!(risk, KernelConsentRiskTier::High);
    println!("[INFO ] consent: Plain-language narrative verified: FileOperation write -> 'Write File Request' (REQ-UX-301, INV-CONSENT-001 PASSED)");

    // Stage 169: AIS proposal bound to interactive consent card (REQ-AI-102)
    println!("[STAGE:169_CONSENT_V2_PROPOSAL_BINDING] AIS proposal bound to interactive consent card verified");
    let proposal = KernelTypedProposal {
        proposal_id: 8801,
        category: KernelActionCategory::FileOperation,
        action_code: 0x0002,
        target_id: 42,
        confidence_score: 98,
        required_rights: 0x04,
        pre_logged: true,
    };

    let card_id = broker
        .create_card_for_proposal(&proposal, "Target: /data/user/notes.txt")
        .expect("Failed to create consent card");
    assert_eq!(card_id, 5001);
    let card = broker.get_card(card_id).expect("Consent card not found");
    assert_eq!(card.proposal_id, 8801);
    assert_eq!(card.decision, KernelUserConsentDecision::Pending);
    assert_eq!(card.state, KernelConsentTokenState::Pending);
    println!("[INFO ] consent: Consent card binding verified: card 5001 bound to proposal 8801 (REQ-AI-102 PASSED)");

    // Stage 170: Immutable audit trail recording before action dispatch (INV-CONSENT-002)
    println!("[STAGE:170_CONSENT_V2_AUDIT_TRAIL] User decision recorded into immutable log bus before actiondispatch");
    let mut log_bus = KernelLogBus::new();
    let updated = broker
        .record_decision(card_id, KernelUserConsentDecision::GrantOnce, &mut log_bus)
        .expect("Failed to record consent decision");
    assert_eq!(updated.decision, KernelUserConsentDecision::GrantOnce);
    assert_eq!(updated.state, KernelConsentTokenState::GrantedOnce);
    assert_eq!(log_bus.count(), 1);
    println!("[INFO ] consent: Decision audit trail verified: card 5001 recorded as GrantOnce into immutable audit bus (INV-CONSENT-002 PASSED)");

    // Comprehensive In-Kernel Unit Tests for all 9 SP-44 Requirements
    println!("[INFO ] consent: Executing comprehensive SP-44 test scenarios...");

    // 1. Consent required and single execution consumed
    {
        let exec_res = broker.execute_with_consent(
            card_id,
            1,
            KernelActionCategory::FileOperation,
            0x0002,
            10,
            &mut log_bus,
        );
        assert!(
            exec_res.is_ok(),
            "Execution must succeed with valid GrantedOnce consent"
        );

        // Attempt second execution with consumed token: MUST FAIL with AlreadyConsumed (expected denial)
        let second_res = broker.execute_with_consent(
            card_id,
            1,
            KernelActionCategory::FileOperation,
            0x0002,
            11,
            &mut log_bus,
        );
        assert_eq!(
            second_res,
            Err(KernelConsentError::AlreadyConsumed),
            "Single-use token cannot be reused"
        );
        println!("  [TEST 1/9] Single-use consent granted and consumed: PASSED");
    }

    // 2. Consent explicitly denied
    {
        let prop = KernelTypedProposal {
            proposal_id: 8802,
            category: KernelActionCategory::NetworkTransfer,
            action_code: 1,
            target_id: 99,
            confidence_score: 80,
            required_rights: 0x02,
            pre_logged: true,
        };
        let c_id = broker
            .request_consent(1, &prop, "Target: api.example.com", 0, 20)
            .expect("Request failed");
        broker
            .respond_consent(
                c_id,
                KernelUserConsentDecision::DenyOnce,
                21,
                &mut log_bus,
            )
            .expect("Response failed");
        let res = broker.execute_with_consent(
            c_id,
            1,
            KernelActionCategory::NetworkTransfer,
            1,
            22,
            &mut log_bus,
        );
        assert_eq!(
            res,
            Err(KernelConsentError::ExplicitlyDenied),
            "Explicitly denied consent must reject execution"
        );
        println!("  [TEST 2/9] Explicit denial blocks execution: PASSED");
    }

    // 3. Expired consent
    {
        let prop = KernelTypedProposal {
            proposal_id: 8803,
            category: KernelActionCategory::DeviceControl,
            action_code: 102,
            target_id: 1,
            confidence_score: 90,
            required_rights: 0x01,
            pre_logged: true,
        };
        // Timeout in 10 ticks (valid until tick 40)
        let c_id = broker
            .request_consent(1, &prop, "Target: GPS Sensor", 10, 30)
            .expect("Request failed");
        // Attempt response after tick 45 (expired!)
        let exp_res = broker.respond_consent(
            c_id,
            KernelUserConsentDecision::GrantOnce,
            45,
            &mut log_bus,
        );
        assert_eq!(
            exp_res,
            Err(KernelConsentError::Expired),
            "Response past timeout must fail with Expired"
        );
        println!("  [TEST 3/9] Timed-out consent expires cleanly: PASSED");
    }

    // 4. Revoked consent
    {
        let prop = KernelTypedProposal {
            proposal_id: 8804,
            category: KernelActionCategory::Notification,
            action_code: 1,
            target_id: 10,
            confidence_score: 95,
            required_rights: 0x01,
            pre_logged: true,
        };
        let c_id = broker
            .request_consent(1, &prop, "Target: Alert", 0, 50)
            .expect("Request failed");
        broker
            .respond_consent(
                c_id,
                KernelUserConsentDecision::GrantAlways,
                51,
                &mut log_bus,
            )
            .expect("Response failed");
        // Explicitly revoke by user
        broker
            .revoke_consent(c_id, 52, &mut log_bus)
            .expect("Revocation failed");
        let res = broker.execute_with_consent(
            c_id,
            1,
            KernelActionCategory::Notification,
            1,
            53,
            &mut log_bus,
        );
        assert_eq!(
            res,
            Err(KernelConsentError::Revoked),
            "Revoked consent must reject execution"
        );
        println!("  [TEST 4/9] User revocation invalidates active consent: PASSED");
    }

    // 5. Invalid or stale consent reference
    {
        let res = broker.execute_with_consent(
            9999,
            1,
            KernelActionCategory::FileOperation,
            1,
            60,
            &mut log_bus,
        );
        assert_eq!(
            res,
            Err(KernelConsentError::InvalidReference),
            "Invalid card_id must fail"
        );
        println!("  [TEST 5/9] Invalid consent reference rejected: PASSED");
    }

    // 6. Conflicting standing policy (Deny strictly overrides consent creation)
    {
        // Register standing Deny policy in GLOBAL_POLICY_V2 for SystemSetting (action 303)
        let _deny_id = {
            let mut pol = crate::userspace::GLOBAL_POLICY_V2.lock();
            pol.register_policy(
                "lockdown_deny_setting",
                KernelActionCategory::SystemSetting,
                303,
                true,
                20,
            )
            .expect("Failed to register standing deny")
        };

        let prop = KernelTypedProposal {
            proposal_id: 8805,
            category: KernelActionCategory::SystemSetting,
            action_code: 303,
            target_id: 1,
            confidence_score: 99,
            required_rights: 0x08,
            pre_logged: true,
        };
        // Requesting consent for locked-down action must fail with PolicyDenied
        let req_res = broker.request_consent(1, &prop, "Target: Security Key", 0, 70);
        assert_eq!(
            req_res,
            Err(KernelConsentError::PolicyDenied),
            "Standing Deny policy must override consent request"
        );
        println!("  [TEST 6/9] Conflicting standing policy overrides consent: PASSED");
    }

    // 7. Unauthorized caller PID
    {
        let prop = KernelTypedProposal {
            proposal_id: 8806,
            category: KernelActionCategory::FileOperation,
            action_code: 0x0001,
            target_id: 5,
            confidence_score: 90,
            required_rights: 0x01,
            pre_logged: true,
        };
        // Card created for PID 2
        let c_id = broker
            .request_consent(2, &prop, "Target: /etc/passwd", 0, 80)
            .expect("Request failed");
        broker
            .respond_consent(
                c_id,
                KernelUserConsentDecision::GrantOnce,
                81,
                &mut log_bus,
            )
            .expect("Response failed");
        // PID 3 attempts to use PID 2's consent card
        let res = broker.execute_with_consent(
            c_id,
            3,
            KernelActionCategory::FileOperation,
            0x0001,
            82,
            &mut log_bus,
        );
        assert_eq!(
            res,
            Err(KernelConsentError::UnauthorizedCaller),
            "Cross-process consent theft must be rejected"
        );
        println!("  [TEST 7/9] Unauthorized caller access rejected: PASSED");
    }

    // 8. Repeated requests and lifecycle cleanup
    {
        for cycle in 1..=5 {
            let prop = KernelTypedProposal {
                proposal_id: 9000 + cycle,
                category: KernelActionCategory::Notification,
                action_code: 1,
                target_id: cycle,
                confidence_score: 95,
                required_rights: 0x01,
                pre_logged: true,
            };
            let c_id = broker
                .request_consent(1, &prop, "Target: Cycle Test", 0, 90 + cycle as u64)
                .expect("Cycle request failed");
            broker
                .respond_consent(
                    c_id,
                    KernelUserConsentDecision::GrantOnce,
                    90 + cycle as u64,
                    &mut log_bus,
                )
                .expect("Cycle response failed");
            let res = broker.execute_with_consent(
                c_id,
                1,
                KernelActionCategory::Notification,
                1,
                90 + cycle as u64,
                &mut log_bus,
            );
            assert!(res.is_ok(), "Cycle execution failed");
        }
        println!("  [TEST 8/9] 5 repeated consent lifecycle cycles: PASSED");
    }

    // 9. Side-effect-free dry-run simulation (INV-CONSENT-003)
    {
        let logs_before = log_bus.count();
        let sim = broker.dry_run_query(KernelActionCategory::NetworkTransfer, 1, None, 100);
        assert!(
            !sim.would_permit,
            "Dry run without token should not permit"
        );
        assert!(sim.requires_prompt, "Dry run should require prompt");
        assert_eq!(
            log_bus.count(),
            logs_before,
            "Dry run must write zero log entries"
        );
        println!("  [TEST 9/9] Side-effect-free dry-run simulation: PASSED");
    }

    // Stage 171: Milestone Reached
    println!("[STAGE:171_SP44_CONSENT_READY] Sprint SP-44 Consent UX & Broker v2 Milestone REACHED");
    println!("--------------------------------------------------");
    println!(" [SP-44] Sprint SP-44 Consent UX & Broker v2 Milestone REACHED.");
    println!(" [SP-44] - Plain-Language Narrative Generation (REQ-UX-301, INV-CONSENT-001),");
    println!(" [SP-44] - AIS Proposal to Interactive Consent Card Binding,");
    println!(" [SP-44] - Immutable User Decision Audit Trail Recording (INV-CONSENT-002),");
    println!(" [SP-44] - Strict Non-Ambient Authority with Zero Ambient Escalation.");
    println!("==================================================");
}

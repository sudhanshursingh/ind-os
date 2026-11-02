//! Ind OS Consent Broker v2 Subsystem (`indus-ais::consent`)
//!
//! Standards:
//! - REQ-UX-301: Plain-language narratives for consent UX
//! - REQ-AI-102: Typed proposal presentation and interactive consent cards
//! - INV-CONSENT-001: Plain-language narrative generation
//! - INV-CONSENT-002: Immutable audit binding for decisions
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

use crate::intent::TypedProposal;
use crate::schema::ActionCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentRiskTier {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserConsentDecision {
    Pending,
    GrantOnce,
    GrantAlways,
    DenyOnce,
    DenyAlways,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentState {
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
pub enum ConsentError {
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
pub struct ConsentCard {
    pub card_id: u32,
    pub proposal_id: u32,
    pub caller_pid: u32,
    pub category: ActionCategory,
    pub action_code: u32,
    pub risk_tier: ConsentRiskTier,
    pub title: &'static str,
    pub narrative: &'static str,
    pub resource_summary: &'static str,
    pub decision: UserConsentDecision,
    pub state: ConsentState,
    pub created_tick: u64,
    pub expiry_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsentDryRunReport {
    pub would_permit: bool,
    pub requires_prompt: bool,
    pub risk_tier: ConsentRiskTier,
    pub conflict_with_standing_policy: bool,
}

pub const MAX_PENDING_CONSENT_CARDS: usize = 16;

pub struct ConsentBrokerV2 {
    cards: [Option<ConsentCard>; MAX_PENDING_CONSENT_CARDS],
    count: usize,
    next_card_id: u32,
}

impl ConsentBrokerV2 {
    pub const fn new() -> Self {
        Self {
            cards: [None; MAX_PENDING_CONSENT_CARDS],
            count: 0,
            next_card_id: 5001,
        }
    }

    pub fn generate_narrative(
        category: ActionCategory,
        action_code: u32,
    ) -> (&'static str, &'static str, ConsentRiskTier) {
        match category {
            ActionCategory::FileOperation => {
                if action_code == 0x0002 {
                    (
                        "Write File Request",
                        "An assistant would like to write data to storage. This will modify file contents.",
                        ConsentRiskTier::High,
                    )
                } else {
                    (
                        "Read File Request",
                        "An assistant would like to read a document from your files.",
                        ConsentRiskTier::Medium,
                    )
                }
            }
            ActionCategory::NetworkTransfer => (
                "Network Request",
                "An assistant requests outbound network communication to fetch information.",
                ConsentRiskTier::High,
            ),
            ActionCategory::SystemSetting => (
                "System Setting Modification",
                "An assistant is requesting permission to alter system preferences or security policies.",
                ConsentRiskTier::Critical,
            ),
            ActionCategory::DeviceControl => (
                "Device Control",
                "An assistant would like to interact with a hardware device.",
                ConsentRiskTier::Medium,
            ),
            ActionCategory::Notification => (
                "Post Notification",
                "An assistant requests displaying a user notification.",
                ConsentRiskTier::Low,
            ),
        }
    }

    pub fn create_card_for_proposal(
        &mut self,
        proposal: &TypedProposal,
        resource_summary: &'static str,
    ) -> Result<u32, ()> {
        self.request_consent(1, proposal, resource_summary, 0, 0)
            .map_err(|_| ())
    }

    pub fn request_consent(
        &mut self,
        caller_pid: u32,
        proposal: &TypedProposal,
        resource_summary: &'static str,
        timeout_ticks: u64,
        current_tick: u64,
    ) -> Result<u32, ConsentError> {
        if self.count >= MAX_PENDING_CONSENT_CARDS {
            return Err(ConsentError::CapacityExceeded);
        }

        let (title, narrative, risk_tier) =
            Self::generate_narrative(proposal.category, proposal.action_code);
        let id = self.next_card_id;
        self.next_card_id += 1;

        let expiry = if timeout_ticks > 0 {
            current_tick.saturating_add(timeout_ticks)
        } else {
            0
        };

        let card = ConsentCard {
            card_id: id,
            proposal_id: proposal.proposal_id,
            caller_pid,
            category: proposal.category,
            action_code: proposal.action_code,
            risk_tier,
            title,
            narrative,
            resource_summary,
            decision: UserConsentDecision::Pending,
            state: ConsentState::Pending,
            created_tick: current_tick,
            expiry_tick: expiry,
        };

        self.cards[self.count] = Some(card);
        self.count += 1;
        Ok(id)
    }

    pub fn get_card(&self, card_id: u32) -> Option<&ConsentCard> {
        for i in 0..self.count {
            if let Some(ref c) = self.cards[i] {
                if c.card_id == card_id {
                    return Some(c);
                }
            }
        }
        None
    }

    pub fn record_decision(
        &mut self,
        card_id: u32,
        decision: UserConsentDecision,
    ) -> Result<ConsentCard, ()> {
        self.respond_consent(card_id, decision, 0).map_err(|_| ())
    }

    pub fn respond_consent(
        &mut self,
        card_id: u32,
        decision: UserConsentDecision,
        current_tick: u64,
    ) -> Result<ConsentCard, ConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    if c.expiry_tick > 0 && current_tick > c.expiry_tick {
                        c.state = ConsentState::Expired;
                        return Err(ConsentError::Expired);
                    }

                    if c.state != ConsentState::Pending {
                        return Err(ConsentError::InvalidState);
                    }

                    c.decision = decision;
                    c.state = match decision {
                        UserConsentDecision::GrantOnce => ConsentState::GrantedOnce,
                        UserConsentDecision::GrantAlways => ConsentState::GrantedAlways,
                        UserConsentDecision::DenyOnce => ConsentState::DeniedOnce,
                        UserConsentDecision::DenyAlways => ConsentState::DeniedAlways,
                        UserConsentDecision::Pending => ConsentState::Pending,
                    };
                    return Ok(*c);
                }
            }
        }
        Err(ConsentError::InvalidReference)
    }

    pub fn execute_with_consent(
        &mut self,
        card_id: u32,
        caller_pid: u32,
        category: ActionCategory,
        action_code: u32,
        current_tick: u64,
    ) -> Result<(), ConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    if c.caller_pid != 0 && c.caller_pid != caller_pid {
                        return Err(ConsentError::UnauthorizedCaller);
                    }

                    if c.category != category || c.action_code != action_code {
                        return Err(ConsentError::InvalidReference);
                    }

                    if c.expiry_tick > 0 && current_tick > c.expiry_tick {
                        c.state = ConsentState::Expired;
                        return Err(ConsentError::Expired);
                    }

                    match c.state {
                        ConsentState::GrantedOnce => {
                            c.state = ConsentState::Consumed;
                            return Ok(());
                        }
                        ConsentState::GrantedAlways => {
                            return Ok(());
                        }
                        ConsentState::DeniedOnce | ConsentState::DeniedAlways => {
                            return Err(ConsentError::ExplicitlyDenied);
                        }
                        ConsentState::Revoked => {
                            return Err(ConsentError::Revoked);
                        }
                        ConsentState::Consumed => {
                            return Err(ConsentError::AlreadyConsumed);
                        }
                        ConsentState::Pending => {
                            return Err(ConsentError::PendingDecision);
                        }
                        ConsentState::Expired => {
                            return Err(ConsentError::Expired);
                        }
                    }
                }
            }
        }
        Err(ConsentError::InvalidReference)
    }

    pub fn revoke_consent(
        &mut self,
        card_id: u32,
        _current_tick: u64,
    ) -> Result<(), ConsentError> {
        for i in 0..self.count {
            if let Some(ref mut c) = self.cards[i] {
                if c.card_id == card_id {
                    c.state = ConsentState::Revoked;
                    return Ok(());
                }
            }
        }
        Err(ConsentError::InvalidReference)
    }

    pub fn reset(&mut self) {
        self.cards = [None; MAX_PENDING_CONSENT_CARDS];
        self.count = 0;
        self.next_card_id = 5001;
    }
}

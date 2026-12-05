//! Proactive Engine UI, 4-Mode Aggressiveness Dial & Why-Receipts (SP-65, REQ-AI-106)
//!
//! Standards:
//! - Bible §6.3 (REQ-AI-001..005), §8.14.1 (Tile 5 Bento Card), §8.14.3 (SP-65), Appendix A & C
//! - INV-PROACTIVE-001: 4-mode aggressiveness dial filtering by confidence score threshold
//! - INV-PROACTIVE-002: Deterministic suggestion ranking queue (descending confidence score)
//! - INV-PROACTIVE-003: Auditable Apply (consent-gated), Dismiss, Snooze, and Why-Receipt actions
//! - INV-SHELL2-001: Mandatory non-coercive `SUGGESTION` watermark and non-alert design tokens
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in userspace
//! - Rule N-05: User can always say no; AIS never auto-executes without explicit consent

use crate::notification_discipline::AisSystemState;
use crate::shell_v2::NotificationSource;
use indus_logd::{LogBus, LogLevel};

pub const MAX_SUGGESTIONS: usize = 8;
pub const MAX_WHY_RECEIPTS: usize = 16;

/// Normative `SUGGESTION` watermark required by Bible §8.14.1 & `INV-SHELL2-001`.
pub const MANDATORY_SUGGESTION_WATERMARK: &str = "SUGGESTION";
/// Appendix A accent token for non-coercive AIS cards (never `TOK-COLOR-ALERT`).
pub const TOK_SUGGESTION_ACCENT_TOKEN: &str = "TOK-COLOR-ACCENT-SOFT";
/// Appendix A primary accent hex (`TOK-COLOR-CYAN` / non-coercive origin highlight).
pub const TOK_SUGGESTION_ACCENT_HEX: &str = "#22D3EE";
/// Appendix C semantic prefix required when announcing AIS Proposal nodes.
pub const SEMANTIC_PROPOSAL_PREFIX: &str = "Suggestion:";
/// Default snooze interval (15 minutes in milliseconds).
pub const DEFAULT_SNOOZE_DURATION_MS: u64 = 15 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProactiveError {
    QueueFull,
    ReceiptLogFull,
    NotFound,
    ThresholdNotMet,
    InvalidConfidenceScore,
    AisSuspended,
    ConsentRequired,
    InvalidStateTransition,
    MissingProvenance,
    WatermarkSpoofRejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggressivenessDial {
    Off,          // Suppress all suggestions (> 100 threshold)
    Conservative, // Minimum 90% confidence
    Balanced,     // Minimum 70% confidence
    Proactive,    // Minimum 50% confidence
}

impl AggressivenessDial {
    /// Minimum confidence percentage `[0..=100]` required under this dial mode (`INV-PROACTIVE-001`).
    pub const fn min_confidence_score(self) -> u8 {
        match self {
            Self::Off => 101,
            Self::Conservative => 90,
            Self::Balanced => 70,
            Self::Proactive => 50,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Conservative => "Conservative",
            Self::Balanced => "Balanced",
            Self::Proactive => "Proactive",
        }
    }

    /// Cycles cleanly across the 4 discrete dial modes for quick toggle controls.
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Off => Self::Conservative,
            Self::Conservative => Self::Balanced,
            Self::Balanced => Self::Proactive,
            Self::Proactive => Self::Off,
        }
    }
}

/// Lifecycle state for each proactive suggestion card (`INV-PROACTIVE-003`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionState {
    PendingReview,
    Snoozed { until_ms: u64 },
    Dismissed,
    Applied {
        consent_card_id: u32,
        applied_at_ms: u64,
    },
}

/// Non-coercive visual and semantic metadata enforced under `INV-SHELL2-001` & Appendix A/C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisualStyleMetadata {
    pub watermark: &'static str,
    pub color_token: &'static str,
    pub accent_hex: &'static str,
    pub is_system_alert_styled: bool,
    pub a11y_prefix: &'static str,
}

impl VisualStyleMetadata {
    pub const fn standard_suggestion() -> Self {
        Self {
            watermark: MANDATORY_SUGGESTION_WATERMARK,
            color_token: TOK_SUGGESTION_ACCENT_TOKEN,
            accent_hex: TOK_SUGGESTION_ACCENT_HEX,
            is_system_alert_styled: false,
            a11y_prefix: SEMANTIC_PROPOSAL_PREFIX,
        }
    }

    /// Verifies metadata cannot spoof a system security alert or strip the `SUGGESTION` watermark.
    pub fn is_compliant(&self) -> bool {
        self.watermark == MANDATORY_SUGGESTION_WATERMARK
            && !self.is_system_alert_styled
            && self.color_token == TOK_SUGGESTION_ACCENT_TOKEN
            && self.a11y_prefix == SEMANTIC_PROPOSAL_PREFIX
    }
}

/// Action provenance tuple required on every AIS candidate (`REQ-AI-005`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionProvenance {
    pub model_version_hash: u32,
    pub input_provenance: &'static str,
    pub rule_fired: &'static str,
    pub rationale: &'static str,
    pub required_cap: u64,
}

impl SuggestionProvenance {
    pub const fn baseline_default() -> Self {
        Self {
            model_version_hash: 0x0100_0001,
            input_provenance: "On-device telemetry context",
            rule_fired: "proactive.default.suggestion",
            rationale: "Matched user usage context against local standing threshold",
            required_cap: 0,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.model_version_hash != 0
            && !self.input_provenance.is_empty()
            && !self.rule_fired.is_empty()
            && !self.rationale.is_empty()
    }
}

/// Maps numeric confidence `0..=100` to plain-language phrasing (Bible §8.14.1).
pub const fn confidence_band_phrase(score: u8) -> &'static str {
    if score >= 95 {
        "Very sure"
    } else if score >= 80 {
        "Fairly sure"
    } else if score >= 65 {
        "Moderately sure"
    } else {
        "Low confidence"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProactiveSuggestion {
    pub id: u32,
    pub title: &'static str,
    pub body: &'static str,
    pub action_label: &'static str,
    pub confidence_score: u8,
    pub watermark: &'static str,
    pub style: VisualStyleMetadata,
    pub provenance: SuggestionProvenance,
    pub state: SuggestionState,
    pub is_dismissed: bool,
    pub is_snoozed: bool,
    pub receipt_id: u32,
    pub created_at_ms: u64,
}

impl ProactiveSuggestion {
    pub const fn confidence_phrase(&self) -> &'static str {
        confidence_band_phrase(self.confidence_score)
    }

    /// True when AIS is active, suggestion is pending review, and confidence meets active dial threshold.
    pub fn is_visible(&self, dial: AggressivenessDial, ais_state: AisSystemState) -> bool {
        ais_state == AisSystemState::Active
            && matches!(self.state, SuggestionState::PendingReview)
            && self.confidence_score >= dial.min_confidence_score()
    }
}

/// Persistent, plain-language explanation record (`REQ-AI-104`, `REQ-AI-005`, Bible §8.14.1 `[Why? Receipt]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhyReceipt {
    pub receipt_id: u32,
    pub suggestion_id: u32,
    pub title: &'static str,
    pub confidence_score: u8,
    pub model_version_hash: u32,
    pub input_provenance: &'static str,
    pub rule_fired: &'static str,
    pub rationale: &'static str,
    pub required_cap: u64,
    pub consent_card_id: Option<u32>,
    pub outcome: SuggestionState,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub causality_chain: &'static str,
}

pub struct ProactiveUiEngine {
    dial: AggressivenessDial,
    ais_state: AisSystemState,
    suggestions: [Option<ProactiveSuggestion>; MAX_SUGGESTIONS],
    suggestion_count: usize,
    receipts: [Option<WhyReceipt>; MAX_WHY_RECEIPTS],
    receipt_cursor: usize,
    receipt_count: usize,
    next_id: u32,
    next_receipt_id: u32,
}

impl ProactiveUiEngine {
    pub const fn new() -> Self {
        Self {
            dial: AggressivenessDial::Balanced,
            ais_state: AisSystemState::Active,
            suggestions: [None; MAX_SUGGESTIONS],
            suggestion_count: 0,
            receipts: [None; MAX_WHY_RECEIPTS],
            receipt_cursor: 0,
            receipt_count: 0,
            next_id: 1,
            next_receipt_id: 7001,
        }
    }

    pub fn set_dial(&mut self, dial: AggressivenessDial) {
        self.dial = dial;
    }

    pub fn dial(&self) -> AggressivenessDial {
        self.dial
    }

    pub fn set_ais_state(&mut self, state: AisSystemState) {
        self.ais_state = state;
    }

    pub fn ais_state(&self) -> AisSystemState {
        self.ais_state
    }

    /// Submits a candidate suggestion with full provenance, mandatory `SUGGESTION` watermark,
    /// pre-routing log emission (`REQ-AI-003`), and persistent `WhyReceipt` creation (`REQ-AI-005`).
    pub fn submit_candidate_full(
        &mut self,
        title: &'static str,
        body: &'static str,
        action_label: &'static str,
        confidence_score: u8,
        provenance: SuggestionProvenance,
        now_ms: u64,
        log_bus: Option<&mut LogBus>,
    ) -> Result<u32, ProactiveError> {
        if self.ais_state != AisSystemState::Active {
            return Err(ProactiveError::AisSuspended);
        }
        if confidence_score > 100 {
            return Err(ProactiveError::InvalidConfidenceScore);
        }
        if confidence_score < self.dial.min_confidence_score() {
            return Err(ProactiveError::ThresholdNotMet);
        }
        if title.is_empty() || action_label.is_empty() || !provenance.is_complete() {
            return Err(ProactiveError::MissingProvenance);
        }

        let style = VisualStyleMetadata::standard_suggestion();
        if !style.is_compliant() {
            return Err(ProactiveError::WatermarkSpoofRejected);
        }

        let slot_idx = self.allocate_suggestion_slot()?;
        let id = self.next_id;
        self.next_id += 1;

        let receipt_id = self.next_receipt_id;
        self.next_receipt_id += 1;

        // Pre-routing audit log before card presentation (REQ-AI-003)
        if let Some(bus) = log_bus {
            bus.ingest(now_ms, LogLevel::Info, 5, id, provenance.rule_fired);
        }

        let receipt = WhyReceipt {
            receipt_id,
            suggestion_id: id,
            title,
            confidence_score,
            model_version_hash: provenance.model_version_hash,
            input_provenance: provenance.input_provenance,
            rule_fired: provenance.rule_fired,
            rationale: provenance.rationale,
            required_cap: provenance.required_cap,
            consent_card_id: None,
            outcome: SuggestionState::PendingReview,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            causality_chain: "Telemetry -> AisSuggestion(SUGGESTION) -> UserFeedback -> AuditBus",
        };
        self.record_receipt(receipt);

        let suggestion = ProactiveSuggestion {
            id,
            title,
            body,
            action_label,
            confidence_score,
            watermark: MANDATORY_SUGGESTION_WATERMARK,
            style,
            provenance,
            state: SuggestionState::PendingReview,
            is_dismissed: false,
            is_snoozed: false,
            receipt_id,
            created_at_ms: now_ms,
        };

        if self.suggestions[slot_idx].is_none() {
            self.suggestion_count += 1;
        }
        self.suggestions[slot_idx] = Some(suggestion);

        Ok(id)
    }

    /// Ergonomic candidate submission with default provenance and timestamp 0.
    pub fn submit_candidate(
        &mut self,
        title: &'static str,
        body: &'static str,
        confidence_score: u8,
    ) -> Result<u32, ProactiveError> {
        self.submit_candidate_full(
            title,
            body,
            "Apply",
            confidence_score,
            SuggestionProvenance::baseline_default(),
            0,
            None,
        )
    }

    /// Collects all currently visible suggestions sorted in deterministic descending order of
    /// confidence score, breaking ties by ascending ID (`INV-PROACTIVE-002`).
    pub fn ranked_feed(&self, out: &mut [Option<ProactiveSuggestion>; MAX_SUGGESTIONS]) -> usize {
        for slot in out.iter_mut() {
            *slot = None;
        }
        if self.ais_state != AisSystemState::Active {
            return 0;
        }

        let mut count = 0;
        for slot in self.suggestions.iter() {
            if let Some(s) = slot {
                if s.is_visible(self.dial, self.ais_state) {
                    out[count] = Some(*s);
                    count += 1;
                }
            }
        }

        // Insertion sort over <= MAX_SUGGESTIONS (zero-heap, deterministic)
        let mut i = 1;
        while i < count {
            let key = out[i].expect("populated within count");
            let mut j = i;
            while j > 0 {
                let prev = out[j - 1].expect("populated before i");
                let higher_priority = key.confidence_score > prev.confidence_score
                    || (key.confidence_score == prev.confidence_score && key.id < prev.id);
                if higher_priority {
                    out[j] = Some(prev);
                    j -= 1;
                } else {
                    break;
                }
            }
            out[j] = Some(key);
            i += 1;
        }

        count
    }

    /// Returns the single highest-ranked visible suggestion (e.g. Shell v2 Bento Tile 5).
    pub fn top_suggestion(&self) -> Option<ProactiveSuggestion> {
        let mut ranked = [None; MAX_SUGGESTIONS];
        let count = self.ranked_feed(&mut ranked);
        if count > 0 {
            ranked[0]
        } else {
            None
        }
    }

    /// Applies a suggestion ONLY when explicit user confirmation and a verified Consent Card ID
    /// are provided (`Rule N-04`, `Rule N-05`).
    pub fn apply(
        &mut self,
        id: u32,
        user_confirmed: bool,
        consent_card_id: Option<u32>,
        now_ms: u64,
        log_bus: Option<&mut LogBus>,
    ) -> Result<WhyReceipt, ProactiveError> {
        if !user_confirmed {
            return Err(ProactiveError::ConsentRequired);
        }
        let card_id = match consent_card_id {
            Some(cid) if cid != 0 => cid,
            _ => return Err(ProactiveError::ConsentRequired),
        };

        let receipt_id = {
            let s = self.find_suggestion_mut(id)?;
            match s.state {
                SuggestionState::PendingReview | SuggestionState::Snoozed { .. } => {
                    s.state = SuggestionState::Applied {
                        consent_card_id: card_id,
                        applied_at_ms: now_ms,
                    };
                    s.is_snoozed = false;
                    s.receipt_id
                }
                SuggestionState::Dismissed | SuggestionState::Applied { .. } => {
                    return Err(ProactiveError::InvalidStateTransition);
                }
            }
        };

        if let Some(bus) = log_bus {
            bus.ingest(now_ms, LogLevel::SecurityAudit, 5, id, "proactive.apply.consented");
        }

        self.update_receipt(
            receipt_id,
            Some(card_id),
            SuggestionState::Applied {
                consent_card_id: card_id,
                applied_at_ms: now_ms,
            },
            now_ms,
        )
    }

    pub fn dismiss(&mut self, id: u32) -> Result<(), ProactiveError> {
        self.dismiss_at(id, 0)
    }

    pub fn dismiss_at(&mut self, id: u32, now_ms: u64) -> Result<(), ProactiveError> {
        let receipt_id = {
            let s = self.find_suggestion_mut(id)?;
            s.state = SuggestionState::Dismissed;
            s.is_dismissed = true;
            s.is_snoozed = false;
            s.receipt_id
        };
        let _ = self.update_receipt(receipt_id, None, SuggestionState::Dismissed, now_ms);
        Ok(())
    }

    pub fn snooze(&mut self, id: u32) -> Result<(), ProactiveError> {
        self.snooze_until(id, DEFAULT_SNOOZE_DURATION_MS, 0)
    }

    pub fn snooze_until(&mut self, id: u32, until_ms: u64, now_ms: u64) -> Result<(), ProactiveError> {
        let receipt_id = {
            let s = self.find_suggestion_mut(id)?;
            if matches!(s.state, SuggestionState::Dismissed | SuggestionState::Applied { .. }) {
                return Err(ProactiveError::InvalidStateTransition);
            }
            s.state = SuggestionState::Snoozed { until_ms };
            s.is_snoozed = true;
            s.receipt_id
        };
        let _ = self.update_receipt(receipt_id, None, SuggestionState::Snoozed { until_ms }, now_ms);
        Ok(())
    }

    /// Advances time to wake any snoozed suggestions whose snooze duration has elapsed.
    pub fn tick(&mut self, now_ms: u64) -> usize {
        let mut woken = 0;
        for slot in self.suggestions.iter_mut() {
            if let Some(ref mut s) = slot {
                if let SuggestionState::Snoozed { until_ms } = s.state {
                    if now_ms >= until_ms {
                        s.state = SuggestionState::PendingReview;
                        s.is_snoozed = false;
                        woken += 1;
                    }
                }
            }
        }
        woken
    }

    /// Retrieves the persistent `WhyReceipt` for `[Why? Receipt]` inspection (`REQ-AI-104`).
    /// Works even after a suggestion has been dismissed or applied.
    pub fn why_receipt(&self, suggestion_id: u32) -> Result<&WhyReceipt, ProactiveError> {
        for slot in self.receipts.iter() {
            if let Some(ref r) = slot {
                if r.suggestion_id == suggestion_id {
                    return Ok(r);
                }
            }
        }
        Err(ProactiveError::NotFound)
    }

    /// Returns genuine persisted receipt ID for backward-compatible callers (`REQ-AI-104`).
    pub fn explain(&self, id: u32) -> Result<u32, ProactiveError> {
        self.why_receipt(id).map(|r| r.receipt_id)
    }

    /// Prepares suggestion fields for Shell v2 Notification Manager (`INV-SHELL2-001`).
    pub fn to_shell_notification(
        &self,
        id: u32,
    ) -> Result<(NotificationSource, &'static str, &'static str), ProactiveError> {
        let s = self.find_suggestion(id)?;
        if !s.style.is_compliant() {
            return Err(ProactiveError::WatermarkSpoofRejected);
        }
        Ok((NotificationSource::AisSuggestion, s.title, s.body))
    }

    pub fn verify_style_integrity(&self, id: u32) -> Result<bool, ProactiveError> {
        let s = self.find_suggestion(id)?;
        Ok(s.watermark == MANDATORY_SUGGESTION_WATERMARK && s.style.is_compliant())
    }

    pub fn visible_count(&self) -> usize {
        let mut count = 0;
        for slot in self.suggestions.iter() {
            if let Some(ref s) = slot {
                if s.is_visible(self.dial, self.ais_state) {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn suggestion_count(&self) -> usize {
        self.suggestion_count
    }

    pub fn receipt_count(&self) -> usize {
        self.receipt_count
    }

    fn allocate_suggestion_slot(&self) -> Result<usize, ProactiveError> {
        for (i, slot) in self.suggestions.iter().enumerate() {
            if slot.is_none() {
                return Ok(i);
            }
        }
        // Reclaim finalized (Dismissed or Applied) slot if all array entries are occupied
        for (i, slot) in self.suggestions.iter().enumerate() {
            if let Some(ref s) = slot {
                if matches!(s.state, SuggestionState::Dismissed | SuggestionState::Applied { .. }) {
                    return Ok(i);
                }
            }
        }
        Err(ProactiveError::QueueFull)
    }

    fn find_suggestion(&self, id: u32) -> Result<&ProactiveSuggestion, ProactiveError> {
        for slot in self.suggestions.iter() {
            if let Some(ref s) = slot {
                if s.id == id {
                    return Ok(s);
                }
            }
        }
        Err(ProactiveError::NotFound)
    }

    fn find_suggestion_mut(&mut self, id: u32) -> Result<&mut ProactiveSuggestion, ProactiveError> {
        for slot in self.suggestions.iter_mut() {
            if let Some(ref mut s) = slot {
                if s.id == id {
                    return Ok(s);
                }
            }
        }
        Err(ProactiveError::NotFound)
    }

    fn record_receipt(&mut self, receipt: WhyReceipt) {
        self.receipts[self.receipt_cursor] = Some(receipt);
        self.receipt_cursor = (self.receipt_cursor + 1) % MAX_WHY_RECEIPTS;
        if self.receipt_count < MAX_WHY_RECEIPTS {
            self.receipt_count += 1;
        }
    }

    fn update_receipt(
        &mut self,
        receipt_id: u32,
        consent_card_id: Option<u32>,
        outcome: SuggestionState,
        now_ms: u64,
    ) -> Result<WhyReceipt, ProactiveError> {
        for slot in self.receipts.iter_mut() {
            if let Some(ref mut r) = slot {
                if r.receipt_id == receipt_id {
                    if consent_card_id.is_some() {
                        r.consent_card_id = consent_card_id;
                    }
                    r.outcome = outcome;
                    r.updated_at_ms = now_ms;
                    return Ok(*r);
                }
            }
        }
        Err(ProactiveError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_v2::ShellV2Engine;

    fn sample_provenance() -> SuggestionProvenance {
        SuggestionProvenance {
            model_version_hash: 0xABCD_1001,
            input_provenance: "Battery 18% + Display 120Hz",
            rule_fired: "power.display_refresh_eco",
            rationale: "Switching to 60Hz saves ~14% battery while idle",
            required_cap: 0x0001_0000,
        }
    }

    #[test]
    fn test_inv_proactive_001_aggressiveness_dial_filtering() {
        let mut engine = ProactiveUiEngine::new();
        assert_eq!(engine.dial(), AggressivenessDial::Balanced);

        // Balanced rejects 69%, accepts 70%
        assert_eq!(
            engine.submit_candidate("Low Conf", "Body", 69),
            Err(ProactiveError::ThresholdNotMet)
        );
        let id70 = engine.submit_candidate("Mid Conf", "Body", 70).expect("70% accepted");
        assert_eq!(engine.visible_count(), 1);

        // Conservative requires >= 90%, dynamically filtering out existing 70% suggestion
        engine.set_dial(AggressivenessDial::Conservative);
        assert_eq!(engine.visible_count(), 0);
        assert_eq!(
            engine.submit_candidate("Too Low for Conservative", "Body", 89),
            Err(ProactiveError::ThresholdNotMet)
        );
        let id94 = engine.submit_candidate("Apply 60Hz", "Battery Saver", 94).expect("94% accepted");
        assert_eq!(engine.visible_count(), 1);

        // Off suppresses even 100% and hides all queued cards
        engine.set_dial(AggressivenessDial::Off);
        assert_eq!(engine.visible_count(), 0);
        assert_eq!(
            engine.submit_candidate("Max Conf", "Body", 100),
            Err(ProactiveError::ThresholdNotMet)
        );

        // Proactive mode >= 50% restores both pending cards
        engine.set_dial(AggressivenessDial::Proactive);
        assert_eq!(engine.visible_count(), 2);
        let id50 = engine.submit_candidate("Proactive Tip", "Body", 50).expect("50% accepted");
        assert_eq!(engine.visible_count(), 3);
        assert_eq!(
            engine.submit_candidate("Noise", "Body", 49),
            Err(ProactiveError::ThresholdNotMet)
        );
        assert_eq!(
            engine.submit_candidate("Corrupt", "Body", 105),
            Err(ProactiveError::InvalidConfidenceScore)
        );
        assert!(engine.why_receipt(id70).is_ok() && engine.why_receipt(id94).is_ok() && engine.why_receipt(id50).is_ok());
    }

    #[test]
    fn test_inv_proactive_002_deterministic_confidence_ranking() {
        let mut engine = ProactiveUiEngine::new();
        engine.set_dial(AggressivenessDial::Proactive);

        let id1 = engine.submit_candidate("Tip A", "B", 65).unwrap();
        let id2 = engine.submit_candidate("Tip B", "B", 95).unwrap();
        let id3 = engine.submit_candidate("Tip C", "B", 82).unwrap();
        let id4 = engine.submit_candidate("Tip D", "B", 95).unwrap();

        let mut feed = [None; MAX_SUGGESTIONS];
        let count = engine.ranked_feed(&mut feed);
        assert_eq!(count, 4);

        // Expect descending order: [id2 (95), id4 (95), id3 (82), id1 (65)]
        assert_eq!(feed[0].unwrap().id, id2);
        assert_eq!(feed[1].unwrap().id, id4);
        assert_eq!(feed[2].unwrap().id, id3);
        assert_eq!(feed[3].unwrap().id, id1);

        assert_eq!(engine.top_suggestion().unwrap().id, id2);
        assert_eq!(engine.top_suggestion().unwrap().confidence_phrase(), "Very sure");
        assert_eq!(feed[2].unwrap().confidence_phrase(), "Fairly sure");
    }

    #[test]
    fn test_inv_proactive_003_consent_gated_apply_snooze_dismiss_and_receipts() {
        let mut engine = ProactiveUiEngine::new();
        let mut log_bus = LogBus::new();

        let id = engine
            .submit_candidate_full(
                "Switch display to 60Hz",
                "I'm fairly sure (94%) 60Hz extends battery by 1h",
                "Apply 60Hz",
                94,
                sample_provenance(),
                1_000,
                Some(&mut log_bus),
            )
            .expect("submit failed");

        assert_eq!(log_bus.total_ingested(), 1);
        assert_eq!(engine.why_receipt(id).unwrap().receipt_id, engine.explain(id).unwrap());

        // Rule N-04 / N-05: Cannot apply without user confirmation + non-zero Consent Card ID
        assert_eq!(
            engine.apply(id, false, Some(5001), 1_100, Some(&mut log_bus)),
            Err(ProactiveError::ConsentRequired)
        );
        assert_eq!(
            engine.apply(id, true, None, 1_100, Some(&mut log_bus)),
            Err(ProactiveError::ConsentRequired)
        );
        assert_eq!(
            engine.apply(id, true, Some(0), 1_100, Some(&mut log_bus)),
            Err(ProactiveError::ConsentRequired)
        );
        assert_eq!(engine.visible_count(), 1);

        // Snooze hides item until elapsed
        engine.snooze_until(id, 5_000, 1_200).unwrap();
        assert_eq!(engine.visible_count(), 0);
        assert_eq!(engine.tick(4_999), 0);
        assert_eq!(engine.visible_count(), 0);
        assert_eq!(engine.tick(5_000), 1);
        assert_eq!(engine.visible_count(), 1);

        // Valid consented apply succeeds and records audit trail
        let receipt = engine
            .apply(id, true, Some(5001), 6_000, Some(&mut log_bus))
            .expect("consented apply failed");
        assert_eq!(receipt.consent_card_id, Some(5001));
        assert_eq!(log_bus.total_ingested(), 2);
        assert_eq!(engine.visible_count(), 0);

        // Cannot re-apply after Applied
        assert_eq!(
            engine.apply(id, true, Some(5002), 6_100, None),
            Err(ProactiveError::InvalidStateTransition)
        );

        // Submit second card, dismiss it, verify Why-Receipt persists
        let id2 = engine.submit_candidate("Note Summary", "Summarize meeting", 88).unwrap();
        engine.dismiss_at(id2, 7_000).unwrap();
        assert_eq!(engine.visible_count(), 0);
        let dismissed_receipt = engine.why_receipt(id2).expect("receipt must persist after dismiss");
        assert_eq!(dismissed_receipt.outcome, SuggestionState::Dismissed);
    }

    #[test]
    fn test_inv_shell2_001_watermark_shell_integration_and_kill_switch() {
        let mut engine = ProactiveUiEngine::new();
        let mut shell = ShellV2Engine::new();

        // Missing provenance rejected under REQ-AI-005
        let bad_prov = SuggestionProvenance {
            model_version_hash: 0,
            input_provenance: "",
            rule_fired: "",
            rationale: "",
            required_cap: 0,
        };
        assert_eq!(
            engine.submit_candidate_full("T", "B", "A", 92, bad_prov, 10, None),
            Err(ProactiveError::MissingProvenance)
        );

        let id = engine
            .submit_candidate_full("60Hz Suggestion", "Power Optimization", "Apply 60Hz", 94, sample_provenance(), 50, None)
            .unwrap();
        assert!(engine.verify_style_integrity(id).unwrap());

        let top = engine.top_suggestion().unwrap();
        assert_eq!(top.watermark, "SUGGESTION");
        assert!(!top.style.is_system_alert_styled);
        assert_eq!(top.style.a11y_prefix, "Suggestion:");

        // Route into Shell v2 notification center strictly as AisSuggestion (INV-SHELL2-001)
        let (src, title, body) = engine.to_shell_notification(id).unwrap();
        assert_eq!(src, NotificationSource::AisSuggestion);
        let notif_id = shell.post_notification(src, title, body).unwrap();
        let notif = shell.active_notifications()[0].unwrap();
        assert_eq!(notif.id, notif_id);
        assert!(notif.is_ais_distinct);

        // AIS Kill-Switch immediately hides feed and rejects new candidates, while preserving receipts
        engine.set_ais_state(AisSystemState::Killed);
        assert_eq!(engine.visible_count(), 0);
        assert!(engine.top_suggestion().is_none());
        assert_eq!(
            engine.submit_candidate("Blocked", "Body", 99),
            Err(ProactiveError::AisSuspended)
        );
        assert!(engine.why_receipt(id).is_ok());
    }

    #[test]
    fn test_queue_capacity_and_terminal_slot_reclamation() {
        let mut engine = ProactiveUiEngine::new();
        let mut first_id = 0;
        for i in 0..MAX_SUGGESTIONS {
            let id = engine.submit_candidate("Suggestion", "Body", 80).unwrap();
            if i == 0 {
                first_id = id;
            }
        }
        assert_eq!(engine.suggestion_count(), MAX_SUGGESTIONS);
        assert_eq!(
            engine.submit_candidate("Overflow", "Body", 95),
            Err(ProactiveError::QueueFull)
        );

        // Dismiss one terminal item and verify slot reclamation succeeds without losing receipts
        engine.dismiss(first_id).unwrap();
        let reclaimed_id = engine.submit_candidate("Reclaimed", "Body", 96).unwrap();
        assert_eq!(engine.top_suggestion().unwrap().id, reclaimed_id);
        assert!(engine.why_receipt(first_id).is_ok());
        assert!(engine.why_receipt(reclaimed_id).is_ok());
    }
}

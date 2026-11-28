# Ind OS Specification: Proactive Engine UI & Aggressiveness Dial (SP-65)

- **Sprint Identifier:** SP-65
- **Phase:** Phase 8 (UX Shell + App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Standards:** Ind OS Development Bible v1.0.0.0 §6.3, §6.4, §8.14, Table 19.2, REQ-AI-106, Rule N-01, Rule N-04
- **Sign-off:** Sudhanshu Raj Singh <sudhanshurajsingh@users.noreply.github.com>

---

## 1. Architectural Objectives

1. **User-Controlled Aggressiveness Dial (REQ-AI-106):**
   - Four discrete aggressiveness modes:
     - `Off` (Threshold $> 100$, no proactive interruptions)
     - `Conservative` (Threshold $\ge 90$)
     - `Balanced` (Threshold $\ge 70$)
     - `Proactive` (Threshold $\ge 50$)
   - Suggestions below the active dial threshold are filtered both at submission and dynamically on feed render (`INV-PROACTIVE-001`).
2. **Deterministic Suggestion Ranking:**
   - Visible suggestions are ranked in deterministic descending order of confidence score with ascending ID tie-breaking (`INV-PROACTIVE-002`).
3. **Mandatory Non-Coercive Distinction (`INV-SHELL2-001`):**
   - Every proposal card enforces the `SUGGESTION` watermark, `TOK-COLOR-ACCENT-SOFT` non-alert token, and Appendix C `"Suggestion:"` semantic tree prefix.
   - Kill-switch / suspension (`AisSystemState::Restricted | Killed`) immediately clears the visible feed while preserving inspection receipts.
4. **Consent-Gated Apply & Auditable Why-Receipts (`INV-PROACTIVE-003`, `REQ-AI-104`, `REQ-AI-005`):**
   - Every suggestion carries a full `SuggestionProvenance` tuple (`model_version_hash`, `input_provenance`, `rule_fired`, `rationale`, `required_cap`) and pre-logs to `indus-logd`.
   - Applying an action strictly requires explicit user confirmation and a verified Consent Card ID (`Rule N-04`, `Rule N-05`).
   - Supports Apply, Dismiss, Timed Snooze (`snooze_until` / `tick`), and persistent `WhyReceipt` inspection surviving dismissal.

---

## 2. Invariants & Security Guarantees

| Invariant ID | Requirement | Architectural Invariant |
| :--- | :--- | :--- |
| `INV-PROACTIVE-001` | REQ-AI-106 | Aggressiveness dial filters proactive suggestions by confidence threshold (`Off > 100`, `Conservative >= 90`, `Balanced >= 70`, `Proactive >= 50`). |
| `INV-PROACTIVE-002` | REQ-AI-106 | Suggestion queue maintains deterministic descending ranking by confidence score and ascending ID tie-break. |
| `INV-PROACTIVE-003` | REQ-AI-106, REQ-AI-104 | Consent-gated Apply (`Rule N-05`), Dismiss, Timed Snooze (`tick`), and persistent `WhyReceipt` actions update suggestion state deterministically. |
| `INV-SHELL2-001` | REQ-UX-305 | Suggestions enforce `SUGGESTION` watermark, non-alert `TOK-COLOR-ACCENT-SOFT` design token, and `"Suggestion:"` semantic tree tag. |

---

## 3. Data Structures & API Contract

```rust
pub enum AggressivenessDial {
    Off,          // > 100 threshold (suppresses all)
    Conservative, // >= 90% confidence
    Balanced,     // >= 70% confidence
    Proactive,    // >= 50% confidence
}

pub enum SuggestionState {
    PendingReview,
    Snoozed { until_ms: u64 },
    Dismissed,
    Applied { consent_card_id: u32, applied_at_ms: u64 },
}

pub struct VisualStyleMetadata {
    pub watermark: &'static str, // "SUGGESTION"
    pub color_token: &'static str, // "TOK-COLOR-ACCENT-SOFT"
    pub accent_hex: &'static str, // "#7C6CFF"
    pub is_system_alert_styled: bool, // false
    pub a11y_prefix: &'static str, // "Suggestion:"
}

pub struct SuggestionProvenance {
    pub model_version_hash: u32,
    pub input_provenance: &'static str,
    pub rule_fired: &'static str,
    pub rationale: &'static str,
    pub required_cap: u64,
}

pub struct ProactiveSuggestion {
    pub id: u32,
    pub title: &'static str,
    pub body: &'static str,
    pub action_label: &'static str,
    pub confidence_score: u8, // 0..=100
    pub watermark: &'static str, // "SUGGESTION"
    pub style: VisualStyleMetadata,
    pub provenance: SuggestionProvenance,
    pub state: SuggestionState,
    pub is_dismissed: bool,
    pub is_snoozed: bool,
    pub receipt_id: u32,
    pub created_at_ms: u64,
}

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
    // 4-mode dial, AIS kill-switch state, bounded suggestion feed, persistent Why-receipt store
}
```

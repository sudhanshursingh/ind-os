# Ind OS UI Polish, Design Tokens & Adversarial Hardening Specification (SP-69)

## 1. Architectural Mandate
- **Governing Standard:** Ind OS Development Bible v1.0.0.0 §6.3, §6.4, §8.14, Appendix A (`INV-TOK-001`), Table 19.2 (REQ-SEC-109, REQ-UX-306, Gate G8).
- **Target:** Live cross-module adversarial security suite (anti-tapjacking, unprivileged overlay rejection, `PlaneId::HardwareIsolated` gating, spoofed consent denial, universal Why-Engine explanation coverage, Appendix A design token enforcement).

---

## 2. Architectural Invariants

| ID | Description | Enforcement Mechanism |
| :--- | :--- | :--- |
| **INV-POLISH-001** | Anti-Tapjacking & Anti-Overlay Gating | Unprivileged overlay creation denied (`CAP_DISPLAY_OVERLAY` required); input collision routes solely to trusted system overlay; consent modals require `PlaneId::HardwareIsolated`. |
| **INV-POLISH-002** | Spoofed Consent Rejection | Broker tokens verified; unconfirmed grants in `AppFrameworkEngine`, unconsented `IntentUiEngine` execution, and unconsented `ProactiveUiEngine::apply()` strictly denied. |
| **INV-POLISH-003** | Universal Explanation Coverage | 100% of audited events & actions carry verifiable causal entries inspectable via `WhyExplanationEngine` and `WhyExplorerApp`. |
| **INV-TOK-001** | Appendix A Normative Design Tokens | UI color hexes & motion curve durations validated against normative Appendix A palette; ad-hoc colors rejected with `NonNormativeDesignToken`. |

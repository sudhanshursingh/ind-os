# Ind OS Specification: UX Validation Sprint & Multi-Lingual Personas (SP-68)

- **Sprint Identifier:** SP-68
- **Phase:** Phase 8 (UX Shell + App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Standards:** Ind OS Development Bible v1.0.0.0 §6.3, §6.4, §8.14, Table 19.2, REQ-UX-305, Rule N-01, Rule N-04
- **Sign-off:** Sudhanshu Raj Singh <sudhanshurajsingh@users.noreply.github.com>

---

## 1. Architectural Objectives

1. **Multi-Lingual Scripted Personas (`INV-UXVAL-001`, `INV-UXVAL-002`):**
   - **Priya (Hindi-first):** Phonetic Indic IME Devanagari note drafting (`NotesApp` -> `FilesApp`), localized Hindi screen reader announcement, natural language intent -> consent -> `WhyReceipt`.
   - **Rajesh (Tamil / Low-Vision):** 2.5x viewport magnification & coordinate translation (`MagnifierService`), `SettingsApp` consent audit & revocation across sandbox + `indus-store` within $\le 3$ interactions.
   - **Ananya (Power User / Switch Access):** Dual-switch activation (`SwitchAccessEngine`), non-coercive `ProactiveUiEngine` suggestion dismissal with persistent `WhyReceipt` inspection, and `TerminalApp` shell pipeline execution.
2. **Top-10 Friction Register & Gate Blockers (`INV-UXVAL-003`):**
   - Bounded 10-item `FrictionItem` tracker with P0/P1/P2 classification; `verify_gate_readiness()` fails on any unresolved P0/P1 blocker or `< 100%` scripted task completion.

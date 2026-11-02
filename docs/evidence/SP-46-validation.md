# Sprint SP-46 Validation Report: Explanation Engine v1 & Adaptive Intent

## Executive Summary
- **Sprint**: SP-46
- **Phase**: 6 (AIS + ENF Policy + Consent Engine)
- **Target**: Explanation Engine v1 (action provenance: action, rule fired, consent id, model version, input provenance; REQ-AI-104) and Adaptive Intent Prediction with Model Orchestration
- **Governing Requirements**: REQ-AI-104, Bible §6.3, §8.12
- **Core Invariants Verified**:
  - `INV-EXPL-001`: Complete Action Provenance Tuples — Every executed or denied capability proposal produces an immutable provenance record anchoring action id, category, rule id fired, consent card id, model hash / version, and input provenance source.
  - `INV-EXPL-002`: Cryptographically Bound "Why" Query Interface — Verifiable causal query API (`explain(action_id)`) allowing the user or auditor to trace exact causality back to model and consent inputs without ambiguous AI hallucinations.
- **Boot Stages Verified**: Stages 177 to 181 (Post-MMU Verification) & Phase G (Autonomous Userspace Runtime in EL0).
- **Rule N-01**: Zero external dependencies (100% pure Rust workspace crates).
- **Rule N-04**: Zero unsafe code in userspace explanation engine, runtime, and kernel explanation engine module.
- **Modularity Budget**: `kernel/src/main.rs` strictly maintained at 182 lines ($\le 190$ lines).

---

## Technical Debt & Explicit Limitations Recorded from SP-45

Per the architectural review following SP-45, the following technical debt items are explicitly recorded for future production hardening and must not be overstated:

1. **Cryptographic Integrity & AEAD Construction (DEBT-CRYPTO-001)**:
   - The reported ChaCha-style quarter-round mixing and CRC32C construction provides prototype obfuscation/keystreaming and corruption detection, but does **not** establish a recognized, standardized authenticated encryption construction (such as standard ChaCha20-Poly1305 AEAD). CRC32C is an error-detecting checksum, not a cryptographic MAC. A true AEAD cipher, formal nonce management, and hardware key-wrapping remain explicit technical debt to be remediated before production certification.

2. **Durable Physical Storage Qualification (DEBT-PERSIST-001)**:
   - `MemBlockDevice` Block 30 persistence verified across simulated soft reboots in RAM does **not** establish physical nonvolatile storage persistence across hardware power cycles. True hardware persistence requires nonvolatile block driver integration (UFS / eMMC) with power-fail atomic commit semantics.

Subsequent sprints (including SP-46) treat personal memory as prototype-isolated without assuming production-grade AEAD cryptography or physical nonvolatile persistence.

---

## Architectural Implementation

### 1. 5-Tuple Action Provenance Record Schema (REQ-AI-104, INV-EXPL-001)
Every capability action evaluated or dispatched produces an immutable record:
- `action_id`: Unique proposal/execution identifier.
- `category`: Action category (DeviceControl, FileOperation, SystemSetting, Notification, NetworkTransfer).
- `rule_fired_id`: ID of the policy rule or standing policy that evaluated the action.
- `consent_card_id`: Optional ID of the interactive user consent card (if escalated to user).
- `model_version_hash`: Exact signing hash / version ID of the model producing the intent (`0x494E_4430`).
- `input_source`: Triggering source provenance (e.g. "User Voice Input", "NotificationTimer", "User_UI").
- `confidence_score`: Prediction confidence (0..100).
- `timestamp_ms`: System tick timestamp.

All records are immutably anchored to the `KernelLogBus` at `KernelLogLevel::SecurityAudit`.

### 2. "Why" Query Causal Reconstruction (INV-EXPL-002)
The query interface `explain(action_id)` deterministically reconstructs the exact causal execution graph:
$$\text{Input Event} \rightarrow \text{Model Prediction} \rightarrow \text{Standing Policy / Consent Card} \rightarrow \text{Execution / Denial} \rightarrow \text{Audit Bus}$$
If an action was never recorded, the engine returns `None` rather than generating speculative or hallucinated explanations.

### 3. Adaptive Intent Prediction & Non-Ambient Orchestration
- **Deterministic Classification**: Input strings mapped to typed schemas with confidence scores (e.g., 95% for exact match, 45% for ambiguous).
- **Threshold Gating**: Requests below confidence threshold (e.g. 70%) trigger `IntentPredictError::ConfidenceTooLow` fallback; no privileged action or routing is permitted.
- **Non-Ambient Authority**: Predicted intents cannot independently execute privileged actions. They must satisfy Policy Engine v2 (`GLOBAL_POLICY_V2`) or obtain an explicit user consent token from Consent Broker v2 (`GLOBAL_CONSENT_V2`).

### 4. Syscall Interface
| Syscall ID | Name | Parameters | Returns | Invariant |
|---|---|---|---|---|
| 22 | `SYS_PREDICT_INTENT` | `x0: text_ptr, x1: text_len, x2: min_confidence` | `x0: intent_id` or `-errno` | `REQ-AI-104` |
| 23 | `SYS_EXPLAIN_ACTION` | `x0: action_id, x1: out_buf_ptr, x2: buf_len` | `x0: bytes_written` or `-errno` | `INV-EXPL-002` |

---

## Verification Evidence: Runtime Log

### Kernel Post-MMU Verification (Stages 177–181)
```text
[STAGE:177_EXPLAIN_V1_INIT] Explanation engine v1 initialized with provenance tracker
[INFO ] explain: Explanation Engine v1 online: 5-tuple action provenance and causal reconstruction ready
[STAGE:178_EXPLAIN_V1_PROVENANCE_TUPLE] Action provenance tuple recording verified
[INFO ] explain: Action provenance tuple recorded: action 5001 -> record 9001
[STAGE:179_EXPLAIN_V1_RECONSTRUCT_CAUSALITY] Why query causal reconstruction verified
[INFO ] explain: Why query causal reconstruction verified: causality='InputEvent -> ModelPrediction -> StandingPolicy -> Executed'
[STAGE:180_EXPLAIN_V1_IMMUTABLE_LOG_BINDING] Provenance records anchored to structured audit log bus
[INFO ] explain: Immutable audit bus binding confirmed (1 audit records anchored)
 [INFO ] explain: Executing comprehensive SP-46 security, prediction, and explanation tests...
  [TEST 1/9] Deterministic intent classification and confidence scoring: PASSED
  [TEST 2/9] Low-confidence threshold rejection & safe fallback: PASSED
  [TEST 3/9] Unrecognized and malformed intent rejection: PASSED
  [TEST 4/9] Standing policy override on AI prediction (Deny over Allow): PASSED
  [TEST 5/9] Interactive consent escalation with single-use token binding: PASSED
  [TEST 6/9] Complete 5-tuple action provenance generation (REQ-AI-104): PASSED
  [TEST 7/9] Non-hallucinated 'Why' query causal reconstruction (INV-EXPL-002): PASSED
  [TEST 8/9] Memory context enrichment without ambient bypass: PASSED
  [TEST 9/9] Resource cleanup and zero-leak audit across repeated cycles: PASSED
[STAGE:181_SP46_EXPLAIN_READY] Sprint SP-46 Explanation Engine v1 Milestone REACHED
--------------------------------------------------
 [SP-46] Sprint SP-46 Explanation Engine v1 Milestone REACHED.
 [SP-46] - Action Provenance 5-Tuple Recording (REQ-AI-104, INV-EXPL-001),
 [SP-46] - Verifiable 'Why' Query Causal Reconstruction (INV-EXPL-002),
 [SP-46] - Deterministic Intent Prediction with Confidence Thresholds,
 [SP-46] - Policy Engine v2 & Consent Broker v2 Non-Ambient Enforcement.
==================================================
```

### Phase G Native EL0 Runtime Execution
```text
--------------------------------------------------
 [SP46:STAGE_9_EXPLAIN] Executing Explanation Engine v1 & Adaptive Intent in EL0...
 [SP46:EXPLAIN_ENGINE_READY] Explanation engine initialized with 5-tuple provenance tracker
[INFO ] proc: spawn_process: created PID 13 ('explain_worker', priority: Interactive, parent: Some(1), ASID: 13)
 [SP46:EXPLAIN_WORKER_SPAWNED] Native explain worker spawned as PID 13
[EXPLAIN_WORKER] Native explain & adaptive intent worker running in EL0 (SP-46)
[EXPLAIN_WORKER] Predicted typed intent deterministically via SYS_PREDICT_INTENT
[EXPLAIN_WORKER] Reconstructed non-hallucinated causal explanation via SYS_EXPLAIN_ACTION
[EXPLAIN_WORKER] Low-confidence intent triggered fallback (no privileged bypass verified)
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 13 ('explain_worker') exited with status 0
[INFO ] proc: ProcessManager: recorded termination of PID 13 (parent: Some(1), exit_code: 0)
[INFO ] proc: ProcessManager: reaped child PID 13 for parent PID 1 (status: 0)
 [SP46:REAP_EXPLAIN_WORKER] Explain worker PID 13 cleanly reaped by PID 1 supervisor
 [SP46:EXPLAIN_VERIFIED] SP-46 Explanation Engine v1 & Adaptive Intent verified live in EL0.
==================================================
[INFO ] runtime: SP-46 Explanation Engine v1, Action Provenance, and EL0 integration verified successfully
```

---

## Deliverables Checksum Manifest
- `docs/architecture/explanation-engine-v1-spec.md`
- `docs/architecture/personal-memory-store-spec.md`
- `docs/evidence/SP-46-validation.md`
- `docs/evidence/golden-boot-sp46.log`
- `docs/evidence/sp46-runtime.log`
- `ci/verify_sp46.py`
- `ci/verify_sp46_explain.py`
- `userspace/ais/src/explain.rs`
- `kernel/src/userspace/explain_v1.rs`
- `kernel/src/userspace/runtime.rs`
- `kernel/src/syscall/mod.rs`
- `kernel/src/arch/aarch64/user_trap.s`
- `kernel/src/loader/indbin.rs`
- `kernel/src/loader/mod.rs`
- `kernel/src/task/process.rs`
- `kernel/src/userspace/mod.rs`
- `kernel/src/verification.rs`

All tests pass. SP-46 Explanation Engine v1 is fully verified and ready for SP-47.

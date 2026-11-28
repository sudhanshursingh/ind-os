# Gate G6 Live Verification & `DEBT-04` Kill-Switch Binding Report (`SP-41..SP-50`)

**Document ID:** `INDOS-G6-LIVE-REVAL-2026-11-28`  
**Phase:** Phase 6 — AIS + ENF + Consent (`SP-41..SP-50`)  
**Policy Note:** Purged Oct-27 `efe308b` Stage 202 logs remain invalidated and unrestored. Validation relies on real executable tests in `userspace/ais` (`indus-ais`) + kernel Security Spine `RES_AIS_EXECUTION_GATE` enforcement.

## 1. Engineering Changes & Verified Results (`SP-41..SP-50`)

1. **`DEBT-04` AIS Kill Switch & ENF Binding (`userspace/ais/src/{types,sandbox,policy,intent,memory}.rs`):**
   - Added `AisSafetyMode` (`Active`, `Restricted`, `Killed`) + `CAP_AIS_ADMIN`-guarded transitions into `ModelRuntimeSandbox`, `IntentBroker::process_intent_guarded`, and `PolicyRegistry::evaluate_with_safety_mode`.
   - Engaging `Killed` clears sandbox scratchpad (`workspace = [0; 4096]`), fails closed on inference/intent routing (`Err(KillSwitchEngaged)`), and overrides standing allow rules.
   - Added `PersonalMemoryStore::cryptographic_zeroize_all()` zeroing `master_key` (`[0u8; 32]`) and wiping/tombstoning all active encrypted memory slots (`INV-MEM-002`).
2. **Genuine 200-Intent Corpus Evaluation (`REQ-AI-110`, `userspace/ais/src/quality.rs`):**
   - Replaced hardcoded `let successful = 196;` constant with live execution of 200 deterministic prompts (`196` valid domain utterances + `4` adversarial/unsupported rejections) through `IntentBroker` + `SchemaRegistry` + `LogBus`, verifying real `196/200` (`98% >= 95%`) parsing and pre-routing audit logging.
3. **Host Unit Tests + Cross-Compile + Security Spine (`ci/verify_g6.py`):**
   - `cargo test -p indus-ais --lib` passes `3/3` test suites covering signed loader rejection (`SP-41`), pre-logged intent/policy/consent (`SP-42..44`), memory zeroization (`SP-45`), feedback priority clamping (`SP-47`), 3x anomaly routing (`SP-48`), 200-intent corpus (`SP-49`), redteam injection/poisoning/confused-deputy (`SP-50`), and `DEBT-04` kill switch.
   - `cargo check -p indus-ais --target aarch64-unknown-none` passes with `0 unsafe` (`Rule N-04`), and `tools/security_spine_ui_test.rs` passes `11/11` verifying kernel `RES_AIS_EXECUTION_GATE` atomic kill-switch binding.

## 2. Honest External Boundaries (`PEN-008`)

- **No LLM Weights On Disk (`PEN-008`):** `ais/models/` contains no quantized LLM weights; `SignedModelLoader` is verified against test payloads and invalid signer/checksum rejection.
- **Physical `hanoip` Runtime (`DEBT-04`):** `aisd` runtime inference on Moto G60 remains pending signed weights (`PEN-008`) and hardware execution.

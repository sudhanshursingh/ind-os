# Ind OS Validation Report: Sprint SP-66 (Core Native Applications Suite)

- **Sprint Identifier:** SP-66
- **Phase:** Phase 8 (UX Shell & App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Primary Requirements:** `REQ-USE-207`, `REQ-AI-104`, `REQ-UX-301..302`, `REQ-APP-COMMON-001`, Universal App Charter (§8.20 `INV-APP-001..003`)
- **Architectural Invariants:**
  - `INV-COREAPPS-001`: 5 core applications spawned inside `AppFrameworkEngine` sandboxes with least-privilege manifests and offline-first compliance (`CORE_CAP_NETWORK == 0`)
  - `INV-COREAPPS-002`: Settings active consent surface & $\le 3$ interaction grant revocation across `AppFrameworkEngine` and tamper-evident `indus-store`
  - `INV-COREAPPS-003`: Why-Explorer unified causal timeline retrieving records from `indus-logd`, SP-65 `WhyReceipt`s, and SP-62 `ExplanationReceipt`s
  - `INV-A11Y-002`: Every core app exports non-empty labeled semantic nodes to SP-64 `ScreenReaderEngine`
- **Foundational Constraints:**
  - Rule N-01: Zero external crates (pure in-tree `libindus`, `indus-logd`, `indus-store`, `indus-shell`, `indus-edit`)
  - Rule N-04: Zero `unsafe` code in userspace (`#![no_std]`)
  - PEN-013: Option C (Pure Ind Native, zero Android compatibility layers)
- **Execution Date:** 2026-11-27

---

## 1. Implementation Scope Summary

Implemented all 5 offline-first core applications and workspace integrations in [userspace/ux/src/core_apps.rs](file:///Users/dhan/IndOS/userspace/ux/src/core_apps.rs), wired internal workspace crates in [userspace/ux/Cargo.toml](file:///Users/dhan/IndOS/userspace/ux/Cargo.toml) & [userspace/ux/src/lib.rs](file:///Users/dhan/IndOS/userspace/ux/src/lib.rs), and updated [docs/architecture/core-apps-spec.md](file:///Users/dhan/IndOS/docs/architecture/core-apps-spec.md):

1. **`FilesApp` (`org.indos.files`, `CORE_CAP_READ`):**
   - Local IndFS offline browser (`MAX_IND_FILES = 16`, CRC32C verification at rest via `const fn crc32c_prefix`), pre-seeded `/sys/indfs.super` and `/user/welcome.txt`, strict `/sys/` read-only enforcement (`ReadOnlyPath`), and `CORE_CAP_WRITE` checks.
2. **`SettingsApp` (`org.indos.settings`, `KERNEL_CAP_STORE_ADMIN`):**
   - Backed by tamper-evident `indus_store::SettingsAndConsentStore` (`REQ-USE-206`) and `AppFrameworkEngine`.
   - Audits consent records and revokes active capability grants across sandbox + consent store in $\le 3$ user interactions (`REQ-UX-302`).
3. **`WhyExplorerApp` (`org.indos.why`, `CORE_CAP_READ`):**
   - Aggregates causal timeline entries from `indus_logd::WhyExplanationEngine`, SP-65 `ProactiveUiEngine` persistent `WhyReceipt`s (including dismissed proposals), and SP-62 `IntentUiEngine` `ExplanationReceipt`s.
4. **`NotesApp` (`org.indos.notes`, `CORE_CAP_READ | CORE_CAP_WRITE`):**
   - Backed by `indus_edit::EditorSession` and integrated with SP-62 `IndicImeEngine::transliterate_to_devanagari` for offline Indic/English note authoring and local `FilesApp` persistence.
5. **`TerminalApp` (`org.indos.terminal`, `CORE_CAP_READ | CORE_CAP_WRITE`):**
   - Integrates `indus_shell::ShellSession::execute_line` pipelines behind explicit read+write capability enforcement.
6. **Universal App Charter Parity:**
   - Every core app exposes a valid `AppManifest`, spawns inside `AppFrameworkEngine`, carries zero network capabilities (`INV-APP-003`), and exports semantic nodes (`A11yNode`) directly into SP-64 `ScreenReaderEngine`.

---

## 2. Empirical Verification Results

### 2.1 Host Unit Tests (`cargo test --lib --manifest-path userspace/ux/Cargo.toml`)
- **Result:** **120 passed; 0 failed; 0 ignored** (including all 5 new `core_apps::tests`):
  - `core_apps::tests::test_inv_coreapps_001_manifests_and_offline_sandbox_spawn ... ok`
  - `core_apps::tests::test_inv_coreapps_002_settings_consent_audit_and_revocation ... ok`
  - `core_apps::tests::test_inv_coreapps_003_why_explorer_unified_causal_timeline ... ok`
  - `core_apps::tests::test_files_notes_indic_ime_and_terminal_integration ... ok`
  - `core_apps::tests::test_universal_charter_semantic_tree_parity_all_apps ... ok`

### 2.2 Target Cross-Compilation (`cargo check --target aarch64-unknown-none`)
- **Result:** Exited with code `0` across all 12 workspace crates (0 errors, 0 warnings).

### 2.3 Artifact Digests (SHA-256)
- `userspace/ux/src/core_apps.rs`: `a994545bc458d5092cdb4671c37dc4df40b713618d9d063c7bb70e71c41a6559`
- `userspace/ux/src/lib.rs`: `b2becc25c07e3805f764a0ea01e9bb9a04c7c65684f3b230f55178cd071423f8`
- `userspace/ux/Cargo.toml`: `8a0398b029a9e3e76e9c108d3d707e5bac556f6663ab0b7a20ebb79f73f369a9`
- `docs/architecture/core-apps-spec.md`: `713e7ec3327d7047695c50e487c65a20c20bf2e30950a06b543c0d78b7adca1c`

---

## 3. Exit Criteria Attestation

- `REQ-USE-207`, `REQ-AI-104`, `REQ-UX-301..302`, `INV-COREAPPS-001..003`, `REQ-APP-COMMON-001`: Implemented, unit-tested across real sibling crates, and cross-checked on `aarch64-unknown-none`.
- Zero `unsafe` code in `userspace/ux/src/core_apps.rs`.
- Sprint status: **SP-66 COMPLETE**. Next sprint: **SP-67 (Performance Budget Enforcement)**.

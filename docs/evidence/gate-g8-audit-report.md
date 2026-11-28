# Gate G8 Closure & Evidence Reconciliation Report (Phase 8: SP-60 through SP-69)

- **Milestone Target:** **USER-READY OS V0.1** (Phase 8 Exit -> Gate G8)
- **Governing Standard:** Ind OS Development Bible v1.0.0.0 (§8.14, §19.2–§19.4, §27.2–§27.3, `Rule N-01..N-13`, `PEN-013 Option C`)
- **Reconciliation Date:** 2026-11-27
- **Gate G8 Determination:** **READY FOR FOUNDER REVIEW** *(automated software, static, and cross-target build checks pass; live QEMU runtime reproduction, independent user trials, commit freeze, and two-person signatures remain open prior to formal `RATIFIED` status and Phase 9 flashing)*

---

## 1. Evidence Categorization (Verified vs. Unexecuted)

| Evidence Class | Observed Basis & Scope | What Is Verified | Explicit Limitations |
| :--- | :--- | :--- | :--- |
| **Unit & Scripted Tests** | `cargo test --lib --manifest-path userspace/ux/Cargo.toml` (`ux-e2d6fe5463e73b97`) | **130 passed, 0 failed, 0 ignored** across `userspace/ux` (20 Phase 8 tests across SP-60..SP-69 + 110 UX/app tests). Includes SP-67 percentile/threshold tests (`3/3`), SP-68 3-persona scripted workflows (`2/2`), SP-69 adversarial harness (`1/1`). | Host `std` test runner on macOS arm64. Sibling userspace crates (`ais`, `devmgr`, `edit`, `init`, `logd`, `shell`, `store`, `testsuite`) report **0 lib tests**; `indus-net` was excluded from workspace test run. SP-68 personas use deterministic latencies (`92–140 ms`), not live external users; SP-69 is an automated unit harness, not an external red-team audit. |
| **Static Analysis** | `ci/check_perf_budget.py`, `ci/check_zero_ambient_authority.py`, `ci/check_unsafe_budget.py`, repo `grep`/`Cargo.toml` audit | **0** `unsafe` non-comment matches across all `userspace/*/src/`; **0** external crates in any workspace `Cargo.toml`; **0** ambient bypasses in `kernel/src`; `INV-COMP-002` scan confirms zero `alloc`/`Vec`/`Box`/`String`/`unsafe` in `compositor.rs` & `perf_budget.rs` (`userspace/ux` is `#![no_std]` without `alloc`). | `ci/check_perf_budget.py` regex scans `compositor.rs` and `perf_budget.rs` directly; `ci/check_unsafe_budget.py` reported 161 `unsafe` instances in `kernel/src` (0.68% of 23,808 LoC) with **105 pre-existing kernel blocks missing `// SAFETY:` comments** (non-fatal warning). |
| **Cross-Target Builds** | `make check`, `cargo check --target aarch64-unknown-none`, `make kernel`, `make kernel-hanoip` | All **12 crates** type-check cleanly for `aarch64-unknown-none`; QEMU ELF ([indk](file:///Users/dhan/IndOS/kernel/target/aarch64-unknown-none/debug/indk), 7.8 MB) and Moto G60 SM7150 boot images ([indos-hanoip-boot.img](file:///Users/dhan/IndOS/target/indos-hanoip-boot.img) 675,840 B, [indos-hanoip-boot-v3.img](file:///Users/dhan/IndOS/target/indos-hanoip-boot-v3.img) 331,776 B) packaged with passing DRAM geometry check. | Compilation/packaging proof only; binaries have not yet executed on QEMU (this host) or `hanoip` silicon. |
| **Emulator Execution** | `tools/run_qemu.sh` prerequisite probe (`which qemu-system-aarch64`, `docker images`) | **NOT EXECUTED** on this workstation (`qemu-system-aarch64` not installed; Docker daemon inactive). Historical `golden-boot-sp60.log` was purged in `efe308b`; oct-27 `docs/evidence/golden-boot-g8.log` predates `efe308b` cleanup and is excluded from current `evidence/G8/manifest.json`. | Blocks `REQ-QA-201`/`202` independent QEMU boot reproduction log (`evidence/G8/reproduction/output.log`). |
| **Physical Hardware** | Moto G60 (`hanoip`) | **NONE EXECUTED.** Zero device-side performance, display, touch, or real cold-start measurements exist. | Strictly deferred to Phase 9 (`SP-70..SP-109`) after Gate G8 review and `Rule N-06` recovery capture. |
| **Human Review & Sign-Off** | [gate-G8-dec001-review.md](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G8-dec001-review.md), Bible Table 19.2 | Review document staged with §19.3 template and checklist. | Unsigned; no external 15+ user study or non-engineer live demo completed yet (`SP-68`/G8 exit gap). |

---

## 2. Sprint Claim Reconciliation (SP-60 through SP-69)

| Sprint | Implementation Module | Current Claim Basis (Reconciled Honest State) |
| :--- | :--- | :--- |
| **SP-60..SP-63** | `compositor.rs`, `shell_v2.rs`, `intent_ui.rs`, `app_framework.rs` | Code builds for `aarch64-unknown-none`; 1 module unit test per file added 2026-11-27 ([SP-60-to-63-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-60-to-63-validation.md)); SP-63 kernel syscall/cap closure tagged at `7975fef`. Note `SP-61..63` lack per-sprint `acceptance_manifest.json` files. |
| **SP-64** | `accessibility.rs` | 4/4 `accessibility::tests` verify screen reader EN/HI/Hinglish speech tokens, $[100, 400]$ zoom bounds & clamping, switch scan/debounce, and IPC dispatch ([SP-64-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-64-validation.md)). No real disabled-user human trials run yet. |
| **SP-65** | `proactive_ui.rs` | 5/5 `proactive_ui::tests` verify 4-mode dial filtering, confidence ranking, `SUGGESTION` watermark, kill-switch honor, consent-gated `apply()`, and persisted `WhyReceipt` ([SP-65-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-65-validation.md)). |
| **SP-66** | `core_apps.rs` | 5/5 `core_apps::tests` verify sandboxed manifests, offline-first caps (`CORE_CAP_NETWORK == 0`), Files CRC/readonly guards, Settings `<= 3`-step revocation across `indus-store`, unified Why timeline, Notes Indic IME, Terminal shell pipelines, and A11y semantic nodes ([SP-66-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-66-validation.md)). |
| **SP-67** | `perf_budget.rs`, `ci/check_perf_budget.py`, `Makefile` (`perf-check`) | 3/3 `perf_budget::tests` + static zero-heap/unsafe CI check verify threshold logic ($\le 16.6\text{ ms}$ p95, $\le 250\text{ ms}$ cold start, $\le 16\text{ MB}$/profile, 5% regression gate). Represents enforced budget harnesses, **not real hardware benchmark measurements**. |
| **SP-68** | `ux_validation.rs` | 2/2 `ux_validation::tests` execute scripted cross-module workflows for 3 personas + 10 resolved friction items. Automated software proxy only; **not a genuine 15+ external user study**. |
| **SP-69** | `polish.rs` | 1/1 `polish::tests` runs automated cross-module negative/adversarial tests + Appendix A design token checks. Software self-test suite only; **not an independent external security/red-team audit**. |

---

## 3. Verified Evidence & Hash Discrepancy List

1. **`evidence/G8/manifest.json` (`docs/evidence/sbom-phase8.json` Hash Truncation — FIXED HERE):** Recorded digest was `9c7906cef8d564a090afaf0986435db4d795854a07aeea306c758656665ce5b` (63 hex characters, missing trailing `7`); actual file SHA-256 is `9c7906cef8d564a090afaf0986435db4d795854a07aeea306c758656665ce5b7`. Fixed in `evidence/G8/manifest.json`.
2. **Legacy Stale SP-60 Manifests (PRE-CLEANUP ARTIFACTS STILL ON DISK):**
   - [SP-60-manifest.json](file:///Users/dhan/IndOS/docs/evidence/SP-60-manifest.json) references 3 missing/purged files (`docs/evidence/SP-60-validation.md`, `docs/evidence/golden-boot-sp60.log`, `kernel/src/userspace/compositor_core.rs`) and has 3 mismatched source hashes (`userspace/ux/Cargo.toml`, `lib.rs`, `compositor.rs`).
   - [evidence/SP-60/acceptance_manifest.json](file:///Users/dhan/IndOS/evidence/SP-60/acceptance_manifest.json) asserts `"PASSED & RATIFIED"` against the purged `golden-boot-sp60.log` hash (`79ab8f9b...`).
   - Unreferenced Oct 27 legacy log [golden-boot-g8.log](file:///Users/dhan/IndOS/docs/evidence/golden-boot-g8.log) remains in `docs/evidence/`.
3. **Cumulative `userspace/ux/src/lib.rs` Digest Drift in Sequential Sprint Reports:**
   - [SP-65-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-65-validation.md) (`06eedb55...`), [SP-66-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-66-validation.md) (`b2becc25...`), and [SP-67-validation.md](file:///Users/dhan/IndOS/docs/evidence/SP-67-validation.md) (`c1f9f609...`) record valid point-in-time `lib.rs` hashes prior to subsequent SP-66..SP-69 exports; current `lib.rs` SHA-256 is `25fd5cd93ad90c6e7946a4a3e733ba29e93fb7b8aaefb7be15fb54e7a0d6a3bd`. Every per-sprint `.rs`, spec `.md`, `ci/check_perf_budget.py`, `Makefile`, `Cargo.toml`, `G8/*`, and `SP-64..69/acceptance_manifest.json` hash matches cleanly.
4. **Uncommitted Working Tree vs. `evidence/G8/build/git-commit.txt`:**
   - `git-commit.txt` records `HEAD` (`6bb28e0e13d9f30bf409e270b9581809e3b84ecb`), while all Phase 8 updates (SP-64..SP-69, SP-60..63 tests, docs, and evidence) are uncommitted working-tree changes. Per Bible §27.2 Rule 1 and Rule N-08, changes must be committed to Git to make `git-commit.txt` and independent clean-checkout reproduction (`REQ-QA-201`) valid.

---

## 4. Genuine Remaining Gate G8 Blockers (Before `RATIFIED`)

| Blocker | Bible Clause | Why Blocking / Required Closure Action |
| :--- | :--- | :--- |
| **1. Uncommitted Changes & Missing Clean-Checkout Reproduction** | §27.2 #1, §27.3, `REQ-QA-201/202`, `Rule N-08` | Phase 8 work must be committed, `git-commit.txt` updated to the commit SHA, and an independent party/host must generate `evidence/G8/reproduction/output.log` and `reproducer-identity.txt`. |
| **2. Live QEMU Runtime Reproduction Unavailable on Host** | §8.14, `REQ-QA-201` | Neither `qemu-system-aarch64` nor an active Docker daemon (`indos-qemu`) is present on this workstation to capture live UART boot output from `kernel/target/aarch64-unknown-none/debug/indk`. |
| **3. Human Non-Engineer Demo & External A11y User Validation** | §8.14.3 (SP-64, SP-68), Table 19.2 | Bible G8 requires real accessibility/external user validation and an unaided non-engineer demo script run (or an explicit Founder waiver/deviation record in `evidence/G8/deviation/deviation-report.md`). |
| **4. Missing Formal §27.3 Governance Artifacts & Founder Sign-Off** | §19.2–§19.4, §27.3, `REQ-GOV-106`, `DEF-003` | `evidence/G8/docs-diff/`, `evidence/G8/deviation/`, `evidence/G8/signature.txt` (two-person sign-off), `evidence/G8/manifest-threshold.sig`, and Founder review of `DEF-UX-001..003` / `PEN-UX-006` + `DEC-001` in [gate-G8-dec001-review.md](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G8-dec001-review.md). |
| **5. Stale Pre-Cleanup Artifacts (`SP-60` / `golden-boot-g8.log`)** | `Rule N-02`, `Rule N-08` | Legacy Oct 27 / Nov 3 manifests still cite deleted synthetic logs unless explicitly archived or superseded in manifest metadata. |

---

## 5. Shortest Path to Reproduce QEMU & Complete Closure

```bash
# 1. On macOS (or Linux) with Homebrew / apt QEMU:
brew install qemu                # (macOS; or start Docker daemon for indos-qemu)
make kernel && make qemu-boot    # Boot IndK QEMU virt ELF and verify serial console

# 2. Run all Gate G8 automated checks & capture reproduction log:
cargo test --lib --manifest-path userspace/ux/Cargo.toml
make perf-check
make check
cargo check --target aarch64-unknown-none
python3 ci/check_zero_ambient_authority.py
python3 ci/check_unsafe_budget.py
```

---

## 6. Moto G60 (`hanoip`) Pre-Hardware Reminder (`Rule N-06`)

Phase 9 begins only upon Founder G8 decision/authorization and strictly recovery-first:
1. **SP-70 / SP-71 (Non-Destructive):** Verify unlock state (`fastboot getvar all`), dump stock boot/partition map, and verify EDL 9008 recovery *before writing flash*.
2. **SP-72 (Volatile RAM Boot):** Test `fastboot boot target/indos-hanoip-boot.img` before flashing persistent partitions.

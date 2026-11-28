# Ind OS — Approved Cleanup Manifest

**Document ID:** INDOS-CLEANUP-MANIFEST-001  
**Date:** 2026-11-24  
**Governing Authority:** Founder Decisions on `UNKNOWN_AND_FOUNDER_DECISIONS.md`  
**Bible Reference:** `Ind_OS_Development_Bible_v1.0.0.0.md`, Rules N-01, N-02, N-04, N-13  
**Status:** APPROVED FOR CONTROLLED PHASE 2 EXECUTION  

---

## 1. Executive Summary & Governance Guardrails

The Founder has reviewed the eight architectural and repository disposition decisions documented in `audit_reports/UNKNOWN_AND_FOUNDER_DECISIONS.md`. This manifest establishes the precise, line-by-line contract for all approved changes.

### Mandatory Execution Guardrails:
1. **No Conditional Operations in Phase 2:** Only unconditional, low-risk changes with zero regression potential are executed in Phase 2.
2. **Preservation of Legitimate Kernel Tests:** No kernel verification stages or in-kernel userspace modules are removed until legitimate kernel tests are separated and replacement EL0 integration tests are in place.
3. **Preservation of Evidence:** No historical evidence, audit logs, or hardware validation records are deleted or moved.
4. **Preservation of Incomplete Work:** Phase 11 Messages and Phone application stubs in `userspace/ux/` are protected and retained as incomplete.
5. **No Scope Expansion:** No refactoring, no speculative cleanups, and no modifications outside this approved manifest.

---

## 2. Operation Matrix & Founder Disposition Register

| Op ID | Target Path | Git Status | Founder Decision | Action in Phase 2 | Bible Requirement | Expected Build Effect |
|---|---|:---:|:---:|:---:|---|---|
| **OP-01** | `kernel/src/userspace/` | Tracked (10 files) | Decision 1 | **DEFERRED (Prepare Plan Only)** | REQ-USE-201..206, §6.1 | No change to kernel build in Phase 2. |
| **OP-02** | `kernel/src/verification.rs` (L2892–3627) | Tracked | Decision 1 | **DEFERRED (Prepare Plan Only)** | Gate G5, REQ-QA-201 | No change to kernel boot test runner in Phase 2. |
| **OP-03A** | `userspace/ux/src/formal_proof_ci.rs` | Tracked | Decision 2 | **REMOVE** | REQ-SEC-106, Rule N-02, N-13 | Eliminates fake hash `0x5E8C_31A9`. Crate checks clean. |
| **OP-03B** | `userspace/ux/src/external_audit.rs` | Tracked | Decision 2 | **REMOVE** | REQ-SEC-109, Rule N-02, N-13 | Eliminates fake 12 CVE findings. Crate checks clean. |
| **OP-03C** | `userspace/ux/src/redteam_campaign.rs` | Tracked | Decision 2 | **REMOVE** | REQ-SEC-110, Rule N-02, N-13 | Eliminates fake 25 neutralized attacks. Crate checks clean. |
| **OP-03D** | `userspace/ux/src/production_ops.rs` | Tracked | Decision 2 | **REMOVE** | REQ-OPS-101, Rule N-02, N-13 | Eliminates fake signing key `0x1A2B_3C4D`. Crate checks clean. |
| **OP-03E** | `userspace/ux/src/lib.rs` (L107–125) | Tracked | Decision 2 | **MODIFY (Excise Exports)** | Rule N-02, Rule N-13 | Removes unused module declarations and re-exports. |
| **OP-04A** | `userspace/init/src/g10_audit.rs` | Tracked | Decision 2 | **REMOVE** | §8.17, Gate G10, Rule N-13 | Eliminates fake G10 ratification. Crate checks clean. |
| **OP-04B** | `userspace/init/src/g9_audit.rs` | Tracked | Decision 2 | **REMOVE** | §8.15, Gate G9, Rule N-13 | Eliminates fake G9 ratification. Crate checks clean. |
| **OP-04C** | `userspace/init/src/g9_5_audit.rs` | Tracked | Decision 2 | **REMOVE** | §8.16, Gate G9.5, Rule N-13 | Eliminates fake G9.5 ratification. Crate checks clean. |
| **OP-04D** | `userspace/init/src/g9_pack.rs` | Tracked | Decision 2 | **REMOVE (Eighth File)** | §8.15, Gate G9, Rule N-13 | Eliminates fake G9 evidence pack assembler. Crate checks clean. |
| **OP-04E** | `userspace/init/src/lib.rs` (L49–67) | Tracked | Decision 2 | **MODIFY (Excise Exports)** | Rule N-02, Rule N-13 | Removes unused module declarations and re-exports. |
| **OP-05** | `userspace/ux/src/messages_*.rs` & `phone_*.rs` | Tracked (7 files) | Decision 3 | **RETAIN AS INCOMPLETE** | REQ-APP-MSG-*, REQ-APP-PHONE-* | Zero changes in Phase 2. Crate retains draft engines. |
| **OP-06** | `simulator/` | Tracked (5 files) | Decision 4 | **RETAIN UI (De-certify Logs)** | Dev Tooling | Zero changes to UI files in Phase 2. |
| **OP-07** | `tools/kernel_inventory.rs` | Untracked (1 file) | Decision 5 | **REVIEW ONLY (Do Not Track)** | Tooling | Retain untracked pending quality rewrite. |
| **OP-08** | Root `.jpeg` image | Tracked (1 file) | Decision 6 | **PRESERVE (Identified)** | Branding | Documented provenance (India PCB map). No move. |
| **OP-09** | `docs/evidence/` & `evidence/` | Tracked | Decision 7 | **RETAIN BOTH (Prepare Map)** | Bible §8.1.1, Rule N-02 | Zero file movements in Phase 2. Migration map documented. |
| **OP-10** | `tools/test_firmware.rs` | Tracked (1 file) | Decision 8 | **QUARANTINE** | SP-71 / Hardware Tooling | Moved to `tools/quarantine/test_firmware.rs` with README. |

---

## 3. Detailed Specifications for Approved Phase 2 Operations

### Operation Group A: Removal of Synthetic Gate Auditors (Decision 2)
The Founder explicitly approved removing fake certification functionality while identifying the missing eighth file.
* **Missing Eighth File Identified:** `userspace/init/src/g9_pack.rs`. Along with `g9_audit.rs`, `g9_5_audit.rs`, and `g10_audit.rs`, this file assembled hardcoded CRC32 checksums (`0x98A1_4C2F`, `0x4A81_BC20`, `0x58F0_C991`) faking Gate G9 acceptance.
* **Exact Files to Delete:**
  1. `userspace/ux/src/formal_proof_ci.rs` (76 lines, 2,474 B)
  2. `userspace/ux/src/external_audit.rs` (75 lines, 3,468 B)
  3. `userspace/ux/src/redteam_campaign.rs` (81 lines, 5,285 B)
  4. `userspace/ux/src/production_ops.rs` (86 lines, 2,542 B)
  5. `userspace/init/src/g9_pack.rs` (104 lines, 3,705 B)
  6. `userspace/init/src/g9_audit.rs` (82 lines, 2,812 B)
  7. `userspace/init/src/g9_5_audit.rs` (83 lines, 2,572 B)
  8. `userspace/init/src/g10_audit.rs` (94 lines, 4,007 B)
* **Exact Header & Export Modifications:**
  - `userspace/ux/src/lib.rs`: Delete lines 107–125 (modules and re-exports of `formal_proof_ci`, `external_audit`, `redteam_campaign`, `production_ops`).
  - `userspace/init/src/lib.rs`: Delete lines 49–67 (modules and re-exports of `g9_pack`, `g9_audit`, `g9_5_audit`, `g10_audit`).
* **Dependencies & Callers:** Zero external callers. Neither `uxd/src/main.rs` nor `init/src/main.rs` calls these modules.
* **Build Impact:** `userspace/ux` and `userspace/init` compile with zero errors and zero unused mock warnings.
* **Rollback Procedure:** `git checkout HEAD -- userspace/ux/ userspace/init/` restores files and exports immediately.

---

### Operation Group B: Quarantining Broken Firmware Test Harness (Decision 8)
The Founder approved preserving `tools/test_firmware.rs` in a clearly marked quarantine location with its useful content and dependencies understood.
* **Target Source:** `tools/test_firmware.rs` (2,540 lines, 121,399 bytes).
* **Destination:** `tools/quarantine/test_firmware.rs`.
* **Quarantine Documentation:** Create `tools/quarantine/README.md` documenting:
  - Useful test logic: Intel HEX parsing, MPEG-2 CRC-32 verification, ICE write chunking algorithms.
  - Broken dependencies: Missing `kernel/src/hal/touch/` drivers purged in commit `efe308b`.
  - Condition for restoration: Re-linking against genuine userspace touch driver when implemented.
* **Dependencies & Callers:** Zero callers in build scripts or Makefile. Standalone host test harness.
* **Build Impact:** Neutral. Removes broken source code from primary `tools/` directory.
* **Rollback Procedure:** `git mv tools/quarantine/test_firmware.rs tools/test_firmware.rs && rm -rf tools/quarantine`.

---

## 4. Conditional & Deferred Operations (Not Executed in Phase 2)

### Conditional Operation: In-Kernel Userspace Duplication (Decision 1)
* **Founder Condition:** *"Approve architectural removal, subject to preserving legitimate kernel tests and establishing replacement EL0 integration coverage."*
* **Status:** **DEFERRED.**
* **Required Prerequisite Work:**
  1. Audit `kernel/src/verification.rs:2892–3627` to extract all genuine architectural invariant checks (MMU fault containment, timer preemption, INDBIN memory bounds) that belong in kernel selftests.
  2. Implement equivalent userspace integration test journeys in `userspace/testsuite/` running on top of native ELF/INDBIN binaries under EL0.
  3. Once EL0 tests pass cleanly under QEMU test harness (`ci/run_qemu_test.py`), submit a separate manifest for deleting `kernel/src/userspace/`.

### Deferred Operation: Phase 11 Application Stubs (Decision 3)
* **Founder Disposition:** *"Retain as incomplete. Do not relocate or delete until their milestone requirements and application boundaries are established."*
* **Status:** **RETAINED IN PLACE.**
* **Action:** `userspace/ux/src/messages_*.rs` and `phone_*.rs` remain untouched in `userspace/ux/`.

### Deferred Operation: Evidence Directory Harmonization (Decision 7)
* **Founder Disposition:** *"Retain both directories temporarily. Prepare a reference-safe migration manifest, but do not move anything."*
* **Status:** **PRESERVED IN PLACE.**
* **Migration Plan:** See Section 5 for the reference-safe migration manifest mapping `docs/evidence/` to `evidence/historical/`.

---

## 5. Reference-Safe Evidence Migration Manifest (Planning Only — No Move in Phase 2)

When authorized, the 65 items in `docs/evidence/` will be migrated into `evidence/historical/docs_evidence/` with path updates in documentation references:

| Current Source (`docs/evidence/`) | Proposed Target (`evidence/historical/`) | Content Nature |
|---|---|---|
| `DEF-MMU-001-bootstrap-remediation.log` | `evidence/historical/mmu/DEF-MMU-001.log` | Historical MMU bring-up log |
| `DEF-MMU-002-mmudiag-qemu.log` | `evidence/historical/mmu/DEF-MMU-002-qemu.log` | MMU diagnostic QEMU run |
| `GATE-G1-AUDIT.md`, `GATE-G2-AUDIT.md`, `GATE-G3-AUDIT.md` | `evidence/historical/gates/` | Historical gate audit reports |
| `MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md` | `evidence/historical/hardware/` | Moto G60 hardware validation report |
| `SP-55-manifest.json` .. `SP-60-manifest.json` | `evidence/historical/sprints/` | Historical sprint manifests |
| `sp50-runtime.log` .. `sp63-runtime.log` | `evidence/historical/runtime_logs/` | Large sprint runtime execution logs |
| `gate-g10-audit-report.md` | `evidence/historical/disclaimed/` | Marked with disclaimer header |

---

## 6. Execution Validation Plan (Phase 3)

Following the execution of approved operations (OP-03A..E, OP-04A..E, OP-10):
1. **Compilation Check:** Run `cargo check --target aarch64-unknown-none` on `kernel`, `userspace/init`, `userspace/ux`, and all other workspace crates.
2. **Git Diff Audit:** Run `git diff --stat` and `git status` to verify that *only* the approved 8 synthetic files were removed, 2 `lib.rs` files had exports cleanly excised, and `test_firmware.rs` was quarantined.
3. **Zero Unrelated Changes:** Confirm that no kernel files, no documentation files, and no incomplete application stubs were touched.

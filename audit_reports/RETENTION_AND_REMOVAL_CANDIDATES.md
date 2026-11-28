# Ind OS — Retention and Removal Candidates

**Document ID:** INDOS-AUDIT-CANDIDATES-001  
**Audit Date:** 2026-11-24  
**Standard:** Ind OS Development Bible v1.0.0.0 / v1.1.0.0  

---

## 1. Governance Rules Governing Repository Cleanup

In accordance with Section 2 and Section 13 of the audit instructions:
1. **READ-ONLY MANDATE:** No files will be deleted, moved, or renamed during this audit.
2. **FOUNDER APPROVAL REQUIRED:** All candidate removals require explicit Founder review and sign-off.
3. **PROTECTION OF INCOMPLETE WORK:** Genuine incomplete implementations (`RETAIN — INCOMPLETE`) must never be purged.
4. **PROTECTION OF EVIDENCE:** Historical evidence packs and forensic records (`HISTORICAL — PRESERVE`) must be permanently protected.

---

## 2. Priority 1: Confirmed Redundant & Conflicting Candidates (Immediate Removal Upon Approval)

| Candidate File / Artifact | Classification | Affected Lines / Size | Reason for Removal | Bible / Integrity Reference |
|---|:---:|:---:|---|---|
| `tools/test_firmware.rs` | **REDUNDANT — CONFIRMED** | 2,540 lines (121 KB) | Imports purged `kernel/src/hal/touch/` files; cannot compile. Zero callers. | Orphaned tooling |
| `kernel/src/userspace/` (10 files) | **REDUNDANT — CONFIRMED** | 2,084 lines | In-kernel duplicate of standalone `userspace/*` crates. Contradicts microkernel TCB. | Bible §6.1 / REQ-USE-201..206 |
| `kernel/src/verification.rs:2892–3627` | **REDUNDANT — CONFIRMED** | 735 lines | In-kernel test harness testing the duplicate mock userspace structs. | Gate G5 / REQ-QA-201 |
| `userspace/ux/src/formal_proof_ci.rs` | **CONFLICTING** | 76 lines | Synthetic mock formal solver verifying against static hash `0x5E8C_31A9`. | Rule N-02 / Rule N-13 |
| `userspace/ux/src/external_audit.rs` | **CONFLICTING** | 75 lines | Hardcoded array of 12 closed findings simulating completed external audit. | Rule N-02 / Rule N-13 |
| `userspace/ux/src/redteam_campaign.rs` | **CONFLICTING** | 81 lines | Hardcoded array of 25 neutralized results simulating red-team campaign. | Rule N-02 / Rule N-13 |
| `userspace/ux/src/production_ops.rs` | **CONFLICTING** | 86 lines | Synthetic mock update manager verifying static key `0x1A2B_3C4D`. | Rule N-02 / Rule N-13 |
| `userspace/ux/src/formal_delegation.rs` | **CONFLICTING** | 132 lines | Synthetic simulation of capability lattice traversal. | Rule N-02 / Rule N-13 |
| `userspace/ux/src/formal_revocation.rs` | **CONFLICTING** | 102 lines | Synthetic simulation of revocation cascade traversal. | Rule N-02 / Rule N-13 |
| `userspace/init/src/g10_audit.rs` | **CONFLICTING** | 94 lines | Synthetic Gate G10 ratification harness falsely certifying milestone pass. | Rule N-02 / Rule N-13 |
| `userspace/init/src/g9_audit.rs` | **CONFLICTING** | 82 lines | Synthetic Gate G9 ratification harness. | Rule N-02 / Rule N-13 |
| `userspace/init/src/g9_5_audit.rs` | **CONFLICTING** | 83 lines | Synthetic Gate G9.5 ratification harness. | Rule N-02 / Rule N-13 |
| `tools/qemu-run.sh` | **REDUNDANT — CONFIRMED** | 5,120 bytes | Exact duplicate symlink to `tools/run_qemu.sh`. | Cleanliness |
| `docs/architecture/hardware-compatibility-matrix-v1.md` | **REDUNDANT — CONFIRMED** | 32 bytes | Exact duplicate symlink to `hardware-compatibility-matrix.md`. | Cleanliness |
| `evidence/G1/corrupt_bin_test.log` | **POTENTIALLY REDUNDANT** | 0 bytes | Empty test log artifact. | Cleanliness |

---

## 3. Priority 2: Candidates Requiring Founder Architectural Decision

| Candidate Item | Current Location | Line Count / Size | Core Issue | Founder Decision Required |
|---|---|:---:|---|---|
| **Phase 11 Messages App Stubs** | `userspace/ux/src/messages_*.rs` | 2,210 lines | 4 modules implementing SMS/MMS/Search/Suraksha inside UX crate. | Relocate to `apps/messages/` or keep in `ux` or draft discard? |
| **Phase 11 Phone App Stubs** | `userspace/ux/src/phone_*.rs` | 1,535 lines | 3 modules implementing dialer/calls/audio inside UX crate. | Relocate to `apps/phone/` or keep in `ux` or draft discard? |
| **Init Gate Stubs** | `userspace/init/src/` (4 files) | 437 lines | `recovery_audit.rs`, `g9_pack.rs`, `g5_hw.rs`, `endurance_soak.rs` | Relocate to `userspace/testsuite/` or `tools/` or discard? |
| **Moto G60 Virtual Simulator** | `simulator/` | 609 KB (web assets) | Hosts 561 synthetic boot log stages from pre-purge UI theater. | Retain as developer demo tool or purge? |
| **Untracked Kernel Scanner** | `tools/kernel_inventory.rs` | 60 lines (1,811 B) | Untracked hardware keyword scanner. | Formalize and commit into `tools/` or discard? |
| **Root Binary Image** | `wTe_Zgv5XZb_...jpeg` | 25,125 bytes | Unreferenced JPEG image file committed at repository root. | Relocate to docs/ or discard? |
| **Root Empty Subsystem Dirs** | `ais/`, `apps/` | 0 bytes each | Empty directories created for monorepo layout (§8.1.1). | Keep as placeholder or rely on userspace/ crates? |

---

## 4. Protected Subsystems (Must Be Retained)

* **Microkernel Core (`kernel/`):** 116 files, ~26,000 lines of genuine microkernel code (arch, mm, ipc, capability, fs, hal, drivers, task, smp, sync, vfs).

* **Protected Incomplete Milestones (`RETAIN — INCOMPLETE`):**
  - `userspace/ais/` (18 files, ~2,200 lines): Genuine early AI subsystem runtime, sandbox, and hardware profile manager.
  - `userspace/net/` (16 files, ~2,300 lines): Genuine pure Rust zero-external-crate network stack (TCP, UDP, IPv4, TLS, DNS, DHCP, Sockets).
  - `userspace/ux/` core modules (compositor, app_framework, shell_v2, accessibility): Genuine Phase 8 display server and app sandboxing.

* **Protected Historical Evidence (`HISTORICAL — PRESERVE`):**
  - `docs/audits/` (13 reports): Mandatory forensic record authorizing previous cleanup.
  - `evidence/` (all sprint & gate packs): Mandatory Rule N-02 audit trail.
  - `tools/ilitek_driver/` & `tools/hanoip_assets/`: Critical hardware bring-up reference materials.
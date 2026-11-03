# Ind OS Sprint SP-63 Validation Report: App Framework, Plain-Language Manifests & Sandboxed Execution (Corrective Closure)

- **Sprint Identifier:** SP-63
- **Phase:** Phase 8 (UX Shell + App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Status:** PASSED & RATIFIED (Corrective Engineering Completed)
- **Date:** 2026-11-03
- **Standards:** Ind OS Development Bible v1.1.0.0 §6.3, §8.14, REQ-USE-207, INV-APP-001..003
- **Sign-off:** Sudhanshu Raj Singh <sudhanshurajsingh@users.noreply.github.com>

---

## 1. Executive Summary

Sprint SP-63 establishes the **Real Application-Security Boundary and Sandboxed Process Execution Engine**:
1. **Plain-Language Capability Manifests (REQ-USE-207, INV-APP-001):** Applications declare requested capabilities with plain-language human justifications. Missing, empty, or ungrounded justifications fail closed before PID allocation or address-space creation.
2. **Real Process Creation Boundary (INV-APP-002):** Syscall 71 (`SYS_APP_SPAWN_SANDBOX`) safely reads and validates user-provided `RawUserAppManifest` and INDBIN binary images from user memory. Pre-allocation image bounds and header validation are strictly enforced. Legacy `SYS_SPAWN` is blocked (`EPERM`) and `spawn_process()` is encapsulated as `pub(crate)`.
3. **Dual-Layer Capability & Syscall Enforcement (INV-APP-002):** Manifest rights are bound to real kernel object capabilities (`CapTable` and `NAMESPACE_REGISTRY`) and a restricted `syscall_mask`. The blanket `true` exemption for syscalls 64..127 was removed in favor of explicit per-syscall authorization. Real MMU memory quotas are accounted and enforced during page mapping by `AddressSpace::map_user`.
4. **Anti-Spoofing Trusted User Consent (INV-APP-003):** Syscall 72 (`SYS_APP_CREATE_USER_GRANT`) eliminates caller-supplied booleans. All capability sharing requires a verified, scoped, single-use token from the Consent Broker v2 (`GLOBAL_CONSENT_V2`). Spoofed booleans, expired tokens, replayed tokens, and cross-process callers fail closed.
5. **Persistent Grant Tracking & Lifecycle Revocation (INV-APP-003):** Active grants are tracked in `KernelAppFrameworkEngine`. Terminating a grantor immediately revokes granted capabilities from recipient processes and namespaces.
6. **Zero Resource Leaks:** Multi-cycle spawn/execute/terminate/reap tests confirm zero leaks across cycles.

---

## 2. Invariants & Verification Matrix

| Invariant ID | Requirement | Architectural Guarantee | Verification Method | Status |
| :--- | :--- | :--- | :--- | :--- |
| **INV-APP-001** | REQ-USE-207 | Manifest must declare plain-language justification; empty justifications rejected before process creation | Negative test & `ci/verify_sp63_corrective.py` | **PASSED** |
| **INV-APP-002** | REQ-USE-207 | Sandboxed app spawn binds exact capability mask; undeclared requests & corrupt images fail closed pre-allocation | Negative test & `ci/verify_sp63_corrective.py` | **PASSED** |
| **INV-APP-003** | REQ-USE-207 | Inter-app sharing requires user-mediated grant token from Consent Broker v2; grants revoked on process termination | Observable runtime lifecycle audit & `ci/verify_sp63_corrective.py` | **PASSED** |
| **Rule N-01** | §6.3 | Zero external crates in TCB; pure in-tree Rust | Cargo manifest & SBOM audit | **PASSED** |
| **Rule N-04** | §6.4 | Zero unsafe code in new modules | Static AST inspection | **PASSED** |

---

## 3. Bare-Metal Execution Evidence (QEMU Virt ARM64)

```text
[STAGE:264_APP_FRAMEWORK_INIT] App framework subsystem initialized
[INFO ] app_framework: App framework subsystem online: sandbox manager and grant broker armed (REQ-USE-207 PASSED)
[STAGE:265_APP_PLAIN_LANGUAGE_MANIFEST_VALIDATION] Plain-language capability manifest validation verified
[INFO ] app_framework: Plain-language manifest validation verified: missing justification denied (INV-APP-001 PASSED)
[STAGE:266_APP_SANDBOXED_SPAWN_CAPABILITY_BINDING] Sandboxed spawn and capability binding verified
[INFO ] app_framework: Sandboxed app spawn verified: PID assigned and capability bounds locked (INV-APP-002 PASSED)
[STAGE:267_APP_USER_MEDIATED_SHARING] Inter-app capability sharing with mandatory user mediation grant verified
[INFO ] app_framework: User-mediated inter-app sharing verified: capability transferred safely upon explicit user grant (INV-APP-003 PASSED)
[INFO ] app_framework: Grantor termination triggered complete lifecycle capability revocation (INV-APP-003 PASSED)
[STAGE:268_SP63_APP_FRAMEWORK_READY] Sprint SP-63 App Framework Milestone REACHED
--------------------------------------------------
 [SP-63] Sprint SP-63 App Framework Milestone REACHED.
 [SP-63] - Plain-Language Capability Manifests (INV-APP-001, REQ-USE-207),
 [SP-63] - Sandboxed App Process Spawn & Cap Binding (INV-APP-002),
 [SP-63] - User-Mediated Capability Sharing Grants (INV-APP-003).
==================================================
--------------------------------------------------
 [SP63:STAGE_26_APP] Executing App Framework & Manifests in EL0...
 [SP63:UNDECLARED_CAP_REJECTED] Undeclared capability 0x0002 rejected before process creation (INV-APP-002)
 [SP63:UNJUSTIFIED_MANIFEST_REJECTED] Missing manifest justification rejected before process creation (INV-APP-001)
 [SP63:CORRUPT_IMAGE_REJECTED] Corrupted binary image strictly rejected before process allocation (INV-APP-002)
 [SP63:MEMORY_QUOTA_ENFORCED] Real MMU address-space allocation quota strictly enforced (INV-APP-002)
 [SP63:CONSENT_SPOOF_REJECTED] Caller-supplied boolean consent strictly rejected by Consent Broker v2 (INV-APP-003)
[INFO ] proc: spawn_application_process: created PID 30 ('app_worker', priority: Interactive, parent: Some(1), ASID: 30, caps: 0x0001)
 [SP63:APP_WORKER_SPAWNED] Native app worker spawned as PID 30
[APP_WORKER] Native app framework worker running in EL0 (SP-63)
[APP_WORKER] Plain-language manifest validated with human justification (INV-APP-001)
[APP_WORKER] Sandboxed app spawned with bounded capabilities (INV-APP-002)
[APP_WORKER] User-mediated inter-app capability sharing grant confirmed (INV-APP-003)
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 30 ('app_worker') exited with status 0
[INFO ] proc: ProcessManager: recorded termination of PID 30 (parent: Some(1), exit_code: 0)
[INFO ] proc: ProcessManager: reaped child PID 30 for parent PID 1 (status: 0)
 [SP63:LIFECYCLE_CLEANUP_VERIFIED] Process exit triggered automatic capability revocation and sandbox reclamation (INV-APP-003)
[INFO ] proc: spawn_application_process: created PID 31 ('cycle_worker', priority: Interactive, parent: Some(1), ASID: 31, caps: 0x0001)
[APP_WORKER] Native app framework worker running in EL0 (SP-63)
[APP_WORKER] Plain-language manifest validated with human justification (INV-APP-001)
[APP_WORKER] Sandboxed app spawned with bounded capabilities (INV-APP-002)
[APP_WORKER] User-mediated inter-app capability sharing grant confirmed (INV-APP-003)
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 31 ('cycle_worker') exited with status 0
[INFO ] proc: ProcessManager: recorded termination of PID 31 (parent: Some(1), exit_code: 0)
[INFO ] proc: ProcessManager: reaped child PID 31 for parent PID 1 (status: 0)
[INFO ] proc: spawn_application_process: created PID 32 ('cycle_worker', priority: Interactive, parent: Some(1), ASID: 32, caps: 0x0001)
[APP_WORKER] Native app framework worker running in EL0 (SP-63)
[APP_WORKER] Plain-language manifest validated with human justification (INV-APP-001)
[APP_WORKER] Sandboxed app spawned with bounded capabilities (INV-APP-002)
[APP_WORKER] User-mediated inter-app capability sharing grant confirmed (INV-APP-003)
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 32 ('cycle_worker') exited with status 0
[INFO ] proc: ProcessManager: recorded termination of PID 32 (parent: Some(1), exit_code: 0)
[INFO ] proc: ProcessManager: reaped child PID 32 for parent PID 1 (status: 0)
[INFO ] proc: spawn_application_process: created PID 33 ('cycle_worker', priority: Interactive, parent: Some(1), ASID: 33, caps: 0x0001)
[APP_WORKER] Native app framework worker running in EL0 (SP-63)
[APP_WORKER] Plain-language manifest validated with human justification (INV-APP-001)
[APP_WORKER] Sandboxed app spawned with bounded capabilities (INV-APP-002)
[APP_WORKER] User-mediated inter-app capability sharing grant confirmed (INV-APP-003)
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 33 ('cycle_worker') exited with status 0
[INFO ] proc: ProcessManager: recorded termination of PID 33 (parent: Some(1), exit_code: 0)
[INFO ] proc: ProcessManager: reaped child PID 33 for parent PID 1 (status: 0)
 [SP63:REPEAT_CYCLE_ZERO_LEAKS] 3 repeated spawn/exit cycles completed with zero leaked slots (INV-APP-002)
 [SP63:REAP_APP_WORKER] App worker PID 30 cleanly reaped by PID 1 supervisor
 [SP63:APP_VERIFIED] SP-63 App Framework & Plain-Language Manifests verified live in EL0.
==================================================
```

---

## 4. Verification & Regression Results

- `python3 ci/verify_sp63.py`: **PASSED (exit 0)** (DoD, Deliverables, Invariants, Rule N-01, Rule N-04)
- `python3 ci/verify_sp63_app.py`: **PASSED (exit 0)** (24/24 acceptance markers + 4/4 real process-boundary behavioral assertions)
- `python3 ci/verify_sp63_corrective.py`: **PASSED (exit 0)** (13/13 mandatory behavioral and source architecture proofs)
- `python3 ci/verify_dual_granule_qemu.py`: **PASSED (exit 0)** (10/10 MMU markers, 2-core SMP, diagnostic payload)
- SP-41–SP-62 Regression Suite: **44/44 PASSED (100%)**

---

## 5. Conclusion
Sprint SP-63 corrective engineering is complete. Real kernel-enforced application execution, dual-layer capability enforcement, anti-spoofing user consent, and complete lifecycle grant revocation are verified live in bare-metal QEMU EL0. In accordance with the controlled execution directive, execution stops here for review before proceeding to SP-64.

# Ind OS — Complete File and Directory Inventory

**Document ID:** INDOS-AUDIT-INVENTORY-001  
**Audit Date:** 2026-11-24  
**Scope:** Repository-wide (690 tracked files, 1 untracked file, key filesystem directories)  
**Governing Standard:** Ind OS Development Bible v1.0.0.0 / v1.1.0.0  

---

## 1. Directory Structure Inventory

| Directory Relative Path | Type | Purpose | Governing Requirement | Primary Classification | Disposition Justification |
|---|---|---|---|---|---|
| `.` | Root Workspace | Root repository workspace and Cargo monorepo configuration | Bible §8.1.1 | **RETAIN** | Core repository structure |
| `kernel/` | Subsystem Root | ARM64 Dual-Granule Microkernel crate (`aarch64-indk`) | REQ-ARCH-101, REQ-KRN-* | **RETAIN** | Core operating system TCB |
| `kernel/src/` | Source Root | Microkernel Rust and assembly source tree | Bible §8.7, §8.9 | **RETAIN** | Active kernel implementation |
| `kernel/src/userspace/` | Subsystem Dir | In-kernel mock userspace implementations (10 files) | REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | Duplicates standalone userspace/ crates; violates microkernel separation |
| `userspace/` | Workspace Dir | Standalone userspace services, libraries, and daemons | REQ-USE-*, REQ-AI-*, REQ-UX-* | **RETAIN** | EL0 userspace workspace |
| `userspace/init/` | Service Crate | Root PID 1 init process and service supervisor | REQ-USE-201 | **RETAIN** | Core service supervision |
| `userspace/libindus/` | Library Crate | Foundational userspace runtime and IPC library | REQ-USE-202 | **RETAIN** | Core userland library |
| `userspace/devmgr/` | Service Crate | Userspace device manager and hotplug broker | REQ-USE-203 | **RETAIN** | Scoped device capability handout |
| `userspace/shell/` | Service Crate | Interactive dogfood shell v1 | SP-35 | **RETAIN** | Developer shell interface |
| `userspace/logd/` | Service Crate | Unified log bus and why-engine diagnostics daemon | REQ-USE-204 | **RETAIN** | Redacted diagnostic logging |
| `userspace/store/` | Service Crate | Settings and user consent persistence daemon | REQ-USE-206 | **RETAIN** | Consent authority store |
| `userspace/edit/` | App Crate | In-OS modal text editor | SP-38 | **RETAIN** | Developer experience editor |
| `userspace/testsuite/` | QA Crate | Integration test runner and soak test suite | REQ-QA-201 | **RETAIN** | Automated quality assurance |
| `userspace/ais/` | Subsystem Crate | AI Subsystem runtime sandbox & profile manager | REQ-AI-101..112, §12 | **RETAIN — INCOMPLETE** | Phase 6 AI foundation (early draft) |
| `userspace/net/` | Subsystem Crate | In-tree network stack (sockets, TCP, IPv4, TLS) | REQ-KRN-110, INV-NET-* | **RETAIN — INCOMPLETE** | Phase 7 networking (zero external crates) |
| `userspace/ux/` | Subsystem Crate | UX compositor, shell v2, and mixed app stubs | Phase 8 / Phase 11 | **REQUIRES FOUNDER DECISION** | Contains genuine compositor + mock audit code + app stubs |
| `ais/` | Root Subsystem Dir | Empty directory at repository root (0 files) | Bible §8.1.1 Monorepo layout | **POTENTIALLY REDUNDANT** | Subsystem is implemented in userspace/ais/ |
| `apps/` | Root Subsystem Dir | Empty directory at repository root (0 files) | Bible §8.1.1 Monorepo layout | **RETAIN — INCOMPLETE** | Reserved for Phase 11 primary application binaries |
| `ci/` | Infrastructure | Continuous integration verification and test scripts | Rule N-03, REQ-QA-* | **RETAIN** | Gate verification harness |
| `docs/` | Documentation Root | Architecture, decision records, RFCs, and audits | Bible §0..§27 | **RETAIN** | Authoritative and supporting documentation |
| `docs/architecture/` | Docs Subdir | Module specifications and architecture designs | Bible §8, §10 | **RETAIN** | Active technical specifications |
| `docs/DECISIONS/` | Docs Subdir | Architectural Decision Records and Founder directives | Bible §7.1, DEC-001 | **RETAIN** | Formal governance decisions |
| `docs/audits/` | Docs Subdir | Historical forensic audit reports from Nov 1, 2026 | Governance trail | **HISTORICAL — PRESERVE** | Preserves forensic baseline of mock purge |
| `docs/evidence/` | Docs Subdir | Historical evidence logs and milestone validation reports | Rule N-02, Bible §17 | **HISTORICAL — PRESERVE** | Historical milestone validation evidence |
| `evidence/` | Evidence Root | Authoritative gate and sprint evidence packs | Bible §8.1.1, Rule N-02 | **RETAIN** | Monorepo evidence storage mandated by Bible |
| `simulator/` | Tooling Dir | Moto G60 virtual device web emulator | Dev Tooling | **REQUIRES FOUNDER DECISION** | Contains web UI and 561 synthetic boot log stages |
| `stock_dump/` | Diagnostics Dir | Stock Moto G60 hardware dumps and bugreports (36 MB) | Hardware Reverse-Eng | **HISTORICAL — PRESERVE** | Hardware reference data (ignored in git) |
| `tools/` | Tooling Root | Flashing, packaging, QEMU boot, and diagnostic tools | Tooling / Build | **RETAIN** | Developer and release automation |
| `tools/hanoip_assets/` | Hardware Assets | Moto G60 DTB, firmware bins, and stock ramdisk | Hardware Bring-up | **RETAIN** | Hardware boot image packaging inputs |
| `tools/ilitek_driver/` | Hardware Reference | Reference C driver sources for Ilitek touch controller | Hardware Reverse-Eng | **HISTORICAL — PRESERVE** | Vendor reference implementation |

---

## 2. Complete File Inventory (691 Files)

| File Path | Format | Size | Lines / Checksum | Status | Requirement | Primary Classification | Disposition Justification |
|---|---|---|---|---|---|---|---|
| `.gitignore` | (none) | 281 B | 22 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `CODEOWNERS` | (none) | 324 B | 9 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `CONTRIBUTING.md` | .md | 1,766 B | 38 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `Cargo.lock` | .lock | 1,163 B | Hash: e91e01651f4e... | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `Cargo.toml` | .toml | 489 B | 30 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `Ind_OS_Development_Bible_v1.0.0.0.md` | .md | 188,206 B | 2301 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `Makefile` | (none) | 2,734 B | 60 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `README.md` | .md | 144 B | 5 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `audit_reports/REPOSITORY_AUDIT_BASELINE.md` | .md | 5,857 B | 103 lines | untracked | Bible §8 | **RETAIN** | Required repository asset |
| `ci/check_commit_msg.py` | .py | 1,312 B | 40 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/check_unsafe_budget.py` | .py | 3,237 B | 77 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/check_zero_ambient_authority.py` | .py | 1,641 B | 47 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/cold_boot_matrix.py` | .py | 4,490 B | 117 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/golden_log_comparator.py` | .py | 4,092 B | 121 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/run_qemu_test.py` | .py | 7,357 B | 193 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/test_corrupt_boot.py` | .py | 4,338 B | 113 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/verify_dual_granule.py` | .py | 9,098 B | 209 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/verify_dual_granule_qemu.py` | .py | 10,135 B | 266 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/verify_g2.py` | .py | 8,887 B | 192 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/verify_g4.py` | .py | 8,200 B | 173 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `ci/verify_g5.py` | .py | 6,510 B | 153 lines | tracked | Rule N-03 / REQ-QA-* | **RETAIN** | Automated continuous integration and verification harness. |
| `docs/DECISIONS/ADR-001-binary-format.md` | .md | 3,872 B | 52 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/ADR-004-tls-crypto-posture.md` | .md | 3,164 B | 45 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/DEC-001-founder-reasoning.md` | .md | 2,465 B | 36 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/PEN-013-android-app-compatibility.md` | .md | 5,391 B | 64 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/gate-G1-dec001-review.md` | .md | 1,752 B | 19 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/gate-G2-dec001-review.md` | .md | 2,446 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/gate-G2-def002-review.md` | .md | 2,048 B | 30 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/gate-G3-dec001-review.md` | .md | 2,267 B | 41 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/gate-G9-dec001-review.md` | .md | 1,701 B | 23 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/DECISIONS/register.md` | .md | 5,456 B | 60 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/RFC/RFC-INDOS-2026-001.md` | .md | 3,154 B | 43 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/16KB_MEMORY_ARCHITECTURE.md` | .md | 9,943 B | 171 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/16KB_MIGRATION_IMPLEMENTATION_PLAN.md` | .md | 10,488 B | 161 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/AIS_MEMORY_POLICY.md` | .md | 10,651 B | 153 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/DUAL_GRANULE_FEASIBILITY.md` | .md | 10,503 B | 192 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/MMIO_16KB_COMPATIBILITY_AUDIT.md` | .md | 10,152 B | 108 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ab-update-hardware-spec.md` | .md | 2,049 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/accessibility-spec.md` | .md | 2,098 B | 64 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/adversarial-self-review-report.md` | .md | 4,757 B | 66 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ais-intent-quality-spec.md` | .md | 2,020 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ais-model-runtime-sandbox-spec.md` | .md | 4,687 B | 93 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ais-red-team-spec.md` | .md | 2,229 B | 50 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ais-thermal-throttling-spec.md` | .md | 1,683 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/anomaly-sentinels-v1-spec.md` | .md | 2,748 B | 64 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/app-framework-extensions-spec.md` | .md | 6,003 B | 113 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/app-framework-spec.md` | .md | 2,027 B | 57 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/audio-codec-spec.md` | .md | 1,809 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/audio-pcm-spec.md` | .md | 1,788 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/audit-log-spec.md` | .md | 8,758 B | 147 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/battery-fuel-gauge-spec.md` | .md | 2,103 B | 39 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/beta-cohort-telemetry-spec.md` | .md | 1,532 B | 22 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/bluetooth-hci-spec.md` | .md | 1,739 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/boot-chain-proof-spec.md` | .md | 1,448 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/boot-spec.md` | .md | 3,467 B | 79 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/capability-delegation-revocation-spec.md` | .md | 7,435 B | 109 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/capability-ipc-spec.md` | .md | 5,547 B | 101 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/capability-tokens-spec.md` | .md | 5,356 B | 86 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/cold-boot-animation-spec.md` | .md | 3,145 B | 40 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/cold-boot-stability-spec.md` | .md | 3,673 B | 72 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/compositor-120hz-opt-spec.md` | .md | 1,569 B | 41 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/compositor-spec.md` | .md | 1,768 B | 24 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/connectivity-media-suite-spec.md` | .md | 1,779 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/consent-broker-spec.md` | .md | 7,307 B | 119 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/consent-broker-v2-spec.md` | .md | 2,764 B | 65 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/core-apps-spec.md` | .md | 2,158 B | 54 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/core-libraries-spec.md` | .md | 3,396 B | 79 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/cpu-software-rendering-spec.md` | .md | 2,013 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/def-001-002-sunset-review.md` | .md | 3,206 B | 48 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/developer-experience-spec.md` | .md | 2,193 B | 50 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/developer-os-packaging-spec.md` | .md | 3,376 B | 65 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/device-evidence-pack-spec.md` | .md | 1,560 B | 44 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/device-manager-hotplug-spec.md` | .md | 4,114 B | 76 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/display-panel-spec.md` | .md | 1,898 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/driver-framework-spec.md` | .md | 7,463 B | 99 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/endurance-soak-spec.md` | .md | 2,248 B | 42 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/explanation-engine-v1-spec.md` | .md | 2,583 B | 55 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/external-security-audit-spec.md` | .md | 1,400 B | 21 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/firmware-loader-spec.md` | .md | 1,716 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/formal-delegation-monotonicity-spec.md` | .md | 1,779 B | 24 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/formal-proofs-ci-spec.md` | .md | 1,436 B | 19 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/formal-revocation-soundness-spec.md` | .md | 1,435 B | 21 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/formal-spec-groundwork.md` | .md | 5,406 B | 90 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/g5-userspace-hardware-spec.md` | .md | 2,316 B | 46 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/g9-5-acceptance-pack-spec.md` | .md | 2,094 B | 47 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/g9-acceptance-pack-spec.md` | .md | 3,329 B | 60 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/gate-g10-acceptance-pack-spec.md` | .md | 1,881 B | 20 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hal-interface.md` | .md | 6,961 B | 163 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hardware-compatibility-matrix-v1.md` | .md | 3,164 B | 35 lines | tracked | REQ-HAL-103 | **REDUNDANT — CONFIRMED** | Duplicate symlink to hardware-compatibility-matrix.md. |
| `docs/architecture/hardware-compatibility-matrix.md` | .md | 3,164 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hardware-intent-pipeline-spec.md` | .md | 1,896 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hardware-kernel-core-spec.md` | .md | 1,509 B | 38 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hardware-lab-prep-spec.md` | .md | 1,632 B | 40 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/hw-matrix-spec.md` | .md | 2,090 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/indfs-design-spec.md` | .md | 9,507 B | 188 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/init-service-spec.md` | .md | 5,693 B | 144 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/input-shell-pipeline-spec.md` | .md | 2,144 B | 38 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/integration-suite-v2-spec.md` | .md | 3,542 B | 46 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/integration-test-suite-spec.md` | .md | 2,267 B | 38 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/intent-broker-spec.md` | .md | 4,450 B | 82 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/intent-ui-spec.md` | .md | 2,315 B | 63 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/interactive-touch-shell-spec.md` | .md | 2,193 B | 54 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/interrupt-spec.md` | .md | 3,318 B | 66 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/invariants-register.md` | .md | 2,245 B | 25 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ipc-core-spec.md` | .md | 6,139 B | 105 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/kernel-ai-feedback-loop-spec.md` | .md | 3,031 B | 63 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/kernel-telemetry-spec.md` | .md | 4,852 B | 88 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/key-ceremony-spec.md` | .md | 1,544 B | 27 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/leak-sentinel-spec.md` | .md | 2,994 B | 58 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/logging-diagnostics-spec.md` | .md | 2,636 B | 60 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/memory-pressure-oom-spec.md` | .md | 6,188 B | 96 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/memory-spec.md` | .md | 4,583 B | 66 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/net-interop-spec.md` | .md | 2,252 B | 42 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/network-stack-core-spec.md` | .md | 3,107 B | 58 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/object-model-spec.md` | .md | 5,991 B | 98 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/on-device-ais-arm64-spec.md` | .md | 1,649 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/perf-budget-spec.md` | .md | 1,704 B | 41 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/perf-profile-hotspots-spec.md` | .md | 1,868 B | 51 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/personal-memory-store-spec.md` | .md | 4,748 B | 92 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/phase-3-security-spine-roadmap.md` | .md | 10,009 B | 100 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/pmic-spmi-spec.md` | .md | 1,703 B | 36 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/policy-engine-spec.md` | .md | 7,452 B | 115 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/policy-engine-v2-spec.md` | .md | 4,594 B | 89 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/power-domains-spec.md` | .md | 1,919 B | 38 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/proactive-ui-spec.md` | .md | 2,137 B | 59 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/production-ops-update-spec.md` | .md | 1,451 B | 19 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/public-governance-transition-plan.md` | .md | 1,232 B | 17 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/qemu-boot-path-spike.md` | .md | 2,707 B | 40 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/recovery-retest-spec.md` | .md | 2,117 B | 36 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/redteam-adversarial-campaign-spec.md` | .md | 1,664 B | 21 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/reference-drivers-spec.md` | .md | 5,962 B | 91 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sbom-phase7.md` | .md | 2,982 B | 43 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sbom-phase8.md` | .md | 1,280 B | 26 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sbom-phase9.md` | .md | 1,678 B | 29 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/scheduler-spec.md` | .md | 3,058 B | 57 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sensor-als-prox-spec.md` | .md | 1,745 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sensor-hub-spec.md` | .md | 1,971 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sensor-imu-spec.md` | .md | 1,603 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/sensor-mag-spec.md` | .md | 1,659 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/settings-consent-store-spec.md` | .md | 2,118 B | 53 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/settings-power-hardware-spec.md` | .md | 2,066 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/shell-architecture-spec.md` | .md | 3,189 B | 57 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/shell-hardware-spec.md` | .md | 2,439 B | 44 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/shell-v2-spec.md` | .md | 1,395 B | 22 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/smp-core-spec.md` | .md | 5,842 B | 83 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/storage-throughput-opt-spec.md` | .md | 1,605 B | 43 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/stress-soak-spec.md` | .md | 5,489 B | 79 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/system-services-ufs-spec.md` | .md | 1,717 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/thermal-management-spec.md` | .md | 2,159 B | 39 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/tls-integration-spec.md` | .md | 2,123 B | 49 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/touch-controller-spec.md` | .md | 2,042 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/touch-input-latency-spec.md` | .md | 1,753 B | 44 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ufs-driver-spec.md` | .md | 1,255 B | 37 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ufs-power-loss-resilience-spec.md` | .md | 2,325 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ui-polish-spec.md` | .md | 1,309 B | 34 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/update-service-spec.md` | .md | 2,109 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/usb-dwc3-spec.md` | .md | 1,840 B | 36 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/usb-role-cdc-spec.md` | .md | 1,943 B | 35 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/ux-validation-spec.md` | .md | 2,033 B | 51 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/vfs-core-spec.md` | .md | 9,406 B | 122 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/architecture/wifi-wcn3990-spec.md` | .md | 1,546 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/audits/ARM64_PAGE_GRANULE_FEASIBILITY.md` | .md | 9,330 B | 140 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/BIBLE_PEN013_RECONCILIATION_RECORD.md` | .md | 7,367 B | 46 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/CI_AND_EVIDENCE_INTEGRITY.md` | .md | 4,498 B | 75 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/G10_EVIDENCE_MATRIX.md` | .md | 6,737 B | 63 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/KERNEL_EXECUTION_INTEGRITY.md` | .md | 7,856 B | 132 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/MOCK_AND_PLACEHOLDER_REGISTER.md` | .md | 12,322 B | 82 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/PEN013_GOVERNANCE_VERIFICATION_REPORT.md` | .md | 7,394 B | 140 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/PEN_013_AND_SP00_GOVERNANCE_REVIEW.md` | .md | 9,251 B | 117 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/POST_RESTORATION_VERIFICATION.md` | .md | 7,447 B | 141 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/REPOSITORY_INTEGRITY_BASELINE.md` | .md | 10,038 B | 144 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/SPRINT_CLASSIFICATION_CORRECTION.md` | .md | 30,540 B | 259 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/UPDATED_SPRINT_AUTHORIZATION_STATUS.md` | .md | 8,678 B | 102 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/audits/UPDATED_SPRINT_STATUS.md` | .md | 9,868 B | 104 lines | tracked | Governance / Audit Trail | **HISTORICAL — PRESERVE** | Forensic audit history from Nov 1 documenting initial mock discoveries. |
| `docs/engineering/key-compromise-playbook.md` | .md | 1,354 B | 32 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/engineering/licensing-and-sbom.md` | .md | 1,477 B | 30 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/engineering/unsafe-budget.md` | .md | 4,214 B | 40 lines | tracked | Bible §0..§27 | **RETAIN** | Approved architectural, decision, or engineering specification. |
| `docs/evidence/DEF-MMU-001-bootstrap-remediation.log` | .log | 40,354 B | 498 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/DEF-MMU-002-mmudiag-qemu.log` | .log | 1,391 B | 32 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/DEF-MMU-002-qemu-metadata.json` | .json | 2,013 B | 48 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/DEF-MMU-002-qemu-reproducible.log` | .log | 176,294 B | 2146 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/DEF-MMU-002-qemu-smp2.log` | .log | 176,819 B | 2152 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/G9/build-provenance.md` | .md | 601 B | 10 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/G9/docs-diff-phase9.md` | .md | 2,045 B | 52 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/G9/dod-test-logs.md` | .md | 2,422 B | 43 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/G9/gate-g9-signatures.md` | .md | 1,126 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/G9/manifest.json` | .json | 1,823 B | 72 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/GATE-G1-AUDIT.md` | .md | 5,380 B | 49 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/GATE-G1-INTEGRITY-REPORT.md` | .md | 11,771 B | 167 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/GATE-G2-AUDIT.md` | .md | 5,559 B | 53 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/GATE-G3-AUDIT.md` | .md | 5,249 B | 58 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md` | .md | 11,098 B | 169 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-55-manifest.json` | .json | 660 B | 8 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-56-manifest.json` | .json | 544 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-57-manifest.json` | .json | 539 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-58-manifest.json` | .json | 542 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-59-manifest.json` | .json | 540 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/SP-60-manifest.json` | .json | 738 B | 9 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/boot-time-budget.md` | .md | 4,133 B | 63 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/cold-boot-animation-validation.md` | .md | 1,823 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g10-audit-report.md` | .md | 1,680 B | 20 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Falsely certifies Gate G10 passed & ratified using synthetic hashes. |
| `docs/evidence/gate-g4-audit-report.md` | .md | 4,617 B | 65 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g5-audit-report.md` | .md | 5,349 B | 69 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g6-audit-report.md` | .md | 10,249 B | 118 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g7-audit-report.md` | .md | 7,291 B | 91 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g8-audit-report.md` | .md | 5,309 B | 60 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g9-5-audit-report.md` | .md | 1,708 B | 31 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/gate-g9-audit-report.md` | .md | 7,665 B | 64 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/golden-boot-g5.log` | .log | 61,724 B | 766 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/golden-boot-g6.log` | .log | 101,509 B | 1271 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/golden-boot-g7.log` | .log | 84,805 B | 1013 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/golden-boot-g8.log` | .log | 99,453 B | 1179 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/golden-boot-g9.log` | .log | 164,197 B | 1890 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/ipc-latency-baseline.md` | .md | 3,243 B | 50 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/performance-baselines-sp31.md` | .md | 3,636 B | 58 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/ACCEPTANCE-REPORT.md` | .md | 14,436 B | 192 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/build-metadata.json` | .json | 915 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/failure-handling.log` | .log | 2,767 B | 42 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/filesystem-persistence.log` | .log | 24,932 B | 295 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/interactive-shell.log` | .log | 852 B | 9 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/qemu-boot-pid1.log` | .log | 61,957 B | 768 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/service-lifecycle.log` | .log | 1,067 B | 10 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/runtime-acceptance/settings-consent.log` | .log | 852 B | 9 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sbom-phase7.json` | .json | 1,774 B | 69 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sbom-phase8.json` | .json | 2,131 B | 81 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sbom-phase9.json` | .json | 2,486 B | 93 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/scheduler-latency-baseline.md` | .md | 2,566 B | 49 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp41-runtime.log` | .log | 64,409 B | 804 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp42-runtime.log` | .log | 70,337 B | 880 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp43-runtime.log` | .log | 72,988 B | 913 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp44-runtime.log` | .log | 76,782 B | 962 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp45-runtime.log` | .log | 80,311 B | 1008 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp46-runtime.log` | .log | 83,878 B | 1052 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp47-feedback-manifest.json` | .json | 618 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp47-runtime.log` | .log | 87,609 B | 1098 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp48-runtime.log` | .log | 91,456 B | 1147 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp48-sentinel-manifest.json` | .json | 545 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp49-quality-manifest.json` | .json | 760 B | 22 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp49-runtime.log` | .log | 95,283 B | 1194 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp50-runtime.log` | .log | 101,509 B | 1271 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp51-runtime.log` | .log | 105,024 B | 1314 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp52-runtime.log` | .log | 109,009 B | 1363 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp53-runtime.log` | .log | 111,617 B | 1394 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp54-runtime.log` | .log | 115,309 B | 1437 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp55-runtime.log` | .log | 118,042 B | 1470 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp56-runtime.log` | .log | 120,200 B | 1495 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp57-runtime.log` | .log | 123,055 B | 1528 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp58-runtime.log` | .log | 126,492 B | 1567 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp59-runtime.log` | .log | 129,301 B | 1598 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp60-runtime.log` | .log | 132,256 B | 1631 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp61-runtime.log` | .log | 134,911 B | 1664 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp62-runtime.log` | .log | 137,986 B | 1699 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `docs/evidence/sp63-runtime.log` | .log | 145,823 B | 1789 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_01.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_02.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_03.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_04.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_05.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_06.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_07.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_08.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_09.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_10.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_11.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_12.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_13.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_14.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_15.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_16.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_17.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_18.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_19.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/boot_20.log` | .log | 3,418 B | 56 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/cold_boots/summary.json` | .json | 310 B | 15 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/corrupt_bin_test.log` | .log | 0 B | 0 lines | tracked | SP-09 | **POTENTIALLY REDUNDANT** | 0-byte log artifact. |
| `evidence/G1/corrupt_dtb_test.log` | .log | 148 B | 2 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/corrupt_rejection_report.json` | .json | 113 B | 5 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/manifest.json` | .json | 1,290 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G1/manifest_original.json` | .json | 1,290 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G2/manifest.json` | .json | 2,241 B | 53 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G3/manifest.json` | .json | 2,971 B | 79 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G4/manifest.json` | .json | 1,585 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G4/test_result.json` | .json | 683 B | 17 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G5/manifest.json` | .json | 2,520 B | 73 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G6/manifest.json` | .json | 2,918 B | 81 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G7/manifest.json` | .json | 1,392 B | 15 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/G8/manifest.json` | .json | 1,499 B | 16 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-00/manifest.json` | .json | 79,399 B | 749 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-01/manifest.json` | .json | 642 B | 13 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-02/manifest.json` | .json | 724 B | 14 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-03/manifest.json` | .json | 471 B | 12 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-04/boot_test.log` | .log | 505 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-04/manifest.json` | .json | 1,580 B | 27 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-04/serial.log` | .log | 62,117 B | 770 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-04/test_result.json` | .json | 539 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-05/boot_test.log` | .log | 1,005 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-05/manifest.json` | .json | 1,775 B | 38 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-05/serial.log` | .log | 61,952 B | 768 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-05/test_result.json` | .json | 539 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-06/boot_test.log` | .log | 1,703 B | 31 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-06/manifest.json` | .json | 1,307 B | 30 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-06/serial.log` | .log | 61,952 B | 768 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-06/test_result.json` | .json | 539 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-07/boot_test.log` | .log | 2,155 B | 37 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-07/manifest.json` | .json | 1,297 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-07/serial.log` | .log | 61,952 B | 768 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-07/test_result.json` | .json | 539 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-08/manifest.json` | .json | 1,554 B | 35 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-08/serial.log` | .log | 61,953 B | 768 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-08/test_result.json` | .json | 539 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-09/manifest.json` | .json | 1,288 B | 22 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-10/boot.log` | .log | 4,640 B | 73 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-10/manifest.json` | .json | 1,147 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-11/boot.log` | .log | 5,712 B | 90 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-11/manifest.json` | .json | 1,937 B | 36 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-12/manifest.json` | .json | 1,914 B | 35 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-13/manifest.json` | .json | 2,127 B | 66 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-14/manifest.json` | .json | 1,537 B | 38 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-15/manifest.json` | .json | 1,287 B | 30 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-16/manifest.json` | .json | 1,847 B | 46 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-17/manifest.json` | .json | 1,653 B | 41 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-18/manifest.json` | .json | 1,711 B | 41 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-18/serial.log` | .log | 44,516 B | 558 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-18/test_result.json` | .json | 580 B | 11 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-19/manifest.json` | .json | 2,196 B | 44 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-19/serial.log` | .log | 10,303 B | 167 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-20/manifest.json` | .json | 1,540 B | 42 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-21/manifest.json` | .json | 1,578 B | 42 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-22/manifest.json` | .json | 1,548 B | 36 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-24/manifest.json` | .json | 2,055 B | 54 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-25/manifest.json` | .json | 1,354 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-26/manifest.json` | .json | 1,335 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-27/manifest.json` | .json | 1,248 B | 17 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-28/manifest.json` | .json | 1,019 B | 16 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-29/manifest.json` | .json | 726 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-30/manifest.json` | .json | 721 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-31/manifest.json` | .json | 1,420 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-31/test_result.json` | .json | 602 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-32/manifest.json` | .json | 1,412 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-32/test_result.json` | .json | 576 B | 18 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-33/manifest.json` | .json | 1,342 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-33/test_result.json` | .json | 388 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-34/manifest.json` | .json | 1,541 B | 27 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-34/test_result.json` | .json | 375 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-35/manifest.json` | .json | 1,570 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-35/test_result.json` | .json | 368 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-36/manifest.json` | .json | 1,516 B | 27 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-36/test_result.json` | .json | 372 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-37/manifest.json` | .json | 1,433 B | 26 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-37/test_result.json` | .json | 374 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-38/manifest.json` | .json | 1,378 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-38/test_result.json` | .json | 362 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-39/manifest.json` | .json | 1,658 B | 29 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-40/manifest.json` | .json | 1,015 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-41/manifest.json` | .json | 1,862 B | 31 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-42/manifest.json` | .json | 1,235 B | 25 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-43/manifest.json` | .json | 1,148 B | 24 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-44/manifest.json` | .json | 1,059 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-45/manifest.json` | .json | 1,073 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-46/manifest.json` | .json | 1,075 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-47/manifest.json` | .json | 1,062 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-48/manifest.json` | .json | 1,056 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-49/manifest.json` | .json | 1,049 B | 23 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-50/manifest.json` | .json | 1,110 B | 24 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-50/runtime-manifest.json` | .json | 513 B | 14 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-51/manifest.json` | .json | 1,720 B | 27 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-51/runtime-manifest.json` | .json | 519 B | 14 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-52/manifest.json` | .json | 1,040 B | 20 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-52/runtime-manifest.json` | .json | 500 B | 14 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-53/acceptance_manifest.json` | .json | 226 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-53/manifest.json` | .json | 1,004 B | 20 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-54/acceptance_manifest.json` | .json | 225 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-54/manifest.json` | .json | 934 B | 19 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-55/acceptance_manifest.json` | .json | 236 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-56/acceptance_manifest.json` | .json | 227 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-57/acceptance_manifest.json` | .json | 248 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-58/acceptance_manifest.json` | .json | 248 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-59/acceptance_manifest.json` | .json | 237 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/SP-60/acceptance_manifest.json` | .json | 248 B | 7 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `evidence/hardware/manifest.json` | .json | 3,534 B | 66 lines | tracked | Rule N-02 / §17 | **HISTORICAL — PRESERVE** | Milestone evidence pack artifact. |
| `kernel/.cargo/config.toml` | .toml | 277 B | 12 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/Cargo.lock` | .lock | 148 B | Hash: 88163f1b45af... | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/Cargo.toml` | .toml | 456 B | 22 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/README.md` | .md | 1,702 B | 38 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/build.rs` | .rs | 1,231 B | 36 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/linker.ld` | .ld | 1,658 B | 79 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/linker_hanoip.ld` | .ld | 1,645 B | 80 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/rust-toolchain.toml` | .toml | 134 B | 5 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/boot.s` | .s | 3,452 B | 125 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/cpu.rs` | .rs | 10,363 B | 320 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/errata.rs` | .rs | 4,248 B | 98 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/exceptions.s` | .s | 6,629 B | 254 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/mod.rs` | .rs | 3,687 B | 96 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/aarch64/user_trap.s` | .s | 15,840 B | 692 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/arch/mod.rs` | .rs | 154 B | 7 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/audit/entry.rs` | .rs | 1,909 B | 62 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/audit/log.rs` | .rs | 6,866 B | 215 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/audit/mod.rs` | .rs | 489 B | 16 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/audit/sha256.rs` | .rs | 5,207 B | 147 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/audit/tests.rs` | .rs | 12,299 B | 264 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/bin/mmudiag.rs` | .rs | 9,467 B | 228 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/capability/mod.rs` | .rs | 882 B | 23 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/capability/namespace.rs` | .rs | 16,955 B | 466 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/capability/rights.rs` | .rs | 1,415 B | 41 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/capability/table.rs` | .rs | 15,064 B | 426 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/capability/tests.rs` | .rs | 31,333 B | 733 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/consent/broker.rs` | .rs | 9,747 B | 303 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/consent/mod.rs` | .rs | 569 B | 16 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/consent/record.rs` | .rs | 1,818 B | 66 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/consent/surface.rs` | .rs | 2,368 B | 67 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/consent/tests.rs` | .rs | 7,854 B | 180 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/console.rs` | .rs | 1,230 B | 47 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/device_manager.rs` | .rs | 7,028 B | 225 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/dma_broker.rs` | .rs | 6,596 B | 192 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/irq_broker.rs` | .rs | 6,037 B | 180 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/mod.rs` | .rs | 1,067 B | 25 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/protocol.rs` | .rs | 3,445 B | 125 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/reference/framebuffer.rs` | .rs | 2,059 B | 62 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/reference/input.rs` | .rs | 3,740 B | 129 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/reference/mod.rs` | .rs | 442 B | 12 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/reference/virtio_blk.rs` | .rs | 5,128 B | 142 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/driver_framework/reference/virtio_net.rs` | .rs | 3,694 B | 112 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/drivers/gicv2.rs` | .rs | 5,578 B | 168 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/drivers/mod.rs` | .rs | 201 B | 9 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/drivers/pl011.rs` | .rs | 5,187 B | 180 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/drivers/timer.rs` | .rs | 2,572 B | 78 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ds/intrusive_list.rs` | .rs | 3,438 B | 138 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ds/mod.rs` | .rs | 138 B | 5 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/block.rs` | .rs | 2,677 B | 70 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/crc32.rs` | .rs | 1,043 B | 41 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/fsck.rs` | .rs | 5,953 B | 140 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/indfs.rs` | .rs | 17,763 B | 472 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/journal.rs` | .rs | 5,697 B | 172 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/mod.rs` | .rs | 468 B | 16 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/fs/tmpfs.rs` | .rs | 6,343 B | 201 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/mod.rs` | .rs | 7,798 B | 224 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/hanoip.rs` | .rs | 5,102 B | 200 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/hanoip_display.rs` | .rs | 20,816 B | 476 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/mod.rs` | .rs | 275 B | 9 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/qcom_watchdog.rs` | .rs | 3,787 B | 92 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/qemu_virt.rs` | .rs | 11,113 B | 377 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/platform/touch_controller_core.rs` | .rs | 10,137 B | 287 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/hal/traits.rs` | .rs | 3,336 B | 82 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/interrupts/mod.rs` | .rs | 4,785 B | 159 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ipc/endpoint.rs` | .rs | 13,546 B | 417 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ipc/mod.rs` | .rs | 1,001 B | 26 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ipc/notification.rs` | .rs | 5,727 B | 169 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/ipc/tests.rs` | .rs | 10,584 B | 249 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/loader/indbin.rs` | .rs | 15,393 B | 389 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/loader/mod.rs` | .rs | 577 B | 13 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/logger.rs` | .rs | 2,859 B | 102 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/main.rs` | .rs | 7,760 B | 199 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/address_space.rs` | .rs | 10,522 B | 260 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/asid.rs` | .rs | 5,007 B | 152 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/dtb.rs` | .rs | 5,702 B | 142 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/frame.rs` | .rs | 5,371 B | 171 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/heap.rs` | .rs | 7,460 B | 226 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/mmu_tests.rs` | .rs | 23,280 B | 537 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/mod.rs` | .rs | 3,879 B | 105 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/oom.rs` | .rs | 7,832 B | 229 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/page_table.rs` | .rs | 48,753 B | 1240 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/pressure.rs` | .rs | 4,982 B | 147 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/mm/slab.rs` | .rs | 12,388 B | 361 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/object/id.rs` | .rs | 1,460 B | 50 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/object/mod.rs` | .rs | 764 B | 23 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/object/table.rs` | .rs | 9,216 B | 299 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/object/types.rs` | .rs | 2,924 B | 124 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/panic.rs` | .rs | 4,455 B | 130 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/policy/engine.rs` | .rs | 9,268 B | 236 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/policy/mod.rs` | .rs | 638 B | 16 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/policy/rule.rs` | .rs | 9,300 B | 303 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/policy/tests.rs` | .rs | 13,540 B | 304 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/redteam/attacks.rs` | .rs | 5,433 B | 140 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/redteam/mod.rs` | .rs | 226 B | 6 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/smp/core.rs` | .rs | 3,893 B | 134 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/smp/ipi.rs` | .rs | 5,504 B | 169 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/smp/mod.rs` | .rs | 912 B | 26 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/smp/runqueue.rs` | .rs | 3,963 B | 137 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/sync/mod.rs` | .rs | 100 B | 5 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/sync/spinlock.rs` | .rs | 3,531 B | 125 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/syscall/mod.rs` | .rs | 13,000 B | 355 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/task/manager.rs` | .rs | 8,195 B | 258 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/task/mod.rs` | .rs | 4,896 B | 143 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/task/process.rs` | .rs | 3,842 B | 122 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/task/scheduler.rs` | .rs | 8,808 B | 255 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/telemetry/event.rs` | .rs | 1,714 B | 59 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/telemetry/mod.rs` | .rs | 1,512 B | 44 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/telemetry/ring_buffer.rs` | .rs | 3,145 B | 104 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/userspace/core_libs.rs` | .rs | 3,031 B | 122 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/devmgr.rs` | .rs | 10,027 B | 375 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/devx.rs` | .rs | 2,090 B | 78 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/init.rs` | .rs | 11,345 B | 384 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/logd.rs` | .rs | 6,057 B | 225 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/mod.rs` | .rs | 2,073 B | 57 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/qa.rs` | .rs | 5,652 B | 171 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/quality.rs` | .rs | 2,770 B | 77 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/runtime.rs` | .rs | 8,892 B | 225 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/shell.rs` | .rs | 8,513 B | 256 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/userspace/store.rs` | .rs | 6,560 B | 207 lines | tracked | Bible §6.1 / REQ-USE-201..206 | **REDUNDANT — CONFIRMED** | In-kernel duplicate of userspace/ standalone crates; contradicts microkernel architecture. |
| `kernel/src/verification.rs` | .rs | 200,069 B | 3638 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/core.rs` | .rs | 9,993 B | 289 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/file.rs` | .rs | 2,450 B | 72 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/mod.rs` | .rs | 573 B | 18 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/mount.rs` | .rs | 3,142 B | 113 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/path.rs` | .rs | 2,761 B | 84 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `kernel/src/vfs/vnode.rs` | .rs | 2,602 B | 95 lines | tracked | Bible §6 / §8 / REQ-KRN-* | **RETAIN** | Core microkernel architecture and drivers. |
| `rust-toolchain.toml` | .toml | 575 B | 22 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `simulator/app.js` | .js | 53,622 B | 1194 lines | tracked | Dev Tooling | **REQUIRES FOUNDER DECISION** | Virtual device simulator containing 561 synthetic boot log stages. |
| `simulator/boot_data.js` | .js | 239,834 B | 1 lines | tracked | Dev Tooling | **REQUIRES FOUNDER DECISION** | Virtual device simulator containing 561 synthetic boot log stages. |
| `simulator/boot_stages.json` | .json | 264,755 B | 5281 lines | tracked | Dev Tooling | **REQUIRES FOUNDER DECISION** | Virtual device simulator containing 561 synthetic boot log stages. |
| `simulator/index.html` | .html | 21,560 B | 415 lines | tracked | Dev Tooling | **REQUIRES FOUNDER DECISION** | Virtual device simulator containing 561 synthetic boot log stages. |
| `simulator/style.css` | .css | 29,988 B | 1551 lines | tracked | Dev Tooling | **REQUIRES FOUNDER DECISION** | Virtual device simulator containing 561 synthetic boot log stages. |
| `tools/Containerfile` | (none) | 1,376 B | 43 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/bootstrap.sh` | .sh | 1,794 B | 50 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/convert_fw.rs` | .rs | 17,904 B | 425 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/extract_stock_ground_truth.sh` | .sh | 3,054 B | 58 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/flash_moto_g60.sh` | .sh | 7,044 B | 178 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/hanoip.dts` | .dts | 487,327 B | 14729 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/clk-rcg.h` | .h | 5,525 B | 217 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/clk-rcg2.c` | .c | 46,475 B | 1861 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/gcc-sm7150.c` | .c | 80,015 B | 3043 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/geni-se.h` | .h | 18,184 B | 601 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/pinctrl-sm7150.c` | .c | 36,590 B | 1270 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/qcom-geni-se.c` | .c | 52,421 B | 1705 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/hanoip_assets/linux_ref/spi-geni-qcom.c` | .c | 37,699 B | 1342 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3.c` | .c | 30,691 B | 1197 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3.h` | .h | 35,957 B | 1271 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3_ic.c` | .c | 31,318 B | 1201 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3_qcom.c` | .c | 24,861 B | 927 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3_spi.c` | .c | 16,008 B | 625 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/ilitek_driver/ilitek_v3_touch.c` | .c | 43,439 B | 1482 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/kernel_inventory.rs` | .rs | 1,811 B | 61 lines | untracked | Tooling | **REQUIRES FOUNDER DECISION** | Untracked scratch script for kernel keyword scanning. |
| `tools/launch_simulator.sh` | .sh | 684 B | 21 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/package_boot_image.py` | .py | 14,956 B | 360 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/package_developer_os.sh` | .sh | 3,270 B | 88 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/qemu-run.sh` | .sh | 5,120 B | 186 lines | tracked | SP-01 / Tooling | **REDUNDANT — CONFIRMED** | Duplicate symlink to run_qemu.sh. |
| `tools/run_qemu.sh` | .sh | 5,120 B | 186 lines | tracked | Bible §8 | **RETAIN** | Required repository asset |
| `tools/test_firmware.rs` | .rs | 121,399 B | 2884 lines | tracked | N/A (Broken) | **REDUNDANT — CONFIRMED** | Imports non-existent kernel/src/hal/touch/ modules purged in commit efe308b; does not compile. |
| `userspace/ais/Cargo.toml` | .toml | 451 B | 20 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/README.md` | .md | 1,148 B | 15 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/arm64_runtime.rs` | .rs | 2,860 B | 99 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/consent.rs` | .rs | 10,105 B | 322 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/explain.rs` | .rs | 3,682 B | 115 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/feedback.rs` | .rs | 2,496 B | 87 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/intent.rs` | .rs | 3,493 B | 117 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/intent_hw.rs` | .rs | 3,730 B | 118 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/lib.rs` | .rs | 2,685 B | 62 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/loader.rs` | .rs | 1,685 B | 52 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/main.rs` | .rs | 645 B | 29 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/memory.rs` | .rs | 8,116 B | 261 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/policy.rs` | .rs | 4,691 B | 164 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/profile.rs` | .rs | 1,890 B | 49 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/quality.rs` | .rs | 1,738 B | 60 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/redteam.rs` | .rs | 2,737 B | 81 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/sandbox.rs` | .rs | 4,010 B | 130 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/schema.rs` | .rs | 3,365 B | 113 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/sentinel.rs` | .rs | 3,649 B | 111 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/thermal_governor.rs` | .rs | 1,896 B | 66 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/ais/src/types.rs` | .rs | 1,570 B | 69 lines | tracked | REQ-AI-101..112 / §12 | **RETAIN — INCOMPLETE** | Phase 6 AI Subsystem early foundational runtime & profile manager. |
| `userspace/devmgr/Cargo.toml` | .toml | 365 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/README.md` | .md | 796 B | 12 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/bus.rs` | .rs | 2,539 B | 90 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/handout.rs` | .rs | 4,666 B | 194 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/lib.rs` | .rs | 616 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/main.rs` | .rs | 962 B | 35 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/types.rs` | .rs | 1,665 B | 78 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/devmgr/src/virtio.rs` | .rs | 4,553 B | 125 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/Cargo.toml` | .toml | 341 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/README.md` | .md | 650 B | 11 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/src/buffer.rs` | .rs | 3,618 B | 135 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/src/editor.rs` | .rs | 2,449 B | 82 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/src/lib.rs` | .rs | 353 B | 15 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/src/main.rs` | .rs | 636 B | 32 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/edit/src/types.rs` | .rs | 387 B | 21 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/Cargo.toml` | .toml | 372 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/cold_boot.rs` | .rs | 4,795 B | 173 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/endurance_soak.rs` | .rs | 2,780 B | 95 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/g10_audit.rs` | .rs | 4,007 B | 94 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded gate ratification engines faking criteria satisfaction. |
| `userspace/init/src/g5_hw.rs` | .rs | 4,589 B | 148 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/g9_5_audit.rs` | .rs | 2,572 B | 83 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded gate ratification engines faking criteria satisfaction. |
| `userspace/init/src/g9_audit.rs` | .rs | 2,812 B | 82 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded gate ratification engines faking criteria satisfaction. |
| `userspace/init/src/g9_pack.rs` | .rs | 3,705 B | 104 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/graph.rs` | .rs | 3,939 B | 129 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/hw_matrix.rs` | .rs | 4,075 B | 116 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/lib.rs` | .rs | 3,647 B | 102 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/logger.rs` | .rs | 1,659 B | 67 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/main.rs` | .rs | 693 B | 32 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/manifest.rs` | .rs | 2,977 B | 118 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/recovery_audit.rs` | .rs | 2,559 B | 90 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/init/src/supervisor.rs` | .rs | 3,943 B | 119 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/Cargo.toml` | .toml | 324 B | 14 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/README.md` | .md | 1,790 B | 47 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/src/alloc.rs` | .rs | 2,290 B | 80 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/src/collections.rs` | .rs | 5,509 B | 238 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/src/ipc.rs` | .rs | 4,996 B | 190 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/libindus/src/lib.rs` | .rs | 821 B | 21 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/Cargo.toml` | .toml | 360 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/README.md` | .md | 727 B | 11 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/bus.rs` | .rs | 1,851 B | 74 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/filter.rs` | .rs | 2,334 B | 76 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/lib.rs` | .rs | 577 B | 21 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/main.rs` | .rs | 1,044 B | 41 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/types.rs` | .rs | 1,934 B | 78 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/logd/src/why.rs` | .rs | 1,879 B | 72 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/net/Cargo.toml` | .toml | 410 B | 19 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/ceremony.rs` | .rs | 3,790 B | 121 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/dhcp.rs` | .rs | 3,444 B | 134 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/dns.rs` | .rs | 4,493 B | 147 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/ethernet.rs` | .rs | 1,604 B | 55 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/firewall.rs` | .rs | 3,752 B | 127 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/interop.rs` | .rs | 3,781 B | 129 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/ipv4.rs` | .rs | 3,716 B | 123 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/lib.rs` | .rs | 2,531 B | 79 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/main.rs` | .rs | 612 B | 32 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/sentinel.rs` | .rs | 5,724 B | 186 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/soak.rs` | .rs | 3,406 B | 91 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/socket.rs` | .rs | 6,457 B | 228 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/tcp.rs` | .rs | 6,725 B | 220 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/tls.rs` | .rs | 8,767 B | 288 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/types.rs` | .rs | 3,191 B | 140 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/udp.rs` | .rs | 1,497 B | 53 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/net/src/update.rs` | .rs | 5,339 B | 168 lines | tracked | REQ-KRN-110 / INV-NET-001..003 | **RETAIN — INCOMPLETE** | Phase 7 userspace network stack implementation (sockets, TCP/IP, TLS). |
| `userspace/shell/Cargo.toml` | .toml | 351 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/README.md` | .md | 788 B | 12 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/commands.rs` | .rs | 4,082 B | 115 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/lib.rs` | .rs | 1,061 B | 35 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/main.rs` | .rs | 667 B | 31 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/parser.rs` | .rs | 3,168 B | 106 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/pipeline.rs` | .rs | 1,904 B | 56 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/shell/src/types.rs` | .rs | 965 B | 44 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/Cargo.toml` | .toml | 352 B | 18 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/README.md` | .md | 737 B | 12 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/ab_update.rs` | .rs | 4,020 B | 145 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/consent.rs` | .rs | 4,782 B | 164 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/integrity.rs` | .rs | 2,128 B | 68 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/lib.rs` | .rs | 883 B | 29 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/main.rs` | .rs | 902 B | 34 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/types.rs` | .rs | 1,018 B | 45 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/store/src/ufs_mount.rs` | .rs | 2,306 B | 87 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/Cargo.toml` | .toml | 586 B | 24 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/README.md` | .md | 711 B | 11 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/src/journeys.rs` | .rs | 4,509 B | 96 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/src/lib.rs` | .rs | 390 B | 16 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/src/main.rs` | .rs | 579 B | 28 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/src/soak.rs` | .rs | 1,892 B | 70 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/testsuite/src/types.rs` | .rs | 618 B | 27 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/Cargo.toml` | .toml | 405 B | 19 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/accessibility.rs` | .rs | 4,643 B | 188 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/app_framework.rs` | .rs | 7,504 B | 238 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/app_framework_ext.rs` | .rs | 9,679 B | 312 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/beta_telemetry.rs` | .rs | 2,767 B | 99 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/boot_animation.rs` | .rs | 5,073 B | 144 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/clipboard.rs` | .rs | 17,418 B | 450 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/compositor.rs` | .rs | 6,581 B | 218 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/compositor_opt.rs` | .rs | 2,113 B | 76 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/core_apps.rs` | .rs | 3,207 B | 104 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/external_audit.rs` | .rs | 3,468 B | 75 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/formal_delegation.rs` | .rs | 3,889 B | 132 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/formal_proof_ci.rs` | .rs | 2,474 B | 76 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/formal_revocation.rs` | .rs | 3,057 B | 102 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/global_search.rs` | .rs | 17,158 B | 470 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/intent_registry.rs` | .rs | 16,298 B | 421 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/intent_ui.rs` | .rs | 5,430 B | 177 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/interactive_shell.rs` | .rs | 3,504 B | 127 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/lib.rs` | .rs | 9,265 B | 251 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/lock_screen.rs` | .rs | 20,711 B | 499 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/main.rs` | .rs | 181 B | 14 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/messages_core.rs` | .rs | 17,137 B | 482 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/messages_mms.rs` | .rs | 18,126 B | 537 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/messages_search.rs` | .rs | 24,531 B | 738 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/messages_suraksha.rs` | .rs | 17,482 B | 453 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/notification_center.rs` | .rs | 23,698 B | 604 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/notification_discipline.rs` | .rs | 17,880 B | 477 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/perf_budget.rs` | .rs | 2,506 B | 87 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/perf_profile.rs` | .rs | 2,806 B | 100 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/phone_audio.rs` | .rs | 16,608 B | 500 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/phone_call.rs` | .rs | 18,435 B | 515 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/phone_mgmt.rs` | .rs | 18,466 B | 520 lines | tracked | REQ-APP-MSG-* / REQ-APP-PHONE-* | **REQUIRES FOUNDER DECISION** | Phase 11 application stubs in UX crate; evaluate if valid draft or pre-purge leftover. |
| `userspace/ux/src/polish.rs` | .rs | 2,229 B | 81 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/proactive_ui.rs` | .rs | 4,282 B | 152 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/production_ops.rs` | .rs | 2,542 B | 86 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/quick_settings.rs` | .rs | 15,915 B | 428 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/recents.rs` | .rs | 16,809 B | 500 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/redteam_campaign.rs` | .rs | 5,285 B | 81 lines | tracked | Rule N-02 / Rule N-13 | **CONFLICTING** | Hardcoded mock audit/proof simulations faking Gate G10 criteria. |
| `userspace/ux/src/settings_power.rs` | .rs | 4,652 B | 162 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/share_sheet.rs` | .rs | 18,117 B | 546 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/shell_hw.rs` | .rs | 5,434 B | 189 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/shell_v2.rs` | .rs | 4,728 B | 157 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/storage_opt.rs` | .rs | 2,870 B | 101 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/touch_opt.rs` | .rs | 2,251 B | 82 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `userspace/ux/src/ux_validation.rs` | .rs | 2,200 B | 81 lines | tracked | Bible §8 / REQ-USE-* | **RETAIN** | Active userspace service/library component. |
| `wTe_Zgv5XZb_ZIi5r5QaKwlqnND19ViG_S6TQ4b35iWIyOQM85n_I57T5aPdUERVAw0lm59aKf7u577zDRnhZK6AN-ItnuBOtUAaYEdo2PKdhoh4GTtdJm53krYHySjBtDYlm27hTn00qxGZwxAYUjxsK4vofbz8_SVw34qgvU2xH3LgUwoojUMSG7gt17sF.jpeg` | .jpeg | 25,125 B | Hash: fc44dfd07785... | tracked | Unknown | **REQUIRES FOUNDER DECISION** | Unreferenced binary image file at root; origin unverified. |

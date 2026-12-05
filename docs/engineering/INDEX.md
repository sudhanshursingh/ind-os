# Ind OS Engineering Knowledge System — Master Index

- **Purpose:** Canonical first entry point for Antigravity and engineers to navigate the Ind OS codebase, architecture, hardware status, test suites, and reconciled development Bible using targeted context loading.
- **Scope:** Entire `/Users/dhan/IndOS` monorepo (IndK kernel, `userspace/` crates, Moto G60 `hanoip` platform HAL/drivers, QEMU `virt`, native UI/apps, tools, CI, evidence, and governance). Documentation-only index; preserves all OS principles (`DEC-001`–`DEC-004`, `Rule N-01`–`N-14`).
- **Last Updated:** `2026-12-06` (reconciled through git `HEAD` `72d24a6` plus Dec 5–6 working-tree additions)
- **Status:** `ACTIVE — CANONICAL ENTRY POINT`
- **Relevant References:**
  - [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`v1.1.1.1` historical/normative master specification — preserved unmodified)
  - [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md) (baseline gate/sprint audit through 2026-11-30)
  - [TASK_CONTEXT_TEMPLATE.md](file:///Users/dhan/IndOS/docs/engineering/TASK_CONTEXT_TEMPLATE.md) (mandatory task-routing workflow)

> [!IMPORTANT]
> This index and the files in `knowledge-map/` and `bible/` summarize and route into authoritative sources. **They never replace reading the actual source code before editing**, nor do they override frozen hardware acceptance artifacts. Where uncommitted working-tree changes exist alongside committed history, both states are explicitly labeled.

---

## 1. Three-Level Context Loading System (Mandatory for All Tasks)

Never read dozens of unrelated source files upfront. Always load context progressively across three bounded levels:

### Level 1 — Project Context *(Always Read First)*
Read only these three entry documents (~5 minutes) to classify any task, identify impacted layers, and verify current project constraints:
1. [INDEX.md](file:///Users/dhan/IndOS/docs/engineering/INDEX.md) *(this file)*
2. [SYSTEM_OVERVIEW.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/SYSTEM_OVERVIEW.md) — End-to-end layered architecture (Boot -> Kernel -> HAL/Drivers -> Storage -> Userspace/UI -> AIS).
3. Relevant sections of [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md) — Current technical direction, active P0/Sprint tracks, uncommitted vs committed work, and locked decisions.

### Level 2 — Subsystem Context *(Read Only Relevant Slices)*
Using [TASK_CONTEXT_TEMPLATE.md](file:///Users/dhan/IndOS/docs/engineering/TASK_CONTEXT_TEMPLATE.md), read **only** the targeted entries needed for the classified subsystem(s):
- [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md) — Locate exact primary files, symbol names, dependencies, tests, and implementation status.
- Relevant section(s) of [ARCHITECTURE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/ARCHITECTURE_MAP.md) — Understand subsystem internals and implemented vs planned boundaries.
- Relevant section(s) of [DEPENDENCY_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/DEPENDENCY_MAP.md) — Check upstream/downstream blast radius, lock ordering, and cross-granule/IPC boundaries.
- Relevant row(s) of [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md) *(if task touches `hanoip`, MMIO, DTB, QEMU devices, display, touch, storage, PMIC, USB, or wireless)* — Distinguish configured vs implemented vs initialized vs functionally/physically validated.
- Relevant entries in [FEATURE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/FEATURE_REGISTRY.md) and [TEST_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/TEST_REGISTRY.md) — Identify owning `SP-*`/`REQ-*` IDs and verification harnesses.
- If a design constraint or requirement is ambiguous, check [ARCHITECTURAL_DECISIONS.md](file:///Users/dhan/IndOS/docs/engineering/bible/ARCHITECTURAL_DECISIONS.md) or [REQUIREMENTS_TRACEABILITY.md](file:///Users/dhan/IndOS/docs/engineering/bible/REQUIREMENTS_TRACEABILITY.md).

### Level 3 — Source Context *(Targeted Code Inspection & Verification)*
Open **only** the primary source files identified in Level 2 (using line/symbol targets from `MODULE_REGISTRY.md` rather than blindly reading whole 3,000-line files).

**Expand Level 3 into additional source files ONLY when one of these conditions holds:**
1. A direct upstream/downstream dependency or caller interface requires verification.
2. A trait, ABI struct, MMIO offset, or DTB property contract is unclear.
3. An implementation detail in `knowledge-map/` cannot be verified directly or shows `REQUIRES REVIEW` / uncommitted drift.
4. A change crosses a security, capability (`Rule N-04`/`N-05`), lock-hierarchy (`KERNEL_LOCK_EDGES`), dual-granule MMU (`16K`/`4K`), or hardware ownership boundary.
5. Existing tests (`cargo test`, `ci/*.py`, QEMU boot stages, or `hanoip` probes) identify a related regression.

---

## 2. Engineering Knowledge System Map

### A. Deliverable 1 — Engineering Knowledge Map (`docs/engineering/knowledge-map/`)

| Document | Role in Workflow | Primary Questions Answered | Link |
|---|---|---|---|
| **Master Index** | Level 1 Entry | How do I load context and keep docs updated? | [INDEX.md](file:///Users/dhan/IndOS/docs/engineering/INDEX.md) |
| **Task Context Router** | Workflow Template | What exact steps/checklist do I run before coding? | [TASK_CONTEXT_TEMPLATE.md](file:///Users/dhan/IndOS/docs/engineering/TASK_CONTEXT_TEMPLATE.md) |
| **System Overview** | Level 1 Layer Map | How do kernel, HAL, userspace, UI, and AIS fit together? | [SYSTEM_OVERVIEW.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/SYSTEM_OVERVIEW.md) |
| **Architecture Map** | Level 2 Deep Architecture | How is each of the 18 subsystems actually implemented vs planned? | [ARCHITECTURE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/ARCHITECTURE_MAP.md) |
| **Module Registry** | Level 2 Symbol Lookup | Which exact files, symbols, tests, and crates implement module X? | [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md) |
| **Dependency Map** | Level 2 Impact Analysis | What depends on X? What breaks if I change X? | [DEPENDENCY_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/DEPENDENCY_MAP.md) |
| **Hardware Map** | Level 2 Target Truth | What is the exact SM7150/Moto G60 hardware & validation state? | [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md) |
| **Feature Registry** | Level 2 Feature Ledger | Where is `SP-*` / UX / Phase A feature implemented and verified? | [FEATURE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/FEATURE_REGISTRY.md) |
| **Test Registry** | Level 2/3 Verification | Which host, CI, QEMU, and on-device checks validate X? | [TEST_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/TEST_REGISTRY.md) |

### B. Deliverable 2 — Ind OS Living Development Bible (`docs/engineering/bible/`)

| Document | Role | Primary Scope | Link |
|---|---|---|---|
| **Bible Reconciliation** | Drift Ledger | Maps original Bible sections (`§0`–`§27`, Appendices `A`–`F`) against reality (`PRESERVED` / `IMPLEMENTED` / `EVOLVED` / `SUPERSEDED` / `DEFERRED` / `NEW` / `REQUIRES REVIEW`). | [BIBLE_RECONCILIATION.md](file:///Users/dhan/IndOS/docs/engineering/bible/BIBLE_RECONCILIATION.md) |
| **Current Direction** | Level 1 Living Spec | Canonical statement of Established Principles, Current Architecture & Implementation, Planned Work, and Open Decisions (`PEN-*`). | [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md) |
| **Architectural Decisions** | Decisions & ADRs | Reconciles `DEC-001..004`, `DEF-*`, `PEN-*`, `ADR-001/004`, `PEN-013`, `PEN-APP-008`, `CR-UX-002`, `RFC-INDOS-2026-001`, and Gate DEC reviews. | [ARCHITECTURAL_DECISIONS.md](file:///Users/dhan/IndOS/docs/engineering/bible/ARCHITECTURAL_DECISIONS.md) |
| **Requirements Traceability** | `REQ`/`SP`/`INV` Matrix | Maps requirement families and invariants -> modules -> tests -> verification status. | [REQUIREMENTS_TRACEABILITY.md](file:///Users/dhan/IndOS/docs/engineering/bible/REQUIREMENTS_TRACEABILITY.md) |
| **Living Roadmap** | Programme Plan | Reconciles Gates `G0`–`G12`, Phase 9 HW bring-up, G10 formal/audit status, and Phase A app tracks (`Completed` / `In progress` / `Next priority` / `Planned` / `Blocked` / `Deferred`). | [ROADMAP.md](file:///Users/dhan/IndOS/docs/engineering/bible/ROADMAP.md) |

### C. Preserved Authoritative Hardware, Audit & Governance Records *(Cross-Referenced Only)*
Do not duplicate these records; consult them directly when deep domain evidence is needed:
- **Physical Touch Acceptance (FROZEN `29e34ad`):** [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)
- **Moto G60 Physical Validation Summary:** [MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md](file:///Users/dhan/IndOS/docs/evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md)
- **Hardware Acceptance &Bring-Up Reports (`SP-70B`..`SP-79`):**
  - [SP-70B-HARDWARE-ACCEPTANCE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-70B-HARDWARE-ACCEPTANCE-REPORT.md)
  - [SP-71A-GICV3-ARCHITECTURE-AUDIT.md](file:///Users/dhan/IndOS/docs/engineering/SP-71A-GICV3-ARCHITECTURE-AUDIT.md), [SP-71B-GICV3-IDENTIFICATION-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-71B-GICV3-IDENTIFICATION-REPORT.md), [SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md)
  - [SP-72-73-BOOT-AND-CORE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-72-73-BOOT-AND-CORE-REPORT.md)
  - [SP-74-U0-HANDOFF-EVIDENCE.md](file:///Users/dhan/IndOS/docs/engineering/SP-74-U0-HANDOFF-EVIDENCE.md), [SP-74-UFS-QUEUE-INIT-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-74-UFS-QUEUE-INIT-REPORT.md), [SP-74-75-STORAGE-RESILIENCE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-74-75-STORAGE-RESILIENCE-REPORT.md)
  - [SP-76-77-78-79-UNIFIED-INTEGRATION-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-76-77-78-79-UNIFIED-INTEGRATION-REPORT.md)
- **SM7150 / Display / Boot Specs:** [SM7150_UFS_HARDWARE_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/SM7150_UFS_HARDWARE_SPEC.md), [MOTO_G60_BACKLIGHT_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_BACKLIGHT_SPEC.md), [MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md), [16KB_MEMORY_ARCHITECTURE.md](file:///Users/dhan/IndOS/docs/architecture/16KB_MEMORY_ARCHITECTURE.md), [DUAL_GRANULE_FEASIBILITY.md](file:///Users/dhan/IndOS/docs/architecture/DUAL_GRANULE_FEASIBILITY.md), [MMIO_16KB_COMPATIBILITY_AUDIT.md](file:///Users/dhan/IndOS/docs/architecture/MMIO_16KB_COMPATIBILITY_AUDIT.md)
- **Boot Identity (`CR-UX-002`) & Framebuffer Reports (2026-12-05):** [CR-UX-002-boot-identity.md](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md), [INDOS_UX_DESIGN_SYSTEM.md](file:///Users/dhan/IndOS/INDOS_UX_DESIGN_SYSTEM.md), [BOOT_ASSET_MEMORY_REPORT.md](file:///Users/dhan/IndOS/docs/engineering/BOOT_ASSET_MEMORY_REPORT.md), [FRAMEBUFFER_COMPATIBILITY_REPORT.md](file:///Users/dhan/IndOS/docs/engineering/FRAMEBUFFER_COMPATIBILITY_REPORT.md)
- **Governance, Integrity & Debt Registers:** [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md), [IMPROVEMENT_AND_DEBT_REGISTER.md](file:///Users/dhan/IndOS/docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md), [MOCK_AND_PLACEHOLDER_REGISTER.md](file:///Users/dhan/IndOS/docs/audits/MOCK_AND_PLACEHOLDER_REGISTER.md), [KERNEL_EXECUTION_INTEGRITY.md](file:///Users/dhan/IndOS/docs/audits/KERNEL_EXECUTION_INTEGRITY.md), [unsafe-budget.md](file:///Users/dhan/IndOS/docs/engineering/unsafe-budget.md), [licensing-and-sbom.md](file:///Users/dhan/IndOS/docs/engineering/licensing-and-sbom.md)

---

## 3. Incremental Maintenance Rules (Rule N-08 Compliance)

Documentation stays synchronized with code **only** if updates happen atomically inside the same task that changes behavior. Follow this minimal rule set:

| When You Perform This Change | Required Incremental Documentation Update (`Last Updated` + Affected Rows Only) |
|---|---|
| **Add or split a source module / crate** | Update `MODULE_REGISTRY.md` (and `DEPENDENCY_MAP.md` if cross-subsystem edges changed). |
| **Change syscall ABI, IPC, capability, or security boundaries** | Update `ARCHITECTURE_MAP.md`, `DEPENDENCY_MAP.md`, and `REQUIREMENTS_TRACEABILITY.md`. |
| **Implement a new hardware driver or change MMIO/DTB mapping** | Update `HARDWARE_MAP.md` (strictly under *Driver Implemented* or *Configured/Discovered* — **never** mark *Physically Validated* until hardware evidence is logged) and `MODULE_REGISTRY.md`. |
| **Complete QEMU or physical Moto G60 hardware validation** | Update `HARDWARE_MAP.md` validation columns, `TEST_REGISTRY.md`, `FEATURE_REGISTRY.md`, and `ROADMAP.md` with exact evidence links and git commit/artifact IDs. |
| **Implement a feature, native app, or `SP-*` / `REQ-*` track** | Update `FEATURE_REGISTRY.md`, `REQUIREMENTS_TRACEABILITY.md`, and `TEST_REGISTRY.md`. |
| **Make an architectural decision, resolve a `PEN-*`, or accept a deviation** | Record the ADR/resolution in `docs/DECISIONS/` first, then update `ARCHITECTURAL_DECISIONS.md`, `BIBLE_RECONCILIATION.md`, and `CURRENT_DIRECTION.md`. |
| **Add, rename, or fix CI checks / harnesses** | Update `TEST_REGISTRY.md` with exact command and scope. |

### Freshness & Verification Discipline
1. Never bulk-rewrite unaffected documents; edit only the impacted tables/sections and update the `Last Updated` date in the header.
2. Never promote a feature or hardware driver to `EMULATOR VERIFIED` or `PHYSICALLY VALIDATED` without citing the command/harness output or captured device log.
3. Preserve frozen historical records (`INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`, `docs/engineering/SP-*.md`, `Ind_OS_Development_Bible_v1.0.0.0.md`) intact; document newer evolution in `docs/engineering/knowledge-map/` and `docs/engineering/bible/`.

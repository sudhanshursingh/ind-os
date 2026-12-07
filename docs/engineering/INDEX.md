# Ind OS Engineering Knowledge System — Master Index

- **Purpose:** Canonical first entry point for Antigravity and engineers to navigate the Ind OS codebase, architecture, subsystem guides, hardware status, test suites, and reconciled development Bible using targeted context loading.
- **Scope:** Entire `/Users/dhan/IndOS` monorepo (IndK kernel, `userspace/` crates, Moto G60 `hanoip` platform HAL/drivers, QEMU `virt`, native UI/apps, tools, CI, evidence, and governance). Documentation-only index; preserves all OS principles (`DEC-001`–`DEC-004`, `Rule N-01`–`N-14`).
- **Last Updated:** `2026-12-07` (reconciled through `EAO-02` Engineering Architecture 2.0 + git `HEAD` `f22ec9c`)
- **Status:** `ACTIVE — CANONICAL ENTRY POINT`
- **Relevant References:**
  - [AGENTS.md](../../AGENTS.md) (authoritative workspace rule file)
  - [ACTIVE_WORK.md](ACTIVE_WORK.md) (current task & handoff state)
  - [VERIFICATION_TIERS.md](VERIFICATION_TIERS.md) (4-tier build & test policy)
  - [TASK_CONTEXT_TEMPLATE.md](TASK_CONTEXT_TEMPLATE.md) (mandatory task-routing workflow)
  - [context_router.py](../../tools/engineering/context_router.py) (deterministic task-context CLI)
  - [Ind_OS_Development_Bible_v1.0.0.0.md](../../Ind_OS_Development_Bible_v1.0.0.0.md) (`v1.1.1.1` historical/normative master specification — preserved unmodified)

> [!IMPORTANT]
> This index and the files in `knowledge-map/`, `subsystems/`, and `bible/` summarize and route into authoritative sources. **They never replace reading the actual target source symbols before editing**, nor do they override frozen hardware acceptance artifacts (`29e34ad` touch, `c98fa6d` Slot A UFS). Where uncommitted working-tree changes exist alongside committed history, both states are explicitly labeled.

---

## 1. Progressive Context Loading System (Mandatory for All Tasks)

Never read dozens of unrelated source files upfront. Always route context via `python3 tools/engineering/context_router.py <topic>` or load progressively across three bounded levels:

### Level 1 — Project Context *(Always Read First)*
1. [AGENTS.md](../../AGENTS.md) — Workspace rules and constraints.
2. [INDEX.md](INDEX.md) *(this file)* & [ACTIVE_WORK.md](ACTIVE_WORK.md) — Canonical map and active work state.
3. [SYSTEM_OVERVIEW.md](knowledge-map/SYSTEM_OVERVIEW.md) & [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md) — Layer architecture, locked decisions (`DEC-*`, `CR-EXEC-001`), and current direction.

### Level 2 — Subsystem Context *(Read Only Relevant Slices)*
- **Subsystem Guide (`subsystems/`):** Read the single matching guide below (~50 lines each) before touching any file:
  - [boot-and-arch.md](subsystems/boot-and-arch.md) | [memory-management.md](subsystems/memory-management.md) | [security-spine.md](subsystems/security-spine.md)
  - [storage-and-fs.md](subsystems/storage-and-fs.md) | [hanoip-hal-drivers.md](subsystems/hanoip-hal-drivers.md) | [system-services.md](subsystems/system-services.md)
  - [ui-shell-and-apps.md](subsystems/ui-shell-and-apps.md) | [userspace-and-ais.md](subsystems/userspace-and-ais.md) | [build-ci-and-verification.md](subsystems/build-ci-and-verification.md)
- **Focused Lookup Tables (`knowledge-map/`):**
  - [MODULE_REGISTRY.md](knowledge-map/MODULE_REGISTRY.md) — Exact files, entry points, types, dependencies, consumers, tests, hardware status.
  - [DEPENDENCY_MAP.md](knowledge-map/DEPENDENCY_MAP.md) — Mechanically extracted hubs + verified architectural/lock boundaries.
  - [HARDWARE_MAP.md](knowledge-map/HARDWARE_MAP.md) *(if touching `hanoip`, MMIO, DTB, QEMU devices, display, touch, storage, PMIC, USB, or wireless)*.
  - [FEATURE_REGISTRY.md](knowledge-map/FEATURE_REGISTRY.md) & [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md) & [VERIFICATION_TIERS.md](VERIFICATION_TIERS.md).
  - [ARCHITECTURAL_DECISIONS.md](bible/ARCHITECTURAL_DECISIONS.md) or [REQUIREMENTS_TRACEABILITY.md](bible/REQUIREMENTS_TRACEABILITY.md) *(only if a constraint is ambiguous)*.

### Level 3 — Source Context *(Targeted Code Inspection & Verification)*
Open **only** the primary source files identified in Level 2 (targeting exact symbols/line ranges from `MODULE_REGISTRY.md` or `context_router.py`).

**Expand Level 3 into additional source files ONLY when one of these conditions holds:**
1. A direct upstream/downstream dependency or caller interface requires verification.
2. A trait, ABI struct, MMIO offset, or DTB property contract is unclear.
3. An implementation detail in `knowledge-map/` cannot be verified directly or shows `REQUIRES REVIEW` / uncommitted drift.
4. A change crosses a security, capability (`Rule N-04`/`N-05`), lock-hierarchy (`KERNEL_LOCK_EDGES`), dual-granule MMU (`16K`/`4K`), or hardware ownership boundary.
5. Existing tests (`cargo test`, `ci/*.py`, QEMU boot stages, or `hanoip` probes) identify a related regression.

---

## 2. Engineering Knowledge System Map

### A. Repository Intelligence & Maps (`docs/engineering/knowledge-map/`)

| Document | Role in Workflow | Primary Questions Answered | Link |
|---|---|---|---|
| **Master Index** | Level 1 Entry | How do I load context and keep docs updated? | [INDEX.md](INDEX.md) |
| **Active Work Ledger** | Level 1 Handoff | What programme/task/branch/tests/defects are active right now? | [ACTIVE_WORK.md](ACTIVE_WORK.md) |
| **Task Context Router** | Workflow Template | What exact checklist/CLI do I run before coding? | [TASK_CONTEXT_TEMPLATE.md](TASK_CONTEXT_TEMPLATE.md) |
| **System Overview** | Level 1 Layer Map | How do kernel, HAL, services, userspace, UI, and AIS fit together? | [SYSTEM_OVERVIEW.md](knowledge-map/SYSTEM_OVERVIEW.md) |
| **Repository Structure** | Structural Inventory | What lives in every top-level dir, empty dir, and worktree? | [REPOSITORY_STRUCTURE.md](knowledge-map/REPOSITORY_STRUCTURE.md) |
| **Repository Mind Map** | Visual Mermaid Atlas | How do the 8 architectural & build/test layers connect? | [REPOSITORY_MIND_MAP.md](knowledge-map/REPOSITORY_MIND_MAP.md) |
| **Architecture Map** | Level 2 Deep Architecture | How is each of the 18 subsystems implemented vs planned? | [ARCHITECTURE_MAP.md](knowledge-map/ARCHITECTURE_MAP.md) |
| **Module Registry** | Level 2 Symbol Lookup | Which exact files, symbols, deps, consumers, and tests own X? | [MODULE_REGISTRY.md](knowledge-map/MODULE_REGISTRY.md) |
| **Dependency Map** | Level 2 Impact Analysis | What depends on X? Which lock/ABI/MMU boundaries apply? | [DEPENDENCY_MAP.md](knowledge-map/DEPENDENCY_MAP.md) |
| **Hardware Map** | Level 2 Target Truth | What is the exact SM7150/Moto G60 hardware & validation state? | [HARDWARE_MAP.md](knowledge-map/HARDWARE_MAP.md) |
| **Feature Registry** | Level 2 Feature Ledger | Where is `SP-*` / UX / NAE feature implemented and verified? | [FEATURE_REGISTRY.md](knowledge-map/FEATURE_REGISTRY.md) |
| **Test Registry & Tiers** | Level 2/3 Verification | Which Tier 1–4 checks validate X? | [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md), [VERIFICATION_TIERS.md](VERIFICATION_TIERS.md) |

### B. Automated Repository Intelligence Tools (`tools/engineering/`)

| Tool | Command | Purpose |
|---|---|---|
| **Context Router** | `python3 tools/engineering/context_router.py <topic>` | Outputs Level 1/2/3 files, interfaces, deps, consumers, tests, and HW constraints. |
| **Repo Map Generator** | `python3 tools/engineering/generate_repo_map.py [--markdown \| --json]` | Mechanically scans directory structure, Cargo crates, `Makefile`, Rust modules, and `#[test]` counts. |
| **Large Module Detector** | `python3 tools/engineering/detect_large_modules.py` | Flags refactoring candidates (`500`..`10,000+` L) separately from cohesive generated data & test suites. |
| **Architecture Inventory** | `python3 tools/engineering/architecture_inventory.py [--module <sub >]` | Extracts mechanical `mod`/`use`/`#[path]` dependency edges and reverse consumers. |
| **Doc Link Validator** | `python3 tools/engineering/validate_doc_links.py [--all]` | Validates relative/`file://` links, line ranges, ephemeral `target/` refs, and removed paths. |

### C. Ind OS Living Development Bible (`docs/engineering/bible/`) & Archive Index

| Document | Role | Primary Scope | Link |
|---|---|---|---|
| **Bible Reconciliation** | Drift Ledger | Maps original Bible sections (`§0`–`§27`, Appendices `A`–`F`) + `CR-EXEC-001` Blocker Inventory. | [BIBLE_RECONCILIATION.md](bible/BIBLE_RECONCILIATION.md) |
| **Current Direction** | Level 1 Living Spec | Canonical statement of Established Principles, Current Reality, Planned Work, and Open Decisions (`PEN-*`). | [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md) |
| **Architectural Decisions** | Decisions & ADRs | Reconciles `DEC-001..004`, `DEF-*`, `PEN-*`, `ADR-001/004`, `PEN-013`, `CR-UX-002`, `CR-EXEC-001`, `RFC-INDOS-2026-001`. | [ARCHITECTURAL_DECISIONS.md](bible/ARCHITECTURAL_DECISIONS.md) |
| **Requirements Traceability** | `REQ`/`SP`/`INV` Matrix | Maps requirement families and invariants -> modules -> tests -> verification status. | [REQUIREMENTS_TRACEABILITY.md](bible/REQUIREMENTS_TRACEABILITY.md) |
| **Living Roadmap** | Programme Plan | Reconciles Gates `G0`–`G12`, Phase 9 HW bring-up, G10 formal/audit status, and Phase A/NAE tracks. | [ROADMAP.md](bible/ROADMAP.md) |
| **Document Archive Index** | A–F Classification | Classifies all `252` repo Markdown/TXT assets (Authoritative, Ratified Historical, Superseded, Duplicate, Generated, Quarantined). | [DOCUMENT_ARCHIVE_INDEX.md](DOCUMENT_ARCHIVE_INDEX.md) |

### D. Preserved Authoritative Hardware, Audit & Governance Records *(Cross-Referenced Only)*
Do not duplicate these records; consult them directly when deep domain evidence is needed:
- **Physical Touch Acceptance (FROZEN `29e34ad`):** [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](../../INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)
- **Moto G60 Physical Validation Summary:** [MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md](../evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md)
- **Hardware Acceptance & Bring-Up Reports (`SP-70B`..`SP-79`):**
  - [SP-70B-HARDWARE-ACCEPTANCE-REPORT.md](SP-70B-HARDWARE-ACCEPTANCE-REPORT.md)
  - [SP-71A-GICV3-ARCHITECTURE-AUDIT.md](SP-71A-GICV3-ARCHITECTURE-AUDIT.md), [SP-71B-GICV3-IDENTIFICATION-REPORT.md](SP-71B-GICV3-IDENTIFICATION-REPORT.md), [SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md](SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md)
  - [SP-72-73-BOOT-AND-CORE-REPORT.md](SP-72-73-BOOT-AND-CORE-REPORT.md)
  - [SP-74-U0-HANDOFF-EVIDENCE.md](SP-74-U0-HANDOFF-EVIDENCE.md), [SP-74-UFS-QUEUE-INIT-REPORT.md](SP-74-UFS-QUEUE-INIT-REPORT.md), [SP-74-75-STORAGE-RESILIENCE-REPORT.md](SP-74-75-STORAGE-RESILIENCE-REPORT.md)
  - [SP-76-77-78-79-UNIFIED-INTEGRATION-REPORT.md](SP-76-77-78-79-UNIFIED-INTEGRATION-REPORT.md)
- **SM7150 / Display / Boot Specs:** [SM7150_UFS_HARDWARE_SPEC.md](../architecture/SM7150_UFS_HARDWARE_SPEC.md), [MOTO_G60_BACKLIGHT_SPEC.md](../architecture/MOTO_G60_BACKLIGHT_SPEC.md), [MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md](../architecture/MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md), [16KB_MEMORY_ARCHITECTURE.md](../architecture/16KB_MEMORY_ARCHITECTURE.md), [DUAL_GRANULE_FEASIBILITY.md](../architecture/DUAL_GRANULE_FEASIBILITY.md), [MMIO_16KB_COMPATIBILITY_AUDIT.md](../architecture/MMIO_16KB_COMPATIBILITY_AUDIT.md)
- **Boot Identity (`CR-UX-002`) & Framebuffer Reports:** [CR-UX-002-boot-identity.md](../DECISIONS/CR-UX-002-boot-identity.md), [INDOS_UX_DESIGN_SYSTEM.md](../../INDOS_UX_DESIGN_SYSTEM.md), [BOOT_ASSET_MEMORY_REPORT.md](BOOT_ASSET_MEMORY_REPORT.md), [FRAMEBUFFER_COMPATIBILITY_REPORT.md](FRAMEBUFFER_COMPATIBILITY_REPORT.md)
- **Governance, Integrity & Debt Registers:** [UPDATED_SPRINT_STATUS.md](../audits/UPDATED_SPRINT_STATUS.md), [IMPROVEMENT_AND_DEBT_REGISTER.md](../audits/IMPROVEMENT_AND_DEBT_REGISTER.md), [MOCK_AND_PLACEHOLDER_REGISTER.md](../audits/MOCK_AND_PLACEHOLDER_REGISTER.md), [KERNEL_EXECUTION_INTEGRITY.md](../audits/KERNEL_EXECUTION_INTEGRITY.md), [unsafe-budget.md](unsafe-budget.md), [licensing-and-sbom.md](licensing-and-sbom.md)

---

## 3. Incremental Maintenance Rules (`Rule N-08` Compliance)

Documentation stays synchronized with code **only** if updates happen atomically inside the same task that changes behavior. Follow this minimal rule set:

| When You Perform This Change | Required Incremental Documentation Update (`Last Updated` + Affected Rows Only) |
|---|---|
| **Add, split, or move a source module / crate** | Update `MODULE_REGISTRY.md`, the affected `subsystems/*.md`, `DEPENDENCY_MAP.md` (if boundary changed), and `ci/check_perf_budget.py` (if inside `kernel/src/ui/`). |
| **Change syscall ABI, IPC, capability, or security boundaries** | Update `ARCHITECTURE_MAP.md`, `DEPENDENCY_MAP.md`, `subsystems/security-spine.md`, and `REQUIREMENTS_TRACEABILITY.md`. |
| **Implement a new hardware driver or change MMIO/DTB mapping** | Update `HARDWARE_MAP.md` (strictly under *Driver Implemented* or *Configured* — **never** mark *Physically Validated* until hardware evidence is logged), `subsystems/hanoip-hal-drivers.md`, and `MODULE_REGISTRY.md`. |
| **Complete QEMU or physical Moto G60 hardware validation** | Update `HARDWARE_MAP.md` validation columns, `TEST_REGISTRY.md`, `FEATURE_REGISTRY.md`, and `ROADMAP.md` with exact evidence links and git commit/artifact IDs. |
| **Implement a feature, native app, or `SP-*` / `REQ-*` track** | Update `FEATURE_REGISTRY.md`, `REQUIREMENTS_TRACEABILITY.md`, and `TEST_REGISTRY.md`. |
| **Make an architectural decision, resolve a `PEN-*`, or accept a deviation** | Record the ADR/resolution in `docs/DECISIONS/` first, then update `ARCHITECTURAL_DECISIONS.md`, `BIBLE_RECONCILIATION.md`, and `CURRENT_DIRECTION.md`. |
| **Add, rename, or fix CI checks / harnesses** | Update `TEST_REGISTRY.md` and `VERIFICATION_TIERS.md` if tier placement changed. |

### Freshness & Verification Discipline
1. Never bulk-rewrite unaffected documents; edit only the impacted tables/sections and update `ACTIVE_WORK.md` after significant tasks or handoffs.
2. Run `python3 tools/engineering/validate_doc_links.py` after documentation updates to guarantee zero broken relative paths or stale line anchors.
3. Preserve frozen historical records (`INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`, `docs/engineering/SP-*.md`, `Ind_OS_Development_Bible_v1.0.0.0.md`) intact; document newer evolution in `docs/engineering/`.

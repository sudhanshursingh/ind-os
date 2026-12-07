# Ind OS Documentation Classification & Archive Index

- **Purpose:** Reconciles and classifies every Markdown, text, and specification asset across `/Users/dhan/IndOS` into categories A–F without removing ratified decisions or historical acceptance evidence (`Principle 11`, `Rule N-02`).
- **Scope:** All `252` `.md`/`.txt` files outside `stock_dump/`, `target*/`, and `indos-recovery/`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — CANONICAL ARCHIVE & CONSOLIDATION LEDGER`
- **Related Documents:**
  - [INDEX.md](INDEX.md)
  - [BIBLE_RECONCILIATION.md](bible/BIBLE_RECONCILIATION.md)
  - [REPOSITORY_STRUCTURE.md](knowledge-map/REPOSITORY_STRUCTURE.md)
  - [validate_doc_links.py](../../tools/engineering/validate_doc_links.py)

---

## Classification Taxonomy (`A` – `F`)

- **A. Current Authoritative:** Canonical living instructions, indexes, maps, specs, and governance currently governing Ind OS development.
- **B. Ratified Historical:** Preserved constitutional baselines, signed gate/milestone evidence, and frozen acceptance records (never edited or deleted).
- **C. Superseded (Archived for Traceability):** Older specs, designs, or Oct-27 audit claims formally superseded by newer ADRs, `CR-*`s, or reconciled ledgers.
- **D. Duplicate / Consolidated:** Overlapping documentation sets reconciled into a single canonical authority.
- **E. Temporary or Generated:** Build artifacts or generated outputs inside evidence/repo trees.
- **F. Unknown Ownership / Quarantined / Stale References:** Unlinked drafts, quarantined items, or historical docs referencing pre-purge `efe308b` or pre-`c70de6d` deleted files.

---

## A. Current Authoritative Documentation

| Document / Folder | Scope & Authority |
|---|---|
| [AGENTS.md](../../AGENTS.md) | **Single authoritative Antigravity workspace rule file** (5-level progressive context workflow). |
| [docs/engineering/INDEX.md](INDEX.md) | **Mandatory canonical entry point** for all engineering tasks (`Level 1` -> `Level 2` -> `Level 3`). |
| [docs/engineering/ACTIVE_WORK.md](ACTIVE_WORK.md) | Concise active programme/task handoff ledger (Phase 6). |
| [docs/engineering/VERIFICATION_TIERS.md](VERIFICATION_TIERS.md) | Tiered verification strategy (`Tier 1`..`Tier 4`, Phase 7). |
| [docs/engineering/TASK_CONTEXT_TEMPLATE.md](TASK_CONTEXT_TEMPLATE.md) | Repeatable 7-step task context packet & routing examples. |
| `docs/engineering/knowledge-map/` (`9` files) | [SYSTEM_OVERVIEW.md](knowledge-map/SYSTEM_OVERVIEW.md), [REPOSITORY_STRUCTURE.md](knowledge-map/REPOSITORY_STRUCTURE.md), [REPOSITORY_MIND_MAP.md](knowledge-map/REPOSITORY_MIND_MAP.md), [ARCHITECTURE_MAP.md](knowledge-map/ARCHITECTURE_MAP.md), [MODULE_REGISTRY.md](knowledge-map/MODULE_REGISTRY.md), [DEPENDENCY_MAP.md](knowledge-map/DEPENDENCY_MAP.md), [HARDWARE_MAP.md](knowledge-map/HARDWARE_MAP.md), [FEATURE_REGISTRY.md](knowledge-map/FEATURE_REGISTRY.md), [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md). |
| `docs/engineering/bible/` (`5` files) | Living Development Bible: [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md), [BIBLE_RECONCILIATION.md](bible/BIBLE_RECONCILIATION.md), [ARCHITECTURAL_DECISIONS.md](bible/ARCHITECTURAL_DECISIONS.md), [REQUIREMENTS_TRACEABILITY.md](bible/REQUIREMENTS_TRACEABILITY.md), [ROADMAP.md](bible/ROADMAP.md). |
| `docs/engineering/subsystems/` (`9` files) | Concise Level-2 subsystem guides (`boot-and-arch`, `memory-management`, `security-spine`, `storage-and-fs`, `hanoip-hal-drivers`, `system-services`, `ui-shell-and-apps`, `userspace-and-ais`, `build-ci-and-verification`). |
| [INDOS_UX_DESIGN_SYSTEM.md](../../INDOS_UX_DESIGN_SYSTEM.md) | Active `MidnightZero` / `CR-UX-002` visual & interaction design tokens and layout rules. |
| [CONTRIBUTING.md](../../CONTRIBUTING.md), [CODEOWNERS](../../CODEOWNERS) | Commit traceability convention (`Rule N-10`) & repository ownership. |
| Active Hardware & Memory Specs (`docs/architecture/`) | [16KB_MEMORY_ARCHITECTURE.md](../architecture/16KB_MEMORY_ARCHITECTURE.md), [DUAL_GRANULE_FEASIBILITY.md](../architecture/DUAL_GRANULE_FEASIBILITY.md), [MMIO_16KB_COMPATIBILITY_AUDIT.md](../architecture/MMIO_16KB_COMPATIBILITY_AUDIT.md), [SM7150_UFS_HARDWARE_SPEC.md](../architecture/SM7150_UFS_HARDWARE_SPEC.md), [MOTO_G60_BACKLIGHT_SPEC.md](../architecture/MOTO_G60_BACKLIGHT_SPEC.md), [MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md](../architecture/MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md). |
| Active Engineering Registers (`docs/engineering/`) | [unsafe-budget.md](unsafe-budget.md), [licensing-and-sbom.md](licensing-and-sbom.md), [key-compromise-playbook.md](key-compromise-playbook.md), [BOOT_ASSET_MEMORY_REPORT.md](BOOT_ASSET_MEMORY_REPORT.md), [FRAMEBUFFER_COMPATIBILITY_REPORT.md](FRAMEBUFFER_COMPATIBILITY_REPORT.md). |
| Binding Decisions (`docs/DECISIONS/` & `docs/RFC/`) | [register.md](../DECISIONS/register.md), [DEC-001](../DECISIONS/DEC-001-founder-reasoning.md), [ADR-001](../DECISIONS/ADR-001-binary-format.md), [ADR-004](../DECISIONS/ADR-004-tls-crypto-posture.md), [PEN-013](../DECISIONS/PEN-013-android-app-compatibility.md), [CR-UX-002](../DECISIONS/CR-UX-002-boot-identity.md), [RFC-INDOS-2026-001](../RFC/RFC-INDOS-2026-001.md). |

---

## B. Ratified Historical & Frozen Acceptance Records *(Preserved Intact)*

| Document / Folder | Preserved Significance |
|---|---|
| [Ind_OS_Development_Bible_v1.0.0.0.md](../../Ind_OS_Development_Bible_v1.0.0.0.md) | Founding Constitution (`Rules N-01..N-14`), vision, and requirements baseline (`v1.1.1.1` text kept untouched; reconciled in [BIBLE_RECONCILIATION.md](bible/BIBLE_RECONCILIATION.md)). |
| [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](../../INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md) | **FROZEN** Moto G60 `ILI7807S` operational touchscreen baseline (`29e34ad`). |
| `docs/engineering/SP-70B..SP-79*.md` (`9` reports) | Accepted Moto G60 physical bring-up reports: `SP-70B`, `SP-71A/B/CD`, `SP-72-73`, `SP-74-U0`, `SP-74-UFS-QUEUE`, `SP-74-75`, `SP-76-77-78-79`. |
| [MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md](../evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md) | Physical Moto G60 validation baseline report (`2026-11-28`..`30`). |
| `docs/DECISIONS/gate-G*-*.md` (`7` files) | Historical DEC-001/DEF-002 gate re-examination minutes (`G0`, `G1`, `G2`, `G3`, `G8`, `G9`). |
| `docs/audits/UPDATED_SPRINT_STATUS.md`, `IMPROVEMENT_AND_DEBT_REGISTER.md`, `MOCK_AND_PLACEHOLDER_REGISTER.md`, `KERNEL_EXECUTION_INTEGRITY.md`, `REPOSITORY_INTEGRITY_BASELINE.md`, `POST_RESTORATION_VERIFICATION.md`, `CI_AND_EVIDENCE_INTEGRITY.md`, `G10_EVIDENCE_MATRIX.md`, `BIBLE_PEN013_RECONCILIATION_RECORD.md` | Authoritative Nov 2026 audit trail correcting historical gate claims and documenting `DEBT-01..16`. |
| `docs/evidence/G*-live-revalidation.md` & `evidence/` manifests | Live Docker QEMU & host revalidation reports (`G0..G10`, `PERSIST`, `SP119`, `SP143`, `SP158`). |
| `kernel/README.md`, `userspace/*/README.md` (`9` crate READMEs) | Crate-level concise overview files. |

---

## C. Superseded Documentation *(Retained in Archive / Cross-Referenced)*

| Document | Superseded By | Reason Retained |
|---|---|---|
| [INDOS_EXPERIENCE_ARCHITECTURE.md](../../INDOS_EXPERIENCE_ARCHITECTURE.md) | [ui-shell-and-apps.md](subsystems/ui-shell-and-apps.md) + [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md) | Historical `UX-01..05` (`2026-11-28`) architectural design before `DEBT-03` & `CR-UX-002`. |
| [INDOS_UX_ROADMAP.md](../../INDOS_UX_ROADMAP.md) | [ROADMAP.md](bible/ROADMAP.md) | Early `INDOS-UX-001` phased plan. |
| [docs/evidence/gate-g6..g10-audit-report.md](../evidence/gate-g10-audit-report.md) (`g6`, `g7`, `g9`, `g9.5`, `g10`) | [UPDATED_SPRINT_STATUS.md](../audits/UPDATED_SPRINT_STATUS.md) | Preserves original Oct-27 audit record with `> [!CAUTION]` headers explaining why premature closure claims are invalid. |
| [docs/architecture/boot-animation-storyboard.md](../architecture/boot-animation-storyboard.md) & [cold-boot-animation-spec.md](../architecture/cold-boot-animation-spec.md) | [CR-UX-002-boot-identity.md](../DECISIONS/CR-UX-002-boot-identity.md) & [INDOS_UX_DESIGN_SYSTEM.md](../../INDOS_UX_DESIGN_SYSTEM.md) | Historical Gaja mascot & `#7C6CFF` indigo palette specs superseded by `MidnightZero`. |
| [docs/architecture/hardware-compatibility-matrix.md](../architecture/hardware-compatibility-matrix.md) & [hw-matrix-spec.md](../architecture/hw-matrix-spec.md) | [HARDWARE_MAP.md](knowledge-map/HARDWARE_MAP.md) | Pre-Nov hardware target tables retained for historical traceability. |
| [docs/audits/SPRINT_CLASSIFICATION_CORRECTION.md](../audits/SPRINT_CLASSIFICATION_CORRECTION.md) & [UPDATED_SPRINT_AUTHORIZATION_STATUS.md](../audits/UPDATED_SPRINT_AUTHORIZATION_STATUS.md) | [UPDATED_SPRINT_STATUS.md](../audits/UPDATED_SPRINT_STATUS.md) & `CR-EXEC-001` in [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md) | Intermediate sprint classification & authorization snapshots. |
| [docs/audits/PEN013_GOVERNANCE_VERIFICATION_REPORT.md](../audits/PEN013_GOVERNANCE_VERIFICATION_REPORT.md) & [PEN_013_AND_SP00_GOVERNANCE_REVIEW.md](../audits/PEN_013_AND_SP00_GOVERNANCE_REVIEW.md) | [PEN-013-android-app-compatibility.md](../DECISIONS/PEN-013-android-app-compatibility.md) | Pre-resolution governance deliberations. |

---

## D. Duplicate or Overlapping Documentation Consolidated

| Overlapping Pair / Cluster | Canonical Consolidation Point | Action Taken |
|---|---|---|
| [README.md](../../README.md) (`2026-11-28` summary) vs [docs/engineering/INDEX.md](INDEX.md) | [docs/engineering/INDEX.md](INDEX.md) | Preserved `README.md` as repo landing intro; added direct link to `docs/engineering/INDEX.md` (done in EAO-02). |
| `docs/architecture/*.md` (`132` per-sprint specs) vs `docs/engineering/subsystems/*.md` (`9` subsystem docs) | `docs/engineering/subsystems/*.md` + [ARCHITECTURE_MAP.md](knowledge-map/ARCHITECTURE_MAP.md) | Retained original sprint specs untouched; linked active specs from the 9 Level-2 subsystem docs so routine tasks read 1 concise file instead of 20 specs. |
| [ARM64_PAGE_GRANULE_FEASIBILITY.md](../audits/ARM64_PAGE_GRANULE_FEASIBILITY.md) vs [DUAL_GRANULE_FEASIBILITY.md](../architecture/DUAL_GRANULE_FEASIBILITY.md) | [memory-management.md](subsystems/memory-management.md) | Both preserved; linked canonically through `memory-management.md` and `16KB_MEMORY_ARCHITECTURE.md`. |
| `evidence/` vs `docs/evidence/` (`DEBT-10`) | [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md) | Both preserved (`evidence/` = machine logs/JSON/PNGs; `docs/evidence/` = audit/revalidation markdown). |

---

## E. Temporary, Generated or Unpopulated Assets

| Path | Nature | Disposition |
|---|---|---|
| `evidence/G8/build/` (`build-config.json`, `build.log`, `git-commit.txt`) | Generated Nov-27 G8 build provenance | Retained inside `evidence/G8/` pack; not source documentation. |
| `evidence/SP-23/` | Empty historical directory (`SP-23` covered inside `evidence/G3/`) | Documented in [REPOSITORY_STRUCTURE.md](knowledge-map/REPOSITORY_STRUCTURE.md); harmless to leave until G3 archive cleanup. |
| `ais/`, `apps/` | Empty `SP-00` Bible §27.1 layout placeholders | Documented in [REPOSITORY_STRUCTURE.md](knowledge-map/REPOSITORY_STRUCTURE.md); code resides in `userspace/ais/`, `kernel/src/ui/`, `userspace/ux/`. |
| `kernel/target_hanoip_check/` | Build cache generated by `Makefile` `check` | Add `**/target_hanoip_check/` to `.gitignore`. |

---

## F. Quarantined, Misplaced, or Legacy-Reference Documentation

| Asset / Pattern | Exact Issue | Disposition |
|---|---|---|
| [tools/quarantine/README.md](../../tools/quarantine/README.md) & `test_firmware.rs` | Quarantined legacy host test fixture from pre-restoration tree | Retained in quarantine; excluded from active refactoring. |
| `indos-recovery/` (`~530 MB` nested worktree) | Detached Git worktree (`48b3ae1`) inside repo root with modified `evidence/` files | Excluded from main repo tooling (`SKIP_DIRS`); do not delete without `git worktree` reconciliation. |
| Pre-purge `efe308b` links inside `docs/architecture/` (`ais-model-runtime-sandbox-spec.md`, `intent-broker-spec.md`, `policy-engine-v2-spec.md`, `formal-spec-groundwork.md`, `g9-acceptance-pack-spec.md`) and `docs/evidence/` (`GATE-G1-INTEGRITY-REPORT.md`, `runtime-acceptance/ACCEPTANCE-REPORT.md`) | Reference purged Oct-26/27 scripts (`verify_sp41..43.py`, `verify_sp23.py`, `verify_sp00.py`), removed `kernel/src/userspace/{init,shell,store}.rs` mirrors (`c70de6d`), or deleted `hardware-compatibility-matrix-v1.md` (`DEBT-10`, `DEBT-12`) | **Preserved** as historical records per `DEBT-10`; flagged by `validate_doc_links.py --all`, whereas active `docs/engineering/` + root docs must validate with **zero** broken links. |

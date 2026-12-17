# Ind OS — Engineering Rules & Incremental Development Protocol

> **Authoritative Project Rules (`AGENTS.md`):** Repository-level instructions for Antigravity and engineers working in `/Users/dhan/IndOS`.

---

## 1. Session-Start & Incremental Engineering Mode

Every session operates in **Incremental Engineering Mode** to minimize token waste and produce measurable progress:

### Session-Start Rules
1. Read `AGENTS.md` *(this file)*.
2. Read [PROJECT_STATUS.md](PROJECT_STATUS.md) *(concise current milestone, verified vs. unverified status, preserved changes, blockers, and next 3 tasks)*.
3. Read [docs/engineering/INDEX.md](docs/engineering/INDEX.md) or [docs/engineering/bible/CURRENT_DIRECTION.md](docs/engineering/bible/CURRENT_DIRECTION.md) **only** when the current task requires broader architectural context.
4. Consult [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md) **only** when historical implementation details are needed.
5. Inspect **only** files directly involved in the assigned task and their immediate dependencies.

Do **not** scan unrelated files, re-read the entire documentation tree at session start, or run unnecessary web searches for hardware constants not established in source material.

### Task Execution Rules
1. **One Task at a Time:** Define one problem, one expected outcome, one implementation scope, and one verification method. Never bundle unrelated optimizations, drivers, services, or apps.
2. **Bounded Scope & Stop Conditions:**
   - Default maximum **3 directly related source files** per task (exceed only for a genuine dependency and explain why).
   - Maximum **1 focused investigation phase**; no unrelated refactoring or repeated rediscovery.
   - If evidence is insufficient, stop and report the exact missing information in **<= 200 words**.
3. **Implementation Before Large Validation:**
   - Understand the specific defect from existing evidence -> identify smallest responsible code path -> implement -> inspect diff -> compile affected target -> run **only** relevant tests -> build candidate boot image when hardware behavior is involved.
   - Do **not** run full regression suites after small edits; reserve full suites for milestone boundaries.
4. **No Diagnostic-Only Deliverables:** Use existing diagnostics first; do not spend sessions adding counters, logging, or debug screens without functional progress.
5. **Physical Device Testing Discipline:** Never ask the user to boot an unchanged image on Moto G60. Only request physical testing after an actual fix is built into a candidate image, with the expected visible change, exact test procedure, and specific hypothesis stated. Never claim hardware functionality from compilation or QEMU emulation.
6. **Protect the Working Tree & Progress Ledger:** Preserve existing working-tree modifications; never indiscriminately revert work or rewrite unrelated docs. Update [PROJECT_STATUS.md](PROJECT_STATUS.md) concisely when functionality/status changes (keep [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md) as historical record).
   - If adding/splitting files in `kernel/src/ui/`, update `RENDER_FAST_PATH_FILES` in [ci/check_perf_budget.py](ci/check_perf_budget.py).
7. **Standard Task Report:** Summarize **1. Problem**, **2. Root cause**, **3. Implementation**, **4. Files changed**, **5. Relevant verification**, **6. Remaining limitations**.

---

## 2. Non-Negotiable Ind OS Engineering Guarantees

1. **From-Scratch Sovereignty (`DEC-001`, `Rule N-01`, `PEN-013 Option c`):** Pure Rust `no_std` microkernel (`IndK`) with zero external crates in TCB; zero Linux/Android/POSIX compatibility layers; assembly restricted strictly to AArch64 entry/vector/context switch (`DEF-002`).
2. **Zero Ambient Authority & Advisory AI (`Rule N-04`, `N-05`, `DEC-002`, `INV-SEC-001`):** Capability attenuation & cascading revocation, default-deny ENF policy, SHA-256 audit log, and `ConsentBroker` (`ui_bridge.rs`) govern all privileged actions. `AIS` (`userspace/ais/`) proposes typed actions only.
3. **Memory Safety, Zero-Unsafe UI/Services & Zero-Heap Render (`INV-COMP-002`):** `kernel/src/ui/` and `kernel/src/services/` enforce `#![forbid(unsafe_code)]`; render fast paths enforce `0 B` heap allocation (`ci/check_perf_budget.py`).
4. **Dual-Granule & Hardware Safety (`16K`/`4K`, `Rule N-06`, `INV-UFS-JRN-003`):** Respect SM7150 `/reserved-memory` `no-map` holes, keep `ILI7807S` frozen operational touch (`29e34ad`: `geni_spi`, `ilitek_tddi`, `touch_controller_core`) intact, and never widen `ufs_hanoip` GPT write allowlist (`indos_persist`, `kpan`, `last_parti*`) without recovery review.
5. **Hardware Honesty (`Rule N-02`, `N-13`):** Never conflate driver implementation or host unit tests with Moto G60 silicon validation.
6. **Preserved Historical Evidence (`Principle 11`):** Never overwrite or delete `Ind_OS_Development_Bible_v1.0.0.0.md`, `INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`, `docs/DECISIONS/*`, `docs/engineering/SP-*.md`, or historical entries in [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md).
7. **Workspace Hygiene (`EAO-02`):** Maintain a single active writer on the integration workspace (use separate Git worktrees only outside the main source tree; note `indos-recovery/` is an existing auxiliary nested worktree excluded from builds/scans).

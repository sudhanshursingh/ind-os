# Ind OS — Engineering Architecture & AI Development Instructions

> **Authoritative Project Rules (`AGENTS.md`):** This file is the single repository-level instruction source for Antigravity and engineers working in `/Users/dhan/IndOS`. All detailed architecture maps, subsystem guides, registries, and living Bible records are linked from [docs/engineering/INDEX.md](docs/engineering/INDEX.md).

---

## 1. Mandatory 5-Level Task Workflow

Do **not** scan dozens of unrelated files or reread the entire `Ind_OS_Development_Bible_v1.0.0.0.md` for routine tasks. Execute every task using this bounded workflow:

### Level 1 — Project Context *(Always Load First)*
Read only:
1. `AGENTS.md` *(this file)*
2. [docs/engineering/INDEX.md](docs/engineering/INDEX.md) — Canonical navigation entry point
3. [docs/engineering/bible/CURRENT_DIRECTION.md](docs/engineering/bible/CURRENT_DIRECTION.md) — Active direction, `CR-EXEC-001`, and locked principles
4. [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md) — Active branch, baseline, recent edits, and known defects

### Level 2 — Subsystem Context *(Deterministic Routing)*
Run the deterministic router first:
```bash
python3 tools/engineering/context_router.py <subsystem-or-keyword>
```
Then load **only** the relevant slice:
- Subsystem guide under `docs/engineering/subsystems/*.md`
- Relevant rows in [MODULE_REGISTRY.md](docs/engineering/knowledge-map/MODULE_REGISTRY.md) and [DEPENDENCY_MAP.md](docs/engineering/knowledge-map/DEPENDENCY_MAP.md)
- Relevant rows in [HARDWARE_MAP.md](docs/engineering/knowledge-map/HARDWARE_MAP.md) *(if touching `hanoip`, MMIO, DTB, QEMU devices, display, touch, storage, PMIC, USB, or wireless)*
- Relevant entries in [ARCHITECTURAL_DECISIONS.md](docs/engineering/bible/ARCHITECTURAL_DECISIONS.md) *(only if a constraint is ambiguous)*

### Level 3 — Implementation Context *(Targeted Inspection)*
Inspect **only**:
- Primary source symbols and line ranges identified in Level 2
- Direct upstream dependencies and downstream callers/consumers (`python3 tools/engineering/architecture_inventory.py --module <name>`)
- Shared interfaces/traits and relevant unit/host tests

Expand into additional files **only** when a caller contract, trait/ABI, lock order (`KERNEL_LOCK_EDGES`), MMU boundary (`16K`/`4K` + `no-map`), or failing test requires it. Keep a short **Task Context Packet** (`docs/engineering/TASK_CONTEXT_TEMPLATE.md`) in your session notes/summary.

### Level 4 — Implementation & Tiered Verification
Modify only the necessary modules and verify at the appropriate tier from [docs/engineering/VERIFICATION_TIERS.md](docs/engineering/VERIFICATION_TIERS.md):
- **Tier 1 (Local focused):** Leaf `rustc --edition 2021 --test`, single-crate `cargo test --lib`, `make perf-check`, `validate_doc_links.py`.
- **Tier 2 (Subsystem integration):** `make check`, impacted host suites (`tools/emulator_ui_test.rs`, `tools/services_host_test.rs`, `tools/security_spine_ui_test.rs`, `tools/verify_g10_models.rs`), `ci/check_zero_ambient_authority.py`.
- **Tier 3 (Platform):** `make kernel`, `make kernel-hanoip`, `make kernel-hanoip-mmudiag`, `make qemu-boot`, `make verify-dual-granule-qemu`, `python3 ci/verify_persistent_qemu.py`.
- **Tier 4 (Major integration acceptance):** Full userspace + host suites + CI gate runners (`ci/verify_g*.py`) + non-destructive Moto G60 `fastboot boot` when hardware is attached.

### Level 5 — Incremental Documentation Maintenance
- Update **only** affected rows/sections in `knowledge-map/`, `subsystems/*.md`, and `docs/engineering/ACTIVE_WORK.md`.
- If splitting or adding files inside `kernel/src/ui/`, update `RENDER_FAST_PATH_FILES` in [ci/check_perf_budget.py](ci/check_perf_budget.py).
- Run `python3 tools/engineering/validate_doc_links.py` after doc edits.
- Never bulk-regenerate documentation after routine tasks.

---

## 2. Non-Negotiable Ind OS Engineering Guarantees

1. **From-Scratch Sovereignty (`DEC-001`, `Rule N-01`, `PEN-013 Option c`):** Pure Rust `no_std` microkernel (`IndK`) with zero external crates in TCB; zero Linux/Android/POSIX compatibility layers; assembly restricted strictly to AArch64 entry/vector/context switch (`DEF-002`).
2. **Zero Ambient Authority & Advisory AI (`Rule N-04`, `N-05`, `DEC-002`, `INV-SEC-001`):** Capability attenuation & cascading revocation, default-deny ENF policy, SHA-256 audit log, and `ConsentBroker` (`ui_bridge.rs`) govern all privileged actions. `AIS` (`userspace/ais/`) proposes typed actions only.
3. **Memory Safety, Zero-Unsafe UI/Services & Zero-Heap Render (`INV-COMP-002`):** `kernel/src/ui/` and `kernel/src/services/` enforce `#![forbid(unsafe_code)]`; render fast paths enforce `0 B` heap allocation (`ci/check_perf_budget.py`).
4. **Dual-Granule & Hardware Safety (`16K`/`4K`, `Rule N-06`, `INV-UFS-JRN-003`):** Respect SM7150 `/reserved-memory` `no-map` holes, keep `ILI7807S` frozen operational touch (`29e34ad`: `geni_spi`, `ilitek_tddi`, `touch_controller_core`) intact, and never widen `ufs_hanoip` GPT write allowlist (`indos_persist`, `kpan`, `last_parti*`) without recovery review.
5. **Hardware Honesty (`Rule N-02`, `N-13`):** Never conflate driver implementation or host unit tests with Moto G60 silicon validation.
6. **Preserved Historical Evidence (`Principle 11`):** Never overwrite or delete `Ind_OS_Development_Bible_v1.0.0.0.md`, `INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`, `docs/DECISIONS/*`, or `docs/engineering/SP-*.md`.
7. **Workspace Hygiene (`EAO-02`):** Maintain a single active writer on the integration workspace (use separate Git worktrees only outside the main source tree; note `indos-recovery/` is an existing auxiliary nested worktree excluded from builds/scans).

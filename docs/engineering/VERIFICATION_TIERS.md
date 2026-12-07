# Ind OS Tiered Build & Verification Strategy (`VERIFICATION_TIERS`)

- **Purpose:** Define a fast, disciplined 4-tier verification matrix so small edits do not trigger redundant full QEMU/cross-target rebuilds while never skipping necessary regression gates.
- **Scope:** All code, tooling, and documentation changes in `/Users/dhan/IndOS`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — CANONICAL VERIFICATION POLICY`
- **Related Documents:**
  - [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md)
  - [INDEX.md](INDEX.md)
  - [Makefile](../../Makefile)

---

## Tier 1 — Local Focused Verification
**When to use:** Isolated edits within a single module, driver helper, userspace crate, tool, or documentation file.
- **Checks:**
  - Leaf kernel unit test: `rustc --edition 2021 --test <module.rs> -o /tmp/t && /tmp/t`
  - Single userspace crate: `cargo test --lib --manifest-path userspace/<crate>/Cargo.toml`
  - UI/Perf fast-path edit: `make perf-check` (`python3 ci/check_perf_budget.py`)
  - Documentation/map edit: `python3 tools/engineering/validate_doc_links.py`
- **Rationale:** Gives sub-second to 5-second feedback directly on touched symbols and static invariants (`INV-COMP-002`, doc integrity) without cross-compiling unrelated crates.

## Tier 2 — Subsystem Integration Verification
**When to use:** Changes to shared kernel services, `kernel/src/ui/` shell/renderers, `consent/ui_bridge`, `fs/persist`, HAL interfaces, or EL0 ABI/userspace integration.
- **Checks:**
  - `make check` (cross-checks `indk`, `indk` with `hanoip_hw`, `devmgr`, `testsuite` for `aarch64-unknown-none`)
  - Host suites as impacted *(pass `--test-threads=1` on shared-global host harnesses)*:
    - `rustc -O --edition 2021 --test tools/emulator_ui_test.rs -o /tmp/t_ui && /tmp/t_ui --test-threads=1`
    - `rustc -O --edition 2021 --test tools/services_host_test.rs -o /tmp/t_svc && /tmp/t_svc --test-threads=1`
    - `rustc -O --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/t_sec && /tmp/t_sec --test-threads=1`
    - `rustc --edition 2021 --test tools/verify_g10_models.rs -o /tmp/t_g10 && /tmp/t_g10`
  - Static security check: `python3 ci/check_zero_ambient_authority.py`
- **Rationale:** Verifies cross-module traits, `1080×2460` frame geometry, security mediation, and `aarch64` compilation across boundaries without booting QEMU.

## Tier 3 — Platform Verification (`qemu-virt` & `hanoip`)
**When to use:** Changes to boot sequence, MMU/DTB, syscalls, EL0 binaries, persistence/IndFS storage, or `hanoip` platform drivers/HAL.
- **Checks:**
  - QEMU build & boot: `make kernel` and `make qemu-boot`
  - Dual-granule MMU check: `make verify-dual-granule-qemu`
  - Persistence reboot check: `python3 ci/verify_persistent_qemu.py`
  - Moto G60 packaging: `make kernel-hanoip` (and `make kernel-hanoip-mmudiag` for MMU changes)
  - App-specific QEMU checks (when touching Clock/Calc/Cal): `ci/verify_sp119_clock.py`, `ci/verify_sp143_calculator.py`, `ci/verify_sp158_calendar.py`
- **Rationale:** Confirms `aarch64` linker scripts, `INDBIN` payloads, `16K`/`4K` MMU tables, and `package_boot_image.py` Boot Image v2 integrity.

## Tier 4 — Major Integration & Physical Acceptance Checkpoints
**When to use:** Pre-commit integration milestones, large structural refactors across multiple subsystems, release candidates, or physical Moto G60 (`ZD2225QGHM`) RAM-boot / Slot A validation (`Rule N-06`, `Rule N-11`).
- **Checks:**
  - Full workspace host tests across all `11` `userspace/` crates (`153` tests) + all Tier 2 host suites
  - Security & static gates: `ci/check_zero_ambient_authority.py`, `ci/check_unsafe_budget.py`, `ci/check_perf_budget.py`, `tools/engineering/validate_doc_links.py`
  - Gate CI suites: `ci/verify_g2.py`..`ci/verify_g9_5.py`, `ci/verify_g10_internal.py`, `ci/cold_boot_matrix.py`
  - Non-destructive physical hardware test (`fastboot boot target/indos-hanoip-boot.img`) when Moto G60 is attached, preserving frozen `29e34ad` touch and Slot A `indos_persist` integrity.
- **Rationale:** Ensures zero end-to-end regression across kernel, userspace, security spine, performance budgets, and physical silicon baselines.

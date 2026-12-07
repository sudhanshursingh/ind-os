# Subsystem Guide: Build System, Packaging, Simulator & CI (`build-ci`)

- **Purpose:** Concise Level-2 reference for Cargo workspace builds, `Makefile` targets, EL0 `INDBIN` packing, Moto G60 Android Boot Image v2 generation, QEMU Docker runner, CI gates, and repository intelligence utilities.
- **Scope:** [Makefile](../../../Makefile), [Cargo.toml](../../../Cargo.toml), [rust-toolchain.toml](../../../rust-toolchain.toml), `tools/*`, `ci/*`, `simulator/*`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — CANONICAL BUILD & VERIFICATION INFRASTRUCTURE`

## Authoritative Source Files & Key Symbols
- [Makefile](../../../Makefile) (`12` targets: `all`, `bootstrap`, `el0-userspace`, `kernel`, `kernel-hanoip`, `kernel-hanoip-mmudiag`, `qemu-boot`, `verify-dual-granule-qemu`, `check`, `test-harness`, `perf-check`, `clean`).
- [Cargo.toml](../../../Cargo.toml) (`12` workspace crates) & [kernel/Cargo.toml](../../../kernel/Cargo.toml) (`indk`, `indk-mmudiag`, feature `hanoip_hw`).
- [tools/build_el0_userspace.py](../../../tools/build_el0_userspace.py): Compiles EL0 crates -> `INDBIN` payloads embedded into QEMU `indk`.
- [tools/package_boot_image.py](../../../tools/package_boot_image.py) & [tools/flash_moto_g60.sh](../../../tools/flash_moto_g60.sh): Packages `target/indk-hanoip.bin` into Boot Image v2 (`target/indos-hanoip-boot.img`) for safe RAM boot (`fastboot boot`, `Rule N-06`).
- [tools/run_qemu.sh](../../../tools/run_qemu.sh) & [tools/Containerfile](../../../tools/Containerfile): Headless Docker `indos-qemu:latest` runner (`-nographic` PL011).
- [ci/check_perf_budget.py](../../../ci/check_perf_budget.py), [ci/check_unsafe_budget.py](../../../ci/check_unsafe_budget.py), [ci/check_zero_ambient_authority.py](../../../ci/check_zero_ambient_authority.py), [ci/check_commit_msg.py](../../../ci/check_commit_msg.py): Automated invariant gates.
- `tools/engineering/*.py`: `generate_repo_map.py`, `detect_large_modules.py`, `validate_doc_links.py`, `architecture_inventory.py`, `context_router.py`.

## Dependencies & Operational Notes
- **QEMU Limitation:** QEMU `virt` runs headless without VirtIO-GPU; UI pixel verification runs via [tools/emulator_ui_test.rs](../../../tools/emulator_ui_test.rs) (`HardwareScreenPainter::from_host_buffer`) and [simulator/index.html](../../../simulator/index.html).
- **Perf Gate List:** Splitting any file in `kernel/src/ui/` requires registering new submodules in `RENDER_FAST_PATH_FILES` inside [ci/check_perf_budget.py](../../../ci/check_perf_budget.py).

## Tests & Verification
- **Tier 1:** `make perf-check`, `make test-harness`, `python3 ci/check_unsafe_budget.py`, `python3 ci/check_zero_ambient_authority.py`, `python3 tools/engineering/validate_doc_links.py`.
- **Tier 2–4:** See [VERIFICATION_TIERS.md](../VERIFICATION_TIERS.md) and [TEST_REGISTRY.md](../knowledge-map/TEST_REGISTRY.md).

## Related Documents
- [VERIFICATION_TIERS.md](../VERIFICATION_TIERS.md)
- [TEST_REGISTRY.md](../knowledge-map/TEST_REGISTRY.md)
- [REPOSITORY_STRUCTURE.md](../knowledge-map/REPOSITORY_STRUCTURE.md)

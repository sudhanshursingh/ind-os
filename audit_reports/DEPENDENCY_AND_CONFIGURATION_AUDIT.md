# Ind OS — Dependency, Toolchain and Build Configuration Audit

**Document ID:** INDOS-AUDIT-CONFIG-001  
**Audit Date:** 2026-11-24  
**Scope:** Cargo manifests, build scripts, linker scripts, toolchains, CI scripts, Makefile  

---

## 1. Cargo Workspace & Dependency Analysis (Rule N-01 Verification)

All 12 Cargo manifests in the workspace were inspected line-by-line:
* `Cargo.toml` (Workspace root: 12 members)
* `kernel/Cargo.toml` (`aarch64-indk`)
* `userspace/init/Cargo.toml` (`indus-init`)
* `userspace/libindus/Cargo.toml` (`libindus`)
* `userspace/devmgr/Cargo.toml` (`indus-devmgr`)
* `userspace/shell/Cargo.toml` (`indus-shell`)
* `userspace/logd/Cargo.toml` (`indus-logd`)
* `userspace/store/Cargo.toml` (`indus-store`)
* `userspace/edit/Cargo.toml` (`indus-edit`)
* `userspace/testsuite/Cargo.toml` (`indus-testsuite`)
* `userspace/ais/Cargo.toml` (`indus-ais`)
* `userspace/net/Cargo.toml` (`indus-net`)
* `userspace/ux/Cargo.toml` (`indus-ux`)

### Audit Verification Findings:
1. **Zero External Crates (100% Compliant):** Exactly **0 external crates.io dependencies** are declared across all 12 manifests. All inter-crate dependencies are internal path dependencies (`path = "../libindus"`).
2. **Feature Flags:** `kernel/Cargo.toml` declares feature `hardware_touch_upload = []`. A text scan across the repository shows **0 references** to this feature flag. It is an unused / dead feature flag (`POTENTIALLY REDUNDANT`).
3. **Toolchain Duplication:** Both `rust-toolchain.toml` (root) and `kernel/rust-toolchain.toml` pin Rust `1.82.0`. `kernel/rust-toolchain.toml` is a redundant sub-toolchain specification (`POTENTIALLY REDUNDANT`).

---

## 2. Linker Scripts & Target Specifications

| File | Target Architecture | Memory Alignment | Primary Purpose | Status |
|---|---|---|---|:---:|
| `kernel/linker.ld` | ARM64 QEMU virt | 16 KB page alignment | Links kernel ELF at 0x4008_0000 | **RETAIN** |
| `kernel/linker_hanoip.ld` | Qualcomm SM7150 | 16 KB page alignment | Links kernel ELF at 0x8008_0000 | **RETAIN** |
| `kernel/build.rs` | Host build script | Injects git hash & platform | Custom env vars (INDK_GIT_HASH, INDK_PLATFORM) | **RETAIN** |

---

## 3. Makefile Target Gaps & Stale Configurations

Inspection of `Makefile` reveals that the `make check` target only checks 3 out of 12 workspace crates:
```makefile
check:
    cd kernel && cargo check --target aarch64-unknown-none
    cd userspace/devmgr && cargo check --target aarch64-unknown-none
    cd userspace/testsuite && cargo check --target aarch64-unknown-none
```
* **Deficiency:** 9 crates (`init`, `libindus`, `shell`, `logd`, `store`, `edit`, `ais`, `net`, `ux`) are omitted from `make check`.
* **Recommendation:** Expand `make check` to run `cargo check --workspace --target aarch64-unknown-none`.

---

## 4. Shell Scripts & Tooling Redundancies

| Tool Path | Size | Status | Audit Finding | Recommendation |
|---|---|---|---|---|
| `tools/qemu-run.sh` | 5,120 B | **REDUNDANT — CONFIRMED** | Symlink to `tools/run_qemu.sh` | Remove candidate |
| `tools/kernel_inventory.rs` | 1,811 B | **REQUIRES FOUNDER DECISION** | Untracked scratch script | Decide to commit or discard |
| `tools/test_firmware.rs` | 121,399 B | **REDUNDANT — CONFIRMED** | Broken imports to deleted touch drivers | Remove candidate |
| `tools/launch_simulator.sh` | 684 B | **REQUIRES FOUNDER DECISION** | Launches web simulator with synthetic logs | Review simulator policy |
| `tools/package_developer_os.sh` | 3,270 B | **RETAIN** | Packages Gate G5 release archive | Retain |
| `tools/package_boot_image.py` | 14,956 B | **RETAIN** | Packages Android boot image for Moto G60 | Retain |
| `tools/flash_moto_g60.sh` | 7,044 B | **RETAIN** | Hardware flashing script with EDL safety checks | Retain |
# IND OS — M0-A Baseline Report

- **Date:** `2026-12-12 05:45 IST`
- **Task:** `M0-A` — Read-Only Git, Build, & Baseline Verification (before `M0-B` source edits)

---

## 1. Git Branch, HEAD & Working-Tree Status

- **Branch:** `main`
- **HEAD:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`test(evidence): record post-EAO-02 DEF-MMU-002 and 10/10 persistent IndFS QEMU verification evidence [DEF-001][REQ-GOV-104]`, `2026-12-07 13:02:39 +0530`)
- **Pre-existing Modified / Deleted / Untracked Tree (Preserved Intact):**
  - `kernel/` modified: **`56` files** (`+6750 / -1019` lines across `arch/aarch64/boot.s`, `drivers/qcom_ipc/*`, `drivers/wcn3990_*`, `hal/platform/*`, `main.rs`, `mm/page_table.rs`, `services/{screenshot,telephony}.rs`, `ui/*`, `verification.rs`).
  - `userspace/` diff: **`0` files changed** (`git diff --stat -- userspace/` empty).
  - Other tracked modifications/deletions: `Cargo.toml` (`+6`), `AGENTS.md`, `INDOS_UX_DESIGN_SYSTEM.md`, `tools/emulator_ui_test.rs`, modified evidence files (`DEF-MMU-002*`, `PERSIST/*`), and deleted historical `docs/engineering/ACTIVE_WORK.md`, `SP-70B..SP-79` reports, and legacy `evidence/SP-*` files.
  - Untracked: `PROJECT_STATUS.md`, `IND_OS_*.md` audit/architecture/recovery documents, and `indos-recovery/` nested auxiliary worktree.

---

## 2. Safety & Hardware Protection Baselines

| Check | Reference Commit | Command & Observed Result | Status |
| :--- | :---: | :--- | :---: |
| **Frozen Touch Drivers** | `29e34ad` | `git diff --stat 29e34ad -- kernel/src/hal/platform/{geni_spi,ilitek_tddi,touch_controller_core}.rs` → **`0 B` diff (empty output)** | **INTACT** |
| **UFS Write Allowlist** | `c98fa6d` | `git diff --stat c98fa6d -- kernel/src/hal/platform/ufs_hanoip.rs` → `296+ / 85-` (committed prior to `81d3e05`, **`0` uncommitted diff vs `HEAD`**); `persistent_partition_priority` (`ufs_hanoip.rs:404-414`) strictly limits writes to `indos_persist`/`indos`/`kpan`/`last_parti*`. | **INTACT** |

---

## 3. Build & Host Verification Baseline

| Target / Suite | Command Executed | Observed Result | Warnings / Notes |
| :--- | :--- | :--- | :--- |
| **`make check`** | `make check` | **`PASS` (`0` errors)** — `aarch64-indk` (`qemu`), `aarch64-indk` (`hanoip_hw`), `devmgr`, `testsuite` all clean | `0` cargo errors/warnings |
| **`make kernel` (QEMU)** | `make kernel` | **`PASS`** — Built `testsuite`, `initd`, `devmgr`, `logd`, `uxd` `.indbin` + `kernel` ELF (`7.36 s`) | Live QEMU execution **UNAVAILABLE** (`qemu-system-aarch64` / `indos-qemu` absent) |
| **`make kernel-hanoip` (Moto G60)** | `make kernel-hanoip` | **`PASS`** — Built `target/indos-hanoip-boot.img` (`3,051,520 B`), `boot-v3.img`, `vendor_boot.img` | `0` errors; silicon boot tested separately in `M0-C` |
| **`make perf-check`** | `make perf-check` | **`PASS`** (`3/3` `perf_budget::tests` + `userspace/ux` `aarch64` check) | `0` violations |
| **`workspace --lib`** | `cargo test --workspace --exclude aarch64-indk --lib` | **`PASS` (`153 passed; 0 failed`)** | `ais` 4, `devmgr` 1, `edit` 1, `init` 2, `logd` 1, `net` 6, `shell` 1, `store` 1, `testsuite` 1, `ux` 132, `indus_core` 3 |
| **`emulator_ui_test`** | `/tmp/indos_emu_base --test-threads=1` | **`PASS` (`155 passed; 0 failed`)** (`1.28 s`) | `0` failures |
| **`security_spine_ui_test`** | `/tmp/indos_sec_base` | **`PASS` (`61 passed; 0 failed`)** (`0.37 s`) | `0` failures |
| **`display_panel`** | `/tmp/indos_dp_base` | **`PASS` (`5 passed; 0 failed`)** (`0.00 s`) | `0` failures |
| **`services_host_test` (serialized)** | `/tmp/indos_svc_baseline --test-threads=1` | **`PASS` (`87 passed; 0 failed`)** (`0.06 s`) | Serialized via `--test-threads=1` |
| **`services_host_test` (parallel default)** | `/tmp/indos_svc_baseline` | **`FAIL` (`84 passed; 3 failed`)** (`0.05 s`) | Fails on `telephony.rs:347` (`Err(NoActiveCall)`), `services_host_test.rs:460`, `services_host_test.rs:112`; compiles with existing `ui/mod.rs` / `ui/tokens.rs` `unused_imports`/`dead_code` warnings under host test cfg |

---

## 4. `services_host_test` Failure Diagnosis Summary (Handoff to `M0-B`)

1. **`telephony.rs:347` intermittent/parallel failure (`86/87` / `84/87`):** `TELEPHONY_SVC` (`kernel/src/services/telephony.rs:165`) is global mutable state. Integration tests in `tools/services_host_test.rs` lock `GLOBAL_SVC_GUARD`, whereas `services::telephony::tests::*` run without locking `GLOBAL_SVC_GUARD` or any per-module test guard. Under parallel `rustc --test` execution, concurrent tests flip `active_phase` to `FailedHardware` or `Ended` between `dial_call` (`line 345`) and `toggle_mute` (`line 347`).
2. **Additional genuine semantic defects inside `telephony.rs`** (to be corrected strictly cleanly in `M0-B`):
   - `end_active_call()` and `toggle_mute()` both reuse identical `CallPhase::is_in_call()`, failing to distinguish **hangup semantics** (`Dialing | Alerting | Incoming | Active | Holding`) from **mute semantics** (`Active | Holding` only, or explicit valid state contract).
   - Missing `Dialing -> Alerting -> Active -> Holding` state transitions (`CallPhase::Active` was unreachable via public API), stale `active_call_id` / `muted` state across call boundaries, and unserialized `telephony::tests`.

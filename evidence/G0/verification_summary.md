# Gate G0 Verification Summary (`SP-01` / `SP-03` Remediation)

**Sprint References:** `SP-01` (Toolchain & Environment), `SP-03` (Evidence & Test Harness), `Gate G0`, `REQ-QA-201`, `REQ-QA-202`, `DEBT-06`  
**Captured Timestamp (UTC):** `2026-11-28T16:29:35Z`  
**Baseline Commit (prior to SP-01/SP-03 commit):** `2bbc531250bae1092c51cd10d0ccaefab3d5aa55` (`main`)  
**Host Environment:** `Darwin Sudhanshus-MacBook-Pro.local 27.2.0 Darwin Kernel Version 27.2.0: Thu Oct 15 00:02:46 PDT 2026; root:xnu-13432.41.4~25/RELEASE_ARM64_T6000 arm64` (`macOS 27.2.1`, `BuildVersion 26B131`)  
**Emulator Availability:** `NONE` — `qemu-system-aarch64` missing on `PATH`; `brew` and `/opt/homebrew` absent (`/opt` owned by `root:wheel`, `sudo -n true` exits `1: sudo: a password is required`); `/usr/local/bin/docker` (`Docker version 29.9.2`) daemon not running (`unix:///Users/dhan/.docker/run/docker.sock` missing).

---

## 1. Source & Frozen Artifacts Recorded (SHA-256)

| Artifact | Path | SHA-256 | Notes |
|---|---|---|---|
| Kernel ELF (`indk`) | `kernel/target/aarch64-unknown-none/debug/indk` | `393e82e0ab341423f6c5f010abc919d18889609b43c4b7fc5f11e84c11f74d4f` | `9,952,080 B` |
| Kernel BIN (`indk.bin`) | `kernel/target/aarch64-unknown-none/debug/indk.bin` | `74a6400f5552b1ccb90ba82ff305f260f533c48262ad6b01d865ba8fc652d1b5` | Effective raw binary tested |
| Moto G60 Boot Image | `target/indos-hanoip-boot.img` | `0452b179f87fb104eddceb216b7b7771d7c4fff0937b9ce92a795bfaab097d7b` | Boot packaging verified |
| Moto G60 Source DTB | `tools/hanoip_assets/hanoip.dtb` | `e22b4dbf87da80cea78ce5ef435a6d8769244802428d73c35312967462b39f0e` | `343,054 B`, FDT magic `0xd00dfeed` |
| Frozen Touch HAL | `kernel/src/hal/platform/geni_spi.rs` | `15320baec43af609168f7ba0b8fe7693dca97fee931fed4b076822082dda237b` | Untouched |
| Frozen Touch HAL | `kernel/src/hal/platform/ilitek_tddi.rs` | `48505431b577132d5537564c8037ec9b9e2afafc68632e35ae9a3cac681fa5d` | Untouched |
| Frozen Touch HAL | `kernel/src/hal/platform/touch_controller_core.rs` | `dcf40d8fd415e2bdecf23fe437b0c4ca52f328eefb14f3ed8f2a3784e0fbca5e` | Untouched |
| Frozen FW Converter | `tools/convert_fw.rs` | `475bd1efbbc19ee5588dc44299d1fa3b7b79eee64a9af1a40ad5a07819ea60ad` | Untouched |
| Frozen FW Blob | `tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin` | `3c73387bf55df9802f191880c4b702248bb4845f70c43dfe4e449ab5c65e8185` | Untouched |

---

## 2. SP-01 / SP-03 Verification Results (Pre-Commit Capture + Honest Classification)

| Check / Test | Command Executed | Exit Code | Expected | Observed | Verdict |
|---|---|---|---|---|---|
| Environment & Toolchain Probe | `./tools/bootstrap.sh` + system audit ([environment_check.log](file:///Users/dhan/IndOS/evidence/G0/environment_check.log)) | `0` *(bootstrap)* / `1` *(sudo)* | Rust `1.82.0` + Python 3 + Clang + QEMU check | Python `3.13.17`, Apple clang `21.0.0`, `rustc 1.82.0`, `cargo 1.82.0` OK; `qemu-system-aarch64` missing; `/opt/homebrew` & `brew` missing; `sudo -n true` requires password; Docker daemon stopped | **`PARTIAL / BLOCKED`** |
| Corrupt-Boot Anti-False-Positive Self-Test | `python3 ci/test_corrupt_boot.py --self-test` ([corrupt_boot_selftest.log](file:///Users/dhan/IndOS/evidence/G0/corrupt_boot_selftest.log)) | `0` | Exit `2` on `missing_127`/`stale_127`; exit `1` on `launch_fail_125`, `wrong_sha`, `no_log`, `boot_leaked`; exit `0` on `genuine_reject` | All 7 deterministic scenarios matched exact expected exit codes (`2, 2, 1, 1, 1, 1, 0`) | **`PASS`** |
| Live Corrupt-Boot Rejection Suite | `python3 ci/test_corrupt_boot.py --report evidence/G0/corrupt_boot_report.json` ([corrupt_boot_report.json](file:///Users/dhan/IndOS/evidence/G0/corrupt_boot_report.json)) | `2` | Fail loudly / report `BLOCKED` (`exit 2`) when emulator absent (never fake `PASS`) | All 3 cases (`corrupt_dtb_badmagic`, `corrupt_kernel_elf`, `corrupt_kernel_bin`) reported `BLOCKED` with `qemu_invoked: false`, exit `127`, suite exit `2` | **`BLOCKED`** *(Fail-loud behavior VERIFIED)* |
| QEMU Runner Negative Probe | `./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk --log /tmp/indos_g0_probe.log --meta evidence/G0/run_qemu_probe.meta.json` ([run_qemu_probe.meta.json](file:///Users/dhan/IndOS/evidence/G0/run_qemu_probe.meta.json)) | `127` | Non-zero exit (`127`), no stale log kept, explicit metadata JSON | Exited `127`, `/tmp/indos_g0_probe.log` absent, metadata recorded `"emulator_available": false`, `"qemu_invoked": false` | **`BLOCKED`** *(Runner integrity VERIFIED)* |
| Test Harness Self-Test | `make test-harness` | `0` | Positive + negative golden comparator + unified diff checks pass | All checks passed (`exit 0`) | **`PASS`** |
| Dual-Granule QEMU Gate | `python3 ci/verify_dual_granule_qemu.py` | `127` | Live QEMU session or fail loudly without corrupting `docs/evidence/` | Exited `127` cleanly after building images; historical `docs/evidence/DEF-MMU-002-*` logs preserved intact | **`BLOCKED`** |
| Cold-Boot Matrix Harness | `python3 ci/cold_boot_matrix.py` | `1` | Fail loudly if golden reference missing / QEMU missing | Exited `1` (`golden reference log missing at docs/evidence/golden-boot-sp09.log`) | **`FAIL / BLOCKED`** |

---

## 3. Gate G0 Determination & Remaining Blockers

1. **What Is Fixed (`SP-03` Harness Integrity):**
   - `tools/run_qemu.sh` no longer swallows child failures with `sys.exit(0)`, deletes stale `--log`/`--meta` before execution, updates the default stop pattern from stale `'SP61_SHELL2_READY'` to `'Kernel initialization complete. Entering runtime.'`, matches markers across chunk reads, and emits verifiable JSON metadata (`run_nonce`, `emulator_available`, `qemu_invoked`, `supplied_target_sha256`, `supplied_dtb_sha256`, `qemu_returncode`).
   - `ci/test_corrupt_boot.py` no longer skips failure on `exit 127` or reads pre-existing `evidence/G1/` logs; it isolates all inputs/logs in a temporary directory, tests genuine corrupt DTB (`0xdeadbeef`), corrupt ELF (`0xdeadbeef`), and truncated/zeroed binary derived from verified source artifacts, enforces runner metadata + SHA-256 + nonce matching, distinguishes `BLOCKED (2)` from `FAIL (1)`, and passes its 7-case `--self-test`.
   - `ci/cold_boot_matrix.py` and `ci/verify_dual_granule_qemu.py` run QEMU into isolated staging directories and abort cleanly on missing QEMU without reading or deleting tracked historical logs.
2. **What Remains Blocked (`SP-01` & Live `Gate G0` QEMU Proof):**
   - Host administrator action is required either to install Homebrew + `qemu` (`qemu-system-aarch64`) natively on macOS ARM64 or to start Docker Desktop and build `tools/Containerfile` (`indos-qemu`).
   - Until a live emulator is available, `Gate G0` and `SP-01` remain **`PARTIAL / BLOCKED`** and live QEMU boot verification (`make qemu-boot`, `ci/test_corrupt_boot.py` exit `0`, `ci/verify_dual_granule_qemu.py` exit `0`) cannot pass.

# Gate G0 Verification Summary (`SP-01` / `SP-03` Remediation & Missing Evidence Investigation)

**Sprint References:** `SP-01` (Toolchain & Environment), `SP-03` (Evidence & Test Harness), `Gate G0`, `REQ-QA-201`, `REQ-QA-202`, `DEBT-06`, `DEBT-10`  
**Initial Capture Timestamp (UTC):** `2026-11-28T16:29:35Z` (at `2bbc531250bae1092c51cd10d0ccaefab3d5aa55`; `SP-01`/`SP-03` commit: `d59dbfa1d4e06acb1f11f1a00f2e709cb4ae52fa`)  
**Follow-Up Verification Timestamp (UTC):** `2026-11-28T16:50:05Z`  
**Host Environment:** `Darwin Sudhanshus-MacBook-Pro.local 27.2.0 Darwin Kernel Version 27.2.0: Thu Oct 15 00:02:46 PDT 2026; root:xnu-13432.41.4~25/RELEASE_ARM64_T6000 arm64` (`macOS 27.2.1`, `BuildVersion 26B131`)  
**Emulator Availability Blocker (`SP-01`):** `NONE` — Homebrew (`brew`, `/opt/homebrew`) absent; native `qemu-system-aarch64` absent; `/opt` is owned by `root:wheel` and `sudo -n true` exits `1` (`sudo: a password is required`); `/usr/local/bin/docker` (`Docker version 29.9.2`) is installed cleanly, **but the Docker daemon socket `unix:///Users/dhan/.docker/run/docker.sock` is unavailable** (`connect: no such file or directory`). Admin permission is required to install QEMU or start the Docker daemon.

---

## 1. Source, Kernel Capture & Frozen Asset Digests (SHA-256)

| Artifact | Path | SHA-256 | Notes |
|---|---|---|---|
| Kernel ELF (`indk`, `2bbc531` capture) | `kernel/target/aarch64-unknown-none/debug/indk` | `393e82e0ab341423f6c5f010abc919d18889609b43c4b7fc5f11e84c11f74d4f` | Pre-`d59dbfa` build tested in `corrupt_boot_report.json` (`d59dbfa` rebuild updates embedded `GIT_SHA` -> `527a622...`) |
| Kernel BIN (`indk.bin`, `2bbc531` capture) | `kernel/target/aarch64-unknown-none/debug/indk.bin` | `74a6400f5552b1ccb90ba82ff305f260f533c48262ad6b01d865ba8fc652d1b5` | Pre-`d59dbfa` effective binary (`d59dbfa` rebuild -> `bc93972...`) |
| Moto G60 Boot Image (`2bbc531` capture) | `target/indos-hanoip-boot.img` | `0452b179f87fb104eddceb216b7b7771d7c4fff0937b9ce92a795bfaab097d7b` | Pre-`d59dbfa` build (`d59dbfa` rebuild -> `149d4b0...`) |
| Moto G60 Source DTB | `tools/hanoip_assets/hanoip.dtb` | `e22b4dbf87da80cea78ce5ef435a6d8769244802428d73c35312967462b39f0e` | `343,054 B`, FDT magic `0xd00dfeed` |
| Frozen Touch HAL | `kernel/src/hal/platform/geni_spi.rs` | `15320baec43af609168f7ba0b8fe7693dca97fee931fed4b076822082dda237b` | Untouched |
| Frozen Touch HAL | `kernel/src/hal/platform/ilitek_tddi.rs` | `48505431b577132d5537564c8037ec9b9e2afafc68632e35ae9a3cac681fa5d` | Untouched |
| Frozen Touch HAL | `kernel/src/hal/platform/touch_controller_core.rs` | `dcf40d8fd415e2bdecf23fe437b0c4ca52f328eefb14f3ed8f2a3784e0fbca5e` | Untouched |
| Frozen FW Converter | `tools/convert_fw.rs` | `475bd1efbbc19ee5588dc44299d1fa3b7b79eee64a9af1a40ad5a07819ea60ad` | Untouched |
| Frozen FW Blob | `tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin` | `3c73387bf55df9802f191880c4b702248bb4845f70c43dfe4e449ab5c65e8185` | Untouched |

---

## 2. Missing Historical Artifact Investigation (`efe308b` Purge Provenance)

All four missing artifact paths surfaced during post-`d59dbfa` verification (plus sibling deliverables) exist in Git prior to `efe308b` (`2026-11-05`, `"refactor: purge all mock hardware drivers, fake UI theater, and synthetic sprint artifacts"`), where they were **intentionally purged**:

| Missing Artifact | Origin Commit | Purged In | Preserved Hash / Suitability Finding | Recovery Decision |
|---|---|---|---|---|
| `docs/evidence/golden-boot-sp09.log` | `8ec54c9` (Oct 26) | `efe308b` | SHA `4de28604...` matches `evidence/SP-09/manifest.json` & historical Oct-26 `evidence/G1/cold_boots/boot_01..20.log`. **Unsuitable for current kernel:** expects legacy `[INFO ] mm: Discovered RAM base:` whereas current `kernel/src/verification.rs:64` prints `Allocator window base:`. | **Do not restore / do not substitute.** `ci/cold_boot_matrix.py` explicitly classifies missing ref + missing QEMU as `BLOCKED / MISSING PREREQUISITE` (`exit 2`). |
| `docs/evidence/SP-15-validation.md` *(and `golden-boot-sp15.log`)* | `032c5fe` (Oct 26) | `efe308b` | `efe308b~1` blobs match `evidence/G2/manifest.json` (`9b25a568...`, `ecda6bc9...`). Historical Oct-26 prose/log cannot ratify Gate G2 without live QEMU re-execution. | **Do not restore.** `ci/verify_g2.py` lists all missing items and exits `2` (`BLOCKED / MISSING PREREQUISITE`) without regenerating `evidence/G2/manifest.json`. |
| `docs/evidence/golden-boot-sp31.log` *(and `SP-24..31-validation.md`)* | `b4e5e3e` (Oct 27) | `efe308b` | `efe308b~1` blobs match `evidence/G4/manifest.json` (`55f1c37d...`, 8 validation reports). Purged intentionally in `efe308b`. | **Do not restore.** `ci/verify_g4.py` lists all 9 missing items and exits `2` (`BLOCKED / MISSING PREREQUISITE`) without overwriting `evidence/G4/`. |
| `docs/evidence/SP-32-validation.md` *(and `SP-33..40-validation.md`, `ci/verify_sp32..40.py`)* | `4986a93`..`29d5cf0` (Oct 27) | `efe308b` | `efe308b~1` blobs match `evidence/G5/manifest.json`; tested kernel-side mirrors (`kernel/src/userspace/`) rather than true EL0 processes. `Gate G5` is explicitly `PARTIAL / DISPUTED` (`UPDATED_SPRINT_STATUS.md`, `DEBT-10`). | **Do not restore.** `ci/verify_g5.py` lists all 18 missing items and exits `2` (`BLOCKED / MISSING PREREQUISITE`), keeping `G5` `PARTIAL/DISPUTED`. |

---

## 3. `SP-01` / `SP-03` & Harness Classification Summary

- [tools/run_qemu.sh](file:///Users/dhan/IndOS/tools/run_qemu.sh): Exits `127` when emulator/daemon absent, deletes pre-existing logs/metadata, supports `--check`, `--meta`, `--no-bin-fallback`, and propagates real QEMU exit codes.
- [ci/test_corrupt_boot.py](file:///Users/dhan/IndOS/ci/test_corrupt_boot.py): `7/7` `--self-test` traps pass (`exit 0`); live execution returns `BLOCKED` (`exit 2`, [corrupt_boot_report.json](file:///Users/dhan/IndOS/evidence/G0/corrupt_boot_report.json)).
- [ci/cold_boot_matrix.py](file:///Users/dhan/IndOS/ci/cold_boot_matrix.py): Audits `kernel_elf`, `golden_path`, and `./tools/run_qemu.sh --check` upfront; returns `exit 2` (`BLOCKED / MISSING PREREQUISITE`) cleanly when prerequisites are absent and `exit 1` (`FAIL`) only for actual QEMU runtime boot regressions.
- [ci/verify_g2.py](file:///Users/dhan/IndOS/ci/verify_g2.py), [ci/verify_g4.py](file:///Users/dhan/IndOS/ci/verify_g4.py), [ci/verify_g5.py](file:///Users/dhan/IndOS/ci/verify_g5.py): Report all missing `efe308b`-purged deliverables/sub-verifiers explicitly with `exit 2` (`BLOCKED / MISSING PREREQUISITE`) rather than ambiguous `exit 1` failure or fake gate ratification.
- `SP-01` and `Gate G0` remain **`PARTIAL / BLOCKED`** until an administrator installs native `qemu-system-aarch64` via Homebrew or starts Docker Desktop and builds `tools/Containerfile` (`indos-qemu`).

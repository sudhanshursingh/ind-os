# Gate G0 Verification Summary (`SP-01` / `SP-03` Live QEMU Unblock & Closure)

**Sprint References:** `SP-00..03`, `Gate G0`, `REQ-QA-201`, `REQ-QA-202`, `DEBT-06`, `DEBT-10`  
**Verification Timestamp (UTC):** `2026-11-28T20:35:41Z`  
**Host Environment:** `Darwin Sudhanshus-MacBook-Pro.local 27.2.0 Darwin Kernel Version 27.2.0: Thu Oct 15 00:02:46 PDT 2026; root:xnu-13432.41.4~25/RELEASE_ARM64_T6000 arm64` (`rustc 1.82.0`, Apple Clang `21.0.0`, Python `3.13.17`)  
**Emulator Status (`SP-01` / `DEBT-06` RESOLVED):** `./tools/run_qemu.sh --check` exits `0` via `docker-qemu` (`/usr/local/bin/docker`, `indos-qemu:latest` `b8d2cb9ee08d`, **QEMU emulator version `11.0.3`**). Native `qemu-system-aarch64` / Homebrew remains absent on host, while containerized QEMU `indos-qemu` provides full reproducible ARM64 `virt` (`cortex-a76`) execution.

---

## 1. Gate G0 Remediation Fixes Landed

1. [tools/run_qemu.sh](file:///Users/dhan/IndOS/tools/run_qemu.sh): Added `map_host_path_for_docker()` so out-of-workspace temporary `-kernel` and `-dtb` paths (e.g., macOS `/var/folders/...` created by `ci/test_corrupt_boot.py`) are staged safely inside `${WORKSPACE_ROOT}/.qemu_stage.XXXXXX` (cleaned via `EXIT`/`INT`/`TERM` trap) for Docker `/workspace` mounts, while recording SHA-256 digests of the original host `TARGET_IMAGE` and `HOST_DTB_PATH`.
2. [ci/test_corrupt_boot.py](file:///Users/dhan/IndOS/ci/test_corrupt_boot.py): Preserved ELF magic (`\x7fELF`) while corrupting ELF machine/headers (`e_machine = 0xDEAD`, `e_phnum = 99`) so QEMU invokes its ELF loader and deterministically rejects the image (`Couldn't load elf ... incompatible architecture`), and removed `"couldn't open dtb"` false matches while guarding against file-not-found / open errors.
3. [ci/verify_dual_granule_qemu.py](file:///Users/dhan/IndOS/ci/verify_dual_granule_qemu.py): Set `QEMU_STOP_PATTERN="MMU Hardware Diagnostic PASSED."` when executing `indk-mmudiag` so clean diagnostic completion exits `0` immediately instead of timing out waiting for the runtime banner.

---

## 2. Live Execution & Serial Inspection Results

| Check / Suite | Command | Outcome | Key Observed Evidence |
|---|---|---|---|
| Host toolchain & QEMU check | `./tools/bootstrap.sh` + `./tools/run_qemu.sh --check --meta evidence/G0/run_qemu_probe.meta.json` | **PASS (`exit 0`)** | [environment_check.log](file:///Users/dhan/IndOS/evidence/G0/environment_check.log), [run_qemu_probe.meta.json](file:///Users/dhan/IndOS/evidence/G0/run_qemu_probe.meta.json) |
| Test harness self-test | `make test-harness` | **PASS (`exit 0`)** | Golden comparator exact/regex pass + loud negative failure & diff |
| Corrupt-boot self-test | `python3 ci/test_corrupt_boot.py --self-test` | **PASS (`7/7`, `exit 0`)** | [corrupt_boot_selftest.log](file:///Users/dhan/IndOS/evidence/G0/corrupt_boot_selftest.log) |
| Corrupt-boot live QEMU | `python3 ci/test_corrupt_boot.py --report evidence/G0/corrupt_boot_report.json` | **PASS (`3/3`, `exit 0`)** | DTB reject (`rc=1`), ELF loader reject (`rc=1`), zeroed bin timeout (`rc=124`), all `qemu_invoked=true` ([corrupt_boot_report.json](file:///Users/dhan/IndOS/evidence/G0/corrupt_boot_report.json)) |
| Dual-granule host math + builds | `python3 ci/verify_dual_granule.py` | **PASS (`exit 0`)** | `TCR_EL1`, ARM/Qualcomm MIDRs, `16KB`/`4KB` page tables, dual targets (`indk`, `hanoip`) |
| Dual-granule + SMP + `mmudiag` live QEMU | `python3 ci/verify_dual_granule_qemu.py` | **PASS (`exit 0`)** | `10/10` MMU markers, `Stage 104`, `-smp 2`, `indk-mmudiag` `4/4` `[HW]` markers (`docs/evidence/DEF-MMU-002-*`) |
| Live single-core serial inspection | `./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk --timeout 5` | **PASS (`exit 0`, `712 ms`)** | `883` lines: DTB `0x48000000` (`0xd00dfeed`, `512 MB`), `32768` 16KB frames (`0x40000000`), `VBAR_EL1`, `GICv2` + `100 Hz` timer, `Stage 105`, `SP42`, zero panics ([qemu_boot.log](file:///Users/dhan/IndOS/evidence/G0/qemu_boot.log)) |
| Live `-smp 4` serial inspection | `./tools/run_qemu.sh ... --smp 4 --timeout 5` | **PASS (`exit 0`, `826 ms`)** | `887` lines, clean boot through `SP-42` ([qemu_smp4.log](file:///Users/dhan/IndOS/evidence/G0/qemu_smp4.log)) |
| Extended post-runtime soak (5s) | `QEMU_STOP_PATTERN="__HOLD_POST_RUNTIME__"` `--timeout 5` | **PASS (`rc=124` held full `5126 ms`)** | Zero panics, translation/permission faults, or reboots post-runtime ([qemu_stability.log](file:///Users/dhan/IndOS/evidence/G0/qemu_stability.log)) |
| Canonical `make qemu-boot` | `make qemu-boot` | **PASS (`exit 0`)** | Rebuilds `indk` + `indk.bin` and boots cleanly |

---

## 3. Verified Artifact & Frozen Asset Digests (SHA-256)

| Artifact | Path | SHA-256 |
|---|---|---|
| Kernel ELF (`indk`) | `kernel/target/aarch64-unknown-none/debug/indk` | `29eee9b7c59fbd0bff1012e97d3d3612f86799640a6b556e5032377ef9b1eb6c` |
| Kernel BIN (`indk.bin`) | `kernel/target/aarch64-unknown-none/debug/indk.bin` | `ca26de121e75b8ef3030b63de4398e0640bd31a54e5f727475231f375494710b` |
| Moto G60 Boot Image | `target/indos-hanoip-boot.img` | `048d697a2a12df761c5767c54d3fc7239289aea55e82d4830a354e63d1410c8b` |
| Moto G60 MMU Diag Image | `target/indos-hanoip-mmudiag.img` | `fcab3d69e7683f001812c93ba933afcdf876a99915c2f8a234bb093f66c3ceb1` |
| QEMU Runner | `tools/run_qemu.sh` | `50a7d1f04ef1c00fe5b8f726e82859e7868a8d5866a09a69fe5340532ad1b946` |
| Corrupt-Boot Suite | `ci/test_corrupt_boot.py` | `c42a9a7335f7985e24d5c7ae5fa21f98521966a65fa3506ed4914f40f9c7fc61` |
| Dual-Granule QEMU Gate | `ci/verify_dual_granule_qemu.py` | `2fd8bb6df2709a6e50c2b9c507db3e6cbc870219fa10278adbb8a0d990b7a780` |
| Frozen Touch HAL | `kernel/src/hal/platform/geni_spi.rs` | `15320baec43af609168f7ba0b8fe7693dca97fee931fed4b076822082dda237b` |
| Frozen Touch HAL | `kernel/src/hal/platform/ilitek_tddi.rs` | `48505431b577132d5537564c8037ec9b9e2afafc68632e35ae9a3cac681fa5d` |
| Frozen Touch HAL | `kernel/src/hal/platform/touch_controller_core.rs` | `dcf40d8fd415e2bdecf23fe437b0c4ca52f328eefb14f3ed8f2a3784e0fbca5e` |
| Frozen FW Converter | `tools/convert_fw.rs` | `475bd1efbbc19ee5588dc44299d1fa3b7b79eee64a9af1a40ad5a07819ea60ad` |
| Frozen FW Blob | `tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin` | `3c73387bf55df9802f191880c4b702248bb4845f70c43dfe4e449ab5c65e8185` |

---

## 4. Gate G0 Closure Distinction

- **Technical / CI / QEMU Verification (`SP-00..03`):** **PASS (`EMULATOR VERIFIED`)**.
- **Historical `efe308b` Purge Policy (`DEBT-10`):** Purged Oct-26/27 docs (`golden-boot-sp09.log`, `SP-15-validation.md`, `golden-boot-sp31.log`, `SP-32..40-validation.md`) remain unrestored until regenerated from live QEMU execution in Gates `G1`–`G5`.
- **Open Governance Item (`§19.2`):** `PEN-012` (repository visibility) remains `Open` in [register.md](file:///Users/dhan/IndOS/docs/DECISIONS/register.md), and formal Founder two-person signature (`REQ-GOV-106`) on [gate-G0-dec001-review.md](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G0-dec001-review.md) awaits Founder review.

# IND OS — M7 Complete UFS Storage Hardware Integration & Persistent IndFS Acceptance Results

- **Verification Date:** `2026-12-16`
- **Build Cleanliness:** `make check` (`0` errors, `0` warnings), `make perf-check`, `ci/verify_dual_granule.py`, `make kernel`, `make kernel-hanoip` all exited `0`.
- **Frozen Baseline Verification:** `git diff --stat -- kernel/src/drivers/geni_spi.rs kernel/src/drivers/ilitek_tddi.rs kernel/src/drivers/touch_controller_core.rs` returned empty (`0` changed lines on `29e34ad`).

---

## 1. Build & Static Architecture Gates

| Check | Outcome | Observed Result |
| :--- | :---: | :--- |
| `make check` | **PASS** | `All targets checked clean` (`0` errors, `0` warnings) |
| `make perf-check` | **PASS** | Static `INV-COMP-002` scan + `perf_budget` unit tests (`3/3`) + bare-metal `ux` check |
| `python3 ci/verify_dual_granule.py` | **PASS** | TCR_EL1 (`16K` kernel / `4K` user), L2 32M blocks, slab geometry, generic + `hanoip` builds |
| `make kernel` | **PASS** | QEMU `aarch64` kernel + 5 standalone `.indbin` EL0 binaries |
| `make kernel-hanoip` | **PASS** | `target/indos-hanoip-boot.img` (`3,493,888` B, SHA-256 `be1bd66eb41aeacd22c9392200a8ce7447d55f280f1b342c5199522fba983d15`), `boot-v3.img` (`3,149,824` B), `vendor_boot.img` (`348,160` B) |

---

## 2. Host Unit & Integration Regression Suites (`892/892` Passed across `17` Suites)

| Suite | Command / Flags | Result |
| :--- | :--- | :---: |
| `tools/m7_storage_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`138/138` PASS** |
| `kernel/src/drivers/ufshci.rs` | `--test` (includes `m7_multiblock_descriptors_rc16_and_tm_abort`) | **`10/10` PASS** |
| `kernel/src/mm/dtb.rs` | `--test` | **`23/23` PASS** |
| `tools/diagnostics_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`13/13` PASS** |
| `tools/services_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`88/88` PASS** |
| `tools/bt01_obex_transfer_test.rs` | `INDK_PLATFORM=virt` | **`73/73` PASS** |
| `tools/emulator_ui_test.rs` | `-O --test-threads=1` | **`155/155` PASS** |
| `tools/exception_context_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`8/8` PASS** |
| `tools/m1b_panic_ramoops_test.rs` | `INDK_PLATFORM=virt` | **`6/6` PASS** |
| `tools/m1c_sync_host_test.rs` | `--test-threads=1` | **`6/6` PASS** |
| `tools/m1d_gic_sre_host_test.rs` | `--test` | **`9/9` PASS** |
| `tools/m1e_cpu_errata_host_test.rs` | `--test` | **`4/4` PASS** |
| `tools/m2_memory_recovery_test.rs` | `--test-threads=1` | **`44/44` PASS** |
| `tools/m3_memory_scalability_test.rs` | `--test-threads=1` | **`95/95` PASS** |
| `tools/m4_el0_foundation_test.rs` | `--test-threads=1` | **`96/96` PASS** |
| `tools/m6_smp_host_test.rs` | `--test-threads=1` | **`63/63` PASS** |
| `tools/security_spine_ui_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`61/61` PASS** |
| **Total Host Tests** | **17 independent Rust test binaries** | **`892/892` PASS (`0` failed, `0` skipped)** |

---

## 3. QEMU ARM64 Live Kernel, Persistent Storage & EL0 Matrix Results

### A. 5-Configuration SMP / GIC / EL Matrix (`Stage 164`–`167` & `Stage 162`)

| Configuration | Exit | Stage 165 (`SGI/TLB/ASID`) | Stage 166 (`Parallel EL0`) | Stage 167 (`M7 EL0 VFS`) | Stage 162 (`M4`) |
| :--- | :---: | :--- | :--- | :--- | :---: |
| `--smp 1 -M virt,gic-version=2` | `0` | *Single-CPU skip* | *Single-CPU skip* | `ack=0xcafe0007`, `iso=0xcafe0008`, `leaks=0` **PASS** | **PASS** |
| `--smp 2 -M virt,gic-version=2` | `0` | `rx0=1`, `acks=1`, `2->3` **PASS** | `CPU 0` + `CPU 1`, `leaks=0` **PASS** | `ack=0xcafe0007`, `iso=0xcafe0008`, `leaks=0` **PASS** | **PASS** |
| `--smp 4 -M virt,gic-version=2` | `0` | `rx0=3`, `acks=3`, `2->3` **PASS** | `CPU 0` + `CPU 1`, `leaks=0` **PASS** | `ack=0xcafe0007`, `iso=0xcafe0008`, `leaks=0` **PASS** | **PASS** |
| `--smp 4 -M virt,gic-version=3` | `0` | `rx0=3`, `acks=3`, `2->3` **PASS** | `CPU 0` + `CPU 1`, `leaks=0` **PASS** | `ack=0xcafe0007`, `iso=0xcafe0008`, `leaks=0` **PASS** | **PASS** |
| `--smp 4 -M virt,gic-version=3,virtualization=on` | `0` | `rx0=3`, `acks=3`, `2->3` **PASS** | `CPU 0` + `CPU 1`, `leaks=0` **PASS** | `ack=0xcafe0007`, `iso=0xcafe0008`, `leaks=0` **PASS** | **PASS** |

### B. Persistent VirtIO-BLK Cross-Reboot E2E Verification
- **`python3 ci/verify_persistent_qemu.py` (`1 MiB` / `256` blocks):** **`10/10` PASS** (`155/155` UI tests, Boot 1 `persist_seed` -> Boot 2 `persist_verify` restored `boot=2`, `cal_crc=0x192ebf4f`, `contacts_crc=0xbe9b3709`, `netcfg_crc=0x1c3018fa`, `posture=Persistent`, and PNG frame captures).
- **Scaled `16 MiB` (`4,096` blocks `> 1024`-block legacy cap) VirtIO-BLK 2-Boot Test:**
  - Boot 1 (`-append persist_seed`): `[PERSIST-BOOT] disk=1 slot=31 ver=1 blocks=4096 formatted=true mounted_existing=false boot=1 writes=322 flushes=45 posture=Persistent`, followed by `[STAGE:167_M7_STORAGE_VFS_EL0_PASS] ... sim_mounted=false, leaks=0 PASS`.
  - Boot 2 (`-append persist_verify`, fresh QEMU VM & RAM): `[PERSIST-BOOT] disk=1 slot=31 ver=1 blocks=4096 formatted=false mounted_existing=true boot=2 settings=true cal_events=2 cal_crc=0x192ebf4f notes=true contacts=2 wifi=1 netcfg_crc=0x1c3018fa reads=24 writes=23 flushes=2 posture=Persistent`, plus `[STAGE:167_M7_STORAGE_VFS_EL0_PASS] ... sim_mounted=false, leaks=0 PASS`.

---

## 4. Physical Motorola Moto G60 (`ZD2225QGHM`) Verification Record

- **Device Probe:** `fastboot -s ZD2225QGHM getvar product` -> `product: hanoip`.
- **Non-Destructive Temporary Boot (`fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img`):**
  - Image: `target/indos-hanoip-boot.img` (`3,493,888` B, SHA-256 `be1bd66eb41aeacd22c9392200a8ce7447d55f280f1b342c5199522fba983d15`)
  - Result: `Sending 'boot.img' (3412 KB) OKAY [0.080s]`, `Booting OKAY [10.218s]` (`rc=0`).
- **Physical Verification Status:** Boot handoff confirmed non-destructively. Physical SM7150 UFS `128 GB` geometry/LUN readouts, physical GPT partition inventory, and live physical screenshot saving on `ZD2225QGHM` remain **UNVERIFIED** pending direct on-device visual/Diagnostics inspection or USB CDC-ACM readback.

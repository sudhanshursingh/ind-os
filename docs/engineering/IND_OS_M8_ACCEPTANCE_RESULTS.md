# IND OS — M8 Physical Touchscreen Bring-up & Input Stabilisation Acceptance Results

- **Verification Date:** `2026-12-16`
- **Build Cleanliness:** `make check` (`0` errors, `0` warnings), `make perf-check`, `python3 ci/verify_dual_granule.py`, `make kernel`, and `make kernel-hanoip` all exited `0`.
- **Candidate Physical Boot Image:** `target/indos-hanoip-boot.img` (`3,510,272` bytes / `3.35 MB`, SHA-256 `fa6397253a138f80d22b06f94b313181c5b82d75bd52b6714e1fa277cfc2b3c4`).

---

## 1. Build, CI & QEMU Verification (`PASS`)

| Check | Outcome | Observed Result |
| :--- | :---: | :--- |
| `make check` | **PASS** | `All targets checked clean` (`0` errors, `0` warnings) |
| `make perf-check` | **PASS** | `INV-COMP-002` scan + `perf_budget::tests` (`3/3`) + bare-metal `ux` check |
| `python3 ci/verify_dual_granule.py` | **PASS** | TCR_EL1 (`16K` kernel / `4K` user), L2 32M blocks, slab geometry, generic + `hanoip` builds |
| `make kernel-hanoip` | **PASS** | `target/indos-hanoip-boot.img` (`3,510,272` B, SHA-256 `fa6397253a138f80d22b06f94b313181c5b82d75bd52b6714e1fa277cfc2b3c4`) |
| `python3 ci/verify_persistent_qemu.py` | **PASS** | `10/10` (`155/155` UI persistence + Boot 1 seed + Boot 2 IndFS restore + PNG captures) |
| **QEMU 5-Config Matrix (`tools/run_qemu.sh`)** | **PASS** | `smp=1 GICv2`, `smp=2 GICv2`, `smp=4 GICv2`, `smp=4 GICv3 EL1`, `smp=4 GICv3+virt EL2`: `STAGE:152`, `STAGE:155`, `STAGE:162`, `STAGE:163`, `STAGE:167` all `exit=0` |

---

## 2. Host Test Suites Verified After Final Edit

| Suite | Flags | Observed Result |
| :--- | :--- | :---: |
| `tools/m8_touch_host_test.rs` *(new M8 suite)* | `-O --test-threads=1` | **`73/73` PASS** |
| `kernel/src/hal/platform/geni_spi.rs` | `--test` | **`2/2` PASS** |
| `kernel/src/hal/platform/touch_controller_core.rs` | `--test` | **`3/3` PASS** |
| `tools/emulator_ui_test.rs` | `-O --test-threads=1` | **`155/155` PASS** |
| `tools/m7_storage_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`138/138` PASS** |
| `kernel/src/drivers/ufshci.rs` | `--test` | **`10/10` PASS** |
| `kernel/src/mm/dtb.rs` | `--test` | **`23/23` PASS** |
| `tools/diagnostics_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`13/13` PASS** |
| `tools/services_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`88/88` PASS** |
| `tools/bt01_obex_transfer_test.rs` | `INDK_PLATFORM=virt` | **`73/73` PASS** |
| `tools/exception_context_host_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`8/8` PASS** |
| `tools/m1b_panic_ramoops_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`6/6` PASS** *(note: `5/6` without `--test-threads=1` due to shared globals)* |
| `tools/m1c_sync_host_test.rs` | `--test-threads=1` | **`6/6` PASS** |
| `tools/m1d_gic_sre_host_test.rs` | `--test` | **`9/9` PASS** |
| `tools/m1e_cpu_errata_host_test.rs` | `--test` | **`4/4` PASS** |
| `tools/m2_memory_recovery_test.rs` | `--test-threads=1` | **`44/44` PASS** |
| `tools/m3_memory_scalability_test.rs` | `--test-threads=1` | **`95/95` PASS** |
| `tools/m4_el0_foundation_test.rs` | `--test-threads=1` | **`96/96` PASS** |
| `tools/m6_smp_host_test.rs` | `--test-threads=1` | **`63/63` PASS** |
| `tools/security_spine_ui_test.rs` | `INDK_PLATFORM=virt --test-threads=1` | **`61/61` PASS** |

---

## 3. Physical Moto G60 (`ZD2225QGHM`) Boot & Acceptance Checklist

- **Non-Destructive Fastboot Boot:** `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` -> **`Sending 'boot.img' (3428 KB) OKAY [0.080s]`**, **`Booting OKAY [10.220s]`**.
- **Physical Touch Behaviour:** **`UNVERIFIED / PENDING USER INTERACTION`** (`usb_dwc3` deferred by default, no automated touch injector exists on physical digitizer).

### User Physical Verification Procedure on `ZD2225QGHM`
1. Observe the booted Home UI on Moto G60 (`ZD2225QGHM`).
2. Tap UI controls and open **Touch Test** / **Hardware Diagnostics**; confirm whether touch responds immediately and inspect the TDDI/IRQ/SPI counters.
3. Touch all **4 corners** (`(0,0)`, `(1079,0)`, `(0,2459)`, `(1079,2459)`) and drag along **all 4 borders** and **diagonal lines**; confirm continuous tracking without missing regions or stuck contacts.
4. Swipe down **Quick Panel** repeatedly, scroll **Settings**, launch **Touch Test**, test **2 simultaneous fingers** (verify lifting one finger does not prematurely fire a tap or freeze the other), leave idle 5s, and test touch recovery after brightness adjustments.

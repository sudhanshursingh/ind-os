# IND OS — M5 Acceptance Results

- **Verification Date:** `2026-12-15` (all checks executed **after final source edit**)
- **Baseline:** `81d3e05` + `M0..M5` working tree

---

## 1. Physical Moto G60 (`ZD2225QGHM`) Verification Status

| Step | Observed Command / Result | Status |
| :--- | :--- | :--- |
| Device Detection | `/Users/dhan/Downloads/platform-tools/fastboot -s ZD2225QGHM getvar product` -> `product: hanoip`, `current-slot: a` | **VERIFIED** |
| Non-Destructive Boot | `/Users/dhan/Downloads/platform-tools/fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` -> `Sending 'boot.img' (3236 KB) OKAY [0.078s]`, `Booting OKAY [10.227s]`, `Finished. Total time: 10.305s` | **HANDOFF VERIFIED** |
| Post-Boot Watchdog Liveness | Subsequent `fastboot devices` returned empty (phone stayed booted in IndOS without resetting to fastboot) | **OBSERVED** |
| USB CDC-ACM Serial Capture | No `/dev/cu.usbmodem*` device (`usb_dwc3::init()` isolated/deferred per `event_loop.rs:715`) | **UNAVAILABLE / DEFERRED** |
| Live Screen / Touch / `M5-EL0` Diagnostics Readback | Visual display, touch, `ramoops_tail` (`M5-EL0` / `M5-GIC` / `M5-CORE0`), and coexist execution on physical panel | **PENDING ON-DEVICE VISUAL CONFIRMATION** |

### Exact On-Device Visual Verification Procedure (for Physical Screen Check)
1. Confirm IndOS Home Screen renders cleanly full-screen (`1080x2460`) with zero unexpected ~2s dimming after taps.
2. Test corner/edge touch reachability and Quick Panel pull-down without rectangular tearing.
3. Open **Settings -> Developer Diagnostics** and read the `ramoops` footer line (`ramoops_tail`, row `y=2296`): confirm `[M5-EL0]` (`autonomous M4 EL0 + Stage 162/163 verified; coexisting with display/touch`) rather than any `[PANIC]` or `BLOCKED` message.

---

## 2. Live QEMU ARM64 Verification Matrix (`QEMU_STOP_PATTERN="STAGE:163_M5_COEXIST_EL0_PASS"`)

All 4 QEMU hardware/memory topologies passed cleanly (`exit 0`) after the final code edit:

| QEMU Configuration | Accounting (KiB) | Verified Stages & Telemetry |
| :--- | :--- | :--- |
| `--mem 512M --machine virt,gic-version=2` | `installed=524288`, `allocatable=518496` | `STAGE:152_EL0_TESTSUITE_PASS`, `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS`, `STAGE:162_M4_EL0_FOUNDATION_PASS` (`4` reaped, `idle=+1`, `wakeups=+1`, `0` leaks), **`STAGE:163_M5_COEXIST_EL0_PASS`** (`reaped=2`, `switches=57`, `leaks=0`) |
| `--mem 6G --machine virt,gic-version=2` | `installed=6291456`, `allocatable=6280000` | All Stages `01..163` (`exit 0`, `6 GiB` DRAM + `>4 GiB` PA RW verified) |
| `--mem 6G --machine virt,gic-version=3` (`EL1`) | `installed=6291456`, `allocatable=6280000` | Empirical `GICR_ISPENDR0` PPI probe + NS Grp1 + `STAGE:152..163` (`exit 0`) |
| `--mem 6G --machine virt,gic-version=3,virtualization=on` (`EL2`) | `installed=6291456`, `allocatable=6280000` | EL2->EL1 `ICC_SRE_EL2` + `GICR_ISPENDR0` PPI probe + `STAGE:152..163` (`exit 0`) |

---

## 3. Host Regression & CI Gates (After Final Edit)

| Check / Host Test Suite | Result |
| :--- | :--- |
| `make check` | **PASS (`exit 0`)** |
| `make perf-check` | **PASS (`3/3`, `aarch64` check OK)** |
| `python3 ci/verify_dual_granule.py` | **PASS (`exit 0`)** |
| `tools/m4_el0_foundation_test.rs` (`--test-threads=1`) | **PASS (`96/96`)** |
| `tools/m3_memory_scalability_test.rs` (`--test-threads=1`) | **PASS (`95/95`)** |
| `tools/m2_memory_recovery_test.rs` (`--test-threads=1`) | **PASS (`44/44`)** |
| `tools/diagnostics_host_test.rs` (`INDK_PLATFORM=qemu-virt`) | **PASS (`13/13`)** |
| `tools/exception_context_host_test.rs` | **PASS (`8/8`)** |
| `tools/m1b_panic_ramoops_test.rs` | **PASS (`6/6`)** |
| `tools/m1c_sync_host_test.rs` | **PASS (`6/6`)** |
| `tools/m1d_gic_sre_host_test.rs` | **PASS (`9/9`)** |
| `tools/m1e_cpu_errata_host_test.rs` | **PASS (`4/4`)** |
| `tools/services_host_test.rs` | **PASS (`88/88`)** |
| `tools/bt01_obex_transfer_test.rs` | **PASS (`73/73`)** |
| `tools/security_spine_ui_test.rs` | **PASS (`61/61`)** |
| **Total Host Assertions** | **`503 / 503 PASS` (`0` failed, `0` skipped)** |

---

## 4. Hanoip Image Artifacts & Protected Baseline Hashes (`make kernel-hanoip`)

- **`target/indos-hanoip-boot.img`:** `3,313,664` bytes — SHA-256 `9cc71b8046f85dd825a25070bd0738d5c184981f00b2ba740627bac5483188e6`
- **`target/indos-hanoip-boot-v3.img`:** `2,969,600` bytes — SHA-256 `b4ec61669d27c351d1df895bda5476a6b3be379abcd198bf15560dea15d0d338`
- **`target/indos-hanoip-vendor_boot.img`:** `348,160` bytes — SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`
- `Kernel [0x80080000..0x80400000)` (`2,965,504` B) & `DTB [0x81F00000..0x81F54000)` (`343,054` B, valid magic `0xd00dfeed`) — `[OK]`
- `git diff 29e34ad -- kernel/src/drivers/geni_spi.rs kernel/src/drivers/ilitek_tddi.rs kernel/src/drivers/touch_controller_core.rs` -> **empty (`0` lines)**
- `git diff c98fa6d -- kernel/src/drivers/ufs_hanoip.rs` -> **empty (`0` lines)**

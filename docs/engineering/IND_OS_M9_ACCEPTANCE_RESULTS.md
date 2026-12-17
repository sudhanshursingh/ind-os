# IND OS — M9 Acceptance Results & Verification Ledger (`IND_OS_M9_ACCEPTANCE_RESULTS.md`)

- **Date:** `2026-12-16`
- **Baseline:** `81d3e05` (`main`) + M9 physical stabilisation & touch recovery patch
- **Target Device:** Motorola Moto G60 (`hanoip`, SM7150, `ZD2225QGHM`) & QEMU `virt` ARM64

> [!IMPORTANT]
> **Strict Hardware Honesty Separation:** Compilation, host tests, QEMU runs, and `fastboot boot` handoff do **not** prove physical touchscreen functionality on Moto G60 silicon. Physical touch acceptance on `ZD2225QGHM` remains **`PENDING USER HARDWARE CONFIRMATION`** until the user tests touch on the freshly booted image.

---

## 1. Authoritative Build & Image Checksums

| Artifact | Size (bytes) | SHA-256 | Command | Status |
|---|---:|---|---|---|
| `target/indos-hanoip-boot.img` | `3,510,272` | `25fff60137e4c215407008019a76589089f18f6baf27e888bb1baccab2b114d4` | `make kernel-hanoip` | **BUILT CLEAN** (`12.88s`, `0` errors) |
| `kernel/target/aarch64-unknown-none/debug/indk` | QEMU `aarch64` ELF/BIN | Current M9 build | `make kernel` | **BUILT CLEAN** (`12.34s`, `0` errors) |

---

## 2. Static Gates & Cross-Compilation Checks

| Check Command | Result | Scope / Notes |
|---|---|---|
| `make check` | **PASS** | `indk` (QEMU), `indk` (`hanoip_hw`), `userspace/devmgr`, `userspace/testsuite` — `0` errors |
| `make perf-check` | **PASS** (`3/3`) | Static `#![forbid(unsafe_code)]` / `0 B` heap UI compositor check + `SP-67` budgets |
| `python3 ci/verify_dual_granule.py` | **PASS** | `TCR_EL1` dual-granule spec, ARM/Kryo MIDR, `16K`/`4K` geometry, dual-target build |

---

## 3. Host Unit & Integration Test Suites

| Suite | Command / Mode | Result | Notes |
|---|---|---|---:|
| `tools/m8_touch_host_test.rs` | `rustc --edition 2021 --test` | **76 / 76 PASS** | Includes 3 new M9 tests + all M8 clock/FIFO/10-finger/corner/edge tests (`0.03s`) |
| `tools/m7_storage_host_test.rs` | `--test-threads=1` | **138 / 138 PASS** | UFS/GPT allowlist/IndFS/Fsck/services (note: 4 global-static races if run parallel) |
| `tools/m6_smp_host_test.rs` | Default | **63 / 63 PASS** | SMP topology, PSCI, IPIs, real `hanoip.dtb` parsing |
| `tools/m4_el0_foundation_test.rs` | `--test-threads=1` | **96 / 96 PASS** | EL0 syscall ABI, CoW, SHM, IPC, CDT, idle liveness |
| `tools/m3_memory_scalability_test.rs` | `--test-threads=1` | **95 / 95 PASS** | 16-zone DRAM, subframe `4K`, CoW, 8/16-bit ASID rollover |
| `tools/m2_memory_recovery_test.rs` | `--test-threads=1` | **44 / 44 PASS** | Heap align, growable regions, `AddressSpace` teardown, INDBIN |
| `tools/services_host_test.rs` | Default | **88 / 88 PASS** | Telephony, messaging, alarm, battery, store, screenshot services |
| `tools/bt01_obex_transfer_test.rs` | Default | **73 / 73 PASS** | L2CAP/RFCOMM/SDP/OBEX OPP codecs & BT UI |
| `tools/security_spine_ui_test.rs` | Default | **61 / 61 PASS** | Capability, Policy, SHA-256 AuditLog, `ConsentBroker` |
| `tools/diagnostics_host_test.rs` | `INDK_PLATFORM=qemu-virt` | **13 / 13 PASS** | Logger ring, USB DWC3 CDC descriptors, `ramoops` wrap & torn recovery |
| `tools/exception_context_host_test.rs` | `--test-threads=1` | **8 / 8 PASS** | ARM64 register canary & `ExceptionContext` layout |
| `tools/m1b_panic_ramoops_test.rs` | `--test-threads=1` | **6 / 6 PASS** | DTB pointer safety, panic DAIF mask, `ramoops` flush |
| `tools/m1c_sync_host_test.rs` | Default | **6 / 6 PASS** | IRQ-safe spinlock & lock-ranking checks |
| `tools/m1d_gic_sre_host_test.rs` | Default | **9 / 9 PASS** | GICv3 SRE/Enable & redistributor contracts |
| `tools/m1e_cpu_errata_host_test.rs` | Default | **4 / 4 PASS** | Kryo 470 Silver/Gold MIDR/REVIDR errata matrix |
| `tools/emulator_ui_test.rs` | `-C opt-level=2` | **153 / 155 PASS** (`2` FAIL) | 2 pre-existing failures outside M9 (`liquid_glass::quarter_res_backdrop_capture_blur_and_drag_refraction` at line 6723; `in_shell_03_p2_dirty_region_parity_and_snapshot_footprint` Launcher search typing at line 5323) |

---

## 4. QEMU Persistent & Multicore Verification Matrix

| Configuration | Result | Key Verified Stages |
|---|---|---|
| `python3 ci/verify_persistent_qemu.py` | **10 / 10 PASS** | Cold format -> Boot 1 seed -> Boot 2 cross-reboot IndFS restore (`cal`, `contacts`, `wifi`, `settings`, `notes`) + decoded PNGs |
| `virt,gic-version=2 --smp 1` | **exit 0** | `STAGE:152/155/161/162/163/164/167` |
| `virt,gic-version=3 --smp 1` | **exit 0** | Full single-core GICv3 EL0 + VFS + CoW |
| `virt,gic-version=2 --smp 4` | **exit 0** | `STAGE:164/165/166/167` + `STAGE:162/163` |
| `virt,gic-version=3 --smp 4` | **exit 0** | `STAGE:165` (`rx0=3`, `acks=3`, `ASID 2->3`), `STAGE:166` (`CPU 0/1`, `0xcafe0001/2`, `leaks=0`), `STAGE:167` |
| `virt,gic-version=3 --smp 8` | **exit 0** | `STAGE:165` (`rx0=7`, `acks=7`, `ASID 2->3`), `STAGE:166` (`CPU 0/1`, `0xcafe0001/2`, `leaks=0`), `STAGE:167`, `EL0:TESTSUITE 100-cycle soak` |

---

## 5. Physical Moto G60 (`ZD2225QGHM`) Validation Status

| Step | Result | Details |
|---|---|---|
| `fastboot -s ZD2225QGHM getvar product` | **OK** (`product: hanoip`) | Target identity confirmed non-destructively |
| `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` | **OK** (`Sending 3428 KB OKAY [0.080s]`, `Booting OKAY [10.234s]`) | Non-destructive RAM boot launched on physical Moto G60 (`0` flash/erase operations) |
| Live M9 LockScreen Strip (`HB` / `SMP` / `EL0` / `TP` / `IRQ240`) | **PENDING USER VISUAL INSPECTION** | Device booted; user visual readout needed |
| Physical Touch Unlock + 4-Corner / Edge / Scroll / Quick Panel | **PENDING USER HARDWARE TEST** | Awaiting user physical touch confirmation on `ZD2225QGHM` |

### Physical Verification Procedure for User (On Already-Booted `ZD2225QGHM`)
1. Observe the 2-line M9 strip at the bottom of the LockScreen:
   - **`HB:<n>`** ticking upward every second proves Core 0's display/input loop is alive and unfrozen.
   - **`SMP:<online>/<disc>`** shows online Kryo cores; **`EL0:OK`** confirms `launch_autonomous_runtime()` completed without hanging Core 0.
   - **`TP:<tag>`** identifies exact touch driver state (`LIVE_PKTS` / `RDY_IRQ` / `RDY_POLL` vs `CLK_TMO` / `RST_FAIL` / `DUMMY_FAIL` / `PID_ERR` / `IRAM_CRC` / `AP_FAIL`).
   - **`IRQ240:<ON|MASK|OFF>/<cnt>`** and **`PKT:<ok>/<err>`** show live interrupt & SPI frame flow.
2. Tap **`Unlock Ind OS`** or swipe up from the bottom third (`y >= 1640`).
3. If unlocked, open **Developer Diagnostics** (`M9 CHK:` row on Panel 2) and **TouchTest**, then test all 4 corners, 4 edges, diagonal strokes, Quick Settings swipe-down, and vertical scrolling.

# IND OS — Performance Engineering & Reproducible Baseline Specification

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Purpose:** Define reproducible measurement methods, instrumentation, workload definitions, and mandatory context metadata for every IND OS benchmark. Measurements taken on QEMU or uninstrumented stubs MUST NOT be reported as physical Moto G60 silicon numbers.

---

## 1. Mandatory Test Conditions Record

Every benchmark entry in CI artifacts (`docs/evidence/`) or release reports MUST attach this exact metadata block:

| Field | Required Content |
| :--- | :--- |
| **Platform / Device** | Exact silicon (`Motorola Moto G60 hanoip, SM7150, ZD2225QGHM`) or emulator (`QEMU virt, -cpu ..., -gic-version=...`) |
| **Firmware / Bootloader** | ABL/TZ/modem firmware string + DTB hash + Boot Slot (`A` RAM boot via `fastboot boot`) |
| **Git & Build Config** | Full commit SHA, dirty/clean diff hash, Cargo profile (`release`), feature flags (`hanoip_hw`, core mask, DFPS Hz) |
| **Kernel Execution Mode** | `EL1 Legacy Loop` (`P0`) vs `Core-0 EL0` (`M5`) vs `N-Core SMP` (`M6`: `N = 2/4/8`, A55/A76 clock governor state) |
| **Thermal & Power State** | `TSENS` cluster temperatures at test start/end, battery `SoC %`, USB charger attached/detached, screen brightness `%` |
| **Workload & Sample Count** | Exact stimulus script, warmup iterations excluded, measured sample count (`N >= 100` for microbenchmarks; duration for energy/thermal), percentile estimator |

---

## 2. Reproducible Benchmark Suite

| Benchmark ID | Metric | Measurement Method & Instrumentation | Target Workload & Sample Protocol | Baseline Status (`2026-12-12`) |
| :--- | :--- | :--- | :--- | :--- |
| **PERF-01** | **Cold Boot Time** | Delta of `CNTPCT_EL0` (`cntfrq_hz = 19.2 MHz` on SM7150; emulated freq on QEMU) captured at `_start` (`boot.s:33` `x23`) to: (a) MMU active, (b) `initd` EL0 entry (`M5+`), (c) first storage mount (`IndFs`), (d) first usable UI frame scanout commit. | 5 cold boots from `fastboot boot` (or cold QEMU launch) discarding nothing; report `min / median / max` in `ms`. | `PROC_COUNTERS` boot milestones instrumented in EL1 (`main.rs:179`), host-verified; end-to-end physical EL0 `initd` boot **UNMEASURED** (`M5`). |
| **PERF-02** | **Time to First Usable UI** | `CNTPCT_EL0` from `_start` (`x23`) to completion of first `uxd` compositor frame committed to display + first responsive `TouchIngestRing` poll ready. | 5 cold boots on `hanoip`; report breakdown (`Bootloader->EL1`, `HAL+Panel`, `EL0 init->uxd`, `First Frame`). | **UNVERIFIED on silicon** (M0/M5 pending). |
| **PERF-03** | **Application Launch Latency** | Time from `SYS_SPAWN` (or `uxd` tap-to-launch IPC request) to target `.indbin` child completing `INDBIN` signature/integrity check, page map, first `SVC`, and first frame commit. | Warm launch (`N=20` of `testsuite.indbin` / sample app) + cold launch from UFS `IndFs` (`N=5`), separated cleanly. | **UNBLOCKED AT M4-B/M8-B** (`SYS_SPAWN` currently stubbed `EPERM`). |
| **PERF-04** | **Scheduler Wakeup & Dispatch Latency** | `CNTPCT_EL0` delta from hardware timer / IRQ / `Notification::signal` wake trigger to first instruction executed in awakened EL0 task (or EL1 preemption tail). | Core 0 (`M4-A`) and Cores `1..7` (`M6`) under `0` background load and `4`/`8` CPU-bound runnable threads (`N=1,000` ticks). Report `p50 / p95 / p99` in `us`. | **UNMEASURED** on `hanoip`; QEMU synthetic timer checks exist. |
| **PERF-05** | **Context Switch Latency** | `CNTPCT_EL0` delta across full `TTBR0_EL1` + ASID + FPU/NEON + GPR save/restore between two runnable pinned processes via `SYS_YIELD`. | Same-cluster vs cross-cluster (`A55 <-> A76` after `M6`), `1,000` ping-pong yields; report `p50 / p95 / p99` in `ns` / `cycles`. | **UNMEASURED** (QEMU/hardware). |
| **PERF-06** | **IPC Round-Trip Latency** | `CNTPCT_EL0` delta for `Client -> SYS_IPC_CALL -> Server -> SYS_IPC_REPLY -> Client` (4-word register payload, no SHM copy) and variant with 1 capability transfer. | `N=10,000` roundtrips after 500-call warmup (`M4-B`). Report `p50 / p95 / p99` in `us` / `cycles`. | **UNBLOCKED AT M4-B** (`SYS_IPC_CALL` stubbed today). |
| **PERF-07** | **Null Syscall Overhead** | Minimal `SYS_GETPID` (`x8 = 3`) EL0 → EL1 → EL0 roundtrip via `CNTVCT_EL0` inside userspace (`CNTKCTL_EL1.EL0PCTEN = 1` per `boot.s:94`). | `N=10,000` calls after warmup; report `min / p50 / p99` in `ns` and CPU cycles. | **UNMEASURED** on `hanoip`. |
| **PERF-08** | **Touch-to-Photon Latency** | Hardware delta from Touch GPIO 9 IRQ assertion / raw `ILI7807S` SPI frame read completion to active MDSS scanout flip / pixel damage completion (verified both via internal `CNTPCT_EL0` markers and high-speed external camera tap test at `240 fps+`). | `N=50` discrete taps + continuous vertical drag test at confirmed active panel mode (`60` / `90` / `120 Hz`). | **UNMEASURED** (current `event_loop.rs` uses polled SPI). |
| **PERF-09** | **UI Rendering Frame Time (`p50/p95/p99`)** | `CNTPCT_EL0` per frame across (a) CPU damage composition + flush and (b) total frame period (`VBlank-to-VBlank`). Checked alongside `ci/check_perf_budget.py` (`0 B` heap fast path). | Static idle (`5 s`), drawer swipe (`60 frames`), full-screen scroll list (`120 frames`). Gate threshold depends on **confirmed active DFPS mode** (`<= 16.67 ms @ 60 Hz`, `<= 11.11 ms @ 90 Hz`, `<= 8.33 ms @ 120 Hz`). | Host `bench_g9_5_compositor` (`67/67`) & `make perf-check` (`3/3`) pass; silicon pixel flip **UNVERIFIED**. |
| **PERF-10** | **Memory Allocation & Memory Bandwidth** | (a) Kernel `heap` + `4 KiB` sub-frame alloc/free cycles (`N=10,000` sizes `32..16384 B`); (b) Sequential `64 MiB` `memcpy`/zero throughput across validated DTB DRAM banks (`Normal WB` vs `Normal NC` FB). | Report allocator `p50/p99 (ns)` and memory bandwidth `MB/s` separately for `Kryo 470 Silver` and `Gold`. | **UNMEASURED** (`M2`/`M3` prerequisite). |
| **PERF-11** | **Storage Read/Write Throughput** | UFS (`ufs_hanoip.rs`) & microSD (`sdhci_hanoip.rs`) sequential `4 KiB` / `64 KiB` / `1 MiB` reads & WAL-journaled `IndFs` writes (strictly within `indos_persist`/`kpan` allowlist on UFS). | `100` sequential `4 KiB` ops + `4 MiB` streaming read/write (`MB/s` and `IOPS`). Compare polled vs GIC SPI 265 IRQ mode (`M7-A`). | Host `IndFs` crash/persist QEMU checks pass; silicon UFS throughput **UNMEASURED**. |
| **PERF-12** | **Idle Energy Consumption & `WFI` Residency** | `PM6150` `QG` Coulomb/voltage/current (`IBAT`) + `SMB5` input telemetry + per-core `WFI` cycles / wall ticks over static-screen window. | Device unplugged on battery, screen static at fixed `50%` brightness for `10 minutes`. Report average `mW` draw, `WFI residency %`, and wakeups/sec. | **FAILING BY DESIGN** before `M7-A` (current `event_loop.rs` polls continuously without `WFI`). |
| **PERF-13** | **Sustained Workload Energy & Thermal Throttling** | Continuous UI animation + IPC + storage/network stress for `15 minutes`, logging `TSENS` zone sensors (`cpu`, `gpu`, `pmic`), core frequencies, and frame time degradation every `10 s`. | Report `mW` average, peak `°C` per thermal zone, time-to-throttle, and `p99` frame drift (`%`). | **UNMEASURED** (`M6`/`M7-A` prerequisite). |
| **PERF-14** | **Multicore Scaling Efficiency** | Throughput of `K` independent CPU+IPC EL0 worker tasks across `N = 1, 2, 4, 8` active cores (pinning `Silver` vs `Gold` topologies recorded separately). | Compare `Throughput(N) / Throughput(1)` (`scaling factor`) and spinlock contention wait `cycles` (`M6`). | **UNMEASURED** (SMP currently simulated; `PSCI CPU_ON` unimplemented). |

---

## 3. Acceptance Progression Rules

1. **Before `M3`/`M5`:** Establish baseline numbers (`PERF-01`, `07`, `09` on Core 0) cleanly on `hanoip`; do not tune for SMP or GPU prematurely.
2. **At `M6` Stages (`2 -> 4 -> 8` cores):** Require `PERF-04`, `05`, `06`, `14` measurements showing zero lock collapse across core counts before advancing core count.
3. **At `M7-A` (IRQ-driven HAL):** Require `PERF-12` physical battery/WFI baseline proving `> 90%` Core-0 `WFI` residency on static screen before closing polled-loop debt (`DEF-P0-19`).
4. **Refresh Rate Integrity:** Every `PERF-08` and `PERF-09` latency claim MUST record `DISPLAY_PANEL_REPORT.detected_hw_hz` (`display_panel.rs:576`) verified on silicon (`60`, `90`, or `120 Hz`) rather than assuming `target_refresh_hz == 120` is physically active.

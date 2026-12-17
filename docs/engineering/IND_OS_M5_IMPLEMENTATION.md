# IND OS — M5 Complete Implementation Report
## Moto G60 (`hanoip`) Core-0 Hardware Integration & Full EL0 Runtime Parity

- **Date:** `2026-12-15`
- **Git Baseline:** `81d3e05` (`main`) + preserved `M0..M4` and `BT-01` changes
- **Status:** **IMPLEMENTED & VERIFIED ON HOST (`503/503` across `12` suites + CI gates) AND QEMU ARM64 (`512M`/`6G` `GICv2`, `6G GICv3 EL1`, `6G GICv3+virt EL2` -> `[STAGE:163_M5_COEXIST_EL0_PASS]`)**
- **Physical Device Handoff (`ZD2225QGHM`):** Candidate image `target/indos-hanoip-boot.img` (`3,313,664` B, SHA-256 `9cc71b8046f85dd825a25070bd0738d5c184981f00b2ba740627bac5483188e6`) passed `fastboot -s ZD2225QGHM boot` (`Sending 'boot.img' (3236 KB) OKAY [0.078s]`, `Booting OKAY [10.227s]`, stayed booted without resetting into fastboot). Because `usb_dwc3::init()` is deferred (no `/dev/cu.usbmodem*` serial capture), on-device visual/touch/Diagnostics telemetry readouts (`ramoops_tail` / `M5-EL0`) await direct visual inspection on the phone.

---

## 1. Initial Hanoip Divergence & Root Causes Found

1. **Unconditional EL1 Display Bypass (`kernel/src/main.rs:215, 237`):** `kernel_main_higher_half` branched on `if PLATFORM == "hanoip"` and entered `hal::platform::hanoip_display::run_interactive_display_loop() -> !` before `ASID_ALLOCATOR` hardware width configuration, Core-0 EL0 MMU verification, or `userspace::launch_autonomous_runtime()`. `enter_runtime()` repeated the same escape.
2. **Missing Hardware ASID Width Sync (`verification.rs`):** `ASID_ALLOCATOR.set_asid_width(cpu_features.asid_16bit)` was only invoked inside QEMU Stage `mmu_tests` (`verification.rs:864`), leaving `hanoip` Core-0 EL0 address spaces un-synchronized to hardware `ID_AA64MMFR0_EL1.ASIDBits`.
3. **Hardcoded QEMU Constants in Runtime Verification (`runtime.rs`, `verification.rs`):** `run_multi_daemon_el0_ipc()` (`Stage 155`) hardcoded `1024x768` framebuffer expectations when verifying `uxd` shared scanout headers—which would panic against `hanoip`'s real `1080x2460` `SYS_FB_INFO` geometry. Likewise, QEMU `verification.rs` stages used hardcoded `0x4010_0000` frames unsuitable for SM7150 DTB memory banks (`0x8000_0000+`).
4. **Silent Timer PPI Outcome & Watchdog Safety (`main.rs`, `task/mod.rs`):** `main.rs` discarded `arm_verified_timer_and_unmask`'s boolean result (`let _ = ...`) without verifying live tick increments or recording failure status into `ramoops`, and `wait_in_idle_and_dispatch()` did not pet the Qualcomm APCS watchdog while idling in `wfi`.

---

## 2. M5 Core-0 & Runtime Coexistence Implementation

### A. Unified Core-0 Initialization (`kernel/src/main.rs`, `kernel/src/verification.rs`, `kernel/src/arch/aarch64/boot.s`, `kernel/src/drivers/gicv3.rs`)
- Synchronized `mm::asid::ASID_ALLOCATOR.set_asid_width(cpu_features.asid_16bit)` inside `verification::run_early_bootstrap()` immediately after `CpuFeatures::probe()`.
- Added **`verification::run_hanoip_core0_parity_preflight(kernel_root)`** using strictly dynamically allocated 4 KiB subframes/16 KiB direct-map frames (zero QEMU-hardcoded addresses) to validate `TGran16` + `TGran4`, NULL-trap `[0..0x0040_0000)` enforcement, `PXN`/`NG`, dynamic 4 KiB CoW fault resolution, ASID activation/deactivation, and zero-leak cleanup.
- Upgraded `kernel_main_higher_half()` on `hanoip` to verify live Core-0 GICv3 NS Group 1 activation, empirical `GICR_ISPENDR0` timer PPI discovery, live `arm_verified_timer_and_unmask` tick delivery (`ticks_delta >= 2`), and explicit `M5-GIC` / `M5-CORE0` telemetry recording in `PROC_COUNTERS` + `ramoops` before entering `enter_runtime()`.
- Unified QEMU GICv3 (`verification.rs:426`) to also execute `probe_timer_ppi_via_ispendr0(Some(TIMER_IRQ))`, validating the `SP-71D` PPI discovery path directly under QEMU `GICv3 EL1` and `GICv3 EL2`.

### B. Full M4 EL0 Runtime Parity & Display/Touch Coexistence (`kernel/src/userspace/{mod.rs,runtime.rs}`, `kernel/src/hal/platform/hanoip_display/event_loop.rs`)
- Updated `run_multi_daemon_el0_ipc()` (`Stage 155`) to check `uxd` `SYS_FB_INFO` SHM output dynamically against `1080x2460` on `hanoip` and `1024x768` on QEMU.
- Added **`m5_el0_coexist_worker`** in `kernel/src/arch/aarch64/user_trap.s` + **`get_m5_el0_coexist_worker_code()`** in `kernel/src/loader/indbin.rs` + **`run_m5_coexist_el0_cycle()`** (`[STAGE:163_M5_COEXIST_EL0_PASS]`) exercising `SYS_MMAP`, `SYS_FB_INFO`, `SYS_TOUCH_POLL`, `SYS_TIME_GET`, `SYS_FORK`, `SYS_GETPID`, `SYS_YIELD`, `SYS_WAITPID`, `SYS_MUNMAP`, and `SYS_EXIT` with zero capability/SHM/zombie leaks.
- Integrated `launch_autonomous_runtime()` inside `hanoip_display/event_loop.rs` right after initial display/shadow-FB/frozen-touch (`29e34ad`)/UFS persistence (`c98fa6d`)/backlight-CABC initialization & Frame 1 render, gated safely on verified `m5_gicv3_live_ok` ticks (failing honestly into `ramoops` without hanging if IRQs fail).
- Forwarded bounded `Down`/`Up` touch events into `UX_INPUT_QUEUE` for EL0 `SYS_TOUCH_POLL` without altering any frozen touch driver file (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`), and scheduled periodic sub-millisecond `run_m5_coexist_el0_cycle()` runs during idle display slices (`>= 2,000 ms`, pointer up, no active animations/scroll).

### C. Watchdog & Hardware Diagnostics (`kernel/src/task/mod.rs`, `kernel/src/hal/platform/ramoops.rs`)
- Added `qcom_watchdog::pet()` inside `wait_in_idle_and_dispatch()` for `hanoip` `wfi` wake cycles.
- Extended `ProcPerfCounters` (`PROC_COUNTERS`) with M5 telemetry fields (`m5_core0_preflight_ok`, `m5_gicv3_live_ok`, `m5_timer_ppi`, `m5_irq_ticks_boot_delta`, `m5_el0_boot_verified`, `m5_el0_last_exit`, `m5_time_to_first_el0_ms`, `m5_coexist_cycles`, `m5_el0_reaped_total`, `m5_idle_entries`, `m5_idle_wakeups`, `m5_cap_shm_leaks`) and routed M4/M5 stage completion records to `log_info!` -> `DIAG_RING` / `ramoops` / `USB_DEFERRED_RING`.

---

## 3. Files Changed for M5

- `kernel/src/main.rs` — Unified Hanoip Core-0 GICv3/tick verification + `run_hanoip_core0_parity_preflight` + unified runtime path.
- `kernel/src/verification.rs` — Early hardware `ASID_ALLOCATOR` width sync; dynamic `run_hanoip_core0_parity_preflight`; `SP-71D` `probe_timer_ppi_via_ispendr0` in QEMU GICv3 path.
- `kernel/src/userspace/{mod.rs,runtime.rs}` — `1080x2460` `uxd` parity, `M5CoexistStats` / `run_m5_coexist_el0_cycle()` (`Stage 163`), APCS WDT pet between stages, `ramoops` + `PROC_COUNTERS` recording.
- `kernel/src/arch/aarch64/user_trap.s` & `kernel/src/loader/indbin.rs` — Embedded `m5_el0_coexist_worker` EL0 INDBIN payload.
- `kernel/src/task/mod.rs` — Watchdog pet inside `hanoip` `wait_in_idle_and_dispatch()` `wfi` loop.
- `kernel/src/hal/platform/ramoops.rs` — M5 Core-0 / GICv3 / EL0 / Coexist counters in `ProcPerfCounters`.
- `kernel/src/hal/platform/hanoip_display/event_loop.rs` — Launches `launch_autonomous_runtime()` after Frame 1/HW init, forwards bounded `Down`/`Up` touch events to `UX_INPUT_QUEUE`, and runs periodic coexisting `run_m5_coexist_el0_cycle()` slices.
- **Unchanged Protected Baselines (`0` diff):** `kernel/src/drivers/{geni_spi,ilitek_tddi,touch_controller_core}.rs` (`29e34ad`) and `kernel/src/drivers/ufs_hanoip.rs` (`c98fa6d`).

---

## 4. Remaining Limitations & Scope Boundaries

1. **Physical Visual & Interactive Confirmation (`ZD2225QGHM`):** `fastboot boot` succeeded (`Booting OKAY [10.227s]`, device remained booted without resetting), but because `usb_dwc3::init()` is intentionally deferred (no USB CDC-ACM serial stream to macOS), live display rendering, `ramoops_tail` Diagnostics readback (`M5-EL0` / `M5-GIC`), touch responsiveness, and CABC stability require visual/interactive confirmation directly on the phone.
2. **SMP Multi-Core (`M6`):** Secondary Kryo cores `1..7` remain offline in M5 by design.
3. **Full `128 GB` UFS Storage (`M7`):** Protected UFS driver `c98fa6d` remains untouched; full `128 GB` discovery belongs to M7.

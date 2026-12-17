# IND OS — M9 Physical Hardware Stabilisation, Touchscreen Recovery & Hanoip Integration (`IND_OS_M9_IMPLEMENTATION.md`)

- **Milestone:** `M9` — Physical Hardware Stabilisation, Touchscreen Recovery & Hanoip Integration
- **Date:** `2026-12-16`
- **Target Hardware:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G, unit `ZD2225QGHM`)
- **Predecessor Physical Evidence (Authoritative Failure Record):**
  - After M8 completed host/QEMU/build verification (`fa639725...`), physical device testing on Motorola Moto G60 (`ZD2225QGHM`) **FAILED**: the display rendered cleanly, **the touchscreen remained completely unresponsive**, and touch-dependent workflows could not be exercised on the unit.

---

## 1. Root-Cause Audit vs. Frozen Baseline `29e34ad` & Stock SM7150 Evidence

Comparing the current tree directly against commit `29e34ad` (`git diff 29e34ad..81d3e05`) alongside `stock_dump/dmesg_clean.txt` (`1075..1140`), `tools/hanoip_assets/linux_ref/spi-geni-qcom.c`, and the live runtime call chain exposed three concrete failure mechanisms explaining why physical display works while touch appears completely dead:

1. **Synchronous Post-Frame-1 EL0/SMP Stall Hazard (`hanoip_display/event_loop.rs`, `userspace/runtime.rs`, `main.rs`):**
   - At `29e34ad`, Core 0 rendered Frame 1 (`LockScreen`) and entered the touch/display polling loop continuously on Core 0.
   - In M5–M8, `main.rs:252` invokes `smp::initialize_hardware_smp()`, and Iteration 1 of `event_loop.rs` immediately after Frame 1 synchronously invoked `crate::userspace::launch_autonomous_runtime()`, spawning `initd`, `logd`, `uxd`, `devmgr`, and `m4-el0-sup` with default `cpu_affinity = 0xFF` (all 8 CPUs). Any secondary-core contention or EL0 hang before returning to Iteration 2 freezes Frame 1 (`LockScreen`) on the bootloader/Frame-1 framebuffer without raising a kernel `panic` (`panic.rs`), producing the exact visual symptom *"display works, touch dead"*.
   - Furthermore, there was no live loop heartbeat counter on `LockScreen`, making it impossible to distinguish *"event loop froze on Frame 1"* from *"event loop is alive while touch hardware failed"*.
2. **Premature TLMM Interrupt Clear & Missing Storm/Checkpoint Visibility (`geni_spi.rs`, `ilitek_tddi.rs`):**
   - `poll_touch_int_asserted()` in `geni_spi.rs` unconditionally cleared `GPIO9_IRQ_PENDING` and TLMM `INTR_STATUS` **before** `spi_ap_read_raw16()` confirmed a valid `0xA3` demo packet header, discarding short falling-edge pulses if the first SPI read missed or needed retry recovery.
   - `geni_spi.rs` tracked whether `INTID 240` TLMM summary was masked by the storm guard only in an internal bool without exposing it to the UI snapshot or separating `SE6` bus recovery count (`SE6_RECOVERY_COUNT`).
   - `ilitek_tddi.rs` lacked a linear hardware-checkpoint state (`TouchHwCheckpoint`) distinguishing clock timeout, non-SPI FW mode, reset GPIO mismatch, dummy-register mismatch, chip PID mismatch, IRAM CRC failure, AP handshake failure, idle-no-IRQ, active-IRQ, and live decoded packets.
   - `init_finalized_touch_subsystem()` in `hanoip_display.rs` retried `probe_and_init_touch()` without resetting SE6 SPI FIFOs via `recover_se6_bus()` first.
3. **`LockScreen` Unlock & Unobservable Failure Catch-22 (`ui/shell/input.rs`, `render_system.rs`, `render_diagnostics.rs`):**
   - On `hanoip`, boot starts locked on `ShellScreen::LockScreen`. Reaching `HardwareDiagnostics` or `TouchTest` required unlocking first via touch—creating a catch-22 when touch failed—and `LockScreen` bottom swipe-up gesture (`ActiveGestureKind::BottomNav`) only armed for `py >= 2340` (`NAV_BAR_Y - 24`).

Verified against `stock_dump/dmesg_clean.txt` (`1075..1140`) & `hanoip_resources.rs`:
- Touch IC: `ILI7807S` (`PID 0x78071c`), `GENI SE6 SPI` at `0x00A8_0000` (`10 MHz` max in stock dmesg; kept safely at `<= 2.4 MHz` on IndK), `TP_RST = GPIO 8`, `TP_INT = GPIO 9` (`IRQF_TRIGGER_FALLING`), TLMM summary `INTID 240`, `SE6 SPI INTID 385`.
- Confirmed `geni_i2c.rs` / `hanoip_resources.rs` (`Wrap1Se1` / `Wrap1Se3`) do not collide with `Wrap1Se0Spi` (`0x5200C` bit 22).

---

## 2. Implemented Changes (`M9`)

### A. Bus & Interrupt Correctness (`kernel/src/hal/platform/geni_spi.rs`, `ilitek_tddi.rs`, `hanoip_display.rs`)
- **`kernel/src/hal/platform/geni_spi.rs`:**
  - Added `TLMM_SUMMARY_MASKED`, `SE6_RECOVERY_COUNT`, `is_tlmm_summary_irq_masked()`, `get_touch_bus_recovery_count()`, and `read_tp_reset_out_raw()`.
  - Replaced premature clear-before-read with `peek_touch_int_pending_detailed()` (non-clearing inspection of latched `GPIO9_IRQ_PENDING`, `TLMM INTR_STATUS`, and active-low `GPIO9`) and `ack_touch_int_processed()` (clears latch/TLMM edge **after** successful SPI packet read, while draining only on processed/completed frames).
- **`kernel/src/hal/platform/ilitek_tddi.rs`:**
  - Added `TouchHwCheckpoint` (`NotRun`, `ClkTimeout`, `NonSpiProto`, `ResetPinMismatch`, `FwInvalid`, `DummyCheckFailed`, `ChipIdMismatch`, `IramCrcFailed`, `ApHandshakeFailed`, `ReadyIdleNoIrq`, `ReadyIrqActive`, `ReadyPacketsFlowing`) + `.tag()` short status tags (`NOT_RUN`, `CLK_TMO`, `NO_SPI_FW`, `RST_FAIL`, `FW_BAD`, `DUMMY_FAIL`, `PID_ERR`, `IRAM_CRC`, `AP_FAIL`, `RDY_POLL`, `RDY_IRQ`, `LIVE_PKTS`) and `rst_verify_ok: bool` in `IlitekBringupReport`.
  - Updated `poll_capacitive_touch_events()` to use non-clearing `peek_touch_int_pending_detailed()` + post-read `ack_touch_int_processed()` + `read_cntpct_raw()` monotonicity, advancing `checkpoint` cleanly into `ReadyIrqActive` / `ReadyPacketsFlowing`.
- **`kernel/src/hal/platform/hanoip_display.rs`:**
  - Added `recover_se6_bus()` before retry inside `init_finalized_touch_subsystem()`.

### B. Core-0 EL0 Coexistence Pinning & Non-Blocking Loop Ordering (`kernel/src/userspace/runtime.rs`, `hanoip_display/event_loop.rs`, `ramoops.rs`)
- **`kernel/src/userspace/runtime.rs`:**
  - Pinned `m4-el0-sup`, `initd`, `logd`, `uxd`, `devmgr`, and `m5-coexist` explicitly to `cpu_affinity = 0x01` (Core 0) when `env!("INDK_PLATFORM") == "hanoip"` (and `lifecycle_worker` on PID 1..4 path), preventing unverified secondary-core interference while leaving QEMU SMP and M6 `Stage 166` cross-core verification intact.
- **`kernel/src/hal/platform/hanoip_display/event_loop.rs` & `ramoops.rs`:**
  - Added `m9_loop_hb: AtomicU64`, `m9_el0_stage: AtomicU32`, and `m9_ux_pushes: AtomicU32` to `ProcPerfCounters`.
  - Deferred `launch_autonomous_runtime()` until `loop_iter >= 12` so `LockScreen` renders and live touch/UI event-loop iterations run continuously before synchronous EL0 launch.
  - Enabled `1 Hz` `LockScreen` telemetry refresh (`current_second != last_second && ui_state.screen == ShellScreen::LockScreen`) and tracked `m9_el0_stage` (`0=PEND`, `1=RUN`, `2=OK`, `3=NOGIC`) + `m9_ux_pushes`.

### C. Concise On-Screen M9 Checkpoint Strip & LockScreen Unlock Gesture (`ui/shell/{types.rs, render_system.rs, render_diagnostics.rs, input.rs}`, `hanoip_display/snapshot.rs`)
- Extended `SystemSnapshot` and both `collect_system_snapshot()` paths (`snapshot.rs`) with `m9_loop_hb`, `m9_smp_online`, `m9_smp_discovered`, `m9_el0_stage`, `m9_tp_tag`, `m9_irq240_on`, `m9_irq240_masked`, `m9_irq240_cnt`, `m9_bus_recov`, and `m9_ux_pushes` (`#![forbid(unsafe_code)]`, `0 B` heap allocation).
- Rendered a compact 2-line M9 strip (`y = 2104..2178`) at the bottom of `LockScreen` (`render_system.rs`) and `M9 CHK:` row (`y = 1178`) inside Panel 2 of `HardwareDiagnostics` (`render_diagnostics.rs`).
- Expanded `LockScreen` bottom swipe-up gesture (`ActiveGestureKind::BottomNav`) to `py >= 1640` when not capturing another button (`input.rs:133-138`), complementing the `"Unlock Ind OS"` button tap.

### D. Host Regression Coverage (`tools/m8_touch_host_test.rs`)
- Added `m9_touch_checkpoint_tags_and_snapshot_defaults`, `m9_lockscreen_swipe_up_and_unlock_button_coverage`, and `m9_corrupt_checksum_rejected_and_tracker_recovers_after_cancel` (`76/76` passing).

---

## 3. Preserved Baseline Protections

- **`ufs_hanoip.rs` vs `c98fa6d`:** `git diff c98fa6d -- kernel/src/drivers/ufs_hanoip.rs` (`0` diff lines) — protected UFS GPT allowlist (`indos_persist`, `kpan`, `last_parti*`) untouched.
- **M4–M7 Capabilities Preserved:** Multi-zone DRAM discovery, CoW, ASID rollover, EL0 syscalls, M6 SMP + hardware GICv3 SGIs, and M7 UFS/IndFS all remain enabled and verified across QEMU and host test suites.

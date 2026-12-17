# IND OS — M8 Physical Touchscreen Bring-up, Driver Repair & Input-System Implementation

- **Milestone:** **M8** — Physical Touchscreen Bring-up, Driver Repair & Input-System Stabilisation
- **Hardware Target:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G, unit `ZD2225QGHM`)
- **Date:** `2026-12-16`
- **Build Target Image:** `target/indos-hanoip-boot.img` (`3,510,272` bytes / `3.35 MB`, SHA-256 `fa6397253a138f80d22b06f94b313181c5b82d75bd52b6714e1fa277cfc2b3c4`)

---

## 1. Grounded Hardware & Root-Cause Audit

### A. Verified Moto G60 Touch Hardware Identity (`tools/hanoip_assets/hanoip.dts`)
- **Controller:** Ilitek `ILI7807S` TDDI (`PID 0x7807`), native active display `1080 x 2460` (`FW_ILITEK_TDDI_TM_BLOCKED.bin`, `127,584` B, Block 1 AP CRC-32/MPEG-2 `0xFEA9_BCBD`).
- **Bus:** `spi@0xa80000` (`qupv3_se6_spi`, QUPv3 Wrap 1 SE0, GENI FIFO mode, GIC SPI `353` -> `INTID 385`).
- **Pinmux & GPIOs (`TLMM_NORTH 0x0390_0000`, `pinctrl@3400000` GIC SPI `208` -> `INTID 240`):**
  - `GPIO 59..62` (`qup10` SE6 SPI MISO/MOSI/CLK/CS0).
  - `GPIO 8` (`TP_RST`, active LOW reset `1 ms -> 5 ms -> 55 ms` HIGH).
  - `GPIO 9` (`TP_INT`, active-low IRQ / falling edge + pull-up input).

### B. Root Causes Fixed in M8
1. **Non-DFSR SPI Over-Clock Risk (`geni_spi.rs`):** `select_conservative_clk_cfg(false, ...)` ignored `GCC_WRAP1_S0_CFG_RCGR` and hardcoded `div = 8`; if ABL/bootloader left `CFG_RCGR` on `GPLL0` (`300`/`600 MHz`), SPI SCLK exceeded the `10 MHz` TDDI limit.
2. **No Hardware Interrupt Binding or Storm Protection (`geni_spi.rs`):** TLMM `GPIO 9` / summary `INTID 240` was never registered in GICv3 (`register_spi_handler`), and `poll_touch_int_asserted()` could miss transitions or clear TLMM status only on polling.
3. **RX FIFO Tail Edge & Stuck-Command Recovery (`geni_spi.rs`):** `spi_transfer_fifo()` did not attempt bus abort/FIFO flush on an active stuck command (`M_CMD_ACTIVE`) and lacked an explicit final RX drain pass when `M_CMD_DONE` arrived alongside trailing bytes.
4. **DSI0 CABC vs TDDI Reset Ordering & Missing Self-Recovery (`event_loop.rs`, `ilitek_tddi.rs`):** Early `apply_display_brightness()` sent MIPI DSI DCS commands (`0x55 0x00`, `0x51`) to the shared `ILI7807S` die *before* `init_finalized_touch_subsystem()` pulsed `GPIO 8` (`TP_RST`). Furthermore, if boot touch initialization failed once, `probe_and_init_touch()` blocked ~5s in AP failure diagnostics and never auto-recovered during the runtime loop.
5. **10-Finger Multi-Touch Drop & Edge/Corner Coordinate Scaling (`ilitek_tddi.rs`, `touch_controller_core.rs`, `event_loop.rs`):** `poll_capacitive_touch()` discarded contacts `1..9`, failed to track per-finger transitions cleanly (`Up` / promotion / `Cancel`), and scaled raw `0..=2047` via `/ 2048` (capping at `y = 2458` before post-hoc rescaling in `event_loop.rs`).
6. **Dropped EL0 `Move` Events & Queue Overflow Risk (`event_loop.rs`, `syscall/mod.rs`):** `drain_touch_ring_to_ui()` never pushed `KernelTouchAction::Move` into `UX_INPUT_QUEUE`, leaving `SYS_TOUCH_POLL` EL0 clients blind to drag trajectories, and `push_ux_input_event()` dropped new release (`Up`/`Cancel`) edges when saturated.

---

## 2. Implemented Changes (`<= 5` Core Source Files + Host Test Suite)

1. **[kernel/src/hal/platform/touch_controller_core.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/touch_controller_core.rs):**
   - Added `MAX_TOUCH_CONTACTS = 10`, `TouchContactSlot`, and `compute_panel_coord_12bit(raw, max_coord)` mapping full 12-bit TDDI `[0, 2047]` accurately to `[0, 1079] x [0, 2459]` (all 4 corners reachable natively).
2. **[kernel/src/hal/platform/geni_spi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/geni_spi.rs):**
   - Added `compute_se_khz_from_rcg` and `select_safe_clk_cfg_with_rcgr(..., max_sclk_khz = 2_400)` covering both DFSR and non-DFSR `CFG_RCGR`.
   - Configured `GPIO 9` (`TP_INT`) falling-edge TLMM IRQ (`detect=2, raw_status_en=1, target=kpss, enable=1`), added GICv3 `INTID 240` registration (`register_touch_irq_handler` / `unregister_touch_irq_handler` / `handle_tlmm_touch_spi_irq`) with automatic unrelated-pin storm guard (disables summary IRQ and falls back safely to polling after `>= 8` non-GPIO9 triggers), `peek_touch_int_pending()`, and `GPIO9_IRQ_PENDING` latch.
   - Added `recover_se6_bus()`, `extract_fifo_rx_bytes()`, `M_CMD_ACTIVE` recovery before TX/RX, and final RX FIFO drain pass alongside `M_CMD_DONE`.
3. **[kernel/src/hal/platform/ilitek_tddi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ilitek_tddi.rs):**
   - Replaced lossy `/ 2048` coordinate math with `compute_panel_coord_12bit`; implemented `decode_demo_ap_frame_full()` across all `0..10` contacts with per-contact pressure extraction.
   - Implemented `MultiTouchTracker` (`process_frame`, `cancel_all`) preserving real slot IDs (`0..9`) and smooth single-pointer shell primary promotion without spurious mid-pinch `Up` clicks.
   - Added `poll_capacitive_touch_events()` (batched per-frame transition emission), `is_touch_ready()`, `consecutive_spi_error_count()`, `recover_touch_controller()`, GICv3 IRQ registration upon AP readiness, and bounded non-blocking failure diagnostics (removed 5s boot/recovery stall loop).
4. **[kernel/src/hal/platform/hanoip_display/event_loop.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display/event_loop.rs):**
   - Reordered boot sequence so `init_finalized_touch_subsystem()` runs *before* DSI0 DCS CABC/brightness writes.
   - Added bounded automatic touch self-recovery (`<= 4` attempts with `2.5s` cooldown when `!is_touch_ready()` or `consecutive_spi_error_count() >= 16`).
   - Updated `TouchIngestRing` (`push_contact`, per-contact `Move` coalescing), `sample_touch_ring` (`poll_capacitive_touch_events`), simplified `calibrate_hanoip_touch_point` to clean native bounds clamping, and wired `encode_ux_touch_sample` so *all* `Down`, `Move`, `Up`, and `Cancel` events with contact slot IDs reach both kernel shell (`is_primary_shell`) and EL0 `UX_INPUT_QUEUE`.
5. **[kernel/src/syscall/mod.rs](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs):**
   - Hardened `push_ux_input_event()` so overflow evicts/coalesces intermediate `MouseMove` slots before ever dropping `Down`/`Up`/`Cancel` transitions.
6. **[tools/m8_touch_host_test.rs](file:///Users/dhan/IndOS/tools/m8_touch_host_test.rs) *(new)*:**
   - Dedicated M8 host verification tests covering GENI DFSR/GPLL0 clock clamping, RX FIFO tail extraction, 4-corner/center 12-bit scaling, 10-finger `0x5A` decode & checksum rejection, `MultiTouchTracker` primary promotion & `Cancel`, and `IndosShellState` boundary drags.

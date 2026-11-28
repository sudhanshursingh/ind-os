> [!NOTE]
> **PRE-BREAKTHROUGH HISTORICAL SNAPSHOT:** Written prior to commit `29e34ad` (`indos-touchscreen-operational-2026-11-28`), which resolved Tag `0xB0` DLM firmware relocation (`DATA 0x020870`, `TUNING 0x020670`) and achieved Founder-confirmed working physical touch on Moto G60 (`INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`).

# IndOS SP-76 / SP-77 / SP-78 / SP-79 — Unified Display, Surface v2, Touch & Shell Integration Report

**Target Hardware:** Motorola Moto G60 4G (`hanoip` / Qualcomm SM7150)  
**Repository:** `/Users/dhan/IndOS`  
**Boot Mode:** RAM-only temporary boot (`fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img`)  
**Current Milestone Status (Updated: Ind Surface v2 UX Completion):**
- **Evidence Distinction:**
  - **Host UI / Input / Visual-Defect Acceptance:** **PASS** (`20 passed; 0 failed` in `tools/emulator_ui_test.rs` against shared production renderer & dispatcher at `1080x2460`).
  - **Interactive QEMU Emulator Acceptance:** **NOT PERFORMED** (`qemu-system-aarch64` and Docker daemon unavailable on host macOS).
  - **Physical `ILI7807S` Capacitive Touch Acceptance:** **UNRESOLVED ON SILICON** (preserved frozen from Gate 1; deferred to consolidated Phase 7 physical acceptance).
- **SP-76 (`MDSS/DSI0 RO probe`):** Implemented and wired into `Display Test`, `About Device`, and `Home` status via `display_panel_report()` (honest `UNAVAILABLE (HOST)` on host).
- **SP-77 (`Ind Surface v2 3-Zone Compositor`):** **UX COMPLETION HOST-ACCEPTED (`20/20 PASS`)** — All 7 screens visually reviewed and overlapping labels/reticle readability defects fixed; added live `ThemeMode` (`IndigoDark`, `OledContrast`, `AmberNight`), `ReticleMode` (`Always`, `PressOrK58`) with hollow non-obscuring cursor, real `EN`/`HI`/`TA` localized UI copy, 8-deep navigation history stack (`< BACK` unwind without ping-pong + `HOME` reset), `< PREV PATTERN` / `NEXT PATTERN >` / canvas tap on `Display Test`, and `32`-point continuous interpolated polyline stroke rendering + `stroke_count`/`sample_count` on `Touch Test`.
- **SP-78 (`ILI7807S QUPv3 SE6 Touch Bring-Up`):** **UNRESOLVED ON SILICON (PHYSICAL ACCEPTANCE 0%)** — Gate 1 Variant 1 (`spi_ice_exit()` after `0x40040 = 0xAE`) yields live `0xA3` ACKs and `16.0.10.0` FW readback, SM7150 TLMM `INTR_STATUS` write-`0` clear reduced fake edges (`59,240 -> 2,118/3,200`), but `A3_RAW` returns a 9-byte repeating pattern (`F3 E3 2F 4A 10 00 0A 00 D2`) rather than `0x5A` Demo packets, and `TOT_B1: 4009/81916` (`0x00011002 E:FF G:00`) remains open. Postponed to Phase 7 hardware debug.
- **SP-79 (`Touchscreen UI Navigation`):** **SOFTWARE DISPATCHER & FUNCTIONAL CONTROLS HOST-ACCEPTED; PHYSICAL TOUCH PENDING SP-78.** Full `Down -> Move -> Up / Cancel` capture, drag cancellation, out-of-bounds clamping, multi-depth history stack, and `Touch Test` multi-stroke tracking verified across all **47 targets** (`Home(10) + QuickSettings(10) + Settings(9) + AboutDevice(4) + HardwareDiagnostics(4) + DisplayTest(5) + TouchTest(5)`) using `#[cfg(test)] PointerSource::SimulatedInput` (never compiled into production builds, never conflated with physical touch).

---

## 0. Frozen Gate 1 Initialization Baseline (Variant 1 Silicon Comparison)

- **Source Firmware Hex:** `/Users/dhan/IndOS/tools/hanoip_assets/FW_ILITEK_TDDI_TM.bin` (`358,761 B`, SHA-256 `2be3ce9836bfe1ff90a32ad7b081389c0126cac47a0b058c8ecf3446248335e7`)
- **Blocked Firmware Asset:** `/Users/dhan/IndOS/tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin` (`127,584 B`, SHA-256 `af8866b0365ddfecd9287b2026fb58cd03dc50243832e2dbd3e4043882ab496a`; Block 1 AP `81,920 B` (`81,916 B` + 4B `0xFEA9BCBD`), Block 2 DATA `8,192 B`, Block 3 TUNING `512 B`, uploaded `90,624 B / 3 blocks`, Block 5 MP excluded)
- **Frozen Sequence:**
  1. `TLMM` pinmux/INT9 config (`INTR_RAW_STATUS_ENABLE = 1 << 4` in `INTR_CFG`) + QUPv3 SE6 SPI `2.4 MHz` (`1.298 Mbps` measured, `CS_TOGGLE=0`, `FRAG=0`, `M_ACTIVE=1`)
  2. `TP RESET` + `spi_ice_enter(ENABLE_DMA)` + chip ID read (`0x78071C03`)
  3. IRAM DMA host-download (`90,624 B`) + CRC/byte readback (`PROCEED_PAST_CRC = true` diagnostic condition; `0x00011002`.. mismatch table preserved open)
  4. `TDDI_CODE_RESET_ADDR (0x04_0040) = 0xAE` + `spi_ice_exit()` (`[0x82, 0x1B, 0x62, 0x10, 0x18]`, **strictly required per Variant 1 vs Variant 2 proof**) + `300 ms` INT9 edge settle + `spi_ap_pll_clk_wakeup()`
  5. AP version handshake (`RX21: 00 A3 00 C5 10 00 0A 00`, `16.0.10.0`), `fw_info @ 0x13FB0`, `P5_X_MODE_CONTROL (0xF0, 0x00)` Demo mode + `plug` out (`0x01, 0x11, 0x00`), then `0x5A` 43-byte Demo packet acquisition (INT9-first + `16 ms` `[0x83]` fallback).

---

## 1. Integrated Architecture Summary

### SP-76: Qualcomm MDSS MDP & DSI0 Display Panel Verification
- [kernel/src/hal/platform/display_panel.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs) inspects `GCC_DISP_HF_AXI_CBCR` (`0x0010_B024`) and `GCC_DISP_SF_AXI_CBCR` (`0x0010_B070`) prior to reading `MDSS_HW_VERSION` (`0x0AE0_0000`), `MDP_HW_VERSION` (`0x0AE0_1000`), `DISP_INTF_SEL` (`0x0AE0_1004`), `DSI_HW_VERSION` (`0x0AE9_4000`), `DSI_CTRL` (`0x0AE9_4004`), and `DSI_STATUS` (`0x0AE9_4008`) cleanly over TTBR1 `DEVICE_MMIO` 16 KB mappings in [verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs).

### SP-77: Bible §8.14.1 Ind Surface v2 Compositor Integration
- [kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) integrates the 3-zone `1080x2460` consumer shell across 7 screens:
  1. **Zone 1 (`62 px` Status Bar):** `IND OS`, active locale `[EN]`/`[HI]`/`[TA]`, uptime (`UP:..S`), pointer status (`TP:LIVE`/`TP:WT` or `K58 PTR`), and `SAFE` indicator.
  2. **7 Consumer Screens:** `Home` (Language chips + 4 Bento tiles `Settings`, `About Device`, `Display Test`, `Touch Test` + `Quick Settings` button + clean System Overview), `Quick Settings`, `Settings` (Theme toggle + `Hardware Diagnostics` button), `About Device`, `Hardware Diagnostics` (Gate 1 frozen audit + live `TOUCH ACQ` `IDLE_G9`/`EDGES`/`IRQ_P`/`POLL_P`/`CID`/`T_RAW0..15`), `Display Test` (4 patterns), and `Touch Test` (interactive stroke pad + real finger source counters).
  3. **Zone 3 (`128 px` Bottom Navigation Bar):** `[ < BACK ]` and `[ HOME ]` controls.

### SP-78 & SP-79: `ILI7807S` Live Touch Acquisition & Multi-Screen Pointer Routing
- [kernel/src/hal/platform/ilitek_tddi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ilitek_tddi.rs) preserves Variant 1 `spi_ice_exit()` after `0x40040 = 0xAE`, pairs `parse_hex_fw_info` (`0x13FB0`) with live `RX21` `0xA3` + `16.0.10.0` verification, sends `0xF0 0x00` Demo mode + `0x01 0x11 0x00`, and runs `poll_capacitive_touch()` (INT9-first + `16 ms` `[0x83]` Demo packet polling fallback, `43`-byte `0x5A` two's-complement checksum + `1080x2460` scaling).
- [kernel/src/hal/platform/geni_spi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/geni_spi.rs) sets `INTR_RAW_STATUS_ENABLE` (`1 << 4`) in SM7150 TLMM GPIO 9 `INTR_CFG` (`0x0390_9008`) per `pinctrl-sm7150.c` so short dual-edge touch pulses latch into `INTR_STATUS`.
- [kernel/src/hal/platform/touch_controller_core.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/touch_controller_core.rs) routes zero-synthetic `PointerEvent { x, y, kind }` across all 7 screens via `screen_targets`, `hit_test_pointer`, `PointerSource`, and `get_event_source_counts`.

---

## 2. Build, Packaging & Unit Test Verification (Current Snapshot)

- **Host UI, Visual Defect & UX Acceptance (`tools/emulator_ui_test.rs`):** **20 passed; 0 failed** (47/47 interactive targets verified across all 7 screens, pointer capture/drag-cancel/up/cancel semantics, corner & OOB safety, live `ThemeMode` pixel switching, hollow `ReticleMode` visibility toggle, 8-deep `< BACK` unwinding, `EN`/`HI`/`TA` visual diff, bidirectional `Display Test` patterns, multi-stroke `Touch Test` line rendering, 1 Hz `Hardware Diagnostics` flicker fix, and strict simulator-vs-hardware isolation)
- **Standalone Module Unit Tests:**
  - `touch_controller_core.rs`: **3 passed; 0 failed**
  - `/tmp/test_ili_wrap.rs`: **8 passed; 0 failed**
  - `geni_spi.rs`: **2 passed; 0 failed** (`-D warnings` clean)
  - `display_panel.rs`: **1 passed; 0 failed**
- **`make check && make kernel && make kernel-hanoip`:** **PASS** (`Kernel Load = 589,824 B`, `DTB Load = 343,054 B`, Rule N-06 **PASS**)
- **`make test-harness` & `make perf-check`:** **PASS** (`perf_budget::tests` 3 passed; 0 failed; 127 filtered out; `ux` `aarch64-unknown-none` check clean)
- **`make qemu-boot`:** **NOT PERFORMED / BLOCKED BY HOST ENV** (`qemu-system-aarch64` and Docker daemon absent on host macOS)

---

## 3. Physical Hardware Acceptance Gate (Moto G60 `ZD2225QGHM`)

Pending visual photo inspection and physical finger touch test on `ZD2225QGHM`:
1. Confirm `Home` renders cleanly with `TP:LIVE` (or inspect `Hardware Diagnostics` `STAGE` / `AP RESULT` / `TOUCH ACQ` telemetry).
2. Confirm physical finger `Down`/`Move`/`Up` strokes on `Touch Test` (`IRQ` / `POLL` counters incrementing only on real touch, zero phantom events idle).
3. Confirm physical finger tap navigation across `Home`, `Quick Settings`, `Settings`, `About Device`, `Display Test`, `Hardware Diagnostics`, `< BACK`, and `HOME`.

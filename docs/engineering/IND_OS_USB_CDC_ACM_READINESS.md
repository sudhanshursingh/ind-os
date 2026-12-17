# IND OS — USB DWC3 CDC-ACM Readiness & Silicon Verification Plan

- **Date:** `2026-12-12 06:00 IST`
- **Target Hardware:** Qualcomm SM7150 SSUSB DWC3 (`0x0A60_0000`), QUSB2 HS PHY (`0x088E_2000`), QSCRATCH (`0x0A6F_8800`), `GIC SPI 133` (`INTID 165`)
- **Source File:** [`kernel/src/drivers/usb_dwc3.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/usb_dwc3.rs) (`1,729` lines) + [`event_loop.rs:712-719`](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display/event_loop.rs#L712-L719)
- **Silicon Status:** **`UNVERIFIED / ISOLATED`** — Motorola Moto G60 (`ZD2225QGHM`) is absent, and `usb_dwc3::init()` is explicitly gated behind `option_env!("INDK_ENABLE_USB_DWC3_INIT")` because prior physical SM7150 testing caused a `~5s` hang and white-screen reset (`event_loop.rs:713`).

---

## 1. Capability Audit of Current DWC3 Implementation

| USB CDC-ACM Area | Code Status in `usb_dwc3.rs` | Observed Gap / Verification Requirement |
| :--- | :--- | :--- |
| **QUSB2 PHY & Clock/BCR Init** | **Implemented** (`init()`, `QUSB2_HANOIP_INIT_SEQ`, `GCC_USB30_PRIM_*`, `REFGEN_NORTH`, `TCSR` efuse) | `event_loop.rs:713` reports physical ~5s hang/white-screen reset when invoked after ABL fastboot handoff (likely APCS WDT / GDSC / `CSFTRST` or `QUSB2PHY_PRIM_BCR` conflict with active bootloader host session). **Must isolate step-by-step via `ramoops` boot markers when phone is attached.** |
| **Controller Soft-Reset & GCTL** | **Implemented** (`GSNPSID` check, `DCTL.CSFTRST`, `GCTL` Device + `DSBLCLKGTNG`) | Timeout poll `500 x 100 us = 50 ms`; hardware response unverified. |
| **Event Ring (`GEVNT`) & DMA** | **Implemented** (`alloc_coherent_dma(16384)`, `GEVNT` 4 KiB + TRB/EP buffers, `dc civac`/`cvac`) | Depends on `hanoip_resources::alloc_coherent_dma` NC mapping; silicon DMA coherence unverified. |
| **Descriptors (Device / IAD Config / Strings)** | **Implemented & Unit-Tested** (`VID=0x18D1 PID=0x4EE7`, IAD `75 B` `IF0` Comm + `IF1` Data, `EP 0x82/0x81/0x01`) | macOS `AppleUSBCDC` / `/dev/cu.usbmodem*` host driver match unverified on physical silicon. |
| **Control EP0 State Machine** | **Implemented** (`GET_DESCRIPTOR`, `SET_ADDRESS`, `SET_CONFIGURATION`, `CLEAR_FEATURE`, CDC `SET_CONTROL_LINE_STATE` / `GET_LINE_CODING` / `SET_LINE_CODING`, STALL on unsupported) | 2-stage & 3-stage `TRB` handshakes never verified under real host USB resets on silicon. |
| **Bulk IN (`0x81`) / OUT (`0x01`)** | **Implemented** (`configure_bulk_eps`, `kick_bulk_in`, `arm_bulk_out`, host command parser `PING`/`INFO`/`DIAG`/`BL`/`VIB`/`REBOOT_BOOTLOADER`) | `M0-D` added `tx_dropped_bytes` overflow counter + deferred drain from `logger::drain_usb_deferred` in `poll()`. |
| **USB Reset & Disconnect Recovery** | **Partially Implemented → Hardened in `M0-D`** | `DEVT_RESET` and `DEVT_DISCONNECT` previously left `ep1_out_busy` / `ep1_in_busy` stale until `SET_CONFIGURATION`; `M0-D` resets busy flags on reset/disconnect. Real cable unplug/replug recovery unverified on phone. |
| **USB Suspend / Resume (`L1`/`L2`)** | **NOT IMPLEMENTED** (`Missing`) | `DEVTEN` (`line 1478`) does not enable `ULStChng` / `WakeUp` (`DEVT_SUSPEND`/`DEVT_WAKEUP` unhandled in `poll()`). Host USB sleep may stall/disconnect until reconnect. |
| **CDC Interrupt Notification (`EP 0x82`)** | **Endpoint Configured Only** | EP5 (`0x82`) configured (`lines 680-684`), never sends CDC `SERIAL_STATE` (`DCD`/`DSR`) packets. macOS `cu.usbmodem*` works without `SERIAL_STATE` on standard CDC-ACM, but some terminal clients inspect `DTR`/`DSR`. |
| **Runtime Decoupling** | **Improved in `M0-D`** | `log_line` no longer blocks or drops pre-enumeration logs (`push_usb_deferred` + `try_lock`). However, `poll()` is still invoked only inside `event_loop.rs:791` unless future `M7-A` `SPI 133` ISR/task pumps it independently. |

---

## 2. Exact Physical Validation Procedure (`ZD2225QGHM`)

**Step 1 — Safe Deferred-On Image Build & Boot:**
```bash
INDK_ENABLE_USB_DWC3_INIT=1 make kernel-hanoip
fastboot devices -l
fastboot boot target/indos-hanoip-boot.img
```
*(If `usb_dwc3::init()` triggers the prior ~5s white-screen reset, immediately boot a normal non-`INDK_ENABLE_USB_DWC3_INIT` image and inspect `ramoops` `last_kmsg` lines added in `M0-D` to identify the exact `init()` sub-step where it reset!)*

**Step 2 — Expected macOS Host Enumeration & Serial Port Check:**
```bash
# Within 5s of kernel reaching event loop:
system_profiler SPUSBDataType | grep -A 12 "Moto G60\|Ind OS\|4ee7"
# Expected VID/PID: 0x18D1 / 0x4EE7 ("Ind OS" / "Moto G60 Telemetry Bridge" / "ZD2225QGHM-INDOS")
ls -l /dev/cu.usbmodem*
```

**Step 3 — Boot-Log Capture & Interactive Command Test:**
```bash
# Replace <port> with observed /dev/cu.usbmodem* path:
screen /dev/cu.usbmodem* 115200
# Send:
PING
INFO
DIAG
```
Expected: `INDOS USB-CDC ONLINE (hanoip SM7150)`, deferred early `[STAGE:*]`/`[INFO ]` backlog flushed automatically without blocking UI, followed by `OK INDOS PONG`.

**Step 4 — Cable Disconnection & Reconnection Stress:**
1. Unplug USB-C cable while screen UI stays active -> confirm touchscreen & display remain smooth at normal cadence with **0 stalls / 0 panics** (`DEVT_DISCONNECT` handled cleanly, `DiagRing` & `USB_DEFERRED_RING` absorb logs without spin).
2. Replug USB-C cable -> confirm `/dev/cu.usbmodem*` re-enumerates cleanly and `PING` responds again.
3. Also validate USB Suspend/Resume behavior when macOS sleeps host port (to scope future `DEVT_SUSPEND` work cleanly).

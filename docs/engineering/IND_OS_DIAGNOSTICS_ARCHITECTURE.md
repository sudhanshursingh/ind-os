# IND OS — Diagnostics Architecture & Fallback Hierarchy (`M0-D`)

- **Date:** `2026-12-12 06:00 IST`
- **Git HEAD:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B telephony + M0-D diagnostic hardening`)
- **Design Rule:** Every boot stage (`_start` → early MMU → higher-half → UFS → runtime/UI) has an active, non-blocking diagnostic sink. Failure of any external bus (PL011 UART on `hanoip`, USB DWC3 cable disconnected, or UFS offline) **never blocks boot or drops fatal panic context**.

---

## 1. End-to-End Diagnostic Pipeline

```
  Producers (Boot stages, Drivers, ISRs, Panic/Exceptions)
     │
     ├─► stage_marker!() / log_*!() [logger.rs]
     │     ├─► 1. DIAG_RING (`TryLockRing<8192>`, always active, zero spin)
     │     ├─► 2. Early PL011 Console (`QEMU` active; safe no-op on `hanoip` base=0)
     │     ├─► 3. RAMOOPS Hook (`main.rs:180` -> `ramoops::record_line` via `try_lock`)
     │     └─► 4. USB_DEFERRED_RING (`TryLockRing<4096>`, decoupled from USB/UI loop)
     │
     ├─► #[panic_handler] & panic_exception() [panic.rs]
     │     ├─► EarlyUart (`QEMU` MMIO)
     │     ├─► logger::emit_panic_line() -> DIAG_RING + USB_DEFERRED_RING
     │     ├─► ramoops::record_panic() (unconditional on ALL platforms, `try_lock`)
     │     └─► Emergency Framebuffer Banner (`hanoip`, guarded by AT S1E1W + PANIC_FB_GUARD)
     │
     └─► Post-Storage Flush [fs/persist.rs]
           └─► `save_active_diagnostic_snapshot()` -> `IndFs` WAL (`FILE_DIAG_LOG = "diag_log.bin"`, CRC32C)
```

---

## 2. Boot-Stage Reachability Matrix

| Boot Stage | Active Channels (`QEMU virt`) | Active Channels (`Moto G60 hanoip`) | Residual Blind Spot / Owner |
| :--- | :--- | :--- | :--- |
| **`boot.s` (`EL2 -> EL1`, MMU off)** | Assembly only; DTB pointer & FDT header validated (`M1-B`), bad DTB halts (`DAIF` masked + `wfe`) | Assembly only; DTB validated (`M1-B`), `qcom_watchdog` disabled at `main.rs:56` | Physical silicon DTB/warm-reset persistence **UNVERIFIED** |
| **Early `kernel_main` (`MMU off -> TTBR0/1`)** | `DIAG_RING` + `USB_DEFERRED_RING` + `PL011 UART` | **`DIAG_RING` + `USB_DEFERRED_RING`** (`PL011` safely muted at `console.rs:set_console_base(0)`) | Preserved in RAM until `ramoops` / `UFS` / `USB` come online (`M0-D` fixed!) |
| **`kernel_main_higher_half` (`TTBR1 16K`)** | `DIAG_RING` + `PL011` + `DAIF`-masked `panic` → `ramoops` (`M1-B`) | `DIAG_RING` + **`ramoops` physical `Normal-NC` tail (`0x9d6c_0000`, two-phase `dsb` commit)** + `logger::register_ramoops_sink` + `M1-A` intact `ExceptionContext` | IRQ-safe global locks (`M1-C`) pending |
| **Storage Online (`IndFs` mounted)** | All above + `diag_log.bin` WAL (`persist.rs`) | All above + UFS `indos_persist`/`kpan`/`last_parti*` (`c98fa6d` allowlist) `diag_log.bin` | Physical UFS `diag_log.bin` write requires silicon boot |
| **Interactive / EL0 Runtime** | Same + future EL0 `logd` | Same + optional opt-in `usb_dwc3::poll()` draining `USB_DEFERRED_RING` when enumerated | `usb_dwc3::init()` isolated by default (`event_loop.rs:715`) until silicon reset debug (`M0-D` / `HW`) |

---

## 3. Non-Blocking Guarantee, Overflow & Recovery Properties

1. **Zero Spinlock Deadlock / Zero UI Stall:**
   - `logger.rs` uses `AtomicBool::compare_exchange` (`TryLockRing::with_try`) for all producer writes (`emit_stage`, `_log`, `emit_panic_line`, `push_usb_deferred`). If contended inside an IRQ or nested fault, the producer never spins and increments `DIAG_CONTENTION_DROPS`.
   - `ramoops::record_line` / `record_panic` use `RAMOOPS.try_lock()` and increment `RAMOOPS_DROPPED_LINES` rather than self-deadlocking in traps.
   - `usb_dwc3::log_line` uses `USB_DWC3_STATE.try_lock()`, falling back immediately to `logger::push_usb_deferred` when busy, uninitialized, or disconnected.
2. **Explicit Overflow Telemetry (`DiagStatsSnapshot` & `RamoopsStatusSnapshot`):**
   - `ByteRing<N>` tracks `total_records`, `total_bytes`, `dropped_records`, `dropped_bytes`.
   - `RamoopsStatusSnapshot` tracks `wrapped_bytes`, `dropped_lines`, and `prev_partial_recovery`.
   - `UsbDwc3Report` tracks `tx_dropped_bytes` on DWC3 internal `tx_ring` wraparound.
3. **Incomplete / Corrupt Log Recovery:**
   - `ramoops::parse_and_reset_backing` cleanly restores validated (`RAMOOPS_MAGIC` + digest match) previous logs; if a sudden crash/reset tore the header/digest (`magic == RAMOOPS_MAGIC`, digest mismatch, `prev_boot > 0`), it salvages printable ASCII log lines into `prev_tail` with `prev_partial_recovery = true`, while rejecting garbage (`magic != RAMOOPS_MAGIC`) with `prev_len == 0`.
   - `persist::decode_diagnostic_blob` validates dual `IDLG` magic markers, version `1`, `checked_add` payload length, and CRC32C checksum over `header + payload` before returning persisted `diag_log.bin` data.

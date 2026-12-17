# IND OS — M0-D Diagnostics & USB CDC-ACM Implementation Report

- **Date:** `2026-12-12 06:03 IST`
- **Task:** `M0-D` — Diagnostic Architecture, Non-Blocking Buffering, Persistent Crash/Boot Logs, & USB CDC-ACM Readiness
- **Git Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B telephony + M0-D diagnostic hardening`)
- **Candidate Hanoip Image:** `target/indos-hanoip-boot.img` (`3,067,904 B` / `2.93 MB`, SHA-256 `75cf79146f4fead59c1dafc16272453feb1ffab4e75d61dec282656be1c41a4f`)
- **Companion Architecture & USB Docs:**
  - [IND_OS_DIAGNOSTICS_ARCHITECTURE.md](file:///Users/dhan/IndOS/IND_OS_DIAGNOSTICS_ARCHITECTURE.md)
  - [IND_OS_USB_CDC_ACM_READINESS.md](file:///Users/dhan/IndOS/IND_OS_USB_CDC_ACM_READINESS.md)

---

## 1. Existing Gaps Discovered During Audit

1. **`logger.rs` & `console.rs` blind spot:** `main.rs:52` disables PL011 UART (`set_console_base(0)`) on `hanoip`, and `register_ramoops_sink` (`main.rs:180`) only hooked `stage_marker!()`, leaving `_log()` (`log_info!`/`log_warn!`/`log_error!`) silently discarded on `hanoip`. There was no non-blocking early ring buffer, no overflow counters, and no deferred USB backlog.
2. **`ramoops.rs` incomplete-write & lock gaps:** `parse_and_reset_backing` (`ramoops.rs:510`) discarded all previous-boot logs on digest mismatch; `record_line`/`record_panic` used blocking `.lock()` without drop telemetry; ring wrapping did not count `wrapped_bytes`.
3. **`panic.rs` hardware-exception & platform gaps:** `record_panic` ran only inside `if PLATFORM == "hanoip"` inside `#[panic_handler]` (omitting non-hanoip builds), and `panic_exception(&ExceptionContext)` did not record to `ramoops` or `logger`. (`exceptions.s` register clobbering & `boot.s` DTB checks remain scoped to `M1-A` / `M1-B`.)
4. **`fs/persist.rs` lacked diagnostic log persistence:** `IndFs` WAL stored only app/settings DBs, with no dedicated sealed diagnostic snapshot across reboots.
5. **`usb_dwc3.rs` CDC-ACM isolation & state gaps:** Physical SM7150 init causes a `~5s` hang/reset (`event_loop.rs:713`) so `usb_dwc3::init()` is deferred by default; `log_line` previously blocked on `USB_DWC3_STATE.lock()`, dropped pre-configuration messages, lacked `tx_dropped_bytes` overflow telemetry, left `ep1_out_busy`/`ep1_in_busy` stale across `DEVT_RESET`/`DEVT_DISCONNECT`, and omitted `Suspend`/`Resume` handling.

---

## 2. Implemented Changes (`5` Kernel Files + `1` Host Harness)

Note: Scope exceeds 3 source files solely because end-to-end diagnostic delivery spans producer (`logger.rs`), panic capture (`panic.rs`), DRAM persistence (`ramoops.rs`), FS persistence (`persist.rs`), and deferred USB drain (`usb_dwc3.rs`), as explicitly authorized in M0-D §7. Zero changes were made to `boot.s`, `exceptions.s`, `geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `ufs_hanoip.rs`, `mm/`, `task/`, or `userspace/`.

1. [`kernel/src/logger.rs`](file:///Users/dhan/IndOS/kernel/src/logger.rs):
   - Added `ByteRing<N>` (`DIAG_RING_CAPACITY = 8192`, `USB_DEFERRED_CAPACITY = 4096`) inside `AtomicBool` non-blocking `TryLockRing<N>` (`with_try`, `with_bounded`).
   - Added `DiagStatsSnapshot` (`total_records`, `total_bytes`, `dropped_records`, `dropped_bytes`, `contention_drops`, `usb_dropped_bytes`, `ring_used`, `usb_pending`, `active_routes`).
   - Wired both `emit_stage` and `_log` (`log_*!`) into `DIAG_RING`, `USB_DEFERRED_RING`, and recursion-guarded `RAMOOPS_STAGE_HOOK`, plus `emit_panic_line`, `push_usb_deferred`, `drain_usb_deferred`, `copy_diag_ring`.
2. [`kernel/src/hal/platform/ramoops.rs`](file:///Users/dhan/IndOS/kernel/src/hal/platform/ramoops.rs):
   - Switched `record_line` & `record_panic` to non-blocking `RAMOOPS.try_lock()` + `RAMOOPS_DROPPED_LINES`.
   - Added `wrapped_bytes`, `dropped_lines`, and `prev_partial_recovery` to `RamoopsStatusSnapshot`.
   - Salvages printable ASCII tail on incomplete header/digest writes (`magic == RAMOOPS_MAGIC`) while rejecting bogus magic cleanly.
3. [`kernel/src/panic.rs`](file:///Users/dhan/IndOS/kernel/src/panic.rs):
   - Added `format_exception_panic_line` + unconditional `logger::emit_panic_line` & `ramoops::record_panic` on both `panic_exception(&ExceptionContext)` and `#[panic_handler]`.
4. [`kernel/src/drivers/usb_dwc3.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/usb_dwc3.rs):
   - Added `tx_dropped_bytes` overflow counter on `push_tx_bytes`.
   - Changed `log_line` to non-blocking `try_lock()` with fallback to `logger::push_usb_deferred`; drains `logger::drain_usb_deferred` in `poll()` when configured.
   - Clears `ep1_out_busy`/`ep1_in_busy` cleanly on `DEVT_RESET` & `DEVT_DISCONNECT` + unit tests (`dwc3_event_decoder`, descriptors, overflow field). Zero unverified register init changes.
5. [`kernel/src/fs/persist.rs`](file:///Users/dhan/IndOS/kernel/src/fs/persist.rs):
   - Added `FILE_DIAG_LOG = "diag_log.bin"`, CRC32C-sealed `encode_diagnostic_blob` / `decode_diagnostic_blob`, and `save_diagnostic_snapshot_on` / `load_diagnostic_snapshot_on` / `save_active_diagnostic_snapshot`.
6. [`tools/diagnostics_host_test.rs`](file:///Users/dhan/IndOS/tools/diagnostics_host_test.rs) *(new host test harness)*:
   - Covers all 10 mandatory diagnostic requirements (`ring` insert/wraparound/overflow, 6-thread concurrent producers, disconnected/no-consumer USB, `panic` & torn `ramoops` recovery, `IndFs` `diag_log.bin` WAL persistence + CRC corruption rejection, boot-stage routing).

---

## 3. Test & Verification Results (Post-Final-Edit)

| Suite / Command | Observed Result | Status |
| :--- | :--- | :---: |
| `INDK_PLATFORM=hanoip rustc --edition 2021 --test tools/diagnostics_host_test.rs -o /tmp/indos_diag_test && /tmp/indos_diag_test --test-threads=1` | **`12 passed; 0 failed`** (`0.01 s`, covers tests 1–10 + `ramoops` + `usb_dwc3` codecs) | **PASS** |
| `rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/indos_svc_m0d && /tmp/indos_svc_m0d --test-threads=1` | **`88 passed; 0 failed`** (`0.08 s`) | **PASS** |
| `rustc --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/indos_sec_m0d && /tmp/indos_sec_m0d` | **`61 passed; 0 failed`** (`0.37 s`) | **PASS** |
| `make check` (`indk` QEMU, `hanoip_hw`, `devmgr`, `testsuite`) | **`0` errors** (`1.35 s` + `1.35 s` + `0.00 s` + `0.00 s`) | **PASS** |
| `make perf-check` (SP-67 zero-heap + `ux` aarch64) | **`3/3` + `aarch64` check clean** | **PASS** |
| `make kernel-hanoip` | Packaged `target/indos-hanoip-boot.img` (`3,067,904 B`) | **PASS** |
| `git diff --stat 29e34ad` (frozen touch) & `ufs_hanoip.rs` / `userspace/` diff vs `M0-A` | **`0 B` diff** | **INTACT** |
| Live QEMU (`qemu-system-aarch64` / `indos-qemu`) | Environment tooling absent on host | **UNAVAILABLE** |
| Live Moto G60 (`ZD2225QGHM`) USB CDC-ACM, `ramoops`, & UFS `diag_log.bin` | Phone disconnected during session; `usb_dwc3::init()` isolated pending silicon debug | **UNVERIFIED / BLOCKED** |

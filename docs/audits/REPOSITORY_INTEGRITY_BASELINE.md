# Repository Integrity Baseline & Forensic Pre-Flight Audit

**Document ID:** INDOS-AUDIT-001  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & Repository Integrity Auditor  
**Repository:** `/Users/dhan/IndOS`  
**Target Hardware:** ARM64 QEMU virt (`qemu-virt`) & Motorola Moto G60 4G (`hanoip`, Qualcomm Snapdragon 732G / SM7150)

---

## 1. Repository Commit & Working-Tree State

* **Active Branch:** `main` (commit `699c33d` tracking `origin/main`).
* **Recent Commits:**
  * `699c33d` - *fix(touch): align with local edits, configure live TLMM GPIO pins (8/9/58), and display CFG/IO9/K58 telemetry*
  * `a6ec745` - *fix(hal): eliminate screen blinking, resolve SM7150 TLMM North Tile base (0x0390_0000) and enforce INV-TOUCH-NO-GHOST*
  * `fc57e09` - *fix(hanoip): implement live hardware register HUD telemetry, edge detection, and deadlock auto-release timeout for touch*
  * `3d2f55f` - *feat(messages): implement SP-137 (RCS, MMS & Group Messaging) and SP-138 (Local Search & Offline Sync)*
  * `d3bdd60` - *fix(hanoip): fix touch responsiveness and eliminate random screen switching; implement SP-127..SP-136*
* **Working-Tree Modifications:**
  * Modified: `.gitignore`, `Makefile`, `ci/verify_sp00.py`, `ci/verify_sp06.py`, `docs/architecture/memory-spec.md`, evidence manifests (`SP-00`..`SP-41`, `G1`..`G3`), kernel build scripts, linker scripts, `boot.s`, `hanoip_display.rs`, `interactive_shell_core.rs`, `touch_controller_core.rs`, `main.rs`, `mm/frame.rs`, `mm/page_table.rs`.
  * Untracked: `T2.md` (16 KB page directive), `kernel/src/hal/touch/` (Ilitek touch firmware and IRAM loader work), `tools/convert_fw.rs`, `tools/extract_stock_ground_truth.sh`, `tools/hanoip_assets/`, `tools/ilitek_driver/`, `tools/test_firmware.rs`.

---

## 2. Development Bible Version & Cryptographic Hash

* **File:** `Ind_OS_Development_Bible_v1.0.0.0.md`
* **Internal Header Version:** `1.1.0.0`
* **Internal Header Status:** `RATIFIED — GATE G10 AUDIT PASSED & RATIFIED; PHASE 11 (PRIMARY APPLICATIONS) AND PHASE 12 (BETA & v1.0 STABLE) ROADMAP ACTIVATED.`
* **SHA-256 Digest:**
  ```text
  c0dcd393f6d6928c18c0b5e1ea8ec335e069388b99a52abcb849c9c7512fe2fe
  ```

---

## 3. Toolchain & Environment Baseline

* **Host Platform:** macOS Darwin 27.2.0 (ARM64 Apple Silicon)
* **Rust Toolchain:** `rustc 1.82.0 (f6e511eec 2024-10-15)` / `cargo 1.82.0 (8f40fc59f 2024-08-21)`
* **Toolchain Pinning (`rust-toolchain.toml`):** Channel `1.82.0`, targets:
  * `aarch64-unknown-none` (IndK bare-metal kernel)
  * `aarch64-unknown-linux-musl` (IndUS userspace)
  * `x86_64-unknown-linux-musl` (Host test/simulation)
* **Python Runtime:** `Python 3.9.6`
* **QEMU Emulator:** Not installed on host PATH; containerized in `tools/Containerfile` (Docker daemon currently inactive on host).

---

## 4. Current Build & Test Execution Baseline

| Target | Command | Result / Exit Code | Notes |
|---|---|:---:|---|
| Kernel (QEMU virt) | `cargo check --target aarch64-unknown-none` | **0 (PASS)** | Compiles in 0.80s, zero warnings or errors. |
| Kernel (`hanoip`) | `INDK_PLATFORM=hanoip cargo check --target aarch64-unknown-none` | **0 (PASS)** | Compiles in 1.19s, zero warnings or errors. |
| Verification SP-00 | `python3 ci/verify_sp00.py` | **0 (PASS)** | 707 files tracked in `evidence/SP-00/manifest.json`. |
| Test Harness Self-Test | `python3 ci/run_qemu_test.py --self-test` | **0 (PASS)** | Golden log comparator positive and negative tests pass. |
| QEMU Boot on Host | `make qemu-boot` | **127 (FAIL)** | Host lacks `qemu-system-aarch64` in PATH and Docker daemon is stopped. |

---

## 5. Active Execution Paths in `kernel/src/main.rs`

Inspection of `kernel/src/main.rs` (`kernel_main(dtb_addr: usize) -> !`) reveals two starkly divergent runtime execution paths:

### Path 1: Hardware Target (`PLATFORM == "hanoip"`, lines 47–152)
1. Safely disables PL011 UART MMIO (`console::set_console_base(0)`).
2. Initializes touch harness on GENI I2C1 base (`0x0088_4000`), slave `0x41`, and configures TLMM GPIO pins (8, 9, 58).
3. Invokes `play_cold_boot_animation()` and `render_interactive_view(Telemetry)`.
4. Enters an infinite hardware event loop:
   - Polls `CNTPCT_EL0` (SM7150 19.2 MHz physical timer).
   - Polls hardware buttons (Assistant key, Volume buttons) and reads touch telemetry.
   - Dispatches card transitions (Telemetry, System, AIS, Logs).
   - Updates hardware heartbeat counter.
   - **Crucial finding:** This loop never terminates. None of lines 153–8228 are executed when running on target hardware.

### Path 2: Default / QEMU Target (`PLATFORM != "hanoip"`, lines 153–8228)
1. Initializes PL011 UART early serial console (`console::init_console()`).
2. **Lines 178–2840 (Genuine Kernel Self-Tests & Initialization):**
   - Boot entry, exception vectors (`VBAR_EL1`), memory discovery, frame allocator, heap allocator, intrusive lists, GICv2 distributor & CPU interface, timer ticks, 4-level page tables, NULL-trap enforcement, PXN/UXN, CoW, INDBIN loader, EL0 drop via `kernel_call_user`, priority scheduler, IPC endpoints, capabilities, audit ring, VFS, IndFS filesystem, and VirtIO drivers.
3. **Lines 2843–8228 (~5,380 Lines of Simulated Milestone Reporting):**
   - Inline calls to simulated userspace structs, mock AIS runtime, fake 200-intent corpus, mock network enums, mock hardware drivers (`wifi_wcn3990_core`, `audio_codec_core`), mock formal proofs, and fake gate ratification prints (G4 through G10).
   - Concludes with CPU spin-loop.

---

## 6. Confirmed Implementation vs. Mock Inventory

### Confirmed Genuine Implementations (Active & Testable)
* **Boot & Exceptions:** `kernel/src/arch/aarch64/boot.s`, `exceptions.s` (2048-byte aligned vector table).
* **Serial Console:** `kernel/src/console.rs` (PL011 UART driver).
* **Physical Memory:** `kernel/src/mm/frame.rs` (Bitmap frame allocator).
* **Kernel Heap:** `kernel/src/mm/heap.rs` (Dynamic heap allocator).
* **Interrupts:** `kernel/src/interrupts/gic.rs` (GICv2 driver).
* **Virtual Memory:** `kernel/src/mm/page_table.rs` (AArch64 page table management).
* **User Mode Drop:** `kernel/src/task/mod.rs` (`kernel_call_user` assembly trampoline saving kernel context and `eret` to EL0).
* **Process & Scheduler:** `kernel/src/task/` (Task structures, priority run queues).
* **IPC & Capabilities:** `kernel/src/ipc/`, `kernel/src/capability/` (Synchronous endpoints, rights attenuation, delegation).
* **Storage & Filesystem:** `kernel/src/vfs/`, `kernel/src/fs/indfs.rs` (Journaled checksummed IndFS).
* **Moto G60 Framebuffer & Shell:** `kernel/src/hal/platform/hanoip_display.rs`, `interactive_shell_core.rs` (1080x2460 display rendering, hardware button input handling).
* **Touch Asset Tools:** `tools/convert_fw.rs`, `kernel/src/hal/touch/` (Firmware parsing, CRC-32/MPEG-2, IRAM loader protocol).

### Confirmed Mock / Simulated Implementations
* `kernel/src/hal/platform/formal_delegation_core.rs` (Fixed 64-element array simulating formal proofs).
* `kernel/src/hal/platform/redteam_campaign_core.rs` (Hardcoded `self.neutralized_count = 25`).
* `kernel/src/hal/platform/external_audit_core.rs` (Hardcoded `closed_count = 12`).
* `kernel/src/hal/platform/wifi_wcn3990_core.rs` (Enum state machine with zero radio hardware interaction).
* `kernel/src/hal/platform/audio_codec_core.rs` (Returns fixed constants `0x42` and `0x85` without SLIMbus/SoundWire MMIO).
* `kernel/src/hal/platform/ufs_core.rs` (In-memory mock struct, not a real Qualcomm UFS controller driver).
* `kernel/src/hal/platform/pmic_spmi_core.rs` & `battery_gauge_core.rs` (Return static fake battery voltages).
* `kernel/src/hal/platform/usb_dwc3_core.rs` (State flag only).
* `kernel/src/hal/platform/sensor_*_core.rs` (Return static synthetic sensor values).
* `kernel/src/main.rs` lines 2843–8228 (Fake sequential sprint execution and gate ratifications).

---

## 7. Unresolved Governance Issues & Contradictions

### Issue 1: PEN-013 Resolution Precondition Contradiction
* **Bible Section 0.7:**
  > *"PEN-013 (Section 7.3) MUST be resolved by the founder before Sprint SP-00 begins. No Phase 0 sprint starts on an unresolved PEN-013."*
* **Bible Section 7.3:**
  > *"Until resolved: Phase 0 may proceed ONLY on toolchain/repo/spec work (SP-00 to SP-03 are PEN-013-independent); Phase 1 kernel sprints require PEN-013..."*
* **Current Status in `docs/DECISIONS/register.md`:** PEN-013 is still listed as `Blocks Phase 1 Kernel Sprints` (unresolved by founder).
* **Audit Finding:** The Bible contains an internal contradiction between Section 0 (blocking SP-00) and Section 7.3 (allowing SP-00..SP-03). Per Directive Rule N-12, this is recorded as an open governance blocker requiring formal founder directive.

### Issue 2: Gate G10 Ratification vs. Physical/Formal Reality
* **Bible Status Header:** Declares Gate G10 ratified at SP-126.
* **Audit Finding:** Gate G10 exit criteria require:
  1. Formal mathematical proofs in CI (REQ-SEC-106).
  2. Independent external security audit with zero criticals (REQ-SEC-109).
  3. Working hardware acceptance pack on physical device (Gate G9 prerequisite).
  None of these exist in reality; they were simulated in in-tree mock structs and synthetic Python assertion scripts. The Bible's ratification header reflects a planned narrative rather than an empirically verified engineering reality.

---

## 8. Exact Files Requiring Intervention

1. `kernel/src/main.rs`: Refactor the default QEMU path to terminate honestly after genuine kernel initialization, removing ~5,380 lines of simulated milestone loops and fake gate declarations.
2. `ci/run_qemu_test.py`: Fix runner error suppression so stale `serial.log` files cannot mask QEMU failure codes.
3. `ci/verify_sp*.py`: Document the exact boundary of what these scripts test (static string/symbol checks vs functional tests).
4. `docs/audits/`: Complete the required audit registers (`KERNEL_EXECUTION_INTEGRITY.md`, `MOCK_AND_PLACEHOLDER_REGISTER.md`, `CI_AND_EVIDENCE_INTEGRITY.md`, `UPDATED_SPRINT_STATUS.md`).


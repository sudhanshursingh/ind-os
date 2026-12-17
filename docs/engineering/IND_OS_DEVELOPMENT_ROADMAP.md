# IND OS — Stage-by-Stage Development Roadmap

- **Audit Date:** `2026-12-08` *(Progress Note `2026-12-16`: Phase 0..M8 implemented across Host/QEMU, with **M8 physical Moto G60 test FAILING [display worked, touchscreen unresponsive]**; **M9 Physical Hardware Stabilisation & Touchscreen Recovery** implemented [`geni_spi.rs` post-read IRQ ACK + storm/recovery tracking, `ilitek_tddi.rs` `TouchHwCheckpoint` + reset verification, `hanoip_display.rs` SE6 recovery before retry, `userspace/runtime.rs` `hanoip` Core-0 affinity pinning, `hanoip_display/event_loop.rs` deferred `loop_iter >= 12` EL0 launch + live `m9_loop_hb`, `render_system.rs`/`render_diagnostics.rs` LockScreen & Panel 2 M9 checkpoint strip, `input.rs` `py >= 1640` swipe unlock], verified across Host [`m8_touch_host_test` `76/76`], `ci/verify_persistent_qemu.py` [`10/10`], and 5 QEMU `virt` configs [`exit=0`], and booted via `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` `OKAY [10.234s]`; physical M9 verification pending user test. See [IND_OS_M9_IMPLEMENTATION.md](file:///Users/dhan/IndOS/IND_OS_M9_IMPLEMENTATION.md), [IND_OS_M9_ACCEPTANCE_RESULTS.md](file:///Users/dhan/IndOS/IND_OS_M9_ACCEPTANCE_RESULTS.md), and [PROJECT_STATUS.md](file:///Users/dhan/IndOS/PROJECT_STATUS.md).)*
- **Target Device:** Motorola Moto G60 4G (`hanoip`, Qualcomm SM7150 / `ZD2225QGHM`) & QEMU `virt` ARM64
- **Guiding Principle:** Stop adding UI screens, mock apps, or speculative optimizations until each underlying OS layer is **architecturally sound, bug-free, multi-core/EL0-capable, and physically verified on hardware**.

---

## Executive Sequencing Summary

| Phase | Priority | Focus Area | Primary Exit Gate |
| :--- | :---: | :--- | :--- |
| **Phase 0** | **P0** | Physical Display/Touch/CABC + Kernel Soundness & USB Serial Console | Zero silicon regressions + CDC-ACM logging + critical kernel bug fixes |
| **Phase 1** | **P1** | Kernel Foundation: Real SMP (8 cores), IRQ-Safe Sync, Dynamic Memory (>256 MiB / Align / ASID) & Security Enforcement | 8-core SMP & EL0 process isolation running natively on `hanoip` |
| **Phase 2** | **P1** | Hardware Interrupts, Real Block/Bus I/O, PMIC/Thermal Closed Loop & First-Class IPC | IRQ-driven UFS/SPI/I2C/USB, live PM6150/TSENS verified on device, `telephony` fixed |
| **Phase 3** | **P2** | Real OS Architecture: Unify UI Tree (`kernel/src/ui` -> EL0 `uxd`), Activate `devmgr`/`initd`/`net`/`store`, Core SoC TZ PAS + GLINK/QRTR | Display/UI moved out of EL1 into EL0; physical Wi-Fi, BT, or Modem verified on silicon |
| **Phase 4** | **P2/P3** | High-Bandwidth Media & Sensing: GPU (`Adreno 618` / KGSL), Audio (`ADSP`/`WCD937x`), Sensors (`SSC`), Camera (`ICP`/`CSI`) | Hardware-accelerated 120 Hz compositing, real speaker audio, real camera capture |
| **Phase 5** | **P3** | Real AIS Layer (`aisd` + Quantized/NPU Inference) & Performance Benchmarking Suite | Real ML/SLM execution over Capability + `ConsentBroker` + measured latency targets |

---

## Phase 0 (`P0`) — Physical Display/Touch Verification, Kernel Correctness Fixes & Live Debug Transport

### 1. Objective
Validate the uncommitted Dec 8 Display/Touch/CABC boot image (`target/indos-hanoip-boot.img`), bring up **live USB DWC3 CDC-ACM serial logging** (so Moto G60 debugging stops relying solely on phone-screen screenshots/photos), and fix the concrete kernel/service bugs discovered in this audit.

### 2. Existing Implementation
- Display & Touch geometry/stride/CABC-retry/tear fixes packaged in `target/indos-hanoip-boot.img` (`155/155` `emulator_ui_test`, `5/5` `display_panel`).
- `drivers/usb_dwc3.rs` (`1,722` SLOC) wired in `event_loop.rs`, unverified on macOS USB host.
- `ramoops` crash log (`256 KiB` at `cont_splash_region` tail).

### 3. Missing Components & Critical Fixes
1. **Silicon Confirmation (`ZD2225QGHM`):** Boot `target/indos-hanoip-boot.img` via `fastboot boot` to prove:
   - Full `1080x2460` scanout boundaries & stride alignment (`Display Lab`),
   - Full `0..=1079 x 0..=2459` edge/corner reachability (`TouchTest`),
   - Tear-free Quick Panel swipe-down & scroll limits,
   - Elimination of the ~2s post-click CABC dimming (`DCS 0x55 0x00` vs `0x53 WRCTRLD` / `DSI_CMD_DMA_CTRL` diagnostics over USB).
2. **USB CDC-ACM Telemetry Bring-Up:** Verify macOS `/dev/cu.usbmodem*` enumeration with `usb_dwc3.rs`, and stream `logger` + `ramoops` + `DISPLAY_PANEL_REPORT` TX results over USB serial.
3. **Immediate Kernel & Service Bug Fixes (Verified in Audit):**
   - `kernel/src/mm/heap.rs:80`: Honor `layout.align()` when > 16 bytes (instead of discarding `_align`).
   - `kernel/src/arch/aarch64/exceptions.s:23-25, 145`: Save `x0`/`x1` to stack **before** writing `exception_id` and `elr_el1`.
   - `kernel/src/sync/spinlock.rs` & `interrupts/mod.rs` & `arch/aarch64/mod.rs`: Enforce `lock_irqsave()` for all locks touched from IRQ context (`GIC`, `SCHEDULER`).
   - `kernel/src/capability/table.rs:137, 154, 322`: Reject `gen == 0` handles instead of bypassing generation anti-ABA checks.
   - `kernel/src/mm/page_table.rs:904-915`: Mask upper kernel bits (`& 0x0000_0FFF_FFFF_FFFF`) in `tlbi vaae1is` helpers; fix `AddressSpace::unmap_user` (`address_space.rs:167-175`) so `unmap_page_4k_asid` + TLBI runs **before** freeing physical frames; add `impl Drop for AddressSpace`.
   - `kernel/src/loader/indbin.rs:81-101`: Replace unchecked `u64` `+` with `checked_add` and validate header checksums.
   - `kernel/src/panic.rs:253-289`: Call `ramoops::record_panic` inside `panic_exception` (hardware aborts currently vanish from `last_kmsg`).
   - `kernel/src/services/telephony.rs:288, 321`: Fix `telephony_validates_digits_and_tracks_call_lifecycle_when_ready` failure (`NoActiveCall` in `toggle_mute()` / `end_active_call()` immediately after `dial_call()` sets `CallPhase::Dialing`).

### 4. Dependencies & Acceptance Criteria
- **Dependencies:** Physical Moto G60 unit + USB-C cable (`fastboot boot` non-destructive path).
- **Testing Criteria:** Physical checklist passes on `ZD2225QGHM`; macOS host receives live boot/kmsg over USB CDC-ACM; `services_host_test` reaches `87/87` (`0` failures); new host tests verify `HeapAllocator` >16B alignment and `CapTable` rejecting `gen == 0`.
- **Definition of Completion:** Display/touch/brightness foundation physically accepted on silicon + live USB kernel console working + zero known Tier-1 memory/exception/cap-bypass bugs.

---

## Phase 1 (`P1`) — Real Microkernel Foundation: Memory Scale, Multi-Core SMP & Syscall/EL0 Integration on `hanoip`

### 1. Objective
Close the fundamental split between **QEMU IndK** (which runs scheduler + EL0 daemons) and **`hanoip` IndK** (which currently bypasses the entire OS runtime at `kernel/src/main.rs:215` into a single-core EL1 loop), and eliminate hard 256 MiB / 1 MiB / single-CPU ceilings.

### 2. Existing Implementation
- Dual-granule `16K`/`4K` MMU, basic `IndFs`/`Fsck`, `PageFrameAllocator` (`<= 1 GiB`), 5-queue `Scheduler`, `load_indbin`, and QEMU Stage 155 EL0 IPC harness (`runtime.rs`).

### 3. Missing Components & Critical Fixes
1. **Unify `hanoip` Kernel Entry (`kernel/src/main.rs:215`):** Refactor `hanoip` so `kernel_main_higher_half` initializes timer/GICv3/UFS/display, enters the real kernel scheduler & EL0 runtime, and runs UI/services cleanly rather than skipping `enter_runtime()`.
2. **Real Memory Architecture (`kernel/src/mm/`):**
   - Lift `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB` and `MAX_FRAMES = 65_536` (1 GiB) to manage all `6 GiB` LPDDR4X DTB banks (while honoring `/reserved-memory` `no-map` holes).
   - Lift `MAX_SLAB_FRAMES = 64` (1 MiB/bucket cap) and allow dynamic multi-frame `HeapAllocator` expansion instead of static 1 MiB arena.
   - Stop mapping kernel image + heap into user `TTBR0_EL1` (`address_space.rs:84-88`).
   - Route every `AddressSpace` through `ASID_ALLOCATOR` (fix `pid as u16` bypass and implement real epoch rollover bitmap clear + `tlbi vmalle1is`).
   - Wire `PRESSURE_MANAGER` / `OOM_KILLER` into `PageFrameAllocator` / `HeapAllocator` and add `mmap`/`munmap` syscalls.
   - Enable Kryo 470 Silver / A55 errata workarounds cleanly instead of forcing `false`.
3. **Real Multi-Core SMP (`kernel/src/smp/` & `arch/aarch64/`):**
   - Increase `MAX_CPUS = 8` (SM7150: 6x A55 + 2x A76) and store per-CPU state in `TPIDR_EL1` (eliminating `static mut KERNEL_SAVED_CONTEXT`).
   - Implement real `PSCI CPU_ON` secondary boot vector + per-core `TTBR1`/`VBAR_EL1`/GICv3 redistributor (`GICR_WAKER`) init.
   - Replace fake software array IPIs with hardware `ICC_SGI1R_EL1` SGIs for cross-core rescheduling and TLB shootdowns.
4. **Real Syscall, Task & Security Spine Enforcement (`kernel/src/syscall/`, `task/`, `ipc/`):**
   - Implement blocking `SYS_WAITPID`, `SYS_IPC_CALL`/`REPLY` (multi-waiter queues replacing 1-waiter `EBUSY`), kernel worker threads, and a true `wfi` idle task (fixing the self-kill `-11` when the last task blocks).
   - Enforce `POLICY_ENGINE` + `AUDIT_LOG` (with ring rotation instead of permanent halt at 128 entries) + `CapTable` cross-process CDT revocation on privileged syscalls.
   - Replace direct EL1 dereference of user pointers with safe `copy_from_user` / `copy_to_user` + `PAN` readiness.

### 4. Dependencies & Deliverables
- **Dependencies:** Phase 0 USB serial console & memory/exception fixes.
- **Deliverables:** Multi-core `hanoip` boot log showing 8 online Kryo cores, live EL0 task preemption + IPC benchmarks, dynamic user `mmap`, and full QEMU (`--smp 4`) + `hanoip` parity.
- **Testing Criteria:** Dual-granule QEMU (`verify_dual_granule_qemu.py`, `verify_persistent_qemu.py`) + 8-core `hanoip` SMP/IPI boot test + EL0 syscall/fault containment red-team tests.
- **Definition of Completion:** `hanoip` runs the microkernel scheduler, multi-core SMP, and EL0 processes natively; zero EL1 bare-metal monolith bypass.

---

## Phase 2 (`P1`) — Interrupt-Driven Storage/Buses, PMIC Closed Loop & Real OS Services

### 1. Objective
Convert polled/read-only hardware paths into **interrupt-driven, power-efficient kernel drivers**, enable persistent `hanoip` storage validation, and connect real `devmgr` / IPC device handouts.

### 2. Existing Implementation
- Polled UFS 2.1 (`SPI 265`), polled touch (`GPIO 9`), `sdhci_hanoip.rs` probe, `hanoip_pmic.rs` + `battery_hanoip.rs` + `alarm.rs` SPMI stubs/probes, `usb_dwc3.rs`, `geni_i2c.rs`, `geni_uart.rs`, `fs/persist.rs`.

### 3. Missing Components & Critical Fixes
1. **Interrupt-Driven Core Drivers:**
   - Wire `GICv3` SPI handlers for `UFS` (`SPI 265`), `USB DWC3` (`SPI 133`), `GENI` QUP engines, and Touch `GPIO 9` EXTI/edge IRQ — replacing tight `2 ms` SPI polling and busy-spin loops with true interrupt wake + `WFI` idle.
2. **Physical Silicon Validation of `PM6150` / `PM6150L` & `TSENS`:**
   - Verify `QG` fuel-gauge SoC, `ADC5 BAT_THERM`, `SMB5` USB charger state, `RTC @0x61` alarm read/write, and `TSENS` temps against Moto G60 hardware via USB CDC-ACM logs.
   - Connect `ThermalGovernorPolicy` to real `TSENS` thresholds + CPU OPP/clock/brightness throttling; implement `PM6150L` vibrator LDO timed pulse and notification LED control.
3. **Storage Completion (`UFS` + `IndFs` + `SDHCI2`):**
   - Benchmark & validate `IndFs` write/journal integrity on Moto G60 `indos_persist` across warm/cold reboots.
   - Implement full SD card CMD/ADMA2 transfer FSM in `sdhci_hanoip.rs` and expose read/write `BlockDevice` for removable microSD cards.
4. **Activate `driver_framework` & Single Kernel Service Boundary:**
   - Wire `IRQ_BROKER`, `DMA_BROKER`, and `DEVICE_MANAGER` (`driver_framework/`) into real MMIO/SMMU capabilities so EL0 drivers can safely access hardware without running in EL1.

### 4. Dependencies & Deliverables
- **Dependencies:** Phase 1 SMP, GICv3 SPI routing, IRQ-safe locking, working USB serial console.
- **Testing Criteria:** Sustained UFS `IndFs` soak on `ZD2225QGHM`; idle power / `WFI` duty-cycle measurement; microSD sector read/write verification; PMIC telemetry matching Android/kernel sysfs ground truth.
- **Definition of Completion:** Core buses (`UFS`, `SPMI`, `GENI`, `DWC3`) are IRQ-driven, power-managed, and verified on physical `hanoip` silicon.

---

## Phase 3 (`P2`) — UI Tree Consolidation (`kernel/src/ui` -> EL0 `uxd`) & Wireless / Modem / Network Stack

### 1. Objective
Eliminate the split between `kernel/src/ui/` and `userspace/ux/`, move UI rendering out of EL1 into EL0 (`uxd`), and bring up Qualcomm SoC PIL + GLINK/QRTR + real connectivity (`WCN3990` Wi-Fi, Bluetooth, TCP/IP, or Cellular Modem) on physical silicon.

### 2. Existing Implementation
- `kernel/src/ui/` (`59` files) rendered inside EL1; duplicated `userspace/ux/` (`38` files); unused `userspace/net` (`2,640` SLOC) and `userspace/store` (`594` SLOC).
- `qcom_ipc` (`SMEM`, `SMP2P`, `GLINK`, `QRTR`, `SERVREG`, `QMI`, `PAS PIL`), `wcn3990_wifi.rs`, `wcn3990_bt.rs`, `wifi_net.rs`, `hanoip_wireless/*` (unverified or failed on pre-fix Moto G60 photos).

### 3. Missing Components & Critical Fixes
1. **Unify UI Architecture & Sandbox Native Apps:**
   - Remove EL1 `kernel/src/ui/` dependency on raw kernel privileges by defining a clean compositor surface IPC protocol (`SYS_SHM_MAP` + input ring) so **only `uxd` renders in EL0** using one consolidated UI/UX library (`userspace/ux`).
   - Connect `userspace/store` / `pkgmgr` to real **EL0 `.indbin` process launching** (`SYS_SPAWN` gated by manifest + `ConsentBroker`), eliminating `StoreTab::AppRunner`'s static placeholder screen.
2. **Qualcomm SM7150 TZ PAS PIL & GLINK/QRTR Silicon Bring-Up:**
   - Capture live boot/IPC trace over USB CDC-ACM to resolve `WCN3990` (`W-IPC: GLINK OPEN / WAIT WLFW`) and `BT` (`BT-HW: S5 E:0`) failures on `ZD2225QGHM`.
   - Verify SMEM spinlock (`HANOIP_TCSR_MUTEX_BASE`), TZ PAS SMC authentication of `modem.mdt` / `wcn` / `adsp.mdt`, and real QRTR service announcements.
3. **Real Networking (`WCN3990` + `userspace/net`):**
   - Bridge `wcn3990_wifi.rs` CE0..4 RX/TX descriptors with `userspace/net` (`Ethernet -> IPv4 -> DHCP -> DNS -> UDP/TCP -> TLS`) as a real EL0 `netd` service.
   - Verify real WPA2-PSK association, DHCP lease, ICMP ping, and TLS handshake on Moto G60 hardware.
4. **Bluetooth & Cellular Modem Verification:**
   - Verify `WCN3990` SE3 UART EDL TLV/NVM upload and HCI inquiry/pairing; verify MPSS `QMI DMS/UIM/NAS/WMS/VOICE/LOC` live status against real SIM card & RF antenna.

### 4. Dependencies & Deliverables
- **Dependencies:** Phase 1 EL0 process/IPC runtime + Phase 2 UFS firmware partition reading & USB debug console.
- **Testing Criteria:** UI running in unprivileged EL0 `uxd` (`TTBR0` isolated); live Wi-Fi ping + DHCP on Moto G60; live BT scan + HCI ACL link; live SIM/NAS cellular registration.
- **Definition of Completion:** Zero UI logic inside EL1 kernel; real network & wireless connectivity working on Moto G60 silicon.

---

## Phase 4 (`P2`/`P3`) — GPU (`Adreno 618`), Audio (`ADSP`/`WCD937x`), Sensors (`SSC`) & Camera (`ICP`/`CSI`)

### 1. Objective
Upgrade IndOS from CPU software scanout and offline probes to true smartphone multimedia & sensor hardware capabilities.

### 2. Existing Implementation
- CPU software rasterizer (`1080x2460` -> ~107–139 ms reported pre-fix `UiRender`); `audio_hanoip.rs` (`R=0 W=0` SW ring + APR structs); `camera_hanoip.rs` (`TITAN_TOP_GDSC` + `CCI0` probe only, `sensor_streaming=false`); zero GPU/sensor drivers.

### 3. Missing Components
1. **GPU & Hardware Display Composition (`Adreno 618` + MDSS CTL/LM + SMMU):**
   - Implement ARM `SMMU-500` (`0x0504_0000`) page-table/stream driver for GFX3D/MDSS/CAM.
   - Boot `a615_zap` via TZ PAS + `a618_gmu.bin`, initialize `kgsl-3d0` (`0x0500_0000`) ringbuffer/drawqueues, and accelerate 2D rounded-glass/blur/alpha layers + hardware MDSS dual-pipe ping-pong page flipping with `TE`/VSync IRQs and live DFPS (`60/90/120 Hz`).
2. **Real Audio Pipeline (`ADSP` + `WCD937x` SoundWire + `AW882xx`):**
   - Authenticate/boot `adsp.mdt` via TZ PAS (`pas_id=1`), open GLINK `apr_audio_svc` channel, initialize `WCD937x` SoundWire codec and `AW882xx` speaker amplifier (`I2C0 0x34`), and stream real `48 kHz` PCM audio + microphone capture (`PhoneApp` voice calls + `MusicApp`).
3. **Physical Sensors (`ADSP/SSC SEE` or `I2C1`):**
   - Implement QMI SSC/SEE sensor client (`accelerometer`, `gyroscope`, `magnetometer`, `proximity`, `ambient light`) driving display auto-rotation, pocket/call proximity screen-off, and ALS adaptive brightness.
4. **Live Camera Pipeline (`CAMERA_ICP.elf` + `CSIPHY`/`VFE` + Sensors):**
   - Load `CAMERA_ICP.elf` via TZ PAS/a5 IPC, map SMMU camera buffers, bring up `CCI0`/`CCI1` sensor I2C register sequences, and stream YUV/RAW frames from rear/front sensors into the `CameraApp` viewfinder and QOI/JPEG encoder.

### 4. Dependencies & Deliverables
- **Dependencies:** Phase 1 memory/SMMU support + Phase 3 working TZ PAS PIL & GLINK/QRTR.
- **Definition of Completion:** `< 8.33 ms` GPU-composited `120 Hz` frames on Moto G60, audible speaker/headset playback & voice calls, live auto-brightness/rotation, and live camera preview.

---

## Phase 5 (`P3`) — Genuine AIS Layer, Security Hardening & Performance Benchmarking

### 1. Objective
Replace the placeholder `aisd` `spin_loop()` and string-matching `CompanionState` with a real capability-governed on-device intelligence runtime, and institute automated silicon latency & energy benchmarks.

### 2. Existing Implementation
- `ConsentBroker` + `PolicyEngine` + `AuditLog` + kill switch (`ui_bridge.rs`), `userspace/ais` (`i8` blocked dot product + schema tests, unwired `main.rs`), `CompanionState` substring classifier (`local_model_loaded = false`).

### 3. Missing Components & Deliverables
1. **Real AIS Runtime (`aisd.indbin`):**
   - Wire `aisd` over `el0_abi` + `SYS_IPC_*` + `SYS_SHM_MAP` with strict `ConsentBroker` & `PolicyEngine` mediation.
   - Implement model format loader (`userspace/ais/src/loader.rs`), NEON + Hexagon `CDSP` FastRPC/NPU execution backend (`QNN`/Hexagon quantized ops), tokenizer, and local memory quota isolation (`< 64 MiB` / model tiering).
   - Connect `Companion` and OS intent bar (`userspace/ux` `proactive_ui` / `intent_ui`) via IPC to `aisd` returning typed `UiAction` proposals requiring explicit `ConsentBroker` confirmation before privilege elevation.
2. **Continuous Performance & Power Harness:**
   - Automated `hanoip` USB telemetry benchmarks: cold boot to first interactive frame, touch-to-photon latency (`<= 16 ms` @ 120 Hz), p99 frame time (`<= 8.33 ms`), process spawn/IPC roundtrip (`<= 5 us`), UFS sequential/random IOPS, and `PSCI` idle residency.

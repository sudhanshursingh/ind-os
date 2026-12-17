# IND OS — Comprehensive Foundation Audit Report

- **Audit Date:** `2026-12-08` *(M0..M9 Recovery Progress Note updated `2026-12-16`: Following the M8 physical acceptance FAILURE [display worked, touchscreen unresponsive on `ZD2225QGHM`], **M9 Physical Hardware Stabilisation & Touchscreen Recovery** [`geni_spi.rs`, `ilitek_tddi.rs`, `hanoip_display.rs`, `hanoip_display/{event_loop,snapshot}.rs`, `userspace/runtime.rs`, `ramoops.rs`, `ui/shell/{types,input,render_system,render_diagnostics}.rs`, `tools/m8_touch_host_test.rs`] is implemented and verified across Host [`m8_touch_host_test` `76/76`], `ci/verify_persistent_qemu.py` [`10/10`], and 5 QEMU `virt` configs [`exit=0`]; candidate `target/indos-hanoip-boot.img` [`3,510,272` B, SHA-256 `25fff60137e4c215407008019a76589089f18f6baf27e888bb1baccab2b114d4`] booted via `fastboot -s ZD2225QGHM boot` `OKAY [10.234s]`, while physical touchscreen interaction on `ZD2225QGHM` awaits user confirmation. See [IND_OS_M9_IMPLEMENTATION.md](file:///Users/dhan/IndOS/IND_OS_M9_IMPLEMENTATION.md) and [IND_OS_M9_ACCEPTANCE_RESULTS.md](file:///Users/dhan/IndOS/IND_OS_M9_ACCEPTANCE_RESULTS.md))*
- **Target Hardware:** Motorola Moto G60 4G (`hanoip`, SKU `XT2135-2`, Qualcomm SM7150 / Snapdragon 732G, unit `ZD2225QGHM`) & QEMU `virt` ARM64
- **Repository Baseline:** Commit `81d3e05` (`main`) + active uncommitted working tree (zero source edits performed during this audit)
- **Companion Deliverables:**
  - [IND_OS_DEVELOPMENT_ROADMAP.md](file:///Users/dhan/IndOS/IND_OS_DEVELOPMENT_ROADMAP.md)
  - [IND_OS_HARDWARE_MATRIX.md](file:///Users/dhan/IndOS/IND_OS_HARDWARE_MATRIX.md)

---

## 1. Executive Summary

IND OS is **not currently a running multi-process smartphone operating system on real hardware**. Rather, the repository contains two disconnected personalities:

1. **On QEMU `virt` ARM64 (`--target aarch64-unknown-none`, default platform):** `IndK` executes dual-granule MMU boot (`16 KiB` kernel `TTBR1_EL1` + `4 KiB` user `TTBR0_EL1`), `~160` self-verification stages (`kernel/src/verification.rs`), a 5-priority cooperative/preemptive scheduler, 16-syscall EL0 dispatch, and short-lived EL0 self-test daemons (`initd`, `devmgr`, `logd`, `uxd`, `testsuite`).
2. **On Moto G60 (`hanoip`, `--features hanoip_hw`):** In [`kernel/src/main.rs:161-216`](file:///Users/dhan/IndOS/kernel/src/main.rs#L161-L216), the kernel initializes Core 0 MMU, GICv3 `PPI=18` timer, APCS watchdog, and `ramoops`, and then **immediately enters [`run_interactive_display_loop()`](file:///Users/dhan/IndOS/kernel/src/main.rs#L215) (`-> !`)**, completely bypassing `verification::run_verification_stages`, `enter_runtime()`, the scheduler, EL0 processes, capability isolation, and userspace daemons. Moto G60 boots a **single-core bare-metal EL1 display monolith** rendering `kernel/src/ui/` on CPU over bootloader `simplefb` while polling SPI touch and hardware registers directly.

Code-level inspection and host test runs show strong engineering discipline in isolated foundational pockets (dual-granule ARM64 page-table setup, DTB `/reserved-memory` carving, scoped UFS 2.1 GPT allowlisting, cryptographic SHA-256 audit log & `ConsentBroker` logic, `ILI7807S` SPI touch bring-up, zero-heap `#![forbid(unsafe_code)]` UI primitives), alongside **severe foundational deficits**: fake software-only SMP (`MAX_CPUS=4`, zero PSCI `CPU_ON`, zero hardware IPIs), `256 MiB` RAM window / `1 MiB` heap / `1 MiB` slab-bucket caps, heap alignment and `AddressSpace` use-before-unmap bugs, `CapTable` generation-0 bypass, completely missing GPU (`Adreno 618`), NPU, physical sensors (IMU/ALS/prox), real speaker audio DMA, and live camera streaming, duplicated UI stacks (`kernel/src/ui/` vs `userspace/ux/`), and unstarted `userspace/{ais,net,store,shell,edit}` binaries whose `_start()` functions loop infinitely doing nothing.

| Separate Aggregate Metric (Weighted Component Basis) | Score | Summary Explanation |
| :--- | :---: | :--- |
| **A. Implementation Completion** | **31.1%** | Core Core-0 boot/MMU, CPU display/touch, UFS/IndFS, & protocol codecs exist (`14.0 / 45` reqs); SMP, GPU, Audio DMA, Camera CSI, Sensors, AIS, & real EL0 OS runtime are absent/stubbed. |
| **B. Functional Verification (Observed Host / Docs)** | **26.7%** | Host tests pass (`155/155` UI, `153/153` userspace lib, `61/61` security spine, `67/67` bench, `5/5` display HAL — `12.0 / 45` reqs), **but `86/87` `services_host_test` FAILED (`telephony.rs:347`)** and **QEMU live execution was unavailable (`qemu-system-aarch64` missing)**. |
| **C. Hardware Integration (`hanoip` Silicon)** | **16.7%** | Core 0 MMU, GICv3 Timer/WDT, `ILI7807S` Touch + `K58` (`29e34ad`), & Slot-A scoped UFS (`c98fa6d`) verified (`7.5 / 45` reqs); Dec-8 Display/CABC, PMIC, USB, I2C, Wi-Fi, BT, Modem, Audio, Camera, GPU, & Sensors are **unverified, stalled, or absent**. |
| **D. Production Readiness** | **4.4%** | Single-core busy-polling, EL1-monolith UI, CPU-only rendering, missing power states (`PSCI`), missing GPU/audio/sensors/network stack, and untested allocator/exception bugs preclude mobile deployment (`2.0 / 45` reqs). |

---

## 2. Repository Architecture Overview

Directory & source inventory measured across non-target source trees (`indos-recovery/`, `target*/`, and `stock_dump/` excluded):

| Tree | Files (`.rs/.s/.S/.py/.ld`) | Lines (SLOC + Comments) | Actual Role Observed in Build/Execution |
| :--- | :---: | :---: | :--- |
| [`kernel/src/`](file:///Users/dhan/IndOS/kernel/src/main.rs) | 236 | 154,026 | Microkernel core, MMU, GIC, UFS/SPMI/IPC/HAL drivers, in-kernel services (`12` files), and **entire `hanoip` UI shell & 16+ apps (`59` files in `kernel/src/ui/`)**. |
| [`userspace/`](file:///Users/dhan/IndOS/Cargo.toml) | 134 | 25,529 | 11 Cargo crates. Only 4 (`init`, `devmgr`, `logd`, `ux`) + asm `testsuite` package into `.indbin` (QEMU-only); `ais`, `net`, `store`, `shell`, `edit` are disconnected library/host-test crates with `spin_loop()` stubs. |
| [`tools/`](file:///Users/dhan/IndOS/tools/package_boot_image.py) | 14 | 14,167 | Android v2/v3 boot image packager, `hanoip_assets/hanoip.dtb`, host test harnesses (`emulator_ui_test.rs`, `services_host_test.rs`, `security_spine_ui_test.rs`), `flash_moto_g60.sh`, `run_qemu.sh`. |
| [`ci/`](file:///Users/dhan/IndOS/ci/check_perf_budget.py) | 23 | 4,392 | Static budget scanners (`unsafe`, zero-heap compositor, zero ambient authority), `verify_dual_granule.py`, golden QEMU log scripts. |
| **Total Codebase** | **407** | **198,114** | Zero external Cargo crates in `kernel` (`#0` dependencies in `kernel/Cargo.toml`). |

### Critical Architectural Schisms Observed
1. **QEMU vs `hanoip` Runtime Divergence:** [`tools/build_el0_userspace.py`](file:///Users/dhan/IndOS/tools/build_el0_userspace.py) and `userspace::launch_autonomous_runtime()` exist strictly for QEMU stages (`main.rs:219, 241`). Moto G60 (`hanoip`) neither packs `el0-userspace` in `Makefile:24-31` nor enters `launch_autonomous_runtime()`.
2. **Duplicated UI Subsystems (`~35,000+` lines duplicated):** [`kernel/src/ui/`](file:///Users/dhan/IndOS/kernel/src/ui/shell.rs) implements the entire active `hanoip` UI directly in EL1, while [`userspace/ux/src/`](file:///Users/dhan/IndOS/userspace/ux/src/main.rs) (`38` files, `15,090` SLOC, `132` host tests) maintains an almost parallel set of UI modules (`phone_*`, `messages_*`, `lock_screen`, `quick_settings`, `recents`, `notification_center`, `compositor`) whose `main.rs` (`uxd.indbin`) only executes an IPC handshake smoke test on QEMU.
3. **Host-Only Userspace Crates:** `userspace/ais` (`2,510` SLOC), `userspace/net` (`2,640` SLOC), `userspace/store` (`594` SLOC), `userspace/shell` (`407` SLOC), and `userspace/edit` (`312` SLOC) make **zero `el0_abi` syscalls** and end `_start()` in `loop { core::hint::spin_loop(); }`.

---

## 3. Layer-Wise Development & Functional Verification Breakdown

Metrics **A** (Implementation Completion) and **B** (Functional Verification) are scored from explicit requirement checklists in Section 4 below, using the six required maturity categories.

| Architectural Layer | Category | A. Impl % | B. Verif % | Quality & Integration Readiness | Key Dependencies & Evidence |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **1. Boot, CPU & Low-Level Arch** | Partially implemented | **45.0%** | **30.0%** | Core 0 EL2->EL1, dual-granule setup, early WDT disarm solid; zero SMP, `exceptions.s` reg clobber bug, single-core busy wait. | `boot.s`, `exceptions.s`, `cpu.rs`, `smp/{core,ipi}.rs` |
| **2. Memory Management (MMU & Allocators)** | Partially implemented | **45.8%** | **33.3%** | Dual `16K`/`4K` TTBR & DTB `no-map` carving strong; 256 MiB DRAM cap, 1 MiB heap ignoring align, ASID bypass, `Drop`/`tlbi` bugs. | `mm/{frame,heap,slab,page_table,address_space,asid,dtb}.rs` |
| **3. Scheduler, Syscalls & IPC** | Partially implemented | **35.7%** | **14.3%** *(QEMU unrun here)* | Clean `user_trap.s` EL0/SVC path on QEMU; **0% reachable on `hanoip`**, IRQ lock deadlock hazard, 1-waiter IPC, blocking kill bug. | `main.rs:215`, `task/*`, `syscall/mod.rs`, `ipc/*` |
| **4. Security Spine (`Cap`/`Policy`/`Audit`/`Consent`)** | Partially implemented | **50.0%** | **50.0%** | Strong SHA-256 audit chain + `ConsentBroker` wired to UI toggles (`ui_bridge.rs`); `gen=0` cap bypass; Policy/Audit not checked in syscalls. | `capability/table.rs`, `policy/`, `audit/`, `consent/`, `sec_test 61/61` |
| **5. Storage & Persistence (`UFS` + `IndFs`)** | **Implemented (`M7` Complete; Slot A physical RW verified)** | **90.0%** | **85.0%** | M7 adds JEDEC `Device`/`Geometry`/`Unit`/`Health` + `RC16` + 128B sense, chunked multi-block DMA, `UFS_TM_ABORT_TASK`, SM7150 clock/hibernate recovery, `LUN 0..7` GPT array CRC32 + overlap validation, `65_536`-block (`256 MiB`) `IndFs`, `Fsck` replay, `SYS_FS_OPEN..SYS_FS_SYNC` (`#28..#37`), root-cause screenshot classification, `138/138` M7 host tests, `16 MiB` VirtIO-BLK reboot, and QEMU `Stage 167`; physical `128 GB` Diagnostics readback & `SPI 265`/`SDHCI2` IRQ/block RW remain pending. | `ufs_hanoip.rs`, `ufshci.rs`, `fs/{block,indfs,fsck,persist}.rs`, `services/screenshot.rs`, `sdhci_hanoip.rs` |
| **6. Hardware Drivers (`hanoip` Peripherals)** | Skeleton / Partially implemented | **20.8%** | **6.3%** | `ILI7807S` Touch + `K58` + Timer/WDT + UFS verified; Display/CABC, PMIC, USB, I2C, Wi-Fi, BT unverified; GPU/NPU/Sensors/Audio DMA/Camera CSI absent. | See Section 6 & [`IND_OS_HARDWARE_MATRIX.md`](file:///Users/dhan/IndOS/IND_OS_HARDWARE_MATRIX.md) |
| **7. Display Pipeline & Compositor** | Partially implemented | **37.5%** | **31.3%** | Zero-heap/unsafe CPU `PixelSurface`, shadow FB, dirty rects, Stride/CABC/Tear fixes pass `155/155` host UI tests; **0% GPU**, no double-buffering/VSync IRQ. | `painter.rs`, `boot_splash.rs`, `display_panel.rs`, `surfaces.rs`, `shell.rs` |
| **8. Core OS Services (`kernel/src/services` + `userspace/`)** | Partially implemented | **25.0%** | **18.8%** | Services enforce fail-closed offline honesty & CRC persistence; **telephony test FAILS (`telephony.rs:347`)**, audio has 0 HW output, EL0 daemons QEMU-test-only. | `services/*.rs`, `services_host_test 86/87 (1 FAIL)`, `userspace/*` |
| **9. AIS Layer (`ais` + `companion`)** | Skeleton implementation | **12.5%** | **12.5%** | Kill switch & `ConsentBroker` scoping exist; `aisd` `_start()` is empty `spin_loop()`, `CompanionState` is `str::contains`, zero NPU/LLM/IPC. | `userspace/ais/src/main.rs`, `ui/companion.rs`, `ais 4/4` |
| **10. Native Applications (`kernel/src/ui/`)** | Partially implemented (Frontends) | **25.0%** | **30.0%** | Visually polished interactive state machines; offline tools (`Calc`, `Notes`, `Clock`, `Calendar`, `Contacts`) work, hardware apps (`Camera`, `StoreRunner`, `Music`, `Phone`, `Companion`) are mocks/disconnected. | `shell/actions_*.rs`, `loop_actions.rs`, `emulator_ui_test 155/155` |
| **11. Testing, CI & Debug Tooling** | Partially implemented | **50.0%** | **50.0%** | Rich static gates & host suites (`155` UI, `153` workspace lib, `61` sec, `67` bench); zero HW UART, USB CDC-ACM unverified, QEMU absent in host PATH. | `ci/*.py`, `tools/*.rs`, `tools/flash_moto_g60.sh` |

---

## 4. Quantitative Weighted Methodology (Separate A / B / C / D Scores)

Each requirement is scored `1.0` (complete/verified), `0.5` (partial/host-only/probe-only), or `0.0` (absent/broken/failing). **No single blended number is used.**

<details>
<summary>Complete Component Requirement Scoring Matrix (62 Weighted Requirements across 4 Independent Metrics)</summary>

| Layer | Requirement Checked | A. Impl | B. Verif | C. HW Int | D. Prod | Basis / Observed Evidence |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- |
| **Kernel Arch** | Core 0 EL2->EL1 & higher-half boot (`boot.s`, `main.rs`) | 1.0 | 1.0 | 1.0 | 0.5 | Verified in `SP-70B..73` + clean `hanoip` build; Core 0 only. |
| **Kernel Arch** | Exception vectors & register capture (`exceptions.s`) | 0.5 | 0.5 | 0.5 | 0.0 | Works for IRQ/SVC; `common_exception_entry` clobbers `x0`/`x1` (`23, 145`). |
| **Kernel Arch** | GICv3 NS Grp1 + Timer `PPI=18` (`gicv3.rs`) | 1.0 | 1.0 | 1.0 | 0.5 | Verified `SP-71CD`; SPI table unused by drivers. |
| **Kernel Arch** | Multi-core SMP (`PSCI CPU_ON`) + Hardware SGI/IPI (`smp/`) | 0.0 | 0.0 | 0.0 | 0.0 | Software-only mock (`MAX_CPUS=4`, simulated handshake, no `ICC_SGI1R_EL1`). |
| **Kernel Arch** | Idle power states (`PSCI CPU_SUSPEND` / `WFI` duty cycle) | 0.0 | 0.0 | 0.0 | 0.0 | `hanoip` busy-spins in `event_loop.rs`; no DVFS/idle. |
| **Memory** | Dual-granule `16K` `TTBR1` / `4K` `TTBR0` MMU (`page_table.rs`) | 1.0 | 1.0 | 1.0 | 0.5 | Verified `mmudiag`; `tlbi vaae1is` unmasked `0xFFFF_` bug (`904-915`). |
| **Memory** | Full 6 GiB DRAM & DTB `no-map` carving (`dtb.rs`, `layout.rs`) | 0.5 | 0.5 | 0.5 | 0.0 | `no-map` holes honored (`dtb 23/23`); hard-capped at `256 MiB` (`1 GiB` bitmap). |
| **Memory** | Kernel Heap & Slab allocators (`heap.rs`, `slab.rs`) | 0.5 | 0.5 | 0.5 | 0.0 | `_align` ignored (`80`); 1 MiB non-growable heap; `MAX_SLAB_FRAMES=64` (1 MiB). |
| **Memory** | User `AddressSpace` lifecycle & isolation (`address_space.rs`) | 0.5 | 0.0 | 0.0 | 0.0 | No `Drop`, frees phys before TLBI (`167-175`), kernel image mapped in `TTBR0`. |
| **Memory** | ASID management & dynamic `mmap` / CoW / OOM | 0.0 | 0.0 | 0.0 | 0.0 | `pid as u16` bypasses `ASID_ALLOCATOR`; rollover broken; `OOM_KILLER` dead. |
| **Memory** | IOMMU / SMMU-500 translation for DMA/GPU/Cam | 0.0 | 0.0 | 0.0 | 0.0 | Absent across `kernel/src/mm/` and `drivers/`. |
| **Sched/IPC** | Preemptive 5-prio scheduler + EL0 `user_trap.s` | 0.5 | 0.0 | 0.0 | 0.0 | QEMU-tested historically (`qemu` missing here); **bypassed on `hanoip` (`main.rs:215`)**. |
| **Sched/IPC** | IRQ-safe kernel locking (`Spinlock` + `SCHEDULER`/`GIC`) | 0.5 | 0.0 | 0.0 | 0.0 | `Spinlock::lock()` omits `DAIF.I` masking -> IRQ self-deadlock risk. |
| **Sched/IPC** | Complete Syscall ABI (`IPC_CALL`, `WAITPID`, `SPAWN`, `MMAP`) | 0.5 | 0.0 | 0.0 | 0.0 | `IPC_CALL`=no-op, `SPAWN`=`EPERM`, `WAITPID`=non-blocking, last-block self-kills `-11`. |
| **Sched/IPC** | `INDBIN` ELF/binary loader (`loader/indbin.rs`) | 0.5 | 0.5 | 0.0 | 0.0 | Parses `INDB` on QEMU; unchecked `u64` overflow + ignored checksum (`81-101`). |
| **Sched/IPC** | Multi-waiter IPC endpoints, Notifications & kernel threads | 0.5 | 0.5 | 0.0 | 0.0 | 1-waiter `EBUSY`; `NotificationRegistry` test-only; zero kthreads; `hanoip` unused. |
| **Sched/IPC** | User/Kernel safe pointer copies (`PAN`-safe `copy_*_user`) | 0.0 | 0.0 | 0.0 | 0.0 | `syscall/mod.rs` dereferences user VAs directly after lookup. |
| **Security** | Capability table attenuation & CDT revocation | 0.5 | 0.5 | 0.0 | 0.0 | `gen=0` handle bypasses anti-ABA (`table.rs:137`); no cross-process revocation. |
| **Security** | Policy Engine + SHA-256 AuditLog + `ConsentBroker` | 1.0 | 1.0 | 0.5 | 0.5 | Wired to UI via `ui_bridge.rs` (`61/61` sec tests); `MAX_AUDIT_ENTRIES=128` fills permanently. |
| **Security** | Security Spine enforced on EL0 Syscalls & IPC | 0.0 | 0.0 | 0.0 | 0.0 | `POLICY_ENGINE`/`AUDIT_LOG`/`CONSENT_BROKER` zero-referenced in `syscall/` & `ipc/`. |
| **Security** | `ramoops` crash persistence (`ramoops.rs`, `panic.rs`) | 0.5 | 0.5 | 0.5 | 0.0 | Rust `panic` persists (`0x9c00_0000+`); HW `panic_exception` omits `record_panic` (`253`). |
| **Storage** | UFS 2.1 driver + scoped GPT allowlist (`ufs_hanoip.rs`) | 1.0 | 1.0 | 1.0 | 0.5 | Slot A closed (`c98fa6d`); polled (`SPI 265` IRQ unused), ICE crypto unused. |
| **Storage** | `IndFs` WAL + `Fsck` + UI persistence (`persist.rs`) | 1.0 | 1.0 | 0.5 | 0.5 | Wired to `UFS_HANOIP_PERSIST_DEVICE`; silicon `IndFs` UI soak pending (`Dec 5-8`). |
| **Storage** | `SDHCI2` microSD R/W + RO `ext4_ro`/`vfat_ro` (`sdhci_hanoip.rs`) | 0.5 | 0.5 | 0.0 | 0.0 | `ext4_ro`/`vfat_ro` FW reads exist; `sdhci_hanoip` is probe-only (0 block I/O). |
| **Display/Touch** | Native `1080x2460` scanout & stride (`display_panel.rs`, `painter.rs`) | 1.0 | 0.5 | 0.5 | 0.5 | Fixed Dec 8 (`5/5` panel, `155/155` UI); **Dec 8 build UNVERIFIED on `ZD2225QGHM`**. |
| **Display/Touch** | Double/Triple HW buffering, MDSS CTL flip & VSync IRQ | 0.0 | 0.0 | 0.0 | 0.0 | Single `simplefb` memcpy with VBlank line polling; DFPS HW switch disabled. |
| **Display/Touch** | Backlight `PM6150L WLED` & `ILI7807S` CABC disable | 0.5 | 0.5 | 0.0 | 0.0 | Retry logic fixed Dec 8 (`<=8` HS/LP); **~2s dimming fix UNVERIFIED on silicon**. |
| **Display/Touch** | Touchscreen `ILI7807S` SE6 SPI (`29e34ad` + `0..2459`) | 0.5 | 0.5 | 0.5 | 0.5 | `29e34ad` verified; polled (`2ms` backoff, no GPIO IRQ); single-touch only in UI. |
| **GPU / Media** | `Adreno 618` KGSL / GMU 2D/3D hardware acceleration | 0.0 | 0.0 | 0.0 | 0.0 | 100% CPU software rendering (`0` KGSL/SMMU drivers). |
| **GPU / Media** | Audio (`ADSP` TZ PIL + GLINK APR + `WCD937x` + `AW882xx`) | 0.5 | 0.5 | 0.0 | 0.0 | SW PCM mixer & APR structs (`audio_hanoip.rs` `R=0 W=0`); 0 HW audio output. |
| **GPU / Media** | Camera (`CAMERA_ICP.elf` + CSI + Rear/Front sensors) | 0.0 | 0.0 | 0.0 | 0.0 | Clocks/`CCI0` probe only; `sensor_streaming=false` hardcoded (`camera_hanoip.rs`). |
| **Sensors** | Physical Sensors (Accel, Gyro, Mag, Prox, ALS, CapSense, FP) | 0.0 | 0.0 | 0.0 | 0.0 | `TSENS`/`VBAT`/I2C1 scan only; 0 IMU/Prox/ALS/Fingerprint drivers. |
| **Power / Buses** | `PM6150`/`PM6150L` SPMI (`QG`, `ADC5`, `SMB5`, `RTC`, `Vib`) | 0.5 | 0.5 | 0.0 | 0.0 | SPMI reads + VADC/RTC writes coded; post-`688a114` telemetry **UNVERIFIED on silicon**. |
| **Power / Buses** | `USB DWC3` CDC-ACM (`usb_dwc3.rs`), `GENI I2C/UART`, `TSENS` gov | 0.5 | 0.5 | 0.0 | 0.0 | Polled gadget/buses implemented; **UNVERIFIED on macOS/silicon**; thermal loop open. |
| **Connectivity** | Qualcomm `qcom_ipc` (`SMEM`, `SMP2P`, `GLINK`, `QRTR`, `PAS PIL`) | 0.5 | 0.5 | 0.0 | 0.0 | Codecs/tests pass (`21/21`); **stalled on hardware (`W-IPC: GLINK OPEN / WAIT WLFW`)**. |
| **Connectivity** | Wi-Fi (`WCN3990` SNOC/CE/WLFW) + `userspace/net` TCP/IP | 0.5 | 0.5 | 0.0 | 0.0 | Coordinator implemented; `userspace/net` disconnected (`spin_loop()`); **0 HW Wi-Fi**. |
| **Connectivity** | Bluetooth (`WCN3990` SE3 HSUART + H4/IBS) | 0.5 | 0.5 | 0.0 | 0.0 | `wcn3990_bt` codecs implemented (`R=0 W=0`); **pre-fix failed (`BT-HW: S5 E:0`)**. |
| **Connectivity** | Cellular Modem (MPSS QMI Voice/NAS/WMS/LOC) + GNSS | 0.0 | 0.0 | 0.0 | 0.0 | Unverified PIL; **`services::telephony` test FAILS (`telephony.rs:347`)**; 0 live RF/GPS. |
| **OS Services** | In-kernel services (`alarm`, `battery`, `camera`, `music`, `pkgmgr`, `screenshot`, `net`, `telephony`) | 0.5 | 0.5 | 0.0 | 0.0 | `86/87` `services_host_test` (1 FAIL); `pkgmgr` installs fake metadata blobs, not `.indbin`. |
| **OS Services** | Isolated EL0 Userspace Services (`initd`, `devmgr`, `logd`, `netd`, `stored`, `uxd`) | 0.0 | 0.0 | 0.0 | 0.0 | `initd/devmgr/logd/uxd` run test phases on QEMU only; **0% active on `hanoip`**. |
| **AIS Layer** | Real `aisd` daemon + EL0 IPC + Consent-gated execution | 0.0 | 0.0 | 0.0 | 0.0 | `aisd` `_start()` is empty `spin_loop()`; zero `el0_abi` syscalls (`userspace/ais/src/main.rs`). |
| **AIS Layer** | On-device inference / Hexagon NPU / `Companion` intelligence | 0.5 | 0.5 | 0.0 | 0.0 | `arm64_runtime.rs` has `i8` dot product (`4/4` tests); UI `Companion` is `str::contains` + histogram. |
| **UI & Apps** | Core Compositor, Motion, Fonts, & 16 UI Shell Screens (`kernel/src/ui/`) | 0.5 | 1.0 | 0.5 | 0.5 | Zero-heap/unsafe (`155/155` pass); **runs inside EL1** & duplicated in `userspace/ux`. |
| **UI & Apps** | Native Apps connected to real OS/HW backends | 0.5 | 0.5 | 0.0 | 0.0 | Local CRUD/calc/notes persist via `IndFs`; Camera/Phone/Music/StoreRunner/Companion are mocks or blocked on missing HW. |
| **Tooling/CI** | Cross-builds, packaging, CI gates, host test harnesses | 1.0 | 0.5 | 0.5 | 0.5 | `make check`, `make perf-check`, `make kernel-hanoip` clean; `qemu-system-aarch64` missing here; no live HW UART. |
| **Totals (`45` Reqs)** | **Sum / 45.0** | **14.0 / 45 = 31.1%** | **12.0 / 45 = 26.7%** | **7.5 / 45 = 16.7%** | **2.0 / 45 = 4.4%** | Weighted component totals across all 45 requirements (`1.0` complete/verified, `0.5` partial/host-only, `0.0` missing/unverified). |

</details>

---

## 5. Kernel Foundation Assessment

Inspected directly across `kernel/src/{main.rs, verification.rs, panic.rs, formal_models.rs}`, `arch/aarch64/*`, `mm/*`, `sync/*`, `interrupts/*`, `task/*`, `ipc/*`, `syscall/*`, `loader/*`, `smp/*`, `capability/*`, `policy/*`, `audit/*`, `consent/*`, `driver_framework/*`, and `userspace/runtime.rs`.

### Verified Strengths
- **Clean EL2-to-EL1 & Higher-Half Bootstrap ([`boot.s:47-152`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s#L47-L152), [`main.rs:81-148`](file:///Users/dhan/IndOS/kernel/src/main.rs#L81-L148)):** Properly drops to `EL1h`, enables FP/SIMD and `CNTKCTL_EL1`, parses DTB with bounds checks ([`dtb.rs:1113-1330`](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs#L1113-L1330)), maps dual-granule `16 KiB` `TTBR1_EL1` / `4 KiB` `TTBR0_EL1` tables honoring SM7150 `/reserved-memory` `no-map` holes, and transitions SP/VBAR/Heap to `0xFFFF_8000_0000_0000`.
- **Empirical GICv3 NS Group 1 + `PPI=18` Timer ([`gicv3.rs:1179-1252`](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs#L1179-L1252)):** Probes redistributor strides without overwriting bootloader Group 0 secure configuration and verifies live 100 Hz timer interrupts on Moto G60 Core 0.
- **Cryptographic Audit & Consent (`SP-20/21`):** SHA-256 hash-chained `AuditLog`, default-deny `PolicyEngine`, and monotonic-clock `ConsentBroker` pass 61 security-spine host checks.

### Critical Foundational Defects & Gaps Found in Code
1. **`hanoip` Never Runs the OS Runtime ([`kernel/src/main.rs:215`](file:///Users/dhan/IndOS/kernel/src/main.rs#L215)):** Moto G60 diverges permanently into `hanoip_display::run_interactive_display_loop()` inside `kernel_main_higher_half()`. The scheduler, context switcher, EL0 processes, `handle_syscall`, `driver_framework`, and `AddressSpace` isolation are **dead on physical phone hardware**.
2. **SMP & IPIs Are Pure Software Simulations ([`smp/core.rs:72-91`](file:///Users/dhan/IndOS/kernel/src/smp/core.rs#L72-L91), [`smp/ipi.rs:45-95`](file:///Users/dhan/IndOS/kernel/src/smp/ipi.rs#L45-L95)):** `MAX_CPUS=4`, zero `MPIDR_EL1` multi-core entry in `boot.s`, zero `PSCI CPU_ON` SMCs, and zero `ICC_SGI1R_EL1` SGI writes. 7 of 8 SM7150 Kryo 470 cores remain offline permanently.
3. **Heap Alignment Ignored & 1 MiB Non-Growable Arena ([`kernel/src/mm/heap.rs:79-82`](file:///Users/dhan/IndOS/kernel/src/mm/heap.rs#L79-L82)):** `let _align = layout.align().max(16);` is computed and discarded—allocations requiring `> 16 B` alignment receive unaligned pointers. Arena is fixed at `1 MiB` (`DEFAULT_HEAP_SIZE`) and `OOM_KILLER`/`PRESSURE_MANAGER` (`mm/mod.rs:114-115`) are test-only dead code.
4. **Memory Ceiling & Slab Exhaustion ([`mm/layout.rs:39`](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs#L39), `mm/slab.rs:11-15`):** `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB` leaves >5.75 GiB of LPDDR4X unused; `MAX_SLAB_FRAMES = 64` caps 4 KiB page-table/user allocations at **256 pages (`1 MiB`) total**.
5. **`AddressSpace` Lifecycle, TLB & ASID Bugs (`mm/address_space.rs`, `mm/page_table.rs`, `mm/asid.rs`):**
   - No `impl Drop for AddressSpace`; freeing frames before `unmap_page_4k_asid` + TLBI (`address_space.rs:167-175`);
   - `tlbi vaae1is` omits `0x0000_0FFF_FFFF_FFFF` masking (`page_table.rs:904-915`);
   - Every user `TTBR0_EL1` maps kernel text + heap (`address_space.rs:84-88`);
   - `spawn_process_configured` (`task/manager.rs:209`) passes `pid as u16` instead of calling `ASID_ALLOCATOR.alloc_asid()`, and `trigger_rollover()` never frees bitmap slots;
   - `handle_cow_fault_4k` (`page_table.rs:1431-1458`) breaks BBM/refcounting and is unreachable (`lower_el_sync` kills non-SVC faults with `-11`).
6. **Exception Register Clobber & IRQ Self-Deadlock ([`arch/aarch64/exceptions.s:23-25, 145`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s#L23-L25), `sync/spinlock.rs:27-71`):**
   - Vectors overwrite `x0` with `exception_id` and `x1` with `elr_el1` before pushing original registers;
   - `Spinlock::lock()` does not mask `DAIF.I`, yet `interrupts/mod.rs:176-198` (`GIC.lock()`) and `arch/aarch64/mod.rs:105` (`SCHEDULER.lock()`) lock inside IRQ context.
7. **Capability `gen=0` Bypass & Unconnected Policy/Syscall Enforcement ([`capability/table.rs:137`](file:///Users/dhan/IndOS/kernel/src/capability/table.rs#L137), `syscall/mod.rs`):**
   - `if gen != 0 && self.generations[idx] != gen` lets raw slot handles (`gen = 0`) bypass generation checks;
   - `POLICY_ENGINE`, `AUDIT_LOG`, `CONSENT_BROKER`, and `OBJECT_TABLE` are **never consulted inside `syscall/mod.rs` or `ipc/`**; cross-process IPC capabilities are never revoked on parent revocation.
   - Last ready task blocking on `SYS_IPC_SEND`/`RECV` triggers `terminate_current_process(-11)` (`syscall/mod.rs:479-484`); `SYS_IPC_CALL` is a stub returning `0`; `SYS_SPAWN` returns `EPERM`; `loader/indbin.rs` has unchecked `u64` size arithmetic and ignores `header.checksum`; `panic_exception` (`panic.rs:253`) never calls `ramoops::record_panic`.

---

## 6. Complete Hardware Inventory Summary

Full per-device evidence and registers are recorded in [`IND_OS_HARDWARE_MATRIX.md`](file:///Users/dhan/IndOS/IND_OS_HARDWARE_MATRIX.md). Cross-referencing [`stock_dump/dmesg_clean.txt`](file:///Users/dhan/IndOS/stock_dump/dmesg_clean.txt) (`device='hanoip'`, `XT2135-2`) against actual kernel calls:

- **Physically Verified (`4` scoped clusters):** Core 0 EL1/Dual-MMU (`SP-70B..73`); GICv3 `PPI=18` Timer + APCS WDT (`SP-71CD`); `ILI7807S` TDDI SE6 SPI Touch + `K58` side key (`29e34ad` — polled/single-touch); UFS 2.1 Slot-A GPT allowlist (`c98fa6d`).
- **Implemented & Wired, Silicon Unverified (`8`):** `ILI7807S` Display/CABC Dec-8 build; `PM6150L` WLEDv5 / DCS backlight; `PM6150` SPMI (`QG`/`ADC5`/`SMB5`/`RTC`); `TSENS`; `USB DWC3` CDC-ACM; `GENI I2C0..2` & `SE3 UART`; `WCN3990` SNOC Wi-Fi; `WCN3990` BT (`pre-fix failed BT-HW: S5 E:0`).
- **Probe-Only / Missing Functional Path (`5`):** Secondary CPU SMP (`7` cores offline); `SDHCI2` microSD (no CMD/ADMA R/W); Audio (`audio_hanoip.rs` has `0` MMIO R/W, missing `ADSP` TZ PAS + GLINK APR + `WCD937x` SoundWire); Camera (`TITAN_TOP_GDSC`+`CCI0` probe only, `sensor_streaming=false`); Cellular Modem + GNSS `QMI LOC` (PIL/GLINK stalled pre-fix; `telephony` test fails).
- **Not Started (`4` real Moto G60 hardware blocks):** **Adreno 618 GPU** (`5000000.qcom,kgsl-3d0`, `a618_gmu.bin`, `arm-smmu`); **Hexagon NPU/CDSP compute** (`9910000.qcom,npucc`); **Physical Sensors** (`accelerometer`, `gyroscope`, `magnetometer`, `proximity`, `ALS`, `Moto CapSense` via ADSP SEE); **Chipone Fingerprint** (`chipone.fingerprint.default.so`). *(Note: `nq-nci` NFC is absent on XT2135-2 Indian `retin` SKU per `dmesg:671`.)*

---

## 7. Display and Touchscreen Deep-Dive

- **Display Pipeline (`display_panel.rs`, `hanoip_display/*`, `ui/surfaces.rs`, `ui/shell.rs`):**
  - Renders `1080x2460` (`RGBX8888`, `4,320 B` nominal stride, runtime `active_scanout_stride_px()`) exclusively on Kryo Core 0 CPU (`HardwareScreenPainter`) into `alloc_cpu_shadow_ram()` Normal-WB memory, flushing dirty rects into ABL's `simplefb` `NORMAL_NC` VRAM (`0x9C00_0000`).
  - **Strengths:** `#![forbid(unsafe_code)]`, `0 B` heap allocation fast-path verified by `make perf-check`, anti-aliased proportional font + liquid-glass caches, Dec 8 stride/pivot/scroll/Quick-Panel tear fixes (`155/155` `emulator_ui_test`, `5/5` `display_panel`).
  - **Architectural Deficits:** Zero Adreno 618 GPU acceleration (`UiRender` ~107–139 ms in pre-fix device readouts); **single-buffer scanout** (no true MDSS hardware double/triple-buffer ping-pong page flips or `TE`/VSync IRQ); live panel DFPS clock switching stays off (`dfps_hw_switch=false`); Dec 8 CABC disable retry (`DCS 0x55 0x00`) and full-edge scanout await Moto G60 silicon proof (`target/indos-hanoip-boot.img`).
- **Touchscreen (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `snapshot.rs`, `event_loop.rs`):**
  - **Strengths:** Reliable FW `0xB0` upload + DMA CRC `0xFEA9_BCBD` (`29e34ad`) with Dec 8 edge-deadband removal (`0 px`) & full-panel `y: 0..=2458 -> 2459` mapping.
  - **Architectural Deficits:** Runs via **polled GPIO 9 INT with `2.0 ms` backoff** rather than a GICv3 GPIO/SPI IRQ; **`ilitek_tddi.rs` decodes `MAX_TOUCH_FINGERS=10` but `KernelTouchPoint` & `ui::shell::input` propagate only 1 finger** (zero pinch/multi-touch in UI); live edge linearity (`x=0/1079`, `y=2459`) on the Dec 8 image still requires device testing.

---

## 8. AIS (Advisory Intelligence Subsystem) Assessment

**Conclusion:** AIS is a **skeleton architecture with safety policy wrappers and a standalone math library — it has zero live AI runtime, zero IPC integration, and zero NPU/LLM execution.**

- **Existing Modules:**
  - [`userspace/ais/`](file:///Users/dhan/IndOS/userspace/ais/src/main.rs) (`19` files, `2,510` SLOC, `4` tests pass): `arm64_runtime.rs` (`quantized_dot_i8_scalar` & blocked `i8` dot product), `consent.rs`, `policy.rs`, `sandbox.rs`, `schema.rs`, `sentinel.rs`, `thermal_governor.rs`, `loader.rs`. **However, `userspace/ais/src/main.rs` (`29` lines) ends immediately in `loop { core::hint::spin_loop(); }`, makes 0 syscalls (`el0_abi` unused), and is not even in `tools/build_el0_userspace.py`'s `.indbin` build list.**
  - [`kernel/src/ui/companion.rs`](file:///Users/dhan/IndOS/kernel/src/ui/companion.rs#L295-L459): `CompanionState` explicitly sets `local_model_loaded: false` (`line 326`) and routes prompts via `raw.contains(...)` ASCII keyword substring matching (`lines 391-459`), while `BehaviorLearnerState` counts openings across 12 hardcoded app slots.
  - [`kernel/src/consent/ui_bridge.rs`](file:///Users/dhan/IndOS/kernel/src/consent/ui_bridge.rs): Real `ConsentBroker -> PolicyEngine -> AuditLog` kill switch (`AisSafetyMode`) wired cleanly to Settings/Quick Panel toggles.
- **Missing Functionality & Dependencies:** Model weight format/tokenizer/GGUF runtime; Hexagon `CDSP`/`npucc` FastRPC/NPU execution driver; EL0 `aisd.indbin` IPC capability protocol (`SYS_SHM_MAP` + `SYS_IPC_CALL`) delivering typed `UiAction` proposals from an isolated EL0 sandbox.

---

## 9. Core OS Services & Persistence Assessment

- **In-Kernel Services (`kernel/src/services/` — `12` files):**
  - Executed inside EL1 via [`hanoip_display/loop_actions.rs`](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display/loop_actions.rs). Fail closed cleanly when hardware is absent (`camera::capture_photo_with` returns `SensorStreamUnavailable`; `location` & `net` return offline errors).
  - **Verified Bug:** [`services::telephony`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs#L347) fails `services_host_test` (`telephony.rs:347: NoActiveCall`) because `dial_call` leaves `active_phase = CallPhase::Dialing`, which `!is_in_call()` rejects on `toggle_mute()` / `end_active_call()`.
  - **Mock/Software-Only Services:** `services/pkgmgr.rs` (`IndStore`) builds fake in-kernel `.ipk` metadata blobs (`build_signed_repo_ipk`) and saves them to `IndFs`; it never spawns EL0 `.indbin` binaries. `services/audio.rs` mixes 48 kHz tones into RAM (`audio_hanoip::submit_stereo_pcm`) with zero speaker output.
- **Persistence ([`kernel/src/fs/`](file:///Users/dhan/IndOS/kernel/src/fs/persist.rs#L518-L555)):** `IndFs` (4 KiB block + WAL journal + `Fsck` + CRC32C) is wired to `UFS_HANOIP_PERSIST_DEVICE` (`indos_persist` GPT partition) on `hanoip` and `VirtioMmioBlk` on QEMU, falling back to `RamOnlyGuarded` cleanly. Multi-block/streaming media storage, dynamic VFS mounts on EL0 (`vfs/` unused by EL0 syscalls), and `SDHCI2` mountable storage are missing.
- **Disconnected Userspace Daemons (`userspace/*`):** `initd`, `devmgr`, `logd`, `uxd` run deterministic Phase 0–N test steps on QEMU (`runtime.rs:222`) and exit; `userspace/net` (`2,640` SLOC TCP/IP/TLS), `userspace/store`, `userspace/shell`, `userspace/edit`, and `userspace/ais` are unused outside host unit tests.

---

## 10. UI/UX Framework & Native Applications Assessment

All active applications execute inside `kernel/src/ui/` (`59` files) via `actions_*.rs` -> `IndosShellState` (`refs=[]`) -> `loop_actions.rs`:

| App / Surface | Classification | Actual Execution Path & Reality Check |
| :--- | :--- | :--- |
| **Settings** | **Integrated system app** *(partial HW)* | Persists themes/toggles/consent via `IndFs` (`persist.rs`) + `ConsentBroker` (`ui_bridge.rs`). Wi-Fi/BT/Brightness call real HAL paths (brightness/Wi-Fi/BT remain silicon-unverified). |
| **Screenshots** | **Integrated system app** *(CPU/IndFS)* | Reads software `HardwareScreenPainter` FB (`screenshot.rs`), encodes real QOI & BMP24 blobs, persists & hydrates previews via `IndFs`. |
| **Calculator / Notes / Calendar / Contacts / Clock** | **Functional frontends** *(offline local apps)* | Pure Rust expression evaluator, calendar/leap/TZ math, vCard/CRC32C serialization persisting to `IndFs` (`persist.rs`). Clock attempts PM6150 RTC read (`spmi`) + manual offset (`Alarm` RTC write unverified on silicon). |
| **DisplayTest / TouchTest / Diagnostics / WhyExplorer** | **Integrated system diagnostics** | Live `TouchTest` stroke canvas & `DisplayTest` edge grid (`155/155` host); `HardwareDiagnostics` reads live kernel probe counters & `ramoops`. |
| **LockScreen / QuickSettings / Notifications / AppLauncher / Recents** | **Interactive shell surfaces** | Manage shell modal/notification state; `AppLauncher`/`Recents` switch hardcoded in-kernel `ShellScreen` enum variants (`12` app slots), not real OS processes (`AppRunner` is static). |
| **Phone & Messages** | **Functional frontend -> broken/unverified HW** | SMS GSM-7 PDU codec & dialer validation exist (`services/{telephony,messaging}`); **0 live MPSS/SIM/ADSP voice audio proven on silicon**, and `telephony::toggle_mute` **currently fails unit test (`347`)**. |
| **Camera** | **Interactive interface (Mock capture)** | `camera_hanoip` powers `TITAN_TOP_GDSC` + reads `CCI0`; **`sensor_streaming = false` hardcoded**. Live photo fails (`SensorStreamUnavailable`); shutter saves software procedural test-pattern QOI blobs. |
| **Music** | **Interactive interface (SW mixer only)** | Decodes WAV/FLAC metadata/PCM in software into RAM ring (`audio.rs`); **0 audio reaches physical speakers (`audio_hanoip.rs` `R=0 W=0`, no `ADSP`/`WCD937x`)**. |
| **Ind Store (`StoreApp`)** | **Interactive interface (Fake AppRunner)** | Shows 4 hardcoded apps; `build_signed_repo_ipk` creates dummy blobs in `IndFs`; `StoreTab::AppRunner` (`render_apps_media.rs:1227`) draws a static `"Sandboxed Runtime Session Active"` card with a `"Close App"` button. |
| **AI Companion (`Companion`)** | **Interactive interface (Substring matcher)** | `CompanionState::classify_query` (`companion.rs:391`) is an if-chain of `str::contains(...)` keywords; `local_model_loaded = false`. |

---

## 11. Honest Foundation Ratings Out of 10

| Dimension | Score / 10 | Brutally Honest Rationale |
| :--- | :---: | :--- |
| **1. Kernel Foundation** | **3.5 / 10** | Dual-granule Core-0 boot & DTB carving are well-designed, but **SMP is fake**, `HeapAllocator` ignores alignment & caps at 1 MiB, `AddressSpace` has use-before-unmap/`Drop`/TLBI/ASID bugs, `Spinlock` lacks IRQ masking, `exceptions.s` clobbers `x0`/`x1`, and `hanoip` **bypasses the entire runtime at `main.rs:215`**. |
| **2. Hardware Integration** | **2.5 / 10** | Only Core 0/Timer/WDT, polled single-touch `ILI7807S` (`29e34ad`), and scoped Slot-A UFS (`c98fa6d`) are silicon-proven. GPU, NPU, IMU/ALS/Prox sensors, real speaker audio, and live camera streaming are absent (`0%`); Wi-Fi/BT failed in pre-fix hardware photos; Dec 8 display/CABC/PMIC/USB await silicon proof. |
| **3. Driver Architecture** | **3.0 / 10** | Low-level register helpers (`spmi`, `ufshci`, `geni_spi`, `display_panel`) are cleanly structured and unit-tested, **but** drivers run in EL1 polling loops, `driver_framework` (`IRQ_BROKER`/`DMA_BROKER`/`DEVICE_MANAGER`) is unused test code, and protocol stacks (`audio_hanoip`, `wcn3990_bt`, `qcom_ipc` GLINK/QMI) lack live silicon bring-up. |
| **4. System Services** | **3.0 / 10** | Fail-closed offline honesty and `IndFs` WAL/CRC32C persistence blocks are solid, **but** services live inside EL1 (`loop_actions.rs`), `services::telephony` fails its own unit test (`telephony.rs:347`), `pkgmgr` installs fake packages, and real EL0 daemons (`net`, `store`, `ais`, `uxd`) are disconnected on `hanoip`. |
| **5. AIS Architecture** | **1.5 / 10** | Security/consent gating (`ConsentBroker` kill switch) exists, and `userspace/ais` has a clean `i8` dot-product module (`4/4` tests). Everything else—`aisd` `_start()` (`spin_loop()`), UI `Companion` (`str::contains`), model loader, NPU/Hexagon integration, and OS IPC—is skeleton/absent. |
| **6. Display & Input Infrastructure** | **4.5 / 10** | Zero-heap/unsafe CPU compositor, Dec-8 geometry/stride/CABC-retry/tear fixes (`155/155` UI tests), and `29e34ad` SPI touch form a functional bootstrap display. Held back severely by **0% GPU acceleration**, single-buffer `simplefb`, unverified CABC/backlight on silicon, polled touch, and no multi-touch propagation. |
| **7. Testing & Debugging Infrastructure** | **5.0 / 10** | Strong host test suite (`155` UI, `153` workspace lib, `61` sec, `67` bench, `make check`, `make perf-check`, `ramoops`), **but** live QEMU runtime (`qemu-system-aarch64`) is missing on host, `services_host_test` is currently red (`86/87`), and Moto G60 lacks verified live serial/USB console logging (`usb_dwc3` unverified). |
| **8. Overall Architectural Maturity** | **3.0 / 10** | Significant UI/spec/protocol volume (`~198K` SLOC across 2 duplicated UI trees and 11 half-wired userspace crates) far outpaces actual OS execution reality (`hanoip` single-core EL1 loop). Fixing core kernel bugs, activating SMP + EL0 on `hanoip`, and getting USB debug logs are urgent prerequisites before higher-level features. |

---

## 12. Critical Bugs, Verified Failures & Environmental Limitations

### Concrete Bugs & Verification Failures Observed in Audit
1. **Failing Test on Current Tree:** `tools/services_host_test.rs` failed `services::telephony::tests::telephony_validates_digits_and_tracks_call_lifecycle_when_ready` at [`kernel/src/services/telephony.rs:347`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs#L347) (`Err(NoActiveCall)`).
2. **`hanoip` OS Bypass:** [`kernel/src/main.rs:215`](file:///Users/dhan/IndOS/kernel/src/main.rs#L215) calls `run_interactive_display_loop() -> !` before `verification::run_verification_stages` and `launch_autonomous_runtime()`, leaving scheduler, EL0, syscalls, and SMP dead on Moto G60.
3. **Heap Alignment Silent Corruption:** [`kernel/src/mm/heap.rs:80`](file:///Users/dhan/IndOS/kernel/src/mm/heap.rs#L80) discards `_align`, violating Rust `GlobalAlloc` contract for `align > 16`.
4. **Exception Register Clobber:** [`kernel/src/arch/aarch64/exceptions.s:23-25, 145`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s#L23-L25) overwrites `x0` and `x1` prior to saving registers.
5. **IRQ Self-Deadlock Risk:** `Spinlock::lock()` does not mask `DAIF.I` while `GIC` & `SCHEDULER` lock inside IRQ handlers.
6. **Capability `gen=0` Security Bypass:** [`kernel/src/capability/table.rs:137`](file:///Users/dhan/IndOS/kernel/src/capability/table.rs#L137) allows any raw handle with generation `0` to bypass ABA validation; `PolicyEngine`/`AuditLog` are unused in syscalls.
7. **`AddressSpace` UAF / Leak / TLBI / ASID Bugs:** [`address_space.rs:167-175`](file:///Users/dhan/IndOS/kernel/src/mm/address_space.rs#L167-L175) frees physical page before TLB unmap; no `Drop`; `tlbi vaae1is` leaves upper VA bits unmasked; `spawn_process_configured` skips `ASID_ALLOCATOR`; kernel image/heap mapped into every user `TTBR0`.
8. **Hardware `panic_exception` Drops Crash Logs:** [`panic.rs:253`](file:///Users/dhan/IndOS/kernel/src/panic.rs#L253) omits `ramoops::record_panic`.

### Safe Build & Test Commands Executed During Audit (Results & Limits)
| Command Executed | Result | Scope & Limitations |
| :--- | :--- | :--- |
| `rustc --edition 2021 --test -O tools/emulator_ui_test.rs -o /tmp/emu_test && /tmp/emu_test --test-threads=1` | **PASS (`155 passed; 0 failed`)** | Host CPU/software buffer simulation only; does not validate silicon MMIO/DSI/WLED/SPI. |
| `rustc --edition 2021 --test kernel/src/hal/platform/display_panel.rs -o /tmp/test_display_panel && /tmp/test_display_panel` | **PASS (`5 passed; 0 failed`)** | Pure host logic/math tests only. |
| `cargo test --workspace --exclude aarch64-indk --lib` | **PASS (`153 passed; 0 failed` across 11 crates)** | Standalone host library tests (`ux` 132, `net` 6, `ais` 4, `libindus` 3, `init` 2, others 1 ea). |
| `rustc --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/sec_test && /tmp/sec_test` | **PASS (`61 passed; 0 failed`)** | Host security bridge + UI tests. |
| `rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/svc_test && /tmp/svc_test` | **FAIL (`86 passed; 1 failed`)** | `services::telephony::tests::telephony_validates_digits_and_tracks_call_lifecycle_when_ready` failed (`NoActiveCall`). |
| `rustc --edition 2021 --test tools/verify_g10_models.rs -o /tmp/g10 && /tmp/g10` | **PASS (`4 passed; 0 failed`)** | Formal DAG/capability model checks only. |
| `rustc --edition 2021 --test -O tools/bench_g9_5_compositor.rs -o /tmp/bench && /tmp/bench` | **PASS (`67 passed; 0 failed`)** | Host UI module unit tests. |
| `make perf-check` & `make check` & `python3 ci/verify_dual_granule.py` | **PASS** | Static scanners, SP-67 `3/3` tests, `indk`/`hanoip_hw`/`devmgr`/`testsuite` cross-compile checks clean. |
| `python3 ci/run_qemu_test.py --self-test` | **PASS** | Comparator self-test only (`qemu-system-aarch64` **not installed** on host -> live QEMU boot tests **UNVERIFIED** in this audit). |
| `python3 ci/check_unsafe_budget.py` & `check_zero_ambient_authority.py` | **PASS w/ Warnings** | Reported `152,914` kernel Rust LoC, `502` `unsafe` instances (`0.33%`), `303` missing `// SAFETY:` comments. |
| Physical Moto G60 (`fastboot` / `adb`) | **NOT RUN** | Per assignment rules, no device flashing or live silicon test run in this session (`fastboot` binary exists at `/Users/dhan/Downloads/platform-tools/fastboot`). |

---

## 13. Dependency Map

```
[Phase 0: Silicon Display/Touch/CABC Proof + USB CDC-ACM Log + Critical Kernel Bug Fixes]
        │
        ├──► [Phase 1: Full-RAM (6 GiB) + Fixed Allocators/MMU + 8-Core PSCI SMP + EL0 Runtime on hanoip]
                    │
                    ├──► [Phase 2: GICv3 SPI IRQs (UFS/SPI/DWC3) + Verified PM6150/TSENS + SDHCI2 R/W + driver_framework]
                    │           │
                    │           ├──► [Phase 3: Unify UI -> EL0 uxd + Launch Real Apps + TZ PAS PIL / GLINK / WCN3990 Net]
                    │           │           │
                    │           │           ├──► [Phase 4A: Adreno 618 KGSL + SMMU-500 + MDSS Hardware Flip + VSync]
                    │           │           ├──► [Phase 4B: ADSP Audio + WCD937x + SSC Sensors + Camera ICP/CSI]
                    │           │           │
                    │           │           └──► [Phase 5: Real AIS Runtime (aisd + NPU/NEON + IPC) + Silicon Perf Gates]
```

**Why this strict order is non-negotiable:**
- **Hardware drivers & UX apps cannot stabilize** without live `USB CDC-ACM` telemetry (`Phase 0`), real interrupt delivery (`GICv3 SPIs`), IRQ-safe locking, and >`256 MiB`/`1 MiB` memory headroom (`Phase 1`).
- **Apps cannot become real applications** while `hanoip` bypasses the microkernel scheduler/EL0 boundary (`main.rs:215`), duplicates `kernel/src/ui/` vs `userspace/ux/`, and fakes package installs (`StoreTab::AppRunner`).
- **120 Hz "world's fastest mobile OS" responsiveness** is physically impossible using CPU-only `simplefb` copies (`>100 ms` frame time) without `Phase 1` SMP, `Phase 2` IRQ-driven I/O, and `Phase 4A` Adreno 618 + MDSS hardware page-flipping.
- **AIS (`Phase 5`)** is premature until EL0 IPC, dynamic memory/mmap, real apps, and optionally CDSP/NPU PIL exist.

---

## 14–16. Development Sequence, Priorities & Testing Gates

Detailed `P0`/`P1`/`P2`/`P3` execution plans, deliverables, and completion gates are provided in [`IND_OS_DEVELOPMENT_ROADMAP.md`](file:///Users/dhan/IndOS/IND_OS_DEVELOPMENT_ROADMAP.md). Every future milestone must meet:
1. **Host Parity Gate:** `100%` pass of `services_host_test` (fix `telephony:347` first), `emulator_ui_test`, workspace lib tests, and `make check` / `make perf-check`.
2. **QEMU Multi-Core EL0 Gate:** `qemu-system-aarch64` restored on CI/dev host and executing `verify_dual_granule_qemu.py` & `verify_persistent_qemu.py` (`>= SMP 4`).
3. **Physical Silicon Evidence Gate (`ZD2225QGHM`):** Archived USB CDC-ACM / `ramoops` logs + visual confirmation per subsystem (`zero` "compiles = works" claims).

---

### Progress Addendum (`2026-12-15` — Post-M5 Update)
Since the `2026-12-08` baseline audit above:
- **Resolved in M0-B / M1 / M2 / M3 / M4 / M5 (Host & QEMU Verified; `ZD2225QGHM` `fastboot boot` Handoff Completed):** `telephony.rs:347` fixed (`88/88`); `exceptions.s` register preservation (`M1-A`); panic/ramoops/DTB guards (`M1-B`); ranked IRQ-safe locking (`M1-C`); GICv3 EL1/EL2 probe (`M1-D`); CPU errata matrix (`M1-E`); M2 coalescing/aligned heap, TLBI/BBM, 4K/16K teardown, deferred `REAP_QUEUE`, INDBIN hardening (`44/44`); M3 multi-zone `6 GiB` DRAM discovery, 4K subframe refcounting, cross-process CoW, generational ASID rollover, OOM/pressure (`95/95` host + `512M`..`6G` QEMU); M4 complete EL0/syscall/process/IPC/SHM/CDT/policy/audit/idle foundation (`96/96` M4 host suite + Stage `162` QEMU); and **M5 Moto G60 (`hanoip`) Core-0 Platform Parity (`main.rs` unified past EL1 bypass, `ASID_ALLOCATOR` hardware width sync, Core-0 GICv3 + timer tick delta gate, `run_hanoip_core0_parity_preflight`, `1080x2460` `uxd` SHM parity, `launch_autonomous_runtime()` + periodic `run_m5_coexist_el0_cycle()` coexisting with interactive display/touch while preserving `29e34ad` touch and `c98fa6d` UFS baselines; Stage `163` QEMU `GICv2`/`GICv3 EL1`/`GICv3+virt EL2` PASS + `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` `Booting OKAY [10.227s]`)**.
- **Remaining Pending/Unverified on Physical Moto G60 (`ZD2225QGHM`):** Direct visual/touch Diagnostics confirmation (`ramoops_tail`, touch response, display geometry/CABC) on the booted `ZD2225QGHM` unit (no live USB CDC-ACM console as `usb_dwc3` is deferred), multi-core SMP (`M6`), and full `128 GB` UFS storage utilization (`M7`).

---

## 17. Strategy for "World's Fastest Mobile OS"

IND OS's current architecture has strong **zero-bloat strengths** (`no_std`, zero external crates, `#![forbid(unsafe_code)]`, `0 B` heap UI compositing, integer spring physics, zero POSIX translation overhead). However, **claiming speed today is premature and unsubstantiated** because pre-fix Moto G60 telemetry showed `M1 = 2572 ms` boot handoff and `UiRender = 107–139 ms` (`~7–9 FPS` worst-case CPU rasterization), single-core busy-polling prevents power efficiency, and there is no GPU or interrupt-driven I/O.

### Architectural Strategy & Target Benchmarks to Beat Modern Mobile OSes
| Metric | Current Reality (`hanoip`) | Required Architectural Shift | Target Benchmark |
| :--- | :--- | :--- | :--- |
| **Cold Boot to UI** | Pre-fix `M1=2572 ms` (Core 0, single binary) | Parallelize DTB/MMU + UFS init across 8 Kryo cores; overlap `initd`/`uxd` launch with splash; cut redundant copies. | `< 1.5 s` bootloader handoff -> first interactive frame |
| **Frame Time & Cadence** | `~107-139 ms` CPU `simplefb` full software fills | `Adreno 618` (`kgsl-3d0`) 2D/blur shaders + MDSS hardware dual-pipe ping-pong + `TE` VSync IRQ + DFPS (`60/90/120 Hz`). | `p99 <= 8.33 ms` (`120 Hz`, `0` missed VSyncs) |
| **Touch-to-Photon** | Polled `GPIO 9` (`2 ms` backoff) + CPU frame | `GPIO 9` / SE6 SPI IRQ wake + input-prediction step locked to VSync phase + `Adreno` late-latch compose. | `<= 14 ms` @ `120 Hz` |
| **App Launch & IPC** | N/A on `hanoip` (1-waiter IPC on QEMU) | Multi-waiter register-only fastpath IPC (`x0..x7` zero-copy), pre-mapped shared glyph/asset slab, zero dynamic linker overhead (`INDBIN`). | `< 50 ms` cold native `.indbin` first frame; `< 2 us` IPC RTT |
| **Memory & Battery** | `256 MiB` cap, busy-wait loop (`0%` `WFI`) | `6 GiB` bank utilization, on-demand zero-copy SHM, IRQ-driven drivers + deep `PSCI CPU_SUSPEND` + A55/A76 big.LITTLE scheduling. | `> 95%` idle `WFI` residency; `< 80 MiB` base OS footprint |

---

## Clear Final Recommendation: What to Work on First, and Why

**Work FIRST on Phase 0 (`P0`): Boot and physically verify [`target/indos-hanoip-boot.img`](file:///Users/dhan/IndOS/target/indos-hanoip-boot.img) on the Moto G60 (`ZD2225QGHM`) AND bring up live USB DWC3 CDC-ACM kernel logging alongside fixing the verified kernel/telephony bugs (`telephony.rs:347`, `heap.rs:80`, `exceptions.s:23/145`, `Spinlock` IRQ safety, `CapTable` `gen=0`, `AddressSpace`/`tlbi`/`panic_exception`), immediately followed by Phase 1 (`unifying hanoip into true 8-core SMP + EL0 runtime` instead of `main.rs:215`).**

**Why this exact starting point:**
1. **Closing the blindfold first (`USB CDC-ACM` + physical Display/Touch confirmation):** Right now, kernel developers on `hanoip` are debugging blind—relying on phone-screen photos and `ramoops` rather than live USB serial logs—and `Dec 8` display/CABC fixes sit ready in a candidate boot image that has never booted real silicon. You cannot debug QMI/WLFW/SMP/MMU reliably without a live console.
2. **Eliminating memory & security soundness bugs before scaling up (`heap.rs`, `exceptions.s`, `Spinlock`, `CapTable`, `AddressSpace`):** Building drivers, SMP, or userspace apps atop an unaligned heap, IRQ-deadlockable spinlocks, clobbered exception registers, and a broken capability check creates silent corruption that wastes weeks later.
3. **Resolving the fundamental OS identity crisis (`main.rs:215`) next:** Until `hanoip` boots the actual scheduler, multi-core Kryo cluster, and EL0 process isolation (moving UI out of EL1 and activating `devmgr`/`uxd`), IND OS remains a single-core firmware demo rather than an operating system. Freezing all new UI/app features until Phase 0 and Phase 1 pass real hardware checks is the fastest path to a genuinely reliable, world-class mobile OS.

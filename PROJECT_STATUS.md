# Ind OS Project Status

- **Last Updated:** `2026-12-16`
- **Git Baseline:** `81d3e05` (`main`, post-`EAO-02`) + active working tree (`M0-B/D`, `M1-A..E`, `M2` Memory Recovery, `M3` Memory Scalability, `M4` EL0/Syscall/Process/IPC/SHM/Security, `M5` Moto G60 Core-0 Hardware Integration & EL0 Coexistence Parity, `M6` Complete SMP Multicore Runtime, `M7` Complete UFS Storage & Persistent IndFS, **`M8` Physical Touchscreen Bring-up, Driver Repair & Input Stabilisation**, and `BT-01` Bluetooth OPP file transfer & consumer UI)
- **Historical Ledger:** [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md) *(preserved read-only historical record; consult only when prior context is needed)*
- **Hardware Reference:** [docs/engineering/knowledge-map/HARDWARE_MAP.md](docs/engineering/knowledge-map/HARDWARE_MAP.md)

---

## 1. Project Objective & Target Hardware

- **Objective:** Build **Ind OS**, a from-scratch pure-Rust `no_std` capability microkernel (`IndK`), zero-unsafe/zero-heap native UI shell, and native application prototype without Linux/Android/POSIX compatibility layers.
- **Primary Physical Hardware Target:** **Motorola Moto G60 4G (`hanoip`, Qualcomm SM7150 / Snapdragon 732G, unit `ZD2225QGHM`)** — `1080x2460` `ILI7807S` TDDI LCD, UFS 2.1, `PM6150`/`PM6150L`, `WCN3990` SNOC Wi-Fi & SE3 HSUART Bluetooth.
- **Emulation Target:** **QEMU `virt` ARM64** (dual-granule MMU `16K` kernel / `4K` user, PL011 console, VirtIO-BLK IndFS persistence, full M4 EL0 multi-process runtime).

---

## 2. Current Development Milestone

- **Active Milestone:** **`M9` Physical Hardware Stabilisation, Touchscreen Recovery & Hanoip Integration** implemented (`geni_spi.rs`, `ilitek_tddi.rs`, `hanoip_display.rs`, `hanoip_display/{event_loop,snapshot}.rs`, `userspace/runtime.rs`, `ramoops.rs`, `ui/shell/{types,input,render_system,render_diagnostics}.rs`, `tools/m8_touch_host_test.rs`) after M8 physical touch acceptance FAILED on `ZD2225QGHM`. Verified across Host suites (`m8_touch_host_test` `76/76`, `m7` `138/138`, `m6` `63/63`, `m4` `96/96`, `m3` `95/95`, `m2` `44/44`, `services` `88/88`, `bt01` `73/73`, `security` `61/61`, `diagnostics` `13/13`, `m1a..e` all passing when shared-global suites run `--test-threads=1`; `emulator_ui_test` `-O2` `153/155` with 2 pre-existing unrelated failures), `make check`, `make perf-check` (`3/3`), `ci/verify_dual_granule.py`, `ci/verify_persistent_qemu.py` (`10/10`), and 5-config QEMU `virt` matrix (`exit=0`). Candidate image `target/indos-hanoip-boot.img` (`3,510,272` B, SHA-256 `25fff60137e4c215407008019a76589089f18f6baf27e888bb1baccab2b114d4`) booted non-destructively onto `ZD2225QGHM` via `fastboot -s ZD2225QGHM boot` (`Sending 3428 KB OKAY [0.080s]`, `Booting OKAY [10.234s]`). Physical visual telemetry & touch confirmation on `ZD2225QGHM` await user testing. See [IND_OS_M9_IMPLEMENTATION.md](file:///Users/dhan/IndOS/IND_OS_M9_IMPLEMENTATION.md) and [IND_OS_M9_ACCEPTANCE_RESULTS.md](file:///Users/dhan/IndOS/IND_OS_M9_ACCEPTANCE_RESULTS.md).
- **Immediate Focus:** Read the live M9 LockScreen telemetry strip (`HB` / `SMP` / `EL0` / `TP` / `IRQ240` / `PKT`) and confirm physical unlock + 4-corner/edge/scroll touch interaction on `ZD2225QGHM`.

---

## 3. Functionality Status Breakdown

### A. Physically Verified on Moto G60 (`ZD2225QGHM`)
- **Boot & Dual-MMU:** Kryo Core 0 EL2->EL1 RAM boot, APCS watchdog disarm, SM7150 DTB `no-map` exclusions, and `16 KiB` `TTBR1_EL1` / `4 KiB` `TTBR0_EL1` (`mmudiag`, `SP-70B`, `SP-72`, `SP-73`).
- **Interrupts & Timer:** GICv3 read-only ID, NS Group 1 activation, `PPI=18` `100 Hz` timer (`SP-71CD`).
- **Touchscreen (`M8` Updated — Awaiting Physical Re-Verify):** `ILI7807S` TDDI (`29e34ad` baseline previously operational) repaired in M8 with non-DFSR `CFG_RCGR` SPI clock clamping (`<= 2.4 MHz`), storm-safe GICv3 `INTID 240` IRQ handler + `M_CMD_ACTIVE` / trailing RX FIFO recovery (`geni_spi.rs`), accurate `0..=1079 x 0..=2459` scaling & 10-finger `MultiTouchTracker` + bounded auto-recovery (`ilitek_tddi.rs`, `touch_controller_core.rs`), touch-before-DCS boot ordering & EL0 `Move` forwarding (`event_loop.rs`, `syscall/mod.rs`). Pending physical confirmation on `ZD2225QGHM`.
- **Storage (CLOSED):** Slot A persistent UFS `2.1` boot (`c98fa6d`) with GPT write allowlist scoped to `indos_persist`, `kpan`, `last_parti*` (`SP-74/75`).
- **Base Display Scanout:** `simplefb` `1080x2460` 32bpp `NORMAL_NC` CPU software scanout (`SP-76/77` / pre-fix photo confirming `MDSS 60 Hz`, `0x9C000000`, `SHADOW FB OK`, `VIG0 540x2460`).

### B. Tested on Host / QEMU (`2026-12-16` M7 Build)
*(Verified in host unit/integration suites, VirtIO-BLK persistent reboots, QEMU `1c/2c/4c GICv2` + `4c GICv3 EL1` + `4c GICv3+virt EL2` boots, and cross-compilation checks after final edit; not silicon proof by itself.)*
- **M7 UFS Protocol, Scalable IndFS & EL0 VFS Runtime (`ufshci.rs`, `ufs_hanoip.rs`, `fs/{block,indfs,fsck,persist}.rs`, `syscall/mod.rs`, `services/screenshot.rs`):** JEDEC `Device`/`Geometry` (`qRawDeviceCapacity` * 512 B `128 GB`-class without hardcoding)/`Unit 0..7`/`Health` descriptor parsing & `READ CAPACITY(16)` + 128-byte sense UPIU decoding; multi-block chunked DMA R/W (`UFS_DMA_BOUNCE_BLOCKS = 3`) & `UFS_TM_ABORT_TASK` recovery; full `LUN 0..=7` primary+backup GPT header + partition-entry array CRC32 & overlap check with fail-closed `indos_persist`/`indos`/`kpan`/`last_parti*` write allowlist; SMP-ranked `LockRank::Filesystem` (`13`) -> `LockRank::Storage` (`14`); `SimBlockDevice` fault/partial-write/power-loss/crash simulator; `IndFs` scaled from `1024` -> `65_536` tracked blocks (`256 MiB`) & `64` inodes with live free counts, orphan `.tmp*` reclamation, `mkdir`/`append`/`rename`/`chmod`/`stat`/`readdir`; `Fsck` crash replay & free reconciliation; `SYS_FS_OPEN..SYS_FS_SYNC` (`#28..#37`) bound to `CapType::File`; root-cause `ScreenshotError` classification (`StorageNotMounted`, `StorageReadOnly`, `StorageInodeTableFull`, `StorageOutOfSpace`, `StorageIoError`); and live ARM64 **`[STAGE:167_M7_STORAGE_VFS_EL0_PASS]`** (`0xcafe0007`/`0xcafe0008`, `leaks=0`) across all 5 QEMU configs plus **`ci/verify_persistent_qemu.py` (`10/10`)** and **`16 MiB` (`4096`-block)** VirtIO-BLK cross-reboot persistence.
- **QEMU Multicore SMP Runtime (`M6`):** `make kernel` + `./tools/run_qemu.sh` passes **`[STAGE:164_SMP_HW_TOPOLOGY_PSCI]`**, **`[STAGE:165_SMP_HW_IPI_TLB_SHOOTDOWN_PASS]`**, **`[STAGE:166_SMP_PARALLEL_EL0_PASS]`**, **`[STAGE:167_M7_STORAGE_VFS_EL0_PASS]`**, and **`[STAGE:162_M4_EL0_FOUNDATION_PASS]`** across `1c-gicv2`, `2c-gicv2`, `4c-gicv2`, `4c-gicv3-el1`, and `4c-gicv3-el2`.
- **M8 Touchscreen Bring-up & Input Pipeline (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `event_loop.rs`, `syscall/mod.rs`):** Non-DFSR `CFG_RCGR` clock safety (`select_safe_clk_cfg_with_rcgr <= 2400 kHz`), `recover_se6_bus()`, final RX FIFO drain pass, GICv3 `INTID 240` TLMM IRQ registration with storm guard, exact `compute_panel_coord_12bit` (`0..=1079 x 0..=2459`), 10-finger `MultiTouchTracker` (`Down`/`Move`/`Up`/`Cancel`), bounded AP failure diag & runtime auto-recovery, touch-init-before-DCS boot ordering, full `Down`/`Move`/`Up`/`Cancel` delivery to `UX_INPUT_QUEUE` (`SYS_TOUCH_POLL`) with motion-evicting overflow protection.
- **Physical `ZD2225QGHM` Handoff (`2026-12-16` M8 Image):** `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` -> `Sending 'boot.img' (3428 KB) OKAY [0.080s]`, `Booting OKAY [10.220s]` (`usb_dwc3` deferred; on-device physical touch test pending user confirmation).
- **Host & Cross-Compile Suites (verified after final edit):** `make check` (`0` warnings), `make perf-check` (`3/3`), `ci/verify_dual_granule.py` (`PASS`), `m8_touch_host_test` (`73/73`), `geni_spi` (`2/2`), `touch_controller_core` (`3/3`), `m7_storage_host_test` (`138/138`), `ufshci` (`10/10`), `m6_smp_host_test` (`63/63`), `m4_el0_foundation_test` (`96/96`), `m3_memory_scalability_test` (`95/95`), `m2_memory_recovery_test` (`44/44`), `diagnostics_host_test` (`13/13`), `exception_context_host_test` (`8/8`), `m1b_panic_ramoops_test` (`6/6` `--test-threads=1`), `m1c_sync_host_test` (`6/6`), `m1d_gic_sre_host_test` (`9/9`), `m1e_cpu_errata_host_test` (`4/4`), `services_host_test` (`88/88`), `bt01_obex_transfer_test` (`73/73`), `emulator_ui_test` (`155/155`), `security_spine_ui_test` (`61/61`), and `dtb.rs` (`23/23`).

### C. Implemented — Unverified on Physical Silicon
- **BT-01 Real-Phone File Transfer & WCN3990 SE3 ACL:** Host-loopback verified (`73/73`), `UNVERIFIED` on `ZD2225QGHM` with external phone.
- **Display Geometry & Stride Alignment (`P0 Milestone A`):** `resolve_active_scanout_fb` requires active SSPP `out_size != 0` and prioritizes primary pipes; `resolve_scanout_stride_px` / `HardwareScreenPainter::stride_pixels` / `flush_shadow_rect_to_vram` / `event_loop.rs` fallback shadow offset align to runtime MDSS stride.
- **Full Touch Coverage (`P0 Milestone B`):** `CURVED_EDGE_DEADBAND_PX = 0` on flat Moto G60 panel; `BottomNav` drag tolerance + `snapshot.rs` `1 px` motion propagation; `calibrate_hanoip_touch_point` maps `0..=2458 -> 0..=2459` in `event_loop.rs` while keeping `29e34ad` touch drivers untouched.
- **Full-Screen Layout & Pipeline Stability (`P0 Milestones C & D`):** `TransitionSurface` centered vertical pivot (`1218 px`), `is_identity` body viewport clipping, `max_scroll_y()` matched to rendered overflow (`Settings::Root` `320` + extended posture card; `StoreApp` Catalog/Installed `400` + extended summary; `0` on non-overflowing views), Quick Panel `TopShade` & active-transform full-body dirty invalidation, `VBlank` sync on `height >= 160`, and backdrop solid/blur handoff fixes.
- **CABC & Backlight Consistency (`P0 Milestone E`):** Host 3s `@ 120 Hz` post-click/navigation pixel luminance verified constant; `ensure_panel_cabc_disabled` fixed to retry (`<= 8` attempts, HS + LP fallback) until `DCS 0x55 0x00` succeeds instead of suppressing retries after one failed attempt.
- **Other Pre-Existing Uncommitted Drivers:** `PM6150` SPMI VADC/QGauge/RTC, `WCN3990` Wi-Fi/BT, Modem QMI, USB DWC3, I2C, SDHCI2, ADSP/Audio, Camera (`sensor_streaming=false`).

---

## 4. Known Unresolved Functionality & Current Blockers

1. **Physical Validation Gap on Latest Image:** Pre-fix Moto G60 hardware photos showed `W-IPC: GLINK OPEN / WAIT WLFW`, `BT-HW: S5 E:0`, `VIG0/LM0: 540 x 2460`, blurry `24x54` IndFS screenshot preview, `M1: 2572 ms`, and `UiRender: 107-139 ms`. Live Moto G60 readouts for the updated build are unconfirmed.
2. **Silicon Bring-Up Incomplete for Non-Display Peripherals:** Real SM7150 TZ PAS PIL + GLINK/QRTR/QMI exchanges (`WCN3990` Wi-Fi/BT, Modem MPSS, ADSP Audio, Camera ICP/CSI), PM6150 VADC/WLED/RTC writes, and USB DWC3 CDC-ACM host enumeration have no archived physical success logs.
3. **Current `hanoip` Runtime Scope:** Single-core Kryo Core 0 only (M3 multi-zone DRAM plan built & packaged, `UNVERIFIED` on silicon); EL0 userspace + SMP multi-core not yet enabled on `hanoip` (`DEBT-05`); no Adreno GPU acceleration (`PEN-004`).
4. **Known Driver/Doc Debt:** `hanoip_subsystems.rs` (`MATRIX-HW-001`) is stale vs [HARDWARE_MAP.md](docs/engineering/knowledge-map/HARDWARE_MAP.md); `77` modified files are uncommitted in the working tree.

---

## 5. Current Build & Image Information

Files currently present in `/Users/dhan/IndOS/target/`:
- `target/indos-hanoip-boot.img` — `3,510,272` B (`2026-12-16` M9, SHA-256 `25fff60137e4c215407008019a76589089f18f6baf27e888bb1baccab2b114d4`)
- `target/indos-hanoip-boot-v3.img` — `3,149,824` B (`2026-12-16`, SHA-256 `c6e8d4938e42671cf129b65add07845eb5cd23788b47e0c4134861f38213be6c`)
- `target/indos-hanoip-vendor_boot.img` — `348,160` B (`2026-12-16`, SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`)
- `target/indos-hanoip-mmudiag.img` — `1,150,976` B (SHA-256 `69b9a4ceb8cd50f0566a01e62c9249c7049094b3642a2fde0c2ee55dc285682a`)
- `target/indos-hanoip-mmudiag-v3.img` — `806,912` B (SHA-256 `78ece1ef3cdf53f3bc20b17fb97238b35468dfef7e9abbdb569d2aa65e2a3ca7`)
- `target/indos-hanoip-mmudiag-vendor_boot.img` — `348,160` B (SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`)
- `target/indos-qemu-persist.img` — `1,048,576` B (`ci/verify_persistent_qemu.py`)

---

## 6. Existing Working-Tree Modifications (Must Preserve)

Uncommitted working-tree changes currently include `M0..M4` recovery changes (`mm/*`, `loader/*`, `task/*`, `ipc/*`, `capability/*`, `audit/*`, `policy/*`, `consent/*`, `arch/aarch64/*`, `syscall/mod.rs`, `userspace/*`, `tools/m2_memory_recovery_test.rs`, `tools/m3_memory_scalability_test.rs`, `tools/m4_el0_foundation_test.rs`), `BT-01` Bluetooth OPP + consumer UI (`wcn3990_bt`, `services/bluetooth*`, `ui/*`), and prior active platform/UI/docs work (plus nested `indos-recovery/`).

---

## 7. Next Three Prioritized Engineering Tasks

1. **Task 1 — Confirm On-Device `M7`/`M6`/`M5` Diagnostics, UFS Inventory & Screenshot Persistence on Booted `ZD2225QGHM`:**
   - Visually inspect Developer Diagnostics (`UFS_FULL_INVENTORY` `128 GB` capacity/LUNs, Kryo online CPU mask, `ramoops_tail`, touch coverage, and screenshot save classification) on the booted Moto G60 image.
2. **Task 2 — Live USB CDC-ACM Telemetry (`usb_dwc3`) & Interrupt-Driven Storage (`SPI 265` / `SDHCI2`):**
   - Bring up host-visible USB CDC-ACM logging over SM7150 DWC3 (`SPI 133`) and wire `SPI 265` UFS IRQ + removable `SDHCI2` microSD CMD/ADMA2 block transfers.
3. **Task 3 — SM7150 Peripheral Bring-Up (`WCN3990` / `PM6150` / `ADSP` Audio / Camera):**
   - Resolve `WCN3990` GLINK/WLFW & BT SE3 ACL transfers, PM6150 VADC/QG/RTC silicon validation, and EL0 daemon convergence (`uxd` / `logd` / `devmgr`).

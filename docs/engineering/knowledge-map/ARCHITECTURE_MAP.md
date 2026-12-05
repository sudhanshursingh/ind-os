# Ind OS Architecture Map (Implemented vs Planned)

- **Purpose:** Technical reference of all 18 Ind OS architectural subsystems showing actual implementation across kernel, HAL, storage, userspace, UI, and AIS, explicitly separating implemented code from planned/deferred/unvalidated pieces.
- **Scope:** `/Users/dhan/IndOS` (`kernel/`, `userspace/`, `tools/`, `ci/`, `simulator/`) as of `2026-12-06` (`HEAD` `72d24a6` + Dec 5–6 working-tree additions).
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — CANONICAL LEVEL 2 ARCHITECTURE REFERENCE`
- **Relevant References:**
  - [SYSTEM_OVERVIEW.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/SYSTEM_OVERVIEW.md)
  - [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md)
  - [DEPENDENCY_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/DEPENDENCY_MAP.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)

---

## Status Legend Used in This Document
- **Implemented & Verified (`QEMU`/`Host`):** Real code exercised in host `cargo test` and/or live QEMU `virt` stages (`16C..160`).
- **Implemented & Physically Validated (`hanoip`):** Real code exercised and accepted on physical Motorola Moto G60 (`ZD2225QGHM`).
- **Implemented / Hardware Unvalidated:** Real driver/UI code in git `72d24a6` or working tree, tested on host/unit vectors, NOT yet proven end-to-end on physical Moto G60 silicon.
- **Draft / Unlinked Model Code:** Compiled or unlinked Rust modules (e.g., Phase 11 drafts in `userspace/ux/`) without OS/HAL runtime backing.
- **Planned / Deferred / Blocked:** Architecture defined in Bible/ADRs (`PEN-*`, `DEF-*`) awaiting hardware/external audit/weights.

---

## 1. Boot Sequence

- **Implemented:**
  - `_start` ([boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s#L15)) captures DTB pointer `x0`, `CurrentEL`, and `CNTPCT_EL0`, drops EL2 -> EL1 (`<=20` instructions), arms `VBAR_EL1`, clears `.bss`, validates DTB magic `0xD00DFEED`, and calls `kernel_main(dtb_addr)` ([main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L82)). Image size header declares `0x20_0000` (`2 MiB`) at load base `0x8008_0000`.
  - `platform_early_init()` ([main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L49)):
    - On `hanoip`: zeroes PL011/GICv2 bases, calls `qcom_watchdog::early_disable_physical()` (`0x17C1_0000`), and calls `hanoip_display::paint_indos_hardware_splash()` onto `simplefb` while MMU is still off.
    - On `qemu-virt`: initializes PL011 UART (`0x0900_0000`).
  - `verification::run_early_bootstrap(dtb_addr)` ([verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs#L18), Stages `04..16B`) discovers RAM & `no-map` regions via `mm::dtb`, initializes the `16 KiB` `PageFrameAllocator` (256 MiB safe cap) and `1 MiB` heap, enables GICv2+Timer on QEMU, builds `16 KiB` `TTBR1_EL1` + `4 KiB` `TTBR0_EL1` page tables, and enables the dual-granule MMU.
  - `transition_to_higher_half(kernel_root)` ([main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L109)) switches to `0xFFFF_8000_...` VA and calls `kernel_main_higher_half()` ([main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L159)):
    - **`hanoip` branch:** Disables WDT, maps probes/resources/UFS/wireless apertures, runs read-only GICv3 identification, activates GICv3 NS Group 1 + `PPI=18` 100 Hz timer, plays Five-Act `MidnightZero` animation via `play_cold_boot_animation()`, then enters `hanoip_display::run_interactive_display_loop()`.
    - **`qemu-virt` branch:** Executes verification Stages `16C..160` then `userspace::launch_autonomous_runtime()` (`EL0` `initd`, `devmgr`, `logd`, `uxd` + `testsuite`).
- **Physically Validated (`hanoip`):** Boot-chain proof (`SP-72`), single-core Kryo EL1h boot, WDT disarm, dual-granule MMU bring-up, Slot A (`boot_a`+`vendor_boot_a`) persistent UFS cold boot (`c98fa6d`, `2026-11-30`).
- **Planned / Gap:** Booting full multi-core `SMP` + `EL0` `initd`/`uxd` directly on physical Moto G60 (`DEBT-05`); cryptographic boot-chain measurement (`boot-chain-proof-spec.md`).

---

## 2. Kernel Architecture (`DEF-001` Hybrid Microkernel)

- **Implemented:** Pure `no_std` Rust hybrid microkernel (`IndK`) with zero external crates (`Rule N-01`) and assembly constrained to `boot.s` / vector / context switch boundaries (`DEF-002`).
- **Target Divergence (`QEMU EL0` vs `hanoip EL1`):**
  - On `qemu-virt`, `DEBT-01` & `DEBT-05` were resolved in commit `c70de6d`: `kernel/src/userspace/` is a thin ELF/INDBIN spawner for genuine `EL0` daemons (`userspace/{init,devmgr,logd,ux,testsuite}`), and UX communicates over `SYS_FB_INFO`/`SYS_TOUCH_POLL`/`SYS_SHM_MAP`/`SYS_TIME_GET`.
  - On `hanoip`, interactive execution currently remains in `EL1h` (`hanoip_display::run_interactive_display_loop()` -> `kernel/src/ui/`), because `EL0` bring-up on physical silicon (`PEN-004` / `SP-73..109` completion) is deferred until `hanoip` peripheral/IPC stability completes.
- **Planned (`REQ-ARCH-101`):** Workspace decoupling of `/kernel` into standalone `indk-core` (`RFC-INDOS-2026-001`) remains **partial/planned** cleanly behind `hal/traits.rs`.

---

## 3. Memory Management (`kernel/src/mm/`)

- **Implemented:**
  - **Dual-Granule Architecture (`16KB_MEMORY_ARCHITECTURE.md`):** Kernel operates `16 KiB` pages in `TTBR1_EL1` (`PageTableManager16K`, higher-half `PHYS_DIRECT_MAP = 0xFFFF_8000_0000_0000`, `NOMAP_SHMEM_VA_BASE = 0xFFFF_A000_0000_0000`); user processes operate `4 KiB` pages in `TTBR0_EL1` (`PageTableManager4K`). Cross-granule shared memory (`1 × 16 KiB <-> 4 × 4 KiB`) is verified in Stage `17B` and `SYS_SHM_MAP=14`.
  - **DTB Parsing (`mm/dtb.rs`):** Extracts memory banks, `/reserved-memory` (`no-map` holes: SMEM `0x8600_0000`, XBL AOP `0x85E0_0000`, Modem `0x8B00_0000`, WLAN MSA `0x9750_0000`, splash FB `0x9C00_0000..`), GICv3 regions/strides, timer interrupts, and DTBO `vdda-phy/pll-supply` + GENI/touch nodes.
  - **Physical Plan (`mm/layout.rs`):** Enforces `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB` safe cap on SM7150 (`[0x8000_0000 .. 0x9000_0000)` minus `no-map` holes), splits `32 MiB` blocks around holes, and maps `HANOIP_FB_PHYS_BASE` (`0x9C00_0000`, `32 MiB`) as `PTE_ATTR_NORMAL_NC` (`PXN | UXN`).
  - **Allocators (`frame.rs`, `heap.rs`, `slab.rs`, `asid.rs`):** `16 KiB` bitmap frame allocator, `1 MiB` coalescing heap shifted cleanly to higher-half, sub-page slab allocator (`SlabCache`), and generation-aware `ASID_ALLOCATOR`.
  - **Pressure & OOM (`pressure.rs`, `oom.rs`):** Multi-tier pressure classification + deterministic OOM victim selection with OS daemon immunity (`Stages 90..93` on QEMU).
- **Planned / Limitation:** Full `6 GiB` DRAM utilization on `hanoip` beyond the `256 MiB` bootstrap window; demand-paged CoW faults & swap (`Stage 92` architectural spike only).

---

## 4. Scheduling (`kernel/src/task/`, `kernel/src/smp/`)

- **Implemented:**
  - Priority preemptive scheduler (`Scheduler` in `task/scheduler.rs`, `ProcessManager` in `task/manager.rs`) with `Priority` classes and `SchedHint` (`SYS_SCHED_HINT=4`, bounded hints for AIS `SP-47` that never starve real-time queues).
  - Preemptive EL0 context switching and child reaping (`SYS_SPAWN=11`, `SYS_WAITPID=10`) validated in `Stages 22..24` and multi-daemon `Stage 155` on QEMU.
  - Per-CPU run queues (`smp/runqueue.rs`), CPU topology & PSCI secondary core bring-up (`smp/core.rs`), and GIC SGI IPIs (`smp/ipi.rs`) exercised in `Stages 84..89` on QEMU (`-smp 4`).
- **Hardware Gap:** Physical Moto G60 (`hanoip`) currently runs **single-core (Kryo Core 0)**; SMP PSCI secondary core wake-up on SM7150 (`SP-73`+) is not enabled yet.

---

## 5. Interrupt Handling (`kernel/src/interrupts/`, `kernel/src/drivers/{gicv2,gicv3,timer}.rs`)

- **Implemented:**
  - `arch/aarch64/mod.rs` vector handlers -> `interrupts::handle_irq_dispatch` with IRQ-safe spinlocks (`CriticalSectionGuard`, `without_interrupts`).
  - **QEMU `virt`:** `GicV2` (`drivers/gicv2.rs`) + `ARM Generic Physical Timer` (`drivers/timer.rs`, `100 Hz`) — 20/20 cold boots verified.
  - **Moto G60 `hanoip`:** `drivers/gicv3.rs` performs DTB GICR stride validation, read-only `PIDR2`/affinity preflight, activates `GICD_CTLR` NS Group 1 safely without disturbing bootloader Group 0 secure routes, probes timer PPI via `ISPENDR0`, and arms **`PPI=18` (`INTID 18`) `100 Hz` timer** (`SP-71CD`). Also provides lock-free `MAX_SPI_HANDLERS = 32` SPI routing registry (`register_spi_handler`).
- **Known Limitations:** `hanoip` currently relies heavily on polled I/O loops alongside timer ticks in `hanoip_display.rs` (`SP-78/79` uses GPIO9 polling + SE6 SPI for frozen `ILI7807S` stability rather than interrupt-driven SPI IRQ).

---

## 6. Hardware Abstraction (`kernel/src/hal/`, `kernel/src/driver_framework/`)

- **Implemented:**
  - `hal/traits.rs`: Core traits `RegisterAccess`, `IrqController`, `DmaAllocator`, `ClockResetController`, `PowerController`, `HalDevice` (`REQ-HAL-101`).
  - `hal/mod.rs`: `HalManager::run_conformance_suite()` (`Stage 100..101`, `REQ-HAL-104`).
  - `driver_framework/`: Capability-mediated `DeviceManager`, `IrqBroker`, `DmaBroker`, `DriverMessage` IPC protocol, and reference VirtIO drivers (`virtio_blk`, `virtio_net`, `framebuffer`, `input`) verified on QEMU `Stages 72..83`.
  - `hal/platform/`: `qemu_virt.rs` (QEMU backend) and `hanoip` platform modules (`hanoip.rs`, `hanoip_resources.rs`, `hanoip_probes.rs`, `hanoip_subsystems.rs`, `hanoip_subsystems_hw.rs`).
- **Drift / Limitation (`REQ-HAL-102/103`):** While `driver_framework` models user-mode IPC drivers on QEMU, `hanoip` Silicon drivers (`ufs_hanoip.rs`, `spmi.rs`, `qcom_ipc.rs`, `wcn3990_*`, `usb_dwc3.rs`, `hanoip_display.rs`) operate directly in kernel HAL/drivers (`EL1`), and `MATRIX-HW-001` (`hanoip_subsystems.rs`) still lists `SP-80..95` as `UnavailableNoDriver` despite newer committed/uncommitted drivers.

---

## 7. Device Drivers (`kernel/src/drivers/`, `kernel/src/hal/platform/`)

| Driver / Module | Implementation Status | Target Hardware Interface | Validation Status |
|---|---|---|---|
| `pl011.rs` / `gicv2.rs` / `timer.rs` / `virtio_blk.rs` | Implemented | QEMU `virt` MMIO (`0x0900_0000`, GICv2, VirtIO-MMIO) | **Emulator Verified** (`G0..G10` + `SP-160`) |
| `gicv3.rs` & `qcom_watchdog.rs` | Implemented | SM7150 GICv3 `0x17A0_0000`, APCS WDT `0x17C1_0000` | **Physically Validated** (`SP-71CD`, `SP-73`) |
| `geni_spi.rs` & `ilitek_tddi.rs` & `touch_controller_core.rs` | Implemented | QUPv3 SE6 SPI `0x0089_0000`, GPIO 8/9 (`ILI7807S`), K58 GPIO58 | **Physically Validated** (**FROZEN** `29e34ad` Moto G60 touch) |
| `display_panel.rs` & `hanoip_display.rs` | Implemented | `simplefb` `0x9C00_0000` / `0x9D00_0000`, DSI0 `0x0AE9_4000` (RO) | **Physically Validated (SW scanout)**; DSI/WLED HW write **Unverified** |
| `ufshci.rs` & `ufs_hanoip.rs` | Implemented | SM7150 UFSHCI `0x01D8_4000`, PHY `0x01D8_7000`, ICE `0x01D9_0000` | **Physically Validated** (`SP-74/75` Slot A persistent boot `c98fa6d`) |
| `spmi.rs` & `hanoip_probes.rs` (SPMI/TSENS) | Implemented (`deeaa60`) | SPMI Arbiter v5 (`0x0C44_0000`/`0x0C60_0000`/`0x0E60_0000`), TSENS (`0x0C22_0000`) | **Host Verified** (RO probe safe); **HW Validation Partial/Pending** |
| `hanoip_pmic.rs` *(uncommitted Dec 5)* | Implemented (Uncommitted) | PM6150/PM6150L PON, SMB5 CHGR RO, ADC5 VBAT, Vibrator LDO `0x53` | **Host Verified** (2 unit tests); **Unvalidated on Moto G60** |
| `rpmh.rs` & `qcom_ipc.rs` | Implemented (`d94cd4e`, `72d24a6`) | `apps_rsc` `0x1822_0000`, `cmd_db` `0x0C3F_000C`, SMEM `0x8600_0000`, TCSR/APCS, SMP2P/GLINK/QRTR/QMI/PIL | **Host Verified** (14 unit tests); **HW Validation Partial/Unproven** |
| `wcn3990_wifi.rs`, `wifi_net.rs`, `hanoip_wireless.rs` | Implemented (`954abe4..72d24a6`) | **ICNSS/SNOC** `0x1880_0000` + CE `0x18A4_0000` (NOT PCIe!) + WPA2/DHCP/DNS | **Host Verified** (19+ unit tests); **HW Validation Unproven** |
| `wcn3990_bt.rs` & `geni_uart.rs` | Implemented (`954abe4`, `7f04520`) | QUPv3 SE3 HSUART (`0x0088_C000`), IBS/H4/TLV/NVM | **Host Verified** (12 unit tests); **HW Validation Unproven** |
| `usb_dwc3.rs` *(uncommitted Dec 5)* | Implemented (Uncommitted) | DWC3 `0x0A60_0000`, QUSB2 PHY `0x088E_2000`, QSCRATCH `0x0A6F_8800`, CDC-ACM gadget | **Host Verified** (2 unit tests); **HW Validation Pending** |
| `geni_i2c.rs` & `sdhci_hanoip.rs` & `hanoip_subsystems_hw.rs` *(uncommitted Dec 5)* | Implemented (Uncommitted) | I2C0..2 (`0x0088_8000` AW882xx, `0x00A8_4000`, `0x00A8_C000` FSA4480), SDHCI2 `0x0880_4000`, Camera/Audio/Sensor probes | **Host Verified** (3 unit tests); **HW Validation Pending** |
| Camera ISP/Sensors, LPASS Audio DSP, Cellular Voice/SMS | **Not Implemented** | `qcom,lpass` `0x6240_0000`, CAM CC/CCI `0x0AC4_8000` (probe-only stubs), Hexagon CDSP out of scope (`N-01`) | **Planned / Out of Scope** |

---

## 8. Storage (`kernel/src/drivers/{ufshci,ufs_queue_lifecycle,virtio_blk}.rs`, `hal/platform/ufs_hanoip.rs`)

- **Implemented:**
  - `ufshci.rs` (`3,490 L`) + `ufs_queue_lifecycle.rs` (`1,183 L`): UFSHCI `2.1` spec driver with compile-time `SealedExclusiveHandoff` / `MmioBusCap` / `UfsOwnershipCapability` enforcing fail-closed queue handoff, `UTRLCNR` gating, descriptor zeroing, and partition-scoped RW bounds.
  - `ufs_hanoip.rs` (`2,031 L`): SM7150 DTBO `vdda-phy`/`vdda-pll` validation, `16 KiB` no-map DMA bounds, GPT parser, and **strict GPT partition write allowlist** (`indos_persist`, `kpan`, `last_parti*`) blocking arbitrary raw disk writes (`Rule N-06`).
  - `virtio_blk.rs`: QEMU `virt` VirtIO-MMIO block driver (`4 KiB` sectors).
- **Physically Validated (`hanoip`):** **Slot A Persistent Boot (`SP-74`/`SP-75`) CLOSED (`2026-11-30`, commit `c98fa6d`)** across reboot (`Boot #1 -> Boot #2`) using `indos_persist`/`kpan`/`last_parti*`. Also validated across QEMU shutdown/reboot via `ci/verify_persistent_qemu.py` (`Stage 160`).
- **Uncommitted / New:** `sdhci_hanoip.rs` adds read-only SDHCI2 (`0x0880_4000`) card-presence probing (unvalidated on silicon).

---

## 9. Filesystems (`kernel/src/vfs/`, `kernel/src/fs/`)

- **Implemented:**
  - `vfs/`: Capability-checked `Vfs` (`FileDescriptor` rights verification), `MountTable`, `PathResolver`, `Vnode` (`Stages 62..65`).
  - `fs/tmpfs.rs`: In-memory temporary filesystem (`Stage 66`).
  - `fs/indfs.rs` + `fs/journal.rs` + `fs/fsck.rs` + `fs/crc32.rs`: Native WAL filesystem with CRC32C (`slicing4` / Castagnoli) superblocks, inodes, atomic journal commit/checkpoint, and deterministic crash recovery (`Stages 67..71` + power-cut fuzzing on `MEM_BLOCK_DEVICE`/`CRASH_BLOCK_DEVICE`).
  - `fs/persist.rs`: Unified persistence orchestrator abstracting `UFS_HANOIP_PERSIST_DEVICE` (`hanoip`) vs `VIRTIO_BLK_DEVICE` (QEMU) to persist `bootmeta.db`, `settings.db`, `calendar.db`, `notes.db`, `contacts.db`, `netcfg.db`.
  - `fs/vfat_ro.rs` & `fs/ext4_ro.rs`: Read-only FAT32 & EXT4 readers used purely to extract stock Motorola BT/WLAN/Modem firmware (`btfw`, `nvm`, `.mdt`/ELF32 segments) from `vendor_boot`/device partitions without GPL taint (`Rule N-01`).
- **Physically Validated (`hanoip`):** `IndFS` + `persist.rs` Slot A round-trip across cold reboot on Moto G60 (`c98fa6d`). `ext4_ro.rs` is uncommitted / host-tested (`1` unit test).

---

## 10. System Services (`userspace/`)

- **Implemented (`QEMU EL0` & Host):**
  - `userspace/init/` (`initd`): Topological manifest service graph, exponential backoff restart, cold-boot/endurance/hw-matrix models.
  - `userspace/libindus/`: Userspace runtime (`alloc`, `collections`, capability-attenuated IPC helpers, frozen `el0_abi.rs`).
  - `userspace/devmgr/`: Capability handout & hotplug bus (`virtio` plug/unplug revocation).
  - `userspace/logd/`: Unified structured log bus, redaction filters, `WhyEngine`.
  - `userspace/store/`: Integrity-protected settings/consent store + A/B update rollback logic.
  - `userspace/net/`: Socket capability model, IPv4/TCP/UDP/DHCP/DNS, firewall, A/B update, `ceremony.rs` threshold signing, `leak sentinel` (`DEF-004` `rustls` posture planned/modeled; no external TLS crate linked yet).
  - `userspace/shell/` & `userspace/edit/` & `userspace/testsuite/`: IPC-pipelined CLI shell, minimal text editor (`SP-38`), and EL0 acceptance journey runner.
- **Limitation:** Compiled into standalone `INDBIN` images by `tools/build_el0_userspace.py` and executed in **QEMU Stages `152..155`**. Not yet launched as EL0 daemons on physical Moto G60 hardware (`DEBT-05`).

---

## 11. IPC (`kernel/src/ipc/`, `kernel/src/syscall/`, `kernel/src/drivers/qcom_ipc.rs`)

- **Microkernel IPC (Implemented & QEMU Verified):**
  - `ipc/endpoint.rs`: Synchronous rendezvous `IpcEndpoint`, `EndpointRegistry`, capability rights transfer, and `CapFastCache` invalidation on revoke.
  - `ipc/notification.rs`: Asynchronous bitwise `NotificationObject` wait/signal.
  - `userspace/libindus/src/el0_abi.rs` <-> `kernel/src/syscall/mod.rs`: Frozen 16-syscall ABI (`0..15`: `YIELD`, `WRITE`, `EXIT`, `GETPID`, `SCHED_HINT`, `CAP_MINT`, `CAP_REVOKE`, `IPC_SEND`, `IPC_RECV`, `IPC_CALL`, `WAITPID`, `SPAWN`, `FB_INFO`, `TOUCH_POLL`, `SHM_MAP`, `TIME_GET`).
- **SoC Heterogeneous IPC (`hanoip`, Implemented / HW Unvalidated):**
  - `drivers/qcom_ipc.rs` (`5,716 L`, `13` tests): Clean-room SM7150 **SMEM** (`0x8600_0000`), TCSR hardware mutex (`0x01F4_0000`), APCS IPC doorbell (`0x17C0_0000`), **SMP2P**, **GLINK** SMEM FIFOs, **QRTR** service routing, **QMI WLFW/DMS/UIM** codecs, and **TZ PAS** PIL loader (`0x8B00_0000` modem carveout).
  - **Gap:** QCOM IPC is host-loopback verified (`13` unit tests); full physical ADSP/MPSS/WCN3990 handshake on Moto G60 requires hardware trace confirmation.

---

## 12. Security Boundaries (`kernel/src/{capability,object,policy,audit,consent,redteam,formal_models}.rs`)

- **Implemented (`REQ-SEC-001` TCB, Verified Host + QEMU `Stages 25..61` & `156`):**
  - **Zero Ambient Authority (`Rule N-04`):** `CapTable`, `CapNamespace`, generation-checked handles (`anti-ABA`), monotonic rights attenuation (`can_attenuate_to`), recursive tree revocation, `KObjectTable` refcounting. Statically enforced by `ci/check_zero_ambient_authority.py`.
  - **ENF Policy Engine (`policy/`):** Declarative default-deny rules (`PolicyEngine`), version-pinned deterministic evaluation (`evaluate_at_version`), priority/precedence rules.
  - **Cryptographic Audit Log (`audit/`):** In-kernel pure-Rust SHA-256 (`audit/sha256.rs`), hash-chained append-only ring with reserved emergency capacity + tamper/truncation sealing (`Stages 49..51`).
  - **Consent Broker (`consent/`):** One-time scoped tokens, monotonic high-water clock regression detection (`REQ-SEC`), `IsolatedSurface` (`PlaneId::HardwareIsolated`), and **`consent/ui_bridge.rs`** (`KERNEL_UI_SECURITY_HOOKS`, remediating `DEBT-03`) enforcing lock order `CONSENT_BROKER -> POLICY_ENGINE -> AUDIT_LOG`.
  - **Formal Models (`formal_models.rs`, `tools/verify_g10_models.rs`):** Exhaustive depth-6 capability lattice (`SP-116`), 14-node/9-edge Kahn spinlock DAG acyclicity (`SP-117`), and 128-entry audit reserve/seal model (`SP-118`).
- **Blocked / Planned (`G10`):** External third-party security audit (`SP-119`), multi-week red-team campaign (`SP-120`), and CI proof-assistant theorems (`SP-116..118` full external proofs) are **NOT STARTED / BLOCKED**.

---

## 13. Graphics and Display (`hanoip_display.rs`, `display_panel.rs`, `kernel/src/ui/`, `userspace/ux/`)

- **Implemented:**
  - **CPU Software Scanout on `simplefb` (`PEN-004` current path):** Renders `1080 × 2460` `32 bpp` ARGB (`0xAARRGGBB`) directly into `0x9C00_0000` (primary) and `0x9D00_0000` (secondary) mapped `PTE_ATTR_NORMAL_NC`, zero heap allocation during frame render (`INV-COMP-002` enforced by `ci/check_perf_budget.py`), bounded punch-hole (`x=460..620, y=0..64`), dirty-rect scanline fills (`FRAMEBUFFER_COMPATIBILITY_REPORT.md`).
  - **Official Boot & Theme Identity (`CR-UX-002`, Dec 5 uncommitted):** `MidnightZero` palette + Five-Act *"From Zero to Infinity"* sparse-RLE logo/wordmark animation (`365,336 B` `.rodata`, `boot_animation.rs`, `logo.rs`, `logo_data.rs`, `font_data.rs`).
  - **EL0 Compositor (`userspace/ux/src/{compositor,compositor_opt}.rs`):** Damage tracking, swapchain, `uxd` (`SYS_FB_INFO`/`SYS_SHM_MAP`), exercised on host (`132` tests) & QEMU (`Stage 155`). Note QEMU `virt` runs headless PL011 with `phys_base = 0` (no VirtIO-GPU framebuffer).
- **Planned / Unverified:**
  - **Backlight Control (`MOTO_G60_BACKLIGHT_SPEC.md`, `display_panel.rs`):** Packet encoders (`build_dsi_dcs_51_packet`, `build_msm_dsi_short_write_dma`) & DTB classifier implemented, plus `Settings` UI slider (`SP-76` commit `9c311ce`); physical PM6150L WLED / DSI0 DCS write **unverified on silicon**.
  - **Adreno 618 GPU / Hardware HWC (`PEN-004`):** Planned/open (`PEN-004`); no Adreno KGSL/FD driver exists.

---

## 14. Input Subsystem (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `syscall/mod.rs`, `ui/shell/input.rs`)

- **Implemented & Physically Validated (`29e34ad` FROZEN BASELINE):**
  - QUPv3 SE6 SPI (`0x0089_0000`) + TLMM North GPIO 8 (Reset), GPIO 9 (INT dual-edge `0x7F` active-low, `0x0390_9008`), GPIOs 59–61 (SPI), plus K58 GPIO 58 (`0x0353_A000`) & Vol-Up GPIO 89 (`0x0395_9000`).
  - `ilitek_tddi.rs`: Loads converted `90,624 B` 3-block IRAM firmware (`FW_ILITEK_TDDI_TM_BLOCKED.bin`, `tools/convert_fw.rs`, Tag `0xB0`), DMA1 CRC32-MPEG2 verify (`0xFEA9_BCBD`), live AP coordinate polling -> `touch_controller_core.rs` ring buffer (`32` slots) -> `UX_INPUT_QUEUE` (`SYS_TOUCH_POLL=13` in EL0) or `hanoip_display.rs` (`handle_pointer_input` in EL1).
  - Strictly enforces provenance: hardware touch (`0x10`/`0x11`) separated from `#[cfg(test)]` `SIMULATED_TOUCH_ID` (`0x51`).
- **Preservation Rule:** Frozen `29e34ad` operational touch behavior on Moto G60 is accepted; do not reopen without reproducible failure evidence.

---

## 15. Networking (`wcn3990_wifi.rs`, `wifi_net.rs`, `hanoip_wireless.rs`, `userspace/net/`)

- **Implemented (`72d24a6`, Hardware Validation Pending):**
  - **WCN3990 SNOC/ICNSS Wi-Fi (`wcn3990_wifi.rs`):** Implements Qualcomm **ICNSS/SNOC** (`0x1880_0000`) + Copy Engine CE0..CE11 (`0x18A4_0000`) + HTC/WMI framing + 802.11 scan/auth/assoc state machine, orchestrated via `rpmh.rs` (`apps_rsc 0x1822_0000` + `cmd_db`) and `qcom_ipc.rs` (`QMI WLFW`, TZ PAS PIL, `MSA 0x9750_0000`). **Critically: SM7150 WCN3990 is integrated SoC/SNOC, NOT PCIe.**
  - **In-Kernel L2/L3 Data Plane (`wifi_net.rs`, 15 tests):** Clean-room PBKDF2-HMAC-SHA1, AES-128 key unwrap, WPA2-PSK 4-way EAPOL handshake (zeroizing keys on error/timeout/disconnect), LLC/SNAP, ARP, IPv4, UDP, DHCP client, DNS client.
  - **Userspace Network Stack (`userspace/net/`, 6 tests):** EL0-modeled sockets (`TCP`, `UDP`, `IPv4`, `DHCP`, `DNS`, `firewall`, `ab_update`, `ceremony`, `leak_sentinel`) compiled for host/QEMU (`Stage 155`).
- **Planned / Unvalidated:** End-to-end association & internet traffic on physical Moto G60 WCN3990; linking an external audited `rustls` (`DEF-004`/`DEC-004`) inside non-TCB `userspace/net` (`DEBT` / Bible gap); cellular data (`WWAN`) is **not implemented**.

---

## 16. Bluetooth (`wcn3990_bt.rs`, `geni_uart.rs`, `hanoip_wireless.rs`, `ui/connectivity.rs`)

- **Implemented (`954abe4..72d24a6`, Hardware Validation Pending):**
  - QUPv3 **SE3 GENI HSUART** (`0x0088_C000`, GCC DFSR baud rate selection) + **WCN3990 Bluetooth** H4/IBS (`0xFD/0xFC/0xFE`) sleep/wake protocol, EDL TLV firmware & NVM patch upload (from `vfat_ro.rs` / `ext4_ro.rs`), non-blocking HCI reset/scan/BLE adv/connect state machine (`10` unit tests in `wcn3990_bt.rs`, `2` in `geni_uart.rs`).
  - Integrated into `hanoip_wireless.rs` coordinator and `ui/connectivity.rs` (Sprint 11 UI).
- **Planned / Unvalidated:** Live HCI reset/firmware load/inquiry on physical Moto G60 silicon; A2DP/HFP/GATT audio profiles (`SP-87`/`SP-91`) are not implemented end-to-end yet.

---

## 17. Native Application Framework (`kernel/src/ui/` & `userspace/ux/`)

- **Live Implemented Stack (`kernel/src/ui/`, EL1 on `hanoip` + host `emulator_ui_test`):**
  - Modular shell (`ui/shell.rs` + 10 submodules under `ui/shell/`): Home Bento/Grid, Status Bar, Navigation Bar / Directional Gestures, Quick Settings & Control Center Shade, Notification Center, Lock Screen, App Switcher (`app_runtime.rs` `Recents` & `WhyExplorer`), Global Search, Settings (`settings_store.rs`), and A11y semantic tree + magnifier (`a11y.rs`).
  - **Working Native Apps (Backed by Real Logic & `persist.rs` `IndFS`):** `clock.rs` (`SP-119`), `calculator.rs` (`SP-143`), `calendar.rs` (`SP-158`), `contacts.rs` (`SP-139` + `.vcf` import/export), `connectivity.rs` (`SP-86/87` Wi-Fi/BT settings/diagnostics), plus `Notes` scratchpad (`app_runtime.rs`).
- **EL0 & Phase 11 Stack (`userspace/ux/`, `15,115 L`, `132` host tests):**
  - `uxd` (`userspace/ux/src/main.rs`) runs in **EL0 QEMU** (`Stage 155`), using `app_framework`, `app_framework_ext`, `compositor`, `lock_screen`, `quick_settings`, `notification_center`, `recents`, `clipboard`, `intent_registry`, `share_sheet`, `global_search`.
  - Contains **7 unlinked/draft Phase 11 application model modules** (`messages_{core,mms,search,suraksha}.rs`, `phone_{audio,call,mgmt}.rs`) with zero cellular/SMS/ril hardware backend.
- **Deferred Apps (`Bible §8.18.1` & `Appendix D`):** Web Browser (`PEN-APP-008` resolved to WebKit+NEON in Bible, **not implemented**), Camera, Gallery, Music, Weather, Recorder, plus Tier 3 deferred (Maps, Banking/UPI per `PEN-013`, Email, Store).

---

## 18. AI Subsystem (`userspace/ais/`)

- **Implemented (`Host Verified` + `QEMU Stage 155`/`SP-41..50` + `SP-96` NEON):**
  - `19` Rust modules (`2,510 L`): `sandbox.rs` (signed model loader, budget caps, kill switch), `intent.rs` (typed proposal schemas, zero direct authority), `policy.rs`, `consent.rs`, `memory.rs` (zeroizable personal memory), `explain.rs` (`Why?` causal provenance), `feedback.rs` (`SP-47` bounded scheduler/mem/power hints), `sentinel.rs` (anomaly baseline), `quality.rs` (200-intent harness model), `redteam.rs`, `thermal_governor.rs`, and `arm64_runtime.rs` (`SP-96` scalar-vs-NEON dot/matmul kernel parity).
  - Strictly enforces **`AIS-ENF` architectural firewall** (`REQ-AI-001..005`, `Rule N-04/N-05`): AIS never executes privileged mutations or UI bypasses directly (`DEBT-03` remediated in `consent/ui_bridge.rs`).
- **Open / Planned:** Selection and integration of real open-weights LLM/VLM/ASR GGUF/weights (`PEN-008a/b/c`, `PEN-009`), full live `IndHardwareProfile` daemon (`REQ-AI-112`), and physical Moto G60 sustained-inference thermal benchmark (`SP-96..103`).

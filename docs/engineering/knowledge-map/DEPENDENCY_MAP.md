# Ind OS Dependency & Integration Map

- **Purpose:** Maps module dependencies across `/Users/dhan/IndOS`, explicitly distinguishing **mechanically discovered** Rust `mod`/`use`/`#[path]` import edges from **verified architectural & runtime boundaries**, spinlock ordering invariants, and high-fan-in blast-radius components.
- **Scope:** Cross-cutting relationships inside `kernel/src/`, between `kernel` and `userspace/` crates, and across `tools/`/`ci/`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — CANONICAL DEPENDENCY & BLAST-RADIUS REFERENCE`
- **Related Documents:**
  - [ARCHITECTURE_MAP.md](ARCHITECTURE_MAP.md)
  - [REPOSITORY_MIND_MAP.md](REPOSITORY_MIND_MAP.md)
  - [MODULE_REGISTRY.md](MODULE_REGISTRY.md)
  - [architecture_inventory.py](../../../tools/engineering/architecture_inventory.py)
  - [formal_models.rs](../../../kernel/src/formal_models.rs)

---

## 1. Mechanically Discovered Dependency Hubs (`architecture_inventory.py`)

Extracted directly from Rust `mod` declarations, `use crate::...` / `use super::...` statements, and `tools/*.rs` `#[path]` mounts (`174` kernel files with outbound deps, `201` tracked consumer targets, `6` host harness mounts):

### Highest Fan-In Kernel Modules (Largest Refactoring Blast Radius)

| Consumers | Module Path | Primary Consumer Clusters | Why Impact Is High |
|---|---|---|---|
| `47` | [kernel/src/sync/mod.rs](../../../kernel/src/sync/mod.rs) | `capability`, `policy`, `audit`, `consent`, `fs`, `hal`, `drivers`, `services`, `mm`, `task`, `ipc` | IRQ-safe `Spinlock` primitive used kernel-wide; governed by `SP-117` lock DAG. |
| `33` | [kernel/src/mm/mod.rs](../../../kernel/src/mm/mod.rs) | `drivers/*`, `hal/platform/*`, `panic`, `userspace/runtime`, `loader` | Exports `PHYS_DIRECT_MAP`, `HARDWARE_INVENTORY`, `HEAP`, `FRAME_ALLOCATOR`. |
| `28` | [kernel/src/task/mod.rs](../../../kernel/src/task/mod.rs) | `arch`, `audit`, `capability`, `consent`, `driver_framework`, `ipc`, `object`, `policy`, `smp`, `syscall` | Task/PID types shared across security spine and syscalls. |
| `28` | [kernel/src/ui/app_runtime.rs](../../../kernel/src/ui/app_runtime.rs) | `ui/*` apps, `ui/shell/*`, `fs/persist`, `services/camera` | `AppSlot`, `AppRuntimeEngine`, Notes persistence shared across all apps. |
| `24` | [kernel/src/ui/settings_store.rs](../../../kernel/src/ui/settings_store.rs) | `consent/ui_bridge`, `fs/persist`, `hanoip_display`, `services/*`, `ui/shell/*` | Persistent configuration, audio policy, and `ConsentScope` contracts. |
| `24` | [kernel/src/ui/tokens.rs](../../../kernel/src/ui/tokens.rs) | All `ui/*` rendering, components, fonts, and `ui/shell/*` | `MidnightZero` palettes, display geometry (`1080×2460`), typography, punch-hole constants. |
| `18` | [kernel/src/capability/rights.rs](../../../kernel/src/capability/rights.rs) | `audit`, `capability`, `consent`, `ipc`, `policy`, `redteam`, `syscall`, `vfs` | Core `CapRights` bitmask & attenuation invariant (`SP-116`). |
| `17` | [kernel/src/mm/page_table.rs](../../../kernel/src/mm/page_table.rs) | `drivers/{gicv3,qcom_ipc,rpmh}`, `hal/platform/{geni_spi,touch_controller_core}`, `mm/*`, `task`, `syscall` | Dual `16K`/`4K` paging, `no-map` shmem VA base, physical-to-direct-map translation. |
| `17` | [kernel/src/syscall/mod.rs](../../../kernel/src/syscall/mod.rs) | `arch`, `capability`, `ipc`, `object`, `policy`, `formal_models`, `telemetry` | Frozen EL0 syscall ABI (`0..15`) & `UX_INPUT_QUEUE`. |
| `17` | [kernel/src/ui/components.rs](../../../kernel/src/ui/components.rs) | `ui/{font,logo,boot_animation,surfaces,shell*}`, `hanoip_display`, `verification`, `tools/*` | `PixelSurface` trait and zero-heap primitives. |
| `12` | [kernel/src/hal/platform/hanoip_resources.rs](../../../kernel/src/hal/platform/hanoip_resources.rs) | `drivers/usb_dwc3`, `hal/platform/{hanoip*,geni_i2c,audio_hanoip,camera_hanoip,sdhci_hanoip}` | Shared SM7150 GPIO, clock, GDSC, and DMA ownership broker protecting frozen touch pins. |

### Notable Cross-Subsystem Mechanical Fan-Out Warning

- [kernel/src/drivers/usb_dwc3.rs](../../../kernel/src/drivers/usb_dwc3.rs) (`1,722` L) currently imports `drivers/gicv3`, `fs/{mod,persist}`, `time`, and `10+` `hal/platform/*` modules because its CDC-ACM command shell inspects live device reports. Any future refactor should separate the pure DWC3/CDC-ACM transport from the telemetry/command dispatcher.
- [kernel/src/hal/platform/hanoip_display.rs](../../../kernel/src/hal/platform/hanoip_display.rs) (`275` L facade) was decomposed in EAO-02 into `6` submodules under `kernel/src/hal/platform/hanoip_display/`: `painter.rs` (`533` L), `boot_splash.rs` (`122` L), `snapshot.rs` (`436` L), `loop_actions.rs` (`406` L), `event_loop.rs` (`1,245` L), and `legacy_shell.rs` (`1,442` L), isolating pure SW pixel rendering from system service orchestration.

---

## 2. Verified Architectural & Runtime Boundaries (`B-01` – `B-08`)

These boundaries represent enforced runtime, ABI, or security contracts that go beyond static `use` statements:

| Boundary ID | Producers / Left Side | Consumers / Right Side | Hard Invariants & Blast Radius |
|---|---|---|---|
| **`B-01` Dual-Granule MMU (`16K` / `4K`)** | `mm::{dtb, layout, frame, page_table}` | `main::transition_to_higher_half`, `loader::indbin`, `syscall::validate_user_buffer`, `rpmh` `cmd_db`, `hanoip` MMIO/FB | Kernel `TTBR1_EL1` uses `16 KiB`; user `TTBR0_EL1` uses `4 KiB`. `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB`. Violating SM7150 `/reserved-memory` (`no-map`) holes causes SError / XPU faults. |
| **`B-02` EL0 Syscall ABI (`0..15`)** | `kernel/src/syscall/mod.rs` (`SyscallTimeInfo`, `SyscallFbInfo`, `SyscallTouchEvent`) | `userspace/libindus/src/el0_abi.rs` + all `10` `userspace/*` binaries | Struct layout guarded by `el0_abi_struct_layout_exact` & `ci/verify_g8.py`. Changing any syscall ID or ABI layout breaks every EL0 binary + `tools/build_el0_userspace.py`. |
| **`B-03` Security Spine & UI Bridge (`DEBT-03`)** | `capability`, `policy`, `audit`, `consent::broker` | `consent::ui_bridge` (`KERNEL_UI_SECURITY_HOOKS`) -> `ui::shell::state` -> `ui::{settings_store,notifications}` | Dependency inversion: `kernel/src/ui/` holds **zero direct imports** of security globals; mediation passes via `UiSecurityHooks` function pointers ([ui/security.rs](../../../kernel/src/ui/security.rs)). |
| **`B-04` Spinlock Hierarchy DAG (`SP-117`)** | [formal_models.rs](../../../kernel/src/formal_models.rs) (`KERNEL_LOCK_COUNT = 14`, `9` edges) | Every IRQ-safe `Spinlock` acquisition | Locks follow strict rank `u < v`, notably `CONSENT_BROKER (6) -> POLICY_ENGINE (7) -> AUDIT_LOG (8)`. Checked by `verify_spinlock_hierarchy_dag_model` and `Stage 32`. |
| **`B-05` Persistence Dual Backend** | `fs/{persist, indfs, journal, fsck}` | `drivers/virtio_blk` (QEMU) / `hal/platform/ufs_hanoip` (Moto G60) + `ui/*` DBs | Single CRC32C schema serves `VirtIO-BLK` (QEMU `Stage 160`) and `UFS_HANOIP_PERSIST_DEVICE` Slot A (`indos_persist`/`kpan`/`last_parti*`, `Rule N-06`). |
| **`B-06` Frozen Operational Touch (`29e34ad`)** | `geni_spi.rs` -> `ilitek_tddi.rs` -> `touch_controller_core.rs` | `hanoip_display.rs`, `syscall::UX_INPUT_QUEUE`, `ui/shell/input.rs` | SE6 SPI pins (`59–61`) and GPIO `8/9` are protected in `hanoip_resources.rs` & `geni_i2c.rs`. Simulated touch (`0x51`) is `#[cfg(test)]`-only and isolated from hardware finger IDs (`0x10`/`0x11`). |
| **`B-07` WCN3990 Wireless & QCOM PIL Chain** | `hanoip_resources` + `rpmh` + `qcom_ipc` + `fs/{vfat_ro, ext4_ro}` | `wcn3990_wifi`, `wifi_net`, `wcn3990_bt`, `hanoip_wireless` -> `services/{net,location,telephony,messaging}` | WCN3990 uses **ICNSS/SNOC (`0x1880_0000`) + SE3 HSUART (`0x0088_C000`) + SMEM/GLINK/QRTR/QMI + TZ PAS PIL**, NOT PCIe. |
| **`B-08` System Services <-> HAL <-> UI (`NAE`)** | `kernel/src/services/*` (`#![forbid(unsafe_code)]`) | `hal/platform/{audio,battery,camera}_hanoip`, `drivers/spmi`, `hanoip_wireless` <-> `ui/shell/*` | UI triggers shared services cleanly without raw MMIO or duplicated codecs/PDUs; hardware failure returns honest `Unavailable` states (`Rule N-02`). |

---

## 3. Circular Dependencies, Parallel Trees & Known Drift

1. **No Crate-Level Cycles (`Rule N-04` Inversion Clean):** Kernel module hierarchy remains cleanly layered (`mm -> task/ipc/capability -> consent/policy -> fs/hal -> services -> ui`), with `consent::ui_bridge` injecting hooks into `ui::security` to avoid upward `ui -> consent` dependency.
2. **Parallel UI Trees (`DEBT-01` Hardware Gap):** `kernel/src/ui/` executes in `EL1` on Moto G60 (`hanoip`), while `userspace/ux/` executes as `EL0` `uxd` on QEMU `Stage 155` and carries `7` unlinked Phase 11 drafts (`messages_*`, `phone_*`).
3. **Stale Subsystem Matrix (`hanoip_subsystems.rs`):** `HANOIP_HARDWARE_MATRIX` (`MATRIX-HW-001`) still lags `c98fa6d` Slot A UFS RW closure and newer wireless/PMIC/USB drivers. Authoritative state is tracked in [HARDWARE_MAP.md](HARDWARE_MAP.md).

---

## 4. Architectural Review Decisions for Retained Large Files (`> 2,500` Lines)

Per EAO-02 policy (review thresholds, not blind line-count caps; never split cohesive tables or fixtures):

| File | Lines | Classification | Decision & Rationale |
|---|---|---|---|
| [kernel/src/ui/logo_data.rs](../../../kernel/src/ui/logo_data.rs) | `14,633` L | Cohesive generated RLE table | **Retain intact.** Single generated bitmap/RLE pixel span table (`CR-UX-002`); splitting would add build/merge friction with zero clarity gain. |
| [tools/emulator_ui_test.rs](../../../tools/emulator_ui_test.rs) | `7,175` L | Cohesive integration test suite | **Retain intact.** Single-invocation UI integration test binary (`144` tests); submodules already organize tests (`ux01`, `ux05`, `liquid_glass`, `phase_c`). |
| [kernel/src/verification.rs](../../../kernel/src/verification.rs) | `4,095` L | Cohesive QEMU verification runner | **Retain in EAO-02; revisit in EAO-03.** Linear sequential QEMU stage runner (`Stages 04..160`). |
| [kernel/src/mm/dtb.rs](../../../kernel/src/mm/dtb.rs) | `3,514` L | Core FDT parser & SM7150 verifier | **Retain intact.** Tightly coupled FDT lexer, `no-map` validator, and `23` co-located unit tests; critical `16K`/`4K` boot correctness. |
| [kernel/src/drivers/ufshci.rs](../../../kernel/src/drivers/ufshci.rs) | `3,490` L | Cohesive HW controller protocol driver | **Retain intact.** Single UFS HCI 2.1 MMIO/UPIU protocol state machine (`c98fa6d` Slot A validated; `Rule N-06`). |
| [kernel/src/drivers/wcn3990_wifi.rs](../../../kernel/src/drivers/wcn3990_wifi.rs) | `3,004` L | Cohesive HW controller driver | **Retain intact.** Single ICNSS/SNOC + CE ring controller driver; protocol state split already occurred cleanly into `wifi_net.rs` and `hanoip_wireless/*`. |
| [kernel/src/drivers/wcn3990_bt.rs](../../../kernel/src/drivers/wcn3990_bt.rs) | `2,977` L | Cohesive HW controller driver | **Retain intact.** Single SE3 UART EDL/NVM + HCI controller state machine (`11` co-located unit tests). |
| [kernel/src/ui/font_data.rs](../../../kernel/src/ui/font_data.rs) | `2,886` L | Cohesive generated glyph table | **Retain intact.** Generated 4-bpp AA ASCII + Devanagari + Tamil font bitmap atlas. |
| [tools/quarantine/test_firmware.rs](../../../tools/quarantine/test_firmware.rs) | `2,884` L | Quarantined legacy test suite | **Retain intact.** Historical quarantined suite (`tools/quarantine/README.md`). |

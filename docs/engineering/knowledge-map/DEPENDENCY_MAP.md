# Ind OS Dependency & Integration Map

- **Purpose:** Maps direct and indirect module dependencies, critical integration boundaries, spinlock ordering invariants, high-impact blast-radius components, and architectural circularity/duplication drift.
- **Scope:** Cross-cutting relationships inside `kernel/src/`, between `kernel` and `userspace/` crates, and across `tools/`/`ci/`.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — CANONICAL DEPENDENCY & BLAST-RADIUS REFERENCE`
- **Relevant References:**
  - [ARCHITECTURE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/ARCHITECTURE_MAP.md)
  - [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md)
  - [formal_models.rs](file:///Users/dhan/IndOS/kernel/src/formal_models.rs)

---

## 1. Macro Layer Dependencies (Boot, Kernel, HAL, Storage, UI, Userspace)

```mermaid
flowchart TD
    Boot["arch/aarch64/boot.s + main.rs"] --> MM["mm (dtb, layout, frame, heap, page_table 16K/4K)"]
    Boot --> IRQ["interrupts + drivers/{gicv2, gicv3, timer}"]
    Boot --> Verif["verification.rs (QEMU Stages 04..160)"]
    Boot --> HanoipLoop["hal/platform/hanoip_display.rs (hanoip EL1 interactive loop)"]

    Verif --> SecSpine["Security Spine: capability + object + policy + audit + consent"]
    SecSpine --> UIBridge["consent/ui_bridge.rs (KERNEL_UI_SECURITY_HOOKS)"]
    Verif --> TaskIPC["task + smp + ipc + loader/indbin + syscall"]
    Verif --> Runtime["userspace/runtime.rs (EL0 initd, devmgr, logd, uxd, testsuite)"]

    TaskIPC --> SyscallABI["syscall/mod.rs (0..15) <-> userspace/libindus/el0_abi.rs"]
    SyscallABI --> Userspace["userspace/{init, devmgr, logd, store, net, ais, ux, shell, edit}"]

    Verif --> FS["vfs + fs/{tmpfs, indfs, journal, fsck, persist}"]
    FS --> VirtioBlk["drivers/virtio_blk.rs (QEMU)"]

    HanoipLoop --> KernelUI["kernel/src/ui/{shell/, tokens, a11y, clock, calc, cal, contacts, conn, settings_store}"]
    KernelUI --> UIBridge
    HanoipLoop --> PersHanoip["fs/persist.rs -> hal/platform/ufs_hanoip.rs -> drivers/ufshci.rs"]
    HanoipLoop --> Touch["touch_controller_core.rs -> ilitek_tddi.rs -> geni_spi.rs"]
    HanoipLoop --> Probes["hanoip_probes.rs + hanoip_pmic.rs + hanoip_subsystems_hw.rs"]
    Probes --> HwBuses["drivers/{spmi, rpmh, qcom_ipc, usb_dwc3} + geni_i2c + sdhci_hanoip"]
    HanoipLoop --> Wireless["hanoip_wireless.rs -> wcn3990_wifi + wifi_net + wcn3990_bt + geni_uart"]
    Wireless --> QcomBase["qcom_ipc + rpmh + fs/{vfat_ro, ext4_ro} + ufs_hanoip"]
```

---

## 2. Critical Integration Boundaries

| Boundary | Producers / Left Side | Consumers / Right Side | Hard Invariants & Blast Radius |
|---|---|---|---|
| **1. Dual-Granule MMU (`16K` / `4K`)** | `mm::dtb`, `mm::layout`, `mm::frame`, `mm::page_table` | `transition_to_higher_half`, `loader::indbin`, `syscall::validate_user_buffer`, `SYS_SHM_MAP`, `rpmh` no-map cmd_db, `hanoip` MMIO/FB apertures | Kernel `TTBR1_EL1` uses `16 KiB`; user `TTBR0_EL1` uses `4 KiB`. `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB`. Any mistake violating SM7150 `/reserved-memory` (`no-map`) holes causes SError / XPU faults! Shared memory (`1 × 16K <-> 4 × 4K`) and MMIO apertures (`PAGE_SIZE_16K` alignment) affect both QEMU (`Stages 16..17C`) and Moto G60 `mmudiag`. |
| **2. EL0 Syscall ABI (`0..15`)** | `kernel/src/syscall/mod.rs` (`SyscallTimeInfo`, `SyscallFbInfo`, `SyscallTouchEvent`) | `userspace/libindus/src/el0_abi.rs` + all `userspace/*` crates | Struct sizes/offsets are verified by `el0_abi_struct_layout_exact` & `ci/verify_g8.py`. Changing any syscall ID (`0..15`) or ABI layout breaks **all 11 userspace binaries** plus `tools/build_el0_userspace.py` / `Stage 152..155`. |
| **3. Security Spine & UI Bridge (`DEBT-03`)** | `capability`, `policy`, `audit`, `consent::broker` | `consent::ui_bridge` (`KERNEL_UI_SECURITY_HOOKS`) -> `ui::shell::state` -> `ui::settings_store` / `ui::notifications` | `kernel/src/ui/` contains **zero direct imports** of kernel security globals—mediation passes strictly through `UiSecurityHooks` ([ui/security.rs](file:///Users/dhan/IndOS/kernel/src/ui/security.rs)). `ConsentBroker` enforces monotonic clock checks and `AuditLog` emergency reserve checks before committing policy changes (`tools/security_spine_ui_test.rs`). |
| **4. Spinlock Hierarchy (`SP-117`)** | `formal_models.rs` (`KERNEL_LOCK_COUNT = 14`, `KERNEL_LOCK_EDGES` = 9 edges) | Every IRQ-safe `Spinlock` acquisition in kernel | Locks must follow rank `u < v`. Explicitly anchored edge chain: `CONSENT_BROKER (6) -> POLICY_ENGINE (7) -> AUDIT_LOG (8)`. Violating rank creates deadlock caught by `verify_spinlock_hierarchy_dag_model` and `Stage 32`. |
| **5. Persistence Dual Backend** | `kernel/src/fs/persist.rs`, `fs::indfs`, `fs::journal`, `fs::fsck` | `ui::{settings_store, calendar, contacts, connectivity, app_runtime}` | Single serialization schema (`bootmeta`, `settings`, `calendar`, `notes`, `contacts`, `netcfg`, CRC32C-protected) targets **`VIRTIO_BLK_DEVICE`** on QEMU and **`UFS_HANOIP_PERSIST_DEVICE`** on `hanoip`. Changing block layouts affects both `ci/verify_persistent_qemu.py` (`Stage 160`) and physical Slot A `indos_persist` data on Moto G60! |
| **6. Hardware Touch Isolation (`29e34ad`)** | `geni_spi.rs` -> `ilitek_tddi.rs` -> `touch_controller_core.rs` | `hanoip_display.rs`, `syscall::UX_INPUT_QUEUE`, `ui/shell/input.rs` | GPIO 8/9 and QUPv3 SE6 pins (`59, 60, 61`) are **hardware-protected** inside `hanoip_resources.rs` (`gpio_ownership_protects_touch_and_keys`) and `geni_i2c.rs` (`geni_i2c_buses_never_touch_touchscreen_or_uart_pins`). Simulated events (`0x51`) are `#[cfg(test)]`-gated and strictly isolated from real finger IDs (`0x10`/`0x11`). |
| **7. WCN3990 Wireless & QCOM PIL Dependency Chain** | `hanoip_resources` + `rpmh` + `qcom_ipc` (SMEM/GLINK/QRTR/QMI/PIL) + `fs::{vfat_ro, ext4_ro}` | `wcn3990_wifi.rs` + `wifi_net.rs` + `wcn3990_bt.rs` + `hanoip_wireless.rs` -> `ui/connectivity.rs` | WCN3990 depends on **RPMh shared radio rails (`cmd_db`)**, **SMEM/GLINK/QRTR/QMI WLFW**, **TZ PAS modem/WLAN MSA (`0x9750_0000`)**, **SE3 HSUART (`geni_uart.rs`)**, and **read-only FAT32/EXT4 firmware extraction from UFS** (`btfw`/`nvm`/`modem`). Modifying any link affects both Wi-Fi and BT bring-up! |
| **8. `simplefb` Uncached FB & Zero-Heap Render Path** | `mm::layout` (`0x9C00_0000`, `NORMAL_NC`), `hanoip_display`, `ui/components`, `ui/logo*`, `ui/font*` | `ui/shell/*`, `ui/boot_animation`, `tools/emulator_ui_test.rs`, `ci/check_perf_budget.py` | Because `NORMAL_NC` bypasses L1/L2 D-cache, UI renderers use **write-only scanline fills** with zero FB reads and **strictly `0 B` heap allocations** in render paths (`INV-COMP-002`). |

---

## 3. High-Impact Blast Radius Watchlist *(Never Edit Casually)*

Modifying any file below can regress **3+ subsystems** simultaneously:
1. [kernel/src/mm/page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs) & [kernel/src/mm/layout.rs](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs) — Breaks kernel boot, `no-map` XPU isolation, framebuffer, UFS DMA, RPMh/SMEM shmem, or EL0 `TTBR0`.
2. [kernel/src/mm/dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs) — Breaks memory banks, GICv3, timer PPIs, DTBO supplies, and GENI/WCN discovery (`23` unit tests depend on exact behavior).
3. [kernel/src/hal/platform/hanoip_resources.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_resources.rs) *(uncommitted Dec 5)* — Shared GPIO, clock, power, and DMA ownership broker for USB DWC3, GENI I2C, SDHCI2, PMIC, Audio/Camera probes, and WCN3990.
4. [kernel/src/drivers/ufshci.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs) & [kernel/src/hal/platform/ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs) — Storage safety boundary protecting the physical Moto G60 UFS GPT partitions (`Rule N-06`).
5. [kernel/src/syscall/mod.rs](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs) & [userspace/libindus/src/el0_abi.rs](file:///Users/dhan/IndOS/userspace/libindus/src/el0_abi.rs) — Single ABI contract between IndK and all 11 EL0 crates.
6. [kernel/src/ui/shell/state.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/state.rs) & [kernel/src/ui/settings_store.rs](file:///Users/dhan/IndOS/kernel/src/ui/settings_store.rs) — Touches every UI renderer, `persist.rs`, `consent/ui_bridge.rs`, and `59 + 5` host UI tests.

---

## 4. Circular Dependencies, Mirror Duplication & Known Drift

- **Cycle Checks:** Kernel module graph is structurally layered (`mm -> task/ipc/capability -> consent/policy -> fs/hal -> ui`), and spinlock acquisition is strictly DAG-enforced (`formal_models::KERNEL_LOCK_EDGES`, zero cycles).
  - Note: `kernel/src/consent/ui_bridge.rs` depends downward on `ui::security` / `ui::settings_store::ConsentScope` / `ui::notifications::AisSafetyMode`, while `kernel/src/ui/` avoids upward dependency on `consent` by receiving function pointers via `UiSecurityHooks` injection (decoupling dependency inversion cleanly without circular imports).
- **UI & App Duplication (`DEBT-01` Partial):** Native UX concepts exist in **two parallel trees**: `kernel/src/ui/` (active on Moto G60 EL1 + `emulator_ui_test.rs`) and `userspace/ux/` (active as `uxd` EL0 daemon on QEMU `Stage 155`, plus unlinked `phone_*`/`messages_*` drafts). Long-term architectural convergence onto `EL0` `userspace/ux` on `hanoip` remains pending.
- **Matrix Table Drift (`hanoip_subsystems.rs`):** `HANOIP_HARDWARE_MATRIX` (`MATRIX-HW-001`) has not yet been updated to reflect Slot A UFS RW closure (`c98fa6d`) or newer driver implementations (`spmi.rs`, `qcom_ipc.rs`, `wcn3990_*`, `usb_dwc3.rs`, `hanoip_pmic.rs`). See [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md) for reconciled ground truth.

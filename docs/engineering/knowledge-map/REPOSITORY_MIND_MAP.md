# Ind OS Repository Mind Map (Mermaid Architecture Atlas)

- **Purpose:** Visual Mermaid architecture atlas across all 8 Ind OS layers and operational views, explicitly separating physically validated capabilities, host/QEMU-verified implementations, unvalidated silicon drivers, and planned/deferred architecture.
- **Scope:** Complete `/Users/dhan/IndOS` repository (`kernel/`, `userspace/`, `tools/`, `ci/`, `docs/`, `simulator/`).
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — CANONICAL VISUAL ARCHITECTURE MAP`
- **Legend:**
  - **Solid border / green-tinted label (`[HW-OK]`):** Physically validated on Moto G60 (`hanoip` `ZD2225QGHM`)
  - **Solid border (`[QEMU/HOST]`):** Verified on Host tests and/or Docker QEMU `virt`
  - **Dashed/explicit (`[DRV-HOST]`):** Driver/service implemented & host-tested; Moto G60 silicon validation pending
  - **Planned (`[PLANNED]`):** Architecture defined; implementation pending or blocked

---

## 1. Complete System Architecture

```mermaid
flowchart TB
    HW["Layer 1: Hardware & Boot Handoff [HW-OK]<br/>Motorola ABL -> Fastboot / Slot A boot_a + vendor_boot_a"]
    BOOT["Layer 2: Early Boot & Dual-Granule MMU [HW-OK]<br/>boot.s (EL2->EL1) -> main.rs -> mm (16K TTBR1 / 4K TTBR0)"]
    HAL["Layer 3: Platform HAL & Silicon Drivers<br/>QEMU virt [QEMU/HOST] | hanoip GICv3/WDT/UFS/Touch/FB [HW-OK] | SPMI/RPMh/IPC/WCN/DWC3/I2C [DRV-HOST]"]
    CORE["Layer 3B: Microkernel Core & Security Spine [QEMU/HOST]<br/>task + smp + ipc + syscall(0..15) + capability + policy + audit + consent/ui_bridge"]
    STORAGE["Layer 4: VFS & IndFS WAL Persistence [HW-OK / QEMU]<br/>vfs + tmpfs + indfs/journal/fsck + fs/persist (VirtIO-BLK / UFS Slot A) + vfat_ro/ext4_ro"]
    SVC["Layer 4B: Kernel System Services [DRV-HOST]<br/>kernel/src/services/* (11 modules, 0 unsafe)"]
    UI["Layer 5: Native UI Shell & Apps<br/>EL1 kernel/src/ui/ (24 screens, 11 apps) [QEMU/HOST] | EL0 userspace/ux/ (uxd) [QEMU/HOST]"]
    AIS["Layer 6: Userspace Daemons & Advisory AIS [QEMU/HOST]<br/>userspace/{init,devmgr,logd,store,net,ais,shell,edit,testsuite} (Weights PEN-008 PLANNED)"]
    TOOLING["Layer 7: Host Harnesses, CI & Digital Twin [QEMU/HOST]<br/>tools/*.rs + tools/engineering/* + ci/verify_*.py + simulator/"]

    HW --> BOOT
    BOOT --> HAL
    BOOT --> CORE
    HAL --> STORAGE
    CORE --> STORAGE
    STORAGE --> SVC
    HAL --> SVC
    SVC --> UI
    CORE --> UI
    CORE --> AIS
    AIS -.->|"Typed proposals only (AIS-ENF)"| CORE
    TOOLING -.->|"Builds, packages & verifies"| BOOT
    TOOLING -.->|"Tests host & QEMU"| UI
```

| Node | Documentation | Primary Source | Tests |
|---|---|---|---|
| Boot & Core | [boot-and-arch.md](../subsystems/boot-and-arch.md) | [boot.s](../../../kernel/src/arch/aarch64/boot.s), [main.rs](../../../kernel/src/main.rs) | `make check`, `make verify-dual-granule-qemu` |
| Security Spine | [security-spine.md](../subsystems/security-spine.md) | [capability/table.rs](../../../kernel/src/capability/table.rs), [consent/ui_bridge.rs](../../../kernel/src/consent/ui_bridge.rs) | [security_spine_ui_test.rs](../../../tools/security_spine_ui_test.rs) |
| HAL & Drivers | [hanoip-hal-drivers.md](../subsystems/hanoip-hal-drivers.md) | [hal/platform/mod.rs](../../../kernel/src/hal/platform/mod.rs), [drivers/mod.rs](../../../kernel/src/drivers/mod.rs) | [HARDWARE_MAP.md](HARDWARE_MAP.md) |
| Storage & IndFS | [storage-and-fs.md](../subsystems/storage-and-fs.md) | [fs/persist.rs](../../../kernel/src/fs/persist.rs), [fs/indfs.rs](../../../kernel/src/fs/indfs.rs) | [verify_persistent_qemu.py](../../../ci/verify_persistent_qemu.py) |
| System Services | [system-services.md](../subsystems/system-services.md) | [services/mod.rs](../../../kernel/src/services/mod.rs) | [services_host_test.rs](../../../tools/services_host_test.rs) |
| Native UI & Apps | [ui-shell-and-apps.md](../subsystems/ui-shell-and-apps.md) | [ui/mod.rs](../../../kernel/src/ui/mod.rs), [ui/shell.rs](../../../kernel/src/ui/shell.rs) | [emulator_ui_test.rs](../../../tools/emulator_ui_test.rs) |
| AIS & Userspace | [userspace-and-ais.md](../subsystems/userspace-and-ais.md) | [userspace/ais/src/lib.rs](../../../userspace/ais/src/lib.rs), [userspace/libindus/src/lib.rs](../../../userspace/libindus/src/lib.rs) | `cargo test --lib` (`153` tests) |

---

## 2. Kernel Subsystem Map (`kernel/src/`)

```mermaid
flowchart LR
    MAIN["main.rs & arch/aarch64 [HW-OK]"] --> MM["mm/ (dtb, layout, frame, page_table 16K/4K, heap, slab, asid, oom) [HW-OK]"]
    MAIN --> IRQ["interrupts/ + sync/spinlock [HW-OK]"]
    MAIN --> VERIF["verification.rs (QEMU Stages 04..160) [QEMU/HOST]"]

    MM --> TASK["task/ (scheduler, manager, process) & smp/ (core, ipi, runqueue) [QEMU/HOST]"]
    TASK --> LOADER["loader/indbin.rs (ADR-001) + userspace/runtime.rs [QEMU/HOST]"]
    TASK --> IPC["ipc/ (endpoint, notification, CapFastCache) [QEMU/HOST]"]
    IPC --> SYSCALL["syscall/mod.rs (0..15 + UX_INPUT_QUEUE) [QEMU/HOST]"]

    CAP["capability/ (rights, table, namespace) & object/ [QEMU/HOST]"] --> POL["policy/ (ENF engine, rules) [QEMU/HOST]"]
    CAP --> AUD["audit/ (SHA-256 hash chain) [QEMU/HOST]"]
    POL --> CON["consent/ (broker, surface, ui_bridge.rs) [QEMU/HOST]"]
    AUD --> CON
    FM["formal_models.rs (SP-116..118 DAG & lattice) + redteam/ [QEMU/HOST]"] -.->|"Validates invariants"| CAP

    VFS["vfs/ + fs/ (tmpfs, indfs, journal, fsck, persist) [HW-OK / QEMU]"] --> DF["driver_framework/ (device_manager, dma_broker, irq_broker) [QEMU/HOST]"]
    TEL["telemetry/ (ring_buffer, profiler) + time.rs + logger.rs + panic.rs [QEMU/HOST]"]
```

| Subsystem | Documentation | Primary Files | Verification |
|---|---|---|---|
| Arch & Boot | [boot-and-arch.md](../subsystems/boot-and-arch.md) | [arch/aarch64/mod.rs](../../../kernel/src/arch/aarch64/mod.rs), [interrupts/mod.rs](../../../kernel/src/interrupts/mod.rs) | `SP-71CD`, `SP-72-73` |
| Memory Mgmt | [memory-management.md](../subsystems/memory-management.md) | [mm/dtb.rs](../../../kernel/src/mm/dtb.rs), [mm/page_table.rs](../../../kernel/src/mm/page_table.rs) | `mmudiag`, `dtb.rs` (`23`), `verify_dual_granule_qemu.py` |
| Security & IPC | [security-spine.md](../subsystems/security-spine.md) | [capability/table.rs](../../../kernel/src/capability/table.rs), [syscall/mod.rs](../../../kernel/src/syscall/mod.rs) | [verify_g10_models.rs](../../../tools/verify_g10_models.rs), `ci/verify_g3.py` |
| VFS & IndFS | [storage-and-fs.md](../subsystems/storage-and-fs.md) | [vfs/core.rs](../../../kernel/src/vfs/core.rs), [fs/indfs.rs](../../../kernel/src/fs/indfs.rs) | `ci/verify_g4.py`, `ci/verify_persistent_qemu.py` |

---

## 3. HAL and Hardware-Driver Map (`drivers/` & `hal/platform/`)

```mermaid
flowchart TD
    TRAITS["hal/traits.rs & hal/mod.rs (HalManager) [QEMU/HOST]"]
    TRAITS --> QEMU["qemu_virt.rs + pl011 + gicv2 + timer + virtio_blk [QEMU/HOST]"]
    TRAITS --> HANOIP["hanoip.rs + hanoip_resources.rs (GPIO/Clk/DMA Broker)"]

    HANOIP --> COREHW["Core Silicon [HW-OK]<br/>gicv3 (PPI=18) + qcom_watchdog + ramoops"]
    HANOIP --> TOUCH["Frozen Touch 29e34ad [HW-OK]<br/>geni_spi (SE6) -> ilitek_tddi -> touch_controller_core + K58"]
    HANOIP --> DISP["Display & Backlight<br/>simplefb scanout (hanoip_display/ submodules) [HW-OK] | display_panel DCS/WLED [DRV-HOST]"]
    HANOIP --> UFS["Storage Slot A [HW-OK]<br/>ufshci + ufs_queue_lifecycle + ufs_hanoip + sdhci_hanoip [DRV-HOST]"]

    HANOIP --> PWR["Power, PMIC & Thermal [DRV-HOST]<br/>spmi (v5) + hanoip_pmic + rpmh + hanoip_probes (TSENS) + battery_hanoip"]
    HANOIP --> IPCBUS["SoC IPC & Buses [DRV-HOST]<br/>qcom_ipc/ (smem/glink/qrtr/qmi/pil_ssr) + usb_dwc3 + geni_i2c"]
    IPCBUS --> WIFI["Wi-Fi & Net [DRV-HOST]<br/>wcn3990_wifi (ICNSS/SNOC) + wifi_net (WPA2/DHCP/DNS)"]
    IPCBUS --> BT["Bluetooth [DRV-HOST]<br/>wcn3990_bt + geni_uart (SE3 HSUART)"]
    IPCBUS --> AUDCAM["Media HALs [DRV-HOST]<br/>audio_hanoip (AW882xx/FSA4480/APRv2) + camera_hanoip (CAM_CC/CCI0)"]
    WIFI --> WIRE["hanoip_wireless/ + vfat_ro/ext4_ro [DRV-HOST]"]
    BT --> WIRE
```

| Driver Cluster | Documentation | Primary Source | Validation State & Tests |
|---|---|---|---|
| Touch (`29e34ad`) | [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](../../../INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md) | [ilitek_tddi.rs](../../../kernel/src/hal/platform/ilitek_tddi.rs), [geni_spi.rs](../../../kernel/src/hal/platform/geni_spi.rs), [touch_controller_core.rs](../../../kernel/src/hal/platform/touch_controller_core.rs) | **FROZEN HW-OK** (`8` unit tests) |
| Storage (`SP-74/75`) | [storage-and-fs.md](../subsystems/storage-and-fs.md) | [ufshci.rs](../../../kernel/src/drivers/ufshci.rs), [ufs_hanoip.rs](../../../kernel/src/hal/platform/ufs_hanoip.rs) | **HW-OK Slot A** (`25` unit tests) |
| Display & Panel | [MOTO_G60_BACKLIGHT_SPEC.md](../../architecture/MOTO_G60_BACKLIGHT_SPEC.md) | [hanoip_display.rs](../../../kernel/src/hal/platform/hanoip_display.rs), [display_panel.rs](../../../kernel/src/hal/platform/display_panel.rs) | Scanout **HW-OK**; Backlight HW **Unverified** |
| Wireless & QCOM IPC | [hanoip-hal-drivers.md](../subsystems/hanoip-hal-drivers.md) | [qcom_ipc.rs](../../../kernel/src/drivers/qcom_ipc.rs), [wcn3990_wifi.rs](../../../kernel/src/drivers/wcn3990_wifi.rs), [wcn3990_bt.rs](../../../kernel/src/drivers/wcn3990_bt.rs), [wifi_net.rs](../../../kernel/src/drivers/wifi_net.rs) | Host Verified (`46+` unit tests); Silicon Pending |
| PMIC / USB / I2C / AV | [HARDWARE_MAP.md](HARDWARE_MAP.md) | [spmi.rs](../../../kernel/src/drivers/spmi.rs), [usb_dwc3.rs](../../../kernel/src/drivers/usb_dwc3.rs), [geni_i2c.rs](../../../kernel/src/hal/platform/geni_i2c.rs), [audio_hanoip.rs](../../../kernel/src/hal/platform/audio_hanoip.rs) | Host Verified; Silicon Pending |

---

## 4. System-Services Map (`kernel/src/services/`)

```mermaid
flowchart LR
    MOD["services/mod.rs (#![forbid(unsafe_code)]) [QEMU/HOST]"]
    MOD --> BAT["services/battery.rs"] --> BHAL["hal::platform::battery_hanoip + spmi"]
    MOD --> AUD["services/audio.rs (WAV/FLAC + focus)"] --> AHAL["hal::platform::audio_hanoip + geni_i2c"]
    MOD --> ALM["services/alarm.rs (@0x61 RTC sync)"] --> SPMI["drivers::spmi + ui::alarm"]
    MOD --> SCR["services/screenshot.rs (QOI/BMP24)"] --> IND["fs::indfs / persist.rs"]
    MOD --> LOC["services/location.rs (opt-in QMI LOC)"] --> QMI["drivers::qcom_ipc"]
    MOD --> TEL["services/telephony.rs (QMI Voice/NAS/UIM)"] --> QMI
    MOD --> MSG["services/messaging.rs (QMI WMS + GSM-7)"] --> QMI
    MOD --> NET["services/net.rs (Wi-Fi/BT status)"] --> WLS["hal::platform::hanoip_wireless"]
    MOD --> MUS["services/music.rs"] --> AUD
    MOD --> PKG["services/pkgmgr.rs (.ipk SHA-256 + HMAC)"] --> SHA["audit::sha256 + fs::persist"]
    MOD --> CAM["services/camera.rs (QOI + geotag)"] --> CHAL["hal::platform::camera_hanoip"]
```

| Service Group | Documentation | Primary Source | Tests |
|---|---|---|---|
| Core Track A (`Battery`, `Audio`, `Alarm`) | [system-services.md](../subsystems/system-services.md) | [battery.rs](../../../kernel/src/services/battery.rs), [audio.rs](../../../kernel/src/services/audio.rs), [alarm.rs](../../../kernel/src/services/alarm.rs) | [services_host_test.rs](../../../tools/services_host_test.rs) |
| Track B/C (`Screenshot`, `Location`, `Net`, `Comms`, `Music`, `PkgMgr`) | [system-services.md](../subsystems/system-services.md) | [screenshot.rs](../../../kernel/src/services/screenshot.rs), [location.rs](../../../kernel/src/services/location.rs), [pkgmgr.rs](../../../kernel/src/services/pkgmgr.rs) | [services_host_test.rs](../../../tools/services_host_test.rs) |
| Track D (`Camera`) | [system-services.md](../subsystems/system-services.md) | [camera.rs](../../../kernel/src/services/camera.rs), [camera_hanoip.rs](../../../kernel/src/hal/platform/camera_hanoip.rs) | [services_host_test.rs](../../../tools/services_host_test.rs) |

---

## 5. Native Application Map (`kernel/src/ui/` & `userspace/ux/`)

```mermaid
flowchart TB
    SHELL["ui/shell.rs + ui/shell/ (26 modularized files: state, types, layout_*, actions_*, input, widgets, render_*)"]
    FOUND["Shared UI Core (#![forbid(unsafe_code)], 0 Heap)<br/>tokens (MidnightZero) + components + surfaces + motion + font* + logo* + boot_animation + a11y + security + settings_store + app_runtime + notifications"]
    FOUND --> SHELL

    SHELL --> APPS_DONE["Active Native Apps (Host + QEMU/EL1) [QEMU/HOST]<br/>clock + alarm | calculator | calendar | contacts | notes | screenshot | battery | connectivity"]
    SHELL --> APPS_NAE["HW-Gated Native Apps (Host Verified; Silicon Pending) [DRV-HOST]<br/>music + audio_service | phone | messages | store | camera | location | companion"]
    APPS_DONE --> PERSIST["fs/persist.rs (IndFS WAL) [HW-OK / QEMU]"]
    APPS_NAE --> PERSIST

    UXD["userspace/ux/ (EL0 uxd on QEMU Stage 155) [QEMU/HOST]<br/>compositor + shell_v2 + app_framework + 7 unlinked phone/messages drafts"]
    PLAN["Deferred / Not Started Apps [PLANNED]<br/>Browser (PEN-APP-008 WebKit+NEON), Weather, Recorder, Maps, Email"]
```

| Layer | Documentation | Primary Source | Tests |
|---|---|---|---|
| Shell & Design Tokens | [ui-shell-and-apps.md](../subsystems/ui-shell-and-apps.md) | [ui/shell.rs](../../../kernel/src/ui/shell.rs), [ui/tokens.rs](../../../kernel/src/ui/tokens.rs), [ui/surfaces.rs](../../../kernel/src/ui/surfaces.rs) | [emulator_ui_test.rs](../../../tools/emulator_ui_test.rs), [check_perf_budget.py](../../../ci/check_perf_budget.py) |
| Phase A Persistent Apps | [FEATURE_REGISTRY.md](FEATURE_REGISTRY.md) | [clock.rs](../../../kernel/src/ui/clock.rs), [calculator.rs](../../../kernel/src/ui/calculator.rs), [calendar.rs](../../../kernel/src/ui/calendar.rs), [contacts.rs](../../../kernel/src/ui/contacts.rs) | `verify_sp119_clock.py`, `verify_sp143_calculator.py`, `verify_sp158_calendar.py` |
| EL0 `uxd` & Drafts | [userspace-and-ais.md](../subsystems/userspace-and-ais.md) | [userspace/ux/src/lib.rs](../../../userspace/ux/src/lib.rs), [userspace/ux/src/main.rs](../../../userspace/ux/src/main.rs) | `cargo test --lib --manifest-path userspace/ux/Cargo.toml` (`132` tests) |

---

## 6. AIS and Companion Map (`userspace/ais/`, `consent/`, `ui/companion.rs`)

```mermaid
flowchart LR
    AIS_CORE["userspace/ais/ (19 modules) [QEMU/HOST]<br/>sandbox + loader + profile + arm64_runtime (NEON SP-96) + thermal_governor"]
    AIS_GOV["Intent & Policy Pipeline [QEMU/HOST]<br/>schema + intent + intent_hw + policy + consent + explain + memory + sentinel + feedback"]
    WEIGHTS["Open-Weights LLM/ASR [PLANNED - PEN-008]"] -.->|"Not yet populated"| AIS_CORE

    AIS_CORE --> AIS_GOV
    AIS_GOV -->|"EL0 IPC / Typed Proposals ONLY (Rule N-04)"| KERNEL_ENF["Kernel Security Spine [QEMU/HOST]<br/>policy/engine + consent/broker + consent/ui_bridge + audit/log"]
    KERNEL_ENF -->|"UiSecurityHooks + AisSafetyMode kill switch"| COMP["EL1 Companion & Learner [DRV-HOST]<br/>ui/companion.rs + ui/shell/render_companion.rs"]
```

| Component | Documentation | Primary Source | Tests |
|---|---|---|---|
| AIS EL0 Runtime & NEON | [userspace-and-ais.md](../subsystems/userspace-and-ais.md) | [userspace/ais/src/lib.rs](../../../userspace/ais/src/lib.rs), [arm64_runtime.rs](../../../userspace/ais/src/arm64_runtime.rs) | `cargo test --lib --manifest-path userspace/ais/Cargo.toml` (`4` tests), `ci/verify_g6.py` |
| AIS-ENF & Kill Switch | [security-spine.md](../subsystems/security-spine.md) | [consent/ui_bridge.rs](../../../kernel/src/consent/ui_bridge.rs), [ui/notifications.rs](../../../kernel/src/ui/notifications.rs) | [security_spine_ui_test.rs](../../../tools/security_spine_ui_test.rs) |
| Companion Surface | [ui-shell-and-apps.md](../subsystems/ui-shell-and-apps.md) | [ui/companion.rs](../../../kernel/src/ui/companion.rs), [render_companion.rs](../../../kernel/src/ui/shell/render_companion.rs) | [emulator_ui_test.rs](../../../tools/emulator_ui_test.rs) |

---

## 7. Build and Execution Map

```mermaid
flowchart TD
    CARGO["Cargo.toml (12 workspace members) + rust-toolchain.toml"]
    MK["Makefile"]
    EL0["tools/build_el0_userspace.py<br/>Compiles 10 userspace bins -> INDBIN payloads"]
    QEMU_ELF["make kernel -> aarch64-unknown-none<br/>kernel/target/.../indk (.bin)"]
    HANOIP_ELF["make kernel-hanoip (INDK_PLATFORM=hanoip, --features hanoip_hw)<br/>16K max-page-size -> target/indk-hanoip.bin"]
    DIAG_ELF["make kernel-hanoip-mmudiag -> target/indk-hanoip-mmudiag.bin"]
    PKG["tools/package_boot_image.py<br/>-> target/indos-hanoip-boot.img (Boot Image v2)"]

    QEMU_RUN["tools/run_qemu.sh (Docker indos-qemu:latest)<br/>Headless QEMU virt: Stages 04..160 + EL0 initd/uxd"]
    FLASH["tools/flash_moto_g60.sh<br/>RAM boot (fastboot boot) | Slot A UFS (Rule N-06/N-11)"]

    CARGO --> MK
    MK --> EL0
    EL0 --> QEMU_ELF
    MK --> HANOIP_ELF --> PKG --> FLASH
    MK --> DIAG_ELF --> PKG
    QEMU_ELF --> QEMU_RUN
```

| Stage | Documentation | Primary Files | Verification |
|---|---|---|---|
| Workspace & Toolchain | [build-ci-and-verification.md](../subsystems/build-ci-and-verification.md) | [Cargo.toml](../../../Cargo.toml), [Makefile](../../../Makefile), [rust-toolchain.toml](../../../rust-toolchain.toml) | `make check` |
| Packaging & Flash | [MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md](../../architecture/MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md) | [build_el0_userspace.py](../../../tools/build_el0_userspace.py), [package_boot_image.py](../../../tools/package_boot_image.py), [flash_moto_g60.sh](../../../tools/flash_moto_g60.sh) | `make kernel-hanoip`, `make el0-userspace` |

---

## 8. Testing and Validation Map (`Tier 1` – `Tier 4`)

```mermaid
flowchart LR
    T1["Tier 1: Local Focused<br/>rustc --test <leaf.rs> | cargo test --lib -p <crate> | check_perf_budget.py | validate_doc_links.py"]
    T2["Tier 2: Subsystem Integration<br/>emulator_ui_test.rs | services_host_test.rs | security_spine_ui_test.rs | verify_g10_models.rs | make check"]
    T3["Tier 3: Platform Verification<br/>make kernel | make kernel-hanoip | make kernel-hanoip-mmudiag | verify_dual_granule_qemu.py | verify_persistent_qemu.py"]
    T4["Tier 4: Major Acceptance<br/>ci/verify_g2..g10_internal.py | check_unsafe_budget.py | check_zero_ambient_authority.py | cold_boot_matrix.py | fastboot boot ZD2225QGHM"]

    T1 --> T2 --> T3 --> T4
```

| Tier / Gate | Documentation | Primary Scripts / Harnesses | Evidence Output |
|---|---|---|---|
| Tiered Strategy | [VERIFICATION_TIERS.md](../VERIFICATION_TIERS.md) | [TEST_REGISTRY.md](TEST_REGISTRY.md) | Local / CI stdout |
| Static Gates | [unsafe-budget.md](../unsafe-budget.md) | [check_perf_budget.py](../../../ci/check_perf_budget.py), [check_unsafe_budget.py](../../../ci/check_unsafe_budget.py), [check_zero_ambient_authority.py](../../../ci/check_zero_ambient_authority.py), [validate_doc_links.py](../../../tools/engineering/validate_doc_links.py) | CI exit status |
| Host Suites | [TEST_REGISTRY.md](TEST_REGISTRY.md) | [emulator_ui_test.rs](../../../tools/emulator_ui_test.rs), [services_host_test.rs](../../../tools/services_host_test.rs), [security_spine_ui_test.rs](../../../tools/security_spine_ui_test.rs), [verify_g10_models.rs](../../../tools/verify_g10_models.rs) | `559` total `#[test]` functions repo-wide |
| QEMU & Device | [HARDWARE_MAP.md](HARDWARE_MAP.md) | [run_qemu_test.py](../../../ci/run_qemu_test.py), `ci/verify_g*.py`, `ci/verify_sp*.py` | `evidence/G*/`, `evidence/PERSIST/`, `docs/evidence/` |

# Ind OS System Overview (Layer-by-Layer Architecture)

- **Purpose:** High-level Level 1 architectural synthesis of Ind OS from early AArch64 boot through microkernel core, hardware abstraction, storage, userspace daemons, native UI/apps, and on-device AI (`AIS`), plus host verification harnesses.
- **Scope:** Actual repository architecture across `kernel/`, `userspace/`, `tools/`, `ci/`, `simulator/`, and target hardware (`hanoip` SM7150 & QEMU `virt`), anchored at git `HEAD` `72d24a6` plus Dec 5–6 uncommitted additions.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — CANONICAL LEVEL 1 OVERVIEW`
- **Relevant References:**
  - [INDEX.md](file:///Users/dhan/IndOS/docs/engineering/INDEX.md)
  - [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md)
  - [ARCHITECTURE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/ARCHITECTURE_MAP.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)

---

## 1. System Identity & Non-Negotiable Architecture

Ind OS is an **independent, privacy-first, security-focused, ad-free, offline-first, native-app-first operating system** written from scratch in Rust (`no_std`, zero external crates in the TCB per `Rule N-01` and `DEC-001`, plus AArch64 assembly strictly at the architectural boundary per `DEF-002`). It targets:
1. **Primary Physical Device (`hanoip`):** Motorola Moto G60 4G — Qualcomm **SM7150** (Snapdragon 732G, Kryo 470 Octa-core ARM64, `6 GiB` DRAM, UFS `2.1` + optional microSD, `1080×2460` Tianma `ILI7807S` TDDI LCD/Touch, `WCN3990` SNOC Wi-Fi / HSUART BT, `PM6150`/`PM6150L` PMIC via SPMI v5).
2. **Primary Development Emulator (`qemu-virt`):** ARM64 QEMU `virt` (`4×` Cortex-A53 / A57/A72, PL011 UART, GICv2, VirtIO-MMIO block/net/gpu/input, PL031 RTC), run headlessly inside Docker `indos-qemu:latest`.

---

## 2. Layered System Architecture Diagram

```
+-------------------------------------------------------------------------------+
| LAYER 6: HOST SIMULATOR, TOOLING & CI GATES (Host x86_64/ARM64 macOS/Linux)   |
|  tools/{emulator_ui_test(121), services_host_test(78), security_spine_ui_test(53)}  |
|  tools/{package_boot_image.py, build_el0_userspace.py, flash_moto_g60.sh}     |
|  ci/{verify_g2..g10*.py, verify_persistent_qemu.py, check_*_budget.py}        |
|  simulator/ (561-stage Moto G60 Web Twin, 1080x2460)                          |
+-------------------------------------------------------------------------------+
                                       |
         builds & tests               | deploys boot_a / vendor_boot_a / QEMU
                                       v
+-------------------------------------------------------------------------------+
| LAYER 5: NATIVE APPLICATIONS & SYSTEM UX SURFACES                             |
|  DUAL EXECUTION TOPOLOGY (see §3 below):                                      |
|  (A) True EL0 Crates (`Cargo.toml` workspace): `indus-ux` (39 files), `edit`    |
|  (B) Kernel-Hosted Interactive Surface (`kernel/src/ui/` + `hanoip_display`): |
|      MidnightZero + CR-UX-002 Boot Identity ("From Zero to Infinity")         |
|      Shell (`ui/shell/` 11 submodules) + Settings + Diagnostics (`probe_hs`)  |
|      Shared Services (`kernel/src/services/`): `battery`, `audio`, `alarm`,   |
|        `screenshot`, `location`, `net`, `telephony`, `messaging`, `music`,      |
|        `pkgmgr`, `camera`                                                      |
|      Active Native Apps: Clock (`SP-119`+Alarms), Calculator, Calendar,     |
|        Contacts, Music, Phone, Messages, Ind Store, Camera, Screenshots, Notes |
+-------------------------------------------------------------------------------+
                                       |
        Capabilities & Proposals       | Isolated `PlaneId::HardwareIsolated`
                                       v
+-------------------------------------------------------------------------------+
| LAYER 4: ON-DEVICE AI SUBSYSTEM (AIS) & USERSPACE SYSTEM DAEMONS              |
|  userspace/ais/ (19 modules: sandbox, intent, policy, consent, memory,        |
|    explain, feedback, sentinel, quality, redteam, arm64_runtime NEON SP-96)   |
|  userspace/{init, devmgr, logd, store, net, shell, testsuite} + `libindus`    |
|  *CRITICAL RULE (`AIS-ENF`): AIS holds ZERO ambient authority; proposes only* |
+-------------------------------------------------------------------------------+
                                       |
          EL0 SVC ABI (`SYS_YIELD=0 .. SYS_TIME_GET=15`) + INDBIN               |
                                       v
+-------------------------------------------------------------------------------+
| LAYER 3: INDK HYBRID MICROKERNEL CORE & SECURITY SPINE (`kernel/src/`)        |
|  Security Spine (`REQ-SEC-001`): `capability/` (attenuation/cascading revoke) |
|    + `object/` + `policy/` (ENF default-deny) + `audit/` (SHA-256 hash chain) |
|    + `consent/` (`ConsentBroker` + `ui_bridge.rs` + `IsolatedSurface`)        |
|    + `formal_models.rs` (SP-116..118 bounded models) + `redteam/`             |
|  Execution & Memory: `arch/aarch64/` (EL2->EL1, VBAR, errata) + `mm/`         |
|    (Dual-Granule: 16KiB TTBR1_EL1 kernel + 4KiB TTBR0_EL1 user, DTB no-map)   |
|    + `task/` & `smp/` (priority scheduler, per-CPU runqueues, IPI/PSCI)       |
|    + `ipc/` (`IpcEndpoint`, `Notification`, `CapFastCache`) + `loader/indbin` |
|  Storage/VFS: `vfs/` + `fs/{tmpfs, indfs WAL, journal, fsck, crc32, persist,  |
|    vfat_ro, ext4_ro}`                                                         |
+-------------------------------------------------------------------------------+
                                       |
            HAL Traits (`hal/traits.rs`) + Driver/DMA/IRQ Brokers               |
                                       v
+-------------------------------------------------------------------------------+
| LAYER 2: PLATFORM HAL & SILICON DRIVERS (`kernel/src/drivers` & `hal/platform`)|
|  QEMU virt (`qemu_virt.rs`): PL011, GICv2, ARM Timer, VirtIO-BLK, PL031 RTC   |
|  Moto G60 (`hanoip`):                                                         |
|    PHYSICALLY VALIDATED: Kryo Core0, Dual-MMU diag, GICv3 RO+PPI=18 Timer,    |
|      APCS WDT, simplefb 1080x2460 SW scanout, ILI7807S Touch (29e34ad), K58,  |
|      UFSHCI 2.1 + ufs_hanoip partition-scoped RW (`indos_persist` Slot A)     |
|    DRIVER/PROBE IMPLEMENTED (HW Validation Partial/Pending): SPMI v5, PM6150  |
|      PMIC (`hanoip_pmic.rs`), TSENS, RPMh, QCOM IPC (SMEM/GLINK/QRTR/QMI/PIL),|
|      WCN3990 SNOC Wi-Fi + wifi_net (WPA2/DHCP/DNS), WCN3990 SE3 HSUART BT,    |
|      USB DWC3 CDC-ACM (`usb_dwc3.rs`), GENI I2C (`geni_i2c.rs`), SDHCI2       |
+-------------------------------------------------------------------------------+
                                       |
                                       v
+-------------------------------------------------------------------------------+
| LAYER 1: HARDWARE & FIRMWARE HANDOFF                                          |
|  Motorola ABL -> IndK Boot Image V2 (`boot_a` / `fastboot boot`) + DTBO/DTB   |
|  Non-destructive recovery via Fastboot + Qualcomm EDL 9008 (`Rule N-06`)      |
+-------------------------------------------------------------------------------+
```

---

## 3. Crucial Structural Realities (Must Know Before Any Task)

### A. Dual Execution Topology (`QEMU EL0` vs `hanoip EL1`)
Ind OS runs two distinct boot paths out of `kernel_main_higher_half()` ([kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L159)):
1. **On QEMU `virt` (`not(feature = "hanoip")`)**:
   - Runs `verification::run_verification_stages()` (Stages `16C`..`160`), proving dual-granule MMU, IPC, capabilities, ENF policy, SHA-256 audit log, IndFS WAL + VirtIO-BLK cross-reboot persistence (Stage `160`), and **real `EL0` multi-daemon execution**: `testsuite-el0` (Stage `152`), `DEBT-01` capability-gated UX syscalls `SYS_FB_INFO`/`SYS_TOUCH_POLL`/`SYS_SHM_MAP` (Stage `153`), and autonomous `initd` -> `devmgr` -> `logd` -> `uxd` (`userspace/ux`, Stage `155`).
2. **On Moto G60 `hanoip` (`feature = "hanoip"`)**:
   - Immediately disarms ABL APCS watchdog, paints the `MidnightZero` hardware splash onto `simplefb` (`0x9C00_0000` / `0x9D00_0000`), configures higher-half `16 KiB` `TTBR1_EL1` (`Normal NC` framebuffer + device MMIO + `no-map` holes excluded), activates GICv3 NS Group 1 + `PPI=18` 100 Hz timer, and enters `hanoip_display::run_interactive_display_loop()` in **EL1h** (single-core Kryo) hosting `kernel/src/ui/` directly.
   - True `EL0` process execution on physical Moto G60 silicon (`DEBT-05` hardware side) is **not yet exercised** on device.

### B. Uncommitted Dec 5–6 Architectural Evolution vs Last Baseline Ledger
The repo currently sits atop git commit `72d24a6` (`SMEM/GLINK/QRTR/QMI + WCN3990 + WPA2/DHCP`) with significant uncommitted working-tree additions (documented in `git status`):
- **Committed post-`UPDATED_SPRINT_STATUS.md` (`deeaa60..72d24a6`):** `spmi.rs` (SPMI v5), `rpmh.rs`, `qcom_ipc.rs`, `wcn3990_wifi.rs`, `wcn3990_bt.rs`, `geni_uart.rs`, `wifi_net.rs`, `vfat_ro.rs`, `hanoip_wireless.rs`, `ui/contacts.rs`, Sprints 10–12 Connectivity/Audio/Haptics UI, and `SP-74/75` Slot A UFS persistent boot closure (`c98fa6d`).
- **Uncommitted in Working Tree (`2026-12-05..06`):** `CR-UX-002` Official Boot Identity ("From Zero to Infinity", `MidnightZero` palette, `logo_data.rs`, `font_data.rs`, `boot_animation.rs`), `ui/shell/` 10-submodule split, `drivers/usb_dwc3.rs`, `fs/ext4_ro.rs`, `hal/platform/{hanoip_pmic, geni_i2c, sdhci_hanoip, hanoip_resources, hanoip_subsystems_hw}.rs`, and `simulator/` updates.
- **Physical Truth Rule:** Code existence in `72d24a6` or the working tree does **NOT** mean physical validation on the Moto G60 succeeded. Consult [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md) to separate physically verified components (`touch 29e34ad`, `UFS Slot A persistent boot`, `simplefb`, `GICv3+PPI18`, `WDT`, `K58`) from host-verified/unvalidated drivers (`SPMI`, `PM6150`, `WCN3990 Wi-Fi/BT`, `USB DWC3`, `GENI I2C`, `SDHCI2`).

### C. Empty Top-Level Placeholders vs Real Paths
Top-level `/apps/` and `/ais/` directories exist as empty Bible layout placeholders (`SP-00`). Actual code lives under:
- **AIS:** [userspace/ais/](file:///Users/dhan/IndOS/userspace/ais/src/lib.rs) (`19` Rust files, `2,510 L`)
- **Primary Apps & UX:** [kernel/src/ui/](file:///Users/dhan/IndOS/kernel/src/ui/mod.rs) (live EL1 surface) + [userspace/ux/](file:///Users/dhan/IndOS/userspace/ux/src/lib.rs) (`39` files, `15,115 L` EL0 daemon + Phase 8 models + 7 unlinked Phase 11 drafts)
- **Worktree:** `indos-recovery/` is an auxiliary git worktree/checkout, not a runtime module.

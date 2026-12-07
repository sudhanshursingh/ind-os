# Ind OS Test, Verification & Evidence Registry

- **Purpose:** Maps every verification mechanism (kernel unit tests, userspace crate tests, host integration harnesses, static CI gates, QEMU headless E2E suites, and physical Moto G60 acceptance records) to the modules and features they validate.
- **Scope:** Authoritative test inventory as of `2026-12-06`. Never report a test as passing unless actually executed in the current session or cited explicitly as historical archived evidence.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — CANONICAL VERIFICATION INDEX`
- **Relevant References:**
  - [Makefile](file:///Users/dhan/IndOS/Makefile)
  - [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)
  - [FEATURE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/FEATURE_REGISTRY.md)

---

## 1. Quick-Run Verification Commands (`Makefile` & Cargo)

| Check Class | Command | What It Validates |
|---|---|---|
| **Quick Syntax / Cross-Target Check** | `make check` (`Makefile`) | Compiles kernel (`aarch64-unknown-none`) & workspace checks without full QEMU boot |
| **Build EL0 INDBINs** | `make el0-userspace` (`tools/build_el0_userspace.py`) | Compiles standalone userspace crates (`init`, `devmgr`, `logd`, `ux`, `testsuite`, `net`, `ais`, `shell`, `edit`, `store`) to INDBIN |
| **Build Kernel (`qemu` & `hanoip`)** | `make kernel`, `make kernel-hanoip`, `make kernel-hanoip-mmudiag` | Compiles IndK for QEMU, Moto G60 Boot Image v2 (`package_boot_image.py`), and `mmudiag` binary |
| **Kernel HAL/Driver Host Unit Tests (`rustc --test`)** | `rustc --edition 2021 --test kernel/src/<module>.rs -o /tmp/t && /tmp/t` | Compiles standalone kernel test modules on host (e.g. `mm/dtb.rs`, `hanoip_probes.rs`, `ufs_hanoip.rs`; `aarch64-indk` is `#[no_std]` bin-only so `--lib`/`--bins` do not run on host) |
| **Userspace Host Unit Tests** | `for c in init libindus devmgr shell logd store edit testsuite ais net ux; do cargo test --manifest-path userspace/$c/Cargo.toml --lib; done` | Executes all `153` host unit tests across the 11 `userspace/` crates (`--lib` required; `[[bin]]` targets are `#![no_main]`; `132` in `indus-ux`) |
| **Host Integration & Security Harnesses** | `rustc -O --edition 2021 --test tools/{services_host_test,emulator_ui_test,security_spine_ui_test}.rs` + `verify_g10_models.rs` *(run with `--test-threads=1`)* | Runs `86` shared service/HAL tests, `144` UI emulator tests, `60` security-spine tests (`DEBT-03`), and `4` `SP-116..118` model checks |
| **QEMU Harness Self-Test** | `make test-harness` | Runs `python3 ci/run_qemu_test.py --self-test` |
| **Perf / Zero-Heap Render Gate** | `make perf-check` / `python3 ci/check_perf_budget.py` | Verifies zero dynamic allocation inside `ui` render fast-paths (`INV-COMP-002`) |
| **Headless QEMU Boot & Dual-MMU** | `make qemu-boot`, `make verify-dual-granule-qemu` | Boots IndK in Docker `indos-qemu:latest` (`Stages 04..160`) and verifies `16K`/`4K` MMU |

---

## 2. Host Unit Tests Inventory (`kernel/` & `userspace/`)

### A. Kernel `#[test]` Modules (`kernel/src/` — `181` `#[test]` functions)

| Module File | `#[test]` Count | Validated Features / Subsystems |
|---|---|---|
| [mm/dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs) | `23` | `SP-06`/`SP-73` DTB RAM banks, `no-map` overlap rejection, GICv3 strides, DTBO PHY supplies, GENI/touch discovery |
| [mm/layout.rs](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs) | `5` | SM7150 `256 MiB` safe cap, `16K` alignment, `no-map` hole splitting (`FB 0x9C00_0000`) |
| [mm/frame.rs](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs), [mm/page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs) | `3` + `3` | `16 KiB` allocator reservations, `TTBR1` (`16K`) + `TTBR0` (`4K`) W^X & `no-map` exclusion |
| [drivers/wifi_net.rs](file:///Users/dhan/IndOS/kernel/src/drivers/wifi_net.rs) | `15` | `SP-86`/`SP-88` PBKDF2-HMAC-SHA1 RFC 6070, AES-128 RFC 3394, WPA2 4-way EAPOL + key zeroize, DHCP/DNS/ARP |
| [drivers/qcom_ipc.rs](file:///Users/dhan/IndOS/kernel/src/drivers/qcom_ipc.rs) | `17` | `SP-89` / `CR-EXEC-001` SMEM `$TOC`, GLINK SMEM loopback, QRTR/QMI `WLFW/DMS/UIM/NAS/LOC/VOICE/WMS` TX+RX, TZ PAS PIL bounds, SSR recovery |
| [drivers/ufs_queue_lifecycle.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufs_queue_lifecycle.rs), [drivers/ufshci.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs), [hal/platform/ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs) | `12` + `9` + `4` | `SP-74/75` queue lifecycle state machine, `UTRLCNR` v2.1 gating, compile-time ownership seal, GPT partition allowlist |
| [drivers/wcn3990_bt.rs](file:///Users/dhan/IndOS/kernel/src/drivers/wcn3990_bt.rs), [drivers/geni_uart.rs](file:///Users/dhan/IndOS/kernel/src/drivers/geni_uart.rs) | `10` + `2` | `SP-87` WCN3990 IBS/H4, EDL TLV/NVM multi-chunk upload, fail-closed silent BT, SE3 UART DFSR baud |
| [drivers/spmi.rs](file:///Users/dhan/IndOS/kernel/src/drivers/spmi.rs), [drivers/rpmh.rs](file:///Users/dhan/IndOS/kernel/src/drivers/rpmh.rs) | `7` + `1` | `SP-80`/`SP-88` SPMI v5 APID/ownership/cap write allowlist, PM6150 RTC double-read, RPMh `cmd_db` rail refcount |
| [drivers/gicv3.rs](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs), [hal/platform/hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs) | `5` + `1` | `SP-71CD`/`SP-72`/`SP-73` MPIDR/GICR strides, NS Group 1 activation, `PPI=18`, lock-free SPI registry, WDT bounds |
| [drivers/wcn3990_wifi.rs](file:///Users/dhan/IndOS/kernel/src/drivers/wcn3990_wifi.rs) | `4` | `SP-86` ICNSS/SNOC CE/HTC/WMI codecs, ath10k CE2 parity, fail-closed MSA pending & auth timeout |
| [drivers/usb_dwc3.rs](file:///Users/dhan/IndOS/kernel/src/drivers/usb_dwc3.rs), [hal/platform/sdhci_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/sdhci_hanoip.rs), [hal/platform/geni_i2c.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/geni_i2c.rs), [hal/platform/hanoip_pmic.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_pmic.rs) | `2` + `1` + `2` + `2` | *(Dec 5 uncommitted drivers)* DWC3 event/CDC descriptors, SDHCI2 state, I2C0..2 pin separation from Touch/UART, PM6150 PON/ADC5 |
| [hal/platform/hanoip_probes.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_probes.rs), [hanoip_resources.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_resources.rs), [hanoip_subsystems.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_subsystems.rs) | `8` + `4` + `5` | Unprobed honesty contract, TSENS signed decode, GPIO/clk/DMA ownership guards, audio/haptics/wifi/bt probes |
| [hal/platform/ilitek_tddi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ilitek_tddi.rs), [geni_spi.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/geni_spi.rs), [touch_controller_core.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/touch_controller_core.rs), [display_panel.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs) | `3` + `2` + `3` + `2` | `SP-76..79` `ILI7807S` blocked FW CRC32-MPEG2, AP packet decode, SE6 packing, K58 / 7-screen hit test, DSI mode & DCS `0x51` |
| [fs/crc32.rs](file:///Users/dhan/IndOS/kernel/src/fs/crc32.rs), [fs/vfat_ro.rs](file:///Users/dhan/IndOS/kernel/src/fs/vfat_ro.rs), [fs/ext4_ro.rs](file:///Users/dhan/IndOS/kernel/src/fs/ext4_ro.rs) | `1` + `1` + `1` | Castagnoli CRC32C parity; RO FAT32 & EXT4 BT/modem ELF32 firmware loading |
| [ui/*.rs](file:///Users/dhan/IndOS/kernel/src/ui/mod.rs) (`a11y`, `app_runtime`, `boot_animation`, `calculator`, `calendar`, `clock`, `connectivity`, `contacts`, `font`, `logo`, `notifications`, `settings_store`) | `27` | Magnifier inverse touch (`1`), App runtime/Notes CRC (`2`), Five-Act CR-UX-002 bounds (`1`), Logo (`2`), Fonts/Indic (`3`), Calc (`3`), Cal (`3`), Clock (`3`), Connectivity Wi-Fi/BT (`3`), Contacts+vCard (`2`), Notifs (`1`), Settings+`SP-91` Audio (`3`) |

*(Note: Core subsystems `capability`, `policy`, `audit`, `consent`, `ipc`, `mm/mmu_tests` expose runnable `#[inline]` test suites invoked during QEMU boot `verification.rs` Stages `16C..61` and via `rustc --test tools/security_spine_ui_test.rs`. Kernel modules with `crate::` cross-module imports are exercised via `tools/*.rs` / QEMU rather than single-file `rustc --test`.)*

### B. Host Integration Suites (`tools/`) & Userspace Tests (`userspace/`)

| Test Suite | Test Count | Validated Scope |
|---|---|---|
| [tools/services_host_test.rs](file:///Users/dhan/IndOS/tools/services_host_test.rs) | `86` (`--test-threads=1`) | Shared services (`audio`, `battery`, `alarm` + `@0x61` sync, `screenshot`, `location`, `net`, `telephony`, `messaging`, `music`, `pkgmgr`, `camera`), HALs (`audio_hanoip` + APRv2 AFE/ASM, `battery_hanoip` + ADC5 params, `camera_hanoip`), IndFS multi-block extent recovery |
| [tools/emulator_ui_test.rs](file:///Users/dhan/IndOS/tools/emulator_ui_test.rs) | `144` (`-O --test-threads=1`) | Full `1080×2460` offscreen pixel rendering + `phase2_3_fullscreen_and_clean_ux` (`y=1480..2244` non-empty layout & clean consumer copy across all `24` screens & `12` Settings tabs), `UX-01..05`, Sprints 4–12, NAE Tracks A–D, punch-hole safety, K58, CR-UX-002 |
| [tools/security_spine_ui_test.rs](file:///Users/dhan/IndOS/tools/security_spine_ui_test.rs) | `60` (`--test-threads=1`) | `SP-20/21` kernel suites, `DEBT-03` ConsentBroker->Policy->Audit mediation across resets, reserve exhaustion, clock regression, privacy badges |
| [tools/verify_g10_models.rs](file:///Users/dhan/IndOS/tools/verify_g10_models.rs) | `4` | `SP-116` rights lattice depth-6, `SP-117` 14-lock DAG, `SP-118` audit chain/tamper/seal, G10 runner |
| [tools/bench_g9_5_compositor.rs](file:///Users/dhan/IndOS/tools/bench_g9_5_compositor.rs) | Benchmark (`N=50`) | `SP-110/113` host CPU pixel-fill timing of `hanoip_display::render_screen_frame` *(host benchmark only)* |
| [Cargo.toml](file:///Users/dhan/IndOS/Cargo.toml) (`11` `userspace/` crates) | `153` total (`132` in `indus-ux`, `6` in `indus-net`, `4` in `indus-ais`, `3` in `libindus`, `2` in `indus-init`, `1` ea in `devmgr/edit/logd/shell/store/testsuite`) | EL0 ABI layout exactness, init/devmgr/logd/store/shell/edit, AIS `SP-41..50` + `SP-96` NEON oracle parity, Net `SP-51..58`, UX `SP-60..69` + Phase 11 isolated models/drafts |

---

## 3. Automated Static & Dynamic CI Gates (`ci/*.py`)

| Script | Target Gate / Feature | Verification Logic |
|---|---|---|
| [ci/check_commit_msg.py](file:///Users/dhan/IndOS/ci/check_commit_msg.py) | `Rule N-10` | Enforces `[SP-*]` / `[REQ-*]` traceability tags on commits |
| [ci/check_perf_budget.py](file:///Users/dhan/IndOS/ci/check_perf_budget.py) | `SP-67` / `INV-COMP-002` | Static audit guaranteeing zero heap allocation inside UI/compositor fast paths |
| [ci/check_unsafe_budget.py](file:///Users/dhan/IndOS/ci/check_unsafe_budget.py) | `DEF-002` / `unsafe-budget.md` | Tracks `unsafe` keyword tokens and `// SAFETY:` comments (`DEBT-07` flags pre-existing undocumented tokens) |
| [ci/check_zero_ambient_authority.py](file:///Users/dhan/IndOS/ci/check_zero_ambient_authority.py) | `Rule N-04` / `INV-SEC-001` | Verifies zero ambient authority bypasses across capability & security boundaries |
| [ci/cold_boot_matrix.py](file:///Users/dhan/IndOS/ci/cold_boot_matrix.py), [ci/test_corrupt_boot.py](file:///Users/dhan/IndOS/ci/test_corrupt_boot.py), [ci/golden_log_comparator.py](file:///Users/dhan/IndOS/ci/golden_log_comparator.py) | `SP-03` / `SP-09` (`G1`) | `N=20` consecutive QEMU cold boots, corrupt DTB/binary rejection, serial log regression checks |
| [ci/verify_dual_granule.py](file:///Users/dhan/IndOS/ci/verify_dual_granule.py), [ci/verify_dual_granule_qemu.py](file:///Users/dhan/IndOS/ci/verify_dual_granule_qemu.py) | `DEF-MMU-002` / `SP-10..11` | Constant validation + live QEMU dual `16K`/`4K` MMU execution check |
| [ci/verify_g2.py](file:///Users/dhan/IndOS/ci/verify_g2.py) .. [ci/verify_g9_5.py](file:///Users/dhan/IndOS/ci/verify_g9_5.py), [ci/verify_g10_internal.py](file:///Users/dhan/IndOS/ci/verify_g10_internal.py) | Gates `G2..G9.5`, `G10-Internal` | Orchestrates crate tests, INDBIN EL0 builds, Docker QEMU `virt` stages (`04..156`), and evidence manifest verification |
| [ci/verify_persistent_qemu.py](file:///Users/dhan/IndOS/ci/verify_persistent_qemu.py) | `P0` / `Stage 160` | Real cross-shutdown QEMU `VirtIO-BLK` + `IndFS` + `fsck` (`Boot #1 -> Shutdown -> Boot #2`) state survival |
| [ci/verify_sp119_clock.py](file:///Users/dhan/IndOS/ci/verify_sp119_clock.py), [ci/verify_sp143_calculator.py](file:///Users/dhan/IndOS/ci/verify_sp143_calculator.py), [ci/verify_sp158_calendar.py](file:///Users/dhan/IndOS/ci/verify_sp158_calendar.py) | Phase A (`SP-119`, `143`, `158`) | Boots live headless QEMU (`Stages 157..159`), drives host UI PNG renders (`evidence/SP119/`, `SP143/`, `SP158/`), checks logs |

---

## 4. Physical Device Validation & Hardware Acceptance Suite (`hanoip`)

| Physical Test / Evidence Artifact | Target Subsystem(s) | Exact Hardware Result (`ZD2225QGHM`) | Link / Record |
|---|---|---|---|
| **SM7150 DTB & Memory Map Acceptance (`SP-70B`)** | `mm/dtb`, `mm/layout`, `256 MiB` safe cap | **PASS:** DTB validated, `no-map` holes preserved without XPU fault | [SP-70B Report](file:///Users/dhan/IndOS/docs/engineering/SP-70B-HARDWARE-ACCEPTANCE-REPORT.md) |
| **GICv3 RO ID, NS Grp1 & `PPI=18` Timer (`SP-71CD`)** | `drivers/gicv3`, `drivers/timer` | **PASS:** Read-only GICR affinity match, NS Group 1 + `PPI=18` 100 Hz timer ticks live on Kryo Core 0 | [SP-71CD Report](file:///Users/dhan/IndOS/docs/engineering/SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md) |
| **Fastboot Boot-Chain, EL1h & APCS WDT (`SP-72/73`)** | `boot.s`, `main.rs`, `qcom_watchdog` | **PASS:** Non-destructive `fastboot boot` + early WDT disarm (`0x17C1_0000`) | [SP-72-73 Report](file:///Users/dhan/IndOS/docs/engineering/SP-72-73-BOOT-AND-CORE-REPORT.md) |
| **`simplefb` Scanout & `ILI7807S` Frozen Touch (`SP-76..79`)** | `hanoip_display`, `geni_spi`, `ilitek_tddi`, `touch_controller_core` | **PASS (FROZEN `29e34ad`):** `90,624 B` Tag `0xB0` IRAM FW load, DMA1 CRC, live finger draw + UI taps + K58 physical keys | [Touch Acceptance](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md), [SP-76-79 Report](file:///Users/dhan/IndOS/docs/engineering/SP-76-77-78-79-UNIFIED-INTEGRATION-REPORT.md) |
| **Slot A Persistent Boot & Partition-Scoped UFS (`SP-74/75`)** | `drivers/ufshci`, `ufs_hanoip`, `fs/persist`, `IndFS` | **PASS / CLOSED (`c98fa6d`, `2026-11-30`):** `boot_a`+`vendor_boot_a` cold boot persists state across reboot via `indos_persist`/`kpan`/`last_parti*` | [SP-74-75 Report](file:///Users/dhan/IndOS/docs/engineering/SP-74-75-STORAGE-RESILIENCE-REPORT.md) |
| **Narrow Functional UI Exercises (`UX-01..05` & Phase A `119/143/158`)** | `kernel/src/ui/*` (pre-split / pre-`DEBT-03` & RAM-boot exercises) | **PASS (Narrow Pre-Remediation Scope):** Screen/navigation/calc/clock/calendar rendered & interactive via `29e34ad` touch | [Moto G60 Validation](file:///Users/dhan/IndOS/docs/evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md) |
| **New Hardware Drivers (`SPMI/PM6150`, `WCN3990`, `DWC3`, `I2C`, `SDHCI2`, `CR-UX-002`)** | `spmi`, `hanoip_pmic`, `qcom_ipc`, `rpmh`, `wcn3990_*`, `wifi_net`, `usb_dwc3`, `geni_i2c`, `sdhci_hanoip`, `boot_animation` | **PENDING ON-DEVICE VALIDATION:** Only unit/host tests observed; no physical Moto G60 acceptance logs yet | Tracked in [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md) |

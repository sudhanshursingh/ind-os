# IND OS — Foundation Recovery Acceptance Test Plan (Review 2 Refined)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Performance Protocol:** See [`IND_OS_PERFORMANCE_BASELINE.md`](file:///Users/dhan/IndOS/IND_OS_PERFORMANCE_BASELINE.md) (`PERF-01`–`PERF-14`).

---

## 1. Strict Test Status Classification (Zero Conflation Rule)

Every check MUST report cleanly into one of four mutually exclusive states:

| Status Bucket | Meaning Today (`2026-12-12` Baseline) |
| :--- | :--- |
| **PASSING (Observed Host/CI)** | Compiles & passes on host today (`make check`, `make perf-check`, `verify_dual_granule.py`, `cargo test --workspace --exclude aarch64-indk --lib` `153/153`, `display_panel` `5/5`, `emulator_ui_test` `155/155`, `security_spine_ui_test` `61/61`). |
| **FAILING (Observed Defect)** | Actively failing on host today: `tools/services_host_test.rs` (`86/87` fail at [`telephony.rs:347`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs#L347)); static idle `WFI` residency (`PERF-12`, polling loop by design before `M7-A`). |
| **UNAVAILABLE (Host Tooling Gap)** | Cannot execute in current host environment: live QEMU boot suites (`qemu-system-aarch64` & `indos-qemu` Docker container absent from host). |
| **UNVERIFIED (Physical Silicon Required)** | Untested on `ZD2225QGHM` Moto G60 hardware: physical display/touch/DFPS Hz/CABC, USB CDC-ACM live enumeration, `ICC_SRE_EL2` / `MIDR_EL1` / `REVIDR_EL1` hardware readback, full >256 MiB DTB memory map, UFS live endurance soak, SMP Cores `1..7`, Wi-Fi/BT/Modem, GPU/Audio/Camera/Sensors/AIS. |

---

## 2. Automated Host CI Gates (`M0-A` / `M0-B` & Every Milestone)

| Suite | Command | Pass Threshold | Baseline State |
| :--- | :--- | :--- | :---: |
| **Dual-Target Build Check** | `make check` | `0` errors (`indk`, `hanoip_hw`, `devmgr`, `testsuite`) | `PASSING` |
| **SP-67 Zero-Heap Compositor** | `make perf-check` | `3/3` + `0` violations | `PASSING` |
| **Dual-Granule Spec Check** | `python3 ci/verify_dual_granule.py` | All bitfields, tables, & dual builds pass | `PASSING` |
| **Userspace Workspace Libs** | `cargo test --workspace --exclude aarch64-indk --lib` | `153/153` (`100%`) | `PASSING` |
| **Display & Backlight HAL** | `rustc --edition 2021 --test kernel/src/hal/platform/display_panel.rs` | `5/5` + DFPS/DSI TX checks | `PASSING` |
| **Emulator UI & Shell Suite** | `rustc --edition 2021 --test -O tools/emulator_ui_test.rs` (`--test-threads=1`) | `155/155` (`100%`) | `PASSING` |
| **Security Spine & Bridge** | `rustc --edition 2021 --test tools/security_spine_ui_test.rs` | `61/61` (`100%`) | `PASSING` |
| **Kernel Services Host Suite** | `rustc --edition 2021 --test tools/services_host_test.rs` | **`87/87` (`100%`) + distinct `Dialing` Hangup vs Mute tests** | **`FAILING` (`86/87`)** |
| **Frozen Touch Baseline Diff** | `git diff 29e34ad -- kernel/src/hal/platform/{geni_spi,ilitek_tddi,touch_controller_core}.rs` | `0` bytes through `M6` | `PASSING` |

---

## 3. Per-Defect Unit, Security & Lifecycle Regression Tests

| Defect / Milestone | Mandatory Tests to Add | Explicit Pass Criteria |
| :--- | :--- | :--- |
| **`Dialing` Semantics (`M0-B`, `DEF-P0-17`)** | Separate `dialing_hangup_succeeds` and `dialing_mute_contract_test` | Calling `end_active_call()` during `Dialing` ALWAYS succeeds; `toggle_mute()` follows the explicitly specified RIL/UI `Dialing` mute rule cleanly (`0` test workarounds). |
| **Diagnostics & Fallbacks (`M0-D`, `M1-B`)** | `boot_dtb_bad_x0_guard_test` + `panic_exception_ramoops_test` | Bad DTB pointer rejected safely without blind dereference; `panic_exception` masks `DAIF`, writes full `ExceptionContext` to `ramoops` + UFS fallback, survives reboot check. |
| **Traps, Locks, GIC, Errata (`M1-A/C/D/E`)** | `exception_x0_x1_canary_test`, `lock_rank_and_irq_storm_test`, `gic_sre_readback_test`, `midr_errata_matrix_test` | Caller `x0`/`x1` preserved identically; `0` lock-rank inversions or `DAIF.I==0` warnings across `10,000` IRQs; `ICC_SRE_EL2/EL1` readback verified; `2441007`/`1286807` flags match captured `MIDR/REVIDR`. |
| **Heap, Central TLBI & Retirement (`M2`)** | `heap_align_and_grow_test`, `tlbi_operand_mask_test`, `aspace_deactivation_and_reap_test`, `indbin_overflow_and_digest_test` | `align = 16..16384` exact; `VAAE1IS`/`VAE1IS` masks bits `[43:0]` cleanly; **`AddressSpace` destruction asserts `active_cpu_mask == 0`, switch-away + TLBI ack BEFORE table/frame free (deferred via `REAP_QUEUE` if active)**; overflowing `.indbin` rejected cleanly (`0` leaked frames). |
| **Usable DTB Memory, Refcounts, CoW, ASID (`M3`)** | `dtb_six_way_taxonomy_test`, `cow_bbm_refcount_test`, `asid_rollover_remote_ack_test`, `oom_deterministic_test` | Validates exact `Actually Allocatable = DTB - Reserved - NoMap - KernelReserved` (never assumes nominal `6 GiB`); CoW uses BBM + refcounts cleanly; ASID rollover frees dead bits **after** lock-free remote CPU TLBI ack without reusing active ASIDs. |
| **Minimal Safe EL0 (`M4-A`) & Complete ABI (`M4-B`)** | `red_team_gen0_and_copy_user_test`, `idle_wfi_no_minus11_test` (`M4-A`); `ipc_call_reply_fifo_test`, `cdt_cross_proc_shm_revoke_test`, `audit_checkpoint_crash_recovery_test` (`M4-B`) | `gen=0` -> `EBADF`; kernel VAs -> `EFAULT`; blocking all tasks idles on `wfi` cleanly; `M4-B`: multi-client RPC FIFO queue, revoked `SHM` unmapped before return, >128 audit log checkpoint recovers cleanly after simulated incomplete write. |
| **Signed App Authenticity (`M8-B`, `ADR-R08`)** | `indbin_sig_manifest_crl_rollback_test` | Valid CRC32C **without** trusted Ed25519 signature, or mismatched manifest caps, revoked key ID, or downgraded `version_code` MUST fail `SYS_SPAWN` with `EPERM`. |

---

## 4. QEMU GICv2 vs. GICv3 Validation Suite *(UNAVAILABLE until QEMU/Docker restored)*

| QEMU Suite | Explicit QEMU Machine Flags | Validation Purpose |
| :--- | :--- | :--- |
| **QEMU-GICV2 (Legacy Regression)** | `-machine virt,gic-version=2 -cpu cortex-a76 -smp 1..4 -m 512M` *(matching current `tools/run_qemu.sh:264`)* | Preserves existing dual-granule boot (`verify_dual_granule_qemu.py`), `verify_persistent_qemu.py` WAL recovery, and `Stage 155` IPC regression tests. |
| **QEMU-GICV3 (GICv3 & SMP Parity)** | **`-machine virt,gic-version=3 -cpu cortex-a76 -smp 2` & `-smp 4` -m 512M** | **Mandatory for `M1-D`, `M3` remote TLB acks, and `M6`:** validates `ICC_SRE_EL2/EL1` EL1 system-register mode, DTB `/psci` `hvc` conduit, `GICR` per-core redistributors, real `ICC_SGI1R_EL1` hardware SGIs (`Reschedule`, `TlbSync`, `PanicHalt`), and `60 s` 4-core concurrent `CoW` + `ASID` rollover + deactivation reaping soak. |

---

## 5. Motorola Moto G60 (`hanoip`) Silicon Gates (`HW-G0`..`HW-G6`) *(UNVERIFIED until run on `ZD2225QGHM`)*

**Non-Destructive Rule:** Always RAM-boot (`fastboot boot target/indos-hanoip-boot.img`); keep Slot B stock ROM untouched.

| Gate | Target Milestone | Physical Test & Sustained Workload | Explicit Objective Pass Criteria |
| :--- | :---: | :--- | :--- |
| **HW-G0** | **`M0-C/D`** | Boot Dec 8 image (`fastboot boot`). Inspect fallback `ramoops` / UFS / FB telemetry (+ optional USB `/dev/cu.usbmodem*`). Exercise `Display Lab`, 4-border touch draw, `5x` Quick Panel swipe, dark UI idle `> 5 s`, rapid scrolling `60 s`. | Exact active `detected_hw_hz` (`60`/`90`/`120 Hz`) & `backlight_mode` recorded; all 4 edges/corners crisp & reachable; `0` Quick Panel tears; `0` delayed `~2 s` darkening; diagnostic fallback intact across warm reboot (`USB CDC-ACM` result recorded independently without blocking `M1`). |
| **HW-G1** | **`M1`–`M3`** | Boot `M1`–`M3` images; inspect captured `ICC_SRE_EL2/EL1`, `MIDR/REVIDR` (`Cores 0..7`), actual usable DTB DRAM banks vs SM7150 `no-map` carveouts, intentional `panic_exception` crash recovery. | `ICC_SRE_*` values verified; every usable DTB memory window mapped safely without overlapping `no-map` (`hyp_region`/TZ/MPSS); sustained high-RAM stress across >`256 MiB` without fault; `ramoops` crash log intact post-reboot. |
| **HW-G2** | **`M5`** | Core-0 EL0 boot (`initd`, `devmgr`, `logd`, `uxd` `4 KiB` `TTBR0`). Interactive UI stress `5 minutes` + intentional child fault injection (`-11`). | `uxd` renders & handles touch via `SYS_SHM_MAP` + `SYS_TOUCH_POLL` on Core 0; child fault terminates child safely without dropping `initd`/`uxd` (`0` address-space leaks). |
| **HW-G3** | **`M6`** | Sequential staged boots: **`2 Cores -> 4 Cores -> 8 Cores`**. At each stage, run timer + `ICC_SGI1R_EL1` stress + parallel EL0 `CoW`/spawn/exit stress for `>= 5 minutes` + `PERF-04/05/06/14`. | At `2`, `4`, and `8` cores: `online_count == target`, all cores increment timer & SGI ACK counters, cross-core TLBI/ASID rollover soak has `0` stale reads / `0` WDT resets / `0` UAFs. |
| **HW-G4** | **`M7-A/B`** | `M7-A` (Core 0): measure `PERF-12` (`10-minute` static screen unplugged at `50%` brightness on battery), compare `PM6150` `QG`/`ADC5`/`SMB5`/`TSENS` readings, run UFS `IndFs` `100`-write/reboot soak (`indos_persist`) + microSD R/W verify (`100` blocks) + 2-finger `TouchTest`. Re-verify after `M7-B` SMP IRQ routing. | Static idle `WFI residency > 90%` (`PERF-12`); UFS & Touch SPI/EXTI driven by GICv3 IRQs; `100`-reboot `IndFs` WAL soak `0` corruption; microSD sector R/W bit-exact; 2-finger trace clean. |
| **HW-G5** | **`M8-A/B`** | `M8-A`: full `uxd` EL0 shell parity `10-minute` interactive soak. `M8-B`: install valid signed vs tampered vs revoked vs downgraded `.indbin` in `StoreApp`; `WCN3990` Wi-Fi (`30-minute` AP association + ping + TCP soak) & BT scan. | Consolidated `uxd` `0` frame crashes; invalid/downgraded `.indbin` rejected `EPERM`; real WPA2 association + sustained LAN traffic without PIL/QRTR panic. |
| **HW-G6** | **`M9-A..D`** | Only after **confirming supported active panel DFPS mode (`60`/`90`/`120 Hz` in `DISPLAY_PANEL_REPORT.detected_hw_hz`)**, run `Adreno` + MDSS flip `15-minute` scroll/thermal soak (`PERF-08/09/13`); run `audiod` playback `10 min`; test IMU/prox/ALS; test `Camera` preview+capture; test `aisd` EL0 inference (`ConsentBroker` prompt + `AuditLog` verify). | Measured `p99` frame time meets the **active confirmed mode budget** (`<= 16.67 ms @ 60 Hz`, `<= 11.11 ms @ 90 Hz`, `<= 8.33 ms @ 120 Hz`); `SMMU-500` faults isolate rogue DMA cleanly; audio/camera/sensors/AIS operate sustainably within thermal envelope (`TSENS`). |

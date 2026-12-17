# Subsystem Guide: Boot Sequence & AArch64 Core (`boot-and-arch`)

- **Purpose:** Concise Level-2 reference for early AArch64 boot, EL2->EL1 drop, exception vectors, core CPU/errata handling, GICv3/APCS WDT on `hanoip`, wall clock (`CNTPCT_EL0`/RTC), and `ramoops` crash preservation.
- **Scope:** `kernel/src/arch/`, `kernel/src/main.rs`, `kernel/src/bin/mmudiag.rs`, `kernel/src/interrupts/`, `kernel/src/time.rs`, `kernel/src/panic.rs`, `kernel/src/console.rs`, `kernel/src/logger.rs`, `kernel/src/sync/`, `kernel/src/hal/platform/{hanoip,qcom_watchdog,ramoops}.rs`, `kernel/src/drivers/{gicv2,gicv3,pl011,timer}.rs`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — PHYSICALLY VALIDATED (Kryo Core 0) & EMULATOR VERIFIED`

## Authoritative Source Files & Key Symbols
- [boot.s](../../../kernel/src/arch/aarch64/boot.s): `_start` (`x0` DTB capture, EL2->EL1 drop, early `SCTLR_EL1.I` L1 I-Cache enable, `VBAR_EL1`, 16-byte `stp` `.bss` zeroing, `0x20_0000` load header at `0x8008_0000`).
- [main.rs](../../../kernel/src/main.rs): `platform_early_init()`, `kernel_main(dtb_addr)`, `transition_to_higher_half(kernel_root)`, `kernel_main_higher_half(kernel_root)`, `enter_runtime()`.
- [arch/aarch64/mod.rs](../../../kernel/src/arch/aarch64/mod.rs), [cpu.rs](../../../kernel/src/arch/aarch64/cpu.rs), [errata.rs](../../../kernel/src/arch/aarch64/errata.rs): `CpuFeatures::probe`, `validate_dual_granule_support`, Cortex-A55/A76 TLBI workarounds, `handle_lower_el_sync`, `handle_lower_el_irq`.
- [drivers/gicv3.rs](../../../kernel/src/drivers/gicv3.rs): `run_readonly_identification`, `activate_gicv3_ns_group1`, `probe_timer_ppi_via_ispendr0`, `arm_verified_timer_and_unmask`, `acknowledge_irq_ns`.
- [hal/platform/qcom_watchdog.rs](../../../kernel/src/hal/platform/qcom_watchdog.rs): `early_disable_physical` (`0x17C1_0000`), `disable`, `pet`.
- [hal/platform/ramoops.rs](../../../kernel/src/hal/platform/ramoops.rs): `init_hanoip`, `record_line`, `compute_safe_ramoops_phys`.
- [time.rs](../../../kernel/src/time.rs): `SystemTimeSnapshot`, `init_wall_clock`, `snapshot_now`.

## Dependencies & Blast Radius
- **Upstream:** Bootloader handoff (`QEMU -kernel` / Moto G60 ABL `boot_a`).
- **Downstream:** `mm::init_memory`, `verification` (QEMU `Stages 04..160`), `hanoip_display::run_interactive_display_loop` (`hanoip` EL1), `userspace::launch_autonomous_runtime` (QEMU EL0).
- **Critical Invariants:** Disarm APCS WDT immediately in `platform_early_init()`; preserve GICv3 bootloader Group 0 secure routes; acquire `Spinlock` strictly per `SP-117` lock DAG (`sync` has `47` consumers).

## Tests & Verification
- **Tier 1:** `rustc --edition 2021 --test kernel/src/drivers/gicv3.rs -o /tmp/t_gic && /tmp/t_gic` (`5` tests); `rustc --edition 2021 --test kernel/src/hal/platform/hanoip.rs -o /tmp/t_han && /tmp/t_han` (`1` test); `ramoops.rs` (`2` tests).
- **Tier 3:** `make check`, `make verify-dual-granule-qemu`, `make kernel-hanoip-mmudiag`, `python3 ci/cold_boot_matrix.py`, `python3 ci/verify_sp119_clock.py`.

## Hardware Status & Known Limitations
- **Physically Validated (`ZD2225QGHM`):** Kryo Core 0 EL1h boot, APCS WDT disarm, `mmudiag`, GICv3 NS Group 1 + `PPI=18` 100 Hz timer (`SP-70B..73`).
- **Known Limitations:** `hanoip` runs single-core Kryo Core 0 in EL1h (`DEBT-05` EL0/SMP on device pending); `PM6150` QPNP RTC read needs Moto G60 confirmation (`DEBT-13`).

## Related Documents
- [SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md](../SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md)
- [SP-72-73-BOOT-AND-CORE-REPORT.md](../SP-72-73-BOOT-AND-CORE-REPORT.md)
- [HARDWARE_MAP.md](../knowledge-map/HARDWARE_MAP.md)

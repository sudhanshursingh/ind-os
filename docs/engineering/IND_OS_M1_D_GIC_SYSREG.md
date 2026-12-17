# IND OS — M1-D GIC System-Register Accessibility & EL2/EL3 State (`DEF-P0-18`)

- **Date:** `2026-12-15`
- **Task:** `M1-D` — EL2 `ICC_SRE_EL2` (`SRE | Enable`) Write + Readback, EL1 Trap-Safe GIC Sysreg Probing, and QEMU `gic-version=2` / `gic-version=3` Runtime Parity
- **Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B + M0-D + M1-A + M1-B + M1-C`)
- **Images Built:** `kernel/target/aarch64-unknown-none/debug/indk.bin` (`QEMU virt`) and `target/indos-hanoip-boot.img` (`3,067,904 B`, SHA-256 `c81e6cd30d7bb1c3ba785e4995d8f4351e696be934842088d5032c0f6abd5e27`)

---

## 1. Original Defects & Gaps Resolved

1. **Read-Only `ICC_SRE_EL2` Without Enabling `SRE | Enable` (`boot.s:48-54`):** `.Ldrop_from_el2` only sampled `ICC_SRE_EL2` (`x21`) without enabling `SRE | Enable` (`0x9`), leaving EL1 `ICC_SRE_EL1` / `ICC_*_EL1` access vulnerable to EL2 traps if firmware entered EL2 with `Enable=0`, and without clearing stale `ICH_HCR_EL2` hypervisor state or capturing post-write readback.
2. **Pre-Write Readback Gate Bug (`drivers/gicv3.rs`):** `probe_cpu_preflight()` checked pre-write `entry_sre_el2` instead of post-write readback, and `activate_gicv3_ns_group1()` did not gate on `entry_sre_el2_enable_ok` or record post-write `icc_sre_el1_post`.
3. **QEMU `gic-version=3` Incompatibility & Static GICD Overlap:** On QEMU `-machine virt,gic-version=3`, `interrupts/mod.rs` and `verification.rs` hardcoded GICv2 MMIO (`0x0800_0000`/`0x0801_0000`) for `PLATFORM != "hanoip"`, and `map_gicv3_from_dtb()` conflicted (`MappingConflict`) with the static `0x0800_0000..0x0800_4000` QEMU GICD 16K identity page.
4. **Live-`TTBR0` Use-After-Teardown in `mmu_tests::test_category_a_translation`:** Discovered and reproduced under QEMU `-d int` when M1-D timing exposed `space.destroy()` tearing down live `TTBR0_EL1` (`ASID 20`) prior to `baseline_space.activate()`, causing `Pl011Uart::write_str` vtable fetch at `0x401ae4e4` to hit a Level-0 translation fault.

---

## 2. Implementation Details

1. **EL2 `ICC_SRE_EL2` Enable, Readback & `ICH_HCR_EL2` Clear ([`kernel/src/arch/aarch64/boot.s`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s), [`kernel/src/arch/aarch64/mod.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs)):**
   - When `CurrentEL == 2` and `ID_AA64PFR0_EL1.GIC != 0`, `.Ldrop_from_el2` reads pre-write `ICC_SRE_EL2` (`s3_4_c12_c9_5`) into `x21`, ORs `#0x9` (`SRE | Enable`), executes `msr s3_4_c12_c9_5, x3; isb`, captures hardware/EL3-permitted post-write readback in `x24` (`INDK_ENTRY_ICC_SRE_EL2_POST`), and clears `ICH_HCR_EL2` (`s3_4_c12_c11_0`).
2. **Fault-Safe GICv3 Sysreg Classification & Idempotent MMIO Mapping ([`kernel/src/drivers/gicv3.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs), [`kernel/src/drivers/mod.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/mod.rs)):**
   - Extended `CpuGicPreflight` with `entry_sre_el2_post`, `entry_sre_el2_enable_ok`, and `icc_sre_el1_post`, plus host-testable `classify_icc_sre_access(...)`.
   - `probe_cpu_preflight()` skips reading `ICC_SRE_EL1` if entered at EL2 with `(entry_sre_el2_post & (1 << 3)) == 0`; `activate_gicv3_ns_group1()` verifies `entry_sre_el2_enable_ok` and records `icc_sre_el1_post`.
   - Added `map_gic_mmio_pages_16k` so already-mapped `DEVICE_MMIO` identity pages matching exact physical address/PXN/UXN/RW attributes reuse cleanly while mismatches still reject with `MappingConflict`.
3. **QEMU `gic-version=2` & `gic-version=3` Runtime Parity ([`kernel/src/interrupts/mod.rs`](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs), [`kernel/src/verification.rs`](file:///Users/dhan/IndOS/kernel/src/verification.rs), [`tools/run_qemu.sh`](file:///Users/dhan/IndOS/tools/run_qemu.sh)):**
   - Added `GICV3_DTB_MODE` (`set_gicv3_dtb_mode` / `is_gicv3_dtb_mode`) driven by `inv.dtb.gic.found` (`"arm,gic-v3"`).
   - `interrupts::use_gicv3_dispatch()` routes both `hanoip` and DTB GICv3 QEMU sessions through `gicv3::acknowledge_irq_ns` / `end_of_interrupt_ns` without touching `0x0801_0000`; `tools/run_qemu.sh` accepts `-M|--machine <spec>`.
   - [`kernel/src/mm/mmu_tests.rs`](file:///Users/dhan/IndOS/kernel/src/mm/mmu_tests.rs): `test_category_a_translation` now restores `baseline_space.activate()` before `space.destroy()`, matching Categories B/C/D.

---

## 3. Verification Results

### A. Live Headless ARM64 QEMU Verification (`gic-version=2`, `gic-version=3` EL1, & `gic-version=3,virtualization=on` EL2 -> EL1)
*(Verified after final kernel edits via `make kernel` + `./tools/run_qemu.sh`:)*

| QEMU Machine Configuration | Captured GIC Sysreg Preflight Telemetry | Boot & EL0 Parity Result |
| :--- | :--- | :--- |
| **`-machine virt,gic-version=2`** (`/tmp/indos_m1d_gicv2.log`) | `entry_el=1 cur_el=1 pfr0_gic=0 sre_el2(valid=false, pre=0x0, post=0x0, ok=true) sre_el1(probed=false, val=0x0) note='NO GIC SYSREG (PFR0.GIC=0)'` | **PASS** — `STAGE:11_GICV2_INIT`, `STAGE:32`, `STAGE:152_EL0_TESTSUITE_PASS`, `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS` (`switches=31 preempts=12 yields=7`) |
| **`-machine virt,gic-version=3`** (`/tmp/indos_m1d_gicv3_el1.log`) | `entry_el=1 cur_el=1 pfr0_gic=1 sre_el2(valid=false, pre=0x0, post=0x0, ok=true) sre_el1(probed=true, val=0x7) note='ICC_SRE_EL1.SRE=1'` | **PASS** — `QEMU GICv3 NS Group 1 + 100 Hz PPI 30 timer IRQs active`, `STAGE:32`, `STAGE:152`, `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS` (`switches=31 preempts=12 yields=7`) |
| **`-machine virt,gic-version=3,virtualization=on`** (`/tmp/indos_m1d_gicv3_el2.log`) | `entry_el=2 cur_el=1 pfr0_gic=1 sre_el2(valid=true, pre=0xf, post=0xf, ok=true) sre_el1(probed=true, val=0x7) note='EL2 SRE\|ENABLE -> ICC_SRE_EL1.SRE=1'` | **PASS** — EL2->EL1 drop verified without trap, `QEMU GICv3 NS Group 1 + 100 Hz PPI 30`, `STAGE:32`, `STAGE:152`, `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS` (`switches=32 preempts=13 yields=7`) |

### B. Host Regression Suites, CI & Hanoip Image (Run After Final Edit)
- [`tools/m1d_gic_sre_host_test.rs`](file:///Users/dhan/IndOS/tools/m1d_gic_sre_host_test.rs) (`--test-threads=1`): **`9 passed; 0 failed`** (`0.00s`)
- [`tools/m1c_sync_host_test.rs`](file:///Users/dhan/IndOS/tools/m1c_sync_host_test.rs) (`--test-threads=1`): **`6 passed; 0 failed`** (`0.00s`)
- [`tools/exception_context_host_test.rs`](file:///Users/dhan/IndOS/tools/exception_context_host_test.rs): **`8 passed; 0 failed`** (`0.01s`)
- [`tools/m1b_panic_ramoops_test.rs`](file:///Users/dhan/IndOS/tools/m1b_panic_ramoops_test.rs): **`6 passed; 0 failed`** (`0.01s`)
- [`tools/diagnostics_host_test.rs`](file:///Users/dhan/IndOS/tools/diagnostics_host_test.rs): **`13 passed; 0 failed`** (`0.01s`)
- [`tools/services_host_test.rs`](file:///Users/dhan/IndOS/tools/services_host_test.rs) (`--test-threads=1`): **`88 passed; 0 failed`** (`0.08s`)
- [`tools/security_spine_ui_test.rs`](file:///Users/dhan/IndOS/tools/security_spine_ui_test.rs) (`--test-threads=1`): **`61 passed; 0 failed`** (`0.59s`)
- `make check`, `make perf-check` (`3/3` + `userspace/ux`), `python3 ci/verify_dual_granule.py`: **PASS**
- `make kernel-hanoip`: **PASS** — [`target/indos-hanoip-boot.img`](file:///Users/dhan/IndOS/target/indos-hanoip-boot.img) (`3,067,904 B`, SHA-256 `c81e6cd30d7bb1c3ba785e4995d8f4351e696be934842088d5032c0f6abd5e27`)

---

## 4. Remaining Limitations & Next Step
- **Moto G60 (`ZD2225QGHM`) Silicon Telemetry:** **UNVERIFIED / UNAVAILABLE** until physical device connection confirms QHEE EL1 handoff `ICC_SRE_EL1` and `GICV3_REPORT` values on hardware.
- **Next Task:** **`M1-E`** (CPU `MIDR_EL1`/`REVIDR_EL1` errata identification and Kryo 470 Silver `2441007` / Gold `1286807` verification).

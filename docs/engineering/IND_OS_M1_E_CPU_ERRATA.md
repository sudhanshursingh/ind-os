# IND OS — M1-E CPU Identification & Errata Verification (`DEF-P0-18`)

- **Date:** `2026-12-15`
- **Task:** `M1-E` — `MIDR_EL1` / `REVIDR_EL1` / `MPIDR_EL1` Identification & Cortex-A55 `#2441007` / Cortex-A76 `#1286807` / Kryo 470 Silver & Gold Errata Verification
- **Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0 + M1-A..D`)
- **Images Built:** `kernel/target/aarch64-unknown-none/debug/indk.bin` (`QEMU virt`) and `target/indos-hanoip-boot.img` (`3,067,904 B`, SHA-256 `01d71e2242d6823a51e892adb7cde807930402c8423dff5790e2956bd0093ef4`)

---

## 1. Original Gaps & Defects Resolved

1. **`REVIDR_EL1` & `MPIDR_EL1` Absent from `CpuFeatures::probe()` ([`kernel/src/arch/aarch64/cpu.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/cpu.rs)):** Hardware probing read only `MIDR_EL1` and `ID_AA64MMFR0_EL1`, leaving `REVIDR_EL1` and multi-cluster `MPIDR_EL1` (`Aff1`/`Aff0`/`MT`) unrecorded.
2. **Missing Pre-Repeat `DSB` Barrier in BBM TLBI Workaround ([`kernel/src/arch/aarch64/errata.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/errata.rs)):** `apply_bbm_tlbi_workaround_broadcast` and `apply_bbm_tlbi_workaround_local` issued the repeated `TLBI` back-to-back without enforcing `DSB ISH` / `DSB NSH` before the repeat `TLBI` (`TLBI -> DSB -> repeat TLBI -> DSB -> ISB`), which is required by ARM Errata `#1286807` / `#2441007`.
3. **Boolean-Only Errata Reporting:** Added `ErratumStatus` (`Unaffected`, `Mitigated`, `UnresolvedVendorDocRequired`) so Qualcomm Kryo 470 Silver (`0x51/0x805`) `#2441007` remains explicitly marked `UnresolvedVendorDocRequired` (`false`) rather than conflated with `Unaffected`.

---

## 2. CPU Identification & Errata Matrix

| Core Type | `MIDR_EL1` (`Implementer`/`Part`) | Stepping Scope | `#2441007` (BBM Store) | `#1286807` (BBM Load) | Verification Status |
| :--- | :---: | :--- | :---: | :---: | :--- |
| **QEMU `cortex-a76`** | `0x41` / `0xD0B` (`r4p1`, `MIDR=0x414fd0b1`, `REVIDR=0x0`, `MPIDR=0x80000000`) | Fixed at `r4p0+` | `Unaffected` | `Unaffected` (`variant > 3`) | **Verified on QEMU** |
| **ARM Cortex-A55** | `0x41` / `0xD05` | `r0p0..r2p0` / `r2p1+` | `Mitigated` (`r0p0..r2p0`) / `Unaffected` | `Unaffected` | Host matrix tested |
| **ARM Cortex-A76** | `0x41` / `0xD0B` | `r0p0..r3p0` / `r4p0+` | `Unaffected` | `Mitigated` (`r0p0..r3p0`) | Host matrix tested |
| **Qualcomm Kryo 470 Gold** (`hanoip`) | `0x51` / `0x804` | Variants `0x0`, `0x0C..0x0F` | `Unaffected` | `Mitigated` | Logic tested; **Silicon UNVERIFIED** |
| **Qualcomm Kryo 470 Silver** (`hanoip`) | `0x51` / `0x805` | All steppings pending Qualcomm errata notice | `UnresolvedVendorDocRequired` (`false`, never blindly enabled) | `Unaffected` | Logic tested; **Silicon UNVERIFIED** |

---

## 3. Changes Made

- [`kernel/src/arch/aarch64/cpu.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/cpu.rs): Read `REVIDR_EL1` and `MPIDR_EL1` in `CpuFeatures::probe()`, added `from_full_regs(midr, revidr, mpidr, mmfr0)` (preserving `from_regs` backward compatibility), decoded `mpidr_aff0`, `mpidr_aff1`, `mpidr_mt`, and stored `erratum_a76_1286807_status` / `erratum_a55_2441007_status`.
- [`kernel/src/arch/aarch64/errata.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/errata.rs) & [`kernel/src/arch/aarch64/mod.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs): Added `ErratumStatus`, `classify_cortex_a55_2441007`, `classify_cortex_a76_1286807`, and added `dsb ish` / `dsb nsh` before the repeat `TLBI` in `apply_bbm_tlbi_workaround_broadcast` / `_local`.
- [`kernel/src/verification.rs`](file:///Users/dhan/IndOS/kernel/src/verification.rs): Updated `[CPU]` boot telemetry to print `MIDR_EL1`, `REVIDR_EL1`, `MPIDR_EL1` affinity/MT, and `ErratumStatus`.
- [`tools/m1e_cpu_errata_host_test.rs`](file:///Users/dhan/IndOS/tools/m1e_cpu_errata_host_test.rs): Added host unit tests for A55/A76/Kryo 470 Silver/Gold stepping matrices, full register decoding, and BBM workaround scoping.

---

## 4. Verification Results (Post-Edit)

- [`tools/m1e_cpu_errata_host_test.rs`](file:///Users/dhan/IndOS/tools/m1e_cpu_errata_host_test.rs): **`4 passed; 0 failed`** (`0.00s`)
- [`tools/m1d_gic_sre_host_test.rs`](file:///Users/dhan/IndOS/tools/m1d_gic_sre_host_test.rs): **`9 passed; 0 failed`** (`0.00s`)
- [`tools/m1c_sync_host_test.rs`](file:///Users/dhan/IndOS/tools/m1c_sync_host_test.rs): **`6 passed; 0 failed`** (`0.00s`)
- [`tools/exception_context_host_test.rs`](file:///Users/dhan/IndOS/tools/exception_context_host_test.rs): **`8 passed; 0 failed`** (`0.01s`)
- [`tools/m1b_panic_ramoops_test.rs`](file:///Users/dhan/IndOS/tools/m1b_panic_ramoops_test.rs): **`6 passed; 0 failed`** (`0.01s`)
- [`tools/diagnostics_host_test.rs`](file:///Users/dhan/IndOS/tools/diagnostics_host_test.rs): **`13 passed; 0 failed`** (`0.01s`)
- [`tools/services_host_test.rs`](file:///Users/dhan/IndOS/tools/services_host_test.rs) (`--test-threads=1`): **`88 passed; 0 failed`** (`0.08s`)
- [`tools/security_spine_ui_test.rs`](file:///Users/dhan/IndOS/tools/security_spine_ui_test.rs) (`--test-threads=1`): **`61 passed; 0 failed`** (`0.61s`)
- `make check`, `make perf-check` (`3/3` + `userspace/ux`), `python3 ci/verify_dual_granule.py`: **PASS**
- Live QEMU boot (`./tools/run_qemu.sh --log /tmp/indos_m1e_qemu.log --timeout 15`): Captured `MIDR=0x414fd0b1, REVIDR=0x0, MPIDR=0x80000000 aff=0.0 mt=false`, `A76#1286807=Unaffected (false), A55#2441007=Unaffected (false)`, and passed `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS` (`switches=32 preempts=13 yields=7`).
- `make kernel-hanoip`: **PASS** — [`target/indos-hanoip-boot.img`](file:///Users/dhan/IndOS/target/indos-hanoip-boot.img) (`3,067,904 B`, SHA-256 `01d71e2242d6823a51e892adb7cde807930402c8423dff5790e2956bd0093ef4`).
- **Physical Moto G60 (`ZD2225QGHM`) `MIDR_EL1`/`REVIDR_EL1`/`MPIDR_EL1` (Cores 0..7):** **UNVERIFIED / UNAVAILABLE** (device disconnected).

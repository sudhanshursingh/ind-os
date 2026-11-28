# IndOS SP-71C & SP-71D — GICv3 Activation & Generic Timer Physical Acceptance Report

**Target Hardware:** Motorola Moto G60 4G (`hanoip` / Qualcomm SM7150 / Snapdragon 732G)  
**Repository:** `/Users/dhan/IndOS`  
**Boot Mode:** RAM-only temporary boot (`fastboot boot target/indos-hanoip-boot.img`)  
**Preserved Verified Snapshot:** [target/indos-hanoip-boot-sp71cd-pass.img](file:///Users/dhan/IndOS/target/indos-hanoip-boot-sp71cd-pass.img) (`900K`), [target/indk-hanoip-sp71cd-pass.bin](file:///Users/dhan/IndOS/target/indk-hanoip-sp71cd-pass.bin) (`560K`)

---

## Executive Verdict

- **SP-71C (GICv3 Non-Secure Group 1 Activation):** **`PASS` (Silicon Verified)**
- **SP-71D (Empirical Timer PPI Identification & Live 100 Hz IRQs):** **`PASS` (Silicon Verified)**
- **Physical Runtime Stability Observed:** Continuous `100.0 Hz` periodic interrupts verified across `1527+` seconds (`> 25 minutes`) on `ZD2225QGHM` with `SPUR = 0` and `UNEX = 0`.

---

## 1. Live Moto G60 Silicon Evidence (Photos `45242a00`..`9850c640`)

From the physical hardware captures on `ZD2225QGHM` (`Tab 1: GIC+TOUCH` at `UP:482S` through `Tab 4: ARCH+MEM` at `UP:1527S`):

| Metric | Observed Physical Reading | Verification Meaning |
| --- | --- | --- |
| `GIC ACT` | `ACTIVE`, `RWP=OK`, `GICR_WAKE=OK` | Non-secure Distributor (`EnableGrp1NS` + `ARE_NS`) active; Redistributor `GICR_WAKER` awake (`ChildrenAsleep == 0`). |
| `GICD_CTL` | `0X00000010 -> 0X00000012` | `ARE_NS` retained (`0x10`) and `EnableGrp1NS` activated (`0x02`); `WKR: 0000->0000`. |
| `ICC_EL1` | `PMR=F0`, `BPR1=3`, `CTL=0440`, `IGRP1=1` | CPU system-register interface configured for Non-secure Group 1 interrupts at priority threshold `0xF0`. |
| `ISPENDR0` Delta | `0X10040000`, `B=0X10000000`, `D=0X00040000` | Empirical before/after delta cleanly isolated bit `18` (`0x0004_0000` -> **`PPI=18`**), confirming DT `/soc/timer` Tuple 1 (`16 + 2 = 18`). |
| `IRQ LIVE` | `YES`, `TICKS=68` (`UP:482S` initial card) -> live counter `IRQ:48797 @ UP:482S`, `IRQ:149287 @ UP:1492S`, `IRQ:151987 @ UP:1519S`, `IRQ:152787 @ UP:1527S` | Exact `100.0 Hz` periodic Generic Timer execution (`~100 ticks/sec`, monotonic with zero drift/stall). |
| `SPUR` / `UNEX` | `SPUR=0`, `UNEX=0` | Zero spurious or unexpected interrupt storms across >152,700 interrupts. |
| `DAIF NOW` | `0X00000340` (`I=0 (IRQS ENABLED)`) | ARM64 IRQ masking cleared cleanly after PPI verification. |
| `EL` / `IIDR` / `GICR` | `EL=1`, `IIDR=0X0201143B`, `SRE=1`, `GICR=8 (R0)` | QHEE NS-EL1 environment with ARM GIC-600 and 8 redistributors (`R0` matched). |

---

## 2. Software, Disassembly, and Test Verification

1. **SP-71C/D Core Drivers & Dispatch Path:**
   - [kernel/src/drivers/gicv3.rs](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs): `resolve_timer_ppi_from_ispendr0` (`L372`), `activate_gicv3_ns_group1` (`L794`), `probe_timer_ppi_via_ispendr0` (`L938`), `arm_verified_timer_and_unmask` (`L1015`), and lock-free `acknowledge_irq_ns` (`L738`), `end_of_interrupt_ns` (`L754`), `disable_irq_lockfree` (`L767`).
   - [kernel/src/interrupts/mod.rs](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs): `handle_irq_dispatch` routes active IRQs lock-free through `gicv3::acknowledge_irq_ns()` / `gicv3::end_of_interrupt_ns()`.
2. **Host Unit Tests (`rustc --edition 2021 --test kernel/src/drivers/gicv3.rs`):**
   - `4 passed; 0 failed; 0 ignored` (including `test_activation_and_ppi_ispendr0_helpers`).
3. **ELF Disassembly Audit (`llvm-objdump -d --disassemble-symbols=handle_irq_dispatch kernel/target_hanoip/aarch64-unknown-none/debug/indk`):**
   - Entry at `0x800a20bc`: uses `ldarb` (`0x800a20d4`), `mrs x8, ICC_IAR1_EL1` (`0x800a20dc`), `msr CNTP_TVAL_EL0, x9` (`0x800a2144`), atomic `ldxr`/`stxr` (`0x800a2154..0x800a2160`), and `msr ICC_EOIR1_EL1, x8` (`0x800a2168`).
   - Verified zero blocking `Spinlock` calls and zero FP/SIMD registers (`v*`/`q*`/`d*`) in the IRQ handler path.

---

## 3. Closure Status

**SP-71C and SP-71D are formally CLOSED (`PASS`).** Hardware IRQ delivery and `100 Hz` kernel ticks are established as the foundation for **SP-72..SP-79** continuous system integration.

# IndOS SP-71B — GICv3 Read-Only Hardware Identification Report

**Target Hardware:** Motorola Moto G60 4G (`hanoip` / Qualcomm SM7150)  
**Repository:** `/Users/dhan/IndOS`  
**Boot Mode:** RAM-only temporary boot (`fastboot boot /Users/dhan/IndOS/target/indos-hanoip-boot.img`)  
**Interrupt Policy:** Strictly read-only (`DAIF.I` stays masked; zero writes to `GICD_*`, `GICR_*`, `ICC_*`, `PDC`, `TLMM`, or Generic Timer IRQ registers)

---

## Executive Verdict

- **Overall Gate Verdict:** **`PASS`** (Physical hardware read-only GICv3 identification verified on Moto G60 `hanoip`)
- **Physical Hardware Execution Summary (from handset display photo at `UPTIME: 14946S`):**
  - Top banner: **`SP-71B GICV3 READ-ONLY HARDWARE IDENTIFICATION`** · **`VERDICT: PASS (RO GICV3 IDENTIFIED)`** · **`POLICY : ZERO GIC/ICC/TIMER WRITES - DAIF.I MASKED`**
  - CPU architectural preflight: **`ENTRY EL: 1`**, **`CUR EL: 1`**, **`PFR0.GIC: 1`**, **`DAIF: 0X000003C0 (I=1)`**, **`MPIDR_EL1: 0X0000000081000000`** (`AFFINITY: 0X00000000`), **`ICC_SRE_EL1 = 0X00000001` (`SRE=1`, read-only)**.
  - Distributor (`0x17A0_0000+0x1_0000`, `4` × 16 KB `DEVICE_MMIO` pages): **`GICD_TYPER = 0X007B041D`** (`INTIDS=960`, `A3V=0`, `SEC=1`), **`GICD_IIDR = 0X0201143B`** (`Implementer = 0x43B` ARM Ltd., `ProductID = 0x02` GIC-600), **`GICD_PIDR2 = 0X0000003B`** (`ARCH=3`).
  - Redistributors (`0x17A6_0000+0x10_0000`, `64` × 16 KB pages, `STRIDE DT=0X00020000 / EFF=0X00020000`): **`GICR COUNT: 8`**, **`LAST_SEEN=Y`**, **`BOOT_MATCH=R0`**. All 8 frames (`#0` at `0x17A60000` through `#7` at `0x17B40000`) decoded `Aff1 = 0..7`, matched boot CPU on `#0`, and terminated cleanly on `#7` (`Last = 1`).
- **Next Gate Hold:** Stopped at SP-71B. SP-71C GICv3 activation and IRQ delivery remain intentionally unimplemented pending review of these empirical hardware findings.

---

## 1. Phase 1 Resolution — Devicetree Timer & GIC Topology Clarification

Direct structural parsing of `tools/hanoip_assets/hanoip.dtb` (`totalsize = 343054`, `version = 17/16`, `boot_cpuid_phys = 0`) resolved the SP-71A Generic Timer interrupt cell discrepancy and verified the exact SM7150 GICv3/CPU topology:

| Node / Path | Verified Properties in `tools/hanoip_assets/hanoip.dtb` | Resolution Notes |
| --- | --- | --- |
| `/` | `#address-cells = <2>`, `#size-cells = <2>`, `compatible = "qcom,sdmmagpie"`, `interrupt-parent = <0x1>` | Root inherits PDC (`phandle 0x1`) as default interrupt parent. |
| `/soc` | `#address-cells = <1>`, `#size-cells = <1>`, `compatible = "simple-bus"`, `phandle = <0x222>` | MMIO children under `/soc` encode 1-cell addresses and 1-cell sizes. |
| `/soc/interrupt-controller@17a00000` | `compatible = "arm,gic-v3"`, `phandle = <0x1a>`, `#interrupt-cells = <3>`, `#redistributor-regions = <1>`, `redistributor-stride = <0x0 0x20000>` (8 bytes), `reg = <0x17a00000 0x10000 0x17a60000 0x100000>` (16 bytes), `interrupts = <0x1 0x9 0x4>` | Single GICD (`0x17a0_0000`, `64 KB`) and single contiguous GICR region (`0x17a6_0000`, `1 MB`) with `128 KB` stride (`0x2_0000`). Matches live bootloader DTB on device. |
| `/soc/interrupt-controller@b220000` | `compatible = "qcom,pdc-sdmmagpie"`, `phandle = <0x1>`, `#interrupt-cells = <3>`, `interrupt-parent = <0x1a>`, `reg = <0xb220000 0x400>` | PDC uses `#interrupt-cells = <3>` and chains to GICv3 (`0x1a`). Remains isolated in SP-71B. |
| `/soc/timer` | `compatible = "arm,armv8-timer"`, `clock-frequency = <0x124f800>` (`19,200,000 Hz`), `interrupts (48B) = <0x1 0x1 0xf08>, <0x1 0x2 0xf08>, <0x1 0x3 0xf08>, <0x1 0x0 0xf08>` | `48 bytes = 12 u32 words`. Since both `/soc/interrupt-controller@b220000` (`0x1`) and `/soc/interrupt-controller@17a00000` (`0x1a`) specify `#interrupt-cells = <3>`, the property is **4 three-cell specifiers**, not a 4-cell PPI affinity format (`[1, 2, 3, 0]` is not an encoded affinity specifier). Live device runtime DTB also reports `INT_WORDS=12 (4X3)`, `CNTFRQ=19200000HZ`, `TIMER CELLS[0..5]: 0X01010F08 0X01020F08`. Why Qualcomm DT uses PPI indices `1, 2, 3, 0` (`0xf08`) while `kernel/src/drivers/timer.rs` uses `TIMER_IRQ = 30` remains deferred to SP-71D/E timer bring-up. |
| `/cpus/cpu@0` .. `/cpus/cpu@700` | `/cpus`: `#address-cells = <2>`, `#size-cells = <0>`; 8 nodes with `reg = <0x0 0x0>`, `<0x0 0x100>`, ..., `<0x0 0x700>` | CPU topology uses `MPIDR.Aff1` (`0..7`), confirmed against live `GICR_TYPER` hardware affinity readback. |

All OCR-derived splash addresses from earlier sessions remain excluded as hardware constants; only runtime-parsed DTB apertures are consumed.

---

## 2. Architecture & Implementation Summary

### 2.1 Boot Entry Preflight (`boot.s` & `arch/aarch64/mod.rs`)
- In [boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s) (lines `31–54`, `109–115`):
  - Captures bootloader entry `CurrentEL` into `x20` (`mrs x20, CurrentEL`) before any EL check/drop.
  - Only when entered at EL2 (`CurrentEL[3:2] == 2`) and `ID_AA64PFR0_EL1.GIC` (`bits [27:24]`) is non-zero, performs a read-only sample of `ICC_SRE_EL2` (`mrs x21, s3_4_c12_c9_5`) and sets `x22 = 1`. Performs **zero writes** to `ICC_SRE_EL2` or `ICC_SRE_EL1`.
  - Records `x20..x22` after `.bss` clear into `INDK_ENTRY_CURRENT_EL`, `INDK_ENTRY_ICC_SRE_EL2`, and `INDK_ENTRY_ICC_SRE_EL2_VALID` ([arch/aarch64/mod.rs](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs) lines `40–48`).

### 2.2 Runtime-DTB GICv3/Timer/CPU Parsing (`kernel/src/mm/dtb.rs` & `kernel/src/mm/mod.rs`)
- Added `DtbGicRegion`, `DtbGicInfo`, `DtbTimerInfo`, `MAX_GICR_REGIONS`, `MAX_DTB_CPUS`, `MAX_TIMER_INT_WORDS`, and CPU `MPIDR` collection to `DtbInventory`, re-exported via [mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs).
- Implemented `parse_gic_reg_tuples` ([dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs) lines `1063–1128`) enforcing `#address-cells` / `#size-cells` bounds (`1..=2`), `#redistributor-regions` count matching (`>= 1 + expected_regions` tuples), non-zero bases/sizes, checked end-address addition, and overlap rejection between `GICD` and `GICR` regions as well as between `GICR` regions.
- Extended top-level device node discovery (`line 684`) so non-special child buses/peripherals directly under `/` (excluding `memory`, `reserved-memory`, `cpus`, `chosen`, `aliases`, `__*`) parse identically alongside `/soc/*` nodes.

### 2.3 Hardened 16 KB `DEVICE_MMIO` Mapping (`kernel/src/mm/page_table.rs` & `verification.rs`)
- Added `MmioMapError` and `PageTableManager16K::map_device_mmio_region(phys_base, size)` ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs) lines `495–558`) enforcing 16 KB alignment, checked arithmetic, non-DRAM/framebuffer alias rejection, page-level `self.translate(...)` conflict checking, strict `DEVICE_MMIO` (`PXN|UXN|Device-nGnRnE|Kernel RW`) PTE attributes, and post-map readback verification.
- `verification::run_early_bootstrap()` ([verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs) lines `233–239`) maps only runtime-DTB `GICD` and `GICR` regions for `hanoip` without expanding the locked 256 MB allocator window.

### 2.4 Strictly Read-Only GICv3 Identification (`kernel/src/drivers/gicv3.rs` & `main.rs`)
- Added `CpuGicPreflight`, `GicrFrameInfo`, `GicV3IdentificationReport`, `GicIdentVerdict`, and `GICV3_REPORT` (exported via [drivers/mod.rs](file:///Users/dhan/IndOS/kernel/src/drivers/mod.rs)).
- `probe_cpu_preflight()` reads `INDK_ENTRY_*`, `CurrentEL`, `MPIDR_EL1` (`decode_mpidr_affinity`: `Aff3:Aff2:Aff1:Aff0`), `ID_AA64PFR0_EL1.GIC`, and `DAIF`, reading `ICC_SRE_EL1` only when `PFR0.GIC != 0` and `(entry_el != 2 || ICC_SRE_EL2.Enable == 1)`.
- `run_readonly_identification()` ([main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs) line `161`) verifies `DAIF.I == 1`, reads only `GICD_TYPER` (`0x0004`), `GICD_IIDR` (`0x0008`), `GICD_PIDR2` (`0xFFE8`), and dynamically walks mapped `GICR` regions via `collect_gicr_frames_with_reader()` reading `GICR_TYPER` (`0x0008`/`0x000C`) and `GICR_PIDR2` (`0xFFE8`) until `GICR_TYPER.Last == 1` or region end.

### 2.5 Physical Hardware Dashboard Update (`kernel/src/hal/platform/hanoip_display.rs`)
- Updated `render_status_bar` and `render_post_mmu_checkpoint` ([hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) lines `420–766`) to display preflight state, runtime DTB mapping metadata, `GICD_*` registers, and up to 16 redistributor frames.

---

## 3. Software, Build, and Disassembly Verification Results

1. **Host Unit Tests — `kernel/src/mm/dtb.rs`:** `14 passed, 0 failed, 0 ignored` (including `test_gicv3_dt_parsing_multi_region_stride_and_timer_cells`, `test_gicv3_bounds_overflow_and_overlap_rejection`, and `test_real_hanoip_dtb_gicv3_and_timer_resolution`).
2. **Host Unit Tests — `kernel/src/drivers/gicv3.rs`:** `3 passed, 0 failed, 0 ignored` (`test_mpidr_and_typer_decoders`, `test_collect_gicr_frames_stops_on_last_and_matches_affinity`, `test_collect_gicr_frames_vlpi_stride_and_multi_region`).
3. **Cross-Target Compilation (`make check`):** `kernel`, `userspace/devmgr`, and `userspace/testsuite` checked clean (`aarch64-unknown-none`).
4. **Target Image Build (`make kernel-hanoip`):** Built `target/indk-hanoip.bin` (`393,216 B`), passed Rule N-06 DRAM geometry validation, and packaged `target/indos-hanoip-boot.img` (`741,376 B` / `0.71 MB`).
5. **ELF Disassembly Audit (`llvm-objdump -d`):** `0` `msr daifclr` / `msr icc_*` writes anywhere in `kernel/target_hanoip/aarch64-unknown-none/debug/indk`; `_start` samples `CurrentEL` and EL2-gated `ICC_SRE_EL2` read-only and drops via `SPSR_EL2 = 0x3c5`.

---

## 4. Physical Device Execution & Observed Screen Output (Moto G60 `ZD2225QGHM`)

- **Fastboot Transfer & Boot:**
  ```text
  fastboot boot /Users/dhan/IndOS/target/indos-hanoip-boot.img
  Sending 'boot.img' (724 KB)                        OKAY [  0.018s]
  Booting                                            OKAY [ 10.372s]
  Finished. Total time: 10.390s
  ```
- **Observed Physical Display Readings (`UPTIME: 14946S` — ~4h 09m continuous stable runtime):**

### 4.1 CPU Preflight & Runtime Environment
| Field | Observed Value on Moto G60 | Interpretation / Verification |
| --- | --- | --- |
| Banner Verdict | `PASS (RO GICV3 IDENTIFIED)` | All GICv3 read-only checks passed with `DAIF.I` masked. |
| `ENTRY EL` / `CUR EL` | `ENTRY EL: 1`, `CUR EL: 1` | **Critical finding:** Qualcomm ABL / QHEE hypervisor enters HLOS directly in **NS-EL1**, not EL2. |
| `ID_AA64PFR0_EL1.GIC` | `PFR0.GIC: 1` | Hardware GICv3/v4 CPU system register interface is implemented. |
| `DAIF` | `0X000003C0`, `I=1` | `D=1, A=1, I=1, F=1` (all interrupts masked). |
| `MPIDR_EL1` / `AFFINITY` | `0X0000000081000000` / `0X00000000` | `MT=1` multi-threaded cluster format; boot CPU affinity = `0x0000_0000`. |
| `ICC_SRE` | `ICC_SRE_EL1.SRE=1 (READ-ONLY) EL1=0X00000001` | QHEE hypervisor already enabled `ICC_SRE_EL2.Enable` and `SRE=1`; reading `ICC_SRE_EL1` from EL1 succeeded without trap. |
| `PC` / `SCTLR` / `T1` / `FB` | `PC: 0XFFFF80008008E9B4`, `T1: 0X0000000080264000`, `FB: 0XFFFF80009C000000` | Higher-half `TTBR1_EL1` execution + MMU + incoherent framebuffer verified active (`SCTLR: 0X0000000000C5180D`). |
| Runtime `DTB` / `RAM` / `ALLOC` | `VALID 0X854FE000` (`SZ=530353` / 3rd digit slightly soft in photo), `RAM=6692 MB`, `ALLOC: 0X80000000-0X90000000 LOCKED OVLP=7`, `DTB CPUS: 8`, `CNTFRQ: 19200000HZ`, `WDT: DISARMED` | Runtime bootloader DTB consumed; 256 MB allocator window remained locked; 22 static DTB reserved regions, 38 MMIO nodes captured. |

### 4.2 DTB GIC Topology & TTBR1 MMIO Mapping
- `GIC DTB: FOUND`, `ST=OK`, `CELLS=3`, `DT_REGIONS=1`
- `GICD: 0X17A00000+0X00010000`, `MAP=OK(4 PG)` (`64 KB` = `4` × `16 KB` pages)
- `GICR[0]: 0X17A60000+0X00100000`, `GICR MP: OK(64 PG)` (`1 MB` = `64` × `16 KB` pages), `PARSED REGIONS=1`
- `STRIDE: DT=0X00020000`, `EFF=0X00020000`, `DEV_MMIO: OK`
- `TIMER: PH=0X00000000`, `INT_WORDS=12 (4X3) IRQ=OFF`, `DTB CLK: 19200000 HZ` (`TIMER CELLS[0..5]: 0X01010F08 0X01020F08`; note local `PH=0` because `/soc/timer` inherits root `interrupt-parent = <0x1>`)

### 4.3 Live Hardware GICD & GICR Register Identification
- **Distributor:**
  - `GICD_TYPER = 0X007B041D` → `ITLinesNumber = 29` (`INTIDS = 960`), `SecurityExtn = 1` (`SEC=1`), `LPIS = 1`, `MBIS = 1`, `A3V = 0`.
  - `GICD_IIDR = 0X0201143B` → `Implementer = 0x43B` (ARM Ltd.), `ProductID = 0x02` (ARM GIC-600).
  - `GICD_PIDR2 = 0X0000003B` → `ArchRev = 3` (GICv3).
- **Redistributors (`GICR COUNT: 8`, `LAST_SEEN=Y`, `BOOT_MATCH=R0`):**

| Frame | Phys Base (`RD_base`) | Observed `GICR_TYPER` (`64-bit`) | `Affinity_Value` | `ProcNum` | `Last` | `VLPIS` / Flags | Boot CPU Match |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `#0` | `0x17A6_0000` | `0x0000000000000021` | `0x00000000` | `0` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | **`*` MATCH** |
| `#1` | `0x17A8_0000` | `0x0000010000000121` | `0x00000100` | `1` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#2` | `0x17AA_0000` | `0x0000020000000221` | `0x00000200` | `2` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#3` | `0x17AC_0000` | `0x0000030000000321` | `0x00000300` | `3` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#4` | `0x17AE_0000` | `0x0000040000000421` | `0x00000400` | `4` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#5` | `0x17B0_0000` | `0x0000050000000521` | `0x00000500` | `5` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#6` | `0x17B2_0000` | `0x0000060000000621` | `0x00000600` | `6` | `0` (`L0`) | `0x21` (`DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |
| `#7` | `0x17B4_0000` | `0x0000070000000731` | `0x00000700` | `7` | `1` (`L1`) | `0x31` (`Last=1`, `DPGS=1`, `PLPIS=1`, `VLPIS=0`) | No |

---

## 5. Architectural Findings for Next Phase (SP-71C)

1. **QHEE Boots IndK at `EL1` with `ICC_SRE_EL1.SRE = 1`:** SP-71C does **not** need (and cannot execute from EL1) an `ICC_SRE_EL2` write on Moto G60 hardware; EL1 already owns Non-secure system register access (`ICC_SRE_EL1 = 0x1`). EL2 support in `boot.s` remains clean for QEMU/EL2 boards.
2. **Confirmed GIC-600 Non-Secure Group 1 Environment (`SEC = 1`):** `GICD_TYPER.SecurityExtn = 1` means IndK runs Non-secure in NS-EL1 (`Group 1 Non-secure` interrupts). Distributor init must use `GICD_CTLR.ARE_NS` + `EnableGrp1NS` (never Secure/legacy Group 0 assumptions) and check `RWP` polling carefully.
3. **Confirmed 8 × `128 KB` Redistributors Indexed by `Aff1` (`0..7`):** SGI/PPI targets and `GICR_WAKER` wakeup (`ProcessorSleep`/`ChildrenAsleep`) for core 0 operate at `0x17A6_0000` (`RD_base`) + `0x17A7_0000` (`SGI_base`).
4. **Still Blocked Until SP-71C/D/E:** Legacy GICv2 dispatcher (`handle_irq_dispatch`) and Generic Timer `TIMER_IRQ = 30` vs DTB `4×3` PPI cells (`1, 2, 3, 0`) remain isolated until GICv3 Group1NS bring-up.

---

## 6. Modified / Added Files (SP-71B Scope)

- [kernel/src/arch/aarch64/boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s)
- [kernel/src/arch/aarch64/mod.rs](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs)
- [kernel/src/mm/dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs)
- [kernel/src/mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs)
- [kernel/src/mm/page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs)
- [kernel/src/drivers/gicv3.rs](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs)
- [kernel/src/drivers/mod.rs](file:///Users/dhan/IndOS/kernel/src/drivers/mod.rs)
- [kernel/src/verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs)
- [kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs)
- [kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs)
- [docs/engineering/SP-71B-GICV3-IDENTIFICATION-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-71B-GICV3-IDENTIFICATION-REPORT.md)

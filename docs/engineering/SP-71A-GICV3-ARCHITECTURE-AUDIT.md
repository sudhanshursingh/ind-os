# IndOS SP-71A — GICv3 Architecture & Mapping Audit (Read-Only)

**Milestone:** SP-71A — Interrupt Controller Readiness Audit  
**Target Hardware:** Motorola Moto G60 4G (`hanoip`), Qualcomm Snapdragon 732G (`SM7150`)  
**Repository:** `/Users/dhan/IndOS`  
**Audit Date:** 2026-11-27  
**Decision for SP-71B:** **CONDITIONAL GO** *(Do **NOT** access GIC MMIO or enable interrupts yet. Proceed only under the strict pre-checks in §10 after obtaining uncorrupted runtime `GICD`/`GICR` hex confirmation.)*

---

## 1. Runtime vs. Offline DTB GICD & GICR Register Ranges

### Offline Verified DTB Values ([tools/hanoip_assets/hanoip.dtb](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dtb), [hanoip.dts](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dts#L411-L429))
Raw FDT inspection of `/soc/interrupt-controller@17a00000`:
- `compatible = "arm,gic-v3"`
- **`GICD` (Distributor) `reg[0]`:** physical base `0x17A0_0000`, size `0x0001_0000` (`64 KB`, `4 × 16 KB` pages)
- **`GICR` (Redistributor) `reg[1]`:** physical base `0x17A6_0000`, size `0x0010_0000` (`1 MB`, `64 × 16 KB` pages)
- **`#redistributor-regions`:** `1`
- **`redistributor-stride`:** `0x0002_0000` (`128 KB` per CPU = `64 KB` `RD_base` + `64 KB` `SGI_base`; `8 cores × 128 KB = 0x10_0000`)
- **`interrupts` (GIC maintenance PPI):** `<0x1, 0x9, 0x4>` (PPI 9 = INTID `25`, level high)
- Companion wakeup controller `/soc/interrupt-controller@b220000`: `compatible = "qcom,pdc-sdmmagpie"`, `reg = 0x0B22_0000 + 0x400`. *(Not required for core local timer PPI in SP-71B..D; leave unmapped and untouched.)*

Matches [kernel/src/hal/platform/hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs#L14) (`HANOIP_PDC_GIC_BASE = 0x17a0_0000`).

### Physical Runtime Evidence Status (Critical Gap)
- The SP-70B physical dashboard confirmed `38` MMIO nodes, `GICv3: Not mapped`, and `TIMER: 19200000HZ`, while the bundled offline DTB was `343,054` bytes vs. the bootloader-supplied runtime DTB of `536,353` bytes.
- Exact runtime `GICD` and `GICR` hex addresses from the phone photograph are **not verified without OCR corruption**, and SP-70B's single-line `draw_mmio_row()` in [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs#L363-L398) did not print `aux_base` / `aux_size` (`GICR`).
- **Rule:** SP-71B must obtain `GICD`/`GICR` dynamically from runtime `HARDWARE_INVENTORY` (plus visually display uncorrupted `base+size` & `aux_base+aux_size` on screen) rather than blindly hardcoding OCR strings.

---

## 2. GICv3 Redistributor (`GICR`) & CPU Affinity Topology

### Verified CPU Topology ([hanoip.dts](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dts#L15-L260) & raw `hanoip.dtb`)
SM7150 exposes **8 CPU cores** (`enable-method = "psci"`):
- `cpu@0` .. `cpu@700` have DT `reg` values: `0x000`, `0x100`, `0x200`, `0x300`, `0x400`, `0x500`, `0x600`, `0x700`.
- **Affinity encoding:** Core numbering is in **`Aff1` (`MPIDR_EL1[15:8]` = `0..7`)**, with `Aff3 = 0, Aff2 = 0, Aff0 = 0`—**not** `Aff0 = 0..7`.

### Required Redistributor Discovery Strategy
1. Read current core `MPIDR_EL1`: extract `affinity = (aff3 << 24) | (aff2 << 16) | (aff1 << 8) | aff0`.
2. Iterate `offset` across `[0 .. gicr_size)` stepping by `redistributor_stride` (`0x2_0000` default if DT stride verified `0x2_0000`):
   - At `rd_base = phys_to_kernel_ptr(gicr_phys + offset)`:
   - Read 64-bit `GICR_TYPER` (`rd_base + 0x0008`):
     - `typer[63:32]` is the redistributor's `Affinity_Value`.
     - `typer[4]` is `Last` (stop iteration after checking if `Last == 1`).
   - Optionally validate `GICR_PIDR2` (`rd_base + 0xFFE8` or `0xFE8` per architecture: `ArchRev[7:4] == 0x3` for GICv3).
   - Select the frame where `typer[63:32] == affinity`.
3. **Wake Protocol (`GICR_WAKER` at `rd_base + 0x0014`) — Mandatory Before PPI/Sysregs:**
   - Read `GICR_WAKER`. Clear `ProcessorSleep` (bit `1`).
   - Poll `ChildrenAsleep` (bit `2`) with a bounded timeout until `0`. *(Without clearing `ProcessorSleep`, GICv3 redistributor refuses to forward PPIs/SGIs to the CPU interface.)*
4. **SGI/PPI Frame (`sgi_base = rd_base + 0x1_0000`):**
   - Notice `0x1_0000` (`64 KB`) offset cleanly equals `4 × 16 KB` pages into each `128 KB` stride.
   - Controls PPI (`INTID 16..31`) group (`GICR_IGROUPR0` `+0x0080`), enable (`GICR_ISENABLER0` `+0x0100`), pending (`GICR_ISPENDR0` `+0x0200`), priority (`GICR_IPRIORITYR` `+0x0400`), and config (`GICR_ICFGR1` `+0x0C04`).

### Existing SMP Code Gap
- [kernel/src/smp/core.rs](file:///Users/dhan/IndOS/kernel/src/smp/core.rs#L8) hardcodes `pub const MAX_CPUS: usize = 4;`, whereas SM7150 has `8` cores (`Aff1 = 0..7`). Even on single-core bring-up, the boot core can carry any valid `Aff1` (e.g., if boot happens on a specific cluster/core), so redistributor lookup must match `MPIDR_EL1` dynamically rather than assuming index `0`.

---

## 3. Existing `TTBR1_EL1` Mapping Implementation & Gaps ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs))

### Current `map_kernel_identity()` Coverage ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L388-L480))
- Maps `PHYS_DIRECT_MAP` (`0xFFFF_8000_0000_0000 + phys`) using `PageTableManager16K` (`16 KB` granule, `32 MB` L2 blocks and `16 KB` L3 pages):
  - QEMU UART `0x0900_0000` and QEMU GICv2 `0x0800_0000`, `0x0801_0000` (`DEVICE_MMIO`, `16 KB` pages).
  - SM7150 DRAM `0x8000_0000..0x8800_0000`.
  - SM7150 GCC (`0x0010_0000..0x0016_0000`), QUP SE6 (`0x00A8_0000..0x00B0_0000`), TLMM (`0x0340_0000..0x03A0_0000`), APCS WDT (`0x17C1_0000`, `1 × 16 KB` page), and SimpleFB (`0x9C00_0000`, `32 MB` block).
- **Exact GICv3 Gaps:**
  - `0x17A0_0000..0x17A1_0000` (`GICD`, `64 KB`) is **unmapped** in `TTBR1_EL1` and `TTBR0_EL1`.
  - `0x17A6_0000..0x17B6_0000` (`GICR`, `1 MB`) is **unmapped** in `TTBR1_EL1` and `TTBR0_EL1`.

### Alignment & Granularity Check (16 KB Kernel Granule)
- `GICD` base `0x17A0_0000` and size `0x1_0000` are exact multiples of `PAGE_SIZE_16K` (`0x4000`) → maps cleanly via `4` calls to `PageTableManager16K::map_page`.
- `GICR` base `0x17A6_0000` and size `0x10_0000` are exact multiples of `PAGE_SIZE_16K` (`0x4000`) → maps cleanly via `64` calls to `PageTableManager16K::map_page` (note: `0x17A6_0000` is **not** 32 MB-aligned, so `map_block_32m` cannot be used and must assert/not be called).
- Note on `map_kernel_identity()`: adding GICD (`4` L3 entries) + GICR (`64` L3 entries) stays within the same existing L2 table covering `0x1600_0000..0x1800_0000` (`WDT 0x17C1_0000` already allocates the L1/L2/L3 path near `0x17C0_0000`; `0x17A0_0000` shares L2 index `(0x17A0_0000 >> 25) & 0x7FF = 11` with `0x17C1_0000`, needing at most 0–1 extra L3 frame = `<= 16 KB`).

### Required Memory Attributes ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L50-L90))
- Use **`PageTableFlags::DEVICE_MMIO`** (`PTE_VALID | PTE_PAGE | PTE_ATTR_DEVICE | PTE_AP_RW_KERNEL | PTE_AF | PTE_PXN | PTE_UXN`):
  - `MAIR_EL1` Attr `0` (`0x00`) = `Device-nGnRnE` (non-gathering, non-reordering, no early write acknowledgement — mandatory for GIC MMIO registers!).
  - Kernel RW only (`AP = 0b00`), non-executable at EL1 and EL0 (`PXN = 1`, `UXN = 1`).
  - Access exclusively via `mm::page_table::phys_to_kernel_ptr::<u32/u64>(phys)` (`0xFFFF_8000_...`).
- **Hard requirement:** Do **not** modify `page_table.rs` during SP-71A; defer mapping addition to SP-71B after runtime GIC range confirmation.

---

## 4. GICv3 System Register Interface (`ICC_*_EL1`) & EL2 Trap Prerequisite

SM7150 GICv3 requires the ARMv8 system-register CPU interface (`ICC_*_EL1`) rather than GICv2 memory-mapped `GICC` registers:

1. **Architectural Feature Check Before Any `ICC_*` Access:**
   - Read `ID_AA64PFR0_EL1` bits `[27:24]` (`GIC`): must be `0b0001` (`GICv3` system register interface implemented) before executing any `ICC_*_EL1` instruction; otherwise `ICC_*` access traps as an Undefined Instruction.
2. **CRITICAL EL2 Enable Prerequisite (`boot.s` vs. Firmware EL2):**
   - Look at [kernel/src/arch/aarch64/boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s#L32-L67): when `_start` enters at **EL2**, `.Ldrop_from_el2` programs `HCR_EL2 = (1 << 31)` (`RW=1`), `CPTR_EL2 = 0`, `CNTHCTL_EL2 |= 3`, `CNTVOFF_EL2 = 0`, and `eret`s to EL1 — **without configuring `ICC_SRE_EL2` (`S3_4_C12_C9_5`)!**
   - Under the ARMv8 GICv3 Architecture Specification, if an EL2 hypervisor/stub drops to EL1 with `ICC_SRE_EL2.Enable (bit 3) == 0` or `ICC_SRE_EL2.SRE (bit 0) == 0`, then **any EL1 access to `ICC_SRE_EL1`, `ICC_PMR_EL1`, `ICC_IGRPEN1_EL1`, `ICC_IAR1_EL1`, or `ICC_EOIR1_EL1` traps back to EL2** (and IndK installs no EL2 vector table!).
   - Furthermore, if Qualcomm ABL already dropped to EL1 beneath a resident EL2 hypervisor (e.g., QHEE/Gunyah managing `hyp_region@85700000`), `boot.s` starts directly at `.Lin_el1` and the resident EL2 controls `ICC_SRE_EL2`.
   - **Action before SP-71C:** Inspect `CurrentEL` on `hanoip` (via diagnostic telemetry in SP-71B) and ensure `.Ldrop_from_el2` in `boot.s` sets `ICC_SRE_EL2.SRE | Enable` (bits `0` and `3`, plus ensuring `HCR_EL2.IMO == 0` / `FMO == 0`) if IndK enters at EL2.
3. **Minimal EL1 CPU Interface Registers Needed (SP-71C):**
   - `ICC_SRE_EL1` (`S3_0_C12_C12_5`): set `SRE (bit 0) = 1`, verify via `isb` + readback that `SRE == 1`.
   - `ICC_PMR_EL1` (`S3_0_C4_C6_0`): set priority mask (e.g., `0xFF` unmasked or `0xF0`) while `DAIF.I` stays masked.
   - `ICC_BPR1_EL1` (`S3_0_C12_C12_3`): set binary point `0`.
   - `ICC_CTLR_EL1` (`S3_0_C12_C12_4`): inspect/configure EOImode (`0` for combined priority drop + deactivate).
   - `ICC_IGRPEN1_EL1` (`S3_0_C12_C12_7`): enable Group 1 interrupts (`1`).
   - Dispatch path: `ICC_IAR1_EL1` (`S3_0_C12_C12_0`) -> handle IRQ -> `ICC_EOIR1_EL1` (`S3_0_C12_C12_1`).

---

## 5. Exception Vectors & EL1/EL0 IRQ Handling

Audited in [exceptions.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s#L16-L254), [user_trap.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/user_trap.s#L155-L222), [arch/aarch64/mod.rs](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs#L39-L96), and [main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L125-L140):

- **VBAR_EL1 Installation:** `boot.s:84` installs physical `__vector_table`; `transition_to_higher_half()` ORs `VBAR_EL1` and `SP` with `0xFFFF_8000_0000_0000` (`__vector_table` lives inside `.vectors` in `KERNEL_CODE`, `RO | UXN`, `PXN=0`, 2048-byte aligned).
- **EL1 IRQ Vector:** `vec_curr_el_spx_irq` (`offset 0x280`, [exceptions.s:51-52](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s#L51-L52)) branches to `common_irq_entry` (saves `x0..x30`, `elr_el1`, `spsr_el1` into a 272-byte 16B-aligned frame, calls `handle_irq_dispatch()`, restores, `eret`).
- **EL0 IRQ Vector:** `vec_lower_el_a64_irq` (`offset 0x480`, [exceptions.s:72-73](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s#L72-L73)) branches to `common_lower_el_irq_entry` -> `handle_lower_el_irq()`.
- **Vector / Context Gaps Observed:**
  1. `common_irq_entry` does **not** save/restore NEON/FP registers (`q0..q31`, `fpsr`, `fpcr`), assuming no SIMD instructions run inside `handle_irq_dispatch()`. Safe while IRQ handler uses integer/sysreg only, must be documented/guarded or compiler `-C target-feature=-neon` verified before complex Rust code runs in IRQ.
  2. `vec_curr_el_sp0_irq` routes to `common_exception_entry` (fatal panic); IndK runs in EL1h (`SP_EL1`), which uses `spx` vectors cleanly.
  3. **SP-71A verification:** `panic_exception()` (`common_exception_entry` -> `handle_early_exception`) now renders crimson `ID`/`ELR`/`ESR`/`FAR` diagnostics safely via `AT S1E1W`.

---

## 6. Interrupt Masking, Dispatch & Synchronization Dependencies

Audited in [interrupts/mod.rs](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs#L1-L159), [drivers/gicv2.rs](file:///Users/dhan/IndOS/kernel/src/drivers/gicv2.rs#L1-L168), and [sync/spinlock.rs](file:///Users/dhan/IndOS/kernel/src/sync/spinlock.rs#L1-L125):

1. **`hanoip` Mask Guard (`interrupts/mod.rs:31-39, 64-72`):**
   - Both `enable_interrupts()` and `restore_interrupts()` early-return on `PLATFORM == "hanoip"`. Hardware IRQs stay masked (`DAIF.I = 1`) — good safety gate while GICv3 is absent.
2. **GICv2 Coupling in `handle_irq_dispatch()` (`interrupts/mod.rs:125-159`) — CRITICAL BUG IF IRQS ARE UNMASKED:**
   - `init_interrupts()` and `handle_irq_dispatch()` directly call `crate::drivers::gicv2::GIC.lock()` (`acknowledge_irq()`, `end_of_interrupt()`).
   - On `hanoip`, `GIC` bases are `(0, 0)`, so `acknowledge_irq()` returns `1023` (`SPURIOUS_IRQ`) **without reading `ICC_IAR1_EL1` or clearing any GICv3 active/pending state**. Unmasking IRQs before replacing this with a GICv3 driver would cause an immediate **level-triggered IRQ storm**.
   - **HAL Trait Gap:** [hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs#L72-L94) defines `HanoipIrqController`, which is currently a stub returning `Ok(0)`/`Ok(())`, and `interrupts/mod.rs` bypasses the `IrqController` trait altogether to lock `gicv2::GIC` directly.
3. **Lock Discipline (`Spinlock` vs `lock_irqsave`):**
   - `Spinlock::lock_irqsave()` ([spinlock.rs:55-71](file:///Users/dhan/IndOS/kernel/src/sync/spinlock.rs#L55-L71)) saves `DAIF`, sets `DAIF.I=1`, and `Drop` calls `restore_interrupts(prev_daif)`. Because `restore_interrupts` currently early-returns on `hanoip`, `IrqSafeSpinlockGuard` works safely when IRQs are masked, and must only restore `DAIF.I` on `hanoip` once GICv3 is live.
   - `SYSTEM_TICKS` and `SPURIOUS_INTERRUPTS` are lock-free `AtomicU64`.
   - `FRAME_ALLOCATOR`, `HARDWARE_INVENTORY`, `CONSOLE`, and `HEAP` use non-irqsave `Spinlock::lock()` in multiple places (`mm/mod.rs`, `console.rs`), meaning IRQ handlers **must never** touch heap/console/frame-allocator locks (`INV-INT-002`)! (In SP-71D, keep the timer ISR purely atomic/sysreg + GICv3 `ICC_IAR1_EL1`/`ICC_EOIR1_EL1` lock-free.)

---

## 7. Generic Timer PPI Anomaly & Verification Requirements

Audited in [drivers/timer.rs](file:///Users/dhan/IndOS/kernel/src/drivers/timer.rs#L1-L78) and `tools/hanoip_assets/hanoip.dtb` (`/soc/timer`):

- `drivers/timer.rs:8` defines `pub const TIMER_IRQ: u32 = 30;` (standard ARM GIC NS EL1 Physical Timer PPI `14` -> INTID `16 + 14 = 30`).
- **CRITICAL DT DISCREPANCY:** Bundled `tools/hanoip_assets/hanoip.dtb` `/soc/timer` (`compatible = "arm,armv8-timer"`, `clock-frequency = 19,200,000 Hz`) has `interrupts` raw cells:
  ```text
  [0x1, 0x1, 0xf08]   // tuple 0: PPI 1 (INTID 17), mask 0xf, level-LOW (8)
  [0x1, 0x2, 0xf08]   // tuple 1: PPI 2 (INTID 18), mask 0xf, level-LOW (8)
  [0x1, 0x3, 0xf08]   // tuple 2: PPI 3 (INTID 19), mask 0xf, level-LOW (8)
  [0x1, 0x0, 0xf08]   // tuple 3: PPI 0 (INTID 16), mask 0xf, level-LOW (8)
  ```
- **Risk:** Some Qualcomm downstream DTBs use non-standard `arm,armv8-timer` PPI indices (`1, 2, 3, 0`) relative to standard ARM SBSA (`29, 30, 27, 26`), and also set trigger flags `0xf08` (level-LOW). Hardcoding `TIMER_IRQ = 30` without hardware verification risks enabling the wrong PPI bit in `GICR_ISENABLER0` (`INTID 30` vs `INTID 18`!).
- **Safe Non-Destructive Resolution Method (SP-71D, BEFORE unmasking `DAIF.I`):**
  1. Ensure `CNTP_CTL_EL0` (`ENABLE=1, IMASK=0`) expires while **`DAIF.I` remains masked (`1`)** (`CNTP_CTL_EL0.ISTATUS == 1`).
  2. Read **`GICR_ISPENDR0` (`SGI_base + 0x0200`)** directly! Hardware will assert the exact PPI bit (`16..31`) in `GICR_ISPENDR0` corresponding to the wired NS EL1 physical timer line—giving 100% silicon truth before unmasking `DAIF.I`.
- **Also verify polarity/safety on `timer::init_timer`:** Notice [verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs#L150) ALREADY calls `interrupts::init_interrupts()` -> `timer::init_timer(100)` during early bootstrap (currently safe only because `DAIF.I = 1` and `GIC` bases are `0`). Do not enable PPI in `GICR_ISENABLER0` until `TIMER_IRQ` is confirmed and `handle_irq_dispatch()` calls GICv3 `ICC_EOIR1_EL1` + `timer::reload_timer()`.

---

## 8. Implementation Dependencies Summary

| Prerequisite | Current State | Owner Milestone |
|---|---|---|
| Uncorrupted runtime `GICD` + `GICR` hex addresses from runtime DTB (`536,353` B) | Offline known (`0x17A0_0000` / `0x17A6_0000`), runtime OCR unconfirmed | **SP-71B Pre-Gate** |
| Read-only `CurrentEL` & `ID_AA64PFR0_EL1.GIC` architectural probe | Not yet displayed on dashboard | **SP-71B** |
| `boot.s` `ICC_SRE_EL2` enablement if kernel enters at EL2 | Missing in `.Ldrop_from_el2` | **SP-71B/C** |
| TTBR1 `DEVICE_MMIO` mapping for runtime-validated `GICD` + `GICR` | Unmapped in `page_table.rs` | **SP-71B** |
| Dedicated `drivers/gicv3.rs` driver (`GICD_TYPER`, `GICR_TYPER` walk, `GICR_WAKER`, `ICC_*_EL1`) | Only `gicv2.rs` & stub `HanoipIrqController` exist | **SP-71B / SP-71C** |
| Decouple `interrupts/mod.rs` from hardcoded `gicv2::GIC` | Hardcoded to `gicv2` | **SP-71C** |
| Empirical `GICR_ISPENDR0` PPI ID verification for `CNTP` | DT says PPI `2`/`18` vs SBSA `30` | **SP-71D** |

---

## 9. Key Safety Risks Identified

1. **Unverified OCR Address Mapping Risk:** Mapping corrupted OCR addresses into `page_table.rs` could alias non-GIC SoC MMIO or reserved regions and trigger SError / bus aborts on read.
2. **EL2 Trap on `ICC_*_EL1`:** Accessing `ICC_SRE_EL1` when `ICC_SRE_EL2.Enable == 0` causes an EL2 trap into uninitialized EL2 vectors if IndK dropped from EL2 without enabling SRE at EL2.
3. **IRQ Storm / Hang on First Unmask:** Unmasking `DAIF.I` while `handle_irq_dispatch()` uses `gicv2::GIC` (base `0`), wrong `TIMER_IRQ`, or missing `ICC_IAR1_EL1` / `ICC_EOIR1_EL1` / `reload_timer()` will wedge CPU0 in an infinite interrupt loop.
4. **SGI/PPI Failure Without `GICR_WAKER`:** Skipping `GICR_WAKER.ProcessorSleep = 0` prevents redistributor interrupt delivery.
5. **Locking Inside ISR:** Calling `CONSOLE`, `HEAP`, or `FRAME_ALLOCATOR` locks from an IRQ handler risks deadlock if interrupted code holds them.
6. **Watchdog Regression Risk:** Any loop waiting on `GICR_WAKER` or PPI ticks must stay bounded and continue `qcom_watchdog::pet()`.

---

## 10. Ordered SP-71B Implementation Plan (Read-Only Identification)

1. **Pre-Gate — Runtime GIC & Architectural Visibility:**
   - Update SP-70B/71B diagnostic view ([hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs)) to print **both** primary (`GICD`) and `aux` (`GICR`) `base + size` from runtime `HARDWARE_INVENTORY`, plus read-only `ID_AA64PFR0_EL1.GIC`, `MPIDR_EL1`, and boot `CurrentEL` (recorded before EL2->EL1 drop in `boot.s` if applicable). Confirm runtime addresses match `0x17A0_0000` (`0x1_0000`) and `0x17A6_0000` (`0x10_0000`) from an uncorrupted capture.
2. **DTB-Validated TTBR1 Device Mapping (Still Zero GIC Writes):**
   - In `page_table.rs` / early platform setup, map the runtime-validated `GICD` and `GICR` apertures into `TTBR1_EL1` using `PageTableFlags::DEVICE_MMIO` (`16 KB` `map_page` entries, alignment-checked, rejecting `base == 0` or unaligned ranges).
3. **Read-Only GICD & GICR Probe (`drivers/gicv3.rs`):**
   - Keep `DAIF.I = 1`, zero GICD control writes (`GICD_CTLR` untouched), zero `GICR_WAKER` writes, and zero `ICC_*` accesses yet.
   - Read and display on dashboard:
     - `GICD_TYPER` (offset `0x0004`, ITLinesNumber, SecurityExtn, A3V), `GICD_IIDR` (`0x0008`), `GICD_PIDR2` (`0xFFE8`).
     - Walk `[GICR_BASE .. GICR_BASE + GICR_SIZE)` by stride `0x2_0000`: read `GICR_TYPER` (`+0x0008`) and `GICR_PIDR2` (`+0xFFE8`), count redistributors until `Last == 1`, and verify which redistributor matches boot core `MPIDR_EL1` affinity (`Aff3:Aff2:Aff1:Aff0`).
4. **Physical Acceptance of SP-71B:**
   - RAM-only `fastboot boot`, zero SErrors/panics, valid `GICv3` `ArchRev == 3` in `GICD_PIDR2`/`GICR_PIDR2`, and matching boot core redistributor found on screen—before authorizing **SP-71C (`ICC_SRE_EL2` + `ICC_*_EL1` + `GICR_WAKER` setup)** and **SP-71D (Timer `GICR_ISPENDR0` check & controlled PPI delivery)**.

---

## 11. Explicit GO / NO-GO Decision for SP-71B

**Decision: `CONDITIONAL GO` (NO-GO on any hardcoded addresses or register writes; GO strictly for SP-71B read-only identification once uncorrupted runtime GICD/GICR verification is included).**

- **Why not unconditional GO:** Runtime `GICD`/`GICR` hex addresses from the `536,353`-byte runtime DTB could not be verified verbatim from the OCR-corrupted transcription, and `CurrentEL` / `ID_AA64PFR0_EL1.GIC` / `MPIDR_EL1` must be observed before touching `ICC_*` system registers or enabling interrupts.
- **Why not full NO-GO:** All architectural prerequisites are cleanly understood (`16 KB` `DEVICE_MMIO` page alignment works cleanly at `0x17A0_0000`/`0x17A6_0000`, `VBAR_EL1` & IRQ vector stacks exist, `DAIF.I` remains safely masked on `hanoip`), making a **bounded, read-only SP-71B identification step** completely safe if driven from validated runtime DTB bounds.

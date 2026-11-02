# Dual-Granule Translation Architecture: 16 KB Kernel & 4 KB Userspace Feasibility Study

**Document ID:** INDOS-ARCH-DUAL-GRANULE  
**Version:** 1.0.0.0  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & ARM64 Architecture Specialist  
**Target Hardware:** Qualcomm Snapdragon 732G (SM7150 / Motorola Moto G60) & ARM64 QEMU virt  
**Standard:** Rules N-01, N-02, N-03, N-04, N-10, N-13  
**Status:** Feasibility Study & Architectural Blueprint

---

## 1. Executive Summary

This study investigates whether Ind OS can operate with an **asymmetric dual-granule translation architecture**:
* **Kernel Space (`TTBR1_EL1`):** Native **16 KB** translation granule (`TG1 = 16 KB`).
* **User Space (`TTBR0_EL1`):** Standard **4 KB** translation granule (`TG0 = 4 KB`).

### Primary Determination:
**The dual-granule architecture is fully supported by the ARMv8-A architecture and Qualcomm SM7150 silicon.** 

ARMv8-A explicitly decouples translation granules for the lower address space (`TTBR0_EL1`) and upper address space (`TTBR1_EL1`) inside the `TCR_EL1` register. Operating with a 16 KB kernel and 4 KB userspace provides an optimal compromise:
1. **Kernel High Performance:** 16 KB kernel pages maximize TLB coverage, speed up kernel buffer zeroing and copying, reduce page table walk depths, and streamline large memory mapping.
2. **Userspace Compatibility & Efficiency:** 4 KB userspace pages eliminate internal memory fragmentation for lightweight microkernel tasks, enable fine-grained capability isolation, and guarantee 100% ABI alignment with standard applications, libraries, and ELF segments.

---

## 2. Hardware Architecture & Register Foundations

### 2.1 The `TCR_EL1` Dual-Granule Specification
In ARMv8-A (ARM DDI 0487), the `TCR_EL1` register provides independent granule configuration bits for `TTBR0_EL1` and `TTBR1_EL1`:

```text
 31 30 29 28 27 26 25 24 23 22 21 16 15 14 13 12 11 10 9 8  7  6  5    0
+-----+-----+-----+-----+---+--+-----+-----+-----+-----+----+---+--+--------+
| TG1 | SH1 |ORGN1|IRGN1|EPD|A1|T1SZ | TG0 | SH0 |ORGN0|IRGN|EPD|Re|  T0SZ  |
|0b01 |0b11 |0b01 |0b01 | 0 | 0| 16  |0b00 |0b11 |0b01 |0b01| 0 |sv|   16   |
+-----+-----+-----+-----+---+--+-----+-----+-----+-----+----+---+--+--------+
 (16KB) (Inner) (WB)  (WB)       (48b) (4KB) (Inner) (WB)  (WB)      (48b)
```

#### Bitfield Encodings:
* **`TG0` (Bits [15:14]):** Controls the Lower VA translation granule (`TTBR0_EL1`):
  * `0b00`: **4 KB translation granule**
  * `0b01`: 64 KB translation granule
  * `0b10`: 16 KB translation granule
* **`TG1` (Bits [31:30]):** Controls the Upper VA translation granule (`TTBR1_EL1`):
  * `0b01`: **16 KB translation granule**
  * `0b10`: 4 KB translation granule
  * `0b11`: 64 KB translation granule

> [!IMPORTANT]
> Notice the asymmetric bit encodings specified by ARM: For `TG0`, 4 KB is `0b00` and 16 KB is `0b10`. For `TG1`, 16 KB is `0b01` and 4 KB is `0b10`. Programming `TCR_EL1` with `TG0 = 0b00` and `TG1 = 0b01` configures native dual-granule translation in a single atomic register write.

### 2.2 Silicon Capability Verification (`ID_AA64MMFR0_EL1`)
Both the big cores (ARM Cortex-A76) and LITTLE cores (ARM Cortex-A55) in the Qualcomm Snapdragon 732G physically implement both granules:
* `TGran4` (bits [31:28]): `0b0000` $\rightarrow$ 4 KB supported at EL1 and EL0.
* `TGran16` (bits [23:20]): `0b0001` $\rightarrow$ 16 KB supported at EL1 and EL0.

### 2.3 Early-Boot Hardware Capability Probe
The kernel can deterministically verify hardware support prior to enabling the MMU via an early assembly probe:

```assembly
// Safe early-boot hardware capability probe
probe_mmu_granules:
    mrs x0, id_aa64mmfr0_el1
    
    // Check 4 KB support (bits 31:28 must be 0b0000)
    ubfx x1, x0, #28, #4
    cbnz x1, .L_err_no_4k
    
    // Check 16 KB support (bits 23:20 must be 0b0001 or 0b0010)
    ubfx x2, x0, #20, #4
    cbz x2, .L_err_no_16k
    
    ret

.L_err_no_4k:
    // Trap: 4 KB unsupported
    b .L_err_no_4k

.L_err_no_16k:
    // Trap: 16 KB unsupported
    b .L_err_no_16k
```

---

## 3. Translation Table Geometry & Mechanics

Under the dual-granule architecture, the hardware MMU's translation table walker uses different index shifts and table geometries depending on the target address:

| Translation Parameter | Userspace Regime (`TTBR0_EL1`) | Kernel Regime (`TTBR1_EL1`) |
|---|---|---|
| **Translation Granule** | **4 KB** ($4,096 \text{ bytes}$) | **16 KB** ($16,384 \text{ bytes}$) |
| **Virtual Address Range** | `0x0000_0000_0000_0000 .. 0x0000_7FFF_FFFF_FFFF` | `0xFFFF_0000_0000_0000 .. 0xFFFF_FFFF_FFFF_FFFF` |
| **Page Table Size** | $4 \text{ KB}$ ($512 \text{ entries} \times 8 \text{ bytes}$) | $16 \text{ KB}$ ($2,048 \text{ entries} \times 8 \text{ bytes}$) |
| **Index Shift Radix** | 9 bits per level | 11 bits per level |
| **Page Offset** | 12 bits ([11:0]) | 14 bits ([13:0]) |
| **Level 0 (L0)** | Bits [47:39] (9 bits, 512 entries) | Bit [47] (1 bit, 2 entries) |
| **Level 1 (L1)** | Bits [38:30] (9 bits, 512 entries, 1 GB block) | Bits [46:36] (11 bits, 2048 entries, 32 GB block) |
| **Level 2 (L2)** | Bits [29:21] (9 bits, 512 entries, 2 MB block) | Bits [35:25] (11 bits, 2048 entries, 32 MB block) |
| **Level 3 (L3)** | Bits [20:12] (9 bits, 512 entries, 4 KB page) | Bits [24:14] (11 bits, 2048 entries, 16 KB page) |

---

## 4. Context Switching, ASID Management & Scheduling

### 4.1 Process Context Switching
During an EL0 context switch between Process A and Process B:
1. The kernel updates `TTBR0_EL1` with the new process's root table physical address and its ASID:
   ```rust
   // Swap user address space without touching kernel space
   pub unsafe fn switch_user_space(new_ttbr0: usize, asid: u16) {
       let val = ((asid as u64) << 48) | (new_ttbr0 as u64 & 0x0000_FFFF_FFFF_F000);
       asm!(
           "msr ttbr0_el1, {0}",
           "isb",
           in(reg) val,
           options(nostack)
       );
   }
   ```
2. **`TTBR1_EL1` is NOT Modified:** The kernel address space remains permanently pinned and active across all processes.
3. **`TCR_EL1` is NOT Modified:** `TCR_EL1` is programmed once during kernel boot. `TG0 = 4KB` and `TG1 = 16KB` remain completely static. Zero register reconfiguration occurs during context switches.
4. **Zero TLB Thrashing in Kernel:** Because `TTBR1_EL1` is unaffected, kernel translation cache entries remain hot in the TLB, preventing context-switch performance degradation.

### 4.2 ASID Management & TLB Invalidation
* User pages are tagged with `PTE_NG` (Non-Global) and bound to the process ASID ($0 .. 65535$).
* When unmapping a user page, `tlbi vae1is, Xt` invalidates by Virtual Address and ASID for the 4 KB granule.
* Kernel pages omit `PTE_NG` (Global) and persist across all ASID contexts.

---

## 5. Cross-Granule Memory Sharing & IPC

The most critical architectural challenge in a dual-granule OS is sharing memory between a **16 KB kernel** and a **4 KB userspace** (e.g., IPC shared-memory grants, DMA ring buffers, and framebuffers).

### 5.1 The Fundamental Coexistence Rule
$$\text{Shared Memory Allocation Granularity} = \max(\text{Granule}_{\text{Kernel}}, \text{Granule}_{\text{User}}) = \mathbf{16\text{ KB}}$$

Any physical memory buffer that is shared between EL1 and EL0 or transferred via IPC capability grants **must be allocated in integer multiples of 16 KB and aligned to a 16 KB physical boundary**.

### 5.2 Mapping Transformation
When a 16 KB physical frame is shared:
* **In Kernel Space (`TTBR1_EL1`):** Mapped as **one 16 KB page** in an L3 table with 16 KB descriptors.
* **In User Space (`TTBR0_EL1`):** Mapped as **four consecutive 4 KB pages** in an L3 table with 4 KB descriptors.

```text
Physical Frame (16 KB) [0x8004_0000 .. 0x8004_4000]
       │
       ├── Kernel Mapping (TTBR1): 1 x 16 KB Page Descriptor
       │   └── VA: 0xFFFF_8000_0004_0000 (16 KB aligned)
       │
       └── User Mapping (TTBR0):   4 x 4 KB Page Descriptors
           ├── Page 0: VA 0x0000_0000_1000_0000 (Phys: 0x8004_0000)
           ├── Page 1: VA 0x0000_0000_1000_1000 (Phys: 0x8004_1000)
           ├── Page 2: VA 0x0000_0000_1000_2000 (Phys: 0x8004_2000)
           └── Page 3: VA 0x0000_0000_1000_3000 (Phys: 0x8004_3000)
```

### 5.3 Capability-Based Attenuation
A user process granted a 16 KB shared buffer may attenuate permissions on individual 4 KB sub-pages within its own address space (e.g., mark page 0 Read-Write and page 1 Read-Only). However, hardware page faults from the user space will trigger at 4 KB resolution, while kernel access operates at 16 KB resolution.

---

## 6. Architectural Restrictions

1. **Uniform Userspace Granule:** Individual processes **cannot** select different translation granules within `TTBR0_EL1`. All user processes must use 4 KB pages. Dynamically switching `TCR_EL1.TG0` between tasks would require complete TLB flushes on every context switch, causing catastrophic performance penalties.
2. **Page Table Allocation:** The physical frame allocator allocates in 16 KB frames. To avoid wasting 12 KB when creating a 4 KB user page table, the kernel must implement a **4 KB table slab allocator** that carves 16 KB frames into four 4 KB page tables.

---

## 7. Comparative Assessment & Trade-Offs

| Architecture Feature | Pure 16 KB (Arch A) | Dual-Granule: 16K Kernel / 4K User (Arch B) | Pure 4 KB (Arch Baseline) |
|---|---|---|---|
| **Kernel TLB Reach** | Maximum ($4\times$ 4K) | Maximum ($4\times$ 4K) | Baseline |
| **User Memory Overhead** | High ($16\text{ KB}$ min stack/data) | Low ($4\text{ KB}$ min stack/data) | Low ($4\text{ KB}$ min stack/data) |
| **App ABI Compatibility** | Requires 16 KB ELF rebuilds | 100% standard (4 KB ELF segments) | 100% standard |
| **MMU Switching Cost** | Zero (static TCR) | Zero (static TCR) | Zero (static TCR) |
| **Kernel Implementation** | Single PageTableManager | Two PageTableManagers (4K & 16K) | Single PageTableManager |
| **Shared Memory Complexity** | Simple (1:1 frames) | Moderate (1:4 frame expansion) | Simple (1:1 frames) |

---

## 8. Feasibility Conclusion

**The Dual-Granule translation architecture (16 KB Kernel / 4 KB Userspace) is mathematically, architecturally, and physically feasible on the Qualcomm SM7150.**

It delivers the exact architectural directive mandated by the Founder: high-performance native 16 KB kernel operation combined with dense, compatible, low-overhead userspace execution.


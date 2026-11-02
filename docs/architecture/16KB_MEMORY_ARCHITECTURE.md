# Ind OS 16 KB Native Memory Architecture Specification

**Document ID:** INDOS-ARCH-MEM-16K  
**Version:** 1.0.0.0  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & ARM64 Architecture Specialist  
**Target Hardware:** Qualcomm Snapdragon 732G (SM7150 / Motorola Moto G60 `hanoip`) & ARM64 QEMU virt  
**Standard:** Rules N-01, N-02, N-03, N-04, N-07, N-08, N-10, N-13  
**Status:** Approved Architectural Directive (Founder Mandate: 16 KB Native Kernel Granule)

---

## 1. Executive Overview & Architectural Directive

By Founder Directive, the Ind OS microkernel (IndK) adopts a **native 16 KB memory translation granule (16,384 bytes)** for its kernel execution regime. This architectural decision is intentional, permanent, and foundational to the project's long-term performance, scalability, and memory isolation goals.

### 1.1 Architectural Objectives
1. **High-Throughput TLB Reach:** A 16 KB translation granule expands Translation Lookaside Buffer (TLB) coverage by **$4\times$** per entry relative to 4 KB, drastically reducing TLB misses in high-throughput IPC, capability routing, and graphics compositing workloads.
2. **Reduced Translation-Walk Depth:** Under 48-bit Virtual Addressing, a 16 KB granule resolves address translation in **3 to 4 levels** with an 11-bit index radix per table ($2,048$ entries per table), reducing memory bus latency during page table walks.
3. **Hardware-Coherent Alignment:** Native alignment with modern high-performance ARM64 memory subsystems, coherent DMA engines, and display pipelines.
4. **Strong Capability Isolation:** Full preservation of capability-based memory addressing, unforgeable capability tokens, and monotonic attenuation at 16 KB frame boundaries.

---

## 2. AArch64 Translation Granule & Register Configuration

### 2.1 Virtual Address Space Split (Higher-Half Microkernel)
Ind OS enforces a strict 48-bit Virtual Addressing (VA) higher-half kernel design:
* **Lower VA Space (`TTBR0_EL1`):** `0x0000_0000_0000_0000 .. 0x0000_7FFF_FFFF_FFFF` ($256 \text{ TB}$). Dedicated to user processes (EL0).
* **Upper VA Space (`TTBR1_EL1`):** `0xFFFF_0000_0000_0000 .. 0xFFFF_FFFF_FFFF_FFFF` ($256 \text{ TB}$). Dedicated to the trusted computing base (TCB), kernel image, heap, page tables, and MMIO.

### 2.2 TCR_EL1 (Translation Control Register) Configuration
The hardware MMU is controlled by `TCR_EL1`. For the 16 KB kernel architecture:

| Field | Bits | Value | Description |
|---|---|---|---|
| `T0SZ` | [5:0] | `16` | Lower VA region size: $2^{(64-16)} = 2^{48}$ ($256 \text{ TB}$). |
| `EPD0` | [7] | `0` | Enable page table walks via `TTBR0_EL1`. |
| `IRGN0` | [9:8] | `0b01` | Inner Write-Back Normal Cacheable for TTBR0 walks. |
| `ORGN0` | [11:10] | `0b01` | Outer Write-Back Normal Cacheable for TTBR0 walks. |
| `SH0` | [13:12] | `0b11` | Inner Shareable for TTBR0 walks. |
| `TG0` | [15:14] | `0b10` (or `0b00`) | Granule for TTBR0: `0b10` = 16 KB (Architecture A/C) or `0b00` = 4 KB (Architecture B). |
| `T1SZ` | [21:16] | `16` | Upper VA region size: $2^{(64-16)} = 2^{48}$ ($256 \text{ TB}$). |
| `A1` | [22] | `0` | ASID is defined by `TTBR0_EL1`. |
| `EPD1` | [23] | `0` | Enable page table walks via `TTBR1_EL1`. |
| `IRGN1` | [25:24] | `0b01` | Inner Write-Back Normal Cacheable for TTBR1 walks. |
| `ORGN1` | [27:26] | `0b01` | Outer Write-Back Normal Cacheable for TTBR1 walks. |
| `SH1` | [29:28] | `0b11` | Inner Shareable for TTBR1 walks. |
| `TG1` | [31:30] | `0b01` | **Granule for TTBR1:** `0b01` = **16 KB** strictly enforced. |
| `IPS` | [34:32] | `0b010` | Intermediate Physical Address Size: 40 bits ($1 \text{ TB}$ physical RAM). |

### 2.3 MAIR_EL1 (Memory Attribute Indirection Register)
Memory attributes are encoded via `MAIR_EL1`:
* **Index 0 (`PTE_ATTR_DEVICE`):** `0x00` $\rightarrow$ `Device-nGnRnE` (Strictly ordered, non-gathering, non-reordering, non-early-write-acknowledgement for MMIO).
* **Index 1 (`PTE_ATTR_NORMAL`):** `0xFF` $\rightarrow$ `Normal Outer/Inner Write-Back Non-Transient Cacheable` (DRAM, Kernel code, data, heap).

---

## 3. 16 KB Page Table Structure & Address Translation

### 3.1 16 KB Table Geometry
In a 16 KB translation granule:
* Each page table occupies exactly **one 16 KB physical frame** ($16,384 \text{ bytes}$).
* Each Page Table Entry (PTE) is 64 bits ($8 \text{ bytes}$).
* Each table contains **$2,048$ entries** ($2^{11}$).
* Virtual address offset within a page requires **14 bits** ($2^{14} = 16,384$).

### 3.2 48-Bit Virtual Address Translation Walk (16 KB Granule)
For a 48-bit Virtual Address with 16 KB granule:
$$\text{VA}[47:0] = \underbrace{\text{L0 Index}}_{1 \text{ bit [47]}} \;\|\; \underbrace{\text{L1 Index}}_{11 \text{ bits [46:36]}} \;\|\; \underbrace{\text{L2 Index}}_{11 \text{ bits [35:25]}} \;\|\; \underbrace{\text{L3 Index}}_{11 \text{ bits [24:14]}} \;\|\; \underbrace{\text{Page Offset}}_{14 \text{ bits [13:0]}}$$

```
+----+-------------+-------------+-------------+------------------+
| L0 |     L1      |     L2      |     L3      |   Page Offset    |
| 47 |    46:36    |    35:25    |    24:14    |       13:0       |
+----+-------------+-------------+-------------+------------------+
 1-bit   11-bits       11-bits       11-bits          14-bits
 (2 ent) (2048 ent)    (2048 ent)    (2048 ent)       (16 KB)
```

* **Level 0 (L0):** Bits [47]. Holds 2 entries ($16 \text{ KB}$ table containing 2 valid descriptors).
* **Level 1 (L1):** Bits [46:36]. Holds 2,048 entries. Each entry maps a $32 \text{ GB}$ virtual range.
* **Level 2 (L2):** Bits [35:25]. Holds 2,048 entries. Each entry maps a **$32 \text{ MB}$ block** or points to an L3 table.
* **Level 3 (L3):** Bits [24:14]. Holds 2,048 entries. Each entry maps a **$16 \text{ KB}$ physical page**.

### 3.3 Large Block Mappings
In the 16 KB granule architecture:
* **L2 Block Descriptors:** An L2 table entry can directly map a contiguous **$32 \text{ MB}$ block** (`PTE_BLOCK`). This is extraordinarily efficient for mapping the Moto G60 physical RAM (`0x8000_0000 .. 0x8800_0000` = 128 MB mapped by just 4 entries) and the framebuffer (`0x9C00_0000 .. 0x9E00_0000` = 32 MB mapped by a single L2 entry).
* **L1 Block Descriptors:** An L1 table entry maps a contiguous **$32 \text{ GB}$ block**.

### 3.4 Page Table Entry (PTE) Bit Encoding
```text
 63  62 61 60 59 58    55 54 53 52 51          48 47          14 13 12 11 10  9 8 7 6  5 4 3 2  1 0
+---+--+--+--+--+--------+--+--+--+--------------+--------------+-----+--+--+----+---+----+----+---+
| N |   Soft   | Resvd  |XN|PX| U|  Output Addr  | Output Addr  |Resvd|nG|AF| SH |AP |Attr| 0b01 |
| S |          |        |  | N| XN|   [51:48]    |   [47:14]    |     |  |  |    |   |Idx |(Page)|
+---+--+--+--+--+--------+--+--+--+--------------+--------------+-----+--+--+----+---+----+----+---+
```
* **Bits [1:0]:** Descriptor Type:
  * `0b00`: Invalid / Fault.
  * `0b01` at L1/L2: Block descriptor ($32\text{ GB}$ or $32\text{ MB}$).
  * `0b11` at L0/L1/L2: Table descriptor (points to next-level table base address).
  * `0b11` at L3: Page descriptor (points to $16\text{ KB}$ physical frame).
* **Bits [4:2]:** AttrIndx (Index into `MAIR_EL1`).
* **Bit [5]:** NS (Non-Secure).
* **Bits [7:6]:** AP (Data Access Permissions): `0b00` = Kernel RW; `0b10` = Kernel RO; `0b01` = User RW; `0b11` = User RO.
* **Bits [9:8]:** SH (Shareability): `0b11` = Inner Shareable.
* **Bit [10]:** AF (Access Flag, set to 1 to avoid fault).
* **Bit [11]:** nG (Non-Global, bound to process ASID).
* **Bits [47:14]:** Output Physical Frame Address (16 KB aligned).
* **Bit [53]:** PXN (Privileged Execute Never).
* **Bit [54]:** UXN / XN (Unprivileged Execute Never).

---

## 4. Physical Frame Allocator (`PageFrameAllocator`)

The physical frame allocator manages physical RAM in discrete **16 KB physical frames**:
* **Constant:** `pub const PAGE_SIZE: usize = 16384;`
* **Address Mask:** `pub const PTE_ADDR_MASK: u64 = 0x0000_FFFF_FFFF_C000;`
* **Bitmap Scale:** For $1 \text{ GB}$ physical RAM, $65,536$ frames are required. Managed via an array of $1,024$ `u64` words ($8 \text{ KB}$ total bitmap overhead).
* **Invariant INV-MEM-003:** Double-free detection is strictly enforced by asserting that the freed frame's bit is set prior to clearing.

---

## 5. Kernel Image & Linker Script Specifications

To eliminate ELF alignment faults and load-segment collisions, all kernel linker scripts enforce 16 KB boundaries:
```ld
SECTIONS
{
    . = 0x40080000; /* QEMU virt DRAM base + 512KB */

    .text : ALIGN(16K) {
        *(.text .text.*)
    } > RAM

    .rodata : ALIGN(16K) {
        *(.rodata .rodata.*)
    } > RAM

    .data : ALIGN(16K) {
        *(.data .data.*)
    } > RAM

    .bss : ALIGN(16K) {
        *(.bss .bss.*)
        . = ALIGN(16K);
        __stack_bottom = .;
        . += 0x10000; /* 64 KB kernel stack (4 frames) */
        __stack_top = .;
    } > RAM

    . = ALIGN(16K);
    __kernel_image_end = .;
}
```
Toolchain rustflags enforce `-C link-arg=-z -C link-arg=max-page-size=16384` to ensure GNU ld or lld produces ELF load segments aligned to 16 KB boundaries.

---

## 6. Verification and Acceptance Criteria

1. **Compilation Cleanliness:** Kernel builds for `aarch64-unknown-none` and `INDK_PLATFORM=hanoip` with zero compiler warnings and zero linker alignment warnings.
2. **Translation Consistency:** `translate(virt)` on any mapped virtual address returns the exact physical address with `offset = virt & 0x3FFF`.
3. **Block Mapping Verification:** High-memory RAM and Framebuffer apertures map via L2 blocks without allocating unnecessary L3 tables.
4. **Invariant Enforcement:**
   * `INV-MEM-001`: Address `0x0000_0000_0000_0000 .. 0x0000_0000_0040_0000` ($4 \text{ MB}$) is strictly unmapped.
   * `INV-MEM-002`: W^X (Write XOR Execute) strictly maintained; PXN set on user mappings; UXN set on kernel mappings.
   * `INV-MEM-003`: Physical frame double-frees trigger an immediate panic.


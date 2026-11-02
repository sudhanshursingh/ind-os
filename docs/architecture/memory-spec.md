# IndK Memory Discovery & Virtual Memory Architecture Specification
**Document ID:** `INDOS-SPEC-MEM-01`  
**Phase Target:** Phase 1 & 2 (SP-06, SP-07, SP-10) $\rightarrow$ Gates G1, G2  
**Requirement Mapping:** `REQ-KRN-102`, `REQ-KRN-103`  
**Platform:** ARM64 (48-bit Virtual Addressing, 16 KB Page Granularity)

---

## 1. Scope & Objectives

This specification defines physical memory discovery from the Device Tree, the early page frame allocator (bitmap / buddy system), kernel heap architecture, and the two-level virtual address space layout (Kernel / User split).

---

## 2. Memory Map & Address Space Layout

IndK enforces a strict **Higher-Half Kernel** design under 48-bit translation regimes (T0SZ=16, T1SZ=16):
- **User Translation Regime (TTBR0_EL1, TG0=4KB):** `0x0000_0000_0000_0000` to `0x0000_FFFF_FFFF_FFFF` (256 TB).
- **Kernel Translation Regime (TTBR1_EL1, TG1=16KB):** `0xFFFF_0000_0000_0000` to `0xFFFF_FFFF_FFFF_FFFF` (256 TB).
- **Physical Direct Map (`PHYS_DIRECT_MAP`):** `0xFFFF_8000_0000_0000` (located inside the 48-bit TTBR1 regime).

```text
0xFFFF_FFFF_FFFF_FFFF ┌─────────────────────────────────────────┐
                      │ High Fixmaps & Core Peripherals (UART,GIC)│
0xFFFF_FFFF_8000_0000 ├─────────────────────────────────────────┤
                      │ Kernel Dynamic Heap (Intrusive Allocator) │
0xFFFF_8000_4000_0000 ├─────────────────────────────────────────┤
                      │ Kernel Text, Rodata, BSS, Stack         │
0xFFFF_8000_0000_0000 ├─────────────────────────────────────────┤
                      │ Physical Memory Direct Map (PhysLinear) │
0xFFFF_0000_0000_0000 └─────────────────────────────────────────┘
                      ===========================================
                      GUARD REGION (Unmapped Fault Zone)
                      ===========================================
0x0000_FFFF_FFFF_FFFF ┌─────────────────────────────────────────┐
                      │ User Stack (grows down, Guard Page)     │
                      ├─────────────────────────────────────────┤
                      │ User Heap / Anonymous Mappings          │
                      ├─────────────────────────────────────────┤
                      │ User Binary Text & Data (ELF Segments)   │
0x0000_0000_0040_0000 ├─────────────────────────────────────────┤
                      │ NULL-Pointer Trap Zone (0 to 4MB)       │
0x0000_0000_0000_0000 └─────────────────────────────────────────┘
```

---

## 3. Page Frame Allocator & Kernel Heap

1. **Early Frame Allocator (`BootBitmapAllocator`):**
   - Discovers physical RAM bounds by parsing `/memory@.../reg` in the DTB.
   - Represents physical memory as a 16 KB page bitmask.
   - Marks reserved DTB, kernel ELF segments, and memory-mapped I/O regions as unavailable.
2. **Kernel Heap Allocator (`KernelHeap`):**
   - Slab / Intrusive linked-list allocator managing kernel heap space.
   - Enforces zero allocation in interrupt context.
   - Every physical frame allocation failure returns a typed `MemoryError::OutOfMemory`, never an unchecked null pointer.

---

## 4. Invariants (Machine-Verifiable)

- **INV-MEM-001:** Physical address `0x0` and virtual address `0x0` are **unmapped** (null dereference causes an immediate page fault exception).
- **INV-MEM-002:** User-space code cannot execute kernel address space pages, and kernel code cannot execute user-space pages (`PXN` and `UXN` bits enforced).
- **INV-MEM-003:** Physical page allocations are identity-audited: double-free or freeing an unallocated page triggers an immediate kernel panic.
- **INV-MEM-004:** Kernel page tables are strictly marked `Read-Only` after initial boot mapping configuration.

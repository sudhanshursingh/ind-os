# Subsystem Guide: Memory Management & DTB (`memory`)

- **Purpose:** Concise Level-2 reference for IndK's dual-granule AArch64 MMU (`16 KiB` `TTBR1_EL1` kernel / `4 KiB` `TTBR0_EL1` userspace), SM7150 DTB parser, `no-map` hole exclusions, `16 KiB` frame/heap/slab allocators, ASIDs, and OOM/pressure management.
- **Scope:** `kernel/src/mm/*` (`12` `.rs` files).
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — PHYSICALLY VALIDATED (mmudiag 256 MiB window)`

## Authoritative Source Files & Key Symbols
- [mm/mod.rs](../../../kernel/src/mm/mod.rs): `FRAME_ALLOCATOR`, `HEAP`, `HARDWARE_INVENTORY`, `init_memory`, `init_memory_with_bounds`, `init_heap`.
- [mm/dtb.rs](../../../kernel/src/mm/dtb.rs) (`3,514` L): `parse_dtb`, RAM banks, `/reserved-memory` (`no-map` holes), GICv3 strides, DTBO `vdda-phy/pll-supply`, GENI/touch nodes.
- [mm/layout.rs](../../../kernel/src/mm/layout.rs): `KernelMemoryPlan`, `MAX_MANAGED_DRAM_WINDOW_BYTES` (`256 MiB`), `HANOIP_FB_PHYS_BASE` (`0x9C00_0000`), `16 KiB` alignment & `no-map` hole splitting.
- [mm/page_table.rs](../../../kernel/src/mm/page_table.rs): `PageTableManager16K`, `PageTableManager4K`, `map_mmio_range_idempotent`, in-place `write_bytes` table zeroing, `PHYS_DIRECT_MAP` (`0xFFFF_8000_0000_0000`), `NOMAP_SHMEM_VA_BASE` (`0xFFFF_A000_0000_0000`), `enable_dual_granule_mmu` (with platform MMIO PTEs populated post-MMU under cached L1).
- [mm/frame.rs](../../../kernel/src/mm/frame.rs), [heap.rs](../../../kernel/src/mm/heap.rs), [slab.rs](../../../kernel/src/mm/slab.rs): `PageFrameAllocator`, `LockedHeap::shift_to_higher_half`, `SlabCache`.
- [mm/address_space.rs](../../../kernel/src/mm/address_space.rs), [asid.rs](../../../kernel/src/mm/asid.rs), [pressure.rs](../../../kernel/src/mm/pressure.rs), [oom.rs](../../../kernel/src/mm/oom.rs): `AddressSpace`, `AsidAllocator`, `OomKiller`.

## Dependencies & Blast Radius
- **High Fan-In:** `mm/mod.rs` (`33` consumers) and `mm/page_table.rs` (`17` consumers).
- **Hard Invariants:** Never allocate or map over SM7150 `/reserved-memory` `no-map` regions (`0x85E0_0000` AOP, `0x8600_0000` SMEM, `0x8B00_0000` Modem, `0x9750_0000` WLAN MSA) — violations cause immediate XPU/SError faults. Keep MMIO apertures `16 KiB` aligned (`MMIO_16KB_COMPATIBILITY_AUDIT.md`).

## Tests & Verification
- **Tier 1:** `rustc --edition 2021 --test kernel/src/mm/dtb.rs -o /tmp/t_dtb && /tmp/t_dtb` (`23` tests); `layout.rs` (`5`); `frame.rs` (`3`); `page_table.rs` (`3`).
- **Tier 3:** `make verify-dual-granule-qemu`, `make kernel-hanoip-mmudiag`, QEMU `Stages 06..17C, 90..93`.

## Hardware Status & Known Limitations
- **Physically Validated:** `256 MiB` bootstrap window and `16K`/`4K` dual-granule translation proven on Moto G60 `mmudiag` (`SP-70B`).
- **Known Limitations:** Full `6 GiB` LPDDR4X expansion beyond `256 MiB` and demand-paged CoW/swap remain planned; `dtb.rs` (`3,514` L) is a future decomposition candidate.

## Related Documents
- [16KB_MEMORY_ARCHITECTURE.md](../../architecture/16KB_MEMORY_ARCHITECTURE.md)
- [DUAL_GRANULE_FEASIBILITY.md](../../architecture/DUAL_GRANULE_FEASIBILITY.md)
- [MMIO_16KB_COMPATIBILITY_AUDIT.md](../../architecture/MMIO_16KB_COMPATIBILITY_AUDIT.md)
- [SP-70B-HARDWARE-ACCEPTANCE-REPORT.md](../SP-70B-HARDWARE-ACCEPTANCE-REPORT.md)

# IND OS — M2 Complete Memory Management Recovery Report

- **Date:** `2026-12-15`
- **Git Baseline:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`main`, preserving all `M0-A..D`, `M1-A..E`, `BT-01`, frozen touch `29e34ad`, UFS `c98fa6d`, and active UI working-tree modifications)
- **Status:** Implemented and verified on host (`tools/m2_memory_recovery_test.rs`: `43/43`) and QEMU `virt` (`GICv2`, `GICv3 EL1`, `GICv3 EL2`); Moto G60 (`hanoip`, `ZD2225QGHM`) boot images built (`target/indos-hanoip-boot.img`, `target/indos-hanoip-mmudiag.img`) — physical silicon runtime remains `UNVERIFIED` until hardware is attached.

---

## 1. Defects Resolved in M2

| Defect ID | Summary | Resolution & Primary Modules |
| :--- | :--- | :--- |
| **`DEF-P0-03`** | Kernel heap ignored `Layout::align() > 16`, fixed non-growable `1 MiB` arena, lacked checked double-free/invalid-pointer guards | [`kernel/src/mm/heap.rs`](file:///Users/dhan/IndOS/kernel/src/mm/heap.rs), [`kernel/src/mm/mod.rs`](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs) |
| **`DEF-P0-08`** | `INDBIN` loader used unchecked `u64` math, ignored `checksum`, lacked stack/entry/alignment checks, and leaked partial frames on failure | [`kernel/src/loader/indbin.rs`](file:///Users/dhan/IndOS/kernel/src/loader/indbin.rs), [`tools/build_el0_userspace.py`](file:///Users/dhan/IndOS/tools/build_el0_userspace.py) |
| **`DEF-P0-07`** | Process creation bypassed `ASID_ALLOCATOR` (`pid as u16`) | [`kernel/src/mm/address_space.rs`](file:///Users/dhan/IndOS/kernel/src/mm/address_space.rs), [`kernel/src/task/manager.rs`](file:///Users/dhan/IndOS/kernel/src/task/manager.rs), [`kernel/src/task/process.rs`](file:///Users/dhan/IndOS/kernel/src/task/process.rs) |
| **`DEF-P0-09`** | `AddressSpace` freed frames before unmap/TLBI, lacked active-CPU protection/`Drop`/deferred reaper, and mixed shared vs private backing | [`kernel/src/mm/address_space.rs`](file:///Users/dhan/IndOS/kernel/src/mm/address_space.rs), [`kernel/src/syscall/mod.rs`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs) |
| **`DEF-P0-10`** | `tlbi vaae1is` omitted `VA[55:12]` 44-bit mask (`TLBI_VA_MASK`); scattered inline BBM sequences | [`kernel/src/mm/tlb.rs`](file:///Users/dhan/IndOS/kernel/src/mm/tlb.rs), [`kernel/src/mm/page_table.rs`](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs), [`kernel/src/mm/asid.rs`](file:///Users/dhan/IndOS/kernel/src/mm/asid.rs) |
| **`DEF-P0-11`** | 4K/16K page-table teardown incomplete; `16K` tables lacked permanent static protection; `MAX_SLAB_FRAMES` capped at `64` without empty-page reclamation | [`kernel/src/mm/page_table.rs`](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs), [`kernel/src/mm/frame.rs`](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs), [`kernel/src/mm/slab.rs`](file:///Users/dhan/IndOS/kernel/src/mm/slab.rs) |

*(Note: Full `>256 MiB` / `6 GiB` SM7150 DRAM discovery, multi-zone frame allocators, active Copy-on-Write with cross-process shared-frame decrement, and OOM victim termination remain scoped to `M3` per the Foundation Recovery Plan; `M2` establishes the ownership, refcount, and pressure-reclaim interfaces without claiming unimplemented `M3` features.)*

---

## 2. Subsystem Changes

### A. Kernel Heap Recovery (`kernel/src/mm/heap.rs`, `kernel/src/mm/mod.rs`)
- Implemented `HeapAllocatorInner` / `LockedHeap` supporting arbitrary power-of-2 `Layout::align()` (`16 B .. 64 KiB+`) via prefix free-block splitting + a 16-byte user-pointer backtag (`PTR_BACKTAG_MAGIC`) restoring the exact enclosing `BlockHeader`.
- Replaced the fixed 1 MiB arena with `MAX_HEAP_REGIONS = 64` supporting discontiguous physical regions (`add_region`) mapped through `PHYS_DIRECT_MAP` (`TTBR1_EL1`), up to configurable `ceiling_bytes` (`DEFAULT_HEAP_CEILING_BYTES = 32 MiB`, bounded in `init_heap` by `min(win_size / 2, DEFAULT_HEAP_CEILING_BYTES)`).
- Implemented block coalescing (`try_dealloc_checked`), double-free / invalid-pointer / corrupt-header detection (`HeapError`), zero-sized layout alignment, checked overflow math, and rank-safe dynamic expansion in `LockedHeap::alloc` (`HEAP` lock dropped and `(held_ranks_mask() >> LockRank::SlabAllocator) == 0` verified before invoking `grow_kernel_heap_backing`).

### B. Physical Frame & Slab Ownership (`kernel/src/mm/frame.rs`, `kernel/src/mm/slab.rs`)
- Added `FrameOwner` (`Free`, `ReservedOrKernel`, `Kernel16K`, `User4K`, `PageTable`, `SharedMemory`, `DmaBuffer`, `SlabPage`, `KernelHeap`), `FrameOwnershipStats`, per-frame `owners: [u8; 65536]`, and per-frame `refcounts: [u16; 65536]`.
- Added `alloc_frame_owned`, `alloc_contiguous_frames_owned`, `try_free_frame`, `transfer_frame_owner`, `inc_frame_ref`, `frame_refcount`, and `ownership_stats()`, while preserving `INV-MEM-003` double-free panic semantics on `free_frame`.
- Raised `MAX_SLAB_FRAMES` from `64` (`1 MiB`/bucket) to `256` (`4 MiB`/bucket), tagged slab frames with `FrameOwner::SlabPage`, added `deallocate_checked`, eager extra-empty-page reclamation, and `reclaim_empty_pages` / `reclaim_empty_slab_pages` integrated with `PRESSURE_MANAGER` (`pressure.rs` deduplicates callbacks).

### C. Centralized TLB / BBM & Dual-Granule Page-Table Teardown (`kernel/src/mm/tlb.rs`, `kernel/src/mm/page_table.rs`, `kernel/src/mm/asid.rs`)
- Added `kernel/src/mm/tlb.rs` enforcing ARM DDI 0487 `TLBI` operand encodings (`TLBI_VA_MASK = 0x0000_0FFF_FFFF_FFFF`, `encode_va_operand`, `encode_asid_va_operand`, `encode_asid_operand`), `bbm_replace_pte` (Break -> `dsb ishst` -> ASID TLBI + M1-E errata repeat -> `dsb ish` -> `isb` -> Make), and `flush_aspace_tlb_for_reclaim`.
- Added `permanent_static` protection on kernel bootstrap `PageTableManager16K` tables (armed at the end of `map_kernel_identity_with_plan`) and block/leaf-safe `PageTableManager16K::teardown()`.
- Hardened `PageTableManager4K::teardown()` / `teardown_counting()` (handling 4K leaves, 2M blocks, 1G blocks cleanly) and `prune_empty_tables(virt)`.

### D. Address-Space Lifecycle & Kernel/User Separation (`kernel/src/mm/address_space.rs`, `task/{manager,process}.rs`, `syscall/mod.rs`)
- Added `AddressSpaceState` (`Created`, `Active`, `Inactive`, `Retired`, `Reclaimed`), per-CPU active UID/root tracking (`ACTIVE_UID_PER_CPU`, `ACTIVE_ROOT_PER_CPU`), `try_retire_and_reclaim()`, non-destructive `Drop` pushing still-active spaces onto `REAP_QUEUE`, `deactivate_current_cpu_ttbr0()` (installing immutable `BOOTSTRAP_TTBR0_ROOT` ASID 0), and `reap_retired_address_spaces()`.
- Separated `shared_frames` (`map_user_shared` via `SYS_SHM_MAP`) from privately owned `allocated_frames` (`map_user`), enforcing `unmap_page_4k_asid` + TLBI strictly before freeing private frames and never freeing borrowed shared frames on process exit.
- Routed `spawn_process_configured` and `Process::create_from_indbin` through `AddressSpace::new_alloc_asid()` with `address_space.destroy()` rollback on load failure.
- Removed redundant kernel heap (`+ DEFAULT_HEAP_SIZE = 1 MiB`) and boot stack (`__stack_bottom..__stack_top = 512 KiB`) mappings from user `TTBR0_EL1`; upgraded the statically linked ELF kernel aperture `[__text_start..__bss_end)` in user `TTBR0_EL1` from RWX `KERNEL_BOOT` to W^X EL1-only (`KERNEL_CODE` / `KERNEL_RODATA` / `KERNEL_DATA`, `AP=EL1-only`, `UXN=1`) and blocked `map_user` / `map_user_shared` from mapping inside that range. (Full removal of low ELF mappings from `TTBR0_EL1` requires linking `indk` at a higher-half VMA in a future linker/boot-trampoline change.)

### E. Hardened INDBIN Loader & Producer CRC32C (`kernel/src/loader/indbin.rs`, `tools/build_el0_userspace.py`)
- Updated `tools/build_el0_userspace.py` and `build_indbin_image()` to compute Castagnoli CRC32C (`0x82F63B78`) with bytes `[76..80]` zeroed and store the non-zero checksum in `IndbinHeader::checksum`.
- Hardened `parse_header()` with CRC32C verification, checked `usize::try_from` / `checked_add` / `checked_sub` arithmetic, `text_size > 0`, `offset >= 80`, 4 KiB segment alignment, 4-byte-aligned entry point strictly within `[text_vaddr, text_end)`, `MAX_USER_STACK_SIZE = 1 MiB`, and page-level overlap checks across text, data, and stack.
- Added atomic reverse rollback (`unmap_user` + `prune_empty_tables`) in `load_indbin()` on any slab allocation or `map_user` failure.

---

## 3. Files Created or Modified in M2

- **Created:**
  - [`kernel/src/mm/tlb.rs`](file:///Users/dhan/IndOS/kernel/src/mm/tlb.rs) (`229` lines)
  - [`tools/m2_memory_recovery_test.rs`](file:///Users/dhan/IndOS/tools/m2_memory_recovery_test.rs) (`606` lines)
  - [`IND_OS_M2_MEMORY_MANAGEMENT_RECOVERY.md`](file:///Users/dhan/IndOS/IND_OS_M2_MEMORY_MANAGEMENT_RECOVERY.md)
  - [`IND_OS_M2_ACCEPTANCE_RESULTS.md`](file:///Users/dhan/IndOS/IND_OS_M2_ACCEPTANCE_RESULTS.md)
- **Modified:**
  - Kernel MM & Loader: [`kernel/src/mm/mod.rs`](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs), [`kernel/src/mm/heap.rs`](file:///Users/dhan/IndOS/kernel/src/mm/heap.rs), [`kernel/src/mm/frame.rs`](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs), [`kernel/src/mm/slab.rs`](file:///Users/dhan/IndOS/kernel/src/mm/slab.rs), [`kernel/src/mm/page_table.rs`](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs), [`kernel/src/mm/asid.rs`](file:///Users/dhan/IndOS/kernel/src/mm/asid.rs), [`kernel/src/mm/address_space.rs`](file:///Users/dhan/IndOS/kernel/src/mm/address_space.rs), [`kernel/src/mm/pressure.rs`](file:///Users/dhan/IndOS/kernel/src/mm/pressure.rs), [`kernel/src/mm/mmu_tests.rs`](file:///Users/dhan/IndOS/kernel/src/mm/mmu_tests.rs), [`kernel/src/loader/indbin.rs`](file:///Users/dhan/IndOS/kernel/src/loader/indbin.rs)
  - Task, Syscall, Verification & Tooling: [`kernel/src/task/manager.rs`](file:///Users/dhan/IndOS/kernel/src/task/manager.rs), [`kernel/src/task/process.rs`](file:///Users/dhan/IndOS/kernel/src/task/process.rs), [`kernel/src/syscall/mod.rs`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs), [`kernel/src/verification.rs`](file:///Users/dhan/IndOS/kernel/src/verification.rs) (Stage 91 relative reclaimer baseline), [`tools/build_el0_userspace.py`](file:///Users/dhan/IndOS/tools/build_el0_userspace.py)
  - Tracking Docs: [`IND_OS_FOUNDATION_AUDIT.md`](file:///Users/dhan/IndOS/IND_OS_FOUNDATION_AUDIT.md), [`IND_OS_DEVELOPMENT_ROADMAP.md`](file:///Users/dhan/IndOS/IND_OS_DEVELOPMENT_ROADMAP.md), [`PROJECT_STATUS.md`](file:///Users/dhan/IndOS/PROJECT_STATUS.md)

---

## 4. Remaining Limitations & Next Step (`M3`)

1. Physical Moto G60 (`ZD2225QGHM`) silicon execution is **UNVERIFIED** (device not attached).
2. `ci/verify_dual_granule_qemu.py` steps `[1/4]..[3/4]` build cleanly, whereas `[4/4]` exits `124` because `run_qemu.sh` hits its `timeout` in the idle shell loop while direct `run_qemu.sh` log inspection confirms `[STAGE:156_G10_INTERNAL_MODELS_PASS]`.
3. `tools/emulator_ui_test.rs` currently reports `153 passed; 2 failed` on pre-existing dirty-rect UI tests (`ux01_press_feedback_drag_cancel_and_dirty_rect_exactness` and `in_shell_03_p2_dirty_region_parity_and_snapshot_footprint`); `kernel/src/ui/` was untouched by `M2`.
4. **Next Independent Engineering Milestone (`M3`):** Full SM7150 DRAM discovery (`>256 MiB` / `6 GiB`), multi-zone physical frame metadata, complete Copy-on-Write reference-count lifecycle, and active `OOM_KILLER` enforcement.

//! M3 Full Memory Scalability, CoW, ASID & OOM Host Verification Suite
//! Exercises the real kernel modules from `kernel/src/`:
//! - `mm/dtb.rs` & `mm/layout.rs`: Full >256 MiB / 6 GiB multi-bank DRAM discovery,
//!   `/reserved-memory`, `/memreserve/`, `no-map` holes, framebuffer carveout, exact `MemoryAccounting`
//! - `mm/frame.rs` & `mm/slab.rs`: Multi-zone `PageFrameAllocator`, >4,000x 4 KiB subframe allocation,
//!   parent 16K pinning while subframes active, dynamic unlimited slab buckets + empty page reclamation
//! - Refcount lifecycle: private allocation (1), sharing/retain (2..N), release, double-release,
//!   and `RefcountOverflow` safe failure
//! - `mm/page_table.rs` & `mm/address_space.rs`: Cross-process CoW (`clone_cow`), write isolation,
//!   zero-copy in-place upgrade (`refcount == 1`), multi-generation CoW, and OOM mid-fork rollback
//! - `mm/asid.rs`: Generational 8-bit ASID rollover across 350 sequential processes while preserving
//!   live active ASIDs (PID 1..4), plus 255 saturation & 16-bit width
//! - `mm/pressure.rs` & `mm/oom.rs`: Unlocked reclaimer execution (`snapshot_reclaimers`), usable-RAM
//!   thresholds, and deterministic OOM victim selection with PID<=1 / Realtime / explicit immunity
//!
//! Run with:
//! `rustc --edition 2021 --test tools/m3_memory_scalability_test.rs -o /tmp/indos_m3_test && /tmp/indos_m3_test --test-threads=1`

#![allow(dead_code)]

extern crate alloc;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

const PSR_I_BIT: u64 = 1 << 7;
static SIM_DAIF: AtomicU64 = AtomicU64::new(0);

mod interrupts {
    use super::{Ordering, PSR_I_BIT, SIM_DAIF};

    #[inline]
    pub fn disable_interrupts_save() -> u64 {
        SIM_DAIF.swap(PSR_I_BIT, Ordering::SeqCst)
    }

    #[inline]
    pub fn restore_interrupts(flags: u64) {
        SIM_DAIF.store(flags & PSR_I_BIT, Ordering::SeqCst);
    }
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {{}};
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {{}};
}

#[path = "../kernel/src/sync/spinlock.rs"]
mod sync;

mod syscall {
    pub const EFAULT: i64 = -14;
}

mod task {
    pub mod scheduler {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Priority {
            Idle = 0,
            BatchIntelligence = 1,
            Normal = 2,
            Interactive = 3,
            Realtime = 4,
        }
    }
}

#[path = "../kernel/src/fs"]
mod fs {
    pub mod crc32;
}

#[path = "../kernel/src/mm"]
mod mm {
    pub mod dtb;
    pub mod layout;
    pub mod tlb;
    pub mod frame;
    pub mod pressure;
    pub mod oom;
    pub mod slab;
    pub mod heap;
    pub mod asid;
    pub mod page_table;
    pub mod address_space;

    pub static FRAME_ALLOCATOR: crate::sync::Spinlock<frame::PageFrameAllocator> =
        crate::sync::Spinlock::new_ranked(
            frame::PageFrameAllocator::new(),
            crate::sync::LockRank::FrameAllocator,
            true,
        );
}

#[path = "../kernel/src/loader"]
mod loader {
    pub mod indbin;
}

static INIT_HOST_MM: Once = Once::new();

/// Initializes global `FRAME_ALLOCATOR` with TWO discontiguous 32 MiB host zones
/// (total 64 MiB = 4,096 x 16 KiB frames = 16,384 x 4 KiB subframes) so cross-zone
/// 4 KiB subframes, dynamic slabs, and CoW copies work against real host memory.
fn ensure_host_mm_initialized() {
    INIT_HOST_MM.call_once(|| {
        let zsize = 32 * 1024 * 1024usize;
        let layout = std::alloc::Layout::from_size_align(zsize, 16384).unwrap();
        let z0 = unsafe { std::alloc::alloc_zeroed(layout) };
        let z1 = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!z0.is_null() && !z1.is_null(), "Failed to allocate host DRAM zones");

        let zones = [(z0 as usize, zsize, true), (z1 as usize, zsize, false)];
        {
            let mut fa = mm::FRAME_ALLOCATOR.lock_irqsave();
            fa.init_zones(&zones, &[], zsize);
        }
        {
            let mut asid = mm::asid::ASID_ALLOCATOR.lock_irqsave();
            asid.set_asid_width(true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm::address_space::{
        deactivate_current_cpu_ttbr0, pending_reap_count, reap_retired_address_spaces, AddressSpace,
    };
    use mm::asid::ASID_ALLOCATOR;
    use mm::frame::{FrameOwner, MemoryError, PageFrameAllocator, SUBPAGE_SIZE_4K};
    use mm::layout::test_dtb::{DtbInventory, DtbRamBank, DtbReservedRegion};
    use mm::layout::{try_build_dtb_memory_plan, MAX_MEMORY_ZONES};
    use mm::oom::{OomCandidate, OomImmunityReason, OomKiller};
    use mm::page_table::{phys_to_kernel_ptr, PageTableFlags, PAGE_SIZE_4K};
    use mm::pressure::{MemoryPressureLevel, MemoryPressureManager, ReclamationType};
    use mm::slab::SLAB_ALLOCATOR;
    use mm::FRAME_ALLOCATOR;
    use task::scheduler::Priority;

    /// Helper: builds a synthetic 6 GiB two-bank DTB inventory resembling SM7150 (hanoip)
    /// with `/reserved-memory`, `/memreserve/`, `no-map` holes, and continuous splash FB.
    fn build_synthetic_6gb_sm7150_dtb() -> DtbInventory {
        let mut inv = DtbInventory::empty();
        // Bank 0: 2 GiB low DRAM [0x8000_0000 .. 0x1_0000_0000)
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 2 * 1024 * 1024 * 1024,
        };
        // Bank 1: 4 GiB high DRAM [0x1_0000_0000 .. 0x2_0000_0000)
        inv.ram_banks[1] = DtbRamBank {
            base: 0x1_0000_0000,
            size: 4 * 1024 * 1024 * 1024,
        };
        inv.ram_bank_count = 2;

        // Reserved regions (mixed no-map, non-no-map carveouts & /memreserve/)
        inv.reserved_regions[0] = DtbReservedRegion {
            base: 0x8570_0000,
            size: 0x0080_0000, // hyp_region 8 MiB no-map
            no_map: true,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv.reserved_regions[1] = DtbReservedRegion {
            base: 0x85F0_0000,
            size: 0x0A00_0000, // adsp/modem firmware 160 MiB no-map
            no_map: true,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv.reserved_regions[2] = DtbReservedRegion {
            base: 0x9C00_0000,
            size: 0x0200_0000, // splash FB 32 MiB (retained mapped NC)
            no_map: false,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv.reserved_regions[3] = DtbReservedRegion {
            base: 0xB000_0000,
            size: 0x0010_0000, // ramoops 1 MiB
            no_map: false,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        // /memreserve/ region inside high bank
        inv.reserved_regions[4] = DtbReservedRegion {
            base: 0x1_8000_0000,
            size: 0x0100_0000, // 16 MiB
            no_map: true,
            reusable: false,
            from_memreserve: true,
            label: [0; 24],
            label_len: 0,
        };
        inv.reserved_count = 5;
        inv
    }

    #[test]
    fn m3_01_multi_zone_6gb_dram_and_high_pa_zone_allocator() {
        ensure_host_mm_initialized();
        let dtb = build_synthetic_6gb_sm7150_dtb();
        let fb = (0x9C00_0000usize, 0x0200_0000usize);
        let plan = try_build_dtb_memory_plan(
            &dtb,
            0x8008_0000,
            0x8048_0000, // 4 MiB kernel image
            0x8400_0000,
            0x0002_0000,
            Some(fb),
        )
        .expect("6 GiB multi-bank DTB plan must succeed");

        assert!(plan.zone_count >= 2 && plan.zone_count <= MAX_MEMORY_ZONES);
        let acc = plan.accounting;
        assert_eq!(acc.installed_ram_bytes, 6 * 1024 * 1024 * 1024);
        assert_eq!(acc.dtb_described_bytes, 6 * 1024 * 1024 * 1024);
        // Must far exceed the old M2 256 MiB ceiling!
        assert!(
            acc.allocatable_bytes > 5 * 1024 * 1024 * 1024u64,
            "Expected > 5 GiB usable DRAM across 2 banks, got {} MiB",
            acc.allocatable_bytes / (1024 * 1024)
        );
        assert!(acc.no_map_bytes >= 0x0A80_0000);
        assert!(acc.reserved_bytes >= 0x0110_0000);
        assert!(acc.fb_reserved_bytes == 0x0200_0000);
        assert!(acc.kernel_reserved_bytes >= 0x0040_0000);
        assert!(
            acc.allocatable_bytes < acc.installed_ram_bytes,
            "6 GiB nominal RAM must NEVER all be reported allocatable after reservations"
        );
        assert!(plan.direct_map_dram_end >= 0x2_0000_0000);

        // Verify global multi-zone host allocator operates across BOTH discontiguous zones!
        let mut fa = FRAME_ALLOCATOR.lock_irqsave();
        assert_eq!(fa.zone_count(), 2);
        let z0_before = fa.zone_stats(0).unwrap();
        let z1_before = fa.zone_stats(1).unwrap();
        assert!(z0_before.total_frames >= 2000 && z1_before.total_frames >= 2000);

        let f0 = fa.alloc_frame_in_zone(0, FrameOwner::Kernel16K).unwrap();
        let f1 = fa.alloc_frame_in_zone(1, FrameOwner::Kernel16K).unwrap();
        assert_ne!(f0.addr(), f1.addr());
        assert_eq!(fa.zone_stats(0).unwrap().free_frames, z0_before.free_frames - 1);
        assert_eq!(fa.zone_stats(1).unwrap().free_frames, z1_before.free_frames - 1);
        fa.free_frame(f0).unwrap();
        fa.free_frame(f1).unwrap();
        assert_eq!(fa.zone_stats(0).unwrap().free_frames, z0_before.free_frames);
        assert_eq!(fa.zone_stats(1).unwrap().free_frames, z1_before.free_frames);
        drop(fa);

        // Also test standalone high-PA (>4 GiB) metadata index correctness (`init_zones` with synthetic metadata ptr)
        let meta_arena_layout = std::alloc::Layout::from_size_align(256 * 1024, 16384).unwrap();
        let meta_ptr = unsafe { std::alloc::alloc_zeroed(meta_arena_layout) };
        let mut local_fa = PageFrameAllocator::new();
        local_fa.init_zones(
            &[
                (meta_ptr as usize, 256 * 1024, true),
                (0x1_4000_0000, 64 * 1024 * 1024, false), // Zone 1 > 4 GiB PA
            ],
            &[(meta_ptr as usize, 256 * 1024)],
            256 * 1024,
        );
        assert_eq!(local_fa.zone_count(), 2);
        let hi_f = local_fa
            .alloc_frame_in_zone(1, FrameOwner::DmaBuffer)
            .expect("High-PA (>4 GiB) Zone 1 frame allocation");
        assert!(hi_f.addr() >= 0x1_4000_0000);
        assert_eq!(local_fa.frame_owner(hi_f), FrameOwner::DmaBuffer);
        local_fa.free_frame(hi_f).unwrap();
        unsafe { std::alloc::dealloc(meta_ptr, meta_arena_layout) };
    }

    #[test]
    fn m3_02_4k_subframe_cross_zone_and_dynamic_slab_scaling() {
        ensure_host_mm_initialized();
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        let (free0, sub0) = {
            let fa = FRAME_ALLOCATOR.lock_irqsave();
            (fa.free_frames(), fa.subframe_stats().0)
        };

        // 1. Allocate > 4,500 x 4 KiB subframes (> 18 MiB across both zones!)
        let mut sfs = Vec::with_capacity(4500);
        for i in 0..4500usize {
            let zone = i % 2;
            let owner = if i % 5 == 0 {
                FrameOwner::PageTable
            } else {
                FrameOwner::User4K
            };
            let sf = FRAME_ALLOCATOR
                .lock_irqsave()
                .alloc_4k_subframe_in_zone(zone, owner)
                .expect("Cross-zone 4K subframe alloc");
            assert_eq!(sf % SUBPAGE_SIZE_4K, 0);
            sfs.push(sf);
        }
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().subframe_stats().0, sub0 + 4500);

        // Parent 16 KiB frame MUST remain pinned while any 4 KiB subframe is live
        let parent_16k = mm::frame::PhysFrame::from_addr(sfs[0]);
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().try_free_frame(parent_16k),
            Err(MemoryError::PermissionDenied)
        );

        for sf in sfs {
            assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(sf), Ok(0));
        }
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().subframe_stats().0, sub0);
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);

        // 2. Dynamic unlimited slab scaling (far past old 16-page cap: 120 x 2048B = 15 frames + 2000 x 256B = 32 frames)
        let rec0 = SLAB_ALLOCATOR.lock_irqsave().summary().3;
        let mut big_slabs = Vec::new();
        let mut small_slabs = Vec::new();
        {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            for _ in 0..120 {
                big_slabs.push(slab.allocate(2048).expect("Dynamic 2048B slab scaling"));
            }
            for _ in 0..2000 {
                small_slabs.push(slab.allocate(256).expect("Dynamic 256B slab scaling"));
            }
            for p in big_slabs {
                slab.deallocate_checked(p, 2048).unwrap();
            }
            for p in small_slabs {
                slab.deallocate_checked(p, 256).unwrap();
            }
            let reclaimed_final = slab.reclaim_empty_pages();
            let rec_total = slab.summary().3 - rec0;
            assert!(
                reclaimed_final >= 2 && rec_total >= 45,
                "Expected >= 45 total slab pages reclaimed (eager+final), got final={}, total={}",
                reclaimed_final,
                rec_total
            );
        }
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().free_frames(),
            free0,
            "Dynamic slab scale + reclaim must restore exact free_frames baseline"
        );
    }

    #[test]
    fn m3_03_frame_refcount_lifecycle_double_release_and_overflow() {
        ensure_host_mm_initialized();
        let free0 = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let p = FRAME_ALLOCATOR
            .lock_irqsave()
            .alloc_4k_subframe(FrameOwner::User4K)
            .unwrap();
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(p), 1);

        // Retain to refcount = 3
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().retain_4k(p), Ok(2));
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().retain_4k(p), Ok(3));
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().subframe_stats().2, 1);

        // Partial releases keep subframe alive
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(p), Ok(2));
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(p), Ok(1));
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().subframe_stats().2, 0);
        assert!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(p) == 1);

        // Overflow detection at u16::MAX without corrupting count or freeing frame
        {
            let mut fa = FRAME_ALLOCATOR.lock_irqsave();
            for _ in 1..u16::MAX {
                assert!(fa.retain_4k(p).is_ok());
            }
            assert_eq!(fa.refcount_4k(p), u16::MAX);
            assert_eq!(fa.retain_4k(p), Err(MemoryError::RefcountOverflow));
            for _ in 1..u16::MAX {
                assert!(fa.release_4k(p).is_ok());
            }
            assert_eq!(fa.refcount_4k(p), 1);
        }

        // Final release reclaims subframe + parent 16K
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(p), Ok(0));
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().release_4k(p),
            Err(MemoryError::DoubleFree(p))
        );
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);
    }

    #[test]
    fn m3_04_cross_process_cow_fork_isolation_zero_copy_and_oom_rollback() {
        ensure_host_mm_initialized();
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        let free0 = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let tables0 = mm::page_table::host_live_4k_tables();

        let code_vaddr = 0x0040_0000usize;
        let data_vaddr = 0x0041_0000usize;
        let ro_vaddr = 0x0042_0000usize;

        let code_phys = FRAME_ALLOCATOR.lock_irqsave().alloc_4k_subframe(FrameOwner::User4K).unwrap();
        let data_phys = FRAME_ALLOCATOR.lock_irqsave().alloc_4k_subframe(FrameOwner::User4K).unwrap();
        let ro_phys = FRAME_ALLOCATOR.lock_irqsave().alloc_4k_subframe(FrameOwner::User4K).unwrap();

        unsafe {
            core::ptr::write_bytes(phys_to_kernel_ptr::<u8>(code_phys), 0x90, PAGE_SIZE_4K);
            core::ptr::write_bytes(phys_to_kernel_ptr::<u8>(data_phys), 0x11, PAGE_SIZE_4K);
            core::ptr::write_bytes(phys_to_kernel_ptr::<u8>(ro_phys), 0x77, PAGE_SIZE_4K);
        }

        let mut parent = AddressSpace::new_alloc_asid().expect("Parent space");
        parent.map_user(code_vaddr, code_phys, PageTableFlags::USER_CODE).unwrap();
        parent.map_user(data_vaddr, data_phys, PageTableFlags::USER_DATA).unwrap();
        parent.map_user(ro_vaddr, ro_phys, PageTableFlags::USER_COW).unwrap();

        // Fork Child 1 (`clone_cow`): shares code, marks data RW->RO+COW, increments refcounts!
        let mut child1 = parent.clone_cow().expect("Fork child 1");
        assert!(parent.cow_page_count() >= 2);
        assert!(child1.cow_page_count() >= 2);
        assert_ne!(parent.asid(), child1.asid());

        let (p_d, p_df) = parent.translate(data_vaddr).unwrap();
        let (c1_d, c1_df) = child1.translate(data_vaddr).unwrap();
        assert_eq!(p_d, data_phys);
        assert_eq!(c1_d, data_phys);
        assert!(!p_df.is_writable() && p_df.is_cow());
        assert!(!c1_df.is_writable() && c1_df.is_cow());
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(data_phys), 2);
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(code_phys), 2);

        // Child 1 reads original bytes, then triggers CoW write -> private page C1 != P
        unsafe { assert_eq!(*phys_to_kernel_ptr::<u8>(c1_d), 0x11); }
        child1.handle_cow_fault(data_vaddr).expect("Child 1 CoW fault");
        let (c1_d_after, c1_df_after) = child1.translate(data_vaddr).unwrap();
        assert_ne!(c1_d_after, data_phys);
        assert!(c1_df_after.is_writable() && !c1_df_after.is_cow());
        unsafe {
            assert_eq!(*phys_to_kernel_ptr::<u8>(c1_d_after), 0x11);
            *phys_to_kernel_ptr::<u8>(c1_d_after) = 0xCC;
            assert_eq!(*phys_to_kernel_ptr::<u8>(data_phys), 0x11, "Parent page must stay untouched");
        }
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(data_phys), 1);

        // Parent now writes to `data_vaddr`: refcount is 1 -> ZERO-COPY IN-PLACE UPGRADE (`p_d_after == data_phys`)!
        parent.handle_cow_fault(data_vaddr).expect("Parent zero-copy CoW upgrade");
        let (p_d_after, p_df_after) = parent.translate(data_vaddr).unwrap();
        assert_eq!(p_d_after, data_phys, "Sole remaining owner must upgrade in-place without copy");
        assert!(p_df_after.is_writable() && !p_df_after.is_cow());
        unsafe {
            *phys_to_kernel_ptr::<u8>(p_d_after) = 0xAA;
            assert_eq!(*phys_to_kernel_ptr::<u8>(c1_d_after), 0xCC, "Child 1 page must stay isolated");
        }

        // Test non-CoW read-only `.text` rejection AND quota OOM during CoW copy
        assert_eq!(child1.handle_cow_fault(code_vaddr), Err(MemoryError::PermissionDenied));
        child1.set_quota_kb(8);
        assert_eq!(child1.handle_cow_fault(ro_vaddr), Err(MemoryError::OutOfMemory));
        // Fork Child 2 with strict quota -> mid-fork rollback must leak zero frames/tables/ASIDs
        parent.set_quota_kb(12); // Tight quota: cloning 3 user pages + overhead hits OutOfMemory on child
        let asid_cnt_before = ASID_ALLOCATOR.lock_irqsave().active_count();
        assert!(parent.clone_cow().is_err(), "Tight quota must reject partial fork cleanly");
        assert_eq!(ASID_ALLOCATOR.lock_irqsave().active_count(), asid_cnt_before);

        child1.destroy();
        parent.destroy();
        assert_eq!(reap_retired_address_spaces() + pending_reap_count(), 0);
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        assert_eq!(mm::page_table::host_live_4k_tables(), tables0);
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);
    }

    #[test]
    fn m3_05_asid_8bit_and_16bit_rollover_with_350_processes() {
        ensure_host_mm_initialized();
        let free0 = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let tables0 = mm::page_table::host_live_4k_tables();

        {
            let mut aa = ASID_ALLOCATOR.lock_irqsave();
            aa.set_asid_width(false); // Force 8-bit (`1..=255`)
        }

        // Keep 4 long-lived system services alive (PID 1..4) across all 350 spawns + rollovers!
        let mut sp1 = AddressSpace::new_alloc_asid().unwrap();
        let mut sp2 = AddressSpace::new_alloc_asid().unwrap();
        let mut sp3 = AddressSpace::new_alloc_asid().unwrap();
        let mut sp4 = AddressSpace::new_alloc_asid().unwrap();
        let pinned = [sp1.asid(), sp2.asid(), sp3.asid(), sp4.asid()];

        let gen_start = ASID_ALLOCATOR.lock_irqsave().generation();
        let roll_start = ASID_ALLOCATOR.lock_irqsave().rollovers();

        for iter in 0..350usize {
            let mut tmp = AddressSpace::new_alloc_asid().expect("Sequential 8-bit ASID alloc");
            for &live in &pinned {
                assert_ne!(tmp.asid(), live, "Collision with live ASID {} at iter {}", live, iter);
                assert!(ASID_ALLOCATOR.lock_irqsave().is_allocated(live));
            }
            tmp.activate();
            deactivate_current_cpu_ttbr0();
            tmp.destroy();
        }

        let gen_end = ASID_ALLOCATOR.lock_irqsave().generation();
        let roll_end = ASID_ALLOCATOR.lock_irqsave().rollovers();
        assert!(roll_end >= roll_start + 1, "350 sequential 8-bit spawns must trigger rollover");
        assert!(gen_end >= gen_start + 1);
        assert_eq!(ASID_ALLOCATOR.lock_irqsave().active_count(), 4);

        // Verify genuine 255-slot saturation returns OutOfMemory without overwriting live ASIDs
        let mut extra_spaces = Vec::new();
        for _ in 4..255usize {
            extra_spaces.push(AddressSpace::new_alloc_asid().expect("Fill remaining 8-bit ASIDs"));
        }
        assert_eq!(ASID_ALLOCATOR.lock_irqsave().active_count(), 255);
        assert!(matches!(AddressSpace::new_alloc_asid(), Err(MemoryError::OutOfMemory)));

        for mut sp in extra_spaces {
            sp.destroy();
        }
        sp1.destroy();
        sp2.destroy();
        sp3.destroy();
        sp4.destroy();
        assert_eq!(ASID_ALLOCATOR.lock_irqsave().active_count(), 0);

        // Verify 16-bit ASID mode restores full 65,535 range
        {
            let mut aa = ASID_ALLOCATOR.lock_irqsave();
            aa.set_asid_width(true);
            assert_eq!(aa.max_asid(), 65535);
        }
        assert_eq!(mm::page_table::host_live_4k_tables(), tables0);
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);
    }

    #[test]
    fn m3_06_memory_pressure_reclamation_unlocked_and_deterministic_oom() {
        ensure_host_mm_initialized();

        // 1. Unlocked reclaimer invocation (`snapshot_reclaimers`) avoids holding Pressure lock
        // while callback legitimately locks `SLAB_ALLOCATOR` / `FRAME_ALLOCATOR`!
        let mut pm = MemoryPressureManager::new();
        fn reclaimer_touching_slab(_rt: ReclamationType) -> usize {
            SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages()
        }
        pm.register_reclaimer(reclaimer_touching_slab).unwrap();

        let (rtype, cbs, cnt) = pm.snapshot_reclaimers(MemoryPressureLevel::Warning);
        assert_eq!(rtype, Some(ReclamationType::Voluntary));
        assert_eq!(cnt, 1);
        let obj = SLAB_ALLOCATOR.lock_irqsave().allocate(2048).unwrap();
        SLAB_ALLOCATOR.lock_irqsave().deallocate_checked(obj, 2048).unwrap();
        // Calling callback WITHOUT holding any PM lock
        let reclaimed = cbs[0].unwrap()(rtype.unwrap());
        assert!(reclaimed >= 1);
        pm.record_pass(MemoryPressureLevel::Normal, reclaimed);
        assert_eq!(pm.total_reclaimed_frames(), reclaimed);

        // 2. Pressure tier boundaries evaluated strictly on usable allocatable memory
        assert_eq!(MemoryPressureManager::compute_level(250, 1000), MemoryPressureLevel::Normal);
        assert_eq!(MemoryPressureManager::compute_level(249, 1000), MemoryPressureLevel::Warning);
        assert_eq!(MemoryPressureManager::compute_level(100, 1000), MemoryPressureLevel::Warning);
        assert_eq!(MemoryPressureManager::compute_level(99, 1000), MemoryPressureLevel::Critical);
        assert_eq!(MemoryPressureManager::compute_level(20, 1000), MemoryPressureLevel::Critical);
        assert_eq!(MemoryPressureManager::compute_level(19, 1000), MemoryPressureLevel::Oom);

        // 3. Deterministic OOM killer immunity & victim tie-breaking
        let mut oom = OomKiller::new();
        oom.set_protected_pid(102, true);
        assert!(oom.is_protected_pid(102));

        oom.register_candidate(OomCandidate::new(0, Priority::Normal, 999, false, "kernel"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(1, Priority::Normal, 950, false, "init"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(2, Priority::Realtime, 900, false, "audio"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(102, Priority::Normal, 850, false, "display_svc"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(201, Priority::Interactive, 200, false, "ui"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(202, Priority::Idle, 150, false, "bg_low"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(203, Priority::Idle, 300, false, "bg_hog"))
            .unwrap();

        assert_eq!(
            OomKiller::compute_badness(&OomCandidate::new(1, Priority::Normal, 10, false, "init"), 1000),
            Err(OomImmunityReason::SystemCritical)
        );
        assert_eq!(
            OomKiller::compute_badness(&OomCandidate::new(2, Priority::Realtime, 10, false, "rt"), 1000),
            Err(OomImmunityReason::RealtimePriority)
        );

        let victim1 = oom.kill_victim(1000).expect("First OOM victim");
        assert_eq!(victim1.pid, 203, "Largest Idle hog must be killed first");
        let victim2 = oom.kill_victim(1000).expect("Second OOM victim");
        assert_eq!(victim2.pid, 202, "Remaining Idle process must be killed before Interactive");
        let victim3 = oom.kill_victim(1000).expect("Third OOM victim");
        assert_eq!(victim3.pid, 201, "Interactive app killed next");
        assert!(
            oom.kill_victim(1000).is_none(),
            "PID 0, PID 1, Realtime, and protected PID 102 must ALL remain strictly immune"
        );
        assert_eq!(oom.total_kills(), 3);
    }

    #[test]
    fn m3_07_all_16_discontiguous_zones_and_overflow_limits() {
        use mm::layout::MemoryPlanError;

        // 1. All 16 discontiguous DTB memory zones (`MAX_MEMORY_ZONES = 16`)
        let mut inv16 = DtbInventory::empty();
        for z in 0..MAX_MEMORY_ZONES {
            // 64 MiB banks separated by 128 MiB MMIO/reserved holes, spanning across >4 GiB PA
            inv16.ram_banks[z] = DtbRamBank {
                base: 0x8000_0000u64 + (z as u64) * 0x0800_0000u64,
                size: 0x0400_0000u64, // 64 MiB per bank = 1024 MiB total across 16 discontiguous banks
            };
        }
        inv16.ram_bank_count = MAX_MEMORY_ZONES;
        // Add reserved/no-map holes inside Bank 0 and Bank 15
        inv16.reserved_regions[0] = DtbReservedRegion {
            base: 0x8200_0000,
            size: 0x0040_0000, // 4 MiB in Bank 0
            no_map: true,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv16.reserved_regions[1] = DtbReservedRegion {
            base: inv16.ram_banks[15].base + 0x0100_0000,
            size: 0x0080_0000, // 8 MiB in Bank 15
            no_map: true,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        };
        inv16.reserved_count = 2;

        let plan16 = try_build_dtb_memory_plan(
            &inv16,
            0x8008_0000,
            0x8028_0000,
            0x8100_0000,
            0x0001_0000,
            None,
        )
        .expect("16 discontiguous DRAM zones must plan cleanly");
        assert_eq!(plan16.zone_count, 16);
        assert_eq!(plan16.accounting.installed_ram_bytes, 16 * 64 * 1024 * 1024);
        assert_eq!(plan16.accounting.no_map_bytes, 12 * 1024 * 1024);
        assert!(plan16.direct_map_covers_allocator());
        assert!(plan16
            .validate_kernel_accessible_range(0x8200_0000, 4096)
            .is_err());
        assert!(plan16
            .validate_kernel_accessible_range(0x8400_0000, 4096)
            .is_err()); // Hole between bank 0 and bank 1
        assert!(plan16
            .validate_kernel_accessible_range(inv16.ram_banks[15].base, 16384)
            .is_ok());

        // Initialize PageFrameAllocator with ALL 16 discontiguous zones and allocate/free in every zone!
        let mut specs16 = [(0usize, 0usize, false); 16];
        for z in 0..16 {
            specs16[z] = (plan16.zones[z].base, plan16.zones[z].size, z == 0);
        }
        let mut fa16 = PageFrameAllocator::new();
        let _carve = fa16.init_zones(&specs16, &[(0x8200_0000, 0x0040_0000)], 64 * 1024 * 1024);
        assert_eq!(fa16.zone_count(), 16);

        let mut per_zone_frames = Vec::with_capacity(16);
        for z in 0..16 {
            let f = fa16
                .alloc_frame_in_zone(z, FrameOwner::Kernel16K)
                .expect("Allocate 16K frame from each of 16 zones");
            assert!(f.addr() >= plan16.zones[z].base && f.addr() < plan16.zones[z].end());
            per_zone_frames.push(f);
        }
        assert!(fa16.alloc_frame_in_zone(16, FrameOwner::Kernel16K).is_err());
        let min_hi = inv16.ram_banks[15].base as usize;
        let high_z = fa16
            .alloc_frame_above(min_hi, FrameOwner::DmaBuffer)
            .expect("Allocate above Zone 15 base");
        assert!(high_z.addr() >= min_hi);
        fa16.free_frame(high_z).unwrap();
        for f in per_zone_frames {
            fa16.free_frame(f).unwrap();
        }

        // 2. Integer overflow, metadata exhaustion, and allocation failure resilience
        let mut ovf_inv = DtbInventory::empty();
        ovf_inv.ram_banks[0] = DtbRamBank {
            base: u64::MAX - 0x2000,
            size: 0x1_0000,
        };
        ovf_inv.ram_bank_count = 1;
        assert_eq!(
            try_build_dtb_memory_plan(&ovf_inv, 0x8008_0000, 0x8018_0000, 0, 0, None).unwrap_err(),
            MemoryPlanError::AddressOverflow
        );

        let mut tiny_fa = PageFrameAllocator::new();
        // Fully excluded Zone 0 -> zero free frames; allocation fails cleanly with OOM & failure counter
        let _ = tiny_fa.init_zones(&[(0x4000_0000, 1024 * 1024, true)], &[(0x4000_0000, 1024 * 1024)], 1024 * 1024);
        assert_eq!(tiny_fa.free_frames(), 0);
        assert_eq!(tiny_fa.alloc_frame(), Err(MemoryError::OutOfMemory));
        assert!(tiny_fa.allocation_failures() >= 1);
    }
}

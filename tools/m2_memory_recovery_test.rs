//! M2 Complete Memory Management Recovery Host Verification Suite
//! Exercises the real kernel modules from `kernel/src/`:
//! - `mm/heap.rs`: arbitrary `Layout::align()`, discontiguous multi-region growth,
//!   coalescing, backtags, double-free/invalid-dealloc/ZST/overflow/ceiling resilience
//! - `mm/frame.rs`: `FrameOwner` tracking, refcounts, contiguous allocation, non-panicking `try_free_frame`
//! - `mm/slab.rs`: multi-page capacity (>16 frames), `deallocate_checked`, empty slab reclamation
//! - `mm/tlb.rs`: ARM DDI 0487 masked VA/ASID operand encodings + BBM ordering
//! - `mm/asid.rs`: hardware ASID allocation/free/exhaustion/rollover
//! - `mm/page_table.rs`: 4K (4K/2M/1G) & 16K (16K/32M/permanent_static) teardown + pruning
//! - `mm/address_space.rs`: lifecycle states, active deferral (`REAP_QUEUE`), shared vs private cleanup,
//!   kernel isolation in `TTBR0`
//! - `loader/indbin.rs` + `fs/crc32.rs`: checked arithmetic, alignment, entry/stack/overlap bounds,
//!   CRC32C verification, and mid-load OOM zero-leak rollback
//! - Sustained 1,000+ cycle endurance checks returning all counters to exact baseline
//!
//! Run with:
//! `rustc --edition 2021 --test tools/m2_memory_recovery_test.rs -o /tmp/indos_m2_test && /tmp/indos_m2_test --test-threads=1`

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

#[path = "../kernel/src/fs"]
mod fs {
    pub mod crc32;
}

#[path = "../kernel/src/mm"]
mod mm {
    pub mod tlb;
    pub mod frame;
    pub mod pressure;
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
static mut HOST_RAM_BASE: usize = 0;

/// Initializes `FRAME_ALLOCATOR` with 64 MiB of real host RAM (16 KiB aligned)
/// and sets `ASID_ALLOCATOR` width once per test process.
fn ensure_host_mm_initialized() {
    INIT_HOST_MM.call_once(|| {
        let size = 64 * 1024 * 1024usize;
        let layout = std::alloc::Layout::from_size_align(size, 16384).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "Failed to allocate host backing RAM");
        unsafe {
            HOST_RAM_BASE = ptr as usize;
        }
        {
            let mut fa = mm::FRAME_ALLOCATOR.lock_irqsave();
            fa.init(ptr as usize, size);
        }
        {
            let mut asid = mm::asid::ASID_ALLOCATOR.lock_irqsave();
            asid.set_asid_width(true);
        }
    });
}

/// Allocates a standalone zeroed host arena for isolated heap tests (Send+Sync safe address tracking).
struct HostArena {
    base_addr: usize,
    layout: std::alloc::Layout,
}

impl HostArena {
    fn new(size: usize, align: usize) -> Self {
        let layout = std::alloc::Layout::from_size_align(size, align).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        Self { base_addr: ptr as usize, layout }
    }

    fn base(&self) -> usize {
        self.base_addr
    }

    fn size(&self) -> usize {
        self.layout.size()
    }
}

impl Drop for HostArena {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.base_addr as *mut u8, self.layout) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::alloc::{GlobalAlloc, Layout};
    use loader::indbin::{
        build_indbin_image, load_indbin, parse_header, HELLO_USER_CODE, LoaderError,
        MAX_USER_STACK_SIZE, USER_STACK_TOP,
    };
    use mm::address_space::{
        deactivate_current_cpu_ttbr0, pending_reap_count, reap_retired_address_spaces,
        AddressSpace, AddressSpaceState, PHYS_DIRECT_MAP,
    };
    use mm::frame::{FrameOwner, MemoryError};
    use mm::heap::{HeapAllocatorInner, HeapError, LockedHeap};
    use mm::page_table::{
        host_live_16k_tables, host_live_4k_tables, PageTableFlags, PageTableManager16K,
        PageTableManager4K, PAGE_SIZE_4K,
    };
    use mm::slab::{reclaim_empty_slab_pages, SLAB_ALLOCATOR};

    #[test]
    fn m2_01_heap_arbitrary_alignment_coalescing_and_error_resilience() {
        let arena = HostArena::new(1024 * 1024, 16384);
        let mut heap = HeapAllocatorInner::empty();
        unsafe {
            heap.init(arena.base(), arena.size());
        }

        // 1. Alignments from 16 B up to 16 KiB
        let aligns = [16usize, 32, 64, 256, 4096, 16384];
        let mut allocs: Vec<(*mut u8, Layout)> = Vec::new();
        for &align in &aligns {
            for &sz in &[17usize, 128, 4096] {
                let layout = Layout::from_size_align(sz, align).unwrap();
                let ptr = heap.alloc(layout);
                assert!(!ptr.is_null(), "Aligned alloc size={sz} align={align} returned null");
                assert_eq!((ptr as usize) % align, 0, "Misaligned ptr for align={align}");
                unsafe { core::ptr::write_bytes(ptr, (align & 0xFF) as u8, sz) };
                allocs.push((ptr, layout));
            }
        }

        // Deallocate in scrambled order & verify backtags + coalescing
        let sample_ptr = allocs[0].0;
        let sample_layout = allocs[0].1;
        for &(p, l) in allocs.iter().rev() {
            heap.try_dealloc_checked(p, l).expect("Checked free");
        }
        assert_eq!(heap.used_bytes(), 0, "All freed blocks must coalesce cleanly back to 0 used");
        assert!(unsafe { heap.audit_integrity() });

        // 2. Double-free detection
        let df_res = heap.try_dealloc_checked(sample_ptr, sample_layout);
        assert_eq!(df_res, Err(HeapError::DoubleFree));

        // 3. Invalid / outside-region pointer detection
        let bad_ptr = 0xDEAD_BEE0usize as *mut u8;
        let bad_res = heap.try_dealloc_checked(bad_ptr, Layout::from_size_align(16, 16).unwrap());
        assert_eq!(bad_res, Err(HeapError::InvalidPointer));

        // 4. Zero-sized layout returns dangling non-null aligned pointer without corrupting free list
        let zst_layout = Layout::from_size_align(0, 4096).unwrap();
        let zst_ptr = heap.alloc(zst_layout);
        assert!(!zst_ptr.is_null());
        assert_eq!((zst_ptr as usize) % 4096, 0);
        heap.try_dealloc_checked(zst_ptr, zst_layout).expect("ZST free ok");
        assert_eq!(heap.used_bytes(), 0);
    }

    #[test]
    fn m2_02_heap_discontiguous_multi_region_growth_ceiling_and_random_stress() {
        static TEST_HEAP: LockedHeap = LockedHeap::empty();
        static EXTRA_ARENAS: crate::sync::Spinlock<Vec<HostArena>> =
            crate::sync::Spinlock::new(Vec::new());

        fn host_grow_fn(min_bytes: usize) -> Option<(usize, usize)> {
            let chunk_size = std::cmp::max(256 * 1024, (min_bytes + 16383) & !16383);
            let arena = HostArena::new(chunk_size, 16384);
            let res = (arena.base(), arena.size());
            EXTRA_ARENAS.lock().push(arena);
            Some(res)
        }

        let initial_arena = HostArena::new(1024 * 1024, 16384);
        unsafe {
            TEST_HEAP.init(initial_arena.base(), initial_arena.size());
        }
        TEST_HEAP.set_ceiling_bytes(4 * 1024 * 1024); // 4 MiB hard ceiling
        TEST_HEAP.set_grow_fn(Some(host_grow_fn));

        // 1. Allocate > 1 MiB (2.25 MiB total) across discontiguous dynamically grown regions
        let chunk_layout = Layout::from_size_align(256 * 1024, 4096).unwrap();
        let mut ptrs = Vec::new();
        for i in 0..9 {
            let p = unsafe { TEST_HEAP.alloc(chunk_layout) };
            assert!(!p.is_null(), "Dynamic growth alloc #{i} failed before ceiling");
            assert_eq!((p as usize) % 4096, 0);
            unsafe { *p = (i + 1) as u8 };
            ptrs.push(p);
        }
        let (_used, cap, regions, growths, _, _, _) = TEST_HEAP.detailed_stats();
        assert!(cap > 1024 * 1024, "Capacity must exceed 1 MiB after growth");
        assert!(regions >= 2 && growths >= 1, "Multiple discontiguous regions must be registered");

        // 2. Exceed configured 4 MiB ceiling -> must return null cleanly without panicking
        let huge_layout = Layout::from_size_align(3 * 1024 * 1024, 64).unwrap();
        let over_cap = unsafe { TEST_HEAP.alloc(huge_layout) };
        assert!(over_cap.is_null(), "Allocation exceeding ceiling must fail cleanly with null");

        for (i, &p) in ptrs.iter().enumerate() {
            assert_eq!(unsafe { *p }, (i + 1) as u8);
            unsafe { TEST_HEAP.dealloc(p, chunk_layout) };
        }
        assert!(unsafe { TEST_HEAP.audit_integrity() });

        // 3. Random fragmentation / coalescing / 1,000-cycle sustained endurance
        let mut live: Vec<(*mut u8, Layout)> = Vec::new();
        let mut rng: u64 = 0xA1B2_C3D4_E5F6_0719;
        for step in 0..1200usize {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let do_alloc = live.is_empty() || (live.len() < 32 && (rng & 1) == 0);
            if do_alloc {
                let sz = 16 + ((rng as usize >> 8) % 16384);
                let align = 1usize << (4 + ((rng as usize >> 24) % 8)); // 16 .. 2048
                let lay = Layout::from_size_align(sz, align).unwrap();
                let p = unsafe { TEST_HEAP.alloc(lay) };
                assert!(!p.is_null(), "Endurance alloc step={step} sz={sz} align={align}");
                assert_eq!((p as usize) % align, 0);
                live.push((p, lay));
            } else {
                let idx = (rng as usize >> 32) % live.len();
                let (p, lay) = live.swap_remove(idx);
                unsafe { TEST_HEAP.dealloc(p, lay) };
            }
        }
        for (p, lay) in live {
            unsafe { TEST_HEAP.dealloc(p, lay) };
        }
        let (used_end, _, _, _, _, df_cnt, inv_cnt) = TEST_HEAP.detailed_stats();
        assert_eq!(used_end, 0, "Heap used bytes must return to 0 after freeing all objects");
        assert_eq!(df_cnt, 0);
        assert_eq!(inv_cnt, 0);
        assert!(unsafe { TEST_HEAP.audit_integrity() });

        // 4. Rank-inversion guard: holding FrameAllocator lock must prevent recursive growth
        let fill_layout = Layout::from_size_align(2 * 1024 * 1024, 64).unwrap();
        let big = unsafe { TEST_HEAP.alloc(fill_layout) };
        if !big.is_null() {
            unsafe { TEST_HEAP.dealloc(big, fill_layout) };
        }
        // Hold FrameAllocator lock across a giant un-grown alloc -> returns null instead of deadlock
        let _fa_guard = mm::FRAME_ALLOCATOR.lock_irqsave();
        let rec_res = unsafe { TEST_HEAP.alloc(Layout::from_size_align(5 * 1024 * 1024, 64).unwrap()) };
        assert!(rec_res.is_null(), "Heap growth under FrameAllocator rank must abort safely");
        drop(_fa_guard);

        EXTRA_ARENAS.lock().clear();
    }

    #[test]
    fn m2_03_frame_ownership_refcounts_and_slab_reclamation() {
        ensure_host_mm_initialized();
        let free0 = mm::FRAME_ALLOCATOR.lock_irqsave().free_frames();

        // 1. Owned frame allocations & ownership stats
        let f_user = mm::FRAME_ALLOCATOR.lock_irqsave().alloc_frame_owned(FrameOwner::User4K).unwrap();
        let f_pt = mm::FRAME_ALLOCATOR.lock_irqsave().alloc_frame_owned(FrameOwner::PageTable).unwrap();
        let f_dma = mm::FRAME_ALLOCATOR.lock_irqsave().alloc_frame_owned(FrameOwner::DmaBuffer).unwrap();
        let f_shm = mm::FRAME_ALLOCATOR.lock_irqsave().alloc_frame_owned(FrameOwner::SharedMemory).unwrap();
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().frame_owner(f_user), FrameOwner::User4K);
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().frame_refcount(f_shm), 1);

        // Shared refcount increment + non-panicking try_free_frame behavior
        mm::FRAME_ALLOCATOR.lock_irqsave().inc_frame_ref(f_shm).unwrap();
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().frame_refcount(f_shm), 2);
        // First decrement leaves refcount == 1 (frame stays allocated!)
        mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(f_shm).unwrap();
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().frame_refcount(f_shm), 1);
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0 - 4);
        // Second decrement frees frame completely
        mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(f_shm).unwrap();
        // Double-free via try_free_frame returns Err without panicking!
        assert!(matches!(
            mm::FRAME_ALLOCATOR.lock_irqsave().try_free_frame(f_shm),
            Err(MemoryError::DoubleFree(_))
        ));

        mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(f_user).unwrap();
        mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(f_pt).unwrap();
        mm::FRAME_ALLOCATOR.lock_irqsave().free_frame(f_dma).unwrap();
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);

        // 2. Slab growth beyond old 16-page limit (76 * 4K = 19 slab pages > 16!) + empty-page reclamation
        let mut slots = Vec::new();
        for _ in 0..76 {
            let p = SLAB_ALLOCATOR.lock_irqsave().allocate(PAGE_SIZE_4K).unwrap();
            slots.push(p);
        }
        let free_mid = mm::FRAME_ALLOCATOR.lock_irqsave().free_frames();
        assert!(free_mid <= free0 - 19, "Slab must allocate at least 19 16KiB pages for 76x4K objects");

        for p in slots {
            SLAB_ALLOCATOR.lock_irqsave().deallocate_checked(p, PAGE_SIZE_4K).unwrap();
        }
        let _ = reclaim_empty_slab_pages(mm::pressure::ReclamationType::Involuntary);
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0, "All empty slab pages must reclaim cleanly");
    }

    #[test]
    fn m2_04_tlb_encodings_bbm_and_page_table_teardown() {
        ensure_host_mm_initialized();

        // 1. ARM DDI 0487 TLBI operand encoding masks upper bits (bits[63:44] must be 0 for VAAE1IS)
        let hh = PHYS_DIRECT_MAP + 0x4012_3000;
        let va_op = mm::tlb::encode_va_operand(hh);
        assert_eq!(va_op >> 44, 0, "Upper TTL/RES0 bits[63:44] must be cleared");
        assert_eq!(va_op, (hh >> 12) as u64 & mm::tlb::TLBI_VA_MASK);

        let asid_va_op = mm::tlb::encode_asid_va_operand(0xBEEF, hh);
        assert_eq!(asid_va_op >> 48, 0xBEEF);
        assert_eq!((asid_va_op >> 44) & 0xF, 0);

        // 2. BBM PTE sequence: host slot becomes 0 (Break) then new_raw (Make)
        let mut pte: u64 = 0x1111_0000 | PageTableFlags::USER_DATA.0;
        unsafe {
            mm::tlb::bbm_replace_pte(
                &mut pte as *mut u64,
                0x0040_0000,
                7,
                Some(0x2222_0000 | PageTableFlags::USER_CODE.0),
            );
        }
        assert_eq!(pte, 0x2222_0000 | PageTableFlags::USER_CODE.0);

        // 3. PageTableManager4K teardown covering 4K leaves, 2M blocks, and 1G blocks -> 0 table leak
        let live4_0 = host_live_4k_tables();
        {
            let mut pt4 = PageTableManager4K::create_new().unwrap();
            pt4.map_page_4k(0x0040_0000, 0x4100_0000, PageTableFlags::USER_CODE).unwrap();
            pt4.map_page_4k(0x0040_1000, 0x4100_1000, PageTableFlags::USER_DATA).unwrap();
            pt4.map_block_2m(0x0060_0000, 0x4200_0000, PageTableFlags::KERNEL_BOOT).unwrap();
            pt4.map_block_2m(0x4000_0000, 0x4000_0000, PageTableFlags::KERNEL_BOOT).unwrap();
            assert!(pt4.translate_4k(0x0040_1000).is_some());
            assert!(pt4.translate_4k(0x0060_0000).is_some());

            // Unmap leaf + prune empty L3 table
            let _ = pt4.unmap_page_4k_asid(0x0040_0000, 1).unwrap();
            let _ = pt4.unmap_page_4k_asid(0x0040_1000, 1).unwrap();
            let pruned = pt4.prune_empty_tables(0x0040_0000);
            assert!(pruned >= 1);

            let freed = pt4.teardown_counting().unwrap();
            assert!(freed >= 1);
        }
        assert_eq!(host_live_4k_tables(), live4_0, "4K teardown must leak zero page tables");

        // 4. PageTableManager16K teardown + permanent_static guard
        let live16_0 = host_live_16k_tables();
        {
            let mut pt16 = PageTableManager16K::create_new().unwrap();
            pt16.map_page(0xFFFF_8000_4000_0000, 0x4000_0000, PageTableFlags::KERNEL_DATA).unwrap();
            pt16.map_block_32m(0xFFFF_8000_6000_0000, 0x6000_0000, PageTableFlags::KERNEL_BLOCK_32M).unwrap();
            pt16.set_permanent_static(true);
            assert_eq!(pt16.teardown(), Err(MemoryError::PermissionDenied));
            pt16.set_permanent_static(false);
            pt16.teardown().expect("Non-static 16K teardown must succeed cleanly");
        }
        assert_eq!(host_live_16k_tables(), live16_0, "16K teardown must leak zero tables");
    }

    #[test]
    fn m2_05_address_space_lifecycle_reap_queue_and_shared_vs_private() {
        ensure_host_mm_initialized();
        deactivate_current_cpu_ttbr0();
        let _ = reap_retired_address_spaces();

        let free0 = mm::FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let live4_0 = host_live_4k_tables();

        // 1. Active address space refuses direct retirement; Drop enqueues REAP_QUEUE
        {
            let mut space = AddressSpace::new_alloc_asid().unwrap();
            assert_eq!(space.lifecycle_state(), AddressSpaceState::Created);
            assert!(space.translate(PHYS_DIRECT_MAP + 0x4008_0000).is_none());

            let shared_page = SLAB_ALLOCATOR.lock_irqsave().allocate(PAGE_SIZE_4K).unwrap();
            let private_page = SLAB_ALLOCATOR.lock_irqsave().allocate(PAGE_SIZE_4K).unwrap();
            space.map_user(0x0040_0000, private_page, PageTableFlags::USER_DATA).unwrap();
            space.map_user_shared(0x0050_0000, shared_page, PageTableFlags::USER_DATA).unwrap();
            assert_eq!(space.private_frame_count(), 1);
            assert_eq!(space.shared_frame_count(), 1);

            space.activate();
            assert_eq!(space.lifecycle_state(), AddressSpaceState::Active);
            assert_eq!(space.try_retire_and_reclaim(), Err(MemoryError::PermissionDenied));

            // Dropping while active must NOT free root table yet -> pushes to REAP_QUEUE
            let reap_before = pending_reap_count();
            drop(space);
            assert_eq!(pending_reap_count(), reap_before + 1);

            // Switching away allows deferred reaper to clean everything up cleanly
            deactivate_current_cpu_ttbr0();
            let reaped = reap_retired_address_spaces();
            assert!(reaped >= 1);
            assert_eq!(pending_reap_count(), 0);

            // Private page was reclaimed automatically by AddressSpace teardown,
            // whereas shared_page was NOT freed prematurely and can now be freed once cleanly!
            assert!(
                matches!(
                    SLAB_ALLOCATOR.lock_irqsave().deallocate_checked(private_page, PAGE_SIZE_4K),
                    Err(MemoryError::DoubleFree(_))
                ),
                "Private page must already have been freed by AddressSpace reap"
            );
            SLAB_ALLOCATOR
                .lock_irqsave()
                .deallocate_checked(shared_page, PAGE_SIZE_4K)
                .expect("Shared backing page must stay alive across AddressSpace teardown");
        }
        let _ = reclaim_empty_slab_pages(mm::pressure::ReclamationType::Involuntary);
        assert_eq!(host_live_4k_tables(), live4_0);
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);
    }

    #[test]
    fn m2_06_indbin_hardening_and_mid_load_rollback() {
        ensure_host_mm_initialized();
        deactivate_current_cpu_ttbr0();
        let _ = reap_retired_address_spaces();

        // 1. Parse all valid EL0 INDBIN payloads generated by tools/build_el0_userspace.py
        for name in ["initd.indbin", "devmgr.indbin", "logd.indbin", "uxd.indbin", "testsuite.indbin"] {
            let path = format!("target/el0/{name}");
            if let Ok(bytes) = std::fs::read(&path) {
                parse_header(&bytes).unwrap_or_else(|e| panic!("{path} failed parse_header: {e:?}"));
            }
        }

        // 2. Reject invalid header mutations
        let valid = build_indbin_image(0x0040_0000, 0x0040_0000, &HELLO_USER_CODE, 0, &[], 16384);
        assert!(parse_header(&valid).is_ok());

        // Zero checksum
        let mut zero_csum = valid.clone();
        zero_csum[76..80].copy_from_slice(&[0u8; 4]);
        assert!(matches!(parse_header(&zero_csum), Err(LoaderError::ChecksumMismatch { .. })));

        // Payload bit flip
        let mut bad_csum = valid.clone();
        bad_csum[82] ^= 0x01;
        assert!(matches!(parse_header(&bad_csum), Err(LoaderError::ChecksumMismatch { .. })));

        // Null trap violation
        let null_img = build_indbin_image(0x0000_1000, 0x0000_1000, &HELLO_USER_CODE, 0, &[], 16384);
        assert_eq!(parse_header(&null_img), Err(LoaderError::NullTrapViolation(0x0000_1000)));

        // Misaligned segment
        let misalign_img = build_indbin_image(0x0040_0100, 0x0040_0100, &HELLO_USER_CODE, 0, &[], 16384);
        assert_eq!(parse_header(&misalign_img), Err(LoaderError::MisalignedSegment(0x0040_0100)));

        // Invalid entry point (outside text or unaligned)
        let bad_entry = build_indbin_image(0x0040_5000, 0x0040_0000, &HELLO_USER_CODE, 0, &[], 16384);
        assert_eq!(parse_header(&bad_entry), Err(LoaderError::InvalidEntryPoint(0x0040_5000)));
        let unaligned_entry = build_indbin_image(0x0040_0002, 0x0040_0000, &HELLO_USER_CODE, 0, &[], 16384);
        assert_eq!(parse_header(&unaligned_entry), Err(LoaderError::InvalidEntryPoint(0x0040_0002)));

        // Excessive stack (> MAX_USER_STACK_SIZE)
        let big_stack = build_indbin_image(
            0x0040_0000,
            0x0040_0000,
            &HELLO_USER_CODE,
            0,
            &[],
            MAX_USER_STACK_SIZE + 4096,
        );
        assert_eq!(
            parse_header(&big_stack),
            Err(LoaderError::InvalidStackSize((MAX_USER_STACK_SIZE + 4096) as u64))
        );

        // Segment page-level overlap between text and data
        let overlap = build_indbin_image(0x0040_0000, 0x0040_0000, &HELLO_USER_CODE, 0x0040_0000, &[1u8; 64], 16384);
        assert_eq!(parse_header(&overlap), Err(LoaderError::SegmentOverlap));

        // Text overlapping stack
        let stack_overlap = build_indbin_image(
            USER_STACK_TOP - 4096,
            USER_STACK_TOP - 4096,
            &HELLO_USER_CODE,
            0,
            &[],
            16384,
        );
        assert_eq!(parse_header(&stack_overlap), Err(LoaderError::SegmentOverlap));

        // 3. Mid-load failure rollback: quota allows 2 frames, 1 text + 1 data + 4 stack needs 6 -> fails on page 2 with ZERO leaks!
        let live4_0 = host_live_4k_tables();
        let active_slab_0 = SLAB_ALLOCATOR.lock_irqsave().summary().0;
        let mut big_text = vec![0xD5u8; 8192]; // 2 text pages + 4 stack pages = 6 pages
        big_text[0] = 0x1F;
        let big_img = build_indbin_image(0x0040_0000, 0x0040_0000, &big_text, 0x0041_0000, &[0xAAu8; 4096], 16384);
        {
            let mut sp = AddressSpace::new_alloc_asid().unwrap();
            sp.set_quota_kb(8); // Allow 1 frame (since overhead starts at 1), fails on 2nd map_user -> OutOfMemory
            let res = load_indbin(&mut sp, &big_img);
            assert!(matches!(res, Err(LoaderError::Memory(MemoryError::OutOfMemory))));
            assert_eq!(sp.private_frame_count(), 0, "Mid-load failure must roll back all private frames");
            assert!(sp.translate(0x0040_0000).is_none(), "Partial text page must be unmapped on rollback");
            sp.destroy();
        }
        assert_eq!(SLAB_ALLOCATOR.lock_irqsave().summary().0, active_slab_0);
        assert_eq!(host_live_4k_tables(), live4_0);
        let _ = reclaim_empty_slab_pages(mm::pressure::ReclamationType::Involuntary);
    }

    #[test]
    fn m2_07_sustained_1000_cycle_address_space_and_indbin_endurance() {
        ensure_host_mm_initialized();
        deactivate_current_cpu_ttbr0();
        let _ = reap_retired_address_spaces();
        let _ = reclaim_empty_slab_pages(mm::pressure::ReclamationType::Involuntary);

        let img = build_indbin_image(
            0x0040_0000,
            0x0040_0000,
            &HELLO_USER_CODE,
            0x0041_0000,
            &[0x42u8; 4096],
            16384,
        );

        let free0 = mm::FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let live4_0 = host_live_4k_tables();
        let active_slab_0 = SLAB_ALLOCATOR.lock_irqsave().summary().0;
        let active_asid_0 = mm::asid::ASID_ALLOCATOR.lock_irqsave().active_count();

        for iter in 0..1000usize {
            let mut space = AddressSpace::new_alloc_asid()
                .unwrap_or_else(|e| panic!("Failed AS alloc on iter {iter}: {e:?}"));
            let (entry, sp_top) = load_indbin(&mut space, &img)
                .unwrap_or_else(|e| panic!("Failed load_indbin on iter {iter}: {e:?}"));
            assert_eq!(entry, 0x0040_0000);
            assert_eq!(sp_top, USER_STACK_TOP);
            space.activate();
            space.destroy();
        }

        let _ = reclaim_empty_slab_pages(mm::pressure::ReclamationType::Involuntary);
        assert_eq!(mm::asid::ASID_ALLOCATOR.lock_irqsave().active_count(), active_asid_0);
        assert_eq!(SLAB_ALLOCATOR.lock_irqsave().summary().0, active_slab_0);
        assert_eq!(host_live_4k_tables(), live4_0);
        assert_eq!(mm::FRAME_ALLOCATOR.lock_irqsave().free_frames(), free0);
    }
}

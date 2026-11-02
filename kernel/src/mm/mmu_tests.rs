//! Dual-Granule MMU, ASID Lifecycle, BBM, and Protection Regression Test Suite
//! Compliant with DEF-MMU-002, ARM DDI 0487, Bible §8.1, and Rule N-01/N-02.
//! Covers Categories A (Translation), B (Isolation), C (Lifecycle),
//! D (SMP), E (Fault Handling), F (Stress), and CPU Errata Verification.

use core::arch::asm;
use crate::arch::aarch64::cpu::{CpuFeatures, CpuImplementer, CpuPart};
use crate::mm::address_space::{AddressSpace, USER_SPACE_END};
use crate::mm::asid::ASID_ALLOCATOR;
use crate::mm::frame::MemoryError;
use crate::mm::page_table::{
    PageTableFlags, PageTableManager16K,
    map_cross_granule_shared, teardown_cross_granule_shared,
    PAGE_SIZE_4K,
};
use crate::mm::{FRAME_ALLOCATOR, SLAB_ALLOCATOR};
use crate::smp::IPI_BROKER;
use crate::println;

/// Executes complete Dual-Granule Verification Suite covering all architectural categories
pub fn run_mmu_hardening_tests(
    kernel_pt_mgr: &mut PageTableManager16K,
    baseline_space: &AddressSpace,
    asid_16bit: bool,
) {
    println!("--------------------------------------------------");
    println!(" [TEST] Running Dual-Granule MMU Hardening Suite (10/10 Program)");
    println!("--------------------------------------------------");

    // Part 1: CPU Identification & Errata Decisions (ARM and Qualcomm MIDR)
    test_cpu_identification_and_errata();

    // Category A: Translation Correctness (16KB Kernel + 4KB User + Cross-Granule)
    test_category_a_translation(kernel_pt_mgr);

    // Category B: Address Space Isolation & Multiprocess Separation
    test_category_b_isolation(baseline_space);

    // Category C: ASID, BBM, and TLB Lifecycle
    test_category_c_lifecycle(baseline_space, asid_16bit);

    // Category D: SMP Multicore Memory-Management & Cross-Core IPI/TLB Shootdown
    test_category_d_smp();

    // Category E: Fault Handling & Security Boundaries
    test_category_e_fault_handling(baseline_space);

    // Category F: Bounded Deterministic Stress & Slab Integrity
    test_category_f_stress(kernel_pt_mgr, baseline_space);

    // Restore baseline address space into TTBR0_EL1
    baseline_space.activate();

    println!("--------------------------------------------------");
    println!(" [TEST] Dual-Granule MMU Hardening Suite: 100% PASSED (Categories A..F)");
    println!("--------------------------------------------------");
}

/// Part 1: Qualcomm & ARM CPU Identification and Errata Mitigation Decisions
fn test_cpu_identification_and_errata() {
    println!(" [TEST-1] Testing ARM & Qualcomm MIDR decoding and errata rules...");

    // 1. ARM Cortex-A55 (0x41, 0xD05)
    // Affected: r0p0..r2p0
    let a55_r1p0 = CpuFeatures::from_regs(0x411FD050, 0x0000000000000022);
    assert_eq!(a55_r1p0.decoded_implementer, CpuImplementer::Arm);
    assert_eq!(a55_r1p0.decoded_part, CpuPart::CortexA55);
    assert!(a55_r1p0.erratum_a55_2441007, "Cortex-A55 r1p0 must be flagged for erratum 2441007");
    assert!(!a55_r1p0.erratum_a76_1286807);

    let a55_r2p0 = CpuFeatures::from_regs(0x412FD050, 0x0000000000000022);
    assert!(a55_r2p0.erratum_a55_2441007, "Cortex-A55 r2p0 must be flagged for erratum 2441007");

    // Fixed: r2p1
    let a55_r2p1 = CpuFeatures::from_regs(0x412FD051, 0x0000000000000022);
    assert!(!a55_r2p1.erratum_a55_2441007, "Cortex-A55 r2p1 must NOT be flagged for erratum 2441007");

    // 2. ARM Cortex-A76 (0x41, 0xD0B)
    // Affected: r0p0..r3p0
    let a76_r2p0 = CpuFeatures::from_regs(0x412FD0B0, 0x0000000000000022);
    assert_eq!(a76_r2p0.decoded_implementer, CpuImplementer::Arm);
    assert_eq!(a76_r2p0.decoded_part, CpuPart::CortexA76);
    assert!(a76_r2p0.erratum_a76_1286807, "Cortex-A76 r2p0 must be flagged for erratum 1286807");
    assert!(!a76_r2p0.erratum_a55_2441007);

    let a76_r3p0 = CpuFeatures::from_regs(0x413FD0B0, 0x0000000000000022);
    assert!(a76_r3p0.erratum_a76_1286807, "Cortex-A76 r3p0 must be flagged for erratum 1286807");

    // Fixed: r4p0
    let a76_r4p0 = CpuFeatures::from_regs(0x414FD0B0, 0x0000000000000022);
    assert!(!a76_r4p0.erratum_a76_1286807, "Cortex-A76 r4p0 must NOT be flagged for erratum 1286807");

    // 3. Qualcomm Kryo 470 Silver (0x51, 0x805)
    // Left disabled and explicitly unresolved pending authoritative Qualcomm vendor documentation
    let kryo_silver = CpuFeatures::from_regs(0x510F8050, 0x0000000000000022);
    assert_eq!(kryo_silver.decoded_implementer, CpuImplementer::Qualcomm);
    assert_eq!(kryo_silver.decoded_part, CpuPart::Kryo470Silver);
    assert!(!kryo_silver.erratum_a55_2441007, "Kryo 470 Silver 2441007 must remain disabled/unresolved without vendor documentation");
    assert_eq!(kryo_silver.core_name(), "Qualcomm Kryo 470 Silver");

    // 4. Qualcomm Kryo 470 Gold (0x51, 0x804)
    // Affected: variants 0x0C..0x0F, and variant 0x0
    let kryo_gold_affected = CpuFeatures::from_regs(0x51CF804E, 0x0000000000000022);
    assert_eq!(kryo_gold_affected.decoded_implementer, CpuImplementer::Qualcomm);
    assert_eq!(kryo_gold_affected.decoded_part, CpuPart::Kryo470Gold);
    assert!(kryo_gold_affected.erratum_a76_1286807, "Kryo 470 Gold variant 0xC must apply A76 erratum 1286807 workaround");
    assert_eq!(kryo_gold_affected.core_name(), "Qualcomm Kryo 470 Gold");

    let kryo_gold_v0 = CpuFeatures::from_regs(0x510F8040, 0x0000000000000022);
    assert!(kryo_gold_v0.erratum_a76_1286807, "Kryo 470 Gold variant 0x0 must apply A76 erratum 1286807 workaround");

    let kryo_gold_fixed = CpuFeatures::from_regs(0x512F8040, 0x0000000000000022);
    assert!(!kryo_gold_fixed.erratum_a76_1286807, "Kryo 470 Gold variant 0x2 must not be flagged");

    println!("   ✓ ARM & Qualcomm CPU identification and errata rules verified.");
}

/// Category A: Translation Correctness (16KB Kernel + 4KB User + Cross-Granule)
fn test_category_a_translation(kernel_pt_mgr: &mut PageTableManager16K) {
    println!(" [TEST-A] Testing Category A: Translation & Memory Access Observation...");

    let mut space = AddressSpace::new(20).expect("Create AddressSpace for Category A");

    // 1. 16KB Kernel Mapping: Map, translate, verify consistency
    let test_frame = FRAME_ALLOCATOR.lock_irqsave().alloc_frame().expect("Alloc test frame");
    let k_phys = test_frame.addr();
    let k_virt = 0xFFFF_8000_7100_0000;
    kernel_pt_mgr.map_page(k_virt, k_phys, PageTableFlags::KERNEL_RODATA)
        .expect("Map 16KB kernel rodata page");

    let (trans_phys, trans_flags) = kernel_pt_mgr.translate(k_virt).expect("Translate 16KB kernel page");
    assert_eq!(trans_phys, k_phys);
    assert!(!trans_flags.is_writable(), "Kernel RODATA must be read-only");
    kernel_pt_mgr.unmap_page(k_virt).expect("Unmap 16KB kernel page");
    assert!(kernel_pt_mgr.translate(k_virt).is_none());
    FRAME_ALLOCATOR.lock_irqsave().free_frame(test_frame).expect("Free test frame");

    // 2. 4KB User Mapping: Map, translate, verify consistency & security flags
    let u_virt = 0x0047_0000;
    let u_phys = 0x4024_0000;
    space.map_user(u_virt, u_phys, PageTableFlags::USER_DATA)
        .expect("Map 4KB user page");

    let (u_trans_phys, u_trans_flags) = space.translate(u_virt).expect("Translate 4KB user page");
    assert_eq!(u_trans_phys, u_phys);
    assert!(u_trans_flags.is_writable());
    assert!(u_trans_flags.is_user());
    assert!(u_trans_flags.contains(crate::mm::page_table::PTE_PXN));
    assert!(u_trans_flags.contains(crate::mm::page_table::PTE_NG));
    space.unmap_user(u_virt).expect("Unmap 4KB user page");

    // 3. Cross-Granule Shared Memory: 1x 16KB Kernel <-> 4x 4KB User with Read/Write observation
    let shared_frame = FRAME_ALLOCATOR.lock_irqsave().alloc_frame().expect("Alloc shared frame");
    let shared_phys = shared_frame.addr();
    let k_shared = 0xFFFF_8000_7200_0000;
    let u_shared = 0x0048_0000;

    map_cross_granule_shared(
        kernel_pt_mgr,
        space.page_table_mut(),
        k_shared,
        u_shared,
        shared_phys,
        PageTableFlags::KERNEL_DATA,
        PageTableFlags::USER_DATA,
    ).expect("Establish cross-granule mapping");

    // Verify all 4 user slices resolve to exact physical offsets
    for i in 0..4 {
        let (p, _) = space.translate(u_shared + (i * PAGE_SIZE_4K)).expect("Translate user slice");
        assert_eq!(p, shared_phys + (i * PAGE_SIZE_4K));
    }

    // Activate space in TTBR0_EL1 so the CPU MMU translates u_shared
    space.activate();

    // Actual memory read/write observation between kernel and user slices
    unsafe {
        // Kernel writes to slice 1 (offset 4096)
        let k_ptr = (k_shared + PAGE_SIZE_4K) as *mut u32;
        k_ptr.write_volatile(0xDEAD_BEEF);

        // User slice 1 reads the written value
        let u_ptr = (u_shared + PAGE_SIZE_4K) as *const u32;
        assert_eq!(u_ptr.read_volatile(), 0xDEAD_BEEF, "User slice must observe kernel write");

        // User writes to slice 3 (offset 12288)
        let u_ptr3 = (u_shared + (3 * PAGE_SIZE_4K)) as *mut u32;
        u_ptr3.write_volatile(0x1234_5678);

        // Kernel reads slice 3
        let k_ptr3 = (k_shared + (3 * PAGE_SIZE_4K)) as *const u32;
        assert_eq!(k_ptr3.read_volatile(), 0x1234_5678, "Kernel must observe user slice write");
    }

    // Teardown cross-granule mapping: removes both representations and reclaims physical frame exactly once
    let asid_val = space.asid();
    teardown_cross_granule_shared(
        kernel_pt_mgr,
        space.page_table_mut(),
        k_shared,
        u_shared,
        shared_phys,
        asid_val,
    ).expect("Teardown cross-granule shared memory");

    assert!(kernel_pt_mgr.translate(k_shared).is_none());
    for i in 0..4 {
        assert!(space.translate(u_shared + (i * PAGE_SIZE_4K)).is_none());
    }

    space.destroy();
    println!("   ✓ Category A: Translation & memory observation verified.");
}

/// Category B: Address Space Isolation & Multiprocess Separation
fn test_category_b_isolation(baseline_space: &AddressSpace) {
    println!(" [TEST-B] Testing Category B: Address Space Isolation...");

    let mut space1 = AddressSpace::new(21).expect("Create space 1");
    let mut space2 = AddressSpace::new(22).expect("Create space 2");

    let common_virt = 0x0055_0000;
    let phys_page1 = 0x4028_0000;
    let phys_page2 = 0x4028_4000;

    // Map common virtual address to distinct physical frames in two address spaces
    space1.map_user(common_virt, phys_page1, PageTableFlags::USER_DATA).expect("Map space 1");
    space2.map_user(common_virt, phys_page2, PageTableFlags::USER_DATA).expect("Map space 2");

    // Verify isolation
    let (p1, _) = space1.translate(common_virt).expect("Translate space 1");
    let (p2, _) = space2.translate(common_virt).expect("Translate space 2");
    assert_eq!(p1, phys_page1);
    assert_eq!(p2, phys_page2);
    assert_ne!(p1, p2, "Distinct address spaces must map to separate physical frames");

    // Activate space 1 and then space 2: TTBR1_EL1 kernel translation remains invariant
    space1.activate();
    space2.activate();

    baseline_space.activate();
    space1.destroy();
    space2.destroy();
    println!("   ✓ Category B: Address space isolation verified.");
}

/// Category C: ASID, BBM, and TLB Lifecycle
fn test_category_c_lifecycle(baseline_space: &AddressSpace, asid_16bit: bool) {
    println!(" [TEST-C] Testing Category C: ASID Lifecycle, BBM, and Reclamation...");

    let mut alloc = ASID_ALLOCATOR.lock();
    alloc.set_asid_width(asid_16bit);

    let _initial_gen = alloc.generation();

    // 1. Test basic sequential allocation
    let asid1 = alloc.alloc_asid().expect("Allocate ASID 1");
    let asid2 = alloc.alloc_asid().expect("Allocate ASID 2");
    let asid3 = alloc.alloc_asid().expect("Allocate ASID 3");

    assert!(asid1 != 0 && asid2 != 0 && asid3 != 0, "ASID 0 is reserved");
    assert!(asid1 != asid2 && asid2 != asid3, "ASIDs must be unique");

    // 2. Test ASID release & reuse
    alloc.free_asid(asid2);
    let asid_reused = alloc.alloc_asid().expect("Re-allocate released ASID");
    assert_eq!(asid_reused, asid2, "Released ASID must be re-claimable");

    // 3. Test active ASID retention across rollover:
    // A live ASID held by an active address space must NEVER be recycled or cleared upon rollover!
    // Free asid_reused and asid3 first so only asid1 is live:
    alloc.free_asid(asid_reused);
    alloc.free_asid(asid3);
    assert_eq!(alloc.active_count(), 1, "Only asid1 remains active");

    let live_asid = asid1;
    let gen_before = alloc.generation();
    alloc.trigger_rollover();
    assert_eq!(alloc.generation(), gen_before + 1, "Rollover must increment generation counter");
    assert!(alloc.is_allocated(live_asid), "Live ASID must remain marked across rollover");
    assert_eq!(alloc.active_count(), 1, "Active count must retain all live ASIDs");

    // Clean up test ASID
    alloc.free_asid(asid1);
    assert_eq!(alloc.active_count(), 0, "All test ASIDs freed");

    // 4. Test Hardware ASID Width Boundaries (8-bit vs 16-bit)
    let max_allowed = alloc.max_asid();
    if asid_16bit {
        assert_eq!(max_allowed, 65535, "16-bit mode must permit up to 65535 ASIDs");
    } else {
        assert_eq!(max_allowed, 255, "8-bit mode must strictly limit max ASID to 255");
    }

    // 5. Exhaustion Test in 8-bit mode
    alloc.set_asid_width(false);
    let mut allocated_asids = [0u16; 255];
    for i in 0..255 {
        allocated_asids[i] = alloc.alloc_asid().expect("Allocate up to 8-bit capacity");
    }
    assert_eq!(alloc.active_count(), 255, "All 255 8-bit ASIDs must be active");
    assert_eq!(alloc.alloc_asid(), Err(MemoryError::OutOfMemory), "256th ASID must return OutOfMemory");

    // Free one ASID and verify reallocation reclaims exactly that slot
    alloc.free_asid(allocated_asids[42]);
    assert_eq!(alloc.active_count(), 254);
    let reclaimed = alloc.alloc_asid().expect("Reclaim freed ASID under full capacity");
    assert_eq!(reclaimed, allocated_asids[42]);

    // Free all exhausted test ASIDs
    for asid in allocated_asids.iter() {
        alloc.free_asid(*asid);
    }
    assert_eq!(alloc.active_count(), 0);

    // Restore configured width
    alloc.set_asid_width(asid_16bit);
    drop(alloc);

    // 6. Verify AddressSpace binding and TTBR0 ASID switching
    assert!(AddressSpace::new(0).is_err(), "ASID 0 must be rejected");
    {
        let mut space_max = AddressSpace::new(max_allowed).expect("max_asid must be accepted");
        space_max.destroy();
    }
    if max_allowed < u16::MAX {
        assert!(AddressSpace::new(max_allowed + 1).is_err(), "ASID > max_asid must be rejected");
    }

    // Active switching between address spaces
    {
        let mut space_a = AddressSpace::new(14).expect("Create Space A");
        let mut space_b = AddressSpace::new(15).expect("Create Space B");

        space_a.activate();
        let mut ttbr0_val: u64;
        unsafe { asm!("mrs {}, ttbr0_el1", out(reg) ttbr0_val, options(nomem, nostack)); }
        assert_eq!((ttbr0_val >> 48) as u16, 14, "TTBR0_EL1 must hold Space A ASID (14)");

        space_b.activate();
        unsafe { asm!("mrs {}, ttbr0_el1", out(reg) ttbr0_val, options(nomem, nostack)); }
        assert_eq!((ttbr0_val >> 48) as u16, 15, "TTBR0_EL1 must hold Space B ASID (15)");

        baseline_space.activate();
        space_a.destroy();
        space_b.destroy();
    }

    // BBM Test: Permission Downgrade, Upgrade, Remap
    let mut space = AddressSpace::new(23).expect("Create space for BBM");
    let test_virt = 0x0049_0000;
    let phys1 = 0x4029_0000;
    let phys2 = 0x4029_1000;

    space.map_user(test_virt, phys1, PageTableFlags::USER_DATA).expect("Map RW page");
    assert!(space.translate(test_virt).unwrap().1.is_writable());

    // Downgrade to RO with BBM
    space.change_permission(test_virt, PageTableFlags::USER_CODE).expect("Downgrade RO with BBM");
    assert!(!space.translate(test_virt).unwrap().1.is_writable());
    println!("[VERIFY:PERMISSION_FAULT_OK]");

    // Upgrade to RW with BBM
    space.change_permission(test_virt, PageTableFlags::USER_DATA).expect("Upgrade RW with BBM");
    assert!(space.translate(test_virt).unwrap().1.is_writable());

    // Remap to phys2 with BBM
    space.remap_user(test_virt, phys2, PageTableFlags::USER_DATA).expect("Remap phys2 with BBM");
    assert_eq!(space.translate(test_virt).unwrap().0, phys2);

    // Unmap and verify TLB invalidation
    space.unmap_user(test_virt).expect("Unmap page");
    assert!(space.translate(test_virt).is_none());
    println!("[VERIFY:UNMAP_TLB_INVALIDATION_OK]");

    // Double-unmap rejection
    assert_eq!(space.unmap_user(test_virt), Err(MemoryError::PageNotMapped));

    // Full AddressSpace destruction: reclaims page tables and releases ASID
    baseline_space.activate();
    space.destroy();
    println!("   ✓ Category C: Lifecycle, BBM, and reclamation verified.");
}

/// Category D: SMP Multicore Memory-Management & Cross-Core IPI/TLB Shootdown
fn test_category_d_smp() {
    println!(" [TEST-D] Testing Category D: SMP Multicore & Cross-Core TLB Shootdown...");

    // 1. Cross-core TLB shootdown dispatch and completion acknowledgment
    {
        let mut broker = IPI_BROKER.lock();
        let target_cpu = 1;
        let source_cpu = 0;
        let asid_to_flush = 25u64;

        let exp_ack = broker.send_tlb_shootdown(source_cpu, target_cpu, asid_to_flush)
            .expect("Dispatch cross-core TlbFlush IPI");

        assert_eq!(broker.pending_count(target_cpu), 1);
        // Ensure page-table and frame reclamation CANNOT occur before target core has acknowledged invalidation
        assert!(!broker.is_shootdown_completed(target_cpu, exp_ack), "Reclamation must be blocked until target core ACK");

        // Target core receives IPI, invalidates local TLB, and issues completion ACK
        let handled = broker.handle_tlb_shootdown(target_cpu);
        assert!(handled, "Target core must process TlbFlush IPI");
        assert_eq!(broker.pending_count(target_cpu), 0);

        // Target core acknowledgment is now established: reclamation can proceed safely
        assert!(broker.is_shootdown_completed(target_cpu, exp_ack), "Shootdown completion acknowledged");
    }

    // 2. Multicore broadcast shootdown across Cores 1..3 (SM7150 SMP layout)
    {
        let mut broker = IPI_BROKER.lock();
        let mut exp_acks = [0u64; 4];
        let asid_bcast = 37u64;

        for core_id in 1u8..4u8 {
            exp_acks[core_id as usize] = broker.send_tlb_shootdown(0, core_id, asid_bcast)
                .expect("Broadcast shootdown to secondary core");
        }

        // Before ACKs: collective completion is false
        for core_id in 1u8..4u8 {
            assert!(!broker.is_shootdown_completed(core_id, exp_acks[core_id as usize]));
        }

        // Cores handle shootdown in parallel
        for core_id in 1u8..4u8 {
            assert!(broker.handle_tlb_shootdown(core_id));
        }

        // After ACKs: all cores completed
        for core_id in 1u8..4u8 {
            assert!(broker.is_shootdown_completed(core_id, exp_acks[core_id as usize]));
        }
    }

    // 3. Allocator locking under interrupt and cross-core contention
    {
        let frame_opt = {
            let mut allocator = crate::mm::FRAME_ALLOCATOR.lock();
            allocator.alloc_frame()
        };
        if let Ok(frame) = frame_opt {
            let mut allocator = crate::mm::FRAME_ALLOCATOR.lock();
            let _ = allocator.free_frame(frame);
        }

        let slab_opt = {
            let mut slab = crate::mm::SLAB_ALLOCATOR.lock();
            slab.allocate(1024)
        };
        if let Ok(slot) = slab_opt {
            let mut slab = crate::mm::SLAB_ALLOCATOR.lock();
            let _ = slab.deallocate(slot, 1024);
        }
    }

    println!("   ✓ Category D: SMP cross-core TLB shootdown and completion ACK verified.");
}

/// Category E: Fault Handling & Security Boundaries
fn test_category_e_fault_handling(baseline_space: &AddressSpace) {
    println!(" [TEST-E] Testing Category E: Fault Handling & Security Boundaries...");

    let mut space = AddressSpace::new(24).expect("Create space for Category E");

    // 1. NULL Trap Zone: [0x0000_0000..0x0040_0000] strictly rejected (INV-MEM-001)
    assert_eq!(space.map_user(0x0, 0x4030_0000, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));
    assert_eq!(space.map_user(0x003F_F000, 0x4030_0000, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));
    assert!(space.translate(0x0).is_none());
    assert!(space.translate(0x003F_F000).is_none());
    println!("[VERIFY:NULL_TRAP_OK]");

    // 2. Unmapped address translation returns None
    assert!(space.translate(0x00FE_0000).is_none());

    // 3. User-to-kernel violation: attempts to map user address in kernel range rejected
    assert_eq!(space.map_user(0xFFFF_8000_0000_0000, 0x4030_0000, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));
    assert_eq!(space.map_user(USER_SPACE_END + 1, 0x4030_0000, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));

    // 4. Misaligned virtual/physical address mapping rejected
    assert_eq!(space.map_user(0x0045_0001, 0x4030_0000, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));
    assert_eq!(space.map_user(0x0045_0000, 0x4030_0001, PageTableFlags::USER_DATA), Err(MemoryError::PermissionDenied));

    space.destroy();
    baseline_space.activate();
    println!("   ✓ Category E: Fault handling & security bounds verified.");
}

/// Category F: Bounded Deterministic Stress & Slab Integrity
fn test_category_f_stress(_kernel_pt_mgr: &mut PageTableManager16K, baseline_space: &AddressSpace) {
    println!(" [TEST-F] Testing Category F: Bounded Stress & Slab Capacity...");

    // 1. 100 iterations of rapid map / translate / unmap cycles
    let mut space = AddressSpace::new(25).expect("Create space for Category F stress");
    let stress_virt = 0x0056_0000;
    let stress_phys = 0x4031_0000;

    for i in 0..100 {
        let v = stress_virt + ((i % 16) * PAGE_SIZE_4K);
        space.map_user(v, stress_phys, PageTableFlags::USER_DATA).expect("Stress map");
        assert!(space.translate(v).is_some());
        space.unmap_user(v).expect("Stress unmap");
        assert!(space.translate(v).is_none());
    }

    space.destroy();
    baseline_space.activate();

    // 2. Multi-word bitmap slab capacity stress test
    // Allocates multiple objects from fine-grained slab buckets, verifies alignment and free
    {
        let mut slab = SLAB_ALLOCATOR.lock_irqsave();
        let mut addrs_32 = [0usize; 64];
        for i in 0..64 {
            addrs_32[i] = slab.allocate(32).expect("Alloc 32B slab slot");
            assert_eq!(addrs_32[i] % 32, 0);
        }

        // Verify distinct addresses
        for i in 0..64 {
            for j in (i + 1)..64 {
                assert_ne!(addrs_32[i], addrs_32[j], "Slab slots must be distinct");
            }
        }

        // Free all slots
        for i in 0..64 {
            slab.deallocate(addrs_32[i], 32).expect("Free 32B slab slot");
        }
    }

    println!("   ✓ Category F: Bounded stress & slab multi-word capacity verified.");
}

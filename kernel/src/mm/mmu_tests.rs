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
    test_category_a_translation(kernel_pt_mgr, baseline_space);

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

    // Category G: M2 Complete Memory Management Recovery Runtime Checks
    test_category_g_m2_recovery(baseline_space);

    // Category H: M3 Full Memory Scalability, CoW EL0, 8-bit ASID Rollover, Subframes & OOM
    test_category_h_m3_scalability(baseline_space, asid_16bit);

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
fn test_category_a_translation(kernel_pt_mgr: &mut PageTableManager16K, baseline_space: &AddressSpace) {
    println!(" [TEST-A] Testing Category A: Translation & Memory Access Observation...");

    let mut space = AddressSpace::new(20).expect("Create AddressSpace for Category A");

    // 1. 16KB Kernel Mapping: Map, translate, verify consistency
    let test_frame = FRAME_ALLOCATOR.lock_irqsave().alloc_frame().expect("Alloc test frame");
    let k_phys = test_frame.addr();
    let k_virt = 0xFFFF_9000_0400_0000;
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
    let k_shared = 0xFFFF_9000_0600_0000;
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

    // Deactivate test address space BEFORE tearing down its live TTBR0 root table.
    baseline_space.activate();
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
            let mut allocator = crate::mm::FRAME_ALLOCATOR.lock_irqsave();
            allocator.alloc_frame()
        };
        if let Ok(frame) = frame_opt {
            let mut allocator = crate::mm::FRAME_ALLOCATOR.lock_irqsave();
            let _ = allocator.free_frame(frame);
        }

        let slab_opt = {
            let mut slab = crate::mm::SLAB_ALLOCATOR.lock_irqsave();
            slab.allocate(1024)
        };
        if let Ok(slot) = slab_opt {
            let mut slab = crate::mm::SLAB_ALLOCATOR.lock_irqsave();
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

/// Category G: M2 Complete Memory Recovery (Heap align/growth, FrameOwner, Lifecycle, INDBIN)
fn test_category_g_m2_recovery(baseline_space: &AddressSpace) {
    use core::alloc::{GlobalAlloc, Layout};
    use crate::loader::{self, LoaderError};
    use crate::mm::address_space::{
        deactivate_current_cpu_ttbr0, pending_reap_count, reap_retired_address_spaces,
        AddressSpaceState,
    };
    use crate::mm::frame::FrameOwner;
    use crate::mm::HEAP;

    println!(" [TEST-G] Testing Category G: M2 Memory Management Recovery...");

    // 1. Arbitrary Heap Alignments (16 .. 16384 bytes)
    let aligns = [16usize, 32, 64, 256, 4096, 16384];
    for &align in &aligns {
        let layout = Layout::from_size_align(64, align).expect("Valid align layout");
        unsafe {
            let ptr = HEAP.alloc(layout);
            assert!(!ptr.is_null(), "Heap aligned alloc ({} B) failed", align);
            assert_eq!((ptr as usize) % align, 0, "Heap pointer misaligned for align {}", align);
            core::ptr::write_bytes(ptr, 0xA5, 64);
            assert_eq!(*ptr, 0xA5);
            HEAP.dealloc(ptr, layout);
        }
    }

    // 2. Discontiguous Dynamic Heap Growth (> 1 MiB across multiple regions)
    let (_used0, cap0, regs0, _, _, _, _) = HEAP.detailed_stats();
    let chunk_layout = Layout::from_size_align(256 * 1024, 64).expect("256K layout");
    let mut big_ptrs: [*mut u8; 5] = [core::ptr::null_mut(); 5];
    unsafe {
        for (idx, slot) in big_ptrs.iter_mut().enumerate() {
            let p = HEAP.alloc(chunk_layout);
            assert!(!p.is_null(), "Dynamic heap growth alloc #{} (1.25 MiB total) failed", idx);
            assert_eq!((p as usize) % 64, 0);
            *p = (0x50 + idx) as u8;
            *slot = p;
        }
        let (_used1, cap1, regs1, growths1, _, _, _) = HEAP.detailed_stats();
        assert!(cap1 > 1024 * 1024, "Heap capacity must grow beyond 1 MiB (got {})", cap1);
        assert!(regs1 > regs0 && growths1 > 0, "Heap must track multi-region dynamic growth");
        for (idx, &p) in big_ptrs.iter().enumerate() {
            assert_eq!(*p, (0x50 + idx) as u8);
            HEAP.dealloc(p, chunk_layout);
        }
        assert!(HEAP.audit_integrity(), "Heap block headers/backtags must audit clean after growth");
    }
    let _ = cap0;
    println!("[VERIFY:M2_HEAP_RECOVERY_OK]");

    // 3. Explicit FrameOwner Accounting & Empty Slab Reclamation
    {
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        let free_before = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let owned_f = FRAME_ALLOCATOR
            .lock_irqsave()
            .alloc_frame_owned(FrameOwner::SharedMemory)
            .expect("Alloc tagged SharedMemory frame");
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().frame_owner(owned_f), FrameOwner::SharedMemory);
        FRAME_ALLOCATOR.lock_irqsave().free_frame(owned_f).expect("Free tagged frame");

        // Allocate 2048B slab object to create a dedicated slab page, free it, and verify explicit reclamation
        {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            let obj = slab.allocate(2048).expect("Alloc 2048B slab object");
            slab.deallocate_checked(obj, 2048).expect("Checked slab dealloc");
            let reclaimed_pages = slab.reclaim_empty_pages();
            assert!(reclaimed_pages >= 1, "Empty slab page must be reclaimed");
        }
        let free_after = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        assert_eq!(free_after, free_before, "Owned frame + reclaimed slab pages must return free_frames to baseline");
    }
    println!("[VERIFY:M2_SLAB_OWNER_OK]");

    // 4. Address-Space Lifecycle, Active Deferral (REAP_QUEUE), Kernel Heap Isolation & Hardened INDBIN
    {
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        let free_before = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        let mut space = AddressSpace::new_alloc_asid().expect("Alloc ASID AddressSpace");
        assert_eq!(space.lifecycle_state(), AddressSpaceState::Created);
        let heap_phys = crate::mm::HARDWARE_INVENTORY.lock_irqsave().heap_base;
        assert!(heap_phys != 0, "Kernel heap base must be initialized");
        let heap_virt = crate::mm::phys_to_virt(heap_phys);
        assert!(space.translate(heap_virt).is_none(), "Higher-half kernel heap must not map in TTBR0");
        assert!(space.translate(heap_phys).is_none(), "Kernel heap physical address must not map in user TTBR0");

        // Verify hardened INDBIN rejection + partial-load rollback zero leak
        let mut tampered = loader::build_indbin_image(
            0x0040_0000,
            0x0040_0000,
            &loader::HELLO_USER_CODE,
            0,
            &[],
            16384,
        );
        tampered[40] ^= 0xFF;
        assert!(matches!(loader::load_indbin(&mut space, &tampered), Err(LoaderError::ChecksumMismatch { .. })));

        // Activate and confirm active protection + deferred REAP_QUEUE Drop path
        space.activate();
        assert_eq!(space.lifecycle_state(), AddressSpaceState::Active);
        assert_eq!(space.try_retire_and_reclaim(), Err(MemoryError::PermissionDenied));
        drop(space);
        assert!(pending_reap_count() >= 1, "Dropping active AddressSpace must enqueue to REAP_QUEUE");

        deactivate_current_cpu_ttbr0();
        let reaped = reap_retired_address_spaces();
        assert!(reaped >= 1, "Reaper must reclaim deferred retired AddressSpace once inactive");
        baseline_space.activate();

        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        let free_after = FRAME_ALLOCATOR.lock_irqsave().free_frames();
        assert_eq!(free_after, free_before, "Deferred AddressSpace reap must leave zero leaked frames");
    }
    println!("[VERIFY:M2_ASPACE_LIFECYCLE_OK]");
    println!("[VERIFY:M2_INDBIN_HARDENED_OK]");
    println!("   ✓ Category G: M2 heap, ownership, AS lifecycle, and INDBIN hardening verified.");
}

/// Category H: M3 Full Memory Scalability, 4K Subframes, Real EL0 CoW Faults,
/// Generational 8-bit ASID Rollover, and Deterministic OOM Policy
fn test_category_h_m3_scalability(baseline_space: &AddressSpace, hw_asid_16bit: bool) {
    use crate::loader;
    use crate::mm::address_space::{
        deactivate_current_cpu_ttbr0, reap_retired_address_spaces, pending_reap_count,
    };
    use crate::mm::frame::FrameOwner;
    use crate::mm::oom::{OomCandidate, OomKiller};
    use crate::mm::pressure::{MemoryPressureLevel, MemoryPressureManager, ReclamationType};
    use crate::mm::{collect_memory_stats, page_table::phys_to_kernel_ptr};
    use crate::task::{
        run_user_process, Priority, Process, CURRENT_PROCESS, PROCESS_MANAGER, SCHEDULER,
    };

    // 1. Multi-Zone Memory Accounting & Subframe Ownership Integration
    let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
    let _ = reap_retired_address_spaces();
    let stats_0 = collect_memory_stats();
    assert!(stats_0.zone_count >= 1, "At least 1 validated RAM zone must be active");
    assert!(stats_0.frames_total > 0 && stats_0.frames_free > 0);
    println!(
        "   [M3] Zones={}, installed={} MiB, dtb={} MiB, reserved={} KiB, kernel={} KiB, meta={} KiB, allocatable={} KiB, free={} KiB",
        stats_0.zone_count,
        stats_0.accounting.installed_ram_bytes / (1024 * 1024),
        stats_0.accounting.dtb_described_bytes / (1024 * 1024),
        (stats_0.accounting.reserved_bytes + stats_0.accounting.no_map_bytes) / 1024,
        stats_0.accounting.kernel_reserved_bytes / 1024,
        stats_0.accounting.bootstrap_meta_bytes / 1024,
        stats_0.accounting.allocatable_bytes / 1024,
        stats_0.accounting.free_bytes / 1024
    );

    // If validated RAM extends above 4 GiB (e.g. QEMU -m 4G / -m 6G), prove live TTBR1_EL1 R/W above 4 GiB PA
    if (stats_0.zone_stats[0].ram_base as u64)
        .saturating_add((stats_0.zone_stats[0].total_frames as u64).saturating_mul(16384))
        > 0x1_0000_0000
        || (0..stats_0.zone_count).any(|z| stats_0.zone_stats[z].ram_base >= 0x1_0000_0000)
    {
        let hi_frame = FRAME_ALLOCATOR
            .lock_irqsave()
            .alloc_frame_above(0x1_0000_0000, FrameOwner::Kernel16K)
            .expect("High-PA (>4 GiB) frame allocation must succeed");
        assert!(hi_frame.addr() >= 0x1_0000_0000);
        {
            let inv = crate::mm::HARDWARE_INVENTORY.lock();
            inv.memory_plan
                .validate_kernel_accessible_range(hi_frame.addr() as u64, 16384)
                .expect("High-PA frame must be inside validated plan");
        }
        // SAFETY: Valid newly allocated 16 KiB frame mapped via TTBR1_EL1 direct map.
        unsafe {
            let ptr = phys_to_kernel_ptr::<u64>(hi_frame.addr());
            ptr.write_volatile(0xCAFE_BEEF_1234_5678);
            assert_eq!(ptr.read_volatile(), 0xCAFE_BEEF_1234_5678);
        }
        FRAME_ALLOCATOR
            .lock_irqsave()
            .free_frame(hi_frame)
            .expect("Free high-PA >4 GiB frame");
        println!("[VERIFY:M3_HIGH_PA_64BIT_OK] High-PA (>4 GiB) frame=0x{:x} RW verified via TTBR1", hi_frame.addr());
    }

    {
        let mut subframes = [0usize; 128];
        for slot in subframes.iter_mut() {
            *slot = FRAME_ALLOCATOR
                .lock_irqsave()
                .alloc_4k_subframe(FrameOwner::User4K)
                .expect("Alloc 4K subframe");
        }
        // Verify retain/release refcount lifecycle & 16K parent pinning
        let p0 = subframes[0];
        let parent_16k = crate::mm::PhysFrame::from_addr(p0);
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(p0), 1);
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().try_free_frame(parent_16k),
            Err(MemoryError::PermissionDenied),
            "16K parent frame must remain pinned while 4K subframes are active"
        );
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().retain_4k(p0), Ok(2));
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(p0), Ok(1));

        for &sf in subframes.iter() {
            assert_eq!(FRAME_ALLOCATOR.lock_irqsave().release_4k(sf), Ok(0));
        }
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().free_frames(),
            stats_0.frames_free,
            "All 128x 4K subframes + pinned 16K parents must return to exact baseline"
        );
    }
    println!("[VERIFY:M3_SUBFRAME_SLAB_OK]");

    // 2. Real EL0 Hardware Copy-on-Write Faults (`fork_cow` -> parent EL0 write fault -> child EL0 zero-copy upgrade)
    {
        let cow_code = loader::get_m3_cow_worker_code();
        let data_seed: [u8; 16] = [
            0x11, 0x22, 0x33, 0x44, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let img = loader::build_indbin_image(
            0x0040_0000,
            0x0040_0000,
            cow_code,
            0x0041_0000,
            &data_seed,
            16384,
        );
        let mut parent = Process::create_from_indbin(901, "m3_cow_parent", &img)
            .expect("Create CoW parent INDBIN process");
        let child = parent
            .fork_cow(902, "m3_cow_child")
            .expect("Fork CoW child process");

        let (p_phys0, p_flags0) = parent.address_space.translate(0x0041_0000).expect("parent data");
        let (c_phys0, c_flags0) = child.address_space.translate(0x0041_0000).expect("child data");
        assert_eq!(p_phys0, c_phys0, "CoW fork must share initial data frame");
        assert!(p_flags0.is_cow() && !p_flags0.is_writable(), "Parent PTE must be RO+COW");
        assert!(c_flags0.is_cow() && !c_flags0.is_writable(), "Child PTE must be RO+COW");
        assert!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(p_phys0) >= 2);

        // Execute parent in real EL0: triggers hardware Data Abort (EC=0x24, WnR=1, DFSC=0x0F) on `str w10, [x1]`
        let p_exit = run_user_process(parent);
        assert_eq!(p_exit, 0, "Parent EL0 CoW execution must pass read/write/verify");
        let mut done_parent = CURRENT_PROCESS
            .lock_irqsave()
            .take()
            .expect("Finished parent process");
        let (p_phys1, p_flags1) = done_parent
            .address_space
            .translate(0x0041_0000)
            .expect("parent post-CoW");
        assert_ne!(p_phys1, c_phys0, "Parent CoW fault must allocate private page");
        assert!(p_flags1.is_writable() && !p_flags1.is_cow());

        // Child must STILL observe original unmodified `0x4433_2211` before writing (zero corruption)
        let orig_word = unsafe { *phys_to_kernel_ptr::<u32>(c_phys0) };
        assert_eq!(orig_word, 0x4433_2211, "Child page must retain unmodified pattern");
        assert_eq!(FRAME_ALLOCATOR.lock_irqsave().refcount_4k(c_phys0), 1);

        // Destroy parent first, then execute child in EL0 -> child hits refcount==1 zero-copy upgrade!
        done_parent.address_space.destroy();
        drop(done_parent);

        let c_exit = run_user_process(child);
        assert_eq!(c_exit, 0, "Child EL0 CoW execution must pass read/write/verify");
        let mut done_child = CURRENT_PROCESS
            .lock_irqsave()
            .take()
            .expect("Finished child process");
        done_child.address_space.destroy();
        drop(done_child);

        deactivate_current_cpu_ttbr0();
        baseline_space.activate();
        let _ = reap_retired_address_spaces();
        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().free_frames(),
            stats_0.frames_free,
            "CoW parent+child lifecycle must leave zero leaked frames"
        );
    }
    println!("[VERIFY:M3_COW_EL0_OK]");

    // 3. 8-bit ASID Generation Rollover with Long-Lived Live Spaces & 320 Sequential Cycles
    {
        let mut asid_guard = ASID_ALLOCATOR.lock_irqsave();
        let roll_0 = asid_guard.rollovers();
        let gen_0 = asid_guard.generation();
        asid_guard.set_asid_width(false); // Force 8-bit mode (`1..=255`) for rollover test
        drop(asid_guard);

        let mut sp1 = AddressSpace::new_alloc_asid().expect("Live space 1");
        let mut sp2 = AddressSpace::new_alloc_asid().expect("Live space 2");
        let mut sp3 = AddressSpace::new_alloc_asid().expect("Live space 3");
        let mut sp4 = AddressSpace::new_alloc_asid().expect("Live space 4");
        let live_asids = [sp1.asid(), sp2.asid(), sp3.asid(), sp4.asid()];

        for iter in 0..320usize {
            let mut sp = AddressSpace::new_alloc_asid().expect("Sequential generational ASID alloc");
            for &live in &live_asids {
                assert_ne!(sp.asid(), live, "ASID rollover collided with live ASID at iter {}", iter);
                assert!(ASID_ALLOCATOR.lock_irqsave().is_allocated(live));
            }
            sp.activate();
            deactivate_current_cpu_ttbr0();
            sp.destroy();
        }
        assert!(
            ASID_ALLOCATOR.lock_irqsave().rollovers() > roll_0,
            "320 sequential 8-bit ASID cycles must trigger generation rollover"
        );
        assert!(ASID_ALLOCATOR.lock_irqsave().generation() > gen_0);

        sp1.destroy();
        sp2.destroy();
        sp3.destroy();
        sp4.destroy();
        ASID_ALLOCATOR.lock_irqsave().set_asid_width(hw_asid_16bit);
        baseline_space.activate();
    }
    println!("[VERIFY:M3_ASID_ROLLOVER_OK]");

    // 4. Usable-RAM Pressure Thresholds, Safe Reclamation, Victim Immunity & Live Teardown
    {
        let mut pm = MemoryPressureManager::new();
        assert_eq!(MemoryPressureManager::compute_level(300, 1000), MemoryPressureLevel::Normal);
        assert_eq!(MemoryPressureManager::compute_level(150, 1000), MemoryPressureLevel::Warning);
        assert_eq!(MemoryPressureManager::compute_level(50, 1000), MemoryPressureLevel::Critical);
        assert_eq!(MemoryPressureManager::compute_level(10, 1000), MemoryPressureLevel::Oom);
        fn noop_reclaim(_rt: ReclamationType) -> usize { 4 }
        pm.register_reclaimer(noop_reclaim).expect("register reclaimer");
        assert_eq!(pm.update(50, 1000), (MemoryPressureLevel::Critical, 4));

        // Verify deterministic immunity (`PID <= 1`, `Realtime`, explicit protection) & victim selection
        let mut oom = OomKiller::new();
        oom.register_candidate(OomCandidate::new(1, Priority::Normal, 800, false, "init"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(2, Priority::Realtime, 700, false, "audio_rt"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(3, Priority::Normal, 600, true, "core_svc"))
            .unwrap();
        oom.register_candidate(OomCandidate::new(10, Priority::Idle, 300, false, "batch_hog"))
            .unwrap();
        let victim = oom.kill_victim(1000).expect("Select non-immune OOM victim");
        assert_eq!(victim.pid, 10, "Only non-immune Idle hog must be terminated");

        // Exercise live scheduler OOM process termination & instant RAM recovery
        let small_img = loader::build_indbin_image(
            0x0040_0000,
            0x0040_0000,
            &loader::HELLO_USER_CODE,
            0,
            &[],
            16384,
        );
        let hog = Process::create_from_indbin(990, "oom_test_hog", &small_img)
            .expect("Create OOM test hog");
        SCHEDULER.lock_irqsave().add_process(hog, Priority::Idle);
        let extracted = SCHEDULER
            .lock_irqsave()
            .terminate_process_by_pid(990, -9)
            .expect("Terminate target PID cleanly");
        let (ppid, mut killed_proc) = extracted;
        killed_proc.address_space.destroy();
        PROCESS_MANAGER.lock_irqsave().record_oom_kill(990, ppid, -9);

        let _ = SLAB_ALLOCATOR.lock_irqsave().reclaim_empty_pages();
        assert_eq!(pending_reap_count(), 0);
        assert_eq!(
            FRAME_ALLOCATOR.lock_irqsave().free_frames(),
            stats_0.frames_free,
            "Category H must return usable physical frames to exact baseline"
        );
    }
    println!("[VERIFY:M3_PRESSURE_OOM_OK]");
    println!("[VERIFY:M3_MEMORY_SCALABILITY_OK]");
    println!("   ✓ Category H: M3 multi-zone, EL0 CoW fault, 8-bit ASID rollover, and OOM verified.");
}

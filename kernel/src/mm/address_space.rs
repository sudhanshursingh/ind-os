//! Kernel & User Address-Space Layout and Per-Process AddressSpace Manager
//! Implements Native Dual-Granule Userspace Address Space (TTBR0_EL1, 4KB Granule).
//! Enforces invariants:
//! - INV-MEM-001: Strict NULL-trap zone [0x0000_0000..0x0040_0000]
//! - INV-MEM-002: PXN & UXN privilege separation, Non-Global (NG) mapping
//! - INV-MEM-004: Clean address-space separation (Kernel in TTBR1_EL1, User in TTBR0_EL1)

use core::arch::asm;
use alloc::vec::Vec;
use crate::mm::frame::MemoryError;
use crate::mm::page_table::{PageTableManager4K, PageTableFlags, PTE_PXN, PTE_NG, PAGE_SIZE_4K};

pub const USER_SPACE_START: usize    = 0x0000_0000_0040_0000; // Above 4MB NULL trap zone
pub const USER_SPACE_END: usize      = 0x0000_FFFF_FFFF_FFFF; // Full 48-bit TTBR0_EL1 regime (T0SZ=16, 256 TB)

pub const KERNEL_SPACE_START: usize  = 0xFFFF_0000_0000_0000; // Full 48-bit TTBR1_EL1 regime (T1SZ=16, 256 TB)
pub const KERNEL_SPACE_END: usize    = 0xFFFF_FFFF_FFFF_FFFF;
pub const PHYS_DIRECT_MAP: usize     = 0xFFFF_8000_0000_0000; // Direct linear map located inside the 48-bit TTBR1 regime
pub const KERNEL_IMAGE_BASE: usize   = 0xFFFF_8000_4000_0000;
pub const KERNEL_HEAP_BASE: usize    = 0xFFFF_FFFF_8000_0000;
pub const HIGH_FIXMAP_BASE: usize    = 0xFFFF_FFFF_FFFF_0000;

/// Enforce INV-MEM-001: Address 0x0..0x0040_0000 is strictly unmapped
#[inline(always)]
pub fn is_valid_user_address(addr: usize) -> bool {
    addr >= USER_SPACE_START && addr <= USER_SPACE_END
}

/// Check if an address falls within the higher-half kernel virtual address space
#[inline(always)]
pub fn is_kernel_address(addr: usize) -> bool {
    addr >= KERNEL_SPACE_START
}

/// Convert physical address to direct-mapped higher-half virtual address
#[inline(always)]
pub const fn phys_to_virt(phys: usize) -> usize {
    PHYS_DIRECT_MAP + phys
}

/// Convert direct-mapped higher-half virtual address to physical address
#[inline(always)]
pub const fn virt_to_phys(virt: usize) -> usize {
    virt - PHYS_DIRECT_MAP
}

extern "C" {
    static _start: u8;
    static __kernel_image_end: u8;
}

/// Per-Process Virtual Address Space (governed by TTBR0_EL1 with 4KB Granule)
pub struct AddressSpace {
    page_table: PageTableManager4K,
    asid: u16,
    is_bootstrap: bool,
    allocated_frames: Vec<usize>,
    page_table_overhead_frames: usize,
    quota_frames: Option<usize>,
}

impl AddressSpace {
    /// Creates a new per-process address space with dedicated 4KB root translation table.
    /// Dedicated hardware ASID is bound. Bootstrap identity aperture (0x4000_0000, 0x0900_0000, 0x8000_0000)
    /// is completely removed. Contains only user mappings and the minimum kernel-only trampoline (UXN, EL1-only).
    pub fn new(asid: u16) -> Result<Self, MemoryError> {
        let max_asid = crate::mm::asid::ASID_ALLOCATOR.lock().max_asid();
        if asid == 0 || asid > max_asid {
            return Err(MemoryError::PermissionDenied);
        }

        let mut page_table = PageTableManager4K::create_new()?;
        let mut k_start = core::ptr::addr_of!(_start) as usize;
        let mut k_end = core::ptr::addr_of!(__kernel_image_end) as usize;
        if k_start >= PHYS_DIRECT_MAP {
            k_start = virt_to_phys(k_start);
        }
        if k_end >= PHYS_DIRECT_MAP {
            k_end = virt_to_phys(k_end);
        }
        let k_start_aligned = k_start & !(PAGE_SIZE_4K - 1);
        let k_end_aligned = (k_end + crate::mm::DEFAULT_HEAP_SIZE + PAGE_SIZE_4K - 1) & !(PAGE_SIZE_4K - 1);

        let mut k_code = k_start_aligned;
        while k_code < k_end_aligned {
            page_table.map_page_4k(k_code, k_code, PageTableFlags::KERNEL_BOOT)?;
            k_code += PAGE_SIZE_4K;
        }
        Ok(Self {
            page_table,
            asid,
            is_bootstrap: false,
            allocated_frames: Vec::new(),
            page_table_overhead_frames: 4, // L0 + L1 + L2 + L3 translation table nodes charged to quota
            quota_frames: None,
        })
    }

    /// Creates a dedicated bootstrap AddressSpace containing the 4KB identity mapping
    /// used exclusively during early MMU bring-up before the higher-half trampoline.
    pub fn new_bootstrap() -> Result<Self, MemoryError> {
        let mut page_table = PageTableManager4K::create_new()?;
        page_table.map_bootstrap_identity()?;
        Ok(Self {
            page_table,
            asid: 0,
            is_bootstrap: true,
            allocated_frames: Vec::new(),
            page_table_overhead_frames: 1,
            quota_frames: None,
        })
    }

    /// Sets the maximum memory quota (in KB) enforced during user frame allocation.
    pub fn set_quota_kb(&mut self, quota_kb: usize) {
        self.quota_frames = Some(quota_kb / 4);
    }

    /// Returns the allocated user memory in KB including page-table structure overhead.
    pub fn allocated_kb(&self) -> usize {
        (self.allocated_frames.len() + self.page_table_overhead_frames) * 4
    }

    /// Returns the maximum allowed memory quota in KB, if set.
    pub fn quota_kb(&self) -> Option<usize> {
        self.quota_frames.map(|f| f * 4)
    }

    /// Whether this address space is the early boot identity trampoline
    pub fn is_bootstrap(&self) -> bool {
        self.is_bootstrap
    }

    /// Maps a 4KB user page enforcing INV-MEM-001 (NULL trap), INV-MEM-002 (PXN defense),
    /// and strict per-process memory quota accounting.
    pub fn map_user(&mut self, virt: usize, phys: usize, mut flags: PageTableFlags) -> Result<(), MemoryError> {
        // Enforce INV-MEM-001: Cannot map within 0x0..0x0040_0000 NULL trap zone or outside user space
        if !is_valid_user_address(virt) {
            return Err(MemoryError::PermissionDenied);
        }

        if virt % PAGE_SIZE_4K != 0 || phys % PAGE_SIZE_4K != 0 {
            return Err(MemoryError::PermissionDenied);
        }

        // Enforce memory quota accounting: fail closed before mapping if quota exceeded
        if let Some(max_frames) = self.quota_frames {
            if self.allocated_frames.len() + self.page_table_overhead_frames >= max_frames {
                return Err(MemoryError::OutOfMemory);
            }
        }

        // Enforce INV-MEM-002: Kernel cannot execute user-space code (PXN bit) & mark Non-Global (NG)
        flags.0 |= PTE_PXN | PTE_NG;

        self.page_table.map_page_4k(virt, phys, flags)?;
        self.allocated_frames.push(phys);
        Ok(())
    }

    /// Unmaps a 4KB user virtual page with ASID-tagged TLB invalidation, canonical barriers,
    /// deallocation of physical frame back to slab, and quota refund.
    pub fn unmap_user(&mut self, virt: usize) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        if let Some((phys, _)) = self.page_table.translate_4k(virt) {
            if let Some(pos) = self.allocated_frames.iter().position(|&p| p == phys) {
                self.allocated_frames.swap_remove(pos);
            }
            let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock();
            let _ = slab.deallocate(phys, PAGE_SIZE_4K);
        }
        self.page_table.unmap_page_4k_asid(virt, self.asid)?;
        Ok(())
    }

    /// Remaps a 4KB user virtual page with Break-Before-Make (BBM) discipline
    pub fn remap_user(&mut self, virt: usize, new_phys: usize, mut flags: PageTableFlags) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        flags.0 |= PTE_PXN | PTE_NG;
        self.page_table.remap_page_4k(virt, new_phys, flags, self.asid)
    }

    /// Modifies permissions of a 4KB user virtual page with Break-Before-Make (BBM)
    pub fn change_permission(&mut self, virt: usize, mut new_flags: PageTableFlags) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        new_flags.0 |= PTE_PXN | PTE_NG;
        self.page_table.change_permission_4k(virt, new_flags, self.asid)
    }

    /// Translates a virtual address in this address space
    pub fn translate(&self, virt: usize) -> Option<(usize, PageTableFlags)> {
        self.page_table.translate_4k(virt)
    }

    /// Resolves a Copy-on-Write page fault within this address space
    pub fn handle_cow_fault(&mut self, virt: usize) -> Result<(), MemoryError> {
        self.page_table.handle_cow_fault_4k(virt)
    }

    /// Returns the ASID of this address space
    pub fn asid(&self) -> u16 {
        self.asid
    }

    /// Destroys this address space, invalidates ASID TLB entries across the Inner Shareable domain,
    /// reclaims all mapped user physical frames, tears down all owned page-table nodes, and safely releases the hardware ASID.
    pub fn destroy(&mut self) {
        if self.asid != 0 {
            crate::mm::asid::AsidAllocator::invalidate_asid_tlb(self.asid);

            // Reclaim all user physical frames allocated for text, data, and stack
            for phys in self.allocated_frames.drain(..) {
                let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock();
                let _ = slab.deallocate(phys, PAGE_SIZE_4K);
            }

            let _ = self.page_table.teardown();
            crate::mm::asid::ASID_ALLOCATOR.lock().free_asid(self.asid);
            self.asid = 0;
        } else if self.is_bootstrap {
            let _ = self.page_table.teardown();
        }
    }

    /// Returns the physical address of the L0 root translation table
    pub fn root_table_address(&self) -> usize {
        self.page_table.root_address()
    }

    /// Returns a mutable reference to the underlying 4KB page table manager
    pub fn page_table_mut(&mut self) -> &mut PageTableManager4K {
        &mut self.page_table
    }

    /// Activates this address space into TTBR0_EL1 with hardware ASID binding.
    /// Invariant: TTBR1_EL1 is NOT modified; kernel translation regime remains active.
    pub fn activate(&self) {
        let asid_val = if crate::mm::asid::ASID_ALLOCATOR.lock().is_16bit() {
            self.asid & 0xFFFF
        } else {
            self.asid & 0x00FF
        };
        let ttbr0 = ((asid_val as u64) << 48) | (self.root_table_address() as u64);
        unsafe {
            asm!(
                "dsb ishst",
                "msr ttbr0_el1, {}",
                "isb",
                in(reg) ttbr0,
                options(nostack)
            );
        }
    }
}

//! AArch64 Dual-Granule Translation Subsystem for IndK
//! Implements:
//! - Kernel: 16KB Translation Granule via TTBR1_EL1 (48-bit upper VA space)
//!   L0 (1-bit), L1 (11-bit), L2 (11-bit, 32MB block descriptors), L3 (11-bit, 16KB page descriptors)
//! - Userspace: 4KB Translation Granule via TTBR0_EL1 (48-bit lower VA space)
//!   L0 (9-bit), L1 (9-bit), L2 (9-bit), L3 (9-bit, 4KB page descriptors)
//! - Cross-Granule Shared Memory: 1x 16KB Kernel buffer <-> 4x 4KB Userspace pages
//! - Invariants Enforced: INV-MEM-001 (NULL trap), INV-MEM-002 (PXN/UXN), INV-MEM-003, INV-MEM-004

#[cfg(not(test))]
use core::arch::asm;
#[cfg(not(test))]
use crate::arch::aarch64::cpu::CpuFeatures;
#[cfg(not(test))]
use crate::mm::address_space::PHYS_DIRECT_MAP;
#[cfg(not(test))]
use crate::mm::frame::MemoryError;
#[cfg(not(test))]
use crate::mm::layout::{
    align_down_16k, align_up_16k, BLOCK_SIZE_2M, KernelMemoryPlan,
};
#[cfg(not(test))]
use crate::mm::slab::SLAB_ALLOCATOR;
#[cfg(not(test))]
use crate::mm::{FRAME_ALLOCATOR, HARDWARE_INVENTORY};

#[cfg(test)]
#[path = "frame.rs"]
mod test_frame;
#[cfg(test)]
#[path = "layout.rs"]
mod test_layout;
#[cfg(test)]
use test_frame::{MemoryError, PageFrameAllocator};
#[cfg(test)]
use test_layout::{align_down_16k, align_up_16k, BLOCK_SIZE_2M, KernelMemoryPlan};
#[cfg(test)]
const PHYS_DIRECT_MAP: usize = 0xFFFF_8000_0000_0000;

#[cfg(test)]
mod host_test_alloc {
    use std::alloc::{alloc_zeroed, Layout};

    pub fn alloc_16k_frame() -> Result<usize, super::MemoryError> {
        let layout = Layout::from_size_align(16384, 16384).unwrap();
        let ptr = unsafe { alloc_zeroed(layout) };
        if ptr.is_null() {
            Err(super::MemoryError::OutOfMemory)
        } else {
            Ok(ptr as usize)
        }
    }

    pub fn alloc_4k_frame() -> Result<usize, super::MemoryError> {
        let layout = Layout::from_size_align(4096, 4096).unwrap();
        let ptr = unsafe { alloc_zeroed(layout) };
        if ptr.is_null() {
            Err(super::MemoryError::OutOfMemory)
        } else {
            Ok(ptr as usize)
        }
    }
}

/// Check if the AArch64 hardware MMU is enabled in SCTLR_EL1
#[cfg(not(test))]
#[inline(always)]
pub fn is_mmu_enabled() -> bool {
    let sctlr: u64;
    unsafe {
        asm!("mrs {}, sctlr_el1", out(reg) sctlr, options(nostack));
    }
    (sctlr & 1) != 0
}

#[cfg(test)]
#[inline(always)]
pub fn is_mmu_enabled() -> bool {
    false
}

/// Convert a physical address to a pointer safe for kernel access:
/// Direct-mapped via TTBR1_EL1 when MMU is online, or physical address when MMU is offline.
#[inline(always)]
pub fn phys_to_kernel_ptr<T>(phys: usize) -> *mut T {
    if phys >= PHYS_DIRECT_MAP {
        phys as *mut T
    } else if is_mmu_enabled() {
        (PHYS_DIRECT_MAP + phys) as *mut T
    } else {
        phys as *mut T
    }
}

pub const PAGE_SIZE_4K: usize = 4096;
pub const PAGE_SIZE_16K: usize = 16384;
pub const BLOCK_SIZE_32M: usize = 32 * 1024 * 1024; // 32MB L2 Block for 16KB Granule
pub const NOMAP_SHMEM_VA_BASE: usize = 0xFFFF_A000_0000_0000;

/// Page Table Entry Descriptor Masks and Flags
pub const PTE_VALID: u64        = 1 << 0;  // Entry is present and valid
pub const PTE_TABLE: u64        = 1 << 1;  // Table descriptor at L0..L2
pub const PTE_BLOCK: u64        = 0 << 1;  // Block descriptor at L1..L2 (bit 1 is 0)
pub const PTE_PAGE: u64         = 1 << 1;  // Page descriptor at L3

// Memory Attributes (MAIR_EL1 indices)
pub const PTE_ATTR_DEVICE: u64    = 0 << 2;  // Index 0: Device-nGnRnE MMIO (GIC, UART, Peripherals)
pub const PTE_ATTR_NORMAL: u64    = 1 << 2;  // Index 1: Normal Cacheable RAM (Code, Data, Heap, Stack)
pub const PTE_ATTR_NORMAL_NC: u64 = 2 << 2;  // Index 2: Normal Non-Cacheable (Framebuffer, DMA Scanout Carveout)

pub const PTE_NS: u64           = 1 << 5;  // Non-secure physical mapping
pub const PTE_AP_RW_KERNEL: u64 = 0b00 << 6; // Kernel Read/Write, User No Access
pub const PTE_AP_RW_USER: u64   = 0b01 << 6; // User Read/Write, Kernel Read/Write
pub const PTE_AP_RO_KERNEL: u64 = 0b10 << 6; // Kernel Read-Only, User No Access
pub const PTE_AP_RO_USER: u64   = 0b11 << 6; // User Read-Only, Kernel Read-Only

pub const PTE_SH_INNER: u64     = 0b11 << 8; // Inner Shareable
pub const PTE_AF: u64           = 1 << 10; // Access Flag (prevents MMU access fault)
pub const PTE_NG: u64           = 1 << 11; // Non-Global (bound to ASID in TTBR0_EL1)

pub const PTE_ADDR_MASK_16K: u64 = 0x0000_FFFF_FFFF_C000; // 16KB aligned
pub const PTE_ADDR_MASK_4K: u64  = 0x0000_FFFF_FFFF_F000; // 4KB aligned
pub const PTE_ADDR_MASK_32M: u64 = 0x0000_FFFF_FE00_0000; // 32MB aligned

// Architecture Security Flags (INV-MEM-002)
pub const PTE_PXN: u64          = 1 << 53; // Privileged Execute Never (Kernel cannot execute user)
pub const PTE_UXN: u64          = 1 << 54; // Unprivileged Execute Never (User cannot execute kernel)

// Software-Defined Flags (bits 55..58 ignored by ARM hardware)
pub const PTE_COW: u64          = 1 << 55; // Copy-on-Write tracking flag

/// Strongly typed page table permission and attribute flags
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageTableFlags(pub u64);

impl PageTableFlags {
    pub const KERNEL_CODE: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RO_KERNEL | PTE_SH_INNER | PTE_AF | PTE_UXN);
    pub const KERNEL_BOOT: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_UXN);
    pub const KERNEL_DATA: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const KERNEL_RODATA: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RO_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const KERNEL_BLOCK_32M: Self = Self(PTE_VALID | PTE_BLOCK | PTE_ATTR_NORMAL | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const KERNEL_EXEC_BLOCK_32M: Self = Self(PTE_VALID | PTE_BLOCK | PTE_ATTR_NORMAL | PTE_AP_RO_KERNEL | PTE_SH_INNER | PTE_AF | PTE_UXN);
    pub const DEVICE_MMIO: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_DEVICE | PTE_AP_RW_KERNEL | PTE_AF | PTE_PXN | PTE_UXN);
    pub const DEVICE_BLOCK_32M: Self = Self(PTE_VALID | PTE_BLOCK | PTE_ATTR_DEVICE | PTE_AP_RW_KERNEL | PTE_AF | PTE_PXN | PTE_UXN);
    pub const FRAMEBUFFER_BLOCK_32M: Self = Self(PTE_VALID | PTE_BLOCK | PTE_ATTR_NORMAL_NC | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const FRAMEBUFFER_BLOCK_2M: Self = Self(PTE_VALID | PTE_BLOCK | PTE_ATTR_NORMAL_NC | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const FRAMEBUFFER_PAGE_16K: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL_NC | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);
    pub const FRAMEBUFFER_PAGE_4K: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL_NC | PTE_AP_RW_KERNEL | PTE_SH_INNER | PTE_AF | PTE_PXN | PTE_UXN);

    pub const USER_CODE: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RO_USER | PTE_SH_INNER | PTE_AF | PTE_NG | PTE_PXN);
    pub const USER_DATA: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RW_USER | PTE_SH_INNER | PTE_AF | PTE_NG | PTE_PXN | PTE_UXN);
    pub const USER_COW: Self = Self(PTE_VALID | PTE_PAGE | PTE_ATTR_NORMAL | PTE_AP_RO_USER | PTE_SH_INNER | PTE_AF | PTE_NG | PTE_PXN | PTE_UXN | PTE_COW);

    #[inline(always)]
    pub fn contains(&self, bit: u64) -> bool {
        (self.0 & bit) == bit
    }

    #[inline(always)]
    pub fn is_cow(&self) -> bool {
        self.contains(PTE_COW)
    }

    #[inline(always)]
    pub fn is_writable(&self) -> bool {
        (self.0 & (0b10 << 6)) == 0
    }

    #[inline(always)]
    pub fn is_user(&self) -> bool {
        (self.0 & (0b01 << 6)) != 0
    }
}

/// AArch64 Page Table Entry
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct PageTableEntry(pub u64);

impl PageTableEntry {
    pub const fn empty() -> Self {
        Self(0)
    }

    #[inline(always)]
    pub fn is_valid(&self) -> bool {
        (self.0 & PTE_VALID) != 0
    }

    #[inline(always)]
    pub fn is_table(&self) -> bool {
        self.is_valid() && ((self.0 & PTE_TABLE) != 0)
    }

    #[inline(always)]
    pub fn is_block(&self) -> bool {
        self.is_valid() && ((self.0 & PTE_TABLE) == 0)
    }

    #[inline(always)]
    pub fn is_cow(&self) -> bool {
        (self.0 & PTE_COW) != 0
    }

    #[inline(always)]
    pub fn phys_addr_16k(&self) -> usize {
        (self.0 & PTE_ADDR_MASK_16K) as usize
    }

    #[inline(always)]
    pub fn phys_addr_4k(&self) -> usize {
        (self.0 & PTE_ADDR_MASK_4K) as usize
    }

    #[inline(always)]
    pub fn phys_addr_32m(&self) -> usize {
        (self.0 & PTE_ADDR_MASK_32M) as usize
    }

    #[inline(always)]
    pub fn flags(&self) -> PageTableFlags {
        PageTableFlags(self.0 & !PTE_ADDR_MASK_4K)
    }

    #[inline(always)]
    pub fn clear(&mut self) {
        self.0 = 0;
    }

    #[inline(always)]
    pub fn set_table_16k(&mut self, table_phys: usize) {
        self.0 = (table_phys as u64 & PTE_ADDR_MASK_16K) | PTE_VALID | PTE_TABLE;
    }

    #[inline(always)]
    pub fn set_page_16k(&mut self, page_phys: usize, flags: PageTableFlags) {
        self.0 = (page_phys as u64 & PTE_ADDR_MASK_16K) | flags.0 | PTE_VALID | PTE_PAGE | PTE_AF;
    }

    #[inline(always)]
    pub fn set_block_32m(&mut self, block_phys: usize, flags: PageTableFlags) {
        self.0 = (block_phys as u64 & PTE_ADDR_MASK_32M) | flags.0 | PTE_VALID | PTE_BLOCK | PTE_AF;
    }

    #[inline(always)]
    pub fn set_table_4k(&mut self, table_phys: usize) {
        self.0 = (table_phys as u64 & PTE_ADDR_MASK_4K) | PTE_VALID | PTE_TABLE;
    }

    #[inline(always)]
    pub fn set_page_4k(&mut self, page_phys: usize, flags: PageTableFlags) {
        self.0 = (page_phys as u64 & PTE_ADDR_MASK_4K) | flags.0 | PTE_VALID | PTE_PAGE | PTE_AF;
    }
}

// =============================================================================
// KERNEL 16KB TRANSLATION SYSTEM (TTBR1_EL1)
// =============================================================================

/// 16KB Page Table (2048 entries x 8 bytes = 16384 bytes)
#[repr(C, align(16384))]
pub struct PageTable16K {
    pub entries: [PageTableEntry; 2048],
}

impl PageTable16K {
    pub const fn new() -> Self {
        Self {
            entries: [PageTableEntry::empty(); 2048],
        }
    }

    pub fn clear(&mut self) {
        for entry in self.entries.iter_mut() {
            entry.clear();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmioMapError {
    EmptyOrZeroRange,
    Unaligned16K,
    AddressOverflow,
    DisallowedDramAlias,
    MappingConflict,
    TranslationVerificationFailed,
    AllocationError(MemoryError),
}

/// Kernel 16KB Page Table Manager (governing TTBR1_EL1)
pub struct PageTableManager16K {
    root_phys: usize,
}

impl PageTableManager16K {
    pub const fn from_root(root_phys: usize) -> Self {
        Self { root_phys }
    }

    /// Allocates a new 16KB L0 root page table
    pub fn create_new() -> Result<Self, MemoryError> {
        let phys = Self::alloc_16k_frame_phys()?;

        // SAFETY: The allocated frame is dedicated to the new page table and zeroed.
        unsafe {
            let ptr = phys_to_kernel_ptr::<PageTable16K>(phys);
            ptr.write(PageTable16K::new());
        }

        Ok(Self { root_phys: phys })
    }

    #[cfg(not(test))]
    fn alloc_16k_frame_phys() -> Result<usize, MemoryError> {
        let mut allocator = FRAME_ALLOCATOR.lock();
        Ok(allocator.alloc_frame()?.addr())
    }

    #[cfg(test)]
    fn alloc_16k_frame_phys() -> Result<usize, MemoryError> {
        host_test_alloc::alloc_16k_frame()
    }

    pub fn root_address(&self) -> usize {
        self.root_phys
    }

    /// Map a 16KB virtual page to physical frame in kernel translation regime
    pub fn map_page(&mut self, virt: usize, phys: usize, flags: PageTableFlags) -> Result<(), MemoryError> {
        assert!(virt % PAGE_SIZE_16K == 0, "Virtual address must be 16KB aligned");
        assert!(phys % PAGE_SIZE_16K == 0, "Physical address must be 16KB aligned");

        // 48-bit VA with 16KB granule:
        // L0: bit 47 (1 bit)
        // L1: bits 46:36 (11 bits)
        // L2: bits 35:25 (11 bits)
        // L3: bits 24:14 (11 bits)
        let l0_idx = (virt >> 47) & 0x1;
        let l1_idx = (virt >> 36) & 0x7FF;
        let l2_idx = (virt >> 25) & 0x7FF;
        let l3_idx = (virt >> 14) & 0x7FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        let l1_phys = Self::get_or_create_next_level_16k(&mut l0_table.entries[l0_idx])?;

        let l1_table = Self::get_table_mut(l1_phys);
        let l2_phys = Self::get_or_create_next_level_16k(&mut l1_table.entries[l1_idx])?;

        let l2_table = Self::get_table_mut(l2_phys);
        let l3_phys = Self::get_or_create_next_level_16k(&mut l2_table.entries[l2_idx])?;

        let l3_table = Self::get_table_mut(l3_phys);
        l3_table.entries[l3_idx].set_page_16k(phys, flags);

        self.invalidate_tlb_page(virt);
        Ok(())
    }

    /// Map a 32MB L2 Block directly (ideal for Moto G60 Snapdragon 732G DRAM and SimpleFB)
    pub fn map_block_32m(&mut self, virt: usize, phys: usize, flags: PageTableFlags) -> Result<(), MemoryError> {
        assert!(virt % BLOCK_SIZE_32M == 0, "Virtual address must be 32MB aligned");
        assert!(phys % BLOCK_SIZE_32M == 0, "Physical address must be 32MB aligned");

        let l0_idx = (virt >> 47) & 0x1;
        let l1_idx = (virt >> 36) & 0x7FF;
        let l2_idx = (virt >> 25) & 0x7FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        let l1_phys = Self::get_or_create_next_level_16k(&mut l0_table.entries[l0_idx])?;

        let l1_table = Self::get_table_mut(l1_phys);
        let l2_phys = Self::get_or_create_next_level_16k(&mut l1_table.entries[l1_idx])?;

        let l2_table = Self::get_table_mut(l2_phys);
        if l2_table.entries[l2_idx].is_valid() {
            return Err(MemoryError::PermissionDenied);
        }
        l2_table.entries[l2_idx].set_block_32m(phys, flags);

        self.invalidate_tlb_page(virt);
        Ok(())
    }

    /// Unmap a 16KB virtual page
    pub fn unmap_page(&mut self, virt: usize) -> Result<(), MemoryError> {
        assert!(virt % PAGE_SIZE_16K == 0, "Virtual address must be 16KB aligned");

        let l0_idx = (virt >> 47) & 0x1;
        let l1_idx = (virt >> 36) & 0x7FF;
        let l2_idx = (virt >> 25) & 0x7FF;
        let l3_idx = (virt >> 14) & 0x7FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        if !l0_table.entries[l0_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l1_phys = l0_table.entries[l0_idx].phys_addr_16k();

        let l1_table = Self::get_table_mut(l1_phys);
        if !l1_table.entries[l1_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l2_phys = l1_table.entries[l1_idx].phys_addr_16k();

        let l2_table = Self::get_table_mut(l2_phys);
        if !l2_table.entries[l2_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }

        if l2_table.entries[l2_idx].is_block() {
            l2_table.entries[l2_idx].clear();
            self.invalidate_tlb_page(virt);
            return Ok(());
        }

        let l3_phys = l2_table.entries[l2_idx].phys_addr_16k();
        let l3_table = Self::get_table_mut(l3_phys);
        if !l3_table.entries[l3_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }

        l3_table.entries[l3_idx].clear();
        self.invalidate_tlb_page(virt);
        Ok(())
    }

    /// Translate virtual address to physical address and flags
    pub fn translate(&self, virt: usize) -> Option<(usize, PageTableFlags)> {
        let l0_idx = (virt >> 47) & 0x1;
        let l1_idx = (virt >> 36) & 0x7FF;
        let l2_idx = (virt >> 25) & 0x7FF;
        let l3_idx = (virt >> 14) & 0x7FF;

        let l0_table = Self::get_table(self.root_phys);
        if !l0_table.entries[l0_idx].is_valid() {
            return None;
        }

        let l1_table = Self::get_table(l0_table.entries[l0_idx].phys_addr_16k());
        if !l1_table.entries[l1_idx].is_valid() {
            return None;
        }

        let l2_table = Self::get_table(l1_table.entries[l1_idx].phys_addr_16k());
        let l2_entry = l2_table.entries[l2_idx];
        if !l2_entry.is_valid() {
            return None;
        }

        if l2_entry.is_block() {
            let offset = virt & (BLOCK_SIZE_32M - 1);
            return Some((l2_entry.phys_addr_32m() + offset, l2_entry.flags()));
        }

        let l3_table = Self::get_table(l2_entry.phys_addr_16k());
        let entry = l3_table.entries[l3_idx];
        if !entry.is_valid() {
            return None;
        }

        let offset = virt & (PAGE_SIZE_16K - 1);
        Some((entry.phys_addr_16k() + offset, entry.flags()))
    }

    /// Map kernel higher-half direct map regions into TTBR1_EL1 using the validated `KernelMemoryPlan`.
    /// Strictly populates the canonical higher-half (`PHYS_DIRECT_MAP`) without mapping `no-map` or
    /// `/memreserve/` firmware regions, without crossing holes/W^X/NC boundaries with 32 MiB blocks,
    /// and without inserting lower-half identity aliases into TTBR1_EL1.
    #[cfg(not(test))]
    pub fn map_kernel_identity(&mut self) -> Result<(), MemoryError> {
        extern "C" {
            static __text_start: u8;
            static __text_end: u8;
            static __rodata_start: u8;
            static __rodata_end: u8;
        }

        let plan = HARDWARE_INVENTORY.lock().memory_plan;
        let text_start = core::ptr::addr_of!(__text_start) as usize;
        let text_end = core::ptr::addr_of!(__text_end) as usize;
        let rodata_start = core::ptr::addr_of!(__rodata_start) as usize;
        let rodata_end = core::ptr::addr_of!(__rodata_end) as usize;

        self.map_kernel_identity_with_plan(&plan, text_start, text_end, rodata_start, rodata_end)
    }

    /// Maps the validated `KernelMemoryPlan` into TTBR1_EL1 (shared by bare-metal boot and host tests).
    pub fn map_kernel_identity_with_plan(
        &mut self,
        plan: &KernelMemoryPlan,
        text_start: usize,
        text_end: usize,
        rodata_start: usize,
        rodata_end: usize,
    ) -> Result<(), MemoryError> {
        let get_flags = |addr: usize| -> PageTableFlags {
            if addr >= text_start && addr < text_end {
                PageTableFlags::KERNEL_CODE
            } else if addr >= rodata_start && addr < rodata_end {
                PageTableFlags::KERNEL_RODATA
            } else {
                PageTableFlags::KERNEL_DATA
            }
        };

        // 1. Validated Kernel / Allocator DRAM Window (unified with `FRAME_ALLOCATOR`):
        //    - Uses 32 MiB L2 blocks ONLY when aligned, fully inside DRAM bounds, free of
        //      `no-map` / `/memreserve/` holes, free of `Normal NC` FB aliases, and clear of W^X.
        //    - Otherwise splits cleanly to 16 KiB L3 pages and omits any `no-map` / FB pages.
        let wx_start = text_start;
        let wx_end = rodata_end;
        let mut cursor = plan.direct_map_dram_base;
        let dram_end = plan.direct_map_dram_end;
        while cursor < dram_end {
            if (cursor % BLOCK_SIZE_32M) == 0 && plan.can_use_block_32m(cursor, wx_start, wx_end) {
                self.map_block_32m(
                    PHYS_DIRECT_MAP + cursor,
                    cursor,
                    PageTableFlags::KERNEL_BLOCK_32M,
                )?;
                cursor += BLOCK_SIZE_32M;
                continue;
            }
            let blk_base = cursor & !(BLOCK_SIZE_32M - 1);
            let next_blk = blk_base.checked_add(BLOCK_SIZE_32M).unwrap_or(dram_end);
            let chunk_end = core::cmp::min(dram_end, next_blk);
            while cursor < chunk_end {
                if plan.should_direct_map_dram_page_16k(cursor) {
                    self.map_page(PHYS_DIRECT_MAP + cursor, cursor, get_flags(cursor))?;
                }
                cursor += PAGE_SIZE_16K;
            }
        }

        // 2. If the active DTB resides outside `direct_map_dram` and is safe from `no-map` / FB, map it RO/RW data.
        if plan.dtb_end > plan.dtb_start {
            let dtb_a_start = align_down_16k(plan.dtb_start);
            let dtb_a_end = align_up_16k(plan.dtb_end).unwrap_or(plan.dtb_end);
            let mut p = dtb_a_start;
            while p < dtb_a_end {
                if !plan.should_direct_map_dram_page_16k(p) && plan.is_safe_external_dtb_page_16k(p) {
                    self.map_page(PHYS_DIRECT_MAP + p, p, PageTableFlags::KERNEL_DATA)?;
                }
                p += PAGE_SIZE_16K;
            }
        }

        // 3. Static SoC / QEMU MMIO apertures (guarded against DRAM / no-map / FB aliasing)
        self.map_safe_mmio_span_16k(plan, 0x0900_0000, 0x0900_4000)?; // QEMU PL011 UART
        self.map_safe_mmio_span_16k(plan, 0x0800_0000, 0x0800_4000)?; // QEMU GICD
        self.map_safe_mmio_span_16k(plan, 0x0801_0000, 0x0801_4000)?; // QEMU GICC
        self.map_safe_mmio_span_16k(plan, 0x0A00_0000, 0x0A00_4000)?; // QEMU VirtIO-MMIO
        self.map_safe_mmio_span_16k(plan, 0x0010_0000, 0x0016_0000)?; // SM7150 GCC
        self.map_safe_mmio_span_16k(plan, 0x00A8_0000, 0x00B0_0000)?; // SM7150 QUPv3 SE6
        self.map_safe_mmio_span_16k(plan, 0x0340_0000, 0x03A0_0000)?; // SM7150 TLMM
        self.map_safe_mmio_span_16k(plan, 0x17C1_0000, 0x17C1_4000)?; // SM7150 APCS WDT

        // 4. Framebuffer scanout aperture (Normal Non-Cacheable, attr index 2).
        // Never collides with Normal WB DRAM or `no-map` holes.
        if plan.fb_end > plan.fb_start {
            let mut fb_cur = align_down_16k(plan.fb_start);
            let fb_end = align_up_16k(plan.fb_end).unwrap_or(plan.fb_end);
            while fb_cur < fb_end {
                if (fb_cur % BLOCK_SIZE_32M) == 0 && plan.can_use_fb_block_32m(fb_cur) {
                    self.map_block_32m(
                        PHYS_DIRECT_MAP + fb_cur,
                        fb_cur,
                        PageTableFlags::FRAMEBUFFER_BLOCK_32M,
                    )?;
                    fb_cur += BLOCK_SIZE_32M;
                    continue;
                }
                let blk_base = fb_cur & !(BLOCK_SIZE_32M - 1);
                let next_blk = blk_base.checked_add(BLOCK_SIZE_32M).unwrap_or(fb_end);
                let chunk_end = core::cmp::min(fb_end, next_blk);
                while fb_cur < chunk_end {
                    let s64 = fb_cur as u64;
                    let e64 = (fb_cur + PAGE_SIZE_16K) as u64;
                    if !plan.overlaps_no_map(s64, e64) && !plan.overlaps_dram_window(s64, e64) {
                        self.map_page(
                            PHYS_DIRECT_MAP + fb_cur,
                            fb_cur,
                            PageTableFlags::FRAMEBUFFER_PAGE_16K,
                        )?;
                    }
                    fb_cur += PAGE_SIZE_16K;
                }
            }
        }

        Ok(())
    }

    fn map_safe_mmio_span_16k(
        &mut self,
        plan: &KernelMemoryPlan,
        phys_start: usize,
        phys_end: usize,
    ) -> Result<(), MemoryError> {
        let mut addr = phys_start;
        while addr < phys_end {
            let s64 = addr as u64;
            let e64 = (addr + PAGE_SIZE_16K) as u64;
            if !plan.overlaps_dram_window(s64, e64)
                && !plan.overlaps_no_map(s64, e64)
                && !plan.overlaps_framebuffer(s64, e64)
            {
                self.map_page(PHYS_DIRECT_MAP + addr, addr, PageTableFlags::DEVICE_MMIO)?;
            }
            addr += PAGE_SIZE_16K;
        }
        Ok(())
    }

    /// Map a runtime-validated physical MMIO range into TTBR1_EL1 using 16 KB DEVICE_MMIO pages.
    /// Enforces 16 KB alignment, checked arithmetic, non-DRAM/non-reserved aliasing, and conflict checks.
    pub fn map_device_mmio_region(&mut self, phys_base: usize, size: usize) -> Result<usize, MmioMapError> {
        self.map_device_mmio_region_checked(phys_base, size, Self::current_plan_opt().as_ref())
    }

    #[cfg(not(test))]
    fn current_plan_opt() -> Option<KernelMemoryPlan> {
        Some(HARDWARE_INVENTORY.lock().memory_plan)
    }

    #[cfg(test)]
    fn current_plan_opt() -> Option<KernelMemoryPlan> {
        None
    }

    pub fn map_device_mmio_region_checked(
        &mut self,
        phys_base: usize,
        size: usize,
        plan_opt: Option<&KernelMemoryPlan>,
    ) -> Result<usize, MmioMapError> {
        if phys_base == 0 || size == 0 {
            return Err(MmioMapError::EmptyOrZeroRange);
        }
        if phys_base % PAGE_SIZE_16K != 0 || size % PAGE_SIZE_16K != 0 {
            return Err(MmioMapError::Unaligned16K);
        }
        let phys_end = phys_base.checked_add(size).ok_or(MmioMapError::AddressOverflow)?;
        if phys_end > PHYS_DIRECT_MAP {
            return Err(MmioMapError::AddressOverflow);
        }
        // Reject aliasing static platform DRAM/FB windows or runtime-discovered RAM / `no-map` holes.
        if phys_base < 0xA000_0000 && phys_end > 0x8000_0000 {
            return Err(MmioMapError::DisallowedDramAlias);
        }
        if phys_base < 0x4820_0000 && phys_end > 0x4000_0000 {
            return Err(MmioMapError::DisallowedDramAlias);
        }
        if let Some(plan) = plan_opt {
            let s64 = phys_base as u64;
            let e64 = phys_end as u64;
            if plan.overlaps_dram_window(s64, e64)
                || plan.overlaps_no_map(s64, e64)
                || plan.overlaps_framebuffer(s64, e64)
            {
                return Err(MmioMapError::DisallowedDramAlias);
            }
        }

        let virt_base = PHYS_DIRECT_MAP
            .checked_add(phys_base)
            .ok_or(MmioMapError::AddressOverflow)?;
        let _virt_end = PHYS_DIRECT_MAP
            .checked_add(phys_end)
            .ok_or(MmioMapError::AddressOverflow)?;

        // Conflict & alias check across all pages before mutating any PTE.
        let mut off = 0usize;
        while off < size {
            if self.translate(virt_base + off).is_some() {
                return Err(MmioMapError::MappingConflict);
            }
            off += PAGE_SIZE_16K;
        }

        // Map every 16 KB page strictly with DEVICE_MMIO (Device-nGnRnE, PXN=1, UXN=1, Kernel RW).
        off = 0;
        let mut mapped_pages = 0usize;
        while off < size {
            self.map_page(virt_base + off, phys_base + off, PageTableFlags::DEVICE_MMIO)
                .map_err(MmioMapError::AllocationError)?;
            mapped_pages += 1;
            off += PAGE_SIZE_16K;
        }

        // Post-map verification on first and last page.
        for &check_off in &[0usize, size - PAGE_SIZE_16K] {
            match self.translate(virt_base + check_off) {
                Some((t_phys, t_flags)) => {
                    if t_phys != phys_base + check_off
                        || !t_flags.contains(PTE_PXN)
                        || !t_flags.contains(PTE_UXN)
                        || (t_flags.0 & (0b111 << 2)) != PTE_ATTR_DEVICE
                        || !t_flags.is_writable()
                    {
                        return Err(MmioMapError::TranslationVerificationFailed);
                    }
                }
                None => return Err(MmioMapError::TranslationVerificationFailed),
            }
        }

        Ok(mapped_pages)
    }

    /// Map a DTB-declared `no-map` shared carveout (e.g., SMEM `@0x8600_0000` or CMD-DB/AOP shared memory)
    /// into TTBR1_EL1 under dedicated `NOMAP_SHMEM_VA_BASE` (`0xFFFF_A000_...`) as Normal Non-Cacheable,
    /// PXN=1, UXN=1, Kernel RW without aliasing active kernel DRAM or colliding with `PHYS_DIRECT_MAP`.
    pub fn map_nomap_shared_region(&mut self, phys_base: usize, size: usize) -> Result<usize, MmioMapError> {
        self.map_nomap_shared_region_checked(phys_base, size, Self::current_plan_opt().as_ref())
    }

    pub fn map_nomap_shared_region_checked(
        &mut self,
        phys_base: usize,
        size: usize,
        plan_opt: Option<&KernelMemoryPlan>,
    ) -> Result<usize, MmioMapError> {
        if phys_base == 0 || size == 0 {
            return Err(MmioMapError::EmptyOrZeroRange);
        }
        if phys_base % PAGE_SIZE_16K != 0 || size % PAGE_SIZE_16K != 0 {
            return Err(MmioMapError::Unaligned16K);
        }
        let phys_end = phys_base.checked_add(size).ok_or(MmioMapError::AddressOverflow)?;
        if phys_end > 0x0001_0000_0000_0000 {
            return Err(MmioMapError::AddressOverflow);
        }
        let Some(plan) = plan_opt else {
            return Err(MmioMapError::DisallowedDramAlias);
        };
        let s64 = phys_base as u64;
        let e64 = phys_end as u64;
        let mut covered_by_nomap = true;
        let mut check_pa = s64;
        while check_pa < e64 {
            let page_end = check_pa + (PAGE_SIZE_16K as u64);
            let mut page_ok = false;
            let mut idx = 0usize;
            while idx < plan.no_map_count {
                let r = plan.no_map_ranges[idx];
                if r.no_map {
                    if let Some(r_end) = r.end() {
                        if check_pa >= r.base && page_end <= r_end {
                            page_ok = true;
                            break;
                        }
                    }
                }
                idx += 1;
            }
            if !page_ok {
                covered_by_nomap = false;
                break;
            }
            check_pa = page_end;
        }
        let overlaps_kernel = plan.kernel_end > plan.kernel_start
            && s64 < plan.kernel_end as u64
            && e64 > plan.kernel_start as u64;
        let overlaps_dtb = plan.dtb_end > plan.dtb_start
            && s64 < plan.dtb_end as u64
            && e64 > plan.dtb_start as u64;
        if !covered_by_nomap || overlaps_kernel || overlaps_dtb || plan.overlaps_framebuffer(s64, e64) {
            return Err(MmioMapError::DisallowedDramAlias);
        }

        let virt_base = NOMAP_SHMEM_VA_BASE
            .checked_add(phys_base)
            .ok_or(MmioMapError::AddressOverflow)?;

        let mut off = 0usize;
        while off < size {
            if self.translate(virt_base + off).is_some() {
                return Err(MmioMapError::MappingConflict);
            }
            off += PAGE_SIZE_16K;
        }

        off = 0;
        let mut mapped_pages = 0usize;
        while off < size {
            self.map_page(virt_base + off, phys_base + off, PageTableFlags::FRAMEBUFFER_PAGE_16K)
                .map_err(MmioMapError::AllocationError)?;
            mapped_pages += 1;
            off += PAGE_SIZE_16K;
        }
        Ok(mapped_pages)
    }

    /// Handles Copy-on-Write for a 16KB kernel page
    pub fn handle_cow_fault(&mut self, virt: usize) -> Result<(), MemoryError> {
        let page_virt = virt & !(PAGE_SIZE_16K - 1);
        let (old_phys, flags) = self.translate(page_virt).ok_or(MemoryError::PageNotMapped)?;
        if !flags.is_cow() {
            return Err(MemoryError::PermissionDenied);
        }
        let new_phys = Self::alloc_16k_frame_phys()?;

        unsafe {
            let src = phys_to_kernel_ptr::<u8>(old_phys & !(PAGE_SIZE_16K - 1));
            let dst = phys_to_kernel_ptr::<u8>(new_phys);
            core::ptr::copy_nonoverlapping(src, dst, PAGE_SIZE_16K);
        }

        let new_flags = PageTableFlags((flags.0 & !PTE_COW & !(0b10 << 6)) | PTE_AP_RW_KERNEL);
        self.map_page(page_virt, new_phys, new_flags)?;
        Ok(())
    }

    fn get_or_create_next_level_16k(entry: &mut PageTableEntry) -> Result<usize, MemoryError> {
        if entry.is_block() {
            return Err(MemoryError::PermissionDenied);
        }
        if entry.is_valid() {
            Ok(entry.phys_addr_16k())
        } else {
            let phys = Self::alloc_16k_frame_phys()?;

            unsafe {
                let ptr = phys_to_kernel_ptr::<PageTable16K>(phys);
                ptr.write(PageTable16K::new());
            }

            entry.set_table_16k(phys);
            Ok(phys)
        }
    }

    #[inline(always)]
    fn get_table(phys: usize) -> &'static PageTable16K {
        unsafe { &*(phys_to_kernel_ptr::<PageTable16K>(phys) as *const PageTable16K) }
    }

    #[inline(always)]
    fn get_table_mut(phys: usize) -> &'static mut PageTable16K {
        unsafe { &mut *(phys_to_kernel_ptr::<PageTable16K>(phys)) }
    }

    #[cfg(not(test))]
    #[inline(always)]
    fn invalidate_tlb_page(&self, virt: usize) {
        let va = virt >> 12;
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vaae1is, {}",
                "dsb ish",
                "isb",
                in(reg) va,
                options(nostack)
            );
        }
    }

    #[cfg(test)]
    #[inline(always)]
    fn invalidate_tlb_page(&self, _virt: usize) {}
}

// =============================================================================
// USERSPACE 4KB TRANSLATION SYSTEM (TTBR0_EL1)
// =============================================================================

/// 4KB Page Table (512 entries x 8 bytes = 4096 bytes)
#[repr(C, align(4096))]
pub struct PageTable4K {
    pub entries: [PageTableEntry; 512],
}

impl PageTable4K {
    pub const fn new() -> Self {
        Self {
            entries: [PageTableEntry::empty(); 512],
        }
    }

    pub fn clear(&mut self) {
        for entry in self.entries.iter_mut() {
            entry.clear();
        }
    }
}

/// Userspace 4KB Page Table Manager (governing TTBR0_EL1)
pub struct PageTableManager4K {
    root_phys: usize,
}

impl PageTableManager4K {
    pub const fn from_root(root_phys: usize) -> Self {
        Self { root_phys }
    }

    /// Allocates a new 4KB L0 root page table from the sub-page slab allocator
    pub fn create_new() -> Result<Self, MemoryError> {
        let phys = Self::alloc_4k_table_phys()?;

        unsafe {
            let ptr = phys_to_kernel_ptr::<PageTable4K>(phys);
            ptr.write(PageTable4K::new());
        }

        Ok(Self { root_phys: phys })
    }

    #[cfg(not(test))]
    fn alloc_4k_table_phys() -> Result<usize, MemoryError> {
        let mut slab = SLAB_ALLOCATOR.lock();
        slab.alloc_4k_table()
    }

    #[cfg(test)]
    fn alloc_4k_table_phys() -> Result<usize, MemoryError> {
        host_test_alloc::alloc_4k_frame()
    }

    #[cfg(not(test))]
    fn free_4k_table_phys(phys: usize) {
        let mut slab = SLAB_ALLOCATOR.lock();
        let _ = slab.free_4k_table(phys);
    }

    #[cfg(test)]
    fn free_4k_table_phys(_phys: usize) {}

    pub fn root_address(&self) -> usize {
        self.root_phys
    }

    /// Recursively tears down all allocated page table nodes (L0 root, L1, L2, L3)
    /// and reclaims their 4KB frames back to the sub-page slab allocator exactly once.
    pub fn teardown(&mut self) -> Result<(), MemoryError> {
        if self.root_phys == 0 {
            return Ok(());
        }

        let l0 = Self::get_table_mut(self.root_phys);
        for l0_entry in l0.entries.iter_mut() {
            if l0_entry.is_valid() && l0_entry.is_table() {
                let l1_phys = l0_entry.phys_addr_4k();
                let l1 = Self::get_table_mut(l1_phys);
                for l1_entry in l1.entries.iter_mut() {
                    if l1_entry.is_valid() && l1_entry.is_table() {
                        let l2_phys = l1_entry.phys_addr_4k();
                        let l2 = Self::get_table_mut(l2_phys);
                        for l2_entry in l2.entries.iter_mut() {
                            if l2_entry.is_valid() && l2_entry.is_table() {
                                let l3_phys = l2_entry.phys_addr_4k();
                                l2_entry.clear();
                                Self::free_4k_table_phys(l3_phys);
                            }
                        }
                        l1_entry.clear();
                        Self::free_4k_table_phys(l2_phys);
                    }
                }
                l0_entry.clear();
                Self::free_4k_table_phys(l1_phys);
            }
        }

        let root_to_free = self.root_phys;
        self.root_phys = 0;
        Self::free_4k_table_phys(root_to_free);
        Ok(())
    }

    /// Map a 2MB L2 Block directly in userspace/bootstrap translation regime
    pub fn map_block_2m(&mut self, virt: usize, phys: usize, flags: PageTableFlags) -> Result<(), MemoryError> {
        assert!(virt % (2 * 1024 * 1024) == 0, "Virtual address must be 2MB aligned");
        assert!(phys % (2 * 1024 * 1024) == 0, "Physical address must be 2MB aligned");

        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        let l1_phys = Self::get_or_create_next_level_4k(&mut l0_table.entries[l0_idx])?;

        let l1_table = Self::get_table_mut(l1_phys);
        let l2_phys = Self::get_or_create_next_level_4k(&mut l1_table.entries[l1_idx])?;

        let l2_table = Self::get_table_mut(l2_phys);
        if l2_table.entries[l2_idx].is_valid() {
            return Err(MemoryError::PermissionDenied);
        }
        l2_table.entries[l2_idx].0 = (phys as u64 & 0x0000_FFFF_FFE0_0000)
            | (flags.0 & !PTE_PAGE)
            | PTE_VALID
            | PTE_AF;

        self.invalidate_tlb_page(virt);
        Ok(())
    }

    /// Map bootstrap identity regions into TTBR0_EL1 (4KB granule) using the validated `KernelMemoryPlan`.
    /// Splits any 2 MiB block intersecting `no-map`, `/memreserve/`, or `Normal NC` framebuffer
    /// into 4 KiB pages and skips `no-map` holes cleanly.
    #[cfg(not(test))]
    pub fn map_bootstrap_identity(&mut self) -> Result<(), MemoryError> {
        let plan = HARDWARE_INVENTORY.lock().memory_plan;
        self.map_bootstrap_identity_with_plan(&plan)
    }

    pub fn map_bootstrap_identity_with_plan(&mut self, plan: &KernelMemoryPlan) -> Result<(), MemoryError> {
        // 1. Managed DRAM identity map (`TTBR0_EL1` early transition window)
        let mut cursor = plan.direct_map_dram_base;
        let dram_end = plan.direct_map_dram_end;
        while cursor < dram_end {
            if (cursor % BLOCK_SIZE_2M) == 0 && plan.can_use_bootstrap_block_2m(cursor) {
                self.map_block_2m(cursor, cursor, PageTableFlags::KERNEL_BOOT)?;
                cursor += BLOCK_SIZE_2M;
                continue;
            }
            let blk_base = cursor & !(BLOCK_SIZE_2M - 1);
            let next_blk = blk_base.checked_add(BLOCK_SIZE_2M).unwrap_or(dram_end);
            let chunk_end = core::cmp::min(dram_end, next_blk);
            while cursor < chunk_end {
                if plan.should_bootstrap_map_dram_page_4k(cursor) {
                    self.map_page_4k(cursor, cursor, PageTableFlags::KERNEL_BOOT)?;
                }
                cursor += PAGE_SIZE_4K;
            }
        }

        // 2. External DTB aperture if outside `direct_map_dram` and clear of `no-map` / FB
        if plan.dtb_end > plan.dtb_start {
            let dtb_a_start = plan.dtb_start & !(PAGE_SIZE_4K - 1);
            let dtb_a_end = (plan.dtb_end.saturating_add(PAGE_SIZE_4K - 1)) & !(PAGE_SIZE_4K - 1);
            let mut p = dtb_a_start;
            while p < dtb_a_end {
                let s64 = p as u64;
                let e64 = (p + PAGE_SIZE_4K) as u64;
                if !plan.should_bootstrap_map_dram_page_4k(p)
                    && !plan.overlaps_no_map(s64, e64)
                    && !plan.overlaps_framebuffer(s64, e64)
                {
                    self.map_page_4k(p, p, PageTableFlags::KERNEL_BOOT)?;
                }
                p += PAGE_SIZE_4K;
            }
        }

        // 3. Minimal SoC / QEMU MMIO apertures needed before higher-half jump
        self.map_safe_mmio_span_4k(plan, 0x0900_0000, 0x0900_1000)?; // UART
        self.map_safe_mmio_span_4k(plan, 0x0800_0000, 0x0800_1000)?; // GICD
        self.map_safe_mmio_span_4k(plan, 0x0801_0000, 0x0801_1000)?; // GICC
        self.map_safe_mmio_span_4k(plan, 0x17C1_0000, 0x17C1_1000)?; // Qualcomm APCS Watchdog

        // 4. Framebuffer scanout aperture (Normal Non-Cacheable, skipping any `no-map` holes)
        if plan.fb_end > plan.fb_start {
            let mut fb_cur = plan.fb_start & !(PAGE_SIZE_4K - 1);
            let fb_end = (plan.fb_end.saturating_add(PAGE_SIZE_4K - 1)) & !(PAGE_SIZE_4K - 1);
            while fb_cur < fb_end {
                if (fb_cur % BLOCK_SIZE_2M) == 0 && plan.can_use_fb_block_2m(fb_cur) {
                    self.map_block_2m(fb_cur, fb_cur, PageTableFlags::FRAMEBUFFER_BLOCK_2M)?;
                    fb_cur += BLOCK_SIZE_2M;
                    continue;
                }
                let blk_base = fb_cur & !(BLOCK_SIZE_2M - 1);
                let next_blk = blk_base.checked_add(BLOCK_SIZE_2M).unwrap_or(fb_end);
                let chunk_end = core::cmp::min(fb_end, next_blk);
                while fb_cur < chunk_end {
                    let s64 = fb_cur as u64;
                    let e64 = (fb_cur + PAGE_SIZE_4K) as u64;
                    if !plan.overlaps_no_map(s64, e64) && !plan.overlaps_dram_window(s64, e64) {
                        self.map_page_4k(fb_cur, fb_cur, PageTableFlags::FRAMEBUFFER_PAGE_4K)?;
                    }
                    fb_cur += PAGE_SIZE_4K;
                }
            }
        }

        Ok(())
    }

    fn map_safe_mmio_span_4k(
        &mut self,
        plan: &KernelMemoryPlan,
        phys_start: usize,
        phys_end: usize,
    ) -> Result<(), MemoryError> {
        let mut addr = phys_start;
        while addr < phys_end {
            let s64 = addr as u64;
            let e64 = (addr + PAGE_SIZE_4K) as u64;
            if !plan.overlaps_dram_window(s64, e64)
                && !plan.overlaps_no_map(s64, e64)
                && !plan.overlaps_framebuffer(s64, e64)
            {
                self.map_page_4k(addr, addr, PageTableFlags::DEVICE_MMIO)?;
            }
            addr += PAGE_SIZE_4K;
        }
        Ok(())
    }

    /// Maps a 4KB virtual page in the user translation regime
    pub fn map_page_4k(&mut self, virt: usize, phys: usize, flags: PageTableFlags) -> Result<(), MemoryError> {
        assert!(virt % PAGE_SIZE_4K == 0, "Virtual address must be 4KB aligned");
        assert!(phys % PAGE_SIZE_4K == 0, "Physical address must be 4KB aligned");

        // 48-bit VA with 4KB granule:
        // L0: bits 47:39 (9 bits)
        // L1: bits 38:30 (9 bits)
        // L2: bits 29:21 (9 bits)
        // L3: bits 20:12 (9 bits)
        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;
        let l3_idx = (virt >> 12) & 0x1FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        let l1_phys = Self::get_or_create_next_level_4k(&mut l0_table.entries[l0_idx])?;

        let l1_table = Self::get_table_mut(l1_phys);
        let l2_phys = Self::get_or_create_next_level_4k(&mut l1_table.entries[l1_idx])?;

        let l2_table = Self::get_table_mut(l2_phys);
        let l3_phys = Self::get_or_create_next_level_4k(&mut l2_table.entries[l2_idx])?;

        let l3_table = Self::get_table_mut(l3_phys);
        l3_table.entries[l3_idx].set_page_4k(phys, flags);

        self.invalidate_tlb_page(virt);
        Ok(())
    }

    /// Unmaps a 4KB virtual page
    pub fn unmap_page_4k(&mut self, virt: usize) -> Result<usize, MemoryError> {
        self.unmap_page_4k_asid(virt, 0)
    }

    /// Unmaps a 4KB virtual page with ASID-tagged TLBI and canonical barrier ordering
    pub fn unmap_page_4k_asid(&mut self, virt: usize, asid: u16) -> Result<usize, MemoryError> {
        assert!(virt % PAGE_SIZE_4K == 0, "Virtual address must be 4KB aligned");

        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;
        let l3_idx = (virt >> 12) & 0x1FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        if !l0_table.entries[l0_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l1_phys = l0_table.entries[l0_idx].phys_addr_4k();

        let l1_table = Self::get_table_mut(l1_phys);
        if !l1_table.entries[l1_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l2_phys = l1_table.entries[l1_idx].phys_addr_4k();

        let l2_table = Self::get_table_mut(l2_phys);
        if !l2_table.entries[l2_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l3_phys = l2_table.entries[l2_idx].phys_addr_4k();

        let l3_table = Self::get_table_mut(l3_phys);
        if !l3_table.entries[l3_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }

        let phys = l3_table.entries[l3_idx].phys_addr_4k();

        // Canonical Break-Before-Make: write invalid descriptor
        l3_table.entries[l3_idx].clear();

        // Architectural barrier and TLB invalidation
        #[cfg(not(test))]
        {
            if asid != 0 {
                let asid_va = ((asid as u64) << 48) | ((virt as u64 >> 12) & 0x0000_0FFF_FFFF_FFFF);
                unsafe {
                    asm!(
                        "dsb ishst",
                        "tlbi vae1is, {}",
                        "dsb ish",
                        "isb",
                        in(reg) asid_va,
                        options(nostack)
                    );
                }
            } else {
                self.invalidate_tlb_page(virt);
            }
        }
        #[cfg(test)]
        let _ = asid;

        Ok(phys)
    }

    /// Remaps a 4KB virtual page to a new physical frame using Break-Before-Make (BBM)
    #[cfg(not(test))]
    pub fn remap_page_4k(&mut self, virt: usize, new_phys: usize, new_flags: PageTableFlags, asid: u16) -> Result<(), MemoryError> {
        assert!(virt % PAGE_SIZE_4K == 0, "Virtual address must be 4KB aligned");
        assert!(new_phys % PAGE_SIZE_4K == 0, "Physical address must be 4KB aligned");

        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;
        let l3_idx = (virt >> 12) & 0x1FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        let l1_phys = Self::get_or_create_next_level_4k(&mut l0_table.entries[l0_idx])?;
        let l1_table = Self::get_table_mut(l1_phys);
        let l2_phys = Self::get_or_create_next_level_4k(&mut l1_table.entries[l1_idx])?;
        let l2_table = Self::get_table_mut(l2_phys);
        let l3_phys = Self::get_or_create_next_level_4k(&mut l2_table.entries[l2_idx])?;
        let l3_table = Self::get_table_mut(l3_phys);

        // Break-Before-Make Sequence:
        // 1. Write invalid descriptor
        l3_table.entries[l3_idx].clear();
        // 2. Barrier
        unsafe { asm!("dsb ish", options(nostack)); }
        // 3. TLBI
        if asid != 0 {
            let asid_va = ((asid as u64) << 48) | ((virt as u64 >> 12) & 0x0000_0FFF_FFFF_FFFF);
            unsafe { asm!("tlbi vae1is, {}", in(reg) asid_va, options(nostack)); }
        } else {
            let va = (virt as u64) >> 12;
            unsafe { asm!("tlbi vaae1is, {}", in(reg) va, options(nostack)); }
        }

        // Erratum 2441007 (A55/Kryo Silver) and 1286807 (A76/Kryo Gold) workaround: repeat TLBI during BBM break step on affected cores
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                if asid != 0 {
                    let asid_va = ((asid as u64) << 48) | ((virt as u64 >> 12) & 0x0000_0FFF_FFFF_FFFF);
                    asm!("tlbi vae1is, {}", in(reg) asid_va, options(nostack));
                } else {
                    let va = (virt as u64) >> 12;
                    asm!("tlbi vaae1is, {}", in(reg) va, options(nostack));
                }
            }
        );

        // 4. Barrier
        unsafe { asm!("dsb ish", options(nostack)); }
        // 5. Write new valid descriptor
        l3_table.entries[l3_idx].set_page_4k(new_phys, new_flags);
        // 6. Final Barrier
        unsafe { asm!("dsb ish", "isb", options(nostack)); }

        Ok(())
    }

    /// Changes permissions of an existing 4KB page using Break-Before-Make (BBM)
    #[cfg(not(test))]
    pub fn change_permission_4k(&mut self, virt: usize, new_flags: PageTableFlags, asid: u16) -> Result<(), MemoryError> {
        assert!(virt % PAGE_SIZE_4K == 0, "Virtual address must be 4KB aligned");

        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;
        let l3_idx = (virt >> 12) & 0x1FF;

        let l0_table = Self::get_table_mut(self.root_phys);
        if !l0_table.entries[l0_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l1_phys = l0_table.entries[l0_idx].phys_addr_4k();
        let l1_table = Self::get_table_mut(l1_phys);
        if !l1_table.entries[l1_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l2_phys = l1_table.entries[l1_idx].phys_addr_4k();
        let l2_table = Self::get_table_mut(l2_phys);
        if !l2_table.entries[l2_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }
        let l3_phys = l2_table.entries[l2_idx].phys_addr_4k();
        let l3_table = Self::get_table_mut(l3_phys);
        if !l3_table.entries[l3_idx].is_valid() {
            return Err(MemoryError::PageNotMapped);
        }

        let phys = l3_table.entries[l3_idx].phys_addr_4k();

        // Break-Before-Make Sequence:
        // 1. Write invalid descriptor
        l3_table.entries[l3_idx].clear();
        // 2. Barrier
        unsafe { asm!("dsb ish", options(nostack)); }
        // 3. TLBI
        if asid != 0 {
            let asid_va = ((asid as u64) << 48) | ((virt as u64 >> 12) & 0x0000_0FFF_FFFF_FFFF);
            unsafe { asm!("tlbi vae1is, {}", in(reg) asid_va, options(nostack)); }
        } else {
            let va = (virt as u64) >> 12;
            unsafe { asm!("tlbi vaae1is, {}", in(reg) va, options(nostack)); }
        }

        // Erratum 2441007 (A55/Kryo Silver) and 1286807 (A76/Kryo Gold) workaround: repeat TLBI during BBM break step on affected cores
        let features = crate::arch::aarch64::CpuFeatures::probe();
        crate::arch::aarch64::errata::apply_bbm_tlbi_workaround_if_needed(
            features.erratum_a55_2441007,
            features.erratum_a76_1286807,
            || unsafe {
                if asid != 0 {
                    let asid_va = ((asid as u64) << 48) | ((virt as u64 >> 12) & 0x0000_0FFF_FFFF_FFFF);
                    asm!("tlbi vae1is, {}", in(reg) asid_va, options(nostack));
                } else {
                    let va = (virt as u64) >> 12;
                    asm!("tlbi vaae1is, {}", in(reg) va, options(nostack));
                }
            }
        );

        // 4. Barrier
        unsafe { asm!("dsb ish", options(nostack)); }
        // 5. Write new valid descriptor
        l3_table.entries[l3_idx].set_page_4k(phys, new_flags);
        // 6. Final Barrier
        unsafe { asm!("dsb ish", "isb", options(nostack)); }

        Ok(())
    }

    /// Translates a 4KB virtual address to physical address and flags
    pub fn translate_4k(&self, virt: usize) -> Option<(usize, PageTableFlags)> {
        let l0_idx = (virt >> 39) & 0x1FF;
        let l1_idx = (virt >> 30) & 0x1FF;
        let l2_idx = (virt >> 21) & 0x1FF;
        let l3_idx = (virt >> 12) & 0x1FF;

        let l0_table = Self::get_table(self.root_phys);
        if !l0_table.entries[l0_idx].is_valid() {
            return None;
        }

        let l1_table = Self::get_table(l0_table.entries[l0_idx].phys_addr_4k());
        if !l1_table.entries[l1_idx].is_valid() {
            return None;
        }

        let l2_table = Self::get_table(l1_table.entries[l1_idx].phys_addr_4k());
        let l2_entry = l2_table.entries[l2_idx];
        if !l2_entry.is_valid() {
            return None;
        }

        if l2_entry.is_block() {
            let offset = virt & (2 * 1024 * 1024 - 1);
            let phys_base = (l2_entry.0 & 0x0000_FFFF_FFE0_0000) as usize;
            return Some((phys_base + offset, l2_entry.flags()));
        }

        let l3_table = Self::get_table(l2_entry.phys_addr_4k());
        let entry = l3_table.entries[l3_idx];
        if !entry.is_valid() {
            return None;
        }

        let offset = virt & (PAGE_SIZE_4K - 1);
        Some((entry.phys_addr_4k() + offset, entry.flags()))
    }

    /// Handles Copy-on-Write for a 4KB user page
    #[cfg(not(test))]
    pub fn handle_cow_fault_4k(&mut self, virt: usize) -> Result<(), MemoryError> {
        let page_virt = virt & !(PAGE_SIZE_4K - 1);
        let (old_phys, flags) = self.translate_4k(page_virt).ok_or(MemoryError::PageNotMapped)?;

        if !flags.is_cow() {
            return Err(MemoryError::PermissionDenied);
        }

        // Allocate a new 4KB physical slot via slab allocator
        let mut slab = SLAB_ALLOCATOR.lock();
        let new_phys = slab.allocate(PAGE_SIZE_4K)?;
        drop(slab);

        // Copy 4KB page content
        unsafe {
            let src = phys_to_kernel_ptr::<u8>(old_phys & !(PAGE_SIZE_4K - 1));
            let dst = phys_to_kernel_ptr::<u8>(new_phys);
            core::ptr::copy_nonoverlapping(src, dst, PAGE_SIZE_4K);
        }

        // Remap virtual page with Read/Write permissions and clear COW bit
        let new_flags = PageTableFlags(
            (flags.0 & !PTE_COW & !(0b10 << 6)) | PTE_AP_RW_USER
        );
        self.map_page_4k(page_virt, new_phys, new_flags)?;

        Ok(())
    }

    #[cfg(not(test))]
    #[inline(always)]
    pub fn handle_cow_fault(&mut self, virt: usize) -> Result<(), MemoryError> {
        self.handle_cow_fault_4k(virt)
    }

    fn get_or_create_next_level_4k(entry: &mut PageTableEntry) -> Result<usize, MemoryError> {
        if entry.is_block() {
            return Err(MemoryError::PermissionDenied);
        }
        if entry.is_valid() {
            Ok(entry.phys_addr_4k())
        } else {
            let phys = Self::alloc_4k_table_phys()?;

            unsafe {
                let ptr = phys_to_kernel_ptr::<PageTable4K>(phys);
                ptr.write(PageTable4K::new());
            }

            entry.set_table_4k(phys);
            Ok(phys)
        }
    }

    #[inline(always)]
    fn get_table(phys: usize) -> &'static PageTable4K {
        unsafe { &*(phys_to_kernel_ptr::<PageTable4K>(phys) as *const PageTable4K) }
    }

    #[inline(always)]
    fn get_table_mut(phys: usize) -> &'static mut PageTable4K {
        unsafe { &mut *(phys_to_kernel_ptr::<PageTable4K>(phys)) }
    }

    #[cfg(not(test))]
    #[inline(always)]
    fn invalidate_tlb_page(&self, virt: usize) {
        let va = virt >> 12;
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vaae1is, {}",
                "dsb ish",
                "isb",
                in(reg) va,
                options(nostack)
            );
        }
    }

    #[cfg(test)]
    #[inline(always)]
    fn invalidate_tlb_page(&self, _virt: usize) {}
}

// Backward compatibility alias for existing code
pub type PageTable = PageTable16K;
pub type PageTableManager = PageTableManager16K;

// =============================================================================
// CROSS-GRANULE SHARED MEMORY (1x 16KB Kernel <-> 4x 4KB Userspace)
// =============================================================================

/// Maps a physically contiguous 16KB buffer across both regimes:
/// - 1x 16KB page in Kernel translation regime (TTBR1_EL1)
/// - 4x 4KB pages in Userspace translation regime (TTBR0_EL1)
pub fn map_cross_granule_shared(
    kernel_mgr: &mut PageTableManager16K,
    user_mgr: &mut PageTableManager4K,
    kernel_virt: usize,
    user_virt: usize,
    phys_frame: usize,
    kernel_flags: PageTableFlags,
    user_flags: PageTableFlags,
) -> Result<(), MemoryError> {
    assert!(phys_frame % PAGE_SIZE_16K == 0, "Shared physical buffer must be 16KB aligned");
    assert!(kernel_virt % PAGE_SIZE_16K == 0, "Kernel virtual address must be 16KB aligned");
    assert!(user_virt % PAGE_SIZE_4K == 0, "User virtual address must be 4KB aligned");

    // 1. Map single 16KB page in kernel regime
    kernel_mgr.map_page(kernel_virt, phys_frame, kernel_flags)?;

    // 2. Map 4 consecutive 4KB pages in user regime with atomic rollback on failure
    for i in 0..4 {
        let u_virt = user_virt + (i * PAGE_SIZE_4K);
        let u_phys = phys_frame + (i * PAGE_SIZE_4K);
        if let Err(e) = user_mgr.map_page_4k(u_virt, u_phys, user_flags) {
            // Roll back user pages mapped so far
            for rollback_idx in 0..i {
                let r_virt = user_virt + (rollback_idx * PAGE_SIZE_4K);
                let _ = user_mgr.unmap_page_4k(r_virt);
            }
            // Roll back kernel mapping
            let _ = kernel_mgr.unmap_page(kernel_virt);
            return Err(e);
        }
    }

    // Memory barriers to ensure ordering and visibility
    #[cfg(not(test))]
    unsafe {
        asm!("dsb ish", "isb", options(nostack));
    }

    Ok(())
}

/// Tears down a 16KB cross-granule shared memory buffer:
/// - Unmaps the 1x 16KB page from Kernel regime (TTBR1_EL1)
/// - Unmaps all 4x 4KB pages from Userspace regime (TTBR0_EL1)
/// - Performs canonical TLB invalidation in both regimes
/// - Reclaims the physical 16KB buffer frame back to the allocator exactly once
#[cfg(not(test))]
pub fn teardown_cross_granule_shared(
    kernel_mgr: &mut PageTableManager16K,
    user_mgr: &mut PageTableManager4K,
    kernel_virt: usize,
    user_virt: usize,
    phys_frame: usize,
    user_asid: u16,
) -> Result<(), MemoryError> {
    assert!(phys_frame % PAGE_SIZE_16K == 0, "Shared physical buffer must be 16KB aligned");
    assert!(kernel_virt % PAGE_SIZE_16K == 0, "Kernel virtual address must be 16KB aligned");
    assert!(user_virt % PAGE_SIZE_4K == 0, "User virtual address must be 4KB aligned");

    // 1. Unmap 16KB page from kernel regime
    kernel_mgr.unmap_page(kernel_virt)?;

    // 2. Unmap 4x 4KB pages from user regime
    for i in 0..4 {
        let u_v = user_virt + (i * PAGE_SIZE_4K);
        let u_phys = user_mgr.unmap_page_4k_asid(u_v, user_asid)?;
        assert_eq!(u_phys, phys_frame + (i * PAGE_SIZE_4K), "User unmapped frame mismatch");
    }

    // 3. Reclaim physical 16KB buffer frame exactly once
    let mut allocator = FRAME_ALLOCATOR.lock();
    allocator.free_frame(crate::mm::PhysFrame::from_addr(phys_frame))?;

    Ok(())
}

// =============================================================================
// HARDWARE MMU INITIALIZATION & DUAL-GRANULE ACTIVATION
// =============================================================================

/// Enables the AArch64 hardware MMU with Native Dual-Granule Configuration:
/// - Kernel Translation: TTBR1_EL1, 16KB Granule (TCR_EL1.TG1 = 0b01)
/// - Userspace/Bootstrap Translation: TTBR0_EL1, 4KB Granule (TCR_EL1.TG0 = 0b00)
/// - Static MMU configuration post-boot; no runtime per-process TG0 switching
#[cfg(not(test))]
#[inline(always)]
pub fn enable_dual_granule_mmu(
    kernel_root_phys: usize,
    identity_root_phys: usize,
    cpu_features: &CpuFeatures,
) {
    unsafe {
        // 1. Program MAIR_EL1:
        //    Attr 0 = Device-nGnRnE (0x00)
        //    Attr 1 = Normal WB Cacheable (0xFF)
        //    Attr 2 = Normal Non-cacheable (0x44)
        let mair: u64 = 0x0000_0000_0044_FF00;
        asm!("msr mair_el1, {}", in(reg) mair, options(nostack));

        // 2. Program TCR_EL1:
        //    T0SZ = 16 (bits 5:0)    -> 48-bit lower VA (0x0000_0000_0000_0000 .. 0x0000_FFFF_FFFF_FFFF)
        //    EPD0 = 0  (bit 7)       -> Walk TTBR0 enabled
        //    IRGN0 = 0b01 (bits 9:8) -> Inner WB Cacheable
        //    ORGN0 = 0b01 (bits 11:10) -> Outer WB Cacheable
        //    SH0 = 0b11 (bits 13:12) -> Inner Shareable
        //    TG0 = 0b00 (bits 15:14) -> 4KB Granule for TTBR0_EL1!
        //    T1SZ = 16 (bits 21:16)  -> 48-bit upper VA (0xFFFF_0000_0000_0000 .. 0xFFFF_FFFF_FFFF_FFFF)
        //    A1 = 0    (bit 22)      -> ASID selected from TTBR0_EL1
        //    EPD1 = 0  (bit 23)      -> Walk TTBR1 enabled
        //    IRGN1 = 0b01 (bits 25:24) -> Inner WB Cacheable
        //    ORGN1 = 0b01 (bits 27:26) -> Outer WB Cacheable
        //    SH1 = 0b11 (bits 29:28) -> Inner Shareable
        //    TG1 = 0b01 (bits 31:30) -> 16KB Granule for TTBR1_EL1!
        //    IPS = pa_range (bits 34:32)
        //    AS = 1 (bit 36) for 16-bit ASID, 0 for 8-bit ASID
        let ips = cpu_features.pa_range.tcr_ips_bits();
        let as_bit: u64 = if cpu_features.asid_16bit { 1 << 36 } else { 0 };

        let tcr: u64 = 16                       // T0SZ = 16
            | (0b01 << 8)                       // IRGN0 = Inner WB Cacheable
            | (0b01 << 10)                      // ORGN0 = Outer WB Cacheable
            | (0b11 << 12)                      // SH0 = Inner Shareable
            | (0b00 << 14)                      // TG0 = 4KB Granule
            | (16 << 16)                        // T1SZ = 16
            | (0 << 22)                         // A1 = 0 (ASID in TTBR0_EL1)
            | (0 << 23)                         // EPD1 = 0
            | (0b01 << 24)                      // IRGN1 = Inner WB Cacheable
            | (0b01 << 26)                      // ORGN1 = Outer WB Cacheable
            | (0b11 << 28)                      // SH1 = Inner Shareable
            | (0b01 << 30)                      // TG1 = 16KB Granule
            | (ips << 32)                       // IPS (PA Range)
            | as_bit;                           // AS (bit 36: 0 = 8-bit, 1 = 16-bit ASID)

        asm!("msr tcr_el1, {}", in(reg) tcr, options(nostack));

        // 3. Load Bootstrap / Userspace 4KB Root Table into TTBR0_EL1 (if provided)
        if identity_root_phys != 0 {
            let ttbr0 = identity_root_phys as u64;
            asm!(
                "dsb ishst",
                "msr ttbr0_el1, {}",
                "isb",
                in(reg) ttbr0,
                options(nostack)
            );
        }

        // 4. Load Kernel 16KB L0 Page Table into TTBR1_EL1
        let ttbr1 = kernel_root_phys as u64;
        asm!(
            "dsb ishst",
            "msr ttbr1_el1, {}",
            "isb",
            in(reg) ttbr1,
            options(nostack)
        );

        // 5. Invalidate all TLB entries
        asm!(
            "tlbi vmalle1is",
            "dsb ish",
            "isb",
            options(nostack)
        );

        // 6. Enable MMU and Instruction Cache in SCTLR_EL1
        let mut sctlr: u64;
        asm!("mrs {}, sctlr_el1", out(reg) sctlr, options(nostack));
        sctlr |= 1;       // Bit 0: MMU enable (M)
        sctlr |= 1 << 12; // Bit 12: Instruction cache enable (I)
        sctlr |= 1 << 2;  // Bit 2: Data cache enable (C)
        asm!(
            "msr sctlr_el1, {}",
            "isb",
            in(reg) sctlr,
            options(nostack)
        );
    }
}

/// Fallback / backward-compatible MMU enable (uses default probed features)
#[cfg(not(test))]
pub fn enable_mmu() {
    let features = CpuFeatures::probe();
    enable_dual_granule_mmu(0, 0, &features);
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_layout::test_dtb::{DtbParser, DtbRamBank, RamDiscoveryStatus};
    use test_layout::{
        build_conservative_fallback_plan, try_build_dtb_memory_plan, MemoryPlanSource,
        PhysicalRange64, HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE,
    };

    fn allocator_from_plan(plan: &KernelMemoryPlan) -> PageFrameAllocator {
        let mut alloc = PageFrameAllocator::new();
        alloc.init(plan.allocator_window.base, plan.allocator_window.size);
        if plan.allocator_window.base < plan.kernel_start {
            alloc.mark_reserved(
                plan.allocator_window.base,
                plan.kernel_start - plan.allocator_window.base,
            );
        }
        if plan.kernel_end > plan.kernel_start {
            alloc.mark_reserved(plan.kernel_start, plan.kernel_end - plan.kernel_start);
        }
        if plan.dtb_end > plan.dtb_start {
            alloc.mark_reserved(plan.dtb_start, plan.dtb_end - plan.dtb_start);
        }
        if plan.fb_end > plan.fb_start {
            alloc.mark_reserved(plan.fb_start, plan.fb_end - plan.fb_start);
        }
        for i in 0..plan.all_reserved_count {
            let r = plan.all_reserved_ranges[i];
            if r.size > 0 && r.base <= usize::MAX as u64 {
                alloc.mark_reserved(r.base as usize, r.size as usize);
            }
        }
        alloc
    }

    #[test]
    fn test_real_hanoip_ttbr1_and_ttbr0_exclude_nomap_preserve_wx_and_fb() {
        let dtb = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let mut inv = DtbParser::from_bytes(dtb)
            .unwrap()
            .discover_inventory()
            .unwrap();
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 0x1_0000_0000,
        };
        inv.ram_bank_count = 1;
        inv.ram_status = RamDiscoveryStatus::Populated;

        let text_start = 0x8008_0000;
        let text_end = 0x8014_0000;
        let rodata_start = 0x8014_0000;
        let rodata_end = 0x801C_0000;
        let kernel_end = 0x8040_0000;

        let plan = try_build_dtb_memory_plan(
            &inv,
            text_start,
            kernel_end,
            0x81F0_0000,
            dtb.len(),
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        )
        .expect("real hanoip.dtb plan");

        let mut pt16 = PageTableManager16K::create_new().expect("create 16K PT");
        pt16.map_kernel_identity_with_plan(&plan, text_start, text_end, rodata_start, rodata_end)
            .expect("map kernel identity with SM7150 hanoip plan");

        let mut pt4 = PageTableManager4K::create_new().expect("create 4K PT");
        pt4.map_bootstrap_identity_with_plan(&plan)
            .expect("map bootstrap identity with SM7150 hanoip plan");

        // 1. W^X check on kernel .text, .rodata, .data
        let (p_text, f_text) = pt16.translate(PHYS_DIRECT_MAP + 0x8008_0000).unwrap();
        assert_eq!(p_text, 0x8008_0000);
        assert!(!f_text.is_writable() && !f_text.contains(PTE_PXN) && f_text.contains(PTE_UXN));

        let (p_ro, f_ro) = pt16.translate(PHYS_DIRECT_MAP + 0x8014_0000).unwrap();
        assert_eq!(p_ro, 0x8014_0000);
        assert!(!f_ro.is_writable() && f_ro.contains(PTE_PXN) && f_ro.contains(PTE_UXN));

        let (p_data, f_data) = pt16.translate(PHYS_DIRECT_MAP + 0x8020_0000).unwrap();
        assert_eq!(p_data, 0x8020_0000);
        assert!(f_data.is_writable() && f_data.contains(PTE_PXN) && f_data.contains(PTE_UXN));

        // 2. Clean 32 MiB block at 0x8200_0000..0x8400_0000
        let (p_blk, f_blk) = pt16.translate(PHYS_DIRECT_MAP + 0x8240_4000).unwrap();
        assert_eq!(p_blk, 0x8240_4000);
        assert_eq!(f_blk.0 & (0b111 << 2), PTE_ATTR_NORMAL);

        // 3. Block 0x8400_0000..0x8600_0000 split around hyp_region@85700000, xbl_aop_mem@85e00000, sec_apps@85fff000!
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x856F_C000).is_some());
        for &forbidden in &[
            0x8570_0000usize, // hyp_region start
            0x85CF_C000,      // hyp_region end
            0x85E0_0000,      // xbl_aop_mem
            0x85FF_C000,      // 16K page enclosing 4K sec_apps_region@85fff000
            0x8600_0000,      // smem
            0x8620_0000,      // removed_region
            0x87FF_C000,      // inside removed_region
            0x8AB0_0000,      // camera_region
            0x8B00_0000,      // modem_region
            0x8FFF_C000,      // inside modem_region tail
        ] {
            assert_eq!(
                pt16.translate(PHYS_DIRECT_MAP + forbidden),
                None,
                "TTBR1 MUST NOT map firmware no-map address 0x{:08x}",
                forbidden
            );
            assert_eq!(
                pt4.translate_4k(forbidden),
                None,
                "TTBR0 bootstrap MUST NOT map firmware no-map address 0x{:08x}",
                forbidden
            );
        }
        assert_eq!(pt4.translate_4k(0x85FF_F000), None);
        // Unreserved 0x85D0_0000 gap and 0x8A30_0000 gap are validly mapped
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x85D0_0000).is_some());
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x8A30_0000).is_some());

        // 4. Framebuffer 0x9C00_0000..0x9E00_0000 mapped Normal Non-Cacheable
        let (p_fb1, f_fb1) = pt16.translate(PHYS_DIRECT_MAP + 0x9C00_0000).unwrap();
        let (p_fb2, f_fb2) = pt16.translate(PHYS_DIRECT_MAP + 0x9D00_0000).unwrap();
        assert_eq!(p_fb1, 0x9C00_0000);
        assert_eq!(p_fb2, 0x9D00_0000);
        assert_eq!(f_fb1.0 & (0b111 << 2), PTE_ATTR_NORMAL_NC);
        assert_eq!(f_fb2.0 & (0b111 << 2), PTE_ATTR_NORMAL_NC);
        assert!(pt4.translate_4k(0x9C00_0000).is_some());

        // 5. Allocator-to-direct-map exhaustive invariant:
        //    Every frame allocatable by PageFrameAllocator MUST translate via TTBR1 Normal WB!
        let mut alloc = allocator_from_plan(&plan);
        assert!(!alloc.is_range_allocatable(0x8008_0000, 16384)); // kernel
        assert!(!alloc.is_range_allocatable(0x81F0_0000, 16384)); // DTB
        assert!(!alloc.is_range_allocatable(0x8570_0000, 16384)); // hyp no-map
        assert!(!alloc.is_range_allocatable(0x85FF_C000, 16384)); // sec_apps 4K in 16K
        assert!(!alloc.is_range_allocatable(0x8600_0000, 16384)); // smem
        let mut checked = 0usize;
        while let Ok(frame) = alloc.alloc_frame() {
            let p = frame.addr();
            let (t_phys, t_flags) = pt16
                .translate(PHYS_DIRECT_MAP + p)
                .expect("Every allocatable frame MUST be direct-mapped in TTBR1");
            assert_eq!(t_phys, p);
            assert_eq!(t_flags.0 & (0b111 << 2), PTE_ATTR_NORMAL);
            assert!(plan.validate_kernel_accessible_range(p as u64, 16384).is_ok());
            checked += 1;
        }
        assert!(checked > 1000);

        // 6. MMIO alias guard rejects mapping DRAM, FB, or no-map regions as DEVICE_MMIO
        assert_eq!(
            pt16.map_device_mmio_region_checked(0x8200_0000, 16384, Some(&plan)),
            Err(MmioMapError::DisallowedDramAlias)
        );
        assert_eq!(
            pt16.map_device_mmio_region_checked(0x8570_0000, 16384, Some(&plan)),
            Err(MmioMapError::DisallowedDramAlias)
        );
        assert_eq!(
            pt16.map_device_mmio_region_checked(0x9C00_0000, 16384, Some(&plan)),
            Err(MmioMapError::DisallowedDramAlias)
        );
        // Real unmapped SoC MMIO succeeds
        assert_eq!(
            pt16.map_device_mmio_region_checked(0x01D8_4000, 0x1_4000, Some(&plan)),
            Ok(5)
        );
        // DTB `no-map` reserved carveout (e.g. hyp_region @ 0x8570_0000 and smem @ 0x8600_0000) maps cleanly
        // under dedicated `NOMAP_SHMEM_VA_BASE` while keeping `PHYS_DIRECT_MAP + phys` unmapped!
        assert_eq!(
            pt16.map_nomap_shared_region_checked(0x8570_0000, 0x1_0000, Some(&plan)),
            Ok(4)
        );
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x8570_0000).is_none());
        assert_eq!(
            pt16.translate(NOMAP_SHMEM_VA_BASE + 0x8570_0000).map(|x| x.0),
            Some(0x8570_0000)
        );
        assert_eq!(
            pt16.map_nomap_shared_region_checked(0x8600_0000, 0x20_0000, Some(&plan)),
            Ok(128)
        );
        // Active kernel DRAM rejected for nomap helper too
        assert_eq!(
            pt16.map_nomap_shared_region_checked(0x8200_0000, 0x4000, Some(&plan)),
            Err(MmioMapError::DisallowedDramAlias)
        );
    }

    #[test]
    fn test_small_bank_external_dtb_and_fb_nomap_split() {
        let mut plan = KernelMemoryPlan::empty();
        plan.source = test_layout::MemoryPlanSource::DtbValidatedBank;
        plan.allocator_window.base = 0x4000_0000;
        plan.allocator_window.size = 64 * 1024 * 1024; // 64 MiB: 0x4000_0000..0x4400_0000
        plan.direct_map_dram_base = 0x4000_0000;
        plan.direct_map_dram_end = 0x4400_0000;
        plan.kernel_start = 0x4008_0000;
        plan.kernel_end = 0x4020_0000;
        // Out-of-window DTB at 0x4800_0000
        plan.dtb_start = 0x4800_0000;
        plan.dtb_end = 0x4802_0000;
        // Framebuffer 0x9C00_0000..0x9E00_0000 with a no-map hole at 0x9DE0_0000..0x9DE1_0000
        plan.fb_start = HANOIP_FB_PHYS_BASE;
        plan.fb_end = HANOIP_FB_PHYS_BASE + HANOIP_FB_PHYS_SIZE;
        plan.no_map_ranges[0] = PhysicalRange64 {
            base: 0x4250_0000,
            size: 0x1_0000,
            no_map: true,
            from_memreserve: true,
        };
        plan.no_map_ranges[1] = PhysicalRange64 {
            base: 0x9DE0_0000,
            size: 0x1_0000,
            no_map: true,
            from_memreserve: false,
        };
        plan.no_map_count = 2;

        let mut pt16 = PageTableManager16K::create_new().unwrap();
        pt16.map_kernel_identity_with_plan(&plan, 0x4008_0000, 0x4010_0000, 0x4010_0000, 0x4014_0000)
            .unwrap();

        // /memreserve/ inside 0x4200_0000..0x4400_0000 splits block and remains unmapped
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x424F_C000).is_some());
        assert_eq!(pt16.translate(PHYS_DIRECT_MAP + 0x4250_0000), None);
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x4251_0000).is_some());
        // Beyond 64 MiB bank must remain unmapped (except explicit external DTB)
        assert_eq!(pt16.translate(PHYS_DIRECT_MAP + 0x4400_0000), None);
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x4800_0000).is_some());
        // Framebuffer splits around no-map hole at 0x9DE0_0000 while keeping Normal NC elsewhere
        let (_, fb_ok) = pt16.translate(PHYS_DIRECT_MAP + 0x9C00_0000).unwrap();
        assert_eq!(fb_ok.0 & (0b111 << 2), PTE_ATTR_NORMAL_NC);
        assert_eq!(pt16.translate(PHYS_DIRECT_MAP + 0x9DE0_0000), None);
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x9DE1_0000).is_some());

        // Attempting to map a 32 MiB block over an existing L3 table slot must fail cleanly
        assert_eq!(
            pt16.map_block_32m(PHYS_DIRECT_MAP + 0x4200_0000, 0x4200_0000, PageTableFlags::KERNEL_BLOCK_32M),
            Err(MemoryError::PermissionDenied)
        );
    }

    #[test]
    fn test_fallback_plan_and_split_multibank_hole_in_page_tables() {
        // 1. Multi-bank DTB where ABL trimmed Bank 0 at 0x8570_0000 (87 MiB) instead of reserving
        let mut inv = test_layout::test_dtb::DtbInventory::empty();
        inv.ram_status = RamDiscoveryStatus::Populated;
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 0x0570_0000,
        };
        inv.ram_banks[1] = DtbRamBank {
            base: 0x8A30_0000,
            size: 0x4000_0000,
        };
        inv.ram_bank_count = 2;

        let plan_bank = try_build_dtb_memory_plan(
            &inv,
            0x8008_0000,
            0x8030_0000,
            0x81F0_0000,
            0x4_0000,
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        )
        .unwrap();
        assert_eq!(plan_bank.allocator_window.base, 0x8000_0000);
        assert_eq!(plan_bank.allocator_window.size, 0x0570_0000);
        assert!(plan_bank.direct_map_covers_allocator());

        let mut pt16 = PageTableManager16K::create_new().unwrap();
        pt16.map_kernel_identity_with_plan(&plan_bank, 0x8008_0000, 0x8010_0000, 0x8010_0000, 0x8014_0000)
            .unwrap();
        // Tail block 0x8400_0000..0x8570_0000 splits cleanly at 0x8570_0000 (never overshoots 32M!)
        assert!(pt16.translate(PHYS_DIRECT_MAP + 0x856F_C000).is_some());
        assert_eq!(pt16.translate(PHYS_DIRECT_MAP + 0x8570_0000), None);
        assert_eq!(pt16.translate(PHYS_DIRECT_MAP + 0x85FF_C000), None);

        // 2. No-DTB fallback plan on high-DRAM vs low-DRAM keeps allocator == direct map
        let fb_high = build_conservative_fallback_plan(
            MemoryPlanSource::FallbackNoDtb,
            None,
            0x8008_0000,
            0x8030_0000,
            0,
            0,
            Some((HANOIP_FB_PHYS_BASE, HANOIP_FB_PHYS_SIZE)),
        );
        let mut pt_fb = PageTableManager16K::create_new().unwrap();
        pt_fb
            .map_kernel_identity_with_plan(&fb_high, 0x8008_0000, 0x8010_0000, 0x8010_0000, 0x8014_0000)
            .unwrap();
        assert!(pt_fb.translate(PHYS_DIRECT_MAP + 0x83FF_C000).is_some());
        assert_eq!(pt_fb.translate(PHYS_DIRECT_MAP + 0x8570_0000), None);
    }
}

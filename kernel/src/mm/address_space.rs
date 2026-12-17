//! Kernel & User Address-Space Layout and Per-Process AddressSpace Manager (`M2` Recovered)
//! Implements Native Dual-Granule Userspace Address Space (TTBR0_EL1, 4KB Granule).
//! Enforces invariants:
//! - INV-MEM-001: Strict NULL-trap zone [0x0000_0000..0x0040_0000]
//! - INV-MEM-002: PXN & UXN privilege separation, Non-Global (NG) mapping
//! - INV-MEM-004: Clean address-space separation (Kernel in TTBR1_EL1, User in TTBR0_EL1)

#[cfg(not(test))]
use core::arch::asm;
use core::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};
use alloc::vec::Vec;
use crate::mm::frame::MemoryError;
use crate::mm::page_table::{
    CowResolution, PageTableFlags, PageTableManager4K, PAGE_SIZE_4K, PTE_AP_RO_USER, PTE_COW,
    PTE_NG, PTE_PXN,
};
use crate::sync::Spinlock;

pub const USER_SPACE_START: usize    = 0x0000_0000_0040_0000; // Above 4MB NULL trap zone
pub const USER_MMAP_BASE: usize      = 0x0000_0001_0000_0000; // Anonymous mmap search region base (4 GiB)
pub const USER_MMAP_LIMIT: usize     = 0x0000_7FFF_FF00_0000; // Strictly below USER_STACK_TOP (0x7FFF_FFFF_0000)
pub const USER_SPACE_END: usize      = 0x0000_FFFF_FFFF_FFFF; // Full 48-bit TTBR0_EL1 regime (T0SZ=16, 256 TB)
pub const MAX_USER_MMAP_BYTES: usize = 64 * 1024 * 1024;      // 64 MiB single-call anonymous mmap bound

pub const KERNEL_SPACE_START: usize  = 0xFFFF_0000_0000_0000; // Full 48-bit TTBR1_EL1 regime (T1SZ=16, 256 TB)
pub const KERNEL_SPACE_END: usize    = 0xFFFF_FFFF_FFFF_FFFF;
pub const PHYS_DIRECT_MAP: usize     = 0xFFFF_8000_0000_0000; // Direct linear map located inside the 48-bit TTBR1 regime
pub const KERNEL_IMAGE_BASE: usize   = 0xFFFF_8000_4000_0000;
pub const KERNEL_HEAP_BASE: usize    = 0xFFFF_FFFF_8000_0000;
pub const HIGH_FIXMAP_BASE: usize    = 0xFFFF_FFFF_FFFF_0000;

pub const MAX_TRACKED_CPUS: usize = 8;

#[inline(always)]
pub fn is_valid_user_address(addr: usize) -> bool {
    addr >= USER_SPACE_START && addr <= USER_SPACE_END
}

#[inline(always)]
pub fn is_kernel_address(addr: usize) -> bool {
    addr >= KERNEL_SPACE_START
}

#[inline(always)]
pub const fn phys_to_virt(phys: usize) -> usize {
    PHYS_DIRECT_MAP + phys
}

#[inline(always)]
pub const fn virt_to_phys(virt: usize) -> usize {
    virt - PHYS_DIRECT_MAP
}

/// Explicit lifecycle state machine for `AddressSpace` ownership and deferred reclamation.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressSpaceState {
    Created = 0,
    Active = 1,
    Inactive = 2,
    Retired = 3,
    Reclaimed = 4,
}

impl AddressSpaceState {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Created,
            1 => Self::Active,
            2 => Self::Inactive,
            3 => Self::Retired,
            _ => Self::Reclaimed,
        }
    }
}

static NEXT_ASPACE_UID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_UID_PER_CPU: [AtomicU64; MAX_TRACKED_CPUS] = [const { AtomicU64::new(0) }; MAX_TRACKED_CPUS];
static ACTIVE_ROOT_PER_CPU: [AtomicUsize; MAX_TRACKED_CPUS] = [const { AtomicUsize::new(0) }; MAX_TRACKED_CPUS];
static BOOTSTRAP_TTBR0_ROOT: AtomicUsize = AtomicUsize::new(0);

#[cfg(not(test))]
fn kernel_elf_sections_phys() -> (usize, usize, usize, usize, usize, usize) {
    extern "C" {
        static _start: u8;
        static __text_end: u8;
        static __rodata_start: u8;
        static __rodata_end: u8;
        static __data_start: u8;
        static __bss_end: u8;
    }
    let norm = |p: usize| if p >= PHYS_DIRECT_MAP { virt_to_phys(p) } else { p };
    let ts = norm(core::ptr::addr_of!(_start) as usize) & !(PAGE_SIZE_4K - 1);
    let te = (norm(core::ptr::addr_of!(__text_end) as usize) + PAGE_SIZE_4K - 1) & !(PAGE_SIZE_4K - 1);
    let rs = norm(core::ptr::addr_of!(__rodata_start) as usize) & !(PAGE_SIZE_4K - 1);
    let re = (norm(core::ptr::addr_of!(__rodata_end) as usize) + PAGE_SIZE_4K - 1) & !(PAGE_SIZE_4K - 1);
    let ds = norm(core::ptr::addr_of!(__data_start) as usize) & !(PAGE_SIZE_4K - 1);
    let be = (norm(core::ptr::addr_of!(__bss_end) as usize) + PAGE_SIZE_4K - 1) & !(PAGE_SIZE_4K - 1);
    (ts, te, rs, re, ds, be)
}

#[inline]
fn is_reserved_kernel_low_vaddr(virt: usize) -> bool {
    #[cfg(not(test))]
    {
        let (ts, _, _, _, _, be) = kernel_elf_sections_phys();
        virt >= ts && virt < be
    }
    #[cfg(test)]
    {
        let _ = virt;
        false
    }
}

struct ReapEntry {
    uid: u64,
    root_phys: usize,
    asid: u16,
    is_bootstrap: bool,
    active_cpu_mask: u64,
    allocated_frames: Vec<usize>,
}

static REAP_QUEUE: Spinlock<Vec<ReapEntry>> = Spinlock::new(Vec::new());

#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
static HOST_CPU_ID_FN: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Registers a per-thread host CPU-slot provider on non-AArch64 test harnesses.
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
pub fn register_host_cpu_id_fn(f: fn() -> usize) {
    HOST_CPU_ID_FN.store(f as usize, Ordering::Release);
}

#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
static HOST_CPU_ID_SIM: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Sets simulated logical CPU ID on host test targets without AArch64 `TPIDR_EL1`.
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
pub fn set_host_cpu_id_for_test(cpu_id: usize) {
    HOST_CPU_ID_SIM.store(cpu_id % MAX_TRACKED_CPUS, Ordering::Release);
}

/// Returns executing logical CPU ID via `TPIDR_EL1` on AArch64 bare-metal.
#[inline(always)]
fn current_cpu_id() -> usize {
    #[cfg(all(target_arch = "aarch64", target_os = "none"))]
    {
        crate::arch::aarch64::percpu::current_cpu_id() % MAX_TRACKED_CPUS
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
    {
        let raw = HOST_CPU_ID_FN.load(Ordering::Acquire);
        if raw != 0 {
            let f: fn() -> usize = unsafe { core::mem::transmute(raw) };
            return f() % MAX_TRACKED_CPUS;
        }
        HOST_CPU_ID_SIM.load(Ordering::Acquire) % MAX_TRACKED_CPUS
    }
}

#[inline]
pub fn active_aspace_uid_on_cpu(cpu: usize) -> u64 {
    ACTIVE_UID_PER_CPU.get(cpu).map_or(0, |a| a.load(Ordering::Acquire))
}

#[inline]
pub fn pending_reap_count() -> usize {
    REAP_QUEUE.lock_irqsave().len()
}

/// Switches `TTBR0_EL1` away from a soon-to-be-reclaimed user `AddressSpace` onto the
/// immutable kernel bootstrap root (`ASID 0`) when available, or nulls `TTBR0_EL1`.
pub fn deactivate_current_cpu_ttbr0() {
    let cpu = current_cpu_id();
    ACTIVE_UID_PER_CPU[cpu].store(0, Ordering::Release);
    ACTIVE_ROOT_PER_CPU[cpu].store(0, Ordering::Release);
    #[cfg(not(test))]
    // SAFETY: Installs immutable bootstrap identity root (ASID 0) so live CPU never walks a freed or null table.
    unsafe {
        let fallback_ttbr0 = BOOTSTRAP_TTBR0_ROOT.load(Ordering::Acquire) as u64;
        if fallback_ttbr0 != 0 {
            asm!(
                "dsb ishst",
                "msr ttbr0_el1, {}",
                "isb",
                in(reg) fallback_ttbr0,
                options(nostack)
            );
        }
    }
}

/// Drains deferred `REAP_QUEUE` for retired address spaces that are no longer active on any CPU.
/// Never holds `REAP_QUEUE` while locking `SLAB_ALLOCATOR` or `ASID_ALLOCATOR`.
pub fn reap_retired_address_spaces() -> usize {
    let mut ready = Vec::new();
    {
        let mut q = REAP_QUEUE.lock_irqsave();
        let mut i = 0usize;
        while i < q.len() {
            let still_on_cpu = (0..MAX_TRACKED_CPUS)
                .any(|c| q[i].uid != 0 && ACTIVE_UID_PER_CPU[c].load(Ordering::Acquire) == q[i].uid);
            let mut updated_mask = 0u64;
            for c in 0..MAX_TRACKED_CPUS {
                if q[i].uid != 0 && ACTIVE_UID_PER_CPU[c].load(Ordering::Acquire) == q[i].uid {
                    updated_mask |= 1u64 << c;
                }
            }
            q[i].active_cpu_mask = updated_mask;
            if !still_on_cpu {
                ready.push(q.swap_remove(i));
            } else {
                i += 1;
            }
        }
    }

    let mut reclaimed = 0usize;
    for entry in ready {
        reclaim_resources_raw(
            entry.root_phys,
            entry.asid,
            entry.is_bootstrap,
            entry.active_cpu_mask,
            entry.allocated_frames,
        );
        reclaimed += 1;
    }
    reclaimed
}

fn reclaim_resources_raw(
    root_phys: usize,
    asid: u16,
    is_bootstrap: bool,
    active_cpu_mask: u64,
    allocated_frames: Vec<usize>,
) {
    let cpu = current_cpu_id();
    // 1. Broadcast ASID/global TLB invalidation across Inner Shareable domain BEFORE freeing tables or frames!
    if asid != 0 {
        crate::mm::tlb::flush_aspace_tlb_for_reclaim(asid, active_cpu_mask, cpu);
    } else if is_bootstrap {
        crate::mm::tlb::invalidate_all();
    }

    // 2. Tear down all 4 KiB translation tables (L0..L3, handling 2M/1G blocks cleanly).
    if root_phys != 0 {
        let mut pt = PageTableManager4K::from_root(root_phys);
        let _ = pt.teardown();
    }

    // 3. Reclaim privately owned user 4 KiB frames (shared_frames are excluded cleanly).
    if !allocated_frames.is_empty() {
        let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock_irqsave();
        for phys in allocated_frames {
            let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
        }
    }

    // 4. Release ASID back to `ASID_ALLOCATOR` (which invalidates ASID TLB cleanly).
    if asid != 0 {
        crate::mm::asid::ASID_ALLOCATOR.lock_irqsave().free_asid(asid);
    }
}

/// Per-Process Virtual Address Space (governed by TTBR0_EL1 with 4KB Granule)
pub struct AddressSpace {
    uid: u64,
    page_table: PageTableManager4K,
    asid: u16,
    asid_generation: AtomicU64,
    is_bootstrap: bool,
    allocated_frames: Vec<usize>,
    shared_frames: Vec<usize>,
    mapped_user_vaddrs: Vec<usize>,
    page_table_overhead_frames: usize,
    quota_frames: Option<usize>,
    lifecycle: AtomicU8,
    active_cpu_mask: AtomicU64,
}

impl AddressSpace {
    /// Allocates a fresh hardware ASID & generation from `ASID_ALLOCATOR` and creates an isolated user `AddressSpace`.
    /// Kernel image and heap remain strictly in `TTBR1_EL1` (zero kernel mappings inside user `TTBR0_EL1`).
    pub fn new_alloc_asid() -> Result<Self, MemoryError> {
        let (asid, gen) = crate::mm::asid::alloc_asid_generational_smp()?;
        match Self::new(asid) {
            Ok(space) => {
                space.asid_generation.store(gen, Ordering::Release);
                Ok(space)
            }
            Err(e) => {
                crate::mm::asid::ASID_ALLOCATOR.lock_irqsave().free_asid(asid);
                Err(e)
            }
        }
    }

    /// Creates a new isolated per-process address space with a dedicated 4KB root translation table (`TTBR0_EL1`).
    /// Kernel heap, dynamic heap regions, boot stack, MMIO, and DRAM direct map stay strictly in `TTBR1_EL1`.
    /// Because the kernel ELF is currently statically linked at low physical addresses (`0x40080000`/`0x80080000`),
    /// only the static ELF image `[__text_start..__bss_end)` is mapped EL1-only with W^X (`UXN=1`, `AP_EL1`) so
    /// relocated `.rodata`/`.data` pointers resolve safely while user mode has zero access (`AP=00`, `UXN=1`).
    pub fn new(asid: u16) -> Result<Self, MemoryError> {
        let max_asid = crate::mm::asid::ASID_ALLOCATOR.lock().max_asid();
        if asid == 0 || asid > max_asid {
            return Err(MemoryError::PermissionDenied);
        }

        #[allow(unused_mut)]
        let mut page_table = PageTableManager4K::create_new()?;
        #[cfg(not(test))]
        {
            let (ts, te, rs, re, ds, be) = kernel_elf_sections_phys();
            let map_span = |pt: &mut PageTableManager4K, start: usize, end: usize, flags: PageTableFlags| -> Result<(), MemoryError> {
                let mut cur = start;
                while cur < end {
                    pt.map_page_4k(cur, cur, flags)?;
                    cur += PAGE_SIZE_4K;
                }
                Ok(())
            };
            if let Err(e) = map_span(&mut page_table, ts, te, PageTableFlags::KERNEL_CODE)
                .and_then(|_| map_span(&mut page_table, rs, re, PageTableFlags::KERNEL_RODATA))
                .and_then(|_| map_span(&mut page_table, ds, be, PageTableFlags::KERNEL_DATA))
            {
                let _ = page_table.teardown();
                return Err(e);
            }
        }
        let cur_gen = crate::mm::asid::ASID_ALLOCATOR.lock().generation();
        let uid = NEXT_ASPACE_UID.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            uid,
            page_table,
            asid,
            asid_generation: AtomicU64::new(cur_gen),
            is_bootstrap: false,
            allocated_frames: Vec::new(),
            shared_frames: Vec::new(),
            mapped_user_vaddrs: Vec::new(),
            page_table_overhead_frames: 1, // L0 root allocated; L1..L3 allocated on demand & reclaimed on teardown
            quota_frames: None,
            lifecycle: AtomicU8::new(AddressSpaceState::Created as u8),
            active_cpu_mask: AtomicU64::new(0),
        })
    }

    /// Creates a dedicated bootstrap AddressSpace containing the 4KB identity mapping
    /// used exclusively during early MMU bring-up before the higher-half trampoline.
    pub fn new_bootstrap() -> Result<Self, MemoryError> {
        #[allow(unused_mut)]
        let mut page_table = PageTableManager4K::create_new()?;
        #[cfg(not(test))]
        page_table.map_bootstrap_identity()?;
        #[cfg(test)]
        let _ = &mut page_table;
        let _ = BOOTSTRAP_TTBR0_ROOT.compare_exchange(
            0,
            page_table.root_address(),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        let uid = NEXT_ASPACE_UID.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            uid,
            page_table,
            asid: 0,
            asid_generation: AtomicU64::new(0),
            is_bootstrap: true,
            allocated_frames: Vec::new(),
            shared_frames: Vec::new(),
            mapped_user_vaddrs: Vec::new(),
            page_table_overhead_frames: 1,
            quota_frames: None,
            lifecycle: AtomicU8::new(AddressSpaceState::Created as u8),
            active_cpu_mask: AtomicU64::new(0),
        })
    }

    pub fn uid(&self) -> u64 {
        self.uid
    }

    pub fn lifecycle_state(&self) -> AddressSpaceState {
        let raw = AddressSpaceState::from_u8(self.lifecycle.load(Ordering::Acquire));
        if raw == AddressSpaceState::Active && !self.is_currently_active() {
            return AddressSpaceState::Inactive;
        }
        raw
    }

    pub fn active_cpu_mask(&self) -> u64 {
        let mut mask = self.active_cpu_mask.load(Ordering::Acquire);
        for c in 0..MAX_TRACKED_CPUS {
            if ACTIVE_UID_PER_CPU[c].load(Ordering::Acquire) != self.uid {
                mask &= !(1u64 << c);
            }
        }
        mask
    }

    pub fn is_currently_active(&self) -> bool {
        self.active_cpu_mask() != 0
    }

    pub fn set_quota_kb(&mut self, quota_kb: usize) {
        self.quota_frames = Some(quota_kb / 4);
    }

    pub fn allocated_kb(&self) -> usize {
        (self.allocated_frames.len() + self.page_table_overhead_frames) * 4
    }

    pub fn private_frame_count(&self) -> usize {
        self.allocated_frames.len()
    }

    pub fn shared_frame_count(&self) -> usize {
        self.shared_frames.len()
    }

    pub fn quota_kb(&self) -> Option<usize> {
        self.quota_frames.map(|f| f * 4)
    }

    pub fn is_bootstrap(&self) -> bool {
        self.is_bootstrap
    }

    /// Maps a privately owned 4KB user page enforcing INV-MEM-001, INV-MEM-002, and memory quota.
    pub fn map_user(&mut self, virt: usize, phys: usize, mut flags: PageTableFlags) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) || is_reserved_kernel_low_vaddr(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        if virt % PAGE_SIZE_4K != 0 || phys % PAGE_SIZE_4K != 0 {
            return Err(MemoryError::PermissionDenied);
        }
        if let Some(max_frames) = self.quota_frames {
            if self.allocated_frames.len() + self.page_table_overhead_frames >= max_frames {
                return Err(MemoryError::OutOfMemory);
            }
        }
        flags.0 |= PTE_PXN | PTE_NG;
        self.page_table.map_page_4k(virt, phys, flags)?;
        self.allocated_frames.push(phys);
        if !self.mapped_user_vaddrs.contains(&virt) {
            self.mapped_user_vaddrs.push(virt);
        }
        Ok(())
    }

    /// Maps a shared/borrowed 4KB user page whose physical frame is NOT owned by this `AddressSpace`.
    /// Address-space teardown will unmap the translation + invalidate TLB, never freeing `phys`.
    pub fn map_user_shared(&mut self, virt: usize, phys: usize, mut flags: PageTableFlags) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) || is_reserved_kernel_low_vaddr(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        if virt % PAGE_SIZE_4K != 0 || phys % PAGE_SIZE_4K != 0 {
            return Err(MemoryError::PermissionDenied);
        }
        flags.0 |= PTE_PXN | PTE_NG;
        self.page_table.map_page_4k(virt, phys, flags)?;
        self.shared_frames.push(phys);
        Ok(())
    }

    /// Unmaps a 4KB user virtual page strictly in safe order:
    /// 1. Unmap PTE + invalidate ASID-scoped TLB
    /// 2. Reclaim physical frame back to `SLAB_ALLOCATOR` ONLY if privately owned (`allocated_frames`),
    ///    never freeing `shared_frames`!
    pub fn unmap_user(&mut self, virt: usize) -> Result<(), MemoryError> {
        if !is_valid_user_address(virt) {
            return Err(MemoryError::PermissionDenied);
        }
        // Step 1: Unmap translation + broadcast TLBI BEFORE releasing any physical backing!
        let phys = self.page_table.unmap_page_4k_asid(virt, self.asid)?;
        self.mapped_user_vaddrs.retain(|&v| v != virt);

        // Step 2: Distinguish shared vs private ownership
        if let Some(spos) = self.shared_frames.iter().position(|&p| p == phys) {
            self.shared_frames.swap_remove(spos);
            return Ok(());
        }
        if let Some(pos) = self.allocated_frames.iter().position(|&p| p == phys) {
            self.allocated_frames.swap_remove(pos);
            let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock_irqsave();
            let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
        }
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

    pub fn translate(&self, virt: usize) -> Option<(usize, PageTableFlags)> {
        self.page_table.translate_4k(virt)
    }

    /// Validates `[user_va .. user_va + len)` against EL0 bounds, overflow, and per-page permissions,
    /// then copies bytes out of user pages via `PHYS_DIRECT_MAP` (safe against kernel dereference & PAN).
    pub fn copy_from_user(&self, user_va: usize, dst: &mut [u8]) -> Result<(), i64> {
        if dst.is_empty() {
            return Ok(());
        }
        if !is_valid_user_address(user_va) {
            return Err(crate::syscall::EFAULT);
        }
        let end_incl = user_va
            .checked_add(dst.len() - 1)
            .ok_or(crate::syscall::EFAULT)?;
        if !is_valid_user_address(end_incl) {
            return Err(crate::syscall::EFAULT);
        }

        let start_page = user_va & !(PAGE_SIZE_4K - 1);
        let end_page = end_incl & !(PAGE_SIZE_4K - 1);
        let mut page = start_page;
        while page <= end_page {
            match self.translate(page) {
                Some((_, flags)) if flags.is_user() => {}
                _ => return Err(crate::syscall::EFAULT),
            }
            page = page.saturating_add(PAGE_SIZE_4K);
        }

        let mut off = 0usize;
        while off < dst.len() {
            let cur_va = user_va + off;
            let (phys, _) = self.translate(cur_va).ok_or(crate::syscall::EFAULT)?;
            let chunk = core::cmp::min(dst.len() - off, PAGE_SIZE_4K - (cur_va & (PAGE_SIZE_4K - 1)));
            let src_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
            // SAFETY: Two-pass validation verified every page in [user_va ..= end_incl] is mapped with EL0 access.
            unsafe {
                core::ptr::copy_nonoverlapping(src_ptr, dst.as_mut_ptr().add(off), chunk);
            }
            off += chunk;
        }
        Ok(())
    }

    /// Validates `[user_va .. user_va + src.len())` against EL0 bounds, overflow, and writable permissions,
    /// transparently resolving pending `PTE_COW` pages if needed, then copies via `PHYS_DIRECT_MAP`.
    pub fn copy_to_user(&mut self, user_va: usize, src: &[u8]) -> Result<(), i64> {
        if src.is_empty() {
            return Ok(());
        }
        if !is_valid_user_address(user_va) {
            return Err(crate::syscall::EFAULT);
        }
        let end_incl = user_va
            .checked_add(src.len() - 1)
            .ok_or(crate::syscall::EFAULT)?;
        if !is_valid_user_address(end_incl) {
            return Err(crate::syscall::EFAULT);
        }

        let start_page = user_va & !(PAGE_SIZE_4K - 1);
        let end_page = end_incl & !(PAGE_SIZE_4K - 1);
        let mut page = start_page;
        while page <= end_page {
            match self.translate(page) {
                Some((_, flags)) if flags.is_user() => {
                    if flags.is_cow() {
                        self.resolve_cow_if_needed(page)
                            .map_err(|_| crate::syscall::EFAULT)?;
                    } else if !flags.is_writable() {
                        return Err(crate::syscall::EFAULT);
                    }
                }
                _ => return Err(crate::syscall::EFAULT),
            }
            page = page.saturating_add(PAGE_SIZE_4K);
        }

        let mut off = 0usize;
        while off < src.len() {
            let cur_va = user_va + off;
            let (phys, _) = self.translate(cur_va).ok_or(crate::syscall::EFAULT)?;
            let chunk = core::cmp::min(src.len() - off, PAGE_SIZE_4K - (cur_va & (PAGE_SIZE_4K - 1)));
            let dst_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
            // SAFETY: All pages in [user_va ..= end_incl] were validated EL0-writable (and non-COW).
            unsafe {
                core::ptr::copy_nonoverlapping(src.as_ptr().add(off), dst_ptr, chunk);
            }
            off += chunk;
        }
        Ok(())
    }

    pub fn handle_cow_fault(&mut self, virt: usize) -> Result<(), MemoryError> {
        let _ = self.handle_cow_fault_resolve(virt)?;
        Ok(())
    }

    /// Resolves a CoW fault at `virt` if the page is currently marked `PTE_COW`, returning `Ok(phys)`.
    pub fn resolve_cow_if_needed(&mut self, virt: usize) -> Result<usize, MemoryError> {
        let page = virt & !(PAGE_SIZE_4K - 1);
        let Some((phys, flags)) = self.page_table.translate_4k(page) else {
            return Err(MemoryError::PermissionDenied);
        };
        if !flags.is_user() {
            return Err(MemoryError::PermissionDenied);
        }
        if flags.is_cow() {
            self.handle_cow_fault_resolve(page)?;
            let (new_phys, new_flags) = self
                .page_table
                .translate_4k(page)
                .ok_or(MemoryError::PermissionDenied)?;
            if !new_flags.is_writable() || new_flags.is_cow() {
                return Err(MemoryError::PermissionDenied);
            }
            return Ok(new_phys);
        }
        Ok(phys)
    }

    fn handle_cow_fault_resolve(&mut self, virt: usize) -> Result<CowResolution, MemoryError> {
        if let Some(max_frames) = self.quota_frames {
            if self.allocated_frames.len() + self.page_table_overhead_frames > max_frames {
                if let Some((phys, flags)) = self.page_table.translate_4k(virt & !(PAGE_SIZE_4K - 1)) {
                    if flags.is_cow()
                        && crate::mm::FRAME_ALLOCATOR
                            .lock_irqsave()
                            .refcount_4k(phys & !(PAGE_SIZE_4K - 1))
                            != 1
                    {
                        return Err(MemoryError::OutOfMemory);
                    }
                }
            }
        }
        let res = self.page_table.handle_cow_fault_4k_asid(virt, self.asid)?;
        if let CowResolution::Copied { old_phys, new_phys } = res {
            if let Some(slot) = self.allocated_frames.iter_mut().find(|p| **p == old_phys) {
                *slot = new_phys;
            } else {
                self.allocated_frames.push(new_phys);
            }
        }
        Ok(res)
    }

    /// Finds `pages` contiguous unmapped 4 KiB user virtual pages starting from `search_base`.
    pub fn find_free_user_range_from(
        &self,
        search_base: usize,
        pages: usize,
    ) -> Result<usize, MemoryError> {
        if pages == 0 || search_base < USER_SPACE_START || search_base % PAGE_SIZE_4K != 0 {
            return Err(MemoryError::PermissionDenied);
        }
        let size = pages.checked_mul(PAGE_SIZE_4K).ok_or(MemoryError::InvalidFrameAddress(0))?;
        let mut candidate = search_base;
        while let Some(end) = candidate.checked_add(size) {
            if end > USER_MMAP_LIMIT {
                break;
            }
            let mut collision = false;
            for i in 0..pages {
                let va = candidate + i * PAGE_SIZE_4K;
                if self.page_table.translate_4k(va).is_some() || is_reserved_kernel_low_vaddr(va) {
                    candidate = va + PAGE_SIZE_4K;
                    collision = true;
                    break;
                }
            }
            if !collision {
                return Ok(candidate);
            }
        }
        Err(MemoryError::OutOfMemory)
    }

    /// Maps zeroed private anonymous 4 KiB pages into user virtual memory (`SYS_MMAP`),
    /// rolling back completely on OOM or quota overflow without leaking frames or page tables.
    pub fn mmap_anonymous(
        &mut self,
        va_hint: usize,
        size: usize,
        mut flags: PageTableFlags,
    ) -> Result<usize, MemoryError> {
        if size == 0 || size % PAGE_SIZE_4K != 0 || size > MAX_USER_MMAP_BYTES {
            return Err(MemoryError::PermissionDenied);
        }
        // Defense-in-depth W^X enforcement inside VM layer
        if flags.is_writable() && (flags.0 & crate::mm::page_table::PTE_UXN) == 0 {
            return Err(MemoryError::PermissionDenied);
        }
        let pages = size / PAGE_SIZE_4K;
        let base_va = if va_hint == 0 {
            self.find_free_user_range_from(USER_MMAP_BASE, pages)?
        } else {
            if va_hint % PAGE_SIZE_4K != 0 || !is_valid_user_address(va_hint) {
                return Err(MemoryError::PermissionDenied);
            }
            let end_incl = va_hint.checked_add(size - 1).ok_or(MemoryError::PermissionDenied)?;
            if !is_valid_user_address(end_incl) || end_incl >= USER_MMAP_LIMIT {
                return Err(MemoryError::PermissionDenied);
            }
            for i in 0..pages {
                let va = va_hint + i * PAGE_SIZE_4K;
                if is_reserved_kernel_low_vaddr(va) || self.page_table.translate_4k(va).is_some() {
                    return Err(MemoryError::PermissionDenied);
                }
            }
            va_hint
        };

        if let Some(max_frames) = self.quota_frames {
            if self.allocated_frames.len() + self.page_table_overhead_frames + pages > max_frames {
                return Err(MemoryError::OutOfMemory);
            }
        }

        flags.0 |= PTE_PXN | PTE_NG;
        let mut mapped = Vec::with_capacity(pages);
        for i in 0..pages {
            let va = base_va + i * PAGE_SIZE_4K;
            let phys = {
                let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock_irqsave();
                match slab.allocate(PAGE_SIZE_4K) {
                    Ok(p) => p,
                    Err(e) => {
                        drop(slab);
                        for prev_va in mapped.drain(..) {
                            let _ = self.unmap_user(prev_va);
                            let _ = self.page_table.prune_empty_tables(prev_va);
                        }
                        return Err(e);
                    }
                }
            };
            let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
            // SAFETY: `phys` was just allocated as an exclusive 4 KiB page.
            unsafe {
                core::ptr::write_bytes(ptr, 0, PAGE_SIZE_4K);
            }
            if let Err(e) = self.map_user(va, phys, flags) {
                let mut slab = crate::mm::slab::SLAB_ALLOCATOR.lock_irqsave();
                let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
                drop(slab);
                for prev_va in mapped.drain(..) {
                    let _ = self.unmap_user(prev_va);
                    let _ = self.page_table.prune_empty_tables(prev_va);
                }
                return Err(e);
            }
            mapped.push(va);
        }

        Ok(base_va)
    }

    /// Unmaps `[virt .. virt + size)` user pages cleanly (TLB invalidate + prune before frame release).
    /// Returns any unowned shared frame addresses that were also unmapped so SHM refs can be released.
    pub fn munmap_range(&mut self, virt: usize, size: usize) -> Result<usize, MemoryError> {
        if size == 0 || virt % PAGE_SIZE_4K != 0 || size % PAGE_SIZE_4K != 0 {
            return Err(MemoryError::PermissionDenied);
        }
        let end_incl = virt.checked_add(size - 1).ok_or(MemoryError::PermissionDenied)?;
        if !is_valid_user_address(virt) || !is_valid_user_address(end_incl) {
            return Err(MemoryError::PermissionDenied);
        }
        let pages = size / PAGE_SIZE_4K;
        for i in 0..pages {
            let va = virt + i * PAGE_SIZE_4K;
            match self.page_table.translate_4k(va) {
                Some((_, f)) if f.is_user() => {}
                _ => return Err(MemoryError::InvalidFrameAddress(va)),
            }
        }
        for i in 0..pages {
            let va = virt + i * PAGE_SIZE_4K;
            self.unmap_user(va)?;
            let _ = self.page_table.prune_empty_tables(va);
        }
        Ok(pages)
    }

    /// Unmaps shared/borrowed user pages cleanly without touching private frames.
    pub fn unmap_user_shared_exact(&mut self, virt: usize, page_count: usize) -> usize {
        let mut unmapped = 0usize;
        for i in 0..page_count {
            let va = virt + i * PAGE_SIZE_4K;
            if is_valid_user_address(va) {
                if let Some((_, f)) = self.page_table.translate_4k(va) {
                    if f.is_user() && self.unmap_user(va).is_ok() {
                        let _ = self.page_table.prune_empty_tables(va);
                        unmapped += 1;
                    }
                }
            }
        }
        unmapped
    }

    /// Creates a Copy-on-Write child address space with its own allocated ASID and 4 KiB page tables.
    /// Writable private parent pages are downgraded cleanly via Break-Before-Make to `RO + PTE_COW`,
    /// shared backing 4 KiB subframes have their reference counts retained atomically, and any error
    /// rolls back the child address space cleanly with zero leaks.
    pub fn clone_cow(&mut self) -> Result<Self, MemoryError> {
        let mut child = Self::new_alloc_asid()?;
        child.quota_frames = self.quota_frames;
        let vaddrs = self.mapped_user_vaddrs.clone();

        for vaddr in vaddrs {
            let Some((phys_with_off, flags)) = self.page_table.translate_4k(vaddr) else {
                continue;
            };
            let phys = phys_with_off & !(PAGE_SIZE_4K - 1);

            if let Some(max_frames) = child.quota_frames {
                if child.allocated_frames.len() + child.page_table_overhead_frames >= max_frames {
                    child.destroy();
                    return Err(MemoryError::OutOfMemory);
                }
            }

            let target_flags = if flags.is_writable() {
                let cow = PageTableFlags(
                    (flags.0 & !(0b11 << 6)) | PTE_AP_RO_USER | PTE_COW | PTE_PXN | PTE_NG,
                );
                if let Err(e) = self.page_table.change_permission_4k(vaddr, cow, self.asid) {
                    child.destroy();
                    return Err(e);
                }
                cow
            } else {
                PageTableFlags(flags.0 | PTE_PXN | PTE_NG)
            };

            if let Err(e) = child.page_table.map_page_4k(vaddr, phys, target_flags) {
                child.destroy();
                return Err(e);
            }

            let rc = crate::mm::FRAME_ALLOCATOR.lock_irqsave().refcount_4k(phys);
            if rc > 0 {
                if let Err(e) = crate::mm::FRAME_ALLOCATOR.lock_irqsave().retain_4k(phys) {
                    let _ = child.page_table.unmap_page_4k_asid(vaddr, child.asid);
                    child.destroy();
                    return Err(e);
                }
                child.allocated_frames.push(phys);
            } else {
                child.shared_frames.push(phys);
            }
            child.mapped_user_vaddrs.push(vaddr);
        }

        Ok(child)
    }

    /// Returns the number of mapped 4 KiB user pages currently marked `PTE_COW`.
    pub fn cow_page_count(&self) -> usize {
        self.mapped_user_vaddrs
            .iter()
            .filter(|&&v| {
                self.page_table
                    .translate_4k(v)
                    .map(|(_, f)| f.is_cow())
                    .unwrap_or(false)
            })
            .count()
    }

    /// Returns the number of tracked mapped 4 KiB user pages.
    pub fn user_page_count(&self) -> usize {
        self.mapped_user_vaddrs.len()
    }

    pub fn asid(&self) -> u16 {
        self.asid
    }

    pub fn asid_generation(&self) -> u64 {
        self.asid_generation.load(Ordering::Acquire)
    }

    /// Attempts to mark and reclaim this address space ONLY if no CPU currently has it active.
    /// Returns `Err(PermissionDenied)` without mutating or freeing anything while active.
    pub fn try_retire_and_reclaim(&mut self) -> Result<(), MemoryError> {
        if self.is_currently_active() {
            return Err(MemoryError::PermissionDenied);
        }
        if self.lifecycle_state() == AddressSpaceState::Reclaimed {
            return Ok(());
        }
        self.destroy();
        Ok(())
    }

    /// Deactivates this address space on the current CPU if currently installed in `TTBR0_EL1`.
    pub fn deactivate_if_current(&self) {
        let cpu = current_cpu_id();
        if ACTIVE_UID_PER_CPU[cpu].load(Ordering::Acquire) == self.uid {
            deactivate_current_cpu_ttbr0();
            self.active_cpu_mask.fetch_and(!(1u64 << cpu), Ordering::AcqRel);
            let _ = self.lifecycle.compare_exchange(
                AddressSpaceState::Active as u8,
                AddressSpaceState::Inactive as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Enqueues this address space for deferred cleanup (`REAP_QUEUE`) or reclaims immediately if inactive.
    pub fn retire_deferred(&mut self) {
        if self.lifecycle_state() == AddressSpaceState::Reclaimed {
            return;
        }
        let mask = self.active_cpu_mask();
        let root_phys = self.page_table.root_address();
        let asid = self.asid;
        let is_bootstrap = self.is_bootstrap;
        if root_phys == 0 && asid == 0 {
            self.lifecycle.store(AddressSpaceState::Reclaimed as u8, Ordering::Release);
            return;
        }

        // Prevent duplicate reclamation and mark Retired
        self.lifecycle.store(AddressSpaceState::Retired as u8, Ordering::Release);
        self.page_table = PageTableManager4K::from_root(0);
        self.asid = 0;
        self.shared_frames.clear();
        self.mapped_user_vaddrs.clear();
        let frames = core::mem::take(&mut self.allocated_frames);

        if mask == 0 {
            reclaim_resources_raw(root_phys, asid, is_bootstrap, 0, frames);
            self.lifecycle.store(AddressSpaceState::Reclaimed as u8, Ordering::Release);
        } else {
            REAP_QUEUE.lock_irqsave().push(ReapEntry {
                uid: self.uid,
                root_phys,
                asid,
                is_bootstrap,
                active_cpu_mask: mask,
                allocated_frames: frames,
            });
        }
    }

    /// Explicitly switches away from current CPU if still active, invalidates TLB,
    /// tears down page tables FIRST, then frees private frames and ASID safely.
    pub fn destroy(&mut self) {
        if self.lifecycle_state() == AddressSpaceState::Reclaimed {
            return;
        }
        // Switch current CPU away BEFORE invalidating or freeing live root table!
        self.deactivate_if_current();

        let remaining_mask = self.active_cpu_mask();
        if remaining_mask != 0 {
            // Remote CPUs still hold this address space in future SMP: defer via REAP_QUEUE
            self.retire_deferred();
            return;
        }

        let root_phys = self.page_table.root_address();
        let asid = self.asid;
        let is_bootstrap = self.is_bootstrap;
        self.lifecycle.store(AddressSpaceState::Retired as u8, Ordering::Release);
        self.page_table = PageTableManager4K::from_root(0);
        self.asid = 0;
        self.shared_frames.clear();
        self.mapped_user_vaddrs.clear();
        let frames = core::mem::take(&mut self.allocated_frames);

        reclaim_resources_raw(root_phys, asid, is_bootstrap, 0, frames);
        self.lifecycle.store(AddressSpaceState::Reclaimed as u8, Ordering::Release);
    }

    pub fn root_table_address(&self) -> usize {
        self.page_table.root_address()
    }

    pub fn page_table_mut(&mut self) -> &mut PageTableManager4K {
        &mut self.page_table
    }

    /// Activates this address space into `TTBR0_EL1` with hardware ASID binding.
    /// Rejects retired or reclaimed address spaces.
    pub fn activate(&self) {
        let state = AddressSpaceState::from_u8(self.lifecycle.load(Ordering::Acquire));
        if matches!(state, AddressSpaceState::Retired | AddressSpaceState::Reclaimed) {
            return;
        }
        let cpu = current_cpu_id();
        self.active_cpu_mask.fetch_or(1u64 << cpu, Ordering::AcqRel);
        self.lifecycle.store(AddressSpaceState::Active as u8, Ordering::Release);
        ACTIVE_UID_PER_CPU[cpu].store(self.uid, Ordering::Release);
        ACTIVE_ROOT_PER_CPU[cpu].store(self.root_table_address(), Ordering::Release);

        let (asid_val, cur_gen) = {
            let guard = crate::mm::asid::ASID_ALLOCATOR.lock();
            let v = if guard.is_16bit() {
                self.asid & 0xFFFF
            } else {
                self.asid & 0x00FF
            };
            (v, guard.generation())
        };
        if !self.is_bootstrap && self.asid != 0 {
            self.asid_generation.store(cur_gen, Ordering::Release);
        }
        let ttbr0 = ((asid_val as u64) << 48) | (self.root_table_address() as u64);
        #[cfg(not(test))]
        // SAFETY: Captures initial boot identity root on first switch & installs active 4KB root into `TTBR0_EL1`.
        unsafe {
            if BOOTSTRAP_TTBR0_ROOT.load(Ordering::Acquire) == 0 {
                let prev_ttbr0: u64;
                asm!("mrs {}, ttbr0_el1", out(reg) prev_ttbr0, options(nomem, nostack));
                let prev_root = (prev_ttbr0 & 0x0000_FFFF_FFFF_F000) as usize;
                if prev_root != 0 {
                    let _ = BOOTSTRAP_TTBR0_ROOT.compare_exchange(
                        0,
                        prev_root,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                }
            }
            asm!(
                "dsb ishst",
                "msr ttbr0_el1, {}",
                "isb",
                in(reg) ttbr0,
                options(nostack)
            );
        }
        #[cfg(test)]
        let _ = ttbr0;
    }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        // Non-destructive Drop: never free live tables if still active on a CPU — push to REAP_QUEUE!
        if self.lifecycle_state() != AddressSpaceState::Reclaimed {
            self.retire_deferred();
        }
    }
}

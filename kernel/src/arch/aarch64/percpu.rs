//! Per-CPU Control Blocks (`TPIDR_EL1`), Secondary Stacks, and Boot Parameters
//! Provides lock-free O(1) current-CPU lookup in EL1, IRQ handlers, spinlocks, and syscalls.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use crate::smp::core::MAX_CPUS;
use crate::task::process::KernelContext;

pub const SECONDARY_STACK_SIZE: usize = 128 * 1024;
const PHYS_DIRECT_MAP: usize = 0xFFFF_8000_0000_0000;

/// Secondary core kernel stack storage (16-byte aligned, static BSS).
#[repr(C, align(16))]
pub struct AlignedCpuStack {
    pub bytes: [u8; SECONDARY_STACK_SIZE],
}

impl AlignedCpuStack {
    pub const fn zeroed() -> Self {
        Self {
            bytes: [0u8; SECONDARY_STACK_SIZE],
        }
    }
}

/// Static per-CPU kernel stacks for secondary CPUs (`1..MAX_CPUS`).
pub static mut SECONDARY_STACKS: [AlignedCpuStack; MAX_CPUS] =
    [const { AlignedCpuStack::zeroed() }; MAX_CPUS];

/// Fixed 64-byte assembly boot block consumed by `_secondary_start` in `boot.s` (`cpu_id * 64`).
#[repr(C, align(64))]
#[derive(Clone, Copy)]
pub struct SecondaryBootBlock {
    pub stack_top_phys: u64,   // +0
    pub stack_top_virt: u64,   // +8
    pub kernel_root_phys: u64, // +16 (TTBR1_EL1)
    pub boot_ttbr0_phys: u64,  // +24 (TTBR0_EL1)
    pub mair_el1: u64,         // +32
    pub tcr_el1: u64,          // +40
    pub entry_virt: u64,       // +48 (PHYS_DIRECT_MAP + secondary_cpu_main)
    pub percpu_virt: u64,      // +56 (TPIDR_EL1 target)
}

const _: () = {
    assert!(core::mem::size_of::<SecondaryBootBlock>() == 64);
    assert!(core::mem::offset_of!(SecondaryBootBlock, stack_top_phys) == 0);
    assert!(core::mem::offset_of!(SecondaryBootBlock, stack_top_virt) == 8);
    assert!(core::mem::offset_of!(SecondaryBootBlock, kernel_root_phys) == 16);
    assert!(core::mem::offset_of!(SecondaryBootBlock, boot_ttbr0_phys) == 24);
    assert!(core::mem::offset_of!(SecondaryBootBlock, mair_el1) == 32);
    assert!(core::mem::offset_of!(SecondaryBootBlock, tcr_el1) == 40);
    assert!(core::mem::offset_of!(SecondaryBootBlock, entry_virt) == 48);
    assert!(core::mem::offset_of!(SecondaryBootBlock, percpu_virt) == 56);
};

impl SecondaryBootBlock {
    pub const fn empty() -> Self {
        Self {
            stack_top_phys: 0,
            stack_top_virt: 0,
            kernel_root_phys: 0,
            boot_ttbr0_phys: 0,
            mair_el1: 0,
            tcr_el1: 0,
            entry_virt: 0,
            percpu_virt: 0,
        }
    }
}

#[no_mangle]
pub static mut SECONDARY_BOOT_PARAMS: [SecondaryBootBlock; MAX_CPUS] =
    [const { SecondaryBootBlock::empty() }; MAX_CPUS];

/// Architecturally isolated per-CPU runtime state referenced via `TPIDR_EL1`.
#[repr(C, align(64))]
pub struct PerCpu {
    pub cpu_id: usize,
    pub mpidr: u64,
    pub kernel_stack_top: usize,
    pub local_ticks: AtomicU64,
    pub ipi_resched_count: AtomicU64,
    pub ipi_tlb_count: AtomicU64,
    pub ipi_fn_count: AtomicU64,
    pub ipi_halt_count: AtomicU64,
    pub irq_nesting: AtomicU32,
    pub online: AtomicBool,
    pub kctx: KernelContext,
}

impl PerCpu {
    pub const fn new(cpu_id: usize) -> Self {
        Self {
            cpu_id,
            mpidr: 0,
            kernel_stack_top: 0,
            local_ticks: AtomicU64::new(0),
            ipi_resched_count: AtomicU64::new(0),
            ipi_tlb_count: AtomicU64::new(0),
            ipi_fn_count: AtomicU64::new(0),
            ipi_halt_count: AtomicU64::new(0),
            irq_nesting: AtomicU32::new(0),
            online: AtomicBool::new(false),
            kctx: KernelContext {
                x19: 0,
                x20: 0,
                x21: 0,
                x22: 0,
                x23: 0,
                x24: 0,
                x25: 0,
                x26: 0,
                x27: 0,
                x28: 0,
                x29: 0,
                x30: 0,
                sp: 0,
                _pad: [0; 3],
            },
        }
    }
}

pub static mut PER_CPU_DATA: [PerCpu; MAX_CPUS] = [
    PerCpu::new(0),
    PerCpu::new(1),
    PerCpu::new(2),
    PerCpu::new(3),
    PerCpu::new(4),
    PerCpu::new(5),
    PerCpu::new(6),
    PerCpu::new(7),
];

/// Computes the canonical higher-half VA for a physical/linker kernel symbol address.
#[inline]
pub fn higher_half_addr(addr: usize) -> usize {
    if addr >= PHYS_DIRECT_MAP {
        addr
    } else {
        PHYS_DIRECT_MAP + addr
    }
}

/// Initializes a `PerCpu` control block and optionally installs `TPIDR_EL1` on the calling core.
pub fn init_percpu(cpu_id: usize, mpidr: u64, stack_top_virt: usize, set_tpidr_now: bool) -> usize {
    if cpu_id >= MAX_CPUS {
        return 0;
    }
    let ptr_virt = higher_half_addr(unsafe { core::ptr::addr_of_mut!(PER_CPU_DATA[cpu_id]) } as usize);
    // SAFETY: Each slot is initialized before that CPU goes online; core 0 writes before CPU_ON.
    unsafe {
        let p = &mut *(ptr_virt as *mut PerCpu);
        p.cpu_id = cpu_id;
        p.mpidr = mpidr;
        p.kernel_stack_top = stack_top_virt;
        p.online.store(true, Ordering::Release);
    }
    if set_tpidr_now {
        set_current_tpidr(ptr_virt);
    }
    ptr_virt
}

/// Installs `TPIDR_EL1` on the executing AArch64 core.
#[inline(always)]
pub fn set_current_tpidr(percpu_virt: usize) {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        core::arch::asm!(
            "msr tpidr_el1, {}",
            "isb",
            in(reg) percpu_virt as u64,
            options(nomem, nostack)
        );
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    let _ = percpu_virt;
}

/// Reads current logical CPU ID via `TPIDR_EL1`. Returns `0` safely prior to `init_percpu`.
#[inline(always)]
pub fn current_cpu_id() -> usize {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        let tpidr: usize;
        core::arch::asm!("mrs {}, tpidr_el1", out(reg) tpidr, options(nomem, nostack));
        if tpidr >= PHYS_DIRECT_MAP {
            let id = (*(tpidr as *const PerCpu)).cpu_id;
            if id < MAX_CPUS {
                return id;
            }
        }
        0
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    {
        0
    }
}

/// Returns mutable pointer to executing CPU's `KernelContext` slot (`kernel_call_user`).
#[inline]
pub fn current_kctx_ptr() -> *mut KernelContext {
    let cpu = current_cpu_id();
    let base = crate::mm::page_table::phys_to_kernel_ptr::<PerCpu>(
        unsafe { core::ptr::addr_of_mut!(PER_CPU_DATA[cpu]) } as usize,
    );
    // SAFETY: Caller only reads/writes current CPU's own KernelContext slot.
    unsafe { core::ptr::addr_of_mut!((*base).kctx) }
}

/// Returns shared reference to a CPU's `PerCpu` block safe both before and after MMU activation.
#[inline]
pub fn get_percpu(cpu_id: usize) -> Option<&'static PerCpu> {
    if cpu_id >= MAX_CPUS {
        return None;
    }
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<PerCpu>(
        unsafe { core::ptr::addr_of!(PER_CPU_DATA[cpu_id]) } as usize,
    );
    // SAFETY: Static `'static` array slot valid before MMU (identity) and after MMU (higher-half).
    Some(unsafe { &*ptr })
}

#[inline]
pub fn record_local_tick(cpu_id: usize) {
    if let Some(p) = get_percpu(cpu_id) {
        p.local_ticks.fetch_add(1, Ordering::Relaxed);
    }
}

#[inline]
pub fn local_ticks_for(cpu_id: usize) -> u64 {
    get_percpu(cpu_id).map_or(0, |p| p.local_ticks.load(Ordering::Relaxed))
}

#[inline]
pub fn secondary_stack_bounds(cpu_id: usize) -> (usize, usize) {
    if cpu_id >= MAX_CPUS {
        return (0, 0);
    }
    // SAFETY: Static BSS array address calculation only; no dereference.
    let base = unsafe { core::ptr::addr_of!(SECONDARY_STACKS[cpu_id]) as usize };
    let top_phys = (base + SECONDARY_STACK_SIZE) & !15usize;
    let phys = if top_phys >= PHYS_DIRECT_MAP {
        top_phys - PHYS_DIRECT_MAP
    } else {
        top_phys
    };
    let virt = PHYS_DIRECT_MAP + phys;
    (phys, virt)
}

/// Cleans D-cache lines covering `[addr .. addr + len)` to Point of Coherency (`dc cvac` + `dsb sy`)
/// so uncached secondary cores waking via PSCI observe Core 0's writes cleanly on physical silicon.
#[cfg(all(not(test), target_arch = "aarch64"))]
pub fn clean_dcache_range_poc(addr: usize, len: usize) {
    if len == 0 {
        return;
    }
    let start = addr & !63usize;
    let end = (addr + len + 63) & !63usize;
    let mut cur = start;
    unsafe {
        while cur < end {
            core::arch::asm!("dc cvac, {}", in(reg) cur as u64, options(nostack));
            cur += 64;
        }
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }
}

#[cfg(any(test, not(target_arch = "aarch64")))]
pub fn clean_dcache_range_poc(_addr: usize, _len: usize) {}

//! Ind OS Symmetric Multi-Processing (SMP) Manager
//! Real DTB topology discovery, PSCI secondary bring-up, lock-free hardware SGI IPIs,
//! and per-CPU scheduling queues across up to 8 ARM64 cores.

pub mod core;
pub mod ipi;
pub mod runqueue;

use ::core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
pub use core::{CpuClusterKind, CpuDescriptor, CpuId, CpuManager, CpuState, MAX_CPUS};
pub use ipi::{IpiBroker, IpiKind, IpiMessage};
pub use runqueue::{AffinityMask, PerCpuRunQueue, ScheduledTask};

use crate::sync::{LockRank, Spinlock};

/// Global SMP CPU Topology & State Manager (ranked, IRQ-safe).
pub static CPU_MANAGER: Spinlock<CpuManager> =
    Spinlock::new_ranked(CpuManager::new(), LockRank::Unranked, true);

/// Global Inter-Processor Interrupt (IPI) Broker.
pub static IPI_BROKER: Spinlock<IpiBroker> =
    Spinlock::new_ranked(IpiBroker::new(), LockRank::Unranked, true);

/// Global Per-CPU Run Queues (Decentralized scheduling queues INV-SMP-002).
pub static PER_CPU_QUEUES: Spinlock<[PerCpuRunQueue; MAX_CPUS]> = Spinlock::new([
    PerCpuRunQueue::new(0),
    PerCpuRunQueue::new(1),
    PerCpuRunQueue::new(2),
    PerCpuRunQueue::new(3),
    PerCpuRunQueue::new(4),
    PerCpuRunQueue::new(5),
    PerCpuRunQueue::new(6),
    PerCpuRunQueue::new(7),
]);

// Lock-free SMP coordination mirrors (safe from IRQ, TLBI, and allocator contexts)
static HW_ONLINE_MASK: AtomicU8 = AtomicU8::new(1);
static HW_DISCOVERED_COUNT: AtomicUsize = AtomicUsize::new(1);
static HW_CPU_MPIDRS: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
static HW_SECONDARY_ACK: [AtomicU8; MAX_CPUS] = [const { AtomicU8::new(0) }; MAX_CPUS];
static HW_SECONDARY_MIDR: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
static HW_SECONDARY_REVIDR: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
static SMP_SCHED_ACTIVE: AtomicBool = AtomicBool::new(false);

#[inline]
pub fn hw_online_cpu_mask() -> u8 {
    HW_ONLINE_MASK.load(Ordering::Acquire)
}

#[inline]
pub fn hw_online_cpu_count() -> usize {
    hw_online_cpu_mask().count_ones() as usize
}

#[inline]
pub fn hw_discovered_cpu_count() -> usize {
    HW_DISCOVERED_COUNT.load(Ordering::Acquire)
}

#[inline]
pub fn is_hw_cpu_online(cpu_id: CpuId) -> bool {
    let idx = cpu_id as usize;
    idx < MAX_CPUS && (hw_online_cpu_mask() & (1u8 << idx)) != 0
}

#[inline]
pub fn hw_cpu_mpidr(cpu_id: CpuId) -> u64 {
    let idx = cpu_id as usize;
    if idx < MAX_CPUS {
        HW_CPU_MPIDRS[idx].load(Ordering::Acquire)
    } else {
        0
    }
}

#[inline]
pub fn mark_hw_cpu_offline_lockfree(cpu_id: usize) {
    if cpu_id < MAX_CPUS && cpu_id != 0 {
        HW_ONLINE_MASK.fetch_and(!(1u8 << cpu_id), Ordering::AcqRel);
    }
}

#[inline]
pub fn is_smp_sched_active() -> bool {
    SMP_SCHED_ACTIVE.load(Ordering::Acquire)
}

#[inline]
pub fn set_smp_sched_active(active: bool) {
    SMP_SCHED_ACTIVE.store(active, Ordering::Release);
}

#[cfg(not(test))]
extern "C" {
    static __stack_top: u8;
    static __vector_table: u8;
    fn _secondary_start();
}

/// Summary of real hardware SMP initialization returned to boot / diagnostics.
#[derive(Clone, Copy, Debug)]
pub struct HardwareSmpSummary {
    pub discovered_cpus: usize,
    pub online_cpus: usize,
    pub failed_cpus: usize,
    pub online_mask: u8,
    pub available_mask: u8,
    pub psci_conduit: &'static str,
    pub psci_version: (u16, u16),
}

/// Discovers hardware CPU topology + PSCI firmware from the live DTB and brings all enabled
/// secondary CPUs online using real PSCI `CPU_ON`, independent stacks, MMU, GIC, and Generic Timer.
#[cfg(not(test))]
pub fn initialize_hardware_smp(kernel_root_phys: usize) -> HardwareSmpSummary {
    use crate::arch::aarch64::{percpu, psci, CpuFeatures};

    let is_hanoip = env!("INDK_PLATFORM") == "hanoip";
    let boot_features = CpuFeatures::probe();
    let boot_mpidr = boot_features.mpidr_raw;

    let boot_stack_virt = percpu::higher_half_addr(unsafe { &__stack_top as *const u8 as usize });
    percpu::init_percpu(0, boot_mpidr, boot_stack_virt, true);
    HW_CPU_MPIDRS[0].store(boot_mpidr, Ordering::Release);
    HW_ONLINE_MASK.store(1, Ordering::Release);

    let (dtb_inv, psci_info) = {
        let hw = crate::mm::HARDWARE_INVENTORY.lock_irqsave();
        (hw.dtb, hw.dtb.psci)
    };

    let conduit = psci::resolve_conduit(&psci_info, is_hanoip);
    let psci_ver = psci::query_version(conduit, &psci_info).unwrap_or((0, 0));
    let packed_ver = ((psci_ver.0 as u32) << 16) | (psci_ver.1 as u32);

    CPU_MANAGER.lock_irqsave().init_from_dtb_topology(
        &dtb_inv,
        boot_mpidr,
        conduit.as_u8(),
        packed_ver,
        boot_features,
    );

    let (discovered, avail_mask) = {
        let cm = CPU_MANAGER.lock_irqsave();
        for id in 0..cm.discovered_count.min(MAX_CPUS) {
            HW_CPU_MPIDRS[id].store(cm.cpus[id].mpidr, Ordering::Release);
        }
        (cm.discovered_count, cm.available_cpu_mask())
    };
    HW_DISCOVERED_COUNT.store(discovered.max(1), Ordering::Release);

    // Capture live Core-0 hardware translation & attribute registers for secondary cores.
    let (mair_el1, tcr_el1, boot_ttbr0): (u64, u64, u64) = unsafe {
        let mut m: u64;
        let mut t: u64;
        let mut tt0: u64;
        ::core::arch::asm!("mrs {}, mair_el1", out(reg) m, options(nomem, nostack));
        ::core::arch::asm!("mrs {}, tcr_el1", out(reg) t, options(nomem, nostack));
        ::core::arch::asm!("mrs {}, ttbr0_el1", out(reg) tt0, options(nomem, nostack));
        (m, t, tt0 & 0x0000_FFFF_FFFF_F000)
    };

    let entry_fn_phys = (secondary_cpu_main as *const () as usize) & !0xFFFF_8000_0000_0000usize;
    let entry_virt = percpu::higher_half_addr(entry_fn_phys) as u64;
    let sec_entry_phys = ((_secondary_start as *const () as usize) & !0xFFFF_8000_0000_0000usize) as u64;

    let mut failed = 0usize;

    for id in 1..discovered.min(MAX_CPUS) {
        let (state, target_mpidr, psci_ok) = {
            let cm = CPU_MANAGER.lock_irqsave();
            (cm.cpus[id].state, cm.cpus[id].mpidr, cm.cpus[id].psci_enabled)
        };
        if state == CpuState::Offline || !psci_ok {
            continue;
        }

        let _ = CPU_MANAGER.lock_irqsave().mark_starting(id as u8);
        HW_SECONDARY_ACK[id].store(0, Ordering::Release);

        let (st_phys, st_virt) = percpu::secondary_stack_bounds(id);
        let pcpu_virt = percpu::init_percpu(id, target_mpidr, st_virt, false) as u64;

        unsafe {
            let blk = percpu::SecondaryBootBlock {
                stack_top_phys: st_phys as u64,
                stack_top_virt: st_virt as u64,
                kernel_root_phys: kernel_root_phys as u64,
                boot_ttbr0_phys: boot_ttbr0,
                mair_el1,
                tcr_el1,
                entry_virt,
                percpu_virt: pcpu_virt,
            };
            let params_virt =
                percpu::higher_half_addr(::core::ptr::addr_of_mut!(percpu::SECONDARY_BOOT_PARAMS[id]) as usize);
            *(params_virt as *mut percpu::SecondaryBootBlock) = blk;
            percpu::clean_dcache_range_poc(params_virt, ::core::mem::size_of::<percpu::SecondaryBootBlock>());
            percpu::clean_dcache_range_poc(pcpu_virt as usize, ::core::mem::size_of::<percpu::PerCpu>());
            ::core::arch::asm!("dsb sy", "isb", options(nostack));
        }

        let rc = psci::cpu_on(conduit, &psci_info, target_mpidr, sec_entry_phys, id as u64);
        if rc != psci::PSCI_RET_SUCCESS && rc != psci::PSCI_RET_ALREADY_ON {
            CPU_MANAGER.lock_irqsave().mark_failed(id as u8, rc);
            failed += 1;
            continue;
        }

        // Wait bounded window (~150 ms) for secondary core to reach `secondary_cpu_main`
        let freq = crate::drivers::timer::read_frequency();
        let t0 = crate::drivers::timer::read_count();
        let deadline = if freq >= 1000 { (freq / 1000) * 150 } else { 0 };
        let mut online_now = false;
        for spin in 0..8_000_000usize {
            if HW_SECONDARY_ACK[id].load(Ordering::Acquire) != 0 {
                online_now = true;
                break;
            }
            if (spin & 0x3FF) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
                if deadline > 0 && crate::drivers::timer::read_count().wrapping_sub(t0) >= deadline {
                    break;
                }
            }
            ::core::hint::spin_loop();
        }

        if online_now {
            let mut feat = boot_features;
            feat.mpidr_raw = HW_CPU_MPIDRS[id].load(Ordering::Acquire);
            feat.mpidr_aff0 = (feat.mpidr_raw & 0xFF) as u8;
            feat.mpidr_aff1 = ((feat.mpidr_raw >> 8) & 0xFF) as u8;
            feat.mpidr_mt = (feat.mpidr_raw & (1 << 24)) != 0;
            feat.midr_raw = HW_SECONDARY_MIDR[id].load(Ordering::Acquire);
            feat.revidr_raw = HW_SECONDARY_REVIDR[id].load(Ordering::Acquire);
            feat.implementer = ((feat.midr_raw >> 24) & 0xFF) as u8;
            feat.variant = ((feat.midr_raw >> 20) & 0x0F) as u8;
            feat.part_number = ((feat.midr_raw >> 4) & 0xFFF) as u16;
            feat.revision = (feat.midr_raw & 0x0F) as u8;
            feat.decoded_implementer = crate::arch::aarch64::cpu::CpuImplementer::from_raw(feat.implementer);
            feat.decoded_part = crate::arch::aarch64::cpu::CpuPart::from_raw(feat.implementer, feat.part_number);
            let _ = CPU_MANAGER.lock_irqsave().mark_hw_online(id as u8, feat.mpidr_raw, feat);
        } else {
            CPU_MANAGER.lock_irqsave().mark_failed(id as u8, psci::PSCI_RET_INTERNAL_FAILURE);
            failed += 1;
        }
    }

    let (online_cnt, online_m) = {
        let cm = CPU_MANAGER.lock_irqsave();
        (cm.online_count, cm.online_cpu_mask())
    };
    set_smp_sched_active(online_cnt > 1);

    HardwareSmpSummary {
        discovered_cpus: discovered,
        online_cpus: online_cnt,
        failed_cpus: failed,
        online_mask: online_m,
        available_mask: avail_mask,
        psci_conduit: conduit.label(),
        psci_version: psci_ver,
    }
}

/// Secondary CPU Rust entry reached in higher-half (`TTBR1_EL1`) with its own stack and `TPIDR_EL1`.
#[cfg(not(test))]
#[no_mangle]
pub extern "C" fn secondary_cpu_main(cpu_id: usize) -> ! {
    use crate::arch::aarch64::{percpu, CpuFeatures};

    // Switch VBAR_EL1 to higher-half canonical vector table before unmasking any interrupts.
    unsafe {
        let vec_virt = percpu::higher_half_addr(&__vector_table as *const u8 as usize);
        ::core::arch::asm!("msr vbar_el1, {}", "isb", in(reg) vec_virt as u64, options(nomem, nostack));
    }

    let feat = CpuFeatures::probe();
    let _ = feat.validate_dual_granule_support();

    if cpu_id < MAX_CPUS {
        HW_CPU_MPIDRS[cpu_id].store(feat.mpidr_raw, Ordering::Release);
        HW_SECONDARY_MIDR[cpu_id].store(feat.midr_raw, Ordering::Release);
        HW_SECONDARY_REVIDR[cpu_id].store(feat.revidr_raw, Ordering::Release);
    }

    // Initialize this core's local interrupt controller interface + SGI 0..3 + PPI 30
    if crate::drivers::gicv3::is_gicv3_dtb_mode() || env!("INDK_PLATFORM") == "hanoip" {
        let t_irq = crate::drivers::gicv3::active_timer_irq();
        let _ = crate::drivers::gicv3::init_secondary_gicv3_cpu(cpu_id, feat.mpidr_raw, t_irq);
    } else {
        crate::drivers::gicv2::init_secondary_gicv2_cpu(crate::drivers::timer::TIMER_IRQ);
    }

    // Start local physical timer for this CPU's preemptive scheduling & local ticks
    crate::drivers::timer::init_timer(crate::drivers::timer::DEFAULT_TICK_HZ);

    // Publish hardware online bit + acknowledgment before unmasking interrupts
    if cpu_id < MAX_CPUS {
        HW_ONLINE_MASK.fetch_or(1u8 << cpu_id, Ordering::AcqRel);
        HW_SECONDARY_ACK[cpu_id].store(1, Ordering::Release);
    }
    unsafe {
        ::core::arch::asm!("dsb sy", "sev", options(nostack));
    }

    // Unmask IRQs on this secondary core
    crate::interrupts::enable_interrupts();

    crate::task::secondary_cpu_idle_loop(cpu_id);
}

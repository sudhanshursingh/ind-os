//! Inter-Processor Interrupt (IPI) Broker & Hardware GIC SGI Dispatcher
//! Compliant with Bible §8.10 (SP-28), INDOS-SPEC-SMP-01, INV-SMP-003, and M6 Hardware SMP.

use core::sync::atomic::{AtomicU64, Ordering};
use crate::smp::core::{CpuId, MAX_CPUS};

/// Standardized Ind OS Inter-Processor Interrupt (IPI) Vector Kinds (mapped to GIC SGIs 0..3)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum IpiKind {
    Reschedule = 0,
    TlbFlush = 1,
    FunctionCall = 2,
    Halt = 3,
}

impl IpiKind {
    #[inline]
    pub const fn from_sgi(sgi: u32) -> Option<Self> {
        match sgi {
            0 => Some(Self::Reschedule),
            1 => Some(Self::TlbFlush),
            2 => Some(Self::FunctionCall),
            3 => Some(Self::Halt),
            _ => None,
        }
    }
}

/// Hardware IPI Payload Message
#[derive(Clone, Copy, Debug)]
pub struct IpiMessage {
    pub kind: IpiKind,
    pub source_cpu: CpuId,
    pub target_cpu: CpuId,
    pub arg: u64,
}

/// Lock-free hardware SGI IPI telemetry & cross-core synchronization channels
pub static HW_SGI_TX_COUNTS: [[AtomicU64; 4]; MAX_CPUS] =
    [const { [const { AtomicU64::new(0) }; 4] }; MAX_CPUS];
pub static HW_SGI_RX_COUNTS: [[AtomicU64; 4]; MAX_CPUS] =
    [const { [const { AtomicU64::new(0) }; 4] }; MAX_CPUS];
pub static HW_IPI_LAST_SOURCE: [[AtomicU64; 4]; MAX_CPUS] =
    [const { [const { AtomicU64::new(0) }; 4] }; MAX_CPUS];
pub static HW_IPI_LAST_ARG: [[AtomicU64; 4]; MAX_CPUS] =
    [const { [const { AtomicU64::new(0) }; 4] }; MAX_CPUS];
pub static HW_IPI_ACK_SEQ: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];

/// Sends a real hardware GIC SGI (`0..=3`) to `target_cpu`, returning expected target ACK sequence.
pub fn send_hw_ipi(
    source_cpu: CpuId,
    target_cpu: CpuId,
    kind: IpiKind,
    arg: u64,
) -> Result<u64, &'static str> {
    let tgt = target_cpu as usize;
    let sgi = kind as usize;
    if tgt >= MAX_CPUS || sgi >= 4 {
        return Err("EINVAL: Invalid target CPU or IPI kind");
    }
    if !crate::smp::is_hw_cpu_online(target_cpu) {
        return Err("ENODEV: Target CPU not hardware-online");
    }
    let mpidr = crate::smp::hw_cpu_mpidr(target_cpu);
    let expected_ack = HW_IPI_ACK_SEQ[tgt].load(Ordering::Acquire).wrapping_add(1);

    HW_IPI_LAST_SOURCE[tgt][sgi].store(source_cpu as u64, Ordering::Release);
    HW_IPI_LAST_ARG[tgt][sgi].store(arg, Ordering::Release);
    HW_SGI_TX_COUNTS[tgt][sgi].fetch_add(1, Ordering::AcqRel);

    #[cfg(not(test))]
    {
        if crate::drivers::gicv3::is_gicv3_dtb_mode() || env!("INDK_PLATFORM") == "hanoip" {
            crate::drivers::gicv3::send_sgi_to_mpidr(mpidr, sgi as u32);
        } else {
            crate::drivers::gicv2::send_sgi_lockfree(1u8 << tgt, sgi as u32);
        }
    }
    #[cfg(test)]
    let _ = mpidr;

    Ok(expected_ack)
}

/// Non-blocking reschedule poke to `target_cpu` if online (best-effort lock-free SGI 0).
#[inline]
pub fn send_hw_reschedule_ipi(source_cpu: CpuId, target_cpu: CpuId) {
    if target_cpu != source_cpu && crate::smp::is_hw_cpu_online(target_cpu) {
        let _ = send_hw_ipi(source_cpu, target_cpu, IpiKind::Reschedule, 0);
    }
}

/// Hardware SGI interrupt service entry called from `handle_irq_dispatch` on target CPU.
/// Completely lock-free: never acquires `SCHEDULER` or allocator spinlocks inside SGI IRQ context.
pub fn handle_hw_sgi_irq(cpu_id: usize, sgi_id: u32) -> bool {
    let Some(kind) = IpiKind::from_sgi(sgi_id) else {
        return false;
    };
    if cpu_id >= MAX_CPUS {
        return false;
    }

    let sgi_idx = sgi_id as usize;
    let arg = HW_IPI_LAST_ARG[cpu_id][sgi_idx].load(Ordering::Acquire);
    HW_SGI_RX_COUNTS[cpu_id][sgi_idx].fetch_add(1, Ordering::AcqRel);

    #[cfg(not(test))]
    if let Some(pcpu) = crate::arch::aarch64::percpu::get_percpu(cpu_id) {
        match kind {
            IpiKind::Reschedule => {
                pcpu.ipi_resched_count.fetch_add(1, Ordering::Relaxed);
            }
            IpiKind::TlbFlush => {
                pcpu.ipi_tlb_count.fetch_add(1, Ordering::Relaxed);
            }
            IpiKind::FunctionCall => {
                pcpu.ipi_fn_count.fetch_add(1, Ordering::Relaxed);
            }
            IpiKind::Halt => {
                pcpu.ipi_halt_count.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    match kind {
        IpiKind::TlbFlush => {
            if !crate::mm::tlb::service_pending_local_shootdown(cpu_id) {
                let asid = arg as u16;
                if asid != 0 {
                    crate::arch::aarch64::cpu::local_tlbi_asid(asid);
                } else {
                    crate::arch::aarch64::cpu::local_tlbi_all();
                }
            }
        }
        IpiKind::Reschedule => {
            // Wakeup from `wfi` already occurs upon interrupt arrival; return immediately.
        }
        IpiKind::FunctionCall => {
            #[cfg(all(not(test), target_arch = "aarch64"))]
            unsafe {
                core::arch::asm!("dsb ish", "isb", options(nostack));
            }
            // Support remote hardware ping-back verification (`0xBEEF_00xx` where low byte = reply CPU)
            if (arg & 0xFFFF_FF00) == 0xBEEF_0000 {
                let reply_cpu = (arg & 0xFF) as u8;
                send_hw_reschedule_ipi(cpu_id as u8, reply_cpu);
            }
        }
        IpiKind::Halt => {
            crate::smp::mark_hw_cpu_offline_lockfree(cpu_id);
        }
    }

    HW_IPI_ACK_SEQ[cpu_id].fetch_add(1, Ordering::Release);
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        core::arch::asm!("dsb sy", "sev", options(nostack));
    }
    true
}

/// Spins with bounded timeout until `target_cpu` increments `HW_IPI_ACK_SEQ` >= `expected_ack`.
/// Services any pending local shootdowns on the caller while waiting to guarantee forward progress.
pub fn wait_hw_ipi_ack(target_cpu: CpuId, expected_ack: u64, max_spins: usize) -> bool {
    let tgt = target_cpu as usize;
    if tgt >= MAX_CPUS {
        return false;
    }
    for i in 0..max_spins {
        if HW_IPI_ACK_SEQ[tgt].load(Ordering::Acquire) >= expected_ack {
            return true;
        }
        #[cfg(all(not(test), target_arch = "aarch64"))]
        {
            let cur = crate::arch::aarch64::percpu::current_cpu_id();
            crate::mm::tlb::service_pending_local_shootdown(cur);
        }
        if (i & 0xFF) == 0 {
            crate::hal::platform::qcom_watchdog::pet();
        }
        core::hint::spin_loop();
    }
    HW_IPI_ACK_SEQ[tgt].load(Ordering::Acquire) >= expected_ack
}

#[inline]
pub fn hw_sgi_rx_count(cpu_id: usize, kind: IpiKind) -> u64 {
    HW_SGI_RX_COUNTS
        .get(cpu_id)
        .and_then(|arr| arr.get(kind as usize))
        .map_or(0, |a| a.load(Ordering::Acquire))
}

#[inline]
pub fn hw_sgi_tx_count(cpu_id: usize, kind: IpiKind) -> u64 {
    HW_SGI_TX_COUNTS
        .get(cpu_id)
        .and_then(|arr| arr.get(kind as usize))
        .map_or(0, |a| a.load(Ordering::Acquire))
}

#[inline]
pub fn hw_ipi_ack_seq(cpu_id: usize) -> u64 {
    HW_IPI_ACK_SEQ.get(cpu_id).map_or(0, |a| a.load(Ordering::Acquire))
}

/// Inter-Processor Interrupt Delivery Broker (handles cross-core signal dispatch & queues)
pub struct IpiBroker {
    pub mailboxes: [[Option<IpiMessage>; 4]; MAX_CPUS],
    pub pending_counts: [usize; MAX_CPUS],
    pub sent_counts: [u64; MAX_CPUS],
    pub handled_counts: [u64; MAX_CPUS],
    pub ack_counts: [u64; MAX_CPUS],
}

impl IpiBroker {
    pub const fn new() -> Self {
        Self {
            mailboxes: [[None; 4]; MAX_CPUS],
            pending_counts: [0; MAX_CPUS],
            sent_counts: [0; MAX_CPUS],
            handled_counts: [0; MAX_CPUS],
            ack_counts: [0; MAX_CPUS],
        }
    }

    pub fn send_ipi(
        &mut self,
        source_cpu: CpuId,
        target_cpu: CpuId,
        kind: IpiKind,
        arg: u64,
    ) -> Result<(), &'static str> {
        let target = target_cpu as usize;
        let source = source_cpu as usize;
        if target >= MAX_CPUS || source >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID in IPI dispatch");
        }

        let msg = IpiMessage {
            kind,
            source_cpu,
            target_cpu,
            arg,
        };

        for slot in 0..4 {
            if self.mailboxes[target][slot].is_none() {
                self.mailboxes[target][slot] = Some(msg);
                self.pending_counts[target] += 1;
                self.sent_counts[source] += 1;
                return Ok(());
            }
        }
        Err("EBUSY: Target CPU IPI mailbox saturated")
    }

    pub fn receive_ipi(&mut self, cpu_id: CpuId) -> Option<IpiMessage> {
        let target = cpu_id as usize;
        if target >= MAX_CPUS || self.pending_counts[target] == 0 {
            return None;
        }

        for slot in 0..4 {
            if let Some(msg) = self.mailboxes[target][slot].take() {
                self.pending_counts[target] -= 1;
                self.handled_counts[target] += 1;
                return Some(msg);
            }
        }
        None
    }

    pub fn pending_count(&self, cpu_id: CpuId) -> usize {
        let id = cpu_id as usize;
        if id < MAX_CPUS {
            self.pending_counts[id]
        } else {
            0
        }
    }

    pub fn ack_ipi(&mut self, target_cpu: CpuId) {
        let target = target_cpu as usize;
        if target < MAX_CPUS {
            self.ack_counts[target] += 1;
        }
    }

    pub fn ack_count(&self, target_cpu: CpuId) -> u64 {
        let target = target_cpu as usize;
        if target < MAX_CPUS {
            self.ack_counts[target]
        } else {
            0
        }
    }

    pub fn send_tlb_shootdown(
        &mut self,
        source_cpu: CpuId,
        target_cpu: CpuId,
        asid: u64,
    ) -> Result<u64, &'static str> {
        let target = target_cpu as usize;
        if target >= MAX_CPUS {
            return Err("EINVAL: Invalid CPU ID");
        }
        let expected_ack = self.ack_counts[target] + 1;
        self.send_ipi(source_cpu, target_cpu, IpiKind::TlbFlush, asid)?;
        Ok(expected_ack)
    }

    pub fn is_shootdown_completed(&self, target_cpu: CpuId, expected_ack: u64) -> bool {
        let target = target_cpu as usize;
        if target < MAX_CPUS {
            self.ack_counts[target] >= expected_ack
        } else {
            false
        }
    }

    pub fn handle_tlb_shootdown(&mut self, target_cpu: CpuId) -> bool {
        if let Some(msg) = self.receive_ipi(target_cpu) {
            if msg.kind == IpiKind::TlbFlush {
                let asid = msg.arg as u16;
                if asid != 0 {
                    crate::arch::aarch64::cpu::local_tlbi_asid(asid);
                } else {
                    crate::arch::aarch64::cpu::local_tlbi_all();
                }
                self.ack_ipi(target_cpu);
                return true;
            }
        }
        false
    }
}

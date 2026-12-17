//! Host SMP Verification Suite for M6 (Multicore Topology, PSCI, SGI Encoding,
//! Cross-Core TLB Shootdown & Multi-Thread Allocator/ASID/AddressSpace Concurrency).
#![allow(dead_code)]

extern crate alloc;
use std::sync::{Arc, Barrier, Once};

#[macro_export]
macro_rules! println {
    () => {{}};
    ($($arg:tt)*) => {{}};
}
#[macro_export]
macro_rules! print {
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
macro_rules! log_debug {
    ($($arg:tt)*) => {{}};
}
#[macro_export]
macro_rules! log_trace {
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

mod interrupts {
    use core::sync::atomic::{AtomicU64, Ordering};
    static VIRT_DAIF: AtomicU64 = AtomicU64::new(0);
    #[inline]
    pub fn disable_interrupts_save() -> u64 {
        VIRT_DAIF.swap(1 << 7, Ordering::AcqRel)
    }
    #[inline]
    pub fn restore_interrupts(prev: u64) {
        VIRT_DAIF.store(prev, Ordering::Release);
    }
}

#[path = "../kernel/src/fs"]
mod fs {
    pub mod crc32;
}

#[path = "../kernel/src/arch/aarch64"]
pub mod aarch64_imp {
    pub mod errata;
    pub mod cpu;
    pub mod psci;
}

pub mod arch {
    pub mod aarch64 {
        pub use crate::aarch64_imp::{cpu, errata, psci};
        pub static mut INDK_ENTRY_CURRENT_EL: u64 = 0x04;
    }
}

mod hal {
    pub mod platform {
        pub mod qcom_watchdog {
            pub fn pet() {}
        }
    }
}

#[path = "../kernel/src/mm"]
mod mm {
    pub mod dtb;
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

mod task {
    pub mod process {
        pub type ProcessId = u32;
        #[repr(C, align(16))]
        #[derive(Clone, Copy, Debug, Default)]
        pub struct KernelContext {
            pub x19: u64,
            pub x20: u64,
            pub x21: u64,
            pub x22: u64,
            pub x23: u64,
            pub x24: u64,
            pub x25: u64,
            pub x26: u64,
            pub x27: u64,
            pub x28: u64,
            pub x29: u64,
            pub x30: u64,
            pub sp: u64,
            pub _pad: [u64; 3],
        }
    }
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

#[path = "../kernel/src/smp"]
mod smp {
    pub mod core;
    pub mod runqueue;
    pub mod ipi;
    pub use core::{CpuId, CpuManager, CpuState};
    pub use ipi::IpiBroker;
    pub use runqueue::{AffinityMask, PerCpuRunQueue, ScheduledTask};

    use ::core::sync::atomic::{AtomicU8, Ordering};
    static SIM_ONLINE: AtomicU8 = AtomicU8::new(1);
    pub fn is_hw_cpu_online(cpu: CpuId) -> bool {
        (SIM_ONLINE.load(Ordering::Acquire) & (1u8 << (cpu & 7))) != 0
    }
    pub fn hw_online_cpu_mask() -> u8 {
        SIM_ONLINE.load(Ordering::Acquire)
    }
    pub fn hw_cpu_mpidr(cpu: CpuId) -> u64 {
        0x8000_0000 | (cpu as u64)
    }
    pub fn mark_hw_cpu_offline_lockfree(_cpu: usize) {}
    pub fn set_sim_online_mask(m: u8) {
        SIM_ONLINE.store(m, Ordering::Release);
    }
}

static INIT_HOST: Once = Once::new();
std::thread_local! {
    static TLS_SLOT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
fn tls_cpu_slot() -> usize {
    TLS_SLOT.with(|c| c.get())
}

fn init_host_allocator() {
    INIT_HOST.call_once(|| {
        sync::register_host_rank_slot_fn(tls_cpu_slot);
        mm::address_space::register_host_cpu_id_fn(tls_cpu_slot);
        let size = 64 * 1024 * 1024usize;
        let layout = std::alloc::Layout::from_size_align(size, 16384).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        mm::FRAME_ALLOCATOR.lock_irqsave().init(ptr as usize, size);
        mm::asid::ASID_ALLOCATOR.lock_irqsave().set_asid_width(false);
    });
}

// Minimal FDT builder matching DtbParser format for topology & PSCI unit tests
struct TestFdt {
    struct_buf: Vec<u8>,
    strings: Vec<u8>,
}

impl TestFdt {
    fn new() -> Self {
        Self {
            struct_buf: Vec::new(),
            strings: Vec::new(),
        }
    }
    fn push_u32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_be_bytes());
    }
    fn pad4(v: &mut Vec<u8>) {
        while v.len() % 4 != 0 {
            v.push(0);
        }
    }
    fn str_off(&mut self, name: &str) -> u32 {
        let s = name.as_bytes();
        let mut cur = 0usize;
        while cur < self.strings.len() {
            let end = self.strings[cur..]
                .iter()
                .position(|&b| b == 0)
                .map(|p| cur + p)
                .unwrap_or(self.strings.len());
            if &self.strings[cur..end] == s {
                return cur as u32;
            }
            cur = end + 1;
        }
        let off = self.strings.len() as u32;
        self.strings.extend_from_slice(s);
        self.strings.push(0);
        off
    }
    fn begin_node(&mut self, name: &str) {
        Self::push_u32(&mut self.struct_buf, 1);
        self.struct_buf.extend_from_slice(name.as_bytes());
        self.struct_buf.push(0);
        Self::pad4(&mut self.struct_buf);
    }
    fn end_node(&mut self) {
        Self::push_u32(&mut self.struct_buf, 2);
    }
    fn prop_bytes(&mut self, name: &str, data: &[u8]) {
        let off = self.str_off(name);
        Self::push_u32(&mut self.struct_buf, 3);
        Self::push_u32(&mut self.struct_buf, data.len() as u32);
        Self::push_u32(&mut self.struct_buf, off);
        self.struct_buf.extend_from_slice(data);
        Self::pad4(&mut self.struct_buf);
    }
    fn prop_u32(&mut self, name: &str, val: u32) {
        self.prop_bytes(name, &val.to_be_bytes());
    }
    fn prop_str(&mut self, name: &str, s: &str) {
        let mut b = Vec::from(s.as_bytes());
        b.push(0);
        self.prop_bytes(name, &b);
    }
    fn finish(mut self) -> Vec<u8> {
        Self::push_u32(&mut self.struct_buf, 9);
        let mem_rsv_off = 40u32;
        let struct_off = mem_rsv_off + 16;
        let str_off = struct_off + self.struct_buf.len() as u32;
        let total_size = str_off + self.strings.len() as u32;
        let mut out = Vec::with_capacity(total_size as usize);
        Self::push_u32(&mut out, 0xd00d_feed);
        Self::push_u32(&mut out, total_size);
        Self::push_u32(&mut out, struct_off);
        Self::push_u32(&mut out, str_off);
        Self::push_u32(&mut out, mem_rsv_off);
        Self::push_u32(&mut out, 17);
        Self::push_u32(&mut out, 16);
        Self::push_u32(&mut out, 0);
        Self::push_u32(&mut out, self.strings.len() as u32);
        Self::push_u32(&mut out, self.struct_buf.len() as u32);
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(&self.struct_buf);
        out.extend_from_slice(&self.strings);
        out
    }
}

#[inline]
const fn encode_icc_sgi1r_ref(target_mpidr: u64, sgi_id: u32) -> u64 {
    let aff3 = (target_mpidr >> 32) & 0xFF;
    let aff2 = (target_mpidr >> 16) & 0xFF;
    let aff1 = (target_mpidr >> 8) & 0xFF;
    let aff0 = target_mpidr & 0xFF;
    let rs = (aff0 >> 4) & 0x0F;
    let tlist = 1u64 << (aff0 & 0x0F);
    let intid = (sgi_id as u64) & 0x0F;
    (aff3 << 48) | (rs << 44) | (aff2 << 32) | (intid << 24) | (aff1 << 16) | tlist
}

#[test]
fn m6_dtb_cpu_topology_psci_and_boot_cpu_mapping() {
    let mut b = TestFdt::new();
    b.begin_node("");
    b.prop_u32("#address-cells", 2);
    b.prop_u32("#size-cells", 2);

    b.begin_node("cpus");
    b.prop_u32("#address-cells", 1);
    b.prop_u32("#size-cells", 0);
    for i in 0..8u32 {
        let name = format!("cpu@{:x}", i * 0x100);
        b.begin_node(&name);
        b.prop_str("device_type", "cpu");
        b.prop_str("compatible", "qcom,kryo470");
        b.prop_str("enable-method", "psci");
        b.prop_u32("reg", i * 0x100);
        if i == 7 {
            b.prop_str("status", "disabled");
        }
        b.end_node();
    }
    b.end_node();

    b.begin_node("psci");
    b.prop_str("compatible", "arm,psci-1.0");
    b.prop_str("method", "smc");
    b.end_node();

    b.begin_node("memory@80000000");
    let mut mem = Vec::new();
    mem.extend_from_slice(&0x8000_0000u64.to_be_bytes());
    mem.extend_from_slice(&0x8000_0000u64.to_be_bytes());
    b.prop_bytes("reg", &mem);
    b.end_node();
    b.end_node();

    let raw = b.finish();
    let parser = unsafe { mm::dtb::DtbParser::from_raw(raw.as_ptr() as usize) }.unwrap();
    let inv = parser.discover_inventory().unwrap();

    assert_eq!(inv.cpu_count, 8);
    assert!(inv.psci.found);
    assert_eq!(inv.psci.conduit, mm::dtb::DtbPsciConduit::Smc);
    assert!(inv.psci.is_v02_or_10);
    assert!(inv.cpus[0].status_ok);
    assert!(!inv.cpus[7].status_ok);
    assert_eq!(inv.cpus[6].mpidr, 0x600);

    // Booting from non-zero MPIDR (0x200) must remap logical CPU 0 to 0x8100_0200
    let mut cm = smp::CpuManager::new();
    let feat = arch::aarch64::cpu::CpuFeatures::from_full_regs(0x510F_8050, 0, 0x8100_0200, 0x0010_1122);
    cm.init_from_dtb_topology(&inv, 0x8100_0200, 1, 0x0001_0000, feat);

    assert_eq!(cm.discovered_count, 8);
    assert_eq!(cm.online_count, 1);
    assert_eq!(cm.cpus[0].state, smp::CpuState::Online);
    assert_eq!(cm.cpus[0].mpidr, 0x8100_0200);
    assert_eq!(cm.cpus[1].state, smp::CpuState::Discovered);
    // Disabled CPU 7 must stay Offline and excluded from available_mask
    let disabled_idx = (0..8).find(|&i| (cm.cpus[i].mpidr & 0xFFF) == 0x700).unwrap();
    assert_eq!(cm.cpus[disabled_idx].state, smp::CpuState::Offline);
    assert_eq!(cm.available_cpu_mask() & (1 << disabled_idx), 0);
}

#[test]
fn m6_cpu_state_machine_cluster_affinity_and_sgi_encoding() {
    let mut cm = smp::CpuManager::new();
    cm.init_primary(0x8000_0000);
    assert_eq!(cm.online_cpu_mask(), 0x01);

    for cpu in 1..8u8 {
        cm.mark_starting(cpu).ok(); // fails if Offline unless discovered
        cm.bringup_secondary(cpu, 0x8000_0000 | (cpu as u64)).unwrap();
    }
    assert_eq!(cm.online_count, 8);
    assert_eq!(cm.online_cpu_mask(), 0xFF);

    cm.mark_failed(6, -6);
    assert_eq!(cm.cpus[6].state, smp::CpuState::Failed);
    assert_eq!(cm.cpus[6].startup_error, -6);
    assert_eq!(cm.online_count, 7);

    // 8-core per-CPU runqueues + AffinityMask::CPU7
    let mut q = [
        smp::PerCpuRunQueue::new(0),
        smp::PerCpuRunQueue::new(1),
        smp::PerCpuRunQueue::new(2),
        smp::PerCpuRunQueue::new(3),
        smp::PerCpuRunQueue::new(4),
        smp::PerCpuRunQueue::new(5),
        smp::PerCpuRunQueue::new(6),
        smp::PerCpuRunQueue::new(7),
    ];
    let t = smp::ScheduledTask::new(
        77,
        task::scheduler::Priority::Interactive,
        smp::AffinityMask::CPU7,
        "big_core7",
    );
    assert!(q[0].enqueue(t).is_err());
    assert!(q[7].enqueue(t).is_ok());
    assert_eq!(q[7].dequeue_highest_priority().unwrap().pid, 77);

    // ICC_SGI1R_EL1 encoding for QEMU (Aff0) vs Moto G60 SM7150 (MT=1, Aff1)
    assert_eq!(encode_icc_sgi1r_ref(0x8000_0003, 1), (1u64 << 24) | (1u64 << 3));
    assert_eq!(encode_icc_sgi1r_ref(0x8100_0600, 2), (2u64 << 24) | (6u64 << 16) | 1u64);
}

#[test]
fn m6_multithread_concurrent_frame_asid_aspace_and_tlb_shootdown() {
    init_host_allocator();
    smp::set_sim_online_mask(0x0F);

    let threads = 4usize;
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::new();

    for tid in 0..threads {
        let b = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            TLS_SLOT.with(|c| c.set(tid));
            mm::address_space::set_host_cpu_id_for_test(tid);
            b.wait();
            eprintln!("t{}: after barrier", tid);

            for _iter in 0..45 {
                let mut sp = mm::address_space::AddressSpace::new_alloc_asid()
                    .expect("Concurrent ASID + AddressSpace alloc");
                let phys = mm::FRAME_ALLOCATOR
                    .lock_irqsave()
                    .alloc_frame()
                    .expect("Concurrent frame alloc");
                sp.map_user(0x0040_0000, phys.0, mm::page_table::PageTableFlags::USER_DATA)
                    .expect("Map user page");
                sp.activate();
                assert_eq!(mm::address_space::active_aspace_uid_on_cpu(tid), sp.uid());
                sp.deactivate_if_current();
                sp.destroy();
            }

            let reaped = mm::address_space::reap_retired_address_spaces();
            let _ = reaped;
        }));
    }

    for h in handles {
        h.join().expect("Worker thread panicked");
    }

    // Exercise shootdown ACK lockstep mailbox
    let mut broker = smp::IpiBroker::new();
    let exp = broker.send_tlb_shootdown(0, 7, 42).unwrap();
    assert!(broker.handle_tlb_shootdown(7));
    assert!(broker.is_shootdown_completed(7, exp));
}

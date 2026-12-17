//! Phase 9.5 Live Statistical `CNTPCT_EL0` Profiler (`SP-110`, Bible §8.16, §16.4)
//!
//! Collects bounded fixed-array cycle samples (`N >= 20`, default `N = 64`), validates
//! `CNTFRQ_EL0 != 0`, and reports raw counter ticks separately from converted nanoseconds.
//! QEMU measurements apply ONLY to `virt` emulation — never claimed as Moto G60 hardware performance.

use crate::drivers::timer::{read_count_serialized, ticks_to_ns, validate_cntfrq_hz};
use crate::println;

pub const MAX_PROFILE_SAMPLES: usize = 64;
pub const MIN_BIBLE_SAMPLES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CycleStats {
    pub count: usize,
    pub freq_hz: u64,
    pub min_ticks: u64,
    pub mean_ticks: u64,
    pub p50_ticks: u64,
    pub p95_ticks: u64,
    pub p99_ticks: u64,
    pub max_ticks: u64,
    pub total_ticks: u64,
}

impl CycleStats {
    pub fn min_ns(&self) -> Option<u64> {
        ticks_to_ns(self.min_ticks, self.freq_hz)
    }

    pub fn mean_ns(&self) -> Option<u64> {
        ticks_to_ns(self.mean_ticks, self.freq_hz)
    }

    pub fn p50_ns(&self) -> Option<u64> {
        ticks_to_ns(self.p50_ticks, self.freq_hz)
    }

    pub fn p95_ns(&self) -> Option<u64> {
        ticks_to_ns(self.p95_ticks, self.freq_hz)
    }

    pub fn p99_ns(&self) -> Option<u64> {
        ticks_to_ns(self.p99_ticks, self.freq_hz)
    }

    pub fn max_ns(&self) -> Option<u64> {
        ticks_to_ns(self.max_ticks, self.freq_hz)
    }
}

pub fn summarize_samples(samples: &[u64], freq_hz: u64) -> Result<CycleStats, &'static str> {
    if samples.len() < MIN_BIBLE_SAMPLES || samples.len() > MAX_PROFILE_SAMPLES {
        return Err("sample count must be in 20..=64");
    }
    if freq_hz == 0 {
        return Err("CNTFRQ_EL0 is zero");
    }

    let mut sorted = [0u64; MAX_PROFILE_SAMPLES];
    let n = samples.len();
    sorted[..n].copy_from_slice(samples);
    for i in 1..n {
        let key = sorted[i];
        let mut j = i;
        while j > 0 && sorted[j - 1] > key {
            sorted[j] = sorted[j - 1];
            j -= 1;
        }
        sorted[j] = key;
    }

    let mut total: u128 = 0;
    for &s in &sorted[..n] {
        total += s as u128;
    }

    let idx_p50 = (n - 1) * 50 / 100;
    let idx_p95 = (n - 1) * 95 / 100;
    let idx_p99 = (n - 1) * 99 / 100;

    Ok(CycleStats {
        count: n,
        freq_hz,
        min_ticks: sorted[0],
        mean_ticks: (total / n as u128) as u64,
        p50_ticks: sorted[idx_p50],
        p95_ticks: sorted[idx_p95],
        p99_ticks: sorted[idx_p99],
        max_ticks: sorted[n - 1],
        total_ticks: total.min(u64::MAX as u128) as u64,
    })
}

pub fn measure_cycles<F: FnMut()>(samples: usize, mut op: F) -> Result<CycleStats, &'static str> {
    let freq_hz = validate_cntfrq_hz().ok_or("CNTFRQ_EL0 unavailable (0 Hz)")?;
    if samples < MIN_BIBLE_SAMPLES || samples > MAX_PROFILE_SAMPLES {
        return Err("invalid sample count");
    }

    // One unmeasured warmup pass before collecting statistical samples.
    op();

    let mut buf = [0u64; MAX_PROFILE_SAMPLES];
    let mut i = 0;
    while i < samples {
        let t0 = read_count_serialized();
        op();
        let t1 = read_count_serialized();
        buf[i] = t1.saturating_sub(t0);
        i += 1;
    }
    summarize_samples(&buf[..samples], freq_hz)
}

fn print_profile_row(name: &str, st: &CycleStats, unit_label: &str) {
    println!(
        "  [G9.5:PROF] {:<24} N={} freq={}Hz ticks(min/mean/p50/p95/p99/max)={}/{}/{}/{}/{}/{} ns={}/{}/{}/{}/{}/{} ({})",
        name,
        st.count,
        st.freq_hz,
        st.min_ticks,
        st.mean_ticks,
        st.p50_ticks,
        st.p95_ticks,
        st.p99_ticks,
        st.max_ticks,
        st.min_ns().unwrap_or(0),
        st.mean_ns().unwrap_or(0),
        st.p50_ns().unwrap_or(0),
        st.p95_ns().unwrap_or(0),
        st.p99_ns().unwrap_or(0),
        st.max_ns().unwrap_or(0),
        unit_label
    );
}

/// Runs live `CNTPCT_EL0` statistical microbenchmarks across kernel subsystems on QEMU `virt`.
pub fn run_g95_kernel_profiler(phase_tag: &str) {
    println!("==================================================");
    println!(" [STAGE:154_G95_PERF_PROFILE] {} (QEMU_VIRT ONLY — NOT MOTO HW)", phase_tag);
    let Some(freq_hz) = validate_cntfrq_hz() else {
        println!("  [G9.5:ERROR] CNTFRQ_EL0 returned 0; refusing invalid time conversion.");
        return;
    };
    println!("  CNTFRQ_EL0: {} Hz | Barrier: ISB; MRS CNTPCT_EL0; ISB | N=64", freq_hz);

    // 1. Timer barrier read overhead (N=64)
    if let Ok(st) = measure_cycles(64, || {
        core::hint::black_box(read_count_serialized());
    }) {
        print_profile_row("timer_read_serialized", &st, "1x barrier+mrs");
    }

    // 2. IndFS CRC32C 4 KiB checksum (N=64)
    let crc_buf = [0x5Au8; crate::fs::BLOCK_SIZE];
    if let Ok(st) = measure_cycles(64, || {
        core::hint::black_box(crate::fs::crc32c(core::hint::black_box(&crc_buf)));
    }) {
        print_profile_row("fs_crc32c_4k", &st, "4096B/sample");
    }

    // 3. MemBlockDevice 8 x 4 KiB (32 KiB) write + read + CRC32C (N=64)
    let mut rbuf = [0u8; crate::fs::BLOCK_SIZE];
    if let Ok(st) = measure_cycles(64, || {
        let mut blk = crate::fs::block::MEM_BLOCK_DEVICE.lock();
        let mut i = 0u64;
        while i < 8 {
            let _ = blk.write_block(i, &crc_buf);
            let _ = blk.read_block(i, &mut rbuf);
            core::hint::black_box(crate::fs::crc32c(&rbuf));
            i += 1;
        }
    }) {
        print_profile_row("fs_memblock_32k_rw_crc", &st, "8x4KB W+R+CRC");
    }

    // 4. Synchronous IPC Endpoint send+recv batch (64 rendezvous/sample x 64 samples = 4,096 transfers)
    let ep_id = {
        let mut reg = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave();
        reg.create_endpoint().expect("G9.5 IPC bench endpoint")
    };
    if let Ok(st) = measure_cycles(64, || {
        let mut reg = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave();
        let msg = crate::ipc::IpcMessage::new(0x95, [1, 2, 3, 4], None);
        let mut iter = 0;
        while iter < 64 {
            let _ = reg.send(1, ep_id, msg, None);
            let _ = core::hint::black_box(reg.recv(2, ep_id));
            iter += 1;
        }
    }) {
        print_profile_row("ipc_rendezvous_x64", &st, "64 xfers/sample");
    }
    let _ = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave().destroy_endpoint(ep_id);

    // 5. KObject lookup batch (256 lookups/sample x 64 samples = 16,384 lookups)
    let kobj_id = {
        let mut tbl = crate::object::OBJECT_TABLE.lock_irqsave();
        tbl.create_endpoint(950).expect("G9.5 kobj bench endpoint")
    };
    if let Ok(st) = measure_cycles(64, || {
        let tbl = crate::object::OBJECT_TABLE.lock_irqsave();
        let mut iter = 0;
        while iter < 256 {
            let _ = core::hint::black_box(tbl.get(kobj_id));
            iter += 1;
        }
    }) {
        print_profile_row("kobject_lookup_x256", &st, "256 lookups/sample");
    }
    let _ = crate::object::OBJECT_TABLE.lock_irqsave().release(kobj_id);

    // 6. Syscall dispatch path (SYS_GETPID x 64 calls/sample x 64 samples = 4,096 syscalls)
    if let Ok(st) = measure_cycles(64, || {
        let mut ctx = crate::task::UserContext::empty();
        let mut iter = 0;
        while iter < 64 {
            ctx.x[8] = crate::syscall::SYS_GETPID;
            crate::syscall::handle_syscall(&mut ctx);
            core::hint::black_box(ctx.x[0]);
            iter += 1;
        }
    }) {
        print_profile_row("syscall_getpid_x64", &st, "64 calls/sample");
    }

    // 7. Dual-granule 4 KiB user page map + translate + unmap + ASID TLBI (N=64, zero leak)
    let mut addr_space = crate::mm::AddressSpace::new(97).expect("G9.5 bench ASID 97");
    let test_frame = crate::mm::FRAME_ALLOCATOR
        .lock_irqsave()
        .alloc_frame()
        .expect("G9.5 bench frame");
    let test_phys = test_frame.addr();
    let test_va: usize = 0x0060_0000;
    if let Ok(st) = measure_cycles(64, || {
        let _ = addr_space
            .page_table_mut()
            .map_page_4k(test_va, test_phys, crate::mm::PageTableFlags::USER_DATA);
        core::hint::black_box(addr_space.translate(test_va));
        let _ = addr_space.page_table_mut().unmap_page_4k_asid(test_va, 97);
    }) {
        print_profile_row("mmu_4k_map_trans_unmap", &st, "1x4KB map+xlate+unmap");
    }
    addr_space.destroy();
    let _ = crate::mm::FRAME_ALLOCATOR
        .lock_irqsave()
        .free_frame(test_frame);

    println!("==================================================");
}

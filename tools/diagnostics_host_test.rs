//! Host Test Harness for IND OS M0-D Diagnostic Pipeline, Ramoops, Panic Integration,
//! Persistent IndFS Diagnostic Recovery, & USB CDC-ACM Host Protocol Verification.

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

pub mod sync {
    use super::{Mutex, MutexGuard};

    pub mod spinlock {
        pub use std::sync::MutexGuard as SpinlockGuard;
    }

    pub struct Spinlock<T> {
        inner: Mutex<T>,
    }

    impl<T> Spinlock<T> {
        pub const fn new(v: T) -> Self {
            Self {
                inner: Mutex::new(v),
            }
        }

        pub fn lock(&self) -> MutexGuard<'_, T> {
            self.inner.lock().unwrap_or_else(|e| e.into_inner())
        }

        pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
            self.inner.try_lock().ok()
        }
    }
}

pub mod arch {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct ExceptionContext {
        pub regs: [u64; 30],
        pub lr: u64,
        pub sp: u64,
        pub elr_el1: u64,
        pub spsr_el1: u64,
        pub esr_el1: u64,
        pub far_el1: u64,
        pub exception_id: u64,
    }
}

pub mod mm {
    pub const PHYS_DIRECT_MAP: usize = 0xFFFF_8000_0000_0000;
    pub mod page_table {
        pub fn is_mmu_enabled() -> bool {
            false
        }
        pub fn phys_to_kernel_ptr<T>(phys: usize) -> *mut T {
            phys as *mut T
        }
    }
}

#[path = "../kernel/src/logger.rs"]
pub mod logger;

#[path = "../kernel/src/hal/platform/ramoops.rs"]
pub mod host_ramoops;

pub mod hal {
    pub mod platform {
        pub use crate::host_ramoops as ramoops;
    }
}

#[path = "../kernel/src/panic.rs"]
pub mod panic;

#[path = "../kernel/src/fs/block.rs"]
pub mod host_fs_block;
#[path = "../kernel/src/fs/crc32.rs"]
pub mod host_fs_crc32;
#[path = "../kernel/src/fs/journal.rs"]
pub mod host_fs_journal;
#[path = "../kernel/src/fs/indfs.rs"]
pub mod host_fs_indfs;

pub mod fs {
    pub use crate::host_fs_block as block;
    pub use crate::host_fs_crc32 as crc32;
    pub use crate::host_fs_indfs as indfs;
    pub use crate::host_fs_journal as journal;
}

#[path = "../kernel/src/drivers/usb_dwc3.rs"]
pub mod usb_dwc3;

#[cfg(test)]
mod m0d_diagnostic_tests {
    use super::*;
    use std::sync::{Arc, Barrier, Mutex};
    use std::thread;

    static TEST_GUARD: Mutex<()> = Mutex::new(());

    struct SimDisk {
        blocks: Vec<[u8; fs::block::BLOCK_SIZE]>,
    }

    impl SimDisk {
        fn new(count: usize) -> Self {
            Self {
                blocks: vec![[0u8; fs::block::BLOCK_SIZE]; count],
            }
        }
    }

    impl fs::block::BlockDevice for SimDisk {
        fn read_block(&self, block_idx: u64, buf: &mut [u8; fs::block::BLOCK_SIZE]) -> Result<(), &'static str> {
            let b = self.blocks.get(block_idx as usize).ok_or("out_of_range")?;
            *buf = *b;
            Ok(())
        }
        fn write_block(&mut self, block_idx: u64, buf: &[u8; fs::block::BLOCK_SIZE]) -> Result<(), &'static str> {
            let b = self.blocks.get_mut(block_idx as usize).ok_or("out_of_range")?;
            *b = *buf;
            Ok(())
        }
        fn block_count(&self) -> u64 {
            self.blocks.len() as u64
        }
    }

    #[test]
    fn t01_t02_t03_ring_insert_wraparound_and_overflow_detection() {
        let mut ring = logger::ByteRing::<16>::new();
        ring.push_bytes(b"ALPHA_");
        ring.push_bytes(b"BETA");
        let mut out = [0u8; 32];
        let n = ring.copy_snapshot(&mut out);
        assert_eq!(&out[..n], b"ALPHA_BETA");
        assert_eq!(ring.dropped_bytes, 0);
        assert_eq!(ring.dropped_records, 0);

        // Wraparound and overflow
        ring.push_bytes(b"0123456789AB");
        let n2 = ring.copy_snapshot(&mut out);
        assert_eq!(n2, 16);
        assert_eq!(&out[..n2], b"BETA0123456789AB");
        assert_eq!(ring.dropped_bytes, 6);
        assert_eq!(ring.dropped_records, 1);

        // Single record > N keeps most recent N bytes and counts drops accurately
        ring.push_bytes(b"ZZZZ_LONG_PAYLOAD_XYZ");
        let n3 = ring.pop_chunk(&mut out[..16]);
        assert_eq!(n3, 16);
        assert_eq!(&out[..n3], b"LONG_PAYLOAD_XYZ");
        assert!(ring.is_empty());
        assert_eq!(ring.dropped_records, 2);
    }

    #[test]
    fn t04_concurrent_diagnostic_producers_never_deadlock() {
        let _g = TEST_GUARD.lock().unwrap();
        let before = logger::diag_stats();
        let threads = 6usize;
        let iters = 150usize;
        let barrier = Arc::new(Barrier::new(threads));
        let mut handles = Vec::new();
        for tid in 0..threads {
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                for seq in 0..iters {
                    logger::_log(
                        logger::LogLevel::Info,
                        "thr",
                        format_args!("tid={} seq={}", tid, seq),
                    );
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let after = logger::diag_stats();
        // Every call either wrote a record into DIAG_RING or recorded an explicit non-blocking contention drop
        let accounted = (after.total_records - before.total_records)
            + (after.contention_drops - before.contention_drops);
        assert_eq!(accounted, (threads * iters) as u64);
    }

    #[test]
    fn t05_t06_disconnected_usb_and_no_consumer_never_stalls_logger() {
        let _g = TEST_GUARD.lock().unwrap();
        // Drain any leftover deferred bytes first
        let mut scratch = [0u8; 4096];
        while logger::drain_usb_deferred(&mut scratch) > 0 {}

        for i in 0..64 {
            logger::_log(logger::LogLevel::Warn, "hal", format_args!("msg-{}", i));
        }
        let st = logger::diag_stats();
        assert!(st.usb_pending > 0, "logs buffered cleanly without USB consumer");
        assert!(st.ring_used > 0, "kernel diagnostic ring populated");

        // Overflow USB deferred buffer deliberately with no host reader and confirm detection
        let big = [b'U'; 5000];
        logger::push_usb_deferred(&big);
        let st2 = logger::diag_stats();
        assert!(st2.usb_dropped_bytes > 0);
        let drained = logger::drain_usb_deferred(&mut scratch);
        assert_eq!(drained, logger::USB_DEFERRED_CAPACITY);
    }

    #[test]
    fn t07_t09_panic_record_integrity_and_incomplete_ramoops_recovery() {
        let _g = TEST_GUARD.lock().unwrap();
        let mut dram = [0u8; host_ramoops::RAMOOPS_HEADER_BYTES + host_ramoops::RAMOOPS_RING_BYTES];
        let snap1 = host_ramoops::parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(snap1.boot_seq, 1);

        let ctx = arch::ExceptionContext {
            regs: [0; 30],
            lr: 0xFFFF_8000_0008_1234,
            sp: 0xFFFF_8000_0010_0000,
            elr_el1: 0xFFFF_8000_0008_5678,
            spsr_el1: 0x6000_0005,
            esr_el1: 0x9600_0004,
            far_el1: 0xDEAD_BEEF_0000_0010,
            exception_id: 4,
        };
        let mut line_buf = [0u8; 192];
        let msg = panic::format_exception_panic_line(&ctx, &mut line_buf);
        assert!(msg.contains("ELR=0xffff800000085678") && msg.contains("ESR=0x96000004"));

        host_ramoops::record_panic("EXC_TRAP", msg);
        // Simulate incomplete header write on brownout: magic valid, digest zeroed/stale
        let cur_tail_copy = {
            let mut out = [0u8; 512];
            let (_, n) = host_ramoops::copy_last_kmsg(&mut out);
            dram[host_ramoops::RAMOOPS_HEADER_BYTES..host_ramoops::RAMOOPS_HEADER_BYTES + n]
                .copy_from_slice(&out[..n]);
            n
        };
        dram[0..8].copy_from_slice(&host_ramoops::RAMOOPS_MAGIC.to_le_bytes());
        dram[8..12].copy_from_slice(&1u32.to_le_bytes()); // prev_boot_seq = 1
        dram[12..16].copy_from_slice(&(cur_tail_copy as u32).to_le_bytes());
        dram[20..24].copy_from_slice(&1u32.to_le_bytes()); // panic_recorded = 1
        dram[24..28].copy_from_slice(&0xBAD0_0BADu32.to_le_bytes()); // broken digest

        let recovered = host_ramoops::parse_and_reset_backing_for_test(&mut dram);
        assert!(recovered.prev_panic);
        assert!(recovered.prev_partial_recovery);
        assert!(recovered.prev_len > 0);
        let mut out = [0u8; 512];
        let (is_prev, n) = host_ramoops::copy_last_kmsg(&mut out);
        assert!(is_prev);
        let txt = core::str::from_utf8(&out[..n]).unwrap();
        assert!(txt.contains("PANIC EXC_TRAP") && txt.contains("ELR=0xffff800000085678"));

        // Completely invalid magic must be rejected without bogus prev logs
        dram.fill(0xAA);
        let invalid = host_ramoops::parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(invalid.boot_seq, 1);
        assert_eq!(invalid.prev_len, 0);
    }

    #[test]
    fn t08_t09_indfs_persistent_diagnostic_blob_recovery_and_corrupt_rejection() {
        let _g = TEST_GUARD.lock().unwrap();
        let mut disk = SimDisk::new(256);
        let mut indfs = fs::indfs::IndFs::format(&mut disk).expect("format SimDisk");

        let payload = b"[STAGE:01_RESET] ok\n[PANIC:EXC] VEC=0x4 ELR=0x80081000\n";
        let mut blob = [0u8; 512];
        let plen = payload.len();
        assert!(plen > 10);
        // Construct sealed IDLG diagnostic record matching kernel/src/fs/persist.rs format
        let magic = *b"IDLG";
        blob[..4].copy_from_slice(&magic);
        blob[4..8].copy_from_slice(&1u32.to_le_bytes());
        blob[8..12].copy_from_slice(&7u32.to_le_bytes());
        blob[12] = 1; // prev_panic
        blob[13] = 0; // clean digest
        blob[16..24].copy_from_slice(&2u64.to_le_bytes()); // dropped_records
        blob[24..28].copy_from_slice(&(plen as u32).to_le_bytes());
        blob[36..36 + plen].copy_from_slice(payload);
        let crc = fs::crc32::crc32c(&blob[..28]) ^ fs::crc32::crc32c(payload);
        blob[28..32].copy_from_slice(&crc.to_le_bytes());
        blob[32..36].copy_from_slice(&magic);

        indfs.write_blob_extent(&mut disk, "diag_log.bin", &blob[..36 + plen]).unwrap();
        indfs.sync_clean(&mut disk).unwrap();
        drop(indfs);

        // Remount cleanly after simulated reboot and verify IndFS CRC32C + header recovery
        let remounted = fs::indfs::IndFs::mount(&mut disk).unwrap();
        let sz = remounted.file_size("diag_log.bin").unwrap();
        let mut back = vec![0u8; sz];
        let got = remounted.read_blob_into(&disk, "diag_log.bin", &mut back).unwrap();
        assert_eq!(got, 36 + plen);
        assert_eq!(&back[..4], b"IDLG");
        assert_eq!(&back[36..got], payload);

        // Flip 1 byte in raw disk payload -> IndFs CRC verification must reject corrupt record cleanly
        for blk in 1..256 {
            if disk.blocks[blk][0..4] == *b"IDLG" {
                disk.blocks[blk][40] ^= 0xFF;
            }
        }
        assert!(remounted.read_blob_into(&disk, "diag_log.bin", &mut back).is_err());
    }

    #[test]
    fn t10_boot_stage_diagnostic_routing_and_ramoops_hook() {
        let _g = TEST_GUARD.lock().unwrap();
        let before_routes = logger::diag_stats().active_routes;
        assert_ne!(before_routes & logger::DIAG_ROUTE_RING, 0);
        assert_ne!(before_routes & logger::DIAG_ROUTE_USB_DEFERRED, 0);

        let mut dram = [0u8; host_ramoops::RAMOOPS_HEADER_BYTES + host_ramoops::RAMOOPS_RING_BYTES];
        let _ = host_ramoops::parse_and_reset_backing_for_test(&mut dram);

        // Before hook registration, emit_stage reaches ring/USB without failing
        logger::emit_stage("01_RESET", "early reset stage");
        logger::register_ramoops_sink(host_ramoops::record_line);
        logger::set_route_active(logger::DIAG_ROUTE_PERSIST_FS, true);

        logger::emit_stage("04_MMU", "dual granule mmu enabled");
        logger::_log(logger::LogLevel::Error, "dtb", format_args!("no-map hole checked"));

        let st = logger::diag_stats();
        assert_ne!(st.active_routes & logger::DIAG_ROUTE_RAMOOPS, 0);
        assert_ne!(st.active_routes & logger::DIAG_ROUTE_PERSIST_FS, 0);

        let mut ring_txt = [0u8; 4096];
        let rlen = logger::copy_diag_ring(&mut ring_txt);
        let rs = core::str::from_utf8(&ring_txt[..rlen]).unwrap();
        assert!(rs.contains("[STAGE:01_RESET] early reset stage"));
        assert!(rs.contains("[STAGE:04_MMU] dual granule mmu enabled"));
        assert!(rs.contains("[ERROR] dtb: no-map hole checked"));

        let mut kmsg = [0u8; 2048];
        let (is_prev, klen) = host_ramoops::copy_last_kmsg(&mut kmsg);
        assert!(!is_prev);
        let ks = core::str::from_utf8(&kmsg[..klen]).unwrap();
        assert!(ks.contains("[04_MMU] dual granule mmu enabled"));
        assert!(ks.contains("[ERROR] dtb: no-map hole checked"));
    }
}

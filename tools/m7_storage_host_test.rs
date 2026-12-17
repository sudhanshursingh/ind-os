//! Host Storage & Persistent IndFS Verification Suite for M7
//! (UFS 128 GB Descriptors, SCSI READ CAPACITY(16) & Sense Parsing,
//! GPT Entry-Array CRC32 & Overlap Detection, Hanoip Partition Write Guards,
//! SimBlockDevice Fault/Power-Loss/SMP Stress, Scalable >1024-Block IndFS,
//! VFS FD/Dir/Rename/Perms/Isolation, Fsck Replay, Screenshot Error Classification).
#![allow(dead_code, unused_imports)]

extern crate alloc;

#[macro_export]
macro_rules! println {
    () => {{}};
    ($($arg:tt)*) => {{}};
}
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{}};
}

#[path = "../kernel/src/sync"]
pub mod sync {
    pub mod spinlock;
    pub use spinlock::{LockRank, Spinlock, SpinlockGuard};
}

pub mod arch {
    pub mod aarch64 {
        pub static mut INDK_ENTRY_CURRENT_EL: u64 = 0x04;
        #[derive(Clone, Copy, Default)]
        #[repr(C)]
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
}

pub mod interrupts {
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

pub mod mm {
    use crate::sync::{LockRank, Spinlock};
    pub const PHYS_DIRECT_MAP: usize = 0;
    pub const PAGE_SIZE: usize = 16384;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum MemoryDiscoverySource {
        Unknown,
        DtbValidated,
    }

    pub struct HardwareInventory {
        pub memory_source: MemoryDiscoverySource,
        pub cpu_count: usize,
        pub memory_bytes: usize,
    }
    pub static HARDWARE_INVENTORY: Spinlock<HardwareInventory> = Spinlock::new_ranked(
        HardwareInventory {
            memory_source: MemoryDiscoverySource::Unknown,
            cpu_count: 8,
            memory_bytes: 0,
        },
        LockRank::HardwareInventory,
        false,
    );

    pub struct FrameAllocatorStub;
    impl FrameAllocatorStub {
        pub fn alloc_frame(&mut self) -> Option<usize> {
            None
        }
        pub fn free_frame(&mut self, _p: usize) -> Result<(), &'static str> {
            Ok(())
        }
    }
    pub static FRAME_ALLOCATOR: Spinlock<FrameAllocatorStub> =
        Spinlock::new_ranked(FrameAllocatorStub, LockRank::FrameAllocator, false);

    pub mod page_table {
        pub fn is_mmu_enabled() -> bool {
            false
        }
        pub fn phys_to_kernel_ptr<T>(phys: usize) -> *mut T {
            phys as *mut T
        }
    }
}

pub mod time {
    #[derive(Clone, Copy, Default)]
    pub struct TimeSettings {
        pub tz_offset_minutes: i16,
        pub use_24h: bool,
    }
    pub fn now_utc_secs() -> u64 {
        1_700_000_000
    }
    pub fn set_tz_and_format(_tz: i32, _u24: bool) {}
}

#[path = "../kernel/src/logger.rs"]
pub mod logger;

#[path = "../kernel/src/hal/platform/ramoops.rs"]
pub mod host_ramoops;

#[path = "../kernel/src/audit/sha256.rs"]
pub mod host_audit_sha256;
pub mod audit {
    pub use crate::host_audit_sha256 as sha256;
}

#[path = "../kernel/src/ui/mod.rs"]
pub mod ui;

#[path = "../kernel/src/fs/crc32.rs"]
pub mod host_fs_crc32;
#[path = "../kernel/src/fs/block.rs"]
pub mod host_fs_block;
#[path = "../kernel/src/fs/journal.rs"]
pub mod host_fs_journal;
#[path = "../kernel/src/fs/indfs.rs"]
pub mod host_fs_indfs;
#[path = "../kernel/src/fs/fsck.rs"]
pub mod host_fs_fsck;
#[path = "../kernel/src/fs/vfat_ro.rs"]
pub mod host_fs_vfat_ro;
#[path = "../kernel/src/fs/persist.rs"]
pub mod host_fs_persist;

pub mod fs {
    pub use crate::host_fs_block as block;
    pub use crate::host_fs_crc32 as crc32;
    pub use crate::host_fs_fsck as fsck;
    pub use crate::host_fs_indfs as indfs;
    pub use crate::host_fs_journal as journal;
    pub use crate::host_fs_persist as persist;
    pub use crate::host_fs_vfat_ro as vfat_ro;
}

#[path = "../kernel/src/drivers/ufshci.rs"]
pub mod host_ufshci;

pub mod host_virtio_blk_stub {
    use crate::fs::block::{BlockDevice, BLOCK_SIZE};
    use crate::sync::{LockRank, Spinlock};

    pub struct VirtioBlkStub;
    impl BlockDevice for VirtioBlkStub {
        fn block_count(&self) -> u64 {
            0
        }
        fn read_block(&self, _lba: u64, _buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
            Err("ENODEV: no virtio-blk in host test")
        }
        fn write_block(&mut self, _lba: u64, _buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
            Err("ENODEV: no virtio-blk in host test")
        }
        fn flush(&mut self) -> Result<(), &'static str> {
            Ok(())
        }
    }
    pub static VIRTIO_BLK_DEVICE: Spinlock<VirtioBlkStub> =
        Spinlock::new_ranked(VirtioBlkStub, LockRank::Storage, false);
    pub fn init_virtio_blk() -> Result<(), &'static str> {
        Err("ENODEV: no virtio-blk in host test")
    }
}

#[path = "../kernel/src/drivers/bt_obex.rs"]
pub mod host_bt_obex;

pub mod drivers {
    pub use crate::host_bt_obex as bt_obex;
    pub use crate::host_ufshci as ufshci;
    pub use crate::host_virtio_blk_stub as virtio_blk;
}

#[path = "../kernel/src/hal/platform/ufs_hanoip.rs"]
pub mod host_ufs_hanoip;

#[path = "../kernel/src/hal/platform/audio_hanoip.rs"]
pub mod host_audio_hanoip;
#[path = "../kernel/src/hal/platform/battery_hanoip.rs"]
pub mod host_battery_hanoip;
#[path = "../kernel/src/hal/platform/camera_hanoip.rs"]
pub mod host_camera_hanoip;

pub mod hal {
    pub mod platform {
        pub use crate::host_audio_hanoip as audio_hanoip;
        pub use crate::host_battery_hanoip as battery_hanoip;
        pub use crate::host_camera_hanoip as camera_hanoip;
        pub use crate::host_ramoops as ramoops;
        pub use crate::host_ufs_hanoip as ufs_hanoip;
        pub mod qcom_watchdog {
            pub fn pet() {}
        }
    }
}

#[path = "../kernel/src/services/mod.rs"]
pub mod services;

#[cfg(test)]
mod m7_storage_tests {
    use super::*;
    use crate::drivers::ufshci::*;
    use crate::fs::block::{BlockDevice, SimBlockDevice, BLOCK_SIZE};
    use crate::fs::fsck::Fsck;
    use crate::fs::indfs::{
        IndFs, IndFsDirEntry, DEFAULT_DIR_PERMS, INDFS_MAX_TRACKED_BLOCKS,
    };
    use crate::fs::persist::{
        mount_sim_device_if_absent, persist_health, save_named_blob, unmount_active_for_test,
        vfs_close_all_for_pid, vfs_fd_close, vfs_fd_open, vfs_fd_read, vfs_fd_write, vfs_mkdir,
        vfs_readdir, vfs_rename, vfs_stat, vfs_sync, vfs_unlink, PersistFailureReason, VFS_O_CREAT,
        VFS_O_RDONLY, VFS_O_RDWR, VFS_O_WRONLY,
    };
    use crate::hal::platform::ufs_hanoip::{
        persistent_partition_priority, UfsHanoipBlockDevice,
    };
    use crate::ui::ScreenshotError;
    use std::sync::{Arc, Barrier, Mutex};
    use std::thread;

    static PERSIST_LOCK: Mutex<()> = Mutex::new(());

    thread_local! {
        static TLS_CPU_SLOT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    fn tls_cpu_slot() -> usize {
        TLS_CPU_SLOT.with(|c| c.get())
    }

    fn empty_dir_entry() -> IndFsDirEntry {
        IndFsDirEntry {
            inode_num: 0,
            is_dir: false,
            perms: 0,
            owner_pid: 0,
            size_bytes: 0,
            name: [0u8; 24],
            name_len: 0,
        }
    }

    fn empty_gpt_part() -> GptPartitionSummary {
        GptPartitionSummary {
            type_guid: [0u8; 16],
            first_lba: 0,
            last_lba: 0,
            attributes: 0,
            name_ascii: [0u8; 36],
            name_len: 0,
        }
    }

    fn build_gpt_disk(total_blocks: usize, parts: &[(&str, u64, u64, [u8; 16])]) -> Vec<[u8; 4096]> {
        let mut img = vec![[0u8; 4096]; total_blocks];
        let mut entry_arr = [0u8; 4096];
        for (i, (name, first, last, tguid)) in parts.iter().enumerate() {
            let e = &mut entry_arr[i * 128..(i + 1) * 128];
            e[0..16].copy_from_slice(tguid);
            e[16] = (i + 1) as u8;
            e[32..40].copy_from_slice(&first.to_le_bytes());
            e[40..48].copy_from_slice(&last.to_le_bytes());
            for (c_idx, ch) in name.encode_utf16().take(36).enumerate() {
                e[56 + c_idx * 2..58 + c_idx * 2].copy_from_slice(&ch.to_le_bytes());
            }
        }
        let entries_crc = ieee_crc32(&entry_arr[..32 * 128]);
        img[2] = entry_arr;

        let mut hdr = [0u8; 92];
        hdr[0..8].copy_from_slice(b"EFI PART");
        hdr[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        hdr[12..16].copy_from_slice(&92u32.to_le_bytes());
        hdr[24..32].copy_from_slice(&1u64.to_le_bytes()); // my_lba
        hdr[32..40].copy_from_slice(&(total_blocks as u64 - 1).to_le_bytes()); // alt_lba
        hdr[40..48].copy_from_slice(&4u64.to_le_bytes()); // first_usable
        hdr[48..56].copy_from_slice(&(total_blocks as u64 - 3).to_le_bytes()); // last_usable
        hdr[72..80].copy_from_slice(&2u64.to_le_bytes()); // part_entry_lba
        hdr[80..84].copy_from_slice(&32u32.to_le_bytes()); // num_part_entries
        hdr[84..88].copy_from_slice(&128u32.to_le_bytes()); // part_entry_size
        hdr[88..92].copy_from_slice(&entries_crc.to_le_bytes());
        let hcrc = ieee_crc32(&hdr);
        hdr[16..20].copy_from_slice(&hcrc.to_le_bytes());
        img[1][..92].copy_from_slice(&hdr);

        // Backup GPT
        let mut alt = hdr;
        alt[16..20].copy_from_slice(&0u32.to_le_bytes());
        alt[24..32].copy_from_slice(&(total_blocks as u64 - 1).to_le_bytes());
        alt[32..40].copy_from_slice(&1u64.to_le_bytes());
        alt[72..80].copy_from_slice(&(total_blocks as u64 - 2).to_le_bytes());
        let acrc = ieee_crc32(&alt);
        alt[16..20].copy_from_slice(&acrc.to_le_bytes());
        img[total_blocks - 2] = entry_arr;
        img[total_blocks - 1][..92].copy_from_slice(&alt);
        img
    }

    #[test]
    fn ufs_128gb_descriptors_read_capacity_and_sense_parsing() {
        let mut devd = [0u8; 0x20];
        devd[0] = 0x59;
        devd[1] = UFS_DESC_IDN_DEVICE;
        devd[0x05] = 0x00;
        devd[0x06] = 6; // bNumberLU
        devd[0x07] = 4; // bNumberWLU
        devd[0x10..0x12].copy_from_slice(&0x0300u16.to_be_bytes());
        devd[0x18..0x1A].copy_from_slice(&0x01CEu16.to_be_bytes());
        let dev_info = parse_device_descriptor(&devd).expect("device desc");
        assert_eq!(dev_info.b_number_lu, 6);
        assert_eq!(dev_info.w_spec_version, 0x0300);

        let mut g = [0u8; 0x48];
        g[0] = 0x48;
        g[1] = UFS_DESC_IDN_GEOMETRY;
        // 128 GB class UFS device: 250_085_376 * 512 B = 128,043,712,512 B
        g[4..12].copy_from_slice(&250_085_376u64.to_be_bytes());
        g[12] = 8; // bMaxNumberLU
        let geom = parse_geometry_descriptor(&g).expect("geometry desc");
        assert_eq!(geom.raw_device_bytes(), 128_043_712_512);
        assert_eq!(geom.b_max_number_lu, 8);

        let mut u = [0u8; 0x23];
        u[0] = 0x23;
        u[1] = UFS_DESC_IDN_UNIT;
        u[3] = 1; // bLUEnable
        u[10] = 12; // 4096 B logical block size
        u[11..19].copy_from_slice(&30_000_000u64.to_be_bytes());
        let unit = parse_unit_descriptor(0, &u).expect("unit desc");
        assert!(unit.is_enabled());
        assert_eq!(unit.block_size_bytes(), 4096);
        assert_eq!(unit.total_bytes(), 30_000_000 * 4096);

        let mut h = [0u8; 16];
        h[0] = 16;
        h[1] = UFS_DESC_IDN_HEALTH;
        h[2] = 0x01;
        h[3] = 0x02;
        h[4] = 0x03;
        let health = parse_health_descriptor(&h).expect("health desc");
        assert_eq!(health.b_pre_eol_info, 1);

        let mut rc16 = [0u8; 32];
        rc16[0..8].copy_from_slice(&31_260_671u64.to_be_bytes());
        rc16[8..12].copy_from_slice(&4096u32.to_be_bytes());
        let cap = parse_read_capacity_16(&rc16).expect("rc16");
        assert_eq!(cap.block_size, 4096);
        assert_eq!(cap.block_count, 31_260_672);
        assert_eq!(cap.total_bytes, 31_260_672 * 4096);

        let mut sense_upiu = [0u8; 64];
        sense_upiu[7] = 0x02;
        sense_upiu[32] = 0x00;
        sense_upiu[33] = 18;
        sense_upiu[34] = 0x70;
        sense_upiu[36] = 0x05; // ILLEGAL REQUEST
        sense_upiu[46] = 0x21; // LBA OUT OF RANGE
        sense_upiu[47] = 0x00;
        let sense = parse_upiu_sense(&sense_upiu).expect("sense");
        assert_eq!(sense.sense_key, 0x05);
        assert_eq!(sense.asc, 0x21);
    }

    #[test]
    fn gpt_entry_crc_overlap_and_hanoip_partition_protection() {
        let mut disk = build_gpt_disk(
            256,
            &[
                ("userdata", 10, 80, [1; 16]),
                ("system_a", 81, 140, [2; 16]),
                ("indos_persist", 141, 220, [3; 16]),
            ],
        );
        let hdr = parse_gpt_header(&disk[1]).expect("valid primary GPT");
        assert_eq!(ieee_crc32(&disk[2][..hdr.num_part_entries as usize * hdr.part_entry_size as usize]), hdr.part_array_crc32);

        let mut parts = [empty_gpt_part(); 8];
        let mut count = 0usize;
        for chunk in disk[2].chunks_exact(hdr.part_entry_size as usize).take(hdr.num_part_entries as usize) {
            if let Some(p) = parse_gpt_entry(chunk) {
                parts[count] = p;
                count += 1;
            }
        }
        assert_eq!(count, 3);
        assert!(!gpt_partitions_have_overlap(&parts[..count]));

        fn name_str(p: &GptPartitionSummary) -> &str {
            core::str::from_utf8(&p.name_ascii[..p.name_len]).unwrap_or("")
        }
        // Only indos_persist gets a valid write allowlist priority
        assert!(persistent_partition_priority(name_str(&parts[2])).is_some());
        assert!(persistent_partition_priority(name_str(&parts[0])).is_none());
        assert!(persistent_partition_priority(name_str(&parts[1])).is_none());

        // Strict read-only UfsHanoipBlockDevice must reject all writes
        let mut ro_dev = UfsHanoipBlockDevice::new_read_only();
        assert!(ro_dev.is_read_only());
        assert!(ro_dev.write_block(0, &[0u8; 4096]).is_err());

        // Corrupt entry array -> CRC32 mismatch must be caught!
        disk[2][128] ^= 0xFF;
        assert_ne!(
            ieee_crc32(&disk[2][..hdr.num_part_entries as usize * hdr.part_entry_size as usize]),
            hdr.part_array_crc32
        );

        // Overlapping partitions must be rejected!
        parts[1].first_lba = 75;
        assert!(gpt_partitions_have_overlap(&parts[..count]));
    }

    #[test]
    fn sim_block_device_fault_power_loss_and_smp_concurrency() {
        let mut dev = SimBlockDevice::with_blocks(64);
        assert_eq!(dev.block_count(), 64);
        assert_eq!(dev.logical_block_size(), BLOCK_SIZE as u32);

        // Unaligned cross-block read/write
        let msg = b"IndOS M7 cross-block byte payload checking 4K boundary behavior!";
        dev.write_bytes_at(4070, msg).expect("unaligned write");
        let mut out = [0u8; 64];
        dev.read_bytes_at(4070, &mut out[..msg.len()]).expect("unaligned read");
        assert_eq!(&out[..msg.len()], msg);

        // Read/write fault injection & partial write
        dev.fail_write_err = Some("EIO: simulated media defect");
        assert!(dev.write_block(5, &[1u8; BLOCK_SIZE]).is_err());
        dev.fail_write_err = None;
        assert!(dev.write_block(5, &[1u8; BLOCK_SIZE]).is_ok());

        dev.partial_write_bytes = Some(1024);
        let marker = [0xA5u8; BLOCK_SIZE];
        assert!(dev.write_block(7, &marker).is_err());
        let mut partial_rb = [0u8; BLOCK_SIZE];
        dev.read_block(7, &mut partial_rb).unwrap();
        assert_eq!(&partial_rb[..1024], &[0xA5u8; 1024]);
        assert_eq!(&partial_rb[1024..], &[0u8; BLOCK_SIZE - 1024]);

        // Multi-thread SMP concurrent stress via ranked Spinlock
        crate::sync::spinlock::register_host_rank_slot_fn(tls_cpu_slot);
        let shared = Arc::new(crate::sync::Spinlock::new_ranked(
            SimBlockDevice::with_blocks(32),
            crate::sync::LockRank::Storage,
            false,
        ));
        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for tid in 0..4usize {
            let s = shared.clone();
            let b = barrier.clone();
            handles.push(thread::spawn(move || {
                TLS_CPU_SLOT.with(|c| c.set(tid + 1));
                b.wait();
                for iter in 0..25u8 {
                    let lba = (tid * 4 + (iter as usize % 4)) as u64;
                    let pat = [(tid as u8) ^ iter; BLOCK_SIZE];
                    let mut guard = s.lock();
                    guard.write_block(lba, &pat).unwrap();
                    let mut rb = [0u8; BLOCK_SIZE];
                    guard.read_block(lba, &mut rb).unwrap();
                    assert_eq!(rb, pat);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn indfs_scales_past_1024_blocks_and_vfs_ops_enforce_isolation() {
        // 8192 blocks = 32 MiB volume: strictly larger than old 1024-block (4 MiB) limit!
        assert!(INDFS_MAX_TRACKED_BLOCKS >= 8192);
        let mut dev = SimBlockDevice::with_blocks(8192);
        IndFs::format(&mut dev).expect("format 32 MiB");
        let mut fs = IndFs::mount(&mut dev).expect("mount 32 MiB");
        assert_eq!(fs.sb.data_start_block, 13 + 8);
        assert_eq!(fs.sb.total_blocks, 8192);

        // Fill > 1024 blocks in a single large file + read back past block 2000
        let big_size = 5 * 1024 * 1024; // 5 MiB (> 4 MiB old cap!)
        let mut big_buf = vec![0u8; big_size];
        for (i, b) in big_buf.iter_mut().enumerate() {
            *b = ((i >> 12) ^ (i & 0xFF)) as u8;
        }
        fs.write_blob_extent(&mut dev, "big5m.bin", &big_buf).expect("5 MiB blob write");
        let mut big_rb = vec![0u8; big_size];
        let got = fs.read_blob_into(&dev, "big5m.bin", &mut big_rb).expect("5 MiB blob read");
        assert_eq!(got, big_size);
        assert_eq!(big_rb, big_buf);

        // mkdir, create_file_with_perms, append, rename, chmod, stat
        fs.mkdir(&mut dev, "photos", 1, DEFAULT_DIR_PERMS).unwrap();
        fs.create_file_with_perms(&mut dev, "note.txt", 1, 0o600).unwrap();
        fs.append_file(&mut dev, "note.txt", b"hello ").unwrap();
        fs.append_file(&mut dev, "note.txt", b"world").unwrap();
        fs.chmod_file(&mut dev, "note.txt", 0o644).unwrap();
        fs.rename_file(&mut dev, "note.txt", "note2.txt").unwrap();
        let st = fs.stat_file("note2.txt").unwrap();
        assert_eq!(st.size_bytes, 11);
        assert_eq!(st.perms, 0o644);
    }

    #[test]
    fn fsck_recovers_power_loss_and_reconciles_free_counts() {
        let mut dev = SimBlockDevice::with_blocks(256);
        IndFs::format(&mut dev).unwrap();
        {
            let mut fs = IndFs::mount(&mut dev).unwrap();
            let ino = fs.create_file(&mut dev, "good.cfg").unwrap();
            fs.write_file(&mut dev, ino, 0, b"clean=1").unwrap();
            fs.sync_clean(&mut dev).unwrap();
        }
        // Simulate power loss mid-write after 2 block writes
        dev.writes_remaining_before_power_loss = Some(2);
        {
            let mut fs = IndFs::mount(&mut dev).unwrap();
            let _ = fs.write_blob_extent(&mut dev, "torn.tmp", b"partial-data");
        }
        dev.writes_remaining_before_power_loss = None;
        dev.simulate_reboot();

        let report = Fsck::check_and_recover(&mut dev).expect("fsck replay");
        assert!(report.is_clean_now);
        let fs = IndFs::mount(&mut dev).unwrap();
        let ino = fs.stat_file("good.cfg").unwrap().inode_num;
        let mut buf = [0u8; 32];
        let n = fs.read_file(&dev, ino, 0, &mut buf).unwrap();
        assert_eq!(&buf[..n], b"clean=1");
        assert!(fs.sb.free_blocks > 0 && fs.sb.free_blocks < fs.sb.total_blocks);
    }

    #[test]
    fn persist_vfs_fd_lifecycle_and_screenshot_root_cause_errors() {
        let _g = PERSIST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unmount_active_for_test();

        // 1. Unmounted -> StorageNotMounted (explicitly distinct from ENOSPC!)
        let err_unmounted = save_named_blob("shot.png", b"PNGDATA").unwrap_err();
        assert_eq!(
            services::screenshot::classify_storage_err(err_unmounted),
            ScreenshotError::StorageNotMounted
        );
        assert_eq!(persist_health().failure_reason, PersistFailureReason::NotAttempted);

        // 2. Mount 128-block SimBlockDevice & verify FD open/write/read/stat/mkdir/rename/unlink/close
        mount_sim_device_if_absent(128).expect("mount sim");
        assert!(persist_health().mounted);

        let (fd1, _ino) = vfs_fd_open(10, "el0.txt", VFS_O_CREAT | VFS_O_RDWR, 0o600).unwrap();
        assert_eq!(vfs_fd_write(10, fd1, b"abc").unwrap(), 3);
        vfs_fd_close(10, fd1).unwrap();

        let (fd2, _) = vfs_fd_open(10, "el0.txt", VFS_O_RDONLY, 0).unwrap();
        let mut rb = [0u8; 16];
        assert_eq!(vfs_fd_read(10, fd2, &mut rb).unwrap(), 3);
        assert_eq!(&rb[..3], b"abc");
        // Another process (PID 20) cannot read/write PID 10's FD or open 0o600 file for write
        assert!(vfs_fd_read(20, fd2, &mut rb).is_err());
        assert!(vfs_fd_open(20, "el0.txt", VFS_O_WRONLY, 0).is_err());
        vfs_close_all_for_pid(10);
        // After process exit FD cleanup, fd2 is closed
        assert!(vfs_fd_read(10, fd2, &mut rb).is_err());

        vfs_mkdir(10, "sub", 0o755).unwrap();
        vfs_rename(10, "el0.txt", "el0_ren.txt").unwrap();
        assert_eq!(vfs_stat(10, "el0_ren.txt").unwrap().size_bytes, 3);
        let mut entries = [empty_dir_entry(); 16];
        assert!(vfs_readdir(&mut entries).unwrap() >= 2);
        vfs_unlink(10, "el0_ren.txt").unwrap();
        vfs_sync().unwrap();

        // 3. Verify ENOSPC and EROFS classify accurately (no collapsed misdiagnosis)
        assert_eq!(
            services::screenshot::classify_storage_err("ENOSPC: Disk full"),
            ScreenshotError::StorageOutOfSpace
        );
        assert_eq!(
            services::screenshot::classify_storage_err("EROFS: Hanoip read-only"),
            ScreenshotError::StorageReadOnly
        );
        assert_eq!(
            services::screenshot::classify_storage_err("ENOSPC: Inode table full"),
            ScreenshotError::StorageInodeTableFull
        );
        assert_eq!(
            services::screenshot::classify_storage_err("EIO: Media CRC error"),
            ScreenshotError::StorageIoError
        );

        unmount_active_for_test();
    }
}

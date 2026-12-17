//! Kernel VirtIO-MMIO Block Device Driver for QEMU ARM64 `virt`
//!
//! Probes QEMU's 32 VirtIO-MMIO slots (`0x0A00_0000 .. 0x0A00_3E00`, mapped as `DEVICE_MMIO`
//! inside TTBR1 `PageTableManager16K::map_kernel_identity`), initializes the first active block
//! device (`DeviceID == 2`, supporting both legacy v1 and modern v2 MMIO transports), and
//! implements `crate::fs::block::BlockDevice` over 512-byte sectors using 4 KiB IndFS blocks.

use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{compiler_fence, AtomicU16, AtomicU64, Ordering};

use crate::fs::block::{BlockDevice, BLOCK_SIZE};
use crate::sync::Spinlock;

const VIRTIO_MMIO_BASE: usize = 0x0A00_0000;
const VIRTIO_MMIO_STRIDE: usize = 0x200;
const VIRTIO_MMIO_SLOTS: usize = 32;
const VIRTIO_MAGIC: u32 = 0x7472_6976; // "virt"
const VIRTIO_DEV_ID_BLK: u32 = 2;

const SECTOR_SIZE: usize = 512;
const SECTORS_PER_BLOCK: u64 = (BLOCK_SIZE / SECTOR_SIZE) as u64; // 8

// VirtIO-MMIO Register Offsets
const REG_MAGIC_VALUE: usize = 0x000;
const REG_VERSION: usize = 0x004;
const REG_DEVICE_ID: usize = 0x008;
const REG_VENDOR_ID: usize = 0x00C;
const REG_DEVICE_FEATURES: usize = 0x010;
const REG_DEVICE_FEATURES_SEL: usize = 0x014;
const REG_DRIVER_FEATURES: usize = 0x020;
const REG_DRIVER_FEATURES_SEL: usize = 0x024;
const REG_GUEST_PAGE_SIZE: usize = 0x028; // v1 only
const REG_QUEUE_SEL: usize = 0x030;
const REG_QUEUE_NUM_MAX: usize = 0x034;
const REG_QUEUE_NUM: usize = 0x038;
const REG_QUEUE_ALIGN: usize = 0x03C; // v1 only
const REG_QUEUE_PFN: usize = 0x040; // v1 only
const REG_QUEUE_READY: usize = 0x044; // v2 only
const REG_QUEUE_NOTIFY: usize = 0x050;
const REG_INTERRUPT_STATUS: usize = 0x060;
const REG_INTERRUPT_ACK: usize = 0x064;
const REG_STATUS: usize = 0x070;
const REG_QUEUE_DESC_LOW: usize = 0x080;
const REG_QUEUE_DESC_HIGH: usize = 0x084;
const REG_QUEUE_DRIVER_LOW: usize = 0x090;
const REG_QUEUE_DRIVER_HIGH: usize = 0x094;
const REG_QUEUE_DEVICE_LOW: usize = 0x0A0;
const REG_QUEUE_DEVICE_HIGH: usize = 0x0A4;
const REG_CONFIG_CAPACITY_LO: usize = 0x100;
const REG_CONFIG_CAPACITY_HI: usize = 0x104;

// Status Bits
const STATUS_ACKNOWLEDGE: u32 = 1;
const STATUS_DRIVER: u32 = 2;
const STATUS_DRIVER_OK: u32 = 4;
const STATUS_FEATURES_OK: u32 = 8;

// Feature Bits
const VIRTIO_BLK_F_RO: u32 = 1 << 5;
const VIRTIO_BLK_F_FLUSH: u32 = 1 << 9;
const VIRTIO_F_VERSION_1_HI: u32 = 1 << 0; // Bit 32

// Block Request Types
const VIRTIO_BLK_T_IN: u32 = 0;
const VIRTIO_BLK_T_OUT: u32 = 1;
const VIRTIO_BLK_T_FLUSH: u32 = 4;

// Virtqueue Flags & Geometry
const QUEUE_SIZE: usize = 16;
const VIRTQ_DESC_F_NEXT: u16 = 1;
const VIRTQ_DESC_F_WRITE: u16 = 2;

// Fixed offsets inside one 16 KiB DMA page (satisfies legacy QueueAlign=4096 AND v2 alignments)
const OFF_DESC: usize = 0x0000;
const OFF_AVAIL: usize = 0x0100;
const OFF_USED: usize = 0x1000;
const OFF_REQ_HDR: usize = 0x2000;
const OFF_REQ_STATUS: usize = 0x2040;
const OFF_DATA_BUF: usize = 0x2100;
const DMA_USED_SPAN: usize = OFF_DATA_BUF + BLOCK_SIZE; // 0x3100 <= 0x4000 (16 KiB)

const POLL_ITERS_LIMIT: usize = 10_000_000;

#[repr(C)]
#[derive(Clone, Copy)]
struct VirtqDesc {
    addr: u64,
    len: u32,
    flags: u16,
    next: u16,
}

#[repr(C)]
struct VirtqAvail {
    flags: u16,
    idx: u16,
    ring: [u16; QUEUE_SIZE],
    used_event: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VirtqUsedElem {
    id: u32,
    len: u32,
}

#[repr(C)]
struct VirtqUsed {
    flags: u16,
    idx: u16,
    ring: [VirtqUsedElem; QUEUE_SIZE],
    avail_event: u16,
}

#[repr(C)]
struct VirtioBlkReqHdr {
    req_type: u32,
    reserved: u32,
    sector: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtioBlkInfo {
    pub present: bool,
    pub slot: usize,
    pub mmio_phys: usize,
    pub version: u32,
    pub vendor_id: u32,
    pub capacity_sectors: u64,
    pub capacity_blocks_4k: u64,
    pub supports_flush: bool,
    pub read_only: bool,
    pub reads: u64,
    pub writes: u64,
    pub flushes: u64,
}

impl VirtioBlkInfo {
    pub const fn absent() -> Self {
        Self {
            present: false,
            slot: 0,
            mmio_phys: 0,
            version: 0,
            vendor_id: 0,
            capacity_sectors: 0,
            capacity_blocks_4k: 0,
            supports_flush: false,
            read_only: false,
            reads: 0,
            writes: 0,
            flushes: 0,
        }
    }
}

pub struct VirtioMmioBlk {
    initialized: bool,
    slot: usize,
    mmio_phys: usize,
    mmio_virt: usize,
    version: u32,
    vendor_id: u32,
    capacity_sectors: u64,
    supports_flush: bool,
    read_only: bool,
    dma_phys: usize,
    dma_virt: usize,
    avail_idx: AtomicU16,
    last_used_idx: AtomicU16,
    reads: AtomicU64,
    writes: AtomicU64,
    flushes: AtomicU64,
}

impl VirtioMmioBlk {
    pub const fn new() -> Self {
        Self {
            initialized: false,
            slot: 0,
            mmio_phys: 0,
            mmio_virt: 0,
            version: 0,
            vendor_id: 0,
            capacity_sectors: 0,
            supports_flush: false,
            read_only: false,
            dma_phys: 0,
            dma_virt: 0,
            avail_idx: AtomicU16::new(0),
            last_used_idx: AtomicU16::new(0),
            reads: AtomicU64::new(0),
            writes: AtomicU64::new(0),
            flushes: AtomicU64::new(0),
        }
    }

    pub fn info(&self) -> VirtioBlkInfo {
        VirtioBlkInfo {
            present: self.initialized,
            slot: self.slot,
            mmio_phys: self.mmio_phys,
            version: self.version,
            vendor_id: self.vendor_id,
            capacity_sectors: self.capacity_sectors,
            capacity_blocks_4k: self.capacity_sectors / SECTORS_PER_BLOCK,
            supports_flush: self.supports_flush,
            read_only: self.read_only,
            reads: self.reads.load(Ordering::Relaxed),
            writes: self.writes.load(Ordering::Relaxed),
            flushes: self.flushes.load(Ordering::Relaxed),
        }
    }

    #[inline]
    fn mmio_read(&self, offset: usize) -> u32 {
        // SAFETY: `mmio_virt` points inside `PHYS_DIRECT_MAP + 0x0A00_0000..0x0A00_4000`,
        // mapped as 16 KiB `DEVICE_MMIO` by `PageTableManager16K::map_kernel_identity()`.
        unsafe { read_volatile((self.mmio_virt + offset) as *const u32) }
    }

    #[inline]
    fn mmio_write(&self, offset: usize, val: u32) {
        // SAFETY: Same mapped `DEVICE_MMIO` VirtIO slot aperture as `mmio_read`.
        unsafe { write_volatile((self.mmio_virt + offset) as *mut u32, val) }
    }

    /// Clean & invalidate DMA frame range across AArch64 data cache for device visibility.
    #[cfg(target_arch = "aarch64")]
    fn cache_clean_invalidate(virt_start: usize, len: usize) {
        let mut addr = virt_start & !63usize;
        let end = virt_start.saturating_add(len);
        // SAFETY: `virt_start..virt_start+len` lies within an allocated higher-half RAM frame.
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            while addr < end {
                core::arch::asm!("dc civac, {}", in(reg) addr, options(nostack, preserves_flags));
                addr += 64;
            }
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    fn cache_clean_invalidate(_virt_start: usize, _len: usize) {
        compiler_fence(Ordering::SeqCst);
    }

    /// Probes QEMU virt VirtIO-MMIO slots and initializes the first `virtio-blk` device found.
    pub fn probe_and_init(&mut self) -> Result<VirtioBlkInfo, &'static str> {
        if self.initialized {
            return Ok(self.info());
        }
        if env!("INDK_PLATFORM") == "hanoip" {
            return Err("ENODEV: QEMU VirtIO-MMIO skipped on physical SM7150 hardware");
        }

        let mut found: Option<(usize, usize, usize, u32, u32)> = None;
        for slot in 0..VIRTIO_MMIO_SLOTS {
            let mmio_phys = VIRTIO_MMIO_BASE + slot * VIRTIO_MMIO_STRIDE;
            let mmio_virt = crate::mm::PHYS_DIRECT_MAP + mmio_phys;
            // SAFETY: All 32 slots (`0x0A00_0000..0x0A00_4000`) are inside one 16 KiB `DEVICE_MMIO` page.
            let (magic, version, dev_id, vendor_id) = unsafe {
                (
                    read_volatile((mmio_virt + REG_MAGIC_VALUE) as *const u32),
                    read_volatile((mmio_virt + REG_VERSION) as *const u32),
                    read_volatile((mmio_virt + REG_DEVICE_ID) as *const u32),
                    read_volatile((mmio_virt + REG_VENDOR_ID) as *const u32),
                )
            };
            if magic == VIRTIO_MAGIC && dev_id == VIRTIO_DEV_ID_BLK && (version == 1 || version == 2)
            {
                found = Some((slot, mmio_phys, mmio_virt, version, vendor_id));
                break;
            }
        }

        let (slot, mmio_phys, mmio_virt, version, vendor_id) =
            found.ok_or("ENODEV: No VirtIO-MMIO block device attached")?;

        // Allocate a dedicated 16 KiB contiguous physical frame for virtqueue + bounce DMA.
        let dma_frame = crate::mm::FRAME_ALLOCATOR
            .lock()
            .alloc_frame()
            .map_err(|_| "ENOMEM: Unable to allocate 16 KiB VirtIO DMA frame")?;
        let dma_phys = dma_frame.addr();
        let dma_virt = crate::mm::PHYS_DIRECT_MAP + dma_phys;

        // SAFETY: `dma_virt` maps the freshly allocated 16 KiB physical frame exclusively owned here.
        unsafe {
            core::ptr::write_bytes(dma_virt as *mut u8, 0, crate::mm::PAGE_SIZE);
        }

        self.slot = slot;
        self.mmio_phys = mmio_phys;
        self.mmio_virt = mmio_virt;
        self.version = version;
        self.vendor_id = vendor_id;
        self.dma_phys = dma_phys;
        self.dma_virt = dma_virt;
        self.avail_idx.store(0, Ordering::Relaxed);
        self.last_used_idx.store(0, Ordering::Relaxed);

        // 1. Reset device & acknowledge driver handshake.
        self.mmio_write(REG_STATUS, 0);
        compiler_fence(Ordering::SeqCst);
        self.mmio_write(REG_STATUS, STATUS_ACKNOWLEDGE);
        self.mmio_write(REG_STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER);

        // 2. Feature negotiation.
        self.mmio_write(REG_DEVICE_FEATURES_SEL, 0);
        let feat_lo = self.mmio_read(REG_DEVICE_FEATURES);
        self.read_only = (feat_lo & VIRTIO_BLK_F_RO) != 0;
        self.supports_flush = (feat_lo & VIRTIO_BLK_F_FLUSH) != 0;
        if self.read_only {
            self.mmio_write(REG_STATUS, 0);
            return Err("EROFS: Attached VirtIO block disk is read-only");
        }

        let driver_feat_lo = if self.supports_flush { VIRTIO_BLK_F_FLUSH } else { 0 };
        self.mmio_write(REG_DRIVER_FEATURES_SEL, 0);
        self.mmio_write(REG_DRIVER_FEATURES, driver_feat_lo);

        if version == 2 {
            self.mmio_write(REG_DEVICE_FEATURES_SEL, 1);
            let feat_hi = self.mmio_read(REG_DEVICE_FEATURES);
            if (feat_hi & VIRTIO_F_VERSION_1_HI) == 0 {
                self.mmio_write(REG_STATUS, 0);
                return Err("EINVAL: VirtIO v2 device missing VIRTIO_F_VERSION_1");
            }
            self.mmio_write(REG_DRIVER_FEATURES_SEL, 1);
            self.mmio_write(REG_DRIVER_FEATURES, VIRTIO_F_VERSION_1_HI);

            self.mmio_write(
                REG_STATUS,
                STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_FEATURES_OK,
            );
            if (self.mmio_read(REG_STATUS) & STATUS_FEATURES_OK) == 0 {
                self.mmio_write(REG_STATUS, 0);
                return Err("EINVAL: VirtIO device rejected negotiated features");
            }
        } else {
            self.mmio_write(REG_GUEST_PAGE_SIZE, BLOCK_SIZE as u32);
        }

        // 3. Configure Virtqueue 0 (`QUEUE_SIZE = 16`).
        self.mmio_write(REG_QUEUE_SEL, 0);
        let max_q = self.mmio_read(REG_QUEUE_NUM_MAX);
        if max_q < QUEUE_SIZE as u32 {
            self.mmio_write(REG_STATUS, 0);
            return Err("EINVAL: VirtIO QueueNumMax too small");
        }
        self.mmio_write(REG_QUEUE_NUM, QUEUE_SIZE as u32);

        if version == 2 {
            let desc_p = (dma_phys + OFF_DESC) as u64;
            let avail_p = (dma_phys + OFF_AVAIL) as u64;
            let used_p = (dma_phys + OFF_USED) as u64;
            self.mmio_write(REG_QUEUE_DESC_LOW, desc_p as u32);
            self.mmio_write(REG_QUEUE_DESC_HIGH, (desc_p >> 32) as u32);
            self.mmio_write(REG_QUEUE_DRIVER_LOW, avail_p as u32);
            self.mmio_write(REG_QUEUE_DRIVER_HIGH, (avail_p >> 32) as u32);
            self.mmio_write(REG_QUEUE_DEVICE_LOW, used_p as u32);
            self.mmio_write(REG_QUEUE_DEVICE_HIGH, (used_p >> 32) as u32);
            self.mmio_write(REG_QUEUE_READY, 1);
        } else {
            self.mmio_write(REG_QUEUE_ALIGN, BLOCK_SIZE as u32);
            self.mmio_write(REG_QUEUE_PFN, (dma_phys / BLOCK_SIZE) as u32);
        }

        Self::cache_clean_invalidate(dma_virt, DMA_USED_SPAN);

        // 4. Read capacity from device config and finish handshake (`DRIVER_OK`).
        let cap_lo = self.mmio_read(REG_CONFIG_CAPACITY_LO) as u64;
        let cap_hi = self.mmio_read(REG_CONFIG_CAPACITY_HI) as u64;
        self.capacity_sectors = cap_lo | (cap_hi << 32);

        let final_status = if version == 2 {
            STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_FEATURES_OK | STATUS_DRIVER_OK
        } else {
            STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_DRIVER_OK
        };
        self.mmio_write(REG_STATUS, final_status);

        if self.capacity_sectors < SECTORS_PER_BLOCK * 16 {
            self.mmio_write(REG_STATUS, 0);
            return Err("ENOSPC: VirtIO disk too small (< 64 KiB)");
        }

        self.initialized = true;
        Ok(self.info())
    }

    fn execute_io(
        &self,
        req_type: u32,
        sector: u64,
        write_src: Option<&[u8; BLOCK_SIZE]>,
        read_dst: Option<&mut [u8; BLOCK_SIZE]>,
    ) -> Result<(), &'static str> {
        if !self.initialized {
            return Err("ENODEV: VirtIO block device not initialized");
        }

        let has_data = matches!(req_type, VIRTIO_BLK_T_IN | VIRTIO_BLK_T_OUT);
        if has_data && sector.saturating_add(SECTORS_PER_BLOCK) > self.capacity_sectors {
            return Err("EIO: Block request exceeds VirtIO disk capacity");
        }

        let hdr_virt = (self.dma_virt + OFF_REQ_HDR) as *mut VirtioBlkReqHdr;
        let status_virt = (self.dma_virt + OFF_REQ_STATUS) as *mut u8;
        let data_virt = (self.dma_virt + OFF_DATA_BUF) as *mut u8;
        let descs = (self.dma_virt + OFF_DESC) as *mut VirtqDesc;
        let avail = (self.dma_virt + OFF_AVAIL) as *mut VirtqAvail;
        let used = (self.dma_virt + OFF_USED) as *const VirtqUsed;

        // SAFETY: All DMA structures reside inside the single 16 KiB frame owned exclusively
        // by `VIRTIO_BLK_DEVICE` under spinlock mutual exclusion; device does not run descriptors
        // until `QueueNotify` after cache maintenance and `dsb sy`.
        unsafe {
            write_volatile(
                hdr_virt,
                VirtioBlkReqHdr {
                    req_type,
                    reserved: 0,
                    sector,
                },
            );
            write_volatile(status_virt, 0xFF);

            if let Some(src) = write_src {
                core::ptr::copy_nonoverlapping(src.as_ptr(), data_virt, BLOCK_SIZE);
            }

            if has_data {
                let data_flags = if req_type == VIRTIO_BLK_T_IN {
                    VIRTQ_DESC_F_NEXT | VIRTQ_DESC_F_WRITE
                } else {
                    VIRTQ_DESC_F_NEXT
                };
                write_volatile(
                    descs.add(0),
                    VirtqDesc {
                        addr: (self.dma_phys + OFF_REQ_HDR) as u64,
                        len: core::mem::size_of::<VirtioBlkReqHdr>() as u32,
                        flags: VIRTQ_DESC_F_NEXT,
                        next: 1,
                    },
                );
                write_volatile(
                    descs.add(1),
                    VirtqDesc {
                        addr: (self.dma_phys + OFF_DATA_BUF) as u64,
                        len: BLOCK_SIZE as u32,
                        flags: data_flags,
                        next: 2,
                    },
                );
                write_volatile(
                    descs.add(2),
                    VirtqDesc {
                        addr: (self.dma_phys + OFF_REQ_STATUS) as u64,
                        len: 1,
                        flags: VIRTQ_DESC_F_WRITE,
                        next: 0,
                    },
                );
            } else {
                write_volatile(
                    descs.add(0),
                    VirtqDesc {
                        addr: (self.dma_phys + OFF_REQ_HDR) as u64,
                        len: core::mem::size_of::<VirtioBlkReqHdr>() as u32,
                        flags: VIRTQ_DESC_F_NEXT,
                        next: 1,
                    },
                );
                write_volatile(
                    descs.add(1),
                    VirtqDesc {
                        addr: (self.dma_phys + OFF_REQ_STATUS) as u64,
                        len: 1,
                        flags: VIRTQ_DESC_F_WRITE,
                        next: 0,
                    },
                );
            }

            let cur_avail = self.avail_idx.load(Ordering::Relaxed);
            let ring_slot = (cur_avail as usize) % QUEUE_SIZE;
            write_volatile(&mut (*avail).ring[ring_slot], 0);
            Self::cache_clean_invalidate(self.dma_virt, DMA_USED_SPAN);

            let next_avail = cur_avail.wrapping_add(1);
            self.avail_idx.store(next_avail, Ordering::Relaxed);
            write_volatile(&mut (*avail).idx, next_avail);
            Self::cache_clean_invalidate(self.dma_virt + OFF_AVAIL, 64);

            self.mmio_write(REG_QUEUE_NOTIFY, 0);

            let prev_used = self.last_used_idx.load(Ordering::Relaxed);
            let mut iters = 0usize;
            loop {
                Self::cache_clean_invalidate(self.dma_virt + OFF_USED, 128);
                let cur_used = read_volatile(&(*used).idx);
                if cur_used != prev_used {
                    self.last_used_idx.store(cur_used, Ordering::Relaxed);
                    break;
                }
                iters += 1;
                if iters >= POLL_ITERS_LIMIT {
                    return Err("ETIMEDOUT: VirtIO-MMIO block request timed out");
                }
                core::hint::spin_loop();
            }

            let isr = self.mmio_read(REG_INTERRUPT_STATUS);
            if isr != 0 {
                self.mmio_write(REG_INTERRUPT_ACK, isr);
            }

            Self::cache_clean_invalidate(self.dma_virt + OFF_REQ_STATUS, DMA_USED_SPAN - OFF_REQ_STATUS);
            let status_byte = read_volatile(status_virt);
            if status_byte != 0 {
                return Err("EIO: VirtIO-BLK request returned non-zero status");
            }

            if let Some(dst) = read_dst {
                core::ptr::copy_nonoverlapping(data_virt, dst.as_mut_ptr(), BLOCK_SIZE);
            }
        }

        match req_type {
            VIRTIO_BLK_T_IN => { self.reads.fetch_add(1, Ordering::Relaxed); }
            VIRTIO_BLK_T_OUT => { self.writes.fetch_add(1, Ordering::Relaxed); }
            VIRTIO_BLK_T_FLUSH => { self.flushes.fetch_add(1, Ordering::Relaxed); }
            _ => {}
        }
        Ok(())
    }
}

impl BlockDevice for VirtioMmioBlk {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        let sector = block_idx
            .checked_mul(SECTORS_PER_BLOCK)
            .ok_or("EINVAL: Block index overflow")?;
        self.execute_io(VIRTIO_BLK_T_IN, sector, None, Some(buf))
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        let sector = block_idx
            .checked_mul(SECTORS_PER_BLOCK)
            .ok_or("EINVAL: Block index overflow")?;
        self.execute_io(VIRTIO_BLK_T_OUT, sector, Some(buf), None)
    }

    fn block_count(&self) -> u64 {
        if self.initialized {
            self.capacity_sectors / SECTORS_PER_BLOCK
        } else {
            0
        }
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        if !self.initialized {
            return Err("ENODEV: VirtIO block device not initialized");
        }
        if self.supports_flush {
            self.execute_io(VIRTIO_BLK_T_FLUSH, 0, None, None)?;
        } else {
            self.flushes.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Global VirtIO-MMIO block device driver protected by kernel spinlock.
pub static VIRTIO_BLK_DEVICE: Spinlock<VirtioMmioBlk> =
    Spinlock::new_ranked(VirtioMmioBlk::new(), crate::sync::LockRank::Storage, false);

/// Probes and returns live VirtIO block device telemetry (initializes if uninitialized).
pub fn init_virtio_blk() -> Result<VirtioBlkInfo, &'static str> {
    VIRTIO_BLK_DEVICE.lock().probe_and_init()
}

pub fn virtio_blk_info() -> VirtioBlkInfo {
    VIRTIO_BLK_DEVICE.lock().info()
}

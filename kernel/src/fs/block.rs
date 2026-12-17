//! Block Storage Device Abstraction, In-Memory Emulator & Deterministic Crash Simulator
//! Compliant with Bible §8.10 (SP-25), Rule N-01, Rule N-04, and Invariant INV-FS-001.

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use crate::sync::Spinlock;

pub const BLOCK_SIZE: usize = 4096;
pub const TOTAL_DEVICE_BLOCKS: usize = 32; // 32 * 4KB = 128 KB in BSS

/// Common hardware-independent block device interface for storage drivers & IndFS.
pub trait BlockDevice {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str>;
    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str>;
    fn block_count(&self) -> u64;

    fn logical_block_size(&self) -> u32 {
        BLOCK_SIZE as u32
    }

    fn is_ready(&self) -> bool {
        self.block_count() > 0
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn read_blocks(&self, start_block: u64, count: usize, out: &mut [u8]) -> Result<(), &'static str> {
        let need = count.checked_mul(BLOCK_SIZE).ok_or("EINVAL: Byte count overflow")?;
        if out.len() < need {
            return Err("EINVAL: Output buffer smaller than block read span");
        }
        let end = start_block.checked_add(count as u64).ok_or("EINVAL: Block LBA overflow")?;
        if end > self.block_count() {
            return Err("EINVAL: Multi-block read exceeds capacity");
        }
        let mut tmp = [0u8; BLOCK_SIZE];
        for i in 0..count {
            self.read_block(start_block + i as u64, &mut tmp)?;
            let off = i * BLOCK_SIZE;
            out[off..off + BLOCK_SIZE].copy_from_slice(&tmp);
        }
        Ok(())
    }

    fn write_blocks(&mut self, start_block: u64, count: usize, data: &[u8]) -> Result<(), &'static str> {
        if self.is_read_only() {
            return Err("EROFS: Block device is read-only");
        }
        let need = count.checked_mul(BLOCK_SIZE).ok_or("EINVAL: Byte count overflow")?;
        if data.len() < need {
            return Err("EINVAL: Input buffer smaller than block write span");
        }
        let end = start_block.checked_add(count as u64).ok_or("EINVAL: Block LBA overflow")?;
        if end > self.block_count() {
            return Err("EINVAL: Multi-block write exceeds capacity");
        }
        let mut tmp = [0u8; BLOCK_SIZE];
        for i in 0..count {
            let off = i * BLOCK_SIZE;
            tmp.copy_from_slice(&data[off..off + BLOCK_SIZE]);
            self.write_block(start_block + i as u64, &tmp)?;
        }
        Ok(())
    }

    /// Reads arbitrary byte range across unaligned block boundaries.
    fn read_bytes_at(&self, byte_offset: u64, out: &mut [u8]) -> Result<usize, &'static str> {
        let total_bytes = self.block_count().saturating_mul(BLOCK_SIZE as u64);
        if byte_offset >= total_bytes || out.is_empty() {
            return Ok(0);
        }
        let avail = (total_bytes - byte_offset) as usize;
        let want = out.len().min(avail);
        let mut blk_buf = [0u8; BLOCK_SIZE];
        let mut copied = 0usize;
        while copied < want {
            let abs = byte_offset + copied as u64;
            let blk = abs / (BLOCK_SIZE as u64);
            let in_blk = (abs % (BLOCK_SIZE as u64)) as usize;
            let take = (BLOCK_SIZE - in_blk).min(want - copied);
            self.read_block(blk, &mut blk_buf)?;
            out[copied..copied + take].copy_from_slice(&blk_buf[in_blk..in_blk + take]);
            copied += take;
        }
        Ok(copied)
    }

    /// Writes arbitrary byte range safely across unaligned boundaries (read-modify-write).
    fn write_bytes_at(&mut self, byte_offset: u64, data: &[u8]) -> Result<usize, &'static str> {
        if self.is_read_only() {
            return Err("EROFS: Block device is read-only");
        }
        let total_bytes = self.block_count().saturating_mul(BLOCK_SIZE as u64);
        let end = byte_offset.checked_add(data.len() as u64).ok_or("EINVAL: Offset overflow")?;
        if end > total_bytes {
            return Err("ENOSPC: Write exceeds device byte capacity");
        }
        let mut blk_buf = [0u8; BLOCK_SIZE];
        let mut written = 0usize;
        while written < data.len() {
            let abs = byte_offset + written as u64;
            let blk = abs / (BLOCK_SIZE as u64);
            let in_blk = (abs % (BLOCK_SIZE as u64)) as usize;
            let take = (BLOCK_SIZE - in_blk).min(data.len() - written);
            if in_blk != 0 || take < BLOCK_SIZE {
                self.read_block(blk, &mut blk_buf)?;
            }
            blk_buf[in_blk..in_blk + take].copy_from_slice(&data[written..written + take]);
            self.write_block(blk, &blk_buf)?;
            written += take;
        }
        Ok(written)
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        Ok(())
    }
}

impl BlockDevice for MemBlockDevice {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        MemBlockDevice::read_block(self, block_idx, buf)
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        MemBlockDevice::write_block(self, block_idx, buf)
    }

    fn block_count(&self) -> u64 {
        MemBlockDevice::block_count(self)
    }
}

impl<T: BlockDevice> BlockDevice for crate::sync::spinlock::SpinlockGuard<'_, T> {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        (**self).read_block(block_idx, buf)
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        (**self).write_block(block_idx, buf)
    }

    fn block_count(&self) -> u64 {
        (**self).block_count()
    }

    fn logical_block_size(&self) -> u32 {
        (**self).logical_block_size()
    }

    fn is_ready(&self) -> bool {
        (**self).is_ready()
    }

    fn is_read_only(&self) -> bool {
        (**self).is_read_only()
    }

    fn read_blocks(&self, start_block: u64, count: usize, out: &mut [u8]) -> Result<(), &'static str> {
        (**self).read_blocks(start_block, count, out)
    }

    fn write_blocks(&mut self, start_block: u64, count: usize, data: &[u8]) -> Result<(), &'static str> {
        (**self).write_blocks(start_block, count, data)
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        (**self).flush()
    }
}

/// Deterministic, scalable simulated block device with write-budget crash injection (`M7`).
/// Simulates power loss at exact write `fail_after_writes`, read/write/timeout faults, and reboot persistence.
pub struct SimBlockDevice {
    blocks: Vec<[u8; BLOCK_SIZE]>,
    pub read_only: bool,
    pub fail_read_err: Option<&'static str>,
    pub fail_write_err: Option<&'static str>,
    pub fail_flush_err: Option<&'static str>,
    pub writes_remaining_before_power_loss: Option<usize>,
    pub partial_write_bytes: Option<usize>,
    pub reads: u64,
    pub writes: u64,
    pub flushes: u64,
}

impl SimBlockDevice {
    pub fn with_blocks(count: usize) -> Self {
        Self {
            blocks: vec![[0u8; BLOCK_SIZE]; count],
            read_only: false,
            fail_read_err: None,
            fail_write_err: None,
            fail_flush_err: None,
            writes_remaining_before_power_loss: None,
            partial_write_bytes: None,
            reads: 0,
            writes: 0,
            flushes: 0,
        }
    }

    pub fn corrupt_byte(&mut self, block_idx: u64, byte_offset: usize) -> Result<(), &'static str> {
        let idx = block_idx as usize;
        if idx >= self.blocks.len() || byte_offset >= BLOCK_SIZE {
            return Err("EINVAL: Corrupt target out of bounds");
        }
        self.blocks[idx][byte_offset] ^= 0xFF;
        Ok(())
    }

    /// Simulates cold reboot (clears transient error injections, preserves persisted flash blocks).
    pub fn simulate_reboot(&mut self) {
        self.fail_read_err = None;
        self.fail_write_err = None;
        self.fail_flush_err = None;
        self.writes_remaining_before_power_loss = None;
        self.partial_write_bytes = None;
    }
}

impl BlockDevice for SimBlockDevice {
    fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        if let Some(err) = self.fail_read_err {
            return Err(err);
        }
        let idx = block_idx as usize;
        if idx >= self.blocks.len() {
            return Err("EINVAL: Block index out of bounds");
        }
        buf.copy_from_slice(&self.blocks[idx]);
        Ok(())
    }

    fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        if self.read_only {
            return Err("EROFS: Simulated block device is read-only");
        }
        if let Some(err) = self.fail_write_err {
            return Err(err);
        }
        if let Some(rem) = self.writes_remaining_before_power_loss {
            if rem == 0 {
                return Err("EIO: Simulated sudden power loss during block write");
            }
            self.writes_remaining_before_power_loss = Some(rem - 1);
        }
        let idx = block_idx as usize;
        if idx >= self.blocks.len() {
            return Err("EINVAL: Block index out of bounds");
        }
        if let Some(partial) = self.partial_write_bytes.take() {
            let n = partial.min(BLOCK_SIZE);
            self.blocks[idx][..n].copy_from_slice(&buf[..n]);
            return Err("EIO: Simulated torn/partial block write");
        }
        self.blocks[idx].copy_from_slice(buf);
        self.writes = self.writes.saturating_add(1);
        Ok(())
    }

    fn block_count(&self) -> u64 {
        self.blocks.len() as u64
    }

    fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        if let Some(err) = self.fail_flush_err {
            return Err(err);
        }
        self.flushes = self.flushes.saturating_add(1);
        Ok(())
    }
}

/// In-memory block device simulating physical NVMe / eMMC storage with fault injection
pub struct MemBlockDevice {
    storage: [[u8; BLOCK_SIZE]; TOTAL_DEVICE_BLOCKS],
}

impl MemBlockDevice {
    pub const fn new() -> Self {
        Self {
            storage: [[0u8; BLOCK_SIZE]; TOTAL_DEVICE_BLOCKS],
        }
    }

    /// Read raw 4KB block from device
    pub fn read_block(&self, block_idx: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        let idx = block_idx as usize;
        if idx >= TOTAL_DEVICE_BLOCKS {
            return Err("EIO: Block index out of range");
        }
        buf.copy_from_slice(&self.storage[idx]);
        Ok(())
    }

    /// Write raw 4KB block to device
    pub fn write_block(&mut self, block_idx: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        let idx = block_idx as usize;
        if idx >= TOTAL_DEVICE_BLOCKS {
            return Err("EIO: Block index out of range");
        }
        self.storage[idx].copy_from_slice(buf);
        Ok(())
    }

    /// Fault injection helper: flips a bit at a specific block offset to simulate silent media corruption (INV-FS-001)
    pub fn corrupt_byte(&mut self, block_idx: u64, byte_offset: usize) -> Result<(), &'static str> {
        let idx = block_idx as usize;
        if idx >= TOTAL_DEVICE_BLOCKS {
            return Err("EIO: Block index out of range");
        }
        if byte_offset >= BLOCK_SIZE {
            return Err("EIO: Byte offset out of range");
        }
        self.storage[idx][byte_offset] ^= 0xFF; // Invert byte to guarantee checksum failure
        Ok(())
    }

    pub fn block_count(&self) -> u64 {
        TOTAL_DEVICE_BLOCKS as u64
    }
}

/// Global in-memory block device singleton stored in BSS (zero stack consumption)
pub static MEM_BLOCK_DEVICE: Spinlock<MemBlockDevice> = Spinlock::new(MemBlockDevice::new());

/// Dedicated crash-simulation block device singleton stored in BSS for golden-image testing
pub static CRASH_BLOCK_DEVICE: Spinlock<MemBlockDevice> = Spinlock::new(MemBlockDevice::new());

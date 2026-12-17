//! IndFS Core Implementation: Superblock, Inode Management, and Checksummed Storage
//! Compliant with Bible §8.10 (SP-25), INDOS-SPEC-INDFS-01, Rule N-01, Rule N-04, and Invariant INV-FS-001.

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use crate::fs::block::{BlockDevice, BLOCK_SIZE};
use crate::fs::crc32::crc32c;
use crate::fs::journal::{Journal, OP_WRITE_BLOCK, OP_WRITE_INODE};

pub const INDFS_MAGIC: [u8; 8] = *b"INDFS01\0";
pub const INDFS_VERSION: u32 = 1;
pub const INDFS_MAX_TRACKED_BLOCKS: usize = 65_536; // Up to 256 MiB CRC32C-tracked per volume
pub const INDFS_LEGACY_TRACKED_BLOCKS: usize = 1024;

pub const SUPERBLOCK_BLOCK_NUM: u64 = 1;
pub const JOURNAL_START_BLOCK: u64 = 3;
pub const JOURNAL_BLOCK_COUNT: u32 = 8;
pub const INODE_TABLE_BLOCK: u64 = 12;
pub const CHECKSUM_TABLE_BLOCK: u64 = 13;
pub const DATA_START_BLOCK: u64 = 14;
pub const MAX_INODES: usize = 64; // 64 * 64B = 4096B (fits 1:1 in INODE_TABLE_BLOCK)

pub const INODE_TYPE_FILE: u16 = 1;
pub const INODE_TYPE_DIR: u16 = 2;
pub const DEFAULT_FILE_PERMS: u16 = 0o644;
pub const DEFAULT_DIR_PERMS: u16 = 0o755;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndFsFileStat {
    pub inode_num: u32,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub block_num: u64,
    pub blocks_allocated: u64,
    pub perms: u16,
    pub owner_pid: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct IndFsDirEntry {
    pub inode_num: u32,
    pub is_dir: bool,
    pub perms: u16,
    pub owner_pid: u32,
    pub size_bytes: u64,
    pub name: [u8; 24],
    pub name_len: u8,
}

/// On-disk IndFS Superblock structure
#[derive(Clone, Copy, Debug)]
pub struct Superblock {
    pub magic: [u8; 8],
    pub version: u32,
    pub block_size: u32,
    pub total_blocks: u64,
    pub free_blocks: u64,
    pub total_inodes: u32,
    pub free_inodes: u32,
    pub journal_start_block: u64,
    pub journal_block_count: u32,
    pub inode_table_block: u64,
    pub root_inode: u32,
    pub clean_unmount: u8,
    pub crc32c: u32,
    pub data_start_block: u64,
}

impl Superblock {
    #[inline]
    pub fn compute_data_start_for(total_blocks: u64) -> u64 {
        if total_blocks <= INDFS_LEGACY_TRACKED_BLOCKS as u64 {
            DATA_START_BLOCK
        } else {
            let tracked = core::cmp::min(total_blocks as usize, INDFS_MAX_TRACKED_BLOCKS);
            let chk_blocks = (tracked.div_ceil(1024)) as u64;
            CHECKSUM_TABLE_BLOCK.saturating_add(chk_blocks)
        }
    }

    #[inline]
    pub fn effective_data_start(&self) -> u64 {
        if self.data_start_block >= DATA_START_BLOCK && self.data_start_block < self.total_blocks {
            self.data_start_block
        } else {
            DATA_START_BLOCK
        }
    }

    pub fn new(total_blocks: u64) -> Self {
        let data_start = Self::compute_data_start_for(total_blocks);
        let mut sb = Self {
            magic: INDFS_MAGIC,
            version: INDFS_VERSION,
            block_size: BLOCK_SIZE as u32,
            total_blocks,
            free_blocks: total_blocks.saturating_sub(data_start),
            total_inodes: MAX_INODES as u32,
            free_inodes: (MAX_INODES - 1) as u32,
            journal_start_block: JOURNAL_START_BLOCK,
            journal_block_count: JOURNAL_BLOCK_COUNT,
            inode_table_block: INODE_TABLE_BLOCK,
            root_inode: 1,
            clean_unmount: 1,
            crc32c: 0,
            data_start_block: data_start,
        };
        sb.crc32c = sb.compute_checksum();
        sb
    }

    pub fn compute_checksum(&self) -> u32 {
        let mut buf = [0u8; 64];
        buf[0..8].copy_from_slice(&self.magic);
        buf[8..12].copy_from_slice(&self.version.to_le_bytes());
        buf[12..16].copy_from_slice(&self.block_size.to_le_bytes());
        buf[16..24].copy_from_slice(&self.total_blocks.to_le_bytes());
        buf[24..32].copy_from_slice(&self.free_blocks.to_le_bytes());
        buf[32..36].copy_from_slice(&self.total_inodes.to_le_bytes());
        buf[36..40].copy_from_slice(&self.free_inodes.to_le_bytes());
        buf[40..48].copy_from_slice(&self.journal_start_block.to_le_bytes());
        buf[48..52].copy_from_slice(&self.journal_block_count.to_le_bytes());
        buf[52..60].copy_from_slice(&self.inode_table_block.to_le_bytes());
        buf[60..64].copy_from_slice(&self.root_inode.to_le_bytes());

        crc32c(&buf)
    }

    pub fn serialize(&self, buf: &mut [u8; BLOCK_SIZE]) {
        buf.fill(0);
        buf[0..8].copy_from_slice(&self.magic);
        buf[8..12].copy_from_slice(&self.version.to_le_bytes());
        buf[12..16].copy_from_slice(&self.block_size.to_le_bytes());
        buf[16..24].copy_from_slice(&self.total_blocks.to_le_bytes());
        buf[24..32].copy_from_slice(&self.free_blocks.to_le_bytes());
        buf[32..36].copy_from_slice(&self.total_inodes.to_le_bytes());
        buf[36..40].copy_from_slice(&self.free_inodes.to_le_bytes());
        buf[40..48].copy_from_slice(&self.journal_start_block.to_le_bytes());
        buf[48..52].copy_from_slice(&self.journal_block_count.to_le_bytes());
        buf[52..60].copy_from_slice(&self.inode_table_block.to_le_bytes());
        buf[60..64].copy_from_slice(&self.root_inode.to_le_bytes());
        buf[64] = self.clean_unmount;
        buf[68..72].copy_from_slice(&self.crc32c.to_le_bytes());
        buf[72..80].copy_from_slice(&self.data_start_block.to_le_bytes());
    }

    pub fn deserialize(buf: &[u8; BLOCK_SIZE]) -> Result<Self, &'static str> {
        let mut magic = [0u8; 8];
        magic.copy_from_slice(&buf[0..8]);
        if magic != INDFS_MAGIC {
            return Err("EINVAL: Invalid IndFS superblock magic");
        }

        let version = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let block_size = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
        let total_blocks = u64::from_le_bytes([buf[16], buf[17], buf[18], buf[19], buf[20], buf[21], buf[22], buf[23]]);
        let free_blocks = u64::from_le_bytes([buf[24], buf[25], buf[26], buf[27], buf[28], buf[29], buf[30], buf[31]]);
        let total_inodes = u32::from_le_bytes([buf[32], buf[33], buf[34], buf[35]]);
        let free_inodes = u32::from_le_bytes([buf[36], buf[37], buf[38], buf[39]]);
        let journal_start_block = u64::from_le_bytes([buf[40], buf[41], buf[42], buf[43], buf[44], buf[45], buf[46], buf[47]]);
        let journal_block_count = u32::from_le_bytes([buf[48], buf[49], buf[50], buf[51]]);
        let inode_table_block = u64::from_le_bytes([buf[52], buf[53], buf[54], buf[55], buf[56], buf[57], buf[58], buf[59]]);
        let root_inode = u32::from_le_bytes([buf[60], buf[61], buf[62], buf[63]]);
        let clean_unmount = buf[64];
        let stored_crc = u32::from_le_bytes([buf[68], buf[69], buf[70], buf[71]]);
        let raw_data_start = u64::from_le_bytes([buf[72], buf[73], buf[74], buf[75], buf[76], buf[77], buf[78], buf[79]]);
        let data_start_block = if raw_data_start >= DATA_START_BLOCK && raw_data_start < total_blocks {
            raw_data_start
        } else {
            DATA_START_BLOCK
        };

        let sb = Self {
            magic,
            version,
            block_size,
            total_blocks,
            free_blocks,
            total_inodes,
            free_inodes,
            journal_start_block,
            journal_block_count,
            inode_table_block,
            root_inode,
            clean_unmount,
            crc32c: stored_crc,
            data_start_block,
        };

        if sb.compute_checksum() != stored_crc {
            return Err("EIO: Superblock CRC32C checksum mismatch (INV-FS-001)");
        }

        Ok(sb)
    }
}

/// On-disk Inode structure (64 bytes)
#[derive(Clone, Copy, Debug)]
pub struct Inode {
    pub inode_number: u32,
    pub mode: u16, // 1 = regular file, 2 = directory
    pub size_bytes: u64,
    pub block_num: u64, // direct block pointer
    pub cap_badge: u64,
    pub name: [u8; 24],
    pub name_len: u8,
    pub crc32c: u32,
}

impl Inode {
    pub const fn empty() -> Self {
        Self {
            inode_number: 0,
            mode: 0,
            size_bytes: 0,
            block_num: 0,
            cap_badge: 0,
            name: [0u8; 24],
            name_len: 0,
            crc32c: 0,
        }
    }

    #[inline]
    pub const fn file_type(&self) -> u16 {
        let low = self.mode & 0x0F;
        if low == 0 { self.mode } else { low }
    }

    #[inline]
    pub const fn is_dir(&self) -> bool {
        self.file_type() == INODE_TYPE_DIR
    }

    #[inline]
    pub const fn is_regular_file(&self) -> bool {
        self.file_type() == INODE_TYPE_FILE
    }

    #[inline]
    pub const fn encode_mode(ftype: u16, perms: u16) -> u16 {
        (ftype & 0x0F) | ((perms & 0x0FFF) << 4)
    }

    #[inline]
    pub const fn perms(&self) -> u16 {
        let raw = self.mode >> 4;
        if raw == 0 {
            if self.is_dir() { DEFAULT_DIR_PERMS } else { DEFAULT_FILE_PERMS }
        } else {
            raw
        }
    }

    #[inline]
    pub const fn owner_pid(&self) -> u32 {
        (self.cap_badge >> 32) as u32
    }

    #[inline]
    pub fn set_owner_pid(&mut self, pid: u32) {
        self.cap_badge = (self.cap_badge & 0xFFFF_FFFF) | ((pid as u64) << 32);
    }

    #[inline]
    pub fn set_perms(&mut self, perms: u16) {
        self.mode = Self::encode_mode(self.file_type(), perms);
    }

    #[inline]
    pub fn check_access(&self, caller_pid: u32, need_write: bool) -> bool {
        let owner = self.owner_pid();
        if owner == 0 || caller_pid == 0 || caller_pid == owner {
            return true;
        }
        let p = self.perms();
        if need_write {
            (p & 0o022) != 0
        } else {
            (p & 0o044) != 0
        }
    }

    pub fn compute_checksum(&self) -> u32 {
        let mut buf = [0u8; 60];
        buf[0..4].copy_from_slice(&self.inode_number.to_le_bytes());
        buf[4..6].copy_from_slice(&self.mode.to_le_bytes());
        buf[6..14].copy_from_slice(&self.size_bytes.to_le_bytes());
        buf[14..22].copy_from_slice(&self.block_num.to_le_bytes());
        buf[22..30].copy_from_slice(&self.cap_badge.to_le_bytes());
        buf[30..54].copy_from_slice(&self.name);
        buf[54] = self.name_len;
        crc32c(&buf)
    }

    pub fn serialize(&self, buf: &mut [u8]) {
        buf[0..4].copy_from_slice(&self.inode_number.to_le_bytes());
        buf[4..6].copy_from_slice(&self.mode.to_le_bytes());
        buf[6..14].copy_from_slice(&self.size_bytes.to_le_bytes());
        buf[14..22].copy_from_slice(&self.block_num.to_le_bytes());
        buf[22..30].copy_from_slice(&self.cap_badge.to_le_bytes());
        buf[30..54].copy_from_slice(&self.name);
        buf[54] = self.name_len;
        buf[56..60].copy_from_slice(&self.crc32c.to_le_bytes());
    }

    pub fn deserialize(buf: &[u8]) -> Option<Self> {
        let inode_number = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if inode_number == 0 {
            return None;
        }
        let mode = u16::from_le_bytes([buf[4], buf[5]]);
        let size_bytes = u64::from_le_bytes([buf[6], buf[7], buf[8], buf[9], buf[10], buf[11], buf[12], buf[13]]);
        let block_num = u64::from_le_bytes([buf[14], buf[15], buf[16], buf[17], buf[18], buf[19], buf[20], buf[21]]);
        let cap_badge = u64::from_le_bytes([buf[22], buf[23], buf[24], buf[25], buf[26], buf[27], buf[28], buf[29]]);
        let mut name = [0u8; 24];
        name.copy_from_slice(&buf[30..54]);
        let name_len = buf[54];
        let stored_crc = u32::from_le_bytes([buf[56], buf[57], buf[58], buf[59]]);

        let inode = Self {
            inode_number,
            mode,
            size_bytes,
            block_num,
            cap_badge,
            name,
            name_len,
            crc32c: stored_crc,
        };

        if inode.compute_checksum() == stored_crc {
            Some(inode)
        } else {
            None
        }
    }
}

/// IndFS Persistent Filesystem Manager (scalable CRC32C checksums & extents, device passed by reference)
pub struct IndFs {
    pub sb: Superblock,
    pub journal: Journal,
    pub inodes: [Inode; MAX_INODES],
    pub block_checksums: Vec<u32>,
    pub is_mounted: bool,
}

impl IndFs {
    #[inline]
    fn tracked_blocks_limit(&self) -> usize {
        self.block_checksums.len()
    }

    #[inline]
    pub fn data_start_block(&self) -> u64 {
        self.sb.effective_data_start()
    }

    pub fn recompute_free_counts(&mut self) {
        let data_start = self.data_start_block();
        let mut used_blocks = 0u64;
        let mut active_inodes = 0u32;
        for i in 0..MAX_INODES {
            let ino = &self.inodes[i];
            if ino.inode_number != 0 {
                active_inodes += 1;
                if ino.is_regular_file() && ino.block_num >= data_start {
                    used_blocks = used_blocks.saturating_add(Self::blocks_for_size(ino.size_bytes));
                }
            }
        }
        let total_data = self.sb.total_blocks.saturating_sub(data_start);
        self.sb.free_blocks = total_data.saturating_sub(used_blocks);
        self.sb.total_inodes = MAX_INODES as u32;
        self.sb.free_inodes = (MAX_INODES as u32).saturating_sub(active_inodes);
    }

    fn zero_journal_blocks<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> Result<(), &'static str> {
        let zero_blk = [0u8; BLOCK_SIZE];
        let mut blk = self.sb.journal_start_block;
        let end = self.sb.journal_start_block + (self.sb.journal_block_count as u64);
        while blk < end {
            dev.write_block(blk, &zero_blk)?;
            blk += 1;
        }
        self.journal = Journal::new(self.sb.journal_start_block, self.sb.journal_block_count);
        Ok(())
    }

    /// Formats a block device with initial IndFS filesystem metadata
    pub fn format<D: BlockDevice + ?Sized>(dev: &mut D) -> Result<Self, &'static str> {
        let total = dev.block_count();
        let data_start = Superblock::compute_data_start_for(total);
        if total < data_start + 2 {
            return Err("ENOSPC: Block device too small for IndFS layout");
        }

        let sb = Superblock::new(total);
        let tracked = core::cmp::min(total as usize, INDFS_MAX_TRACKED_BLOCKS);
        let chk_blocks = (tracked.div_ceil(1024)) as u64;
        let mut block_buf = [0u8; BLOCK_SIZE];

        // 1. Clear Journal and Checksum table blocks on underlying medium
        let mut jblk = JOURNAL_START_BLOCK;
        while jblk < JOURNAL_START_BLOCK + (JOURNAL_BLOCK_COUNT as u64) {
            dev.write_block(jblk, &block_buf)?;
            jblk += 1;
        }
        for c_off in 0..chk_blocks {
            dev.write_block(CHECKSUM_TABLE_BLOCK + c_off, &block_buf)?;
        }

        // 2. Write Superblock
        sb.serialize(&mut block_buf);
        dev.write_block(SUPERBLOCK_BLOCK_NUM, &block_buf)?;

        // 3. Initialize Inode table with root directory (inode 1)
        block_buf.fill(0);
        let mut root_inode = Inode::empty();
        root_inode.inode_number = 1;
        root_inode.mode = 2; // Directory
        root_inode.name[0] = b'/';
        root_inode.name_len = 1;
        root_inode.cap_badge = 0x1007;
        root_inode.crc32c = root_inode.compute_checksum();
        root_inode.serialize(&mut block_buf[0..64]);

        dev.write_block(INODE_TABLE_BLOCK, &block_buf)?;
        dev.flush()?;

        let mut inodes = [Inode::empty(); MAX_INODES];
        inodes[0] = root_inode;

        let journal = Journal::new(JOURNAL_START_BLOCK, JOURNAL_BLOCK_COUNT);

        Ok(Self {
            sb,
            journal,
            inodes,
            block_checksums: vec![0u32; tracked],
            is_mounted: true,
        })
    }

    /// Mounts an existing IndFS filesystem from block device
    pub fn mount<D: BlockDevice + ?Sized>(dev: &mut D) -> Result<Self, &'static str> {
        let mut block_buf = [0u8; BLOCK_SIZE];
        dev.read_block(SUPERBLOCK_BLOCK_NUM, &mut block_buf)?;

        let mut sb = Superblock::deserialize(&block_buf)?;
        let data_start = sb.effective_data_start();
        if sb.block_size != BLOCK_SIZE as u32 || sb.total_blocks < data_start + 2 {
            return Err("EINVAL: Unsupported IndFS superblock geometry");
        }

        // Mark dirty upon mount (set clean_unmount = 0)
        sb.clean_unmount = 0;
        sb.crc32c = sb.compute_checksum();
        sb.serialize(&mut block_buf);
        dev.write_block(SUPERBLOCK_BLOCK_NUM, &block_buf)?;

        // Load Inode table
        dev.read_block(INODE_TABLE_BLOCK, &mut block_buf)?;
        let mut inodes = [Inode::empty(); MAX_INODES];
        for i in 0..MAX_INODES {
            let offset = i * 64;
            if let Some(inode) = Inode::deserialize(&block_buf[offset..offset + 64]) {
                inodes[i] = inode;
            }
        }

        // Load Checksum table (across 1 or more table blocks cleanly)
        let tracked = core::cmp::min(sb.total_blocks as usize, INDFS_MAX_TRACKED_BLOCKS);
        let mut block_checksums = vec![0u32; tracked];
        let chk_blocks = tracked.div_ceil(1024);
        for cb in 0..chk_blocks {
            dev.read_block(CHECKSUM_TABLE_BLOCK + cb as u64, &mut block_buf)?;
            let base = cb * 1024;
            let n_entries = core::cmp::min(1024, tracked - base);
            for i in 0..n_entries {
                let offset = i * 4;
                block_checksums[base + i] = u32::from_le_bytes([
                    block_buf[offset],
                    block_buf[offset + 1],
                    block_buf[offset + 2],
                    block_buf[offset + 3],
                ]);
            }
        }

        let journal = Journal::new(sb.journal_start_block, sb.journal_block_count);

        let mut fs = Self {
            sb,
            journal,
            inodes,
            block_checksums,
            is_mounted: true,
        };
        fs.recompute_free_counts();
        Ok(fs)
    }

    /// Finds an active regular file inode number by exact name.
    pub fn find_file(&self, name: &str) -> Option<u32> {
        let target = name.as_bytes();
        let target_len = if target.len() > 24 { 24 } else { target.len() };
        let mut i = 1;
        while i < MAX_INODES {
            let ino = &self.inodes[i];
            if ino.inode_number != 0
                && ino.is_regular_file()
                && (ino.name_len as usize) == target_len
                && ino.name[..target_len] == target[..target_len]
            {
                return Some(ino.inode_number);
            }
            i += 1;
        }
        None
    }

    /// Finds any active entry (file or directory) by exact name.
    pub fn find_entry(&self, name: &str) -> Option<u32> {
        let target = name.as_bytes();
        let target_len = if target.len() > 24 { 24 } else { target.len() };
        let mut i = 0;
        while i < MAX_INODES {
            let ino = &self.inodes[i];
            if ino.inode_number != 0
                && (ino.name_len as usize) == target_len
                && ino.name[..target_len] == target[..target_len]
            {
                return Some(ino.inode_number);
            }
            i += 1;
        }
        None
    }

    /// Creates a directory entry with journal logging.
    pub fn mkdir<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        owner_pid: u32,
        perms: u16,
    ) -> Result<u32, &'static str> {
        if let Some(existing) = self.find_entry(name) {
            let slot = (existing as usize).saturating_sub(1);
            if self.inodes[slot].is_dir() {
                return Ok(existing);
            }
            return Err("EEXIST: Entry exists as regular file");
        }
        let mut free_slot = None;
        for i in 1..MAX_INODES {
            if self.inodes[i].inode_number == 0 {
                free_slot = Some(i);
                break;
            }
        }
        let slot = free_slot.ok_or("ENOSPC: Inode table full")?;
        let inode_num = (slot + 1) as u32;

        let mut inode = Inode::empty();
        inode.inode_number = inode_num;
        inode.mode = Inode::encode_mode(INODE_TYPE_DIR, perms);
        inode.size_bytes = 0;
        inode.block_num = 0;
        inode.cap_badge = 0xD112;
        inode.set_owner_pid(owner_pid);
        let bytes = name.as_bytes();
        let len = core::cmp::min(bytes.len(), 24);
        inode.name[..len].copy_from_slice(&bytes[..len]);
        inode.name_len = len as u8;
        inode.crc32c = inode.compute_checksum();

        let mut inode_bytes = [0u8; 64];
        inode.serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, inode_num as u64, &inode_bytes)?;
        self.journal.commit(dev)?;

        self.inodes[slot] = inode;
        self.recompute_free_counts();
        self.flush_inode_table(dev)?;
        Ok(inode_num)
    }

    /// Creates a regular file with explicit owner PID & permission bits (`INV-FS-002`).
    pub fn create_file_with_perms<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        owner_pid: u32,
        perms: u16,
    ) -> Result<u32, &'static str> {
        if let Some(existing) = self.find_file(name) {
            return Ok(existing);
        }
        let mut free_slot = None;
        for i in 1..MAX_INODES {
            if self.inodes[i].inode_number == 0 {
                free_slot = Some(i);
                break;
            }
        }
        let slot = free_slot.ok_or("ENOSPC: Inode table full")?;
        let inode_num = (slot + 1) as u32;
        let data_start = self.data_start_block();
        let preferred = data_start + (slot as u64);
        let data_block = if slot < 16 && preferred < self.sb.total_blocks && !self.is_block_in_use(preferred) {
            preferred
        } else {
            self.find_contiguous_free_run(1, None)
                .ok_or("ENOSPC: Data block exceeds device capacity")?
        };

        let mut inode = Inode::empty();
        inode.inode_number = inode_num;
        inode.mode = if perms == 0 {
            INODE_TYPE_FILE
        } else {
            Inode::encode_mode(INODE_TYPE_FILE, perms)
        };
        inode.size_bytes = 0;
        inode.block_num = data_block;
        inode.cap_badge = 0xF11E;
        inode.set_owner_pid(owner_pid);

        let bytes = name.as_bytes();
        let len = if bytes.len() > 24 { 24 } else { bytes.len() };
        inode.name[..len].copy_from_slice(&bytes[..len]);
        inode.name_len = len as u8;
        inode.crc32c = inode.compute_checksum();

        let mut inode_bytes = [0u8; 64];
        inode.serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, inode_num as u64, &inode_bytes)?;
        self.journal.commit(dev)?;

        self.inodes[slot] = inode;
        self.recompute_free_counts();
        self.flush_inode_table(dev)?;

        Ok(inode_num)
    }

    /// Creates a regular file with journal logging (INV-FS-002)
    pub fn create_file<D: BlockDevice + ?Sized>(&mut self, dev: &mut D, name: &str) -> Result<u32, &'static str> {
        self.create_file_with_perms(dev, name, 0, 0)
    }

    /// Writes data to a file with WAL journaling and per-block CRC32C checksum (INV-FS-001, INV-FS-002)
    pub fn write_file<D: BlockDevice + ?Sized>(&mut self, dev: &mut D, inode_num: u32, offset: usize, data: &[u8]) -> Result<usize, &'static str> {
        let slot = (inode_num as usize).checked_sub(1).ok_or("EINVAL: Invalid inode number")?;
        if slot >= MAX_INODES || self.inodes[slot].inode_number != inode_num {
            return Err("ENOENT: Inode not found");
        }
        if offset >= BLOCK_SIZE {
            return Err("EINVAL: Write offset out of range");
        }

        let target_block = self.inodes[slot].block_num;
        if target_block >= self.sb.total_blocks {
            return Err("ENOSPC: Target block exceeds volume capacity");
        }
        let mut block_buf = [0u8; BLOCK_SIZE];

        if self.inodes[slot].size_bytes > 0 {
            dev.read_block(target_block, &mut block_buf)?;
        }

        let avail = BLOCK_SIZE - offset;
        let to_write = if data.len() < avail { data.len() } else { avail };
        block_buf[offset..offset + to_write].copy_from_slice(&data[..to_write]);

        // Compute block CRC32C
        let new_crc = crc32c(&block_buf);

        // 1. Write-Ahead Log: Log block payload and inode update
        self.journal.log_op(dev, OP_WRITE_BLOCK, target_block, &block_buf[0..128])?;

        if offset + to_write > (self.inodes[slot].size_bytes as usize) {
            self.inodes[slot].size_bytes = (offset + to_write) as u64;
            self.inodes[slot].crc32c = self.inodes[slot].compute_checksum();

            let mut inode_bytes = [0u8; 64];
            self.inodes[slot].serialize(&mut inode_bytes);
            self.journal.log_op(dev, OP_WRITE_INODE, inode_num as u64, &inode_bytes)?;
        }

        // 2. Commit transaction
        self.journal.commit(dev)?;

        // 3. Checkpoint to storage block
        dev.write_block(target_block, &block_buf)?;

        // 4. Update checksum table (INV-FS-001)
        if (target_block as usize) < self.tracked_blocks_limit() {
            self.block_checksums[target_block as usize] = new_crc;
        }
        self.recompute_free_counts();
        self.flush_checksum_table(dev)?;
        self.flush_inode_table(dev)?;

        Ok(to_write)
    }

    /// Creates or reuses `name`, writes a full 4096-byte snapshot block, and returns its inode.
    pub fn write_named_block<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        data: &[u8; BLOCK_SIZE],
    ) -> Result<u32, &'static str> {
        let ino = match self.find_file(name) {
            Some(existing) => existing,
            None => self.create_file(dev, name)?,
        };
        let written = self.write_file(dev, ino, 0, data)?;
        if written != BLOCK_SIZE {
            return Err("EIO: Short block write in write_named_block");
        }
        Ok(ino)
    }

    /// Reads data from a file with strict CRC32C anti-bitrot checksum verification (INV-FS-001)
    pub fn read_file<D: BlockDevice + ?Sized>(&self, dev: &D, inode_num: u32, offset: usize, buf: &mut [u8]) -> Result<usize, &'static str> {
        let slot = (inode_num as usize).checked_sub(1).ok_or("EINVAL: Invalid inode number")?;
        if slot >= MAX_INODES || self.inodes[slot].inode_number != inode_num {
            return Err("ENOENT: Inode not found");
        }

        let target_block = self.inodes[slot].block_num;
        let mut block_buf = [0u8; BLOCK_SIZE];

        dev.read_block(target_block, &mut block_buf)?;

        // INV-FS-001: Validate block CRC32C checksum against recorded table
        let limit = self.tracked_blocks_limit();
        if (target_block as usize) < limit {
            let expected_crc = self.block_checksums[target_block as usize];
            if expected_crc != 0 {
                let actual_crc = crc32c(&block_buf);
                if actual_crc != expected_crc {
                    return Err("EIO: Block CRC32C checksum mismatch: silent data corruption detected (INV-FS-001)");
                }
            }
        }

        let size = self.inodes[slot].size_bytes as usize;
        if offset >= size {
            return Ok(0);
        }

        let avail = size - offset;
        let to_read = if buf.len() < avail { buf.len() } else { avail };
        buf[..to_read].copy_from_slice(&block_buf[offset..offset + to_read]);

        Ok(to_read)
    }

    /// Flushes inode table block to device
    fn flush_inode_table<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> Result<(), &'static str> {
        let mut block_buf = [0u8; BLOCK_SIZE];
        for i in 0..MAX_INODES {
            let offset = i * 64;
            if self.inodes[i].inode_number != 0 {
                self.inodes[i].serialize(&mut block_buf[offset..offset + 64]);
            }
        }
        dev.write_block(INODE_TABLE_BLOCK, &block_buf)
    }

    /// Flushes checksum table to device across 1 or more table blocks cleanly.
    fn flush_checksum_table<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> Result<(), &'static str> {
        let mut block_buf = [0u8; BLOCK_SIZE];
        let limit = self.tracked_blocks_limit();
        let chk_blocks = limit.div_ceil(1024);
        for cb in 0..chk_blocks {
            block_buf.fill(0);
            let base = cb * 1024;
            let n_entries = core::cmp::min(1024, limit - base);
            for i in 0..n_entries {
                let offset = i * 4;
                block_buf[offset..offset + 4].copy_from_slice(&self.block_checksums[base + i].to_le_bytes());
            }
            dev.write_block(CHECKSUM_TABLE_BLOCK + cb as u64, &block_buf)?;
        }
        Ok(())
    }

    /// Persists tables cleanly, zeroes replayed journal ring, marks superblock clean & flushes medium.
    pub fn sync_clean<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> Result<(), &'static str> {
        self.recompute_free_counts();
        self.flush_inode_table(dev)?;
        self.flush_checksum_table(dev)?;
        self.zero_journal_blocks(dev)?;

        self.sb.clean_unmount = 1;
        self.sb.crc32c = self.sb.compute_checksum();

        let mut block_buf = [0u8; BLOCK_SIZE];
        self.sb.serialize(&mut block_buf);
        dev.write_block(SUPERBLOCK_BLOCK_NUM, &block_buf)?;
        dev.flush()
    }

    #[inline]
    pub fn blocks_for_size(size_bytes: u64) -> u64 {
        if size_bytes == 0 {
            1
        } else {
            ((size_bytes - 1) / (BLOCK_SIZE as u64)) + 1
        }
    }

    /// Returns true if any active regular file inode occupies `block_num` (excluding `ignore_slot`).
    fn is_block_in_use_except(&self, block_num: u64, ignore_slot: Option<usize>) -> bool {
        let mut i = 1;
        while i < MAX_INODES {
            if Some(i) != ignore_slot {
                let ino = &self.inodes[i];
                if ino.inode_number != 0 && ino.is_regular_file() && ino.block_num != 0 {
                    let span = Self::blocks_for_size(ino.size_bytes);
                    if block_num >= ino.block_num && block_num < ino.block_num.saturating_add(span) {
                        return true;
                    }
                }
            }
            i += 1;
        }
        false
    }

    #[inline]
    pub fn is_block_in_use(&self, block_num: u64) -> bool {
        self.is_block_in_use_except(block_num, None)
    }

    /// Searches for a contiguous free extent of `needed_blocks`, preferring blocks `>= data_start + 16`
    /// so small fixed-slot system config files remain compactly grouped at `data_start..data_start+16`.
    fn find_contiguous_free_run(&self, needed_blocks: u64, ignore_slot: Option<usize>) -> Option<u64> {
        let data_start = self.data_start_block();
        if needed_blocks == 0 || self.sb.total_blocks <= data_start {
            return None;
        }
        let max_start = match self.sb.total_blocks.checked_sub(needed_blocks) {
            Some(v) => v,
            None => return None,
        };
        let pref_start = data_start + 16;
        let passes = [(pref_start, max_start), (data_start, max_start)];
        for &(scan_lo, scan_hi) in &passes {
            if scan_lo > scan_hi {
                continue;
            }
            let mut candidate = scan_lo;
            while candidate <= scan_hi {
                let mut ok = true;
                let mut k = 0;
                while k < needed_blocks {
                    if self.is_block_in_use_except(candidate + k, ignore_slot) {
                        candidate = candidate + k + 1;
                        ok = false;
                        break;
                    }
                    k += 1;
                }
                if ok {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Estimates remaining free 4 KiB data blocks across the mounted IndFS partition.
    pub fn free_data_blocks_estimate(&self) -> u64 {
        let data_start = self.data_start_block();
        if self.sb.total_blocks <= data_start {
            return 0;
        }
        let mut used = 0u64;
        for i in 1..MAX_INODES {
            let ino = &self.inodes[i];
            if ino.inode_number != 0 && ino.is_regular_file() && ino.block_num >= data_start {
                used = used.saturating_add(Self::blocks_for_size(ino.size_bytes));
            }
        }
        self.sb.total_blocks.saturating_sub(data_start).saturating_sub(used)
    }

    /// Reclaims any orphaned incomplete `.tmp*` extents before reporting `ENOSPC`.
    pub fn purge_stale_temp_files<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> usize {
        let mut removed = 0usize;
        for i in 1..MAX_INODES {
            let ino = self.inodes[i];
            if ino.inode_number != 0 && ino.is_regular_file() && ino.name_len >= 4 && &ino.name[..4] == b".tmp" {
                let mut tmp_name = [0u8; 24];
                let nlen = (ino.name_len as usize).min(24);
                tmp_name[..nlen].copy_from_slice(&ino.name[..nlen]);
                if let Ok(s) = core::str::from_utf8(&tmp_name[..nlen]) {
                    if self.delete_file(dev, s).unwrap_or(false) {
                        removed += 1;
                    }
                }
            }
        }
        removed
    }

    /// Atomically writes an arbitrary-length named blob to a contiguous multi-block extent.
    /// For existing files, writes the new extent first (CoW-ordered) before committing the inode update.
    pub fn write_blob_extent<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        data: &[u8],
    ) -> Result<u32, &'static str> {
        let needed_blocks = Self::blocks_for_size(data.len() as u64);
        let existing_ino = self.find_file(name);
        let slot = if let Some(ino) = existing_ino {
            (ino as usize).saturating_sub(1)
        } else {
            let mut free_slot = None;
            for i in 1..MAX_INODES {
                if self.inodes[i].inode_number == 0 {
                    free_slot = Some(i);
                    break;
                }
            }
            free_slot.ok_or("ENOSPC: Inode table full")?
        };
        let inode_num = (slot + 1) as u32;

        // Try CoW allocation without disturbing the old extent first; fall back to reusing self if tight.
        let start_block = if let Some(b) = self.find_contiguous_free_run(needed_blocks, None) {
            b
        } else if existing_ino.is_some() {
            self.find_contiguous_free_run(needed_blocks, Some(slot))
                .ok_or("ENOSPC: Insufficient contiguous IndFS blocks for blob")?
        } else {
            return Err("ENOSPC: Insufficient contiguous IndFS blocks for blob");
        };

        let mut block_buf = [0u8; BLOCK_SIZE];
        let limit = self.tracked_blocks_limit();
        let mut k = 0u64;
        while k < needed_blocks {
            let off = (k as usize) * BLOCK_SIZE;
            block_buf.fill(0);
            if off < data.len() {
                let avail = core::cmp::min(BLOCK_SIZE, data.len() - off);
                block_buf[..avail].copy_from_slice(&data[off..off + avail]);
            }
            let target_block = start_block + k;
            dev.write_block(target_block, &block_buf)?;
            if (target_block as usize) < limit {
                self.block_checksums[target_block as usize] = crc32c(&block_buf);
            }
            k += 1;
        }

        let mut inode = Inode::empty();
        inode.inode_number = inode_num;
        inode.mode = 1;
        inode.size_bytes = data.len() as u64;
        inode.block_num = start_block;
        inode.cap_badge = 0xF11E;
        let bytes = name.as_bytes();
        let len = core::cmp::min(bytes.len(), 24);
        inode.name[..len].copy_from_slice(&bytes[..len]);
        inode.name_len = len as u8;
        inode.crc32c = inode.compute_checksum();

        let mut inode_bytes = [0u8; 64];
        inode.serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, inode_num as u64, &inode_bytes)?;
        self.journal.commit(dev)?;

        self.inodes[slot] = inode;
        self.recompute_free_counts();
        self.flush_checksum_table(dev)?;
        self.flush_inode_table(dev)?;
        Ok(inode_num)
    }

    /// Atomically appends bytes to an existing regular file (growing extent via CoW when needed).
    pub fn append_file<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        extra: &[u8],
    ) -> Result<usize, &'static str> {
        let ino = self.find_file(name).ok_or("ENOENT: File not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        let cur_size = self.inodes[slot].size_bytes as usize;
        let perms = self.inodes[slot].perms();
        let owner = self.inodes[slot].owner_pid();
        let new_len = cur_size.checked_add(extra.len()).ok_or("EINVAL: File size overflow")?;
        let mut combined = vec![0u8; new_len];
        if cur_size > 0 {
            let _ = self.read_blob_into(dev, name, &mut combined[..cur_size])?;
        }
        combined[cur_size..].copy_from_slice(extra);
        let written_ino = self.write_blob_extent(dev, name, &combined)?;
        let wslot = (written_ino as usize).saturating_sub(1);
        if wslot < MAX_INODES && (owner != 0 || perms != DEFAULT_FILE_PERMS) {
            self.inodes[wslot].set_perms(perms);
            self.inodes[wslot].set_owner_pid(owner);
            self.inodes[wslot].crc32c = self.inodes[wslot].compute_checksum();
            self.flush_inode_table(dev)?;
        }
        Ok(extra.len())
    }

    /// Atomically renames an existing file or directory via WAL journal (`OP_WRITE_INODE`).
    pub fn rename_file<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        old_name: &str,
        new_name: &str,
    ) -> Result<u32, &'static str> {
        if old_name == new_name {
            return self.find_entry(old_name).ok_or("ENOENT: Source path not found");
        }
        if self.find_entry(new_name).is_some() {
            return Err("EEXIST: Destination name already exists");
        }
        let ino = self.find_entry(old_name).ok_or("ENOENT: Source path not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        if slot == 0 {
            return Err("EPERM: Cannot rename root directory");
        }
        self.inodes[slot].name.fill(0);
        let bytes = new_name.as_bytes();
        let len = core::cmp::min(bytes.len(), 24);
        self.inodes[slot].name[..len].copy_from_slice(&bytes[..len]);
        self.inodes[slot].name_len = len as u8;
        self.inodes[slot].crc32c = self.inodes[slot].compute_checksum();

        let mut inode_bytes = [0u8; 64];
        self.inodes[slot].serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, ino as u64, &inode_bytes)?;
        self.journal.commit(dev)?;
        self.flush_inode_table(dev)?;
        Ok(ino)
    }

    /// Updates POSIX-style permission bits on an existing entry cleanly.
    pub fn chmod_file<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        perms: u16,
    ) -> Result<(), &'static str> {
        let ino = self.find_entry(name).ok_or("ENOENT: Entry not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        self.inodes[slot].set_perms(perms);
        self.inodes[slot].crc32c = self.inodes[slot].compute_checksum();
        let mut inode_bytes = [0u8; 64];
        self.inodes[slot].serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, ino as u64, &inode_bytes)?;
        self.journal.commit(dev)?;
        self.flush_inode_table(dev)?;
        Ok(())
    }

    /// Returns file/directory metadata snapshot (`IndFsFileStat`).
    pub fn stat_file(&self, name: &str) -> Option<IndFsFileStat> {
        let ino = self.find_entry(name)?;
        let slot = (ino as usize).checked_sub(1)?;
        let e = &self.inodes[slot];
        if e.inode_number != ino {
            return None;
        }
        Some(IndFsFileStat {
            inode_num: ino,
            is_dir: e.is_dir(),
            size_bytes: e.size_bytes,
            block_num: e.block_num,
            blocks_allocated: if e.is_regular_file() { Self::blocks_for_size(e.size_bytes) } else { 0 },
            perms: e.perms(),
            owner_pid: e.owner_pid(),
        })
    }

    pub fn list_entries(&self, include_dirs: bool, out: &mut [IndFsDirEntry]) -> usize {
        let mut count = 0usize;
        let mut i = 1usize;
        while i < MAX_INODES && count < out.len() {
            let ino = &self.inodes[i];
            if ino.inode_number != 0 && ino.name_len > 0 && (include_dirs || ino.is_regular_file()) {
                out[count] = IndFsDirEntry {
                    inode_num: ino.inode_number,
                    is_dir: ino.is_dir(),
                    perms: ino.perms(),
                    owner_pid: ino.owner_pid(),
                    size_bytes: ino.size_bytes,
                    name: ino.name,
                    name_len: ino.name_len,
                };
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Returns on-disk byte length of named regular file if present.
    pub fn file_size(&self, name: &str) -> Option<usize> {
        let ino = self.find_file(name)?;
        let slot = (ino as usize).checked_sub(1)?;
        if slot >= MAX_INODES || self.inodes[slot].inode_number != ino {
            return None;
        }
        Some(self.inodes[slot].size_bytes as usize)
    }

    /// Reads a multi-block extent file into `out` while validating block CRC32C checksums.
    pub fn read_blob_into<D: BlockDevice + ?Sized>(
        &self,
        dev: &D,
        name: &str,
        out: &mut [u8],
    ) -> Result<usize, &'static str> {
        let ino = self.find_file(name).ok_or("ENOENT: Blob not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        let size = self.inodes[slot].size_bytes as usize;
        if out.len() < size {
            return Err("EINVAL: Output buffer smaller than blob size");
        }
        let start = self.inodes[slot].block_num;
        let blocks = Self::blocks_for_size(size as u64);
        let limit = self.tracked_blocks_limit();
        let mut block_buf = [0u8; BLOCK_SIZE];
        let mut copied = 0usize;
        let mut k = 0u64;
        while k < blocks && copied < size {
            let target_block = start + k;
            dev.read_block(target_block, &mut block_buf)?;
            if (target_block as usize) < limit {
                let expected = self.block_checksums[target_block as usize];
                if expected != 0 && crc32c(&block_buf) != expected {
                    return Err("EIO: Extent block CRC32C mismatch (INV-FS-001)");
                }
            }
            let take = core::cmp::min(BLOCK_SIZE, size - copied);
            out[copied..copied + take].copy_from_slice(&block_buf[..take]);
            copied += take;
            k += 1;
        }
        Ok(copied)
    }

    /// Deletes a named regular file, zeroing its checksum slots and freeing its inode & blocks.
    pub fn delete_file<D: BlockDevice + ?Sized>(&mut self, dev: &mut D, name: &str) -> Result<bool, &'static str> {
        let Some(ino) = self.find_file(name) else {
            return Ok(false);
        };
        let slot = (ino as usize).saturating_sub(1);
        let start = self.inodes[slot].block_num;
        let blocks = Self::blocks_for_size(self.inodes[slot].size_bytes);
        let limit = self.tracked_blocks_limit();
        let mut k = 0u64;
        while k < blocks {
            let b = (start + k) as usize;
            if b < limit {
                self.block_checksums[b] = 0;
            }
            k += 1;
        }
        self.inodes[slot] = Inode::empty();
        let inode_bytes = [0u8; 64];
        self.journal.log_op(dev, OP_WRITE_INODE, ino as u64, &inode_bytes)?;
        self.journal.commit(dev)?;
        self.recompute_free_counts();
        self.flush_checksum_table(dev)?;
        self.flush_inode_table(dev)?;
        Ok(true)
    }

    /// Reserves a contiguous multi-block temporary extent (`temp_name`) for bounded streaming writes.
    pub fn begin_streaming_blob<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        temp_name: &str,
        reserved_bytes: u64,
    ) -> Result<u32, &'static str> {
        if self.find_file(temp_name).is_some() {
            let _ = self.delete_file(dev, temp_name);
        }
        let needed_blocks = Self::blocks_for_size(reserved_bytes.max(1));
        let mut free_slot = None;
        for i in 1..MAX_INODES {
            if self.inodes[i].inode_number == 0 {
                free_slot = Some(i);
                break;
            }
        }
        let slot = free_slot.ok_or("ENOSPC: Inode table full")?;
        let inode_num = (slot + 1) as u32;
        let start_block = self
            .find_contiguous_free_run(needed_blocks, None)
            .ok_or("ENOSPC: Insufficient contiguous IndFS blocks for streaming blob")?;

        let limit = self.tracked_blocks_limit();
        let zero_blk = [0u8; BLOCK_SIZE];
        let zero_crc = crc32c(&zero_blk);
        let mut k = 0u64;
        while k < needed_blocks {
            let b = start_block + k;
            dev.write_block(b, &zero_blk)?;
            if (b as usize) < limit {
                self.block_checksums[b as usize] = zero_crc;
            }
            k += 1;
        }

        let mut inode = Inode::empty();
        inode.inode_number = inode_num;
        inode.mode = 1;
        inode.size_bytes = needed_blocks * (BLOCK_SIZE as u64);
        inode.block_num = start_block;
        inode.cap_badge = 0xB701;
        let bytes = temp_name.as_bytes();
        let len = core::cmp::min(bytes.len(), 24);
        inode.name[..len].copy_from_slice(&bytes[..len]);
        inode.name_len = len as u8;
        inode.crc32c = inode.compute_checksum();

        let mut inode_bytes = [0u8; 64];
        inode.serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, inode_num as u64, &inode_bytes)?;
        self.journal.commit(dev)?;

        self.inodes[slot] = inode;
        self.recompute_free_counts();
        self.flush_checksum_table(dev)?;
        self.flush_inode_table(dev)?;
        Ok(inode_num)
    }

    /// Writes a bounded chunk at `offset` inside a pre-reserved extent using only a 4 KiB block buffer.
    pub fn write_blob_chunk_at<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        name: &str,
        offset: usize,
        data: &[u8],
    ) -> Result<usize, &'static str> {
        let ino = self.find_file(name).ok_or("ENOENT: Streaming file not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        let cap_bytes = self.inodes[slot].size_bytes as usize;
        if offset.saturating_add(data.len()) > cap_bytes {
            return Err("ENOSPC: Streaming write exceeds reserved extent");
        }
        let start = self.inodes[slot].block_num;
        let limit = self.tracked_blocks_limit();
        let mut blk_buf = [0u8; BLOCK_SIZE];
        let mut written = 0usize;

        while written < data.len() {
            let abs = offset + written;
            let blk_idx = (abs / BLOCK_SIZE) as u64;
            let in_blk = abs % BLOCK_SIZE;
            let take = core::cmp::min(BLOCK_SIZE - in_blk, data.len() - written);
            let target_block = start + blk_idx;

            if in_blk != 0 || take < BLOCK_SIZE {
                dev.read_block(target_block, &mut blk_buf)?;
            } else {
                blk_buf.fill(0);
            }
            blk_buf[in_blk..in_blk + take].copy_from_slice(&data[written..written + take]);
            dev.write_block(target_block, &blk_buf)?;
            if (target_block as usize) < limit {
                self.block_checksums[target_block as usize] = crc32c(&blk_buf);
            }
            written += take;
        }
        Ok(written)
    }

    /// Atomically commits a completed streaming temporary file to `final_name` with exact byte length.
    pub fn finalize_streaming_blob<D: BlockDevice + ?Sized>(
        &mut self,
        dev: &mut D,
        temp_name: &str,
        final_name: &str,
        exact_bytes: u64,
    ) -> Result<u32, &'static str> {
        if self.find_file(final_name).is_some() {
            return Err("EEXIST: Target file already exists");
        }
        let ino = self.find_file(temp_name).ok_or("ENOENT: Temp streaming file missing")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        let cap_bytes = self.inodes[slot].size_bytes;
        if exact_bytes > cap_bytes {
            return Err("EINVAL: Final length exceeds reserved extent");
        }
        self.inodes[slot].size_bytes = exact_bytes;
        self.inodes[slot].cap_badge = 0xF11E;
        self.inodes[slot].name.fill(0);
        let fb = final_name.as_bytes();
        let flen = core::cmp::min(fb.len(), 24);
        self.inodes[slot].name[..flen].copy_from_slice(&fb[..flen]);
        self.inodes[slot].name_len = flen as u8;
        self.inodes[slot].crc32c = self.inodes[slot].compute_checksum();

        let mut inode_bytes = [0u8; 64];
        self.inodes[slot].serialize(&mut inode_bytes);
        self.journal.log_op(dev, OP_WRITE_INODE, ino as u64, &inode_bytes)?;
        self.journal.commit(dev)?;

        self.flush_checksum_table(dev)?;
        self.flush_inode_table(dev)?;
        self.sync_clean(dev)?;
        Ok(ino)
    }

    /// Reads an arbitrary slice `[offset .. offset + out.len()]` from a named extent with CRC32C checks.
    pub fn read_blob_chunk_at<D: BlockDevice + ?Sized>(
        &self,
        dev: &D,
        name: &str,
        offset: usize,
        out: &mut [u8],
    ) -> Result<usize, &'static str> {
        let ino = self.find_file(name).ok_or("ENOENT: File not found")?;
        let slot = (ino as usize).checked_sub(1).ok_or("EINVAL: Invalid inode")?;
        let size = self.inodes[slot].size_bytes as usize;
        if offset >= size || out.is_empty() {
            return Ok(0);
        }
        let start = self.inodes[slot].block_num;
        let limit = self.tracked_blocks_limit();
        let mut blk_buf = [0u8; BLOCK_SIZE];
        let want_total = core::cmp::min(out.len(), size - offset);
        let mut copied = 0usize;

        while copied < want_total {
            let abs = offset + copied;
            let blk_idx = (abs / BLOCK_SIZE) as u64;
            let in_blk = abs % BLOCK_SIZE;
            let take = core::cmp::min(BLOCK_SIZE - in_blk, want_total - copied);
            let target_block = start + blk_idx;
            dev.read_block(target_block, &mut blk_buf)?;
            if (target_block as usize) < limit {
                let expected = self.block_checksums[target_block as usize];
                if expected != 0 && crc32c(&blk_buf) != expected {
                    return Err("EIO: Extent block CRC32C mismatch (INV-FS-001)");
                }
            }
            out[copied..copied + take].copy_from_slice(&blk_buf[in_blk..in_blk + take]);
            copied += take;
        }
        Ok(copied)
    }

    /// Enumerates active regular files `(name_buf, name_len, size_bytes)` without allocating.
    pub fn list_regular_files(&self, out: &mut [([u8; 24], u8, u64)]) -> usize {
        let mut count = 0usize;
        let mut i = 1usize;
        while i < MAX_INODES && count < out.len() {
            let ino = &self.inodes[i];
            if ino.inode_number != 0 && ino.is_regular_file() && ino.name_len > 0 {
                out[count] = (ino.name, ino.name_len, ino.size_bytes);
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Cleanly unmounts filesystem, setting clean_unmount = 1
    pub fn unmount<D: BlockDevice + ?Sized>(&mut self, dev: &mut D) -> Result<(), &'static str> {
        self.sync_clean(dev)?;
        self.is_mounted = false;
        Ok(())
    }

    pub fn is_clean(&self) -> bool {
        self.sb.clean_unmount == 1
    }
}

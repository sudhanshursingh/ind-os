//! Strictly Read-Only FAT16/FAT32 Firmware & ELF/MBN Loader for Stock QTI Partitions (`bt_firmware`, `modem`)
//!
//! Safety & Integrity Contract:
//! - Strictly READ-ONLY: zero write primitives anywhere in this module (`INV-UFS-JRN-003` untouched).
//! - Allocation-free (`no_std`, stack-bounded buffers & caller-provided slice targets).
//! - Validates BPB geometry (`512` or `4096` byte logical sectors), bounds-checks cluster chains to prevent loops,
//!   and never fabricates firmware, patch bytes, or ELF headers.

#![allow(dead_code)]

#[cfg(not(test))]
use crate::fs::block::BLOCK_SIZE;
#[cfg(test)]
const BLOCK_SIZE: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfatRoError {
    Io(&'static str),
    InvalidBootSector,
    UnsupportedSectorSize,
    FileNotFound,
    BufferTooSmall,
    CorruptClusterChain,
}

impl VfatRoError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Io(e) => e,
            Self::InvalidBootSector => "EPROTO: Invalid FAT16/32 BPB signature",
            Self::UnsupportedSectorSize => "EINVAL: Unsupported FAT logical sector size",
            Self::FileNotFound => "ENOENT: Firmware file not found on partition",
            Self::BufferTooSmall => "ENOSPC: Firmware payload exceeds caller buffer",
            Self::CorruptClusterChain => "EIO: Corrupt FAT cluster chain or loop",
        }
    }
}

pub trait RoBlockReader {
    fn total_blocks_4k(&self) -> u64;
    fn read_block_4k(&mut self, block_idx: u64, out: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatVolumeInfo {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub reserved_sectors: u16,
    pub num_fats: u8,
    pub fat_sectors: u32,
    pub root_dir_sectors: u32,
    pub data_start_sector: u32,
    pub root_cluster: u32,
    pub is_fat32: bool,
    pub total_clusters: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatDirEntry {
    pub valid: bool,
    pub is_dir: bool,
    pub short_name: [u8; 11],
    pub long_name: [u8; 48],
    pub long_name_len: u8,
    pub first_cluster: u32,
    pub file_size: u32,
}

impl FatDirEntry {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            is_dir: false,
            short_name: [0x20; 11],
            long_name: [0; 48],
            long_name_len: 0,
            first_cluster: 0,
            file_size: 0,
        }
    }

    pub fn name_matches_ci(&self, target: &str) -> bool {
        if self.long_name_len > 0 {
            let lslice = &self.long_name[..(self.long_name_len as usize).min(self.long_name.len())];
            if ascii_eq_ci(lslice, target.as_bytes()) {
                return true;
            }
        }
        let mut sfn = [0u8; 12];
        let slen = format_83_name(&self.short_name, &mut sfn);
        ascii_eq_ci(&sfn[..slen], target.as_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtFirmwareCatalog {
    pub valid_fs: bool,
    pub fw_file_found: bool,
    pub nvm_file_found: bool,
    pub fw_size: u32,
    pub nvm_size: u32,
    pub fw_name: [u8; 32],
    pub fw_name_len: u8,
    pub nvm_name: [u8; 32],
    pub nvm_name_len: u8,
}

impl BtFirmwareCatalog {
    pub const fn empty() -> Self {
        Self {
            valid_fs: false,
            fw_file_found: false,
            nvm_file_found: false,
            fw_size: 0,
            nvm_size: 0,
            fw_name: [0; 32],
            fw_name_len: 0,
            nvm_name: [0; 32],
            nvm_name_len: 0,
        }
    }

    pub fn fw_name_str(&self) -> &str {
        let n = (self.fw_name_len as usize).min(self.fw_name.len());
        core::str::from_utf8(&self.fw_name[..n]).unwrap_or("")
    }

    pub fn nvm_name_str(&self) -> &str {
        let n = (self.nvm_name_len as usize).min(self.nvm_name.len());
        core::str::from_utf8(&self.nvm_name[..n]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elf32MbnSummary {
    pub valid_elf: bool,
    pub e_type: u16,
    pub e_machine: u16,
    pub e_entry: u32,
    pub e_phoff: u32,
    pub e_phentsize: u16,
    pub e_phnum: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elf32ProgramHeader {
    pub index: u16,
    pub p_type: u32,
    pub p_offset: u32,
    pub p_vaddr: u32,
    pub p_paddr: u32,
    pub p_filesz: u32,
    pub p_memsz: u32,
    pub p_flags: u32,
    pub p_align: u32,
}

pub const ELF32_PT_LOAD: u32 = 1;
pub const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
pub const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
pub const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

impl Elf32ProgramHeader {
    pub const fn empty() -> Self {
        Self {
            index: 0,
            p_type: 0,
            p_offset: 0,
            p_vaddr: 0,
            p_paddr: 0,
            p_filesz: 0,
            p_memsz: 0,
            p_flags: 0,
            p_align: 0,
        }
    }

    pub const fn is_qcom_pil_loadable(&self) -> bool {
        self.p_type == ELF32_PT_LOAD
            && (self.p_flags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH
            && self.p_memsz > 0
            && self.p_filesz <= self.p_memsz
    }

    pub const fn is_relocatable(&self) -> bool {
        (self.p_flags & QCOM_MDT_RELOCATABLE) != 0
    }
}

pub fn parse_elf32_mbn_summary(hdr: &[u8]) -> Option<Elf32MbnSummary> {
    if hdr.len() < 52
        || hdr[0..4] != [0x7F, b'E', b'L', b'F']
        || hdr[4] != 1   // ELFCLASS32
        || hdr[5] != 1   // ELFDATA2LSB (little-endian)
        || hdr[6] != 1   // EV_CURRENT
    {
        return None;
    }
    Some(Elf32MbnSummary {
        valid_elf: true,
        e_type: le16(hdr, 16),
        e_machine: le16(hdr, 18),
        e_entry: le32(hdr, 24),
        e_phoff: le32(hdr, 28),
        e_phentsize: le16(hdr, 42),
        e_phnum: le16(hdr, 44),
    })
}

pub fn parse_elf32_program_headers(
    mdt: &[u8],
    out: &mut [Elf32ProgramHeader],
) -> Result<(Elf32MbnSummary, usize), VfatRoError> {
    let ehdr = parse_elf32_mbn_summary(mdt).ok_or(VfatRoError::InvalidBootSector)?;
    if ehdr.e_phentsize < 32 || ehdr.e_phnum == 0 {
        return Err(VfatRoError::InvalidBootSector);
    }
    // Reject silently truncated header tables — caller must supply a large enough slice
    if ehdr.e_phnum as usize > out.len() {
        return Err(VfatRoError::BufferTooSmall);
    }
    let count = ehdr.e_phnum as usize;
    let phoff = ehdr.e_phoff as usize;
    let entsz = ehdr.e_phentsize as usize;
    let mut parsed = 0usize;
    for i in 0..count {
        let off = phoff.checked_add(i * entsz).ok_or(VfatRoError::InvalidBootSector)?;
        if off + 32 > mdt.len() {
            return Err(VfatRoError::BufferTooSmall);
        }
        out[i] = Elf32ProgramHeader {
            index: i as u16,
            p_type: le32(mdt, off),
            p_offset: le32(mdt, off + 4),
            p_vaddr: le32(mdt, off + 8),
            p_paddr: le32(mdt, off + 12),
            p_filesz: le32(mdt, off + 16),
            p_memsz: le32(mdt, off + 20),
            p_flags: le32(mdt, off + 24),
            p_align: le32(mdt, off + 28),
        };
        parsed += 1;
    }
    Ok((ehdr, parsed))
}

#[inline]
fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

#[inline]
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn ascii_eq_ci(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
    }
    true
}

fn ascii_starts_with_ci(hay: &[u8], prefix: &[u8]) -> bool {
    if hay.len() < prefix.len() {
        return false;
    }
    ascii_eq_ci(&hay[..prefix.len()], prefix)
}

fn format_83_name(raw11: &[u8; 11], out: &mut [u8; 12]) -> usize {
    let mut base_len = 8usize;
    while base_len > 0 && raw11[base_len - 1] == b' ' {
        base_len -= 1;
    }
    let mut ext_len = 3usize;
    while ext_len > 0 && raw11[8 + ext_len - 1] == b' ' {
        ext_len -= 1;
    }
    let mut pos = 0usize;
    for i in 0..base_len {
        out[pos] = raw11[i];
        pos += 1;
    }
    if ext_len > 0 {
        out[pos] = b'.';
        pos += 1;
        for i in 0..ext_len {
            out[pos] = raw11[8 + i];
            pos += 1;
        }
    }
    pos
}

/// Parses a 512/4096-byte FAT16/FAT32 Boot Sector (BPB).
pub fn parse_bpb(sec0: &[u8]) -> Result<FatVolumeInfo, VfatRoError> {
    if sec0.len() < 512 || sec0[510] != 0x55 || sec0[511] != 0xAA {
        return Err(VfatRoError::InvalidBootSector);
    }
    let bps = le16(sec0, 11);
    if !matches!(bps, 512 | 1024 | 2048 | 4096) {
        return Err(VfatRoError::UnsupportedSectorSize);
    }
    let spc = sec0[13];
    if spc == 0 || (spc & (spc - 1)) != 0 {
        return Err(VfatRoError::InvalidBootSector);
    }
    let rsvd = le16(sec0, 14);
    let nfats = sec0[16];
    let root_ents = le16(sec0, 17);
    let tot16 = le16(sec0, 19) as u32;
    let fat16 = le16(sec0, 22) as u32;
    let tot32 = le32(sec0, 32);
    let fat32 = le32(sec0, 36);
    let root_clus = le32(sec0, 44);

    let total_secs = if tot16 != 0 { tot16 } else { tot32 };
    let fat_secs = if fat16 != 0 { fat16 } else { fat32 };
    if rsvd == 0 || nfats == 0 || fat_secs == 0 || total_secs == 0 {
        return Err(VfatRoError::InvalidBootSector);
    }
    let root_dir_sectors = ((root_ents as u32 * 32) + (bps as u32 - 1)) / (bps as u32);
    let data_start = rsvd as u32 + (nfats as u32).saturating_mul(fat_secs) + root_dir_sectors;
    if total_secs <= data_start {
        return Err(VfatRoError::InvalidBootSector);
    }
    let total_clusters = (total_secs - data_start) / (spc as u32);
    let is_fat32 = fat16 == 0 && root_ents == 0 && root_clus >= 2;
    Ok(FatVolumeInfo {
        bytes_per_sector: bps,
        sectors_per_cluster: spc,
        reserved_sectors: rsvd,
        num_fats: nfats,
        fat_sectors: fat_secs,
        root_dir_sectors,
        data_start_sector: data_start,
        root_cluster: if is_fat32 { root_clus } else { 0 },
        is_fat32,
        total_clusters,
    })
}

fn read_logical_sector<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    log_sec: u32,
    out: &mut [u8],
) -> Result<(), VfatRoError> {
    let bps = vol.bytes_per_sector as usize;
    let secs_per_4k = BLOCK_SIZE / bps;
    let blk_idx = (log_sec as u64) / (secs_per_4k as u64);
    let sub_off = ((log_sec as usize) % secs_per_4k) * bps;
    let mut blk = [0u8; BLOCK_SIZE];
    reader.read_block_4k(blk_idx, &mut blk).map_err(VfatRoError::Io)?;
    out[..bps].copy_from_slice(&blk[sub_off..sub_off + bps]);
    Ok(())
}

fn next_cluster<R: RoBlockReader>(reader: &mut R, vol: &FatVolumeInfo, clus: u32) -> Result<Option<u32>, VfatRoError> {
    let bps = vol.bytes_per_sector as u32;
    let mut sec = [0u8; BLOCK_SIZE];
    if vol.is_fat32 {
        let fat_off = clus.saturating_mul(4);
        let fat_sec = vol.reserved_sectors as u32 + fat_off / bps;
        let ent_off = (fat_off % bps) as usize;
        read_logical_sector(reader, vol, fat_sec, &mut sec[..bps as usize])?;
        let val = le32(&sec, ent_off) & 0x0FFF_FFFF;
        if val >= 0x0FFF_FFF8 || val < 2 {
            Ok(None)
        } else if val > vol.total_clusters + 2 {
            Err(VfatRoError::CorruptClusterChain)
        } else {
            Ok(Some(val))
        }
    } else {
        let fat_off = clus.saturating_mul(2);
        let fat_sec = vol.reserved_sectors as u32 + fat_off / bps;
        let ent_off = (fat_off % bps) as usize;
        read_logical_sector(reader, vol, fat_sec, &mut sec[..bps as usize])?;
        let val = le16(&sec, ent_off) as u32;
        if val >= 0xFFF8 || val < 2 {
            Ok(None)
        } else if val > vol.total_clusters + 2 {
            Err(VfatRoError::CorruptClusterChain)
        } else {
            Ok(Some(val))
        }
    }
}

fn extract_lfn_chars(raw: &[u8], buf: &mut [u8; 48], len: &mut u8) {
    // Only ASCII BMP subset needed for QTI firmware filenames (`crbtfw*.tlv`, `crnv*.bin`, `modem.mdt`)
    let ord = (raw[0] & 0x1F) as usize;
    if ord == 0 || ord > 4 {
        return;
    }
    let base = (ord - 1) * 13;
    const OFFSETS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
    for (k, &o) in OFFSETS.iter().enumerate() {
        let idx = base + k;
        if idx >= buf.len() {
            break;
        }
        let ch = le16(raw, o);
        if ch == 0 || ch == 0xFFFF {
            break;
        }
        buf[idx] = if ch <= 0x7F { ch as u8 } else { b'_' };
        if (idx + 1) as u8 > *len {
            *len = (idx + 1) as u8;
        }
    }
}

fn scan_dir_sector_entries<F: FnMut(FatDirEntry) -> bool>(
    sec_bytes: &[u8],
    lfn_buf: &mut [u8; 48],
    lfn_len: &mut u8,
    mut on_entry: F,
) -> bool {
    let n = sec_bytes.len() / 32;
    for i in 0..n {
        let ent = &sec_bytes[i * 32..(i + 1) * 32];
        if ent[0] == 0x00 {
            return true; // End of directory
        }
        if ent[0] == 0xE5 {
            *lfn_len = 0;
            continue;
        }
        let attr = ent[11];
        if attr == 0x0F {
            if (ent[0] & 0x40) != 0 {
                *lfn_buf = [0; 48];
                *lfn_len = 0;
            }
            extract_lfn_chars(ent, lfn_buf, lfn_len);
            continue;
        }
        if (attr & 0x08) != 0 {
            *lfn_len = 0;
            continue; // Volume label
        }
        let mut de = FatDirEntry::empty();
        de.valid = true;
        de.is_dir = (attr & 0x10) != 0;
        de.short_name.copy_from_slice(&ent[0..11]);
        de.long_name = *lfn_buf;
        de.long_name_len = *lfn_len;
        *lfn_buf = [0; 48];
        *lfn_len = 0;
        let hi = le16(ent, 20) as u32;
        let lo = le16(ent, 26) as u32;
        de.first_cluster = (hi << 16) | lo;
        de.file_size = le32(ent, 28);
        if on_entry(de) {
            return true;
        }
    }
    false
}

fn find_in_directory<R: RoBlockReader, F: FnMut(&FatDirEntry) -> bool>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_cluster: u32,
    mut matcher: F,
) -> Result<Option<FatDirEntry>, VfatRoError> {
    let bps = vol.bytes_per_sector as usize;
    let mut sec_buf = [0u8; BLOCK_SIZE];
    let mut lfn_buf = [0u8; 48];
    let mut lfn_len = 0u8;
    let mut found: Option<FatDirEntry> = None;

    if dir_cluster == 0 && !vol.is_fat32 {
        let root_start = vol.reserved_sectors as u32 + (vol.num_fats as u32) * vol.fat_sectors;
        for s in 0..vol.root_dir_sectors {
            read_logical_sector(reader, vol, root_start + s, &mut sec_buf[..bps])?;
            let stop = scan_dir_sector_entries(&sec_buf[..bps], &mut lfn_buf, &mut lfn_len, |de| {
                if matcher(&de) {
                    found = Some(de);
                    true
                } else {
                    false
                }
            });
            if stop {
                break;
            }
        }
        return Ok(found);
    }

    let mut cur = dir_cluster;
    for _ in 0..8192 {
        if cur < 2 || cur > vol.total_clusters.saturating_add(2) {
            break;
        }
        let Some(first_sec) = cur
            .checked_sub(2)
            .and_then(|d| d.checked_mul(vol.sectors_per_cluster as u32))
            .and_then(|o| vol.data_start_sector.checked_add(o))
        else {
            return Err(VfatRoError::CorruptClusterChain);
        };
        for s in 0..vol.sectors_per_cluster as u32 {
            read_logical_sector(reader, vol, first_sec + s, &mut sec_buf[..bps])?;
            let stop = scan_dir_sector_entries(&sec_buf[..bps], &mut lfn_buf, &mut lfn_len, |de| {
                if matcher(&de) {
                    found = Some(de);
                    true
                } else {
                    false
                }
            });
            if stop {
                return Ok(found);
            }
        }
        match next_cluster(reader, vol, cur)? {
            Some(nxt) => cur = nxt,
            None => break,
        }
    }
    Ok(found)
}

/// Streams a `[start_off, start_off + max_bytes)` byte window of a `FatDirEntry`
/// in logical-sector chunks, skipping clusters and data sectors outside the range.
pub fn stream_file_chunks_range<R: RoBlockReader, F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    entry: &FatDirEntry,
    start_off: usize,
    max_bytes: usize,
    mut on_chunk: F,
) -> Result<usize, VfatRoError> {
    let end_target = (entry.file_size as usize).min(start_off.saturating_add(max_bytes));
    if start_off >= end_target || max_bytes == 0 {
        return Ok(0);
    }
    let bps = vol.bytes_per_sector as usize;
    let spc = vol.sectors_per_cluster as usize;
    let cluster_bytes = spc.saturating_mul(bps);
    let mut sec_buf = [0u8; BLOCK_SIZE];
    let mut pos = 0usize;
    let mut emitted = 0usize;
    let mut cur = entry.first_cluster;
    let max_clus = (vol.total_clusters as usize).saturating_add(2).clamp(32768, 1_048_576);

    for _ in 0..max_clus {
        if cur < 2 || cur > vol.total_clusters.saturating_add(2) || pos >= end_target {
            break;
        }
        if cluster_bytes > 0 && pos.saturating_add(cluster_bytes) <= start_off {
            pos = pos.saturating_add(cluster_bytes);
            if pos >= end_target {
                break;
            }
            match next_cluster(reader, vol, cur)? {
                Some(nxt) => cur = nxt,
                None => break,
            }
            continue;
        }
        let Some(first_sec) = cur
            .checked_sub(2)
            .and_then(|d| d.checked_mul(vol.sectors_per_cluster as u32))
            .and_then(|o| vol.data_start_sector.checked_add(o))
        else {
            return Err(VfatRoError::CorruptClusterChain);
        };
        for s in 0..vol.sectors_per_cluster as u32 {
            if pos >= end_target {
                break;
            }
            let sec_end = pos.saturating_add(bps).min(end_target);
            if sec_end <= start_off {
                pos = sec_end;
                continue;
            }
            read_logical_sector(reader, vol, first_sec + s, &mut sec_buf[..bps])?;
            let lo = start_off.saturating_sub(pos);
            let hi = sec_end - pos;
            if hi > lo {
                on_chunk(pos + lo, &sec_buf[lo..hi])?;
                emitted += hi - lo;
            }
            pos = sec_end;
        }
        if pos >= end_target {
            break;
        }
        match next_cluster(reader, vol, cur)? {
            Some(nxt) => cur = nxt,
            None => break,
        }
    }
    if pos < end_target {
        return Err(VfatRoError::CorruptClusterChain);
    }
    Ok(emitted)
}

/// Streams a `FatDirEntry` in logical-sector chunks cleanly without intermediate allocation.
pub fn stream_file_chunks<R: RoBlockReader, F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    entry: &FatDirEntry,
    on_chunk: F,
) -> Result<usize, VfatRoError> {
    stream_file_chunks_range(reader, vol, entry, 0, usize::MAX, on_chunk)
}

pub fn open_image_directory<R: RoBlockReader>(reader: &mut R) -> Result<(FatVolumeInfo, u32), VfatRoError> {
    let mut b0 = [0u8; BLOCK_SIZE];
    reader.read_block_4k(0, &mut b0).map_err(VfatRoError::Io)?;
    let vol = parse_bpb(&b0)?;
    let dir_clus = match find_in_directory(reader, &vol, vol.root_cluster, |de| {
        de.is_dir && de.name_matches_ci("image")
    })? {
        Some(img) => img.first_cluster,
        None => vol.root_cluster,
    };
    Ok((vol, dir_clus))
}

#[derive(Clone, Copy)]
struct CacheSlot {
    valid: bool,
    block_idx: u64,
    last_use: u64,
    data: [u8; BLOCK_SIZE],
}

impl CacheSlot {
    const fn empty() -> Self {
        Self {
            valid: false,
            block_idx: 0,
            last_use: 0,
            data: [0u8; BLOCK_SIZE],
        }
    }
}

/// 2-slot 4 KiB LRU block cache eliminating 8x redundant 512B-per-block UFS reads
/// while keeping one FAT cluster-table block and one data block hot simultaneously.
struct CachedRoReader<'a, R: RoBlockReader> {
    inner: &'a mut R,
    slots: [CacheSlot; 2],
    tick: u64,
}

impl<'a, R: RoBlockReader> CachedRoReader<'a, R> {
    fn new(inner: &'a mut R) -> Self {
        Self {
            inner,
            slots: [CacheSlot::empty(); 2],
            tick: 0,
        }
    }
}

impl<'a, R: RoBlockReader> RoBlockReader for CachedRoReader<'a, R> {
    fn total_blocks_4k(&self) -> u64 {
        self.inner.total_blocks_4k()
    }

    fn read_block_4k(&mut self, block_idx: u64, out: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
        self.tick = self.tick.wrapping_add(1);
        for s in self.slots.iter_mut() {
            if s.valid && s.block_idx == block_idx {
                s.last_use = self.tick;
                out.copy_from_slice(&s.data);
                return Ok(());
            }
        }
        let victim = if !self.slots[0].valid {
            0
        } else if !self.slots[1].valid || self.slots[1].last_use < self.slots[0].last_use {
            1
        } else {
            0
        };
        self.inner.read_block_4k(block_idx, &mut self.slots[victim].data)?;
        self.slots[victim].valid = true;
        self.slots[victim].block_idx = block_idx;
        self.slots[victim].last_use = self.tick;
        out.copy_from_slice(&self.slots[victim].data);
        Ok(())
    }
}

/// Stateful sequential FAT16/FAT32 file cursor that reads incremental slices in O(1) per chunk
/// without re-opening directories or re-walking prior clusters from offset 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatFileCursor {
    pub entry: FatDirEntry,
    pub cur_cluster: u32,
    pub cur_off: usize,
    pub chain_steps: usize,
    pub max_clus: usize,
    pub done: bool,
}

impl FatFileCursor {
    pub fn new(vol: &FatVolumeInfo, entry: FatDirEntry) -> Self {
        let max_clus = (vol.total_clusters as usize).saturating_add(2).clamp(32768, 1_048_576);
        let done = entry.file_size == 0 || entry.first_cluster < 2;
        Self {
            entry,
            cur_cluster: entry.first_cluster,
            cur_off: 0,
            chain_steps: 0,
            max_clus,
            done,
        }
    }

    /// Reads up to `max_bytes` starting at `self.cur_off` and advances the cluster cursor cleanly.
    pub fn read_next_chunk<R: RoBlockReader, F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>>(
        &mut self,
        reader: &mut R,
        vol: &FatVolumeInfo,
        max_bytes: usize,
        mut on_chunk: F,
    ) -> Result<usize, VfatRoError> {
        let total_size = self.entry.file_size as usize;
        if self.done || self.cur_off >= total_size || max_bytes == 0 {
            self.done = true;
            return Ok(0);
        }
        let bps = vol.bytes_per_sector as usize;
        let spc = vol.sectors_per_cluster as usize;
        let cluster_bytes = spc.saturating_mul(bps);
        if bps == 0 || spc == 0 || cluster_bytes == 0 {
            return Err(VfatRoError::InvalidBootSector);
        }
        let end_target = total_size.min(self.cur_off.saturating_add(max_bytes));
        let mut cached = CachedRoReader::new(reader);
        let mut sec_buf = [0u8; BLOCK_SIZE];
        let mut emitted = 0usize;

        while self.cur_off < end_target && self.chain_steps < self.max_clus {
            if self.cur_cluster < 2 || self.cur_cluster > vol.total_clusters.saturating_add(2) {
                return Err(VfatRoError::CorruptClusterChain);
            }
            let Some(first_sec) = self
                .cur_cluster
                .checked_sub(2)
                .and_then(|d| d.checked_mul(vol.sectors_per_cluster as u32))
                .and_then(|o| vol.data_start_sector.checked_add(o))
            else {
                return Err(VfatRoError::CorruptClusterChain);
            };

            let off_in_clus = self.cur_off % cluster_bytes;
            let start_sec = (off_in_clus / bps) as u32;
            let mut clus_base = self.cur_off - off_in_clus;

            for s in start_sec..(vol.sectors_per_cluster as u32) {
                if self.cur_off >= end_target {
                    break;
                }
                let sec_start = clus_base + (s as usize) * bps;
                let sec_end = sec_start.saturating_add(bps).min(end_target);
                if sec_end <= self.cur_off {
                    continue;
                }
                read_logical_sector(&mut cached, vol, first_sec + s, &mut sec_buf[..bps])?;
                let lo = self.cur_off - sec_start;
                let hi = sec_end - sec_start;
                if hi > lo {
                    on_chunk(self.cur_off, &sec_buf[lo..hi])?;
                    emitted += hi - lo;
                    self.cur_off += hi - lo;
                }
            }

            let consumed_full_cluster = (self.cur_off % cluster_bytes) == 0;
            clus_base = self.cur_off;
            let _ = clus_base;
            if self.cur_off >= total_size {
                self.done = true;
                break;
            }
            if consumed_full_cluster {
                self.chain_steps += 1;
                match next_cluster(&mut cached, vol, self.cur_cluster)? {
                    Some(nxt) => self.cur_cluster = nxt,
                    None => {
                        if self.cur_off < total_size {
                            return Err(VfatRoError::CorruptClusterChain);
                        }
                        self.done = true;
                        break;
                    }
                }
            }
        }
        if self.cur_off < end_target {
            return Err(VfatRoError::CorruptClusterChain);
        }
        if self.cur_off >= total_size {
            self.done = true;
        }
        Ok(emitted)
    }
}

pub fn open_file_cursor_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_clus: u32,
    filename: &str,
) -> Result<FatFileCursor, VfatRoError> {
    let mut cached = CachedRoReader::new(reader);
    let entry = find_in_directory(&mut cached, vol, dir_clus, |de| !de.is_dir && de.name_matches_ci(filename))?
        .ok_or(VfatRoError::FileNotFound)?;
    Ok(FatFileCursor::new(vol, entry))
}

pub fn read_named_file_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_clus: u32,
    filename: &str,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let mut cached = CachedRoReader::new(reader);
    let entry = find_in_directory(&mut cached, vol, dir_clus, |de| !de.is_dir && de.name_matches_ci(filename))?
        .ok_or(VfatRoError::FileNotFound)?;
    read_file_bytes_uncached(&mut cached, vol, &entry, out)
}

pub fn read_prefixed_file_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_clus: u32,
    prefix: &str,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let mut cached = CachedRoReader::new(reader);
    let entry = find_in_directory(&mut cached, vol, dir_clus, |de| {
        entry_name_matches_prefix_suffix(de, prefix.as_bytes(), b"")
    })?
    .ok_or(VfatRoError::FileNotFound)?;
    read_file_bytes_uncached(&mut cached, vol, &entry, out)
}

pub fn stream_named_file_range_in_dir<R: RoBlockReader, F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_clus: u32,
    filename: &str,
    start_off: usize,
    max_bytes: usize,
    on_chunk: F,
) -> Result<usize, VfatRoError> {
    let mut cached = CachedRoReader::new(reader);
    let entry = find_in_directory(&mut cached, vol, dir_clus, |de| !de.is_dir && de.name_matches_ci(filename))?
        .ok_or(VfatRoError::FileNotFound)?;
    stream_file_chunks_range(&mut cached, vol, &entry, start_off, max_bytes, on_chunk)
}

pub fn stream_named_file_in_dir<R: RoBlockReader, F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    dir_clus: u32,
    filename: &str,
    on_chunk: F,
) -> Result<usize, VfatRoError> {
    stream_named_file_range_in_dir(reader, vol, dir_clus, filename, 0, usize::MAX, on_chunk)
}

fn read_file_bytes_uncached<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    entry: &FatDirEntry,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    if (entry.file_size as usize) > out.len() {
        return Err(VfatRoError::BufferTooSmall);
    }
    stream_file_chunks(reader, vol, entry, |off, chunk| {
        out[off..off + chunk.len()].copy_from_slice(chunk);
        Ok(())
    })
}

/// Reads up to `out.len()` bytes of an opened `FatDirEntry` file into `out`.
pub fn read_file_bytes<R: RoBlockReader>(
    reader: &mut R,
    vol: &FatVolumeInfo,
    entry: &FatDirEntry,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let mut cached = CachedRoReader::new(reader);
    read_file_bytes_uncached(&mut cached, vol, entry, out)
}

fn entry_name_matches_prefix_suffix(de: &FatDirEntry, prefix: &[u8], suffix: &[u8]) -> bool {
    if de.is_dir {
        return false;
    }
    let mut name_tmp = [0u8; 48];
    let nlen = if de.long_name_len > 0 {
        let n = (de.long_name_len as usize).min(48);
        name_tmp[..n].copy_from_slice(&de.long_name[..n]);
        n
    } else {
        let mut sfn = [0u8; 12];
        let n = format_83_name(&de.short_name, &mut sfn);
        name_tmp[..n].copy_from_slice(&sfn[..n]);
        n
    };
    if nlen < prefix.len() + suffix.len() {
        return false;
    }
    ascii_starts_with_ci(&name_tmp[..nlen], prefix)
        && ascii_eq_ci(&name_tmp[nlen - suffix.len()..nlen], suffix)
}

fn copy_entry_name(de: &FatDirEntry, dst: &mut [u8; 32]) -> u8 {
    dst.fill(0);
    if de.long_name_len > 0 {
        let n = (de.long_name_len as usize).min(32);
        dst[..n].copy_from_slice(&de.long_name[..n]);
        return n as u8;
    }
    let mut sfn = [0u8; 12];
    let n = format_83_name(&de.short_name, &mut sfn).min(32);
    dst[..n].copy_from_slice(&sfn[..n]);
    n as u8
}

#[inline]
const fn hex_nib_lower(v: u8) -> u8 {
    let n = v & 0x0F;
    if n < 10 { b'0' + n } else { b'a' + (n - 10) }
}

pub fn format_bt_fw_filename(rom_tag: u8, out: &mut [u8; 12]) -> &str {
    out[..6].copy_from_slice(b"crbtfw");
    out[6] = hex_nib_lower(rom_tag >> 4);
    out[7] = hex_nib_lower(rom_tag);
    out[8..12].copy_from_slice(b".tlv");
    core::str::from_utf8(out).unwrap_or("crbtfw21.tlv")
}

pub fn format_bt_nvm_filename(rom_tag: u8, out: &mut [u8; 10]) -> &str {
    out[..4].copy_from_slice(b"crnv");
    out[4] = hex_nib_lower(rom_tag >> 4);
    out[5] = hex_nib_lower(rom_tag);
    out[6..10].copy_from_slice(b".bin");
    core::str::from_utf8(out).unwrap_or("crnv21.bin")
}

/// Scans `bt_firmware` FAT16/FAT32 partition for QTI Cherokee `image/crbtfw*.tlv` and `image/crnv*.bin`,
/// preferring the exact `rom_tag` filename (e.g. `crbtfw21.tlv`/`crnv21.bin` for `0x21`) when known.
pub fn scan_and_load_bt_firmware_for_rom<R: RoBlockReader>(
    reader: &mut R,
    fw_buf_opt: Option<&mut [u8]>,
    nvm_buf_opt: Option<&mut [u8]>,
    rom_tag: Option<u8>,
) -> Result<BtFirmwareCatalog, VfatRoError> {
    let mut b0 = [0u8; BLOCK_SIZE];
    reader.read_block_4k(0, &mut b0).map_err(VfatRoError::Io)?;
    let vol = parse_bpb(&b0)?;

    let mut cat = BtFirmwareCatalog::empty();
    cat.valid_fs = true;

    let dir_clus = match find_in_directory(reader, &vol, vol.root_cluster, |de| {
        de.is_dir && de.name_matches_ci("image")
    })? {
        Some(img) => img.first_cluster,
        None => vol.root_cluster,
    };

    let fw_ent = if let Some(tag) = rom_tag {
        let mut nb = [0u8; 12];
        let exact = format_bt_fw_filename(tag, &mut nb);
        match find_in_directory(reader, &vol, dir_clus, |de| !de.is_dir && de.name_matches_ci(exact))? {
            Some(e) => Some(e),
            None => find_in_directory(reader, &vol, dir_clus, |de| {
                entry_name_matches_prefix_suffix(de, b"crbtfw", b".tlv")
            })?,
        }
    } else {
        find_in_directory(reader, &vol, dir_clus, |de| {
            entry_name_matches_prefix_suffix(de, b"crbtfw", b".tlv")
        })?
    };
    if let Some(fe) = fw_ent {
        cat.fw_file_found = true;
        cat.fw_size = fe.file_size;
        cat.fw_name_len = copy_entry_name(&fe, &mut cat.fw_name);
        if let Some(buf) = fw_buf_opt {
            let _ = read_file_bytes(reader, &vol, &fe, buf)?;
        }
    }

    let nvm_ent = if let Some(tag) = rom_tag {
        let mut nb = [0u8; 10];
        let exact = format_bt_nvm_filename(tag, &mut nb);
        match find_in_directory(reader, &vol, dir_clus, |de| !de.is_dir && de.name_matches_ci(exact))? {
            Some(e) => Some(e),
            None => find_in_directory(reader, &vol, dir_clus, |de| {
                entry_name_matches_prefix_suffix(de, b"crnv", b".bin")
            })?,
        }
    } else {
        find_in_directory(reader, &vol, dir_clus, |de| {
            entry_name_matches_prefix_suffix(de, b"crnv", b".bin")
        })?
    };
    if let Some(ne) = nvm_ent {
        cat.nvm_file_found = true;
        cat.nvm_size = ne.file_size;
        cat.nvm_name_len = copy_entry_name(&ne, &mut cat.nvm_name);
        if let Some(buf) = nvm_buf_opt {
            let _ = read_file_bytes(reader, &vol, &ne, buf)?;
        }
    }

    Ok(cat)
}

/// Scans `bt_firmware` FAT16/FAT32 partition for QTI Cherokee `image/crbtfw*.tlv` and `image/crnv*.bin`
/// and optionally loads them into caller buffers cleanly.
pub fn scan_and_load_bt_firmware<R: RoBlockReader>(
    reader: &mut R,
    fw_buf_opt: Option<&mut [u8]>,
    nvm_buf_opt: Option<&mut [u8]>,
) -> Result<BtFirmwareCatalog, VfatRoError> {
    scan_and_load_bt_firmware_for_rom(reader, fw_buf_opt, nvm_buf_opt, None)
}

/// Checks `modem` (`firmware_mnt`) FAT partition for `image/modem.mdt`, `image/wlanmdsp.mbn`, `image/bdwlan*`.
pub fn scan_modem_wlan_firmware_presence<R: RoBlockReader>(
    reader: &mut R,
) -> Result<(u8, Option<Elf32MbnSummary>), VfatRoError> {
    let mut b0 = [0u8; BLOCK_SIZE];
    reader.read_block_4k(0, &mut b0).map_err(VfatRoError::Io)?;
    let vol = parse_bpb(&b0)?;

    let dir_clus = match find_in_directory(reader, &vol, vol.root_cluster, |de| {
        de.is_dir && de.name_matches_ci("image")
    })? {
        Some(img) => img.first_cluster,
        None => vol.root_cluster,
    };

    let mut found_cnt = 0u8;
    let mut elf_hdr_summary = None;

    if let Some(mdt) = find_in_directory(reader, &vol, dir_clus, |de| {
        !de.is_dir && de.name_matches_ci("modem.mdt")
    })? {
        found_cnt = found_cnt.saturating_add(1);
        if mdt.file_size >= 52 && mdt.file_size <= 65536 {
            let mut hdr_buf = [0u8; 4096];
            if mdt.file_size <= 4096 && read_file_bytes(reader, &vol, &mdt, &mut hdr_buf[..mdt.file_size as usize]).is_ok() {
                elf_hdr_summary = parse_elf32_mbn_summary(&hdr_buf);
            }
        }
    }
    if find_in_directory(reader, &vol, dir_clus, |de| !de.is_dir && de.name_matches_ci("wlanmdsp.mbn"))?.is_some() {
        found_cnt = found_cnt.saturating_add(1);
    }
    if find_in_directory(reader, &vol, dir_clus, |de| entry_name_matches_prefix_suffix(de, b"bdwlan", b".bin"))?.is_some() {
        found_cnt = found_cnt.saturating_add(1);
    }
    Ok((found_cnt, elf_hdr_summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MemDisk {
        blks: [[u8; BLOCK_SIZE]; 24],
    }

    impl MemDisk {
        fn new() -> Self {
            Self {
                blks: [[0u8; BLOCK_SIZE]; 24],
            }
        }
    }

    impl RoBlockReader for MemDisk {
        fn total_blocks_4k(&self) -> u64 {
            self.blks.len() as u64
        }

        fn read_block_4k(&mut self, block_idx: u64, out: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
            let idx = block_idx as usize;
            if idx >= self.blks.len() {
                return Err("EIO: OOB");
            }
            *out = self.blks[idx];
            Ok(())
        }
    }

    fn write_dir_entry(dst: &mut [u8], name11: &[u8; 11], attr: u8, clus: u32, size: u32) {
        dst[0..11].copy_from_slice(name11);
        dst[11] = attr;
        dst[20..22].copy_from_slice(&((clus >> 16) as u16).to_le_bytes());
        dst[26..28].copy_from_slice(&(clus as u16).to_le_bytes());
        dst[28..32].copy_from_slice(&size.to_le_bytes());
    }

    #[test]
    fn read_only_fat32_loads_bt_firmware_and_modem_elf() {
        let mut disk = MemDisk::new();
        // Build 4096-byte sector FAT32: rsvd=1, nfats=1, fat_sz=1, root_clus=2, total_secs=24
        let b0 = &mut disk.blks[0];
        b0[11..13].copy_from_slice(&4096u16.to_le_bytes());
        b0[13] = 1; // 1 sector per cluster = 4096B cluster
        b0[14..16].copy_from_slice(&1u16.to_le_bytes()); // reserved = 1
        b0[16] = 1; // 1 FAT
        b0[32..36].copy_from_slice(&24u32.to_le_bytes()); // total sectors
        b0[36..40].copy_from_slice(&1u32.to_le_bytes()); // fat_sz32 = 1
        b0[44..48].copy_from_slice(&2u32.to_le_bytes()); // root_clus = 2
        b0[510] = 0x55;
        b0[511] = 0xAA;

        // FAT at block 1: mark EOC for clusters 2..=6
        for c in 2usize..=6 {
            disk.blks[1][c * 4..c * 4 + 4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
        }

        // Data start = 1 + 1 = block 2 (cluster 2 = root)
        // Root contains directory "IMAGE" at cluster 3
        write_dir_entry(&mut disk.blks[2][0..32], b"IMAGE      ", 0x10, 3, 0);

        // Cluster 3 (block 3) = image/ dir entries: crbtfw32.tlv (c4, 16B), crnv32.bin (c5, 8B), modem.mdt (c6, 52B)
        write_dir_entry(&mut disk.blks[3][0..32], b"CRBTFW32TLV", 0x20, 4, 16);
        write_dir_entry(&mut disk.blks[3][32..64], b"CRNV32  BIN", 0x20, 5, 8);
        write_dir_entry(&mut disk.blks[3][64..96], b"MODEM   MDT", 0x20, 6, 52);

        disk.blks[4][..16].copy_from_slice(b"QCA_TLV_FW_TEST!");
        disk.blks[5][..8].copy_from_slice(b"NVMCFG32");
        disk.blks[6][0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
        disk.blks[6][4] = 1; // ELFCLASS32
        disk.blks[6][5] = 1; // ELFDATA2LSB
        disk.blks[6][6] = 1; // EV_CURRENT
        disk.blks[6][16..20].copy_from_slice(&[2, 0, 0xA4, 0]); // ET_EXEC, QDSP6(0xA4)

        let mut fw_out = [0u8; 64];
        let mut nvm_out = [0u8; 64];
        let cat = scan_and_load_bt_firmware(&mut disk, Some(&mut fw_out), Some(&mut nvm_out))
            .expect("scan bt_firmware");
        assert!(cat.valid_fs && cat.fw_file_found && cat.nvm_file_found);
        assert_eq!(cat.fw_size, 16);
        assert_eq!(cat.nvm_size, 8);
        assert_eq!(cat.fw_name_str(), "CRBTFW32.TLV");
        assert_eq!(&fw_out[..16], b"QCA_TLV_FW_TEST!");
        assert_eq!(&nvm_out[..8], b"NVMCFG32");

        let (mcnt, elf) = scan_modem_wlan_firmware_presence(&mut disk).expect("scan modem");
        assert_eq!(mcnt, 1);
        assert_eq!(elf.unwrap().e_machine, 0xA4);

        // Verify ELF32 PHDR table + directory stream helper
        let mut ph_mdt = [0u8; 128];
        ph_mdt[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
        ph_mdt[4] = 1;
        ph_mdt[5] = 1;
        ph_mdt[6] = 1;
        ph_mdt[16..18].copy_from_slice(&2u16.to_le_bytes());
        ph_mdt[18..20].copy_from_slice(&164u16.to_le_bytes());
        ph_mdt[28..32].copy_from_slice(&52u32.to_le_bytes());
        ph_mdt[42..44].copy_from_slice(&32u16.to_le_bytes());
        ph_mdt[44..46].copy_from_slice(&2u16.to_le_bytes());
        // PHDR 0: HASH segment (type=1, flags=0x0200_0000) -> excluded from PIL loadable
        ph_mdt[52..56].copy_from_slice(&1u32.to_le_bytes());
        ph_mdt[64..68].copy_from_slice(&0x8B00_0000u32.to_le_bytes());
        ph_mdt[72..76].copy_from_slice(&64u32.to_le_bytes());
        ph_mdt[76..80].copy_from_slice(&0x0200_0000u32.to_le_bytes());
        // PHDR 1: LOAD segment (p_paddr=0x8B00_1000, filesz=16, memsz=64)
        ph_mdt[84..88].copy_from_slice(&1u32.to_le_bytes());
        ph_mdt[96..100].copy_from_slice(&0x8B00_1000u32.to_le_bytes());
        ph_mdt[100..104].copy_from_slice(&16u32.to_le_bytes());
        ph_mdt[104..108].copy_from_slice(&64u32.to_le_bytes());
        ph_mdt[108..112].copy_from_slice(&7u32.to_le_bytes());

        let mut phs = [Elf32ProgramHeader::empty(); 4];
        let (eh, cnt) = parse_elf32_program_headers(&ph_mdt, &mut phs).unwrap();
        assert_eq!(cnt, 2);
        assert_eq!(eh.e_phnum, 2);
        assert!(!phs[0].is_qcom_pil_loadable());
        assert!(phs[1].is_qcom_pil_loadable());
        assert_eq!(phs[1].p_paddr, 0x8B00_1000);

        // Truncated PHDR slice must return BufferTooSmall instead of silent truncation
        let mut tiny_phs = [Elf32ProgramHeader::empty(); 1];
        assert_eq!(
            parse_elf32_program_headers(&ph_mdt, &mut tiny_phs),
            Err(VfatRoError::BufferTooSmall)
        );
        // Big-endian ELF32 rejected
        ph_mdt[5] = 2;
        assert_eq!(parse_elf32_mbn_summary(&ph_mdt), None);

        // Stateful sequential FatFileCursor across multi-chunk reads
        let (vol, dir_clus) = open_image_directory(&mut disk).unwrap();
        let mut cur = open_file_cursor_in_dir(&mut disk, &vol, dir_clus, "crbtfw32.tlv").unwrap();
        let mut streamed = [0u8; 16];
        let mut pos = 0usize;
        while !cur.done {
            let n = cur
                .read_next_chunk(&mut disk, &vol, 6, |off, ch| {
                    streamed[off..off + ch.len()].copy_from_slice(ch);
                    Ok(())
                })
                .unwrap();
            pos += n;
        }
        assert_eq!(pos, 16);
        assert_eq!(&streamed, b"QCA_TLV_FW_TEST!");
    }
}

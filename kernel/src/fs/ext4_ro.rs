//! Strictly Read-Only EXT4 Firmware & ELF/MBN Loader for Stock QTI Partitions (`bluetooth_a/b`, `modem_a/b`)
//!
//! Safety & Integrity Contract:
//! - Strictly READ-ONLY: zero write primitives (`INV-UFS-JRN-003` untouched).
//! - Allocation-free (`no_std`, stack-bounded buffers & caller-provided slice targets).
//! - Bounds-checks superblock, group descriptors, inode table, extent trees (depth <= 4), and directory `rec_len`.

#![allow(dead_code)]

#[cfg(not(test))]
use crate::fs::block::BLOCK_SIZE;
#[cfg(not(test))]
use crate::fs::vfat_ro::{
    format_bt_fw_filename, format_bt_nvm_filename, parse_elf32_mbn_summary, BtFirmwareCatalog,
    Elf32MbnSummary, RoBlockReader, VfatRoError,
};

#[cfg(test)]
#[path = "vfat_ro.rs"]
mod test_vfat;
#[cfg(test)]
use test_vfat::{
    format_bt_fw_filename, format_bt_nvm_filename, parse_elf32_mbn_summary, BtFirmwareCatalog,
    Elf32MbnSummary, RoBlockReader, VfatRoError,
};
#[cfg(test)]
const BLOCK_SIZE: usize = 4096;

const EXT4_SUPER_MAGIC: u16 = 0xEF53;
const EXT4_EXTENT_MAGIC: u16 = 0xF30A;
const EXT4_EXTENTS_FL: u32 = 0x0008_0000;
const EXT4_FEATURE_INCOMPAT_64BIT: u32 = 0x0080;
const EXT4_ROOT_INO: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ext4Volume {
    pub block_size: usize,
    pub blocks_count: u64,
    pub inodes_per_group: u32,
    pub inode_size: u16,
    pub desc_size: u16,
    pub first_data_block: u32,
    pub bgdt_block: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Ext4Inode {
    pub mode: u16,
    pub size: u64,
    pub flags: u32,
    pub i_block: [u8; 60],
}

#[inline]
fn le16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn le32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

pub fn parse_ext4_superblock(blk0: &[u8; BLOCK_SIZE], total_blocks_4k: u64) -> Result<Ext4Volume, VfatRoError> {
    let sb = &blk0[1024..2048];
    if le16(sb, 0x38) != EXT4_SUPER_MAGIC {
        return Err(VfatRoError::InvalidBootSector);
    }
    let log_bsz = le32(sb, 0x18);
    if log_bsz > 2 {
        return Err(VfatRoError::UnsupportedSectorSize);
    }
    let block_size = 1024usize << log_bsz;
    let inodes_per_group = le32(sb, 0x28);
    if inodes_per_group == 0 {
        return Err(VfatRoError::InvalidBootSector);
    }
    let rev_level = le32(sb, 0x4C);
    let inode_size = if rev_level == 0 { 128 } else { le16(sb, 0x58).max(128) };
    if inode_size as usize > block_size {
        return Err(VfatRoError::InvalidBootSector);
    }
    let incompat = le32(sb, 0x60);
    let raw_desc_sz = le16(sb, 0xFE);
    let desc_size = if (incompat & EXT4_FEATURE_INCOMPAT_64BIT) != 0 {
        raw_desc_sz.max(64)
    } else {
        32
    };
    let blocks_lo = le32(sb, 0x04) as u64;
    let blocks_hi = if (incompat & EXT4_FEATURE_INCOMPAT_64BIT) != 0 {
        le32(sb, 0x150) as u64
    } else {
        0
    };
    let blocks_count = (blocks_hi << 32) | blocks_lo;
    let max_fs_blocks = (total_blocks_4k * (BLOCK_SIZE as u64)) / (block_size as u64);
    let clamped_blocks = blocks_count.min(max_fs_blocks);
    let first_data_block = le32(sb, 0x14);
    let bgdt_block = if block_size == 1024 { 2 } else { 1 };
    Ok(Ext4Volume {
        block_size,
        blocks_count: clamped_blocks,
        inodes_per_group,
        inode_size,
        desc_size,
        first_data_block,
        bgdt_block,
    })
}

fn read_fs_block<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    fs_block: u64,
    out: &mut [u8; BLOCK_SIZE],
) -> Result<usize, VfatRoError> {
    if fs_block >= vol.blocks_count {
        return Err(VfatRoError::CorruptClusterChain);
    }
    let byte_off = fs_block
        .checked_mul(vol.block_size as u64)
        .ok_or(VfatRoError::CorruptClusterChain)?;
    let lba = byte_off / (BLOCK_SIZE as u64);
    let intra = (byte_off % (BLOCK_SIZE as u64)) as usize;
    let mut raw = [0u8; BLOCK_SIZE];
    reader.read_block_4k(lba, &mut raw).map_err(VfatRoError::Io)?;
    out[..vol.block_size].copy_from_slice(&raw[intra..intra + vol.block_size]);
    Ok(vol.block_size)
}

fn read_inode<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    ino: u32,
) -> Result<Ext4Inode, VfatRoError> {
    if ino == 0 {
        return Err(VfatRoError::FileNotFound);
    }
    let group = (ino - 1) / vol.inodes_per_group;
    let index = (ino - 1) % vol.inodes_per_group;

    let bg_byte_off = (group as u64) * (vol.desc_size as u64);
    let bg_fs_blk = vol.bgdt_block + bg_byte_off / (vol.block_size as u64);
    let bg_off_in_blk = (bg_byte_off % (vol.block_size as u64)) as usize;
    if bg_off_in_blk + (vol.desc_size as usize) > vol.block_size {
        return Err(VfatRoError::InvalidBootSector);
    }
    let mut bg_blk = [0u8; BLOCK_SIZE];
    read_fs_block(reader, vol, bg_fs_blk, &mut bg_blk)?;
    let bg = &bg_blk[bg_off_in_blk..];
    let itable_lo = le32(bg, 0x08) as u64;
    let itable_hi = if vol.desc_size >= 64 { le32(bg, 0x28) as u64 } else { 0 };
    let itable_blk = (itable_hi << 32) | itable_lo;

    let ino_byte_off = (index as u64) * (vol.inode_size as u64);
    let ino_fs_blk = itable_blk + ino_byte_off / (vol.block_size as u64);
    let ino_off_in_blk = (ino_byte_off % (vol.block_size as u64)) as usize;
    if ino_off_in_blk + 128 > vol.block_size {
        return Err(VfatRoError::InvalidBootSector);
    }
    let mut ino_blk = [0u8; BLOCK_SIZE];
    read_fs_block(reader, vol, ino_fs_blk, &mut ino_blk)?;
    let raw = &ino_blk[ino_off_in_blk..];
    let mode = le16(raw, 0x00);
    let size_lo = le32(raw, 0x04) as u64;
    let flags = le32(raw, 0x20);
    let size_hi = if (mode & 0xF000) == 0x8000 {
        le32(raw, 0x6C) as u64
    } else {
        0
    };
    let mut i_block = [0u8; 60];
    i_block.copy_from_slice(&raw[0x28..0x28 + 60]);
    Ok(Ext4Inode {
        mode,
        size: (size_hi << 32) | size_lo,
        flags,
        i_block,
    })
}

fn emit_zero_gap<F>(cursor_pos: &mut u64, upto: u64, cb: &mut F) -> Result<(), VfatRoError>
where
    F: FnMut(u64, &[u8]) -> Result<(), VfatRoError>,
{
    let zeros = [0u8; 512];
    while *cursor_pos < upto {
        let take = ((upto - *cursor_pos) as usize).min(zeros.len());
        cb(*cursor_pos, &zeros[..take])?;
        *cursor_pos += take as u64;
    }
    Ok(())
}

fn stream_extent_leaf<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    hdr_buf: &[u8],
    end_target: u64,
    start_off: u64,
    cursor_pos: &mut u64,
    cb: &mut F,
) -> Result<(), VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(u64, &[u8]) -> Result<(), VfatRoError>,
{
    if hdr_buf.len() < 12 || le16(hdr_buf, 0) != EXT4_EXTENT_MAGIC {
        return Err(VfatRoError::CorruptClusterChain);
    }
    let entries = le16(hdr_buf, 2) as usize;
    let max_entries = ((hdr_buf.len() - 12) / 12).min(entries);
    let bs = vol.block_size as u64;
    let mut blk_buf = [0u8; BLOCK_SIZE];
    for e in 0..max_entries {
        let eo = 12 + e * 12;
        let ee_block = le32(hdr_buf, eo) as u64;
        let raw_len = le16(hdr_buf, eo + 4);
        let unwritten = raw_len > 32768;
        let ee_len = if unwritten { raw_len - 32768 } else { raw_len } as u64;
        let ext_start = ee_block.saturating_mul(bs);
        if ext_start >= end_target {
            break;
        }
        let ext_end = ext_start.saturating_add(ee_len.saturating_mul(bs));
        if ext_end <= start_off || bs == 0 {
            continue;
        }
        // Emit zeros across any sparse ext4 hole preceding this extent
        let data_start = ext_start.max(*cursor_pos).min(end_target);
        if *cursor_pos < data_start {
            emit_zero_gap(cursor_pos, data_start, cb)?;
        }
        let start_hi = le16(hdr_buf, eo + 6) as u64;
        let start_lo = le32(hdr_buf, eo + 8) as u64;
        let pblk_start = (start_hi << 32) | start_lo;
        let start_b = if ext_start < *cursor_pos {
            (*cursor_pos - ext_start) / bs
        } else {
            0
        };
        for b in start_b..ee_len {
            let file_off = (ee_block + b).saturating_mul(bs);
            if file_off >= end_target {
                return Ok(());
            }
            let blk_end = file_off.saturating_add(bs).min(end_target);
            if blk_end <= *cursor_pos {
                continue;
            }
            let lo = cursor_pos.saturating_sub(file_off) as usize;
            let hi = (blk_end - file_off) as usize;
            if unwritten {
                blk_buf[lo..hi].fill(0);
            } else {
                read_fs_block(reader, vol, pblk_start + b, &mut blk_buf)?;
            }
            cb(file_off + (lo as u64), &blk_buf[lo..hi])?;
            *cursor_pos += (hi - lo) as u64;
        }
    }
    Ok(())
}

fn extent_idx_subtree_in_range(node_buf: &[u8], i: usize, entries: usize, bs: u64, start_off: u64, end_target: u64) -> (bool, bool) {
    let io = 12 + i * 12;
    let ei_start = (le32(node_buf, io) as u64).saturating_mul(bs);
    if ei_start >= end_target {
        return (false, true);
    }
    if i + 1 < entries {
        let next_io = 12 + (i + 1) * 12;
        let next_start = (le32(node_buf, next_io) as u64).saturating_mul(bs);
        if next_start <= start_off {
            return (false, false);
        }
    }
    (true, false)
}

fn walk_extent_node<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    hdr_buf: &[u8],
    end_target: u64,
    start_off: u64,
    cursor_pos: &mut u64,
    cb: &mut F,
    remain_depth: u16,
) -> Result<(), VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(u64, &[u8]) -> Result<(), VfatRoError>,
{
    if hdr_buf.len() < 12 || le16(hdr_buf, 0) != EXT4_EXTENT_MAGIC {
        return Err(VfatRoError::CorruptClusterChain);
    }
    let depth = le16(hdr_buf, 6);
    if depth == 0 {
        return stream_extent_leaf(reader, vol, hdr_buf, end_target, start_off, cursor_pos, cb);
    }
    if remain_depth == 0 || depth > remain_depth {
        return Err(VfatRoError::CorruptClusterChain);
    }
    let bs = vol.block_size as u64;
    let entries = (le16(hdr_buf, 2) as usize).min((hdr_buf.len() - 12) / 12);
    let mut child_blk = [0u8; BLOCK_SIZE];
    for i in 0..entries {
        let (visit, stop) = extent_idx_subtree_in_range(hdr_buf, i, entries, bs, start_off, end_target);
        if stop {
            break;
        }
        if !visit {
            continue;
        }
        let io = 12 + i * 12;
        let child_lo = le32(hdr_buf, io + 4) as u64;
        let child_hi = le16(hdr_buf, io + 8) as u64;
        let pblk = (child_hi << 32) | child_lo;
        let n = read_fs_block(reader, vol, pblk, &mut child_blk)?;
        walk_extent_node(
            reader,
            vol,
            &child_blk[..n],
            end_target,
            start_off,
            cursor_pos,
            cb,
            remain_depth - 1,
        )?;
    }
    Ok(())
}

fn stream_inode_bytes_range<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    inode: &Ext4Inode,
    start_off: u64,
    max_bytes: u64,
    mut cb: F,
) -> Result<(), VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(u64, &[u8]) -> Result<(), VfatRoError>,
{
    let end_target = inode.size.min(start_off.saturating_add(max_bytes));
    if start_off >= end_target || max_bytes == 0 || vol.block_size == 0 {
        return Ok(());
    }
    let bs = vol.block_size as u64;
    if (inode.flags & EXT4_EXTENTS_FL) == 0 {
        let mut blk_buf = [0u8; BLOCK_SIZE];
        let total_blks = end_target.div_ceil(bs);
        let direct = total_blks.min(12) as usize;
        let first_b = ((start_off / bs) as usize).min(direct);
        for b in first_b..direct {
            let pblk = le32(&inode.i_block, b * 4) as u64;
            let file_off = (b as u64).saturating_mul(bs);
            let blk_end = file_off.saturating_add(bs).min(end_target);
            if blk_end <= start_off {
                continue;
            }
            let lo = start_off.saturating_sub(file_off) as usize;
            let hi = (blk_end - file_off) as usize;
            if pblk == 0 {
                blk_buf[lo..hi].fill(0);
            } else {
                read_fs_block(reader, vol, pblk, &mut blk_buf)?;
            }
            cb(file_off + (lo as u64), &blk_buf[lo..hi])?;
        }
        return Ok(());
    }

    let mut cursor_pos = start_off;
    walk_extent_node(
        reader,
        vol,
        &inode.i_block,
        end_target,
        start_off,
        &mut cursor_pos,
        &mut cb,
        4,
    )?;
    if cursor_pos < end_target {
        emit_zero_gap(&mut cursor_pos, end_target, &mut cb)?;
    }
    Ok(())
}

fn stream_inode_bytes<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    inode: &Ext4Inode,
    cb: F,
) -> Result<(), VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(u64, &[u8]) -> Result<(), VfatRoError>,
{
    stream_inode_bytes_range(reader, vol, inode, 0, u64::MAX, cb)
}

fn find_in_ext4_dir<R, P>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    mut pred: P,
) -> Result<Option<(u32, u8, [u8; 48], usize)>, VfatRoError>
where
    R: RoBlockReader,
    P: FnMut(u8, &[u8]) -> bool,
{
    let dir_inode = read_inode(reader, vol, dir_ino)?;
    if (dir_inode.mode & 0xF000) != 0x4000 {
        return Err(VfatRoError::FileNotFound);
    }
    let mut found: Option<(u32, u8, [u8; 48], usize)> = None;
    stream_inode_bytes(reader, vol, &dir_inode, |_off, blk| {
        if found.is_some() {
            return Ok(());
        }
        let mut pos = 0usize;
        while pos + 8 <= blk.len() {
            let ino = le32(blk, pos);
            let rec_len = le16(blk, pos + 4) as usize;
            let name_len = blk[pos + 6] as usize;
            let ftype = blk[pos + 7];
            if rec_len < 8 || (rec_len & 3) != 0 || pos + rec_len > blk.len() {
                break;
            }
            if ino != 0 && name_len > 0 && pos + 8 + name_len <= pos + rec_len {
                let name_bytes = &blk[pos + 8..pos + 8 + name_len];
                if pred(ftype, name_bytes) {
                    let mut nm = [0u8; 48];
                    let cn = name_len.min(48);
                    nm[..cn].copy_from_slice(&name_bytes[..cn]);
                    found = Some((ino, ftype, nm, cn));
                    return Ok(());
                }
            }
            pos += rec_len;
        }
        Ok(())
    })?;
    Ok(found)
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

fn name_matches_prefix_suffix(name: &[u8], prefix: &[u8], suffix: &[u8]) -> bool {
    if name.len() < prefix.len() + suffix.len() {
        return false;
    }
    ascii_eq_ci(&name[..prefix.len()], prefix)
        && ascii_eq_ci(&name[name.len() - suffix.len()..], suffix)
}

pub fn is_ext4<R: RoBlockReader>(reader: &mut R) -> bool {
    let mut b0 = [0u8; BLOCK_SIZE];
    if reader.read_block_4k(0, &mut b0).is_err() {
        return false;
    }
    le16(&b0, 1024 + 0x38) == EXT4_SUPER_MAGIC
}

pub fn open_image_directory<R: RoBlockReader>(reader: &mut R) -> Result<(Ext4Volume, u32), VfatRoError> {
    let mut b0 = [0u8; BLOCK_SIZE];
    reader.read_block_4k(0, &mut b0).map_err(VfatRoError::Io)?;
    let vol = parse_ext4_superblock(&b0, reader.total_blocks_4k())?;
    let dir_ino = match find_in_ext4_dir(reader, &vol, EXT4_ROOT_INO, |ft, nm| {
        (ft == 2 || ft == 0) && ascii_eq_ci(nm, b"image")
    })? {
        Some((ino, _, _, _)) => ino,
        None => EXT4_ROOT_INO,
    };
    Ok((vol, dir_ino))
}

fn copy_name_into_32(src: &[u8], dst: &mut [u8; 32]) -> u8 {
    let n = src.len().min(32);
    dst[..n].copy_from_slice(&src[..n]);
    n as u8
}

fn read_inode_into_buf<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    ino: u32,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let inode = read_inode(reader, vol, ino)?;
    let fsz = inode.size as usize;
    if fsz > out.len() {
        return Err(VfatRoError::BufferTooSmall);
    }
    stream_inode_bytes(reader, vol, &inode, |off, chunk| {
        let s = off as usize;
        let e = s.saturating_add(chunk.len());
        if e <= out.len() {
            out[s..e].copy_from_slice(chunk);
        }
        Ok(())
    })?;
    Ok(fsz)
}

/// Scans an EXT4 `bluetooth_a`/`bluetooth_b` partition for `image/crbtfw*.tlv` and `image/crnv*.bin`,
/// preferring exact `rom_tag` filename (e.g. `crbtfw21.tlv`/`crnv21.bin` for `0x21`) when known.
pub fn scan_and_load_bt_firmware_for_rom<R: RoBlockReader>(
    reader: &mut R,
    fw_buf_opt: Option<&mut [u8]>,
    nvm_buf_opt: Option<&mut [u8]>,
    rom_tag: Option<u8>,
) -> Result<BtFirmwareCatalog, VfatRoError> {
    let (vol, dir_ino) = open_image_directory(reader)?;
    let mut cat = BtFirmwareCatalog::empty();
    cat.valid_fs = true;

    let fw_match = if let Some(tag) = rom_tag {
        let mut nb = [0u8; 12];
        let exact = format_bt_fw_filename(tag, &mut nb);
        match find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
            ft != 2 && ascii_eq_ci(nm, exact.as_bytes())
        })? {
            Some(m) => Some(m),
            None => find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
                ft != 2 && name_matches_prefix_suffix(nm, b"crbtfw", b".tlv")
            })?,
        }
    } else {
        find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
            ft != 2 && name_matches_prefix_suffix(nm, b"crbtfw", b".tlv")
        })?
    };

    if let Some((ino, _, nm, nlen)) = fw_match {
        let inode = read_inode(reader, &vol, ino)?;
        cat.fw_file_found = true;
        cat.fw_size = inode.size.min(u32::MAX as u64) as u32;
        cat.fw_name_len = copy_name_into_32(&nm[..nlen], &mut cat.fw_name);
        if let Some(buf) = fw_buf_opt {
            let _ = read_inode_into_buf(reader, &vol, ino, buf)?;
        }
    }

    let nvm_match = if let Some(tag) = rom_tag {
        let mut nb = [0u8; 10];
        let exact = format_bt_nvm_filename(tag, &mut nb);
        match find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
            ft != 2 && ascii_eq_ci(nm, exact.as_bytes())
        })? {
            Some(m) => Some(m),
            None => find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
                ft != 2 && name_matches_prefix_suffix(nm, b"crnv", b".bin")
            })?,
        }
    } else {
        find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
            ft != 2 && name_matches_prefix_suffix(nm, b"crnv", b".bin")
        })?
    };

    if let Some((ino, _, nm, nlen)) = nvm_match {
        let inode = read_inode(reader, &vol, ino)?;
        cat.nvm_file_found = true;
        cat.nvm_size = inode.size.min(u32::MAX as u64) as u32;
        cat.nvm_name_len = copy_name_into_32(&nm[..nlen], &mut cat.nvm_name);
        if let Some(buf) = nvm_buf_opt {
            let _ = read_inode_into_buf(reader, &vol, ino, buf)?;
        }
    }

    Ok(cat)
}

/// Scans an EXT4 `bluetooth_a`/`bluetooth_b` partition for `image/crbtfw*.tlv` and `image/crnv*.bin` (or root).
pub fn scan_and_load_bt_firmware<R: RoBlockReader>(
    reader: &mut R,
    fw_buf_opt: Option<&mut [u8]>,
    nvm_buf_opt: Option<&mut [u8]>,
) -> Result<BtFirmwareCatalog, VfatRoError> {
    scan_and_load_bt_firmware_for_rom(reader, fw_buf_opt, nvm_buf_opt, None)
}

/// Scans EXT4 `modem_a`/`modem_b` for `image/modem.mdt`, `image/wlanmdsp.mbn`, `image/bdwlan*`.
pub fn scan_modem_wlan_firmware_presence<R: RoBlockReader>(
    reader: &mut R,
) -> Result<(u8, Option<Elf32MbnSummary>), VfatRoError> {
    let (vol, dir_ino) = open_image_directory(reader)?;
    let mut found_cnt = 0u8;
    let mut elf_hdr_summary = None;

    if let Some((ino, _, _, _)) = find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
        ft != 2 && ascii_eq_ci(nm, b"modem.mdt")
    })? {
        found_cnt = found_cnt.saturating_add(1);
        let inode = read_inode(reader, &vol, ino)?;
        if inode.size >= 52 && inode.size <= 65536 {
            let mut hdr_buf = [0u8; 4096];
            let mut got = 0usize;
            let _ = stream_inode_bytes(reader, &vol, &inode, |off, chunk| {
                if off == 0 {
                    let n = chunk.len().min(4096);
                    hdr_buf[..n].copy_from_slice(&chunk[..n]);
                    got = n;
                }
                Ok(())
            });
            if got >= 52 {
                elf_hdr_summary = parse_elf32_mbn_summary(&hdr_buf[..got]);
            }
        }
    }
    if find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| ft != 2 && ascii_eq_ci(nm, b"wlanmdsp.mbn"))?.is_some() {
        found_cnt = found_cnt.saturating_add(1);
    }
    if find_in_ext4_dir(reader, &vol, dir_ino, |ft, nm| {
        ft != 2 && name_matches_prefix_suffix(nm, b"bdwlan", b".bin")
    })?.is_some()
    {
        found_cnt = found_cnt.saturating_add(1);
    }
    Ok((found_cnt, elf_hdr_summary))
}

pub fn read_named_file_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    name: &str,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let Some((ino, _, _, _)) = find_in_ext4_dir(reader, vol, dir_ino, |ft, nm| {
        ft != 2 && ascii_eq_ci(nm, name.as_bytes())
    })?
    else {
        return Err(VfatRoError::FileNotFound);
    };
    read_inode_into_buf(reader, vol, ino, out)
}

pub fn read_prefixed_file_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    prefix: &str,
    out: &mut [u8],
) -> Result<usize, VfatRoError> {
    let Some((ino, _, _, _)) = find_in_ext4_dir(reader, vol, dir_ino, |ft, nm| {
        ft != 2 && name_matches_prefix_suffix(nm, prefix.as_bytes(), b"")
    })?
    else {
        return Err(VfatRoError::FileNotFound);
    };
    read_inode_into_buf(reader, vol, ino, out)
}

#[derive(Debug, Clone, Copy)]
pub struct Ext4FileCursor {
    pub inode: Ext4Inode,
    pub cur_off: usize,
    pub done: bool,
}

impl Ext4FileCursor {
    pub fn read_next_chunk<R, F>(
        &mut self,
        reader: &mut R,
        vol: &Ext4Volume,
        max_bytes: usize,
        mut cb: F,
    ) -> Result<usize, VfatRoError>
    where
        R: RoBlockReader,
        F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>,
    {
        let total_size = self.inode.size as usize;
        if self.done || self.cur_off >= total_size || max_bytes == 0 {
            self.done = true;
            return Ok(0);
        }
        let mut emitted = 0usize;
        stream_inode_bytes_range(
            reader,
            vol,
            &self.inode,
            self.cur_off as u64,
            max_bytes as u64,
            |off, chunk| {
                cb(off as usize, chunk)?;
                emitted += chunk.len();
                Ok(())
            },
        )?;
        self.cur_off = self.cur_off.saturating_add(emitted);
        if self.cur_off >= total_size {
            self.done = true;
        }
        Ok(emitted)
    }
}

pub fn open_file_cursor_in_dir<R: RoBlockReader>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    name: &str,
) -> Result<Ext4FileCursor, VfatRoError> {
    let Some((ino, _, _, _)) = find_in_ext4_dir(reader, vol, dir_ino, |ft, nm| {
        ft != 2 && ascii_eq_ci(nm, name.as_bytes())
    })?
    else {
        return Err(VfatRoError::FileNotFound);
    };
    let inode = read_inode(reader, vol, ino)?;
    let done = inode.size == 0;
    Ok(Ext4FileCursor {
        inode,
        cur_off: 0,
        done,
    })
}

pub fn stream_named_file_range_in_dir<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    name: &str,
    start_off: usize,
    max_bytes: usize,
    mut cb: F,
) -> Result<usize, VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>,
{
    let Some((ino, _, _, _)) = find_in_ext4_dir(reader, vol, dir_ino, |ft, nm| {
        ft != 2 && ascii_eq_ci(nm, name.as_bytes())
    })?
    else {
        return Err(VfatRoError::FileNotFound);
    };
    let inode = read_inode(reader, vol, ino)?;
    let mut emitted = 0usize;
    stream_inode_bytes_range(reader, vol, &inode, start_off as u64, max_bytes as u64, |off, chunk| {
        cb(off as usize, chunk)?;
        emitted += chunk.len();
        Ok(())
    })?;
    Ok(emitted)
}

pub fn stream_named_file_in_dir<R, F>(
    reader: &mut R,
    vol: &Ext4Volume,
    dir_ino: u32,
    name: &str,
    cb: F,
) -> Result<usize, VfatRoError>
where
    R: RoBlockReader,
    F: FnMut(usize, &[u8]) -> Result<(), VfatRoError>,
{
    stream_named_file_range_in_dir(reader, vol, dir_ino, name, 0, usize::MAX, cb)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MemExt4Disk {
        blks: [[u8; BLOCK_SIZE]; 16],
    }

    impl MemExt4Disk {
        fn new() -> Self {
            Self {
                blks: [[0u8; BLOCK_SIZE]; 16],
            }
        }
    }

    impl RoBlockReader for MemExt4Disk {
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

    fn write_ext4_inode_extent(buf: &mut [u8], mode: u16, size: u32, pblk: u32) {
        buf[0..2].copy_from_slice(&mode.to_le_bytes());
        buf[4..8].copy_from_slice(&size.to_le_bytes());
        buf[0x20..0x24].copy_from_slice(&EXT4_EXTENTS_FL.to_le_bytes());
        // extent_header
        buf[0x28..0x2A].copy_from_slice(&EXT4_EXTENT_MAGIC.to_le_bytes());
        buf[0x2A..0x2C].copy_from_slice(&1u16.to_le_bytes()); // entries=1
        buf[0x2C..0x2E].copy_from_slice(&4u16.to_le_bytes()); // max=4
        buf[0x2E..0x30].copy_from_slice(&0u16.to_le_bytes()); // depth=0
        // extent[0]: ee_block=0, ee_len=1, start_hi=0, start_lo=pblk
        buf[0x34..0x38].copy_from_slice(&0u32.to_le_bytes());
        buf[0x38..0x3A].copy_from_slice(&1u16.to_le_bytes());
        buf[0x3A..0x3C].copy_from_slice(&0u16.to_le_bytes());
        buf[0x3C..0x40].copy_from_slice(&pblk.to_le_bytes());
    }

    fn write_dir_ent(blk: &mut [u8], off: usize, rec_len: u16, ino: u32, ftype: u8, name: &[u8]) {
        blk[off..off + 4].copy_from_slice(&ino.to_le_bytes());
        blk[off + 4..off + 6].copy_from_slice(&rec_len.to_le_bytes());
        blk[off + 6] = name.len() as u8;
        blk[off + 7] = ftype;
        blk[off + 8..off + 8 + name.len()].copy_from_slice(name);
    }

    #[test]
    fn read_only_ext4_loads_bt_firmware_and_modem_elf() {
        let mut d = MemExt4Disk::new();
        // Superblock at blk 0 + 1024: 4K blocks, 16 inodes, 256B inode, 64B desc
        let sb = &mut d.blks[0][1024..2048];
        sb[0x00..0x04].copy_from_slice(&16u32.to_le_bytes());
        sb[0x04..0x08].copy_from_slice(&16u32.to_le_bytes());
        sb[0x18..0x1C].copy_from_slice(&2u32.to_le_bytes()); // log_block_size = 2 => 4096
        sb[0x20..0x24].copy_from_slice(&16u32.to_le_bytes());
        sb[0x28..0x2C].copy_from_slice(&16u32.to_le_bytes());
        sb[0x38..0x3A].copy_from_slice(&EXT4_SUPER_MAGIC.to_le_bytes());
        sb[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes()); // rev=1
        sb[0x58..0x5A].copy_from_slice(&256u16.to_le_bytes());
        sb[0x60..0x64].copy_from_slice(&EXT4_FEATURE_INCOMPAT_64BIT.to_le_bytes());
        sb[0xFE..0x100].copy_from_slice(&64u16.to_le_bytes());

        // Block 1 = BGDT: bg_inode_table_lo = block 2
        d.blks[1][0x08..0x0C].copy_from_slice(&2u32.to_le_bytes());

        // Block 2 = Inode Table (ino 1..16):
        // ino 2 (root dir) -> blk 4
        write_ext4_inode_extent(&mut d.blks[2][256..512], 0x41ED, 4096, 4);
        // ino 3 (image dir) -> blk 5
        write_ext4_inode_extent(&mut d.blks[2][512..768], 0x41ED, 4096, 5);
        // ino 4 (crbtfw32.tlv, 12B) -> blk 6
        write_ext4_inode_extent(&mut d.blks[2][768..1024], 0x81A4, 12, 6);
        // ino 5 (crnv32.bin, 8B) -> blk 7
        write_ext4_inode_extent(&mut d.blks[2][1024..1280], 0x81A4, 8, 7);
        // ino 6 (modem.mdt, 52B ELF) -> blk 8
        write_ext4_inode_extent(&mut d.blks[2][1280..1536], 0x81A4, 52, 8);

        // Root dir (blk 4): "image" -> ino 3
        write_dir_ent(&mut d.blks[4], 0, 4096, 3, 2, b"image");
        // image/ dir (blk 5): crbtfw32.tlv, crnv32.bin, modem.mdt
        write_dir_ent(&mut d.blks[5], 0, 24, 4, 1, b"crbtfw32.tlv");
        write_dir_ent(&mut d.blks[5], 24, 24, 5, 1, b"crnv32.bin");
        write_dir_ent(&mut d.blks[5], 48, 4048, 6, 1, b"modem.mdt");

        d.blks[6][..12].copy_from_slice(b"EXT4_CRBT_FW");
        d.blks[7][..8].copy_from_slice(b"EXT4_NVM");
        d.blks[8][0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
        d.blks[8][4] = 1;
        d.blks[8][5] = 1;
        d.blks[8][6] = 1;
        d.blks[8][16..18].copy_from_slice(&2u16.to_le_bytes());
        d.blks[8][18..20].copy_from_slice(&0xA4u16.to_le_bytes());
        d.blks[8][24..28].copy_from_slice(&0x8B00_0000u32.to_le_bytes());
        d.blks[8][44..46].copy_from_slice(&4u16.to_le_bytes());

        assert!(is_ext4(&mut d));
        let mut fw = [0u8; 16];
        let mut nvm = [0u8; 16];
        let cat = scan_and_load_bt_firmware(&mut d, Some(&mut fw), Some(&mut nvm)).expect("ext4 bt");
        assert!(cat.valid_fs && cat.fw_file_found && cat.nvm_file_found);
        assert_eq!(&fw[..12], b"EXT4_CRBT_FW");
        assert_eq!(&nvm[..8], b"EXT4_NVM");

        let (cnt, elf) = scan_modem_wlan_firmware_presence(&mut d).expect("ext4 modem");
        assert_eq!(cnt, 1);
        assert_eq!(elf.unwrap().e_entry, 0x8B00_0000);

        let (vol, dir_ino) = open_image_directory(&mut d).unwrap();
        let mut cur = open_file_cursor_in_dir(&mut d, &vol, dir_ino, "crbtfw32.tlv").unwrap();
        let mut streamed = [0u8; 12];
        let mut total = 0usize;
        while !cur.done {
            total += cur
                .read_next_chunk(&mut d, &vol, 5, |off, ch| {
                    streamed[off..off + ch.len()].copy_from_slice(ch);
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(total, 12);
        assert_eq!(&streamed, b"EXT4_CRBT_FW");

        // Sparse extent hole test: file size = 3 * 4096 (blk0 = hole, blk1 = data@9, blk2 = trailing hole)
        let sino = &mut d.blks[2][1536..1792];
        sino[0..2].copy_from_slice(&0x81A4u16.to_le_bytes());
        sino[4..8].copy_from_slice(&(3 * 4096u32).to_le_bytes());
        sino[0x20..0x24].copy_from_slice(&EXT4_EXTENTS_FL.to_le_bytes());
        sino[0x28..0x2A].copy_from_slice(&EXT4_EXTENT_MAGIC.to_le_bytes());
        sino[0x2A..0x2C].copy_from_slice(&1u16.to_le_bytes());
        sino[0x2C..0x2E].copy_from_slice(&4u16.to_le_bytes());
        sino[0x2E..0x30].copy_from_slice(&0u16.to_le_bytes());
        sino[0x34..0x38].copy_from_slice(&1u32.to_le_bytes()); // ee_block = 1 (hole at block 0!)
        sino[0x38..0x3A].copy_from_slice(&1u16.to_le_bytes());
        sino[0x3C..0x40].copy_from_slice(&9u32.to_le_bytes());
        d.blks[9][0..4].copy_from_slice(b"SPAR");
        let sp_inode = read_inode(&mut d, &vol, 7).unwrap();
        let mut s_cur = Ext4FileCursor {
            inode: sp_inode,
            cur_off: 0,
            done: false,
        };
        let mut sparse_out = [0xAAu8; 3 * 4096];
        let mut sp_tot = 0usize;
        while !s_cur.done {
            sp_tot += s_cur
                .read_next_chunk(&mut d, &vol, 3000, |off, ch| {
                    sparse_out[off..off + ch.len()].copy_from_slice(ch);
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(sp_tot, 3 * 4096);
        assert!(sparse_out[..4096].iter().all(|&b| b == 0));
        assert_eq!(&sparse_out[4096..4100], b"SPAR");
        assert!(sparse_out[8192..].iter().all(|&b| b == 0));
    }
}

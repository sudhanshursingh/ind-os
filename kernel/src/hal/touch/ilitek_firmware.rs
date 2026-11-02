//! Ilitek ILI7807S Firmware Data Structures & Validation
//!
//! Constitutional references:
//! - Strictly `no_std` zero-allocation implementation.
//! - Deterministic block layout matching stock Motorola driver ground truth.

use super::ilitek_crc::{self, CrcError};

pub const ILITEK_CONTAINER_MAGIC: &[u8; 8] = b"ILIFWBLK";
pub const ILITEK_CONTAINER_VERSION: u32 = 1;
pub const ILITEK_MAX_BLOCKS: usize = 4;
pub const ILITEK_BASE_BLOCKS: usize = 3; // Blocks 1 (AP), 2 (DATA), 3 (TUNING) uploaded during normal boot
pub const ILITEK_BASE_PAYLOAD_LEN: usize = 90_624; // 81,920 + 8,192 + 512 bytes
pub const ILITEK_MAX_IRAM_ADDR: u32 = 0x020000; // 128 KB total IRAM capacity

/// Descriptor for a single memory block in the controller's IRAM space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct IlitekMemoryBlock {
    pub block_id: u32,
    pub target_addr: u32,
    pub length: u32,
    pub data_offset: u32,
}

impl IlitekMemoryBlock {
    /// Verify that the block's address range is within valid IRAM bounds.
    #[inline]
    pub const fn is_valid_address_range(&self) -> bool {
        if self.length == 0 {
            return false;
        }
        let end_addr = self.target_addr + self.length - 1;
        end_addr < ILITEK_MAX_IRAM_ADDR
    }

    /// Check if this block overlaps with another block.
    #[inline]
    pub const fn overlaps_with(&self, other: &Self) -> bool {
        let s1 = self.target_addr;
        let e1 = self.target_addr + self.length - 1;
        let s2 = other.target_addr;
        let e2 = other.target_addr + other.length - 1;

        !(e1 < s2 || e2 < s1)
    }
}

/// Static, zero-allocation container wrapping a compiled blocked firmware asset.
#[derive(Debug, Clone, Copy)]
pub struct IlitekFirmwareImage<'a> {
    raw_container: &'a [u8],
    num_blocks: usize,
    total_payload_len: usize,
    expected_crc: u32,
    core_version: u32,
    protocol_version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareValidationError {
    ContainerTooSmall,
    InvalidMagic,
    UnsupportedVersion(u32),
    InvalidBlockCount(usize),
    BlockOutOfBounds,
    OverlappingBlocks,
    AddressOutOfIramRange(u32),
    PayloadLengthMismatch,
    CrcCheckFailed(CrcError),
}

impl<'a> IlitekFirmwareImage<'a> {
    /// Parse and validate a firmware container image from a byte slice.
    ///
    /// Requires zero heap allocation. Returns `Err` if header or block descriptors are invalid.
    pub fn parse(raw_container: &'a [u8]) -> Result<Self, FirmwareValidationError> {
        // Minimum header size: 32 bytes header + 4 * 16 bytes descriptors = 96 bytes
        if raw_container.len() < 96 {
            return Err(FirmwareValidationError::ContainerTooSmall);
        }

        // Validate Magic
        if &raw_container[0..8] != ILITEK_CONTAINER_MAGIC {
            return Err(FirmwareValidationError::InvalidMagic);
        }

        // Validate Version
        let version = u32::from_le_bytes([
            raw_container[8], raw_container[9], raw_container[10], raw_container[11]
        ]);
        if version != ILITEK_CONTAINER_VERSION {
            return Err(FirmwareValidationError::UnsupportedVersion(version));
        }

        let total_payload_len = u32::from_le_bytes([
            raw_container[12], raw_container[13], raw_container[14], raw_container[15]
        ]) as usize;

        let expected_crc = u32::from_le_bytes([
            raw_container[16], raw_container[17], raw_container[18], raw_container[19]
        ]);

        let num_blocks = u32::from_le_bytes([
            raw_container[20], raw_container[21], raw_container[22], raw_container[23]
        ]) as usize;

        if num_blocks != ILITEK_MAX_BLOCKS {
            return Err(FirmwareValidationError::InvalidBlockCount(num_blocks));
        }

        let core_version = u32::from_le_bytes([
            raw_container[24], raw_container[25], raw_container[26], raw_container[27]
        ]);

        let protocol_version = u32::from_le_bytes([
            raw_container[28], raw_container[29], raw_container[30], raw_container[31]
        ]);

        let header_and_descs_len = 32 + num_blocks * 16;
        if raw_container.len() != header_and_descs_len + total_payload_len {
            return Err(FirmwareValidationError::PayloadLengthMismatch);
        }

        let image = Self {
            raw_container,
            num_blocks,
            total_payload_len,
            expected_crc,
            core_version,
            protocol_version,
        };

        // Validate all block descriptors and ensure non-overlapping layout
        image.validate_blocks()?;

        Ok(image)
    }

    /// Read the descriptor for block at index `idx` (0..4).
    #[inline]
    pub fn block_desc(&self, idx: usize) -> Option<IlitekMemoryBlock> {
        if idx >= self.num_blocks {
            return None;
        }
        let offset = 32 + idx * 16;
        let d = &self.raw_container[offset..offset + 16];
        Some(IlitekMemoryBlock {
            block_id: u32::from_le_bytes([d[0], d[1], d[2], d[3]]),
            target_addr: u32::from_le_bytes([d[4], d[5], d[6], d[7]]),
            length: u32::from_le_bytes([d[8], d[9], d[10], d[11]]),
            data_offset: u32::from_le_bytes([d[12], d[13], d[14], d[15]]),
        })
    }

    /// Retrieve the payload byte slice for a given block.
    #[inline]
    pub fn block_payload(&self, desc: &IlitekMemoryBlock) -> Option<&'a [u8]> {
        let payload_base = 32 + self.num_blocks * 16;
        let start = payload_base + (desc.data_offset as usize);
        let end = start + (desc.length as usize);
        if end <= self.raw_container.len() {
            Some(&self.raw_container[start..end])
        } else {
            None
        }
    }

    /// Validate all descriptors against bounds, IRAM ranges, and overlap.
    fn validate_blocks(&self) -> Result<(), FirmwareValidationError> {
        let mut blocks = [IlitekMemoryBlock {
            block_id: 0,
            target_addr: 0,
            length: 0,
            data_offset: 0,
        }; ILITEK_MAX_BLOCKS];

        for i in 0..self.num_blocks {
            let b = self.block_desc(i).ok_or(FirmwareValidationError::BlockOutOfBounds)?;
            if !b.is_valid_address_range() {
                return Err(FirmwareValidationError::AddressOutOfIramRange(b.target_addr));
            }
            if (b.data_offset as usize) + (b.length as usize) > self.total_payload_len {
                return Err(FirmwareValidationError::BlockOutOfBounds);
            }
            blocks[i] = b;
        }

        // Overlap verification
        for i in 0..self.num_blocks {
            for j in (i + 1)..self.num_blocks {
                if blocks[i].overlaps_with(&blocks[j]) {
                    return Err(FirmwareValidationError::OverlappingBlocks);
                }
            }
        }

        Ok(())
    }

    /// Verify the embedded AP CRC against Block 1 data.
    pub fn verify_integrity(&self) -> Result<u32, FirmwareValidationError> {
        let b1_desc = self.block_desc(0).ok_or(FirmwareValidationError::BlockOutOfBounds)?;
        let b1_data = self.block_payload(&b1_desc).ok_or(FirmwareValidationError::BlockOutOfBounds)?;

        let crc = ilitek_crc::verify_ap_firmware_crc(b1_data)
            .map_err(FirmwareValidationError::CrcCheckFailed)?;

        if crc != self.expected_crc {
            return Err(FirmwareValidationError::CrcCheckFailed(
                CrcError::ChecksumMismatch {
                    expected: self.expected_crc,
                    computed: crc,
                },
            ));
        }

        Ok(crc)
    }

    #[inline]
    pub const fn expected_crc(&self) -> u32 {
        self.expected_crc
    }

    #[inline]
    pub const fn core_version(&self) -> u32 {
        self.core_version
    }

    #[inline]
    pub const fn protocol_version(&self) -> u32 {
        self.protocol_version
    }

    #[inline]
    pub const fn total_payload_len(&self) -> usize {
        self.total_payload_len
    }

    #[inline]
    pub const fn num_blocks(&self) -> usize {
        self.num_blocks
    }

    /// Number of base firmware blocks uploaded to IRAM during normal boot (Blocks 1, 2, 3).
    /// Block 5 is gesture/MP code overlay and is not uploaded during normal host download.
    #[inline]
    pub const fn num_base_blocks(&self) -> usize {
        ILITEK_BASE_BLOCKS
    }

    /// Total payload size of base firmware blocks (90,624 bytes).
    #[inline]
    pub const fn base_payload_len(&self) -> usize {
        ILITEK_BASE_PAYLOAD_LEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stock_firmware_container_parsing() {
        let container = include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        let image = IlitekFirmwareImage::parse(container).expect("Failed to parse stock container");

        assert_eq!(image.num_blocks(), 4);
        assert_eq!(image.total_payload_len(), 127_488);
        assert_eq!(image.expected_crc(), 0xFEA9_BCBD);
        assert_eq!(image.core_version(), 0x01040608);
        assert_eq!(image.protocol_version(), 0x05060000);

        let b1 = image.block_desc(0).unwrap();
        assert_eq!(b1.block_id, 1);
        assert_eq!(b1.target_addr, 0x000000);
        assert_eq!(b1.length, 81920);

        let b2 = image.block_desc(1).unwrap();
        assert_eq!(b2.block_id, 2);
        assert_eq!(b2.target_addr, 0x01D000);
        assert_eq!(b2.length, 8192);

        let b3 = image.block_desc(2).unwrap();
        assert_eq!(b3.block_id, 3);
        assert_eq!(b3.target_addr, 0x01F000);
        assert_eq!(b3.length, 512);

        let b5 = image.block_desc(3).unwrap();
        assert_eq!(b5.block_id, 5);
        assert_eq!(b5.target_addr, 0x014000);
        assert_eq!(b5.length, 36864);

        let verified_crc = image.verify_integrity().expect("Integrity check failed");
        assert_eq!(verified_crc, 0xFEA9_BCBD);
    }

    #[test]
    fn test_corrupted_magic_rejection() {
        let mut container = *include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        container[0] = b'X';
        let result = IlitekFirmwareImage::parse(&container);
        assert!(matches!(result, Err(FirmwareValidationError::InvalidMagic)));
    }

    #[test]
    fn test_out_of_bounds_address_rejection() {
        let mut container = *include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        // Descriptors start at offset 32. Modify Block 1 target_addr (offset 36..40) to 0x030000 (> 128KB)
        container[36..40].copy_from_slice(&0x030000u32.to_le_bytes());
        let result = IlitekFirmwareImage::parse(&container);
        assert!(matches!(result, Err(FirmwareValidationError::AddressOutOfIramRange(_))));
    }
}


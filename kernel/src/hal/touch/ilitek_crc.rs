//! Ilitek ILI7807S CRC-32/MPEG-2 Implementation
//!
//! Constitutional references:
//! - Strictly `no_std` zero-allocation implementation.
//! - Algorithm: CRC-32/MPEG-2 (ISO/IEC 13818-1)
//! - Polynomial: 0x04C1_1DB7
//! - Initial Seed: 0xFFFF_FFFF
//! - Input Reflection: false
//! - Output Reflection: false
//! - XOR Out: 0x0000_0000

/// Exact calculation lengths for the three verified stock integrity regions
pub const AP_CALCULATION_LEN: usize = 0x13FFC;     // 81,916 bytes
pub const DATA_CALCULATION_LEN: usize = 0x1FFC;    // 8,188 bytes
pub const TUNING_CALCULATION_LEN: usize = 0x1FC;   // 508 bytes

/// Known-good CRC values from stock firmware container trailers
pub const EXPECTED_AP_CRC: u32 = 0xFEA9_BCBD;
pub const EXPECTED_DATA_CRC: u32 = 0xCA3E_7527;
pub const EXPECTED_TUNING_CRC: u32 = 0x94D9_C4DD;

/// CRC-32/MPEG-2 Calculator
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IlitekCrc32 {
    state: u32,
}

impl IlitekCrc32 {
    /// Initialize a new CRC calculator with the MPEG-2 seed 0xFFFF_FFFF.
    pub const fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    /// Feed a byte slice into the CRC calculation.
    pub fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.state ^= (byte as u32) << 24;
            for _ in 0..8 {
                if (self.state & 0x8000_0000) != 0 {
                    self.state = (self.state << 1) ^ 0x04C1_1DB7;
                } else {
                    self.state <<= 1;
                }
            }
        }
    }

    /// Return the final 32-bit checksum (no final XOR).
    pub const fn finish(self) -> u32 {
        self.state
    }

    /// Convenience helper to compute CRC-32/MPEG-2 in a single step.
    pub fn calculate(data: &[u8]) -> u32 {
        let mut crc = Self::new();
        crc.update(data);
        crc.finish()
    }
}

/// Verify Block 1 AP firmware integrity.
///
/// Stock driver parameter: calculation length is 0x13FFC (81,916 bytes).
/// Stored checksum is located at offset 0x13FFC..0x14000 (4 bytes big-endian).
pub fn verify_ap_firmware_crc(block1_data: &[u8]) -> Result<u32, CrcError> {
    if block1_data.len() < 0x14000 {
        return Err(CrcError::BufferTooShort(block1_data.len()));
    }

    let calculation_slice = &block1_data[..0x13FFC];
    let computed = IlitekCrc32::calculate(calculation_slice);

    let stored = u32::from_be_bytes([
        block1_data[0x13FFC],
        block1_data[0x13FFD],
        block1_data[0x13FFE],
        block1_data[0x13FFF],
    ]);

    if computed != stored {
        return Err(CrcError::ChecksumMismatch {
            expected: stored,
            computed,
        });
    }

    Ok(computed)
}

/// Verify Block 2 DATA firmware integrity.
///
/// Stock driver parameter: calculation length is 0x1FFC (8,188 bytes).
/// Stored checksum is located at offset 0x1FFC..0x2000 (4 bytes big-endian).
pub fn verify_data_firmware_crc(block2_data: &[u8]) -> Result<u32, CrcError> {
    if block2_data.len() < 0x2000 {
        return Err(CrcError::BufferTooShort(block2_data.len()));
    }

    let calculation_slice = &block2_data[..0x1FFC];
    let computed = IlitekCrc32::calculate(calculation_slice);

    let stored = u32::from_be_bytes([
        block2_data[0x1FFC],
        block2_data[0x1FFD],
        block2_data[0x1FFE],
        block2_data[0x1FFF],
    ]);

    if computed != stored {
        return Err(CrcError::ChecksumMismatch {
            expected: stored,
            computed,
        });
    }

    Ok(computed)
}

/// Verify Block 3 TUNING firmware integrity.
///
/// Stock driver parameter: calculation length is 0x1FC (508 bytes).
/// Stored checksum is located at offset 0x1FC..0x200 (4 bytes big-endian).
pub fn verify_tuning_firmware_crc(block3_data: &[u8]) -> Result<u32, CrcError> {
    if block3_data.len() < 0x200 {
        return Err(CrcError::BufferTooShort(block3_data.len()));
    }

    let calculation_slice = &block3_data[..0x1FC];
    let computed = IlitekCrc32::calculate(calculation_slice);

    let stored = u32::from_be_bytes([
        block3_data[0x1FC],
        block3_data[0x1FD],
        block3_data[0x1FE],
        block3_data[0x1FF],
    ]);

    if computed != stored {
        return Err(CrcError::ChecksumMismatch {
            expected: stored,
            computed,
        });
    }

    Ok(computed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcError {
    BufferTooShort(usize),
    ChecksumMismatch { expected: u32, computed: u32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_standard_mpeg2_test_vector() {
        // Standard check vector: ASCII "123456789" -> 0x0376E6E7
        let input = b"123456789";
        let crc = IlitekCrc32::calculate(input);
        assert_eq!(crc, 0x0376_E6E7);
    }

    #[test]
    fn test_incremental_vs_oneshot() {
        let input = b"Ilitek ILI7807S Touch Controller Firmware CRC";
        let oneshot = IlitekCrc32::calculate(input);

        let mut incremental = IlitekCrc32::new();
        incremental.update(&input[..10]);
        incremental.update(&input[10..25]);
        incremental.update(&input[25..]);
        assert_eq!(incremental.finish(), oneshot);
    }

    #[test]
    fn test_actual_stock_firmware_ap_crc() {
        // Read actual stock blocked container generated by convert_fw
        let container = include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        // Header: 32 bytes. Block descriptors: 4 * 16 = 64 bytes.
        // Block 1 data starts at offset 96, length 81920 (0x14000).
        let block1_start = 32 + 64;
        let block1_end = block1_start + 81920;
        let block1 = &container[block1_start..block1_end];

        let result = verify_ap_firmware_crc(block1);
        assert!(result.is_ok());
        let verified_crc = result.unwrap();
        assert_eq!(verified_crc, EXPECTED_AP_CRC);
    }

    #[test]
    fn test_actual_stock_firmware_data_crc() {
        let container = include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        let block2_start = 96 + 81920;
        let block2_end = block2_start + 8192;
        let block2 = &container[block2_start..block2_end];

        let result = verify_data_firmware_crc(block2);
        assert!(result.is_ok());
        let verified_crc = result.unwrap();
        assert_eq!(verified_crc, EXPECTED_DATA_CRC);
    }

    #[test]
    fn test_actual_stock_firmware_tuning_crc() {
        let container = include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
        let block3_start = 96 + 81920 + 8192;
        let block3_end = block3_start + 512;
        let block3 = &container[block3_start..block3_end];

        let result = verify_tuning_firmware_crc(block3);
        assert!(result.is_ok());
        let verified_crc = result.unwrap();
        assert_eq!(verified_crc, EXPECTED_TUNING_CRC);
    }

    #[test]
    fn test_crc_rejection_on_corruption() {
        let mut corrupted_block = [0u8; 0x14000];
        // Valid stored CRC
        corrupted_block[0x13FFC..0x14000].copy_from_slice(&EXPECTED_AP_CRC.to_be_bytes());
        // Deliberate payload corruption
        corrupted_block[100] = 0xAA;

        let result = verify_ap_firmware_crc(&corrupted_block);
        assert!(matches!(result, Err(CrcError::ChecksumMismatch { .. })));
    }
}


//! Automatically generated from stock FW_ILITEK_TDDI_TM.bin by tools/convert_fw.rs
//! Total payload: 127488 bytes across 4 blocks. AP CRC: 0xFEA9BCBD

pub static FIRMWARE_CONTAINER_RAW: &[u8] = include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");

pub const FIRMWARE_TOTAL_PAYLOAD: usize = 127488;
pub const FIRMWARE_EXPECTED_CRC: u32 = 0xFEA9BCBD;
pub const FIRMWARE_CORE_VERSION: u32 = 0x1040608;
pub const FIRMWARE_PROTOCOL_VERSION: u32 = 0x5060000;

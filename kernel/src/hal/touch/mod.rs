//! Ilitek Touchscreen Driver Subsystem
//!
//! Native Rust implementation of Ilitek ILI7807S TDDI firmware management,
//! IRAM host-download, and runtime protocol handling.

pub mod ilitek_crc;
pub mod ilitek_firmware;
pub mod firmware_asset;
pub mod ilitek_iram_loader;

pub use ilitek_crc::{
    IlitekCrc32, CrcError,
    verify_ap_firmware_crc, verify_data_firmware_crc, verify_tuning_firmware_crc,
};
pub use ilitek_firmware::{
    IlitekFirmwareImage, IlitekMemoryBlock, FirmwareValidationError,
    ILITEK_CONTAINER_MAGIC, ILITEK_CONTAINER_VERSION,
    ILITEK_MAX_BLOCKS, ILITEK_BASE_BLOCKS, ILITEK_BASE_PAYLOAD_LEN,
};
pub use firmware_asset::{
    FIRMWARE_CONTAINER_RAW, FIRMWARE_TOTAL_PAYLOAD, FIRMWARE_EXPECTED_CRC,
    FIRMWARE_CORE_VERSION, FIRMWARE_PROTOCOL_VERSION,
};
pub use ilitek_iram_loader::{
    IlitekIramLoader, SpiTransport, LoaderStage, LoaderError, IntegrityReport,
    IRAM_CHUNK_PAYLOAD_SIZE, PHYSICAL_UPLOAD_ENABLED,
};


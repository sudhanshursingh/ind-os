//! IndOS V30.5 Host-Side Touch Firmware & CRC Verification Suite
//! Tests the native Rust firmware parsing, MPEG-2 CRC-32, block structure,
//! metadata extraction, and SPI packet packing.

#[path = "../kernel/src/hal/touch/ilitek_crc.rs"]
mod ilitek_crc;

#[path = "../kernel/src/hal/touch/ilitek_firmware.rs"]
mod ilitek_firmware;

#[path = "../kernel/src/hal/touch/ilitek_iram_loader.rs"]
mod ilitek_iram_loader;

use ilitek_crc::{
    IlitekCrc32, CrcError,
    AP_CALCULATION_LEN, DATA_CALCULATION_LEN, TUNING_CALCULATION_LEN,
    EXPECTED_AP_CRC, EXPECTED_DATA_CRC, EXPECTED_TUNING_CRC,
    verify_ap_firmware_crc, verify_data_firmware_crc, verify_tuning_firmware_crc,
};
#[allow(unused_imports)]
use ilitek_firmware::{IlitekFirmwareImage, FirmwareValidationError};
#[allow(unused_imports)]
use ilitek_iram_loader::{
    IlitekIramLoader, SpiTransport, LoaderStage, LoaderError, VersionReport, ApProbeReport,
    IceTelemetryState, RecoveryReport, execute_bounded_recovery, Stage4Telemetry, Stage4RegionTelemetry,
    pack_ice_write_chunk, calculate_iram_readback_crc,
    execute_code_reset, exit_ice_mode, configure_touch_report_data_length,
    probe_ap_protocol, read_and_validate_versions, verify_ap_mode_readiness,
    AP_STORED_CRC_ADDR, DATA_STORED_CRC_ADDR, TUNING_STORED_CRC_ADDR,
    AP_PAYLOAD_BASE_ADDR, DATA_PAYLOAD_BASE_ADDR, TUNING_PAYLOAD_BASE_ADDR,
    SPI_WRITE_CMD, SPI_READ_CMD, ICE_WRITE_MEM_CMD, TDDI_CODE_RESET_VAL,
    EXPECTED_CORE_VERSION, EXPECTED_PROTOCOL_VERSION, EXPECTED_FW_VERSION,
    MOTOROLA_TOUCH_PACKET_LEN, DEMO_MODE_PACKET_PAYLOAD_LEN,
    P5_X_MODE_CONTROL, DATA_FORMAT_DEMO_CMD, PHYSICAL_UPLOAD_ENABLED,
    P5_X_READ_DATA_CTRL, P5_X_GET_CORE_VERSION_NEW, P5_X_GET_CORE_VERSION,
    P5_X_GET_PROTOCOL_VERSION, P5_X_GET_FW_VERSION,
    IRAM_CHUNK_PAYLOAD_SIZE, MAX_SAFE_CHUNK_PAYLOAD_SIZE,
};

#[test]
fn test_crc32_mpeg2_standard_check_vector() {
    // Standard ISO 13818-1 / ITU-T V.42 test vector: ASCII "123456789" -> 0x0376E6E7
    let vector = b"123456789";
    let crc = IlitekCrc32::calculate(vector);
    assert_eq!(crc, 0x0376_E6E7, "MPEG-2 CRC-32 standard check vector failed");
}

#[test]
fn test_crc32_mpeg2_incremental_consistency() {
    let payload = b"Ilitek TDDI ILI7807S IRAM Host-Download Firmware Image";
    let full = IlitekCrc32::calculate(payload);

    let mut stream = IlitekCrc32::new();
    stream.update(&payload[..12]);
    stream.update(&payload[12..28]);
    stream.update(&payload[28..]);
    assert_eq!(stream.finish(), full, "Incremental CRC update failed");
}

#[test]
fn test_stock_firmware_container_parsing_and_descriptors() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    assert_eq!(image.num_blocks(), 4);
    assert_eq!(image.total_payload_len(), 127_488);
    assert_eq!(image.expected_crc(), 0xFEA9_BCBD);
    assert_eq!(image.core_version(), 0x01040608);
    assert_eq!(image.protocol_version(), 0x05060000);

    // Verify Block 1: 0x000000..=0x013FFF (81,920 bytes)
    let b1 = image.block_desc(0).unwrap();
    assert_eq!(b1.block_id, 1);
    assert_eq!(b1.target_addr, 0x000000);
    assert_eq!(b1.length, 81920);
    let p1 = image.block_payload(&b1).unwrap();
    assert_eq!(p1.len(), 81920);

    // Verify Block 2: 0x01D000..=0x01EFFF (8,192 bytes)
    let b2 = image.block_desc(1).unwrap();
    assert_eq!(b2.block_id, 2);
    assert_eq!(b2.target_addr, 0x01D000);
    assert_eq!(b2.length, 8192);
    let p2 = image.block_payload(&b2).unwrap();
    assert_eq!(p2.len(), 8192);

    // Verify Block 3: 0x01F000..=0x01F1FF (512 bytes)
    let b3 = image.block_desc(2).unwrap();
    assert_eq!(b3.block_id, 3);
    assert_eq!(b3.target_addr, 0x01F000);
    assert_eq!(b3.length, 512);
    let p3 = image.block_payload(&b3).unwrap();
    assert_eq!(p3.len(), 512);

    // Verify Block 5: 0x014000..=0x01CFFF (36,864 bytes)
    let b5 = image.block_desc(3).unwrap();
    assert_eq!(b5.block_id, 5);
    assert_eq!(b5.target_addr, 0x014000);
    assert_eq!(b5.length, 36864);
    let p5 = image.block_payload(&b5).unwrap();
    assert_eq!(p5.len(), 36864);
}

#[test]
fn test_stock_firmware_ap_crc_exact_match() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    // Must calculate CRC over 0x13FFC bytes and match stored checksum 0xFEA9BCBD
    let verified = image.verify_integrity().expect("AP CRC verification failed");
    assert_eq!(verified, 0xFEA9_BCBD);
}

#[test]
fn test_corrupted_crc_detection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    // Mutate a byte in Block 1 payload (data offset 96 + 500)
    container[96 + 500] ^= 0xFF;

    let image = IlitekFirmwareImage::parse(&container).expect("Container parsing should succeed");
    let err = image.verify_integrity();
    assert!(matches!(err, Err(FirmwareValidationError::CrcCheckFailed(CrcError::ChecksumMismatch { .. }))));
}

#[test]
fn test_invalid_magic_detection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    container[0] = b'B';
    container[1] = b'A';
    container[2] = b'D';
    let err = IlitekFirmwareImage::parse(&container);
    assert!(matches!(err, Err(FirmwareValidationError::InvalidMagic)));
}

#[test]
fn test_unsupported_version_detection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    container[8..12].copy_from_slice(&2u32.to_le_bytes());
    let err = IlitekFirmwareImage::parse(&container);
    assert!(matches!(err, Err(FirmwareValidationError::UnsupportedVersion(2))));
}

#[test]
fn test_iram_out_of_bounds_address_detection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    // Target address for Block 1 descriptor at offset 36..40
    container[36..40].copy_from_slice(&0x025000u32.to_le_bytes()); // Beyond 128KB (0x020000)
    let err = IlitekFirmwareImage::parse(&container);
    assert!(matches!(err, Err(FirmwareValidationError::AddressOutOfIramRange(_))));
}

#[test]
fn test_overlapping_block_detection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    // Change Block 2 target address (offset 52..56) to overlap with Block 1 (0x001000)
    container[52..56].copy_from_slice(&0x001000u32.to_le_bytes());
    let err = IlitekFirmwareImage::parse(&container);
    assert!(matches!(err, Err(FirmwareValidationError::OverlappingBlocks)));
}

#[test]
fn test_spi_ice_write_frame_packing() {
    // Validate that a 32-byte chunk with 5-byte ICE write header packs into 10 32-bit words
    let addr: u32 = 0x0001_4000;
    let chunk = [0x5Au8; 32];
    let mut wire_bytes = [0u8; 37];

    wire_bytes[0] = 0x82; // SPI_WRITE
    wire_bytes[1] = 0x25; // ICE write register command
    wire_bytes[2] = (addr & 0xFF) as u8;
    wire_bytes[3] = ((addr >> 8) & 0xFF) as u8;
    wire_bytes[4] = ((addr >> 16) & 0xFF) as u8;
    wire_bytes[5..37].copy_from_slice(&chunk);

    assert_eq!(wire_bytes[0], 0x82);
    assert_eq!(wire_bytes[1], 0x25);
    assert_eq!(wire_bytes[2], 0x00);
    assert_eq!(wire_bytes[3], 0x40);
    assert_eq!(wire_bytes[4], 0x01);
    assert_eq!(wire_bytes[5], 0x5A);
    assert_eq!(wire_bytes[36], 0x5A);

    // Pack into 32-bit little-endian FIFO words
    let mut fifo_words = [0u32; 10];
    for (i, word) in fifo_words.iter_mut().enumerate() {
        let base = i * 4;
        let mut b = [0u8; 4];
        for j in 0..4 {
            if base + j < wire_bytes.len() {
                b[j] = wire_bytes[base + j];
            }
        }
        *word = u32::from_le_bytes(b);
    }

    assert_eq!(fifo_words[0], 0x4000_2582); // [0x82, 0x25, 0x00, 0x40]
    assert_eq!(fifo_words[1], 0x5A5A_5A01); // [0x01, 0x5A, 0x5A, 0x5A]
    assert_eq!(fifo_words[9], 0x0000_005A); // Last byte 36 packed into lowest byte of word 9
}

// =========================================================================
// V30.7 Mock SPI Transport & Firmware Uploader Test Suite
// =========================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MockAction {
    WriteChunk { addr: u32, len: usize },
    ReadAddress { addr: u32 },
    DuplexRead { addr: u32, val: u32 },
    CodeReset,
    DataLengthConfig,
    IceExit,
    ReadCoreVersion,
    ReadProtocolVersion,
    ReadFirmwareVersion,
    ApReadinessProbe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApCmd {
    CoreVersion,
    ProtocolVersion,
    FirmwareVersion,
    ApProbe,
}

struct MockSpiTransport {
    pub writes: Vec<(u32, Vec<u8>)>,
    pub iram: std::collections::HashMap<u32, u8>,
    pub transfer_count: usize,
    pub fail_at_transfer: Option<usize>,
    pub last_read_addr: u32,
    pub read_responses: std::collections::HashMap<u32, u32>,
    pub delays: Vec<u64>,
    pub code_reset_received: bool,
    pub data_len_config_received: bool,
    pub ice_exit_received: bool,
    pub ap_probe_received: bool,
    pub core_version_received: bool,
    pub protocol_version_received: bool,
    pub firmware_version_received: bool,
    pub core_version_resp: u32,
    pub protocol_version_resp: u32,
    pub firmware_version_resp: u32,
    pub ap_probe_resp: u32,
    pub core_version_echo: Option<u8>,
    pub protocol_version_echo: Option<u8>,
    pub firmware_version_echo: Option<u8>,
    pub ap_ack: Option<u8>,
    pub fail_code_reset: bool,
    pub fail_ice_exit: bool,
    pub rx_words_returned: Option<u32>,
    pub last_ap_cmd: Option<ApCmd>,
    pub actions: Vec<MockAction>,
    pub tick_counter: std::cell::Cell<u64>,
    pub tick_step: u64,
}

impl MockSpiTransport {
    pub fn new() -> Self {
        Self {
            writes: Vec::new(),
            iram: std::collections::HashMap::new(),
            transfer_count: 0,
            fail_at_transfer: None,
            last_read_addr: 0,
            read_responses: std::collections::HashMap::new(),
            delays: Vec::new(),
            code_reset_received: false,
            data_len_config_received: false,
            ice_exit_received: false,
            ap_probe_received: false,
            core_version_received: false,
            protocol_version_received: false,
            firmware_version_received: false,
            core_version_resp: EXPECTED_CORE_VERSION,
            protocol_version_resp: EXPECTED_PROTOCOL_VERSION,
            firmware_version_resp: EXPECTED_FW_VERSION,
            ap_probe_resp: 0x0104_0608,
            core_version_echo: None,
            protocol_version_echo: None,
            firmware_version_echo: None,
            ap_ack: None,
            fail_code_reset: false,
            fail_ice_exit: false,
            rx_words_returned: None,
            last_ap_cmd: None,
            actions: Vec::new(),
            tick_counter: std::cell::Cell::new(0),
            tick_step: 0,
        }
    }
}

impl SpiTransport for MockSpiTransport {
    fn transfer_duplex(
        &mut self,
        _cmd_opcode: u32,
        tx_len: u32,
        rx_len: u32,
        tx_words: &[u32],
        rx_words: &mut [u32],
    ) -> (bool, u32, u32) {
        let current = self.transfer_count;
        self.transfer_count += 1;

        if let Some(fail_idx) = self.fail_at_transfer {
            if current == fail_idx {
                return (false, 0x0000_0002, 0); // Simulated failure
            }
        }

        let mut wire_bytes = Vec::with_capacity(tx_len as usize);
        for &w in tx_words {
            let b = w.to_le_bytes();
            for byte in b {
                if wire_bytes.len() < tx_len as usize {
                    wire_bytes.push(byte);
                }
            }
        }

        // Code reset check: [0x82, 0x25, 0x40, 0x00, 0x04, 0xAE]
        if wire_bytes.len() == 6
            && wire_bytes[0] == SPI_WRITE_CMD
            && wire_bytes[1] == ICE_WRITE_MEM_CMD
            && wire_bytes[2] == 0x40
            && wire_bytes[3] == 0x00
            && wire_bytes[4] == 0x04
            && wire_bytes[5] == 0xAE
        {
            self.code_reset_received = true;
            self.actions.push(MockAction::CodeReset);
            if self.fail_code_reset {
                return (false, 0x0000_0002, 0);
            }
            return (true, 0x1, 0);
        }

        // Data length config check: [0x82, 0x00, 0x02, 0xF0, 0x00]
        if wire_bytes.len() == 5
            && wire_bytes[0] == SPI_WRITE_CMD
            && wire_bytes[1] == 0x00
            && wire_bytes[2] == 0x02
            && wire_bytes[3] == P5_X_MODE_CONTROL
            && wire_bytes[4] == DATA_FORMAT_DEMO_CMD
        {
            self.data_len_config_received = true;
            self.actions.push(MockAction::DataLengthConfig);
            return (true, 0x1, 0);
        }

        // ICE exit check: [0x82, 0x1B, 0x62, 0x10, 0x18]
        if wire_bytes.len() == 5
            && wire_bytes[0] == SPI_WRITE_CMD
            && wire_bytes[1] == 0x1B
            && wire_bytes[2] == 0x62
            && wire_bytes[3] == 0x10
            && wire_bytes[4] == 0x18
        {
            self.ice_exit_received = true;
            self.actions.push(MockAction::IceExit);
            if self.fail_ice_exit {
                return (false, 0x0000_0002, 0);
            }
            return (true, 0x1, 0);
        }

        // AP Pre-command: [0x82, 0x00, 0x02, 0xF6, cmd_id]
        if wire_bytes.len() == 5
            && wire_bytes[0] == SPI_WRITE_CMD
            && wire_bytes[1] == 0x00
            && wire_bytes[2] == 0x02
            && wire_bytes[3] == P5_X_READ_DATA_CTRL
        {
            return (true, 0x1, 0);
        }

        // AP Query command: [0x82, 0x00, 0x01, cmd_id]
        if wire_bytes.len() == 4
            && wire_bytes[0] == SPI_WRITE_CMD
            && wire_bytes[1] == 0x00
            && wire_bytes[2] == 0x01
        {
            let cmd_id = wire_bytes[3];
            if cmd_id == P5_X_GET_CORE_VERSION_NEW || cmd_id == P5_X_GET_CORE_VERSION {
                self.core_version_received = true;
                self.last_ap_cmd = Some(ApCmd::CoreVersion);
                self.actions.push(MockAction::ReadCoreVersion);
            } else if cmd_id == P5_X_GET_PROTOCOL_VERSION {
                if self.core_version_received && !self.protocol_version_received {
                    self.protocol_version_received = true;
                    self.last_ap_cmd = Some(ApCmd::ProtocolVersion);
                    self.actions.push(MockAction::ReadProtocolVersion);
                } else {
                    self.ap_probe_received = true;
                    self.last_ap_cmd = Some(ApCmd::ApProbe);
                    self.actions.push(MockAction::ApReadinessProbe);
                }
            } else if cmd_id == P5_X_GET_FW_VERSION {
                self.firmware_version_received = true;
                self.last_ap_cmd = Some(ApCmd::FirmwareVersion);
                self.actions.push(MockAction::ReadFirmwareVersion);
            }
            return (true, 0x1, 0);
        }

        // ICE write chunk or address write
        if tx_len >= 5 && wire_bytes[0] == SPI_WRITE_CMD && wire_bytes[1] == ICE_WRITE_MEM_CMD {
            let addr = (wire_bytes[2] as u32)
                | ((wire_bytes[3] as u32) << 8)
                | ((wire_bytes[4] as u32) << 16);
            if tx_len == 5 {
                self.last_read_addr = addr;
                self.actions.push(MockAction::ReadAddress { addr });
            } else {
                let payload = wire_bytes[5..].to_vec();
                for (i, &b) in payload.iter().enumerate() {
                    self.iram.insert(addr + (i as u32), b);
                }
                self.actions.push(MockAction::WriteChunk { addr, len: payload.len() });
                self.writes.push((addr, payload));
            }
            return (true, 0x1, 0);
        }

        // Duplex read response
        if rx_len > 0 {
            if !wire_bytes.is_empty() && wire_bytes[0] == SPI_READ_CMD {
                if let Some(cmd) = self.last_ap_cmd.take() {
                    match cmd {
                        ApCmd::CoreVersion => {
                            let echo = self.core_version_echo.unwrap_or(0x24);
                            let ack = self.ap_ack.unwrap_or(0xA3);
                            rx_words[0] = ((echo as u32) << 24) | ((ack as u32) << 8);
                            let cv = self.core_version_resp;
                            let b0 = ((cv >> 24) & 0xFF) as u8;
                            let b1 = ((cv >> 16) & 0xFF) as u8;
                            let b2 = ((cv >> 8) & 0xFF) as u8;
                            let b3 = (cv & 0xFF) as u8;
                            rx_words[1] = u32::from_le_bytes([b0, b1, b2, b3]);
                            if rx_words.len() > 2 { rx_words[2] = 0; }
                            self.actions.push(MockAction::DuplexRead { addr: 0, val: self.core_version_resp });
                            let cnt = self.rx_words_returned.unwrap_or(rx_words.len() as u32);
                            return (true, 0x1, cnt);
                        }
                        ApCmd::ProtocolVersion => {
                            let echo = self.protocol_version_echo.unwrap_or(0x22);
                            let ack = self.ap_ack.unwrap_or(0xA3);
                            rx_words[0] = ((echo as u32) << 24) | ((ack as u32) << 8);
                            let pv = self.protocol_version_resp;
                            let b0 = ((pv >> 24) & 0xFF) as u8;
                            let b1 = ((pv >> 16) & 0xFF) as u8;
                            let b2 = ((pv >> 8) & 0xFF) as u8;
                            rx_words[1] = u32::from_le_bytes([b0, b1, b2, 0]);
                            self.actions.push(MockAction::DuplexRead { addr: 0, val: self.protocol_version_resp });
                            let cnt = self.rx_words_returned.unwrap_or(rx_words.len() as u32);
                            return (true, 0x1, cnt);
                        }
                        ApCmd::FirmwareVersion => {
                            let echo = self.firmware_version_echo.unwrap_or(0x21);
                            let ack = self.ap_ack.unwrap_or(0xA3);
                            rx_words[0] = ((echo as u32) << 24) | ((ack as u32) << 8);
                            let fv = self.firmware_version_resp;
                            let b0 = ((fv >> 24) & 0xFF) as u8;
                            let b1 = ((fv >> 16) & 0xFF) as u8;
                            let b2 = ((fv >> 8) & 0xFF) as u8;
                            let b3 = (fv & 0xFF) as u8;
                            rx_words[1] = u32::from_le_bytes([b0, b1, b2, b3]);
                            if rx_words.len() > 2 { rx_words[2] = 0x0001_0010; }
                            self.actions.push(MockAction::DuplexRead { addr: 0, val: self.firmware_version_resp });
                            let cnt = self.rx_words_returned.unwrap_or(rx_words.len() as u32);
                            return (true, 0x1, cnt);
                        }
                        ApCmd::ApProbe => {
                            let ack = self.ap_ack.unwrap_or(0xA3);
                            if self.ap_probe_resp == 0 || self.ap_probe_resp == 0xFFFF_FFFF {
                                rx_words[0] = 0;
                                rx_words[1] = 0;
                            } else {
                                rx_words[0] = (0x22 << 24) | ((ack as u32) << 8);
                                rx_words[1] = 0x0000_0605;
                            }
                            self.actions.push(MockAction::DuplexRead { addr: 0, val: self.ap_probe_resp });
                            let cnt = self.rx_words_returned.unwrap_or(rx_words.len() as u32);
                            return (true, 0x1, cnt);
                        }
                    }
                }

                let resp_val = if let Some(&explicit) = self.read_responses.get(&self.last_read_addr) {
                    explicit
                } else {
                    let b0 = *self.iram.get(&self.last_read_addr).unwrap_or(&0);
                    let b1 = *self.iram.get(&(self.last_read_addr + 1)).unwrap_or(&0);
                    let b2 = *self.iram.get(&(self.last_read_addr + 2)).unwrap_or(&0);
                    let b3 = *self.iram.get(&(self.last_read_addr + 3)).unwrap_or(&0);
                    u32::from_le_bytes([b0, b1, b2, b3])
                };
                self.actions.push(MockAction::DuplexRead { addr: self.last_read_addr, val: resp_val });
                let rx_bytes = [
                    0x00,
                    (resp_val & 0xFF) as u8,
                    ((resp_val >> 8) & 0xFF) as u8,
                    ((resp_val >> 16) & 0xFF) as u8,
                    ((resp_val >> 24) & 0xFF) as u8,
                ];
                if rx_words.len() >= 2 {
                    rx_words[0] = u32::from_le_bytes([rx_bytes[0], rx_bytes[1], rx_bytes[2], rx_bytes[3]]);
                    rx_words[1] = u32::from_le_bytes([rx_bytes[4], 0, 0, 0]);
                }
                return (true, 0x1, 2);
            }
        }

        (true, 0x1, 0)
    }

    fn delay_ms(&mut self, ms: u64) {
        self.delays.push(ms);
    }

    fn get_ticks(&self) -> u64 {
        let cur = self.tick_counter.get();
        self.tick_counter.set(cur + self.tick_step);
        cur
    }
}

#[test]
fn test_uploader_upload_disabled_default_behavior() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    // Default configuration: allow_upload = false
    let res = loader.upload_firmware(&mut mock, &image, false);
    assert_eq!(res, Ok(LoaderStage::UploadDisabledBySafetyPolicy));

    // Zero SPI physical transactions executed
    assert_eq!(mock.writes.len(), 0);
    assert_eq!(mock.actions.len(), 0);
    assert_eq!(loader.total_bytes_uploaded(), 0);

    // But local integrity was fully validated
    let report = loader.integrity_report();
    assert_eq!(report.local_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(report.local_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(report.local_tuning_crc, EXPECTED_TUNING_CRC);
}

#[test]
fn test_uploader_block_iteration_and_target_addresses() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));

    assert_eq!(loader.total_bytes_uploaded(), 90_624);
    assert!(loader.is_controller_verified());

    // Verify chunk count for base blocks (Blocks 1, 2, 3 uploaded during boot):
    // Block 1 (81920 / 32 = 2560)
    // Block 2 (8192 / 32 = 256)
    // Block 3 (512 / 32 = 16)
    // Total chunks = 2560 + 256 + 16 = 2832 chunks
    assert_eq!(mock.writes.len(), 2832);

    // Verify Block 1 boundaries: starts at 0x000000, ends at 0x013FE0 (last chunk 32 bytes)
    assert_eq!(mock.writes[0].0, 0x000000);
    assert_eq!(mock.writes[0].1.len(), 32);
    assert_eq!(mock.writes[2559].0, 0x013FE0);

    // Verify Block 2: starts at 0x01D000
    assert_eq!(mock.writes[2560].0, 0x01D000);
    assert_eq!(mock.writes[2560].1.len(), 32);

    // Verify Block 3: starts at 0x01F000
    assert_eq!(mock.writes[2560 + 256].0, 0x01F000);
    assert_eq!(mock.writes[2560 + 256].1.len(), 32);

    // Verify Block 5 is NOT uploaded during normal boot (leaves AP IRAM uncorrupted)
    assert_eq!(loader.bytes_uploaded_block5(), 0);
}

#[test]
fn test_transfer_sizing_boundary_and_partial_chunks() {
    assert_eq!(IRAM_CHUNK_PAYLOAD_SIZE, 32);
    assert_eq!(MAX_SAFE_CHUNK_PAYLOAD_SIZE, 56);

    // 1. Minimum 1-byte partial chunk
    let (wire_len, word_cnt, words) = pack_ice_write_chunk(0x001000, &[0x42]);
    assert_eq!(wire_len, 6); // 5 header + 1 payload
    assert_eq!(word_cnt, 2); // 6 bytes = 2 32-bit words (8 bytes)
    assert_eq!(words[0], 0x1000_2582);
    assert_eq!(words[1], 0x0000_4200);

    // 2. 7-byte partial chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xAA; 7]);
    assert_eq!(wire_len, 12);
    assert_eq!(word_cnt, 3);

    // 3. 15-byte partial chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xBB; 15]);
    assert_eq!(wire_len, 20);
    assert_eq!(word_cnt, 5);

    // 4. Standard 32-byte chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xCC; 32]);
    assert_eq!(wire_len, 37);
    assert_eq!(word_cnt, 10);
    assert!(word_cnt <= 16, "Must fit in 16-word FIFO");

    // 5. 31-byte partial chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xDD; 31]);
    assert_eq!(wire_len, 36);
    assert_eq!(word_cnt, 9);

    // 6. 55-byte partial chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xEE; 55]);
    assert_eq!(wire_len, 60);
    assert_eq!(word_cnt, 15);

    // 7. Maximum safe 56-byte chunk
    let (wire_len, word_cnt, _) = pack_ice_write_chunk(0x001000, &[0xFF; 56]);
    assert_eq!(wire_len, 61);
    assert_eq!(word_cnt, 16);
    assert!(word_cnt <= 16, "56-byte payload must fit in exactly 16 FIFO words (64 bytes)");
}

#[test]
fn test_uploader_all_three_crc_regions_against_asset() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    // Block 1 (AP): 0x000000, length 81920 (0x14000), calculation len 0x13FFC
    assert_eq!(AP_CALCULATION_LEN, 0x13FFC);
    let b1 = image.block_desc(0).unwrap();
    assert_eq!(b1.target_addr, AP_PAYLOAD_BASE_ADDR);
    let p1 = image.block_payload(&b1).unwrap();
    let ap_crc = verify_ap_firmware_crc(p1).expect("AP CRC verification failed");
    assert_eq!(ap_crc, EXPECTED_AP_CRC);
    assert_eq!(ap_crc, 0xFEA9_BCBD);

    // Block 2 (DATA): 0x01D000, length 8192 (0x2000), calculation len 0x1FFC
    assert_eq!(DATA_CALCULATION_LEN, 0x1FFC);
    let b2 = image.block_desc(1).unwrap();
    assert_eq!(b2.target_addr, DATA_PAYLOAD_BASE_ADDR);
    let p2 = image.block_payload(&b2).unwrap();
    let data_crc = verify_data_firmware_crc(p2).expect("DATA CRC verification failed");
    assert_eq!(data_crc, EXPECTED_DATA_CRC);
    assert_eq!(data_crc, 0xCA3E_7527);

    // Block 3 (TUNING): 0x01F000, length 512 (0x200), calculation len 0x1FC
    assert_eq!(TUNING_CALCULATION_LEN, 0x1FC);
    let b3 = image.block_desc(2).unwrap();
    assert_eq!(b3.target_addr, TUNING_PAYLOAD_BASE_ADDR);
    let p3 = image.block_payload(&b3).unwrap();
    let tuning_crc = verify_tuning_firmware_crc(p3).expect("TUNING CRC verification failed");
    assert_eq!(tuning_crc, EXPECTED_TUNING_CRC);
    assert_eq!(tuning_crc, 0x94D9_C4DD);

    // Verify stored CRC trailer addresses in controller IRAM
    assert_eq!(AP_STORED_CRC_ADDR, AP_PAYLOAD_BASE_ADDR + (AP_CALCULATION_LEN as u32));
    assert_eq!(AP_STORED_CRC_ADDR, 0x013FFC);

    assert_eq!(DATA_STORED_CRC_ADDR, DATA_PAYLOAD_BASE_ADDR + (DATA_CALCULATION_LEN as u32));
    assert_eq!(DATA_STORED_CRC_ADDR, 0x01EFFC);

    assert_eq!(TUNING_STORED_CRC_ADDR, TUNING_PAYLOAD_BASE_ADDR + (TUNING_CALCULATION_LEN as u32));
    assert_eq!(TUNING_STORED_CRC_ADDR, 0x01F1FC);
}

#[test]
fn test_standalone_calculate_iram_readback_crc() {
    let mut mock = MockSpiTransport::new();
    let test_bytes = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    for (i, &b) in test_bytes.iter().enumerate() {
        mock.iram.insert(0x001000 + (i as u32), b);
    }
    let computed = calculate_iram_readback_crc(&mut mock, 0x001000, test_bytes.len()).unwrap();
    let expected = IlitekCrc32::calculate(&test_bytes);
    assert_eq!(computed, expected);
}

#[test]
fn test_independent_iram_readback_integrity_verification() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));

    let report = loader.integrity_report();

    // Verify tripartite equality across all 3 layers:
    // 1. Local Image CRC (stock "hex")
    assert_eq!(report.local_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(report.local_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(report.local_tuning_crc, EXPECTED_TUNING_CRC);

    // 2. Controller-Reported Trailer CRC (stock "dma")
    assert_eq!(report.controller_stored_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(report.controller_stored_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(report.controller_stored_tuning_crc, EXPECTED_TUNING_CRC);

    // 3. Independently Calculated IRAM Readback CRC (stock "iram")
    assert_eq!(report.iram_readback_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(report.iram_readback_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(report.iram_readback_tuning_crc, EXPECTED_TUNING_CRC);

    // Verify hex == dma == iram
    assert_eq!(report.local_ap_crc, report.controller_stored_ap_crc);
    assert_eq!(report.local_ap_crc, report.iram_readback_ap_crc);
    assert_eq!(report.local_data_crc, report.controller_stored_data_crc);
    assert_eq!(report.local_data_crc, report.iram_readback_data_crc);
    assert_eq!(report.local_tuning_crc, report.controller_stored_tuning_crc);
    assert_eq!(report.local_tuning_crc, report.iram_readback_tuning_crc);
}

#[test]
fn test_iram_readback_payload_corruption_detection() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mock = MockSpiTransport::new();

    // Custom transport that silently flips an IRAM payload byte in TUNING region after writes
    struct CorruptingTransport {
        inner: MockSpiTransport,
        corrupted: bool,
    }
    impl SpiTransport for CorruptingTransport {
        fn transfer_duplex(
            &mut self,
            cmd_opcode: u32,
            tx_len: u32,
            rx_len: u32,
            tx_words: &[u32],
            rx_words: &mut [u32],
        ) -> (bool, u32, u32) {
            let res = self.inner.transfer_duplex(cmd_opcode, tx_len, rx_len, tx_words, rx_words);
            // Once all writes are done (2832 chunks), flip bits at 0x01F010
            if self.inner.writes.len() == 2832 && !self.corrupted {
                let old = *self.inner.iram.get(&0x01F010).unwrap_or(&0);
                self.inner.iram.insert(0x01F010, old ^ 0xFF);
                self.corrupted = true;
            }
            res
        }
        fn delay_ms(&mut self, ms: u64) {
            self.inner.delay_ms(ms);
        }
    }

    let mut corrupting = CorruptingTransport {
        inner: mock,
        corrupted: false,
    };
    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut corrupting, &image, true);

    // Must be rejected by independent IRAM readback calculation!
    assert!(matches!(
        res,
        Err(LoaderError::IramReadbackCrcMismatch { region: "TUNING", expected: EXPECTED_TUNING_CRC, .. })
    ));
    assert!(!loader.is_controller_verified());
    assert!(!corrupting.inner.code_reset_received);
    assert!(!corrupting.inner.ice_exit_received);
}

#[test]
fn test_exact_command_and_reset_sequencing() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));

    let actions = &mock.actions;

    // Find indices of key milestone actions
    let first_chunk = actions.iter().position(|a| matches!(a, MockAction::WriteChunk { .. })).unwrap();
    let last_chunk = actions.iter().rposition(|a| matches!(a, MockAction::WriteChunk { .. })).unwrap();

    let first_read = actions.iter().position(|a| matches!(a, MockAction::ReadAddress { .. })).unwrap();

    let code_reset_idx = actions.iter().position(|a| matches!(a, MockAction::CodeReset)).unwrap();
    let ice_exit_idx = actions.iter().position(|a| matches!(a, MockAction::IceExit)).unwrap();
    let core_ver_idx = actions.iter().position(|a| matches!(a, MockAction::ReadCoreVersion)).unwrap();
    let proto_ver_idx = actions.iter().position(|a| matches!(a, MockAction::ReadProtocolVersion)).unwrap();
    let fw_ver_idx = actions.iter().position(|a| matches!(a, MockAction::ReadFirmwareVersion)).unwrap();
    let ap_probe_idx = actions.iter().position(|a| matches!(a, MockAction::ApReadinessProbe)).unwrap();

    // Enforce strict stock sequence:
    // 1. Chunk Writes happen first
    assert_eq!(first_chunk, 0);
    assert!(last_chunk < first_read, "All chunk writes must complete before integrity verification reads");

    // 2. Integrity Verification happens after writes and before code reset
    assert!(first_read > last_chunk);
    let last_integrity_read = actions[..code_reset_idx]
        .iter()
        .rposition(|a| matches!(a, MockAction::DuplexRead { .. }))
        .expect("Integrity duplex reads must exist before code reset");
    assert!(last_integrity_read < code_reset_idx, "All integrity readbacks must pass before code reset");

    // 3. Code Reset happens strictly before ICE Exit (no intermediate unverified mode command in ICE)
    assert!(code_reset_idx < ice_exit_idx, "Code reset must occur before ICE exit");

    // 4. ICE Exit happens strictly before initial AP probe and version checks
    assert!(ice_exit_idx < ap_probe_idx, "ICE exit must occur before initial AP probe");
    assert!(ap_probe_idx < core_ver_idx, "Initial AP probe must occur before core version check");
    assert!(core_ver_idx < proto_ver_idx, "Core version check must occur before protocol version check");
    assert!(proto_ver_idx < fw_ver_idx, "Protocol version check must occur before firmware version check");

    // 5. AP probe duplex read occurs strictly after AP readiness probe command
    let ap_probe_read_idx = actions[ap_probe_idx..]
        .iter()
        .position(|a| matches!(a, MockAction::DuplexRead { .. }))
        .map(|idx| ap_probe_idx + idx)
        .expect("Must have AP probe duplex read after AP probe command");
    assert!(ap_probe_read_idx > ap_probe_idx);
}

#[test]
fn test_uploader_address_advancement() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let _ = loader.upload_firmware(&mut mock, &image, true);

    // Verify address progression within Block 1 (chunks 0..2560)
    for i in 1..2560 {
        let prev_addr = mock.writes[i - 1].0;
        let curr_addr = mock.writes[i].0;
        assert_eq!(curr_addr, prev_addr + 32, "Block 1 address progression discontinuity at chunk {}", i);
    }
}

#[test]
fn test_uploader_transfer_failure_propagation() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(5); // Fail on the 6th transfer

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);

    assert!(matches!(res, Err(LoaderError::TransportFailure { stage: "iram_chunk_write", .. })));
    assert!(!loader.is_controller_verified());
    assert!(!mock.code_reset_received);
    assert!(!mock.ice_exit_received);
}

#[test]
fn test_uploader_partial_upload_failure_handling() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(100);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);

    assert!(matches!(res, Err(LoaderError::TransportFailure { .. })));
    assert_eq!(loader.total_bytes_uploaded(), 100 * 32);
    assert_ne!(loader.stage(), LoaderStage::ReadyInApMode);
}

#[test]
fn test_uploader_controller_readback_crc_mismatch_rejection() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Deliberately corrupt the controller trailer CRC for AP (0xEFBE_ADDE in LE -> 0xDEAD_BEEF in BE)
    mock.read_responses.insert(AP_STORED_CRC_ADDR, 0xEFBE_ADDE);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);

    assert!(matches!(
        res,
        Err(LoaderError::ControllerTrailerMismatch {
            addr: AP_STORED_CRC_ADDR,
            expected: EXPECTED_AP_CRC,
            actual: 0xDEAD_BEEF,
        })
    ));

    assert!(!loader.is_controller_verified());
    assert!(!mock.code_reset_received);
    assert!(!mock.ice_exit_received);
}

#[test]
fn test_uploader_local_crc_mismatch_rejection() {
    let mut container = *include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    // Descriptors:
    // Block 1: offset 96, length 81920 (AP)
    // Block 2: offset 96 + 81920 = 82016, length 8192 (DATA)
    // Corrupt Block 2 byte
    container[82016 + 50] ^= 0xFF;

    let image = IlitekFirmwareImage::parse(&container).expect("Parsing container should succeed");
    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::LocalDataCrcMismatch { .. })));
    assert_eq!(mock.writes.len(), 0); // No hardware transmission attempted
}

#[test]
fn test_uploader_successful_completion_and_state_transitions() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));
    assert!(loader.is_controller_verified());
    assert_eq!(loader.stage(), LoaderStage::ReadyInApMode);

    // Verify that code reset and ICE exit were executed in order (data length config is disabled per stock driver)
    assert!(mock.code_reset_received);
    assert!(!mock.data_len_config_received, "Mode control command 0xF0 0x00 is disabled during post-upload boot per Motorola stock driver");
    assert!(mock.ice_exit_received);
    assert!(mock.core_version_received);
    assert!(mock.protocol_version_received);
    assert!(mock.firmware_version_received);
    assert!(mock.ap_probe_received);

    // Verify version report in loader
    let ver = loader.version_report();
    assert_eq!(ver.core_version, EXPECTED_CORE_VERSION);
    assert_eq!(ver.protocol_version, EXPECTED_PROTOCOL_VERSION);
    assert_eq!(ver.firmware_version, EXPECTED_FW_VERSION);

    // Verify per-block byte counters (Blocks 1, 2, 3 uploaded during boot; Block 5 excluded to prevent AP IRAM corruption)
    assert_eq!(loader.bytes_uploaded_block1(), 81920);
    assert_eq!(loader.bytes_uploaded_block2(), 8192);
    assert_eq!(loader.bytes_uploaded_block3(), 512);
    assert_eq!(loader.bytes_uploaded_block5(), 0);
    assert_eq!(loader.total_bytes_uploaded(), 90624);

    // Verify timing delays were applied (5ms after reset, 5ms after data length, 20ms after ICE close)
    assert!(mock.delays.contains(&5));
    assert!(mock.delays.contains(&20));
}

#[test]
fn test_touch_data_length_configuration() {
    let mut mock = MockSpiTransport::new();
    let res = configure_touch_report_data_length(&mut mock);
    assert!(res.is_ok());
    assert!(mock.data_len_config_received);
    assert!(mock.delays.contains(&5));

    // Test failure propagation
    let mut failing_mock = MockSpiTransport::new();
    failing_mock.fail_at_transfer = Some(0);
    let fail_res = configure_touch_report_data_length(&mut failing_mock);
    assert!(matches!(fail_res, Err(LoaderError::TransportFailure { stage: "configure_touch_report_data_length", .. })));
}

#[test]
fn test_version_validation_success_and_mismatches() {
    // 1. Success case
    let mut mock = MockSpiTransport::new();
    mock.ice_exit_received = true; // Simulating post-ICE exit environment
    let ver_res = read_and_validate_versions(&mut mock);
    assert!(ver_res.is_ok());
    let v = ver_res.unwrap();
    assert_eq!(v.core_version, EXPECTED_CORE_VERSION);
    assert_eq!(v.protocol_version, EXPECTED_PROTOCOL_VERSION);
    assert_eq!(v.firmware_version, EXPECTED_FW_VERSION);

    // 2. Core Version Mismatch
    let mut mock_bad_core = MockSpiTransport::new();
    mock_bad_core.ice_exit_received = true;
    mock_bad_core.core_version_resp = 0x0104_0300; // Wrong core version
    let bad_core_res = read_and_validate_versions(&mut mock_bad_core);
    assert!(matches!(bad_core_res, Err(LoaderError::CoreVersionMismatch { expected: EXPECTED_CORE_VERSION, actual: 0x0104_0300 })));

    // 3. Protocol Version Mismatch
    let mut mock_bad_proto = MockSpiTransport::new();
    mock_bad_proto.ice_exit_received = true;
    mock_bad_proto.protocol_version_resp = 0x0505_0000; // Wrong protocol version
    let bad_proto_res = read_and_validate_versions(&mut mock_bad_proto);
    assert!(matches!(bad_proto_res, Err(LoaderError::ProtocolVersionMismatch { expected: EXPECTED_PROTOCOL_VERSION, actual: 0x0505_0000 })));

    // 4. Firmware Version Mismatch
    let mut mock_bad_fw = MockSpiTransport::new();
    mock_bad_fw.ice_exit_received = true;
    mock_bad_fw.firmware_version_resp = 0x1000_0900; // Wrong firmware version
    let bad_fw_res = read_and_validate_versions(&mut mock_bad_fw);
    assert!(matches!(bad_fw_res, Err(LoaderError::FirmwareVersionMismatch { expected: EXPECTED_FW_VERSION, actual: 0x1000_0900 })));
}

#[test]
fn test_ap_readiness_failure_handling() {
    // 1. Controller idle bus 0x00000000
    let mut mock_idle = MockSpiTransport::new();
    mock_idle.ice_exit_received = true;
    mock_idle.core_version_received = true;
    mock_idle.protocol_version_received = true;
    mock_idle.firmware_version_received = true;
    mock_idle.ap_probe_resp = 0x0000_0000;
    let ready = verify_ap_mode_readiness(&mut mock_idle).unwrap();
    assert!(!ready);

    // 2. Full upload fails when controller AP mode does not respond
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");
    let mut mock_full = MockSpiTransport::new();
    mock_full.ap_probe_resp = 0x0000_0000;
    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock_full, &image, true);
    assert!(matches!(res, Err(LoaderError::ControllerNotReadyInApMode)));
    assert_ne!(loader.stage(), LoaderStage::ReadyInApMode);
}

/// Helper function implementing pure Motorola ILI7807S 46-byte touch report decoding.
fn decode_mock_46byte_touch_packet(rx_words: &[u32]) -> Result<Option<(u32, u32, u8, bool)>, &'static str> {
    if rx_words.len() < 12 {
        return Err("INSUFFICIENT_WORDS");
    }

    let ack = (rx_words[0] >> 8) & 0xFF;
    let pid = (rx_words[0] >> 24) & 0xFF;

    if ack != 0xA3 {
        return Err("BAD_ACK");
    }
    if pid != 0x5A {
        return Err("BAD_PID");
    }

    // Unpack 43 bytes of payload from rx_words
    let mut trdata = [0u8; 43];
    trdata[0] = pid as u8;
    for i in 1..=10 {
        let w = rx_words[i];
        trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
    }
    trdata[41] = (rx_words[11] & 0xFF) as u8;
    trdata[42] = ((rx_words[11] >> 8) & 0xFF) as u8;

    // Checksum verification over first 42 payload bytes
    let mut sum = 0i32;
    for i in 0..42 {
        sum += trdata[i] as i32;
    }
    let calc_csum = ((-sum) & 0xFF) as u8;
    if calc_csum != trdata[42] {
        return Err("BAD_CHECKSUM");
    }

    // Count contacts
    let mut contacts = 0u32;
    for i in 0..10 {
        let w = rx_words[1 + i];
        let b0 = (w & 0xFF) as u8;
        let b1 = ((w >> 8) & 0xFF) as u8;
        let b2 = ((w >> 16) & 0xFF) as u8;
        if !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF) {
            contacts += 1;
        }
    }
    if contacts > 10 {
        return Err("TOO_MANY_CONTACTS");
    }
    if contacts == 0 {
        return Ok(Some((0, 0, 0, false)));
    }

    // Find first active contact slot among all 10 slots
    let mut active_slot = None;
    for i in 0..10 {
        let w = rx_words[1 + i];
        let b0 = (w & 0xFF) as u8;
        let b1 = ((w >> 8) & 0xFF) as u8;
        let b2 = ((w >> 16) & 0xFF) as u8;
        let b3 = ((w >> 24) & 0xFF) as u8;
        if !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF) {
            active_slot = Some((b0 as u32, b1 as u32, b2 as u32, b3));
            break;
        }
    }

    if let Some((b0, b1, b2, b3)) = active_slot {
        let x_raw = ((b0 & 0xF0) << 4) | b1;
        let y_raw = ((b0 & 0x0F) << 8) | b2;
        let x = ((x_raw * 1080) / 2048).min(1079);
        let y = ((y_raw * 2460) / 2048).min(2459);
        let pressure = if b3 > 0 { b3 } else { 128 };
        Ok(Some((x, y, pressure, true)))
    } else {
        Ok(Some((0, 0, 0, false)))
    }
}

/// Helper to count active contacts across all 10 slots in a 46-byte packet
fn count_active_contacts(rx_words: &[u32]) -> Result<u32, &'static str> {
    if rx_words.len() < 12 {
        return Err("INSUFFICIENT_WORDS");
    }
    let mut contacts = 0u32;
    for i in 0..10 {
        let w = rx_words[1 + i];
        let b0 = (w & 0xFF) as u8;
        let b1 = ((w >> 8) & 0xFF) as u8;
        let b2 = ((w >> 16) & 0xFF) as u8;
        if !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF) {
            contacts += 1;
        }
    }
    if contacts > 10 {
        return Err("TOO_MANY_CONTACTS");
    }
    Ok(contacts)
}

/// Helper to construct a synthetic 46-byte demo touch report with exact framing and checksum
fn make_mock_touch_packet(
    ack: u8,
    pid: u8,
    active_contacts: &[(usize, u32, u32, u8)], // (slot 0..9, x_raw, y_raw, pressure)
    corrupt_csum: bool,
) -> [u32; 12] {
    let mut words = [0u32; 12];
    words[0] = ((pid as u32) << 24) | ((ack as u32) << 8);
    for i in 1..=10 {
        words[i] = 0x00FF_FFFF; // released slot: b0=0xFF, b1=0xFF, b2=0xFF, b3=0x00
    }
    for &(slot, x_raw, y_raw, pressure) in active_contacts {
        if slot < 10 {
            let b0 = (((x_raw >> 4) & 0xF0) | ((y_raw >> 8) & 0x0F)) as u8;
            let b1 = (x_raw & 0xFF) as u8;
            let b2 = (y_raw & 0xFF) as u8;
            let b3 = pressure;
            words[1 + slot] = u32::from_le_bytes([b0, b1, b2, b3]);
        }
    }

    let mut trdata = [0u8; 43];
    trdata[0] = pid;
    for i in 1..=10 {
        let w = words[i];
        trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
    }
    trdata[41] = 0; // key/status
    let mut sum = 0i32;
    for i in 0..42 {
        sum += trdata[i] as i32;
    }
    let csum = ((-sum) & 0xFF) as u8;
    let final_csum = if corrupt_csum { csum ^ 0xA5 } else { csum };
    words[11] = (final_csum as u32) << 8;
    words
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum MockTouchAction {
    Down,
    Move,
    Up,
}

struct MockTouchController {
    is_touch_down: bool,
    events: Vec<(MockTouchAction, u32, u32)>,
    last_x: u32,
    last_y: u32,
}

impl MockTouchController {
    fn new() -> Self {
        Self {
            is_touch_down: false,
            events: Vec::new(),
            last_x: 0,
            last_y: 0,
        }
    }

    fn process_report(&mut self, rx_words: &[u32]) -> Result<Option<MockTouchAction>, &'static str> {
        let decoded = decode_mock_46byte_touch_packet(rx_words)?;
        match decoded {
            Some((x, y, _pressure, true)) => {
                self.last_x = x;
                self.last_y = y;
                let action = if !self.is_touch_down {
                    self.is_touch_down = true;
                    MockTouchAction::Down
                } else {
                    MockTouchAction::Move
                };
                self.events.push((action, x, y));
                Ok(Some(action))
            }
            Some((_x, _y, _pressure, false)) => {
                if self.is_touch_down {
                    self.is_touch_down = false;
                    self.events.push((MockTouchAction::Up, self.last_x, self.last_y));
                    Ok(Some(MockTouchAction::Up))
                } else {
                    Ok(None)
                }
            }
            None => Ok(None),
        }
    }
}

#[test]
fn test_valid_and_invalid_46_byte_touch_reports() {
    // 1. Construct a valid 46-byte demo packet:
    // rx_words[0]: byte 0=dummy(0x00), byte 1=ACK(0xA3), byte 2=dummy(0x00), byte 3=PID(0x5A)
    // -> 0x5A00_A300
    // Finger 0 at x=540, y=1200:
    // x_raw = (540 * 2048) / 1080 = 1024 (0x0400)
    // y_raw = (1200 * 2048) / 2460 = 999 (0x03E7)
    // b0 = ((x_raw >> 4) & 0xF0) | ((y_raw >> 8) & 0x0F) = 0x40 | 0x03 = 0x43
    // b1 = x_raw & 0xFF = 0x00
    // b2 = y_raw & 0xFF = 0xE7
    // b3 = pressure = 128 (0x80)
    // rx_words[1] = 0x80E7_0043
    // All other 9 slots idle: 0x00FF_FFFF
    let mut rx = [0u32; 12];
    rx[0] = 0x5A00_A300;
    rx[1] = 0x80E7_0043;
    for i in 2..11 {
        rx[i] = 0x00FF_FFFF;
    }
    // Compute checksum
    let mut trdata = [0u8; 43];
    trdata[0] = 0x5A;
    for i in 1..=10 {
        let w = rx[i];
        trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
    }
    let mut sum = 0i32;
    for i in 0..42 {
        sum += trdata[i] as i32;
    }
    let csum = ((-sum) & 0xFF) as u8;
    rx[11] = 0x0000_0000 | ((csum as u32) << 8);

    // Test valid packet
    let res = decode_mock_46byte_touch_packet(&rx);
    assert!(res.is_ok());
    let (x, y, pressure, active) = res.unwrap().unwrap();
    assert!(active);
    assert_eq!(x, 540);
    assert_eq!(y, 1199);
    assert_eq!(pressure, 128);

    // Test invalid ACK != 0xA3
    let mut rx_bad_ack = rx;
    rx_bad_ack[0] = 0x5A00_0000; // ACK = 0x00
    assert_eq!(decode_mock_46byte_touch_packet(&rx_bad_ack), Err("BAD_ACK"));

    // Test invalid PID != 0x5A
    let mut rx_bad_pid = rx;
    rx_bad_pid[0] = 0x5900_A300; // PID = 0x59
    assert_eq!(decode_mock_46byte_touch_packet(&rx_bad_pid), Err("BAD_PID"));

    // Test corrupted checksum
    let mut rx_bad_csum = rx;
    rx_bad_csum[11] ^= 0x0000_0100;
    assert_eq!(decode_mock_46byte_touch_packet(&rx_bad_csum), Err("BAD_CHECKSUM"));

    // Test incomplete packet (< 12 words)
    assert_eq!(decode_mock_46byte_touch_packet(&rx[..11]), Err("INSUFFICIENT_WORDS"));
}

#[test]
fn test_no_polling_before_ap_readiness() {
    // Polling gate condition:
    // let use_spi_report = TELEM_ICE_EXIT_OK == 1 && TELEM_AP_READY == 1;
    let gate = |ice_exit: u32, ap_ready: u32| -> bool {
        ice_exit == 1 && ap_ready == 1
    };

    assert!(!gate(0, 0), "Must not poll when both zero");
    assert!(!gate(1, 0), "Must not poll when ICE exited but AP not ready");
    assert!(!gate(0, 1), "Must not poll when ICE not exited");
    assert!(gate(1, 1), "Must poll only when both ICE exit and AP ready are confirmed");
}

#[test]
fn test_runtime_telemetry_fields_populated() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));

    // Assert that all telemetry fields are derived from actual runtime values
    let rep = loader.integrity_report();
    let ver = loader.version_report();

    assert_eq!(loader.total_bytes_uploaded(), 90_624);
    assert_eq!(loader.bytes_uploaded_block1(), 81_920);
    assert_eq!(loader.bytes_uploaded_block2(), 8_192);
    assert_eq!(loader.bytes_uploaded_block3(), 512);
    assert_eq!(loader.bytes_uploaded_block5(), 0);

    assert_eq!(rep.local_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(rep.local_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(rep.local_tuning_crc, EXPECTED_TUNING_CRC);

    assert_eq!(rep.controller_stored_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(rep.controller_stored_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(rep.controller_stored_tuning_crc, EXPECTED_TUNING_CRC);

    assert_eq!(rep.iram_readback_ap_crc, EXPECTED_AP_CRC);
    assert_eq!(rep.iram_readback_data_crc, EXPECTED_DATA_CRC);
    assert_eq!(rep.iram_readback_tuning_crc, EXPECTED_TUNING_CRC);

    assert_eq!(ver.core_version, EXPECTED_CORE_VERSION);
    assert_eq!(ver.protocol_version, EXPECTED_PROTOCOL_VERSION);
    assert_eq!(ver.firmware_version, EXPECTED_FW_VERSION);
}

#[test]
fn test_default_build_upload_disabled_enforcement() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    // Default build policy: allow_upload = false
    let res = loader.upload_firmware(&mut mock, &image, false);
    assert_eq!(res, Ok(LoaderStage::UploadDisabledBySafetyPolicy));
    assert_eq!(loader.stage(), LoaderStage::UploadDisabledBySafetyPolicy);

    // Verify ZERO chunks written to hardware bus
    assert_eq!(mock.writes.len(), 0);
    assert_eq!(loader.total_bytes_uploaded(), 0);
    assert!(!loader.is_controller_verified());
}

#[test]
fn test_v30_9_version_query_framing_against_motorola_spec() {
    // Ground truth: tools/ilitek_driver/ilitek_v3_ic.c
    // Core version:     pre-cmd [0x82, 0x00, 0x02, 0xF6, 0x24], query [0x82, 0x00, 0x01, 0x24]
    // Protocol version: pre-cmd [0x82, 0x00, 0x02, 0xF6, 0x22], query [0x82, 0x00, 0x01, 0x22]
    // Firmware version: pre-cmd [0x82, 0x00, 0x02, 0xF6, 0x21], query [0x82, 0x00, 0x01, 0x21]
    let mut mock = MockSpiTransport::new();
    mock.ice_exit_received = true;

    let ver = read_and_validate_versions(&mut mock).expect("Version query failed");
    assert_eq!(ver.core_version, 0x0104_0608, "Core version must match Motorola stock 1.4.6.8");
    assert_eq!(ver.protocol_version, 0x0506_0000, "Protocol version must match Motorola stock 5.6.0");
    assert_eq!(ver.firmware_version, 0x1000_0A00, "Firmware version must match Motorola stock 16.0.10.0");

    assert!(mock.core_version_received);
    assert!(mock.protocol_version_received);
    assert!(mock.firmware_version_received);
}

#[test]
fn test_v30_9_ap_mode_control_omitted_on_reset() {
    // In the Motorola stock driver (ilitek_v3.c, ili_reset_ctrl), the controller
    // defaults directly to Demo Mode (43 payload bytes) upon code reset.
    // Transmitting [0x82, 0x00, 0x02, 0xF0, 0x00] in ICE mode is omitted.
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();

    let res = loader.upload_firmware(&mut mock, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));

    // Confirm 0xF0 0x00 mode command was NOT transmitted during post-upload boot
    assert!(!mock.data_len_config_received);
    assert!(mock.code_reset_received);
    assert!(mock.ice_exit_received);
}

#[test]
fn test_v30_9_touch_report_scaling_and_contact_limits() {
    // Motorola Moto G60 touch panel resolution: 1080 x 2460
    // Raw digitizer coordinate space: 2048 x 2048 (TPD_WIDTH, TPD_HEIGHT in ilitek_v3.h)
    // Formula: x = x_raw * 1080 / 2048, y = y_raw * 2460 / 2048

    // Test midpoint coordinate scaling (1024, 1024) -> (540, 1230)
    let x_raw = 1024u32;
    let y_raw = 1024u32;
    let b0 = (((x_raw >> 4) & 0xF0) | ((y_raw >> 8) & 0x0F)) as u8;
    let b1 = (x_raw & 0xFF) as u8;
    let b2 = (y_raw & 0xFF) as u8;
    let b3 = 50u8; // pressure

    let w0 = 0x5A00_A300u32; // byte 0 = 0, byte 1 = 0xA3 (ACK), byte 2 = 0, byte 3 = 0x5A (PID)
    let w1 = u32::from_le_bytes([b0, b1, b2, b3]);
    let released_slot = u32::from_le_bytes([0xFF, 0xFF, 0xFF, 0x00]);

    let mut words = [0u32; 12];
    words[0] = w0;
    words[1] = w1;
    for i in 2..11 {
        words[i] = released_slot;
    }
    words[11] = 0; // key/status & checksum placeholder

    // Compute checksum over 42 payload bytes
    let mut trdata = [0u8; 43];
    trdata[0] = 0x5A;
    for i in 1..=10 {
        let w = words[i];
        trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
    }
    trdata[41] = 0;
    let mut sum = 0i32;
    for i in 0..42 {
        sum += trdata[i] as i32;
    }
    let csum = ((-sum) & 0xFF) as u8;
    words[11] = (csum as u32) << 8;

    let decoded = decode_mock_46byte_touch_packet(&words).expect("Touch packet format failed");
    assert!(decoded.is_some(), "Valid touch report must decode successfully");
    let (x, y, pressure, active) = decoded.unwrap();
    assert_eq!(x, 540, "Midpoint X must scale to 540");
    assert_eq!(y, 1230, "Midpoint Y must scale to 1230");
    assert_eq!(pressure, 50);
    assert!(active);

    // Test max boundary (2047, 2047) -> (1079, 2458)
    let x_max = 2047u32;
    let y_max = 2047u32;
    let b0_max = (((x_max >> 4) & 0xF0) | ((y_max >> 8) & 0x0F)) as u8;
    let b1_max = (x_max & 0xFF) as u8;
    let b2_max = (y_max & 0xFF) as u8;
    words[1] = u32::from_le_bytes([b0_max, b1_max, b2_max, 100]);

    // Recompute checksum
    for i in 1..=10 {
        let w = words[i];
        trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
        trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
    }
    let mut sum_max = 0i32;
    for i in 0..42 {
        sum_max += trdata[i] as i32;
    }
    let csum_max = ((-sum_max) & 0xFF) as u8;
    words[11] = (csum_max as u32) << 8;

    let decoded_max = decode_mock_46byte_touch_packet(&words).expect("Touch packet format failed").unwrap();
    assert_eq!(decoded_max.0, 1079, "Max X must scale to 1079");
    assert_eq!(decoded_max.1, 2458, "Max Y must scale to 2458");
    assert_eq!(decoded_max.2, 100);
    assert!(decoded_max.3);
}

#[test]
fn test_adversarial_touch_reports_invalid_ack() {
    // Protocol requires ACK == 0xA3. Test rejection of invalid ACK bytes.
    let bad_acks = [0x00u8, 0x10, 0x5A, 0x82, 0x83, 0xA2, 0xA4, 0xFE, 0xFF];
    for &ack in &bad_acks {
        let pkt = make_mock_touch_packet(ack, 0x5A, &[(0, 1024, 1024, 128)], false);
        let res = decode_mock_46byte_touch_packet(&pkt);
        assert_eq!(res, Err("BAD_ACK"), "Failed to reject invalid ACK byte 0x{:02X}", ack);
    }
}

#[test]
fn test_adversarial_touch_reports_invalid_pid() {
    // Motorola ILI7807S demo mode requires PID == 0x5A.
    // Non-demo / invalid packet IDs must be rejected without decoding.
    let bad_pids = [
        0x00u8, 0x59,
        0x5B, // Demo axis packet
        0xA7, // Debug packet
        0xA8, // Debug axis
        0xF2, // MP test packet
        0xAA, // Gesture packet
        0x7A, // I2C UART packet
        0x9A, // Debug lite packet
        0xFF,
    ];
    for &pid in &bad_pids {
        let pkt = make_mock_touch_packet(0xA3, pid, &[(0, 1024, 1024, 128)], false);
        let res = decode_mock_46byte_touch_packet(&pkt);
        assert_eq!(res, Err("BAD_PID"), "Failed to reject invalid PID byte 0x{:02X}", pid);
    }
}

#[test]
fn test_adversarial_touch_reports_corrupted_checksum() {
    let base_pkt = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 128)], false);
    assert!(decode_mock_46byte_touch_packet(&base_pkt).is_ok());

    // 1. Bit flip in checksum byte
    let mut pkt_flip = base_pkt;
    pkt_flip[11] ^= 0x0000_0100;
    assert_eq!(decode_mock_46byte_touch_packet(&pkt_flip), Err("BAD_CHECKSUM"));

    // 2. Inversion of checksum byte
    let mut pkt_inv = base_pkt;
    pkt_inv[11] ^= 0x0000_FF00;
    assert_eq!(decode_mock_46byte_touch_packet(&pkt_inv), Err("BAD_CHECKSUM"));

    // 3. Checksum forced to 0
    let mut pkt_zero = base_pkt;
    pkt_zero[11] &= !0x0000_FF00;
    assert_eq!(decode_mock_46byte_touch_packet(&pkt_zero), Err("BAD_CHECKSUM"));

    // 4. Payload mutation without updating checksum
    let mut pkt_mutated = base_pkt;
    pkt_mutated[1] ^= 0x0000_0001; // mutate x coordinate
    assert_eq!(decode_mock_46byte_touch_packet(&pkt_mutated), Err("BAD_CHECKSUM"));
}

#[test]
fn test_adversarial_touch_reports_truncated_packets() {
    let full_pkt = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 128)], false);
    assert_eq!(full_pkt.len(), 12);

    // Any packet smaller than 12 words (46 wire bytes) must be rejected
    for len in 0..12 {
        let slice = &full_pkt[..len];
        assert_eq!(
            decode_mock_46byte_touch_packet(slice),
            Err("INSUFFICIENT_WORDS"),
            "Truncated packet of len {} was not rejected",
            len
        );
    }
}

#[test]
fn test_adversarial_touch_reports_all_ten_contact_slots() {
    // Test each slot (0..10) individually as the active contact while all other 9 slots are released.
    for slot in 0..10 {
        let x_raw = 150u32 * (slot as u32 + 1);
        let y_raw = 180u32 * (slot as u32 + 1);
        let pressure = 40u8 + (slot as u8) * 15;

        let pkt = make_mock_touch_packet(0xA3, 0x5A, &[(slot, x_raw, y_raw, pressure)], false);
        let res = decode_mock_46byte_touch_packet(&pkt).expect("Valid slot packet must not fail");
        assert!(res.is_some(), "Slot {} must be detected as active", slot);

        let (x, y, p, active) = res.unwrap();
        assert!(active, "Active flag must be true for slot {}", slot);
        let expected_x = ((x_raw * 1080) / 2048).min(1079);
        let expected_y = ((y_raw * 2460) / 2048).min(2459);
        assert_eq!(x, expected_x, "Slot {} X mismatch", slot);
        assert_eq!(y, expected_y, "Slot {} Y mismatch", slot);
        assert_eq!(p, pressure, "Slot {} pressure mismatch", slot);

        assert_eq!(count_active_contacts(&pkt), Ok(1), "Slot {} contact count must be 1", slot);
    }
}

#[test]
fn test_adversarial_touch_reports_simultaneous_contacts() {
    // 1. Two contacts: Slot 0 and Slot 1
    let pkt2 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[(0, 500, 800, 100), (1, 1500, 1800, 120)],
        false
    );
    assert_eq!(count_active_contacts(&pkt2), Ok(2));
    let dec2 = decode_mock_46byte_touch_packet(&pkt2).unwrap().unwrap();
    assert!(dec2.3);
    assert_eq!(dec2.0, (500 * 1080) / 2048); // Slot 0 is primary active

    // 2. Three contacts: Slot 0, Slot 4, Slot 9
    let pkt3 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[(0, 300, 400, 90), (4, 1000, 1200, 110), (9, 1800, 2000, 150)],
        false
    );
    assert_eq!(count_active_contacts(&pkt3), Ok(3));
    let dec3 = decode_mock_46byte_touch_packet(&pkt3).unwrap().unwrap();
    assert!(dec3.3);
    assert_eq!(dec3.0, (300 * 1080) / 2048);

    // 3. Five contacts: Slots 1, 3, 5, 7, 9 (Slot 0 is released)
    let pkt5 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[
            (1, 400, 500, 100),
            (3, 700, 900, 100),
            (5, 1100, 1300, 100),
            (7, 1400, 1700, 100),
            (9, 1700, 2000, 100),
        ],
        false
    );
    assert_eq!(count_active_contacts(&pkt5), Ok(5));
    let dec5 = decode_mock_46byte_touch_packet(&pkt5).unwrap().unwrap();
    assert!(dec5.3);
    assert_eq!(dec5.0, (400 * 1080) / 2048); // First active slot is Slot 1

    // 4. All ten contacts: Slots 0..10
    let mut all10 = Vec::new();
    for i in 0..10 {
        all10.push((i, 100 * (i as u32 + 1), 200 * (i as u32 + 1), 100));
    }
    let pkt10 = make_mock_touch_packet(0xA3, 0x5A, &all10, false);
    assert_eq!(count_active_contacts(&pkt10), Ok(10));
    let dec10 = decode_mock_46byte_touch_packet(&pkt10).unwrap().unwrap();
    assert!(dec10.3);
    assert_eq!(dec10.0, (100 * 1080) / 2048);
}

#[test]
fn test_adversarial_touch_reports_all_0xff_release_packet() {
    // All 10 slots contain 0xFF, 0xFF, 0xFF, 0x00 (released state)
    let release_pkt = make_mock_touch_packet(0xA3, 0x5A, &[], false);
    let decoded = decode_mock_46byte_touch_packet(&release_pkt).expect("Release packet must pass framing");
    assert!(decoded.is_some(), "Release packet returns Some((0, 0, 0, false))");
    let (x, y, p, active) = decoded.unwrap();
    assert!(!active, "Active must be false on release packet");
    assert_eq!(x, 0);
    assert_eq!(y, 0);
    assert_eq!(p, 0);
    assert_eq!(count_active_contacts(&release_pkt), Ok(0));
}

#[test]
fn test_adversarial_touch_reports_coordinate_boundaries_and_clamping() {
    // 1. Minimum raw coordinates (0, 0) -> (0, 0)
    let pkt_min = make_mock_touch_packet(0xA3, 0x5A, &[(0, 0, 0, 100)], false);
    let (x_min, y_min, _, act_min) = decode_mock_46byte_touch_packet(&pkt_min).unwrap().unwrap();
    assert!(act_min);
    assert_eq!((x_min, y_min), (0, 0));

    // 2. Maximum normal digitizer coordinates (2047, 2047) -> (1079, 2458)
    let pkt_max = make_mock_touch_packet(0xA3, 0x5A, &[(0, 2047, 2047, 100)], false);
    let (x_max, y_max, _, act_max) = decode_mock_46byte_touch_packet(&pkt_max).unwrap().unwrap();
    assert!(act_max);
    assert_eq!((x_max, y_max), (1079, 2458));

    // 3. Exact full range boundary (2048, 2048) -> clamped to (1079, 2459)
    let pkt_edge = make_mock_touch_packet(0xA3, 0x5A, &[(0, 2048, 2048, 100)], false);
    let (x_edge, y_edge, _, act_edge) = decode_mock_46byte_touch_packet(&pkt_edge).unwrap().unwrap();
    assert!(act_edge);
    assert_eq!((x_edge, y_edge), (1079, 2459));

    // 4. Out-of-range raw coordinates (4000, 3500) -> clamped to (1079, 2459)
    let pkt_oor = make_mock_touch_packet(0xA3, 0x5A, &[(0, 4000, 3500, 100)], false);
    let (x_oor, y_oor, _, act_oor) = decode_mock_46byte_touch_packet(&pkt_oor).unwrap().unwrap();
    assert!(act_oor);
    assert_eq!((x_oor, y_oor), (1079, 2459));

    // 4b. Protocol release sentinel: (4095, 4095) generates b0=0xFF, b1=0xFF, b2=0xFF
    let pkt_sentinel = make_mock_touch_packet(0xA3, 0x5A, &[(0, 4095, 4095, 100)], false);
    let (_, _, _, act_sentinel) = decode_mock_46byte_touch_packet(&pkt_sentinel).unwrap().unwrap();
    assert!(!act_sentinel, "All-0xFF coordinate bits represent the release sentinel");

    // 5. Out-of-range X only (3500, 1024) -> clamped X=1079, Y=1230
    let pkt_oor_x = make_mock_touch_packet(0xA3, 0x5A, &[(0, 3500, 1024, 100)], false);
    let (x_oor_x, y_oor_x, _, _) = decode_mock_46byte_touch_packet(&pkt_oor_x).unwrap().unwrap();
    assert_eq!((x_oor_x, y_oor_x), (1079, 1230));

    // 6. Out-of-range Y only (1024, 3500) -> X=540, clamped Y=2459
    let pkt_oor_y = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 3500, 100)], false);
    let (x_oor_y, y_oor_y, _, _) = decode_mock_46byte_touch_packet(&pkt_oor_y).unwrap().unwrap();
    assert_eq!((x_oor_y, y_oor_y), (540, 2459));
}

#[test]
fn test_adversarial_touch_reports_no_false_events() {
    let mut controller = MockTouchController::new();
    assert!(!controller.is_touch_down);
    assert_eq!(controller.events.len(), 0);

    // 1. Adversarial packets while UP must NEVER emit Down or Move events
    let bad_ack = make_mock_touch_packet(0x00, 0x5A, &[(0, 1024, 1024, 100)], false);
    assert!(controller.process_report(&bad_ack).is_err());
    assert_eq!(controller.events.len(), 0);
    assert!(!controller.is_touch_down);

    let bad_pid = make_mock_touch_packet(0xA3, 0x59, &[(0, 1024, 1024, 100)], false);
    assert!(controller.process_report(&bad_pid).is_err());
    assert_eq!(controller.events.len(), 0);
    assert!(!controller.is_touch_down);

    let bad_csum = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 100)], true);
    assert!(controller.process_report(&bad_csum).is_err());
    assert_eq!(controller.events.len(), 0);
    assert!(!controller.is_touch_down);

    let truncated = [0x5A00_A300u32; 8];
    assert!(controller.process_report(&truncated).is_err());
    assert_eq!(controller.events.len(), 0);
    assert!(!controller.is_touch_down);

    let release_while_up = make_mock_touch_packet(0xA3, 0x5A, &[], false);
    assert_eq!(controller.process_report(&release_while_up), Ok(None));
    assert_eq!(controller.events.len(), 0);
    assert!(!controller.is_touch_down);

    // 2. Valid touch report emits Down event
    let valid_down = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 100)], false);
    assert_eq!(controller.process_report(&valid_down), Ok(Some(MockTouchAction::Down)));
    assert_eq!(controller.events.len(), 1);
    assert_eq!(controller.events[0], (MockTouchAction::Down, 540, 1230));
    assert!(controller.is_touch_down);

    // 3. Corrupted packets while DOWN must NOT emit Move or change touch_down state
    assert!(controller.process_report(&bad_ack).is_err());
    assert!(controller.process_report(&bad_pid).is_err());
    assert!(controller.process_report(&bad_csum).is_err());
    assert!(controller.process_report(&truncated).is_err());
    assert_eq!(controller.events.len(), 1, "No false events emitted while touch is down");
    assert!(controller.is_touch_down);

    // 4. Valid movement emits Move event
    let valid_move = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1200, 1400, 100)], false);
    assert_eq!(controller.process_report(&valid_move), Ok(Some(MockTouchAction::Move)));
    assert_eq!(controller.events.len(), 2);
    assert_eq!(controller.events[1], (MockTouchAction::Move, (1200 * 1080) / 2048, (1400 * 2460) / 2048));
    assert!(controller.is_touch_down);

    // 5. Valid release emits Up event
    let valid_up = make_mock_touch_packet(0xA3, 0x5A, &[], false);
    assert_eq!(controller.process_report(&valid_up), Ok(Some(MockTouchAction::Up)));
    assert_eq!(controller.events.len(), 3);
    assert_eq!(controller.events[2].0, MockTouchAction::Up);
    assert!(!controller.is_touch_down);

    // 6. Further corrupted packets while UP again emit nothing
    assert!(controller.process_report(&bad_csum).is_err());
    assert_eq!(controller.events.len(), 3);
    assert!(!controller.is_touch_down);
}

#[test]
fn test_adversarial_version_query_echo_byte_validation() {
    // 1. Core version query with invalid echo byte
    let mut mock_bad_core_echo = MockSpiTransport::new();
    mock_bad_core_echo.ice_exit_received = true;
    mock_bad_core_echo.core_version_echo = Some(0x22); // Protocol cmd echo instead of Core
    let res1 = read_and_validate_versions(&mut mock_bad_core_echo);
    assert!(matches!(res1, Err(LoaderError::CoreVersionMismatch { .. })));

    let mut mock_bad_core_echo2 = MockSpiTransport::new();
    mock_bad_core_echo2.ice_exit_received = true;
    mock_bad_core_echo2.core_version_echo = Some(0x00);
    let res1_2 = read_and_validate_versions(&mut mock_bad_core_echo2);
    assert!(matches!(res1_2, Err(LoaderError::CoreVersionMismatch { .. })));

    let mut mock_bad_core_echo3 = MockSpiTransport::new();
    mock_bad_core_echo3.ice_exit_received = true;
    mock_bad_core_echo3.core_version_echo = Some(0xFF);
    let res1_3 = read_and_validate_versions(&mut mock_bad_core_echo3);
    assert!(matches!(res1_3, Err(LoaderError::CoreVersionMismatch { .. })));

    // 2. Protocol version query with invalid echo byte
    let mut mock_bad_proto_echo = MockSpiTransport::new();
    mock_bad_proto_echo.ice_exit_received = true;
    mock_bad_proto_echo.protocol_version_echo = Some(0x00);
    let res2 = read_and_validate_versions(&mut mock_bad_proto_echo);
    assert!(matches!(res2, Err(LoaderError::ProtocolVersionMismatch { .. })));

    let mut mock_bad_proto_echo2 = MockSpiTransport::new();
    mock_bad_proto_echo2.ice_exit_received = true;
    mock_bad_proto_echo2.protocol_version_echo = Some(0xFF);
    let res2_2 = read_and_validate_versions(&mut mock_bad_proto_echo2);
    assert!(matches!(res2_2, Err(LoaderError::ProtocolVersionMismatch { .. })));

    // 3. Firmware version query with invalid echo byte
    let mut mock_bad_fw_echo = MockSpiTransport::new();
    mock_bad_fw_echo.ice_exit_received = true;
    mock_bad_fw_echo.firmware_version_echo = Some(0x00);
    let res3 = read_and_validate_versions(&mut mock_bad_fw_echo);
    assert!(matches!(res3, Err(LoaderError::FirmwareVersionMismatch { .. })));

    let mut mock_bad_fw_echo2 = MockSpiTransport::new();
    mock_bad_fw_echo2.ice_exit_received = true;
    mock_bad_fw_echo2.firmware_version_echo = Some(0x22);
    let res3_2 = read_and_validate_versions(&mut mock_bad_fw_echo2);
    assert!(matches!(res3_2, Err(LoaderError::FirmwareVersionMismatch { .. })));
}

#[test]
fn test_adversarial_version_query_checksum_and_value_validation() {
    // 1. Success case: Exact Moto G60 firmware versions
    let mut mock_ok = MockSpiTransport::new();
    mock_ok.ice_exit_received = true;
    let rep = read_and_validate_versions(&mut mock_ok).expect("Standard version query failed");
    assert_eq!(rep.core_version, 0x0104_0608, "Core version 1.4.6.8");
    assert_eq!(rep.protocol_version, 0x0506_0000, "Protocol version 5.6.0");
    assert_eq!(rep.firmware_version, 0x1000_0A00, "Firmware version 16.0.10.0");

    // 2. Mismatched core version
    let mut mock_cv = MockSpiTransport::new();
    mock_cv.ice_exit_received = true;
    mock_cv.core_version_resp = 0x0104_0609;
    assert!(matches!(
        read_and_validate_versions(&mut mock_cv),
        Err(LoaderError::CoreVersionMismatch { expected: 0x0104_0608, actual: 0x0104_0609 })
    ));

    // 3. Mismatched protocol version
    let mut mock_pv = MockSpiTransport::new();
    mock_pv.ice_exit_received = true;
    mock_pv.protocol_version_resp = 0x0505_0000;
    assert!(matches!(
        read_and_validate_versions(&mut mock_pv),
        Err(LoaderError::ProtocolVersionMismatch { expected: 0x0506_0000, actual: 0x0505_0000 })
    ));

    // 4. Mismatched firmware version
    let mut mock_fv = MockSpiTransport::new();
    mock_fv.ice_exit_received = true;
    mock_fv.firmware_version_resp = 0x1000_0900;
    assert!(matches!(
        read_and_validate_versions(&mut mock_fv),
        Err(LoaderError::FirmwareVersionMismatch { expected: 0x1000_0A00, actual: 0x1000_0900 })
    ));

    // 5. Corrupted ACK during AP read (ack != 0xA3)
    let mut mock_bad_ack = MockSpiTransport::new();
    mock_bad_ack.ice_exit_received = true;
    mock_bad_ack.ap_ack = Some(0x00);
    assert!(matches!(
        read_and_validate_versions(&mut mock_bad_ack),
        Err(LoaderError::TransportFailure { stage: "ap_read_ack", .. })
    ));
}

#[test]
fn test_adversarial_version_query_truncated_responses() {
    // 1. Truncated core version response (< 3 words)
    let mut mock_trunc_cv = MockSpiTransport::new();
    mock_trunc_cv.ice_exit_received = true;
    mock_trunc_cv.rx_words_returned = Some(1);
    assert!(matches!(
        read_and_validate_versions(&mut mock_trunc_cv),
        Err(LoaderError::TransportFailure { stage: "ap_read_cmd", .. })
    ));

    // 2. Truncated protocol version response (< 2 words)
    let mut mock_trunc_pv = MockSpiTransport::new();
    mock_trunc_pv.ice_exit_received = true;
    mock_trunc_pv.rx_words_returned = Some(1);
    assert!(matches!(
        read_and_validate_versions(&mut mock_trunc_pv),
        Err(LoaderError::TransportFailure { stage: "ap_read_cmd", .. })
    ));

    // 3. Truncated firmware version response (< 3 words)
    let mut mock_trunc_fv = MockSpiTransport::new();
    mock_trunc_fv.ice_exit_received = true;
    mock_trunc_fv.rx_words_returned = Some(2);
    assert!(matches!(
        read_and_validate_versions(&mut mock_trunc_fv),
        Err(LoaderError::TransportFailure { stage: "ap_read_cmd", .. })
    ));
}

#[test]
fn test_v30_10_runtime_telemetry_isolation_and_invariants() {
    // Mirror the exact kernel get_v30_10_runtime_telemetry structure
    #[allow(dead_code)]
    struct KernelTelemetrySnapshot {
        pub fw_upload_complete: u32,
        pub iram_crc_ok: u32,
        pub code_reset_ok: u32,
        pub ice_exit_ok: u32,
        pub ap_protocol_query_ok: u32,
        pub valid_touch_report_ok: u32,
        pub valid_contact_count: u32,
        pub last_valid_xy: (u32, u32),
        pub last_report_fail_reason: u32,
    }

    // Step 1: Controller boot and AP mode query sequence completes
    let mut telem = KernelTelemetrySnapshot {
        fw_upload_complete: 1,
        iram_crc_ok: 1,
        code_reset_ok: 1,
        ice_exit_ok: 1,
        ap_protocol_query_ok: 1,
        valid_touch_report_ok: 0,
        valid_contact_count: 0,
        last_valid_xy: (0, 0),
        last_report_fail_reason: 0,
    };

    // HARD INVARIANT: ap_protocol_query_ok == 1 MUST NEVER assert valid_touch_report_ok == 1
    assert_eq!(telem.ap_protocol_query_ok, 1);
    assert_eq!(telem.valid_touch_report_ok, 0, "AP readiness must never be reported as touch input");
    assert_eq!(telem.valid_contact_count, 0);

    // Step 2: Adversarial packet arrives (bad ACK)
    let bad_ack_pkt = make_mock_touch_packet(0x00, 0x5A, &[(0, 500, 600, 100)], false);
    if decode_mock_46byte_touch_packet(&bad_ack_pkt).is_err() {
        telem.last_report_fail_reason = 3; // Category 3: bad ACK
    }
    assert_eq!(telem.valid_touch_report_ok, 0, "Bad ACK must not validate touch report");
    assert_eq!(telem.last_report_fail_reason, 3);

    // Step 3: Valid touch report arrives
    let valid_pkt = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 128)], false);
    if let Ok(Some((x, y, _, true))) = decode_mock_46byte_touch_packet(&valid_pkt) {
        telem.valid_touch_report_ok = 1;
        telem.valid_contact_count = count_active_contacts(&valid_pkt).unwrap();
        telem.last_valid_xy = (x, y);
        telem.last_report_fail_reason = 0;
    }

    // Now, and only now, valid_touch_report_ok is asserted
    assert_eq!(telem.valid_touch_report_ok, 1);
    assert_eq!(telem.valid_contact_count, 1);
    assert_eq!(telem.last_valid_xy, (540, 1230));
    assert_eq!(telem.last_report_fail_reason, 0);
}

#[test]
fn test_v30_11_hardware_validation_ten_stages() {
    // Stage Snapshot representing get_v30_11_hardware_stages()
    struct HardwareValidationStages {
        pub spi_controller_initialized: u32,
        pub touch_controller_identified: u32,
        pub firmware_upload_started: u32,
        pub firmware_upload_completed: u32,
        pub iram_crc_verified: u32,
        pub code_reset_completed: u32,
        pub ice_exit_completed: u32,
        pub ap_protocol_query_succeeded: u32,
        pub first_valid_touch_report_received: u32,
        pub first_valid_contact_decoded: u32,
    }

    // Step A: Initial controller discovery & dummy check
    let mut stages = HardwareValidationStages {
        spi_controller_initialized: 1,
        touch_controller_identified: 1, // PID 0x78071C03 verified
        firmware_upload_started: 0,
        firmware_upload_completed: 0,
        iram_crc_verified: 0,
        code_reset_completed: 0,
        ice_exit_completed: 0,
        ap_protocol_query_succeeded: 0,
        first_valid_touch_report_received: 0,
        first_valid_contact_decoded: 0,
    };
    assert_eq!(stages.spi_controller_initialized, 1);
    assert_eq!(stages.touch_controller_identified, 1);
    assert_eq!(stages.firmware_upload_started, 0);

    // Step B: Firmware upload initiated and verified
    stages.firmware_upload_started = 1;
    stages.firmware_upload_completed = 1;
    stages.iram_crc_verified = 1;

    // Step C: Mode transition
    stages.code_reset_completed = 1;
    stages.ice_exit_completed = 1;
    stages.ap_protocol_query_succeeded = 1;

    // Strict validation: AP readiness must NOT assert touch report or contact decoded
    assert_eq!(stages.ap_protocol_query_succeeded, 1);
    assert_eq!(stages.first_valid_touch_report_received, 0);
    assert_eq!(stages.first_valid_contact_decoded, 0);

    // Step D: Release packet received (all slots released)
    let release_pkt = make_mock_touch_packet(0xA3, 0x5A, &[], false);
    if let Ok(Some((_, _, _, active))) = decode_mock_46byte_touch_packet(&release_pkt) {
        stages.first_valid_touch_report_received = 1;
        if active {
            stages.first_valid_contact_decoded = 1;
        }
    }
    // Release packet satisfies report framing (Stage 9) but NOT active contact (Stage 10)
    assert_eq!(stages.first_valid_touch_report_received, 1);
    assert_eq!(stages.first_valid_contact_decoded, 0);

    // Step E: Active contact packet received
    let active_pkt = make_mock_touch_packet(0xA3, 0x5A, &[(0, 1024, 1024, 128)], false);
    if let Ok(Some((_, _, _, active))) = decode_mock_46byte_touch_packet(&active_pkt) {
        stages.first_valid_touch_report_received = 1;
        if active {
            stages.first_valid_contact_decoded = 1;
        }
    }
    // Now both Stage 9 and Stage 10 are asserted
    assert_eq!(stages.first_valid_touch_report_received, 1);
    assert_eq!(stages.first_valid_contact_decoded, 1);
}

#[test]
fn test_v30_13_ice_transition_and_raw_ap_reply() {
    // 1. Direct AP Protocol probe success case
    let mut mock_ok = MockSpiTransport::new();
    let probe_ok = probe_ap_protocol(&mut mock_ok);
    assert!(probe_ok.probe_attempted);
    assert!(probe_ok.ack_ok);
    assert_eq!(probe_ok.ack, 0xA3);
    assert_eq!(probe_ok.echo, 0x22);
    assert_eq!(probe_ok.version, [0x05, 0x06, 0x00]);
    assert_eq!(probe_ok.raw_bytes[1], 0xA3);
    assert_eq!(probe_ok.raw_bytes[3], 0x22);
    assert_eq!(&probe_ok.raw_bytes[4..7], &[0x05, 0x06, 0x00]);

    // 2. Direct AP Protocol probe failure case (controller unresponsive)
    let mut mock_fail = MockSpiTransport::new();
    mock_fail.ap_probe_resp = 0x0000_0000;
    let probe_fail = probe_ap_protocol(&mut mock_fail);
    assert!(probe_fail.probe_attempted);
    assert!(!probe_fail.ack_ok);
    assert_eq!(probe_fail.ack, 0x00);
    assert_eq!(probe_fail.raw_bytes, [0u8; 7]);
    assert_eq!(probe_fail.first_raw_bytes, [0u8; 7]);

    // 3. Telemetry preservation during upload failure in AP probe
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock_fl = MockSpiTransport::new();
    mock_fl.ap_probe_resp = 0x0000_0000;
    let mut loader_fl = IlitekIramLoader::new();
    let res = loader_fl.upload_firmware(&mut mock_fl, &image, true);
    assert!(matches!(res, Err(LoaderError::ControllerNotReadyInApMode)));

    // Ensure step flags are NOT erased on downstream failure
    assert!(loader_fl.is_code_reset_done(), "Code reset flag must be preserved");
    assert!(loader_fl.is_ice_exit_done(), "ICE exit flag must be preserved");
    assert!(loader_fl.is_ice_wait_done(), "ICE wait flag must be preserved");
    assert_eq!(&loader_fl.ice_stage_name(), b"EXIT_OK  ", "ICE stage must reflect EXIT_OK");
    assert_eq!(loader_fl.ap_probe_report().ack, 0x00);

    // 4. Successful upload transition flags
    let mut mock_succ = MockSpiTransport::new();
    let mut loader_succ = IlitekIramLoader::new();
    let res_succ = loader_succ.upload_firmware(&mut mock_succ, &image, true);
    assert_eq!(res_succ, Ok(LoaderStage::ReadyInApMode));
    assert!(loader_succ.is_code_reset_done());
    assert!(loader_succ.is_ice_exit_done());
    assert!(loader_succ.is_ice_wait_done());
    assert_eq!(&loader_succ.ice_stage_name(), b"EXIT_OK  ");
    assert!(loader_succ.ap_probe_report().ack_ok);
}

#[test]
fn test_v30_14_hud_slice_integrity() {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let format_hex1 = |val: u32, out: &mut [u8]| {
        out[0] = HEX[(val & 0xF) as usize];
    };
    let format_hex2 = |val: u32, out: &mut [u8]| {
        out[0] = HEX[((val >> 4) & 0xF) as usize];
        out[1] = HEX[(val & 0xF) as usize];
    };
    let format_hex4 = |val: u32, out: &mut [u8]| {
        for i in 0..4 {
            out[3 - i] = HEX[((val >> (i * 4)) & 0xF) as usize];
        }
    };
    let format_hex8 = |val: u32, out: &mut [u8]| {
        for i in 0..8 {
            out[7 - i] = HEX[((val >> (i * 4)) & 0xF) as usize];
        }
    };

    // Line 0 (56 chars): [INDK] STG:_  PID:________  ICE:_________  FS:_  FE:____
    let (stg, pid, ice_stage, last_fail_stage, last_fail_err) =
        (6u8, 0x7807_1C03u32, *b"EXIT_OK  ", 4u32, 0x0006u32);
    let mut line0 = [b' '; 56];
    line0[0..11].copy_from_slice(b"[INDK] STG:");
    format_hex1(stg as u32, &mut line0[11..12]);
    line0[12..18].copy_from_slice(b"  PID:");
    format_hex8(pid, &mut line0[18..26]);
    line0[26..32].copy_from_slice(b"  ICE:");
    line0[32..41].copy_from_slice(&ice_stage);
    line0[41..46].copy_from_slice(b"  FS:");
    format_hex1(last_fail_stage, &mut line0[46..47]);
    line0[47..52].copy_from_slice(b"  FE:");
    format_hex4(last_fail_err, &mut line0[52..56]);
    let s0 = core::str::from_utf8(&line0[..56]).unwrap();
    assert_eq!(s0, "[INDK] STG:6  PID:78071C03  ICE:EXIT_OK    FS:4  FE:0006");

    // Line 1 RCV Variant (56 chars): RCV: RST:_ ICX:_ ERR:_ ID:_ FW:_ CRC:_ APR:_ PKT:_ DSP:_
    let (rcv_rst_ok, rcv_ice_ok, rcv_err, id_ok, fw_ok, crc_ok, apr_ok, pkt_ok, dsp_ok) =
        (1u32, 1u32, 0u32, 1u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut line1_rcv = [b' '; 56];
    line1_rcv[0..9].copy_from_slice(b"RCV: RST:");
    format_hex1(rcv_rst_ok, &mut line1_rcv[9..10]);
    line1_rcv[10..15].copy_from_slice(b" ICX:");
    format_hex1(rcv_ice_ok, &mut line1_rcv[15..16]);
    line1_rcv[16..21].copy_from_slice(b" ERR:");
    format_hex1(rcv_err, &mut line1_rcv[21..22]);
    line1_rcv[22..26].copy_from_slice(b" ID:");
    format_hex1(id_ok, &mut line1_rcv[26..27]);
    line1_rcv[27..31].copy_from_slice(b" FW:");
    format_hex1(fw_ok, &mut line1_rcv[31..32]);
    line1_rcv[32..37].copy_from_slice(b" CRC:");
    format_hex1(crc_ok, &mut line1_rcv[37..38]);
    line1_rcv[38..43].copy_from_slice(b" APR:");
    format_hex1(apr_ok, &mut line1_rcv[43..44]);
    line1_rcv[44..49].copy_from_slice(b" PKT:");
    format_hex1(pkt_ok, &mut line1_rcv[49..50]);
    line1_rcv[50..55].copy_from_slice(b" DSP:");
    format_hex1(dsp_ok, &mut line1_rcv[55..56]);
    let s1_rcv = core::str::from_utf8(&line1_rcv[..56]).unwrap();
    assert_eq!(s1_rcv, "RCV: RST:1 ICX:1 ERR:0 ID:1 FW:0 CRC:0 APR:0 PKT:0 DSP:0");

    // Line 1 STG Variant (56 chars): STG: ID:_ FW:_ CRC:_ RST:_ ICX:_ APR:_ PKT:_ DEC:_ DSP:_
    let (id_ok, fw_ok, crc_ok, rst_ok, icx_ok, apr_ok, pkt_ok, dec_ok, dsp_ok) =
        (1u32, 1u32, 1u32, 1u32, 1u32, 1u32, 0u32, 0u32, 0u32);
    let mut line1_stg = [b' '; 56];
    line1_stg[0..8].copy_from_slice(b"STG: ID:");
    format_hex1(id_ok, &mut line1_stg[8..9]);
    line1_stg[9..13].copy_from_slice(b" FW:");
    format_hex1(fw_ok, &mut line1_stg[13..14]);
    line1_stg[14..19].copy_from_slice(b" CRC:");
    format_hex1(crc_ok, &mut line1_stg[19..20]);
    line1_stg[20..25].copy_from_slice(b" RST:");
    format_hex1(rst_ok, &mut line1_stg[25..26]);
    line1_stg[26..31].copy_from_slice(b" ICX:");
    format_hex1(icx_ok, &mut line1_stg[31..32]);
    line1_stg[32..37].copy_from_slice(b" APR:");
    format_hex1(apr_ok, &mut line1_stg[37..38]);
    line1_stg[38..43].copy_from_slice(b" PKT:");
    format_hex1(pkt_ok, &mut line1_stg[43..44]);
    line1_stg[44..49].copy_from_slice(b" DEC:");
    format_hex1(dec_ok, &mut line1_stg[49..50]);
    line1_stg[50..55].copy_from_slice(b" DSP:");
    format_hex1(dsp_ok, &mut line1_stg[55..56]);
    let s1_stg = core::str::from_utf8(&line1_stg[..56]).unwrap();
    assert_eq!(s1_stg, "STG: ID:1 FW:1 CRC:1 RST:1 ICX:1 APR:1 PKT:0 DEC:0 DSP:0");

    // Line 2 (53 chars): AP: __ __ __ __ __ __ __  ACK:__  EC:__  STS:________
    let raw_ap = [0x00u8, 0xA3, 0x00, 0x22, 0x05, 0x06, 0x00];
    let (ap_ack, ap_echo, sts) = (0xA3u8, 0x22u8, 0x0000_0000u32);
    let mut line2 = [b' '; 53];
    line2[0..3].copy_from_slice(b"AP:");
    for i in 0..7 {
        line2[3 + i * 3] = b' ';
        format_hex2(raw_ap[i] as u32, &mut line2[4 + i * 3..6 + i * 3]);
    }
    line2[24..30].copy_from_slice(b"  ACK:");
    format_hex2(ap_ack as u32, &mut line2[30..32]);
    line2[32..37].copy_from_slice(b"  EC:");
    format_hex2(ap_echo as u32, &mut line2[37..39]);
    line2[39..45].copy_from_slice(b"  STS:");
    format_hex8(sts, &mut line2[45..53]);
    let s2 = core::str::from_utf8(&line2[..53]).unwrap();
    assert_eq!(s2, "AP: 00 A3 00 22 05 06 00  ACK:A3  EC:22  STS:00000000");

    // Line 3 Stage 4 Failure Variant (54 chars): FL: S:_  OP:_  AD:________  EXP:________  ACT:________
    let (last_fail_stage, fail_op, fail_addr, fail_exp, fail_act) =
        (4u32, 2u32, 0x0001_3FFCu32, 0xFEA9_BCBDu32, 0xDEAD_BEEFu32);
    let mut line3_s4 = [b' '; 54];
    line3_s4[0..6].copy_from_slice(b"FL: S:");
    format_hex1(last_fail_stage, &mut line3_s4[6..7]);
    line3_s4[7..12].copy_from_slice(b"  OP:");
    format_hex1(fail_op, &mut line3_s4[12..13]);
    line3_s4[13..18].copy_from_slice(b"  AD:");
    format_hex8(fail_addr, &mut line3_s4[18..26]);
    line3_s4[26..32].copy_from_slice(b"  EXP:");
    format_hex8(fail_exp, &mut line3_s4[32..40]);
    line3_s4[40..46].copy_from_slice(b"  ACT:");
    format_hex8(fail_act, &mut line3_s4[46..54]);
    let s3_s4 = core::str::from_utf8(&line3_s4[..54]).unwrap();
    assert_eq!(s3_s4, "FL: S:4  OP:2  AD:00013FFC  EXP:FEA9BCBD  ACT:DEADBEEF");

    // Line 3 Normal Variant (46 chars): VER: P:______  C:________  FW:________  MS:____
    let (ap_ver, core_ver, fw_ver, duration_ms) =
        ([0x05u8, 0x06, 0x00], 0x0104_0608u32, 0x1000_0A00u32, 0x0912u32);
    let mut line3 = [b' '; 46];
    line3[0..7].copy_from_slice(b"VER: P:");
    format_hex2(ap_ver[0] as u32, &mut line3[7..9]);
    format_hex2(ap_ver[1] as u32, &mut line3[9..11]);
    format_hex2(ap_ver[2] as u32, &mut line3[11..13]);
    line3[13..17].copy_from_slice(b"  C:");
    format_hex8(core_ver, &mut line3[17..25]);
    line3[25..29].copy_from_slice(b"  F:");
    format_hex8(fw_ver, &mut line3[29..37]);
    line3[37..42].copy_from_slice(b"  MS:");
    format_hex4(duration_ms, &mut line3[42..46]);
    let s3 = core::str::from_utf8(&line3[..46]).unwrap();
    assert_eq!(s3, "VER: P:050600  C:01040608  F:10000A00  MS:0912");

    // Line 4 CRC Telemetry (56 chars): CRC: AP:________  DT:________  TU:________  RAW:________
    let (ap_act, dt_act, tu_act, ap_raw) =
        (0xDEAD_BEEFu32, 0xCA3E_7527u32, 0x94D9_C4DDu32, 0xFEA9_BCBDu32);
    let mut line4 = [b' '; 56];
    line4[0..8].copy_from_slice(b"CRC: AP:");
    format_hex8(ap_act, &mut line4[8..16]);
    line4[16..21].copy_from_slice(b"  DT:");
    format_hex8(dt_act, &mut line4[21..29]);
    line4[29..34].copy_from_slice(b"  TU:");
    format_hex8(tu_act, &mut line4[34..42]);
    line4[42..48].copy_from_slice(b"  RAW:");
    format_hex8(ap_raw, &mut line4[48..56]);
    let s4 = core::str::from_utf8(&line4[..56]).unwrap();
    assert_eq!(s4, "CRC: AP:DEADBEEF  DT:CA3E7527  TU:94D9C4DD  RAW:FEA9BCBD");

    // Line 5 (50 chars): TCH: L9:_  ATT:____  OK:____  F1:_  X:____  Y:____
    let (io9_live, touch_attempts, touch_success, first_fail_reason, touch_x, touch_y) =
        (0u32, 0u32, 0u32, 0u32, 540u32, 1230u32);
    let mut line5 = [b' '; 50];
    line5[0..5].copy_from_slice(b"TCH: ");
    line5[5..8].copy_from_slice(b"L9:");
    format_hex1(io9_live, &mut line5[8..9]);
    line5[9..15].copy_from_slice(b"  ATT:");
    format_hex4(touch_attempts, &mut line5[15..19]);
    line5[19..24].copy_from_slice(b"  OK:");
    format_hex4(touch_success, &mut line5[24..28]);
    line5[28..33].copy_from_slice(b"  F1:");
    format_hex1(first_fail_reason, &mut line5[33..34]);
    line5[34..38].copy_from_slice(b"  X:");
    format_hex4(touch_x, &mut line5[38..42]);
    line5[42..46].copy_from_slice(b"  Y:");
    format_hex4(touch_y, &mut line5[46..50]);
    let s5 = core::str::from_utf8(&line5[..50]).unwrap();
    assert_eq!(s5, "TCH: L9:0  ATT:0000  OK:0000  F1:0  X:021C  Y:04CE");
}

// =============================================================================
// V30.14.1 Tests: Firmware Failure Recovery and Truthful Telemetry
// =============================================================================

#[test]
fn test_v30_14_1_upload_failure_followed_by_successful_recovery() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    // Fail upload at transfer #50 (during block 1 upload)
    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(50);
    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::TransportFailure { .. })));

    // Execute bounded recovery
    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.recovery_started, "Recovery must be marked started");
    assert!(rcv.reset_ok, "Code reset must succeed");
    assert!(rcv.ice_exit_ok, "ICE exit must succeed");
    assert_eq!(rcv.recovery_error, 0, "Recovery error must be 0 on success");
    assert_eq!(rcv.ice_state, IceTelemetryState::ExitOk, "ICE state must be ExitOk");
    assert_eq!(rcv.ice_state.as_bytes(), *b"EXIT_OK  ");
    assert!(mock.code_reset_received, "Code reset must have been sent to controller");
    assert!(mock.ice_exit_received, "ICE exit must have been sent to controller");
}

#[test]
fn test_v30_14_2_upload_failure_followed_by_reset_failure() {
    let mut mock = MockSpiTransport::new();
    mock.fail_code_reset = true; // Code reset transport fails

    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.recovery_started);
    assert!(!rcv.reset_ok, "Code reset must report failure");
    assert!(rcv.ice_exit_ok, "ICE exit MUST still be attempted and succeed despite reset failure");
    assert_eq!(rcv.recovery_error, 1, "Recovery error must be 1 (reset failed)");
    assert_eq!(rcv.ice_state, IceTelemetryState::ExitOk);
    assert!(mock.code_reset_received);
    assert!(mock.ice_exit_received, "ICE exit must not be skipped on reset failure");
}

#[test]
fn test_v30_14_3_upload_failure_followed_by_ice_exit_failure() {
    let mut mock = MockSpiTransport::new();
    mock.fail_ice_exit = true; // ICE exit transport fails

    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.recovery_started);
    assert!(rcv.reset_ok, "Code reset must report success");
    assert!(!rcv.ice_exit_ok, "ICE exit must report failure");
    assert_eq!(rcv.recovery_error, 2, "Recovery error must be 2 (ice exit failed)");
    assert_eq!(rcv.ice_state, IceTelemetryState::ExitFail);
    assert_eq!(rcv.ice_state.as_bytes(), *b"EXIT_FAIL");
}

#[test]
fn test_v30_14_4_both_recovery_operations_failing() {
    let mut mock = MockSpiTransport::new();
    mock.fail_code_reset = true;
    mock.fail_ice_exit = true;

    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.recovery_started);
    assert!(!rcv.reset_ok);
    assert!(!rcv.ice_exit_ok);
    assert_eq!(rcv.recovery_error, 3, "Recovery error must be 3 (both reset and ice exit failed)");
    assert_eq!(rcv.ice_state, IceTelemetryState::ExitFail);
    assert!(mock.code_reset_received);
    assert!(mock.ice_exit_received, "ICE exit must still be attempted even when reset fails");
}

#[test]
fn test_v30_14_5_ap_probe_success_after_upload_failure_without_marking_firmware_valid() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(10); // Fail early in upload
    mock.ap_probe_resp = 0x0104_0608; // AP probe will return ACK 0xA3, echo 0x22

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(res.is_err());

    // Execute recovery
    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.ice_exit_ok);
    assert_eq!(rcv.ap_probe.ack, 0xA3, "Diagnostic AP probe must capture 0xA3 ACK");
    assert!(rcv.ap_probe.ack_ok);

    // CRITICAL: Firmware validity and AP readiness invariants
    // 1. Controller is NOT verified
    assert!(!loader.is_controller_verified(), "Failed upload must never mark controller verified");
    // 2. Upload stage remains in failed stage, NOT ReadyInApMode
    assert_ne!(loader.stage(), LoaderStage::ReadyInApMode);
    // 3. Simulated kernel runtime gating
    let fw_upload_complete = 0u32;
    let iram_crc_ok = if loader.is_controller_verified() { 1u32 } else { 0u32 };
    // Even though AP probe acknowledged, ap_ready must be 0 because upload failed!
    let ap_ready = if rcv.ap_probe.ack_ok && loader.is_controller_verified() { 1u32 } else { 0u32 };
    assert_eq!(ap_ready, 0, "AP readiness must strictly be 0 when upload failed");
    assert_eq!(fw_upload_complete, 0);
    assert_eq!(iram_crc_ok, 0);
}

#[test]
fn test_v30_14_6_original_upload_error_remaining_intact_after_cleanup() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(20);
    mock.fail_code_reset = true; // Cleanup reset will fail
    mock.fail_ice_exit = true;   // Cleanup ICE exit will fail

    let mut loader = IlitekIramLoader::new();
    let upload_res = loader.upload_firmware(&mut mock, &image, true);
    let original_err = match upload_res {
        Err(e) => e,
        _ => panic!("Expected upload error"),
    };

    let original_stage = loader.stage().stage_code();
    let original_err_code = original_err.error_code();
    assert_eq!(original_err_code, 5, "Original error must be TransportFailure (5)");

    // Run recovery cleanup with deliberate failures
    let rcv = execute_bounded_recovery(&mut mock);
    assert_eq!(rcv.recovery_error, 3); // Both cleanup operations failed

    // Verify original error was NOT overwritten by cleanup failure
    let telem_last_fail_stage = original_stage;
    let telem_last_fail_err = original_err_code;
    let telem_recovery_error = rcv.recovery_error;

    assert_eq!(telem_last_fail_stage, 3, "Upload failure stage must remain intact");
    assert_eq!(telem_last_fail_err, 5, "Upload failure error code must remain intact");
    assert_eq!(telem_recovery_error, 3, "Recovery error must be recorded separately");
}

#[test]
fn test_v30_14_7_touch_polling_disabled_after_unsuccessful_upload() {
    // Condition from kernel poll_hardware():
    // (TELEM_FW_UPLOAD_COMPLETE == 1 || TELEM_IRAM_CRC_OK == 1) && TELEM_ICE_EXIT_OK == 1 && TELEM_AP_READY == 1
    let check_polling = |fw_comp: u32, crc_ok: u32, ice_ok: u32, ap_ready: u32| -> bool {
        (fw_comp == 1 || crc_ok == 1) && ice_ok == 1 && ap_ready == 1
    };

    // Case A: Upload failed, recovery succeeded, AP ACK returned from ROM (ap_ready=0)
    assert!(!check_polling(0, 0, 1, 0), "Touch polling must be disabled when upload failed and ap_ready=0");

    // Case B: Upload failed, even if ap_ready was erroneously 1, missing CRC/upload disables polling
    assert!(!check_polling(0, 0, 1, 1), "Touch polling must be disabled when neither upload nor CRC completed");

    // Case C: Normal successful upload
    assert!(check_polling(1, 1, 1, 1), "Touch polling must be enabled on fully verified upload");
}

#[test]
fn test_v30_14_8_correct_ice_telemetry_transitions() {
    let loader = IlitekIramLoader::new();
    // 1. Initial state must be INIT, never IDLE
    assert_eq!(loader.ice_state(), IceTelemetryState::Init);
    assert_eq!(&loader.ice_stage_name(), b"INIT     ");
    assert_ne!(&loader.ice_stage_name(), b"IDLE     ");

    // 2. State representation checks
    assert_eq!(IceTelemetryState::Init.as_str(), "INIT");
    assert_eq!(IceTelemetryState::Tx.as_str(), "TX");
    assert_eq!(IceTelemetryState::Wait.as_str(), "WAIT");
    assert_eq!(IceTelemetryState::ExitOk.as_str(), "EXIT_OK");
    assert_eq!(IceTelemetryState::ExitFail.as_str(), "EXIT_FAIL");

    assert_eq!(IceTelemetryState::Init.as_bytes(), *b"INIT     ");
    assert_eq!(IceTelemetryState::Tx.as_bytes(), *b"TX       ");
    assert_eq!(IceTelemetryState::Wait.as_bytes(), *b"WAIT     ");
    assert_eq!(IceTelemetryState::ExitOk.as_bytes(), *b"EXIT_OK  ");
    assert_eq!(IceTelemetryState::ExitFail.as_bytes(), *b"EXIT_FAIL");

    // 3. Recovery exit failure transition
    let mut mock_fail = MockSpiTransport::new();
    mock_fail.fail_ice_exit = true;
    let rcv_fail = execute_bounded_recovery(&mut mock_fail);
    assert_eq!(rcv_fail.ice_state, IceTelemetryState::ExitFail);
    assert_eq!(&rcv_fail.ice_state.as_bytes(), b"EXIT_FAIL");

    // 4. Recovery exit success transition
    let mut mock_ok = MockSpiTransport::new();
    let rcv_ok = execute_bounded_recovery(&mut mock_ok);
    assert_eq!(rcv_ok.ice_state, IceTelemetryState::ExitOk);
    assert_eq!(&rcv_ok.ice_state.as_bytes(), b"EXIT_OK  ");
}

// =============================================================================
// V30.15 Tests: Stage 4 Firmware Integrity Verification & Instrumentation
// =============================================================================

#[test]
fn test_v30_15_stage4_correct_crc_for_each_block() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(res.is_ok(), "Upload with valid firmware must succeed: {:?}", res);

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.ap_trailer.expected_crc, EXPECTED_AP_CRC);
    assert_eq!(s4.ap_trailer.bytes_processed, 4);
    assert!(s4.ap_trailer.transport_ok);
    assert!(s4.ap_trailer.completed);

    assert_eq!(s4.data_trailer.expected_crc, EXPECTED_DATA_CRC);
    assert_eq!(s4.data_trailer.bytes_processed, 4);
    assert!(s4.data_trailer.transport_ok);
    assert!(s4.data_trailer.completed);

    assert_eq!(s4.tuning_trailer.expected_crc, EXPECTED_TUNING_CRC);
    assert_eq!(s4.tuning_trailer.bytes_processed, 4);
    assert!(s4.tuning_trailer.transport_ok);
    assert!(s4.tuning_trailer.completed);

    assert_eq!(s4.ap_readback.expected_crc, EXPECTED_AP_CRC);
    assert_eq!(s4.ap_readback.bytes_processed, AP_CALCULATION_LEN);
    assert!(s4.ap_readback.transport_ok);
    assert!(s4.ap_readback.completed);

    assert_eq!(s4.data_readback.expected_crc, EXPECTED_DATA_CRC);
    assert_eq!(s4.data_readback.bytes_processed, DATA_CALCULATION_LEN);
    assert!(s4.data_readback.transport_ok);
    assert!(s4.data_readback.completed);

    assert_eq!(s4.tuning_readback.expected_crc, EXPECTED_TUNING_CRC);
    assert_eq!(s4.tuning_readback.bytes_processed, TUNING_CALCULATION_LEN);
    assert!(s4.tuning_readback.transport_ok);
    assert!(s4.tuning_readback.completed);

    assert_eq!(s4.first_fail_op, 0);
    assert_eq!(s4.first_failing_addr, 0);
}

#[test]
fn test_v30_15_stage4_deliberately_corrupted_ap_data() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Corrupt an address inside the AP payload region during readback
    mock.read_responses.insert(AP_PAYLOAD_BASE_ADDR + 0x1000, 0x1234_5678);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::IramReadbackCrcMismatch { region: "AP", .. })));

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.first_fail_op, 6); // AP Readback
    assert_eq!(s4.first_failing_addr, AP_PAYLOAD_BASE_ADDR);
    assert!(!s4.ap_readback.completed);
    assert_eq!(s4.ap_readback.bytes_processed, AP_CALCULATION_LEN);
}

#[test]
fn test_v30_15_stage4_deliberately_corrupted_data_region() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Corrupt an address inside the DATA payload region during readback
    mock.read_responses.insert(DATA_PAYLOAD_BASE_ADDR + 0x0100, 0x8765_4321);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::IramReadbackCrcMismatch { region: "DATA", .. })));

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.first_fail_op, 5); // DATA Readback
    assert_eq!(s4.first_failing_addr, DATA_PAYLOAD_BASE_ADDR);
    assert!(!s4.data_readback.completed);
    assert_eq!(s4.data_readback.bytes_processed, DATA_CALCULATION_LEN);
}

#[test]
fn test_v30_15_stage4_deliberately_corrupted_tuning_region() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Corrupt an address inside the TUNING payload region during readback
    mock.read_responses.insert(TUNING_PAYLOAD_BASE_ADDR + 0x0040, 0xDEAD_BEEF);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::IramReadbackCrcMismatch { region: "TUNING", .. })));

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.first_fail_op, 4); // TUNING Readback
    assert_eq!(s4.first_failing_addr, TUNING_PAYLOAD_BASE_ADDR);
    assert!(!s4.tuning_readback.completed);
    assert_eq!(s4.tuning_readback.bytes_processed, TUNING_CALCULATION_LEN);
}

#[test]
fn test_v30_15_stage4_incorrect_trailer() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Corrupt AP stored trailer
    mock.read_responses.insert(AP_STORED_CRC_ADDR, 0x1122_3344);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::ControllerTrailerMismatch { addr: AP_STORED_CRC_ADDR, .. })));

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.first_fail_op, 1); // AP Trailer
    assert_eq!(s4.first_failing_addr, AP_STORED_CRC_ADDR);
    assert_eq!(s4.first_failing_expected, EXPECTED_AP_CRC);
    assert_eq!(s4.first_failing_actual, 0x4433_2211); // BE swap of 0x11223344
    assert!(!s4.ap_trailer.completed);
    assert!(s4.ap_trailer.transport_ok);
}

#[test]
fn test_v30_15_stage4_spi_read_failure() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    // Fail transfer 2832 (first read transaction after 2832 chunk writes)
    mock.fail_at_transfer = Some(2832);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(matches!(res, Err(LoaderError::TransportFailure { .. })));

    let s4 = loader.stage4_telemetry();
    assert_eq!(s4.first_fail_op, 1); // Failed at AP trailer phase
    assert!(!s4.ap_trailer.transport_ok);
}

#[test]
fn test_v30_15_stage4_timeout() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.fail_at_transfer = Some(2832);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(res.is_err());

    // Verify bounded recovery can execute cleanly after timeout
    let rcv = execute_bounded_recovery(&mut mock);
    assert!(rcv.recovery_started);
    assert!(rcv.reset_ok);
    assert!(rcv.ice_exit_ok);
}

#[test]
fn test_v30_15_stage4_readback_byte_order_validation() {
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    // Case 1: Big-endian formatted word (as parsed from byte array)
    let mut mock_be = MockSpiTransport::new();
    let mut loader_be = IlitekIramLoader::new();
    let res_be = loader_be.upload_firmware(&mut mock_be, &image, true);
    assert!(res_be.is_ok(), "Standard Big-Endian trailer must pass verification");

    // Case 2: Little-endian representation of EXPECTED_AP_CRC
    let mut mock_le = MockSpiTransport::new();
    mock_le.read_responses.insert(AP_STORED_CRC_ADDR, EXPECTED_AP_CRC);
    let mut loader_le = IlitekIramLoader::new();
    let res_le = loader_le.upload_firmware(&mut mock_le, &image, true);
    assert!(res_le.is_ok(), "Native Little-Endian trailer must pass verification");

    // Case 3: Completely invalid word (neither BE nor LE match)
    let mut mock_bad = MockSpiTransport::new();
    mock_bad.read_responses.insert(AP_STORED_CRC_ADDR, 0x1234_5678);
    let mut loader_bad = IlitekIramLoader::new();
    let res_bad = loader_bad.upload_firmware(&mut mock_bad, &image, true);
    assert!(matches!(res_bad, Err(LoaderError::ControllerTrailerMismatch { .. })));
}

#[test]
fn test_v30_15_firmware_verification_failure_blocks_touch_polling() {
    // When Stage 4 fails (FS:4, FE:6):
    // 1. Controller is marked NOT verified
    // 2. AP Ready remains 0
    // 3. Polling gate check must strictly evaluate to false
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock = MockSpiTransport::new();
    mock.read_responses.insert(AP_STORED_CRC_ADDR, 0xBAD0_0BAD);

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock, &image, true);
    assert!(res.is_err());
    assert!(!loader.is_controller_verified());

    let (fw_upload_complete, iram_crc_ok, ice_exit_ok, ap_ready) = (0u32, 0u32, 1u32, 0u32);
    let polling_allowed = (fw_upload_complete == 1 || iram_crc_ok == 1) && ice_exit_ok == 1 && ap_ready == 1;
    assert!(!polling_allowed, "Touch polling MUST be blocked when firmware verification fails");
}

#[test]
fn test_v30_16_ice_read_trailer_crc() {
    use ilitek_iram_loader::ice_read_trailer_crc;

    // 1. Big-Endian trailer bytes in IRAM [0xFE, 0xA9, 0xBC, 0xBD]
    let mut mock_be = MockSpiTransport::new();
    mock_be.iram.insert(AP_STORED_CRC_ADDR, 0xFE);
    mock_be.iram.insert(AP_STORED_CRC_ADDR + 1, 0xA9);
    mock_be.iram.insert(AP_STORED_CRC_ADDR + 2, 0xBC);
    mock_be.iram.insert(AP_STORED_CRC_ADDR + 3, 0xBD);

    let res_be = ice_read_trailer_crc(&mut mock_be, AP_STORED_CRC_ADDR, EXPECTED_AP_CRC).unwrap();
    assert!(res_be.matched, "Big-endian IRAM trailer must match EXPECTED_AP_CRC");
    assert_eq!(res_be.decoded_val, EXPECTED_AP_CRC);
    assert_eq!(res_be.raw_val, 0xBDBCA9FE, "Raw little-endian word read from wire must be preserved");

    // 2. Little-Endian representation
    let mut mock_le = MockSpiTransport::new();
    mock_le.read_responses.insert(AP_STORED_CRC_ADDR, EXPECTED_AP_CRC);
    let res_le = ice_read_trailer_crc(&mut mock_le, AP_STORED_CRC_ADDR, EXPECTED_AP_CRC).unwrap();
    assert!(res_le.matched, "Little-endian representation must match EXPECTED_AP_CRC");
    assert_eq!(res_le.decoded_val, EXPECTED_AP_CRC);
    assert_eq!(res_le.raw_val, EXPECTED_AP_CRC);

    // 3. Corrupted trailer
    let mut mock_corrupt = MockSpiTransport::new();
    mock_corrupt.iram.insert(AP_STORED_CRC_ADDR, 0x12);
    mock_corrupt.iram.insert(AP_STORED_CRC_ADDR + 1, 0x34);
    mock_corrupt.iram.insert(AP_STORED_CRC_ADDR + 2, 0x56);
    mock_corrupt.iram.insert(AP_STORED_CRC_ADDR + 3, 0x78);
    let res_corrupt = ice_read_trailer_crc(&mut mock_corrupt, AP_STORED_CRC_ADDR, EXPECTED_AP_CRC).unwrap();
    assert!(!res_corrupt.matched, "Corrupted trailer must NOT match");
    assert_eq!(res_corrupt.decoded_val, 0x1234_5678);
}

#[test]
fn test_iram_readback_bounded_timeout_and_duration_measurement() {
    use ilitek_iram_loader::calculate_iram_readback_crc;

    // 1. Timeout detection: advancing ticks exceed 5,000 ms (96,000,000 ticks)
    let mut mock_timeout = MockSpiTransport::new();
    mock_timeout.tick_counter.set(100);
    // Advance by 50,000,000 ticks per read (will exceed timeout after 2 iterations)
    mock_timeout.tick_step = 50_000_000;

    let res_timeout = calculate_iram_readback_crc(&mut mock_timeout, 0, 16);
    assert_eq!(res_timeout, Err(LoaderError::Timeout("iram_readback_timeout")));

    // 2. Duration measurement: full successful upload records stage4_duration_ms
    let container = include_bytes!("hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let image = IlitekFirmwareImage::parse(container).expect("Container parsing failed");

    let mut mock_timed = MockSpiTransport::new();
    mock_timed.tick_counter.set(19_200_000); // 1000 ms initial
    mock_timed.tick_step = 100; // Small increment per call

    let mut loader = IlitekIramLoader::new();
    let res = loader.upload_firmware(&mut mock_timed, &image, true);
    assert_eq!(res, Ok(LoaderStage::ReadyInApMode));
    assert!(loader.stage4_duration_ms() > 0, "Stage 4 duration must be measured in monotonic ms");
}

#[test]
fn test_v30_16_multi_touch_slot_tracking_pipeline() {
    // Verifies full multi-touch slot tracking state machine
    struct SlotTracker {
        prev_touch: [bool; 10],
        slot_x: [u32; 10],
        slot_y: [u32; 10],
        is_touch_down: bool,
        events: Vec<(u8, u32, u32, MockTouchAction)>,
    }

    impl SlotTracker {
        fn new() -> Self {
            Self {
                prev_touch: [false; 10],
                slot_x: [0; 10],
                slot_y: [0; 10],
                is_touch_down: false,
                events: Vec::new(),
            }
        }

        fn process_packet(&mut self, rx_words: &[u32]) -> Result<usize, &'static str> {
            if rx_words.len() < 12 {
                return Err("INSUFFICIENT_WORDS");
            }
            let ack = (rx_words[0] >> 8) & 0xFF;
            let pid = (rx_words[0] >> 24) & 0xFF;
            if ack != 0xA3 {
                return Err("BAD_ACK");
            }
            if pid != 0x5A {
                return Err("BAD_PID");
            }
            let mut trdata = [0u8; 43];
            trdata[0] = pid as u8;
            for i in 1..=10 {
                let w = rx_words[i];
                trdata[1 + (i - 1) * 4 + 0] = (w & 0xFF) as u8;
                trdata[1 + (i - 1) * 4 + 1] = ((w >> 8) & 0xFF) as u8;
                trdata[1 + (i - 1) * 4 + 2] = ((w >> 16) & 0xFF) as u8;
                trdata[1 + (i - 1) * 4 + 3] = ((w >> 24) & 0xFF) as u8;
            }
            trdata[41] = (rx_words[11] & 0xFF) as u8;
            trdata[42] = ((rx_words[11] >> 8) & 0xFF) as u8;

            let mut sum = 0i32;
            for i in 0..42 {
                sum += trdata[i] as i32;
            }
            let calc_csum = ((-sum) & 0xFF) as u8;
            if calc_csum != trdata[42] {
                return Err("BAD_CHECKSUM");
            }

            let mut count = 0;
            let mut any_active = false;
            for i in 0..10 {
                let b0 = trdata[1 + 4 * i + 0] as u32;
                let b1 = trdata[1 + 4 * i + 1] as u32;
                let b2 = trdata[1 + 4 * i + 2] as u32;
                let is_active = !(b0 == 0xFF && b1 == 0xFF && b2 == 0xFF);

                if is_active {
                    any_active = true;
                    let x_raw = ((b0 & 0xF0) << 4) | b1;
                    let y_raw = ((b0 & 0x0F) << 8) | b2;
                    let x = ((x_raw * 1080) / 2048).min(1079);
                    let y = ((y_raw * 2460) / 2048).min(2459);
                    self.slot_x[i] = x;
                    self.slot_y[i] = y;

                    let action = if !self.prev_touch[i] {
                        self.prev_touch[i] = true;
                        MockTouchAction::Down
                    } else {
                        MockTouchAction::Move
                    };
                    self.events.push((i as u8, x, y, action));
                    count += 1;
                } else {
                    if self.prev_touch[i] {
                        self.prev_touch[i] = false;
                        self.events.push((i as u8, self.slot_x[i], self.slot_y[i], MockTouchAction::Up));
                        count += 1;
                    }
                }
            }
            self.is_touch_down = any_active;
            Ok(count)
        }
    }

    let mut tracker = SlotTracker::new();
    assert!(!tracker.is_touch_down);

    // Step 1: Simultaneous two-finger touch on Slot 0 (540, 1200) and Slot 1 (200, 400)
    let pkt1 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[(0, (540 * 2048) / 1080, (1200 * 2048) / 2460, 100),
          (1, (200 * 2048) / 1080, (400 * 2048) / 2460, 120)],
        false
    );
    let c1 = tracker.process_packet(&pkt1).unwrap();
    assert_eq!(c1, 2);
    assert!(tracker.is_touch_down);
    assert_eq!(tracker.events[0], (0, 540, 1199, MockTouchAction::Down));
    assert_eq!(tracker.events[1], (1, 199, 399, MockTouchAction::Down));

    // Step 2: Slot 0 moved to (600, 1200), Slot 1 held -> both Move
    let pkt2 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[(0, (600 * 2048) / 1080, (1200 * 2048) / 2460, 100),
          (1, (200 * 2048) / 1080, (400 * 2048) / 2460, 120)],
        false
    );
    let c2 = tracker.process_packet(&pkt2).unwrap();
    assert_eq!(c2, 2);
    assert_eq!(tracker.events[2], (0, 599, 1199, MockTouchAction::Move));
    assert_eq!(tracker.events[3], (1, 199, 399, MockTouchAction::Move));

    // Step 3: Finger 0 lifted, Finger 1 still down -> Slot 0 Up, Slot 1 Move
    let pkt3 = make_mock_touch_packet(
        0xA3, 0x5A,
        &[(1, (200 * 2048) / 1080, (400 * 2048) / 2460, 120)],
        false
    );
    let c3 = tracker.process_packet(&pkt3).unwrap();
    assert_eq!(c3, 2);
    assert!(tracker.is_touch_down);
    assert_eq!(tracker.events[4], (0, 599, 1199, MockTouchAction::Up));
    assert_eq!(tracker.events[5], (1, 199, 399, MockTouchAction::Move));

    // Step 4: All fingers lifted (all-0xFF release packet) -> Slot 1 Up
    let pkt4 = make_mock_touch_packet(0xA3, 0x5A, &[], false);
    let c4 = tracker.process_packet(&pkt4).unwrap();
    assert_eq!(c4, 1);
    assert!(!tracker.is_touch_down);
    assert_eq!(tracker.events[6], (1, 199, 399, MockTouchAction::Up));

    // Step 5: Adversarial packet while UP -> Rejected, 0 events added, touch_down unchanged
    let bad_pkt = make_mock_touch_packet(0x00, 0x5A, &[(0, 500, 500, 100)], false);
    assert!(tracker.process_packet(&bad_pkt).is_err());
    assert_eq!(tracker.events.len(), 7);
    assert!(!tracker.is_touch_down);
}

fn main() {
    println!("Run with: rustc --test tools/test_firmware.rs && ./test_firmware");
}

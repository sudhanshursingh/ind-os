//! Ilitek ILI7807S IRAM Firmware Uploader
//!
//! Constitutional references:
//! - Strictly `no_std`, zero heap allocation.
//! - Pure Rust implementation without external runtime or C FFI dependencies.
//! - Deterministic 32-byte chunking matching Qualcomm QUPv3 SPI FIFO packing (up to 56-byte max safe payload).
//! - Exact target-address preservation across all 4 sparse memory blocks.
//! - Triple integrity validation across AP (0x13FFC), DATA (0x1FFC), and TUNING (0x1FC).
//! - Tripartite CRC distinction: Local Image CRC, Controller Stored Trailer CRC, and Independent IRAM Readback CRC.
//! - Strict stock sequencing: Upload -> Verification -> Code Reset -> Exit ICE -> AP Probe.
//! - Physical upload disabled by default via compile-time safety gate.

use super::ilitek_crc::{
    CrcError, IlitekCrc32,
    AP_CALCULATION_LEN, DATA_CALCULATION_LEN, TUNING_CALCULATION_LEN,
    EXPECTED_AP_CRC, EXPECTED_DATA_CRC, EXPECTED_TUNING_CRC,
    verify_ap_firmware_crc, verify_data_firmware_crc, verify_tuning_firmware_crc,
};
use super::ilitek_firmware::{FirmwareValidationError, IlitekFirmwareImage};

/// Verified default payload bytes per SPI ICE write chunk.
/// 32 bytes payload + 5 bytes ICE header = 37 wire bytes (10 32-bit words).
pub const IRAM_CHUNK_PAYLOAD_SIZE: usize = 32;

/// Maximum safe payload bytes supported by the Qualcomm SM7150 QUPv3 SE6 16-word (64-byte) hardware FIFO.
/// 56 bytes payload + 5 bytes ICE header = 61 wire bytes (16 32-bit words).
pub const MAX_SAFE_CHUNK_PAYLOAD_SIZE: usize = 56;

/// Hardware FIFO constraints
#[allow(dead_code)]
pub const MAX_FIFO_WORDS: usize = 16;
#[allow(dead_code)]
pub const MAX_ICE_WIRE_BYTES: usize = 64;

/// Wire protocol opcodes and constants
pub const SPI_WRITE_CMD: u8 = 0x82;
pub const SPI_READ_CMD: u8 = 0x83;
pub const ICE_WRITE_MEM_CMD: u8 = 0x25;
pub const ICE_READ_MEM_CMD: u8 = 0x25;

/// Hardware addresses
pub const TDDI_CODE_RESET_ADDR: u32 = 0x0004_0040;
pub const TDDI_CODE_RESET_VAL: u8 = 0xAE;
#[allow(dead_code)]
pub const TDDI_PID_ADDR: u32 = 0x0004_009C;
#[allow(dead_code)]
pub const MOTO_G60_EXPECTED_PID: u32 = 0x7807_1C03;

/// Expected hardware versions for Motorola Moto G60 (hanoip / ILI7807S)
pub const EXPECTED_CORE_VERSION: u32 = 0x0104_0608;       // 1.4.6.8
pub const EXPECTED_PROTOCOL_VERSION: u32 = 0x0506_0000;   // 5.6.0
pub const EXPECTED_FW_VERSION: u32 = 0x1000_0A00;         // 16.0.10.0
#[allow(dead_code)]
pub const MOTOROLA_TOUCH_PACKET_LEN: usize = 46;          // 43 bytes demo payload + 3 bytes header/offset
#[allow(dead_code)]
pub const DEMO_MODE_PACKET_PAYLOAD_LEN: u8 = 43;

/// AP Mode commands
pub const P5_X_MODE_CONTROL: u8 = 0xF0;
pub const DATA_FORMAT_DEMO_CMD: u8 = 0x00;
#[allow(dead_code)]
pub const P5_X_READ_DATA_CTRL: u8 = 0xF6;
#[allow(dead_code)]
pub const P5_X_GET_CORE_VERSION_NEW: u8 = 0x24;
#[allow(dead_code)]
pub const P5_X_GET_CORE_VERSION: u8 = 0x23;
#[allow(dead_code)]
pub const P5_X_GET_PROTOCOL_VERSION: u8 = 0x22;
#[allow(dead_code)]
pub const P5_X_GET_FW_VERSION: u8 = 0x21;

/// Target address constants for CRC verification readback in IRAM
pub const AP_STORED_CRC_ADDR: u32 = 0x013FFC;       // Block 1: 0x000000 + 0x13FFC
pub const DATA_STORED_CRC_ADDR: u32 = 0x01EFFC;     // Block 2: 0x01D000 + 0x1FFC
pub const TUNING_STORED_CRC_ADDR: u32 = 0x01F1FC;   // Block 3: 0x01F000 + 0x1FC

/// Target payload base addresses in controller IRAM
pub const AP_PAYLOAD_BASE_ADDR: u32 = 0x0000_0000;
pub const DATA_PAYLOAD_BASE_ADDR: u32 = 0x0001_D000;
pub const TUNING_PAYLOAD_BASE_ADDR: u32 = 0x0001_F000;

/// Compile-time safety gate: Physical upload to hardware controller is disabled
/// by default to prevent accidental IRAM overwrites or bricking.
#[allow(dead_code)]
pub const PHYSICAL_UPLOAD_ENABLED: bool = cfg!(feature = "hardware_touch_upload");

/// Abstraction for the platform SPI transport.
/// Implemented by production QUPv3 driver and mock harness for unit testing.
pub trait SpiTransport {
    /// Perform a duplex or half-duplex SPI transfer.
    ///
    /// Parameters:
    /// - `cmd_opcode`: GENI M_CMD opcode (1 << 27 for TX, 3 << 27 for DUPLEX).
    /// - `tx_len`: Length of TX payload in bytes.
    /// - `rx_len`: Length of RX payload in bytes.
    /// - `tx_words`: Packed 32-bit words to push to FIFO.
    /// - `rx_words`: Buffer for received words.
    ///
    /// Returns: `(success, irq_status, rx_words_count)`.
    fn transfer_duplex(
        &mut self,
        cmd_opcode: u32,
        tx_len: u32,
        rx_len: u32,
        tx_words: &[u32],
        rx_words: &mut [u32],
    ) -> (bool, u32, u32);

    /// Precise bounded delay in milliseconds.
    fn delay_ms(&mut self, ms: u64);

    /// Monotonic timer counter ticks (e.g. cntpct_el0) for duration measurement and timeout detection.
    fn get_ticks(&self) -> u64 {
        0
    }
}

/// Explicit lifecycle stages of the firmware uploader state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderStage {
    Uninitialized,
    ImageValidated,
    UploadDisabledBySafetyPolicy,
    UploadingBlock {
        block_idx: usize,
        block_id: u32,
        target_addr: u32,
        bytes_uploaded: usize,
        total_bytes: usize,
    },
    IntegrityVerifying,
    IntegrityVerified,
    CodeResetting,
    #[allow(dead_code)]
    DataLengthConfiguring,
    IceExited,
    VersionsVerifying,
    ApModeVerifying,
    ReadyInApMode,
}

impl LoaderStage {
    #[allow(dead_code)]
    pub const fn stage_code(&self) -> u32 {
        match self {
            LoaderStage::Uninitialized => 0,
            LoaderStage::ImageValidated => 1,
            LoaderStage::UploadDisabledBySafetyPolicy => 2,
            LoaderStage::UploadingBlock { .. } => 3,
            LoaderStage::IntegrityVerifying => 4,
            LoaderStage::IntegrityVerified => 5,
            LoaderStage::CodeResetting => 6,
            LoaderStage::DataLengthConfiguring => 7,
            LoaderStage::IceExited => 8,
            LoaderStage::VersionsVerifying => 9,
            LoaderStage::ApModeVerifying => 10,
            LoaderStage::ReadyInApMode => 11,
        }
    }
}

/// Explicit state machine for ICE mode transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IceTelemetryState {
    Init,
    Tx,
    Wait,
    ExitOk,
    ExitFail,
}

impl IceTelemetryState {
    pub const fn as_bytes(&self) -> [u8; 9] {
        match self {
            IceTelemetryState::Init => *b"INIT     ",
            IceTelemetryState::Tx => *b"TX       ",
            IceTelemetryState::Wait => *b"WAIT     ",
            IceTelemetryState::ExitOk => *b"EXIT_OK  ",
            IceTelemetryState::ExitFail => *b"EXIT_FAIL",
        }
    }

    pub const fn as_str(&self) -> &'static str {
        match self {
            IceTelemetryState::Init => "INIT",
            IceTelemetryState::Tx => "TX",
            IceTelemetryState::Wait => "WAIT",
            IceTelemetryState::ExitOk => "EXIT_OK",
            IceTelemetryState::ExitFail => "EXIT_FAIL",
        }
    }
}

/// Strongly-typed error variants for upload failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderError {
    ImageValidationFailed(FirmwareValidationError),
    LocalApCrcMismatch { expected: u32, computed: u32 },
    LocalDataCrcMismatch { expected: u32, computed: u32 },
    LocalTuningCrcMismatch { expected: u32, computed: u32 },
    TransportFailure { stage: &'static str, irq_status: u32 },
    ControllerTrailerMismatch { addr: u32, expected: u32, actual: u32 },
    IramReadbackCrcMismatch { region: &'static str, expected: u32, computed: u32 },
    #[allow(dead_code)]
    DataLengthConfigFailed,
    CoreVersionMismatch { expected: u32, actual: u32 },
    ProtocolVersionMismatch { expected: u32, actual: u32 },
    FirmwareVersionMismatch { expected: u32, actual: u32 },
    ControllerNotReadyInApMode,
    BlockOutOfBounds(usize),
    InvalidAddressRange(u32),
    Timeout(&'static str),
}

impl LoaderError {
    #[allow(dead_code)]
    pub const fn error_code(&self) -> u32 {
        match self {
            LoaderError::ImageValidationFailed(_) => 1,
            LoaderError::LocalApCrcMismatch { .. } => 2,
            LoaderError::LocalDataCrcMismatch { .. } => 3,
            LoaderError::LocalTuningCrcMismatch { .. } => 4,
            LoaderError::TransportFailure { .. } => 5,
            LoaderError::ControllerTrailerMismatch { .. } => 6,
            LoaderError::IramReadbackCrcMismatch { .. } => 7,
            LoaderError::DataLengthConfigFailed => 8,
            LoaderError::CoreVersionMismatch { .. } => 9,
            LoaderError::ProtocolVersionMismatch { .. } => 10,
            LoaderError::FirmwareVersionMismatch { .. } => 11,
            LoaderError::ControllerNotReadyInApMode => 12,
            LoaderError::BlockOutOfBounds(_) => 13,
            LoaderError::InvalidAddressRange(_) => 14,
            LoaderError::Timeout(_) => 15,
        }
    }
}

/// Report containing validated controller hardware versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionReport {
    pub core_version: u32,
    pub protocol_version: u32,
    pub firmware_version: u32,
}

impl VersionReport {
    pub const fn empty() -> Self {
        Self {
            core_version: 0,
            protocol_version: 0,
            firmware_version: 0,
        }
    }
}

/// Detailed Stage 4 verification telemetry for a single memory region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage4RegionTelemetry {
    pub expected_crc: u32,
    pub actual_crc: u32,
    pub raw_val: u32,
    pub bytes_processed: usize,
    pub first_failing_addr: u32,
    pub transport_ok: bool,
    pub completed: bool,
}

impl Stage4RegionTelemetry {
    pub const fn empty(expected: u32) -> Self {
        Self {
            expected_crc: expected,
            actual_crc: 0,
            raw_val: 0,
            bytes_processed: 0,
            first_failing_addr: 0,
            transport_ok: false,
            completed: false,
        }
    }
}

/// Comprehensive Stage 4 diagnostic telemetry covering all trailer and readback operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage4Telemetry {
    pub ap_trailer: Stage4RegionTelemetry,
    pub data_trailer: Stage4RegionTelemetry,
    pub tuning_trailer: Stage4RegionTelemetry,
    pub ap_readback: Stage4RegionTelemetry,
    pub data_readback: Stage4RegionTelemetry,
    pub tuning_readback: Stage4RegionTelemetry,
    pub first_failing_addr: u32,
    pub first_failing_expected: u32,
    pub first_failing_actual: u32,
    pub first_fail_op: u8, // 0=None, 1=AP Trailer, 2=DATA Trailer, 3=TUNING Trailer, 4=TUNING Readback, 5=DATA Readback, 6=AP Readback
}

impl Stage4Telemetry {
    pub const fn empty() -> Self {
        Self {
            ap_trailer: Stage4RegionTelemetry::empty(0),
            data_trailer: Stage4RegionTelemetry::empty(0),
            tuning_trailer: Stage4RegionTelemetry::empty(0),
            ap_readback: Stage4RegionTelemetry::empty(0),
            data_readback: Stage4RegionTelemetry::empty(0),
            tuning_readback: Stage4RegionTelemetry::empty(0),
            first_failing_addr: 0,
            first_failing_expected: 0,
            first_failing_actual: 0,
            first_fail_op: 0,
        }
    }
}

/// Telemetry report capturing the exact raw wire reply of the AP protocol probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApProbeReport {
    pub raw_bytes: [u8; 7],
    pub first_raw_bytes: [u8; 7],
    pub ack: u8,
    pub echo: u8,
    pub version: [u8; 3],
    pub ack_ok: bool,
    pub probe_attempted: bool,
    pub attempts: u8,
}

impl ApProbeReport {
    pub const fn empty() -> Self {
        Self {
            raw_bytes: [0; 7],
            first_raw_bytes: [0; 7],
            ack: 0,
            echo: 0,
            version: [0; 3],
            ack_ok: false,
            probe_attempted: false,
            attempts: 0,
        }
    }
}

/// Tripartite-integrity CRC report across the verified stock regions,
/// strictly distinguishing local image CRC, controller stored trailer CRC,
/// and independently calculated IRAM readback CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntegrityReport {
    /// Local image checksums computed from firmware asset (stock "hex")
    pub local_ap_crc: u32,
    pub local_data_crc: u32,
    pub local_tuning_crc: u32,

    /// Controller-reported checksums read from trailer registers in controller IRAM (stock "dma")
    pub controller_stored_ap_crc: u32,
    pub controller_stored_data_crc: u32,
    pub controller_stored_tuning_crc: u32,

    /// Independently calculated checksums computed by reading back IRAM payload bytes (stock "iram")
    pub iram_readback_ap_crc: u32,
    pub iram_readback_data_crc: u32,
    pub iram_readback_tuning_crc: u32,
}

impl IntegrityReport {
    pub const fn empty() -> Self {
        Self {
            local_ap_crc: 0,
            local_data_crc: 0,
            local_tuning_crc: 0,
            controller_stored_ap_crc: 0,
            controller_stored_data_crc: 0,
            controller_stored_tuning_crc: 0,
            iram_readback_ap_crc: 0,
            iram_readback_data_crc: 0,
            iram_readback_tuning_crc: 0,
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub const fn ap_crc(&self) -> u32 {
        self.local_ap_crc
    }

    #[inline]
    #[allow(dead_code)]
    pub const fn data_crc(&self) -> u32 {
        self.local_data_crc
    }

    #[inline]
    #[allow(dead_code)]
    pub const fn tuning_crc(&self) -> u32 {
        self.local_tuning_crc
    }
}

/// Pack a 24-bit address and payload chunk into 32-bit little-endian words for QUP FIFO.
///
/// Supports full-size chunks (32 bytes), max safe chunks (up to 56 bytes), and arbitrary partial chunks (1..=56 bytes).
/// Wire layout: `[0x82, 0x25, addr_b0, addr_b1, addr_b2, payload[0], ..., payload[N-1]]`
///
/// Returns: `(wire_bytes_len, fifo_words_count, fifo_words)`.
pub fn pack_ice_write_chunk(addr: u32, chunk: &[u8]) -> (usize, usize, [u32; 16]) {
    let chunk_len = chunk.len();
    assert!(chunk_len <= MAX_SAFE_CHUNK_PAYLOAD_SIZE, "Chunk exceeds maximum safe FIFO capacity (56 bytes)");
    let total_bytes = 5 + chunk_len;
    let word_count = (total_bytes + 3) / 4;
    let mut words = [0u32; 16];

    let mut wire_bytes = [0u8; MAX_ICE_WIRE_BYTES];
    wire_bytes[0] = SPI_WRITE_CMD;
    wire_bytes[1] = ICE_WRITE_MEM_CMD;
    wire_bytes[2] = (addr & 0xFF) as u8;
    wire_bytes[3] = ((addr >> 8) & 0xFF) as u8;
    wire_bytes[4] = ((addr >> 16) & 0xFF) as u8;
    wire_bytes[5..5 + chunk_len].copy_from_slice(chunk);

    for (i, word) in words[..word_count].iter_mut().enumerate() {
        let base = i * 4;
        let mut b = [0u8; 4];
        for j in 0..4 {
            if base + j < total_bytes {
                b[j] = wire_bytes[base + j];
            }
        }
        *word = u32::from_le_bytes(b);
    }

    (total_bytes, word_count, words)
}

/// Execute an ICE register/memory read of a 32-bit little-endian value.
///
/// Phase 1: Write target address [0x82, 0x25, addr_b0, addr_b1, addr_b2] (5 bytes).
/// Phase 2: Full-duplex read [0x83, 0x00, 0x00, 0x00, 0x00] (5 bytes TX, 5 bytes RX).
pub fn ice_read_u32<T: SpiTransport>(transport: &mut T, addr: u32) -> Result<u32, LoaderError> {
    // Phase 1: Address write
    let addr_words = [
        SPI_WRITE_CMD as u32
            | ((ICE_READ_MEM_CMD as u32) << 8)
            | (((addr & 0xFF) as u32) << 16)
            | ((((addr >> 8) & 0xFF) as u32) << 24),
        ((addr >> 16) & 0xFF) as u32,
    ];
    let (tx_ok, tx_irq, _) = transport.transfer_duplex(1 << 27, 5, 0, &addr_words, &mut []);
    if !tx_ok {
        return Err(LoaderError::TransportFailure {
            stage: "ice_read_addr_phase",
            irq_status: tx_irq,
        });
    }

    // Phase 2: Duplex read
    let rd_cmd = [SPI_READ_CMD as u32, 0u32];
    let mut rx_buf = [0u32; 2];
    let (rx_ok, rx_irq, rx_cnt) = transport.transfer_duplex(3 << 27, 5, 5, &rd_cmd, &mut rx_buf);
    if !rx_ok || rx_cnt < 2 {
        return Err(LoaderError::TransportFailure {
            stage: "ice_read_data_phase",
            irq_status: rx_irq,
        });
    }

    // Byte ordering: first byte of rx_buf[0] is dummy turn-around byte, next 3 bytes are low 24 bits.
    // First byte of rx_buf[1] is high 8 bits.
    let val = ((rx_buf[0] >> 8) & 0x00FF_FFFF) | ((rx_buf[1] & 0xFF) << 24);
    Ok(val)
}

/// Result of reading a 32-bit CRC trailer, preserving raw wire word and decoded values separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrailerCrcResult {
    pub raw_val: u32,
    pub decoded_val: u32,
    pub matched: bool,
}

/// Read a 32-bit stored CRC trailer from controller IRAM and evaluate against expected CRC.
///
/// Preserves the raw wire word (`raw_val`) and the decoded big-endian representation (`decoded_val`) separately.
/// Supports both big-endian byte sequence [MSB..LSB] (as stored in stock IRAM firmware blocks)
/// and little-endian word representation without rejecting valid silicon responses.
pub fn ice_read_trailer_crc<T: SpiTransport>(
    transport: &mut T,
    addr: u32,
    expected: u32,
) -> Result<TrailerCrcResult, LoaderError> {
    let raw = ice_read_u32(transport, addr)?;
    let be_val = u32::from_be_bytes(raw.to_le_bytes());
    let matched = (raw == expected) || (be_val == expected);
    let effective = if raw == expected { raw } else { be_val };
    Ok(TrailerCrcResult {
        raw_val: raw,
        decoded_val: effective,
        matched,
    })
}

/// Read `len` bytes from controller IRAM starting at `start_addr` and compute
/// an independent CRC-32/MPEG-2 checksum without heap allocation.
///
/// Reads in 32-bit (4-byte) little-endian words using `ice_read_u32`.
/// Implements a bounded timeout (5,000 ms at 19.2 MHz = 96,000,000 ticks) using the monotonic hardware timer.
pub fn calculate_iram_readback_crc<T: SpiTransport>(
    transport: &mut T,
    start_addr: u32,
    len: usize,
) -> Result<u32, LoaderError> {
    let mut crc = IlitekCrc32::new();
    let mut offset = 0;
    let start_tick = transport.get_ticks();
    // 5000ms bounded timeout on Qualcomm SM7150 (19.2 MHz counter)
    let timeout_ticks = 5000u64 * 19_200;

    while offset < len {
        if start_tick > 0 {
            let cur_tick = transport.get_ticks();
            if cur_tick.saturating_sub(start_tick) > timeout_ticks {
                return Err(LoaderError::Timeout("iram_readback_timeout"));
            }
        }
        let addr = start_addr + (offset as u32);
        let word = ice_read_u32(transport, addr)?;
        let bytes = word.to_le_bytes();
        let remaining = len - offset;
        let to_feed = core::cmp::min(4, remaining);
        crc.update(&bytes[..to_feed]);
        offset += to_feed;
    }

    Ok(crc.finish())
}

/// Execute TDDI Code Reset command in ICE mode.
///
/// Writes 0xAE to 0x40040: [0x82, 0x25, 0x40, 0x00, 0x04, 0xAE] (6 bytes).
pub fn execute_code_reset<T: SpiTransport>(transport: &mut T) -> Result<(), LoaderError> {
    let w0 = (SPI_WRITE_CMD as u32)
        | ((ICE_WRITE_MEM_CMD as u32) << 8)
        | (((TDDI_CODE_RESET_ADDR & 0xFF) as u32) << 16)
        | ((((TDDI_CODE_RESET_ADDR >> 8) & 0xFF) as u32) << 24);
    let w1 = (((TDDI_CODE_RESET_ADDR >> 16) & 0xFF) as u32)
        | ((TDDI_CODE_RESET_VAL as u32) << 8);
    let reset_words = [w0, w1];
    let (ok, irq, _) = transport.transfer_duplex(1 << 27, 6, 0, &reset_words, &mut []);
    if !ok {
        return Err(LoaderError::TransportFailure {
            stage: "execute_code_reset",
            irq_status: irq,
        });
    }
    transport.delay_ms(5);
    Ok(())
}

/// Exit ICE Mode and return touch controller to normal scanning operation.
///
/// Writes cmd_close [0x1B, 0x62, 0x10, 0x18]: [0x82, 0x1B, 0x62, 0x10, 0x18] (5 bytes).
pub fn exit_ice_mode<T: SpiTransport>(transport: &mut T) -> Result<(), LoaderError> {
    let close_words = [0x1062_1B82u32, 0x0000_0018u32];
    let (ok, irq, _) = transport.transfer_duplex(1 << 27, 5, 0, &close_words, &mut []);
    if !ok {
        return Err(LoaderError::TransportFailure {
            stage: "exit_ice_mode",
            irq_status: irq,
        });
    }
    transport.delay_ms(20);
    Ok(())
}

/// Probe AP mode protocol version (0x22) following ICE exit.
///
/// Stock Motorola protocol (ili_ic_get_protocl_ver in ilitek_v3_ic.c, ili_spi_wrapper):
/// 1. Pre-command: [0x82, 0x00, 0x02, P5_X_READ_DATA_CTRL (0xF6), 0x22] (5 bytes TX)
/// 2. Query cmd:   [0x82, 0x00, 0x01, 0x22] (4 bytes TX)
/// 3. Read duplex: [0x83], length = 7 bytes (1 cmd + 2 offset + 4 payload)
///
/// Captures 7 raw wire bytes into ApProbeReport before any parsing.
pub fn probe_ap_protocol<T: SpiTransport>(transport: &mut T) -> ApProbeReport {
    let mut report = ApProbeReport::empty();
    report.probe_attempted = true;

    // 1. Pre-command: [0x82, 0x00, 0x02, 0xF6, 0x22]
    let pre_w0 = 0xF602_0082u32;
    let pre_w1 = 0x0000_0022u32;
    let (tx_ok, _, _) = transport.transfer_duplex(1 << 27, 5, 0, &[pre_w0, pre_w1], &mut []);
    if !tx_ok {
        return report;
    }
    transport.delay_ms(2);

    // 2. Query command: [0x82, 0x00, 0x01, 0x22]
    let q_w0 = 0x2201_0082u32;
    let (q_ok, _, _) = transport.transfer_duplex(1 << 27, 4, 0, &[q_w0], &mut []);
    if !q_ok {
        return report;
    }
    transport.delay_ms(2);

    // 3. Full-duplex read: 7 bytes (cmd 0x83)
    let rd_words = [SPI_READ_CMD as u32, 0u32];
    let mut rx_words = [0u32; 2];
    let (rx_ok, _, rx_cnt) = transport.transfer_duplex(
        3 << 27,
        7,
        7,
        &rd_words,
        &mut rx_words,
    );

    report.attempts = 1;
    if rx_ok && rx_cnt >= 2 {
        let b0 = (rx_words[0] & 0xFF) as u8;
        let b1 = ((rx_words[0] >> 8) & 0xFF) as u8;
        let b2 = ((rx_words[0] >> 16) & 0xFF) as u8;
        let b3 = ((rx_words[0] >> 24) & 0xFF) as u8;
        let b4 = (rx_words[1] & 0xFF) as u8;
        let b5 = ((rx_words[1] >> 8) & 0xFF) as u8;
        let b6 = ((rx_words[1] >> 16) & 0xFF) as u8;

        report.first_raw_bytes = [b0, b1, b2, b3, b4, b5, b6];
        report.raw_bytes = [b0, b1, b2, b3, b4, b5, b6];
        report.ack = b1;
        report.echo = b3;
        report.version = [b4, b5, b6];
        report.ack_ok = b1 == 0xA3;
    }

    // Bounded retry if first reply was not acknowledged (e.g. controller still settling)
    if !report.ack_ok {
        for _ in 0..4 {
            transport.delay_ms(5);
            let (tx_ok, _, _) = transport.transfer_duplex(1 << 27, 5, 0, &[pre_w0, pre_w1], &mut []);
            if !tx_ok {
                continue;
            }
            transport.delay_ms(2);
            let (q_ok, _, _) = transport.transfer_duplex(1 << 27, 4, 0, &[q_w0], &mut []);
            if !q_ok {
                continue;
            }
            transport.delay_ms(2);
            let mut retry_words = [0u32; 2];
            let (rx_ok, _, rx_cnt) = transport.transfer_duplex(
                3 << 27,
                7,
                7,
                &rd_words,
                &mut retry_words,
            );
            report.attempts += 1;
            if rx_ok && rx_cnt >= 2 {
                let retry_ack = ((retry_words[0] >> 8) & 0xFF) as u8;
                let b0 = (retry_words[0] & 0xFF) as u8;
                let b1 = retry_ack;
                let b2 = ((retry_words[0] >> 16) & 0xFF) as u8;
                let b3 = ((retry_words[0] >> 24) & 0xFF) as u8;
                let b4 = (retry_words[1] & 0xFF) as u8;
                let b5 = ((retry_words[1] >> 8) & 0xFF) as u8;
                let b6 = ((retry_words[1] >> 16) & 0xFF) as u8;
                report.raw_bytes = [b0, b1, b2, b3, b4, b5, b6];
                report.ack = b1;
                report.echo = b3;
                report.version = [b4, b5, b6];
                if retry_ack == 0xA3 {
                    report.ack_ok = true;
                    break;
                }
            }
        }
    }

    report
}

/// Result of the V30.14.1 bounded failure recovery cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryReport {
    pub recovery_started: bool,
    pub reset_ok: bool,
    pub ice_exit_ok: bool,
    pub recovery_error: u32, // 0 = none, 1 = reset failed, 2 = ice exit failed, 3 = both failed
    pub ice_state: IceTelemetryState,
    pub ap_probe: ApProbeReport,
}

impl RecoveryReport {
    pub const fn empty() -> Self {
        Self {
            recovery_started: false,
            reset_ok: false,
            ice_exit_ok: false,
            recovery_error: 0,
            ice_state: IceTelemetryState::Init,
            ap_probe: ApProbeReport::empty(),
        }
    }
}

/// Execute bounded failure recovery sequence per Motorola stock driver protocol authority.
///
/// Attempts TDDI code-reset and ICE-exit independently.
/// If ICE exit succeeds, probes AP protocol for diagnostic inspection only.
pub fn execute_bounded_recovery<T: SpiTransport>(transport: &mut T) -> RecoveryReport {
    let mut report = RecoveryReport::empty();
    report.recovery_started = true;

    // 1. Independent Code Reset Attempt
    let cr_ok = execute_code_reset(transport).is_ok();
    if cr_ok {
        report.reset_ok = true;
    } else {
        report.recovery_error = 1;
    }

    // 2. Independent ICE Exit Attempt (never skipped if code reset fails)
    let ic_ok = exit_ice_mode(transport).is_ok();
    if ic_ok {
        report.ice_exit_ok = true;
        report.ice_state = IceTelemetryState::ExitOk;
    } else {
        report.ice_state = IceTelemetryState::ExitFail;
        if report.recovery_error == 0 {
            report.recovery_error = 2;
        } else {
            report.recovery_error = 3;
        }
    }

    // 3. Diagnostic AP Protocol Probe (only attempted if ICE exit succeeded)
    if ic_ok {
        report.ap_probe = probe_ap_protocol(transport);
    }

    report
}

/// Check AP mode responsiveness after exiting ICE mode.
///
/// Sends AP protocol probe (cmd 0xF6 0x22) and verifies controller acknowledges.
pub fn verify_ap_mode_readiness<T: SpiTransport>(transport: &mut T) -> Result<bool, LoaderError> {
    let probe = probe_ap_protocol(transport);
    if probe.ack_ok && probe.echo == P5_X_GET_PROTOCOL_VERSION {
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Helper to read an AP register/info block over SPI in AP mode (ICE disabled).
///
/// Follows Motorola stock driver protocol (ili_spi_wrapper in ilitek_v3_spi.c, ili_ic_get_* in ilitek_v3_ic.c):
/// 1. Pre-command:  write [0x82, 0x00, 0x02, P5_X_READ_DATA_CTRL (0xF6), cmd_id] (5 wire bytes TX)
/// 2. Query cmd:    write [0x82, 0x00, 0x01, cmd_id] (4 wire bytes TX)
/// 3. Read duplex:  send [0x83] with duplex_len = 1 (cmd) + 2 (offset) + rlen
///    MISO: byte 0 = dummy, byte 1 = SPI_ACK (0xA3), byte 2 = dummy, byte 3 = echo (cmd_id), bytes 4.. = payload.
fn read_ap_register<T: SpiTransport>(
    transport: &mut T,
    cmd_id: u8,
    rlen: usize,
    rx_words: &mut [u32],
) -> Result<(), LoaderError> {
    // 1. Pre-command: [0x82, 0x00, 0x02, 0xF6, cmd_id]
    let pre_w0 = 0xF602_0082u32;
    let pre_w1 = cmd_id as u32;
    let (tx_ok, tx_irq, _) = transport.transfer_duplex(1 << 27, 5, 0, &[pre_w0, pre_w1], &mut []);
    if !tx_ok {
        return Err(LoaderError::TransportFailure {
            stage: "ap_pre_cmd",
            irq_status: tx_irq,
        });
    }
    transport.delay_ms(2);

    // 2. Query command: [0x82, 0x00, 0x01, cmd_id]
    let q_w0 = 0x0001_0082u32 | ((cmd_id as u32) << 24);
    let (q_ok, q_irq, _) = transport.transfer_duplex(1 << 27, 4, 0, &[q_w0], &mut []);
    if !q_ok {
        return Err(LoaderError::TransportFailure {
            stage: "ap_query_cmd",
            irq_status: q_irq,
        });
    }
    transport.delay_ms(2);

    // 3. SPI Read: cmd 0x83, duplex length = 3 + rlen
    let duplex_len = (3 + rlen) as u32;
    let needed_words = ((duplex_len + 3) / 4) as usize;
    let rd_words = [SPI_READ_CMD as u32, 0, 0, 0];
    let (rx_ok, rx_irq, rx_cnt) = transport.transfer_duplex(
        3 << 27,
        duplex_len,
        duplex_len,
        &rd_words[..needed_words],
        &mut rx_words[..needed_words],
    );
    if !rx_ok || (rx_cnt as usize) < needed_words {
        return Err(LoaderError::TransportFailure {
            stage: "ap_read_cmd",
            irq_status: rx_irq,
        });
    }

    // Verify ACK at byte 1 of rx_words[0]
    let ack = (rx_words[0] >> 8) & 0xFF;
    if ack != 0xA3 {
        return Err(LoaderError::TransportFailure {
            stage: "ap_read_ack",
            irq_status: ack,
        });
    }

    Ok(())
}

/// Configure touch-report data length using Motorola firmware protocol.
///
/// NOTE: In the Motorola stock driver (ilitek_v3.c, ili_reset_ctrl), the controller
/// defaults to Demo Mode (43 payload bytes) on code reset; this command is NOT sent
/// during boot/upload, but is available for explicit runtime mode switching.
#[allow(dead_code)]
pub fn configure_touch_report_data_length<T: SpiTransport>(transport: &mut T) -> Result<(), LoaderError> {
    let cmd_words = [0xF002_0082u32, 0x0000_0000u32];
    let (ok, irq, _) = transport.transfer_duplex(1 << 27, 5, 0, &cmd_words, &mut []);
    if !ok {
        return Err(LoaderError::TransportFailure {
            stage: "configure_touch_report_data_length",
            irq_status: irq,
        });
    }
    transport.delay_ms(5);
    Ok(())
}

/// Read and validate core version, protocol version, and firmware version in AP mode.
///
/// Follows Motorola stock driver (ili_ic_get_* in ilitek_v3_ic.c):
/// 1. Core Version: expected 0x01040608 (1.4.6.8)
/// 2. Protocol Version: expected 0x05060000 (5.6.0)
/// 3. Firmware Version: expected 0x10000A00 (16.0.10.0)
pub fn read_and_validate_versions<T: SpiTransport>(transport: &mut T) -> Result<VersionReport, LoaderError> {
    let mut rx_buf = [0u32; 4];

    // 1. Core Version: pre-cmd 0xF6 0x24, query 0x24, read 6 bytes
    read_ap_register(transport, P5_X_GET_CORE_VERSION_NEW, 6, &mut rx_buf)?;
    let echo = (rx_buf[0] >> 24) & 0xFF;
    if echo != P5_X_GET_CORE_VERSION_NEW as u32 && echo != P5_X_GET_CORE_VERSION as u32 {
        return Err(LoaderError::CoreVersionMismatch {
            expected: EXPECTED_CORE_VERSION,
            actual: echo,
        });
    }
    let core_version = (((rx_buf[1] >> 0) & 0xFF) << 24)
        | (((rx_buf[1] >> 8) & 0xFF) << 16)
        | (((rx_buf[1] >> 16) & 0xFF) << 8)
        | ((rx_buf[1] >> 24) & 0xFF);
    if core_version != EXPECTED_CORE_VERSION {
        return Err(LoaderError::CoreVersionMismatch {
            expected: EXPECTED_CORE_VERSION,
            actual: core_version,
        });
    }

    // 2. Protocol Version: pre-cmd 0xF6 0x22, query 0x22, read 4 bytes
    read_ap_register(transport, P5_X_GET_PROTOCOL_VERSION, 4, &mut rx_buf)?;
    let echo = (rx_buf[0] >> 24) & 0xFF;
    if echo != P5_X_GET_PROTOCOL_VERSION as u32 {
        return Err(LoaderError::ProtocolVersionMismatch {
            expected: EXPECTED_PROTOCOL_VERSION,
            actual: echo,
        });
    }
    let p_maj = (rx_buf[1] >> 0) & 0xFF;
    let p_min = (rx_buf[1] >> 8) & 0xFF;
    let p_rev = (rx_buf[1] >> 16) & 0xFF;
    let protocol_version_raw = (p_maj << 16) | (p_min << 8) | p_rev;
    let protocol_version = (p_maj << 24) | (p_min << 16) | (p_rev << 8);
    if protocol_version_raw != 0x00050600 && protocol_version != EXPECTED_PROTOCOL_VERSION {
        return Err(LoaderError::ProtocolVersionMismatch {
            expected: EXPECTED_PROTOCOL_VERSION,
            actual: protocol_version,
        });
    }

    // 3. Firmware Version: pre-cmd 0xF6 0x21, query 0x21, read 9 bytes
    read_ap_register(transport, P5_X_GET_FW_VERSION, 9, &mut rx_buf)?;
    let echo = (rx_buf[0] >> 24) & 0xFF;
    if echo != P5_X_GET_FW_VERSION as u32 {
        return Err(LoaderError::FirmwareVersionMismatch {
            expected: EXPECTED_FW_VERSION,
            actual: echo,
        });
    }
    let firmware_version = (((rx_buf[1] >> 0) & 0xFF) << 24)
        | (((rx_buf[1] >> 8) & 0xFF) << 16)
        | (((rx_buf[1] >> 16) & 0xFF) << 8)
        | ((rx_buf[1] >> 24) & 0xFF);
    if firmware_version != EXPECTED_FW_VERSION {
        return Err(LoaderError::FirmwareVersionMismatch {
            expected: EXPECTED_FW_VERSION,
            actual: firmware_version,
        });
    }

    Ok(VersionReport {
        core_version,
        protocol_version: EXPECTED_PROTOCOL_VERSION,
        firmware_version,
    })
}

/// Production-ready, zero-allocation Ilitek IRAM Firmware Uploader.
pub struct IlitekIramLoader {
    stage: LoaderStage,
    total_bytes_uploaded: usize,
    bytes_uploaded_block1: usize,
    bytes_uploaded_block2: usize,
    bytes_uploaded_block3: usize,
    bytes_uploaded_block5: usize,
    report: IntegrityReport,
    version_report: VersionReport,
    ap_probe_report: ApProbeReport,
    code_reset_done: bool,
    ice_exit_done: bool,
    ice_wait_done: bool,
    ice_state: IceTelemetryState,
    controller_verified: bool,
    stage4_telem: Stage4Telemetry,
    stage4_duration_ms: u32,
}

impl IlitekIramLoader {
    /// Initialize a new loader instance in `Uninitialized` stage.
    pub const fn new() -> Self {
        Self {
            stage: LoaderStage::Uninitialized,
            total_bytes_uploaded: 0,
            bytes_uploaded_block1: 0,
            bytes_uploaded_block2: 0,
            bytes_uploaded_block3: 0,
            bytes_uploaded_block5: 0,
            report: IntegrityReport::empty(),
            version_report: VersionReport::empty(),
            ap_probe_report: ApProbeReport::empty(),
            code_reset_done: false,
            ice_exit_done: false,
            ice_wait_done: false,
            ice_state: IceTelemetryState::Init,
            controller_verified: false,
            stage4_telem: Stage4Telemetry::empty(),
            stage4_duration_ms: 0,
        }
    }

    #[inline]
    pub const fn stage4_duration_ms(&self) -> u32 {
        self.stage4_duration_ms
    }

    #[inline]
    pub const fn stage(&self) -> LoaderStage {
        self.stage
    }

    #[inline]
    pub const fn total_bytes_uploaded(&self) -> usize {
        self.total_bytes_uploaded
    }

    #[inline]
    pub const fn bytes_uploaded_block1(&self) -> usize {
        self.bytes_uploaded_block1
    }

    #[inline]
    pub const fn bytes_uploaded_block2(&self) -> usize {
        self.bytes_uploaded_block2
    }

    #[inline]
    pub const fn bytes_uploaded_block3(&self) -> usize {
        self.bytes_uploaded_block3
    }

    #[inline]
    pub const fn bytes_uploaded_block5(&self) -> usize {
        self.bytes_uploaded_block5
    }

    #[inline]
    pub const fn integrity_report(&self) -> IntegrityReport {
        self.report
    }

    #[inline]
    pub const fn version_report(&self) -> VersionReport {
        self.version_report
    }

    #[inline]
    pub const fn is_controller_verified(&self) -> bool {
        self.controller_verified
    }

    #[inline]
    pub const fn ap_probe_report(&self) -> ApProbeReport {
        self.ap_probe_report
    }

    #[inline]
    pub const fn is_code_reset_done(&self) -> bool {
        self.code_reset_done
    }

    #[inline]
    pub const fn is_ice_exit_done(&self) -> bool {
        self.ice_exit_done
    }

    #[inline]
    pub const fn is_ice_wait_done(&self) -> bool {
        self.ice_wait_done
    }

    #[inline]
    pub const fn ice_state(&self) -> IceTelemetryState {
        self.ice_state
    }

    #[inline]
    pub const fn ice_stage_name(&self) -> [u8; 9] {
        self.ice_state.as_bytes()
    }

    #[inline]
    #[allow(dead_code)]
    pub const fn stage4_telemetry(&self) -> &Stage4Telemetry {
        &self.stage4_telem
    }

    /// Validate the local firmware image container across AP, DATA, and TUNING regions.
    ///
    /// Requires zero heap allocation and verifies local checksums before touching hardware.
    pub fn validate_local_image<'a>(
        &mut self,
        image: &IlitekFirmwareImage<'a>,
    ) -> Result<IntegrityReport, LoaderError> {
        // 1. Verify AP CRC (Block 1: 0x000000, 81,920 bytes, calculation len 0x13FFC)
        let b1_desc = image.block_desc(0).ok_or(LoaderError::BlockOutOfBounds(0))?;
        let b1_data = image.block_payload(&b1_desc).ok_or(LoaderError::BlockOutOfBounds(0))?;
        let ap_crc = verify_ap_firmware_crc(b1_data)
            .map_err(|e| match e {
                CrcError::ChecksumMismatch { expected, computed } => {
                    LoaderError::LocalApCrcMismatch { expected, computed }
                }
                _ => LoaderError::ImageValidationFailed(FirmwareValidationError::ContainerTooSmall),
            })?;

        if ap_crc != EXPECTED_AP_CRC {
            return Err(LoaderError::LocalApCrcMismatch {
                expected: EXPECTED_AP_CRC,
                computed: ap_crc,
            });
        }

        // 2. Verify DATA CRC (Block 2: 0x01D000, 8,192 bytes, calculation len 0x1FFC)
        let b2_desc = image.block_desc(1).ok_or(LoaderError::BlockOutOfBounds(1))?;
        let b2_data = image.block_payload(&b2_desc).ok_or(LoaderError::BlockOutOfBounds(1))?;
        let data_crc = verify_data_firmware_crc(b2_data)
            .map_err(|e| match e {
                CrcError::ChecksumMismatch { expected, computed } => {
                    LoaderError::LocalDataCrcMismatch { expected, computed }
                }
                _ => LoaderError::ImageValidationFailed(FirmwareValidationError::ContainerTooSmall),
            })?;

        if data_crc != EXPECTED_DATA_CRC {
            return Err(LoaderError::LocalDataCrcMismatch {
                expected: EXPECTED_DATA_CRC,
                computed: data_crc,
            });
        }

        // 3. Verify TUNING CRC (Block 3: 0x01F000, 512 bytes, calculation len 0x1FC)
        let b3_desc = image.block_desc(2).ok_or(LoaderError::BlockOutOfBounds(2))?;
        let b3_data = image.block_payload(&b3_desc).ok_or(LoaderError::BlockOutOfBounds(2))?;
        let tuning_crc = verify_tuning_firmware_crc(b3_data)
            .map_err(|e| match e {
                CrcError::ChecksumMismatch { expected, computed } => {
                    LoaderError::LocalTuningCrcMismatch { expected, computed }
                }
                _ => LoaderError::ImageValidationFailed(FirmwareValidationError::ContainerTooSmall),
            })?;

        if tuning_crc != EXPECTED_TUNING_CRC {
            return Err(LoaderError::LocalTuningCrcMismatch {
                expected: EXPECTED_TUNING_CRC,
                computed: tuning_crc,
            });
        }

        self.report.local_ap_crc = ap_crc;
        self.report.local_data_crc = data_crc;
        self.report.local_tuning_crc = tuning_crc;
        self.stage = LoaderStage::ImageValidated;
        Ok(self.report)
    }

    /// Upload all four firmware blocks into the touch controller's IRAM.
    ///
    /// Respects compile-time and runtime physical upload safety policy.
    /// In non-test kernel builds without the `hardware_touch_upload` feature,
    /// it unconditionally returns `LoaderStage::UploadDisabledBySafetyPolicy`
    /// without sending any SPI data to the hardware bus.
    pub fn upload_firmware<'a, T: SpiTransport>(
        &mut self,
        transport: &mut T,
        image: &IlitekFirmwareImage<'a>,
        allow_upload: bool,
    ) -> Result<LoaderStage, LoaderError> {
        // Step 1: Complete local image validation first
        self.validate_local_image(image)?;

        // Step 2: Compile-time safety policy gate
        // In kernel builds without `hardware_touch_upload`, physical upload is unconditionally disabled.
        #[cfg(not(feature = "hardware_touch_upload"))]
        if !cfg!(test) || !allow_upload {
            self.stage = LoaderStage::UploadDisabledBySafetyPolicy;
            return Ok(self.stage);
        }

        #[cfg(feature = "hardware_touch_upload")]
        if !allow_upload {
            self.stage = LoaderStage::UploadDisabledBySafetyPolicy;
            return Ok(self.stage);
        }

        // Step 3: Stream each of the base blocks (Blocks 1, 2, 3) to exact target addresses.
        // In the stock Motorola driver (ilitek_tddi_fw_iram_upgrade), only the base image (Blocks 1, 2, 3:
        // AP 0x000000..0x013FFF, DATA 0x01D000..0x01EFFF, TUNING 0x01F000..0x01F1FF, total 90,624 bytes)
        // is downloaded to IRAM during normal boot. Block 5 (0x014000..0x01CFFF) is Gesture/MP code
        // and must NOT be written during normal boot upload as it physically aliases and overwrites AP IRAM!
        self.total_bytes_uploaded = 0;
        self.bytes_uploaded_block1 = 0;
        self.bytes_uploaded_block2 = 0;
        self.bytes_uploaded_block3 = 0;
        self.bytes_uploaded_block5 = 0;
        let num_blocks = image.num_base_blocks();
        let target_total_bytes = image.base_payload_len();

        for block_idx in 0..num_blocks {
            let desc = image.block_desc(block_idx).ok_or(LoaderError::BlockOutOfBounds(block_idx))?;
            if !desc.is_valid_address_range() {
                return Err(LoaderError::InvalidAddressRange(desc.target_addr));
            }

            let payload = image.block_payload(&desc).ok_or(LoaderError::BlockOutOfBounds(block_idx))?;
            let block_len = desc.length as usize;
            let mut offset = 0;

            while offset < block_len {
                let chunk_len = core::cmp::min(IRAM_CHUNK_PAYLOAD_SIZE, block_len - offset);
                let target_addr = desc.target_addr + (offset as u32);
                let chunk_slice = &payload[offset..offset + chunk_len];

                let (wire_len, word_cnt, words) = pack_ice_write_chunk(target_addr, chunk_slice);
                let (ok, irq, _) = transport.transfer_duplex(
                    1 << 27,
                    wire_len as u32,
                    0,
                    &words[..word_cnt],
                    &mut [],
                );

                if !ok {
                    let err = LoaderError::TransportFailure {
                        stage: "iram_chunk_write",
                        irq_status: irq,
                    };
                    return Err(err);
                }

                offset += chunk_len;
                self.total_bytes_uploaded += chunk_len;
                match desc.block_id {
                    1 => self.bytes_uploaded_block1 += chunk_len,
                    2 => self.bytes_uploaded_block2 += chunk_len,
                    3 => self.bytes_uploaded_block3 += chunk_len,
                    5 => self.bytes_uploaded_block5 += chunk_len,
                    _ => {}
                }

                self.stage = LoaderStage::UploadingBlock {
                    block_idx,
                    block_id: desc.block_id,
                    target_addr,
                    bytes_uploaded: self.total_bytes_uploaded,
                    total_bytes: target_total_bytes,
                };
            }
        }

        // Step 4: Verify controller-side firmware integrity
        self.stage = LoaderStage::IntegrityVerifying;
        let t_stage4_start = transport.get_ticks();

        // Populate Stage 4 expected checksums
        self.stage4_telem.ap_trailer.expected_crc = self.report.local_ap_crc;
        self.stage4_telem.data_trailer.expected_crc = self.report.local_data_crc;
        self.stage4_telem.tuning_trailer.expected_crc = self.report.local_tuning_crc;
        self.stage4_telem.ap_readback.expected_crc = self.report.local_ap_crc;
        self.stage4_telem.data_readback.expected_crc = self.report.local_data_crc;
        self.stage4_telem.tuning_readback.expected_crc = self.report.local_tuning_crc;

        let mut first_trailer_err: Option<LoaderError> = None;

        // 4A: Check controller-reported stored CRC trailers (Method A)
        // Check AP trailer at 0x013FFC
        match ice_read_trailer_crc(transport, AP_STORED_CRC_ADDR, self.report.local_ap_crc) {
            Ok(res) => {
                self.stage4_telem.ap_trailer.actual_crc = res.decoded_val;
                self.stage4_telem.ap_trailer.raw_val = res.raw_val;
                self.stage4_telem.ap_trailer.bytes_processed = 4;
                self.stage4_telem.ap_trailer.transport_ok = true;
                self.stage4_telem.ap_trailer.completed = res.matched;
                self.report.controller_stored_ap_crc = res.decoded_val;
                if !res.matched {
                    self.stage4_telem.ap_trailer.first_failing_addr = AP_STORED_CRC_ADDR;
                    if first_trailer_err.is_none() {
                        self.stage4_telem.first_failing_addr = AP_STORED_CRC_ADDR;
                        self.stage4_telem.first_failing_expected = self.report.local_ap_crc;
                        self.stage4_telem.first_failing_actual = res.decoded_val;
                        self.stage4_telem.first_fail_op = 1;
                        first_trailer_err = Some(LoaderError::ControllerTrailerMismatch {
                            addr: AP_STORED_CRC_ADDR,
                            expected: self.report.local_ap_crc,
                            actual: res.decoded_val,
                        });
                    }
                }
            }
            Err(e) => {
                self.stage4_telem.ap_trailer.transport_ok = false;
                if first_trailer_err.is_none() {
                    self.stage4_telem.first_failing_addr = AP_STORED_CRC_ADDR;
                    self.stage4_telem.first_fail_op = 1;
                    first_trailer_err = Some(e);
                }
            }
        }

        // Check DATA trailer at 0x01EFFC
        match ice_read_trailer_crc(transport, DATA_STORED_CRC_ADDR, self.report.local_data_crc) {
            Ok(res) => {
                self.stage4_telem.data_trailer.actual_crc = res.decoded_val;
                self.stage4_telem.data_trailer.raw_val = res.raw_val;
                self.stage4_telem.data_trailer.bytes_processed = 4;
                self.stage4_telem.data_trailer.transport_ok = true;
                self.stage4_telem.data_trailer.completed = res.matched;
                self.report.controller_stored_data_crc = res.decoded_val;
                if !res.matched {
                    self.stage4_telem.data_trailer.first_failing_addr = DATA_STORED_CRC_ADDR;
                    if first_trailer_err.is_none() {
                        self.stage4_telem.first_failing_addr = DATA_STORED_CRC_ADDR;
                        self.stage4_telem.first_failing_expected = self.report.local_data_crc;
                        self.stage4_telem.first_failing_actual = res.decoded_val;
                        self.stage4_telem.first_fail_op = 2;
                        first_trailer_err = Some(LoaderError::ControllerTrailerMismatch {
                            addr: DATA_STORED_CRC_ADDR,
                            expected: self.report.local_data_crc,
                            actual: res.decoded_val,
                        });
                    }
                }
            }
            Err(e) => {
                self.stage4_telem.data_trailer.transport_ok = false;
                if first_trailer_err.is_none() {
                    self.stage4_telem.first_failing_addr = DATA_STORED_CRC_ADDR;
                    self.stage4_telem.first_fail_op = 2;
                    first_trailer_err = Some(e);
                }
            }
        }

        // Check TUNING trailer at 0x01F1FC
        match ice_read_trailer_crc(transport, TUNING_STORED_CRC_ADDR, self.report.local_tuning_crc) {
            Ok(res) => {
                self.stage4_telem.tuning_trailer.actual_crc = res.decoded_val;
                self.stage4_telem.tuning_trailer.raw_val = res.raw_val;
                self.stage4_telem.tuning_trailer.bytes_processed = 4;
                self.stage4_telem.tuning_trailer.transport_ok = true;
                self.stage4_telem.tuning_trailer.completed = res.matched;
                self.report.controller_stored_tuning_crc = res.decoded_val;
                if !res.matched {
                    self.stage4_telem.tuning_trailer.first_failing_addr = TUNING_STORED_CRC_ADDR;
                    if first_trailer_err.is_none() {
                        self.stage4_telem.first_failing_addr = TUNING_STORED_CRC_ADDR;
                        self.stage4_telem.first_failing_expected = self.report.local_tuning_crc;
                        self.stage4_telem.first_failing_actual = res.decoded_val;
                        self.stage4_telem.first_fail_op = 3;
                        first_trailer_err = Some(LoaderError::ControllerTrailerMismatch {
                            addr: TUNING_STORED_CRC_ADDR,
                            expected: self.report.local_tuning_crc,
                            actual: res.decoded_val,
                        });
                    }
                }
            }
            Err(e) => {
                self.stage4_telem.tuning_trailer.transport_ok = false;
                if first_trailer_err.is_none() {
                    self.stage4_telem.first_failing_addr = TUNING_STORED_CRC_ADDR;
                    self.stage4_telem.first_fail_op = 3;
                    first_trailer_err = Some(e);
                }
            }
        }

        if let Some(err) = first_trailer_err {
            return Err(err);
        }

        // 4B: Independently calculate CRC over readback IRAM payload contents (Method B)
        // Verify TUNING region (0x01F000, 0x1FC bytes)
        match calculate_iram_readback_crc(
            transport,
            TUNING_PAYLOAD_BASE_ADDR,
            TUNING_CALCULATION_LEN,
        ) {
            Ok(computed) => {
                self.stage4_telem.tuning_readback.actual_crc = computed;
                self.stage4_telem.tuning_readback.bytes_processed = TUNING_CALCULATION_LEN;
                self.stage4_telem.tuning_readback.transport_ok = true;
                let matched = computed == self.report.local_tuning_crc;
                self.stage4_telem.tuning_readback.completed = matched;
                self.report.iram_readback_tuning_crc = computed;
                if !matched {
                    self.stage4_telem.first_failing_addr = TUNING_PAYLOAD_BASE_ADDR;
                    self.stage4_telem.first_failing_expected = self.report.local_tuning_crc;
                    self.stage4_telem.first_failing_actual = computed;
                    self.stage4_telem.first_fail_op = 4;
                    return Err(LoaderError::IramReadbackCrcMismatch {
                        region: "TUNING",
                        expected: self.report.local_tuning_crc,
                        computed,
                    });
                }
            }
            Err(e) => {
                self.stage4_telem.tuning_readback.transport_ok = false;
                self.stage4_telem.first_failing_addr = TUNING_PAYLOAD_BASE_ADDR;
                self.stage4_telem.first_fail_op = 4;
                return Err(e);
            }
        }

        // Verify DATA region (0x01D000, 0x1FFC bytes)
        match calculate_iram_readback_crc(
            transport,
            DATA_PAYLOAD_BASE_ADDR,
            DATA_CALCULATION_LEN,
        ) {
            Ok(computed) => {
                self.stage4_telem.data_readback.actual_crc = computed;
                self.stage4_telem.data_readback.bytes_processed = DATA_CALCULATION_LEN;
                self.stage4_telem.data_readback.transport_ok = true;
                let matched = computed == self.report.local_data_crc;
                self.stage4_telem.data_readback.completed = matched;
                self.report.iram_readback_data_crc = computed;
                if !matched {
                    self.stage4_telem.first_failing_addr = DATA_PAYLOAD_BASE_ADDR;
                    self.stage4_telem.first_failing_expected = self.report.local_data_crc;
                    self.stage4_telem.first_failing_actual = computed;
                    self.stage4_telem.first_fail_op = 5;
                    return Err(LoaderError::IramReadbackCrcMismatch {
                        region: "DATA",
                        expected: self.report.local_data_crc,
                        computed,
                    });
                }
            }
            Err(e) => {
                self.stage4_telem.data_readback.transport_ok = false;
                self.stage4_telem.first_failing_addr = DATA_PAYLOAD_BASE_ADDR;
                self.stage4_telem.first_fail_op = 5;
                return Err(e);
            }
        }

        // Verify AP region (0x000000, 0x13FFC bytes)
        match calculate_iram_readback_crc(
            transport,
            AP_PAYLOAD_BASE_ADDR,
            AP_CALCULATION_LEN,
        ) {
            Ok(computed) => {
                self.stage4_telem.ap_readback.actual_crc = computed;
                self.stage4_telem.ap_readback.bytes_processed = AP_CALCULATION_LEN;
                self.stage4_telem.ap_readback.transport_ok = true;
                let matched = computed == self.report.local_ap_crc;
                self.stage4_telem.ap_readback.completed = matched;
                self.report.iram_readback_ap_crc = computed;
                if !matched {
                    self.stage4_telem.first_failing_addr = AP_PAYLOAD_BASE_ADDR;
                    self.stage4_telem.first_failing_expected = self.report.local_ap_crc;
                    self.stage4_telem.first_failing_actual = computed;
                    self.stage4_telem.first_fail_op = 6;
                    return Err(LoaderError::IramReadbackCrcMismatch {
                        region: "AP",
                        expected: self.report.local_ap_crc,
                        computed,
                    });
                }
            }
            Err(e) => {
                self.stage4_telem.ap_readback.transport_ok = false;
                self.stage4_telem.first_failing_addr = AP_PAYLOAD_BASE_ADDR;
                self.stage4_telem.first_fail_op = 6;
                return Err(e);
            }
        }

        let t_stage4_end = transport.get_ticks();
        if t_stage4_start > 0 && t_stage4_end >= t_stage4_start {
            self.stage4_duration_ms = ((t_stage4_end - t_stage4_start) / 19_200) as u32;
        }

        self.controller_verified = true;
        self.stage = LoaderStage::IntegrityVerified;

        // Step 5: Execute Code Reset (0xAE to 0x40040)
        self.stage = LoaderStage::CodeResetting;
        execute_code_reset(transport)?;
        self.code_reset_done = true;

        // Step 6: Exit ICE Mode (cmd_close: 0x1B, 0x62, 0x10, 0x18)
        self.ice_state = IceTelemetryState::Tx;
        if let Err(e) = exit_ice_mode(transport) {
            self.ice_state = IceTelemetryState::ExitFail;
            return Err(e);
        }
        self.ice_exit_done = true;
        self.ice_wait_done = true;
        self.ice_state = IceTelemetryState::ExitOk;
        self.stage = LoaderStage::IceExited;

        // Step 7: Probe AP Protocol
        let probe = probe_ap_protocol(transport);
        self.ap_probe_report = probe;
        if !probe.ack_ok {
            return Err(LoaderError::ControllerNotReadyInApMode);
        }

        // Step 8: Read and validate Core, Protocol, and Firmware versions
        self.stage = LoaderStage::VersionsVerifying;
        let versions = read_and_validate_versions(transport)?;
        self.version_report = versions;

        // Step 9: Verify controller AP Mode responsiveness
        self.stage = LoaderStage::ApModeVerifying;
        let ap_ready = verify_ap_mode_readiness(transport)?;
        if !ap_ready {
            return Err(LoaderError::ControllerNotReadyInApMode);
        }

        self.stage = LoaderStage::ReadyInApMode;
        Ok(self.stage)
    }
}

//! Qualcomm SM7150 / Moto G60 (`hanoip`) Peripheral Protocol & Hardware Matrix Contracts (`SP-80..109`)
//!
//! Pure hardware-independent protocol codecs, alignment guards, thermal hysteresis state
//! machines, non-TCB firmware-blob verification contracts (§14.3), and authoritative
//! Hardware Compatibility Matrix ground truth (`docs/architecture/hardware-compatibility-matrix.md`
//! paired with `tools/hanoip_assets/hanoip.dts`).
//!
//! HONESTY CONTRACT (`Rule N-02`, `Rule N-06`, `Rule N-13`):
//! - Zero physical MMIO accesses occur in this module.
//! - Zero hardcoded/fake telemetry values or mock "PASS" hardware drivers exist here.
//! - All unimplemented `SP-80..95` peripherals strictly report `UnavailableNoDriver`.
//! - UFS storage strictly reports `ReadOnlyGuarded` per `INV-UFS-JRN-003`.

/// Authoritative availability states matching `MATRIX-HW-001` (`hardware-compatibility-matrix.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubsystemAvailability {
    WorksRamBoot,
    WorksSingleCore,
    WorksCpuSw,
    WorksFrozenBaseline,
    PartialSerialDisabled,
    ReadOnlyGuarded,
    UnavailableNoDriver,
    OutOfScopeRuleN01,
}

impl SubsystemAvailability {
    pub const fn as_label(self) -> &'static str {
        match self {
            Self::WorksRamBoot => "WORKS (RAM BOOT)",
            Self::WorksSingleCore => "WORKS (CORE 0)",
            Self::WorksCpuSw => "WORKS (CPU SW)",
            Self::WorksFrozenBaseline => "WORKS (FROZEN BASELINE)",
            Self::PartialSerialDisabled => "PARTIAL / DISABLED",
            Self::ReadOnlyGuarded => "PARTIAL (READ-ONLY GUARD)",
            Self::UnavailableNoDriver => "UNAVAILABLE",
            Self::OutOfScopeRuleN01 => "OUT-OF-SCOPE (RULE N-01)",
        }
    }

    pub const fn is_operational(self) -> bool {
        matches!(
            self,
            Self::WorksRamBoot | Self::WorksSingleCore | Self::WorksCpuSw | Self::WorksFrozenBaseline
        )
    }
}

/// All 16 subsystems tracked in `MATRIX-HW-001`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HanoipSubsystemId {
    BootChain,
    CpuMmu,
    InterruptsTimer,
    SystemDram,
    ApcsWatchdog,
    DisplayPanel,
    Touchscreen,
    SideButtons,
    SerialUart,
    UfsStorage,
    PmicSpmi,
    ThermalTsens,
    UsbDwc3,
    WifiBtWcn3990,
    AudioSensorsCamera,
    HexagonDsp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HanoipSubsystemEntry {
    pub id: HanoipSubsystemId,
    pub sprint_range: &'static str,
    pub dts_node: &'static str,
    pub phys_base: u64,
    pub availability: SubsystemAvailability,
}

/// Real SM7150 / `hanoip.dts` physical base addresses reconciled against `tools/hanoip_assets/hanoip.dts`.
pub const HANOIP_SPMI_ARB_BASE: u64 = 0x0C44_0000; // qcom,spmi@c440000 (chnls @ 0x0C60_0000)
pub const HANOIP_TSENS0_SROT_BASE: u64 = 0x0C22_2000; // tsens@c222000 (TM @ 0x0C26_3000)
pub const HANOIP_TSENS1_SROT_BASE: u64 = 0x0C22_3000; // tsens@c223000 (TM @ 0x0C26_5000)
pub const HANOIP_SSUSB_DWC3_BASE: u64 = 0x0A60_0000; // ssusb@a600000 / dwc3@a600000
pub const HANOIP_QUSB2_PHY_BASE: u64 = 0x088E_2000; // qusb@88e2000
pub const HANOIP_ICNSS_WLAN_BASE: u64 = 0x1880_0000; // qcom,icnss@18800000
pub const HANOIP_LPASS_BASE: u64 = 0x6240_0000; // qcom,lpass@62400000

/// Canonical `MATRIX-HW-001` ground-truth table (16 entries).
pub const HANOIP_HARDWARE_MATRIX: [HanoipSubsystemEntry; 16] = [
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::BootChain,
        sprint_range: "SP-72",
        dts_node: "fastboot/abl",
        phys_base: 0,
        availability: SubsystemAvailability::WorksRamBoot,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::CpuMmu,
        sprint_range: "SP-10..11/73",
        dts_node: "cpus/kryo470",
        phys_base: 0,
        availability: SubsystemAvailability::WorksSingleCore,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::InterruptsTimer,
        sprint_range: "SP-71/73",
        dts_node: "interrupt-controller@17a00000",
        phys_base: 0x17A0_0000,
        availability: SubsystemAvailability::WorksSingleCore,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::SystemDram,
        sprint_range: "SP-70B",
        dts_node: "memory",
        phys_base: 0x8000_0000,
        availability: SubsystemAvailability::WorksSingleCore,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::ApcsWatchdog,
        sprint_range: "SP-73",
        dts_node: "watchdog@17c10000",
        phys_base: 0x17C1_0000,
        availability: SubsystemAvailability::WorksSingleCore,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::DisplayPanel,
        sprint_range: "SP-76..77",
        dts_node: "mdss_mdp@ae00000",
        phys_base: 0x0AE0_0000,
        availability: SubsystemAvailability::WorksCpuSw,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::Touchscreen,
        sprint_range: "SP-78..79",
        dts_node: "spi@0x890000/ili7807s",
        phys_base: 0x0089_0000,
        availability: SubsystemAvailability::WorksFrozenBaseline,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::SideButtons,
        sprint_range: "SP-79/UX-05",
        dts_node: "gpio-keys/k58",
        phys_base: 0x0390_0000,
        availability: SubsystemAvailability::WorksSingleCore,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::SerialUart,
        sprint_range: "SP-73",
        dts_node: "uart@88c000/a88000",
        phys_base: 0x0088_C000,
        availability: SubsystemAvailability::PartialSerialDisabled,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::UfsStorage,
        sprint_range: "SP-74..75",
        dts_node: "ufshc@1d84000",
        phys_base: 0x01D8_4000,
        availability: SubsystemAvailability::ReadOnlyGuarded,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::PmicSpmi,
        sprint_range: "SP-80..81",
        dts_node: "qcom,spmi@c440000",
        phys_base: HANOIP_SPMI_ARB_BASE,
        availability: SubsystemAvailability::UnavailableNoDriver,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::ThermalTsens,
        sprint_range: "SP-82",
        dts_node: "tsens@c222000",
        phys_base: HANOIP_TSENS0_SROT_BASE,
        availability: SubsystemAvailability::UnavailableNoDriver,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::UsbDwc3,
        sprint_range: "SP-84..85",
        dts_node: "ssusb@a600000/dwc3@a600000",
        phys_base: HANOIP_SSUSB_DWC3_BASE,
        availability: SubsystemAvailability::UnavailableNoDriver,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::WifiBtWcn3990,
        sprint_range: "SP-86..88",
        dts_node: "qcom,icnss@18800000",
        phys_base: HANOIP_ICNSS_WLAN_BASE,
        availability: SubsystemAvailability::UnavailableNoDriver,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::AudioSensorsCamera,
        sprint_range: "SP-89..95",
        dts_node: "qcom,lpass@62400000",
        phys_base: HANOIP_LPASS_BASE,
        availability: SubsystemAvailability::UnavailableNoDriver,
    },
    HanoipSubsystemEntry {
        id: HanoipSubsystemId::HexagonDsp,
        sprint_range: "OUT-OF-SCOPE",
        dts_node: "qcom,cdsp",
        phys_base: 0,
        availability: SubsystemAvailability::OutOfScopeRuleN01,
    },
];

pub fn lookup_subsystem(id: HanoipSubsystemId) -> HanoipSubsystemEntry {
    let mut i = 0;
    while i < HANOIP_HARDWARE_MATRIX.len() {
        if HANOIP_HARDWARE_MATRIX[i].id == id {
            return HANOIP_HARDWARE_MATRIX[i];
        }
        i += 1;
    }
    HANOIP_HARDWARE_MATRIX[0]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubsystemCodecError {
    InvalidSpmiSlaveId,
    InvalidPayloadLength,
    UnalignedRingAddress,
    InvalidRingSize,
    InvalidThermalSample,
    OutOfRangeVoltageMv,
    FirmwarePolicyViolation,
    NonMonotonicTimestamp,
}

// ---------------------------------------------------------------------------
// SP-80 / SP-81: SPMI 20-bit Addressing & Li-Ion Battery Safe Operating Bounds
// ---------------------------------------------------------------------------

/// Packs a 4-bit SPMI Slave ID (`0..=15`), 8-bit peripheral ID, and 8-bit register offset
/// into the canonical 20-bit SPMI address (`sid << 16 | pid << 8 | reg`).
pub const fn encode_spmi_addr20(sid: u8, pid: u8, reg: u8) -> Result<u32, SubsystemCodecError> {
    if sid >= 16 {
        return Err(SubsystemCodecError::InvalidSpmiSlaveId);
    }
    Ok(((sid as u32) << 16) | ((pid as u32) << 8) | (reg as u32))
}

pub const fn decode_spmi_addr20(addr20: u32) -> (u8, u8, u8) {
    let sid = ((addr20 >> 16) & 0x0F) as u8;
    let pid = ((addr20 >> 8) & 0xFF) as u8;
    let reg = (addr20 & 0xFF) as u8;
    (sid, pid, reg)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatterySafetyVerdict {
    Nominal,
    UndervoltageCutoff,
    OvervoltageFault,
    ThermalChargeInhibit,
}

/// Validates integer Li-Ion battery bounds (`2800..=4450 mV`, `0..=450 deci-C`).
pub const fn evaluate_battery_safety(voltage_mv: u32, temp_deci_c: i32) -> BatterySafetyVerdict {
    if voltage_mv < 2800 {
        return BatterySafetyVerdict::UndervoltageCutoff;
    }
    if voltage_mv > 4450 {
        return BatterySafetyVerdict::OvervoltageFault;
    }
    if temp_deci_c < 0 || temp_deci_c > 450 {
        return BatterySafetyVerdict::ThermalChargeInhibit;
    }
    BatterySafetyVerdict::Nominal
}

// ---------------------------------------------------------------------------
// SP-82: TSENS Status Decoding & Thermal Hysteresis Governor State Machine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalZoneState {
    Nominal,
    ThrottleStep1,
    CriticalCutoff,
}

/// Decodes a 32-bit TSENS status register where bit 21 indicates VALID and bits `[11:0]`
/// hold signed 12-bit deci-Celsius temperature. Returns `Err` if VALID bit is unset.
pub const fn decode_tsens_deci_c(reg_val: u32) -> Result<i32, SubsystemCodecError> {
    const VALID_BIT: u32 = 1 << 21;
    if (reg_val & VALID_BIT) == 0 {
        return Err(SubsystemCodecError::InvalidThermalSample);
    }
    let raw12 = (reg_val & 0x0FFF) as i32;
    let signed = if (raw12 & 0x0800) != 0 {
        raw12 | !0x0FFF
    } else {
        raw12
    };
    if signed < -400 || signed > 1500 {
        return Err(SubsystemCodecError::InvalidThermalSample);
    }
    Ok(signed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThermalGovernorPolicy {
    pub throttle_enter_deci_c: i32,
    pub throttle_exit_deci_c: i32,
    pub critical_cutoff_deci_c: i32,
    pub state: ThermalZoneState,
}

impl ThermalGovernorPolicy {
    pub const fn new_conservative() -> Self {
        Self {
            throttle_enter_deci_c: 400,  // 40.0 C
            throttle_exit_deci_c: 380,   // 38.0 C hysteresis band
            critical_cutoff_deci_c: 450, // 45.0 C hard cutoff
            state: ThermalZoneState::Nominal,
        }
    }

    pub fn step(&mut self, temp_deci_c: i32) -> ThermalZoneState {
        if temp_deci_c >= self.critical_cutoff_deci_c {
            self.state = ThermalZoneState::CriticalCutoff;
            return self.state;
        }
        match self.state {
            ThermalZoneState::Nominal => {
                if temp_deci_c >= self.throttle_enter_deci_c {
                    self.state = ThermalZoneState::ThrottleStep1;
                }
            }
            ThermalZoneState::ThrottleStep1 | ThermalZoneState::CriticalCutoff => {
                if temp_deci_c <= self.throttle_exit_deci_c {
                    self.state = ThermalZoneState::Nominal;
                } else {
                    self.state = ThermalZoneState::ThrottleStep1;
                }
            }
        }
        self.state
    }
}

// ---------------------------------------------------------------------------
// SP-84 / SP-85: Synopsys DWC3 Event Buffer (GEVNT) Cursor Bounds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dwc3EventRingCursor {
    pub phys_base: u64,
    pub size_bytes: usize,
    pub head_offset: usize,
}

impl Dwc3EventRingCursor {
    pub fn new(phys_base: u64, size_bytes: usize) -> Result<Self, SubsystemCodecError> {
        if phys_base == 0 || (phys_base & 0x0FFF) != 0 {
            return Err(SubsystemCodecError::UnalignedRingAddress);
        }
        if size_bytes < 64 || !size_bytes.is_power_of_two() || (size_bytes & 0x3) != 0 {
            return Err(SubsystemCodecError::InvalidRingSize);
        }
        Ok(Self {
            phys_base,
            size_bytes,
            head_offset: 0,
        })
    }

    /// Returns `(next_offset, is_device_event)` for a 4-byte GEVNT event word.
    pub fn consume_event_word(&mut self, raw_event: u32) -> (usize, bool) {
        let is_device_event = (raw_event & 0x1) != 0;
        self.head_offset = (self.head_offset + 4) & (self.size_bytes - 1);
        (self.head_offset, is_device_event)
    }
}

// ---------------------------------------------------------------------------
// SP-86..88: §14.3 / Rule N-01 Non-TCB Radio Firmware Policy Gate
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalFirmwareDescriptor {
    pub image_bytes: usize,
    pub sha256: [u8; 32],
    pub executes_in_tcb: bool,
    pub sandbox_isolated: bool,
}

impl ExternalFirmwareDescriptor {
    pub const MAX_FIRMWARE_BYTES: usize = 2 * 1024 * 1024;

    /// Enforces Development Bible §14.3 + Rule N-01:
    /// closed radio firmware must NEVER execute in TCB, must run sandbox-isolated,
    /// must carry a non-zero SHA-256 digest, and must stay bounded.
    pub fn validate_non_tcb_policy(&self) -> Result<(), SubsystemCodecError> {
        if self.executes_in_tcb || !self.sandbox_isolated {
            return Err(SubsystemCodecError::FirmwarePolicyViolation);
        }
        if self.image_bytes == 0 || self.image_bytes > Self::MAX_FIRMWARE_BYTES {
            return Err(SubsystemCodecError::FirmwarePolicyViolation);
        }
        let non_zero_digest = self.sha256.iter().any(|&b| b != 0);
        if !non_zero_digest {
            return Err(SubsystemCodecError::FirmwarePolicyViolation);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// SP-89..95: Audio PCM Period Math & Sensor Monotonic Timestamp Validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PcmRingGeometry {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub bytes_per_sample: u16,
    pub period_frames: usize,
    pub period_count: usize,
}

impl PcmRingGeometry {
    pub const fn frame_bytes(&self) -> usize {
        (self.channels as usize) * (self.bytes_per_sample as usize)
    }

    pub const fn period_bytes(&self) -> usize {
        self.period_frames * self.frame_bytes()
    }

    pub const fn total_ring_bytes(&self) -> usize {
        self.period_bytes() * self.period_count
    }

    pub const fn is_valid_audio_ring(&self) -> bool {
        self.sample_rate_hz >= 8_000
            && self.sample_rate_hz <= 192_000
            && self.channels >= 1
            && self.channels <= 8
            && (self.bytes_per_sample == 2 || self.bytes_per_sample == 4)
            && self.period_frames >= 64
            && self.period_count >= 2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SensorTimestampGuard {
    last_ns: u64,
}

impl SensorTimestampGuard {
    pub const fn new() -> Self {
        Self { last_ns: 0 }
    }

    pub fn check_and_advance(&mut self, ts_ns: u64) -> Result<(), SubsystemCodecError> {
        if ts_ns == 0 || ts_ns <= self.last_ns {
            return Err(SubsystemCodecError::NonMonotonicTimestamp);
        }
        self.last_ns = ts_ns;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hardware_matrix_honesty_contract() {
        assert_eq!(HANOIP_HARDWARE_MATRIX.len(), 16);
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::PmicSpmi).availability,
            SubsystemAvailability::UnavailableNoDriver
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::ThermalTsens).availability,
            SubsystemAvailability::UnavailableNoDriver
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::UsbDwc3).availability,
            SubsystemAvailability::UnavailableNoDriver
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::WifiBtWcn3990).availability,
            SubsystemAvailability::UnavailableNoDriver
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::AudioSensorsCamera).availability,
            SubsystemAvailability::UnavailableNoDriver
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::UfsStorage).availability,
            SubsystemAvailability::ReadOnlyGuarded
        );
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::HexagonDsp).availability,
            SubsystemAvailability::OutOfScopeRuleN01
        );
        assert!(!lookup_subsystem(HanoipSubsystemId::PmicSpmi).availability.is_operational());
        assert_eq!(
            lookup_subsystem(HanoipSubsystemId::PmicSpmi).availability.as_label(),
            "UNAVAILABLE"
        );
        // Verify reconciled DTS physical bases
        assert_eq!(lookup_subsystem(HanoipSubsystemId::PmicSpmi).phys_base, 0x0C44_0000);
        assert_eq!(lookup_subsystem(HanoipSubsystemId::ThermalTsens).phys_base, 0x0C22_2000);
        assert_eq!(lookup_subsystem(HanoipSubsystemId::UsbDwc3).phys_base, 0x0A60_0000);
        assert_eq!(lookup_subsystem(HanoipSubsystemId::WifiBtWcn3990).phys_base, 0x1880_0000);
    }

    #[test]
    fn test_sp80_spmi_address_and_sp81_battery_bounds() {
        let addr = encode_spmi_addr20(2, 0x31, 0x05).expect("valid sid");
        assert_eq!(addr, 0x0002_3105);
        assert_eq!(decode_spmi_addr20(addr), (2, 0x31, 0x05));
        assert_eq!(encode_spmi_addr20(16, 0x00, 0x00), Err(SubsystemCodecError::InvalidSpmiSlaveId));

        assert_eq!(evaluate_battery_safety(4200, 310), BatterySafetyVerdict::Nominal);
        assert_eq!(evaluate_battery_safety(2750, 250), BatterySafetyVerdict::UndervoltageCutoff);
        assert_eq!(evaluate_battery_safety(4500, 250), BatterySafetyVerdict::OvervoltageFault);
        assert_eq!(evaluate_battery_safety(3900, 460), BatterySafetyVerdict::ThermalChargeInhibit);
        assert_eq!(evaluate_battery_safety(3900, -10), BatterySafetyVerdict::ThermalChargeInhibit);
    }

    #[test]
    fn test_sp82_tsens_decode_and_hysteresis_governor() {
        // Missing VALID bit (bit 21) must fail cleanly
        assert_eq!(decode_tsens_deci_c(0x0000_0190), Err(SubsystemCodecError::InvalidThermalSample));
        // Valid 40.5 C (405 deci-C)
        assert_eq!(decode_tsens_deci_c((1 << 21) | 405), Ok(405));
        // Valid negative -5.0 C (-50 deci-C in 12-bit two's complement = 0xFCE)
        assert_eq!(decode_tsens_deci_c((1 << 21) | 0x0FCE), Ok(-50));

        let mut gov = ThermalGovernorPolicy::new_conservative();
        assert_eq!(gov.step(350), ThermalZoneState::Nominal);
        assert_eq!(gov.step(400), ThermalZoneState::ThrottleStep1);
        // Inside hysteresis band (390 > 380): stays throttled
        assert_eq!(gov.step(390), ThermalZoneState::ThrottleStep1);
        // Hits hard cutoff
        assert_eq!(gov.step(450), ThermalZoneState::CriticalCutoff);
        // Cools to 395 -> drops to ThrottleStep1, not Nominal until <= 380
        assert_eq!(gov.step(395), ThermalZoneState::ThrottleStep1);
        assert_eq!(gov.step(380), ThermalZoneState::Nominal);
    }

    #[test]
    fn test_sp84_dwc3_event_ring_and_sp86_non_tcb_policy() {
        assert_eq!(
            Dwc3EventRingCursor::new(0x8100_0004, 256),
            Err(SubsystemCodecError::UnalignedRingAddress)
        );
        assert_eq!(
            Dwc3EventRingCursor::new(0x8100_1000, 96),
            Err(SubsystemCodecError::InvalidRingSize)
        );
        let mut ring = Dwc3EventRingCursor::new(0x8100_1000, 64).expect("aligned ring");
        for i in 0..16 {
            let (off, dev) = ring.consume_event_word(if i == 0 { 1 } else { 0 });
            assert_eq!(dev, i == 0);
            assert_eq!(off, ((i + 1) * 4) % 64);
        }

        let bad_tcb = ExternalFirmwareDescriptor {
            image_bytes: 65536,
            sha256: [0xA5; 32],
            executes_in_tcb: true,
            sandbox_isolated: true,
        };
        assert_eq!(
            bad_tcb.validate_non_tcb_policy(),
            Err(SubsystemCodecError::FirmwarePolicyViolation)
        );
        let zero_hash = ExternalFirmwareDescriptor {
            image_bytes: 65536,
            sha256: [0; 32],
            executes_in_tcb: false,
            sandbox_isolated: true,
        };
        assert_eq!(
            zero_hash.validate_non_tcb_policy(),
            Err(SubsystemCodecError::FirmwarePolicyViolation)
        );
        let valid_blob = ExternalFirmwareDescriptor {
            image_bytes: 512 * 1024,
            sha256: [0x11; 32],
            executes_in_tcb: false,
            sandbox_isolated: true,
        };
        assert!(valid_blob.validate_non_tcb_policy().is_ok());
    }

    #[test]
    fn test_sp89_to_sp95_audio_pcm_and_sensor_timestamp_monotonicity() {
        let pcm = PcmRingGeometry {
            sample_rate_hz: 48_000,
            channels: 2,
            bytes_per_sample: 2,
            period_frames: 240, // 5ms period at 48kHz
            period_count: 4,
        };
        assert!(pcm.is_valid_audio_ring());
        assert_eq!(pcm.frame_bytes(), 4);
        assert_eq!(pcm.period_bytes(), 960);
        assert_eq!(pcm.total_ring_bytes(), 3840);

        let mut guard = SensorTimestampGuard::new();
        assert_eq!(guard.check_and_advance(0), Err(SubsystemCodecError::NonMonotonicTimestamp));
        assert!(guard.check_and_advance(1_000_000).is_ok());
        assert_eq!(
            guard.check_and_advance(1_000_000),
            Err(SubsystemCodecError::NonMonotonicTimestamp)
        );
        assert_eq!(
            guard.check_and_advance(999_999),
            Err(SubsystemCodecError::NonMonotonicTimestamp)
        );
        assert!(guard.check_and_advance(2_000_000).is_ok());
    }
}

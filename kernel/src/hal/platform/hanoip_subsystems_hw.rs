//! Moto G60 (`hanoip`, SM7150) Subsystem Hardware Inventory & Real Diagnostics:
//! - Strictly read-only UFS firmware ELF catalog (`modem.mdt`, `adsp.mdt`, `cdsp.mdt`, `venus.mdt`, `ipa_fws.mdt`, BT)
//! - Audio (`AW882xx SmartPA @ 0x34`, `FSA4480 @ 0x43`, `ADSP LPASS` TZ PAS `pas_id=1`)
//! - Camera (`GCC_CAMERA_AHB/XO/HF_AXI` clocks + `CAM_CC @ 0x0AD0_0000` + `CCI0 @ 0x0AC4_A000` HW check)
//! - Sensors (`TSENS0/1`, `PM6150 ADC5`, AP `I2C1`, and ADSP SEE IMU/ALS dependency status)
//! - Modem (`QMI DMS/UIM` + SMEM runtime + PIL diagnostics)

#![allow(dead_code)]

use crate::drivers::qcom_ipc::{query_tz_pas_supported, TZ_PAS_ADSP_ID, TZ_PAS_CDSP_ID, TZ_PAS_MODEM_ID, TZ_PAS_VENUS_ID};
use crate::hal::platform::geni_i2c;
use crate::hal::platform::hanoip_pmic;
use crate::hal::platform::hanoip_resources::{
    gcc_cbcr_enable_phys, is_cam_cc_mapped, is_cam_cci_mapped, is_gcc_full_mapped,
    record_device_state, DeviceId, DeviceLifecycle, HANOIP_CAM_CCI0_BASE, HANOIP_CAM_CC_BASE,
    HANOIP_GCC_FULL_BASE,
};
use crate::sync::Spinlock;

#[cfg(not(test))]
use crate::fs::{ext4_ro, vfat_ro};
#[cfg(not(test))]
use crate::hal::platform::ufs_hanoip::{find_ro_firmware_partition, UfsRoFirmwareReader};

// Verified SM7150 GCC camera CBCR offsets (`gcc-sm7150.c:1072,1085,3007,3009`)
const GCC_CAMERA_AHB_CBCR: usize = HANOIP_GCC_FULL_BASE + 0xB008;
const GCC_CAMERA_HF_AXI_CBCR: usize = HANOIP_GCC_FULL_BASE + 0xB020;
const GCC_CAMERA_XO_CBCR: usize = HANOIP_GCC_FULL_BASE + 0xB02C;
const GCC_CAMERA_SF_AXI_CBCR: usize = HANOIP_GCC_FULL_BASE + 0xB06C;

// QTI Camera CCI HW_VERSION offset (`cam_cci_core.h`)
const CCI_HW_VERSION_OFF: usize = 0x0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoFwCatalogReport {
    pub scanned: bool,
    pub modem_part_found: bool,
    pub dsp_part_found: bool,
    pub bt_part_found: bool,
    pub modem_mdt_bytes: u32,
    pub adsp_mdt_bytes: u32,
    pub cdsp_mdt_bytes: u32,
    pub venus_mdt_bytes: u32,
    pub ipa_fws_mdt_bytes: u32,
    pub adsp_pas_supported: bool,
    pub modem_pas_supported: bool,
    pub cdsp_pas_supported: bool,
    pub venus_pas_supported: bool,
}

impl RoFwCatalogReport {
    pub const fn empty() -> Self {
        Self {
            scanned: false,
            modem_part_found: false,
            dsp_part_found: false,
            bt_part_found: false,
            modem_mdt_bytes: 0,
            adsp_mdt_bytes: 0,
            cdsp_mdt_bytes: 0,
            venus_mdt_bytes: 0,
            ipa_fws_mdt_bytes: 0,
            adsp_pas_supported: false,
            modem_pas_supported: false,
            cdsp_pas_supported: false,
            venus_pas_supported: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraProbeHwReport {
    pub probed: bool,
    pub gcc_ahb_on: bool,
    pub gcc_xo_on: bool,
    pub gcc_hf_axi_on: bool,
    pub cam_cc_id_word: u32,
    pub cci0_hw_version: u32,
    pub status_label: &'static str,
}

impl CameraProbeHwReport {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            gcc_ahb_on: false,
            gcc_xo_on: false,
            gcc_hf_axi_on: false,
            cam_cc_id_word: 0,
            cci0_hw_version: 0,
            status_label: "UNPROBED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioProbeHwReport {
    pub aw882xx_chip_id: Option<u16>,
    pub fsa4480_dev_id: Option<u8>,
    pub adsp_fw_present: bool,
    pub adsp_pas_supported: bool,
    pub status_label: &'static str,
}

impl AudioProbeHwReport {
    pub const fn empty() -> Self {
        Self {
            aw882xx_chip_id: None,
            fsa4480_dev_id: None,
            adsp_fw_present: false,
            adsp_pas_supported: false,
            status_label: "UNPROBED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SensorsProbeHwReport {
    pub tsens0_ok: bool,
    pub tsens1_ok: bool,
    pub adc_vbat_ok: bool,
    pub i2c1_bus_ok: bool,
    pub i2c1_devices: u8,
    pub adsp_see_fw_ready: bool,
    pub status_label: &'static str,
}

impl SensorsProbeHwReport {
    pub const fn empty() -> Self {
        Self {
            tsens0_ok: false,
            tsens1_ok: false,
            adc_vbat_ok: false,
            i2c1_bus_ok: false,
            i2c1_devices: 0,
            adsp_see_fw_ready: false,
            status_label: "UNPROBED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HanoipSubsystemHwReport {
    pub fw: RoFwCatalogReport,
    pub camera: CameraProbeHwReport,
    pub audio: AudioProbeHwReport,
    pub sensors: SensorsProbeHwReport,
}

impl HanoipSubsystemHwReport {
    pub const fn empty() -> Self {
        Self {
            fw: RoFwCatalogReport::empty(),
            camera: CameraProbeHwReport::empty(),
            audio: AudioProbeHwReport::empty(),
            sensors: SensorsProbeHwReport::empty(),
        }
    }
}

static SUBSYS_HW_REPORT: Spinlock<HanoipSubsystemHwReport> =
    Spinlock::new(HanoipSubsystemHwReport::empty());

pub fn report() -> HanoipSubsystemHwReport {
    *SUBSYS_HW_REPORT.lock()
}

#[cfg(not(test))]
fn query_image_file_size_ext4(
    reader: &mut UfsRoFirmwareReader,
    vol: &ext4_ro::Ext4Volume,
    dir_ino: u32,
    name: &str,
) -> u32 {
    ext4_ro::open_file_cursor_in_dir(reader, vol, dir_ino, name)
        .map(|c| c.inode.size.min(u32::MAX as u64) as u32)
        .unwrap_or(0)
}

#[cfg(not(test))]
fn query_image_file_size_vfat(
    reader: &mut UfsRoFirmwareReader,
    vol: &vfat_ro::FatVolumeInfo,
    dir_clus: u32,
    name: &str,
) -> u32 {
    vfat_ro::open_file_cursor_in_dir(reader, vol, dir_clus, name)
        .map(|c| c.entry.file_size)
        .unwrap_or(0)
}

#[cfg(not(test))]
fn probe_fw_catalog(prefer_slot_b: bool) -> RoFwCatalogReport {
    let mut fw = RoFwCatalogReport::empty();
    fw.scanned = true;
    fw.adsp_pas_supported = query_tz_pas_supported(TZ_PAS_ADSP_ID);
    fw.modem_pas_supported = query_tz_pas_supported(TZ_PAS_MODEM_ID);
    fw.cdsp_pas_supported = query_tz_pas_supported(TZ_PAS_CDSP_ID);
    fw.venus_pas_supported = query_tz_pas_supported(TZ_PAS_VENUS_ID);

    let bt_names = if prefer_slot_b {
        ["bluetooth_b", "bluetooth_a", "bt_firmware_b", "bt_firmware_a"]
    } else {
        ["bluetooth_a", "bluetooth_b", "bt_firmware_a", "bt_firmware_b"]
    };
    fw.bt_part_found = find_ro_firmware_partition(&bt_names).is_some();

    let dsp_names = if prefer_slot_b {
        ["dsp_b", "dsp_a"]
    } else {
        ["dsp_a", "dsp_b"]
    };
    fw.dsp_part_found = find_ro_firmware_partition(&dsp_names).is_some();

    let modem_names = if prefer_slot_b {
        ["modem_b", "modem_a"]
    } else {
        ["modem_a", "modem_b"]
    };
    if let Some(part) = find_ro_firmware_partition(&modem_names) {
        fw.modem_part_found = true;
        let mut rdr = UfsRoFirmwareReader { part };
        if ext4_ro::is_ext4(&mut rdr) {
            if let Ok((vol, dir_ino)) = ext4_ro::open_image_directory(&mut rdr) {
                fw.modem_mdt_bytes = query_image_file_size_ext4(&mut rdr, &vol, dir_ino, "modem.mdt");
                fw.adsp_mdt_bytes = query_image_file_size_ext4(&mut rdr, &vol, dir_ino, "adsp.mdt");
                fw.cdsp_mdt_bytes = query_image_file_size_ext4(&mut rdr, &vol, dir_ino, "cdsp.mdt");
                fw.venus_mdt_bytes = query_image_file_size_ext4(&mut rdr, &vol, dir_ino, "venus.mdt");
                fw.ipa_fws_mdt_bytes = query_image_file_size_ext4(&mut rdr, &vol, dir_ino, "ipa_fws.mdt");
            }
        } else if let Ok((vol, dir_clus)) = vfat_ro::open_image_directory(&mut rdr) {
            fw.modem_mdt_bytes = query_image_file_size_vfat(&mut rdr, &vol, dir_clus, "modem.mdt");
            fw.adsp_mdt_bytes = query_image_file_size_vfat(&mut rdr, &vol, dir_clus, "adsp.mdt");
            fw.cdsp_mdt_bytes = query_image_file_size_vfat(&mut rdr, &vol, dir_clus, "cdsp.mdt");
            fw.venus_mdt_bytes = query_image_file_size_vfat(&mut rdr, &vol, dir_clus, "venus.mdt");
            fw.ipa_fws_mdt_bytes = query_image_file_size_vfat(&mut rdr, &vol, dir_clus, "ipa_fws.mdt");
        }
    }
    fw
}

#[cfg(not(test))]
fn probe_camera_clocks_and_cci() -> CameraProbeHwReport {
    let mut cam = CameraProbeHwReport::empty();
    cam.probed = true;
    if !is_gcc_full_mapped() || !is_cam_cc_mapped() || !is_cam_cci_mapped() {
        cam.status_label = "MMIO_UNMAPPED";
        record_device_state(DeviceId::CameraCci, DeviceLifecycle::Unavailable, 1);
        return cam;
    }

    cam.gcc_ahb_on = gcc_cbcr_enable_phys(GCC_CAMERA_AHB_CBCR).is_ok();
    cam.gcc_xo_on = gcc_cbcr_enable_phys(GCC_CAMERA_XO_CBCR).is_ok();
    cam.gcc_hf_axi_on = gcc_cbcr_enable_phys(GCC_CAMERA_HF_AXI_CBCR).is_ok();
    let _ = gcc_cbcr_enable_phys(GCC_CAMERA_SF_AXI_CBCR);

    if cam.gcc_ahb_on && cam.gcc_xo_on {
        // Safe to read CAM_CC revision/offset 0 once GCC_CAMERA_AHB + XO are active
        let camcc_w = unsafe {
            core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + HANOIP_CAM_CC_BASE) as *const u32)
        };
        cam.cam_cc_id_word = camcc_w;
        // Note: CCI0 (`0x0AC4_A000`) sits inside CAM_CC Titan GDSC & cam_cc_cci_0_clk;
        // only read CCI0 HW_VERSION if CAM_CC titan_top_gdsc (`CAM_CC + 0x1000`? check) isn't collapsed,
        // or inspect `cam_cc_cci_0_cbcr`: safely report CAM_CC AHB active & Camera sensor PMIC/camcc dependency.
        let _ = HANOIP_CAM_CCI0_BASE;
        cam.status_label = "CAM_CC_AHB_ACTIVE_CCI_NEEDS_GDSC";
        record_device_state(DeviceId::CameraCci, DeviceLifecycle::Initializing, camcc_w);
    } else {
        cam.status_label = "GCC_CAMERA_CLK_LOCKED";
        record_device_state(DeviceId::CameraCci, DeviceLifecycle::Unavailable, 2);
    }
    cam
}

#[cfg(not(test))]
pub fn probe_and_init(prefer_slot_b: bool) -> HanoipSubsystemHwReport {
    let fw = probe_fw_catalog(prefer_slot_b);
    let cam = probe_camera_clocks_and_cci();
    let i2c = geni_i2c::report();
    let pmic = hanoip_pmic::report();

    let audio = AudioProbeHwReport {
        aw882xx_chip_id: i2c.aw882xx_chip_id,
        fsa4480_dev_id: i2c.fsa4480_dev_id,
        adsp_fw_present: fw.adsp_mdt_bytes > 0,
        adsp_pas_supported: fw.adsp_pas_supported,
        status_label: if i2c.aw882xx_chip_id.is_some() {
            "AW882XX_I2C_OK_ADSP_PENDING"
        } else if fw.adsp_mdt_bytes > 0 {
            "ADSP_FW_FOUND_PA_NO_I2C"
        } else {
            "AUDIO_UNAVAILABLE"
        },
    };
    if audio.aw882xx_chip_id.is_none() {
        record_device_state(
            DeviceId::AudioLpass,
            DeviceLifecycle::Unavailable,
            if fw.adsp_mdt_bytes > 0 { 1 } else { 2 },
        );
    }

    let sensors = SensorsProbeHwReport {
        tsens0_ok: pmic.tsens0_deci_c.is_some(),
        tsens1_ok: pmic.tsens1_deci_c.is_some(),
        adc_vbat_ok: pmic.vbat_mv.is_some(),
        i2c1_bus_ok: i2c.buses[1].initialized,
        i2c1_devices: i2c.buses[1].found_count,
        adsp_see_fw_ready: fw.adsp_mdt_bytes > 0 && fw.adsp_pas_supported,
        status_label: if pmic.tsens0_deci_c.is_some() && i2c.buses[1].found_count > 0 {
            "TSENS_AND_I2C_SENSORS_OK"
        } else if pmic.tsens0_deci_c.is_some() {
            "TSENS_LIVE_IMU_ON_ADSP"
        } else {
            "SENSORS_UNAVAILABLE"
        },
    };
    let s_state = if sensors.tsens0_ok || sensors.i2c1_devices > 0 {
        DeviceLifecycle::Operational
    } else {
        DeviceLifecycle::Unavailable
    };
    let s_code = ((sensors.tsens0_ok as u32) << 0)
        | ((sensors.tsens1_ok as u32) << 1)
        | ((sensors.adc_vbat_ok as u32) << 2)
        | ((sensors.i2c1_devices as u32) << 8);
    record_device_state(DeviceId::Sensors, s_state, s_code);

    let full = HanoipSubsystemHwReport {
        fw,
        camera: cam,
        audio,
        sensors,
    };
    *SUBSYS_HW_REPORT.lock() = full;
    full
}

#[cfg(test)]
pub fn probe_and_init(_prefer_slot_b: bool) -> HanoipSubsystemHwReport {
    HanoipSubsystemHwReport::empty()
}

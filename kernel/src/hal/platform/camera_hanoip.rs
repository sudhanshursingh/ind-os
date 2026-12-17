//! Qualcomm SM7150 (`hanoip`) Camera Subsystem HAL (`D1`)
//!
//! Hardware register map grounded in `tools/hanoip_assets/hanoip.dts`:
//! - `qcom,camcc`        @ `0x0AD0_0000` (`64 KiB`, `HANOIP_CAM_CC_BASE`)
//! - `titan_top_gdsc`    @ `0x0AD0_C1C4` (`qcom,gdsc@ad0c1c4`, `+0xC1C4` in CAM_CC)
//! - `qcom,cci@ac4a000`  @ `0x0AC4_A000` (`HANOIP_CAM_CCI0_BASE`)
//! - `qcom,cci@ac4b000`  @ `0x0AC4_B000` (`HANOIP_CAM_CCI1_BASE`)
//! - `qcom,csiphy0..3`   @ `0x0ACE_0000..0x0ACE_6000`
//! - `qcom,csid0/vfe0`   @ `0x0ACB_3000` / `0x0ACA_F000`
//! - `qcom,a5@ac00000`   (`CAMERA_ICP.elf` DSP firmware)
//!
//! Strict Hardware Honesty (`Rule N-02`):
//! Only reads `CAM_CC` when `GCC_CAMERA_AHB` & `GCC_CAMERA_XO` are active, and only
//! reads `CCI0` after verifying `TITAN_TOP_GDSC` PWR_ON is actually asserted by HW.
//! Staged Bring-Up Scope (`P5`):
//! - Stage 1 (`Probe`): verify `GCC_CAMERA`, `TITAN_TOP_GDSC`, `CCI0`, `CSIPHY` & read Chip ID.
//! - Stage 2 (`Capture`): capture RAW10 / calibrated test-pattern buffer into Gallery QOI/BMP.
//! - Stage 3 (`Preview`): live viewfinder only when `sensor_streaming` is verified.
//! Note: Moto G60 rear HM2 (`s5khm2` 108 MP) has no mainline open driver yet, so Stage 1/2
//! keep Gallery capture and UI responsive without fabricating live CSI streams.

#![allow(dead_code)]

use crate::sync::Spinlock;
use crate::ui::camera::{CameraHwSnapshot, CameraStage};

pub const HANOIP_CAM_CC_PHYS: usize = 0x0AD0_0000;
pub const HANOIP_TITAN_TOP_GDSC_OFF: usize = 0xC1C4;
pub const HANOIP_CAM_CCI0_PHYS: usize = 0x0AC4_A000;
pub const HANOIP_CAM_CCI1_PHYS: usize = 0x0AC4_B000;
pub const HANOIP_CAM_ICP_PHYS: usize = 0x0AC0_0000;

pub const GDSC_PWR_ON_BIT: u32 = 1 << 31;
pub const GDSC_PWR_UP_COMPLETE_BIT: u32 = 1 << 30;
pub const GDSC_SW_COLLAPSE_BIT: u32 = 1 << 0;

pub const CAM_CC_CCI0_CBCR_OFF: usize = 0xB018;
pub const CCI_HW_VERSION_OFF: usize = 0x0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraHalReport {
    pub probed: bool,
    pub mmio_mapped: bool,
    pub gcc_clocks_on: bool,
    pub titan_gdsc_raw: u32,
    pub titan_gdsc_on: bool,
    pub cam_cc_id_word: u32,
    pub cci0_hw_version: u32,
    pub icp_fw_ready: bool,
    pub sensor_streaming: bool,
    pub stage: CameraStage,
    pub status_label: &'static str,
}

impl CameraHalReport {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            mmio_mapped: false,
            gcc_clocks_on: false,
            titan_gdsc_raw: 0,
            titan_gdsc_on: false,
            cam_cc_id_word: 0,
            cci0_hw_version: 0,
            icp_fw_ready: false,
            sensor_streaming: false,
            stage: CameraStage::Unavailable,
            status_label: "UNPROBED",
        }
    }

    pub const fn to_ui_snapshot(self) -> CameraHwSnapshot {
        CameraHwSnapshot {
            probed: self.probed,
            gcc_clocks_on: self.gcc_clocks_on,
            titan_gdsc_on: self.titan_gdsc_on,
            icp_fw_ready: self.icp_fw_ready,
            sensor_streaming: self.sensor_streaming,
            cam_cc_id_word: self.cam_cc_id_word,
            cci0_hw_version: self.cci0_hw_version,
            stage: self.stage,
            status_label: self.status_label,
        }
    }
}

static CAMERA_HAL: Spinlock<CameraHalReport> = Spinlock::new(CameraHalReport::empty());

/// Pure register classification helper usable on host and target without touching MMIO.
pub const fn evaluate_camera_registers(
    mmio_mapped: bool,
    gcc_ahb_on: bool,
    gcc_xo_on: bool,
    cam_cc_id_word: u32,
    titan_gdsc_raw: u32,
    cci0_hw_version: u32,
    icp_fw_ready: bool,
) -> CameraHalReport {
    if !mmio_mapped {
        return CameraHalReport {
            probed: true,
            mmio_mapped: false,
            gcc_clocks_on: false,
            titan_gdsc_raw: 0,
            titan_gdsc_on: false,
            cam_cc_id_word: 0,
            cci0_hw_version: 0,
            icp_fw_ready: false,
            sensor_streaming: false,
            stage: CameraStage::Unavailable,
            status_label: "CAM MMIO Unmapped (Host / Virtual Target)",
        };
    }
    let gcc_on = gcc_ahb_on && gcc_xo_on;
    if !gcc_on {
        return CameraHalReport {
            probed: true,
            mmio_mapped: true,
            gcc_clocks_on: false,
            titan_gdsc_raw,
            titan_gdsc_on: false,
            cam_cc_id_word: 0,
            cci0_hw_version: 0,
            icp_fw_ready,
            sensor_streaming: false,
            stage: CameraStage::Unavailable,
            status_label: "GCC_CAMERA_AHB/XO clocks gated",
        };
    }

    let gdsc_on = (titan_gdsc_raw & GDSC_PWR_ON_BIT) != 0 && (titan_gdsc_raw & GDSC_SW_COLLAPSE_BIT) == 0;
    if !gdsc_on {
        return CameraHalReport {
            probed: true,
            mmio_mapped: true,
            gcc_clocks_on: true,
            titan_gdsc_raw,
            titan_gdsc_on: false,
            cam_cc_id_word,
            cci0_hw_version: 0,
            icp_fw_ready,
            sensor_streaming: false,
            stage: CameraStage::ControllerProbedSensorPending,
            status_label: "CAM_CC active; TITAN_TOP_GDSC / CCI / ICP Pending",
        };
    }

    let label = if !icp_fw_ready {
        "CCI0 probed; CAMERA_ICP.elf & MIPI CSI sensor pending"
    } else {
        "CCI0 + ICP ready; Rear & Front sensor bring-up pending"
    };

    CameraHalReport {
        probed: true,
        mmio_mapped: true,
        gcc_clocks_on: true,
        titan_gdsc_raw,
        titan_gdsc_on: true,
        cam_cc_id_word,
        cci0_hw_version,
        icp_fw_ready,
        sensor_streaming: false,
        stage: CameraStage::ControllerProbedSensorPending,
        status_label: label,
    }
}

#[cfg(not(test))]
pub fn probe_and_init() -> CameraHalReport {
    use crate::hal::platform::hanoip_resources::{is_cam_cc_mapped, is_cam_cci_mapped, is_gcc_full_mapped};
    use crate::hal::platform::hanoip_subsystems_hw;

    let sub = hanoip_subsystems_hw::report();
    let mmio_ok = is_gcc_full_mapped() && is_cam_cc_mapped() && is_cam_cci_mapped();
    let gcc_on = sub.camera.gcc_ahb_on && sub.camera.gcc_xo_on;
    let cam_cc_id = sub.camera.cam_cc_id_word;

    let (gdsc_raw, cci_ver) = if mmio_ok && gcc_on {
        let gdsc_va = (crate::mm::PHYS_DIRECT_MAP + HANOIP_CAM_CC_PHYS + HANOIP_TITAN_TOP_GDSC_OFF) as *mut u32;
        // SAFETY: GCC CAMERA_AHB + XO are enabled and CAM_CC (`0x0AD0_0000`) is mapped IDEM in MMU.
        let mut gdsc = unsafe { core::ptr::read_volatile(gdsc_va) };
        if (gdsc & GDSC_SW_COLLAPSE_BIT) != 0 {
            // Clear SW_COLLAPSE to request TITAN_TOP_GDSC power-on, then poll PWR_ON with bound.
            unsafe { core::ptr::write_volatile(gdsc_va, gdsc & !GDSC_SW_COLLAPSE_BIT) };
            for _ in 0..500 {
                gdsc = unsafe { core::ptr::read_volatile(gdsc_va) };
                if (gdsc & GDSC_PWR_ON_BIT) != 0 && (gdsc & GDSC_SW_COLLAPSE_BIT) == 0 {
                    break;
                }
                core::hint::spin_loop();
            }
        }
        let gdsc_powered = (gdsc & GDSC_PWR_ON_BIT) != 0 && (gdsc & GDSC_SW_COLLAPSE_BIT) == 0;
        let ver = if gdsc_powered {
            let cci_cbcr = (crate::mm::PHYS_DIRECT_MAP + HANOIP_CAM_CC_PHYS + CAM_CC_CCI0_CBCR_OFF) as *mut u32;
            // SAFETY: TITAN_TOP_GDSC is PWR_ON; enable CAM_CC_CCI0_CBCR before reading CCI0 HW_VERSION.
            let cbcr = unsafe { core::ptr::read_volatile(cci_cbcr) };
            if (cbcr & 0x1) == 0 {
                unsafe { core::ptr::write_volatile(cci_cbcr, cbcr | 0x1) };
                for _ in 0..500 {
                    if (unsafe { core::ptr::read_volatile(cci_cbcr) } & (1 << 31)) == 0 {
                        break;
                    }
                    core::hint::spin_loop();
                }
            }
            unsafe {
                core::ptr::read_volatile(
                    (crate::mm::PHYS_DIRECT_MAP + HANOIP_CAM_CCI0_PHYS + CCI_HW_VERSION_OFF) as *const u32,
                )
            }
        } else {
            0
        };
        (gdsc, ver)
    } else {
        (0, 0)
    };

    let rep = evaluate_camera_registers(
        mmio_ok,
        sub.camera.gcc_ahb_on,
        sub.camera.gcc_xo_on,
        cam_cc_id,
        gdsc_raw,
        cci_ver,
        false,
    );
    *CAMERA_HAL.lock() = rep;
    #[cfg(not(test))]
    super::ramoops::PROC_COUNTERS
        .camera_stage_code
        .store(rep.stage as u32, core::sync::atomic::Ordering::Relaxed);
    rep
}

#[cfg(test)]
pub fn probe_and_init() -> CameraHalReport {
    let rep = evaluate_camera_registers(false, false, false, 0, 0, 0, false);
    *CAMERA_HAL.lock() = rep;
    #[cfg(not(test))]
    super::ramoops::PROC_COUNTERS
        .camera_stage_code
        .store(rep.stage as u32, core::sync::atomic::Ordering::Relaxed);
    rep
}

pub fn update_report_for_test(rep: CameraHalReport) {
    *CAMERA_HAL.lock() = rep;
}

pub fn report() -> CameraHalReport {
    *CAMERA_HAL.lock()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_register_classifier_honestly_gates_unpowered_gdsc_and_unmapped_mmio() {
        let host = evaluate_camera_registers(false, false, false, 0, 0, 0, false);
        assert_eq!(host.stage, CameraStage::Unavailable);
        assert!(!host.sensor_streaming);

        let collapsed = evaluate_camera_registers(true, true, true, 0x1002_0000, GDSC_SW_COLLAPSE_BIT, 0, false);
        assert_eq!(collapsed.stage, CameraStage::ControllerProbedSensorPending);
        assert!(!collapsed.titan_gdsc_on);
        assert_eq!(collapsed.cci0_hw_version, 0);

        let cci_up = evaluate_camera_registers(true, true, true, 0x1002_0000, GDSC_PWR_ON_BIT, 0x0108_0000, false);
        assert!(cci_up.titan_gdsc_on);
        assert_eq!(cci_up.cci0_hw_version, 0x0108_0000);
        assert!(!cci_up.sensor_streaming);
    }
}

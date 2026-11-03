//! Platform Backends for Ind OS Hardware Abstraction Layer (HAL)
//!
//! Constitutional References:
//! - REQ-HAL-102: At least two backends: QEMU virt (first) and hanoip (second)
//! - REQ-HAL-103: Backend-specific code isolated behind compile-time modules

pub mod qemu_virt;
pub mod hanoip;
pub mod hanoip_display;
pub mod lab_prep_core;
pub mod device_evidence_core;
pub mod boot_chain_core;
pub mod hardware_core;
pub mod ufs_core;
pub mod ufs_resilience_core;
pub mod display_panel_core;
pub mod cpu_compositor_core;
pub mod touch_controller_core;
pub mod input_pipeline_core;
pub mod pmic_spmi_core;
pub mod battery_gauge_core;
pub mod thermal_mgmt_core;
pub mod power_domains_core;
pub mod usb_dwc3_core;
pub mod usb_role_core;
pub mod firmware_loader_core;
pub mod wifi_wcn3990_core;
pub mod bluetooth_hci_core;
pub mod sensor_imu_core;
pub mod sensor_als_prox_core;
pub mod sensor_mag_core;
pub mod sensor_hub_core;
pub mod audio_codec_core;
pub mod audio_pcm_core;
pub mod concurrency_suite_core;
pub mod ais_arm64_core;
pub mod ais_thermal_core;
pub mod intent_hw_core;
pub mod ufs_mount_core;
pub mod shell_hw_core;
pub mod settings_power_core;
pub mod ab_update_core;
pub mod g5_userspace_core;
pub mod hw_matrix_core;
pub mod recovery_core;
pub mod endurance_soak_core;
pub mod cold_boot_core;
pub mod g9_pack_core;
pub mod g9_audit_core;
pub mod perf_profile_core;
pub mod touch_opt_core;
pub mod storage_opt_core;
pub mod compositor_opt_core;
pub mod interactive_shell_core;
pub mod g9_5_audit_core;
pub mod formal_delegation_core;
pub mod formal_revocation_core;
pub mod formal_proof_ci_core;
pub mod external_audit_core;
pub mod redteam_campaign_core;
pub mod production_ops_core;
pub mod beta_telemetry_core;
pub mod g10_audit_core;
pub mod boot_animation_core;
pub mod app_framework_core;

pub use app_framework_core::{
    KernelAppFrameworkBridge, KernelAppFrameworkError, KernelWindowSurfaceDescriptor,
    KERNEL_SYSTEM_RESERVED_Z_BASE, MAX_KERNEL_MANAGED_WINDOWS,
};

pub use lab_prep_core::{
    KernelHardwareLabHarness, KernelLabPrepError, KERNEL_EXPECTED_UART_BAUD,
    KERNEL_SAFE_VOLTAGE_MAX_MV, KERNEL_SAFE_VOLTAGE_MIN_MV,
    KERNEL_THERMAL_CUTOFF_MILLICELSIUS,
    GLOBAL_LAB_PREP, run_lab_prep_verification,
};
pub use device_evidence_core::{
    KernelDeviceEvidenceError, KernelDeviceEvidenceHarness, KernelPartitionDescriptor,
    KERNEL_MAX_PARTITION_RECORDS, KERNEL_MOTO_G60_DEVICE_CODENAME, KERNEL_MOTO_G60_SOC_ID,
    GLOBAL_DEVICE_EVIDENCE, run_device_evidence_verification,
};
pub use boot_chain_core::{
    KernelBootChainError, KernelBootChainHarness, KERNEL_BOOT_MAGIC,
    KERNEL_QUALCOMM_PAGE_SIZE,
    GLOBAL_BOOT_CHAIN, run_boot_chain_verification,
};
pub use hardware_core::{
    KernelHardwareCoreError, KernelHardwareCoreHarness, KERNEL_HANOIP_DRAM_BASE,
    KERNEL_HANOIP_DRAM_SIZE_BYTES, KERNEL_HANOIP_GENI_UART_BASE, KERNEL_HANOIP_PDC_GIC_BASE,
    GLOBAL_HARDWARE_CORE, run_hardware_core_verification,
};
pub use ufs_core::{
    KernelUfsControllerHarness, KernelUfsDriverError, KERNEL_CAP_STORAGE_ADMIN,
    KERNEL_HANOIP_UFS_BASE,
    GLOBAL_UFS_CONTROLLER, run_ufs_verification,
};
pub use ufs_resilience_core::{
    KernelUfsJournalEntry, KernelUfsJournalError, KernelUfsJournalHarness,
    KERNEL_CAP_STORAGE_RECOVERY, KERNEL_SCSI_CMD_SYNCHRONIZE_CACHE,
    GLOBAL_UFS_JOURNAL, run_ufs_resilience_verification,
};
pub use display_panel_core::{
    KernelDisplayError, KernelDisplayPanelHarness, KERNEL_DCS_CMD_DISPLAY_ON,
    KERNEL_DCS_CMD_PIXEL_FORMAT, KERNEL_DCS_CMD_SLEEP_OUT, KERNEL_HANOIP_MDSS_DSI0_BASE,
    KERNEL_PANEL_HEIGHT, KERNEL_PANEL_REFRESH_HZ, KERNEL_PANEL_WIDTH,
    GLOBAL_DISPLAY_PANEL, run_display_panel_verification,
};
pub use cpu_compositor_core::{
    KernelCompositorError, KernelCpuCompositorHarness, KernelDirtyRect,
    KERNEL_CAP_SURFACE_COMPOSITOR, KERNEL_MAX_PANEL_HEIGHT, KERNEL_MAX_PANEL_WIDTH,
    GLOBAL_CPU_COMPOSITOR, run_cpu_compositor_verification,
};
pub use touch_controller_core::{
    KernelTouchAction, KernelTouchControllerHarness, KernelTouchError, KernelTouchPoint,
    KERNEL_HANOIP_GENI_I2C1_BASE, KERNEL_TOUCH_I2C_SLAVE_ADDR, KERNEL_TOUCH_QUEUE_CAPACITY,
    GLOBAL_TOUCH_CONTROLLER, run_touch_controller_verification,
};
pub use input_pipeline_core::{
    KernelGesture, KernelInputPipelineError, KernelInputPipelineHarness,
    KERNEL_CAP_INPUT_SHELL,
    GLOBAL_INPUT_PIPELINE, run_input_pipeline_verification,
};
pub use pmic_spmi_core::{
    KernelPmicError, KernelPmicSpmiHarness, KERNEL_CAP_POWER_MGMT,
    KERNEL_HANOIP_SPMI_BASE, KERNEL_PMIC_PM7150L_SID, KERNEL_PMIC_PM7150_SID,
    GLOBAL_PMIC_SPMI, run_pmic_spmi_verification,
};
pub use battery_gauge_core::{
    KernelBatteryError, KernelBatteryGaugeHarness, KernelChargingState,
    KERNEL_BATT_CRITICAL_SOC_PCT, KERNEL_BATT_MAX_VOLTAGE_MV, KERNEL_BATT_MIN_VOLTAGE_MV,
    GLOBAL_BATTERY_GAUGE, run_battery_gauge_verification,
};
pub use thermal_mgmt_core::{
    KernelThermalError, KernelThermalMgmtHarness, KernelThermalZone,
    KERNEL_HANOIP_TSENS0_BASE, KERNEL_THERMAL_SHUTDOWN_MILLICELSIUS,
    KERNEL_THERMAL_THROTTLE_MILLICELSIUS, KERNEL_THERMAL_WARN_MILLICELSIUS,
    GLOBAL_THERMAL_MGMT, run_thermal_mgmt_verification,
};
pub use power_domains_core::{
    KernelPowerDomainError, KernelPowerDomainState, KernelPowerDomainsHarness,
    KERNEL_CAP_POWER_DOMAINS, KERNEL_HANOIP_RPMH_RSC_BASE,
    KERNEL_PSCI_FN64_CPU_SUSPEND, KERNEL_PSCI_FN_CPU_OFF, KERNEL_PSCI_FN_SYSTEM_RESET,
};
pub use usb_dwc3_core::{
    KernelUsbDwc3Harness, KernelUsbEndpointState, KernelUsbError, KernelUsbSpeed,
    KERNEL_CAP_USB_ADMIN, KERNEL_HANOIP_QUSB2_PHY_BASE, KERNEL_HANOIP_USB_DWC3_BASE,
    KERNEL_USB_DESC_TYPE_DEVICE, KERNEL_USB_REQ_GET_DESCRIPTOR, KERNEL_USB_REQ_SET_ADDRESS,
};
pub use usb_role_core::{
    KernelUsbRole, KernelUsbRoleError, KernelUsbRoleHarness,
    KERNEL_CAP_USB_ROLE_SWITCH, KERNEL_CDC_ACM_BAUD_DEFAULT, KERNEL_CDC_ACM_LINE_CODING_LEN,
    KERNEL_USB_ROLE_DEVICE, KERNEL_USB_ROLE_HOST,
};
pub use firmware_loader_core::{
    KernelFirmwareError, KernelFirmwareLoaderHarness, KernelFirmwareSubsystem,
    KERNEL_CAP_FIRMWARE_LOAD, KERNEL_FW_DEST_ADSP, KERNEL_FW_DEST_BT,
    KERNEL_FW_DEST_MODEM, KERNEL_FW_DEST_WLAN,
};
pub use wifi_wcn3990_core::{
    KernelWifiError, KernelWifiState, KernelWifiWcn3990Harness,
    KERNEL_CAP_NET_ADMIN, KERNEL_HANOIP_WCN3990_BASE,
};
pub use bluetooth_hci_core::{
    KernelBluetoothHciHarness, KernelBtError, KernelBtState,
    KERNEL_CAP_BT_ADMIN, KERNEL_HANOIP_BT_UART_BASE,
    KERNEL_HCI_CMD_LE_SET_SCAN_ENABLE, KERNEL_HCI_CMD_RESET,
};
pub use sensor_imu_core::{
    KernelImuError, KernelImuSample, KernelSensorImuHarness,
    KERNEL_BMI260_CHIP_ID, KERNEL_BMI260_I2C_ADDR, KERNEL_CAP_SENSOR_READ,
    KERNEL_HANOIP_IMU_I2C_BASE,
};
pub use sensor_als_prox_core::{
    KernelAlsGain, KernelAlsProxError, KernelProximityState, KernelSensorAlsProxHarness,
    KERNEL_ALS_PROX_I2C_ADDR, KERNEL_HANOIP_ALS_I2C_BASE, KERNEL_PROX_THRESHOLD_HIGH,
    KERNEL_PROX_THRESHOLD_LOW,
};
pub use sensor_mag_core::{
    kernel_compute_heading_deg, KernelMagError, KernelMagReading, KernelSensorMagHarness,
    KERNEL_AK09918_I2C_ADDR, KERNEL_AK09918_WIA1_COMPANY, KERNEL_AK09918_WIA2_DEVICE,
    KERNEL_HANOIP_MAG_I2C_BASE,
};
pub use sensor_hub_core::{
    KernelSensorChannel, KernelSensorEvent, KernelSensorHubError, KernelSensorHubHarness,
    KernelSensorSubscriber, KERNEL_CHANNEL_MASK_ACCEL, KERNEL_CHANNEL_MASK_ALL,
    KERNEL_CHANNEL_MASK_ALS, KERNEL_CHANNEL_MASK_GYRO, KERNEL_CHANNEL_MASK_MAG,
    KERNEL_CHANNEL_MASK_PROX, KERNEL_MAX_SENSOR_SUBSCRIBERS,
    KERNEL_SENSOR_EVENT_RING_CAPACITY,
};
pub use audio_codec_core::{
    KernelAudioCodecError, KernelAudioCodecHarness, KernelAudioCodecState,
    KERNEL_CAP_DEVICE_ADMIN, KERNEL_HANOIP_AUDIO_SLIMBUS_BASE,
    KERNEL_HANOIP_AUDIO_SLIMBUS_SIZE, KERNEL_WCD9385_MANUFACTURER_ID,
    KERNEL_WCD9385_PRODUCT_ID,
};
pub use audio_pcm_core::{
    KernelAudioPcmError, KernelAudioPcmHarness, KernelAudioPcmState,
    KERNEL_CAP_AUDIO_PLAYBACK, KERNEL_PCM_CHANNELS_STEREO,
    KERNEL_PCM_PERIODS, KERNEL_PCM_PERIOD_FRAMES, KERNEL_PCM_SAMPLE_RATE_48K,
};
pub use concurrency_suite_core::{
    KernelConcurrencyError, KernelConcurrencySuiteHarness,
    KERNEL_SUBSYSTEM_ALL, KERNEL_SUBSYSTEM_AUDIO, KERNEL_SUBSYSTEM_BLUETOOTH,
    KERNEL_SUBSYSTEM_SENSORS, KERNEL_SUBSYSTEM_WIFI,
};
pub use ais_arm64_core::{
    KernelAisArm64RuntimeHarness, KernelAisRuntimeError, KernelAisRuntimeState,
    KERNEL_AIS_MAX_RAM_BYTES, KERNEL_CAP_AIS_EXEC,
    KERNEL_TARGET_INFERENCE_LATENCY_MAX_MS,
};
pub use ais_thermal_core::{
    KernelAisThermalGovernorHarness, KernelAisThermalState,
    KERNEL_AIS_TEMP_EMERGENCY_HALT_MC, KERNEL_AIS_TEMP_NORMAL_MC,
    KERNEL_AIS_TEMP_RECOVERY_MC, KERNEL_AIS_TEMP_THROTTLE_MC,
};
pub use intent_hw_core::{
    KernelHardwareIntentBrokerHarness, KernelHardwareIntentError,
    KernelHardwareIntentState, KernelHardwareProposalCard,
    KERNEL_CAP_INTENT_DISPATCH,
};
pub use ufs_mount_core::{
    KernelUfsMountError, KernelUfsMountHarness, KernelUfsMountState,
    KERNEL_CAP_STORAGE_MOUNT, KERNEL_INDFS_BLOCK_SIZE_BYTES,
    KERNEL_INDFS_SUPERBLOCK_MAGIC,
};
pub use shell_hw_core::{
    KernelGestureEvent, KernelGestureType, KernelShellHwError, KernelShellHwHarness,
    KernelShellTouchPoint, KERNEL_CAP_DISPLAY_RENDER, KERNEL_CAP_TOUCH_INPUT,
    KERNEL_SHELL_PANEL_HEIGHT, KERNEL_SHELL_PANEL_WIDTH, KERNEL_SHELL_REFRESH_RATE_HZ,
};
pub use settings_power_core::{
    KernelBatteryTelemetry, KernelChargingStatus, KernelPowerGovernorState, KernelPowerProfile,
    KernelSettingsPowerError, KernelSettingsPowerHarness, KERNEL_BATTERY_EMPTY_MV,
    KERNEL_BATTERY_FULL_MV, KERNEL_CAP_SETTINGS_POWER, KERNEL_DISPLAY_RATE_ECO_HZ,
    KERNEL_DISPLAY_RATE_PERF_HZ, KERNEL_THERMAL_CRITICAL_MC, KERNEL_THERMAL_MILD_MC,
    KERNEL_THERMAL_SEVERE_MC,
};
pub use ab_update_core::{
    KernelAbUpdateError, KernelAbUpdateHarness, KernelSlotId, KernelSlotMetadata,
    KERNEL_CAP_AB_UPDATE, KERNEL_MAX_BOOT_TRIES, KERNEL_PAYLOAD_BLOCK_SIZE,
};
pub use g5_userspace_core::{
    KernelG5HwError, KernelG5HwHarness, KernelG5ProcessInfo, KernelProcessStatus,
    KERNEL_CAP_G5_DISPLAY_RENDER, KERNEL_CAP_G5_IPC_SYNC, KERNEL_CAP_G5_LOG_RECORD,
    KERNEL_CAP_G5_STORAGE_MOUNT, KERNEL_CAP_G5_SYS_ADMIN, KERNEL_CAP_G5_TOUCH_INPUT,
    KERNEL_G5_TOTAL_SERVICES, KERNEL_IPC_RING_TEST_CYCLES,
};
pub use hw_matrix_core::{
    KernelHwMatrixEntry, KernelHwMatrixError, KernelHwMatrixHarness, KernelHwStatus,
    KERNEL_CAP_AUDIT_HARDWARE, KERNEL_OUT_OF_SCOPE_COUNT, KERNEL_PARTIAL_COUNT,
    KERNEL_TOTAL_MATRIX_ENTRIES, KERNEL_WORKS_COUNT,
};
pub use recovery_core::{
    KernelRecoveryError, KernelRecoveryHarness, KernelRecoveryMode, KernelRecoveryStatus,
    KERNEL_CAP_RECOVERY_ADMIN, KERNEL_QUALCOMM_EDL_PID, KERNEL_QUALCOMM_EDL_VID,
    KERNEL_SAHARA_HELLO_CMD, KERNEL_STOCK_IMAGE_CRC32,
};
pub use endurance_soak_core::{
    KernelEnduranceSoakHarness, KernelSoakError, KernelSoakMetrics, KERNEL_CAP_STRESS_TEST,
    KERNEL_MASK_AIS, KERNEL_MASK_ALL_SUBSYSTEMS, KERNEL_MASK_AUDIO, KERNEL_MASK_DISPLAY,
    KERNEL_MASK_NETWORK, KERNEL_MASK_SENSORS, KERNEL_MASK_UFS, KERNEL_MAX_PERMITTED_TEMP_MC,
    KERNEL_SOAK_TOTAL_CYCLES,
};
pub use cold_boot_core::{
    KernelColdBootError, KernelColdBootHarness, KernelColdBootRecord, KernelColdBootSummary,
    KERNEL_CAP_COLD_BOOT_VERIFY, KERNEL_IMAGE_CRC32, KERNEL_MAX_BOOT_JITTER_MS,
    KERNEL_MIN_COLD_BOOT_RUNS, KERNEL_NOMINAL_COLD_BOOT_TIME_MS, KERNEL_RESET_REASON_POR,
};
pub use g9_pack_core::{
    KernelEvidenceItem, KernelG9PackError, KernelG9PackHarness, KERNEL_CAP_G9_PACK_ADMIN,
    KERNEL_G9_MANIFEST_HASH_CRC32, KERNEL_G9_SBOM_COMPONENT_COUNT, KERNEL_G9_TCB_EXTERNAL_CRATES,
    KERNEL_G9_TOTAL_EVIDENCE_ITEMS,
};
pub use g9_audit_core::{
    KernelGateG9Auditor, KernelGateG9Criterion, KernelGateG9Error, KERNEL_CAP_GATE_G9_RATIFY,
    KERNEL_G9_AUDIT_CRITERIA_COUNT,
};
pub use perf_profile_core::{
    KernelPerfHotspot, KernelPerfMetricSample, KernelPerfProfileError, KernelPerfProfileHarness,
    KERNEL_CAP_PERF_PROFILE, KERNEL_MAX_PERF_HOTSPOTS,
};
pub use touch_opt_core::{
    KernelFastTouchPoint, KernelTouchOptEngine, KernelTouchOptError, KERNEL_CAP_TOUCH_OPT,
    KERNEL_TOUCH_OPT_MAX_BATCH,
};
pub use storage_opt_core::{
    KernelCachedBlock, KernelStorageOptError, KernelStorageOptHarness, KERNEL_CAP_STORAGE_OPT,
    KERNEL_STORAGE_PAGE_CACHE_SIZE,
};
pub use compositor_opt_core::{
    KernelCompositorOptEngine, KernelCompositorOptError, KernelFrameTimingSample,
    KERNEL_CAP_COMPOSITOR_OPT, KERNEL_TARGET_FRAME_TIME_US,
};
pub use interactive_shell_core::{
    KernelActiveCard, KernelAppAction, KernelInteractiveShellEngine, KernelInteractiveShellError,
    KERNEL_CAP_INTERACTIVE_SHELL,
};
pub use g9_5_audit_core::{
    KernelGateG9_5Auditor, KernelGateG9_5Criterion, KernelGateG9_5Error,
    KERNEL_CAP_GATE_G9_5_RATIFY, KERNEL_G9_5_AUDIT_CRITERIA_COUNT,
};
pub use formal_delegation_core::{
    KernelFormalCapError, KernelFormalCapNode, KernelFormalDelegationHarness,
    KERNEL_CAP_FORMAL_VERIFY, KERNEL_MAX_FORMAL_NODES,
};
pub use formal_revocation_core::{
    KernelFormalRevocationHarness, KernelRevocableNode, KernelRevocationError,
    KERNEL_CAP_REVOKE_ADMIN, KERNEL_MAX_REVOCATION_NODES,
};
pub use formal_proof_ci_core::{
    KernelFormalProofError, KernelFormalProofHarness, KernelFormalProofSummary,
    KERNEL_CAP_FORMAL_SOLVER, KERNEL_FORMAL_PROOF_HASH,
};
pub use external_audit_core::{
    KernelAuditError, KernelAuditFindingRecord, KernelExternalAuditHarness,
    KERNEL_AUDIT_TOTAL_FINDINGS, KERNEL_CAP_AUDIT_ADMIN,
};
pub use redteam_campaign_core::{
    KernelRedTeamCampaignHarness, KernelRedTeamError, KERNEL_CAP_REDTEAM_ADMIN,
    KERNEL_TOTAL_ADVERSARIAL_TESTS,
};
pub use production_ops_core::{
    KernelProdOpsError, KernelProductionOpsHarness, KERNEL_CAP_PRODOPS_ADMIN,
    KERNEL_PRODUCTION_IMAGE_CRC, KERNEL_PRODUCTION_KEY_ID,
};
pub use beta_telemetry_core::{
    KernelBetaTelemetryHarness, KernelTelemetryError, KERNEL_CAP_NETWORK_EGRESS,
    KERNEL_CAP_TELEMETRY_ADMIN,
};
pub use g10_audit_core::{
    KernelGateG10Auditor, KernelGateG10Criterion, KernelGateG10Error,
    KERNEL_CAP_GATE_G10_RATIFY, KERNEL_G10_AUDIT_CRITERIA_COUNT,
};
pub use boot_animation_core::{
    KernelBootAnimationEngine, COLOR_BG_IGNITION, COLOR_CYAN_PULSE, COLOR_GOLD_MANDALA,
    COLOR_ORANGE_BRAND, COLOR_WHITE_TEXT, KERNEL_CAP_BOOT_ANIM,
};









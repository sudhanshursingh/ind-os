//! Unified SM7150 (`hanoip`) Wireless Runtime Orchestrator (`SP-86`, `SP-87`, `SP-88`)
//!
//! Coordinates:
//! - Shared RPMh CMD-DB (`0x0C3F_000C`) & `apps_rsc` (`0x1822_0000`) VRM/ARC regulators (`ldoa9/10`, `ldoc1/2/10/11`, `cx/mss.lvl`)
//! - Strictly read-only UFS GPT + FAT32 firmware discovery (`bt_firmware_a`: `crbtfw*.tlv`/`crnv*.bin`, `modem_a`: `modem.mdt`/`wlanmdsp.mbn`)
//! - SMEM `$TOC @ 0x861F_F000`, APCS GLINK IPC (`0x17C0_0000`), TZ PAS Modem query, QRTR WLFW service discovery
//! - WCN3990 Cherokee BT controller over QUPv3 SE3 HSUART (`0x0088_C000`)
//! - WCN3990 SNOC Wi-Fi controller (`qcom,icnss@18800000`) with physical CE DMA ring allocation.

#![allow(dead_code)]

use crate::drivers::wcn3990_bt::{BtDiscoveredDevice, BtHwStage, BT_MAX_DISCOVERED};
use crate::drivers::wcn3990_wifi::{Iee80211Security, WifiHwError, WifiHwStage, WifiRealScanEntry, WIFI_MAX_SCAN_RESULTS};

/// Explicit Wi-Fi lifecycle stages (SP-90 §5).
/// State advances only on confirmed responses, never on request transmission alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiLifecycleStage {
    PowerNotReady,
    PowerReady,
    ModemAvailable,
    SmemAvailable,
    GlinkOperational,
    QrtrOperational,
    WlfwDiscovered,
    FirmwareAuthenticated,
    CopyEngineReady,
    HtcReady,
    WmiReady,
    RadioReady,
    Scanning,
    ScanResultsReceived,
    Authenticating,
    Associating,
    Configured,
    Connected,
    Failed,
}

impl WifiLifecycleStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::PowerNotReady => "WIFI: POWER NOT READY",
            Self::PowerReady => "WIFI: POWER READY",
            Self::ModemAvailable => "WIFI: MODEM AVAILABLE",
            Self::SmemAvailable => "WIFI: SMEM AVAILABLE",
            Self::GlinkOperational => "WIFI: GLINK OPERATIONAL",
            Self::QrtrOperational => "WIFI: QRTR OPERATIONAL",
            Self::WlfwDiscovered => "WIFI: WLFW DISCOVERED",
            Self::FirmwareAuthenticated => "WIFI: FW AUTHENTICATED",
            Self::CopyEngineReady => "WIFI: COPY ENGINE READY",
            Self::HtcReady => "WIFI: HTC READY",
            Self::WmiReady => "WIFI: WMI READY",
            Self::RadioReady => "WIFI: RADIO READY",
            Self::Scanning => "WIFI: SCANNING",
            Self::ScanResultsReceived => "WIFI: SCAN RESULTS",
            Self::Authenticating => "WIFI: AUTHENTICATING",
            Self::Associating => "WIFI: ASSOCIATING",
            Self::Configured => "WIFI: CONFIGURED",
            Self::Connected => "WIFI: CONNECTED",
            Self::Failed => "WIFI: FAILED",
        }
    }
}

/// Explicit Bluetooth lifecycle stages (SP-90 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtLifecycleStage {
    PowerNotReady,
    PowerReady,
    UartInitialized,
    FirmwareLoaded,
    HciReady,
    Scanning,
    Connecting,
    Connected,
    Failed,
}

impl BtLifecycleStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::PowerNotReady => "BT: POWER NOT READY",
            Self::PowerReady => "BT: POWER READY",
            Self::UartInitialized => "BT: UART INITIALIZED",
            Self::FirmwareLoaded => "BT: FIRMWARE LOADED",
            Self::HciReady => "BT: HCI READY",
            Self::Scanning => "BT: SCANNING",
            Self::Connecting => "BT: CONNECTING",
            Self::Connected => "BT: CONNECTED",
            Self::Failed => "BT: FAILED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WirelessRuntimeSnapshot {
    pub executed_on_target: bool,
    pub cmd_db_ready: bool,
    pub cmd_db_rails_found: u8,
    pub cmd_db_shmem_phys: u64,
    pub apps_rsc_ready: bool,
    pub bt_power_rails_on: bool,
    pub wifi_power_rails_on: bool,
    pub shared_rails_active_mask: u8,
    pub bt_fw_part_found: bool,
    pub bt_fw_file_found: bool,
    pub bt_nvm_file_found: bool,
    pub bt_fw_bytes: u32,
    pub bt_nvm_bytes: u32,
    pub bt_stage: BtHwStage,
    pub bt_stage_label: &'static str,
    pub bt_detail_label: &'static str,
    pub bt_edl_soc_id: u32,
    pub bt_hci_version: u8,
    pub bt_manufacturer: u16,
    pub bt_has_bd_addr: bool,
    pub bt_bd_addr: [u8; 6],
    pub bt_se3_clks_on: bool,
    pub bt_ready: bool,
    pub smem_toc_valid: bool,
    pub modem_fw_files_found: u8,
    pub modem_elf_valid: bool,
    pub modem_runtime_label: &'static str,
    pub modem_boot_action_label: &'static str,
    pub tz_pas_modem_ok: bool,
    pub glink_ipcrtr_open: bool,
    pub servreg_wlan_pd_up: bool,
    pub qmi_wlfw_online: bool,
    pub wlfw_stage_label: &'static str,
    pub wifi_stage: WifiHwStage,
    pub wifi_stage_label: &'static str,
    pub wifi_detail_label: &'static str,
    pub wifi_ce_dma_ready: bool,
    pub wifi_ready: bool,
    pub wifi_ipv4: [u8; 4],
    pub wifi_dhcp_bound: bool,
    pub wifi_lifecycle: WifiLifecycleStage,
    pub bt_lifecycle: BtLifecycleStage,
    pub rpmh_diag_label: &'static str,
    pub smem_diag_label: &'static str,
    pub rpmh_diag_tuple: (u32, u32, u32, u32),
    pub bt_diag_tuple: (u32, u32, u32, u32),
    pub pil_diag_tuple: (u8, i32, u32, u32),
    pub pil_meta_diag: (u32, u32),
    pub pil_gcc_diag: (u32, u32, u32, u32),
    pub pil_ipc_diag: u32,
    pub w_ipc_diag_tuple: (u32, u32, u32, u32),
    pub wifi_initializing: bool,
    pub bt_initializing: bool,
}

impl WirelessRuntimeSnapshot {
    pub const fn empty() -> Self {
        Self {
            executed_on_target: false,
            cmd_db_ready: false,
            cmd_db_rails_found: 0,
            cmd_db_shmem_phys: 0,
            apps_rsc_ready: false,
            bt_power_rails_on: false,
            wifi_power_rails_on: false,
            shared_rails_active_mask: 0,
            bt_fw_part_found: false,
            bt_fw_file_found: false,
            bt_nvm_file_found: false,
            bt_fw_bytes: 0,
            bt_nvm_bytes: 0,
            bt_stage: BtHwStage::Unprobed,
            bt_stage_label: "UNPROBED (HOST)",
            bt_detail_label: "Not executed on SM7150 silicon",
            bt_edl_soc_id: 0,
            bt_hci_version: 0,
            bt_manufacturer: 0,
            bt_has_bd_addr: false,
            bt_bd_addr: [0; 6],
            bt_se3_clks_on: false,
            bt_ready: false,
            smem_toc_valid: false,
            modem_fw_files_found: 0,
            modem_elf_valid: false,
            modem_runtime_label: "UNPROBED",
            modem_boot_action_label: "NOT RUN",
            tz_pas_modem_ok: false,
            glink_ipcrtr_open: false,
            servreg_wlan_pd_up: false,
            qmi_wlfw_online: false,
            wlfw_stage_label: "WAITING SERVICE",
            wifi_stage: WifiHwStage::Unprobed,
            wifi_stage_label: "UNPROBED (HOST)",
            wifi_detail_label: "Not executed on SM7150 silicon",
            wifi_ce_dma_ready: false,
            wifi_ready: false,
            wifi_ipv4: [0; 4],
            wifi_dhcp_bound: false,
            wifi_lifecycle: WifiLifecycleStage::PowerNotReady,
            bt_lifecycle: BtLifecycleStage::PowerNotReady,
            rpmh_diag_label: "UNPROBED (HOST)",
            smem_diag_label: "SMEM UNPROBED",
            rpmh_diag_tuple: (0, 0, 0, 0),
            bt_diag_tuple: (0, 0, 0, 0),
            pil_diag_tuple: (0, 0, 0, 0),
            pil_meta_diag: (0, 0),
            pil_gcc_diag: (0, 0, 0, 0),
            pil_ipc_diag: 0,
            w_ipc_diag_tuple: (0, 0, 0, 0),
            wifi_initializing: false,
            bt_initializing: false,
        }
    }
}

#[cfg(not(test))]
mod target_rt {
    use super::*;
    use crate::drivers::geni_uart::{self, GeniSeUart, GeniUartBus, Sm7150Se3UartBus};

    // Static BSS firmware scratch buffers (zero heap allocation, zero unsafe)
    static PIL_MDT_SCRATCH: crate::sync::Spinlock<[u8; 131_072]> = crate::sync::Spinlock::new([0u8; 131_072]);
    static BT_FW_SCRATCH: crate::sync::Spinlock<[u8; 262_144]> = crate::sync::Spinlock::new([0u8; 262_144]);
    static BT_NVM_SCRATCH: crate::sync::Spinlock<[u8; 16_384]> = crate::sync::Spinlock::new([0u8; 16_384]);
    static WLAN_BDF_SCRATCH: crate::sync::Spinlock<[u8; 262_144]> = crate::sync::Spinlock::new([0u8; 262_144]);
    pub(super) static BOOT_TRACE_HOOK: crate::sync::Spinlock<Option<fn(&'static str)>> =
        crate::sync::Spinlock::new(None);

    #[inline]
    pub fn emit_boot_trace(label: &'static str) {
        if let Some(cb) = *BOOT_TRACE_HOOK.lock() {
            cb(label);
        }
    }
    use crate::drivers::qcom_ipc::{
        self, GlinkNativeClient, GlinkSmemPipePair, ModemBootAction, ModemPilSession,
        ModemPilStepResult, ModemRuntimeState, ModemWlanIpcState, ModemWlanStage,
        QrtrRouterClient, Sm7150ModemPilBackend, Sm7150SmemBus, WlfwClientStage,
    };
    use crate::drivers::rpmh::{
        self, CmdDbSummary, RpmhError, RpmhRscController, Sm7150AppsRscBus, WirelessPowerManager,
        CONSUMER_BT, CONSUMER_WIFI,
    };
    use crate::drivers::wcn3990_bt::{
        BtHwError, BtUartTransport, OwnedGeniSe3BtTransport, Wcn3990BtController,
    };
    use crate::drivers::wcn3990_wifi::{
        IcnssPlatformConfig, Sm7150IcnssHwBus, Wcn3990WifiController, WifiHwError,
    };
    use crate::drivers::wifi_net::{
        hmac_sha1, DhcpState, EapolFourWayHandshake, Pbkdf2HmacSha1State, WifiNetSession,
    };
    use crate::fs::ext4_ro;
    use crate::fs::vfat_ro::{self, BtFirmwareCatalog, Elf32ProgramHeader};
    use crate::hal::platform::ufs_hanoip::{self, UfsRoFirmwareReader};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BtAsyncPhase {
        Idle,
        PowerSettle,
        PulseOffSettle,
        PulseOnSettle,
        BootSettle,
        EdlProbe,
        EdlWaitRsp,
        SwitchBaud,
        SwitchBaudWaitRsp,
        EdlPatchConfig,
        EdlPatchConfigWaitRsp,
        UploadFwChunks,
        UploadNvmChunks,
        HciInitSteps,
    }

    #[derive(Clone, Copy)]
    pub struct WifiConnectJob {
        pub active: bool,
        pub ssid: [u8; 32],
        pub ssid_len: u8,
        pub bssid: [u8; 6],
        pub sec: Iee80211Security,
        pub has_psk: bool,
        pub pmk: Option<[u8; 32]>,
        pub pbkdf2: Option<Pbkdf2HmacSha1State>,
        pub assoc_started: bool,
        pub last_error: Option<&'static str>,
    }

    impl WifiConnectJob {
        pub const fn empty() -> Self {
            Self {
                active: false,
                ssid: [0; 32],
                ssid_len: 0,
                bssid: [0; 6],
                sec: Iee80211Security::Open,
                has_psk: false,
                pmk: None,
                pbkdf2: None,
                assoc_started: false,
                last_error: None,
            }
        }
    }

    pub struct Coordinator {
        pub power: WirelessPowerManager<Sm7150AppsRscBus>,
        pub ipc: ModemWlanIpcState,
        pub modem_runtime: ModemRuntimeState,
        pub glink_pipe: Option<GlinkSmemPipePair>,
        pub glink_client: GlinkNativeClient,
        pub qrtr: QrtrRouterClient,
        pub net_session: WifiNetSession,
        pub eapol: Option<EapolFourWayHandshake>,
        pub bt_fw_cat: BtFirmwareCatalog,
        pub bt_fw_part_found: bool,
        pub bt_ctrl: Option<Wcn3990BtController<OwnedGeniSe3BtTransport>>,
        pub wifi_ctrl: Option<Wcn3990WifiController<Sm7150IcnssHwBus>>,
        pub ce_tx_ring_phys: u64,
        pub ce_rx_ring_phys: u64,
        pub htt_dma_phys: u64,
        pub pil_session: Option<ModemPilSession>,
        pub pil_part: Option<ufs_hanoip::RoFirmwarePartition>,
        pub pil_meta_len: usize,
        pub pil_use_ext4: bool,
        pub pil_prep_pending: bool,
        pub pil_power_wait_until_ms: Option<u64>,
        pub pil_fat_dir: Option<(vfat_ro::FatVolumeInfo, u32)>,
        pub pil_ext4_dir: Option<(ext4_ro::Ext4Volume, u32)>,
        pub pil_cur_fat: Option<(u16, vfat_ro::FatFileCursor)>,
        pub pil_cur_ext4: Option<(u16, ext4_ro::Ext4FileCursor)>,
        pub wifi_bringup_active: bool,
        pub wifi_bringup_started_ms: Option<u64>,
        pub wifi_radio_init_started: bool,
        pub wifi_connect_job: WifiConnectJob,
        pub bt_bringup_pending: bool,
        pub bt_bringup_started_ms: Option<u64>,
        pub bt_async_phase: BtAsyncPhase,
        pub bt_scan_pending: bool,
        pub bt_scan_done: Option<Result<usize, &'static str>>,
        pub bt_conn_pending: bool,
        pub bt_conn_done: Option<Result<(), &'static str>>,
        pub bt_fw_len: usize,
        pub bt_nvm_len: usize,
        pub bt_nvm_raw_len: usize,
        pub bt_fw_offset: usize,
        pub bt_nvm_offset: usize,
        pub bt_oper_baud_code: u8,
        pub bt_switched_3m: bool,
        pub bt_skip_3m: bool,
        pub bt_edl_retried: bool,
        pub bt_power_wait_until_ms: Option<u64>,
        pub bt_seeded_bd_addr: Option<[u8; 6]>,
        pub wifi_scan_in_progress: bool,
        pub wifi_lifecycle: WifiLifecycleStage,
        pub bt_lifecycle: BtLifecycleStage,
        pub rpmh_err: Option<RpmhError>,
        pub smem_diag_label: &'static str,
        pub prefer_slot_b: bool,
        pub bt_uart_diag: (u32, u32, u32, u32),
        pub wlan_bdf_len: usize,
        pub dns_probe_sent: bool,
        pub snap: WirelessRuntimeSnapshot,
    }

    impl Coordinator {
        pub const fn uninit() -> Self {
            Self {
                power: WirelessPowerManager::new(RpmhRscController::new(Sm7150AppsRscBus)),
                ipc: ModemWlanIpcState::unprobed(),
                modem_runtime: ModemRuntimeState::Unprobed,
                glink_pipe: None,
                glink_client: GlinkNativeClient::new(),
                qrtr: QrtrRouterClient::new(
                    qcom_ipc::HANOIP_WLAN_MSA_PHYS_BASE as u64,
                    qcom_ipc::HANOIP_WLAN_MSA_SIZE as u32,
                ),
                net_session: WifiNetSession::new([0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD], 0x494E_444F),
                eapol: None,
                bt_fw_cat: BtFirmwareCatalog::empty(),
                bt_fw_part_found: false,
                bt_ctrl: None,
                wifi_ctrl: None,
                ce_tx_ring_phys: 0,
                ce_rx_ring_phys: 0,
                htt_dma_phys: 0,
                pil_session: None,
                pil_part: None,
                pil_meta_len: 0,
                pil_use_ext4: false,
                pil_prep_pending: false,
                pil_power_wait_until_ms: None,
                pil_fat_dir: None,
                pil_ext4_dir: None,
                pil_cur_fat: None,
                pil_cur_ext4: None,
                wifi_bringup_active: false,
                wifi_bringup_started_ms: None,
                wifi_radio_init_started: false,
                wifi_connect_job: WifiConnectJob::empty(),
                bt_bringup_pending: false,
                bt_bringup_started_ms: None,
                bt_async_phase: BtAsyncPhase::Idle,
                bt_scan_pending: false,
                bt_scan_done: None,
                bt_conn_pending: false,
                bt_conn_done: None,
                bt_fw_len: 0,
                bt_nvm_len: 0,
                bt_nvm_raw_len: 0,
                bt_fw_offset: 0,
                bt_nvm_offset: 0,
                bt_oper_baud_code: crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200,
                bt_switched_3m: false,
                bt_skip_3m: false,
                bt_edl_retried: false,
                bt_power_wait_until_ms: None,
                bt_seeded_bd_addr: None,
                wifi_scan_in_progress: false,
                wifi_lifecycle: WifiLifecycleStage::PowerNotReady,
                bt_lifecycle: BtLifecycleStage::PowerNotReady,
                rpmh_err: None,
                smem_diag_label: "SMEM UNPROBED",
                prefer_slot_b: false,
                bt_uart_diag: (0, 0, 0, 0),
                wlan_bdf_len: 0,
                dns_probe_sent: false,
                snap: WirelessRuntimeSnapshot::empty(),
            }
        }

        pub fn refresh_snapshot(&mut self) {
            self.snap.executed_on_target = true;
            self.snap.cmd_db_ready = self.power.rsc.cmd_db.valid;
            self.snap.cmd_db_rails_found = self.power.rsc.cmd_db.found_vrm_count() as u8;
            self.snap.cmd_db_shmem_phys = self.power.rsc.cmd_db.shmem_phys;
            self.snap.apps_rsc_ready = self.power.rsc.drv_id_raw != 0;
            self.snap.bt_power_rails_on = self.power.is_bt_powered();
            self.snap.wifi_power_rails_on = self.power.is_wifi_powered();
            let mut mask = 0u8;
            if self.snap.bt_power_rails_on {
                mask |= CONSUMER_BT;
            }
            if self.snap.wifi_power_rails_on {
                mask |= CONSUMER_WIFI;
            }
            self.snap.shared_rails_active_mask = mask;
            self.snap.bt_fw_part_found = self.bt_fw_part_found;
            self.snap.bt_fw_file_found = self.bt_fw_cat.fw_file_found;
            self.snap.bt_nvm_file_found = self.bt_fw_cat.nvm_file_found;
            self.snap.bt_fw_bytes = self.bt_fw_cat.fw_size;
            self.snap.bt_nvm_bytes = self.bt_fw_cat.nvm_size;
            self.snap.smem_toc_valid = self.ipc.smem.valid;
            self.snap.modem_fw_files_found = self.ipc.modem_fw_files_found;
            self.snap.modem_runtime_label = self.modem_runtime.label();
            self.snap.tz_pas_modem_ok = self.ipc.tz_pas_supported;
            self.snap.glink_ipcrtr_open = self.ipc.glink_ipcrtr_open;
            self.snap.servreg_wlan_pd_up = self.ipc.servreg_wlan_pd_up;
            self.snap.qmi_wlfw_online = self.ipc.wlfw_endpoint.online && self.qrtr.wlfw.stage.is_ready();
            self.snap.wlfw_stage_label = match self.qrtr.wlfw.stage {
                WlfwClientStage::WaitingService => "WAIT WLFW SVC",
                WlfwClientStage::IndRegisterSent | WlfwClientStage::IndRegistered => "WLFW IND_REG",
                WlfwClientStage::HostCapSent | WlfwClientStage::HostCapDone => "WLFW HOST_CAP",
                WlfwClientStage::CapSent | WlfwClientStage::CapReceived => "WLFW CAP",
                WlfwClientStage::BdfSent | WlfwClientStage::BdfDone => "WLFW BDF DNLD",
                WlfwClientStage::CalReportSent => "WLFW CAL_RPT",
                WlfwClientStage::MsaInfoSent | WlfwClientStage::MsaInfoAcked => "WLFW MSA_INFO",
                WlfwClientStage::MsaReadySent
                | WlfwClientStage::MsaReadyAcked
                | WlfwClientStage::WaitingFwReadyInd => "WLFW MSA_READY",
                WlfwClientStage::WlanCfgSent | WlfwClientStage::WlanCfgAcked => "WLFW WLAN_CFG",
                WlfwClientStage::WlanModeSent => "WLFW WLAN_MODE",
                WlfwClientStage::Ready => "WLFW READY",
                WlfwClientStage::Error(_) => "WLFW QMI ERR",
            };
            self.snap.wifi_ce_dma_ready =
                self.ce_tx_ring_phys != 0 && self.ce_rx_ring_phys != 0 && self.htt_dma_phys != 0;
            self.snap.wifi_ipv4 = self.net_session.ip_addr;
            self.snap.wifi_dhcp_bound = self.net_session.dhcp_state == DhcpState::Bound;
            if let Some(bt) = self.bt_ctrl.as_ref() {
                self.snap.bt_stage = bt.stage;
                self.snap.bt_stage_label = bt.stage.short_label();
                self.snap.bt_edl_soc_id = bt.edl_soc_id;
                self.snap.bt_hci_version = bt.hci_version;
                self.snap.bt_manufacturer = bt.manufacturer;
                self.snap.bt_has_bd_addr = bt.has_bd_addr;
                self.snap.bt_bd_addr = bt.local_bd_addr;
                self.snap.bt_ready = matches!(
                    bt.stage,
                    BtHwStage::HciReady | BtHwStage::Scanning | BtHwStage::Connecting | BtHwStage::Connected
                );
                self.snap.bt_detail_label = match bt.last_error {
                    Some(e) => e.as_str(),
                    None => bt.stage.short_label(),
                };
                self.bt_lifecycle = match bt.stage {
                    BtHwStage::Unprobed | BtHwStage::DtbValidated => BtLifecycleStage::PowerNotReady,
                    BtHwStage::PowerEnabling => BtLifecycleStage::PowerReady,
                    BtHwStage::UartReadyControllerSilent => BtLifecycleStage::UartInitialized,
                    BtHwStage::EdlVersionVerified
                    | BtHwStage::FirmwareLoading
                    | BtHwStage::NvmPatchApplied
                    | BtHwStage::HciResetDone => BtLifecycleStage::FirmwareLoaded,
                    BtHwStage::HciReady => BtLifecycleStage::HciReady,
                    BtHwStage::Scanning => BtLifecycleStage::Scanning,
                    BtHwStage::Connecting => BtLifecycleStage::Connecting,
                    BtHwStage::Connected => BtLifecycleStage::Connected,
                };
                self.snap.bt_lifecycle = self.bt_lifecycle;
            }
            if let Some(wf) = self.wifi_ctrl.as_ref() {
                self.snap.wifi_stage = wf.stage;
                self.snap.wifi_stage_label = wf.stage.short_label();
                self.snap.wifi_ready = matches!(
                    wf.stage,
                    WifiHwStage::WmiReady
                        | WifiHwStage::RadioReady
                        | WifiHwStage::Scanning
                        | WifiHwStage::ScanResultsReceived
                        | WifiHwStage::Authenticating
                        | WifiHwStage::Connected
                );
                self.wifi_lifecycle = if !self.snap.wifi_power_rails_on {
                    WifiLifecycleStage::PowerNotReady
                } else {
                    match wf.stage {
                        WifiHwStage::Unprobed => WifiLifecycleStage::PowerNotReady,
                        WifiHwStage::PowerDependenciesReady => WifiLifecycleStage::PowerReady,
                        WifiHwStage::ModemRuntimeAvailable => WifiLifecycleStage::ModemAvailable,
                        WifiHwStage::SmemAvailable => WifiLifecycleStage::SmemAvailable,
                        WifiHwStage::GlinkOperational => WifiLifecycleStage::GlinkOperational,
                        WifiHwStage::QrtrOperational => WifiLifecycleStage::QrtrOperational,
                        WifiHwStage::WlfwServiceDiscovered => WifiLifecycleStage::WlfwDiscovered,
                        WifiHwStage::FirmwareAuthenticated => WifiLifecycleStage::FirmwareAuthenticated,
                        WifiHwStage::CopyEngineReady => WifiLifecycleStage::CopyEngineReady,
                        WifiHwStage::HtcReady => WifiLifecycleStage::HtcReady,
                        WifiHwStage::WmiReady => WifiLifecycleStage::WmiReady,
                        WifiHwStage::RadioReady => WifiLifecycleStage::RadioReady,
                        WifiHwStage::Scanning => WifiLifecycleStage::Scanning,
                        WifiHwStage::ScanResultsReceived => WifiLifecycleStage::ScanResultsReceived,
                        WifiHwStage::Authenticating => WifiLifecycleStage::Authenticating,
                        WifiHwStage::Connected => {
                            if self.snap.wifi_dhcp_bound {
                                WifiLifecycleStage::Configured
                            } else {
                                WifiLifecycleStage::Connected
                            }
                        }
                    }
                };
                self.snap.wifi_lifecycle = self.wifi_lifecycle;
                self.snap.wifi_detail_label = if matches!(wf.last_error, Some(WifiHwError::ModemMsaQmiPending))
                    || (self.wifi_bringup_active && wf.last_error.is_none() && !self.snap.wifi_ready)
                {
                    if !self.ipc.smem.valid {
                        self.smem_diag_label
                    } else if self.pil_session.is_some() || self.modem_runtime != ModemRuntimeState::ModemOnline {
                        self.snap.modem_boot_action_label
                    } else if !self.ipc.glink_ipcrtr_open {
                        "MODEM UP / WAIT GLINK"
                    } else if !self.ipc.wlfw_endpoint.online {
                        "GLINK OPEN / WAIT WLFW"
                    } else {
                        self.snap.wlfw_stage_label
                    }
                } else {
                    match wf.last_error {
                        Some(e) => e.as_str(),
                        None => self.ipc.stage.short_label(),
                    }
                };
            }
            self.snap.wifi_initializing = self.wifi_bringup_active && !self.snap.wifi_ready;
            self.snap.bt_initializing = self.bt_bringup_pending && !self.snap.bt_ready;
            let rails_n = (self.snap.cmd_db_rails_found as u32) & 0xFF;
            let ab_mask = ((self.power.rsc.cmd_db.arc_bcm_mask as u32) & 0xFF) << 8;
            let diag_w1 = rails_n | ab_mask | ((self.power.rsc.last_tcs0_st & 0xFFFF) << 16);
            let diag_w3 = self.power.rsc.last_exec_diag;
            self.snap.rpmh_diag_tuple = (
                self.power.rsc.drv_id_raw,
                diag_w1,
                self.snap.cmd_db_shmem_phys as u32,
                diag_w3,
            );
            self.snap.bt_diag_tuple = self.bt_uart_diag;
            self.snap.pil_diag_tuple = qcom_ipc::last_pil_diag_tuple();
            use crate::hal::platform::hanoip_resources::{DeviceId, DeviceLifecycle, record_device_state};
            let bt_lc = if self.snap.bt_ready {
                DeviceLifecycle::Operational
            } else if self.bt_ctrl.as_ref().is_some_and(|b| b.last_error.is_some()) {
                DeviceLifecycle::Error
            } else if self.bt_bringup_pending {
                DeviceLifecycle::Initializing
            } else {
                DeviceLifecycle::Discovered
            };
            let bt_code = self
                .bt_ctrl
                .as_ref()
                .map_or(0, |b| if b.last_evt_hdr != 0 { b.last_evt_hdr } else { b.stage as u32 });
            record_device_state(DeviceId::Wcn3990Bt, bt_lc, bt_code);
            let wifi_lc = if self.snap.wifi_ready {
                DeviceLifecycle::Operational
            } else if self.wifi_ctrl.as_ref().is_some_and(|w| w.last_error.is_some()) {
                DeviceLifecycle::Error
            } else if self.wifi_bringup_active {
                DeviceLifecycle::Initializing
            } else {
                DeviceLifecycle::Discovered
            };
            let wifi_code = self
                .wifi_ctrl
                .as_ref()
                .map_or(0, |w| ((w.stage as u32) << 16) | (self.ipc.stage as u32 & 0xFFFF));
            record_device_state(DeviceId::Wcn3990Wifi, wifi_lc, wifi_code);
            let qmi_svcs = self.qrtr.online_service_count();
            let modem_lc = if self.modem_runtime == ModemRuntimeState::ModemOnline && (self.qrtr.modem_qmi.dms_ok || qmi_svcs > 0) {
                DeviceLifecycle::Operational
            } else if matches!(self.modem_runtime, ModemRuntimeState::ModemCrashed(_)) {
                DeviceLifecycle::Error
            } else if self.pil_session.is_some() || self.modem_runtime == ModemRuntimeState::ModemOnline {
                DeviceLifecycle::Initializing
            } else {
                DeviceLifecycle::Discovered
            };
            record_device_state(
                DeviceId::ModemQmi,
                modem_lc,
                ((qmi_svcs as u32) << 16)
                    | ((self.qrtr.modem_qmi.dms_ok as u32) << 8)
                    | (self.qrtr.modem_qmi.sim_slots_present as u32),
            );
            self.snap.pil_meta_diag = qcom_ipc::last_pil_meta_diag();
            self.snap.pil_gcc_diag = qcom_ipc::last_pil_gcc_diag();
            self.snap.pil_ipc_diag = qcom_ipc::last_pil_ipc_diag();
            self.snap.w_ipc_diag_tuple = (
                self.glink_client.rx_frames,
                (self.qrtr.hello_received as u32)
                    | ((self.qrtr.online_service_count() as u32) << 8),
                self.qrtr.total_new_servers,
                self.snap.pil_ipc_diag,
            );
            self.snap.smem_diag_label = self.smem_diag_label;
            let ord = core::sync::atomic::Ordering::Acquire;
            self.snap.rpmh_diag_label = if !rpmh::APPS_RSC_MAPPED.load(ord) {
                "RPMh: apps_rsc UNMAPPED"
            } else if !rpmh::CMD_DB_PTR_MAPPED.load(ord) {
                "RPMh: cmd_db_ptr UNMAPPED"
            } else if !rpmh::CMD_DB_DATA_MAPPED.load(ord) {
                "RPMh: cmd_db_data UNMAPPED"
            } else if !self.snap.apps_rsc_ready || self.power.rsc.drv_id_raw == u32::MAX {
                "RPMh: apps_rsc DRV_ID INVALID"
            } else if !self.snap.cmd_db_ready {
                self.rpmh_err.map_or("RPMh: CMD-DB INVALID", |e| e.as_str())
            } else if self.snap.cmd_db_rails_found == 0 {
                "RPMh: CMD-DB 0/6 VRM FOUND"
            } else if let Some(e) = self.rpmh_err {
                e.as_str()
            } else {
                "CMD-DB + apps_rsc TCS Live"
            };
        }
    }

    pub static HANOIP_WIRELESS: crate::sync::Spinlock<Coordinator> =
        crate::sync::Spinlock::new(Coordinator::uninit());

    pub fn delay_ms_with_wdt(ms: u32) {
        if ms == 0 {
            return;
        }
        #[cfg(target_arch = "aarch64")]
        {
            let freq: u64;
            // SAFETY: Reading EL0 counter frequency/count is side-effect free on AArch64.
            unsafe {
                core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
            }
            let per_ms = (freq / 1000).max(19_200);
            for _ in 0..ms {
                let start: u64;
                unsafe {
                    core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
                }
                loop {
                    let now: u64;
                    unsafe {
                        core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
                    }
                    if now.wrapping_sub(start) >= per_ms {
                        break;
                    }
                    core::hint::spin_loop();
                }
                crate::hal::platform::qcom_watchdog::pet();
            }
        }
    }

    pub fn make_snonce(bssid: [u8; 6], spa: [u8; 6]) -> [u8; 32] {
        let mut seed = [0u8; 20];
        seed[..6].copy_from_slice(&bssid);
        seed[6..12].copy_from_slice(&spa);
        #[cfg(target_arch = "aarch64")]
        let ticks: u64 = unsafe {
            let v: u64;
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) v, options(nomem, nostack));
            v
        };
        #[cfg(not(target_arch = "aarch64"))]
        let ticks: u64 = 0x494E_444F_5353_4E4F;
        seed[12..20].copy_from_slice(&ticks.to_le_bytes());
        let h1 = hmac_sha1(&seed, b"IndOS-WPA2-SNonce-0");
        let h2 = hmac_sha1(&h1, b"IndOS-WPA2-SNonce-1");
        let mut out = [0u8; 32];
        out[..20].copy_from_slice(&h1);
        out[20..32].copy_from_slice(&h2[..12]);
        out
    }

    fn format_modem_b_ext(seg_idx: u16, out: &mut [u8; 10]) -> &str {
        out[..7].copy_from_slice(b"modem.b");
        out[7] = b'0' + ((seg_idx / 10) % 10) as u8;
        out[8] = b'0' + (seg_idx % 10) as u8;
        out[9] = 0;
        core::str::from_utf8(&out[..9]).unwrap_or("modem.b00")
    }

    pub fn begin_shared_power_and_pil(coord: &mut Coordinator) {
        if !coord.power.rsc.cmd_db.valid || coord.power.rsc.drv_id_raw == 0 {
            emit_boot_trace("W-IPC P0: RPMH DB...");
            let db = match rpmh::find_and_parse_live_cmd_db() {
                Ok(d) => d,
                Err(e) => {
                    coord.rpmh_err = Some(e);
                    CmdDbSummary::empty()
                }
            };
            if let Err(e) = coord.power.rsc.init(db) {
                coord.rpmh_err = Some(e);
            }
        }

        // Assert shared wireless + modem proxy rails before probing/booting modem IPC
        let was_pwr = coord.power.is_wifi_powered();
        emit_boot_trace("W-IPC P1: RPMH PROXY...");
        let proxy_res = coord.power.power_up_modem_proxy();
        let proxy_ok = proxy_res.is_ok();
        emit_boot_trace("W-IPC P2: RPMH WIFI...");
        let wifi_res = coord.power.power_up_wifi();
        let wifi_ok = wifi_res.is_ok();
        if let Err(e) = proxy_res {
            coord.rpmh_err = Some(e);
        } else if let Err(e) = wifi_res {
            coord.rpmh_err = Some(e);
        } else {
            coord.rpmh_err = None;
        }
        if !was_pwr && (proxy_ok || wifi_ok) {
            delay_ms_with_wdt(10);
        }
        if !proxy_ok || !wifi_ok {
            coord.snap.modem_boot_action_label =
                coord.rpmh_err.map_or("PIL SKIP: RPMH PWR ERR", |e| e.as_str());
            coord.wifi_bringup_active = false;
            return;
        }

        if coord.pil_session.is_some() {
            coord.wifi_bringup_active = true;
            return;
        }

        emit_boot_trace("W-IPC P3: SMEM READ...");
        let smem_bus = Sm7150SmemBus;
        coord.smem_diag_label = qcom_ipc::diagnose_smem_state(&smem_bus);
        let (runtime_state, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
        coord.modem_runtime = runtime_state;
        coord.ipc.smem = toc;
        coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
        emit_boot_trace("W-IPC P4: TZ PAS SMC...");
        coord.ipc.tz_pas_supported = qcom_ipc::query_tz_pas_modem_supported();

        match runtime_state {
            ModemRuntimeState::ModemOnline => {
                coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
            }
            ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
                coord.ipc.stage = ModemWlanStage::SmemUnmappedOrBlank;
                coord.snap.modem_boot_action_label = "SMEM UNAVAILABLE";
                coord.wifi_bringup_active = false;
                return;
            }
            ModemRuntimeState::ModemCrashed(_) => {
                coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
                coord.snap.modem_boot_action_label = "MODEM CRASHED";
                coord.wifi_bringup_active = false;
                return;
            }
            ModemRuntimeState::ModemOffline => {
                coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
                coord.snap.modem_boot_action_label = "MODEM OFFLINE";
            }
            ModemRuntimeState::PendingSubsystemStart => {
                coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                coord.snap.modem_boot_action_label = "PENDING (STARTING UP)";
            }
        }

        // Scan active slot `modem_a`/`modem_b` (EXT4 or FAT) to cache BDF and stage modem PIL metadata
        if coord.wlan_bdf_len == 0 || coord.modem_runtime == ModemRuntimeState::ModemOffline {
            let modem_names: [&str; 4] = if coord.prefer_slot_b {
                ["modem_b", "modem_a", "modem", "vendor_firmware_mnt"]
            } else {
                ["modem_a", "modem_b", "modem", "vendor_firmware_mnt"]
            };
            emit_boot_trace("W-IPC P5: UFS MODEM...");
            if let Some(modem_part) = ufs_hanoip::find_ro_firmware_partition(&modem_names) {
                coord.pil_part = Some(modem_part);
                let mut reader = UfsRoFirmwareReader { part: modem_part };
                emit_boot_trace("W-IPC P6: FS SCAN...");
                let use_ext4 = ext4_ro::is_ext4(&mut reader);
                let pres_res = if use_ext4 {
                    ext4_ro::scan_modem_wlan_firmware_presence(&mut reader)
                } else {
                    vfat_ro::scan_modem_wlan_firmware_presence(&mut reader)
                };
                if let Ok((cnt, elf_opt)) = pres_res {
                    coord.ipc.modem_fw_files_found = cnt;
                    coord.snap.modem_elf_valid = elf_opt.is_some();
                }

                if coord.wlan_bdf_len == 0 {
                    emit_boot_trace("W-IPC P6B: BDF READ...");
                    let mut bdf_buf = WLAN_BDF_SCRATCH.lock();
                    const BDF_CANDIDATES: [&str; 3] = ["bdwlan_hanoip_ipa.bin", "bdwlan.bin", "bdwlan_hanoip.bin"];
                    if use_ext4 {
                        if let Ok((vol, dir_ino)) = ext4_ro::open_image_directory(&mut reader) {
                            for &cand in &BDF_CANDIDATES {
                                if let Ok(len) = ext4_ro::read_named_file_in_dir(&mut reader, &vol, dir_ino, cand, &mut *bdf_buf) {
                                    if len > 0 && len <= bdf_buf.len() {
                                        coord.wlan_bdf_len = len;
                                        break;
                                    }
                                }
                            }
                        }
                    } else if let Ok((vol, dir_clus)) = vfat_ro::open_image_directory(&mut reader) {
                        for &cand in &BDF_CANDIDATES {
                            if let Ok(len) = vfat_ro::read_named_file_in_dir(&mut reader, &vol, dir_clus, cand, &mut *bdf_buf) {
                                if len > 0 && len <= bdf_buf.len() {
                                    coord.wlan_bdf_len = len;
                                    break;
                                }
                            }
                        }
                    }
                    crate::hal::platform::qcom_watchdog::pet();
                }

                if coord.modem_runtime == ModemRuntimeState::ModemOffline {
                    if !coord.ipc.tz_pas_supported {
                        coord.snap.modem_boot_action_label = "TZ PAS UNSUPPORTED";
                        coord.wifi_bringup_active = false;
                        return;
                    }
                    let mut mdt_buf = PIL_MDT_SCRATCH.lock();
                    let mdt_load = if use_ext4 {
                        match ext4_ro::open_image_directory(&mut reader) {
                            Ok((vol, dir_ino)) => {
                                match ext4_ro::read_named_file_in_dir(&mut reader, &vol, dir_ino, "modem.mdt", &mut *mdt_buf) {
                                    Ok(len) => Ok((None, Some((vol, dir_ino)), len)),
                                    Err(_) => Err("MODEM.MDT NOT FOUND"),
                                }
                            }
                            Err(_) => Err("MODEM EXT4 DIR ERR"),
                        }
                    } else {
                        match vfat_ro::open_image_directory(&mut reader) {
                            Ok((vol, dir_clus)) => {
                                match vfat_ro::read_named_file_in_dir(&mut reader, &vol, dir_clus, "modem.mdt", &mut *mdt_buf) {
                                    Ok(len) => Ok((Some((vol, dir_clus)), None, len)),
                                    Err(_) => Err("MODEM.MDT NOT FOUND"),
                                }
                            }
                            Err(_) => Err("MODEM FS OPEN ERR"),
                        }
                    };
                    match mdt_load {
                        Err(lbl) => {
                            coord.snap.modem_boot_action_label = lbl;
                            coord.wifi_bringup_active = false;
                            return;
                        }
                        Ok((fat_dir, ext4_dir, mdt_len)) => {
                            let mut phdrs = [Elf32ProgramHeader::empty(); 64];
                            if let Ok((ehdr, ph_count)) = vfat_ro::parse_elf32_program_headers(&mdt_buf[..mdt_len], &mut phdrs) {
                                coord.snap.modem_elf_valid = true;
                                let mut seg_tuples = [(0u16, 0u32, 0u32, 0u32, 0u32, 0u32); 64];
                                let mut hash_seg_opt: Option<(u16, usize)> = None;
                                for i in 0..ph_count {
                                    let p = phdrs[i];
                                    seg_tuples[i] = (p.index, p.p_type, p.p_paddr, p.p_filesz, p.p_memsz, p.p_flags);
                                    if (p.p_flags & vfat_ro::QCOM_MDT_TYPE_MASK) == vfat_ro::QCOM_MDT_TYPE_HASH && p.p_filesz > 0 {
                                        hash_seg_opt = Some((p.index, p.p_filesz as usize));
                                    }
                                }
                                let hdr_tbl_len = (ehdr.e_phoff as usize).saturating_add(ph_count.saturating_mul(ehdr.e_phentsize as usize));
                                let mut meta_len = mdt_len;
                                if let Some((hash_idx, hash_filesz)) = hash_seg_opt {
                                    if ehdr.e_phoff == 52
                                        && ehdr.e_phentsize == 32
                                        && hdr_tbl_len <= mdt_len
                                        && hdr_tbl_len.saturating_add(hash_filesz) <= mdt_buf.len()
                                    {
                                        let mut hname_buf = [0u8; 10];
                                        let hash_name = format_modem_b_ext(hash_idx, &mut hname_buf);
                                        let dst = &mut mdt_buf[hdr_tbl_len..hdr_tbl_len + hash_filesz];
                                        let hash_read = if let Some((ref vol, dir_ino)) = ext4_dir {
                                            ext4_ro::stream_named_file_in_dir(&mut reader, vol, dir_ino, hash_name, |off, chunk| {
                                                crate::hal::platform::qcom_watchdog::pet();
                                                let end = off.saturating_add(chunk.len());
                                                if end <= dst.len() {
                                                    dst[off..end].copy_from_slice(chunk);
                                                    Ok(())
                                                } else {
                                                    Err(vfat_ro::VfatRoError::BufferTooSmall)
                                                }
                                            })
                                            .ok()
                                        } else if let Some((ref vol, dir_clus)) = fat_dir {
                                            vfat_ro::stream_named_file_in_dir(&mut reader, vol, dir_clus, hash_name, |off, chunk| {
                                                crate::hal::platform::qcom_watchdog::pet();
                                                let end = off.saturating_add(chunk.len());
                                                if end <= dst.len() {
                                                    dst[off..end].copy_from_slice(chunk);
                                                    Ok(())
                                                } else {
                                                    Err(vfat_ro::VfatRoError::BufferTooSmall)
                                                }
                                            })
                                            .ok()
                                        } else {
                                            None
                                        };
                                        if hash_read == Some(hash_filesz) {
                                            meta_len = hdr_tbl_len + hash_filesz;
                                        }
                                    }
                                }
                                coord.pil_meta_len = meta_len;
                                coord.pil_use_ext4 = use_ext4;
                                coord.pil_fat_dir = fat_dir;
                                coord.pil_ext4_dir = ext4_dir;
                                coord.pil_cur_fat = None;
                                coord.pil_cur_ext4 = None;
                                coord.pil_session = Some(ModemPilSession::new(&seg_tuples[..ph_count]));
                                coord.snap.modem_boot_action_label = "PIL: ELF STAGED";
                                coord.wifi_bringup_active = true;
                            } else {
                                coord.snap.modem_boot_action_label = "MODEM.MDT ELF ERR";
                                coord.wifi_bringup_active = false;
                                return;
                            }
                        }
                    }
                }
            } else if coord.modem_runtime == ModemRuntimeState::ModemOffline {
                coord.snap.modem_boot_action_label = "NO MODEM UFS PART";
                coord.wifi_bringup_active = false;
                return;
            }
        }

        if matches!(
            coord.modem_runtime,
            ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
        ) || coord.pil_session.is_some()
        {
            coord.wifi_bringup_active = true;
        }
    }

    fn map_vfat_or_cb_err(
        vfat_err: vfat_ro::VfatRoError,
        cb_err: Option<qcom_ipc::IpcError>,
    ) -> qcom_ipc::IpcError {
        if let Some(e) = cb_err {
            return e;
        }
        match vfat_err {
            vfat_ro::VfatRoError::FileNotFound => qcom_ipc::IpcError::ItemNotFound,
            vfat_ro::VfatRoError::CorruptClusterChain => qcom_ipc::IpcError::InvalidFrame,
            vfat_ro::VfatRoError::BufferTooSmall => qcom_ipc::IpcError::NoSpace,
            vfat_ro::VfatRoError::Io(_) => qcom_ipc::IpcError::FirmwareLoadFailed,
            _ => qcom_ipc::IpcError::InvalidSmemHeader,
        }
    }

    pub fn step_modem_pil_once(coord: &mut Coordinator) -> bool {
        let Some(mut sess) = coord.pil_session.take() else {
            return false;
        };
        let modem_names: [&str; 4] = if coord.prefer_slot_b {
            ["modem_b", "modem_a", "modem", "vendor_firmware_mnt"]
        } else {
            ["modem_a", "modem_b", "modem", "vendor_firmware_mnt"]
        };
        let modem_part = match coord.pil_part {
            Some(p) => p,
            None => {
                let Some(p) = ufs_hanoip::find_ro_firmware_partition(&modem_names) else {
                    coord.snap.modem_boot_action_label = "NO MODEM UFS PART";
                    coord.wifi_bringup_active = false;
                    return true;
                };
                coord.pil_part = Some(p);
                p
            }
        };
        let mut reader = UfsRoFirmwareReader { part: modem_part };
        emit_boot_trace("PIL: OPEN DIR...");
        let ext4_dir = if coord.pil_use_ext4 {
            if coord.pil_ext4_dir.is_none() {
                coord.pil_ext4_dir = ext4_ro::open_image_directory(&mut reader).ok();
            }
            coord.pil_ext4_dir
        } else {
            None
        };
        let fat_dir = if !coord.pil_use_ext4 {
            if coord.pil_fat_dir.is_none() {
                coord.pil_fat_dir = vfat_ro::open_image_directory(&mut reader).ok();
            }
            coord.pil_fat_dir
        } else {
            None
        };
        let mut cur_fat = coord.pil_cur_fat.take();
        let mut cur_ext4 = coord.pil_cur_ext4.take();
        let smem_bus = Sm7150SmemBus;
        let mut pil = Sm7150ModemPilBackend;
        emit_boot_trace(sess.phase_diag_label());
        let mut step_res = Ok(ModemPilStepResult::Continue {
            segments_loaded: sess.loaded_segs,
            bytes_loaded: sess.loaded_bytes,
        });
        for sub_idx in 0..4usize {
            if sub_idx > 0
                && !matches!(
                    sess.phase_diag_label(),
                    "PIL: LOADING SEGMENTS" | "PIL: ZEROING BSS TAIL" | "PIL: FLUSHING CACHE"
                )
            {
                break;
            }
            step_res = {
                let mdt_buf = PIL_MDT_SCRATCH.lock();
                let meta_end = coord.pil_meta_len.min(mdt_buf.len());
                sess.step(
                    &smem_bus,
                    &mut pil,
                    &mdt_buf[..meta_end],
                    |seg_idx, range_start, range_len, _filesz, cb| {
                        let mut name_buf = [0u8; 10];
                        let seg_name = format_modem_b_ext(seg_idx, &mut name_buf);
                        if let Some((ref vol, dir_ino)) = ext4_dir {
                            let cursor_ok = cur_ext4
                                .as_ref()
                                .is_some_and(|(id, c)| *id == seg_idx && c.cur_off == range_start && !c.done);
                            if !cursor_ok && range_start == 0 {
                                if sub_idx == 0 {
                                    emit_boot_trace("PIL: EXT4 CURSOR...");
                                }
                                cur_ext4 = ext4_ro::open_file_cursor_in_dir(&mut reader, vol, dir_ino, seg_name)
                                    .ok()
                                    .map(|c| (seg_idx, c));
                            }
                            if let Some((id, ref mut c)) = cur_ext4 {
                                if id == seg_idx && c.cur_off == range_start {
                                    if sub_idx == 0 {
                                        emit_boot_trace("PIL: EXT4 READ/CPY...");
                                    }
                                    let mut cb_err: Option<qcom_ipc::IpcError> = None;
                                    match c.read_next_chunk(&mut reader, vol, range_len, |off, chunk| {
                                        crate::hal::platform::qcom_watchdog::pet();
                                        if let Err(e) = cb(off, chunk) {
                                            cb_err = Some(e);
                                            return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                        }
                                        Ok(())
                                    }) {
                                        Ok(n) => {
                                            if c.done {
                                                cur_ext4 = None;
                                            }
                                            return Ok(n);
                                        }
                                        Err(ve) => {
                                            cur_ext4 = None;
                                            return Err(map_vfat_or_cb_err(ve, cb_err));
                                        }
                                    }
                                }
                            }
                            cur_ext4 = None;
                            if sub_idx == 0 {
                                emit_boot_trace("PIL: EXT4 STREAM...");
                            }
                            let mut cb_err: Option<qcom_ipc::IpcError> = None;
                            ext4_ro::stream_named_file_range_in_dir(
                                &mut reader,
                                vol,
                                dir_ino,
                                seg_name,
                                range_start,
                                range_len,
                                |off, chunk| {
                                    crate::hal::platform::qcom_watchdog::pet();
                                    if let Err(e) = cb(off, chunk) {
                                        cb_err = Some(e);
                                        return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                    }
                                    Ok(())
                                },
                            )
                            .map_err(|ve| map_vfat_or_cb_err(ve, cb_err))
                        } else if let Some((ref vol, dir_clus)) = fat_dir {
                            let cursor_ok = cur_fat
                                .as_ref()
                                .is_some_and(|(id, c)| *id == seg_idx && c.cur_off == range_start && !c.done);
                            if !cursor_ok && range_start == 0 {
                                if sub_idx == 0 {
                                    emit_boot_trace("PIL: FAT CURSOR...");
                                }
                                cur_fat = vfat_ro::open_file_cursor_in_dir(&mut reader, vol, dir_clus, seg_name)
                                    .ok()
                                    .map(|c| (seg_idx, c));
                            }
                            if let Some((id, ref mut c)) = cur_fat {
                                if id == seg_idx && c.cur_off == range_start {
                                    if sub_idx == 0 {
                                        emit_boot_trace("PIL: FAT READ/CPY...");
                                    }
                                    let mut cb_err: Option<qcom_ipc::IpcError> = None;
                                    match c.read_next_chunk(&mut reader, vol, range_len, |off, chunk| {
                                        crate::hal::platform::qcom_watchdog::pet();
                                        if let Err(e) = cb(off, chunk) {
                                            cb_err = Some(e);
                                            return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                        }
                                        Ok(())
                                    }) {
                                        Ok(n) => {
                                            if c.done {
                                                cur_fat = None;
                                            }
                                            return Ok(n);
                                        }
                                        Err(ve) => {
                                            cur_fat = None;
                                            return Err(map_vfat_or_cb_err(ve, cb_err));
                                        }
                                    }
                                }
                            }
                            cur_fat = None;
                            if sub_idx == 0 {
                                emit_boot_trace("PIL: FAT STREAM...");
                            }
                            let mut cb_err: Option<qcom_ipc::IpcError> = None;
                            vfat_ro::stream_named_file_range_in_dir(
                                &mut reader,
                                vol,
                                dir_clus,
                                seg_name,
                                range_start,
                                range_len,
                                |off, chunk| {
                                    crate::hal::platform::qcom_watchdog::pet();
                                    if let Err(e) = cb(off, chunk) {
                                        cb_err = Some(e);
                                        return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                    }
                                    Ok(())
                                },
                            )
                            .map_err(|ve| map_vfat_or_cb_err(ve, cb_err))
                        } else {
                            Err(qcom_ipc::IpcError::FirmwareLoadFailed)
                        }
                    },
                )
            };
            if !matches!(step_res, Ok(ModemPilStepResult::Continue { .. })) {
                break;
            }
        }
        coord.pil_cur_fat = cur_fat;
        coord.pil_cur_ext4 = cur_ext4;

        match step_res {
            Ok(ModemPilStepResult::Continue { .. }) => {
                coord.snap.modem_boot_action_label = sess.phase_diag_label();
                coord.pil_session = Some(sess);
                coord.snap.pil_diag_tuple = qcom_ipc::last_pil_diag_tuple();
                coord.snap.pil_ipc_diag = qcom_ipc::last_pil_ipc_diag();
                true
            }
            Ok(ModemPilStepResult::Completed(action)) => {
                match action {
                    ModemBootAction::BootedViaTzPas { .. } => {
                        coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                        coord.modem_runtime = ModemRuntimeState::ModemOnline;
                        coord.snap.modem_boot_action_label = "BOOTED VIA TZ PAS";
                    }
                    ModemBootAction::SkippedAlreadyOnline => {
                        coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                        coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
                    }
                    ModemBootAction::DeferredStillStarting => {
                        coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                        coord.snap.modem_boot_action_label = "MODEM STARTING (DEFER)";
                    }
                    ModemBootAction::ModemCrashed(_) => {
                        coord.snap.modem_boot_action_label = "PIL: MODEM CRASHED";
                        coord.wifi_bringup_active = false;
                    }
                    ModemBootAction::SmemUnavailable => {
                        coord.snap.modem_boot_action_label = "PIL: SMEM UNAVAIL";
                        coord.wifi_bringup_active = false;
                    }
                }
                true
            }
            Err(_) => {
                coord.ipc.stage = ModemWlanStage::ModemElfLoadedNeedTzAuth;
                coord.snap.modem_boot_action_label = qcom_ipc::modem_pil_failure_label();
                coord.snap.pil_diag_tuple = qcom_ipc::last_pil_diag_tuple();
                coord.snap.pil_ipc_diag = qcom_ipc::last_pil_ipc_diag();
                coord.wifi_bringup_active = false;
                if let Some(wf) = coord.wifi_ctrl.as_mut() {
                    wf.last_error = Some(WifiHwError::ModemMsaQmiPending);
                }
                true
            }
        }
    }

    /// Runs one non-blocking slice of Modem PIL / GLINK / QRTR / WLFW / Wi-Fi radio bring-up.
    pub fn step_wireless_bringup_tick(coord: &mut Coordinator) -> bool {
        if coord.pil_prep_pending {
            coord.pil_prep_pending = false;
            coord.wifi_radio_init_started = false;
            begin_shared_power_and_pil(coord);
            emit_boot_trace("W-IPC P8: PREP DONE");
            return true;
        }
        if coord.pil_session.is_some() {
            let ch = step_modem_pil_once(coord);
            if coord.pil_session.is_none() {
                emit_boot_trace(coord.snap.modem_boot_action_label);
            }
            return ch;
        }
        if !coord.ipc.smem.valid
            || !matches!(
                coord.modem_runtime,
                ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
            )
        {
            coord.wifi_bringup_active = false;
            return false;
        }
        let already_wlfw_ready = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
        if already_wlfw_ready {
            let mut ch = step_modem_qmi_poll(coord);
            if !coord.snap.wifi_ready || coord.wifi_bringup_active {
                let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED
                    .load(core::sync::atomic::Ordering::Acquire);
                let cfg = coord
                    .wifi_ctrl
                    .as_ref()
                    .map_or(IcnssPlatformConfig::empty(), |w| w.cfg);
                ch |= step_wifi_controller_async(coord, icnss_ok, cfg);
            }
            return ch;
        }

        let mut changed = false;
        if coord.modem_runtime != ModemRuntimeState::ModemOnline {
            let smem_bus = Sm7150SmemBus;
            let (st, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
            if st != coord.modem_runtime {
                coord.modem_runtime = st;
                coord.ipc.smem = toc;
                coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
                if st == ModemRuntimeState::ModemOnline {
                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                    coord.snap.modem_boot_action_label = "ONLINE (LATE SMP2P)";
                } else if let ModemRuntimeState::ModemCrashed(_) = st {
                    coord.snap.modem_boot_action_label = "MODEM CRASHED";
                    coord.wifi_bringup_active = false;
                    return true;
                }
                changed = true;
            }
        }

        if advance_ipc_step(coord, 8, 0) {
            changed = true;
        }

        if matches!(coord.qrtr.wlfw.stage, WlfwClientStage::Error(_)) {
            coord.wifi_bringup_active = false;
            changed = true;
        }

        let wlfw_ready_now = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
        if wlfw_ready_now {
            let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED
                .load(core::sync::atomic::Ordering::Acquire);
            let cfg = coord
                .wifi_ctrl
                .as_ref()
                .map_or(IcnssPlatformConfig::empty(), |w| w.cfg);
            let _ = step_wifi_controller_async(coord, icnss_ok, cfg);
            changed = true;
        } else if changed {
            let modem_on = coord.modem_runtime == ModemRuntimeState::ModemOnline;
            let smem_ok = coord.ipc.smem.valid;
            let glink_ok = coord.ipc.glink_ipcrtr_open;
            let qrtr_ok = coord.ipc.wlfw_endpoint.online;
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                wf.set_ipc_progress(modem_on, smem_ok, glink_ok, qrtr_ok);
            }
        }
        changed
    }

    pub fn init_shared_power_and_ipc(coord: &mut Coordinator) {
        begin_shared_power_and_pil(coord);
        for _ in 0..96 {
            if !coord.wifi_bringup_active
                && (coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready())
            {
                break;
            }
            if !step_wireless_bringup_tick(coord) && coord.pil_session.is_none() {
                delay_ms_with_wdt(10);
            }
        }
    }

    /// Runs up to `max_polls` steps of SMEM GLINK -> QRTR -> SERVREG -> WLFW handshake.
    /// Returns `true` if channel/service/stage state changed.
    pub fn advance_ipc_step(coord: &mut Coordinator, max_polls: usize, sleep_ms_per_poll: u32) -> bool {
        if !coord.ipc.smem.valid
            || !coord.ipc.smem.modem_partition_found
            || !matches!(
                coord.modem_runtime,
                ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
            )
        {
            return false;
        }
        let prev_open = coord.ipc.glink_ipcrtr_open;
        let prev_wlfw = coord.ipc.wlfw_endpoint.online;
        let prev_stage = coord.qrtr.wlfw.stage;
        let prev_servreg = coord.ipc.servreg_wlan_pd_up;

        let mut smem_bus = Sm7150SmemBus;
        let poff = coord.ipc.smem.modem_part_offset as usize;
        let psize = coord.ipc.smem.modem_part_size as usize;
        if coord.glink_pipe.is_none() {
            if let Ok(pipe) = GlinkSmemPipePair::attach_or_alloc(&mut smem_bus, poff, psize, qcom_ipc::GLINK_DEFAULT_TX_FIFO_LEN) {
                coord.glink_pipe = Some(pipe);
            }
        }
        if let Some(mut pipe) = coord.glink_pipe {
            for _ in 0..max_polls.max(1) {
                let tx_before = coord.glink_client.tx_frames;
                if coord.wlan_bdf_len > 0 {
                    let bdf_guard = WLAN_BDF_SCRATCH.lock();
                    let bdf_end = coord.wlan_bdf_len.min(bdf_guard.len());
                    let _ = coord.qrtr.step_tx_with_bdf(
                        &mut smem_bus,
                        &mut coord.glink_client,
                        &mut pipe,
                        &coord.ipc,
                        Some(&bdf_guard[..bdf_end]),
                    );
                } else {
                    let _ = coord.qrtr.step_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe, &coord.ipc);
                }
                let _ = coord.qrtr.step_modem_telemetry_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe);
                let mut glink = coord.glink_client.clone();
                let mut qrtr = coord.qrtr.clone();
                let mut ipc = coord.ipc;
                let rx_res = glink.poll_rx(&mut smem_bus, &mut pipe, 16, |payload| {
                    let _ = qrtr.ingest_packet(payload, &mut ipc);
                });
                coord.glink_client = glink;
                coord.qrtr = qrtr;
                coord.ipc = ipc;
                coord.ipc.glink_ipcrtr_open = coord.glink_client.is_channel_open();
                if coord.glink_client.tx_frames != tx_before || !coord.ipc.glink_ipcrtr_open {
                    let _ = qcom_ipc::ring_apcs_modem_glink_doorbell();
                }
                if matches!(rx_res, Err(qcom_ipc::IpcError::GlinkRemoteRestart) | Err(qcom_ipc::IpcError::InvalidFrame)) {
                    let _ = pipe.recover_stale_pipes(&mut smem_bus);
                    coord.glink_client.reset_after_remote_restart();
                    coord.qrtr.hello_sent = false;
                    coord.qrtr.hello_received = false;
                    coord.qrtr.lookups_sent = false;
                    coord.qrtr.post_hello_sync_done = false;
                    coord.ipc.glink_ipcrtr_open = false;
                    break;
                }
                if coord.qrtr.wlfw.stage.is_ready() || rx_res.is_err() {
                    break;
                }
                if sleep_ms_per_poll > 0 {
                    delay_ms_with_wdt(sleep_ms_per_poll);
                }
            }
            coord.glink_pipe = Some(pipe);
        }
        coord.ipc.glink_ipcrtr_open != prev_open
            || coord.ipc.wlfw_endpoint.online != prev_wlfw
            || coord.qrtr.wlfw.stage != prev_stage
            || coord.ipc.servreg_wlan_pd_up != prev_servreg
    }

    pub fn step_modem_qmi_poll(coord: &mut Coordinator) -> bool {
        if !coord.ipc.smem.valid
            || !coord.ipc.smem.modem_partition_found
            || coord.modem_runtime != ModemRuntimeState::ModemOnline
        {
            return false;
        }
        let mut smem_bus = Sm7150SmemBus;
        let poff = coord.ipc.smem.modem_part_offset as usize;
        let psize = coord.ipc.smem.modem_part_size as usize;
        if coord.glink_pipe.is_none() {
            if let Ok(pipe) = GlinkSmemPipePair::attach_or_alloc(
                &mut smem_bus,
                poff,
                psize,
                qcom_ipc::GLINK_DEFAULT_TX_FIFO_LEN,
            ) {
                coord.glink_pipe = Some(pipe);
            }
        }
        let Some(mut pipe) = coord.glink_pipe else {
            return false;
        };
        let prev_loc = coord.qrtr.modem_qmi.loc_fix;
        let prev_reg = coord.qrtr.modem_qmi.nas_reg_state;
        let prev_rssi = coord.qrtr.modem_qmi.nas_rssi_dbm;
        let prev_sim = coord.qrtr.modem_qmi.sim_slots_present;

        let tx_before = coord.glink_client.tx_frames;
        let _ = coord
            .qrtr
            .step_modem_telemetry_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe);
        let mut glink = coord.glink_client.clone();
        let mut qrtr = coord.qrtr.clone();
        let mut ipc = coord.ipc;
        let rx_res = glink.poll_rx(&mut smem_bus, &mut pipe, 16, |payload| {
            let _ = qrtr.ingest_packet(payload, &mut ipc);
        });
        coord.glink_client = glink;
        coord.qrtr = qrtr;
        coord.ipc = ipc;
        coord.ipc.glink_ipcrtr_open = coord.glink_client.is_channel_open();
        if coord.glink_client.tx_frames != tx_before {
            let _ = qcom_ipc::ring_apcs_modem_glink_doorbell();
        }
        if matches!(
            rx_res,
            Err(qcom_ipc::IpcError::GlinkRemoteRestart) | Err(qcom_ipc::IpcError::InvalidFrame)
        ) {
            let _ = pipe.recover_stale_pipes(&mut smem_bus);
            coord.glink_client.reset_after_remote_restart();
            coord.ipc.glink_ipcrtr_open = false;
        }
        coord.glink_pipe = Some(pipe);
        coord.qrtr.modem_qmi.loc_fix != prev_loc
            || coord.qrtr.modem_qmi.nas_reg_state != prev_reg
            || coord.qrtr.modem_qmi.nas_rssi_dbm != prev_rssi
            || coord.qrtr.modem_qmi.sim_slots_present != prev_sim
    }

    pub fn update_bt_uart_diag(coord: &mut Coordinator) {
        if let Some(bt) = coord.bt_ctrl.as_ref() {
            let err_code: u32 = match bt.last_error {
                None => 0,
                Some(BtHwError::UartNotReady) => 1,
                Some(BtHwError::UartTxTimeout) => 2,
                Some(BtHwError::PowerRailOff) => 3,
                Some(BtHwError::ControllerSilentTimeout) => 4,
                Some(BtHwError::NvmPatchRequired) => 5,
                Some(BtHwError::BaudSwitchFailed) => 6,
                Some(BtHwError::InvalidFirmwareBlob) => 7,
                Some(BtHwError::HciCommandFailed(_)) => 8,
                Some(BtHwError::InvalidEvent) => 9,
            };
            let live_ios = bt.transport.uart.bus.read32(geni_uart::SE_GENI_IOS);
            let has_evt = bt.last_error.is_some() && (bt.last_evt_hdr != 0 || bt.last_err_sub != 0);
            coord.bt_uart_diag = (
                (bt.transport.uart.info.fw_rev & 0xFFFF) | ((bt.last_err_sub as u32) << 16),
                live_ios,
                if has_evt {
                    bt.last_evt_hdr
                } else {
                    bt.transport.uart.info.last_tx_m_irq
                },
                (bt.stage as u32 & 0xFF)
                    | ((bt.transport.uart.info.last_tx_status & 0xFFFF) << 8)
                    | ((err_code & 0x3F) << 24)
                    | ((has_evt as u32) << 30)
                    | ((coord.prefer_slot_b as u32) << 31),
            );
        }
    }

    pub fn reload_bt_firmware_for_rom(coord: &mut Coordinator, rom_tag: u8) {
        if rom_tag == 0 {
            return;
        }
        let bt_names: [&str; 5] = if coord.prefer_slot_b {
            ["bluetooth_b", "bluetooth_a", "bt_firmware_b", "bt_firmware_a", "bt_firmware"]
        } else {
            ["bluetooth_a", "bluetooth_b", "bt_firmware_a", "bt_firmware", "bt_firmware_b"]
        };
        if let Some(bt_part) = ufs_hanoip::find_ro_firmware_partition(&bt_names) {
            let mut rdr = UfsRoFirmwareReader { part: bt_part };
            let use_ext4 = ext4_ro::is_ext4(&mut rdr);
            let cat_res = if use_ext4 {
                ext4_ro::scan_and_load_bt_firmware_for_rom(&mut rdr, None, None, Some(rom_tag))
            } else {
                vfat_ro::scan_and_load_bt_firmware_for_rom(&mut rdr, None, None, Some(rom_tag))
            };
            if let Ok(cat) = cat_res {
                let mut fw_buf_guard = BT_FW_SCRATCH.lock();
                let mut nvm_buf_guard = BT_NVM_SCRATCH.lock();
                let mut fw_len = 0usize;
                let mut nvm_len = 0usize;
                if cat.fw_file_found && cat.fw_size > 0 && (cat.fw_size as usize) <= fw_buf_guard.len() {
                    let sz = cat.fw_size as usize;
                    let ok = if use_ext4 {
                        ext4_ro::scan_and_load_bt_firmware_for_rom(
                            &mut rdr,
                            Some(&mut fw_buf_guard[..sz]),
                            None,
                            Some(rom_tag),
                        )
                        .is_ok()
                    } else {
                        vfat_ro::scan_and_load_bt_firmware_for_rom(
                            &mut rdr,
                            Some(&mut fw_buf_guard[..sz]),
                            None,
                            Some(rom_tag),
                        )
                        .is_ok()
                    };
                    if ok {
                        fw_len = sz;
                    }
                }
                if cat.nvm_file_found && cat.nvm_size > 0 && (cat.nvm_size as usize) <= nvm_buf_guard.len() {
                    let sz = cat.nvm_size as usize;
                    let ok = if use_ext4 {
                        ext4_ro::scan_and_load_bt_firmware_for_rom(
                            &mut rdr,
                            None,
                            Some(&mut nvm_buf_guard[..sz]),
                            Some(rom_tag),
                        )
                        .is_ok()
                    } else {
                        vfat_ro::scan_and_load_bt_firmware_for_rom(
                            &mut rdr,
                            None,
                            Some(&mut nvm_buf_guard[..sz]),
                            Some(rom_tag),
                        )
                        .is_ok()
                    };
                    if ok {
                        nvm_len = sz;
                    }
                }
                coord.bt_fw_cat = cat;
                if fw_len > 0 {
                    coord.bt_fw_len = fw_len;
                    coord.bt_fw_offset = 0;
                }
                if nvm_len > 0 {
                    coord.bt_nvm_len = nvm_len;
                    coord.bt_nvm_offset = 0;
                }
            }
        }
    }

    pub fn prepare_bt_uart_and_ufs(coord: &mut Coordinator, power_ok: bool, seeded_bd_addr: Option<[u8; 6]>) -> bool {
        let se3_mapped = geni_uart::SE3_UART_MAPPED.load(core::sync::atomic::Ordering::Acquire);
        let tlmm_mapped = geni_uart::SE3_TLMM_MAPPED.load(core::sync::atomic::Ordering::Acquire);
        if !se3_mapped || !tlmm_mapped {
            coord.bt_uart_diag = (0xDEAD_0001, se3_mapped as u32, tlmm_mapped as u32, coord.prefer_slot_b as u32);
            coord.snap.bt_detail_label = "ENODEV: SE3 UART/TLMM MMIO unmapped";
            return false;
        }
        let (m_on, s_on, se3_on) = geni_uart::enable_se3_clocks_and_pins();
        coord.snap.bt_se3_clks_on = m_on && s_on && se3_on;
        let mut uart = GeniSeUart::new(Sm7150Se3UartBus);
        if let Some(ue) = uart.init_uart_8n1(m_on, s_on, se3_on).err() {
            let err_tag = match ue {
                geni_uart::GeniUartError::NotMapped => 1,
                geni_uart::GeniUartError::ClockGated => 2,
                geni_uart::GeniUartError::WrongProtocol(_) => 3,
                geni_uart::GeniUartError::ZeroFifo => 4,
                geni_uart::GeniUartError::TxTimeout => 5,
                geni_uart::GeniUartError::RxEmpty => 6,
            };
            coord.bt_uart_diag = (
                uart.info.fw_rev,
                uart.info.ios_raw,
                err_tag,
                ((m_on as u32) << 0) | ((s_on as u32) << 1) | ((se3_on as u32) << 2) | ((coord.prefer_slot_b as u32) << 31),
            );
            let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
            bt.last_error = Some(BtHwError::UartNotReady);
            coord.bt_ctrl = Some(bt);
            return false;
        }

        let mut fw_buf_guard = BT_FW_SCRATCH.lock();
        let mut nvm_buf_guard = BT_NVM_SCRATCH.lock();
        let mut fw_len = 0usize;
        let mut nvm_len = 0usize;
        let bt_names: [&str; 5] = if coord.prefer_slot_b {
            ["bluetooth_b", "bluetooth_a", "bt_firmware_b", "bt_firmware_a", "bt_firmware"]
        } else {
            ["bluetooth_a", "bluetooth_b", "bt_firmware_a", "bt_firmware", "bt_firmware_b"]
        };
        if let Some(bt_part) = ufs_hanoip::find_ro_firmware_partition(&bt_names) {
            coord.bt_fw_part_found = true;
            let mut rdr = UfsRoFirmwareReader { part: bt_part };
            let use_ext4 = ext4_ro::is_ext4(&mut rdr);
            let cat_res = if use_ext4 {
                ext4_ro::scan_and_load_bt_firmware(&mut rdr, None, None)
            } else {
                vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, None)
            };
            if let Ok(cat) = cat_res {
                coord.bt_fw_cat = cat;
                if cat.fw_file_found && cat.fw_size > 0 && (cat.fw_size as usize) <= fw_buf_guard.len() {
                    let sz = cat.fw_size as usize;
                    let ok = if use_ext4 {
                        ext4_ro::scan_and_load_bt_firmware(&mut rdr, Some(&mut fw_buf_guard[..sz]), None).is_ok()
                    } else {
                        vfat_ro::scan_and_load_bt_firmware(&mut rdr, Some(&mut fw_buf_guard[..sz]), None).is_ok()
                    };
                    if ok {
                        fw_len = sz;
                    }
                }
                if cat.nvm_file_found && cat.nvm_size > 0 && (cat.nvm_size as usize) <= nvm_buf_guard.len() {
                    let sz = cat.nvm_size as usize;
                    let ok = if use_ext4 {
                        ext4_ro::scan_and_load_bt_firmware(&mut rdr, None, Some(&mut nvm_buf_guard[..sz])).is_ok()
                    } else {
                        vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, Some(&mut nvm_buf_guard[..sz])).is_ok()
                    };
                    if ok {
                        nvm_len = sz;
                    }
                }
            }
        }
        coord.bt_fw_len = fw_len;
        coord.bt_nvm_len = nvm_len;
        coord.bt_fw_offset = 0;
        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
        coord.bt_switched_3m = false;
        coord.bt_edl_retried = false;

        let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
        bt.power_rails_on = power_ok;
        bt.last_error = None;
        if let Some(mac) = seeded_bd_addr {
            bt.local_bd_addr = mac;
            bt.has_bd_addr = true;
        }
        if !power_ok {
            bt.stage = crate::drivers::wcn3990_bt::BtHwStage::DtbValidated;
            bt.last_error = Some(BtHwError::PowerRailOff);
            coord.bt_ctrl = Some(bt);
            update_bt_uart_diag(coord);
            return false;
        }
        bt.stage = crate::drivers::wcn3990_bt::BtHwStage::PowerEnabling;
        coord.bt_ctrl = Some(bt);
        update_bt_uart_diag(coord);
        true
    }

    fn enter_nvm_or_hci_phase(coord: &mut Coordinator, seeded: Option<[u8; 6]>) {
        if coord.bt_nvm_len > 0 {
            coord.bt_nvm_raw_len = coord.bt_nvm_len;
            coord.bt_nvm_offset = 0;
            if coord.bt_nvm_len <= 8192 {
                let mut nvm_guard = BT_NVM_SCRATCH.lock();
                let mut patched = [0u8; 8192];
                let plen = crate::drivers::wcn3990_bt::patch_qca_nvm_tags(
                    &nvm_guard[..coord.bt_nvm_len],
                    &mut patched,
                    coord.bt_oper_baud_code,
                );
                nvm_guard[..plen].copy_from_slice(&patched[..plen]);
                coord.bt_nvm_len = plen;
            }
            coord.bt_async_phase = BtAsyncPhase::UploadNvmChunks;
        } else {
            let sw3 = coord.bt_switched_3m;
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                bt.start_hci_post_nvm_nb(seeded, sw3, true);
            }
            coord.bt_async_phase = BtAsyncPhase::HciInitSteps;
        }
    }

    pub fn step_bt_async_state(coord: &mut Coordinator, now_ms: u64) -> bool {
        let seeded = if coord.snap.bt_has_bd_addr {
            Some(coord.snap.bt_bd_addr)
        } else {
            coord.bt_seeded_bd_addr
        };
        match coord.bt_async_phase {
            BtAsyncPhase::Idle => {
                if !coord.power.rsc.cmd_db.valid || coord.power.rsc.drv_id_raw == 0 {
                    if let Ok(db) = rpmh::find_and_parse_live_cmd_db() {
                        let _ = coord.power.rsc.init(db);
                    }
                }
                let bt_pwr_res = coord.power.power_up_bluetooth();
                if let Err(e) = bt_pwr_res {
                    coord.rpmh_err = Some(e);
                } else {
                    coord.rpmh_err = None;
                }
                coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(20));
                coord.bt_async_phase = BtAsyncPhase::PowerSettle;
                true
            }
            BtAsyncPhase::PowerSettle => {
                if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                    return false;
                }
                let power_ok = coord.power.is_bt_powered();
                if !prepare_bt_uart_and_ufs(coord, power_ok, seeded) {
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    coord.bt_power_wait_until_ms = None;
                    return true;
                }
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    if let Err(e) = bt.transport.pulse_poweroff_2400() {
                        bt.last_error = Some(e);
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        return true;
                    }
                }
                coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                true
            }
            BtAsyncPhase::PulseOffSettle => {
                if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                    return false;
                }
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    if let Err(e) = bt.transport.pulse_poweron_115200() {
                        bt.last_error = Some(e);
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        return true;
                    }
                }
                coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                coord.bt_async_phase = BtAsyncPhase::PulseOnSettle;
                true
            }
            BtAsyncPhase::PulseOnSettle => {
                if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                    return false;
                }
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    bt.transport.set_manual_rfr(false);
                }
                coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(100));
                coord.bt_async_phase = BtAsyncPhase::BootSettle;
                false
            }
            BtAsyncPhase::BootSettle => {
                if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                    return false;
                }
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    bt.transport.finish_power_pulse_rx();
                }
                update_bt_uart_diag(coord);
                coord.bt_power_wait_until_ms = None;
                coord.bt_async_phase = BtAsyncPhase::EdlProbe;
                true
            }
            BtAsyncPhase::EdlProbe => {
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.start_edl_version_probe_nb(),
                    None => {
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        return true;
                    }
                };
                match res {
                    Ok(()) => {
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(350));
                        coord.bt_async_phase = BtAsyncPhase::EdlWaitRsp;
                        false
                    }
                    Err(e) => {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        true
                    }
                }
            }
            BtAsyncPhase::EdlWaitRsp => {
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.poll_edl_version_rsp_nb(),
                    None => {
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        return true;
                    }
                };
                match res {
                    Ok(Some(_)) => {
                        let rom_tag = if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.transport.enable_cts_if_clear();
                            bt.edl_rom_tag()
                        } else {
                            0
                        };
                        reload_bt_firmware_for_rom(coord, rom_tag);
                        update_bt_uart_diag(coord);
                        coord.bt_power_wait_until_ms = None;
                        coord.bt_async_phase = BtAsyncPhase::SwitchBaud;
                        true
                    }
                    Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                    Ok(None) | Err(BtHwError::ControllerSilentTimeout) if !coord.bt_edl_retried => {
                        coord.bt_edl_retried = true;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        false
                    }
                    Ok(None) => {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.stage = crate::drivers::wcn3990_bt::BtHwStage::UartReadyControllerSilent;
                            bt.last_error = Some(BtHwError::ControllerSilentTimeout);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        coord.bt_power_wait_until_ms = None;
                        true
                    }
                    Err(e) => {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            if e == BtHwError::ControllerSilentTimeout {
                                bt.stage = crate::drivers::wcn3990_bt::BtHwStage::UartReadyControllerSilent;
                            }
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        coord.bt_power_wait_until_ms = None;
                        true
                    }
                }
            }
            BtAsyncPhase::SwitchBaud => {
                let fw_len = coord.bt_fw_len;
                coord.bt_fw_offset = 0;
                coord.bt_switched_3m = false;
                coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                if fw_len > 4096 && !coord.bt_skip_3m {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        if bt.start_switch_baud_3mbps_nb().unwrap_or(false) {
                            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(120));
                            coord.bt_async_phase = BtAsyncPhase::SwitchBaudWaitRsp;
                            update_bt_uart_diag(coord);
                            return false;
                        }
                        bt.fallback_baud_115200();
                    }
                }
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    bt.stage = crate::drivers::wcn3990_bt::BtHwStage::FirmwareLoading;
                }
                if fw_len > 0 {
                    coord.bt_async_phase = BtAsyncPhase::EdlPatchConfig;
                } else {
                    enter_nvm_or_hci_phase(coord, seeded);
                }
                update_bt_uart_diag(coord);
                true
            }
            BtAsyncPhase::SwitchBaudWaitRsp => {
                let fw_len = coord.bt_fw_len;
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.poll_switch_baud_3mbps_rsp_nb(),
                    None => Ok(Some(false)),
                };
                match res {
                    Ok(Some(true)) => {
                        coord.bt_switched_3m = true;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_3000000;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.stage = crate::drivers::wcn3990_bt::BtHwStage::FirmwareLoading;
                        }
                        coord.bt_power_wait_until_ms = None;
                        if fw_len > 0 {
                            coord.bt_async_phase = BtAsyncPhase::EdlPatchConfig;
                        } else {
                            enter_nvm_or_hci_phase(coord, seeded);
                        }
                        update_bt_uart_diag(coord);
                        true
                    }
                    Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                    _ => {
                        coord.bt_switched_3m = false;
                        coord.bt_skip_3m = true;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.fallback_baud_115200();
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        false
                    }
                }
            }
            BtAsyncPhase::EdlPatchConfig => {
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.start_edl_patch_config_nb(),
                    None => Err(BtHwError::UartNotReady),
                };
                match res {
                    Ok(()) => {
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(180));
                        coord.bt_async_phase = BtAsyncPhase::EdlPatchConfigWaitRsp;
                        false
                    }
                    Err(e) => {
                        if coord.bt_switched_3m && !coord.bt_skip_3m {
                            coord.bt_switched_3m = false;
                            coord.bt_skip_3m = true;
                            coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.fallback_baud_115200();
                                let _ = bt.transport.pulse_poweroff_2400();
                            }
                            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                            coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                            false
                        } else {
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.last_error = Some(e);
                            }
                            update_bt_uart_diag(coord);
                            coord.bt_bringup_pending = false;
                            coord.bt_async_phase = BtAsyncPhase::Idle;
                            true
                        }
                    }
                }
            }
            BtAsyncPhase::EdlPatchConfigWaitRsp => {
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.poll_edl_patch_config_rsp_nb(),
                    None => Err(BtHwError::UartNotReady),
                };
                match res {
                    Ok(Some(_)) => {
                        coord.bt_power_wait_until_ms = None;
                        coord.bt_async_phase = BtAsyncPhase::UploadFwChunks;
                        false
                    }
                    Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                    _ => {
                        if coord.bt_switched_3m && !coord.bt_skip_3m {
                            coord.bt_switched_3m = false;
                            coord.bt_skip_3m = true;
                            coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.fallback_baud_115200();
                                let _ = bt.transport.pulse_poweroff_2400();
                            }
                            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                            coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                            false
                        } else {
                            // Clear benign patch-config skip on 115200 ROMs and proceed with TLV stream.
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.last_error = None;
                                bt.clear_rx_stream();
                            }
                            coord.bt_power_wait_until_ms = None;
                            coord.bt_async_phase = BtAsyncPhase::UploadFwChunks;
                            false
                        }
                    }
                }
            }
            BtAsyncPhase::UploadFwChunks => {
                let fw_len = coord.bt_fw_len;
                let mut off = coord.bt_fw_offset;
                let max_chunks = if coord.bt_switched_3m { 4 } else { 1 };
                let batch_res = {
                    let fw_guard = BT_FW_SCRATCH.lock();
                    match coord.bt_ctrl.as_mut() {
                        Some(bt) => bt.upload_tlv_batch(&fw_guard[..fw_len], &mut off, max_chunks),
                        None => Err(BtHwError::UartNotReady),
                    }
                };
                coord.bt_fw_offset = off;
                match batch_res {
                    Ok(true) => {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.fw_bytes_loaded = fw_len as u32;
                        }
                        enter_nvm_or_hci_phase(coord, seeded);
                        true
                    }
                    Ok(false) => true,
                    Err(e) => {
                        if coord.bt_switched_3m && !coord.bt_skip_3m {
                            coord.bt_switched_3m = false;
                            coord.bt_skip_3m = true;
                            coord.bt_fw_offset = 0;
                            coord.bt_nvm_offset = 0;
                            coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.last_error = None;
                                bt.fallback_baud_115200();
                                let _ = bt.transport.pulse_poweroff_2400();
                            }
                            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                            coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                            return false;
                        }
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        true
                    }
                }
            }
            BtAsyncPhase::UploadNvmChunks => {
                let nvm_len = coord.bt_nvm_len;
                let raw_len = coord.bt_nvm_raw_len.max(nvm_len);
                let mut off = coord.bt_nvm_offset;
                let max_chunks = if coord.bt_switched_3m { 4 } else { 1 };
                let batch_res = {
                    let nvm_guard = BT_NVM_SCRATCH.lock();
                    match coord.bt_ctrl.as_mut() {
                        Some(bt) => bt.upload_tlv_batch(&nvm_guard[..nvm_len], &mut off, max_chunks),
                        None => Err(BtHwError::UartNotReady),
                    }
                };
                coord.bt_nvm_offset = off;
                match batch_res {
                    Ok(true) => {
                        let sw3 = coord.bt_switched_3m;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.nvm_bytes_loaded = raw_len as u32;
                            bt.start_hci_post_nvm_nb(seeded, sw3, true);
                        }
                        coord.bt_async_phase = BtAsyncPhase::HciInitSteps;
                        true
                    }
                    Ok(false) => false,
                    Err(e) => {
                        if coord.bt_switched_3m && !coord.bt_skip_3m {
                            coord.bt_switched_3m = false;
                            coord.bt_skip_3m = true;
                            coord.bt_fw_offset = 0;
                            coord.bt_nvm_offset = 0;
                            coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                            if let Some(bt) = coord.bt_ctrl.as_mut() {
                                bt.last_error = None;
                                bt.fallback_baud_115200();
                                let _ = bt.transport.pulse_poweroff_2400();
                            }
                            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                            coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                            return false;
                        }
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        true
                    }
                }
            }
            BtAsyncPhase::HciInitSteps => {
                let res = match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.poll_hci_post_nvm_step_nb(now_ms),
                    None => Err(BtHwError::UartNotReady),
                };
                match res {
                    Ok(true) => {
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        coord.bt_power_wait_until_ms = None;
                        true
                    }
                    Ok(false) => false,
                    Err(e) => {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        coord.bt_power_wait_until_ms = None;
                        true
                    }
                }
            }
        }
    }

    pub fn bring_up_bt_controller(
        coord: &mut Coordinator,
        se3_mapped: bool,
        tlmm_mapped: bool,
        seeded_bd_addr: Option<[u8; 6]>,
    ) {
        bring_up_bt_controller_inner(coord, se3_mapped, tlmm_mapped, seeded_bd_addr, false);
    }

    pub fn bring_up_bt_controller_inner(
        coord: &mut Coordinator,
        se3_mapped: bool,
        tlmm_mapped: bool,
        seeded_bd_addr: Option<[u8; 6]>,
        power_already_settled: bool,
    ) {
        let _ = (se3_mapped, tlmm_mapped);
        let power_ok = if power_already_settled {
            coord.power.is_bt_powered()
        } else {
            let bt_pwr_res = coord.power.power_up_bluetooth();
            let ok = bt_pwr_res.is_ok();
            if let Err(e) = bt_pwr_res {
                coord.rpmh_err = Some(e);
            }
            if ok {
                delay_ms_with_wdt(20);
            }
            ok
        };
        if !prepare_bt_uart_and_ufs(coord, power_ok, seeded_bd_addr) {
            return;
        }
        let fw_len = coord.bt_fw_len;
        let nvm_len = coord.bt_nvm_len;
        let fw_guard = BT_FW_SCRATCH.lock();
        let nvm_guard = BT_NVM_SCRATCH.lock();
        let fw_slice = if fw_len > 0 { Some(&fw_guard[..fw_len]) } else { None };
        let nvm_slice = if nvm_len > 0 { Some(&nvm_guard[..nvm_len]) } else { None };
        if let Some(bt) = coord.bt_ctrl.as_mut() {
            let _ = bt.probe_full_with_firmware(power_ok, seeded_bd_addr, fw_slice, nvm_slice);
        }
        drop(nvm_guard);
        drop(fw_guard);
        update_bt_uart_diag(coord);
    }

    /// Fast non-blocking boot preflight: discovers CMD-DB/apps_rsc + SMEM state and seeds
    /// controller metadata without stalling the display/touch loop on PIL streaming, BT TLV
    /// downloads, or radio handshakes. Full bring-up triggers on user radio enable.
    pub fn preflight_wireless_boot(
        coord: &mut Coordinator,
        se3_mapped: bool,
        tlmm_mapped: bool,
        icnss_mapped: bool,
        icnss_cfg: IcnssPlatformConfig,
        seeded_bd_addr: Option<[u8; 6]>,
    ) {
        coord.rpmh_err = None;
        let db = match rpmh::find_and_parse_live_cmd_db() {
            Ok(d) => d,
            Err(e) => {
                coord.rpmh_err = Some(e);
                CmdDbSummary::empty()
            }
        };
        if let Err(e) = coord.power.rsc.init(db) {
            coord.rpmh_err = Some(e);
        }

        let smem_bus = Sm7150SmemBus;
        coord.smem_diag_label = qcom_ipc::diagnose_smem_state(&smem_bus);
        let (runtime_state, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
        coord.modem_runtime = runtime_state;
        coord.ipc.smem = toc;
        coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
        coord.ipc.stage = match runtime_state {
            ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart => {
                ModemWlanStage::ModemOnlineWaitingGlink
            }
            ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
                ModemWlanStage::SmemUnmappedOrBlank
            }
            ModemRuntimeState::ModemCrashed(_) | ModemRuntimeState::ModemOffline => {
                ModemWlanStage::SmemTocValidModemOffline
            }
        };
        coord.snap.modem_boot_action_label = "QUEUED (ASYNC BRING-UP)";
        coord.bt_seeded_bd_addr = seeded_bd_addr;
        if icnss_cfg.mac_found {
            coord.net_session.mac = icnss_cfg.mac_addr;
        }

        let mut wifi = Wcn3990WifiController::new(
            Sm7150IcnssHwBus::new_with_htt_pool(
                icnss_mapped,
                false,
                false,
                coord.ce_tx_ring_phys,
                coord.ce_rx_ring_phys,
                coord.htt_dma_phys,
                coord.net_session.mac,
            ),
            icnss_cfg,
        );
        wifi.stage = crate::drivers::wcn3990_wifi::WifiHwStage::Unprobed;
        wifi.last_error = None;
        coord.wifi_ctrl = Some(wifi);

        let uart = GeniSeUart::new(Sm7150Se3UartBus);
        let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
        if let Some(mac) = seeded_bd_addr {
            bt.local_bd_addr = mac;
            bt.has_bd_addr = true;
        }
        bt.stage = crate::drivers::wcn3990_bt::BtHwStage::DtbValidated;
        bt.last_error = None;
        if !se3_mapped || !tlmm_mapped {
            coord.bt_uart_diag = (
                0xDEAD_0001,
                se3_mapped as u32,
                tlmm_mapped as u32,
                coord.prefer_slot_b as u32,
            );
        }
        coord.bt_ctrl = Some(bt);
    }

    pub fn step_wifi_controller_async(
        coord: &mut Coordinator,
        icnss_mapped: bool,
        cfg: IcnssPlatformConfig,
    ) -> bool {
        if !coord.wifi_radio_init_started {
            let power_ok = coord.power.power_up_wifi().is_ok();
            let _ = coord.power.power_up_modem_proxy();

            if cfg.mac_found {
                coord.net_session.mac = cfg.mac_addr;
            }
            if coord.ce_tx_ring_phys == 0 || coord.ce_rx_ring_phys == 0 {
                if let Ok(pool_base) = crate::mm::FRAME_ALLOCATOR.lock().alloc_contiguous_frames(6) {
                    coord.ce_tx_ring_phys = pool_base.0 as u64;
                    coord.ce_rx_ring_phys = (pool_base.0 + 0x8000) as u64;
                }
            }
            if coord.htt_dma_phys == 0 {
                if let Ok(htt_base) = crate::mm::FRAME_ALLOCATOR.lock().alloc_contiguous_frames(20) {
                    coord.htt_dma_phys = htt_base.0 as u64;
                }
            }

            let msa_qmi = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
            let bus = Sm7150IcnssHwBus::new_with_htt_pool(
                icnss_mapped,
                power_ok,
                msa_qmi,
                coord.ce_tx_ring_phys,
                coord.ce_rx_ring_phys,
                coord.htt_dma_phys,
                coord.net_session.mac,
            );
            let mut wifi = Wcn3990WifiController::new(bus, cfg);
            wifi.power_rails_on = power_ok;
            if msa_qmi {
                wifi.mark_ipc_wlfw_verified();
            }
            if let Err(e) = wifi.validate_platform() {
                if e == WifiHwError::ModemMsaQmiPending {
                    wifi.set_ipc_progress(
                        coord.modem_runtime == ModemRuntimeState::ModemOnline,
                        coord.ipc.smem.valid,
                        coord.ipc.glink_ipcrtr_open,
                        coord.ipc.wlfw_endpoint.online,
                    );
                }
                wifi.last_error = Some(e);
                coord.wifi_bringup_active = false;
                coord.wifi_ctrl = Some(wifi);
                return true;
            }
            if !power_ok {
                wifi.last_error = Some(WifiHwError::PowerSuppliesNotReady);
                coord.wifi_bringup_active = false;
                coord.wifi_ctrl = Some(wifi);
                return true;
            }
            if !msa_qmi || coord.ce_tx_ring_phys == 0 || coord.ce_rx_ring_phys == 0 {
                wifi.last_error = Some(WifiHwError::ModemMsaQmiPending);
                coord.wifi_bringup_active = false;
                coord.wifi_ctrl = Some(wifi);
                return true;
            }
            wifi.start_init_radio_async();
            coord.wifi_radio_init_started = true;
            coord.wifi_ctrl = Some(wifi);
        }

        let Some(wf) = coord.wifi_ctrl.as_mut() else {
            coord.wifi_bringup_active = false;
            coord.wifi_radio_init_started = false;
            return true;
        };
        let prev_stage = wf.stage;
        match wf.poll_init_radio_step(coord.ce_tx_ring_phys, coord.ce_rx_ring_phys) {
            Ok(true) => {
                coord.wifi_bringup_active = false;
                coord.wifi_radio_init_started = false;
                true
            }
            Ok(false) => wf.stage != prev_stage,
            Err(e) => {
                wf.last_error = Some(e);
                coord.wifi_bringup_active = false;
                coord.wifi_radio_init_started = false;
                true
            }
        }
    }

    pub fn bring_up_wifi_controller(
        coord: &mut Coordinator,
        icnss_mapped: bool,
        cfg: IcnssPlatformConfig,
    ) {
        coord.wifi_radio_init_started = false;
        coord.wifi_bringup_active = true;
        for _ in 0..256 {
            let _ = step_wifi_controller_async(coord, icnss_mapped, cfg);
            if !coord.wifi_bringup_active {
                break;
            }
        }
    }
}

#[cfg(not(test))]
pub fn probe_and_init_wireless(
    se3_mapped: bool,
    tlmm_mapped: bool,
    icnss_mapped: bool,
    icnss_cfg: crate::drivers::wcn3990_wifi::IcnssPlatformConfig,
    bt_seeded_mac: Option<[u8; 6]>,
    prefer_slot_b: bool,
) -> WirelessRuntimeSnapshot {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    coord.prefer_slot_b = prefer_slot_b;
    target_rt::preflight_wireless_boot(
        &mut coord,
        se3_mapped,
        tlmm_mapped,
        icnss_mapped,
        icnss_cfg,
        bt_seeded_mac,
    );
    coord.refresh_snapshot();
    coord.snap
}

#[cfg(not(test))]
pub fn wireless_snapshot() -> WirelessRuntimeSnapshot {
    target_rt::HANOIP_WIRELESS.lock().snap
}

#[cfg(not(test))]
pub fn wireless_prefer_slot_b() -> bool {
    target_rt::HANOIP_WIRELESS.lock().prefer_slot_b
}

#[cfg(test)]
pub fn wireless_prefer_slot_b() -> bool {
    false
}

#[cfg(not(test))]
pub fn modem_qmi_summary() -> (bool, [u8; 48], u8, bool, u8, u8) {
    let coord = target_rt::HANOIP_WIRELESS.lock();
    let m = &coord.qrtr.modem_qmi;
    (
        m.dms_ok,
        m.dms_rev,
        m.dms_rev_len,
        m.uim_ok,
        m.sim_slots_present,
        coord.qrtr.online_service_count().min(255) as u8,
    )
}

#[derive(Debug, Clone, Copy)]
pub struct ModemCommsSnapshot {
    pub modem_online: bool,
    pub voice_qmi_online: bool,
    pub nas_qmi_online: bool,
    pub wms_qmi_online: bool,
    pub uim_qmi_online: bool,
    pub sim_slots_present: u8,
    pub nas_reg_state: u8,
    pub nas_rssi_dbm: Option<i16>,
    pub dms_rev: [u8; 48],
    pub dms_rev_len: u8,
}

#[cfg(not(test))]
pub fn modem_comms_snapshot() -> ModemCommsSnapshot {
    let coord = target_rt::HANOIP_WIRELESS.lock();
    let m = &coord.qrtr.modem_qmi;
    ModemCommsSnapshot {
        modem_online: coord.snap.tz_pas_modem_ok && coord.snap.glink_ipcrtr_open,
        voice_qmi_online: coord.qrtr.lookup_service(crate::drivers::qcom_ipc::QMI_VOICE_SERVICE_ID).is_some(),
        nas_qmi_online: coord.qrtr.lookup_service(crate::drivers::qcom_ipc::QMI_NAS_SERVICE_ID).is_some(),
        wms_qmi_online: coord.qrtr.lookup_service(crate::drivers::qcom_ipc::QMI_WMS_SERVICE_ID).is_some(),
        uim_qmi_online: m.uim_ok,
        sim_slots_present: m.sim_slots_present,
        nas_reg_state: m.nas_reg_state,
        nas_rssi_dbm: m.nas_rssi_dbm,
        dms_rev: m.dms_rev,
        dms_rev_len: m.dms_rev_len,
    }
}

#[cfg(test)]
pub fn modem_comms_snapshot() -> ModemCommsSnapshot {
    ModemCommsSnapshot {
        modem_online: false,
        voice_qmi_online: false,
        nas_qmi_online: false,
        wms_qmi_online: false,
        uim_qmi_online: false,
        sim_slots_present: 0,
        nas_reg_state: 0,
        nas_rssi_dbm: None,
        dms_rev: [0; 48],
        dms_rev_len: 0,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LocationQmiSnapshot {
    pub service_online: bool,
    pub events_registered: bool,
    pub last_fix: Option<crate::drivers::qcom_ipc::QmiLocFix>,
}

#[cfg(not(test))]
pub fn location_qmi_snapshot() -> LocationQmiSnapshot {
    let coord = target_rt::HANOIP_WIRELESS.lock();
    let online = coord
        .qrtr
        .lookup_service(crate::drivers::qcom_ipc::QMI_LOC_SERVICE_ID)
        .is_some();
    let fix = coord.qrtr.modem_qmi.loc_fix;
    LocationQmiSnapshot {
        service_online: online,
        events_registered: coord.qrtr.modem_qmi.loc_reg_ok,
        last_fix: if fix.valid { Some(fix) } else { None },
    }
}

#[cfg(test)]
pub fn location_qmi_snapshot() -> LocationQmiSnapshot {
    LocationQmiSnapshot {
        service_online: false,
        events_registered: false,
        last_fix: None,
    }
}

#[cfg(test)]
pub fn modem_qmi_summary() -> (bool, [u8; 48], u8, bool, u8, u8) {
    (false, [0; 48], 0, false, 0, 0)
}

#[cfg(test)]
pub fn wireless_snapshot() -> WirelessRuntimeSnapshot {
    WirelessRuntimeSnapshot::empty()
}

#[cfg(not(test))]
pub fn poll_modem_qmi_step() -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let changed = target_rt::step_modem_qmi_poll(&mut coord);
    if changed {
        coord.refresh_snapshot();
    }
    changed
}

#[cfg(test)]
pub fn poll_modem_qmi_step() -> bool {
    false
}

#[cfg(not(test))]
pub fn modem_loc_start_fix() -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let mut pipe = coord.glink_pipe.ok_or("Modem IPC channel offline")?;
    let mut smem_bus = crate::drivers::qcom_ipc::Sm7150SmemBus;
    let target_rt::Coordinator {
        ref mut glink_client,
        ref mut qrtr,
        ..
    } = *coord;
    let res = qrtr
        .send_loc_start_session(&mut smem_bus, glink_client, &mut pipe)
        .map_err(|e| e.as_str());
    coord.glink_pipe = Some(pipe);
    let _ = crate::drivers::qcom_ipc::ring_apcs_modem_glink_doorbell();
    res
}

#[cfg(test)]
pub fn modem_loc_start_fix() -> Result<(), &'static str> {
    Err("Modem IPC channel offline")
}

#[cfg(not(test))]
pub fn modem_voice_dial(number: &str) -> Result<u8, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let mut pipe = coord.glink_pipe.ok_or("Cellular voice offline")?;
    let mut smem_bus = crate::drivers::qcom_ipc::Sm7150SmemBus;
    let target_rt::Coordinator {
        ref mut glink_client,
        ref mut qrtr,
        ..
    } = *coord;
    qrtr.send_voice_dial_call(&mut smem_bus, glink_client, &mut pipe, number)
        .map_err(|e| e.as_str())?;
    let cid = qrtr.modem_qmi.voice_last_call_id.max(1);
    coord.glink_pipe = Some(pipe);
    let _ = crate::drivers::qcom_ipc::ring_apcs_modem_glink_doorbell();
    Ok(cid)
}

#[cfg(test)]
pub fn modem_voice_dial(_number: &str) -> Result<u8, &'static str> {
    Err("Cellular voice offline")
}

#[cfg(not(test))]
pub fn modem_voice_end(call_id: u8) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let mut pipe = coord.glink_pipe.ok_or("Cellular voice offline")?;
    let mut smem_bus = crate::drivers::qcom_ipc::Sm7150SmemBus;
    let target_rt::Coordinator {
        ref mut glink_client,
        ref mut qrtr,
        ..
    } = *coord;
    let res = qrtr
        .send_voice_end_call(&mut smem_bus, glink_client, &mut pipe, call_id)
        .map_err(|e| e.as_str());
    coord.glink_pipe = Some(pipe);
    let _ = crate::drivers::qcom_ipc::ring_apcs_modem_glink_doorbell();
    res
}

#[cfg(test)]
pub fn modem_voice_end(_call_id: u8) -> Result<(), &'static str> {
    Err("Cellular voice offline")
}

#[cfg(not(test))]
pub fn modem_wms_send_pdu(pdu: &[u8]) -> Result<u16, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let mut pipe = coord.glink_pipe.ok_or("Messaging service offline")?;
    let mut smem_bus = crate::drivers::qcom_ipc::Sm7150SmemBus;
    let target_rt::Coordinator {
        ref mut glink_client,
        ref mut qrtr,
        ..
    } = *coord;
    qrtr.send_wms_raw_sms(&mut smem_bus, glink_client, &mut pipe, pdu)
        .map_err(|e| e.as_str())?;
    let msg_id = qrtr.modem_qmi.wms_last_msg_id;
    coord.glink_pipe = Some(pipe);
    let _ = crate::drivers::qcom_ipc::ring_apcs_modem_glink_doorbell();
    Ok(msg_id)
}

#[cfg(test)]
pub fn modem_wms_send_pdu(_pdu: &[u8]) -> Result<u16, &'static str> {
    Err("Messaging service offline")
}

#[cfg(not(test))]
pub fn set_boot_trace_hook(cb: Option<fn(&'static str)>) {
    *target_rt::BOOT_TRACE_HOOK.lock() = cb;
    crate::drivers::qcom_ipc::set_pil_trace_hook(cb);
}

#[cfg(not(test))]
pub fn wireless_kick_nonblocking_boot() -> WirelessRuntimeSnapshot {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !coord.snap.wifi_ready && !coord.wifi_bringup_active {
        crate::drivers::qcom_ipc::set_allow_modem_pas_smc(true);
        coord.pil_prep_pending = true;
        coord.wifi_bringup_active = true;
        coord.snap.modem_boot_action_label = "PIL: QUEUED";
    }
    if !coord.snap.bt_ready && !coord.bt_ctrl.as_ref().is_some_and(|b| b.last_error.is_some()) {
        coord.bt_bringup_pending = true;
    }
    coord.refresh_snapshot();
    coord.snap
}

#[cfg(test)]
pub fn wireless_kick_nonblocking_boot() -> WirelessRuntimeSnapshot {
    WirelessRuntimeSnapshot::empty()
}

#[cfg(not(test))]
pub fn wifi_set_enabled(enable: bool) -> Result<WirelessRuntimeSnapshot, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !enable {
        coord.pil_prep_pending = false;
        coord.wifi_bringup_active = false;
        coord.wifi_bringup_started_ms = None;
        coord.wifi_radio_init_started = false;
        coord.wifi_scan_in_progress = false;
        coord.wifi_connect_job = target_rt::WifiConnectJob::empty();
        coord.dns_probe_sent = false;
        if let Some(mut eapol) = coord.eapol.take() {
            eapol.zeroize();
        }
        coord.net_session.disconnect();
        if let Some(wf) = coord.wifi_ctrl.as_mut() {
            wf.disconnect();
            wf.power_rails_on = false;
            wf.bus.power_rails_on = false;
        }
        let _ = coord.power.power_down_wifi();
        coord.refresh_snapshot();
        return Ok(coord.snap);
    }
    if coord.snap.wifi_ready && coord.wifi_ctrl.as_ref().is_some_and(|w| w.power_rails_on) {
        return Ok(coord.snap);
    }
    let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    if !icnss_ok {
        coord.pil_prep_pending = false;
        coord.wifi_bringup_active = false;
        coord.refresh_snapshot();
        return Err("ENODEV: WCN3990 ICNSS MMIO unmapped");
    }
    crate::drivers::qcom_ipc::set_allow_modem_pas_smc(true);
    coord.pil_session = None;
    coord.rpmh_err = None;
    coord.pil_prep_pending = true;
    coord.wifi_bringup_active = true;
    coord.wifi_bringup_started_ms = None;
    coord.wifi_radio_init_started = false;
    coord.snap.modem_boot_action_label = "PIL: QUEUED";
    if let Some(wf) = coord.wifi_ctrl.as_mut() {
        wf.last_error = None;
    }
    coord.refresh_snapshot();
    Ok(coord.snap)
}

#[cfg(not(test))]
pub fn bt_set_enabled(enable: bool) -> Result<WirelessRuntimeSnapshot, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !enable {
        coord.bt_bringup_pending = false;
        coord.bt_bringup_started_ms = None;
        coord.bt_scan_pending = false;
        coord.bt_scan_done = None;
        coord.bt_conn_pending = false;
        coord.bt_conn_done = None;
        coord.bt_async_phase = target_rt::BtAsyncPhase::Idle;
        coord.bt_power_wait_until_ms = None;
        if let Some(bt) = coord.bt_ctrl.as_mut() {
            let _ = bt.disconnect_device();
            bt.power_rails_on = false;
        }
        let _ = coord.power.power_down_bluetooth();
        coord.refresh_snapshot();
        return Ok(coord.snap);
    }
    if coord.snap.bt_ready && coord.bt_ctrl.as_ref().is_some_and(|b| b.power_rails_on) {
        return Ok(coord.snap);
    }
    if !coord.bt_bringup_pending {
        coord.bt_bringup_pending = true;
        coord.bt_bringup_started_ms = None;
        coord.bt_skip_3m = false;
        coord.bt_edl_retried = false;
        coord.bt_async_phase = target_rt::BtAsyncPhase::Idle;
        coord.bt_power_wait_until_ms = None;
    }
    coord.refresh_snapshot();
    Ok(coord.snap)
}

#[cfg(not(test))]
pub fn wifi_scan_hardware(
    out: &mut [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
) -> Result<usize, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let wifi_stage = coord.wifi_ctrl.as_ref().map(|w| w.stage);
    let can_scan = wifi_stage.is_some_and(|s| {
        matches!(
            s,
            WifiHwStage::WmiReady
                | WifiHwStage::RadioReady
                | WifiHwStage::Scanning
                | WifiHwStage::ScanResultsReceived
                | WifiHwStage::Authenticating
                | WifiHwStage::Connected
        )
    });
    if !can_scan {
        if !coord.wifi_bringup_active && !coord.snap.wifi_ready && coord.snap.pil_diag_tuple.0 == 0 {
            target_rt::begin_shared_power_and_pil(&mut coord);
        }
        coord.refresh_snapshot();
        return Err(coord.snap.wifi_detail_label);
    }
    let Some(wf) = coord.wifi_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized");
    };
    let count = match wf.scan_networks() {
        Ok(c) => c,
        Err(e) => {
            if !matches!(wf.last_error, Some(WifiHwError::ModemMsaQmiPending)) {
                wf.last_error = Some(e);
            }
            coord.refresh_snapshot();
            return Err(e.as_str());
        }
    };
    let limit = count.min(out.len());
    for i in 0..limit {
        out[i] = wf.scan_results[i];
    }
    coord.refresh_snapshot();
    Ok(limit)
}

#[cfg(not(test))]
pub fn wifi_start_scan_async() -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let wifi_stage = coord.wifi_ctrl.as_ref().map(|w| w.stage);
    let can_scan = wifi_stage.is_some_and(|s| {
        matches!(
            s,
            WifiHwStage::WmiReady
                | WifiHwStage::RadioReady
                | WifiHwStage::Scanning
                | WifiHwStage::ScanResultsReceived
                | WifiHwStage::Authenticating
                | WifiHwStage::Connected
        )
    });
    if !can_scan {
        coord.wifi_scan_in_progress = false;
        if !coord.wifi_bringup_active && !coord.snap.wifi_ready && coord.snap.pil_diag_tuple.0 == 0 {
            target_rt::begin_shared_power_and_pil(&mut coord);
        }
        coord.refresh_snapshot();
        return Err(coord.snap.wifi_detail_label);
    }
    let res = match coord.wifi_ctrl.as_mut() {
        Some(wf) => wf.start_scan_async(),
        None => return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized"),
    };
    match res {
        Ok(()) => {
            coord.wifi_scan_in_progress = true;
            coord.refresh_snapshot();
            Ok(())
        }
        Err(e) => {
            coord.wifi_scan_in_progress = false;
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                if !matches!(wf.last_error, Some(WifiHwError::ModemMsaQmiPending)) {
                    wf.last_error = Some(e);
                }
            }
            coord.refresh_snapshot();
            Err(e.as_str())
        }
    }
}

#[cfg(test)]
pub fn wifi_start_scan_async() -> Result<(), &'static str> {
    Err("UNPROBED (HOST)")
}

#[cfg(not(test))]
pub fn wifi_poll_scan_step(
    out: &mut [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
) -> Option<Result<usize, &'static str>> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !coord.wifi_scan_in_progress {
        return None;
    }
    let res = match coord.wifi_ctrl.as_mut() {
        Some(wf) => wf.poll_scan_step(8),
        None => {
            coord.wifi_scan_in_progress = false;
            coord.refresh_snapshot();
            return Some(Err("ENODEV: WCN3990 Wi-Fi controller uninitialized"));
        }
    };
    match res {
        Ok(false) => None,
        Ok(true) => {
            coord.wifi_scan_in_progress = false;
            let limit = coord.wifi_ctrl.as_ref().map_or(0, |wf| {
                let n = wf.scan_count.min(out.len()).min(wf.scan_results.len());
                for i in 0..n {
                    out[i] = wf.scan_results[i];
                }
                n
            });
            coord.refresh_snapshot();
            Some(Ok(limit))
        }
        Err(e) => {
            coord.wifi_scan_in_progress = false;
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                if !matches!(wf.last_error, Some(WifiHwError::ModemMsaQmiPending)) {
                    wf.last_error = Some(e);
                }
            }
            coord.refresh_snapshot();
            Some(Err(e.as_str()))
        }
    }
}

#[cfg(test)]
pub fn wifi_poll_scan_step(
    _out: &mut [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
) -> Option<Result<usize, &'static str>> {
    None
}

const WIFI_BRINGUP_DEADLINE_MS: u64 = 12_000;
const BT_BRINGUP_DEADLINE_MS: u64 = 12_000;

#[cfg(not(test))]
pub fn poll_wireless_ipc_step(now_ms: u64) -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.wifi_bringup_active && !coord.snap.wifi_ready {
        let started = *coord.wifi_bringup_started_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(started) >= WIFI_BRINGUP_DEADLINE_MS {
            coord.wifi_bringup_active = false;
            coord.wifi_bringup_started_ms = None;
            coord.pil_prep_pending = false;
            coord.pil_session = None;
            coord.snap.modem_boot_action_label = "WIFI BRINGUP TIMEOUT";
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                if wf.last_error.is_none() {
                    wf.last_error = Some(crate::drivers::wcn3990_wifi::WifiHwError::ModemMsaQmiPending);
                }
            }
            coord.refresh_snapshot();
            return true;
        }
    } else if !coord.wifi_bringup_active {
        coord.wifi_bringup_started_ms = None;
    }
    let changed = target_rt::step_wireless_bringup_tick(&mut coord);
    if !coord.wifi_bringup_active || coord.snap.wifi_ready {
        coord.wifi_bringup_started_ms = None;
    }
    if changed {
        coord.refresh_snapshot();
    }
    changed
}

#[cfg(test)]
pub fn poll_wireless_ipc_step(_now_ms: u64) -> bool {
    false
}

#[cfg(not(test))]
pub fn poll_bt_async_step(now_ms: u64) -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.bt_bringup_pending {
        let started = *coord.bt_bringup_started_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(started) >= BT_BRINGUP_DEADLINE_MS {
            coord.bt_bringup_pending = false;
            coord.bt_bringup_started_ms = None;
            coord.bt_async_phase = target_rt::BtAsyncPhase::Idle;
            coord.bt_power_wait_until_ms = None;
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                if bt.last_error.is_none() {
                    bt.last_error = Some(crate::drivers::wcn3990_bt::BtHwError::ControllerSilentTimeout);
                }
            }
            coord.refresh_snapshot();
            return true;
        }
        let progressed = target_rt::step_bt_async_state(&mut coord, now_ms);
        if !coord.bt_bringup_pending {
            coord.bt_bringup_started_ms = None;
        }
        if progressed {
            coord.refresh_snapshot();
        }
        return progressed;
    }
    coord.bt_bringup_started_ms = None;
    if coord.bt_scan_pending {
        let res = match coord.bt_ctrl.as_mut() {
            Some(bt) => bt.poll_scan_step_nb(now_ms),
            None => Err(crate::drivers::wcn3990_bt::BtHwError::UartNotReady),
        };
        match res {
            Ok(Some(cnt)) => {
                coord.bt_scan_pending = false;
                coord.bt_scan_done = Some(Ok(cnt));
                coord.refresh_snapshot();
                return true;
            }
            Ok(None) => return false,
            Err(e) => {
                let err_str = if let Some(bt) = coord.bt_ctrl.as_mut() {
                    if bt.last_error.is_none() {
                        bt.last_error = Some(e);
                    }
                    bt.last_error.unwrap_or(e).as_str()
                } else {
                    e.as_str()
                };
                coord.bt_scan_pending = false;
                coord.bt_scan_done = Some(Err(err_str));
                coord.refresh_snapshot();
                return true;
            }
        }
    }
    if coord.bt_conn_pending {
        let res = match coord.bt_ctrl.as_mut() {
            Some(bt) => bt.poll_connect_step_nb(now_ms),
            None => Err(crate::drivers::wcn3990_bt::BtHwError::UartNotReady),
        };
        match res {
            Ok(Some(())) => {
                coord.bt_conn_pending = false;
                coord.bt_conn_done = Some(Ok(()));
                coord.refresh_snapshot();
                return true;
            }
            Ok(None) => return false,
            Err(e) => {
                let err_str = e.as_str();
                coord.bt_conn_pending = false;
                coord.bt_conn_done = Some(Err(err_str));
                coord.refresh_snapshot();
                return true;
            }
        }
    }
    let Some(bt) = coord.bt_ctrl.as_mut() else {
        return false;
    };
    let prev_stage = bt.stage;
    let prev_addr = bt.connected_addr;
    let handled = bt.pump_idle_hci_events(4);
    if handled > 0 || bt.stage != prev_stage || bt.connected_addr != prev_addr {
        coord.refresh_snapshot();
        true
    } else {
        false
    }
}

#[cfg(test)]
pub fn poll_bt_async_step(_now_ms: u64) -> bool {
    false
}

#[cfg(not(test))]
pub fn poll_wifi_net_step(now_ms: u64) -> bool {
    use crate::drivers::wcn3990_wifi::WifiHwStage;
    use crate::drivers::wifi_net::{ieee80211_data_to_ethernet, DhcpState, EapolStage};

    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let prev_ip = coord.net_session.ip_addr;
    let prev_dhcp = coord.net_session.dhcp_state;
    let prev_eapol = coord.eapol.as_ref().map(|e| (e.stage, e.keys_installed));

    if coord.wifi_connect_job.active {
        if let Some(mut pbk) = coord.wifi_connect_job.pbkdf2 {
            if let Some(pmk) = pbk.step_chunk(256) {
                coord.wifi_connect_job.pmk = Some(pmk);
                coord.wifi_connect_job.pbkdf2 = None;
                let spa = coord.net_session.mac;
                let snonce = target_rt::make_snonce(coord.wifi_connect_job.bssid, spa);
                coord.eapol = Some(crate::drivers::wifi_net::EapolFourWayHandshake::new(
                    pmk,
                    coord.wifi_connect_job.bssid,
                    spa,
                    snonce,
                ));
            } else {
                coord.wifi_connect_job.pbkdf2 = Some(pbk);
                return false;
            }
        }
        if !coord.wifi_connect_job.assoc_started {
            let ssid_len = (coord.wifi_connect_job.ssid_len as usize).min(32);
            let mut ssid_tmp = [0u8; 32];
            ssid_tmp[..ssid_len].copy_from_slice(&coord.wifi_connect_job.ssid[..ssid_len]);
            let ssid_str = core::str::from_utf8(&ssid_tmp[..ssid_len]).unwrap_or("");
            let bssid = coord.wifi_connect_job.bssid;
            let sec = coord.wifi_connect_job.sec;
            let has_psk = coord.wifi_connect_job.has_psk;
            let res = match coord.wifi_ctrl.as_mut() {
                Some(wf) => wf.start_connect_async(ssid_str, bssid, sec, has_psk),
                None => Err(crate::drivers::wcn3990_wifi::WifiHwError::WmiNotReady),
            };
            match res {
                Ok(true) => {
                    coord.wifi_connect_job.active = false;
                    coord.wifi_connect_job.last_error = None;
                    if sec == Iee80211Security::Open {
                        let mut dhcp_frame = [0u8; 600];
                        if let Ok(dlen) = coord.net_session.build_dhcp_discover(&mut dhcp_frame) {
                            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                                let _ = wf.send_data_frame(&dhcp_frame[..dlen]);
                            }
                        }
                    }
                    coord.refresh_snapshot();
                    return true;
                }
                Ok(false) => {
                    coord.wifi_connect_job.assoc_started = true;
                    return false;
                }
                Err(e) => {
                    coord.wifi_connect_job.active = false;
                    coord.wifi_connect_job.last_error = Some(e.as_str());
                    coord.refresh_snapshot();
                    return true;
                }
            }
        } else {
            let sec = coord.wifi_connect_job.sec;
            let step_res = match coord.wifi_ctrl.as_mut() {
                Some(wf) => wf.poll_connect_step(),
                None => Err(crate::drivers::wcn3990_wifi::WifiHwError::WmiNotReady),
            };
            match step_res {
                Ok(true) => {
                    coord.wifi_connect_job.active = false;
                    coord.wifi_connect_job.last_error = None;
                    if sec == Iee80211Security::Open {
                        let mut dhcp_frame = [0u8; 600];
                        if let Ok(dlen) = coord.net_session.build_dhcp_discover(&mut dhcp_frame) {
                            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                                let _ = wf.send_data_frame(&dhcp_frame[..dlen]);
                            }
                        }
                    }
                    coord.refresh_snapshot();
                    return true;
                }
                Ok(false) => return false,
                Err(e) => {
                    coord.wifi_connect_job.active = false;
                    coord.wifi_connect_job.last_error = Some(e.as_str());
                    coord.refresh_snapshot();
                    return true;
                }
            }
        }
    }

    let is_connected = coord
        .wifi_ctrl
        .as_ref()
        .is_some_and(|w| matches!(w.stage, WifiHwStage::Connected | WifiHwStage::Authenticating));
    if !is_connected {
        return false;
    }

    let mut changed = false;
    let bssid = coord.wifi_ctrl.as_ref().map_or([0; 6], |w| w.associated_bssid);
    let mac = coord.net_session.mac;

    // 1. Check EAPOL timeout before processing RX
    if let Some(eapol) = coord.eapol.as_mut() {
        if !eapol.keys_installed && eapol.poll_timeout(now_ms).is_err() {
            eapol.zeroize();
            coord.eapol = None;
            coord.net_session.disconnect();
            coord.dns_probe_sent = false;
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                wf.disconnect();
            }
            coord.refresh_snapshot();
            return true;
        }
    }

    // 2. Poll up to 4 frames from WCN3990 Copy Engine RX ring
    let mut rx_raw = [0u8; 1600];
    let mut eth_scratch = [0u8; 1600];
    for _ in 0..4 {
        let rx_n = match coord.wifi_ctrl.as_mut() {
            Some(wf) => match wf.try_poll_data_frame(&mut rx_raw) {
                Ok(Some(n)) if n >= 14 => n,
                _ => break,
            },
            None => break,
        };
        // Accept raw Ethernet (`ethertype` at 12..14) or convert 802.11 LLC/SNAP frame to 802.3
        let eth_len = if let Ok(n) = ieee80211_data_to_ethernet(&rx_raw[..rx_n], &mut eth_scratch) {
            n
        } else {
            let c = rx_n.min(eth_scratch.len());
            eth_scratch[..c].copy_from_slice(&rx_raw[..c]);
            c
        };
        if eth_len < 14 {
            continue;
        }
        let ethertype = u16::from_be_bytes([eth_scratch[12], eth_scratch[13]]);
        if ethertype == 0x888E {
            let mut eapol_tx = [0u8; 512];
            let mut key_to_install: Option<[u8; 16]> = None;
            let mut gtk_to_install: Option<([u8; 32], u8)> = None;
            let reply_len = if let Some(eapol) = coord.eapol.as_mut() {
                let was_installed = eapol.keys_installed;
                match eapol.process_eapol_rx(&eth_scratch[14..eth_len], &mut eapol_tx) {
                    Ok(n) => {
                        if !was_installed && eapol.keys_installed && eapol.stage == EapolStage::Msg4SentInstalled {
                            key_to_install = Some(eapol.tk());
                            if eapol.gtk_len > 0 {
                                gtk_to_install = Some((eapol.gtk, eapol.gtk_len));
                            }
                        }
                        n
                    }
                    Err(_) => 0,
                }
            } else {
                0
            };
            if reply_len > 0 && 14 + reply_len <= eth_scratch.len() {
                let mut eth_out = [0u8; 526];
                eth_out[..6].copy_from_slice(&bssid);
                eth_out[6..12].copy_from_slice(&mac);
                eth_out[12..14].copy_from_slice(&0x888Eu16.to_be_bytes());
                eth_out[14..14 + reply_len].copy_from_slice(&eapol_tx[..reply_len]);
                if let Some(wf) = coord.wifi_ctrl.as_mut() {
                    let _ = wf.send_data_frame(&eth_out[..14 + reply_len]);
                }
            }
            if let Some(tk) = key_to_install {
                if let Some(wf) = coord.wifi_ctrl.as_mut() {
                    let _ = wf.install_pairwise_key(&tk);
                    if let Some((gtk, gtk_len)) = gtk_to_install {
                        let gl = (gtk_len as usize).min(gtk.len());
                        if gl > 0 {
                            let _ = wf.install_group_key(1, &gtk[..gl]);
                        }
                    }
                }
                let mut dhcp_frame = [0u8; 600];
                if let Ok(dlen) = coord.net_session.build_dhcp_discover(&mut dhcp_frame) {
                    if let Some(wf) = coord.wifi_ctrl.as_mut() {
                        let _ = wf.send_data_frame(&dhcp_frame[..dlen]);
                    }
                }
                changed = true;
            }
        } else {
            let mut reply = [0u8; 600];
            if let Ok(rlen) = coord.net_session.ingest_ethernet_rx_at(&eth_scratch[..eth_len], now_ms, &mut reply) {
                if rlen > 0 {
                    if let Some(wf) = coord.wifi_ctrl.as_mut() {
                        let _ = wf.send_data_frame(&reply[..rlen]);
                    }
                }
            }
        }
    }

    // 3. Step DHCP lease / T1/T2 renewal timer when bound
    let mut lease_tx = [0u8; 600];
    if let Ok(tlen) = coord.net_session.step_dhcp_lease(now_ms, &mut lease_tx) {
        if tlen > 0 {
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                let _ = wf.send_data_frame(&lease_tx[..tlen]);
            }
            changed = true;
        }
    }

    // 4. Send real gateway ARP + DNS A-record reachability probe once after DHCP lease binds
    if coord.net_session.dhcp_state == DhcpState::Bound && !coord.dns_probe_sent {
        let gw_ip = coord.net_session.gateway_ip;
        if gw_ip != [0; 4] {
            let mut arp = [0u8; 64];
            if let Ok(alen) = coord.net_session.build_arp_request(gw_ip, &mut arp) {
                if let Some(wf) = coord.wifi_ctrl.as_mut() {
                    let _ = wf.send_data_frame(&arp[..alen]);
                }
            }
        }
        if coord.net_session.dns_ip != [0; 4] {
            let mut dns = [0u8; 256];
            if let Ok(dlen) = coord.net_session.build_dns_a_query(b"connectivitycheck.gstatic.com", 0x494E, &mut dns) {
                if let Some(wf) = coord.wifi_ctrl.as_mut() {
                    let _ = wf.send_data_frame(&dns[..dlen]);
                }
            }
        }
        coord.dns_probe_sent = true;
        changed = true;
    }

    let cur_eapol = coord.eapol.as_ref().map(|e| (e.stage, e.keys_installed));
    if changed
        || coord.net_session.ip_addr != prev_ip
        || coord.net_session.dhcp_state != prev_dhcp
        || cur_eapol != prev_eapol
    {
        if coord.net_session.dhcp_state == DhcpState::Bound
            && coord.net_session.connectivity == crate::drivers::wifi_net::ConnectivityVerdict::Disconnected
        {
            coord.net_session.connectivity = crate::drivers::wifi_net::ConnectivityVerdict::LocalSubnetDhcpBound;
        }
        coord.refresh_snapshot();
        true
    } else {
        false
    }
}

#[cfg(test)]
pub fn poll_wifi_net_step(_now_ms: u64) -> bool {
    false
}

#[cfg(not(test))]
pub fn wifi_connect_with_passphrase(
    ssid: &str,
    bssid: [u8; 6],
    sec: Iee80211Security,
    passphrase: &[u8],
) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if sec == Iee80211Security::Wpa3Sae {
        return Err("EOPNOTSUPP: WPA3-SAE Dragonfly not implemented; use Open or WPA2-PSK");
    }
    if coord.wifi_ctrl.is_none() {
        return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized");
    }
    let pbk = if matches!(sec, Iee80211Security::WpaPsk | Iee80211Security::Wpa2Psk) {
        Some(
            crate::drivers::wifi_net::Pbkdf2HmacSha1State::new(passphrase, ssid.as_bytes())
                .map_err(|e| e.as_str())?,
        )
    } else {
        None
    };
    coord.eapol = None;
    coord.dns_probe_sent = false;
    let mut job = target_rt::WifiConnectJob::empty();
    job.active = true;
    let n = ssid.len().min(32);
    job.ssid[..n].copy_from_slice(&ssid.as_bytes()[..n]);
    job.ssid_len = n as u8;
    job.bssid = bssid;
    job.sec = sec;
    job.has_psk = !passphrase.is_empty();
    job.pbkdf2 = pbk;
    coord.wifi_connect_job = job;
    coord.refresh_snapshot();
    Ok(())
}

#[cfg(not(test))]
pub fn wifi_connect_poll_status() -> Option<Result<(), &'static str>> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.wifi_connect_job.active {
        return None;
    }
    if let Some(err) = coord.wifi_connect_job.last_error.take() {
        return Some(Err(err));
    }
    None
}

#[cfg(not(test))]
pub fn wifi_connect_hardware(
    ssid: &str,
    bssid: [u8; 6],
    sec: Iee80211Security,
    has_psk: bool,
) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(wf) = coord.wifi_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized");
    };
    let res = wf.connect_with_security(ssid, bssid, sec, has_psk).map_err(|e| e.as_str());
    coord.refresh_snapshot();
    res
}

#[cfg(not(test))]
pub fn wifi_disconnect_hardware() -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    coord.wifi_connect_job = target_rt::WifiConnectJob::empty();
    coord.dns_probe_sent = false;
    if let Some(mut eapol) = coord.eapol.take() {
        eapol.zeroize();
    }
    coord.net_session.disconnect();
    if let Some(wf) = coord.wifi_ctrl.as_mut() {
        wf.disconnect();
    }
    coord.refresh_snapshot();
    Ok(())
}

#[cfg(not(test))]
pub fn bt_start_scan_async(now_ms: u64) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    coord.bt_scan_done = None;
    let res = match coord.bt_ctrl.as_mut() {
        Some(bt) => bt.start_scan_ble_classic_nb(now_ms).map_err(|e| e.as_str()),
        None => return Err("ENODEV: WCN3990 BT controller uninitialized"),
    };
    res?;
    coord.bt_scan_pending = true;
    coord.refresh_snapshot();
    Ok(())
}

#[cfg(not(test))]
pub fn bt_poll_scan_step(
    out: &mut [BtDiscoveredDevice; BT_MAX_DISCOVERED],
) -> Option<Result<usize, &'static str>> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let res = coord.bt_scan_done.take()?;
    match res {
        Ok(cnt) => {
            let limit = coord.bt_ctrl.as_ref().map_or(0, |bt| {
                let n = cnt.min(out.len()).min(bt.discovered.len());
                for i in 0..n {
                    out[i] = bt.discovered[i];
                }
                n
            });
            Some(Ok(limit))
        }
        Err(e) => Some(Err(e)),
    }
}

#[cfg(not(test))]
pub fn bt_start_connect_async(addr: [u8; 6], is_ble: bool, now_ms: u64) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    coord.bt_conn_done = None;
    let res = match coord.bt_ctrl.as_mut() {
        Some(bt) => {
            let peer_addr_type = bt
                .discovered
                .iter()
                .find(|d| d.valid && d.bd_addr == addr)
                .map_or(0, |d| d.addr_type & 0x03);
            bt.start_connect_nb(addr, is_ble, peer_addr_type, now_ms)
                .map_err(|e| e.as_str())
        }
        None => return Err("ENODEV: WCN3990 BT controller uninitialized"),
    };
    res?;
    coord.bt_conn_pending = true;
    coord.refresh_snapshot();
    Ok(())
}

#[cfg(not(test))]
pub fn bt_poll_connect_step() -> Option<Result<(), &'static str>> {
    target_rt::HANOIP_WIRELESS.lock().bt_conn_done.take()
}

#[cfg(not(test))]
pub fn bt_scan_hardware(
    out: &mut [BtDiscoveredDevice; BT_MAX_DISCOVERED],
) -> Result<usize, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(bt) = coord.bt_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 BT controller uninitialized");
    };
    let count = match bt.scan_ble_and_classic() {
        Ok(c) => c,
        Err(e) => {
            if bt.last_error.is_none() || matches!(bt.stage, BtHwStage::HciReady | BtHwStage::Connected) {
                bt.last_error = Some(e);
            }
            let err_str = bt.last_error.unwrap_or(e).as_str();
            coord.refresh_snapshot();
            return Err(err_str);
        }
    };
    let limit = count.min(out.len());
    for i in 0..limit {
        out[i] = bt.discovered[i];
    }
    coord.refresh_snapshot();
    Ok(limit)
}

#[cfg(not(test))]
pub fn bt_connect_hardware(addr: [u8; 6], is_ble: bool) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(bt) = coord.bt_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 BT controller uninitialized");
    };
    let peer_addr_type = bt
        .discovered
        .iter()
        .find(|d| d.valid && d.bd_addr == addr)
        .map_or(0, |d| d.addr_type & 0x03);
    let res = if is_ble {
        bt.le_connect_device(addr, peer_addr_type)
    } else {
        bt.connect_device(addr)
    }
    .map_err(|e| e.as_str());
    coord.refresh_snapshot();
    res
}

#[cfg(not(test))]
pub fn bt_disconnect_hardware() -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    coord.bt_conn_pending = false;
    coord.bt_conn_done = None;
    if let Some(bt) = coord.bt_ctrl.as_mut() {
        let _ = bt.disconnect_device();
    }
    coord.refresh_snapshot();
    Ok(())
}

//! `hanoip` wireless runtime coordinator struct, scratch buffers, and timer helpers.

use super::*;
pub use crate::drivers::geni_uart::{self, GeniSeUart, GeniUartBus, Sm7150Se3UartBus};

// Static BSS firmware scratch buffers (zero heap allocation, zero unsafe)
pub(super) static PIL_MDT_SCRATCH: crate::sync::Spinlock<[u8; 131_072]> = crate::sync::Spinlock::new([0u8; 131_072]);
pub(super) static BT_FW_SCRATCH: crate::sync::Spinlock<[u8; 262_144]> = crate::sync::Spinlock::new([0u8; 262_144]);
pub(super) static BT_NVM_SCRATCH: crate::sync::Spinlock<[u8; 16_384]> = crate::sync::Spinlock::new([0u8; 16_384]);
pub(super) static WLAN_BDF_SCRATCH: crate::sync::Spinlock<[u8; 262_144]> = crate::sync::Spinlock::new([0u8; 262_144]);
pub(super) static BOOT_TRACE_HOOK: crate::sync::Spinlock<Option<fn(&'static str)>> =
    crate::sync::Spinlock::new(None);

#[inline]
pub fn emit_boot_trace(label: &'static str) {
    if let Some(cb) = *BOOT_TRACE_HOOK.lock() {
        cb(label);
    }
}
pub use crate::drivers::qcom_ipc::{
    self, GlinkNativeClient, GlinkSmemPipePair, ModemBootAction, ModemPilSession,
    ModemPilStepResult, ModemRuntimeState, ModemWlanIpcState, ModemWlanStage,
    QrtrRouterClient, Sm7150ModemPilBackend, Sm7150SmemBus, WlfwClientStage,
};
pub use crate::drivers::rpmh::{
    self, CmdDbSummary, RpmhError, RpmhRscController, Sm7150AppsRscBus, WirelessPowerManager,
    CONSUMER_BT, CONSUMER_WIFI,
};
pub use crate::drivers::wcn3990_bt::{
    BtHwError, BtUartTransport, OwnedGeniSe3BtTransport, Wcn3990BtController,
};
pub use crate::drivers::wcn3990_wifi::{
    IcnssPlatformConfig, Sm7150IcnssHwBus, Wcn3990WifiController, WifiHwError,
};
pub use crate::drivers::wifi_net::{
    hmac_sha1, DhcpState, EapolFourWayHandshake, Pbkdf2HmacSha1State, WifiNetSession,
};
pub use crate::fs::ext4_ro;
pub use crate::fs::vfat_ro::{self, BtFirmwareCatalog, Elf32ProgramHeader};
pub use crate::hal::platform::ufs_hanoip::{self, UfsRoFirmwareReader};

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
    pub wifi_last_progress_ms: Option<u64>,
    pub wifi_last_progress_sig: (u64, u32, u32, usize),
    pub wlfw_recovery_attempts: u8,
    pub wifi_radio_init_started: bool,
    pub wifi_connect_job: WifiConnectJob,
    pub bt_bringup_pending: bool,
    pub bt_bringup_started_ms: Option<u64>,
    pub bt_last_progress_ms: Option<u64>,
    pub bt_last_progress_sig: (u8, usize, usize, u8),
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
            wifi_last_progress_ms: None,
            wifi_last_progress_sig: (0, 0, 0, 0),
            wlfw_recovery_attempts: 0,
            wifi_radio_init_started: false,
            wifi_connect_job: WifiConnectJob::empty(),
            bt_bringup_pending: false,
            bt_bringup_started_ms: None,
            bt_last_progress_ms: None,
            bt_last_progress_sig: (0, 0, 0, 0),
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
        let remote_intents_cnt = self
            .glink_client
            .remote_intents
            .iter()
            .filter(|i| i.active)
            .count() as u32;
        self.snap.w_ipc_diag_tuple = (
            self.glink_client.rx_frames,
            self.glink_client.tx_frames,
            (self.qrtr.hello_received as u32)
                | (((self.qrtr.online_service_count() as u32) & 0xFF) << 8)
                | ((remote_intents_cnt & 0xFF) << 16)
                | (((self.qrtr.post_hello_mask as u32) & 0xFF) << 24),
            self.qrtr.total_new_servers,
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

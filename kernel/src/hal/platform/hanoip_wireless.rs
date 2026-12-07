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
#[path = "hanoip_wireless/bt_bringup.rs"]
mod bt_bringup;
#[cfg(not(test))]
#[path = "hanoip_wireless/coord.rs"]
mod coord;
#[cfg(not(test))]
#[path = "hanoip_wireless/modem_pil.rs"]
mod modem_pil;
#[cfg(not(test))]
#[path = "hanoip_wireless/wifi_bringup.rs"]
mod wifi_bringup;

#[cfg(not(test))]
mod target_rt {
    pub use super::bt_bringup::*;
    pub use super::coord::*;
    pub use super::modem_pil::*;
    pub use super::wifi_bringup::*;
}

#[path = "hanoip_wireless/modem_api.rs"]
mod modem_api;
#[path = "hanoip_wireless/wifi_bt_api.rs"]
mod wifi_bt_api;

pub use modem_api::*;
pub use wifi_bt_api::*;

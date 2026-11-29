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
use crate::drivers::wcn3990_wifi::{Iee80211Security, WifiHwStage, WifiRealScanEntry, WIFI_MAX_SCAN_RESULTS};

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
    pub tz_pas_modem_ok: bool,
    pub glink_ipcrtr_open: bool,
    pub qmi_wlfw_online: bool,
    pub wifi_stage: WifiHwStage,
    pub wifi_stage_label: &'static str,
    pub wifi_detail_label: &'static str,
    pub wifi_ce_dma_ready: bool,
    pub wifi_ready: bool,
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
            tz_pas_modem_ok: false,
            glink_ipcrtr_open: false,
            qmi_wlfw_online: false,
            wifi_stage: WifiHwStage::Unprobed,
            wifi_stage_label: "UNPROBED (HOST)",
            wifi_detail_label: "Not executed on SM7150 silicon",
            wifi_ce_dma_ready: false,
            wifi_ready: false,
        }
    }
}

#[cfg(not(test))]
mod target_rt {
    extern crate alloc;
    use alloc::vec;

    use super::*;
    use crate::drivers::geni_uart::{self, GeniSeUart, Sm7150Se3UartBus};
    use crate::drivers::qcom_ipc::{self, ModemWlanIpcState, ModemWlanStage};
    use crate::drivers::rpmh::{self, CmdDbSummary, RpmhRscController, Sm7150AppsRscBus, WirelessPowerManager, CONSUMER_BT, CONSUMER_WIFI};
    use crate::drivers::wcn3990_bt::{BtHwError, OwnedGeniSe3BtTransport, Wcn3990BtController};
    use crate::drivers::wcn3990_wifi::{IcnssPlatformConfig, Sm7150IcnssHwBus, Wcn3990WifiController, WifiHwError};
    use crate::fs::vfat_ro::{self, BtFirmwareCatalog};
    use crate::hal::platform::ufs_hanoip::{self, UfsRoFirmwareReader};

    pub struct Coordinator {
        pub power: WirelessPowerManager<Sm7150AppsRscBus>,
        pub ipc: ModemWlanIpcState,
        pub bt_fw_cat: BtFirmwareCatalog,
        pub bt_fw_part_found: bool,
        pub bt_ctrl: Option<Wcn3990BtController<OwnedGeniSe3BtTransport>>,
        pub wifi_ctrl: Option<Wcn3990WifiController<Sm7150IcnssHwBus>>,
        pub ce_tx_ring_phys: u64,
        pub ce_rx_ring_phys: u64,
        pub snap: WirelessRuntimeSnapshot,
    }

    impl Coordinator {
        pub const fn uninit() -> Self {
            Self {
                power: WirelessPowerManager::new(RpmhRscController::new(Sm7150AppsRscBus)),
                ipc: ModemWlanIpcState::unprobed(),
                bt_fw_cat: BtFirmwareCatalog::empty(),
                bt_fw_part_found: false,
                bt_ctrl: None,
                wifi_ctrl: None,
                ce_tx_ring_phys: 0,
                ce_rx_ring_phys: 0,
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
            self.snap.tz_pas_modem_ok = self.ipc.tz_pas_supported;
            self.snap.glink_ipcrtr_open = self.ipc.glink_ipcrtr_open;
            self.snap.qmi_wlfw_online = self.ipc.wlfw_endpoint.online;
            self.snap.wifi_ce_dma_ready = self.ce_tx_ring_phys != 0 && self.ce_rx_ring_phys != 0;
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
            }
            if let Some(wf) = self.wifi_ctrl.as_ref() {
                self.snap.wifi_stage = wf.stage;
                self.snap.wifi_stage_label = wf.stage.short_label();
                self.snap.wifi_ready = matches!(
                    wf.stage,
                    WifiHwStage::WmiInitialized | WifiHwStage::Scanning | WifiHwStage::Associating | WifiHwStage::Connected
                );
                self.snap.wifi_detail_label = match wf.last_error {
                    Some(e) => e.as_str(),
                    None => self.ipc.stage.short_label(),
                };
            }
        }
    }

    pub static HANOIP_WIRELESS: crate::sync::Spinlock<Coordinator> =
        crate::sync::Spinlock::new(Coordinator::uninit());

    pub fn init_shared_power_and_ipc(coord: &mut Coordinator) {
        if let Some(ptr) = rpmh::read_cmd_db_phys_ptr() {
            if let Ok(db) = rpmh::parse_live_cmd_db(ptr) {
                let _ = coord.power.rsc.init(db);
            }
        } else {
            // Check canonical AOP CMD-DB physical address inside `xbl_aop_mem@85e00000` if mapped
            if let Ok(db) = rpmh::parse_live_cmd_db(0x85F2_0000) {
                let _ = coord.power.rsc.init(db);
            } else {
                let _ = coord.power.rsc.init(CmdDbSummary::empty());
            }
        }

        if let Ok(toc) = qcom_ipc::probe_live_smem_toc() {
            coord.ipc.smem = toc;
            coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
        } else {
            coord.ipc.stage = ModemWlanStage::SmemUnmappedOrBlank;
        }
        coord.ipc.tz_pas_supported = qcom_ipc::query_tz_pas_modem_supported();

        if let Some(modem_part) = ufs_hanoip::find_ro_firmware_partition(&["modem_a", "modem", "vendor_firmware_mnt"]) {
            let mut reader = UfsRoFirmwareReader { part: modem_part };
            if let Ok((cnt, elf_opt)) = vfat_ro::scan_modem_wlan_firmware_presence(&mut reader) {
                coord.ipc.modem_fw_files_found = cnt;
                coord.snap.modem_elf_valid = elf_opt.is_some();
                if cnt > 0 && coord.ipc.smem.valid && !coord.ipc.wlfw_endpoint.online {
                    coord.ipc.stage = ModemWlanStage::ModemElfLoadedNeedTzAuth;
                }
            }
        }
        let _ = qcom_ipc::ring_apcs_modem_glink_doorbell();
    }

    pub fn bring_up_bt_controller(
        coord: &mut Coordinator,
        se3_mapped: bool,
        tlmm_mapped: bool,
        seeded_bd_addr: Option<[u8; 6]>,
    ) {
        let power_ok = coord.power.power_up_bluetooth().is_ok();
        if !se3_mapped || !tlmm_mapped {
            return;
        }
        let (m_on, s_on, se3_on) = geni_uart::enable_se3_clocks_and_pins();
        coord.snap.bt_se3_clks_on = m_on && s_on && se3_on;
        let mut uart = GeniSeUart::new(Sm7150Se3UartBus);
        if uart.init_uart_8n1(m_on, s_on, se3_on).is_err() {
            return;
        }

        // Read-only scan/load of Cherokee `crbtfw*.tlv` & `crnv*.bin` from UFS `bt_firmware`
        let mut fw_vec: Option<vec::Vec<u8>> = None;
        let mut nvm_vec: Option<vec::Vec<u8>> = None;
        if let Some(bt_part) = ufs_hanoip::find_ro_firmware_partition(&["bt_firmware_a", "bt_firmware", "bt_firmware_b"]) {
            coord.bt_fw_part_found = true;
            let mut rdr = UfsRoFirmwareReader { part: bt_part };
            if let Ok(cat) = vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, None) {
                coord.bt_fw_cat = cat;
                if cat.fw_file_found && cat.fw_size > 0 && cat.fw_size <= 262_144 {
                    let mut v = vec![0u8; cat.fw_size as usize];
                    let mut n_dummy = [0u8; 0];
                    if vfat_ro::scan_and_load_bt_firmware(&mut rdr, Some(&mut v), None).is_ok() {
                        fw_vec = Some(v);
                    }
                    let _ = &mut n_dummy;
                }
                if cat.nvm_file_found && cat.nvm_size > 0 && cat.nvm_size <= 16_384 {
                    let mut v = vec![0u8; cat.nvm_size as usize];
                    if vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, Some(&mut v)).is_ok() {
                        nvm_vec = Some(v);
                    }
                }
            }
        }

        let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
        let _ = bt.probe_full_with_firmware(
            power_ok,
            seeded_bd_addr,
            fw_vec.as_deref(),
            nvm_vec.as_deref(),
        );
        if !power_ok && bt.last_error.is_none() {
            bt.last_error = Some(BtHwError::PowerRailOff);
        }
        coord.bt_ctrl = Some(bt);
    }

    pub fn bring_up_wifi_controller(
        coord: &mut Coordinator,
        icnss_mapped: bool,
        cfg: IcnssPlatformConfig,
    ) {
        let power_ok = coord.power.power_up_wifi().is_ok();
        let _ = coord.power.power_up_modem_proxy();

        if coord.ce_tx_ring_phys == 0 {
            if let Ok(f) = crate::mm::FRAME_ALLOCATOR.lock().alloc_frame() {
                coord.ce_tx_ring_phys = f.0 as u64;
            }
        }
        if coord.ce_rx_ring_phys == 0 {
            if let Ok(f) = crate::mm::FRAME_ALLOCATOR.lock().alloc_frame() {
                coord.ce_rx_ring_phys = f.0 as u64;
            }
        }

        let msa_qmi = coord.ipc.wlfw_endpoint.online;
        let bus = Sm7150IcnssHwBus::new_gated(icnss_mapped, power_ok, msa_qmi, coord.ce_tx_ring_phys);
        let mut wifi = Wcn3990WifiController::new(bus, cfg);
        wifi.power_rails_on = power_ok;
        if let Err(e) = wifi.validate_platform() {
            wifi.last_error = Some(e);
        } else if msa_qmi && coord.ce_tx_ring_phys != 0 && coord.ce_rx_ring_phys != 0 {
            if let Err(e) = wifi.initialize_radio(coord.ce_tx_ring_phys, coord.ce_rx_ring_phys) {
                wifi.last_error = Some(e);
            }
        } else if !power_ok {
            wifi.last_error = Some(WifiHwError::PowerSuppliesNotReady);
        } else {
            wifi.last_error = Some(WifiHwError::ModemMsaQmiPending);
        }
        coord.wifi_ctrl = Some(wifi);
    }
}

#[cfg(not(test))]
pub fn probe_and_init_wireless(
    se3_mapped: bool,
    tlmm_mapped: bool,
    icnss_mapped: bool,
    icnss_cfg: crate::drivers::wcn3990_wifi::IcnssPlatformConfig,
    bt_seeded_mac: Option<[u8; 6]>,
) -> WirelessRuntimeSnapshot {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    target_rt::init_shared_power_and_ipc(&mut coord);
    target_rt::bring_up_bt_controller(&mut coord, se3_mapped, tlmm_mapped, bt_seeded_mac);
    target_rt::bring_up_wifi_controller(&mut coord, icnss_mapped, icnss_cfg);
    coord.refresh_snapshot();
    coord.snap
}

#[cfg(not(test))]
pub fn wireless_snapshot() -> WirelessRuntimeSnapshot {
    target_rt::HANOIP_WIRELESS.lock().snap
}

#[cfg(test)]
pub fn wireless_snapshot() -> WirelessRuntimeSnapshot {
    WirelessRuntimeSnapshot::empty()
}

#[cfg(not(test))]
pub fn wifi_set_enabled(enable: bool) -> Result<WirelessRuntimeSnapshot, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !enable {
        if let Some(wf) = coord.wifi_ctrl.as_mut() {
            wf.disconnect();
            wf.power_rails_on = false;
            wf.bus.power_rails_on = false;
        }
        let _ = coord.power.power_down_wifi();
        coord.refresh_snapshot();
        return Ok(coord.snap);
    }
    let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    let cfg = coord
        .wifi_ctrl
        .as_ref()
        .map_or(crate::drivers::wcn3990_wifi::IcnssPlatformConfig::empty(), |w| w.cfg);
    target_rt::init_shared_power_and_ipc(&mut coord);
    target_rt::bring_up_wifi_controller(&mut coord, icnss_ok, cfg);
    coord.refresh_snapshot();
    if coord.snap.wifi_ready {
        Ok(coord.snap)
    } else {
        Err(coord.snap.wifi_detail_label)
    }
}

#[cfg(not(test))]
pub fn bt_set_enabled(enable: bool) -> Result<WirelessRuntimeSnapshot, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if !enable {
        if let Some(bt) = coord.bt_ctrl.as_mut() {
            let _ = bt.disconnect_device();
            bt.power_rails_on = false;
        }
        let _ = coord.power.power_down_bluetooth();
        coord.refresh_snapshot();
        return Ok(coord.snap);
    }
    let se3 = crate::drivers::geni_uart::SE3_UART_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    let tlmm = crate::drivers::geni_uart::SE3_TLMM_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    let seeded = if coord.snap.bt_has_bd_addr {
        Some(coord.snap.bt_bd_addr)
    } else {
        None
    };
    target_rt::bring_up_bt_controller(&mut coord, se3, tlmm, seeded);
    coord.refresh_snapshot();
    if coord.snap.bt_ready {
        Ok(coord.snap)
    } else {
        Err(coord.snap.bt_detail_label)
    }
}

#[cfg(not(test))]
pub fn wifi_scan_hardware(
    out: &mut [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
) -> Result<usize, &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(wf) = coord.wifi_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized");
    };
    let count = match wf.scan_networks() {
        Ok(c) => c,
        Err(e) => {
            wf.last_error = Some(e);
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
    if let Some(wf) = coord.wifi_ctrl.as_mut() {
        wf.disconnect();
    }
    coord.refresh_snapshot();
    Ok(())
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
            bt.last_error = Some(e);
            coord.refresh_snapshot();
            return Err(e.as_str());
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
    let res = if is_ble {
        bt.le_connect_device(addr, 0)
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
    if let Some(bt) = coord.bt_ctrl.as_mut() {
        let _ = bt.disconnect_device();
    }
    coord.refresh_snapshot();
    Ok(())
}

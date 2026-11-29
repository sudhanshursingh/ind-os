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
        }
    }
}

#[cfg(not(test))]
mod target_rt {
    extern crate alloc;
    use alloc::vec;

    use super::*;
    use crate::drivers::geni_uart::{self, GeniSeUart, Sm7150Se3UartBus};
    use crate::drivers::qcom_ipc::{
        self, GlinkNativeClient, GlinkSmemPipePair, ModemBootAction,
        ModemRuntimeState, ModemWlanIpcState, ModemWlanStage, QrtrRouterClient,
        Sm7150ModemPilBackend, Sm7150SmemBus, WlfwClientStage,
    };
    use crate::drivers::rpmh::{self, CmdDbSummary, RpmhRscController, Sm7150AppsRscBus, WirelessPowerManager, CONSUMER_BT, CONSUMER_WIFI};
    use crate::drivers::wcn3990_bt::{BtHwError, OwnedGeniSe3BtTransport, Wcn3990BtController};
    use crate::drivers::wcn3990_wifi::{IcnssPlatformConfig, Sm7150IcnssHwBus, Wcn3990WifiController, WifiHwError};
    use crate::drivers::wifi_net::{DhcpState, EapolFourWayHandshake, WifiNetSession};
    use crate::fs::vfat_ro::{self, BtFirmwareCatalog, Elf32ProgramHeader};
    use crate::hal::platform::ufs_hanoip::{self, UfsRoFirmwareReader};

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
                WlfwClientStage::CapSent | WlfwClientStage::CapReceived => "WLFW CAP",
                WlfwClientStage::MsaInfoSent | WlfwClientStage::MsaInfoAcked => "WLFW MSA_INFO",
                WlfwClientStage::MsaReadySent | WlfwClientStage::WaitingFwReadyInd => "WLFW MSA_READY",
                WlfwClientStage::WlanCfgSent | WlfwClientStage::WlanCfgAcked => "WLFW WLAN_CFG",
                WlfwClientStage::WlanModeSent => "WLFW WLAN_MODE",
                WlfwClientStage::Ready => "WLFW READY",
                WlfwClientStage::Error(_) => "WLFW QMI ERR",
            };
            self.snap.wifi_ce_dma_ready = self.ce_tx_ring_phys != 0 && self.ce_rx_ring_phys != 0;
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
            }
            if let Some(wf) = self.wifi_ctrl.as_ref() {
                self.snap.wifi_stage = wf.stage;
                self.snap.wifi_stage_label = wf.stage.short_label();
                self.snap.wifi_ready = matches!(
                    wf.stage,
                    WifiHwStage::WmiInitialized | WifiHwStage::Scanning | WifiHwStage::Associating | WifiHwStage::Connected
                );
                self.snap.wifi_detail_label = if matches!(wf.last_error, Some(WifiHwError::ModemMsaQmiPending)) {
                    if !self.ipc.smem.valid {
                        "SMEM $TOC UNINITIALIZED"
                    } else if self.modem_runtime != ModemRuntimeState::ModemOnline {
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
        }
    }

    pub static HANOIP_WIRELESS: crate::sync::Spinlock<Coordinator> =
        crate::sync::Spinlock::new(Coordinator::uninit());

    fn format_modem_b_ext(seg_idx: u16, out: &mut [u8; 10]) -> &str {
        out[..7].copy_from_slice(b"modem.b");
        out[7] = b'0' + ((seg_idx / 10) % 10) as u8;
        out[8] = b'0' + (seg_idx % 10) as u8;
        out[9] = 0;
        core::str::from_utf8(&out[..9]).unwrap_or("modem.b00")
    }

    pub fn init_shared_power_and_ipc(coord: &mut Coordinator) {
        if let Some(ptr) = rpmh::read_cmd_db_phys_ptr() {
            if let Ok(db) = rpmh::parse_live_cmd_db(ptr) {
                let _ = coord.power.rsc.init(db);
            }
        } else if let Ok(db) = rpmh::parse_live_cmd_db(0x85F2_0000) {
            let _ = coord.power.rsc.init(db);
        } else {
            let _ = coord.power.rsc.init(CmdDbSummary::empty());
        }

        // Assert shared wireless + modem proxy rails before probing/booting modem IPC
        let _ = coord.power.power_up_modem_proxy();
        let _ = coord.power.power_up_wifi();

        let mut smem_bus = Sm7150SmemBus;
        let (runtime_state, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
        coord.modem_runtime = runtime_state;
        coord.ipc.smem = toc;
        coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
        coord.ipc.tz_pas_supported = qcom_ipc::query_tz_pas_modem_supported();

        match runtime_state {
            ModemRuntimeState::ModemOnline => {
                coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
            }
            ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
                coord.ipc.stage = ModemWlanStage::SmemUnmappedOrBlank;
                coord.snap.modem_boot_action_label = "SMEM UNAVAILABLE";
            }
            ModemRuntimeState::ModemCrashed(_) => {
                coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
                coord.snap.modem_boot_action_label = "MODEM CRASHED";
            }
            ModemRuntimeState::ModemOffline => {
                coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
            }
        }

        // Scan `modem_a` and perform HLOS TZ PAS PIL boot ONLY if modem DSP is genuinely offline
        if let Some(modem_part) = ufs_hanoip::find_ro_firmware_partition(&["modem_a", "modem", "vendor_firmware_mnt"]) {
            let mut reader = UfsRoFirmwareReader { part: modem_part };
            if let Ok((cnt, elf_opt)) = vfat_ro::scan_modem_wlan_firmware_presence(&mut reader) {
                coord.ipc.modem_fw_files_found = cnt;
                coord.snap.modem_elf_valid = elf_opt.is_some();
            }

            if coord.modem_runtime == ModemRuntimeState::ModemOffline && coord.ipc.tz_pas_supported {
                if let Ok((vol, dir_clus)) = vfat_ro::open_image_directory(&mut reader) {
                    let mut mdt_buf = vec![0u8; 65536];
                    if let Ok(mdt_len) = vfat_ro::read_named_file_in_dir(&mut reader, &vol, dir_clus, "modem.mdt", &mut mdt_buf) {
                        let mut phdrs = [Elf32ProgramHeader::empty(); 48];
                        if let Ok((_ehdr, ph_count)) = vfat_ro::parse_elf32_program_headers(&mdt_buf[..mdt_len], &mut phdrs) {
                            coord.snap.modem_elf_valid = true;
                            let mut seg_tuples = [(0u16, 0u32, 0u32, 0u32, 0u32, 0u32); 48];
                            for i in 0..ph_count {
                                let p = phdrs[i];
                                seg_tuples[i] = (p.index, p.p_type, p.p_paddr, p.p_filesz, p.p_memsz, p.p_flags);
                            }
                            let mut pil = Sm7150ModemPilBackend;
                            match qcom_ipc::execute_modem_pil_boot_if_offline(
                                &smem_bus,
                                &mut pil,
                                &mdt_buf[..mdt_len],
                                &seg_tuples[..ph_count],
                                |seg_idx, _filesz, cb| {
                                    let mut name_buf = [0u8; 10];
                                    let seg_name = format_modem_b_ext(seg_idx, &mut name_buf);
                                    vfat_ro::stream_named_file_in_dir(&mut reader, &vol, dir_clus, seg_name, |off, chunk| {
                                        cb(off, chunk).map_err(|_| vfat_ro::VfatRoError::Io("PIL OOB"))
                                    })
                                    .map_err(|_| qcom_ipc::IpcError::FirmwareLoadFailed)
                                },
                            ) {
                                Ok(ModemBootAction::BootedViaTzPas { .. }) => {
                                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                                    coord.modem_runtime = ModemRuntimeState::ModemOnline;
                                    coord.snap.modem_boot_action_label = "BOOTED VIA TZ PAS";
                                }
                                Ok(ModemBootAction::SkippedAlreadyOnline) => {
                                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                                    coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
                                }
                                Ok(_) | Err(_) => {
                                    coord.ipc.stage = ModemWlanStage::ModemElfLoadedNeedTzAuth;
                                    coord.snap.modem_boot_action_label = "TZ PAS FAILED";
                                }
                            }
                        }
                    }
                }
            }
        }

        // Attach SMEM GLINK descriptor/FIFOs and advance bounded GLINK -> QRTR -> SERVREG -> WLFW handshake
        if toc.modem_partition_found {
            let poff = toc.modem_part_offset as usize;
            let psize = toc.modem_part_size as usize;
            if coord.glink_pipe.is_none() {
                if let Ok(pipe) = GlinkSmemPipePair::attach_or_alloc(&mut smem_bus, poff, psize, qcom_ipc::GLINK_DEFAULT_TX_FIFO_LEN) {
                    coord.glink_pipe = Some(pipe);
                }
            }
            if let Some(mut pipe) = coord.glink_pipe {
                for _ in 0..64 {
                    let _ = coord.qrtr.step_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe, &coord.ipc);
                    let mut glink = coord.glink_client.clone();
                    let mut qrtr = coord.qrtr.clone();
                    let mut ipc = coord.ipc;
                    let rx_res = glink.poll_rx(&mut smem_bus, &mut pipe, 8, |payload| {
                        let _ = qrtr.ingest_packet(payload, &mut ipc);
                    });
                    coord.glink_client = glink;
                    coord.qrtr = qrtr;
                    coord.ipc = ipc;
                    coord.ipc.glink_ipcrtr_open = coord.glink_client.is_channel_open();
                    if coord.qrtr.wlfw.stage.is_ready() || rx_res.is_err() {
                        break;
                    }
                    for _ in 0..256 {
                        core::hint::spin_loop();
                    }
                }
                coord.glink_pipe = Some(pipe);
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

        let msa_qmi = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
        let bus = Sm7150IcnssHwBus::new_with_rings(
            icnss_mapped,
            power_ok,
            msa_qmi,
            coord.ce_tx_ring_phys,
            coord.ce_rx_ring_phys,
        );
        let mut wifi = Wcn3990WifiController::new(bus, cfg);
        wifi.power_rails_on = power_ok;
        if msa_qmi {
            wifi.mark_ipc_wlfw_verified();
        }
        if cfg.mac_found {
            coord.net_session.mac = cfg.mac_addr;
        }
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
    if matches!(sec, Iee80211Security::WpaPsk | Iee80211Security::Wpa2Psk) {
        let pmk = crate::drivers::wifi_net::derive_wpa2_pmk(passphrase, ssid.as_bytes())
            .map_err(|e| e.as_str())?;
        let spa = coord.net_session.mac;
        coord.eapol = Some(crate::drivers::wifi_net::EapolFourWayHandshake::new(
            pmk,
            bssid,
            spa,
            [0x49u8; 32],
        ));
    } else {
        coord.eapol = None;
    }
    let Some(wf) = coord.wifi_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 Wi-Fi controller uninitialized");
    };
    let has_psk = !passphrase.is_empty();
    let res = wf.connect_with_security(ssid, bssid, sec, has_psk).map_err(|e| e.as_str());
    coord.refresh_snapshot();
    res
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

//! WCN3990 Wi-Fi boot preflight, MSA/BDF calibration, and QMI/ICNSS radio initialization.

use super::target_rt::*; use super::*;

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
            if let Ok((ce_pa, _)) = crate::hal::platform::hanoip_resources::alloc_coherent_dma(
                crate::drivers::wcn3990_wifi::WCN3990_CE_POOL_ALLOC_BYTES,
                16_384,
            ) {
                coord.ce_tx_ring_phys = ce_pa;
                coord.ce_rx_ring_phys = ce_pa + 0x200;
            }
        }
        if coord.htt_dma_phys == 0 {
            if let Ok((htt_pa, _)) = crate::hal::platform::hanoip_resources::alloc_coherent_dma(
                crate::drivers::wcn3990_wifi::WCN3990_HTT_POOL_ALLOC_BYTES,
                16_384,
            ) {
                coord.htt_dma_phys = htt_pa;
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

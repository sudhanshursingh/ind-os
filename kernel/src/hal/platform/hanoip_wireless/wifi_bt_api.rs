//! Public asynchronous and synchronous Wi-Fi (WPA2/WPA3/DHCP) and Bluetooth HAL APIs.

use super::*;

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
    if let Some(prev) = coord.pil_session.take() {
        crate::drivers::qcom_ipc::abort_active_modem_pil_if_needed(&prev);
    }
    coord.rpmh_err = None;
    coord.pil_prep_pending = true;
    coord.wifi_bringup_active = true;
    coord.wifi_bringup_started_ms = None;
    coord.wifi_last_progress_ms = None;
    coord.wifi_last_progress_sig = (0, 0, 0, 0);
    coord.wlfw_recovery_attempts = 0;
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
            crate::drivers::qcom_ipc::set_allow_modem_pas_smc(true);
            if let Some(prev) = coord.pil_session.take() {
                crate::drivers::qcom_ipc::abort_active_modem_pil_if_needed(&prev);
            }
            coord.wifi_last_progress_ms = None;
            coord.wifi_last_progress_sig = (0, 0, 0, 0);
            coord.wlfw_recovery_attempts = 0;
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
            crate::drivers::qcom_ipc::set_allow_modem_pas_smc(true);
            if let Some(prev) = coord.pil_session.take() {
                crate::drivers::qcom_ipc::abort_active_modem_pil_if_needed(&prev);
            }
            coord.wifi_last_progress_ms = None;
            coord.wifi_last_progress_sig = (0, 0, 0, 0);
            coord.wlfw_recovery_attempts = 0;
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

const WIFI_BRINGUP_STALL_MS: u64 = 25_000;
const WIFI_BRINGUP_MAX_MS: u64 = 45_000;
const BT_BRINGUP_STALL_MS: u64 = 15_000;
const BT_BRINGUP_MAX_MS: u64 = 45_000;

#[cfg(not(test))]
fn wlfw_stage_diag_code(stage: crate::drivers::qcom_ipc::WlfwClientStage) -> usize {
    use crate::drivers::qcom_ipc::WlfwClientStage;
    match stage {
        WlfwClientStage::WaitingService => 1,
        WlfwClientStage::IndRegisterSent => 2,
        WlfwClientStage::IndRegistered => 3,
        WlfwClientStage::HostCapSent => 4,
        WlfwClientStage::HostCapDone => 5,
        WlfwClientStage::CapSent => 6,
        WlfwClientStage::CapReceived => 7,
        WlfwClientStage::BdfSent => 8,
        WlfwClientStage::BdfDone => 9,
        WlfwClientStage::CalReportSent => 10,
        WlfwClientStage::MsaInfoSent => 11,
        WlfwClientStage::MsaInfoAcked => 12,
        WlfwClientStage::MsaReadySent => 13,
        WlfwClientStage::MsaReadyAcked => 14,
        WlfwClientStage::WaitingFwReadyInd => 15,
        WlfwClientStage::WlanCfgSent => 16,
        WlfwClientStage::WlanCfgAcked => 17,
        WlfwClientStage::WlanModeSent => 18,
        WlfwClientStage::Ready => 19,
        WlfwClientStage::Error(code) => 0x1000 | (code as usize),
    }
}

#[cfg(not(test))]
fn wifi_init_phase_diag_code(phase: crate::drivers::wcn3990_wifi::WifiRadioInitPhase) -> usize {
    use crate::drivers::wcn3990_wifi::WifiRadioInitPhase;
    match phase {
        WifiRadioInitPhase::Idle => 0,
        WifiRadioInitPhase::ValidateAndQmi => 1,
        WifiRadioInitPhase::WaitHtcWmiResp(_) => 2,
        WifiRadioInitPhase::WaitHtcHttResp(_) => 3,
        WifiRadioInitPhase::WaitWmiServiceReady(_) => 4,
        WifiRadioInitPhase::WaitWmiReady(_) => 5,
        WifiRadioInitPhase::WaitHttVersionConf(_) => 6,
        WifiRadioInitPhase::Done => 7,
        WifiRadioInitPhase::Failed(_) => 8,
    }
}

#[cfg(not(test))]
pub fn poll_wireless_ipc_step(now_ms: u64) -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.wifi_bringup_active && !coord.snap.wifi_ready {
        let started = *coord.wifi_bringup_started_ms.get_or_insert(now_ms);
        let pil_bytes = coord.pil_session.as_ref().map_or(0, |s| s.loaded_bytes as u64);
        let pil_step = coord.pil_session.as_ref().map_or(0, |s| {
            let phase_hash = s
                .phase_diag_label()
                .as_bytes()
                .iter()
                .fold(0u16, |acc, &b| acc.wrapping_mul(31).wrapping_add(b as u16));
            ((s.loaded_segs as u32) << 16) | (phase_hash as u32)
        });
        let ipc_prog = (coord.glink_client.rx_frames as u32)
            .wrapping_add(coord.glink_client.tx_frames as u32)
            .wrapping_add(coord.qrtr.total_new_servers)
            .wrapping_add(coord.qrtr.wlfw.bdf_offset);
        let stage_code = (wlfw_stage_diag_code(coord.qrtr.wlfw.stage) << 8)
            | ((coord.qrtr.hello_received as usize) << 7)
            | ((coord.qrtr.online_service_count() & 0x0F) << 3)
            | (coord
                .wifi_ctrl
                .as_ref()
                .map_or(0, |wf| wifi_init_phase_diag_code(wf.init_phase))
                & 0x07);
        let sig = (pil_bytes, pil_step, ipc_prog, stage_code);
        if coord.wifi_last_progress_ms.is_none() || sig != coord.wifi_last_progress_sig {
            coord.wifi_last_progress_sig = sig;
            coord.wifi_last_progress_ms = Some(now_ms);
        }
        let last_prog = coord.wifi_last_progress_ms.unwrap_or(started);
        let stalled = now_ms.saturating_sub(last_prog) >= WIFI_BRINGUP_STALL_MS;
        let capped = now_ms.saturating_sub(started) >= WIFI_BRINGUP_MAX_MS;
        if stalled || capped {
            coord.wifi_bringup_active = false;
            coord.wifi_bringup_started_ms = None;
            coord.wifi_last_progress_ms = None;
            coord.wifi_radio_init_started = false;
            coord.pil_prep_pending = false;
            if let Some(prev) = coord.pil_session.take() {
                crate::drivers::qcom_ipc::abort_active_modem_pil_if_needed(&prev);
            }
            coord.snap.modem_boot_action_label = if capped {
                "WIFI BRINGUP MAX TIMEOUT"
            } else {
                "WIFI BRINGUP STALL"
            };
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
        coord.wifi_last_progress_ms = None;
    }
    let changed = target_rt::step_wireless_bringup_tick(&mut coord);
    if !coord.wifi_bringup_active || coord.snap.wifi_ready {
        coord.wifi_bringup_started_ms = None;
        coord.wifi_last_progress_ms = None;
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
pub fn poll_modem_background_qmi(now_ms: u64) -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.pil_session.is_some() || !coord.ipc.smem.valid || !coord.ipc.smem.modem_partition_found {
        return false;
    }
    let changed = target_rt::step_modem_qmi_poll_at(&mut coord, now_ms);
    if changed {
        coord.refresh_snapshot();
    }
    changed
}

#[cfg(test)]
pub fn poll_modem_background_qmi(_now_ms: u64) -> bool {
    false
}

#[cfg(not(test))]
pub fn poll_bt_async_step(now_ms: u64) -> bool {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    if coord.bt_bringup_pending {
        let started = *coord.bt_bringup_started_ms.get_or_insert(now_ms);
        let bt_stage = coord.bt_ctrl.as_ref().map_or(0, |b| b.stage as u8);
        let sig = (
            coord.bt_async_phase as u8,
            coord.bt_fw_offset,
            coord.bt_nvm_offset,
            bt_stage,
        );
        if coord.bt_last_progress_ms.is_none() || sig != coord.bt_last_progress_sig {
            coord.bt_last_progress_sig = sig;
            coord.bt_last_progress_ms = Some(now_ms);
        }
        let last_prog = coord.bt_last_progress_ms.unwrap_or(started);
        let stalled = now_ms.saturating_sub(last_prog) >= BT_BRINGUP_STALL_MS;
        let capped = now_ms.saturating_sub(started) >= BT_BRINGUP_MAX_MS;
        if stalled || capped {
            coord.bt_bringup_pending = false;
            coord.bt_bringup_started_ms = None;
            coord.bt_last_progress_ms = None;
            coord.bt_async_phase = target_rt::BtAsyncPhase::Idle;
            coord.bt_power_wait_until_ms = None;
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                if bt.last_error.is_none() {
                    bt.last_error = Some(crate::drivers::wcn3990_bt::BtHwError::ControllerSilentTimeout);
                }
            }
            target_rt::update_bt_uart_diag(&mut coord);
            coord.refresh_snapshot();
            return true;
        }
        let progressed = target_rt::step_bt_async_state(&mut coord, now_ms);
        if !coord.bt_bringup_pending {
            coord.bt_bringup_started_ms = None;
            coord.bt_last_progress_ms = None;
        }
        if progressed {
            coord.refresh_snapshot();
        }
        return progressed;
    }
    coord.bt_bringup_started_ms = None;
    coord.bt_last_progress_ms = None;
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
    let prev_acl_rx = bt.acl_rx_pdus;
    let handled = if bt.stage == crate::drivers::wcn3990_bt::BtHwStage::Connected {
        bt.pump_connected_rx_nb(4).unwrap_or(0)
    } else {
        bt.pump_idle_hci_events(4)
    };
    if handled > 0 || bt.stage != prev_stage || bt.connected_addr != prev_addr || bt.acl_rx_pdus != prev_acl_rx {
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

#[cfg(not(test))]
pub fn bt_set_discoverable_hardware(discoverable: bool) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(bt) = coord.bt_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 BT controller uninitialized");
    };
    let res = bt.set_discoverable_scan_enable(discoverable).map_err(|e| e.as_str());
    coord.refresh_snapshot();
    res
}

#[cfg(not(test))]
pub fn bt_send_l2cap_pdu_hardware(pdu: &[u8]) -> Result<(), &'static str> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let Some(bt) = coord.bt_ctrl.as_mut() else {
        return Err("ENODEV: WCN3990 BT controller uninitialized");
    };
    bt.send_acl_l2cap(pdu).map_err(|e| e.as_str())
}

#[cfg(not(test))]
pub fn bt_pop_l2cap_pdu_hardware(out: &mut [u8]) -> Option<usize> {
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let bt = coord.bt_ctrl.as_mut()?;
    let _ = bt.pump_connected_rx_nb(4);
    bt.pop_rx_l2cap_pdu(out)
}

#[cfg(not(test))]
pub fn bt_is_connected_hardware() -> bool {
    let coord = target_rt::HANOIP_WIRELESS.lock();
    coord
        .bt_ctrl
        .as_ref()
        .is_some_and(|bt| bt.stage == crate::drivers::wcn3990_bt::BtHwStage::Connected)
}

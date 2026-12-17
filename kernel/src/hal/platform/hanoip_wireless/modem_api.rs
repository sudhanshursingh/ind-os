//! Public modem/GNSS/voice/SMS and wireless preflight snapshots & control APIs.

use super::*;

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
    pub nas_rat_label: &'static str,
    pub nas_rssi_dbm: Option<i16>,
    pub dms_rev: [u8; 48],
    pub dms_rev_len: u8,
    pub dms_imei: [u8; 20],
    pub dms_imei_len: u8,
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
        nas_rat_label: m.rat_label(),
        nas_rssi_dbm: m.nas_rssi_dbm,
        dms_rev: m.dms_rev,
        dms_rev_len: m.dms_rev_len,
        dms_imei: m.dms_imei,
        dms_imei_len: m.dms_imei_len,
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
        nas_rat_label: "",
        nas_rssi_dbm: None,
        dms_rev: [0; 48],
        dms_rev_len: 0,
        dms_imei: [0; 20],
        dms_imei_len: 0,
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
    poll_modem_qmi_step_at(0)
}

#[cfg(not(test))]
pub fn poll_modem_qmi_step_at(now_ms: u64) -> bool {
    if !crate::hal::platform::hanoip::hanoip_hw_flags().qmi_modem_poll {
        return false;
    }
    let mut coord = target_rt::HANOIP_WIRELESS.lock();
    let changed = target_rt::step_modem_qmi_poll_at(&mut coord, now_ms);
    if changed {
        coord.refresh_snapshot();
    }
    changed
}

#[cfg(test)]
pub fn poll_modem_qmi_step() -> bool {
    false
}

#[cfg(test)]
pub fn poll_modem_qmi_step_at(_now_ms: u64) -> bool {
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

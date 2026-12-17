//! QRTR constants, QMI header/TLV codecs, IEEE-754 integer converters, and telemetry state.

use super::*;

// QRTR v1 wire protocol (`net/qrtr/qrtr.c`)
pub const QRTR_PROTO_VER_1: u32 = 1;
pub const QRTR_PORT_CTRL: u32 = 0xFFFF_FFFE;
pub const QRTR_TYPE_DATA: u32 = 1;
pub const QRTR_TYPE_HELLO: u32 = 2;
pub const QRTR_TYPE_BYE: u32 = 3;
pub const QRTR_TYPE_NEW_SERVER: u32 = 4;
pub const QRTR_TYPE_DEL_SERVER: u32 = 5;
pub const QRTR_TYPE_DEL_CLIENT: u32 = 6;
pub const QRTR_TYPE_NEW_LOOKUP: u32 = 7;
pub const QRTR_TYPE_DEL_LOOKUP: u32 = 8;
pub const QRTR_TYPE_PING: u32 = 9;
pub const QRTR_TYPE_RESUME_TX: u32 = 10;

// QMI Services (`drivers/soc/qcom/icnss_qmi.h`, `service_locator`, `wlan_firmware_service_v01.h`, DMS/UIM/NAS)
pub const QMI_DMS_SERVICE_ID: u32 = 0x0002;
pub const QMI_NAS_SERVICE_ID: u32 = 0x0003;
pub const QMI_WMS_SERVICE_ID: u32 = 0x0005;
pub const QMI_VOICE_SERVICE_ID: u32 = 0x0009;
pub const QMI_UIM_SERVICE_ID: u32 = 0x000B;
pub const QMI_LOC_SERVICE_ID: u32 = 0x0010;
pub const QMI_WLFW_SERVICE_ID: u32 = 0x0045;
pub const QMI_SERVREG_SERVICE_ID: u32 = 0x0042;
pub const QMI_DMS_GET_DEVICE_REV_ID_REQ_V01: u16 = 0x0023;
pub const QMI_DMS_GET_DEVICE_SERIAL_NUMBERS_REQ_V01: u16 = 0x0025;
pub const QMI_NAS_GET_SERVING_SYSTEM_REQ_V01: u16 = 0x0024;
pub const QMI_NAS_GET_SIGNAL_INFO_REQ_V01: u16 = 0x004F;
pub const QMI_WMS_RAW_SEND_REQ_V01: u16 = 0x0020;
pub const QMI_VOICE_DIAL_CALL_REQ_V02: u16 = 0x0020;
pub const QMI_VOICE_END_CALL_REQ_V02: u16 = 0x0021;
pub const QMI_UIM_GET_CARD_STATUS_REQ_V01: u16 = 0x002F;
pub const QMI_LOC_REG_EVENTS_REQ_V02: u16 = 0x0021;
pub const QMI_LOC_START_REQ_V02: u16 = 0x0022;
pub const QMI_LOC_STOP_REQ_V02: u16 = 0x0023;
pub const QMI_LOC_EVENT_POSITION_REPORT_IND_V02: u16 = 0x0024;
pub const QMI_FLAG_REQUEST: u8 = 0x00;
pub const QMI_FLAG_RESPONSE: u8 = 0x02;
pub const QMI_FLAG_INDICATION: u8 = 0x04;

pub const QMI_WLFW_IND_REGISTER_REQ_V01: u16 = 0x0020;
pub const QMI_WLFW_FW_READY_IND_V01: u16 = 0x0021;
pub const QMI_WLFW_WLAN_MODE_REQ_V01: u16 = 0x0022;
pub const QMI_WLFW_WLAN_CFG_REQ_V01: u16 = 0x0023;
pub const QMI_WLFW_CAP_REQ_V01: u16 = 0x0024;
pub const QMI_WLFW_BDF_DOWNLOAD_REQ_V01: u16 = 0x0025;
pub const QMI_WLFW_MSA_INFO_REQ_V01: u16 = 0x002D;
pub const QMI_WLFW_MSA_READY_REQ_V01: u16 = 0x002E;

pub const QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01: u16 = 0x0020;
pub const QMI_SERVREG_NOTIF_STATE_UPDATED_IND_V01: u16 = 0x0022;
pub const QMI_SERVREG_NOTIF_SET_ACK_REQ_V01: u16 = 0x0023;
pub const SERVREG_NOTIF_SERVICE_STATE_UP_V01: u32 = 0x1FFF_FFFF;

pub const QRTR_LOCAL_NODE_ID: u32 = 1;
pub const QRTR_MODEM_NODE_ID: u32 = 0;
pub const QRTR_NODE_BCAST: u32 = 0xFFFF_FFFF;
pub const QRTR_WLFW_CLIENT_PORT: u32 = 0x4001;
pub const QRTR_SERVREG_CLIENT_PORT: u32 = 0x4002;
pub const QRTR_DMS_CLIENT_PORT: u32 = 0x4003;
pub const QRTR_UIM_CLIENT_PORT: u32 = 0x4004;
pub const QRTR_LOC_CLIENT_PORT: u32 = 0x4005;
pub const QRTR_NAS_CLIENT_PORT: u32 = 0x4006;
pub const QRTR_VOICE_CLIENT_PORT: u32 = 0x4007;
pub const QRTR_WMS_CLIENT_PORT: u32 = 0x4008;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiLocFix {
    pub valid: bool,
    pub lat_e6: i32,
    pub lon_e6: i32,
    pub alt_m_tenths: i32,
    pub hor_unc_m: u16,
    pub satellites_used: u8,
    pub timestamp_sec: i64,
}

impl QmiLocFix {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            lat_e6: 0,
            lon_e6: 0,
            alt_m_tenths: 0,
            hor_unc_m: 0,
            satellites_used: 0,
            timestamp_sec: 0,
        }
    }
}

/// Converts IEEE-754 binary64 bits directly into signed scaled integers using integer arithmetic only (`no_std` safe).
pub fn ieee754_f64_bits_to_scaled_i64(bits: u64, scale: u64) -> Option<i64> {
    let sign = (bits >> 63) != 0;
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    if exp_bits == 0x7FF {
        return None;
    }
    if exp_bits == 0 && frac == 0 {
        return Some(0);
    }
    let (mant, exp) = if exp_bits == 0 {
        (frac, 1 - 1023)
    } else {
        ((1u64 << 52) | frac, exp_bits - 1023)
    };
    let prod = (mant as u128).checked_mul(scale as u128)?;
    let shift = exp - 52;
    let abs = if shift >= 0 {
        if shift >= 64 {
            return None;
        }
        prod.checked_shl(shift as u32)?
    } else {
        let rshift = (-shift) as u32;
        if rshift >= 127 {
            0
        } else if rshift == 0 {
            prod
        } else {
            (prod + (1u128 << (rshift - 1))) >> rshift
        }
    };
    if abs > i64::MAX as u128 {
        return None;
    }
    let v = abs as i64;
    Some(if sign { -v } else { v })
}

/// Converts IEEE-754 binary32 bits into signed scaled integers using integer arithmetic only.
pub fn ieee754_f32_bits_to_scaled_i32(bits: u32, scale: u64) -> Option<i32> {
    let sign = (bits >> 31) != 0;
    let exp_bits = ((bits >> 23) & 0xFF) as i32;
    let frac = bits & 0x7F_FFFF;
    if exp_bits == 0xFF {
        return None;
    }
    if exp_bits == 0 && frac == 0 {
        return Some(0);
    }
    let (mant, exp) = if exp_bits == 0 {
        (frac as u64, 1 - 127)
    } else {
        (((1u32 << 23) | frac) as u64, exp_bits - 127)
    };
    let prod = (mant as u128).checked_mul(scale as u128)?;
    let shift = exp - 23;
    let abs = if shift >= 0 {
        if shift >= 31 {
            return None;
        }
        prod.checked_shl(shift as u32)?
    } else {
        let rshift = (-shift) as u32;
        if rshift >= 127 {
            0
        } else {
            (prod + (1u128 << (rshift - 1))) >> rshift
        }
    };
    if abs > i32::MAX as u128 {
        return None;
    }
    let v = abs as i32;
    Some(if sign { -v } else { v })
}

/// Non-blocking Modem QMI telemetry probe state (`DMS`, `UIM`, & `LOC 0x0010` over QRTR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModemTelemetryQmiClient {
    pub lookups_sent: bool,
    pub lookup_mask: u8,
    pub last_lookup_ms: u64,
    pub dms_sent: bool,
    pub dms_ok: bool,
    pub dms_err: u16,
    pub dms_rev: [u8; 48],
    pub dms_rev_len: u8,
    pub dms_imei_sent: bool,
    pub dms_imei_ok: bool,
    pub dms_imei: [u8; 20],
    pub dms_imei_len: u8,
    pub uim_sent: bool,
    pub uim_ok: bool,
    pub uim_err: u16,
    pub sim_slots_present: u8,
    pub loc_reg_sent: bool,
    pub loc_reg_ok: bool,
    pub loc_start_sent: bool,
    pub loc_err: u16,
    pub loc_fix: QmiLocFix,
    pub nas_sent: bool,
    pub nas_sig_sent: bool,
    pub nas_ok: bool,
    pub nas_reg_state: u8,
    pub nas_rat: u8,
    pub nas_rssi_dbm: Option<i16>,
    pub last_nas_poll_ms: u64,
    pub voice_last_call_id: u8,
    pub wms_last_msg_id: u16,
    pub txn_seq: u16,
}

impl ModemTelemetryQmiClient {
    pub const fn new() -> Self {
        Self {
            lookups_sent: false,
            lookup_mask: 0,
            last_lookup_ms: 0,
            dms_sent: false,
            dms_ok: false,
            dms_err: 0,
            dms_rev: [0; 48],
            dms_rev_len: 0,
            dms_imei_sent: false,
            dms_imei_ok: false,
            dms_imei: [0; 20],
            dms_imei_len: 0,
            uim_sent: false,
            uim_ok: false,
            uim_err: 0,
            sim_slots_present: 0,
            loc_reg_sent: false,
            loc_reg_ok: false,
            loc_start_sent: false,
            loc_err: 0,
            loc_fix: QmiLocFix::empty(),
            nas_sent: false,
            nas_sig_sent: false,
            nas_ok: false,
            nas_reg_state: 0,
            nas_rat: 0,
            nas_rssi_dbm: None,
            last_nas_poll_ms: 0,
            voice_last_call_id: 0,
            wms_last_msg_id: 0,
            txn_seq: 1,
        }
    }

    pub fn reset(&mut self) {
        self.lookups_sent = false;
        self.lookup_mask = 0;
        self.last_lookup_ms = 0;
        self.dms_sent = false;
        self.dms_ok = false;
        self.dms_err = 0;
        self.dms_rev = [0; 48];
        self.dms_rev_len = 0;
        self.dms_imei_sent = false;
        self.dms_imei_ok = false;
        self.dms_imei = [0; 20];
        self.dms_imei_len = 0;
        self.uim_sent = false;
        self.uim_ok = false;
        self.uim_err = 0;
        self.sim_slots_present = 0;
        self.loc_reg_sent = false;
        self.loc_reg_ok = false;
        self.loc_start_sent = false;
        self.loc_err = 0;
        self.loc_fix = QmiLocFix::empty();
        self.nas_sent = false;
        self.nas_sig_sent = false;
        self.nas_ok = false;
        self.nas_reg_state = 0;
        self.nas_rat = 0;
        self.nas_rssi_dbm = None;
        self.last_nas_poll_ms = 0;
        self.voice_last_call_id = 0;
        self.wms_last_msg_id = 0;
    }

    pub fn rev_str(&self) -> &str {
        core::str::from_utf8(&self.dms_rev[..(self.dms_rev_len as usize).min(self.dms_rev.len())]).unwrap_or("")
    }

    pub fn imei_str(&self) -> &str {
        core::str::from_utf8(&self.dms_imei[..(self.dms_imei_len as usize).min(self.dms_imei.len())]).unwrap_or("")
    }

    pub const fn rat_label(&self) -> &'static str {
        match self.nas_rat {
            3 => "4G",
            2 => "3G",
            1 => "2G",
            _ => "",
        }
    }

    pub fn handle_qmi_rx(&mut self, dst_port: u32, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if dst_port == QRTR_LOC_CLIENT_PORT {
            if hdr.msg_id == QMI_LOC_REG_EVENTS_REQ_V02 {
                if let Err(code) = reader.check_result_tlv() {
                    self.loc_err = code;
                    self.loc_reg_ok = false;
                } else {
                    self.loc_err = 0;
                    self.loc_reg_ok = true;
                }
                return Ok(());
            }
            if hdr.msg_id == QMI_LOC_EVENT_POSITION_REPORT_IND_V02 {
                let status = reader
                    .find(0x01)?
                    .filter(|v| v.len() >= 4)
                    .map(|v| le32(v, 0))
                    .unwrap_or(1);
                if status == 0 {
                    let lat_bits = reader.find(0x03)?.filter(|v| v.len() >= 8).map(|v| {
                        u64::from_le_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]])
                    });
                    let lon_bits = reader.find(0x04)?.filter(|v| v.len() >= 8).map(|v| {
                        u64::from_le_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]])
                    });
                    if let (Some(lb), Some(ob)) = (lat_bits, lon_bits) {
                        if let (Some(lat), Some(lon)) = (
                            ieee754_f64_bits_to_scaled_i64(lb, 1_000_000),
                            ieee754_f64_bits_to_scaled_i64(ob, 1_000_000),
                        ) {
                            if lat.abs() <= 90_000_000 && lon.abs() <= 180_000_000 {
                                let mut fix = QmiLocFix::empty();
                                fix.valid = true;
                                fix.lat_e6 = lat as i32;
                                fix.lon_e6 = lon as i32;
                                if let Some(unc) = reader.find(0x05)?.filter(|v| v.len() >= 4) {
                                    let b = le32(unc, 0);
                                    if let Some(m) = ieee754_f32_bits_to_scaled_i32(b, 1) {
                                        fix.hor_unc_m = m.clamp(0, u16::MAX as i32) as u16;
                                    }
                                }
                                if let Some(alt) = reader.find(0x07)?.filter(|v| v.len() >= 4) {
                                    let b = le32(alt, 0);
                                    if let Some(at) = ieee754_f32_bits_to_scaled_i32(b, 10) {
                                        fix.alt_m_tenths = at;
                                    }
                                }
                                if let Some(ts) = reader.find(0x16)?.filter(|v| v.len() >= 8) {
                                    let ms = u64::from_le_bytes([ts[0], ts[1], ts[2], ts[3], ts[4], ts[5], ts[6], ts[7]]);
                                    fix.timestamp_sec = (ms / 1000) as i64;
                                }
                                self.loc_fix = fix;
                            }
                        }
                    }
                }
                return Ok(());
            }
            return Ok(());
        }
        if dst_port == QRTR_DMS_CLIENT_PORT && hdr.msg_id == QMI_DMS_GET_DEVICE_REV_ID_REQ_V01 {
            if let Err(code) = reader.check_result_tlv() {
                self.dms_err = code;
                self.dms_ok = false;
                return Ok(());
            }
            if let Some(rev) = reader.find(0x01)? {
                let n = rev.len().min(self.dms_rev.len());
                self.dms_rev[..n].copy_from_slice(&rev[..n]);
                self.dms_rev_len = n as u8;
            }
            self.dms_err = 0;
            self.dms_ok = true;
            return Ok(());
        }
        if dst_port == QRTR_DMS_CLIENT_PORT && hdr.msg_id == QMI_DMS_GET_DEVICE_SERIAL_NUMBERS_REQ_V01 {
            if reader.check_result_tlv().is_ok() {
                if let Some(imei) = reader.find(0x11)? {
                    let n = imei.len().min(self.dms_imei.len());
                    self.dms_imei.fill(0);
                    self.dms_imei[..n].copy_from_slice(&imei[..n]);
                    self.dms_imei_len = n as u8;
                    self.dms_imei_ok = n > 0;
                }
            }
            return Ok(());
        }
        if dst_port == QRTR_UIM_CLIENT_PORT && hdr.msg_id == QMI_UIM_GET_CARD_STATUS_REQ_V01 {
            if let Err(code) = reader.check_result_tlv() {
                self.uim_err = code;
                self.uim_ok = false;
                return Ok(());
            }
            // QMI_UIM_GET_CARD_STATUS TLV 0x10: [index_gw_pri:u16][index_1x_pri:u16][index_gw_sec:u16][index_1x_sec:u16][num_slots:u8][card_info...]
            // Per slot entry begins with `card_state:u8` (`0 = ABSENT, 1 = PRESENT, 2 = ERROR`).
            // Note: on modern UIM v01, card_info entry begins with `card_state` at offset 9, then upin_state, ...
            if let Some(cs) = reader.find(0x10)? {
                if cs.len() >= 10 {
                    let num_slots = cs[8].min(2) as usize;
                    let mut mask = 0u8;
                    if num_slots >= 1 && cs.get(9).copied() == Some(1) {
                        mask |= 1 << 0;
                    }
                    // Each card_state entry varies by application count; conservatively flag if slot 1 present too
                    if num_slots >= 2 && cs[9..].iter().skip(4).any(|&b| b == 1) {
                        mask |= 1 << 1;
                    }
                    self.sim_slots_present = mask;
                }
            }
            self.uim_err = 0;
            self.uim_ok = true;
            return Ok(());
        }
        if dst_port == QRTR_NAS_CLIENT_PORT {
            if let Err(_) = reader.check_result_tlv() {
                self.nas_ok = false;
                return Ok(());
            }
            if hdr.msg_id == QMI_NAS_GET_SERVING_SYSTEM_REQ_V01 {
                if let Some(ss) = reader.find(0x01)? {
                    if !ss.is_empty() {
                        self.nas_reg_state = ss[0];
                    }
                    // Serving System TLV 0x01: byte 4 is `radio_if_list_len`, bytes 5.. contain `radio_if`.
                    if ss.len() >= 6 && ss[4] >= 1 {
                        self.nas_rat = match ss[5] {
                            8 => 3, // LTE -> 4G
                            5 | 9 => 2, // UMTS / TD-SCDMA -> 3G
                            4 => 1, // GSM -> 2G
                            _ => self.nas_rat,
                        };
                    }
                }
                self.nas_ok = true;
            } else if hdr.msg_id == QMI_NAS_GET_SIGNAL_INFO_REQ_V01 {
                // LTE signal strength TLV 0x14 (`[rssi: i8, rsrq: i8, rsrp: i16, snr: i16]`)
                if let Some(lte) = reader.find(0x14)? {
                    if !lte.is_empty() {
                        self.nas_rssi_dbm = Some((lte[0] as i8) as i16);
                        self.nas_rat = 3;
                    }
                } else if let Some(wcdma) = reader.find(0x13)? {
                    if !wcdma.is_empty() {
                        self.nas_rssi_dbm = Some((wcdma[0] as i8) as i16);
                        self.nas_rat = 2;
                    }
                } else if let Some(gsm) = reader.find(0x10)? {
                    if !gsm.is_empty() {
                        self.nas_rssi_dbm = Some((gsm[0] as i8) as i16);
                        self.nas_rat = 1;
                    }
                }
                self.nas_ok = true;
            }
            return Ok(());
        }
        if dst_port == QRTR_VOICE_CLIENT_PORT && hdr.msg_id == QMI_VOICE_DIAL_CALL_REQ_V02 {
            if reader.check_result_tlv().is_ok() {
                if let Some(cid) = reader.find(0x10)?.and_then(|v| v.first().copied()) {
                    self.voice_last_call_id = cid;
                }
            }
            return Ok(());
        }
        if dst_port == QRTR_WMS_CLIENT_PORT && hdr.msg_id == QMI_WMS_RAW_SEND_REQ_V01 {
            if reader.check_result_tlv().is_ok() {
                if let Some(mid) = reader.find(0x01)?.filter(|v| v.len() >= 2) {
                    self.wms_last_msg_id = le16(mid, 0);
                }
            }
            return Ok(());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemWlanStage {
    Unprobed,
    SmemUnmappedOrBlank,
    SmemTocValidModemOffline,
    ModemElfLoadedNeedTzAuth,
    ModemOnlineWaitingGlink,
    GlinkIpcrtrOpenWaitingWlfw,
    QmiWlfwServerOnline,
}

impl ModemWlanStage {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Unprobed => "IPC UNPROBED",
            Self::SmemUnmappedOrBlank => "SMEM UNINITIALIZED",
            Self::SmemTocValidModemOffline => "MODEM PIL OFFLINE",
            Self::ModemElfLoadedNeedTzAuth => "MODEM ELF STAGED (TZ AUTH)",
            Self::ModemOnlineWaitingGlink => "MODEM UP / WAIT GLINK",
            Self::GlinkIpcrtrOpenWaitingWlfw => "GLINK OPEN / WAIT WLFW",
            Self::QmiWlfwServerOnline => "QMI WLFW CONNECTED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiServiceEndpoint {
    pub online: bool,
    pub service_id: u32,
    pub version: u32,
    pub node: u32,
    pub port: u32,
}

impl QmiServiceEndpoint {
    pub const fn offline(service_id: u32) -> Self {
        Self {
            online: false,
            service_id,
            version: 0,
            node: 0,
            port: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModemWlanIpcState {
    pub stage: ModemWlanStage,
    pub smem: SmemTocSummary,
    pub glink_ipcrtr_open: bool,
    pub servreg_wlan_pd_up: bool,
    pub wlfw_endpoint: QmiServiceEndpoint,
    pub tz_pas_supported: bool,
    pub smp2p_wlan_fatal_irq: bool,
    pub modem_fw_files_found: u8,
}

impl ModemWlanIpcState {
    pub const fn unprobed() -> Self {
        Self {
            stage: ModemWlanStage::Unprobed,
            smem: SmemTocSummary::empty(),
            glink_ipcrtr_open: false,
            servreg_wlan_pd_up: false,
            wlfw_endpoint: QmiServiceEndpoint::offline(QMI_WLFW_SERVICE_ID),
            tz_pas_supported: false,
            smp2p_wlan_fatal_irq: false,
            modem_fw_files_found: 0,
        }
    }

    pub fn observe_qrtr_ctrl_packet(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let hdr = QrtrPacketHeader::decode_checked(pkt)?;
        let body = &pkt[32..32 + (hdr.size as usize)];
        if body.len() < 4 {
            if hdr.pkt_type as u32 == QRTR_TYPE_HELLO && hdr.src_port == QRTR_PORT_CTRL {
                self.glink_ipcrtr_open = true;
                if matches!(
                    self.stage,
                    ModemWlanStage::ModemOnlineWaitingGlink | ModemWlanStage::SmemTocValidModemOffline
                ) {
                    self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
                }
                return Ok(());
            } else if hdr.pkt_type as u32 == QRTR_TYPE_BYE {
                self.wlfw_endpoint.online = false;
                self.servreg_wlan_pd_up = false;
                self.glink_ipcrtr_open = false;
                self.stage = ModemWlanStage::SmemTocValidModemOffline;
                return Err(IpcError::SsrRestart);
            }
            return Err(IpcError::QrtrMalformedPacket);
        }
        let cmd = le32(body, 0);
        if cmd == QRTR_TYPE_NEW_SERVER {
            if body.len() < 20 {
                return Err(IpcError::QrtrMalformedPacket);
            }
            let svc = le32(body, 4);
            let ver = le32(body, 8);
            let node = le32(body, 12);
            let port = le32(body, 16);
            if svc == QMI_WLFW_SERVICE_ID {
                self.wlfw_endpoint = QmiServiceEndpoint {
                    online: true,
                    service_id: svc,
                    version: ver,
                    node,
                    port,
                };
                self.servreg_wlan_pd_up = true;
                self.glink_ipcrtr_open = true;
                self.stage = ModemWlanStage::QmiWlfwServerOnline;
            } else if svc == QMI_SERVREG_SERVICE_ID {
                self.glink_ipcrtr_open = true;
                if self.stage != ModemWlanStage::QmiWlfwServerOnline {
                    self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
                }
            }
        } else if cmd == QRTR_TYPE_DEL_SERVER {
            if body.len() < 20 {
                return Err(IpcError::QrtrMalformedPacket);
            }
            let svc = le32(body, 4);
            if svc == QMI_WLFW_SERVICE_ID {
                self.wlfw_endpoint.online = false;
                self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
                return Err(IpcError::QrtrServiceLost);
            }
        } else if cmd == QRTR_TYPE_BYE {
            self.wlfw_endpoint.online = false;
            self.servreg_wlan_pd_up = false;
            self.glink_ipcrtr_open = false;
            self.stage = ModemWlanStage::SmemTocValidModemOffline;
            return Err(IpcError::SsrRestart);
        } else if cmd == QRTR_TYPE_HELLO && hdr.src_port == QRTR_PORT_CTRL {
            self.glink_ipcrtr_open = true;
            if matches!(
                self.stage,
                ModemWlanStage::ModemOnlineWaitingGlink | ModemWlanStage::SmemTocValidModemOffline
            ) {
                self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiHeader {
    pub ctl_flags: u8,
    pub txn_id: u16,
    pub msg_id: u16,
    pub msg_len: u16,
}

impl QmiHeader {
    pub const SIZE: usize = 7;

    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        if out.len() < Self::SIZE {
            return None;
        }
        out[0] = self.ctl_flags;
        out[1..3].copy_from_slice(&self.txn_id.to_le_bytes());
        out[3..5].copy_from_slice(&self.msg_id.to_le_bytes());
        out[5..7].copy_from_slice(&self.msg_len.to_le_bytes());
        Some(Self::SIZE)
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() < Self::SIZE {
            return None;
        }
        let msg_len = le16(raw, 5);
        if Self::SIZE + (msg_len as usize) > raw.len() {
            return None;
        }
        Some(Self {
            ctl_flags: raw[0],
            txn_id: le16(raw, 1),
            msg_id: le16(raw, 3),
            msg_len,
        })
    }
}

pub struct QmiTlvWriter {
    pub buf: [u8; 4608],
    pub len: usize,
}

impl QmiTlvWriter {
    pub const fn new() -> Self {
        Self {
            buf: [0u8; 4608],
            len: QmiHeader::SIZE,
        }
    }

    pub fn push_var_u16_len_bytes(&mut self, tlv_type: u8, data: &[u8]) -> Result<(), IpcError> {
        let val_len = 2 + data.len();
        let need = 3 + val_len;
        if self.len + need > self.buf.len() || val_len > u16::MAX as usize {
            return Err(IpcError::InvalidFrame);
        }
        self.buf[self.len] = tlv_type;
        self.buf[self.len + 1..self.len + 3].copy_from_slice(&(val_len as u16).to_le_bytes());
        self.buf[self.len + 3..self.len + 5].copy_from_slice(&(data.len() as u16).to_le_bytes());
        self.buf[self.len + 5..self.len + 5 + data.len()].copy_from_slice(data);
        self.len += need;
        Ok(())
    }

    pub fn push_tlv(&mut self, tlv_type: u8, val: &[u8]) -> Result<(), IpcError> {
        let need = 3 + val.len();
        if self.len + need > self.buf.len() || val.len() > u16::MAX as usize {
            return Err(IpcError::InvalidFrame);
        }
        self.buf[self.len] = tlv_type;
        self.buf[self.len + 1..self.len + 3].copy_from_slice(&(val.len() as u16).to_le_bytes());
        self.buf[self.len + 3..self.len + 3 + val.len()].copy_from_slice(val);
        self.len += need;
        Ok(())
    }

    pub fn push_u8(&mut self, tlv_type: u8, val: u8) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &[val])
    }

    pub fn push_u32(&mut self, tlv_type: u8, val: u32) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &val.to_le_bytes())
    }

    pub fn push_u64(&mut self, tlv_type: u8, val: u64) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &val.to_le_bytes())
    }

    pub fn finish(&mut self, ctl_flags: u8, txn_id: u16, msg_id: u16) -> &[u8] {
        let body_len = (self.len - QmiHeader::SIZE) as u16;
        let hdr = QmiHeader {
            ctl_flags,
            txn_id,
            msg_id,
            msg_len: body_len,
        };
        let _ = hdr.encode(&mut self.buf);
        &self.buf[..self.len]
    }
}

pub struct QmiTlvReader<'a> {
    body: &'a [u8],
}

impl<'a> QmiTlvReader<'a> {
    pub fn from_qmi_packet(pkt: &'a [u8]) -> Result<(QmiHeader, Self), IpcError> {
        let hdr = QmiHeader::decode(pkt).ok_or(IpcError::QmiDecodeFailed)?;
        let body = &pkt[QmiHeader::SIZE..QmiHeader::SIZE + (hdr.msg_len as usize)];
        let reader = Self { body };
        reader.validate_all()?;
        Ok((hdr, reader))
    }

    /// Walks the entire TLV stream to ensure zero truncated headers or overflowing lengths.
    pub fn validate_all(&self) -> Result<(), IpcError> {
        let mut pos = 0usize;
        while pos < self.body.len() {
            if pos + 3 > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            let tlen = le16(self.body, pos + 1) as usize;
            let end = pos.checked_add(3).and_then(|x| x.checked_add(tlen)).ok_or(IpcError::QmiDecodeFailed)?;
            if end > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            pos = end;
        }
        Ok(())
    }

    pub fn find(&self, target_type: u8) -> Result<Option<&'a [u8]>, IpcError> {
        let mut pos = 0usize;
        while pos < self.body.len() {
            if pos + 3 > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            let ty = self.body[pos];
            let tlen = le16(self.body, pos + 1) as usize;
            let end = pos + 3 + tlen;
            if end > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            if ty == target_type {
                return Ok(Some(&self.body[pos + 3..end]));
            }
            pos = end;
        }
        Ok(None)
    }

    /// Reads mandatory QMI `qmi_response_type_v01` (TLV `0x02`: `[result: u16, error: u16]`).
    pub fn check_result_tlv(&self) -> Result<(), u16> {
        match self.find(0x02) {
            Ok(Some(v)) if v.len() >= 4 => {
                let res = le16(v, 0);
                let err = le16(v, 2);
                if res == 0 {
                    Ok(())
                } else {
                    Err(if err != 0 { err } else { res })
                }
            }
            Ok(Some(_)) | Err(_) => Err(0xFFFF),
            Ok(None) => Ok(()),
        }
    }
}

pub const QMI_WLFW_CAL_REPORT_REQ_V01: u16 = 0x0026;
pub const QMI_WLFW_CAL_DOWNLOAD_REQ_V01: u16 = 0x0027;
pub const QMI_WLFW_INITIATE_CAL_DOWNLOAD_IND_V01: u16 = 0x0028;
pub const QMI_WLFW_INITIATE_CAL_UPDATE_IND_V01: u16 = 0x002A;
pub const QMI_WLFW_MSA_READY_IND_V01: u16 = 0x002B;
pub const QMI_WLFW_PIN_CONNECT_RESULT_IND_V01: u16 = 0x002C;
pub const QMI_WLFW_INI_REQ_V01: u16 = 0x002F;
pub const QMI_WLFW_HOST_CAP_REQ_V01: u16 = 0x0034;
pub const QMI_WLFW_FW_INIT_DONE_IND_V01: u16 = 0x0038;
pub const QMI_WLFW_XO_CAL_IND_V01: u16 = 0x003D;

pub const QMI_ERR_MALFORMED_MSG_V01: u16 = 1;
pub const QMI_ERR_NOT_SUPPORTED_V01: u16 = 94;
pub const ATH10K_QMI_CLIENT_ID: u32 = 0x4b4e_454c;


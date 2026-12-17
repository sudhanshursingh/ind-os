//! QMI WLFW (`0x0045`) and SERVREG (`0x0042`) state machines for WCN3990 bring-up.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WlfwCapabilities {
    pub valid: bool,
    pub chip_id: u32,
    pub chip_family: u32,
    pub board_id: u32,
    pub fw_version: u32,
}

impl WlfwCapabilities {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            chip_id: 0,
            chip_family: 0,
            board_id: 0,
            fw_version: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WlfwClientStage {
    WaitingService,
    IndRegisterSent,
    IndRegistered,
    HostCapSent,
    HostCapDone,
    CapSent,
    CapReceived,
    BdfSent,
    BdfDone,
    CalReportSent,
    MsaInfoSent,
    MsaInfoAcked,
    MsaReadySent,
    MsaReadyAcked,
    WaitingFwReadyInd,
    WlanCfgSent,
    WlanCfgAcked,
    WlanModeSent,
    Ready,
    Error(u16),
}

impl WlfwClientStage {
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiServregClient {
    pub subscribed: bool,
    pub wlan_pd_up: bool,
    pub pd_state_raw: u32,
    pub last_txn_id: u16,
    pub pending_ind_ack_txn: Option<u16>,
    pub ack_seq: u16,
}

impl QmiServregClient {
    pub const fn new() -> Self {
        Self {
            subscribed: false,
            wlan_pd_up: false,
            pd_state_raw: 0,
            last_txn_id: 0,
            pending_ind_ack_txn: None,
            ack_seq: 1,
        }
    }

    pub fn build_register_wlan_pd(&mut self, txn_id: u16) -> Result<QmiTlvWriter, IpcError> {
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 1)?; // register = true
        w.push_tlv(0x02, b"msm/modem/wlan_pd\0")?;
        w.finish(QMI_FLAG_REQUEST, txn_id, QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01);
        self.last_txn_id = txn_id;
        Ok(w)
    }

    pub fn build_state_ind_ack(&mut self, ind_txn_id: u16) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.ack_seq.max(2);
        self.ack_seq = self.ack_seq.wrapping_add(1).max(2);
        let mut w = QmiTlvWriter::new();
        w.push_tlv(0x01, b"msm/modem/wlan_pd\0")?;
        w.push_tlv(0x02, &ind_txn_id.to_le_bytes())?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_SERVREG_NOTIF_SET_ACK_REQ_V01);
        Ok(w)
    }

    pub fn handle_qmi_rx(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if hdr.ctl_flags == QMI_FLAG_RESPONSE
            && hdr.msg_id == QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01
        {
            if self.last_txn_id != 0 && hdr.txn_id != self.last_txn_id {
                return Err(IpcError::QmiTxnMismatch);
            }
            if reader.check_result_tlv().is_err() {
                return Err(IpcError::QmiDecodeFailed);
            }
            self.subscribed = true;
            if let Ok(Some(st)) = reader.find(0x10) {
                if st.len() >= 4 {
                    self.pd_state_raw = le32(st, 0);
                    self.wlan_pd_up = self.pd_state_raw == SERVREG_NOTIF_SERVICE_STATE_UP_V01;
                }
            }
        } else if hdr.ctl_flags == QMI_FLAG_RESPONSE && hdr.msg_id == QMI_SERVREG_NOTIF_SET_ACK_REQ_V01 {
            return Ok(());
        } else if hdr.ctl_flags == QMI_FLAG_INDICATION
            && hdr.msg_id == QMI_SERVREG_NOTIF_STATE_UPDATED_IND_V01
        {
            if let Ok(Some(st)) = reader.find(0x01) {
                if st.len() >= 4 {
                    self.pd_state_raw = le32(st, 0);
                    self.wlan_pd_up = self.pd_state_raw == SERVREG_NOTIF_SERVICE_STATE_UP_V01;
                }
            }
            if let Ok(Some(tid)) = reader.find(0x02) {
                if tid.len() >= 2 {
                    self.pending_ind_ack_txn = Some(le16(tid, 0));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiWlfwClient {
    pub stage: WlfwClientStage,
    pub caps: WlfwCapabilities,
    pub msa_addr: u64,
    pub msa_size: u32,
    pub next_txn_id: u16,
    pub pending_txn_id: u16,
    pub pending_msg_id: u16,
    pub poll_ticks: u16,
    pub retry_count: u8,
    pub fw_ready_ind_received: bool,
    pub msa_ready_ind_received: bool,
    pub msa_setup_done: bool,
    pub host_cap_done: bool,
    pub host_cap_8bit: bool,
    pub cal_report_done: bool,
    pub use_real_hw_seq: bool,
    pub msa_wait_ticks: u16,
    pub last_qmi_error: u16,
    pub bdf_offset: u32,
    pub bdf_last_offset: u32,
    pub bdf_seg_id: u32,
    pub bdf_total_len: u32,
}

impl QmiWlfwClient {
    pub const MAX_RETRIES: u8 = 4;
    pub const RETRY_POLL_THRESHOLD: u16 = 24;
    pub const BDF_CHUNK_BYTES: usize = 4096;
    pub const MSA_READY_IND_FALLBACK_TICKS: u16 = 32;

    pub const fn new(msa_addr: u64, msa_size: u32) -> Self {
        Self {
            stage: WlfwClientStage::WaitingService,
            caps: WlfwCapabilities::empty(),
            msa_addr,
            msa_size,
            next_txn_id: 1,
            pending_txn_id: 0,
            pending_msg_id: 0,
            poll_ticks: 0,
            retry_count: 0,
            fw_ready_ind_received: false,
            msa_ready_ind_received: false,
            msa_setup_done: false,
            host_cap_done: false,
            host_cap_8bit: false,
            cal_report_done: false,
            use_real_hw_seq: false,
            msa_wait_ticks: 0,
            last_qmi_error: 0,
            bdf_offset: 0,
            bdf_last_offset: 0,
            bdf_seg_id: 0,
            bdf_total_len: 0,
        }
    }

    fn alloc_txn(&mut self, msg_id: u16) -> u16 {
        let id = self.next_txn_id.max(1);
        self.next_txn_id = self.next_txn_id.wrapping_add(1).max(1);
        self.pending_txn_id = id;
        self.pending_msg_id = msg_id;
        self.poll_ticks = 0;
        id
    }

    /// Returns `Ok(true)` if caller should retry current stage request,
    /// `Ok(false)` if still within grace window, or `Err(QmiTimeout)` after `MAX_RETRIES`.
    pub fn tick_poll_timeout(&mut self) -> Result<bool, IpcError> {
        if self.stage == WlfwClientStage::CapReceived && self.use_real_hw_seq && !self.msa_ready_ind_received {
            self.msa_wait_ticks = self.msa_wait_ticks.saturating_add(1);
        }
        let awaiting_resp = matches!(
            self.stage,
            WlfwClientStage::IndRegisterSent
                | WlfwClientStage::HostCapSent
                | WlfwClientStage::CapSent
                | WlfwClientStage::BdfSent
                | WlfwClientStage::CalReportSent
                | WlfwClientStage::MsaInfoSent
                | WlfwClientStage::MsaReadySent
                | WlfwClientStage::WlanCfgSent
                | WlfwClientStage::WlanModeSent
        );
        if !awaiting_resp {
            return Ok(false);
        }
        self.poll_ticks = self.poll_ticks.saturating_add(1);
        if self.poll_ticks < Self::RETRY_POLL_THRESHOLD {
            return Ok(false);
        }
        self.poll_ticks = 0;
        if self.retry_count >= Self::MAX_RETRIES {
            self.stage = WlfwClientStage::Error(0xFFFE);
            return Err(IpcError::QmiTimeout);
        }
        self.retry_count += 1;
        // Rewind to pre-send state so step_tx retransmits the step with a fresh txn_id
        self.stage = match self.stage {
            WlfwClientStage::IndRegisterSent => WlfwClientStage::WaitingService,
            WlfwClientStage::HostCapSent => WlfwClientStage::IndRegistered,
            WlfwClientStage::CapSent => {
                if self.msa_setup_done {
                    WlfwClientStage::MsaReadyAcked
                } else {
                    WlfwClientStage::IndRegistered
                }
            }
            WlfwClientStage::BdfSent => {
                self.bdf_offset = self.bdf_last_offset;
                self.bdf_seg_id = self.bdf_seg_id.saturating_sub(1);
                WlfwClientStage::CapReceived
            }
            WlfwClientStage::CalReportSent => WlfwClientStage::BdfDone,
            WlfwClientStage::MsaInfoSent => {
                if self.host_cap_done {
                    WlfwClientStage::HostCapDone
                } else if self.bdf_total_len > 0 {
                    WlfwClientStage::BdfDone
                } else {
                    WlfwClientStage::CapReceived
                }
            }
            WlfwClientStage::MsaReadySent => WlfwClientStage::MsaInfoAcked,
            WlfwClientStage::WlanCfgSent => WlfwClientStage::WaitingFwReadyInd,
            WlfwClientStage::WlanModeSent => WlfwClientStage::WlanCfgAcked,
            other => other,
        };
        Ok(true)
    }

    /// Recovers from `WlfwClientStage::Error` after a QMI timeout or protocol error.
    /// Resets the client to `WaitingService` with fresh transaction state so
    /// `step_tx` can restart the WLFW service discovery sequence cleanly.
    /// Does not touch `next_txn_id` (monotonically increasing to avoid txn ID reuse).
    pub fn reset(&mut self) {
        self.stage = WlfwClientStage::WaitingService;
        self.pending_txn_id = 0;
        self.pending_msg_id = 0;
        self.poll_ticks = 0;
        self.retry_count = 0;
        self.fw_ready_ind_received = false;
        self.msa_ready_ind_received = false;
        self.msa_setup_done = false;
        self.host_cap_done = false;
        self.host_cap_8bit = false;
        self.cal_report_done = false;
        self.use_real_hw_seq = false;
        self.msa_wait_ticks = 0;
        self.last_qmi_error = 0;
        self.bdf_offset = 0;
        self.bdf_last_offset = 0;
        self.bdf_seg_id = 0;
        self.bdf_total_len = 0;
        self.caps = WlfwCapabilities::empty();
    }

    pub fn build_ind_register_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_IND_REGISTER_REQ_V01);
        let mut w = QmiTlvWriter::new();
        // Match Linux `wlfw_ind_register_req_msg_v01_ei` exact TLV IDs:
        // 0x10 fw_ready_enable, 0x11 cal_download, 0x12 cal_update, 0x13 msa_ready, 0x14 pin_connect_result, 0x15 client_id
        w.push_u8(0x10, 1)?;
        w.push_u8(0x11, 1)?;
        w.push_u8(0x12, 1)?;
        w.push_u8(0x13, 1)?;
        w.push_u8(0x14, 1)?;
        w.push_u32(0x15, ATH10K_QMI_CLIENT_ID)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_IND_REGISTER_REQ_V01);
        self.stage = WlfwClientStage::IndRegisterSent;
        Ok(w)
    }

    pub fn build_host_cap_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_HOST_CAP_REQ_V01);
        let mut w = QmiTlvWriter::new();
        if self.host_cap_8bit {
            w.push_u8(0x10, 0)?; // daemon_support = 0 (8-bit quirk)
        } else {
            w.push_u32(0x10, 0)?; // daemon_support = 0
        }
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_HOST_CAP_REQ_V01);
        self.stage = WlfwClientStage::HostCapSent;
        Ok(w)
    }

    pub fn build_cap_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_CAP_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_CAP_REQ_V01);
        self.stage = WlfwClientStage::CapSent;
        Ok(w)
    }

    pub fn build_bdf_download_req(&mut self, bdf: &[u8]) -> Result<QmiTlvWriter, IpcError> {
        let start = self.bdf_offset as usize;
        if start >= bdf.len() {
            return Err(IpcError::InvalidFrame);
        }
        let end_off = (start + Self::BDF_CHUNK_BYTES).min(bdf.len());
        let chunk = &bdf[start..end_off];
        let is_end = u8::from(end_off >= bdf.len());
        let is_elf = bdf.len() >= 4 && &bdf[0..4] == b"\x7FELF";

        let txn = self.alloc_txn(QMI_WLFW_BDF_DOWNLOAD_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 1)?; // valid = true
        w.push_u32(0x10, 0)?; // file_id = 0 (matches Linux ath10k_qmi_bdf_dnld_send_sync)
        w.push_u32(0x11, bdf.len() as u32)?; // total_size
        w.push_u32(0x12, self.bdf_seg_id)?; // seg_id
        w.push_var_u16_len_bytes(0x13, chunk)?; // data_len (u16) + data[]
        w.push_u8(0x14, is_end)?; // end flag
        w.push_u8(0x15, u8::from(is_elf))?; // bdf_type: 0=BIN, 1=ELF
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_BDF_DOWNLOAD_REQ_V01);

        self.bdf_total_len = bdf.len() as u32;
        self.bdf_last_offset = start as u32;
        self.bdf_offset = end_off as u32;
        self.bdf_seg_id = self.bdf_seg_id.saturating_add(1);
        self.stage = WlfwClientStage::BdfSent;
        Ok(w)
    }

    pub fn build_cal_report_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_CAL_REPORT_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 0)?; // meta_data_len = 0 (no host-cached cal files)
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_CAL_REPORT_REQ_V01);
        self.stage = WlfwClientStage::CalReportSent;
        Ok(w)
    }

    pub fn build_msa_info_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        if self.msa_addr == 0 || self.msa_size == 0 {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let txn = self.alloc_txn(QMI_WLFW_MSA_INFO_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u64(0x01, self.msa_addr)?;
        w.push_u32(0x02, self.msa_size)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_INFO_REQ_V01);
        self.stage = WlfwClientStage::MsaInfoSent;
        Ok(w)
    }

    pub fn build_msa_ready_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_MSA_READY_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_READY_REQ_V01);
        self.stage = WlfwClientStage::MsaReadySent;
        Ok(w)
    }

    pub fn build_wlan_cfg_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_WLAN_CFG_REQ_V01);
        let mut w = QmiTlvWriter::new();
        // Match `Sm7150IcnssHwBus` Copy Engine ring geometry (`WCN3990_CE_RING_ENTRIES = 32` for CE0..CE4)
        // so host CE_SR_SIZE/CE_DR_SIZE and firmware WLFW pipe table agree symmetrically.
        // PIPEDIR_IN = 1 (target->host), PIPEDIR_OUT = 2 (host->target), PIPEDIR_INOUT = 3, CE_ATTR_DIS_INTR = 8
        let ce_pipes: [(u32, u32, u32, u32, u32); 12] = [
            (0, 2, 32, 2048, 0),    // CE0: HTC ctrl TX (PIPEDIR_OUT=2)
            (1, 1, 32, 2048, 0),    // CE1: HTT RX + HTC ctrl (PIPEDIR_IN=1)
            (2, 1, 32, 2048, 0),    // CE2: WMI Event + HTC Ready RX (PIPEDIR_IN=1)
            (3, 2, 32, 2048, 0),    // CE3: WMI Cmd TX (PIPEDIR_OUT=2)
            (4, 2, 32, 256, 8),     // CE4: HTT Data TX (PIPEDIR_OUT=2, DIS_INTR=8)
            (5, 2, 1024, 64, 8),    // CE5: HIF->HTT (PIPEDIR_OUT=2, DIS_INTR=8)
            (6, 3, 32, 16384, 0),   // CE6: Target hif_memcpy (PIPEDIR_INOUT=3)
            (7, 4, 0, 0, 8),        // CE7: Host-only (DIS_INTR=8)
            (8, 1, 32, 2048, 0),    // CE8: Target->uMC (PIPEDIR_IN=1)
            (9, 1, 32, 2048, 0),    // CE9: HTT RX (PIPEDIR_IN=1)
            (10, 1, 32, 2048, 0),   // CE10: HTT RX (PIPEDIR_IN=1)
            (11, 1, 32, 2048, 0),   // CE11: PKTLOG/qcache (PIPEDIR_IN=1)
        ];
        let mut tgt_cfg = [0u8; 1 + 12 * 20];
        tgt_cfg[0] = ce_pipes.len() as u8;
        for (i, &(p, d, n, nb, f)) in ce_pipes.iter().enumerate() {
            let off = 1 + i * 20;
            tgt_cfg[off..off + 4].copy_from_slice(&p.to_le_bytes());
            tgt_cfg[off + 4..off + 8].copy_from_slice(&d.to_le_bytes());
            tgt_cfg[off + 8..off + 12].copy_from_slice(&n.to_le_bytes());
            tgt_cfg[off + 12..off + 16].copy_from_slice(&nb.to_le_bytes());
            tgt_cfg[off + 16..off + 20].copy_from_slice(&f.to_le_bytes());
        }
        w.push_tlv(0x11, &tgt_cfg)?;
        // TLV 0x12: `target_service_to_ce_map_wlan` (Linux `snoc.c` exact table: PIPEDIR_IN=1, PIPEDIR_OUT=2)
        let svc_map: [(u32, u32, u32); 20] = [
            (0x0104, 2, 3), // WMI_DATA_VO OUT -> CE3
            (0x0104, 1, 2), // WMI_DATA_VO IN  -> CE2
            (0x0102, 2, 3), // WMI_DATA_BK OUT -> CE3
            (0x0102, 1, 2), // WMI_DATA_BK IN  -> CE2
            (0x0101, 2, 3), // WMI_DATA_BE OUT -> CE3
            (0x0101, 1, 2), // WMI_DATA_BE IN  -> CE2
            (0x0103, 2, 3), // WMI_DATA_VI OUT -> CE3
            (0x0103, 1, 2), // WMI_DATA_VI IN  -> CE2
            (0x0100, 2, 3), // WMI_CONTROL OUT -> CE3
            (0x0100, 1, 2), // WMI_CONTROL IN  -> CE2
            (0x0001, 2, 0), // RSVD_CTRL OUT   -> CE0
            (0x0001, 1, 2), // RSVD_CTRL IN    -> CE2
            (0xFE00, 2, 0), // TEST_RAW OUT    -> CE0
            (0xFE00, 1, 2), // TEST_RAW IN     -> CE2
            (0x0300, 2, 4), // HTT_DATA OUT    -> CE4
            (0x0300, 1, 1), // HTT_DATA IN     -> CE1
            (0xFE00, 2, 5), // TEST_RAW OUT    -> CE5
            (0x0301, 1, 9), // HTT_DATA2 IN    -> CE9
            (0x0302, 1, 10), // HTT_DATA3 IN   -> CE10
            (0x0600, 1, 11), // HTT_LOG IN     -> CE11
        ];
        let mut svc_cfg = [0u8; 1 + 20 * 12];
        svc_cfg[0] = svc_map.len() as u8;
        for (i, &(sid, dir, pipe)) in svc_map.iter().enumerate() {
            let off = 1 + i * 12;
            svc_cfg[off..off + 4].copy_from_slice(&sid.to_le_bytes());
            svc_cfg[off + 4..off + 8].copy_from_slice(&dir.to_le_bytes());
            svc_cfg[off + 8..off + 12].copy_from_slice(&pipe.to_le_bytes());
        }
        w.push_tlv(0x12, &svc_cfg)?;
        // TLV 0x13: `target_shadow_reg_cfg_map` (ce_id: u16, reg_offset: u16)
        let shadow_regs: [(u16, u16); 12] = [
            (0, 0x3C), (3, 0x3C), (4, 0x3C), (5, 0x3C), (7, 0x3C),
            (1, 0x40), (2, 0x40), (7, 0x40), (8, 0x40), (9, 0x40), (10, 0x40), (11, 0x40),
        ];
        let mut shadow_cfg = [0u8; 1 + 12 * 4];
        shadow_cfg[0] = shadow_regs.len() as u8;
        for (i, &(ce_id, reg_off)) in shadow_regs.iter().enumerate() {
            let off = 1 + i * 4;
            shadow_cfg[off..off + 2].copy_from_slice(&ce_id.to_le_bytes());
            shadow_cfg[off + 2..off + 4].copy_from_slice(&reg_off.to_le_bytes());
        }
        w.push_tlv(0x13, &shadow_cfg)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_CFG_REQ_V01);
        self.stage = WlfwClientStage::WlanCfgSent;
        Ok(w)
    }

    pub fn build_wlan_mode_mission_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_WLAN_MODE_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u32(0x01, 0)?; // QMI_WLFW_MISSION_V01 = 0
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_MODE_REQ_V01);
        self.stage = WlfwClientStage::WlanModeSent;
        Ok(w)
    }

    pub fn handle_qmi_rx(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if hdr.ctl_flags == QMI_FLAG_INDICATION {
            match hdr.msg_id {
                QMI_WLFW_FW_READY_IND_V01 => {
                    self.fw_ready_ind_received = true;
                    self.poll_ticks = 0;
                    return Ok(());
                }
                QMI_WLFW_MSA_READY_IND_V01 => {
                    self.msa_ready_ind_received = true;
                    self.poll_ticks = 0;
                    return Ok(());
                }
                QMI_WLFW_PIN_CONNECT_RESULT_IND_V01
                | QMI_WLFW_INITIATE_CAL_DOWNLOAD_IND_V01
                | QMI_WLFW_INITIATE_CAL_UPDATE_IND_V01
                | QMI_WLFW_FW_INIT_DONE_IND_V01
                | QMI_WLFW_XO_CAL_IND_V01 => {
                    return Ok(());
                }
                _ => return Err(IpcError::QmiDecodeFailed),
            }
        }
        if hdr.ctl_flags != QMI_FLAG_RESPONSE {
            return Err(IpcError::QmiDecodeFailed);
        }
        if self.pending_txn_id == 0 || hdr.txn_id != self.pending_txn_id {
            return Err(IpcError::QmiTxnMismatch);
        }
        if hdr.msg_id != self.pending_msg_id {
            return Err(IpcError::QmiDecodeFailed);
        }
        self.poll_ticks = 0;
        self.retry_count = 0;
        if let Err(err_code) = reader.check_result_tlv() {
            if hdr.msg_id == QMI_WLFW_HOST_CAP_REQ_V01 && self.stage == WlfwClientStage::HostCapSent {
                if err_code == QMI_ERR_MALFORMED_MSG_V01 && !self.host_cap_8bit {
                    self.host_cap_8bit = true;
                    self.stage = WlfwClientStage::IndRegistered;
                    return Ok(());
                }
                if err_code == QMI_ERR_NOT_SUPPORTED_V01 {
                    self.host_cap_done = true;
                    self.stage = WlfwClientStage::HostCapDone;
                    return Ok(());
                }
            }
            if hdr.msg_id == QMI_WLFW_BDF_DOWNLOAD_REQ_V01
                && self.stage == WlfwClientStage::BdfSent
                && self.bdf_offset >= self.bdf_total_len
                && (err_code == QMI_ERR_MALFORMED_MSG_V01 || err_code == 71)
            {
                self.stage = WlfwClientStage::BdfDone;
                return Ok(());
            }
            if hdr.msg_id == QMI_WLFW_CAL_REPORT_REQ_V01
                && self.stage == WlfwClientStage::CalReportSent
                && err_code == QMI_ERR_NOT_SUPPORTED_V01
            {
                self.cal_report_done = true;
                self.stage = WlfwClientStage::WaitingFwReadyInd;
                return Ok(());
            }
            self.last_qmi_error = err_code;
            self.stage = WlfwClientStage::Error(err_code);
            return Err(IpcError::QmiDecodeFailed);
        }
        match hdr.msg_id {
            QMI_WLFW_IND_REGISTER_REQ_V01 if self.stage == WlfwClientStage::IndRegisterSent => {
                if let Ok(Some(st)) = reader.find(0x10) {
                    if !st.is_empty() && (st[0] & 0x01) != 0 {
                        self.fw_ready_ind_received = true;
                    }
                }
                self.stage = WlfwClientStage::IndRegistered;
            }
            QMI_WLFW_HOST_CAP_REQ_V01 if self.stage == WlfwClientStage::HostCapSent => {
                self.host_cap_done = true;
                self.stage = WlfwClientStage::HostCapDone;
            }
            QMI_WLFW_CAP_REQ_V01 if self.stage == WlfwClientStage::CapSent => {
                if let Ok(Some(ci)) = reader.find(0x10) {
                    if ci.len() >= 8 {
                        self.caps.chip_id = le32(ci, 0);
                        self.caps.chip_family = le32(ci, 4);
                    }
                }
                if let Ok(Some(bi)) = reader.find(0x11) {
                    if bi.len() >= 4 {
                        self.caps.board_id = le32(bi, 0);
                    }
                }
                if let Ok(Some(fv)) = reader.find(0x13) {
                    if fv.len() >= 4 {
                        self.caps.fw_version = le32(fv, 0);
                    }
                }
                self.caps.valid = true;
                self.stage = WlfwClientStage::CapReceived;
            }
            QMI_WLFW_BDF_DOWNLOAD_REQ_V01 if self.stage == WlfwClientStage::BdfSent => {
                if self.bdf_offset < self.bdf_total_len {
                    self.stage = WlfwClientStage::CapReceived;
                } else {
                    self.stage = WlfwClientStage::BdfDone;
                }
            }
            QMI_WLFW_CAL_REPORT_REQ_V01 if self.stage == WlfwClientStage::CalReportSent => {
                self.cal_report_done = true;
                self.stage = WlfwClientStage::WaitingFwReadyInd;
            }
            QMI_WLFW_MSA_INFO_REQ_V01 if self.stage == WlfwClientStage::MsaInfoSent => {
                self.stage = WlfwClientStage::MsaInfoAcked;
            }
            QMI_WLFW_MSA_READY_REQ_V01 if self.stage == WlfwClientStage::MsaReadySent => {
                self.msa_setup_done = true;
                if self.use_real_hw_seq && !self.caps.valid {
                    self.stage = WlfwClientStage::MsaReadyAcked;
                } else {
                    self.stage = WlfwClientStage::WaitingFwReadyInd;
                }
            }
            QMI_WLFW_WLAN_CFG_REQ_V01 if self.stage == WlfwClientStage::WlanCfgSent => {
                self.stage = WlfwClientStage::WlanCfgAcked;
            }
            QMI_WLFW_WLAN_MODE_REQ_V01 if self.stage == WlfwClientStage::WlanModeSent => {
                self.stage = WlfwClientStage::Ready;
            }
            _ => return Err(IpcError::QmiDecodeFailed),
        }
        Ok(())
    }
}

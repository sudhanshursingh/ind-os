//! Complete QRTR control plane and QMI request mux over GLINK SMEM `IPCRTR`.

use super::*;

/// Complete QRTR control plane & QMI mux over GLINK SMEM `"IPCRTR"`.
#[derive(Debug, Clone)]
pub struct QrtrRouterClient {
    pub hello_sent: bool,
    pub hello_received: bool,
    pub servreg_lookup_sent: bool,
    pub wlfw_lookup_sent: bool,
    pub post_hello_mask: u8,
    pub lookup_retry_ticks: u16,
    pub remote_node_id: u32,
    pub total_new_servers: u32,
    pub last_svc_seen: u32,
    pub ssr_count: u32,
    pub lost_services: u32,
    pub ping_count: u32,
    pub services: [QmiServiceEndpoint; 32],
    pub servreg_endpoint: QmiServiceEndpoint,
    pub pending_confirm_rx: [(bool, u32, u32, u32, u32); 8],
    pub resume_tx_sent: u32,
    pub wlfw: QmiWlfwClient,
    pub servreg: QmiServregClient,
    pub modem_qmi: ModemTelemetryQmiClient,
}

impl QrtrRouterClient {
    pub const fn new(msa_addr: u64, msa_size: u32) -> Self {
        Self {
            hello_sent: false,
            hello_received: false,
            servreg_lookup_sent: false,
            wlfw_lookup_sent: false,
            post_hello_mask: 0,
            lookup_retry_ticks: 0,
            remote_node_id: QRTR_MODEM_NODE_ID,
            total_new_servers: 0,
            last_svc_seen: 0,
            ssr_count: 0,
            lost_services: 0,
            ping_count: 0,
            services: [QmiServiceEndpoint::offline(0); 32],
            servreg_endpoint: QmiServiceEndpoint::offline(QMI_SERVREG_SERVICE_ID),
            pending_confirm_rx: [(false, 0, 0, 0, 0); 8],
            resume_tx_sent: 0,
            wlfw: QmiWlfwClient::new(msa_addr, msa_size),
            servreg: QmiServregClient::new(),
            modem_qmi: ModemTelemetryQmiClient::new(),
        }
    }

    /// Resets QRTR control-plane handshake flags after a GLINK restart or SSR.
    pub fn reset_ctrl_sync(&mut self) {
        self.hello_sent = false;
        self.hello_received = false;
        self.servreg_lookup_sent = false;
        self.wlfw_lookup_sent = false;
        self.post_hello_mask = 0;
        self.lookup_retry_ticks = 0;
    }

    pub fn online_service_count(&self) -> usize {
        self.services.iter().filter(|s| s.online).count()
    }

    pub fn lookup_service(&self, service_id: u32) -> Option<QmiServiceEndpoint> {
        self.services
            .iter()
            .find(|s| s.online && s.service_id == service_id)
            .copied()
    }

    fn register_service(&mut self, svc: u32, ver: u32, node: u32, port: u32) {
        // Two-pass to avoid double-mutable-borrow via chained iter_mut().or_else()
        let existing = self.services.iter().position(|s| s.service_id == svc && s.node == node && s.port == port);
        let free_slot = if existing.is_none() {
            self.services
                .iter()
                .position(|s| !s.online)
                .or_else(|| {
                    self.services.iter().position(|s| {
                        s.service_id != QMI_WLFW_SERVICE_ID && s.service_id != QMI_SERVREG_SERVICE_ID
                    })
                })
        } else {
            None
        };
        if let Some(idx) = existing.or(free_slot) {
            self.services[idx] = QmiServiceEndpoint {
                online: true,
                service_id: svc,
                version: ver,
                node,
                port,
            };
        }
    }

    fn deregister_service(&mut self, svc: u32, node: u32, port: u32) {
        for slot in self.services.iter_mut() {
            if slot.online && slot.service_id == svc && (node == 0 || slot.node == node) && (port == 0 || slot.port == port) {
                slot.online = false;
                self.lost_services = self.lost_services.wrapping_add(1);
            }
        }
    }

    fn deregister_node(&mut self, node: u32) {
        for slot in self.services.iter_mut() {
            if slot.online && slot.node == node {
                slot.online = false;
                self.lost_services = self.lost_services.wrapping_add(1);
            }
        }
        if self.servreg_endpoint.node == node {
            self.servreg_endpoint.online = false;
            self.servreg.subscribed = false;
            self.servreg.wlan_pd_up = false;
            self.servreg.last_txn_id = 0;
            self.servreg.pending_ind_ack_txn = None;
        }
    }

    fn send_qrtr_packet<B: SmemHwBus>(
        &self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        pkt_type: u8,
        src_port: u32,
        dst_node: u32,
        dst_port: u32,
        body: &[u8],
    ) -> Result<(), IpcError> {
        if 32 + body.len() > GLINK_MAX_FRAME_BYTES {
            return Err(IpcError::InvalidFrame);
        }
        let mut frame = [0u8; GLINK_MAX_FRAME_BYTES];
        let hdr = QrtrPacketHeader {
            version: QRTR_PROTO_VER_1 as u8,
            pkt_type,
            src_node: QRTR_LOCAL_NODE_ID,
            src_port,
            size: body.len() as u32,
            dst_node,
            dst_port,
        };
        hdr.encode(&mut frame).ok_or(IpcError::InvalidFrame)?;
        frame[32..32 + body.len()].copy_from_slice(body);
        glink.send_data(bus, pipe, &frame[..32 + body.len()])
    }

    fn send_ctrl_cmd_to<B: SmemHwBus>(
        &self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        dst_node: u32,
        cmd: u32,
        svc: u32,
        inst: u32,
    ) -> Result<(), IpcError> {
        let mut body = [0u8; 20];
        body[0..4].copy_from_slice(&cmd.to_le_bytes());
        body[4..8].copy_from_slice(&svc.to_le_bytes());
        body[8..12].copy_from_slice(&inst.to_le_bytes());
        self.send_qrtr_packet(
            bus,
            glink,
            pipe,
            cmd as u8,
            QRTR_PORT_CTRL,
            dst_node,
            QRTR_PORT_CTRL,
            &body,
        )
    }

    fn send_ctrl_cmd<B: SmemHwBus>(
        &self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        cmd: u32,
        svc: u32,
        inst: u32,
    ) -> Result<(), IpcError> {
        let dst = if cmd == QRTR_TYPE_HELLO {
            QRTR_NODE_BCAST
        } else {
            self.remote_node_id
        };
        self.send_ctrl_cmd_to(bus, glink, pipe, dst, cmd, svc, inst)
    }

    fn queue_confirm_rx(&mut self, hdr: &QrtrPacketHeader) {
        if hdr.pkt_type as u32 == QRTR_TYPE_RESUME_TX {
            return;
        }
        let item = (true, hdr.src_node, hdr.src_port, hdr.dst_node, hdr.dst_port);
        if self.pending_confirm_rx.iter().any(|&s| s == item) {
            return;
        }
        if let Some(slot) = self.pending_confirm_rx.iter_mut().find(|s| !s.0) {
            *slot = item;
        }
    }

    pub fn send_resume_tx<B: SmemHwBus>(
        &self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        remote_node: u32,
        remote_port: u32,
        local_node: u32,
        local_port: u32,
    ) -> Result<(), IpcError> {
        let mut frame = [0u8; 52];
        let hdr = QrtrPacketHeader {
            version: QRTR_PROTO_VER_1 as u8,
            pkt_type: QRTR_TYPE_RESUME_TX as u8,
            src_node: local_node,
            src_port: local_port,
            size: 20,
            dst_node: remote_node,
            dst_port: remote_port,
        };
        hdr.encode(&mut frame).ok_or(IpcError::InvalidFrame)?;
        frame[32..36].copy_from_slice(&QRTR_TYPE_RESUME_TX.to_le_bytes());
        frame[36..40].copy_from_slice(&local_node.to_le_bytes());
        frame[40..44].copy_from_slice(&local_port.to_le_bytes());
        glink.send_data(bus, pipe, &frame)
    }

    pub fn flush_confirm_rx<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
    ) -> Result<usize, IpcError> {
        let mut sent = 0usize;
        for idx in 0..self.pending_confirm_rx.len() {
            let (active, rnode, rport, lnode, lport) = self.pending_confirm_rx[idx];
            if !active {
                continue;
            }
            match self.send_resume_tx(bus, glink, pipe, rnode, rport, lnode, lport) {
                Ok(()) => {
                    self.pending_confirm_rx[idx] = (false, 0, 0, 0, 0);
                    self.resume_tx_sent = self.resume_tx_sent.wrapping_add(1);
                    sent += 1;
                }
                Err(IpcError::WouldBlock) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(sent)
    }

    pub fn ingest_packet(
        &mut self,
        pkt: &[u8],
        ipc_state: &mut ModemWlanIpcState,
    ) -> Result<(), IpcError> {
        let hdr = QrtrPacketHeader::decode_checked(pkt)?;
        if QrtrPacketHeader::packet_has_confirm_rx(pkt) {
            self.queue_confirm_rx(&hdr);
        }
        let body = &pkt[32..32 + (hdr.size as usize)];
        match hdr.pkt_type as u32 {
            QRTR_TYPE_HELLO | QRTR_TYPE_NEW_SERVER | QRTR_TYPE_DEL_SERVER | QRTR_TYPE_BYE => {
                if hdr.pkt_type as u32 == QRTR_TYPE_HELLO {
                    self.hello_received = true;
                    if hdr.src_node != QRTR_NODE_BCAST && hdr.src_node != QRTR_LOCAL_NODE_ID {
                        self.remote_node_id = hdr.src_node;
                    }
                } else if hdr.pkt_type as u32 == QRTR_TYPE_BYE {
                    self.ssr_count = self.ssr_count.wrapping_add(1);
                    self.deregister_node(hdr.src_node);
                    self.wlfw.stage = WlfwClientStage::WaitingService;
                    self.wlfw.fw_ready_ind_received = false;
                    self.wlfw.pending_txn_id = 0;
                    self.modem_qmi.reset();
                    self.hello_received = false;
                    self.servreg_lookup_sent = false;
                    self.wlfw_lookup_sent = false;
                    self.post_hello_mask = 0;
                    self.lookup_retry_ticks = 0;
                } else if hdr.pkt_type as u32 == QRTR_TYPE_NEW_SERVER && body.len() >= 20 {
                    let svc = le32(body, 4);
                    let ver = le32(body, 8);
                    let node = le32(body, 12);
                    let port = le32(body, 16);
                    self.total_new_servers = self.total_new_servers.wrapping_add(1);
                    self.last_svc_seen = svc;
                    if node != QRTR_NODE_BCAST && node != QRTR_LOCAL_NODE_ID {
                        self.remote_node_id = node;
                    }
                    self.register_service(svc, ver, node, port);
                    if svc == QMI_SERVREG_SERVICE_ID {
                        self.servreg_endpoint = QmiServiceEndpoint {
                            online: true,
                            service_id: svc,
                            version: ver,
                            node,
                            port,
                        };
                    }
                } else if hdr.pkt_type as u32 == QRTR_TYPE_DEL_SERVER && body.len() >= 20 {
                    let svc = le32(body, 4);
                    let node = le32(body, 12);
                    let port = le32(body, 16);
                    self.deregister_service(svc, node, port);
                    if svc == QMI_WLFW_SERVICE_ID {
                        self.wlfw.stage = WlfwClientStage::WaitingService;
                        self.wlfw.fw_ready_ind_received = false;
                        self.wlfw.pending_txn_id = 0;
                    } else if svc == QMI_SERVREG_SERVICE_ID {
                        self.servreg_endpoint.online = false;
                    }
                }
                ipc_state.observe_qrtr_ctrl_packet(pkt)
            }
            QRTR_TYPE_DEL_CLIENT => {
                if body.len() >= 12 {
                    let node = le32(body, 4);
                    let port = le32(body, 8);
                    for slot in self.services.iter_mut() {
                        if slot.online && slot.node == node && slot.port == port {
                            slot.online = false;
                            self.lost_services = self.lost_services.wrapping_add(1);
                        }
                    }
                }
                Ok(())
            }
            QRTR_TYPE_DATA => {
                if hdr.dst_port == QRTR_WLFW_CLIENT_PORT {
                    self.wlfw.handle_qmi_rx(body)
                } else if hdr.dst_port == QRTR_SERVREG_CLIENT_PORT {
                    let res = self.servreg.handle_qmi_rx(body);
                    ipc_state.servreg_wlan_pd_up = self.servreg.wlan_pd_up;
                    res
                } else if hdr.dst_port == QRTR_DMS_CLIENT_PORT
                    || hdr.dst_port == QRTR_UIM_CLIENT_PORT
                    || hdr.dst_port == QRTR_LOC_CLIENT_PORT
                    || hdr.dst_port == QRTR_NAS_CLIENT_PORT
                    || hdr.dst_port == QRTR_VOICE_CLIENT_PORT
                    || hdr.dst_port == QRTR_WMS_CLIENT_PORT
                {
                    self.modem_qmi.handle_qmi_rx(hdr.dst_port, body)
                } else {
                    Ok(())
                }
            }
            QRTR_TYPE_PING => {
                self.ping_count = self.ping_count.wrapping_add(1);
                Ok(())
            }
            QRTR_TYPE_RESUME_TX | QRTR_TYPE_NEW_LOOKUP | QRTR_TYPE_DEL_LOOKUP => Ok(()),
            _ => Err(IpcError::QrtrMalformedPacket),
        }
    }

    /// Drives the next valid TX step across GLINK -> QRTR -> SERVREG -> QMI WLFW without skipping states.
    pub fn step_tx<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        ipc_state: &ModemWlanIpcState,
    ) -> Result<(), IpcError> {
        self.step_tx_with_bdf(bus, glink, pipe, ipc_state, None)
    }

    pub fn step_tx_with_bdf<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        ipc_state: &ModemWlanIpcState,
        bdf_blob: Option<&[u8]>,
    ) -> Result<(), IpcError> {
        glink.step_handshake(bus, pipe)?;
        if !glink.is_channel_open() {
            return Ok(());
        }
        let _ = self.flush_confirm_rx(bus, glink, pipe)?;
        if !self.hello_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_HELLO, 0, 0)?;
            self.hello_sent = true;
            return Ok(());
        }
        if !self.servreg_lookup_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_SERVREG_SERVICE_ID, 0)?;
            self.servreg_lookup_sent = true;
            if !self.wlfw_lookup_sent
                && self
                    .send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_WLFW_SERVICE_ID, 0)
                    .is_ok()
            {
                self.wlfw_lookup_sent = true;
            }
            return Ok(());
        }
        if !self.wlfw_lookup_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_WLFW_SERVICE_ID, 0)?;
            self.wlfw_lookup_sent = true;
            return Ok(());
        }
        if self.hello_received && self.post_hello_mask != 0x07 {
            if (self.post_hello_mask & 0x01) == 0
                && self
                    .send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_HELLO, 0, 0)
                    .is_ok()
            {
                self.post_hello_mask |= 0x01;
            }
            if (self.post_hello_mask & 0x02) == 0
                && self
                    .send_ctrl_cmd_to(
                        bus,
                        glink,
                        pipe,
                        self.remote_node_id,
                        QRTR_TYPE_NEW_LOOKUP,
                        QMI_SERVREG_SERVICE_ID,
                        0,
                    )
                    .is_ok()
            {
                self.post_hello_mask |= 0x02;
            }
            if (self.post_hello_mask & 0x04) == 0
                && self
                    .send_ctrl_cmd_to(
                        bus,
                        glink,
                        pipe,
                        self.remote_node_id,
                        QRTR_TYPE_NEW_LOOKUP,
                        QMI_WLFW_SERVICE_ID,
                        0,
                    )
                    .is_ok()
            {
                self.post_hello_mask |= 0x04;
            }
            return Ok(());
        }
        if !ipc_state.wlfw_endpoint.online || !self.servreg_endpoint.online {
            self.lookup_retry_ticks = self.lookup_retry_ticks.wrapping_add(1);
            if self.lookup_retry_ticks % 20 == 0 {
                if !self.hello_received && self.online_service_count() == 0 {
                    let _ = self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_HELLO, 0, 0);
                }
                if !self.servreg_endpoint.online {
                    let _ = self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_SERVREG_SERVICE_ID, 0);
                }
                if !ipc_state.wlfw_endpoint.online {
                    let _ = self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_WLFW_SERVICE_ID, 0);
                }
            }
        }
        if self.servreg_endpoint.online && !self.servreg.subscribed && self.servreg.last_txn_id == 0 {
            let w = self.servreg.build_register_wlan_pd(1)?;
            let ep = self.servreg_endpoint;
            self.send_qrtr_packet(
                bus,
                glink,
                pipe,
                QRTR_TYPE_DATA as u8,
                QRTR_SERVREG_CLIENT_PORT,
                ep.node,
                ep.port,
                &w.buf[..w.len],
            )?;
        }
        if self.servreg_endpoint.online {
            if let Some(ind_txn) = self.servreg.pending_ind_ack_txn.take() {
                if let Ok(w) = self.servreg.build_state_ind_ack(ind_txn) {
                    let ep = self.servreg_endpoint;
                    if self.send_qrtr_packet(
                        bus,
                        glink,
                        pipe,
                        QRTR_TYPE_DATA as u8,
                        QRTR_SERVREG_CLIENT_PORT,
                        ep.node,
                        ep.port,
                        &w.buf[..w.len],
                    )
                    .is_err()
                    {
                        self.servreg.pending_ind_ack_txn = Some(ind_txn);
                    }
                }
            }
        }
        if !ipc_state.wlfw_endpoint.online {
            return Ok(());
        }
        // If WLFW client is in Error state (timeout/protocol failure), reset and restart discovery.
        if matches!(self.wlfw.stage, WlfwClientStage::Error(_)) {
            self.wlfw.reset();
        }
        let has_bdf = bdf_blob.filter(|b| !b.is_empty()).is_some();
        if has_bdf {
            self.wlfw.use_real_hw_seq = true;
        }
        match self.wlfw.tick_poll_timeout() {
            Err(IpcError::QmiTimeout) => {
                // Retries exhausted — reset WLFW client and restart discovery from WaitingService.
                self.wlfw.reset();
                return Ok(());
            }
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        let ep = ipc_state.wlfw_endpoint;
        let next_msg: Option<QmiTlvWriter> = match self.wlfw.stage {
            WlfwClientStage::WaitingService => Some(self.wlfw.build_ind_register_req()?),
            WlfwClientStage::IndRegistered => {
                if self.wlfw.fw_ready_ind_received {
                    Some(self.wlfw.build_wlan_cfg_req()?)
                } else if self.wlfw.use_real_hw_seq && !self.wlfw.host_cap_done {
                    Some(self.wlfw.build_host_cap_req()?)
                } else {
                    Some(self.wlfw.build_cap_req()?)
                }
            }
            WlfwClientStage::HostCapDone => Some(self.wlfw.build_msa_info_req()?),
            WlfwClientStage::MsaReadyAcked => Some(self.wlfw.build_cap_req()?),
            WlfwClientStage::CapReceived => {
                if let Some(bdf) = bdf_blob.filter(|b| !b.is_empty()) {
                    if self.wlfw.msa_ready_ind_received
                        || self.wlfw.msa_wait_ticks >= QmiWlfwClient::MSA_READY_IND_FALLBACK_TICKS
                        || !self.wlfw.use_real_hw_seq
                    {
                        Some(self.wlfw.build_bdf_download_req(bdf)?)
                    } else {
                        None
                    }
                } else {
                    Some(self.wlfw.build_msa_info_req()?)
                }
            }
            WlfwClientStage::BdfDone => {
                if self.wlfw.use_real_hw_seq && !self.wlfw.cal_report_done {
                    Some(self.wlfw.build_cal_report_req()?)
                } else if self.wlfw.msa_setup_done {
                    Some(self.wlfw.build_wlan_cfg_req()?)
                } else {
                    Some(self.wlfw.build_msa_info_req()?)
                }
            }
            WlfwClientStage::MsaInfoAcked => Some(self.wlfw.build_msa_ready_req()?),
            WlfwClientStage::WaitingFwReadyInd if self.wlfw.fw_ready_ind_received => {
                Some(self.wlfw.build_wlan_cfg_req()?)
            }
            WlfwClientStage::WlanCfgAcked => Some(self.wlfw.build_wlan_mode_mission_req()?),
            _ => None,
        };
        if let Some(writer) = next_msg {
            self.send_qrtr_packet(
                bus,
                glink,
                pipe,
                QRTR_TYPE_DATA as u8,
                QRTR_WLFW_CLIENT_PORT,
                ep.node,
                ep.port,
                &writer.buf[..writer.len],
            )?;
        }
        Ok(())
    }

    /// Queries standard Modem QMI DMS (`0x0002`) & UIM (`0x000B`) services once QRTR `HELLO` completes.
    /// Kept separate from `step_tx_with_bdf` so WLFW bring-up budgets/intents are never delayed.
    pub fn step_modem_telemetry_tx<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
    ) -> Result<(), IpcError> {
        self.step_modem_telemetry_tx_at(bus, glink, pipe, 0)
    }

    pub fn step_modem_telemetry_tx_at<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        now_ms: u64,
    ) -> Result<(), IpcError> {
        if !glink.is_channel_open() || !self.hello_sent {
            return Ok(());
        }
        const MODEM_QMI_SVCS: [(u8, u32); 6] = [
            (0, QMI_DMS_SERVICE_ID),
            (1, QMI_UIM_SERVICE_ID),
            (2, QMI_NAS_SERVICE_ID),
            (3, QMI_LOC_SERVICE_ID),
            (4, QMI_VOICE_SERVICE_ID),
            (5, QMI_WMS_SERVICE_ID),
        ];
        if now_ms >= 2_000 && now_ms.saturating_sub(self.modem_qmi.last_lookup_ms) >= 2_000 {
            self.modem_qmi.last_lookup_ms = now_ms;
            for &(bit, svc_id) in &MODEM_QMI_SVCS[..4] {
                if self.lookup_service(svc_id).is_none() {
                    self.modem_qmi.lookup_mask &= !(1 << bit);
                }
            }
        }
        if self.modem_qmi.lookup_mask != 0x3F {
            for &(bit, svc_id) in &MODEM_QMI_SVCS {
                if (self.modem_qmi.lookup_mask & (1 << bit)) != 0 {
                    continue;
                }
                if self.lookup_service(svc_id).is_some() {
                    self.modem_qmi.lookup_mask |= 1 << bit;
                    continue;
                }
                if self
                    .send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, svc_id, 0)
                    .is_ok()
                {
                    self.modem_qmi.lookup_mask |= 1 << bit;
                } else {
                    break;
                }
            }
            self.modem_qmi.lookups_sent = self.modem_qmi.lookup_mask == 0x3F;
        }
        if !self.modem_qmi.dms_sent {
            if let Some(ep) = self.lookup_service(QMI_DMS_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_DMS_GET_DEVICE_REV_ID_REQ_V01);
                self.modem_qmi.dms_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_DMS_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        if !self.modem_qmi.dms_imei_sent {
            if let Some(ep) = self.lookup_service(QMI_DMS_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_DMS_GET_DEVICE_SERIAL_NUMBERS_REQ_V01);
                self.modem_qmi.dms_imei_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_DMS_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        if now_ms >= 2_000 && now_ms.saturating_sub(self.modem_qmi.last_nas_poll_ms) >= 2_000 {
            self.modem_qmi.last_nas_poll_ms = now_ms;
            self.modem_qmi.nas_sent = false;
            self.modem_qmi.nas_sig_sent = false;
        }
        if !self.modem_qmi.uim_sent {
            if let Some(ep) = self.lookup_service(QMI_UIM_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_UIM_GET_CARD_STATUS_REQ_V01);
                self.modem_qmi.uim_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_UIM_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        if !self.modem_qmi.loc_reg_sent {
            if let Some(ep) = self.lookup_service(QMI_LOC_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let _ = w.push_u64(0x01, 0x0000_0001); // Position report indication
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_LOC_REG_EVENTS_REQ_V02);
                self.modem_qmi.loc_reg_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_LOC_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        if self.modem_qmi.loc_reg_ok && !self.modem_qmi.loc_start_sent {
            let _ = self.send_loc_start_session(bus, glink, pipe);
        }
        if !self.modem_qmi.nas_sent {
            if let Some(ep) = self.lookup_service(QMI_NAS_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_NAS_GET_SERVING_SYSTEM_REQ_V01);
                self.modem_qmi.nas_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_NAS_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        if !self.modem_qmi.nas_sig_sent {
            if let Some(ep) = self.lookup_service(QMI_NAS_SERVICE_ID) {
                let mut w = QmiTlvWriter::new();
                let txn = self.modem_qmi.txn_seq;
                self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
                let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_NAS_GET_SIGNAL_INFO_REQ_V01);
                self.modem_qmi.nas_sig_sent = true;
                self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_NAS_CLIENT_PORT, ep.node, ep.port, frame)?;
            }
        }
        Ok(())
    }

    pub fn send_loc_start_session<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
    ) -> Result<(), IpcError> {
        let ep = self.lookup_service(QMI_LOC_SERVICE_ID).ok_or(IpcError::QrtrServiceOffline)?;
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 1)?;          // session_id = 1
        w.push_u32(0x10, 1)?;         // fix_recurrence = periodic (1)
        let txn = self.modem_qmi.txn_seq;
        self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
        let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_LOC_START_REQ_V02);
        self.modem_qmi.loc_start_sent = true;
        self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_LOC_CLIENT_PORT, ep.node, ep.port, frame)
    }

    pub fn send_voice_dial_call<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        number: &str,
    ) -> Result<(), IpcError> {
        let ep = self.lookup_service(QMI_VOICE_SERVICE_ID).ok_or(IpcError::QrtrServiceOffline)?;
        let digits = number.trim().as_bytes();
        if digits.is_empty() || digits.len() > 80 {
            return Err(IpcError::InvalidFrame);
        }
        let mut w = QmiTlvWriter::new();
        w.push_tlv(0x01, digits)?;    // calling_number ASCII
        w.push_u8(0x10, 0x00)?;       // call_type = VOICE (0x00)
        let txn = self.modem_qmi.txn_seq;
        self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
        let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_VOICE_DIAL_CALL_REQ_V02);
        self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_VOICE_CLIENT_PORT, ep.node, ep.port, frame)
    }

    pub fn send_voice_end_call<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        call_id: u8,
    ) -> Result<(), IpcError> {
        let ep = self.lookup_service(QMI_VOICE_SERVICE_ID).ok_or(IpcError::QrtrServiceOffline)?;
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, call_id.max(1))?;
        let txn = self.modem_qmi.txn_seq;
        self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
        let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_VOICE_END_CALL_REQ_V02);
        self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_VOICE_CLIENT_PORT, ep.node, ep.port, frame)
    }

    pub fn send_wms_raw_sms<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        pdu: &[u8],
    ) -> Result<(), IpcError> {
        let ep = self.lookup_service(QMI_WMS_SERVICE_ID).ok_or(IpcError::QrtrServiceOffline)?;
        if pdu.is_empty() || pdu.len() > 240 {
            return Err(IpcError::InvalidFrame);
        }
        let mut raw_msg = [0u8; 244];
        raw_msg[0] = 0x06; // WMS_MESSAGE_FORMAT_GW_PP (3GPP GSM/UMTS/LTE point-to-point)
        raw_msg[1..3].copy_from_slice(&(pdu.len() as u16).to_le_bytes());
        raw_msg[3..3 + pdu.len()].copy_from_slice(pdu);
        let mut w = QmiTlvWriter::new();
        w.push_tlv(0x01, &raw_msg[..3 + pdu.len()])?;
        let txn = self.modem_qmi.txn_seq;
        self.modem_qmi.txn_seq = self.modem_qmi.txn_seq.wrapping_add(1).max(1);
        let frame = w.finish(QMI_FLAG_REQUEST, txn, QMI_WMS_RAW_SEND_REQ_V01);
        self.send_qrtr_packet(bus, glink, pipe, QRTR_TYPE_DATA as u8, QRTR_WMS_CLIENT_PORT, ep.node, ep.port, frame)
    }
}

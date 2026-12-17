    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    struct MockSmemBus {
        mem: Vec<u8>,
        hwlock: u32,
        glink_bells: u32,
        smp2p_bells: u32,
    }

    impl MockSmemBus {
        fn new_with_modem_part(part_off: usize, part_size: usize) -> Self {
            let mut mem = vec![0u8; 256 * 1024];
            // Global SMEM initialized = 1
            mem[SMEM_GLOBAL_HDR_INITIALIZED_OFF..SMEM_GLOBAL_HDR_INITIALIZED_OFF + 4]
                .copy_from_slice(&1u32.to_le_bytes());
            // TOC at last 4 KB
            let toc_off = mem.len() - 0x1000;
            mem[toc_off..toc_off + 4].copy_from_slice(&SMEM_TOC_MAGIC.to_le_bytes());
            mem[toc_off + 4..toc_off + 8].copy_from_slice(&1u32.to_le_bytes());
            mem[toc_off + 8..toc_off + 12].copy_from_slice(&1u32.to_le_bytes());
            let e = toc_off + 32;
            mem[e..e + 4].copy_from_slice(&(part_off as u32).to_le_bytes());
            mem[e + 4..e + 8].copy_from_slice(&(part_size as u32).to_le_bytes());
            mem[e + 12..e + 14].copy_from_slice(&SMEM_HOST_APPS.to_le_bytes());
            mem[e + 14..e + 16].copy_from_slice(&SMEM_HOST_MODEM.to_le_bytes());
            // Partition "$PRT" header
            mem[part_off..part_off + 4].copy_from_slice(&SMEM_PART_MAGIC.to_le_bytes());
            mem[part_off + 4..part_off + 6].copy_from_slice(&SMEM_HOST_APPS.to_le_bytes());
            mem[part_off + 6..part_off + 8].copy_from_slice(&SMEM_HOST_MODEM.to_le_bytes());
            mem[part_off + 8..part_off + 12].copy_from_slice(&(part_size as u32).to_le_bytes());
            mem[part_off + 12..part_off + 16].copy_from_slice(&(SMEM_PART_HDR_SIZE as u32).to_le_bytes());
            mem[part_off + 16..part_off + 20].copy_from_slice(&(part_size as u32).to_le_bytes());

            Self {
                mem,
                hwlock: 0,
                glink_bells: 0,
                smp2p_bells: 0,
            }
        }
    }

    impl SmemHwBus for MockSmemBus {
        fn smem_len(&self) -> usize {
            self.mem.len()
        }
        fn read_u32(&self, offset: usize) -> Result<u32, IpcError> {
            let s = self.mem.get(offset..offset + 4).ok_or(IpcError::InvalidFrame)?;
            Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        }
        fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), IpcError> {
            let s = self.mem.get_mut(offset..offset + 4).ok_or(IpcError::InvalidFrame)?;
            s.copy_from_slice(&val.to_le_bytes());
            Ok(())
        }
        fn read_bytes(&self, offset: usize, dst: &mut [u8]) -> Result<(), IpcError> {
            let s = self.mem.get(offset..offset + dst.len()).ok_or(IpcError::InvalidFrame)?;
            dst.copy_from_slice(s);
            Ok(())
        }
        fn write_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), IpcError> {
            let s = self.mem.get_mut(offset..offset + src.len()).ok_or(IpcError::InvalidFrame)?;
            s.copy_from_slice(src);
            Ok(())
        }
        fn acquire_hwlock(&mut self) -> Result<(), IpcError> {
            if self.hwlock != 0 {
                return Err(IpcError::HwLockBusy);
            }
            self.hwlock = 1;
            Ok(())
        }
        fn release_hwlock(&mut self) {
            self.hwlock = 0;
        }
        fn ring_glink_doorbell(&mut self) -> Result<(), IpcError> {
            self.glink_bells += 1;
            Ok(())
        }
        fn ring_smp2p_doorbell(&mut self) -> Result<(), IpcError> {
            self.smp2p_bells += 1;
            Ok(())
        }
        fn dmb_read(&self) {}
        fn dmb_write(&self) {}
    }

    #[test]
    fn smem_toc_48b_stride_and_runtime_detection() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let (st, toc, _) = detect_modem_runtime_state(&bus);
        assert_eq!(st, ModemRuntimeState::ModemOffline);
        assert!(toc.valid && toc.modem_partition_found);
        assert_eq!(toc.modem_part_offset, 0x4000);

        // Allocate SMP2P item with slave_state=0 (modem allocated item, still booting) -> PendingSubsystemStart
        let sp = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_SMP2P_MODEM_TO_APPS, 340).unwrap();
        bus.write_u32(sp.offset, SMP2P_MAGIC).unwrap();
        bus.write_u32(sp.offset + 12, 16u32 | (1u32 << 16)).unwrap(); // total=16, valid=1
        bus.write_bytes(sp.offset + 20, b"slave-kernel\0\0\0\0").unwrap();
        bus.write_u32(sp.offset + 36, 0x0).unwrap();
        let (st_starting, _, _) = detect_modem_runtime_state(&bus);
        assert_eq!(st_starting, ModemRuntimeState::PendingSubsystemStart);

        // Simulate Modem writing SMP2P `slave-kernel` bit 1 (ready) -> ModemOnline without touching reset
        bus.write_u32(sp.offset + 36, 0x2).unwrap();

        let (st2, _, smp) = detect_modem_runtime_state(&bus);
        assert_eq!(st2, ModemRuntimeState::ModemOnline);
        assert!(smp.is_slave_ready());
        assert!(!smp.is_slave_fatal());

        // Simulate Modem fatal error bit 0
        bus.write_u32(sp.offset + 36, 0x1).unwrap();
        let (st3, _, smp3) = detect_modem_runtime_state(&bus);
        assert_eq!(st3, ModemRuntimeState::ModemCrashed(0x1));
        assert!(smp3.is_slave_fatal());
    }

    #[test]
    fn glink_smem_ring_wraparound_and_handshake_loopback() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut apps_pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 256).unwrap();
        // Modem allocates RX FIFO (`SMEM_ITEM_GLINK_RX_FIFO`)
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 256).unwrap();
        apps_pipe.resolve_rx_fifo(&bus).unwrap();

        let desc_off = apps_pipe.desc_off;
        // Perform 256-byte wrap-around by pushing dummy tail=head near end of ring (offset 232)
        bus.write_u32(desc_off, 232).unwrap();
        bus.write_u32(desc_off + 4, 232).unwrap();
        bus.write_u32(desc_off + 8, 232).unwrap();
        bus.write_u32(desc_off + 12, 232).unwrap();

        let mut client = GlinkNativeClient::new();
        client.step_handshake(&mut bus, &mut apps_pipe).unwrap(); // sends VERSION wrapping 232 -> 240
        assert_eq!(bus.read_u32(desc_off + 4).unwrap(), 240);

        // Now send a longer chunk (OPEN "IPCRTR\0" = 16B) across ring end 240..256 -> wraps cleanly!
        // First simulate modem sending VERSION_ACK + VERSION + OPEN + RX_INTENT into apps' RX FIFO
        let rx_off = rx_span.offset;
        let write_modem_rx = |b: &mut MockSmemBus, bytes: &[u8]| {
            let aligned = align8(bytes.len());
            let head = b.read_u32(desc_off + 12).unwrap() as usize;
            let first = bytes.len().min(256 - head);
            b.write_bytes(rx_off + head, &bytes[..first]).unwrap();
            if first < bytes.len() {
                b.write_bytes(rx_off, &bytes[first..]).unwrap();
            }
            let new_head = (head + aligned) % 256;
            b.write_u32(desc_off + 12, new_head as u32).unwrap();
        };

        // 1. VERSION_ACK(1) + VERSION(1) + OPEN("IPCRTR\0", rcid=7)
        let mut m1 = [0u8; 8];
        m1[0..2].copy_from_slice(&GLINK_CMD_VERSION_ACK.to_le_bytes());
        m1[2..4].copy_from_slice(&1u16.to_le_bytes());
        write_modem_rx(&mut bus, &m1);

        let mut m2 = [0u8; 8];
        m2[0..2].copy_from_slice(&GLINK_CMD_VERSION.to_le_bytes());
        m2[2..4].copy_from_slice(&1u16.to_le_bytes());
        write_modem_rx(&mut bus, &m2);

        let mut m3 = [0u8; 16];
        m3[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        m3[2..4].copy_from_slice(&7u16.to_le_bytes());
        m3[4..8].copy_from_slice(&7u32.to_le_bytes());
        m3[8..15].copy_from_slice(b"IPCRTR\0");
        write_modem_rx(&mut bus, &m3); // wraps across 256!

        client.poll_rx(&mut bus, &mut apps_pipe, 8, |_| {}).unwrap();
        assert!(client.version_negotiated && client.remote_open);
        client.step_handshake(&mut bus, &mut apps_pipe).unwrap(); // sends OPEN

        // Modem ACKs OPEN and gives remote RX_INTENT id=42 size=128
        let mut m4 = [0u8; 8];
        m4[0..2].copy_from_slice(&GLINK_CMD_OPEN_ACK.to_le_bytes());
        m4[2..4].copy_from_slice(&client.lcid.to_le_bytes());
        write_modem_rx(&mut bus, &m4);

        let mut m5 = [0u8; 16];
        m5[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        m5[2..4].copy_from_slice(&7u16.to_le_bytes());
        m5[4..8].copy_from_slice(&1u32.to_le_bytes());
        m5[8..12].copy_from_slice(&128u32.to_le_bytes());
        m5[12..16].copy_from_slice(&42u32.to_le_bytes());
        write_modem_rx(&mut bus, &m5);

        client.poll_rx(&mut bus, &mut apps_pipe, 8, |_| {}).unwrap();
        assert!(client.is_channel_open());
        client.step_handshake(&mut bus, &mut apps_pipe).unwrap(); // advertises local RX intents
        assert!(client.intents_advertised);

        // Now apps sends TX_DATA, and modem sends TX_DATA -> delivered via on_payload!
        client.send_data(&mut bus, &mut apps_pipe, b"QMI_PING").unwrap();
        assert_eq!(client.tx_frames, 1);

        let mut m6 = [0u8; 24];
        m6[0..2].copy_from_slice(&GLINK_CMD_TX_DATA.to_le_bytes());
        m6[2..4].copy_from_slice(&7u16.to_le_bytes());
        m6[4..8].copy_from_slice(&1u32.to_le_bytes());
        m6[8..12].copy_from_slice(&8u32.to_le_bytes());
        m6[12..16].copy_from_slice(&0u32.to_le_bytes());
        m6[16..24].copy_from_slice(b"QMI_PONG");
        write_modem_rx(&mut bus, &m6);

        let mut got = [0u8; 16];
        let mut got_len = 0usize;
        client.poll_rx(&mut bus, &mut apps_pipe, 8, |p| {
            got[..p.len()].copy_from_slice(p);
            got_len = p.len();
        }).unwrap();
        assert_eq!(&got[..got_len], b"QMI_PONG");

        // Bounds check: corrupted out-of-range RX head fails closed
        bus.write_u32(apps_pipe.desc_off + 12, 999).unwrap();
        assert_eq!(apps_pipe.rx_avail(&bus), Err(IpcError::InvalidFrame));
    }

    #[test]
    fn smem_toc_and_qrtr_wlfw_discovery_flow() {
        let blank = [0u8; 4096];
        assert_eq!(parse_smem_toc(&blank), Err(IpcError::InvalidSmemHeader));

        let mut toc = [0u8; 4096];
        toc[0..4].copy_from_slice(&SMEM_TOC_MAGIC.to_le_bytes());
        toc[8..12].copy_from_slice(&1u32.to_le_bytes());
        toc[32..36].copy_from_slice(&0x1000u32.to_le_bytes());
        toc[36..40].copy_from_slice(&0x4_0000u32.to_le_bytes());
        toc[44..46].copy_from_slice(&SMEM_HOST_APPS.to_le_bytes());
        toc[46..48].copy_from_slice(&SMEM_HOST_MODEM.to_le_bytes());

        let parsed = parse_smem_toc(&toc).expect("valid toc");
        assert!(parsed.valid && parsed.modem_partition_found);
        assert_eq!(parsed.modem_part_offset, 0x1000);

        let mut state = ModemWlanIpcState::unprobed();
        state.smem = parsed;
        state.stage = ModemWlanStage::ModemOnlineWaitingGlink;

        let mut pkt = [0u8; 56];
        let h = QrtrPacketHeader {
            version: 1,
            pkt_type: QRTR_TYPE_NEW_SERVER as u8,
            src_node: 1,
            src_port: QRTR_PORT_CTRL,
            size: 20,
            dst_node: 0,
            dst_port: QRTR_PORT_CTRL,
        };
        h.encode(&mut pkt).unwrap();
        pkt[32..36].copy_from_slice(&QRTR_TYPE_NEW_SERVER.to_le_bytes());
        pkt[36..40].copy_from_slice(&QMI_WLFW_SERVICE_ID.to_le_bytes());
        pkt[40..44].copy_from_slice(&1u32.to_le_bytes());
        pkt[44..48].copy_from_slice(&1u32.to_le_bytes());
        pkt[48..52].copy_from_slice(&0x1002u32.to_le_bytes());

        state.observe_qrtr_ctrl_packet(&pkt).expect("wlfw server");
        assert_eq!(state.stage, ModemWlanStage::QmiWlfwServerOnline);
        assert!(state.wlfw_endpoint.online && state.wlfw_endpoint.port == 0x1002);
    }

    #[test]
    fn qrtr_and_qmi_wlfw_full_lifecycle_over_glink_smem_loopback() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 4096).unwrap();
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 4096).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        let desc_off = pipe.desc_off;
        let rx_off = rx_span.offset;
        let rx_len = rx_span.size;
        let write_modem_rx = |b: &mut MockSmemBus, bytes: &[u8]| {
            let aligned = align8(bytes.len());
            let head = b.read_u32(desc_off + 12).unwrap() as usize;
            let first = bytes.len().min(rx_len - head);
            b.write_bytes(rx_off + head, &bytes[..first]).unwrap();
            if first < bytes.len() {
                b.write_bytes(rx_off, &bytes[first..]).unwrap();
            }
            b.write_u32(desc_off + 12, ((head + aligned) % rx_len) as u32).unwrap();
        };
        let write_modem_glink_data = |b: &mut MockSmemBus, payload: &[u8]| {
            let mut f = [0u8; 16 + GLINK_MAX_FRAME_BYTES];
            f[0..2].copy_from_slice(&GLINK_CMD_TX_DATA.to_le_bytes());
            f[2..4].copy_from_slice(&9u16.to_le_bytes());
            f[4..8].copy_from_slice(&1u32.to_le_bytes());
            f[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            f[12..16].copy_from_slice(&0u32.to_le_bytes());
            f[16..16 + payload.len()].copy_from_slice(payload);
            write_modem_rx(b, &f[..16 + payload.len()]);
        };
        let build_qrtr_data = |src_port: u32, dst_port: u32, qmi: &[u8]| -> Vec<u8> {
            let mut pkt = vec![0u8; 32 + qmi.len()];
            QrtrPacketHeader {
                version: 1,
                pkt_type: QRTR_TYPE_DATA as u8,
                src_node: QRTR_MODEM_NODE_ID,
                src_port,
                size: qmi.len() as u32,
                dst_node: QRTR_LOCAL_NODE_ID,
                dst_port,
            }
            .encode(&mut pkt)
            .unwrap();
            pkt[32..].copy_from_slice(qmi);
            pkt
        };

        let mut glink = GlinkNativeClient::new();
        let mut qrtr = QrtrRouterClient::new(0x9750_0000, 0x0018_0000);
        let mut ipc = ModemWlanIpcState::unprobed();
        ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;

        // Open GLINK IPCRTR
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        let mut gmsg = [0u8; 32];
        gmsg[0..2].copy_from_slice(&GLINK_CMD_VERSION_ACK.to_le_bytes());
        gmsg[2..4].copy_from_slice(&1u16.to_le_bytes());
        write_modem_rx(&mut bus, &gmsg[..8]);
        gmsg[0..2].copy_from_slice(&GLINK_CMD_VERSION.to_le_bytes());
        write_modem_rx(&mut bus, &gmsg[..8]);
        gmsg[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        gmsg[2..4].copy_from_slice(&9u16.to_le_bytes());
        gmsg[4..8].copy_from_slice(&7u32.to_le_bytes());
        gmsg[8..15].copy_from_slice(b"IPCRTR\0");
        write_modem_rx(&mut bus, &gmsg[..16]);
        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap(); // OPEN

        gmsg = [0u8; 32];
        gmsg[0..2].copy_from_slice(&GLINK_CMD_OPEN_ACK.to_le_bytes());
        gmsg[2..4].copy_from_slice(&glink.lcid.to_le_bytes());
        write_modem_rx(&mut bus, &gmsg[..8]);
        gmsg[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        gmsg[2..4].copy_from_slice(&9u16.to_le_bytes());
        gmsg[4..8].copy_from_slice(&1u32.to_le_bytes());
        gmsg[8..12].copy_from_slice(&1024u32.to_le_bytes());
        gmsg[12..16].copy_from_slice(&10u32.to_le_bytes());
        write_modem_rx(&mut bus, &gmsg[..16]);
        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();
        assert!(glink.is_channel_open());

        // Replenish plenty of remote RX intents for multi-step QRTR+WLFW requests
        let mut intents = [0u8; 8 + 12 * 8];
        intents[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        intents[2..4].copy_from_slice(&9u16.to_le_bytes());
        intents[4..8].copy_from_slice(&12u32.to_le_bytes());
        for i in 0..12 {
            let o = 8 + i * 8;
            intents[o..o + 4].copy_from_slice(&1024u32.to_le_bytes());
            intents[o + 4..o + 8].copy_from_slice(&((20 + i) as u32).to_le_bytes());
        }
        write_modem_rx(&mut bus, &intents);
        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();

        // Send QRTR HELLO + NEW_LOOKUP
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();

        // Modem announces SERVREG + WLFW services
        let mut ns = [0u8; 52];
        QrtrPacketHeader {
            version: 1,
            pkt_type: QRTR_TYPE_NEW_SERVER as u8,
            src_node: QRTR_MODEM_NODE_ID,
            src_port: QRTR_PORT_CTRL,
            size: 20,
            dst_node: 0,
            dst_port: QRTR_PORT_CTRL,
        }
        .encode(&mut ns)
        .unwrap();
        ns[32..36].copy_from_slice(&QRTR_TYPE_NEW_SERVER.to_le_bytes());
        ns[36..40].copy_from_slice(&QMI_SERVREG_SERVICE_ID.to_le_bytes());
        ns[40..44].copy_from_slice(&1u32.to_le_bytes());
        ns[44..48].copy_from_slice(&QRTR_MODEM_NODE_ID.to_le_bytes());
        ns[48..52].copy_from_slice(&0x1001u32.to_le_bytes());
        write_modem_glink_data(&mut bus, &ns);

        ns[36..40].copy_from_slice(&QMI_WLFW_SERVICE_ID.to_le_bytes());
        ns[48..52].copy_from_slice(&0x1002u32.to_le_bytes());
        write_modem_glink_data(&mut bus, &ns);

        let mut qrtr_copy = qrtr.clone();
        let mut ipc_copy = ipc;
        glink
            .poll_rx(&mut bus, &mut pipe, 8, |p| {
                let _ = qrtr_copy.ingest_packet(p, &mut ipc_copy);
            })
            .unwrap();
        qrtr = qrtr_copy;
        ipc = ipc_copy;
        assert!(ipc.wlfw_endpoint.online && qrtr.servreg_endpoint.online);

        // Drive IND_REGISTER -> CAP -> MSA_INFO -> MSA_READY -> FW_READY_IND -> WLAN_CFG -> WLAN_MODE
        // Step 1: IND_REGISTER_REQ
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::IndRegisterSent);
        let mut resp = QmiTlvWriter::new();
        resp.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_r = resp.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_IND_REGISTER_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_r));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::IndRegistered);

        // Step 2: CAP_REQ -> CAP_RESP(chip_id=0x302, board_id=0x11)
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        let mut cap_r = QmiTlvWriter::new();
        cap_r.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        cap_r.push_tlv(0x10, &[0x02, 0x03, 0, 0, 0x10, 0, 0, 0]).unwrap();
        cap_r.push_u32(0x11, 0x11).unwrap();
        let raw_c = cap_r.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_CAP_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_c));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert!(qrtr.wlfw.caps.valid && qrtr.wlfw.caps.chip_id == 0x302 && qrtr.wlfw.caps.board_id == 0x11);

        // Step 3: MSA_INFO
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        let mut mr = QmiTlvWriter::new();
        mr.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_m = mr.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_MSA_INFO_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_m));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::MsaInfoAcked);

        // Step 4: MSA_READY
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        let mut mrr = QmiTlvWriter::new();
        mrr.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_mr = mrr.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_MSA_READY_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_mr));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::WaitingFwReadyInd);

        // Cannot send WLAN_CFG before FW_READY_IND!
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::WaitingFwReadyInd);

        // Step 5: Firmware sends FW_READY_IND -> WLAN_CFG -> WLAN_MODE(MISSION)
        let mut fwi = QmiTlvWriter::new();
        let raw_fwi = fwi.finish(QMI_FLAG_INDICATION, 0, QMI_WLFW_FW_READY_IND_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_fwi));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert!(qrtr.wlfw.fw_ready_ind_received);

        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::WlanCfgSent);
        let mut wcr = QmiTlvWriter::new();
        wcr.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_wcr = wcr.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_WLAN_CFG_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_wcr));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::WlanCfgAcked);

        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert_eq!(qrtr.wlfw.stage, WlfwClientStage::WlanModeSent);
        let mut wmr = QmiTlvWriter::new();
        wmr.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_wmr = wmr.finish(QMI_FLAG_RESPONSE, qrtr.wlfw.pending_txn_id, QMI_WLFW_WLAN_MODE_REQ_V01).to_vec();
        write_modem_glink_data(&mut bus, &build_qrtr_data(0x1002, QRTR_WLFW_CLIENT_PORT, &raw_wmr));
        glink.poll_rx(&mut bus, &mut pipe, 8, |p| { let _ = qrtr.ingest_packet(p, &mut ipc); }).unwrap();
        assert!(qrtr.wlfw.stage.is_ready());

        // Verify fail-closed QMI error TLV handling
        let mut err_client = QmiWlfwClient::new(0x9750_0000, 0x0018_0000);
        let _ = err_client.build_ind_register_req().unwrap();
        let mut er = QmiTlvWriter::new();
        er.push_tlv(0x02, &[1, 0, 0x30, 0]).unwrap(); // result=FAILURE(1), err=0x30
        let raw_er = er.finish(QMI_FLAG_RESPONSE, err_client.pending_txn_id, QMI_WLFW_IND_REGISTER_REQ_V01);
        assert_eq!(err_client.handle_qmi_rx(raw_er), Err(IpcError::QmiDecodeFailed));
        assert_eq!(err_client.stage, WlfwClientStage::Error(0x30));
    }

    struct MockPilBackend {
        region: Vec<u8>,
        pas_supported: bool,
        fail_auth: bool,
        init_calls: u32,
        mem_setup_calls: u32,
        auth_reset_calls: u32,
        shutdown_calls: u32,
    }

    impl MockPilBackend {
        fn new(size: usize, pas_supported: bool) -> Self {
            Self {
                region: vec![0u8; size],
                pas_supported,
                fail_auth: false,
                init_calls: 0,
                mem_setup_calls: 0,
                auth_reset_calls: 0,
                shutdown_calls: 0,
            }
        }
    }

    impl ModemPilBackend for MockPilBackend {
        fn region_size(&self) -> usize {
            self.region.len()
        }
        fn query_pas_supported(&self, _pas_id: u64) -> bool {
            self.pas_supported
        }
        fn stage_mdt_and_get_phys(&mut self, _mdt_bytes: &[u8]) -> Result<u64, IpcError> {
            Ok(0x4100_0000)
        }
        fn pas_init_image(&mut self, _pas_id: u64, _metadata_phys: u64) -> Result<(), IpcError> {
            self.init_calls += 1;
            Ok(())
        }
        fn pas_mem_setup(&mut self, _pas_id: u64, _phys_base: u64, _size: u64) -> Result<(), IpcError> {
            self.mem_setup_calls += 1;
            Ok(())
        }
        fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError> {
            let s = self.region.get_mut(rel_off..rel_off + data.len()).ok_or(IpcError::MsaBoundsInvalid)?;
            s.copy_from_slice(data);
            Ok(())
        }
        fn zero_segment_tail(&mut self, rel_off: usize, len: usize) -> Result<(), IpcError> {
            let s = self.region.get_mut(rel_off..rel_off + len).ok_or(IpcError::MsaBoundsInvalid)?;
            s.fill(0);
            Ok(())
        }
        fn flush_segment_range(&self, _rel_off: usize, _len: usize) {}
        fn pas_auth_and_reset(&mut self, _pas_id: u64) -> Result<(), IpcError> {
            self.auth_reset_calls += 1;
            if self.fail_auth {
                return Err(IpcError::TzSmcDenied(-22));
            }
            Ok(())
        }
        fn pas_shutdown_on_failure(&mut self, _pas_id: u64) {
            self.shutdown_calls += 1;
        }
    }

    #[test]
    fn pil_skips_reload_if_modem_online_and_validates_bounds_when_offline() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mdt = [0xAAu8; 64];
        let seg_payload = [0x5Au8; 32];
        let good_segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32), // HASH present
            (1u16, 1u32, 0x8B00_1000u32, 32u32, 64u32, 0x0000_0007u32),  // LOAD 32B file + 32B bss
        ];

        // 1. Offline modem triggers TZ PAS init -> mem_setup -> segment copy -> auth_and_reset
        let mut pil = MockPilBackend::new(0x1_0000, true);
        let action = execute_modem_pil_boot_if_offline(&bus, &mut pil, &mdt, &good_segs, |idx, _fsz, cb| {
            assert_eq!(idx, 1);
            cb(0, &seg_payload)?;
            Ok(seg_payload.len())
        })
        .unwrap();
        assert_eq!(action, ModemBootAction::BootedViaTzPas { segments_loaded: 1, bytes_loaded: 32 });
        assert_eq!((pil.init_calls, pil.mem_setup_calls, pil.auth_reset_calls, pil.shutdown_calls), (1, 1, 1, 0));
        assert_eq!(&pil.region[0x1000..0x1020], &seg_payload);
        assert_eq!(&pil.region[0x1020..0x1040], &[0u8; 32]);

        // 2a. Out-of-bounds segment fails closed BEFORE issuing any TZ PAS SMCs!
        let bad_segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32),
            (1u16, 1u32, 0x8B02_0000u32, 32u32, 64u32, 0x0000_0007u32),
        ];
        let mut pil_bad = MockPilBackend::new(0x1_0000, true);
        let err = execute_modem_pil_boot_if_offline(&bus, &mut pil_bad, &mdt, &bad_segs, |_, _, _| Ok(0));
        assert_eq!(err, Err(IpcError::MsaBoundsInvalid));
        assert_eq!((pil_bad.init_calls, pil_bad.auth_reset_calls), (0, 0));

        // 2b. Stripped unsigned ELF without HASH segment fails closed BEFORE TZ SMCs
        let no_hash = [(1u16, 1u32, 0x8B00_1000u32, 32u32, 64u32, 0x0000_0007u32)];
        let mut pil_nh = MockPilBackend::new(0x1_0000, true);
        assert_eq!(
            execute_modem_pil_boot_if_offline(&bus, &mut pil_nh, &mdt, &no_hash, |_, _, _| Ok(0)),
            Err(IpcError::FirmwareLoadFailed)
        );
        assert_eq!(pil_nh.init_calls, 0);

        // 2c. Overlapping PT_LOAD segments fail closed BEFORE TZ SMCs
        let overlap_segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32),
            (1u16, 1u32, 0x8B00_1000u32, 32u32, 0x2000u32, 0x0000_0007u32),
            (2u16, 1u32, 0x8B00_2000u32, 32u32, 0x1000u32, 0x0000_0007u32),
        ];
        let mut pil_ov = MockPilBackend::new(0x1_0000, true);
        assert_eq!(
            execute_modem_pil_boot_if_offline(&bus, &mut pil_ov, &mdt, &overlap_segs, |_, _, _| Ok(0)),
            Err(IpcError::MsaBoundsInvalid)
        );
        assert_eq!(pil_ov.init_calls, 0);

        // 2d. PAS AUTH_AND_RESET failure triggers automatic PAS shutdown cleanup
        let mut pil_fail = MockPilBackend::new(0x1_0000, true);
        pil_fail.fail_auth = true;
        let auth_err = execute_modem_pil_boot_if_offline(&bus, &mut pil_fail, &mdt, &good_segs, |_, _, cb| {
            cb(0, &seg_payload)?;
            Ok(seg_payload.len())
        });
        assert_eq!(auth_err, Err(IpcError::TzSmcDenied(-22)));
        assert_eq!(pil_fail.shutdown_calls, 1);

        // 3a. When SMEM/SMP2P indicates PendingSubsystemStart (still booting), PIL defers without reset!
        let sp = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_SMP2P_MODEM_TO_APPS, 340).unwrap();
        bus.write_u32(sp.offset, SMP2P_MAGIC).unwrap();
        bus.write_u32(sp.offset + 12, 16u32 | (1u32 << 16)).unwrap();
        bus.write_bytes(sp.offset + 20, b"slave-kernel\0\0\0\0").unwrap();
        bus.write_u32(sp.offset + 36, 0x0).unwrap();

        let mut pil_starting = MockPilBackend::new(0x1_0000, true);
        let deferred = execute_modem_pil_boot_if_offline(&bus, &mut pil_starting, &mdt, &good_segs, |_, _, _| Ok(0)).unwrap();
        assert_eq!(deferred, ModemBootAction::DeferredStillStarting);
        assert_eq!((pil_starting.init_calls, pil_starting.auth_reset_calls), (0, 0));

        // 3b. When SMEM/SMP2P already shows ModemOnline, PIL skips reset completely
        bus.write_u32(sp.offset + 36, 0x2).unwrap();

        let mut pil_online = MockPilBackend::new(0x1_0000, true);
        let skipped = execute_modem_pil_boot_if_offline(&bus, &mut pil_online, &mdt, &good_segs, |_, _, _| Ok(0)).unwrap();
        assert_eq!(skipped, ModemBootAction::SkippedAlreadyOnline);
        assert_eq!((pil_online.init_calls, pil_online.mem_setup_calls, pil_online.auth_reset_calls), (0, 0, 0));
    }

    #[test]
    fn smem_toc_overflow_overlap_and_truncated_rejected() {
        assert!(!validate_smem_item_bounds(0x1FFF00, 0x1000, HANOIP_SMEM_PHYS_SIZE));
        assert!(validate_smem_item_bounds(0x1000, 0x100, HANOIP_SMEM_PHYS_SIZE));
        assert!(!validate_smem_item_bounds(0x0, 0x0, HANOIP_SMEM_PHYS_SIZE));
        assert!(!validate_smem_item_bounds(usize::MAX - 2, 4, HANOIP_SMEM_PHYS_SIZE));

        // TOC with entry overflowing into last 4K TOC guard / outside SMEM
        let mut toc = [0u8; 4096];
        toc[0..4].copy_from_slice(&SMEM_TOC_MAGIC.to_le_bytes());
        toc[8..12].copy_from_slice(&1u32.to_le_bytes());
        toc[32..36].copy_from_slice(&0x1F_E000u32.to_le_bytes());
        toc[36..40].copy_from_slice(&0x4000u32.to_le_bytes());
        toc[44..46].copy_from_slice(&SMEM_HOST_APPS.to_le_bytes());
        toc[46..48].copy_from_slice(&SMEM_HOST_MODEM.to_le_bytes());
        assert_eq!(parse_smem_toc(&toc), Err(IpcError::SmemBoundsOverflow));

        // TOC with overlapping partition spans rejected
        toc[8..12].copy_from_slice(&2u32.to_le_bytes());
        toc[32..36].copy_from_slice(&0x4000u32.to_le_bytes());
        toc[36..40].copy_from_slice(&0x2000u32.to_le_bytes());
        let e2 = 32 + SMEM_PTABLE_ENTRY_STRIDE;
        toc[e2..e2 + 4].copy_from_slice(&0x5000u32.to_le_bytes());
        toc[e2 + 4..e2 + 8].copy_from_slice(&0x2000u32.to_le_bytes());
        assert_eq!(parse_smem_toc(&toc), Err(IpcError::SmemBoundsOverflow));

        // Truncated TOC header claiming more entries than page fits
        assert_eq!(parse_smem_toc(&toc[..48]), Err(IpcError::InvalidSmemHeader));
    }

    #[test]
    fn glink_tx_ring_full_fragmentation_version_mismatch_and_ssr_recovery() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 64).unwrap();
        let _rx = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 128).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        // Fill 64B TX FIFO until GlinkTxRingFull
        assert!(pipe.tx_write(&mut bus, &[0x11u8; 32]).is_ok());
        assert_eq!(pipe.tx_write(&mut bus, &[0x22u8; 40]), Err(IpcError::GlinkTxRingFull));

        // Recovery under hwlock restores empty TX FIFO availability
        pipe.recover_stale_pipes(&mut bus).unwrap();
        assert_eq!(pipe.tx_avail(&bus).unwrap(), 63);

        // Version 0 fails closed with GlinkVersionMismatch
        let rx_span = find_private_smem_item(&bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO).unwrap();
        bus.write_u32(pipe.desc_off + 8, 0).unwrap();
        bus.write_u32(pipe.desc_off + 12, 8).unwrap();
        let mut bad_ver = [0u8; 8];
        bad_ver[0..2].copy_from_slice(&GLINK_CMD_VERSION.to_le_bytes());
        bus.write_bytes(rx_span.offset, &bad_ver).unwrap();
        let mut glink = GlinkNativeClient::new();
        assert_eq!(glink.poll_rx(&mut bus, &mut pipe, 4, |_| {}), Err(IpcError::GlinkVersionMismatch));

        // Orphan TX_DATA_CONT without TX_DATA rejected fail-closed
        glink.version_negotiated = true;
        glink.local_open_ack = true;
        glink.remote_open = true;
        bus.write_u32(pipe.desc_off + 8, 0).unwrap();
        bus.write_u32(pipe.desc_off + 12, 24).unwrap();
        let mut cont = [0u8; 24];
        cont[0..2].copy_from_slice(&GLINK_CMD_TX_DATA_CONT.to_le_bytes());
        cont[4..8].copy_from_slice(&1u32.to_le_bytes());
        cont[8..12].copy_from_slice(&8u32.to_le_bytes());
        bus.write_bytes(rx_span.offset, &cont).unwrap();
        assert_eq!(glink.poll_rx(&mut bus, &mut pipe, 4, |_| {}), Err(IpcError::InvalidFrame));
    }

    #[test]
    fn qrtr_malformed_service_loss_and_qmi_txn_timeout_fault_injection() {
        // 1. Malformed QRTR packets rejected
        let mut short_hdr = [0u8; 32];
        short_hdr[0..4].copy_from_slice(&QRTR_PROTO_VER_1.to_le_bytes());
        short_hdr[4..8].copy_from_slice(&QRTR_TYPE_DATA.to_le_bytes());
        short_hdr[20..24].copy_from_slice(&64u32.to_le_bytes()); // declares 64B body when 0B remain
        short_hdr[12..16].copy_from_slice(&0x4001u32.to_le_bytes());
        short_hdr[28..32].copy_from_slice(&0x4002u32.to_le_bytes());
        assert_eq!(QrtrPacketHeader::decode_checked(&short_hdr), Err(IpcError::QrtrMalformedPacket));

        // Data packet with port 0 rejected
        let mut zero_port = [0u8; 36];
        zero_port[0..4].copy_from_slice(&QRTR_PROTO_VER_1.to_le_bytes());
        zero_port[4..8].copy_from_slice(&QRTR_TYPE_DATA.to_le_bytes());
        zero_port[20..24].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(QrtrPacketHeader::decode_checked(&zero_port), Err(IpcError::QrtrMalformedPacket));

        // 2. QRTR DEL_SERVER triggers QrtrServiceLost and resets WLFW endpoint
        let mut qrtr = QrtrRouterClient::new(HANOIP_WLAN_MSA_PHYS_BASE as u64, HANOIP_WLAN_MSA_SIZE as u32);
        let mut ipc = ModemWlanIpcState::unprobed();
        let mut del = [0u8; 52];
        QrtrPacketHeader {
            version: 1,
            pkt_type: QRTR_TYPE_NEW_SERVER as u8,
            src_node: 1,
            src_port: QRTR_PORT_CTRL,
            size: 20,
            dst_node: 0,
            dst_port: QRTR_PORT_CTRL,
        }
        .encode(&mut del)
        .unwrap();
        del[32..36].copy_from_slice(&QRTR_TYPE_NEW_SERVER.to_le_bytes());
        del[36..40].copy_from_slice(&QMI_WLFW_SERVICE_ID.to_le_bytes());
        del[40..44].copy_from_slice(&1u32.to_le_bytes());
        del[44..48].copy_from_slice(&1u32.to_le_bytes());
        del[48..52].copy_from_slice(&0x1002u32.to_le_bytes());
        qrtr.ingest_packet(&del, &mut ipc).unwrap();
        assert!(ipc.wlfw_endpoint.online && qrtr.lookup_service(QMI_WLFW_SERVICE_ID).is_some());

        QrtrPacketHeader {
            version: 1,
            pkt_type: QRTR_TYPE_DEL_SERVER as u8,
            src_node: 1,
            src_port: QRTR_PORT_CTRL,
            size: 20,
            dst_node: 0,
            dst_port: QRTR_PORT_CTRL,
        }
        .encode(&mut del)
        .unwrap();
        del[32..36].copy_from_slice(&QRTR_TYPE_DEL_SERVER.to_le_bytes());
        assert_eq!(qrtr.ingest_packet(&del, &mut ipc), Err(IpcError::QrtrServiceLost));
        assert!(!ipc.wlfw_endpoint.online);
        assert!(qrtr.lookup_service(QMI_WLFW_SERVICE_ID).is_none());

        // 3. QMI transaction mismatch returns QmiTxnMismatch & timeout exhausts retries cleanly
        let mut client = QmiWlfwClient::new(HANOIP_WLAN_MSA_PHYS_BASE as u64, HANOIP_WLAN_MSA_SIZE as u32);
        let _ = client.build_ind_register_req().unwrap();
        let wrong_txn = client.pending_txn_id.wrapping_add(1);
        let mut w = QmiTlvWriter::new();
        w.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw = w.finish(QMI_FLAG_RESPONSE, wrong_txn, QMI_WLFW_IND_REGISTER_REQ_V01);
        assert_eq!(client.handle_qmi_rx(raw), Err(IpcError::QmiTxnMismatch));

        // Exercise timeout & retry bound
        let mut retries_seen = 0u32;
        let mut timed_out = false;
        let max_polls = ((QmiWlfwClient::MAX_RETRIES as usize) + 2)
            * (QmiWlfwClient::RETRY_POLL_THRESHOLD as usize);
        for _ in 0..max_polls {
            match client.tick_poll_timeout() {
                Ok(true) => {
                    retries_seen += 1;
                    let _ = client.build_ind_register_req().unwrap();
                }
                Ok(false) => {}
                Err(IpcError::QmiTimeout) => {
                    timed_out = true;
                    break;
                }
                Err(_) => panic!("unexpected error"),
            }
        }
        assert!(timed_out && retries_seen == QmiWlfwClient::MAX_RETRIES as u32);

        // 4. Five-way modem ownership verdict + carveout disjointness
        assert!(!validate_modem_carveout_bounds(0x8600_0000, 0x10_0000)); // overlaps SMEM
        assert!(!validate_modem_carveout_bounds(0x9750_0000, 0x10_0000)); // overlaps WLAN MSA
        assert!(validate_modem_carveout_bounds(HANOIP_MODEM_REGION_PHYS_BASE as u64, HANOIP_MODEM_REGION_SIZE as u64));
        assert_eq!(resolve_modem_ownership(ModemRuntimeState::ModemOnline, false, true, true), ModemOwnership::AblPrebooted);
        assert_eq!(resolve_modem_ownership(ModemRuntimeState::PendingSubsystemStart, false, true, true), ModemOwnership::SubsystemStarting);
        assert_eq!(resolve_modem_ownership(ModemRuntimeState::ModemOffline, false, true, true), ModemOwnership::IndosPilRequired);
        assert_eq!(resolve_modem_ownership(ModemRuntimeState::ModemOnline, true, true, true), ModemOwnership::IndosPilStarted);
        assert_eq!(resolve_modem_ownership(ModemRuntimeState::SmemUnavailable, false, true, true), ModemOwnership::Indeterminate);
    }

    #[test]
    fn wcn3990_real_hw_wlfw_sequence_and_ce_tables() {
        let mut client = QmiWlfwClient::new(0x9750_0000, 0x0018_0000);
        client.use_real_hw_seq = true;

        // 1. IND_REGISTER encodes msa_ready_enable on TLV 0x13 and pin_connect_result on TLV 0x14
        let ind = client.build_ind_register_req().unwrap();
        let (_, r) = QmiTlvReader::from_qmi_packet(&ind.buf[..ind.len]).unwrap();
        assert_eq!(r.find(0x13).unwrap(), Some(&[1u8][..]));
        assert_eq!(r.find(0x14).unwrap(), Some(&[1u8][..]));

        let mut ok_resp = QmiTlvWriter::new();
        ok_resp.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let raw_ok = ok_resp.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_IND_REGISTER_REQ_V01).to_vec();
        client.handle_qmi_rx(&raw_ok).unwrap();
        assert_eq!(client.stage, WlfwClientStage::IndRegistered);

        // 2. HOST_CAP retries 8-bit on MALFORMED_MSG (1), then succeeds on NOT_SUPPORTED (94)
        let hc = client.build_host_cap_req().unwrap();
        assert_eq!(hc.len, QmiHeader::SIZE + 7); // 32-bit daemon_support TLV
        let mut mal_r = QmiTlvWriter::new();
        mal_r.push_tlv(0x02, &[1, 0, QMI_ERR_MALFORMED_MSG_V01 as u8, 0]).unwrap();
        let raw_mal = mal_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_HOST_CAP_REQ_V01).to_vec();
        client.handle_qmi_rx(&raw_mal).unwrap();
        assert!(client.host_cap_8bit && client.stage == WlfwClientStage::IndRegistered);

        let hc8 = client.build_host_cap_req().unwrap();
        assert_eq!(hc8.len, QmiHeader::SIZE + 4); // 8-bit daemon_support TLV
        let mut unsup_r = QmiTlvWriter::new();
        unsup_r.push_tlv(0x02, &[1, 0, QMI_ERR_NOT_SUPPORTED_V01 as u8, 0]).unwrap();
        let raw_unsup = unsup_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_HOST_CAP_REQ_V01).to_vec();
        client.handle_qmi_rx(&raw_unsup).unwrap();
        assert!(client.host_cap_done && client.stage == WlfwClientStage::HostCapDone);

        // 3. Indications MSA_READY_IND (0x002B) + PIN_CONNECT_RESULT_IND (0x002C) do not fail decode
        let mut ind_p = QmiTlvWriter::new();
        let pin_pkt = ind_p.finish(QMI_FLAG_INDICATION, 0, QMI_WLFW_PIN_CONNECT_RESULT_IND_V01).to_vec();
        client.handle_qmi_rx(&pin_pkt).unwrap();
        let mut ind_m = QmiTlvWriter::new();
        let msa_pkt = ind_m.finish(QMI_FLAG_INDICATION, 0, QMI_WLFW_MSA_READY_IND_V01).to_vec();
        client.handle_qmi_rx(&msa_pkt).unwrap();
        assert!(client.msa_ready_ind_received);

        // 4. BDF download sends file_id = 0 and accepts final-chunk CRC MALFORMED_MSG non-fatally
        client.caps.board_id = 0x25;
        client.stage = WlfwClientStage::CapReceived;
        let bdf = [0x5Au8; 64];
        let bdf_req = client.build_bdf_download_req(&bdf).unwrap();
        let (_, br) = QmiTlvReader::from_qmi_packet(&bdf_req.buf[..bdf_req.len]).unwrap();
        assert_eq!(br.find(0x10).unwrap(), Some(&0u32.to_le_bytes()[..]));
        let mut bdf_crc = QmiTlvWriter::new();
        bdf_crc.push_tlv(0x02, &[1, 0, QMI_ERR_MALFORMED_MSG_V01 as u8, 0]).unwrap();
        let raw_bdf_crc = bdf_crc.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_BDF_DOWNLOAD_REQ_V01).to_vec();
        client.handle_qmi_rx(&raw_bdf_crc).unwrap();
        assert_eq!(client.stage, WlfwClientStage::BdfDone);

        // 5. CAL_REPORT -> WLAN_CFG includes 12 CE configs, RSVD_CTRL IN -> CE2, shadow_reg TLV 0x13
        let cal = client.build_cal_report_req().unwrap();
        assert_eq!(&cal.buf[QmiHeader::SIZE..cal.len], &[0x01, 0x01, 0x00, 0x00]);
        let cfg = client.build_wlan_cfg_req().unwrap();
        let (_, cr) = QmiTlvReader::from_qmi_packet(&cfg.buf[..cfg.len]).unwrap();
        let tgt = cr.find(0x11).unwrap().unwrap();
        assert_eq!(tgt[0], 12);
        let svc = cr.find(0x12).unwrap().unwrap();
        assert_eq!(svc[0], 20);
        // Verify RSVD_CTRL (0x0001) IN (dir=1) maps to CE2
        let mut found_rsvd_in_ce2 = false;
        for i in 0..svc[0] as usize {
            let off = 1 + i * 12;
            let sid = le32(svc, off);
            let dir = le32(svc, off + 4);
            let ce = le32(svc, off + 8);
            if sid == 0x0001 && dir == 1 {
                assert_eq!(ce, 2);
                found_rsvd_in_ce2 = true;
            }
        }
        assert!(found_rsvd_in_ce2);
        let sh = cr.find(0x13).unwrap().unwrap();
        assert_eq!(sh[0], 12);
    }

    #[test]
    fn modem_pil_session_incremental_steps() {
        let bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mdt = [0xAAu8; 64];
        let seg_payload = [0x3Cu8; 32];
        let segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32),
            (1u16, 1u32, 0x8B00_1000u32, 32u32, 64u32, 0x0000_0007u32),
        ];
        let mut pil = MockPilBackend::new(0x1_0000, true);
        let mut sess = ModemPilSession::new(&segs);
        let mut ticks = 0u32;
        let final_action = loop {
            ticks += 1;
            assert!(ticks < 16);
            match sess
                .step(&bus, &mut pil, &mdt, |idx, start_off, range_len, _fsz, cb| {
                    assert_eq!(idx, 1);
                    cb(start_off, &seg_payload[start_off..start_off + range_len])?;
                    Ok(range_len)
                })
                .unwrap()
            {
                ModemPilStepResult::Continue { .. } => {}
                ModemPilStepResult::Completed(act) => break act,
            }
        };
        assert!(ticks >= 3 && sess.is_done());
        assert_eq!(final_action, ModemBootAction::BootedViaTzPas { segments_loaded: 1, bytes_loaded: 32 });
        assert_eq!((pil.init_calls, pil.mem_setup_calls, pil.auth_reset_calls), (1, 1, 1));
        assert_eq!(&pil.region[0x1000..0x1020], &seg_payload);
    }

    #[test]
    fn glink_8b_signals_reuse_size_preserve_qrtr_confirm_rx_and_pil_ipc_diag() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 4096).unwrap();
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 4096).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        let desc_off = pipe.desc_off;
        let rx_off = rx_span.offset;
        let write_rx = |b: &mut MockSmemBus, bytes: &[u8]| {
            let aligned = align8(bytes.len());
            let head = b.read_u32(desc_off + 12).unwrap() as usize;
            b.write_bytes(rx_off + head, bytes).unwrap();
            b.write_u32(desc_off + 12, ((head + aligned) % 4096) as u32).unwrap();
        };

        // 1. Back-to-back 8-byte GLINK_CMD_SIGNALS + GLINK_CMD_OPEN must not desync RX ring
        let mut client = GlinkNativeClient::new();
        client.version_negotiated = true;
        client.local_open = true;
        client.local_open_ack = true;
        client.rcid = 5;
        let mut open = [0u8; 16];
        open[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        open[2..4].copy_from_slice(&5u16.to_le_bytes());
        open[4..8].copy_from_slice(&7u32.to_le_bytes());
        open[8..15].copy_from_slice(b"IPCRTR\0");
        write_rx(&mut bus, &open);

        let mut sig = [0u8; 8];
        sig[0..2].copy_from_slice(&GLINK_CMD_SIGNALS.to_le_bytes());
        sig[2..4].copy_from_slice(&5u16.to_le_bytes());
        sig[4..8].copy_from_slice(&(GLINK_SIG_DTR | GLINK_SIG_CTS).to_le_bytes());
        write_rx(&mut bus, &sig);

        let mut intent_512 = [0u8; 16];
        intent_512[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        intent_512[2..4].copy_from_slice(&5u16.to_le_bytes());
        intent_512[4..8].copy_from_slice(&1u32.to_le_bytes());
        intent_512[8..12].copy_from_slice(&512u32.to_le_bytes());
        intent_512[12..16].copy_from_slice(&77u32.to_le_bytes());
        write_rx(&mut bus, &intent_512);

        client.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();
        assert_eq!(client.remote_signals, GLINK_SIG_DTR | GLINK_SIG_CTS);
        assert_eq!(pipe.rx_avail(&bus).unwrap(), 0);

        // Verify outgoing send_signals writes exactly 8 bytes
        let tx_head_before = bus.read_u32(desc_off + 4).unwrap();
        client.send_signals(&mut bus, &mut pipe, GLINK_SIG_DTR).unwrap();
        let tx_head_after = bus.read_u32(desc_off + 4).unwrap();
        assert_eq!(tx_head_after - tx_head_before, 8);

        // Consume 512B intent 77, then RX_DONE_W_REUSE must preserve size=512 (not overwrite with 2048!)
        let taken = client.take_remote_intent(200).unwrap();
        assert_eq!(taken, (77, 512));
        let mut reuse = [0u8; 8];
        reuse[0..2].copy_from_slice(&GLINK_CMD_RX_DONE_W_REUSE.to_le_bytes());
        reuse[2..4].copy_from_slice(&5u16.to_le_bytes());
        reuse[4..8].copy_from_slice(&77u32.to_le_bytes());
        write_rx(&mut bus, &reuse);
        client.poll_rx(&mut bus, &mut pipe, 4, |_| {}).unwrap();
        assert_eq!(client.take_remote_intent(200), Some((77, 512)));

        // Re-advertise a 256B intent and test QRTR confirm_rx -> RESUME_TX
        let mut intent_256 = [0u8; 16];
        intent_256[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        intent_256[2..4].copy_from_slice(&5u16.to_le_bytes());
        intent_256[4..8].copy_from_slice(&1u32.to_le_bytes());
        intent_256[8..12].copy_from_slice(&256u32.to_le_bytes());
        intent_256[12..16].copy_from_slice(&88u32.to_le_bytes());
        write_rx(&mut bus, &intent_256);
        client.poll_rx(&mut bus, &mut pipe, 4, |_| {}).unwrap();

        let mut qrtr = QrtrRouterClient::new(HANOIP_WLAN_MSA_PHYS_BASE as u64, HANOIP_WLAN_MSA_SIZE as u32);
        let mut ipc = ModemWlanIpcState::unprobed();
        let mut pkt = [0u8; 32];
        QrtrPacketHeader {
            version: 1,
            pkt_type: QRTR_TYPE_HELLO as u8,
            src_node: 1,
            src_port: QRTR_PORT_CTRL,
            size: 0,
            dst_node: 0,
            dst_port: QRTR_PORT_CTRL,
        }
        .encode(&mut pkt)
        .unwrap();
        pkt[16..20].copy_from_slice(&1u32.to_le_bytes()); // confirm_rx = 1
        qrtr.ingest_packet(&pkt, &mut ipc).unwrap();
        let flushed = qrtr.flush_confirm_rx(&mut bus, &mut client, &mut pipe).unwrap();
        assert_eq!(flushed, 1);
        assert_eq!(qrtr.resume_tx_sent, 1);

        // Verify PIL LoadSegments records RegionUnmapped err_code + seg_idx in LAST_PIL_IPC_ERR
        let mdt = [0xAAu8; 64];
        let segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32),
            (7u16, 1u32, 0x8B00_1000u32, 32u32, 64u32, 0x0000_0007u32),
        ];
        let mut pil = MockPilBackend::new(0x1_0000, true);
        let mut sess = ModemPilSession::new(&segs);
        sess.phase = PilSessPhase::LoadSegments;
        sess.min_paddr = 0x8B00_0000;
        let err = sess
            .step(&bus, &mut pil, &mdt, |_, _, _, _, cb| {
                cb(0, &[1, 2, 3, 4])?;
                Err(IpcError::RegionUnmapped)
            })
            .unwrap_err();
        assert_eq!(err, IpcError::RegionUnmapped);
        let diag = last_pil_ipc_diag();
        assert_eq!(diag >> 16, IpcError::RegionUnmapped.err_code() as u32);
        assert_eq!(diag & 0xFFFF, 7);
    }

    #[test]
    fn host_cap_repeated_malformed_msg_fails_closed() {
        let mut client = QmiWlfwClient::new(0x9750_0000, 0x0018_0000);
        client.use_real_hw_seq = true;
        client.stage = WlfwClientStage::IndRegistered;
        client.build_host_cap_req().unwrap();

        let mut mal_r = QmiTlvWriter::new();
        mal_r.push_tlv(0x02, &[1, 0, QMI_ERR_MALFORMED_MSG_V01 as u8, 0]).unwrap();
        let raw1 = mal_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_HOST_CAP_REQ_V01).to_vec();
        client.handle_qmi_rx(&raw1).unwrap();
        assert!(client.host_cap_8bit && client.stage == WlfwClientStage::IndRegistered);

        // Second attempt (8-bit fallback) must NOT silently advance on a second MALFORMED_MSG
        client.build_host_cap_req().unwrap();
        let raw2 = mal_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_HOST_CAP_REQ_V01).to_vec();
        assert_eq!(client.handle_qmi_rx(&raw2), Err(IpcError::QmiDecodeFailed));
        assert!(!client.host_cap_done);
        assert_eq!(client.stage, WlfwClientStage::Error(QMI_ERR_MALFORMED_MSG_V01));
    }

    #[test]
    fn qrtr_modem_dms_and_uim_telemetry_decode() {
        let mk = |src_port: u32, dst_port: u32, payload: &[u8]| {
            let mut f = vec![0u8; 32 + payload.len()];
            QrtrPacketHeader {
                version: 1,
                pkt_type: QRTR_TYPE_DATA as u8,
                src_node: QRTR_MODEM_NODE_ID,
                src_port,
                size: payload.len() as u32,
                dst_node: QRTR_LOCAL_NODE_ID,
                dst_port,
            }
            .encode(&mut f)
            .unwrap();
            f[32..].copy_from_slice(payload);
            f
        };
        let mut qrtr = QrtrRouterClient::new(HANOIP_WLAN_MSA_PHYS_BASE as u64, HANOIP_WLAN_MSA_SIZE as u32);
        let mut ipc = ModemWlanIpcState::unprobed();
        let mut w_dms = QmiTlvWriter::new();
        w_dms.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        w_dms.push_tlv(0x01, b"MPSS.AT.4.4.c6-00060").unwrap();
        let raw_dms = w_dms.finish(QMI_FLAG_RESPONSE, 1, QMI_DMS_GET_DEVICE_REV_ID_REQ_V01).to_vec();
        qrtr.ingest_packet(&mk(0x2002, QRTR_DMS_CLIENT_PORT, &raw_dms), &mut ipc).unwrap();
        assert!(qrtr.modem_qmi.dms_ok);
        assert_eq!(qrtr.modem_qmi.rev_str(), "MPSS.AT.4.4.c6-00060");

        let mut w_uim = QmiTlvWriter::new();
        w_uim.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        w_uim.push_tlv(0x10, &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 2, 1, 0, 0]).unwrap();
        let raw_uim = w_uim.finish(QMI_FLAG_RESPONSE, 2, QMI_UIM_GET_CARD_STATUS_REQ_V01).to_vec();
        qrtr.ingest_packet(&mk(0x200B, QRTR_UIM_CLIENT_PORT, &raw_uim), &mut ipc).unwrap();
        assert!(qrtr.modem_qmi.uim_ok);
        assert_eq!(qrtr.modem_qmi.sim_slots_present, 1);
    }

    #[test]
    fn glink_skips_pre_open_non_ipcrtr_channels_and_isolates_intents() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 1024).unwrap();
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 1024).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        let write_rx = |b: &mut MockSmemBus, off: usize, bytes: &[u8]| {
            b.write_bytes(rx_span.offset + off, bytes).unwrap();
            let aligned = align8(bytes.len());
            off + aligned
        };

        // 1. Modem opens DIAG (cid=7), sends 2 RX intents for cid=7, sends TX_DATA on cid=7 BEFORE IPCRTR opens
        let mut pos = 0usize;
        let mut f = [0u8; 24];
        f[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        f[2..4].copy_from_slice(&7u16.to_le_bytes());
        f[4..8].copy_from_slice(&5u32.to_le_bytes());
        f[8..13].copy_from_slice(b"DIAG\0");
        pos = write_rx(&mut bus, pos, &f[..16]);

        f.fill(0);
        f[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        f[2..4].copy_from_slice(&7u16.to_le_bytes());
        f[4..8].copy_from_slice(&1u32.to_le_bytes());
        f[8..12].copy_from_slice(&512u32.to_le_bytes());
        f[12..16].copy_from_slice(&701u32.to_le_bytes());
        pos = write_rx(&mut bus, pos, &f[..16]);

        f.fill(0);
        f[0..2].copy_from_slice(&GLINK_CMD_TX_DATA.to_le_bytes());
        f[2..4].copy_from_slice(&7u16.to_le_bytes());
        f[4..8].copy_from_slice(&1u32.to_le_bytes());
        f[8..12].copy_from_slice(&4u32.to_le_bytes());
        f[16..20].copy_from_slice(b"DIAG");
        pos = write_rx(&mut bus, pos, &f[..20]);

        // 2. Modem opens IPCRTR (cid=9) and advertises intent iid=901 (size=2048)
        f.fill(0);
        f[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        f[2..4].copy_from_slice(&9u16.to_le_bytes());
        f[4..8].copy_from_slice(&7u32.to_le_bytes());
        f[8..15].copy_from_slice(b"IPCRTR\0");
        pos = write_rx(&mut bus, pos, &f[..16]);

        f.fill(0);
        f[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        f[2..4].copy_from_slice(&9u16.to_le_bytes());
        f[4..8].copy_from_slice(&1u32.to_le_bytes());
        f[8..12].copy_from_slice(&2048u32.to_le_bytes());
        f[12..16].copy_from_slice(&901u32.to_le_bytes());
        pos = write_rx(&mut bus, pos, &f[..16]);

        bus.write_u32(pipe.desc_off + 8, 0).unwrap();
        bus.write_u32(pipe.desc_off + 12, pos as u32).unwrap();

        let mut glink = GlinkNativeClient::new();
        glink.version_negotiated = true;
        glink.local_open = true;
        glink.local_open_ack = true;
        let frames = glink.poll_rx(&mut bus, &mut pipe, 16, |_| {}).expect("non-blocking multi-channel rx");
        assert!(frames >= 4);
        assert!(glink.is_channel_open());
        assert_eq!(glink.rcid, 9);
        // Taking TX intent must select IPCRTR iid=901, NOT pre-open DIAG iid=701!
        assert_eq!(glink.take_remote_intent(64), Some((901, 2048)));
    }

    #[test]
    fn qmi_loc_position_report_decodes_ieee754_coordinates_pure_integer() {
        let lat_bits = 12.9716f64.to_bits();
        let lon_bits = (-77.5946f64).to_bits();
        let unc_bits = 12.0f32.to_bits();
        let alt_bits = 920.5f32.to_bits();

        let mut w = QmiTlvWriter::new();
        w.push_u32(0x01, 0).unwrap(); // SUCCESS
        w.push_u8(0x02, 1).unwrap();
        w.push_tlv(0x03, &lat_bits.to_le_bytes()).unwrap();
        w.push_tlv(0x04, &lon_bits.to_le_bytes()).unwrap();
        w.push_tlv(0x05, &unc_bits.to_le_bytes()).unwrap();
        w.push_tlv(0x07, &alt_bits.to_le_bytes()).unwrap();
        w.push_u64(0x16, 1_700_000_123_000).unwrap();
        let pkt = w.finish(QMI_FLAG_INDICATION, 1, QMI_LOC_EVENT_POSITION_REPORT_IND_V02);

        let mut cli = ModemTelemetryQmiClient::new();
        cli.handle_qmi_rx(QRTR_LOC_CLIENT_PORT, pkt).unwrap();
        assert!(cli.loc_fix.valid);
        assert!((cli.loc_fix.lat_e6 - 12_971_600).abs() <= 2);
        assert!((cli.loc_fix.lon_e6 - (-77_594_600)).abs() <= 2);
        assert_eq!(cli.loc_fix.hor_unc_m, 12);
        assert_eq!(cli.loc_fix.alt_m_tenths, 9205);
        assert_eq!(cli.loc_fix.timestamp_sec, 1_700_000_123);
    }

    #[test]
    fn qmi_nas_voice_and_wms_responses_decode_cleanly() {
        let mut cli = ModemTelemetryQmiClient::new();

        let mut w_nas = QmiTlvWriter::new();
        w_nas.push_u32(0x02, 0).unwrap();
        w_nas.push_tlv(0x01, &[1, 1, 1, 1, 0]).unwrap(); // Registered
        cli.handle_qmi_rx(QRTR_NAS_CLIENT_PORT, w_nas.finish(QMI_FLAG_RESPONSE, 2, QMI_NAS_GET_SERVING_SYSTEM_REQ_V01)).unwrap();
        assert!(cli.nas_ok);
        assert_eq!(cli.nas_reg_state, 1);

        let mut w_sig = QmiTlvWriter::new();
        w_sig.push_u32(0x02, 0).unwrap();
        w_sig.push_tlv(0x14, &[(-73i8) as u8, 0, 0, 0, 0, 0]).unwrap();
        cli.handle_qmi_rx(QRTR_NAS_CLIENT_PORT, w_sig.finish(QMI_FLAG_RESPONSE, 3, QMI_NAS_GET_SIGNAL_INFO_REQ_V01)).unwrap();
        assert_eq!(cli.nas_rssi_dbm, Some(-73));

        let mut w_v = QmiTlvWriter::new();
        w_v.push_u32(0x02, 0).unwrap();
        w_v.push_u8(0x10, 4).unwrap();
        cli.handle_qmi_rx(QRTR_VOICE_CLIENT_PORT, w_v.finish(QMI_FLAG_RESPONSE, 4, QMI_VOICE_DIAL_CALL_REQ_V02)).unwrap();
        assert_eq!(cli.voice_last_call_id, 4);

        let mut w_wms = QmiTlvWriter::new();
        w_wms.push_u32(0x02, 0).unwrap();
        w_wms.push_tlv(0x01, &42u16.to_le_bytes()).unwrap();
        cli.handle_qmi_rx(QRTR_WMS_CLIENT_PORT, w_wms.finish(QMI_FLAG_RESPONSE, 5, QMI_WMS_RAW_SEND_REQ_V01)).unwrap();
        assert_eq!(cli.wms_last_msg_id, 42);
    }

    #[test]
    fn qrtr_qmi_loc_voice_and_wms_tx_packets_verify_layout() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 4096).unwrap();
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 4096).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        let desc_off = pipe.desc_off;
        let rx_off = rx_span.offset;
        let mut glink = GlinkNativeClient::new();
        glink.version_negotiated = true;
        glink.local_open = true;
        glink.local_open_ack = true;
        glink.rcid = 9;

        // Provide open + RX intents on IPCRTR cid=9
        let mut pos = 0usize;
        let mut open = [0u8; 16];
        open[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        open[2..4].copy_from_slice(&9u16.to_le_bytes());
        open[4..8].copy_from_slice(&7u32.to_le_bytes());
        open[8..15].copy_from_slice(b"IPCRTR\0");
        bus.write_bytes(rx_off + pos, &open).unwrap();
        pos += 16;

        let mut intents = [0u8; 8 + 4 * 8];
        intents[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        intents[2..4].copy_from_slice(&9u16.to_le_bytes());
        intents[4..8].copy_from_slice(&4u32.to_le_bytes());
        for i in 0..4 {
            let o = 8 + i * 8;
            intents[o..o + 4].copy_from_slice(&512u32.to_le_bytes());
            intents[o + 4..o + 8].copy_from_slice(&((100 + i) as u32).to_le_bytes());
        }
        bus.write_bytes(rx_off + pos, &intents).unwrap();
        pos += intents.len();
        bus.write_u32(desc_off + 12, pos as u32).unwrap();

        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();
        assert!(glink.is_channel_open());

        let mut qrtr = QrtrRouterClient::new(0x9750_0000, 0x0018_0000);
        let mut ipc = ModemWlanIpcState::unprobed();

        // Fail closed when LOC/VOICE/WMS QRTR servers are not registered
        assert_eq!(qrtr.send_loc_start_session(&mut bus, &mut glink, &mut pipe), Err(IpcError::QrtrServiceOffline));
        assert_eq!(qrtr.send_voice_dial_call(&mut bus, &mut glink, &mut pipe, "+919876543210"), Err(IpcError::QrtrServiceOffline));
        assert_eq!(qrtr.send_wms_raw_sms(&mut bus, &mut glink, &mut pipe, &[0x00, 0x11, 0x00]), Err(IpcError::QrtrServiceOffline));

        // Advertise LOC (0x10), VOICE (0x09), and WMS (0x05) via QRTR_TYPE_NEW_SERVER
        for &(svc_id, port) in &[
            (QMI_LOC_SERVICE_ID, 0x2010u32),
            (QMI_VOICE_SERVICE_ID, 0x2009u32),
            (QMI_WMS_SERVICE_ID, 0x2005u32),
        ] {
            let mut ns = [0u8; 52];
            QrtrPacketHeader {
                version: 1,
                pkt_type: QRTR_TYPE_NEW_SERVER as u8,
                src_node: QRTR_MODEM_NODE_ID,
                src_port: QRTR_PORT_CTRL,
                size: 20,
                dst_node: QRTR_LOCAL_NODE_ID,
                dst_port: QRTR_PORT_CTRL,
            }
            .encode(&mut ns)
            .unwrap();
            ns[32..36].copy_from_slice(&QRTR_TYPE_NEW_SERVER.to_le_bytes());
            ns[36..40].copy_from_slice(&svc_id.to_le_bytes());
            ns[40..44].copy_from_slice(&1u32.to_le_bytes());
            ns[44..48].copy_from_slice(&QRTR_MODEM_NODE_ID.to_le_bytes());
            ns[48..52].copy_from_slice(&port.to_le_bytes());
            qrtr.ingest_packet(&ns, &mut ipc).unwrap();
        }

        let tx_fifo_off = pipe.tx_fifo_off;
        let read_last_tx_frame = |b: &MockSmemBus, before_head: u32| -> Vec<u8> {
            let after_head = b.read_u32(desc_off + 4).unwrap();
            assert!(after_head > before_head);
            let mut raw = vec![0u8; (after_head - before_head) as usize];
            b.read_bytes(tx_fifo_off + before_head as usize, &mut raw).unwrap();
            raw
        };

        // 1. QMI_LOC_START_REQ_V02 (0x0022)
        let h0 = bus.read_u32(desc_off + 4).unwrap();
        qrtr.send_loc_start_session(&mut bus, &mut glink, &mut pipe).unwrap();
        let f_loc = read_last_tx_frame(&bus, h0);
        let qmi_loc = &f_loc[16 + 32..];
        assert_eq!(u16::from_le_bytes([f_loc[0], f_loc[1]]), GLINK_CMD_TX_DATA);
        assert_eq!(u16::from_le_bytes([qmi_loc[3], qmi_loc[4]]), QMI_LOC_START_REQ_V02);
        assert!(qrtr.modem_qmi.loc_start_sent);

        // 2. QMI_VOICE_DIAL_CALL_REQ_V02 (0x0020)
        let h1 = bus.read_u32(desc_off + 4).unwrap();
        qrtr.send_voice_dial_call(&mut bus, &mut glink, &mut pipe, "+919876543210").unwrap();
        let f_dial = read_last_tx_frame(&bus, h1);
        let qmi_dial = &f_dial[16 + 32..];
        assert_eq!(u16::from_le_bytes([qmi_dial[3], qmi_dial[4]]), QMI_VOICE_DIAL_CALL_REQ_V02);
        assert!(qmi_dial[7..].windows(13).any(|w| w == b"+919876543210"));

        // 3. QMI_VOICE_END_CALL_REQ_V02 (0x0021)
        let h2 = bus.read_u32(desc_off + 4).unwrap();
        qrtr.send_voice_end_call(&mut bus, &mut glink, &mut pipe, 7).unwrap();
        let f_end = read_last_tx_frame(&bus, h2);
        let qmi_end = &f_end[16 + 32..];
        assert_eq!(u16::from_le_bytes([qmi_end[3], qmi_end[4]]), QMI_VOICE_END_CALL_REQ_V02);
        assert_eq!(&qmi_end[7..11], &[0x01, 1, 0, 7]);

        // 4. QMI_WMS_RAW_SEND_REQ_V01 (0x0020) with GW_PP (0x06) + PDU len + bytes
        let h3 = bus.read_u32(desc_off + 4).unwrap();
        let sample_pdu = [0x00u8, 0x11, 0x00, 0x0A, 0x81, 0x98, 0x76, 0x54, 0x32, 0x10];
        qrtr.send_wms_raw_sms(&mut bus, &mut glink, &mut pipe, &sample_pdu).unwrap();
        let f_wms = read_last_tx_frame(&bus, h3);
        let qmi_wms = &f_wms[16 + 32..];
        assert_eq!(u16::from_le_bytes([qmi_wms[3], qmi_wms[4]]), QMI_WMS_RAW_SEND_REQ_V01);
        assert_eq!(qmi_wms[7], 0x01); // raw_message_data TLV
        assert_eq!(qmi_wms[10], 0x06); // WMS_MESSAGE_FORMAT_GW_PP
        assert_eq!(u16::from_le_bytes([qmi_wms[11], qmi_wms[12]]) as usize, sample_pdu.len());
        assert_eq!(&qmi_wms[13..13 + sample_pdu.len()], &sample_pdu);
    }

    #[test]
    fn servreg_state_ind_queues_and_encodes_0x0023_ack() {
        let mut srv = QmiServregClient::new();
        let mut ind = QmiTlvWriter::new();
        ind.push_u32(0x01, SERVREG_NOTIF_SERVICE_STATE_UP_V01).unwrap();
        ind.push_tlv(0x02, &0x002Au16.to_le_bytes()).unwrap();
        let pkt = ind.finish(QMI_FLAG_INDICATION, 1, QMI_SERVREG_NOTIF_STATE_UPDATED_IND_V01).to_vec();
        srv.handle_qmi_rx(&pkt).unwrap();
        assert!(srv.wlan_pd_up);
        assert_eq!(srv.pending_ind_ack_txn, Some(0x002A));

        let ack_txn = srv.pending_ind_ack_txn.take().unwrap();
        let ack_w = srv.build_state_ind_ack(ack_txn).unwrap();
        let (hdr, rdr) = QmiTlvReader::from_qmi_packet(&ack_w.buf[..ack_w.len]).unwrap();
        assert_eq!(hdr.ctl_flags, QMI_FLAG_REQUEST);
        assert_eq!(hdr.msg_id, QMI_SERVREG_NOTIF_SET_ACK_REQ_V01);
        assert_eq!(hdr.msg_id, 0x0023);
        assert_eq!(rdr.find(0x01).unwrap().unwrap(), b"msm/modem/wlan_pd\0");
        assert_eq!(rdr.find(0x02).unwrap().unwrap(), &0x002Au16.to_le_bytes());
    }

    #[test]
    fn wlfw_bdf_4k_chunking_cal_report_not_supported_and_32_ce_cfg() {
        assert_eq!(QmiWlfwClient::BDF_CHUNK_BYTES, 4096);
        let mut client = QmiWlfwClient::new(0x9750_0000, 0x0018_0000);
        client.stage = WlfwClientStage::CapReceived;

        let bdf = vec![0x5Au8; 5000];
        let w1 = client.build_bdf_download_req(&bdf).unwrap();
        assert!(w1.len > 4096 && w1.len <= w1.buf.len());
        assert_eq!(client.bdf_offset, 4096);
        assert_eq!(client.stage, WlfwClientStage::BdfSent);

        let mut ok_r = QmiTlvWriter::new();
        ok_r.push_tlv(0x02, &[0, 0, 0, 0]).unwrap();
        let resp1 = ok_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_BDF_DOWNLOAD_REQ_V01).to_vec();
        client.handle_qmi_rx(&resp1).unwrap();
        assert_eq!(client.stage, WlfwClientStage::CapReceived);

        let w2 = client.build_bdf_download_req(&bdf).unwrap();
        assert_eq!(client.bdf_offset, 5000);
        assert!(w2.len < 4096);
        let resp2 = ok_r.finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_BDF_DOWNLOAD_REQ_V01).to_vec();
        client.handle_qmi_rx(&resp2).unwrap();
        assert_eq!(client.stage, WlfwClientStage::BdfDone);

        client.build_cal_report_req().unwrap();
        let mut not_sup_r = QmiTlvWriter::new();
        not_sup_r
            .push_tlv(0x02, &[1, 0, QMI_ERR_NOT_SUPPORTED_V01 as u8, 0])
            .unwrap();
        let resp_cal = not_sup_r
            .finish(QMI_FLAG_RESPONSE, client.pending_txn_id, QMI_WLFW_CAL_REPORT_REQ_V01)
            .to_vec();
        client.handle_qmi_rx(&resp_cal).unwrap();
        assert!(client.cal_report_done);
        assert_eq!(client.stage, WlfwClientStage::WaitingFwReadyInd);

        let cfg_w = client.build_wlan_cfg_req().unwrap();
        let (_, rdr) = QmiTlvReader::from_qmi_packet(&cfg_w.buf[..cfg_w.len]).unwrap();
        let tgt_cfg = rdr.find(0x11).unwrap().unwrap();
        assert_eq!(tgt_cfg[0], 12);
        for ce_idx in 0..5usize {
            let base = 1 + ce_idx * 20;
            let nentries = u32::from_le_bytes([
                tgt_cfg[base + 8],
                tgt_cfg[base + 9],
                tgt_cfg[base + 10],
                tgt_cfg[base + 11],
            ]);
            assert_eq!(nentries, 32, "CE{} pipe depth must match 32-entry host rings", ce_idx);
        }
    }

    #[test]
    fn pil_session_needs_tz_shutdown_tracks_active_pas_phases() {
        let mut sess = ModemPilSession::new(&[]);
        sess.phase = PilSessPhase::InitImage;
        assert!(!sess.needs_tz_shutdown());
        for active in [
            PilSessPhase::MemSetup,
            PilSessPhase::LoadSegments,
            PilSessPhase::ZeroTailChunk,
            PilSessPhase::FlushRangeChunk,
            PilSessPhase::AuthAndReset,
        ] {
            sess.phase = active;
            assert!(sess.needs_tz_shutdown());
        }
        sess.phase = PilSessPhase::Done;
        assert!(!sess.needs_tz_shutdown());
    }

    #[test]
    fn qrtr_partial_rx_intent_resumes_wlfw_and_modem_lookups_without_loop() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mut pipe = GlinkSmemPipePair::attach_or_alloc(&mut bus, 0x4000, 0x2_0000, 4096).unwrap();
        let rx_span = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_GLINK_RX_FIFO, 4096).unwrap();
        pipe.resolve_rx_fifo(&bus).unwrap();

        let desc_off = pipe.desc_off;
        let rx_off = rx_span.offset;
        let mut glink = GlinkNativeClient::new();
        glink.version_negotiated = true;
        glink.local_open = true;
        glink.local_open_ack = true;
        glink.rcid = 9;

        let mut pos = 0usize;
        let mut open = [0u8; 16];
        open[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        open[2..4].copy_from_slice(&9u16.to_le_bytes());
        open[4..8].copy_from_slice(&7u32.to_le_bytes());
        open[8..15].copy_from_slice(b"IPCRTR\0");
        bus.write_bytes(rx_off + pos, &open).unwrap();
        pos += 16;

        // Provide ONLY 2 RX intents initially: 1 for HELLO and 1 for SERVREG (WLFW must wait).
        let mut intents = [0u8; 8 + 2 * 8];
        intents[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        intents[2..4].copy_from_slice(&9u16.to_le_bytes());
        intents[4..8].copy_from_slice(&2u32.to_le_bytes());
        for i in 0..2 {
            let o = 8 + i * 8;
            intents[o..o + 4].copy_from_slice(&512u32.to_le_bytes());
            intents[o + 4..o + 8].copy_from_slice(&((200 + i) as u32).to_le_bytes());
        }
        bus.write_bytes(rx_off + pos, &intents).unwrap();
        pos += intents.len();
        bus.write_u32(desc_off + 12, pos as u32).unwrap();

        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();
        assert!(glink.is_channel_open());

        let mut qrtr = QrtrRouterClient::new(0x9750_0000, 0x0018_0000);
        let ipc = ModemWlanIpcState::unprobed();
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert!(qrtr.hello_sent);

        // Second step consumes the remaining intent for SERVREG; WLFW stays pending without looping SERVREG.
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert!(qrtr.servreg_lookup_sent);
        assert!(!qrtr.wlfw_lookup_sent);

        // Modem telemetry lookup stops cleanly without marking all 6 services done when intents run out.
        qrtr.step_modem_telemetry_tx_at(&mut bus, &mut glink, &mut pipe, 100).unwrap();
        assert!(!qrtr.modem_qmi.lookups_sent);
        assert_eq!(qrtr.modem_qmi.lookup_mask, 0);

        // Replenish 7 more RX intents; WLFW and all 6 Modem QMI lookups complete cleanly.
        let mut more = [0u8; 8 + 7 * 8];
        more[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        more[2..4].copy_from_slice(&9u16.to_le_bytes());
        more[4..8].copy_from_slice(&7u32.to_le_bytes());
        for i in 0..7 {
            let o = 8 + i * 8;
            more[o..o + 4].copy_from_slice(&512u32.to_le_bytes());
            more[o + 4..o + 8].copy_from_slice(&((210 + i) as u32).to_le_bytes());
        }
        bus.write_bytes(rx_off + pos, &more).unwrap();
        pos += more.len();
        bus.write_u32(desc_off + 12, pos as u32).unwrap();
        glink.poll_rx(&mut bus, &mut pipe, 8, |_| {}).unwrap();

        let tx_before_wlfw = glink.tx_frames;
        qrtr.step_tx(&mut bus, &mut glink, &mut pipe, &ipc).unwrap();
        assert!(qrtr.wlfw_lookup_sent);
        assert_eq!(glink.tx_frames - tx_before_wlfw, 1, "must send only pending WLFW lookup without repeating SERVREG");

        qrtr.step_modem_telemetry_tx_at(&mut bus, &mut glink, &mut pipe, 120).unwrap();
        assert_eq!(qrtr.modem_qmi.lookup_mask, 0x3F);
        assert!(qrtr.modem_qmi.lookups_sent);
    }

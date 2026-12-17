//! Comprehensive BT-01 Verification Suite:
//! - Bluetooth OPP Protocol Stack (L2CAP, SDP, RFCOMM, OBEX CONNECT/PUT/ABORT/DISCONNECT)
//! - WCN3990 H4_ACL Fragmentation & Connected RX Reassembly
//! - Streaming Chunked IndFS Storage, Security Sanitization, Duplicate Resolution, Quota & Cleanup
//! - Consumer Bluetooth UI, File Picker, Transfer Progress, Incoming Consent, & Diagnostics Views

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

pub mod sync {
    use super::{Mutex, MutexGuard};

    pub mod spinlock {
        pub use std::sync::MutexGuard as SpinlockGuard;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum LockRank {
        Allocator = 1,
        Irq = 2,
        Scheduler = 3,
        Subsystem = 4,
    }

    pub struct Spinlock<T> {
        inner: Mutex<T>,
    }

    impl<T> Spinlock<T> {
        pub const fn new(v: T) -> Self {
            Self { inner: Mutex::new(v) }
        }

        pub const fn with_rank(v: T, _rank: LockRank) -> Self {
            Self { inner: Mutex::new(v) }
        }

        pub fn lock(&self) -> MutexGuard<'_, T> {
            self.inner.lock().unwrap_or_else(|e| e.into_inner())
        }

        pub fn lock_irqsave(&self) -> MutexGuard<'_, T> {
            self.inner.lock().unwrap_or_else(|e| e.into_inner())
        }
    }
}

#[path = "../kernel/src/drivers/bt_obex.rs"]
pub mod host_bt_obex;
#[path = "../kernel/src/drivers/wcn3990_bt.rs"]
pub mod host_wcn3990_bt;

pub mod drivers {
    pub use crate::host_bt_obex as bt_obex;
    pub use crate::host_wcn3990_bt as wcn3990_bt;
}

#[path = "../kernel/src/fs/block.rs"]
pub mod host_fs_block;
#[path = "../kernel/src/fs/crc32.rs"]
pub mod host_fs_crc32;
#[path = "../kernel/src/fs/journal.rs"]
pub mod host_fs_journal;
#[path = "../kernel/src/fs/indfs.rs"]
pub mod host_fs_indfs;

pub mod fs {
    pub use crate::host_fs_block as block;
    pub use crate::host_fs_crc32 as crc32;
    pub use crate::host_fs_indfs as indfs;
    pub use crate::host_fs_journal as journal;
}

#[path = "../kernel/src/services/bt_transfer.rs"]
pub mod host_bt_transfer;

pub mod services {
    pub use crate::host_bt_transfer as bt_transfer;
}

#[path = "../kernel/src/ui/mod.rs"]
pub mod ui;

#[cfg(test)]
mod bt01_tests {
    use crate::drivers::bt_obex::*;
    use crate::drivers::wcn3990_bt::{
        BtHwError, BtHwStage, BtUartTransport, Wcn3990BtController, H4_EVT,
        HCI_EVT_DISCONN_COMPLETE,
    };
    use crate::fs::block::{BlockDevice, BLOCK_SIZE};
    use crate::fs::crc32::crc32c;
    use crate::fs::indfs::IndFs;
    use crate::services::bt_transfer::*;
    use crate::ui::connectivity::{
        format_bytes_compact, BtRadioPhase, BtSettingsView, BtTransferOutcome, BtTransferUiPhase,
    };
    use crate::ui::shell::{
        execute_ui_action, layout_targets, render_shell_frame, IndosShellState, ShellScreen,
        UiAction, UiTarget,
    };
    use crate::ui::tokens::ROW_ITEM_MIN_H;
    use crate::ui::{
        PixelSurface, SettingsCategory, SystemSnapshot, HANOIP_HEIGHT, HANOIP_WIDTH,
        TOUCH_TARGET_MIN_H,
    };

    struct MemBlockDev {
        blocks: Vec<[u8; BLOCK_SIZE]>,
    }

    impl MemBlockDev {
        fn new(total_blocks: usize) -> Self {
            Self {
                blocks: vec![[0u8; BLOCK_SIZE]; total_blocks],
            }
        }
    }

    impl BlockDevice for MemBlockDev {
        fn read_block(&self, block_num: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), &'static str> {
            let idx = block_num as usize;
            if idx >= self.blocks.len() {
                return Err("EIO: OOB read");
            }
            buf.copy_from_slice(&self.blocks[idx]);
            Ok(())
        }

        fn write_block(&mut self, block_num: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), &'static str> {
            let idx = block_num as usize;
            if idx >= self.blocks.len() {
                return Err("EIO: OOB write");
            }
            self.blocks[idx].copy_from_slice(buf);
            Ok(())
        }

        fn block_count(&self) -> u64 {
            self.blocks.len() as u64
        }
    }

    struct VecUart {
        ready: bool,
        tx_log: Vec<u8>,
        rx_stream: Vec<u8>,
        rx_pos: usize,
    }

    impl VecUart {
        fn new() -> Self {
            Self {
                ready: true,
                tx_log: Vec::new(),
                rx_stream: Vec::new(),
                rx_pos: 0,
            }
        }
    }

    impl BtUartTransport for VecUart {
        fn is_uart_ready(&self) -> bool {
            self.ready
        }

        fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError> {
            self.tx_log.extend_from_slice(data);
            Ok(())
        }

        fn rx_bytes(&mut self, out: &mut [u8], _max_polls: usize) -> usize {
            let avail = self.rx_stream.len().saturating_sub(self.rx_pos);
            let n = avail.min(out.len());
            out[..n].copy_from_slice(&self.rx_stream[self.rx_pos..self.rx_pos + n]);
            self.rx_pos += n;
            n
        }
    }

    struct HostFb {
        pixels: Vec<u32>,
    }

    impl HostFb {
        fn new() -> Self {
            Self {
                pixels: vec![0u32; HANOIP_WIDTH * HANOIP_HEIGHT],
            }
        }
    }

    impl PixelSurface for HostFb {
        fn width(&self) -> usize {
            HANOIP_WIDTH
        }

        fn height(&self) -> usize {
            HANOIP_HEIGHT
        }

        fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, rgb: u32) {
            let x1 = (x + w).min(HANOIP_WIDTH);
            let y1 = (y + h).min(HANOIP_HEIGHT);
            for yy in y..y1 {
                let row = yy * HANOIP_WIDTH;
                self.pixels[row + x..row + x1].fill(rgb);
            }
        }

        fn draw_char(&mut self, x: usize, y: usize, _c: u8, color: u32, scale: usize) {
            let s = scale.max(1);
            self.fill_rect(x, y, 8 * s, 8 * s, color);
        }
    }

    fn run_wire_transfer_loop(
        client: &mut BtOppSession,
        server: &mut BtOppSession,
        tx_payload: &[u8],
        rx_fs: &mut IndFs,
        rx_dev: &mut MemBlockDev,
        auto_accept: bool,
    ) -> Result<Option<(String, usize)>, BtProtocolError> {
        let mut final_name: Option<String> = None;
        let mut rx_written: usize = 0;
        let mut pdu = [0u8; L2CAP_MAX_PDU];
        let mut now_ms = 1000u64;

        for _ in 0..2000 {
            let mut progress = false;

            while let Some(len) = client.pop_tx_pdu(&mut pdu) {
                progress = true;
                let ev = server.on_rx_l2cap_pdu(&pdu[..len], now_ms);
                match ev {
                    BtOppEvent::IncomingConsentNeeded => {
                        let raw_name = server.rx_raw_filename_str().to_string();
                        let mime = server.rx_mime_str().to_string();
                        let exp = server.rx_expected_bytes;
                        let free = rx_fs.free_data_blocks_estimate();
                        match validate_incoming_offer(&raw_name, &mime, exp, free, |cand| {
                            rx_fs.find_file(cand).is_some()
                        }) {
                            Ok(prep) => {
                                if !auto_accept {
                                    let _ = server.respond_incoming_consent(false, Some(OBEX_RSP_FORBIDDEN), now_ms);
                                } else {
                                    let reserve = exp.unwrap_or(128 * 1024) as u64;
                                    if rx_fs.begin_streaming_blob(rx_dev, BT_TEMP_RX_FILENAME, reserve).is_err() {
                                        let _ = server.respond_incoming_consent(false, Some(OBEX_RSP_INSUFFICIENT_STORAGE), now_ms);
                                    } else {
                                        final_name = Some(prep.filename_str().to_string());
                                        let r2 = server.respond_incoming_consent(true, None, now_ms)?;
                                        if let BtOppEvent::RxChunkAvailable(clen) = r2 {
                                            let chunk = &server.rx_staging_buf[..clen];
                                            let ok = rx_fs.write_blob_chunk_at(rx_dev, BT_TEMP_RX_FILENAME, rx_written, chunk).is_ok();
                                            if ok {
                                                rx_written += clen;
                                            }
                                            if let Ok(BtOppEvent::RxCompleteCommitNeeded) = server.acknowledge_rx_chunk_stored(ok, now_ms) {
                                                let fn_ref = final_name.as_deref().unwrap_or("bt_file.bin");
                                                let ok_c = rx_fs.finalize_streaming_blob(rx_dev, BT_TEMP_RX_FILENAME, fn_ref, rx_written as u64).is_ok();
                                                server.confirm_rx_storage_committed(ok_c, now_ms)?;
                                            }
                                        } else if matches!(r2, BtOppEvent::RxCompleteCommitNeeded) {
                                            let fn_ref = final_name.as_deref().unwrap_or("bt_file.bin");
                                            let ok_c = rx_fs.finalize_streaming_blob(rx_dev, BT_TEMP_RX_FILENAME, fn_ref, rx_written as u64).is_ok();
                                            server.confirm_rx_storage_committed(ok_c, now_ms)?;
                                        }
                                    }
                                }
                            }
                            Err((code, _)) => {
                                let _ = server.respond_incoming_consent(false, Some(code), now_ms);
                            }
                        }
                    }
                    BtOppEvent::RxChunkAvailable(clen) => {
                        let chunk = &server.rx_staging_buf[..clen];
                        let ok = rx_fs.write_blob_chunk_at(rx_dev, BT_TEMP_RX_FILENAME, rx_written, chunk).is_ok();
                        if ok {
                            rx_written += clen;
                        } else {
                            let _ = rx_fs.delete_file(rx_dev, BT_TEMP_RX_FILENAME);
                        }
                        if let Ok(BtOppEvent::RxCompleteCommitNeeded) = server.acknowledge_rx_chunk_stored(ok, now_ms) {
                            let fn_ref = final_name.as_deref().unwrap_or("bt_file.bin");
                            let ok_c = rx_fs.finalize_streaming_blob(rx_dev, BT_TEMP_RX_FILENAME, fn_ref, rx_written as u64).is_ok();
                            server.confirm_rx_storage_committed(ok_c, now_ms)?;
                        }
                    }
                    BtOppEvent::RxCompleteCommitNeeded => {
                        let fn_ref = final_name.as_deref().unwrap_or("bt_file.bin");
                        let ok_c = rx_fs.finalize_streaming_blob(rx_dev, BT_TEMP_RX_FILENAME, fn_ref, rx_written as u64).is_ok();
                        server.confirm_rx_storage_committed(ok_c, now_ms)?;
                    }
                    BtOppEvent::Error(_) | BtOppEvent::Cancelled => {
                        let _ = rx_fs.delete_file(rx_dev, BT_TEMP_RX_FILENAME);
                    }
                    _ => {}
                }
            }

            while let Some(len) = server.pop_tx_pdu(&mut pdu) {
                progress = true;
                let ev = client.on_rx_l2cap_pdu(&pdu[..len], now_ms);
                if matches!(ev, BtOppEvent::ReadyToStreamTx) {
                    pump_streaming_tx_chunk(client, now_ms, |off, out| {
                        let avail = tx_payload.len().saturating_sub(off);
                        let n = avail.min(out.len());
                        out[..n].copy_from_slice(&tx_payload[off..off + n]);
                        Ok(n)
                    })?;
                } else if let BtOppEvent::Error(e) = ev {
                    return Err(e);
                }
            }

            if client.state == BtOppState::Completed && server.state == BtOppState::Completed {
                return Ok(final_name.map(|s| (s, rx_written)));
            }
            if let BtOppState::Failed(e) = client.state {
                return Err(e);
            }
            if let BtOppState::Failed(e) = server.state {
                return Err(e);
            }
            if client.state == BtOppState::Cancelled {
                return Err(BtProtocolError::CancelledByUser);
            }
            if !progress {
                break;
            }
            now_ms += 10;
        }
        Err(BtProtocolError::TimedOut)
    }

    #[test]
    fn protocol_sdp_rfcomm_obex_codecs_and_fcs_validation() {
        // 1. SDP SearchAttrReq & OPP AttrRsp roundtrip + wrong profile check
        let mut req = [0u8; 32];
        let rlen = sdp_build_search_attr_req(0x42, UUID_OBEX_OPP, 256, &mut req).unwrap();
        let (op, tid, uuid) = sdp_parse_requested_uuid16(&req[..rlen]).unwrap();
        assert_eq!(op, SDP_PDU_SEARCH_ATTR_REQ);
        assert_eq!(tid, 0x42);
        assert_eq!(uuid, UUID_OBEX_OPP);

        let mut rsp = [0u8; 128];
        let slen = sdp_build_opp_attr_response(0x42, 12, true, &mut rsp).unwrap();
        assert_eq!(sdp_parse_rfcomm_channel_from_attr_rsp(&rsp[..slen], UUID_OBEX_OPP), Ok(12));
        assert_eq!(
            sdp_parse_rfcomm_channel_from_attr_rsp(&rsp[..slen], UUID_OBEX_FTP),
            Err(BtProtocolError::UnsupportedProfile)
        );

        let empty_len = sdp_build_opp_attr_response(0x42, 12, false, &mut rsp).unwrap();
        assert_eq!(
            sdp_parse_rfcomm_channel_from_attr_rsp(&rsp[..empty_len], UUID_OBEX_OPP),
            Err(BtProtocolError::UnsupportedProfile)
        );

        // 2. RFCOMM UIH & SABM frame encode/decode + tampered FCS rejection
        let mut rf = [0u8; 64];
        let fl = rfcomm_encode_frame(24, true, RFCOMM_FRAME_UIH, false, b"HELLO-OBEX", &mut rf).unwrap();
        let dec = rfcomm_decode_frame(&rf[..fl]).unwrap();
        assert_eq!(dec.dlci, 24);
        assert_eq!(dec.control, RFCOMM_FRAME_UIH);
        assert_eq!(dec.info, b"HELLO-OBEX");

        let mut bad_rf = rf;
        bad_rf[fl - 1] ^= 0x01;
        assert_eq!(rfcomm_decode_frame(&bad_rf[..fl]), Err(BtProtocolError::InvalidFcs));

        // 3. OBEX CONNECT + PUT metadata & payload parsing
        let mut obc = [0u8; 16];
        let cl = obex_encode_connect(1024, &mut obc).unwrap();
        assert_eq!(obex_decode_connect_packet(&obc[..cl]), Ok((OBEX_OP_CONNECT, 1024)));

        let mut obp = [0u8; 256];
        let pl = obex_encode_put_chunk(
            true,
            Some("notes.txt"),
            Some("text/plain"),
            Some(9),
            b"INDOS-OK!",
            &mut obp,
        )
        .unwrap();
        let parsed = obex_decode_put_req(&obp[..pl]).unwrap();
        assert!(parsed.is_final);
        assert!(parsed.is_end_of_body);
        assert_eq!(parsed.name_str(), "notes.txt");
        assert_eq!(parsed.mime_str(), "text/plain");
        assert_eq!(parsed.total_length, Some(9));
        assert_eq!(parsed.body, b"INDOS-OK!");
    }

    #[test]
    fn wcn3990_acl_fragmentation_tx_and_connected_rx_reassembly() {
        let dev = VecUart::new();
        let mut bt = Wcn3990BtController::new(dev);
        bt.ibs_enabled = true;
        bt.stage = BtHwStage::Connected;
        bt.conn_handle = 0x002B;

        // Encode an L2CAP PDU > 251 bytes (e.g., 520B) -> spans 3 H4_ACL fragments cleanly
        let payload: Vec<u8> = (0..516u32).map(|i| (i.wrapping_mul(37) & 0xFF) as u8).collect();
        let mut pdu = [0u8; 600];
        let pdu_len = l2cap_encode_pdu(0x0045, &payload, &mut pdu).unwrap();
        assert_eq!(pdu_len, 520);

        bt.send_acl_l2cap(&pdu[..pdu_len]).unwrap();
        assert_eq!(bt.acl_tx_packets, 3);
        // Feed emitted IBS_WAKE_IND + H4_ACL fragments directly back into controller RX!
        let emitted = bt.transport.tx_log.clone();
        bt.transport.rx_stream.extend_from_slice(&emitted);
        // Append trailing HCI_EVT_DISCONN_COMPLETE after ACL stream
        bt.transport.rx_stream.extend_from_slice(&[H4_EVT, HCI_EVT_DISCONN_COMPLETE, 4, 0x00, 0x2B, 0x00, 0x13]);
        let drained = bt.pump_connected_rx_nb(8).unwrap();
        assert_eq!(drained, 1);
        assert_eq!(bt.acl_rx_pdus, 1);

        let mut got = [0u8; L2CAP_MAX_PDU];
        let got_len = bt.pop_rx_l2cap_pdu(&mut got).expect("reassembled L2CAP PDU");
        assert_eq!(got_len, pdu_len);
        assert_eq!(&got[..got_len], &pdu[..pdu_len]);

        // Disconnection event clears Connected stage cleanly
        assert_eq!(bt.stage, BtHwStage::HciReady);
        assert_eq!(bt.conn_handle, 0);
    }

    #[test]
    fn e2e_transfers_small_large_image_pdf_duplicate_and_ftp_fallback() {
        // Format a 128-block (512 KiB) IndFS image
        let mut dev = MemBlockDev::new(128);
        let mut indfs = IndFs::format(&mut dev).unwrap();

        // A. Small text file transfer
        let small_data = b"IndOS BT-01 Object Push Verified Payload\n";
        let mut client = BtOppSession::new();
        let mut server = BtOppSession::new();
        begin_outgoing_file_transfer(&mut client, "hello.txt", small_data.len() as u32, 1000).unwrap();
        let res = run_wire_transfer_loop(&mut client, &mut server, small_data, &mut indfs, &mut dev, true).unwrap();
        assert_eq!(res, Some(("hello.txt".to_string(), small_data.len())));

        let mut verify = vec![0u8; small_data.len()];
        assert_eq!(indfs.read_blob_into(&dev, "hello.txt", &mut verify).unwrap(), small_data.len());
        assert_eq!(verify.as_slice(), small_data);

        // B. Duplicate filename resolution (`hello.txt` -> `hello_1.txt` -> `hello_2.txt`)
        let mut c2 = BtOppSession::new();
        let mut s2 = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c2, "hello.txt", small_data.len() as u32, 2000).unwrap();
        let res2 = run_wire_transfer_loop(&mut c2, &mut s2, small_data, &mut indfs, &mut dev, true).unwrap();
        assert_eq!(res2, Some(("hello_1.txt".to_string(), small_data.len())));

        // C. PDF transfer + FTP fallback when peer disables OPP (0x1105) and advertises FTP (0x1106)
        let pdf_data = vec![b'%'; 4096];
        let mut c_pdf = BtOppSession::new();
        let mut s_pdf = BtOppSession::new();
        s_pdf.advertise_opp = false;
        s_pdf.advertise_ftp = true;
        let kind = begin_outgoing_file_transfer(&mut c_pdf, "spec_v1.pdf", pdf_data.len() as u32, 3000).unwrap();
        assert_eq!(kind, BtFileKind::Pdf);
        let res_pdf = run_wire_transfer_loop(&mut c_pdf, &mut s_pdf, &pdf_data, &mut indfs, &mut dev, true).unwrap();
        assert_eq!(c_pdf.profile, BtTransferProfile::Ftp);
        assert_eq!(res_pdf, Some(("spec_v1.pdf".to_string(), pdf_data.len())));

        // D. Large streaming Image file (140 KiB = 35 blocks, ~300 OBEX chunks) without loading full buffer
        let large_img: Vec<u8> = (0..(140 * 1024usize)).map(|i| ((i * 13 + 7) & 0xFF) as u8).collect();
        let expected_crc = crc32c(&large_img);
        let mut c_big = BtOppSession::new();
        let mut s_big = BtOppSession::new();
        let ik = begin_outgoing_file_transfer(&mut c_big, "photo.qoi", large_img.len() as u32, 4000).unwrap();
        assert_eq!(ik, BtFileKind::Image);
        let res_big = run_wire_transfer_loop(&mut c_big, &mut s_big, &large_img, &mut indfs, &mut dev, true).unwrap();
        assert_eq!(res_big, Some(("photo.qoi".to_string(), large_img.len())));

        // Stream read back in 4096B chunks to verify zero bit corruption
        let mut actual = Vec::with_capacity(large_img.len());
        let mut chunk = [0u8; 4096];
        let mut off = 0usize;
        while off < large_img.len() {
            let n = indfs.read_blob_chunk_at(&dev, "photo.qoi", off, &mut chunk).unwrap();
            assert!(n > 0);
            actual.extend_from_slice(&chunk[..n]);
            off += n;
        }
        assert_eq!(crc32c(&actual), expected_crc);
    }

    #[test]
    fn security_sanitization_quota_decline_cancel_disconnect_and_errors() {
        let mut san = [0u8; INDFS_NAME_CAP];
        // Path traversal rejected
        assert_eq!(sanitize_bt_filename("../../etc/passwd", &mut san), Err(BtTransferSecurityError::PathTraversalRejected));
        assert_eq!(sanitize_bt_filename("", &mut san), Err(BtTransferSecurityError::EmptyFilename));

        // Reserved system DB name prefixed safely with `rx_`
        let rl = sanitize_bt_filename("netcfg.db", &mut san).unwrap();
        assert_eq!(std::str::from_utf8(&san[..rl]).unwrap(), "rx_netcfg.db");

        // Directory prefix stripped safely & control chars replaced
        let dl = sanitize_bt_filename("Downloads/Holiday Pic?.png", &mut san).unwrap();
        assert_eq!(std::str::from_utf8(&san[..dl]).unwrap(), "Holiday_Pic_.png");

        // Unsafe executable rejected & zero auto-execute
        assert!(!classify_file_kind("payload.apk", "application/octet-stream").is_permitted());
        assert!(!classify_file_kind("virus.exe", "").is_permitted());
        assert!(!classify_file_kind("run.sh", "application/x-sh").is_permitted());

        let mut dev = MemBlockDev::new(40); // Tiny partition: DATA_START=14 -> 26 free blocks total
        let mut indfs = IndFs::format(&mut dev).unwrap();

        // 1. Insufficient storage rejected before writing
        let huge = vec![0xAAu8; 160 * 1024]; // 40 blocks > 26 free
        let mut c_full = BtOppSession::new();
        let mut s_full = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c_full, "huge.bin", huge.len() as u32, 100).unwrap();
        assert_eq!(
            run_wire_transfer_loop(&mut c_full, &mut s_full, &huge, &mut indfs, &mut dev, true),
            Err(BtProtocolError::InsufficientStorage)
        );
        assert!(indfs.find_file("huge.bin").is_none());
        assert!(indfs.find_file(BT_TEMP_RX_FILENAME).is_none());

        // 2. Peer decline -> peer forbidden error & zero committed file
        let small = b"secret.pdf";
        let mut c_dec = BtOppSession::new();
        let mut s_dec = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c_dec, "offer.pdf", small.len() as u32, 200).unwrap();
        assert_eq!(
            run_wire_transfer_loop(&mut c_dec, &mut s_dec, small, &mut indfs, &mut dev, false),
            Err(BtProtocolError::PeerDeclined)
        );
        assert!(indfs.find_file("offer.pdf").is_none());

        // 3. User cancellation + timeout + disconnect + unsupported profile
        let mut c_unsup = BtOppSession::new();
        let mut s_unsup = BtOppSession::new();
        s_unsup.advertise_opp = false;
        s_unsup.advertise_ftp = false;
        begin_outgoing_file_transfer(&mut c_unsup, "a.txt", 4, 300).unwrap();
        assert_eq!(
            run_wire_transfer_loop(&mut c_unsup, &mut s_unsup, b"1234", &mut indfs, &mut dev, true),
            Err(BtProtocolError::UnsupportedProfile)
        );

        let mut c_can = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c_can, "b.txt", 1024, 400).unwrap();
        assert_eq!(c_can.cancel_transfer(450), BtOppEvent::Cancelled);
        assert_eq!(c_can.state, BtOppState::Cancelled);

        assert_eq!(c_dec.check_timeout(200), None);
        c_full.last_activity_ms = 100;
        assert_eq!(c_full.on_link_disconnected(), BtOppEvent::None); // Already Failed
        let mut c_live = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c_live, "c.txt", 1024, 500).unwrap();
        assert_eq!(c_live.check_timeout(500 + BT_OP_STEP_TIMEOUT_MS), Some(BtProtocolError::TimedOut));
        let mut c_drop = BtOppSession::new();
        begin_outgoing_file_transfer(&mut c_drop, "d.txt", 1024, 600).unwrap();
        assert_eq!(c_drop.on_link_disconnected(), BtOppEvent::Error(BtProtocolError::LinkLost));
    }

    #[test]
    fn ui_consumer_bluetooth_flows_picker_consent_progress_and_diagnostics() {
        let overlap = |a: UiTarget, b: UiTarget| -> bool {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        let assert_layout_clean = |ui: &IndosShellState, tag: &str| {
            let tgts = layout_targets(ui);
            for (i, &t) in tgts.slice().iter().enumerate() {
                assert!(
                    t.h as usize >= TOUCH_TARGET_MIN_H || t.label == "All Settings",
                    "{tag} target {} h={} < min",
                    t.label,
                    t.h
                );
                for (j, &o) in tgts.slice().iter().enumerate() {
                    if i != j {
                        assert!(!overlap(t, o), "{tag} overlap {} vs {}", t.label, o.label);
                    }
                }
            }
        };

        let mut ui = IndosShellState::new();
        let mut fb = HostFb::new();
        let mut noop = || {};
        let mut snap = SystemSnapshot::empty();
        snap.uptime_sec = 20;
        snap.timer_live = true;
        snap.bt_dtb_present = true;
        snap.bt_driver_ready = true;
        snap.bt_mac_valid = true;
        snap.bt_mac = [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCC];
        snap.bt_status_label = "Bluetooth ready";
        ui.bt_hw_ready = true;
        ui.bluetooth.desired_enabled = true;
        ui.bluetooth.phase = BtRadioPhase::Ready;

        execute_ui_action(&mut ui, UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth), true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Bluetooth);
        assert_eq!(ui.bluetooth.view, BtSettingsView::Main);
        assert_layout_clean(&ui, "main_empty");
        render_shell_frame(&mut fb, &ui, &snap);

        // Discovery + pairing + connected
        let mut scan = crate::ui::connectivity::BtScanResultEntry::empty();
        scan.active = true;
        scan.addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        scan.name[..10].copy_from_slice(b"Pixel_8Pro");
        scan.name_len = 10;
        ui.bluetooth.set_real_scan_results(&[scan]);
        assert_layout_clean(&ui, "main_scan");
        let scan_t = layout_targets(&ui);
        let row = scan_t.slice().iter().find(|t| t.action == UiAction::BtPairScanned(0)).unwrap();
        assert!(row.h as usize >= ROW_ITEM_MIN_H);
        execute_ui_action(&mut ui, UiAction::BtPairScanned(0), true, &mut noop);
        ui.bluetooth.phase = BtRadioPhase::Connected;
        assert_layout_clean(&ui, "main_connected");
        render_shell_frame(&mut fb, &ui, &snap);

        // Open File Picker -> populate files -> Send Picked File -> Progress -> Cancel
        let mut fn_a = [0u8; 24];
        fn_a[..9].copy_from_slice(b"shot1.qoi");
        ui.bluetooth.refresh_picker_files(&[(fn_a, 9, 48 * 1024)]);
        execute_ui_action(&mut ui, UiAction::BtOpenSendPicker, true, &mut noop);
        assert_eq!(ui.bluetooth.view, BtSettingsView::FilePicker);
        assert_layout_clean(&ui, "file_picker");
        render_shell_frame(&mut fb, &ui, &snap);

        execute_ui_action(&mut ui, UiAction::BtSendPickedFile(0), true, &mut noop);
        assert_eq!(ui.bluetooth.view, BtSettingsView::Transfer);
        assert!(ui.bluetooth.transfer_phase.is_active());
        assert_layout_clean(&ui, "transfer_sending");
        render_shell_frame(&mut fb, &ui, &snap);

        execute_ui_action(&mut ui, UiAction::BtCancelTransfer, true, &mut noop);
        assert_eq!(ui.bluetooth.transfer_phase, BtTransferUiPhase::Cancelled);
        assert_eq!(ui.bluetooth.history_count, 1);
        assert_eq!(ui.bluetooth.history[0].outcome, Some(BtTransferOutcome::Cancelled));
        assert_layout_clean(&ui, "transfer_cancelled");

        // Incoming offer -> Accept on Main -> Completed
        execute_ui_action(&mut ui, UiAction::BtSetView(BtSettingsView::Main), true, &mut noop);
        ui.bluetooth.present_incoming_offer_ui(
            "Pixel_8Pro",
            "ticket.pdf",
            256 * 1024,
            crate::ui::connectivity::BtTransferKindTag::Pdf,
        );
        assert_layout_clean(&ui, "main_incoming_offer");
        render_shell_frame(&mut fb, &ui, &snap);
        execute_ui_action(&mut ui, UiAction::BtAcceptIncomingTransfer, true, &mut noop);
        assert_eq!(ui.pending_bt_rx_decision, Some(true));
        ui.bluetooth.finish_transfer_ui(BtTransferOutcome::Received, "File received cleanly");
        assert_eq!(ui.bluetooth.history[0].outcome, Some(BtTransferOutcome::Received));

        // Diagnostics subview cleanly renders hardware metrics + codec test without cluttering Main
        execute_ui_action(&mut ui, UiAction::BtSetView(BtSettingsView::Diagnostics), true, &mut noop);
        assert_layout_clean(&ui, "diagnostics");
        execute_ui_action(&mut ui, UiAction::BtVerifyHciCodec, true, &mut noop);
        assert!(ui.bluetooth.hci_codec_verified);
        render_shell_frame(&mut fb, &ui, &snap);

        let mut bbuf = [0u8; 20];
        assert_eq!(format_bytes_compact(1536, &mut bbuf), "1 KB");
        assert_eq!(format_bytes_compact(2 * 1024 * 1024 + 512 * 1024, &mut bbuf), "2.5 MB");
    }
}

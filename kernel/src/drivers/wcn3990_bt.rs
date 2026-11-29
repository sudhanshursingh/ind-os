//! Qualcomm WCN3990 Cherokee Bluetooth H4/IBS Controller Driver for Moto G60 (`hanoip`)
//!
//! Hardware evidence from `tools/hanoip_assets/hanoip.dts` & `stock_dump/dmesg_clean.txt`:
//! - Device node: `/soc/bt_wcn3990` (`compatible = "qca,wcn3990"`)
//! - Transport: 4-wire High-Speed GENI UART SE3 (`/soc/qcom,qup_uart@0x88c000`, `IRQ 604`)
//! - Wakeup protocol: `qcom,wakeup-byte = <0xfd>` (Qualcomm H4 In-Band Sleep / IBS)
//! - Power rails: `qca,bt-vdd-io`, `qca,bt-vdd-core`, `qca,bt-vdd-pa`, `qca,bt-vdd-xtal`
//! - Platform BT MAC (`bootargs`): `btmacaddr=C8:58:95:AA:B2:CC`
//!
//! Strict Hardware Honesty:
//! - Never reports HCI Ready or nearby devices unless genuine `0x04` H4 event packets arrive from UART.

#![allow(dead_code)]

pub const IBS_WAKE_IND: u8 = 0xFE;
pub const IBS_WAKE_ACK: u8 = 0xFC;
pub const IBS_SLEEP_IND: u8 = 0xFD;

pub const H4_CMD: u8 = 0x01;
pub const H4_ACL: u8 = 0x02;
pub const H4_EVT: u8 = 0x04;

pub const HCI_EVT_INQUIRY_COMPLETE: u8 = 0x01;
pub const HCI_EVT_INQUIRY_RESULT: u8 = 0x02;
pub const HCI_EVT_CONN_COMPLETE: u8 = 0x03;
pub const HCI_EVT_DISCONN_COMPLETE: u8 = 0x05;
pub const HCI_EVT_COMMAND_COMPLETE: u8 = 0x0E;
pub const HCI_EVT_COMMAND_STATUS: u8 = 0x0F;
pub const HCI_EVT_HARDWARE_ERROR: u8 = 0x10;
pub const HCI_EVT_INQUIRY_RESULT_RSSI: u8 = 0x22;
pub const HCI_EVT_EXTENDED_INQUIRY_RESULT: u8 = 0x2F;
pub const HCI_EVT_LE_META: u8 = 0x3E;
pub const HCI_EVT_VENDOR: u8 = 0xFF;
pub const HCI_LE_SUBEVT_ADV_REPORT: u8 = 0x02;

pub const HCI_OP_INQUIRY: u16 = 0x0401;
pub const HCI_OP_CREATE_CONN: u16 = 0x0405;
pub const HCI_OP_DISCONNECT: u16 = 0x0406;
pub const HCI_OP_SET_EVENT_MASK: u16 = 0x0C01;
pub const HCI_OP_RESET: u16 = 0x0C03;
pub const HCI_OP_WRITE_SCAN_ENABLE: u16 = 0x0C1A;
pub const HCI_OP_READ_BD_ADDR: u16 = 0x1009;
pub const HCI_OP_LE_SET_SCAN_PARAMS: u16 = 0x200B;
pub const HCI_OP_LE_SET_SCAN_ENABLE: u16 = 0x200C;
pub const HCI_VS_EDL_PATCH_CMD: u16 = 0xFC00;
pub const EDL_PATCH_GETVER_REQ: u8 = 0x19;
pub const EDL_PATCH_TLV_REQ: u8 = 0x1E;

pub const BT_MAX_DISCOVERED: usize = 8;
pub const BT_NAME_MAX: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtHwError {
    UartNotReady,
    PowerRailOff,
    ControllerSilentTimeout,
    NvmPatchRequired,
    HciCommandFailed(u8),
    InvalidEvent,
}

impl BtHwError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UartNotReady => "ENODEV: QUPv3 SE3 HSUART @ 0x88c000 not ready",
            Self::PowerRailOff => "EAGAIN: WCN3990 BT VDD rails off",
            Self::ControllerSilentTimeout => "ETIMEDOUT: WCN3990 silent on SE3 HSUART (VREG/EN off)",
            Self::NvmPatchRequired => "ENOENT: Cherokee crbtfw/crnv TLV patch required",
            Self::HciCommandFailed(_) => "EIO: HCI controller returned non-zero status",
            Self::InvalidEvent => "EPROTO: Malformed H4 HCI event frame",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtHwStage {
    Unprobed,
    DtbValidated,
    UartReadyControllerSilent,
    EdlVersionVerified,
    NvmPatchApplied,
    HciReady,
    Scanning,
    Connecting,
    Connected,
}

impl BtHwStage {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::DtbValidated => "DTB UART3 VALID",
            Self::UartReadyControllerSilent => "SE3 UART OK (CHIP SILENT)",
            Self::EdlVersionVerified => "EDL CHIP AWAKE",
            Self::NvmPatchApplied => "TLV NVM LOADED",
            Self::HciReady => "WCN3990 HCI READY",
            Self::Scanning => "BT/BLE SCANNING",
            Self::Connecting => "BT CONNECTING",
            Self::Connected => "BT CONNECTED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtDiscoveredDevice {
    pub valid: bool,
    pub bd_addr: [u8; 6],
    pub rssi_dbm: i8,
    pub is_ble: bool,
    pub name: [u8; BT_NAME_MAX],
    pub name_len: u8,
}

impl BtDiscoveredDevice {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            bd_addr: [0; 6],
            rssi_dbm: -127,
            is_ble: false,
            name: [0; BT_NAME_MAX],
            name_len: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name[..(self.name_len as usize).min(BT_NAME_MAX)]).unwrap_or("")
    }
}

pub trait BtUartTransport {
    fn is_uart_ready(&self) -> bool;
    fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError>;
    fn rx_bytes(&mut self, out: &mut [u8], max_polls: usize) -> usize;
}

#[cfg(not(test))]
pub struct GeniSe3BtTransport<'a> {
    pub uart: &'a mut crate::drivers::geni_uart::GeniSeUart<crate::drivers::geni_uart::Sm7150Se3UartBus>,
}

#[cfg(not(test))]
impl<'a> BtUartTransport for GeniSe3BtTransport<'a> {
    fn is_uart_ready(&self) -> bool {
        self.uart.info.initialized
    }

    fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError> {
        self.uart.write_bytes(data).map_err(|_| BtHwError::UartNotReady)
    }

    fn rx_bytes(&mut self, out: &mut [u8], max_polls: usize) -> usize {
        self.uart.read_bytes_polled(out, max_polls)
    }
}

#[cfg(not(test))]
pub struct OwnedGeniSe3BtTransport {
    pub uart: crate::drivers::geni_uart::GeniSeUart<crate::drivers::geni_uart::Sm7150Se3UartBus>,
}

#[cfg(not(test))]
impl BtUartTransport for OwnedGeniSe3BtTransport {
    fn is_uart_ready(&self) -> bool {
        self.uart.info.initialized
    }

    fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError> {
        self.uart.write_bytes(data).map_err(|_| BtHwError::UartNotReady)
    }

    fn rx_bytes(&mut self, out: &mut [u8], max_polls: usize) -> usize {
        self.uart.read_bytes_polled(out, max_polls)
    }
}

pub fn build_h4_cmd(opcode: u16, params: &[u8], out: &mut [u8]) -> Option<usize> {
    if params.len() > 255 || out.len() < 4 + params.len() {
        return None;
    }
    out[0] = H4_CMD;
    out[1..3].copy_from_slice(&opcode.to_le_bytes());
    out[3] = params.len() as u8;
    if !params.is_empty() {
        out[4..4 + params.len()].copy_from_slice(params);
    }
    Some(4 + params.len())
}

/// Parses LE Advertising AD structures (`0x08` Shortened Local Name, `0x09` Complete Local Name).
pub fn parse_ble_ad_name(ad: &[u8], out_name: &mut [u8; BT_NAME_MAX]) -> u8 {
    let mut off = 0usize;
    while off + 2 <= ad.len() {
        let len = ad[off] as usize;
        if len == 0 || off + 1 + len > ad.len() {
            break;
        }
        let ad_type = ad[off + 1];
        if (ad_type == 0x09 || ad_type == 0x08) && len >= 2 {
            let n = (len - 1).min(BT_NAME_MAX);
            out_name[..n].copy_from_slice(&ad[off + 2..off + 2 + n]);
            return n as u8;
        }
        off += 1 + len;
    }
    0
}

pub struct Wcn3990BtController<T: BtUartTransport> {
    pub transport: T,
    pub stage: BtHwStage,
    pub local_bd_addr: [u8; 6],
    pub has_bd_addr: bool,
    pub edl_soc_id: u32,
    pub discovered: [BtDiscoveredDevice; BT_MAX_DISCOVERED],
    pub discovered_count: usize,
    pub connected_addr: Option<[u8; 6]>,
    pub ibs_rx_wake_acks: u32,
    pub ibs_sleep_inds: u32,
}

impl<T: BtUartTransport> Wcn3990BtController<T> {
    pub const fn new(transport: T) -> Self {
        Self {
            transport,
            stage: BtHwStage::Unprobed,
            local_bd_addr: [0; 6],
            has_bd_addr: false,
            edl_soc_id: 0,
            discovered: [BtDiscoveredDevice::empty(); BT_MAX_DISCOVERED],
            discovered_count: 0,
            connected_addr: None,
            ibs_rx_wake_acks: 0,
            ibs_sleep_inds: 0,
        }
    }

    fn send_ibs_wake(&mut self) -> Result<(), BtHwError> {
        self.transport.tx_bytes(&[IBS_WAKE_IND])
    }

    /// Reads one complete H4 Event packet, transparently answering Qualcomm IBS `0xFE`/`0xFD` bytes.
    pub fn read_next_h4_event(&mut self, out: &mut [u8; 260], polls: usize) -> Result<usize, BtHwError> {
        let mut b = [0u8; 1];
        for _ in 0..8 {
            if self.transport.rx_bytes(&mut b, polls) == 0 {
                return Err(BtHwError::ControllerSilentTimeout);
            }
            match b[0] {
                IBS_WAKE_IND => {
                    let _ = self.transport.tx_bytes(&[IBS_WAKE_ACK]);
                    self.ibs_rx_wake_acks = self.ibs_rx_wake_acks.saturating_add(1);
                }
                IBS_SLEEP_IND => {
                    self.ibs_sleep_inds = self.ibs_sleep_inds.saturating_add(1);
                }
                IBS_WAKE_ACK => {}
                H4_EVT => {
                    out[0] = H4_EVT;
                    let mut hdr = [0u8; 2];
                    if self.transport.rx_bytes(&mut hdr, polls) < 2 {
                        return Err(BtHwError::InvalidEvent);
                    }
                    out[1] = hdr[0];
                    out[2] = hdr[1];
                    let plen = hdr[1] as usize;
                    if 3 + plen > out.len() {
                        return Err(BtHwError::InvalidEvent);
                    }
                    if plen > 0 && self.transport.rx_bytes(&mut out[3..3 + plen], polls) < plen {
                        return Err(BtHwError::InvalidEvent);
                    }
                    return Ok(3 + plen);
                }
                _ => return Err(BtHwError::InvalidEvent),
            }
        }
        Err(BtHwError::ControllerSilentTimeout)
    }

    pub fn send_hci_cmd_and_wait(&mut self, opcode: u16, params: &[u8], evt_out: &mut [u8; 260]) -> Result<usize, BtHwError> {
        if !self.transport.is_uart_ready() {
            return Err(BtHwError::UartNotReady);
        }
        let mut cmd_buf = [0u8; 260];
        let cmd_len = build_h4_cmd(opcode, params, &mut cmd_buf).ok_or(BtHwError::InvalidEvent)?;
        self.send_ibs_wake()?;
        self.transport.tx_bytes(&cmd_buf[..cmd_len])?;

        for _ in 0..4 {
            let n = self.read_next_h4_event(evt_out, 2000)?;
            if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_COMPLETE {
                let r_op = u16::from_le_bytes([evt_out[4], evt_out[5]]);
                if r_op == opcode {
                    let status = evt_out[6];
                    if status != 0 {
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    return Ok(n);
                }
            } else if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_STATUS {
                let r_op = u16::from_le_bytes([evt_out[5], evt_out[6]]);
                if r_op == opcode {
                    let status = evt_out[3];
                    if status != 0 {
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    return Ok(n);
                }
            }
        }
        Err(BtHwError::ControllerSilentTimeout)
    }

    /// Probes chip via `EDL_PATCH_GETVER_REQ` (`0xFC00`), then runs `HCI_RESET` (`0x0C03`) & `READ_BD_ADDR` (`0x1009`).
    pub fn probe_and_initialize(&mut self, seeded_bd_addr: Option<[u8; 6]>) -> Result<BtHwStage, BtHwError> {
        if !self.transport.is_uart_ready() {
            return Err(BtHwError::UartNotReady);
        }
        if let Some(mac) = seeded_bd_addr {
            self.local_bd_addr = mac;
            self.has_bd_addr = true;
        }
        let mut evt = [0u8; 260];

        // 1. Try Qualcomm EDL version query (`0xFC00` sub=0x19)
        if let Ok(n) = self.send_hci_cmd_and_wait(HCI_VS_EDL_PATCH_CMD, &[EDL_PATCH_GETVER_REQ], &mut evt) {
            if n >= 11 {
                self.edl_soc_id = u32::from_le_bytes([evt[7], evt[8], evt[9], evt[10]]);
            }
            self.stage = BtHwStage::EdlVersionVerified;
        }

        // 2. Standard Bluetooth `HCI_RESET` (`0x0C03`)
        match self.send_hci_cmd_and_wait(HCI_OP_RESET, &[], &mut evt) {
            Ok(_) => {
                self.stage = BtHwStage::HciReady;
            }
            Err(BtHwError::ControllerSilentTimeout) => {
                self.stage = BtHwStage::UartReadyControllerSilent;
                return Err(BtHwError::ControllerSilentTimeout);
            }
            Err(e) => return Err(e),
        }

        // 3. Query hardware BD_ADDR (`0x1009`)
        if let Ok(n) = self.send_hci_cmd_and_wait(HCI_OP_READ_BD_ADDR, &[], &mut evt) {
            if n >= 13 {
                self.local_bd_addr.copy_from_slice(&evt[7..13]);
                self.has_bd_addr = true;
            }
        }
        Ok(self.stage)
    }

    /// Streams WCN3990 Cherokee firmware/NVM TLV segments (`0xFC00`, sub `0x1E`) over SE3 UART.
    pub fn upload_tlv_patch(&mut self, tlv_blob: &[u8]) -> Result<usize, BtHwError> {
        if tlv_blob.is_empty() {
            return Err(BtHwError::NvmPatchRequired);
        }
        let mut evt = [0u8; 260];
        let mut offset = 0usize;
        let mut chunks = 0usize;
        while offset < tlv_blob.len() {
            let chunk_len = (tlv_blob.len() - offset).min(240);
            let mut params = [0u8; 242];
            params[0] = EDL_PATCH_TLV_REQ;
            params[1] = chunk_len as u8;
            params[2..2 + chunk_len].copy_from_slice(&tlv_blob[offset..offset + chunk_len]);
            self.send_hci_cmd_and_wait(HCI_VS_EDL_PATCH_CMD, &params[..2 + chunk_len], &mut evt)?;
            offset += chunk_len;
            chunks += 1;
        }
        self.stage = BtHwStage::NvmPatchApplied;
        Ok(chunks)
    }

    /// Executes real BLE Passive/Active Scan (`LE_SET_SCAN_PARAMS` + `LE_SET_SCAN_ENABLE`) and
    /// decodes genuine `HCI_EVT_LE_META` (`0x3E` / `0x02`) and Classic `Inquiry Result` (`0x02`/`0x22`/`0x2F`) events.
    pub fn scan_ble_and_classic(&mut self) -> Result<usize, BtHwError> {
        if !matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected) {
            return Err(BtHwError::UartNotReady);
        }
        self.stage = BtHwStage::Scanning;
        self.discovered = [BtDiscoveredDevice::empty(); BT_MAX_DISCOVERED];
        self.discovered_count = 0;

        let mut evt = [0u8; 260];
        // Active LE scan: type=0x01, interval=0x0010, window=0x0010, own_addr=0x00, filter=0x00
        let scan_params = [0x01, 0x10, 0x00, 0x10, 0x00, 0x00, 0x00];
        self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_PARAMS, &scan_params, &mut evt)?;
        self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x01, 0x01], &mut evt)?;

        for _ in 0..8 {
            let Ok(n) = self.read_next_h4_event(&mut evt, 400) else {
                break;
            };
            if self.discovered_count >= BT_MAX_DISCOVERED {
                break;
            }
            let evt_code = evt[1];
            if evt_code == HCI_EVT_LE_META && n >= 15 && evt[3] == HCI_LE_SUBEVT_ADV_REPORT {
                let ad_len = evt[13] as usize;
                let mut dev = BtDiscoveredDevice::empty();
                dev.is_ble = true;
                dev.bd_addr.copy_from_slice(&evt[7..13]);
                if 14 + ad_len < n {
                    dev.name_len = parse_ble_ad_name(&evt[14..14 + ad_len], &mut dev.name);
                    dev.rssi_dbm = evt[14 + ad_len] as i8;
                }
                dev.valid = true;
                self.discovered[self.discovered_count] = dev;
                self.discovered_count += 1;
            } else if (evt_code == HCI_EVT_INQUIRY_RESULT || evt_code == HCI_EVT_INQUIRY_RESULT_RSSI) && n >= 12 {
                let mut dev = BtDiscoveredDevice::empty();
                dev.bd_addr.copy_from_slice(&evt[4..10]);
                if evt_code == HCI_EVT_INQUIRY_RESULT_RSSI && n >= 17 {
                    dev.rssi_dbm = evt[16] as i8;
                }
                dev.valid = true;
                self.discovered[self.discovered_count] = dev;
                self.discovered_count += 1;
            }
        }

        let _ = self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00], &mut evt);
        self.stage = BtHwStage::HciReady;
        Ok(self.discovered_count)
    }

    pub fn connect_device(&mut self, addr: [u8; 6]) -> Result<(), BtHwError> {
        if self.stage != BtHwStage::HciReady {
            return Err(BtHwError::UartNotReady);
        }
        self.stage = BtHwStage::Connecting;
        let mut params = [0u8; 13];
        params[0..6].copy_from_slice(&addr);
        params[6..8].copy_from_slice(&0xCC18u16.to_le_bytes()); // Packet types
        let mut evt = [0u8; 260];
        self.send_hci_cmd_and_wait(HCI_OP_CREATE_CONN, &params, &mut evt)?;
        self.connected_addr = Some(addr);
        self.stage = BtHwStage::Connected;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockBtUart {
        ready: bool,
        rx_stream: [u8; 512],
        rx_len: usize,
        rx_pos: usize,
        tx_packets: u32,
        ibs_acks_sent: u32,
    }

    impl MockBtUart {
        fn new(ready: bool) -> Self {
            Self {
                ready,
                rx_stream: [0; 512],
                rx_len: 0,
                rx_pos: 0,
                tx_packets: 0,
                ibs_acks_sent: 0,
            }
        }

        fn push(&mut self, bytes: &[u8]) {
            let n = bytes.len().min(self.rx_stream.len() - self.rx_len);
            self.rx_stream[self.rx_len..self.rx_len + n].copy_from_slice(&bytes[..n]);
            self.rx_len += n;
        }
    }

    impl BtUartTransport for MockBtUart {
        fn is_uart_ready(&self) -> bool {
            self.ready
        }

        fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError> {
            self.tx_packets += 1;
            if data == [IBS_WAKE_ACK] {
                self.ibs_acks_sent += 1;
            }
            Ok(())
        }

        fn rx_bytes(&mut self, out: &mut [u8], _max_polls: usize) -> usize {
            let rem = self.rx_len.saturating_sub(self.rx_pos);
            let take = rem.min(out.len());
            out[..take].copy_from_slice(&self.rx_stream[self.rx_pos..self.rx_pos + take]);
            self.rx_pos += take;
            take
        }
    }

    #[test]
    fn wcn3990_silent_controller_fails_closed_without_faking_hci_ready() {
        let mut bt = Wcn3990BtController::new(MockBtUart::new(true));
        assert_eq!(
            bt.probe_and_initialize(Some([0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCC])),
            Err(BtHwError::ControllerSilentTimeout)
        );
        assert_eq!(bt.stage, BtHwStage::UartReadyControllerSilent);
        assert_eq!(bt.scan_ble_and_classic(), Err(BtHwError::UartNotReady));
        assert_eq!(bt.discovered_count, 0);
    }

    #[test]
    fn wcn3990_ibs_edl_reset_bdaddr_and_ble_adv_scan() {
        let mut uart = MockBtUart::new(true);
        // 1. IBS Wake + EDL GetVer (0xFC00) CC
        uart.push(&[IBS_WAKE_IND, H4_EVT, HCI_EVT_COMMAND_COMPLETE, 8, 1, 0x00, 0xFC, 0x00, 0x20, 0x01, 0x03, 0x00]);
        // 2. HCI_RESET (0x0C03) CC
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x03, 0x0C, 0x00]);
        // 3. READ_BD_ADDR (0x1009) CC returning CC:B2:AA:95:58:C8
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 10, 1, 0x09, 0x10, 0x00, 0xCC, 0xB2, 0xAA, 0x95, 0x58, 0xC8]);
        // 4. LE_SET_SCAN_PARAMS CC + LE_SET_SCAN_ENABLE CC
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x0B, 0x20, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x0C, 0x20, 0x00]);
        // 5. Genuine LE Advertising Report (`0x3E`, sub=0x02) for "IndOS-Earbuds"
        uart.push(&[
            H4_EVT, HCI_EVT_LE_META, 27, HCI_LE_SUBEVT_ADV_REPORT, 1, 0x00, 0x00,
            0x11, 0x22, 0x33, 0x44, 0x55, 0x66,
            15, // AD len
            14, 0x09, b'I', b'n', b'd', b'O', b'S', b'-', b'E', b'a', b'r', b'b', b'u', b'd', b's',
            (-48i8) as u8,
        ]);
        // 6. LE Scan Disable CC
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x0C, 0x20, 0x00]);

        let mut bt = Wcn3990BtController::new(uart);
        assert_eq!(bt.probe_and_initialize(None), Ok(BtHwStage::HciReady));
        assert!(bt.has_bd_addr);
        assert_eq!(bt.local_bd_addr, [0xCC, 0xB2, 0xAA, 0x95, 0x58, 0xC8]);
        assert_eq!(bt.ibs_rx_wake_acks, 1);

        let found = bt.scan_ble_and_classic().expect("BLE scan");
        assert_eq!(found, 1);
        assert!(bt.discovered[0].is_ble);
        assert_eq!(bt.discovered[0].name_str(), "IndOS-Earbuds");
        assert_eq!(bt.discovered[0].rssi_dbm, -48);
    }
}

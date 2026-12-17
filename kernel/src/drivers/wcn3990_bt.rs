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

pub const IBS_WAKE_IND: u8 = 0xFD;
pub const IBS_WAKE_ACK: u8 = 0xFC;
pub const IBS_SLEEP_IND: u8 = 0xFE;
pub const QCA_WCN3990_POWEROFF_PULSE: u8 = 0xC0;
pub const QCA_WCN3990_POWERON_PULSE: u8 = 0xFC;

pub const H4_CMD: u8 = 0x01;
pub const H4_ACL: u8 = 0x02;
pub const H4_SCO: u8 = 0x03;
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
pub const HCI_LE_SUBEVT_CONN_COMPLETE: u8 = 0x01;
pub const HCI_LE_SUBEVT_EXT_ADV_REPORT: u8 = 0x0D;

pub const HCI_OP_INQUIRY: u16 = 0x0401;
pub const HCI_OP_CREATE_CONN: u16 = 0x0405;
pub const HCI_OP_DISCONNECT: u16 = 0x0406;
pub const HCI_OP_SET_EVENT_MASK: u16 = 0x0C01;
pub const HCI_OP_RESET: u16 = 0x0C03;
pub const HCI_OP_WRITE_SCAN_ENABLE: u16 = 0x0C1A;
pub const HCI_OP_READ_LOCAL_VERSION: u16 = 0x1001;
pub const HCI_OP_READ_BD_ADDR: u16 = 0x1009;
pub const HCI_OP_LE_SET_EVENT_MASK: u16 = 0x2001;
pub const HCI_OP_LE_SET_SCAN_PARAMS: u16 = 0x200B;
pub const HCI_OP_LE_SET_SCAN_ENABLE: u16 = 0x200C;
pub const HCI_OP_LE_CREATE_CONN: u16 = 0x200D;
pub const HCI_VS_EDL_PATCH_CMD: u16 = 0xFC00;
pub const EDL_PATCH_GETVER_REQ: u8 = 0x19;
pub const EDL_PATCH_TLV_REQ: u8 = 0x1E;
pub const EDL_GET_BUILD_INFO_REQ: u8 = 0x20;
pub const EDL_PATCH_CONFIG_CMD: u8 = 0x28;
pub const EDL_CMD_REQ_RES_EVT: u8 = 0x00;
pub const EDL_PATCH_VER_RES_EVT: u8 = 0x02;
pub const MAX_SIZE_PER_TLV_SEGMENT: usize = 243;
pub const HCI_VS_SET_BAUDRATE: u16 = 0xFC48;
pub const QCA_BAUDRATE_3000000: u8 = 0x0E;

pub const BT_MAX_DISCOVERED: usize = 8;
pub const BT_NAME_MAX: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtHwError {
    UartNotReady,
    UartTxTimeout,
    PowerRailOff,
    ControllerSilentTimeout,
    NvmPatchRequired,
    BaudSwitchFailed,
    InvalidFirmwareBlob,
    HciCommandFailed(u8),
    InvalidEvent,
}

impl BtHwError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UartNotReady => "ENODEV: QUPv3 SE3 HSUART @ 0x88c000 not ready",
            Self::UartTxTimeout => "ETIMEDOUT: SE3 HSUART TX FIFO/CMD_DONE timeout",
            Self::PowerRailOff => "EAGAIN: WCN3990 BT RPMh rails (ldoa10/ldoc1/2/10) off",
            Self::ControllerSilentTimeout => "ETIMEDOUT: WCN3990 silent on SE3 HSUART (VREG/NVM)",
            Self::NvmPatchRequired => "ENOENT: Cherokee crbtfw/crnv TLV missing on bt_firmware",
            Self::BaudSwitchFailed => "EIO: SE3 HSUART baud switch rejected",
            Self::InvalidFirmwareBlob => "EINVAL: Invalid Cherokee TLV/NVM firmware image",
            Self::HciCommandFailed(_) => "EIO: HCI controller returned non-zero status",
            Self::InvalidEvent => "EPROTO: Malformed H4 HCI event frame",
        }
    }
}

#[cfg(not(test))]
#[inline]
fn map_geni_uart_err(err: crate::drivers::geni_uart::GeniUartError) -> BtHwError {
    match err {
        crate::drivers::geni_uart::GeniUartError::TxTimeout => BtHwError::UartTxTimeout,
        _ => BtHwError::UartNotReady,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtHwStage {
    Unprobed,
    DtbValidated,
    PowerEnabling,
    UartReadyControllerSilent,
    EdlVersionVerified,
    FirmwareLoading,
    NvmPatchApplied,
    HciResetDone,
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
            Self::PowerEnabling => "POWER RAILS ON",
            Self::UartReadyControllerSilent => "SE3 UART OK (CHIP SILENT)",
            Self::EdlVersionVerified => "EDL CHIP AWAKE",
            Self::FirmwareLoading => "LOADING CRBTFW/NVM",
            Self::NvmPatchApplied => "TLV NVM LOADED",
            Self::HciResetDone => "HCI RESET OK",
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
    pub addr_type: u8,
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
            addr_type: 0,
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
    fn wcn3990_hw_power_pulse(&mut self) -> Result<(), BtHwError> {
        Ok(())
    }
    fn pulse_poweroff_2400(&mut self) -> Result<(), BtHwError> {
        Ok(())
    }
    fn pulse_poweron_115200(&mut self) -> Result<(), BtHwError> {
        Ok(())
    }
    fn finish_power_pulse_rx(&mut self) {}
    fn set_baud_rate_hz(&mut self, _baud_hz: u32) -> bool {
        false
    }
    fn enable_cts_if_clear(&mut self) {}
    fn set_cts_flow_control(&mut self, _enable: bool) {}
    fn set_manual_rfr(&mut self, _asserted: bool) {}
}

const HCI_VS_EDL_NVM_ACCESS: u16 = 0xFC0B;
const HCI_OP_WRITE_LOCAL_NAME: u16 = 0x0C13;
const HCI_OP_WRITE_CLASS_OF_DEV: u16 = 0x0C24;
const HCI_OP_WRITE_SIMPLE_PAIRING_MODE: u16 = 0x0C56;
const HCI_OP_ACCEPT_CONN_REQ: u16 = 0x0409;
const HCI_OP_LINK_KEY_REQ_NEG_REPLY: u16 = 0x040C;
const HCI_OP_PIN_CODE_REQ_NEG_REPLY: u16 = 0x040E;
const HCI_OP_IO_CAP_REQ_REPLY: u16 = 0x042B;
const HCI_OP_USER_CONFIRM_REQ_REPLY: u16 = 0x042C;
const HCI_EVT_CONN_REQUEST: u8 = 0x04;
const HCI_EVT_PIN_CODE_REQ: u8 = 0x16;
const HCI_EVT_LINK_KEY_REQ: u8 = 0x17;
const HCI_EVT_LINK_KEY_NOTIFY: u8 = 0x18;
const HCI_EVT_IO_CAP_REQ: u8 = 0x31;
const HCI_EVT_USER_CONFIRM_REQ: u8 = 0x33;
const HCI_EVT_SIMPLE_PAIRING_COMPLETE: u8 = 0x36;
pub const QCA_BAUDRATE_115200: u8 = 0;

/// Patches WCN3990 Cherokee `crnv*.bin` NVM TLV tags in-place (Linux `btqca.c::qca_tlv_check_data`):
/// - `EDL_TAG_ID_HCI` (17): enables SW In-Band Sleep (`data[0] |= 0x80`) and sets UART baud (`data[2]`).
/// - `EDL_TAG_ID_DEEP_SLEEP` (27): enables deep sleep (`data[0] |= 0x01`).
pub fn patch_qca_nvm_tags(nvm: &[u8], out: &mut [u8], nvm_baud_code: u8) -> usize {
    let n = nvm.len().min(out.len());
    out[..n].copy_from_slice(&nvm[..n]);
    if n < 4 {
        return n;
    }
    let outer_type_len = u32::from_le_bytes([out[0], out[1], out[2], out[3]]);
    let mut tlv_hdr_off = 0usize;
    let mut tlv_type = (outer_type_len & 0xFF) as u8;
    let mut tlv_len = (outer_type_len >> 8) as usize;
    if tlv_type == 4 {
        if n < 8 {
            return n;
        }
        tlv_hdr_off = 4;
        let inner = u32::from_le_bytes([out[4], out[5], out[6], out[7]]);
        tlv_type = (inner & 0xFF) as u8;
        tlv_len = (inner >> 8) as usize;
    }
    if tlv_type != 2 {
        return n;
    }
    let data_start = tlv_hdr_off + 4;
    if data_start + tlv_len > n {
        return n;
    }
    let mut idx = 0usize;
    while idx + 12 <= tlv_len {
        let p = data_start + idx;
        let tag_id = u16::from_le_bytes([out[p], out[p + 1]]);
        let tag_len = u16::from_le_bytes([out[p + 2], out[p + 3]]) as usize;
        if idx + 12 + tag_len > tlv_len {
            break;
        }
        let tag_data = p + 12;
        if tag_id == 17 && tag_len >= 3 {
            // EDL_TAG_ID_HCI: enable SW IBS + target UART baud rate
            out[tag_data] |= 0x80;
            out[tag_data + 2] = nvm_baud_code;
        } else if tag_id == 27 && tag_len >= 1 {
            // EDL_TAG_ID_DEEP_SLEEP
            out[tag_data] |= 0x01;
        }
        idx += 12 + tag_len;
    }
    n
}

#[cfg(not(test))]
pub struct GeniSe3BtTransport<'a> {
    pub uart: &'a mut crate::drivers::geni_uart::GeniSeUart<crate::drivers::geni_uart::Sm7150Se3UartBus>,
}

#[cfg(not(test))]
fn bt_delay_us(us: u64) {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let freq: u64;
        // SAFETY: Read-only CNTPCT/CNTFRQ query on AArch64.
        unsafe {
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
        }
        let ticks = (freq / 1_000_000).max(19).saturating_mul(us);
        let start: u64;
        unsafe {
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
        }
        let mut spins = 0usize;
        while spins < 2_000_000 {
            let now: u64;
            unsafe {
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
            }
            if now.wrapping_sub(start) >= ticks {
                break;
            }
            spins += 1;
            core::hint::spin_loop();
        }
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = us;
}

#[cfg(not(test))]
fn bt_delay_ms(ms: u32) {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    {
        let freq: u64;
        // SAFETY: Read-only CNTPCT/CNTFRQ query on AArch64.
        unsafe {
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
        }
        let ticks = (freq / 1000).max(19_200).saturating_mul(ms as u64);
        let start: u64;
        unsafe {
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
        }
        let max_iters = (ms.max(1) as u64).saturating_mul(2_000_000);
        let mut iters = 0u64;
        loop {
            let now: u64;
            unsafe {
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
            }
            if now.wrapping_sub(start) >= ticks || iters >= max_iters {
                break;
            }
            iters += 1;
            if (iters & 0xFFFF) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            core::hint::spin_loop();
        }
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = ms;
}

#[cfg(not(test))]
fn send_poweroff_pulse_2400<B: crate::drivers::geni_uart::GeniUartBus>(
    uart: &mut crate::drivers::geni_uart::GeniSeUart<B>,
) -> Result<(), BtHwError> {
    crate::hal::platform::qcom_watchdog::pet();
    uart.set_cts_flow_control(false);
    uart.set_manual_rfr(true);
    let _ = uart.set_baud_rate_hz(2400);
    uart.set_manual_rfr(true);
    bt_delay_ms(5);
    uart.write_bytes(&[QCA_WCN3990_POWEROFF_PULSE]).map_err(map_geni_uart_err)?;
    uart.wait_tx_idle();
    Ok(())
}

#[cfg(not(test))]
fn send_poweron_pulse_115200<B: crate::drivers::geni_uart::GeniUartBus>(
    uart: &mut crate::drivers::geni_uart::GeniSeUart<B>,
) -> Result<(), BtHwError> {
    let mut junk = [0u8; 32];
    for _ in 0..32 {
        if uart.read_bytes_polled(&mut junk, 0) == 0 {
            break;
        }
    }
    let _ = uart.set_baud_rate_hz(115_200);
    uart.set_cts_flow_control(false);
    uart.set_manual_rfr(true);
    bt_delay_ms(5);
    uart.write_bytes(&[QCA_WCN3990_POWERON_PULSE]).map_err(map_geni_uart_err)?;
    uart.wait_tx_idle();
    Ok(())
}

#[cfg(not(test))]
fn finish_poweron_pulse_rx<B: crate::drivers::geni_uart::GeniUartBus>(
    uart: &mut crate::drivers::geni_uart::GeniSeUart<B>,
) {
    uart.set_manual_rfr(false);
    let mut junk = [0u8; 32];
    for _ in 0..32 {
        if uart.read_bytes_polled(&mut junk, 0) == 0 {
            break;
        }
    }
    uart.set_cts_flow_control(uart.is_cts_clear());
}

#[cfg(not(test))]
fn run_wcn3990_hw_power_pulse<B: crate::drivers::geni_uart::GeniUartBus>(
    uart: &mut crate::drivers::geni_uart::GeniSeUart<B>,
) -> Result<(), BtHwError> {
    // Matches Linux `drivers/bluetooth/hci_qca.c::qca_wcn3990_init`:
    // 1) At 2400 bps with HW flow control disabled, transmit POWEROFF_PULSE (0xC0) and drain.
    // 2) Switch SE3 UART to 115200 bps FIRST, then transmit POWERON_PULSE (0xFC) AT 115200 bps,
    //    release manual RFR, wait 100 ms for WCN3990 SoC boot, drain junk, and enable CTS only if clear.
    send_poweroff_pulse_2400(uart)?;
    bt_delay_ms(10);
    send_poweron_pulse_115200(uart)?;
    bt_delay_ms(15);
    uart.set_manual_rfr(false);
    bt_delay_ms(100);
    finish_poweron_pulse_rx(uart);
    Ok(())
}

#[cfg(not(test))]
fn bt_uart_rx_paced<B: crate::drivers::geni_uart::GeniUartBus>(
    uart: &mut crate::drivers::geni_uart::GeniSeUart<B>,
    out: &mut [u8],
    max_polls: usize,
) -> usize {
    // At 115200 bps, 1 byte takes ~87 us; wait up to `max_polls * 100 us` (`2000 => 200 ms`) via CNTPCT_EL0.
    let mut got = uart.read_bytes_polled(out, 1);
    if got >= out.len() || max_polls == 0 {
        return got;
    }
    #[cfg(target_arch = "aarch64")]
    {
        let freq: u64;
        let start: u64;
        // SAFETY: Reading EL0 counter frequency and counter on ARM64 is read-only & side-effect free.
        unsafe {
            core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
            core::arch::asm!("mrs {}, cntpct_el0", out(reg) start, options(nomem, nostack));
        }
        let budget_ticks = if freq >= 1_000 {
            freq.saturating_mul((max_polls as u64).min(20_000) * 100) / 1_000_000
        } else {
            0
        };
        let mut loops = 0u32;
        while got < out.len() {
            let chunk = uart.read_bytes_polled(&mut out[got..], 4);
            got += chunk;
            if got >= out.len() {
                break;
            }
            loops = loops.wrapping_add(1);
            if (loops & 0xFF) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            let now: u64;
            // SAFETY: Read-only CNTPCT_EL0 timestamp check.
            unsafe {
                core::arch::asm!("mrs {}, cntpct_el0", out(reg) now, options(nomem, nostack));
            }
            if now.wrapping_sub(start) >= budget_ticks {
                break;
            }
            core::hint::spin_loop();
        }
    }
    got
}

#[cfg(not(test))]
impl<'a> BtUartTransport for GeniSe3BtTransport<'a> {
    fn is_uart_ready(&self) -> bool {
        self.uart.info.initialized
    }

    fn tx_bytes(&mut self, data: &[u8]) -> Result<(), BtHwError> {
        self.uart.write_bytes(data).map_err(map_geni_uart_err)
    }

    fn rx_bytes(&mut self, out: &mut [u8], max_polls: usize) -> usize {
        bt_uart_rx_paced(self.uart, out, max_polls)
    }

    fn wcn3990_hw_power_pulse(&mut self) -> Result<(), BtHwError> {
        run_wcn3990_hw_power_pulse(self.uart)
    }

    fn pulse_poweroff_2400(&mut self) -> Result<(), BtHwError> {
        send_poweroff_pulse_2400(self.uart)
    }

    fn pulse_poweron_115200(&mut self) -> Result<(), BtHwError> {
        send_poweron_pulse_115200(self.uart)
    }

    fn finish_power_pulse_rx(&mut self) {
        finish_poweron_pulse_rx(self.uart)
    }

    fn set_baud_rate_hz(&mut self, baud_hz: u32) -> bool {
        self.uart.set_baud_rate_hz(baud_hz)
    }

    fn enable_cts_if_clear(&mut self) {
        if self.uart.wait_cts_clear_ms(10) {
            self.uart.set_cts_flow_control(true);
        }
    }

    fn set_cts_flow_control(&mut self, enable: bool) {
        self.uart.set_cts_flow_control(enable);
    }

    fn set_manual_rfr(&mut self, asserted: bool) {
        self.uart.set_manual_rfr(asserted);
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
        self.uart.write_bytes(data).map_err(map_geni_uart_err)
    }

    fn rx_bytes(&mut self, out: &mut [u8], max_polls: usize) -> usize {
        bt_uart_rx_paced(&mut self.uart, out, max_polls)
    }

    fn wcn3990_hw_power_pulse(&mut self) -> Result<(), BtHwError> {
        run_wcn3990_hw_power_pulse(&mut self.uart)
    }

    fn pulse_poweroff_2400(&mut self) -> Result<(), BtHwError> {
        send_poweroff_pulse_2400(&mut self.uart)
    }

    fn pulse_poweron_115200(&mut self) -> Result<(), BtHwError> {
        send_poweron_pulse_115200(&mut self.uart)
    }

    fn finish_power_pulse_rx(&mut self) {
        finish_poweron_pulse_rx(&mut self.uart)
    }

    fn set_baud_rate_hz(&mut self, baud_hz: u32) -> bool {
        self.uart.set_baud_rate_hz(baud_hz)
    }

    fn enable_cts_if_clear(&mut self) {
        if self.uart.wait_cts_clear_ms(10) {
            self.uart.set_cts_flow_control(true);
        }
    }

    fn set_cts_flow_control(&mut self, enable: bool) {
        self.uart.set_cts_flow_control(enable);
    }

    fn set_manual_rfr(&mut self, asserted: bool) {
        self.uart.set_manual_rfr(asserted);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtScanNbPhase {
    Idle,
    WaitLeParamsRsp,
    LeScanning,
    WaitLeDisableRsp,
    ClassicWaitStatus,
    ClassicCollecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtConnNbPhase {
    Idle,
    ClassicWaitComplete,
    LeWaitComplete,
}

#[derive(Debug, Clone, Copy)]
pub struct BtPostNvmHciJob {
    pub active: bool,
    pub waiting_rsp: bool,
    pub step: u8,
    pub baud_fallback_tried: bool,
    pub switched_3mbps: bool,
    pub extended: bool,
    pub seeded_bd_addr: Option<[u8; 6]>,
    pub deadline_ms: u64,
}

impl BtPostNvmHciJob {
    pub const fn empty() -> Self {
        Self {
            active: false,
            waiting_rsp: false,
            step: 0,
            baud_fallback_tried: false,
            switched_3mbps: false,
            extended: true,
            seeded_bd_addr: None,
            deadline_ms: 0,
        }
    }
}

pub struct Wcn3990BtController<T: BtUartTransport> {
    pub transport: T,
    pub stage: BtHwStage,
    pub power_rails_on: bool,
    pub local_bd_addr: [u8; 6],
    pub has_bd_addr: bool,
    pub edl_soc_id: u32,
    pub edl_rom_ver: u16,
    pub hci_version: u8,
    pub manufacturer: u16,
    pub lmp_subversion: u16,
    pub fw_bytes_loaded: u32,
    pub nvm_bytes_loaded: u32,
    pub last_error: Option<BtHwError>,
    pub last_err_sub: u8,
    pub last_evt_hdr: u32,
    pub discovered: [BtDiscoveredDevice; BT_MAX_DISCOVERED],
    pub discovered_count: usize,
    pub connected_addr: Option<[u8; 6]>,
    pub conn_handle: u16,
    pub ibs_rx_wake_acks: u32,
    pub ibs_sleep_inds: u32,
    pub acl_rx_discarded: u32,
    pub ibs_tx_wake_inds: u32,
    pub ibs_tx_wake_acks_rx: u32,
    pub ibs_tx_awake: bool,
    pub ssr_reset_count: u32,
    pub tlv_dnld_mode: u8,
    pub ibs_enabled: bool,
    pub hci_job: BtPostNvmHciJob,
    pub scan_nb_phase: BtScanNbPhase,
    pub scan_nb_deadline_ms: u64,
    pub conn_nb_phase: BtConnNbPhase,
    pub conn_nb_target: [u8; 6],
    pub conn_nb_deadline_ms: u64,
    pub acl_tx_packets: u32,
    pub acl_rx_pdus: u32,
    rx_buf: [u8; 544],
    rx_len: usize,
    discard_rx_rem: usize,
    edl_cmd_status_seen: bool,
    l2cap_rx_pdus: [[u8; crate::drivers::bt_obex::L2CAP_MAX_PDU]; 4],
    l2cap_rx_lens: [u16; 4],
    l2cap_rx_head: u8,
    l2cap_rx_tail: u8,
    l2cap_rx_count: u8,
    acl_reasm_buf: [u8; crate::drivers::bt_obex::L2CAP_MAX_PDU],
    acl_reasm_len: usize,
    acl_reasm_target: usize,
}

impl<T: BtUartTransport> Wcn3990BtController<T> {
    pub const fn new(transport: T) -> Self {
        Self {
            transport,
            stage: BtHwStage::Unprobed,
            power_rails_on: false,
            local_bd_addr: [0; 6],
            has_bd_addr: false,
            edl_soc_id: 0,
            edl_rom_ver: 0,
            hci_version: 0,
            manufacturer: 0,
            lmp_subversion: 0,
            fw_bytes_loaded: 0,
            nvm_bytes_loaded: 0,
            last_error: None,
            last_err_sub: 0,
            last_evt_hdr: 0,
            discovered: [BtDiscoveredDevice::empty(); BT_MAX_DISCOVERED],
            discovered_count: 0,
            connected_addr: None,
            conn_handle: 0,
            ibs_rx_wake_acks: 0,
            ibs_sleep_inds: 0,
            acl_rx_discarded: 0,
            ibs_tx_wake_inds: 0,
            ibs_tx_wake_acks_rx: 0,
            ibs_tx_awake: false,
            ssr_reset_count: 0,
            tlv_dnld_mode: 0,
            ibs_enabled: false,
            hci_job: BtPostNvmHciJob::empty(),
            scan_nb_phase: BtScanNbPhase::Idle,
            scan_nb_deadline_ms: 0,
            conn_nb_phase: BtConnNbPhase::Idle,
            conn_nb_target: [0; 6],
            conn_nb_deadline_ms: 0,
            acl_tx_packets: 0,
            acl_rx_pdus: 0,
            rx_buf: [0; 544],
            rx_len: 0,
            discard_rx_rem: 0,
            edl_cmd_status_seen: false,
            l2cap_rx_pdus: [[0; crate::drivers::bt_obex::L2CAP_MAX_PDU]; 4],
            l2cap_rx_lens: [0; 4],
            l2cap_rx_head: 0,
            l2cap_rx_tail: 0,
            l2cap_rx_count: 0,
            acl_reasm_buf: [0; crate::drivers::bt_obex::L2CAP_MAX_PDU],
            acl_reasm_len: 0,
            acl_reasm_target: 0,
        }
    }

    pub fn clear_rx_stream(&mut self) {
        self.rx_len = 0;
        self.discard_rx_rem = 0;
        self.edl_cmd_status_seen = false;
        let mut drain = [0u8; 64];
        for _ in 0..8 {
            if self.transport.rx_bytes(&mut drain, 0) == 0 {
                break;
            }
        }
    }

    fn record_evt_err(&mut self, sub: u8, frame: &[u8]) {
        self.last_err_sub = sub;
        let b0 = frame.get(1).copied().or_else(|| frame.first().copied()).unwrap_or(0);
        if b0 == HCI_EVT_VENDOR && frame.len() >= 6 {
            // Preserve `0xFF | cresp | rtype | status` for QCA vendor events.
            self.last_evt_hdr = u32::from_be_bytes([b0, frame[3], frame[4], frame[5]]);
            return;
        }
        let b1 = frame.get(2).copied().unwrap_or(0);
        let b2 = frame.get(3).copied().unwrap_or(0);
        let b3 = frame.get(5).copied().or_else(|| frame.get(4).copied()).unwrap_or(0);
        self.last_evt_hdr = u32::from_be_bytes([b0, b1, b2, b3]);
    }

    fn shift_rx_prefix(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        if count >= self.rx_len {
            self.rx_len = 0;
            return;
        }
        let rem = self.rx_len - count;
        self.rx_buf.copy_within(count..self.rx_len, 0);
        self.rx_len = rem;
    }

    /// Non-blocking H4/IBS RX event assembler (`max_polls = 0`, returns `Ok(None)` immediately if incomplete).
    pub fn poll_next_h4_event_nb(&mut self, out: &mut [u8; 260]) -> Result<Option<usize>, BtHwError> {
        if self.discard_rx_rem > 0 && self.rx_len > 0 {
            let take = self.discard_rx_rem.min(self.rx_len);
            self.shift_rx_prefix(take);
            self.discard_rx_rem -= take;
        }
        if self.discard_rx_rem > 0 {
            let mut sink = [0u8; 64];
            for _ in 0..16 {
                if self.discard_rx_rem == 0 {
                    break;
                }
                let want = self.discard_rx_rem.min(sink.len());
                let got = self.transport.rx_bytes(&mut sink[..want], 0);
                self.discard_rx_rem -= got;
                if got == 0 {
                    return Ok(None);
                }
            }
            if self.discard_rx_rem > 0 {
                return Ok(None);
            }
        }
        if self.rx_len < self.rx_buf.len() {
            let cap = self.rx_buf.len() - self.rx_len;
            let got = self.transport.rx_bytes(&mut self.rx_buf[self.rx_len..self.rx_len + cap], 0);
            self.rx_len += got;
        }
        let mut guard = 0usize;
        while self.rx_len > 0 && guard < 32 {
            guard += 1;
            match self.rx_buf[0] {
                IBS_WAKE_IND => {
                    self.shift_rx_prefix(1);
                    let _ = self.transport.tx_bytes(&[IBS_WAKE_ACK]);
                    self.ibs_rx_wake_acks = self.ibs_rx_wake_acks.saturating_add(1);
                }
                IBS_SLEEP_IND => {
                    self.shift_rx_prefix(1);
                    self.ibs_sleep_inds = self.ibs_sleep_inds.saturating_add(1);
                }
                IBS_WAKE_ACK => {
                    self.shift_rx_prefix(1);
                    self.ibs_tx_awake = true;
                    self.ibs_tx_wake_acks_rx = self.ibs_tx_wake_acks_rx.saturating_add(1);
                }
                H4_ACL => {
                    if self.rx_len < 5 {
                        return Ok(None);
                    }
                    let plen = u16::from_le_bytes([self.rx_buf[3], self.rx_buf[4]]) as usize;
                    let total = 5 + plen;
                    if total <= self.rx_buf.len() && self.rx_len < total {
                        return Ok(None);
                    }
                    let take = total.min(self.rx_len);
                    let connected_acl = self.stage == BtHwStage::Connected && take == total && total <= self.rx_buf.len();
                    if connected_acl {
                        let pb = (self.rx_buf[2] >> 4) & 0x03;
                        self.ingest_connected_acl_frag(pb, total);
                    }
                    self.shift_rx_prefix(take);
                    self.discard_rx_rem = total - take;
                    if !connected_acl {
                        self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                    }
                    if self.discard_rx_rem > 0 {
                        let mut sink = [0u8; 64];
                        while self.discard_rx_rem > 0 {
                            let want = self.discard_rx_rem.min(sink.len());
                            let got = self.transport.rx_bytes(&mut sink[..want], 0);
                            self.discard_rx_rem -= got;
                            if got == 0 {
                                return Ok(None);
                            }
                        }
                    }
                    if self.rx_len < self.rx_buf.len() {
                        let cap = self.rx_buf.len() - self.rx_len;
                        let got = self.transport.rx_bytes(&mut self.rx_buf[self.rx_len..self.rx_len + cap], 0);
                        self.rx_len += got;
                    }
                }
                H4_SCO => {
                    if self.rx_len < 4 {
                        return Ok(None);
                    }
                    let plen = self.rx_buf[3] as usize;
                    let total = 4 + plen;
                    let avail = total.min(self.rx_buf.len());
                    if self.rx_len < avail && total <= self.rx_buf.len() {
                        return Ok(None);
                    }
                    let take = total.min(self.rx_len);
                    self.shift_rx_prefix(take);
                    self.discard_rx_rem = total - take;
                    self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                }
                H4_EVT => {
                    if self.rx_len < 3 {
                        return Ok(None);
                    }
                    let plen = self.rx_buf[2] as usize;
                    let total = 3 + plen;
                    if total > out.len() || total > self.rx_buf.len() {
                        self.rx_len = 0;
                        return Err(BtHwError::InvalidEvent);
                    }
                    if self.rx_len < total {
                        return Ok(None);
                    }
                    out[..total].copy_from_slice(&self.rx_buf[..total]);
                    self.shift_rx_prefix(total);
                    if out[1] == HCI_EVT_HARDWARE_ERROR && plen >= 1 {
                        let hw_err = out[3];
                        self.record_evt_err(hw_err, &out[..total]);
                        self.handle_remote_restart();
                        self.last_error = Some(BtHwError::HciCommandFailed(hw_err));
                        return Err(BtHwError::HciCommandFailed(hw_err));
                    }
                    if out[1] == HCI_EVT_DISCONN_COMPLETE && plen >= 4 && out[3] == 0 {
                        self.connected_addr = None;
                        self.conn_handle = 0;
                        if self.stage == BtHwStage::Connected {
                            self.stage = BtHwStage::HciReady;
                        }
                    }
                    return Ok(Some(total));
                }
                bad => {
                    let b1 = if self.rx_len > 1 { self.rx_buf[1] } else { 0 };
                    let b2 = if self.rx_len > 2 { self.rx_buf[2] } else { 0 };
                    let b3 = if self.rx_len > 3 { self.rx_buf[3] } else { 0 };
                    self.last_err_sub = bad;
                    self.last_evt_hdr = u32::from_be_bytes([bad, b1, b2, b3]);
                    self.rx_len = 0;
                    return Err(BtHwError::InvalidEvent);
                }
            }
        }
        Ok(None)
    }

    fn drain_rx_nb(&mut self) {
        let mut sink = [0u8; 64];
        for _ in 0..8 {
            if self.rx_len < self.rx_buf.len() {
                let got = self.transport.rx_bytes(&mut self.rx_buf[self.rx_len..], 0);
                self.rx_len += got;
                if got == 0 {
                    break;
                }
            } else {
                let got = self.transport.rx_bytes(&mut sink, 0);
                if got == 0 {
                    break;
                }
            }
        }
        while self.rx_len > 0 {
            match self.rx_buf[0] {
                IBS_WAKE_IND => {
                    let _ = self.transport.tx_bytes(&[IBS_WAKE_ACK]);
                    self.ibs_rx_wake_acks = self.ibs_rx_wake_acks.saturating_add(1);
                    self.shift_rx_prefix(1);
                }
                IBS_SLEEP_IND => {
                    self.ibs_sleep_inds = self.ibs_sleep_inds.saturating_add(1);
                    self.shift_rx_prefix(1);
                }
                IBS_WAKE_ACK => {
                    self.shift_rx_prefix(1);
                }
                _ => break,
            }
        }
    }

    #[inline]
    fn edl_exec_error_status(evt: &[u8]) -> Option<u8> {
        if evt.len() < 6 || evt[1] != HCI_EVT_VENDOR || evt[3] != EDL_CMD_REQ_RES_EVT {
            return None;
        }
        // QCA `struct edl_event_hdr { u8 cresp; u8 rtype; u8 data[]; }`:
        // Short execution status events (`plen <= 4`, or `rtype == 0x00 / EDL_PATCH_TLV_REQ`) carry `status` at `evt[5]`;
        // long info payloads (`GETVER`, `plen >= 5`) begin `qca_btsoc_version` at `evt[5]` (never an error code).
        let plen = evt[2] as usize;
        let rtype = evt[4];
        let is_short_status = plen <= 4 || rtype == 0x00 || rtype == EDL_PATCH_TLV_REQ;
        if is_short_status && evt[5] != 0 {
            Some(evt[5])
        } else {
            None
        }
    }

    #[inline]
    fn decode_edl_soc_and_rom(evt: &[u8]) -> (u32, u16) {
        let n = evt.len();
        if n >= 18
            && evt[1] == HCI_EVT_VENDOR
            && evt[3] == EDL_CMD_REQ_RES_EVT
            && (evt[4] == EDL_PATCH_VER_RES_EVT || evt[4] == EDL_PATCH_GETVER_REQ)
            && evt[2] >= 15
        {
            (
                u32::from_le_bytes([evt[14], evt[15], evt[16], evt[17]]),
                u16::from_le_bytes([evt[12], evt[13]]),
            )
        } else if n >= 17
            && evt[1] == HCI_EVT_VENDOR
            && evt[3] == EDL_CMD_REQ_RES_EVT
            && (evt[4] == EDL_PATCH_VER_RES_EVT || evt[4] == EDL_PATCH_GETVER_REQ)
        {
            (
                u32::from_le_bytes([evt[13], evt[14], evt[15], evt[16]]),
                u16::from_le_bytes([evt[11], evt[12]]),
            )
        } else if n >= 16 && evt[1] == HCI_EVT_VENDOR && evt[3] == EDL_PATCH_VER_RES_EVT {
            (
                u32::from_le_bytes([evt[12], evt[13], evt[14], evt[15]]),
                u16::from_le_bytes([evt[10], evt[11]]),
            )
        } else if n >= 11 {
            (u32::from_le_bytes([evt[7], evt[8], evt[9], evt[10]]), 0)
        } else {
            (0, 0)
        }
    }

    pub fn edl_rom_tag(&self) -> u8 {
        if self.edl_rom_ver != 0 {
            let rv = self.edl_rom_ver as u32;
            return (((rv & 0x0F00) >> 4) | (rv & 0x000F)) as u8;
        }
        let sv = self.edl_soc_id;
        (((sv & 0x0F00) >> 4) | (sv & 0x000F)) as u8
    }

    pub fn poll_cmd_response_nb(
        &mut self,
        opcode: u16,
        wait_vse: bool,
        evt_out: &mut [u8; 260],
    ) -> Result<Option<usize>, BtHwError> {
        for _ in 0..32 {
            let Some(n) = self.poll_next_h4_event_nb(evt_out)? else {
                return Ok(None);
            };
            if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_COMPLETE {
                let r_op = u16::from_le_bytes([evt_out[4], evt_out[5]]);
                if r_op == opcode {
                    self.edl_cmd_status_seen = false;
                    let status = evt_out[6];
                    if status != 0 {
                        self.record_evt_err(status, &evt_out[..n]);
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    return Ok(Some(n));
                }
            } else if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_STATUS {
                let r_op = u16::from_le_bytes([evt_out[5], evt_out[6]]);
                if r_op == opcode {
                    let status = evt_out[3];
                    if status != 0 {
                        self.edl_cmd_status_seen = false;
                        self.record_evt_err(status, &evt_out[..n]);
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    if opcode == HCI_VS_EDL_PATCH_CMD && wait_vse {
                        self.edl_cmd_status_seen = true;
                        continue;
                    }
                    return Ok(Some(n));
                }
            } else if opcode == HCI_VS_EDL_PATCH_CMD && n >= 4 && evt_out[1] == HCI_EVT_VENDOR {
                self.edl_cmd_status_seen = false;
                if let Some(err) = Self::edl_exec_error_status(&evt_out[..n]) {
                    self.record_evt_err(err, &evt_out[..n]);
                    return Err(BtHwError::HciCommandFailed(err));
                }
                return Ok(Some(n));
            }
        }
        Ok(None)
    }

    pub fn start_edl_version_probe_nb(&mut self) -> Result<(), BtHwError> {
        self.clear_rx_stream();
        self.last_error = None;
        self.last_err_sub = 0;
        self.last_evt_hdr = 0;
        self.send_hci_cmd_no_wait(HCI_VS_EDL_PATCH_CMD, &[EDL_PATCH_GETVER_REQ])
    }

    pub fn poll_edl_version_rsp_nb(&mut self) -> Result<Option<u32>, BtHwError> {
        let mut evt = [0u8; 260];
        let Some(n) = self.poll_cmd_response_nb(HCI_VS_EDL_PATCH_CMD, true, &mut evt)? else {
            return Ok(None);
        };
        let (soc, rom) = Self::decode_edl_soc_and_rom(&evt[..n]);
        if soc != 0 {
            self.edl_soc_id = soc;
        }
        if rom != 0 {
            self.edl_rom_ver = rom;
        }
        self.stage = BtHwStage::EdlVersionVerified;
        Ok(Some(self.edl_soc_id))
    }

    pub fn start_edl_patch_config_nb(&mut self) -> Result<(), BtHwError> {
        self.clear_rx_stream();
        self.send_hci_cmd_no_wait(HCI_VS_EDL_PATCH_CMD, &[EDL_PATCH_CONFIG_CMD, 0x01, 0x00, 0x00, 0x00])
    }

    pub fn poll_edl_patch_config_rsp_nb(&mut self) -> Result<Option<bool>, BtHwError> {
        let mut evt = [0u8; 260];
        match self.poll_cmd_response_nb(HCI_VS_EDL_PATCH_CMD, true, &mut evt) {
            Ok(Some(_)) => {
                self.last_error = None;
                self.last_err_sub = 0;
                self.last_evt_hdr = 0;
                Ok(Some(true))
            }
            Ok(None) => Ok(None),
            Err(BtHwError::HciCommandFailed(code)) if matches!(code, 0x01 | 0x0C | 0x11 | 0x12) => {
                self.last_error = None;
                self.last_err_sub = 0;
                self.last_evt_hdr = 0;
                Ok(Some(false))
            }
            Err(e) => Err(e),
        }
    }

    pub fn start_switch_baud_3mbps_nb(&mut self) -> Result<bool, BtHwError> {
        self.clear_rx_stream();
        self.transport.set_cts_flow_control(false);
        self.transport.set_manual_rfr(true);
        self.send_hci_cmd_no_wait(HCI_VS_SET_BAUDRATE, &[QCA_BAUDRATE_3000000])?;
        #[cfg(all(not(test), target_arch = "aarch64"))]
        bt_delay_ms(5);
        let ok = self.transport.set_baud_rate_hz(3_000_000);
        self.transport.set_manual_rfr(false);
        if ok {
            self.transport.enable_cts_if_clear();
        }
        Ok(ok)
    }

    pub fn poll_switch_baud_3mbps_rsp_nb(&mut self) -> Result<Option<bool>, BtHwError> {
        let mut evt = [0u8; 260];
        for _ in 0..8 {
            match self.poll_next_h4_event_nb(&mut evt) {
                Ok(None) => return Ok(None),
                Ok(Some(n)) => {
                    if n >= 7 && evt[1] == HCI_EVT_COMMAND_STATUS {
                        if evt[3] != 0 {
                            return Ok(Some(false));
                        }
                        continue;
                    }
                    if n >= 7 && evt[1] == HCI_EVT_COMMAND_COMPLETE {
                        let ok = evt[6] == 0;
                        if ok {
                            self.transport.enable_cts_if_clear();
                        }
                        return Ok(Some(ok));
                    }
                    if n >= 4 && evt[1] == HCI_EVT_VENDOR {
                        // Drain optional companion CC for 0xFC48 if controller emits both VSE and CC.
                        self.drain_rx_nb();
                        if self.rx_len >= 7 && self.rx_buf[0] == H4_EVT && self.rx_buf[1] == HCI_EVT_COMMAND_COMPLETE {
                            let cc_len = 3 + self.rx_buf[2] as usize;
                            if cc_len <= self.rx_len && u16::from_le_bytes([self.rx_buf[4], self.rx_buf[5]]) == HCI_VS_SET_BAUDRATE {
                                self.shift_rx_prefix(cc_len);
                            }
                        }
                        self.transport.enable_cts_if_clear();
                        return Ok(Some(true));
                    }
                }
                Err(BtHwError::InvalidEvent) if self.last_err_sub == 0x00 || self.last_err_sub == 0xFF => {
                    // Single UART line-break glitch across RCG2 clock transition; keep waiting within deadline.
                    self.clear_rx_stream();
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    pub fn fallback_baud_115200(&mut self) {
        let _ = self.transport.set_baud_rate_hz(115_200);
        self.transport.enable_cts_if_clear();
        self.clear_rx_stream();
    }

    /// Resets controller state after an HCI Hardware Error (`0x10`) or SSR reset.
    pub fn handle_remote_restart(&mut self) {
        self.ssr_reset_count = self.ssr_reset_count.wrapping_add(1);
        self.connected_addr = None;
        self.conn_handle = 0;
        self.has_bd_addr = false;
        self.local_bd_addr = [0; 6];
        self.edl_soc_id = 0;
        self.fw_bytes_loaded = 0;
        self.nvm_bytes_loaded = 0;
        self.discovered_count = 0;
        self.ibs_enabled = false;
        self.ibs_tx_awake = false;
        self.discard_rx_rem = 0;
        self.hci_job.active = false;
        self.scan_nb_phase = BtScanNbPhase::Idle;
        self.conn_nb_phase = BtConnNbPhase::Idle;
        self.stage = if self.transport.is_uart_ready() {
            BtHwStage::UartReadyControllerSilent
        } else {
            BtHwStage::Unprobed
        };
    }

    fn send_ibs_wake(&mut self) -> Result<(), BtHwError> {
        if !self.ibs_enabled {
            return Ok(());
        }
        self.transport.tx_bytes(&[IBS_WAKE_IND])?;
        self.ibs_tx_wake_inds = self.ibs_tx_wake_inds.saturating_add(1);
        let mut scratch = [0u8; 32];
        for _ in 0..8 {
            if self.rx_len < self.rx_buf.len() {
                let cap = (self.rx_buf.len() - self.rx_len).min(scratch.len());
                let got = self.transport.rx_bytes(&mut scratch[..cap], 0);
                if got > 0 {
                    self.rx_buf[self.rx_len..self.rx_len + got].copy_from_slice(&scratch[..got]);
                    self.rx_len += got;
                }
            }
            let mut progressed = false;
            while self.rx_len > 0 {
                match self.rx_buf[0] {
                    IBS_WAKE_ACK => {
                        self.shift_rx_prefix(1);
                        self.ibs_tx_awake = true;
                        self.ibs_tx_wake_acks_rx = self.ibs_tx_wake_acks_rx.saturating_add(1);
                        return Ok(());
                    }
                    IBS_WAKE_IND => {
                        self.shift_rx_prefix(1);
                        let _ = self.transport.tx_bytes(&[IBS_WAKE_ACK]);
                        self.ibs_rx_wake_acks = self.ibs_rx_wake_acks.saturating_add(1);
                        progressed = true;
                    }
                    IBS_SLEEP_IND => {
                        self.shift_rx_prefix(1);
                        self.ibs_sleep_inds = self.ibs_sleep_inds.saturating_add(1);
                        progressed = true;
                    }
                    _ => break,
                }
            }
            if !progressed {
                #[cfg(all(not(test), target_arch = "aarch64"))]
                bt_delay_ms(1);
                #[cfg(any(test, not(target_arch = "aarch64")))]
                break;
            }
        }
        Ok(())
    }

    fn read_rx_bytes_with_buf(&mut self, dst: &mut [u8], polls: usize) -> usize {
        let mut filled = 0usize;
        if self.rx_len > 0 && !dst.is_empty() {
            let take = dst.len().min(self.rx_len);
            dst[..take].copy_from_slice(&self.rx_buf[..take]);
            self.shift_rx_prefix(take);
            filled += take;
        }
        if filled < dst.len() {
            filled += self.transport.rx_bytes(&mut dst[filled..], polls);
        }
        filled
    }

    /// Reads one complete H4 Event packet, transparently answering Qualcomm IBS `0xFE`/`0xFD`/`0xFC` bytes
    /// and draining interleaved ACL (`0x02`) / SCO (`0x03`) frames without losing H4 framing sync.
    pub fn read_next_h4_event(&mut self, out: &mut [u8; 260], polls: usize) -> Result<usize, BtHwError> {
        if self.discard_rx_rem > 0 {
            let mut sink = [0u8; 64];
            while self.discard_rx_rem > 0 {
                let want = self.discard_rx_rem.min(sink.len());
                if self.read_rx_bytes_with_buf(&mut sink[..want], polls) < want {
                    return Err(BtHwError::InvalidEvent);
                }
                self.discard_rx_rem -= want;
            }
        }
        let mut b = [0u8; 1];
        for _ in 0..32 {
            if self.read_rx_bytes_with_buf(&mut b, polls) == 0 {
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
                IBS_WAKE_ACK => {
                    self.ibs_tx_awake = true;
                    self.ibs_tx_wake_acks_rx = self.ibs_tx_wake_acks_rx.saturating_add(1);
                }
                H4_ACL => {
                    let mut hdr = [0u8; 4];
                    if self.read_rx_bytes_with_buf(&mut hdr, polls) < 4 {
                        return Err(BtHwError::InvalidEvent);
                    }
                    let mut rem = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
                    let mut sink = [0u8; 64];
                    while rem > 0 {
                        let want = rem.min(sink.len());
                        if self.read_rx_bytes_with_buf(&mut sink[..want], polls) < want {
                            return Err(BtHwError::InvalidEvent);
                        }
                        rem -= want;
                    }
                    self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                }
                H4_SCO => {
                    let mut hdr = [0u8; 3];
                    if self.read_rx_bytes_with_buf(&mut hdr, polls) < 3 {
                        return Err(BtHwError::InvalidEvent);
                    }
                    let mut rem = hdr[2] as usize;
                    let mut sink = [0u8; 64];
                    while rem > 0 {
                        let want = rem.min(sink.len());
                        if self.read_rx_bytes_with_buf(&mut sink[..want], polls) < want {
                            return Err(BtHwError::InvalidEvent);
                        }
                        rem -= want;
                    }
                    self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                }
                H4_EVT => {
                    out[0] = H4_EVT;
                    let mut hdr = [0u8; 2];
                    if self.read_rx_bytes_with_buf(&mut hdr, polls) < 2 {
                        return Err(BtHwError::InvalidEvent);
                    }
                    out[1] = hdr[0];
                    out[2] = hdr[1];
                    let plen = hdr[1] as usize;
                    if 3 + plen > out.len() {
                        return Err(BtHwError::InvalidEvent);
                    }
                    if plen > 0 && self.read_rx_bytes_with_buf(&mut out[3..3 + plen], polls) < plen {
                        return Err(BtHwError::InvalidEvent);
                    }
                    if out[1] == HCI_EVT_HARDWARE_ERROR && plen >= 1 {
                        let hw_err = out[3];
                        self.handle_remote_restart();
                        self.last_error = Some(BtHwError::HciCommandFailed(hw_err));
                        return Err(BtHwError::HciCommandFailed(hw_err));
                    }
                    if out[1] == HCI_EVT_DISCONN_COMPLETE && plen >= 4 && out[3] == 0 {
                        self.connected_addr = None;
                        self.conn_handle = 0;
                        if self.stage == BtHwStage::Connected {
                            self.stage = BtHwStage::HciReady;
                        }
                    }
                    return Ok(3 + plen);
                }
                _ => return Err(BtHwError::InvalidEvent),
            }
        }
        Err(BtHwError::ControllerSilentTimeout)
    }

    pub fn send_hci_cmd_no_wait(&mut self, opcode: u16, params: &[u8]) -> Result<(), BtHwError> {
        if !self.transport.is_uart_ready() {
            return Err(BtHwError::UartNotReady);
        }
        let mut cmd_buf = [0u8; 260];
        let cmd_len = build_h4_cmd(opcode, params, &mut cmd_buf).ok_or(BtHwError::InvalidEvent)?;
        self.send_ibs_wake()?;
        self.transport.tx_bytes(&cmd_buf[..cmd_len])
    }

    pub fn send_hci_cmd_and_wait(&mut self, opcode: u16, params: &[u8], evt_out: &mut [u8; 260]) -> Result<usize, BtHwError> {
        self.send_hci_cmd_and_wait_polls(opcode, params, evt_out, true, 2000)
    }

    pub fn send_hci_cmd_and_wait_opts(
        &mut self,
        opcode: u16,
        params: &[u8],
        evt_out: &mut [u8; 260],
        wait_vse: bool,
    ) -> Result<usize, BtHwError> {
        self.send_hci_cmd_and_wait_polls(opcode, params, evt_out, wait_vse, 2000)
    }

    pub fn send_hci_cmd_and_wait_polls(
        &mut self,
        opcode: u16,
        params: &[u8],
        evt_out: &mut [u8; 260],
        wait_vse: bool,
        polls: usize,
    ) -> Result<usize, BtHwError> {
        self.send_hci_cmd_no_wait(opcode, params)?;

        for _ in 0..32 {
            let n = self.read_next_h4_event(evt_out, polls)?;
            if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_COMPLETE {
                let r_op = u16::from_le_bytes([evt_out[4], evt_out[5]]);
                if r_op == opcode {
                    let status = evt_out[6];
                    if status != 0 {
                        self.record_evt_err(status, &evt_out[..n]);
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    return Ok(n);
                }
            } else if n >= 7 && evt_out[1] == HCI_EVT_COMMAND_STATUS {
                let r_op = u16::from_le_bytes([evt_out[5], evt_out[6]]);
                if r_op == opcode {
                    let status = evt_out[3];
                    if status != 0 {
                        self.record_evt_err(status, &evt_out[..n]);
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    // WCN3990 EDL (0xFC00) sends Command Status followed by HCI_EVT_VENDOR (0xFF);
                    // consume the accompanying vendor event when `wait_vse` is expected.
                    if opcode == HCI_VS_EDL_PATCH_CMD && wait_vse {
                        if let Ok(vn) = self.read_next_h4_event(evt_out, polls) {
                            if vn >= 4 && evt_out[1] == HCI_EVT_VENDOR {
                                if let Some(err) = Self::edl_exec_error_status(&evt_out[..vn]) {
                                    self.record_evt_err(err, &evt_out[..vn]);
                                    return Err(BtHwError::HciCommandFailed(err));
                                }
                                return Ok(vn);
                            }
                        }
                    }
                    return Ok(n);
                }
            } else if opcode == HCI_VS_EDL_PATCH_CMD && n >= 4 && evt_out[1] == HCI_EVT_VENDOR {
                if let Some(err) = Self::edl_exec_error_status(&evt_out[..n]) {
                    self.record_evt_err(err, &evt_out[..n]);
                    return Err(BtHwError::HciCommandFailed(err));
                }
                return Ok(n);
            }
        }
        Err(BtHwError::ControllerSilentTimeout)
    }

    /// Probes chip via `EDL_PATCH_GETVER_REQ` (`0xFC00`), then runs `HCI_RESET` (`0x0C03`) & `READ_BD_ADDR` (`0x1009`).
    pub fn probe_and_initialize(&mut self, seeded_bd_addr: Option<[u8; 6]>) -> Result<BtHwStage, BtHwError> {
        self.probe_and_initialize_core(true, seeded_bd_addr, None, None, false)
    }

    /// Full Cherokee sequence: power rail gate -> EDL GetVer -> `crbtfw*.tlv` + `crnv*.bin` download
    /// -> `HCI_RESET` (`0x0C03`) -> `READ_LOCAL_VERSION` (`0x1001`) -> `READ_BD_ADDR` (`0x1009`)
    /// -> `SET_EVENT_MASK` (`0x0C01`) + `LE_SET_EVENT_MASK` (`0x2001`).
    pub fn probe_full_with_firmware(
        &mut self,
        power_rails_on: bool,
        seeded_bd_addr: Option<[u8; 6]>,
        fw_tlv: Option<&[u8]>,
        nvm_bin: Option<&[u8]>,
    ) -> Result<BtHwStage, BtHwError> {
        self.probe_and_initialize_core(power_rails_on, seeded_bd_addr, fw_tlv, nvm_bin, true)
    }

    /// Sends `EDL_PATCH_GETVER_REQ` (`0xFC00` sub=0x19) and records `edl_soc_id`.
    pub fn edl_query_version(&mut self, polls: usize) -> Result<u32, BtHwError> {
        let mut evt = [0u8; 260];
        let n = self.send_hci_cmd_and_wait_polls(
            HCI_VS_EDL_PATCH_CMD,
            &[EDL_PATCH_GETVER_REQ],
            &mut evt,
            true,
            polls,
        )?;
        let (soc, rom) = Self::decode_edl_soc_and_rom(&evt[..n]);
        if soc != 0 {
            self.edl_soc_id = soc;
        }
        if rom != 0 {
            self.edl_rom_ver = rom;
        }
        self.stage = BtHwStage::EdlVersionVerified;
        Ok(self.edl_soc_id)
    }

    /// Attempts to negotiate 3 Mbps UART speed before bulk firmware TLV upload.
    pub fn try_switch_baud_3mbps(&mut self, fw_len: usize) -> (bool, u8, u32) {
        let mut evt = [0u8; 260];
        let mut switched_3mbps = false;
        let mut oper_baud_code = QCA_BAUDRATE_115200;
        let mut oper_baud_hz = 115_200u32;
        if fw_len > 4096 {
            self.transport.set_cts_flow_control(false);
            self.transport.set_manual_rfr(true);
            if self.send_hci_cmd_no_wait(HCI_VS_SET_BAUDRATE, &[QCA_BAUDRATE_3000000]).is_ok() {
                #[cfg(all(not(test), target_arch = "aarch64"))]
                bt_delay_ms(2);
                if self.transport.set_baud_rate_hz(3_000_000) {
                    self.transport.set_manual_rfr(false);
                    self.transport.enable_cts_if_clear();
                    #[cfg(all(not(test), target_arch = "aarch64"))]
                    bt_delay_ms(5);
                    if let Ok(n) = self.read_next_h4_event(&mut evt, 2500) {
                        if n >= 4 && (evt[1] == HCI_EVT_VENDOR || evt[1] == HCI_EVT_COMMAND_COMPLETE) {
                            switched_3mbps = true;
                            oper_baud_code = QCA_BAUDRATE_3000000;
                            oper_baud_hz = 3_000_000;
                        }
                    }
                } else {
                    self.transport.set_manual_rfr(false);
                }
                if !switched_3mbps {
                    let _ = self.transport.set_baud_rate_hz(115_200);
                    let _ = self.transport.wcn3990_hw_power_pulse();
                    let _ = self.edl_query_version(500);
                    self.transport.enable_cts_if_clear();
                }
            } else {
                self.transport.set_manual_rfr(false);
                self.transport.enable_cts_if_clear();
            }
        }
        (switched_3mbps, oper_baud_code, oper_baud_hz)
    }

    /// Starts non-blocking post-NVM HCI initialization sequence (`EDL BD_ADDR -> Reset -> Info -> Masks -> Discoverable`).
    pub fn start_hci_post_nvm_nb(
        &mut self,
        seeded_bd_addr: Option<[u8; 6]>,
        switched_3mbps: bool,
        extended_hci_init: bool,
    ) {
        self.hci_job = BtPostNvmHciJob {
            active: true,
            waiting_rsp: false,
            step: 0,
            baud_fallback_tried: false,
            switched_3mbps,
            extended: extended_hci_init,
            seeded_bd_addr,
            deadline_ms: 0,
        };
    }

    fn hci_init_step_opcode(&self, step: u8) -> u16 {
        match step {
            0 => HCI_VS_EDL_NVM_ACCESS,
            1 => HCI_OP_RESET,
            2 => HCI_OP_READ_LOCAL_VERSION,
            3 => HCI_OP_READ_BD_ADDR,
            4 => HCI_OP_SET_EVENT_MASK,
            5 => HCI_OP_LE_SET_EVENT_MASK,
            6 => HCI_OP_WRITE_SIMPLE_PAIRING_MODE,
            7 => HCI_OP_WRITE_SCAN_ENABLE,
            8 => HCI_OP_WRITE_CLASS_OF_DEV,
            _ => HCI_OP_WRITE_LOCAL_NAME,
        }
    }

    fn send_hci_init_step_cmd(&mut self, step: u8) -> Result<bool, BtHwError> {
        let mut buf = [0u8; 248];
        let (opcode, params): (u16, &[u8]) = match step {
            0 => {
                if let Some(seeded) = self.hci_job.seeded_bd_addr {
                    if self.hci_job.extended && seeded != [0; 6] {
                        buf[0] = 0x01; // EDL_NVM_ACCESS_SET_REQ_CMD
                        buf[1] = 0x02; // EDL_TAG_ID_BD_ADDR
                        buf[2] = 0x06;
                        buf[3..9].copy_from_slice(&seeded);
                        (HCI_VS_EDL_NVM_ACCESS, &buf[..9])
                    } else {
                        return Ok(false);
                    }
                } else {
                    return Ok(false);
                }
            }
            1 => (HCI_OP_RESET, &[]),
            2 if self.hci_job.extended => (HCI_OP_READ_LOCAL_VERSION, &[]),
            3 => (HCI_OP_READ_BD_ADDR, &[]),
            4 if self.hci_job.extended => (
                HCI_OP_SET_EVENT_MASK,
                &[0xFF, 0xFF, 0xFB, 0xFF, 0x07, 0xF8, 0xBF, 0x3D],
            ),
            5 if self.hci_job.extended => (
                HCI_OP_LE_SET_EVENT_MASK,
                &[0x1F, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            ),
            6 if self.hci_job.extended => (HCI_OP_WRITE_SIMPLE_PAIRING_MODE, &[0x01]),
            7 if self.hci_job.extended => (HCI_OP_WRITE_SCAN_ENABLE, &[0x03]),
            8 if self.hci_job.extended => (HCI_OP_WRITE_CLASS_OF_DEV, &[0x0C, 0x02, 0x5A]),
            9 if self.hci_job.extended => {
                let local_name = b"Moto G60 IndOS";
                buf[..local_name.len()].copy_from_slice(local_name);
                (HCI_OP_WRITE_LOCAL_NAME, &buf[..248])
            }
            _ => return Ok(false),
        };
        let _ = self.send_hci_cmd_no_wait(opcode, params);
        Ok(true)
    }

    fn apply_hci_init_step_rsp(&mut self, step: u8, evt: &[u8]) {
        match step {
            1 => self.stage = BtHwStage::HciResetDone,
            2 if evt.len() >= 15 => {
                self.hci_version = evt[7];
                self.manufacturer = u16::from_le_bytes([evt[11], evt[12]]);
                self.lmp_subversion = u16::from_le_bytes([evt[13], evt[14]]);
            }
            3 if evt.len() >= 13 => {
                self.local_bd_addr.copy_from_slice(&evt[7..13]);
                self.has_bd_addr = true;
            }
            _ => {}
        }
    }

    /// Advances one non-blocking slice of post-NVM HCI setup (`<= 1` UART command/poll per tick).
    /// Returns `Ok(true)` once `BtHwStage::HciReady` is reached, `Ok(false)` while waiting/stepping.
    pub fn poll_hci_post_nvm_step_nb(&mut self, now_ms: u64) -> Result<bool, BtHwError> {
        if !self.hci_job.active {
            return Ok(matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected));
        }
        while self.hci_job.step <= 9 {
            let step = self.hci_job.step;
            if !self.hci_job.waiting_rsp {
                if self.send_hci_init_step_cmd(step)? {
                    self.hci_job.waiting_rsp = true;
                    self.hci_job.deadline_ms = now_ms.saturating_add(if step == 1 { 400 } else { 250 });
                    return Ok(false);
                }
                self.hci_job.step += 1;
                continue;
            }
            let op = self.hci_init_step_opcode(step);
            let mut evt = [0u8; 260];
            match self.poll_cmd_response_nb(op, step == 0, &mut evt) {
                Ok(Some(n)) => {
                    self.apply_hci_init_step_rsp(step, &evt[..n]);
                    self.hci_job.waiting_rsp = false;
                    self.hci_job.step += 1;
                    return Ok(false);
                }
                Ok(None) if now_ms < self.hci_job.deadline_ms => return Ok(false),
                Err(e) if step == 1 => {
                    if self.hci_job.switched_3mbps && !self.hci_job.baud_fallback_tried {
                        self.hci_job.baud_fallback_tried = true;
                        if self.transport.set_baud_rate_hz(115_200) {
                            self.hci_job.waiting_rsp = false;
                            return Ok(false);
                        }
                    }
                    self.hci_job.active = false;
                    if matches!(e, BtHwError::ControllerSilentTimeout) {
                        self.stage = BtHwStage::UartReadyControllerSilent;
                    }
                    self.last_error = Some(e);
                    return Err(e);
                }
                Ok(None) if step == 1 => {
                    if self.hci_job.switched_3mbps && !self.hci_job.baud_fallback_tried {
                        self.hci_job.baud_fallback_tried = true;
                        if self.transport.set_baud_rate_hz(115_200) {
                            self.hci_job.waiting_rsp = false;
                            return Ok(false);
                        }
                    }
                    self.hci_job.active = false;
                    self.stage = BtHwStage::UartReadyControllerSilent;
                    self.last_error = Some(BtHwError::ControllerSilentTimeout);
                    return Err(BtHwError::ControllerSilentTimeout);
                }
                _ => {
                    // Optional extended HCI commands proceed cleanly even on FW quirks
                    self.hci_job.waiting_rsp = false;
                    self.hci_job.step += 1;
                    return Ok(false);
                }
            }
        }
        self.hci_job.active = false;
        self.stage = BtHwStage::HciReady;
        self.ibs_enabled = true;
        Ok(true)
    }

    /// Uploads NVM patch + optional BD_ADDR, issues `HCI_RESET`, and configures discoverable HCI state.
    pub fn finish_nvm_and_hci_init(
        &mut self,
        nvm_bin: Option<&[u8]>,
        seeded_bd_addr: Option<[u8; 6]>,
        oper_baud_code: u8,
        switched_3mbps: bool,
        extended_hci_init: bool,
    ) -> Result<BtHwStage, BtHwError> {
        let mut evt = [0u8; 260];
        if let Some(nvm) = nvm_bin {
            if !nvm.is_empty() {
                let nvm_slice = if nvm.len() <= 4096 && extended_hci_init {
                    let mut patched = [0u8; 4096];
                    let plen = patch_qca_nvm_tags(nvm, &mut patched, oper_baud_code);
                    self.upload_tlv_patch(&patched[..plen])
                } else {
                    self.upload_tlv_patch(nvm)
                };
                match nvm_slice {
                    Ok(_) => self.nvm_bytes_loaded = nvm.len() as u32,
                    Err(e) => {
                        self.last_error = Some(e);
                        return Err(e);
                    }
                }
            }
        }

        if let Some(seeded) = seeded_bd_addr {
            if extended_hci_init && seeded != [0; 6] {
                let mut cmd = [0u8; 9];
                cmd[0] = 0x01; // EDL_NVM_ACCESS_SET_REQ_CMD
                cmd[1] = 0x02; // EDL_TAG_ID_BD_ADDR
                cmd[2] = 0x06;
                cmd[3..9].copy_from_slice(&seeded);
                let _ = self.send_hci_cmd_and_wait(HCI_VS_EDL_NVM_ACCESS, &cmd, &mut evt);
            }
        }

        let mut reset_res = self.send_hci_cmd_and_wait(HCI_OP_RESET, &[], &mut evt);
        if matches!(reset_res, Err(BtHwError::ControllerSilentTimeout)) && switched_3mbps {
            if self.transport.set_baud_rate_hz(115_200) {
                #[cfg(not(test))]
                bt_delay_ms(10);
                reset_res = self.send_hci_cmd_and_wait(HCI_OP_RESET, &[], &mut evt);
            }
        }
        match reset_res {
            Ok(_) => self.stage = BtHwStage::HciResetDone,
            Err(BtHwError::ControllerSilentTimeout) => {
                self.stage = BtHwStage::UartReadyControllerSilent;
                self.last_error = Some(BtHwError::ControllerSilentTimeout);
                return Err(BtHwError::ControllerSilentTimeout);
            }
            Err(e) => {
                self.last_error = Some(e);
                return Err(e);
            }
        }

        if extended_hci_init {
            if let Ok(n) = self.send_hci_cmd_and_wait(HCI_OP_READ_LOCAL_VERSION, &[], &mut evt) {
                if n >= 15 {
                    self.hci_version = evt[7];
                    self.manufacturer = u16::from_le_bytes([evt[11], evt[12]]);
                    self.lmp_subversion = u16::from_le_bytes([evt[13], evt[14]]);
                }
            }
        }

        if let Ok(n) = self.send_hci_cmd_and_wait(HCI_OP_READ_BD_ADDR, &[], &mut evt) {
            if n >= 13 {
                self.local_bd_addr.copy_from_slice(&evt[7..13]);
                self.has_bd_addr = true;
            }
        }

        if extended_hci_init {
            let _ = self.send_hci_cmd_and_wait(
                HCI_OP_SET_EVENT_MASK,
                &[0xFF, 0xFF, 0xFB, 0xFF, 0x07, 0xF8, 0xBF, 0x3D],
                &mut evt,
            );
            let _ = self.send_hci_cmd_and_wait(
                HCI_OP_LE_SET_EVENT_MASK,
                &[0x1F, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
                &mut evt,
            );
            let _ = self.send_hci_cmd_and_wait(HCI_OP_WRITE_SIMPLE_PAIRING_MODE, &[0x01], &mut evt);
            let _ = self.send_hci_cmd_and_wait(HCI_OP_WRITE_SCAN_ENABLE, &[0x03], &mut evt);
            let _ = self.send_hci_cmd_and_wait(HCI_OP_WRITE_CLASS_OF_DEV, &[0x0C, 0x02, 0x5A], &mut evt);
            let mut name_buf = [0u8; 248];
            let local_name = b"Moto G60 IndOS";
            name_buf[..local_name.len()].copy_from_slice(local_name);
            let _ = self.send_hci_cmd_and_wait(HCI_OP_WRITE_LOCAL_NAME, &name_buf, &mut evt);
        }

        self.stage = BtHwStage::HciReady;
        self.ibs_enabled = true;
        Ok(self.stage)
    }

    fn probe_and_initialize_core(
        &mut self,
        power_rails_on: bool,
        seeded_bd_addr: Option<[u8; 6]>,
        fw_tlv: Option<&[u8]>,
        nvm_bin: Option<&[u8]>,
        extended_hci_init: bool,
    ) -> Result<BtHwStage, BtHwError> {
        self.power_rails_on = power_rails_on;
        self.last_error = None;
        self.last_err_sub = 0;
        self.last_evt_hdr = 0;
        self.tlv_dnld_mode = 0;
        self.ibs_enabled = false;
        if !power_rails_on {
            self.stage = BtHwStage::DtbValidated;
            self.last_error = Some(BtHwError::PowerRailOff);
            return Err(BtHwError::PowerRailOff);
        }
        self.stage = BtHwStage::PowerEnabling;
        if !self.transport.is_uart_ready() {
            self.last_error = Some(BtHwError::UartNotReady);
            return Err(BtHwError::UartNotReady);
        }
        if let Err(e) = self.transport.wcn3990_hw_power_pulse() {
            self.last_error = Some(e);
            return Err(e);
        }
        if let Some(mac) = seeded_bd_addr {
            self.local_bd_addr = mac;
            self.has_bd_addr = true;
        }

        let mut edl_res = self.edl_query_version(500);
        if matches!(edl_res, Err(BtHwError::ControllerSilentTimeout)) {
            let _ = self.transport.wcn3990_hw_power_pulse();
            edl_res = self.edl_query_version(500);
        }
        if let Err(e) = edl_res {
            if e == BtHwError::ControllerSilentTimeout {
                self.stage = BtHwStage::UartReadyControllerSilent;
            }
            self.last_error = Some(e);
            return Err(e);
        }

        self.transport.enable_cts_if_clear();
        let (switched_3mbps, oper_baud_code, _oper_baud_hz) =
            self.try_switch_baud_3mbps(fw_tlv.map_or(0, |b| b.len()));

        if let Some(fw) = fw_tlv {
            if !fw.is_empty() {
                self.stage = BtHwStage::FirmwareLoading;
                match self.upload_tlv_patch(fw) {
                    Ok(_) => self.fw_bytes_loaded = fw.len() as u32,
                    Err(e) => {
                        self.last_error = Some(e);
                        return Err(e);
                    }
                }
            }
        }
        self.finish_nvm_and_hci_init(nvm_bin, seeded_bd_addr, oper_baud_code, switched_3mbps, extended_hci_init)
    }

    fn inspect_buffered_edl_errors(&mut self) -> Result<(), BtHwError> {
        let mut pos = 0usize;
        while pos + 3 <= self.rx_len {
            if self.rx_buf[pos] != H4_EVT {
                break;
            }
            let total = 3 + self.rx_buf[pos + 2] as usize;
            if pos + total > self.rx_len {
                break;
            }
            let ev_type = self.rx_buf[pos + 1];
            if ev_type == HCI_EVT_HARDWARE_ERROR && self.rx_buf[pos + 2] >= 1 {
                let hw_err = self.rx_buf[pos + 3];
                let mut frame = [0u8; 16];
                let cp = total.min(frame.len());
                frame[..cp].copy_from_slice(&self.rx_buf[pos..pos + cp]);
                self.shift_rx_prefix(pos + total);
                self.record_evt_err(hw_err, &frame[..cp]);
                self.handle_remote_restart();
                self.last_error = Some(BtHwError::HciCommandFailed(hw_err));
                return Err(BtHwError::HciCommandFailed(hw_err));
            }
            if ev_type == HCI_EVT_VENDOR {
                if let Some(err) = Self::edl_exec_error_status(&self.rx_buf[pos..pos + total]) {
                    let mut frame = [0u8; 32];
                    let cp = total.min(frame.len());
                    frame[..cp].copy_from_slice(&self.rx_buf[pos..pos + cp]);
                    self.shift_rx_prefix(pos + total);
                    self.record_evt_err(err, &frame[..cp]);
                    self.last_error = Some(BtHwError::HciCommandFailed(err));
                    return Err(BtHwError::HciCommandFailed(err));
                }
            } else if ev_type == HCI_EVT_COMMAND_COMPLETE && total >= 7 && self.rx_buf[pos + 6] != 0 {
                let err = self.rx_buf[pos + 6];
                let mut frame = [0u8; 16];
                let cp = total.min(frame.len());
                frame[..cp].copy_from_slice(&self.rx_buf[pos..pos + cp]);
                self.shift_rx_prefix(pos + total);
                self.record_evt_err(err, &frame[..cp]);
                self.last_error = Some(BtHwError::HciCommandFailed(err));
                return Err(BtHwError::HciCommandFailed(err));
            } else if ev_type == HCI_EVT_COMMAND_STATUS && total >= 7 && self.rx_buf[pos + 3] != 0 {
                let err = self.rx_buf[pos + 3];
                let mut frame = [0u8; 16];
                let cp = total.min(frame.len());
                frame[..cp].copy_from_slice(&self.rx_buf[pos..pos + cp]);
                self.shift_rx_prefix(pos + total);
                self.record_evt_err(err, &frame[..cp]);
                self.last_error = Some(BtHwError::HciCommandFailed(err));
                return Err(BtHwError::HciCommandFailed(err));
            }
            pos += total;
        }
        // Prevent buffer overflow while keeping valid queued tail events intact.
        if self.rx_len > 180 {
            let mut drop_n = 0usize;
            while drop_n + 3 <= self.rx_len && self.rx_buf[drop_n] == H4_EVT {
                let total = 3 + self.rx_buf[drop_n + 2] as usize;
                if drop_n + total > self.rx_len {
                    break;
                }
                drop_n += total;
                if self.rx_len - drop_n <= 128 {
                    break;
                }
            }
            self.shift_rx_prefix(drop_n);
        }
        Ok(())
    }

    /// Streams up to `max_chunks` WCN3990 TLV segments (`0xFC00`, sub `0x1E`), advancing `offset` incrementally.
    /// Returns `Ok(true)` when the entire `tlv_blob` is uploaded, or `Ok(false)` if more chunks remain.
    pub fn upload_tlv_batch(
        &mut self,
        tlv_blob: &[u8],
        offset: &mut usize,
        max_chunks: usize,
    ) -> Result<bool, BtHwError> {
        if tlv_blob.is_empty() {
            return Err(BtHwError::NvmPatchRequired);
        }
        if *offset == 0 {
            self.tlv_dnld_mode = parse_qca_tlv_download_mode(tlv_blob).unwrap_or(0);
        }
        let mut evt = [0u8; 260];
        let mut chunks = 0usize;
        while *offset < tlv_blob.len() && chunks < max_chunks {
            let chunk_len = (tlv_blob.len() - *offset).min(MAX_SIZE_PER_TLV_SEGMENT);
            let mut params = [0u8; MAX_SIZE_PER_TLV_SEGMENT + 2];
            params[0] = EDL_PATCH_TLV_REQ;
            params[1] = chunk_len as u8;
            params[2..2 + chunk_len].copy_from_slice(&tlv_blob[*offset..*offset + chunk_len]);
            let is_last = *offset + chunk_len >= tlv_blob.len();
            if is_last || chunk_len < MAX_SIZE_PER_TLV_SEGMENT || self.tlv_dnld_mode == 0 || self.tlv_dnld_mode == 2 {
                // `QCA_SKIP_EVT_NONE` (0), `QCA_SKIP_EVT_CC` (2), and final/short chunks require VSE ack.
                // Final TLV commit triggers patch verification/RAM jump on WCN3990; allow up to 800 ms.
                let polls = if is_last { 8000 } else { 4000 };
                self.send_hci_cmd_and_wait_polls(HCI_VS_EDL_PATCH_CMD, &params[..2 + chunk_len], &mut evt, true, polls)?;
            } else if self.tlv_dnld_mode == 1 {
                // `QCA_SKIP_EVT_VSE` (1): skips trailing VSE; consume CC/CS per segment.
                self.send_hci_cmd_and_wait_polls(HCI_VS_EDL_PATCH_CMD, &params[..2 + chunk_len], &mut evt, false, 4000)?;
            } else {
                // `QCA_SKIP_EVT_VSE_CC` (3): skips both CC/CS and VSE until final chunk.
                self.drain_rx_nb();
                self.inspect_buffered_edl_errors()?;
                self.transport.enable_cts_if_clear();
                self.send_hci_cmd_no_wait(HCI_VS_EDL_PATCH_CMD, &params[..2 + chunk_len])?;
                #[cfg(not(test))]
                bt_delay_us(350);
                self.drain_rx_nb();
                self.inspect_buffered_edl_errors()?;
            }
            *offset += chunk_len;
            chunks += 1;
            #[cfg(not(test))]
            if (chunks & 0x0F) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
            }
        }
        if *offset >= tlv_blob.len() {
            self.stage = BtHwStage::NvmPatchApplied;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Streams WCN3990 Cherokee firmware/NVM TLV segments (`0xFC00`, sub `0x1E`) over SE3 UART.
    pub fn upload_tlv_patch(&mut self, tlv_blob: &[u8]) -> Result<usize, BtHwError> {
        let mut offset = 0usize;
        let _ = self.upload_tlv_batch(tlv_blob, &mut offset, usize::MAX)?;
        Ok(tlv_blob.len().div_ceil(MAX_SIZE_PER_TLV_SEGMENT))
    }

    fn push_discovered_device(&mut self, dev: BtDiscoveredDevice) {
        if !dev.valid {
            return;
        }
        for slot in self.discovered[..self.discovered_count].iter_mut() {
            if slot.valid && slot.bd_addr == dev.bd_addr {
                if slot.name_len == 0 && dev.name_len > 0 {
                    slot.name = dev.name;
                    slot.name_len = dev.name_len;
                }
                slot.rssi_dbm = dev.rssi_dbm;
                slot.is_ble |= dev.is_ble;
                if dev.is_ble {
                    slot.addr_type = dev.addr_type;
                }
                return;
            }
        }
        if self.discovered_count < BT_MAX_DISCOVERED {
            self.discovered[self.discovered_count] = dev;
            self.discovered_count += 1;
        }
    }

    fn ingest_discovery_h4_event(&mut self, evt: &[u8]) {
        let n = evt.len();
        if n < 3 {
            return;
        }
        let evt_code = evt[1];
        if evt_code == HCI_EVT_LE_META && n >= 15 && evt[3] == HCI_LE_SUBEVT_ADV_REPORT {
            let ad_len = evt[13] as usize;
            let mut dev = BtDiscoveredDevice::empty();
            dev.is_ble = true;
            dev.addr_type = evt[6];
            dev.bd_addr.copy_from_slice(&evt[7..13]);
            if 14 + ad_len < n {
                dev.name_len = parse_ble_ad_name(&evt[14..14 + ad_len], &mut dev.name);
                dev.rssi_dbm = evt[14 + ad_len] as i8;
            }
            dev.valid = true;
            self.push_discovered_device(dev);
        } else if (evt_code == HCI_EVT_INQUIRY_RESULT || evt_code == HCI_EVT_INQUIRY_RESULT_RSSI) && n >= 12 {
            let mut dev = BtDiscoveredDevice::empty();
            dev.bd_addr.copy_from_slice(&evt[4..10]);
            if evt_code == HCI_EVT_INQUIRY_RESULT_RSSI && n >= 17 {
                dev.rssi_dbm = evt[16] as i8;
            }
            dev.valid = true;
            self.push_discovered_device(dev);
        } else if evt_code == HCI_EVT_EXTENDED_INQUIRY_RESULT && n >= 18 {
            let mut dev = BtDiscoveredDevice::empty();
            dev.bd_addr.copy_from_slice(&evt[4..10]);
            dev.rssi_dbm = evt[17] as i8;
            dev.name_len = parse_ble_ad_name(&evt[18..n], &mut dev.name);
            dev.valid = true;
            self.push_discovered_device(dev);
        } else if evt_code == HCI_EVT_LE_META && n >= 29 && evt[3] == HCI_LE_SUBEVT_EXT_ADV_REPORT {
            let mut dev = BtDiscoveredDevice::empty();
            dev.is_ble = true;
            dev.addr_type = evt[7];
            dev.bd_addr.copy_from_slice(&evt[8..14]);
            dev.rssi_dbm = evt[19] as i8;
            let data_len = evt[27] as usize;
            if 28 + data_len <= n {
                dev.name_len = parse_ble_ad_name(&evt[28..28 + data_len], &mut dev.name);
            }
            dev.valid = true;
            self.push_discovered_device(dev);
        }
    }

    fn handle_pairing_or_link_h4_event(&mut self, evt: &[u8]) {
        let n = evt.len();
        if n < 3 {
            return;
        }
        match evt[1] {
            HCI_EVT_CONN_REQUEST if n >= 12 => {
                let mut p = [0u8; 7];
                p[0..6].copy_from_slice(&evt[3..9]);
                p[6] = 0x01; // Remain Slave / allow role switch
                let _ = self.send_hci_cmd_no_wait(HCI_OP_ACCEPT_CONN_REQ, &p);
            }
            HCI_EVT_LINK_KEY_REQ if n >= 9 => {
                let _ = self.send_hci_cmd_no_wait(HCI_OP_LINK_KEY_REQ_NEG_REPLY, &evt[3..9]);
            }
            HCI_EVT_IO_CAP_REQ if n >= 9 => {
                let mut rp = [0u8; 9];
                rp[0..6].copy_from_slice(&evt[3..9]);
                rp[6] = 0x03; // NoInputNoOutput
                rp[7] = 0x00;
                rp[8] = 0x04;
                let _ = self.send_hci_cmd_no_wait(HCI_OP_IO_CAP_REQ_REPLY, &rp);
            }
            HCI_EVT_USER_CONFIRM_REQ if n >= 9 => {
                let _ = self.send_hci_cmd_no_wait(HCI_OP_USER_CONFIRM_REQ_REPLY, &evt[3..9]);
            }
            HCI_EVT_PIN_CODE_REQ if n >= 9 => {
                let _ = self.send_hci_cmd_no_wait(HCI_OP_PIN_CODE_REQ_NEG_REPLY, &evt[3..9]);
            }
            HCI_EVT_CONN_COMPLETE if n >= 12 && evt[3] == 0 => {
                self.conn_handle = u16::from_le_bytes([evt[4], evt[5]]);
                let mut bd = [0u8; 6];
                bd.copy_from_slice(&evt[6..12]);
                self.connected_addr = Some(bd);
                self.stage = BtHwStage::Connected;
            }
            HCI_EVT_DISCONN_COMPLETE => {
                self.conn_handle = 0;
                self.connected_addr = None;
                if self.stage == BtHwStage::Connected {
                    self.stage = BtHwStage::HciReady;
                }
            }
            _ => {}
        }
    }

    /// Starts non-blocking BLE + Classic BR/EDR scan without stalling the polled touch loop.
    pub fn start_scan_ble_classic_nb(&mut self, now_ms: u64) -> Result<(), BtHwError> {
        if !matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected) {
            return Err(BtHwError::UartNotReady);
        }
        self.clear_rx_stream();
        self.stage = BtHwStage::Scanning;
        self.discovered = [BtDiscoveredDevice::empty(); BT_MAX_DISCOVERED];
        self.discovered_count = 0;
        let scan_params = [0x01, 0x20, 0x00, 0x20, 0x00, 0x00, 0x00];
        self.send_hci_cmd_no_wait(HCI_OP_LE_SET_SCAN_PARAMS, &scan_params)?;
        self.scan_nb_phase = BtScanNbPhase::WaitLeParamsRsp;
        self.scan_nb_deadline_ms = now_ms.saturating_add(250);
        Ok(())
    }

    /// Advances non-blocking BLE + Classic inquiry scan (`<= 8` UART events per tick).
    /// Returns `Ok(Some(count))` when complete, `Ok(None)` while active.
    pub fn poll_scan_step_nb(&mut self, now_ms: u64) -> Result<Option<usize>, BtHwError> {
        if self.scan_nb_phase == BtScanNbPhase::Idle {
            return Ok(Some(self.discovered_count));
        }
        let mut evt = [0u8; 260];
        match self.scan_nb_phase {
            BtScanNbPhase::Idle => Ok(Some(self.discovered_count)),
            BtScanNbPhase::WaitLeParamsRsp => {
                match self.poll_cmd_response_nb(HCI_OP_LE_SET_SCAN_PARAMS, false, &mut evt) {
                    Ok(Some(_)) => {
                        self.send_hci_cmd_no_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x01, 0x01])?;
                        self.scan_nb_phase = BtScanNbPhase::LeScanning;
                        self.scan_nb_deadline_ms = now_ms.saturating_add(1400);
                        Ok(None)
                    }
                    Ok(None) if now_ms < self.scan_nb_deadline_ms => Ok(None),
                    Ok(None) => {
                        self.stage = BtHwStage::HciReady;
                        self.scan_nb_phase = BtScanNbPhase::Idle;
                        Err(BtHwError::ControllerSilentTimeout)
                    }
                    Err(e) => {
                        self.stage = BtHwStage::HciReady;
                        self.scan_nb_phase = BtScanNbPhase::Idle;
                        self.last_error = Some(e);
                        Err(e)
                    }
                }
            }
            BtScanNbPhase::LeScanning => {
                for _ in 0..8 {
                    match self.poll_next_h4_event_nb(&mut evt) {
                        Ok(Some(n)) => {
                            if evt[1] == HCI_EVT_COMMAND_COMPLETE
                                && n >= 7
                                && u16::from_le_bytes([evt[4], evt[5]]) == HCI_OP_LE_SET_SCAN_ENABLE
                                && evt[6] != 0
                            {
                                self.stage = BtHwStage::HciReady;
                                self.scan_nb_phase = BtScanNbPhase::Idle;
                                self.last_error = Some(BtHwError::HciCommandFailed(evt[6]));
                                return Err(BtHwError::HciCommandFailed(evt[6]));
                            }
                            self.ingest_discovery_h4_event(&evt[..n]);
                        }
                        Ok(None) => break,
                        Err(e) => {
                            self.stage = BtHwStage::HciReady;
                            self.scan_nb_phase = BtScanNbPhase::Idle;
                            self.last_error = Some(e);
                            return Err(e);
                        }
                    }
                }
                if self.discovered_count >= BT_MAX_DISCOVERED || now_ms >= self.scan_nb_deadline_ms {
                    let _ = self.send_hci_cmd_no_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00]);
                    self.scan_nb_phase = BtScanNbPhase::WaitLeDisableRsp;
                    self.scan_nb_deadline_ms = now_ms.saturating_add(250);
                }
                Ok(None)
            }
            BtScanNbPhase::WaitLeDisableRsp => {
                match self.poll_cmd_response_nb(HCI_OP_LE_SET_SCAN_ENABLE, false, &mut evt) {
                    Ok(None) if now_ms < self.scan_nb_deadline_ms && self.discovered_count < BT_MAX_DISCOVERED => {
                        Ok(None)
                    }
                    Ok(Some(_)) | Ok(None) => {
                        if self.discovered_count >= BT_MAX_DISCOVERED {
                            self.stage = BtHwStage::HciReady;
                            self.scan_nb_phase = BtScanNbPhase::Idle;
                            return Ok(Some(self.discovered_count));
                        }
                        if self.send_hci_cmd_no_wait(HCI_OP_INQUIRY, &[0x33, 0x8B, 0x9E, 0x02, 0x08]).is_ok() {
                            self.scan_nb_phase = BtScanNbPhase::ClassicWaitStatus;
                            self.scan_nb_deadline_ms = now_ms.saturating_add(300);
                            return Ok(None);
                        }
                        self.stage = BtHwStage::HciReady;
                        self.scan_nb_phase = BtScanNbPhase::Idle;
                        Ok(Some(self.discovered_count))
                    }
                    Err(e) => {
                        self.stage = BtHwStage::HciReady;
                        self.scan_nb_phase = BtScanNbPhase::Idle;
                        self.last_error = Some(e);
                        Err(e)
                    }
                }
            }
            BtScanNbPhase::ClassicWaitStatus | BtScanNbPhase::ClassicCollecting => {
                for _ in 0..8 {
                    match self.poll_next_h4_event_nb(&mut evt) {
                        Ok(Some(n)) => {
                            if evt[1] == HCI_EVT_INQUIRY_COMPLETE {
                                self.stage = BtHwStage::HciReady;
                                self.scan_nb_phase = BtScanNbPhase::Idle;
                                return Ok(Some(self.discovered_count));
                            }
                            if evt[1] == HCI_EVT_COMMAND_STATUS
                                && n >= 7
                                && u16::from_le_bytes([evt[5], evt[6]]) == HCI_OP_INQUIRY
                            {
                                self.scan_nb_phase = BtScanNbPhase::ClassicCollecting;
                                self.scan_nb_deadline_ms = now_ms.saturating_add(2700);
                                continue;
                            }
                            self.ingest_discovery_h4_event(&evt[..n]);
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
                if self.discovered_count >= BT_MAX_DISCOVERED || now_ms >= self.scan_nb_deadline_ms {
                    self.stage = BtHwStage::HciReady;
                    self.scan_nb_phase = BtScanNbPhase::Idle;
                    return Ok(Some(self.discovered_count));
                }
                Ok(None)
            }
        }
    }

    /// Executes real BLE Active Scan (`LE_SET_SCAN_PARAMS` + `LE_SET_SCAN_ENABLE`) and Classic BT
    /// Inquiry (`0x0401`), decoding genuine `HCI_EVT_LE_META` (`0x3E` / `0x02`/`0x0D`) and Classic
    /// Inquiry Results (`0x02`/`0x22`/`0x2F`).
    pub fn scan_ble_and_classic(&mut self) -> Result<usize, BtHwError> {
        if !matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected) {
            return Err(BtHwError::UartNotReady);
        }
        self.stage = BtHwStage::Scanning;
        self.discovered = [BtDiscoveredDevice::empty(); BT_MAX_DISCOVERED];
        self.discovered_count = 0;

        let mut evt = [0u8; 260];
        let scan_params = [0x01, 0x20, 0x00, 0x20, 0x00, 0x00, 0x00];
        self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_PARAMS, &scan_params, &mut evt)?;
        self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x01, 0x01], &mut evt)?;

        let mut scan_disabled_seen = false;
        for _ in 0..16 {
            let n = match self.read_next_h4_event(&mut evt, 500) {
                Ok(n) => n,
                Err(BtHwError::HciCommandFailed(code)) => return Err(BtHwError::HciCommandFailed(code)),
                Err(_) => break,
            };
            if self.discovered_count >= BT_MAX_DISCOVERED {
                break;
            }
            if evt[1] == HCI_EVT_COMMAND_COMPLETE
                && n >= 7
                && u16::from_le_bytes([evt[4], evt[5]]) == HCI_OP_LE_SET_SCAN_ENABLE
            {
                scan_disabled_seen = true;
                break;
            }
            self.ingest_discovery_h4_event(&evt[..n]);
        }

        if !scan_disabled_seen {
            if let Err(BtHwError::HciCommandFailed(c)) =
                self.send_hci_cmd_and_wait(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00], &mut evt)
            {
                self.handle_remote_restart();
                self.last_error = Some(BtHwError::HciCommandFailed(c));
                return Err(BtHwError::HciCommandFailed(c));
            }
        } else {
            let mut cmd_buf = [0u8; 16];
            if let Some(n) = build_h4_cmd(HCI_OP_LE_SET_SCAN_ENABLE, &[0x00, 0x00], &mut cmd_buf) {
                let _ = self.transport.tx_bytes(&cmd_buf[..n]);
            }
        }

        if self.discovered_count < BT_MAX_DISCOVERED {
            if let Ok(_) = self.send_hci_cmd_and_wait(HCI_OP_INQUIRY, &[0x33, 0x8B, 0x9E, 0x02, 0x08], &mut evt) {
                for _ in 0..12 {
                    if self.discovered_count >= BT_MAX_DISCOVERED {
                        break;
                    }
                    let Ok(n) = self.read_next_h4_event(&mut evt, 2500) else {
                        break;
                    };
                    if evt[1] == HCI_EVT_INQUIRY_COMPLETE {
                        break;
                    }
                    self.ingest_discovery_h4_event(&evt[..n]);
                }
            }
        }

        self.stage = BtHwStage::HciReady;
        Ok(self.discovered_count)
    }

    /// Drains asynchronous HCI events (Disconnection Complete, Hardware Error, Connection Complete).
    pub fn poll_async_events(&mut self, max_events: usize) -> Result<usize, BtHwError> {
        let mut evt = [0u8; 260];
        let mut handled = 0usize;
        for _ in 0..max_events {
            match self.read_next_h4_event(&mut evt, 64) {
                Ok(_) => handled += 1,
                Err(BtHwError::ControllerSilentTimeout) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(handled)
    }

    /// Starts non-blocking Classic BR/EDR or BLE connection without blocking the touch loop.
    pub fn start_connect_nb(
        &mut self,
        addr: [u8; 6],
        is_ble: bool,
        peer_addr_type: u8,
        now_ms: u64,
    ) -> Result<(), BtHwError> {
        if self.stage != BtHwStage::HciReady {
            return Err(BtHwError::UartNotReady);
        }
        self.clear_rx_stream();
        self.stage = BtHwStage::Connecting;
        self.conn_nb_target = addr;
        self.conn_nb_deadline_ms = now_ms.saturating_add(6000);
        if is_ble {
            let mut p = [0u8; 25];
            p[0..2].copy_from_slice(&0x0060u16.to_le_bytes());
            p[2..4].copy_from_slice(&0x0030u16.to_le_bytes());
            p[5] = peer_addr_type;
            p[6..12].copy_from_slice(&addr);
            p[13..15].copy_from_slice(&0x0018u16.to_le_bytes());
            p[15..17].copy_from_slice(&0x0028u16.to_le_bytes());
            p[19..21].copy_from_slice(&0x00C8u16.to_le_bytes());
            self.send_hci_cmd_no_wait(HCI_OP_LE_CREATE_CONN, &p)?;
            self.conn_nb_phase = BtConnNbPhase::LeWaitComplete;
        } else {
            let mut params = [0u8; 13];
            params[0..6].copy_from_slice(&addr);
            params[6..8].copy_from_slice(&0xCC18u16.to_le_bytes());
            self.send_hci_cmd_no_wait(HCI_OP_CREATE_CONN, &params)?;
            self.conn_nb_phase = BtConnNbPhase::ClassicWaitComplete;
        }
        Ok(())
    }

    /// Polls pending Classic/BLE connection completion non-blockingly (`<= 8` UART frames).
    pub fn poll_connect_step_nb(&mut self, now_ms: u64) -> Result<Option<()>, BtHwError> {
        if self.conn_nb_phase == BtConnNbPhase::Idle {
            return Ok(Some(()));
        }
        let mut evt = [0u8; 260];
        for _ in 0..8 {
            match self.poll_next_h4_event_nb(&mut evt) {
                Ok(Some(n)) => {
                    if evt[1] == HCI_EVT_COMMAND_STATUS && n >= 7 && evt[3] != 0 {
                        let status = evt[3];
                        self.stage = BtHwStage::HciReady;
                        self.conn_nb_phase = BtConnNbPhase::Idle;
                        self.last_error = Some(BtHwError::HciCommandFailed(status));
                        return Err(BtHwError::HciCommandFailed(status));
                    }
                    if self.conn_nb_phase == BtConnNbPhase::LeWaitComplete
                        && evt[1] == HCI_EVT_LE_META
                        && n >= 7
                        && evt[3] == HCI_LE_SUBEVT_CONN_COMPLETE
                    {
                        let status = evt[4];
                        if status != 0 {
                            self.stage = BtHwStage::HciReady;
                            self.conn_nb_phase = BtConnNbPhase::Idle;
                            self.last_error = Some(BtHwError::HciCommandFailed(status));
                            return Err(BtHwError::HciCommandFailed(status));
                        }
                        self.conn_handle = u16::from_le_bytes([evt[5], evt[6]]);
                        self.connected_addr = Some(self.conn_nb_target);
                        self.stage = BtHwStage::Connected;
                        self.conn_nb_phase = BtConnNbPhase::Idle;
                        return Ok(Some(()));
                    }
                    if self.conn_nb_phase == BtConnNbPhase::ClassicWaitComplete
                        && evt[1] == HCI_EVT_CONN_COMPLETE
                        && n >= 10
                    {
                        let status = evt[3];
                        if status != 0 {
                            self.stage = BtHwStage::HciReady;
                            self.conn_nb_phase = BtConnNbPhase::Idle;
                            self.last_error = Some(BtHwError::HciCommandFailed(status));
                            return Err(BtHwError::HciCommandFailed(status));
                        }
                        self.conn_handle = u16::from_le_bytes([evt[4], evt[5]]);
                        self.connected_addr = Some(self.conn_nb_target);
                        self.stage = BtHwStage::Connected;
                        self.conn_nb_phase = BtConnNbPhase::Idle;
                        return Ok(Some(()));
                    }
                    self.handle_pairing_or_link_h4_event(&evt[..n]);
                }
                Ok(None) => break,
                Err(e) => {
                    self.stage = BtHwStage::HciReady;
                    self.conn_nb_phase = BtConnNbPhase::Idle;
                    self.last_error = Some(e);
                    return Err(e);
                }
            }
        }
        if now_ms >= self.conn_nb_deadline_ms {
            self.stage = BtHwStage::HciReady;
            self.conn_nb_phase = BtConnNbPhase::Idle;
            self.last_error = Some(BtHwError::ControllerSilentTimeout);
            return Err(BtHwError::ControllerSilentTimeout);
        }
        Ok(None)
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
        let mut handle: u16 = 0x0001;
        match self.send_hci_cmd_and_wait(HCI_OP_CREATE_CONN, &params, &mut evt) {
            Ok(_) => {
                if evt[1] == HCI_EVT_COMMAND_STATUS {
                    let mut completed = false;
                    for _ in 0..32 {
                        match self.read_next_h4_event(&mut evt, 2500) {
                            Ok(n) if evt[1] == HCI_EVT_CONN_COMPLETE && n >= 10 => {
                                let status = evt[3];
                                if status != 0 {
                                    self.stage = BtHwStage::HciReady;
                                    self.last_error = Some(BtHwError::HciCommandFailed(status));
                                    return Err(BtHwError::HciCommandFailed(status));
                                }
                                handle = u16::from_le_bytes([evt[4], evt[5]]);
                                completed = true;
                                break;
                            }
                            Ok(n) => {
                                self.handle_pairing_or_link_h4_event(&evt[..n]);
                                continue;
                            }
                            Err(e) => {
                                self.stage = BtHwStage::HciReady;
                                self.last_error = Some(e);
                                return Err(e);
                            }
                        }
                    }
                    if !completed {
                        self.stage = BtHwStage::HciReady;
                        self.last_error = Some(BtHwError::ControllerSilentTimeout);
                        return Err(BtHwError::ControllerSilentTimeout);
                    }
                }
            }
            Err(e) => {
                self.stage = BtHwStage::HciReady;
                self.last_error = Some(e);
                return Err(e);
            }
        }
        self.conn_handle = handle;
        self.connected_addr = Some(addr);
        self.stage = BtHwStage::Connected;
        Ok(())
    }

    /// Pumps pending inbound HCI events non-blockingly (`<= max_events`, `0` spin waits).
    pub fn pump_idle_hci_events(&mut self, max_events: usize) -> usize {
        if !matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected) {
            return 0;
        }
        let mut evt = [0u8; 260];
        let mut handled = 0usize;
        for _ in 0..max_events {
            let Ok(Some(n)) = self.poll_next_h4_event_nb(&mut evt) else {
                break;
            };
            if n < 3 {
                continue;
            }
            handled += 1;
            self.handle_pairing_or_link_h4_event(&evt[..n]);
        }
        handled
    }

    pub fn le_connect_device(&mut self, addr: [u8; 6], peer_addr_type: u8) -> Result<(), BtHwError> {
        if self.stage != BtHwStage::HciReady {
            return Err(BtHwError::UartNotReady);
        }
        self.stage = BtHwStage::Connecting;
        let mut p = [0u8; 25];
        p[0..2].copy_from_slice(&0x0060u16.to_le_bytes()); // scan_interval
        p[2..4].copy_from_slice(&0x0030u16.to_le_bytes()); // scan_window
        p[5] = peer_addr_type;
        p[6..12].copy_from_slice(&addr);
        p[13..15].copy_from_slice(&0x0018u16.to_le_bytes()); // conn_interval_min
        p[15..17].copy_from_slice(&0x0028u16.to_le_bytes()); // conn_interval_max
        p[19..21].copy_from_slice(&0x00C8u16.to_le_bytes()); // supervision_timeout
        let mut evt = [0u8; 260];
        let mut handle: u16 = 0x0001;
        match self.send_hci_cmd_and_wait(HCI_OP_LE_CREATE_CONN, &p, &mut evt) {
            Ok(_) => {
                if evt[1] == HCI_EVT_COMMAND_STATUS {
                    let mut completed = false;
                    for _ in 0..12 {
                        match self.read_next_h4_event(&mut evt, 2500) {
                            Ok(n) if evt[1] == HCI_EVT_LE_META && n >= 7 && evt[3] == HCI_LE_SUBEVT_CONN_COMPLETE => {
                                let status = evt[4];
                                if status != 0 {
                                    self.stage = BtHwStage::HciReady;
                                    self.last_error = Some(BtHwError::HciCommandFailed(status));
                                    return Err(BtHwError::HciCommandFailed(status));
                                }
                                handle = u16::from_le_bytes([evt[5], evt[6]]);
                                completed = true;
                                break;
                            }
                            Ok(_) => continue,
                            Err(e) => {
                                self.stage = BtHwStage::HciReady;
                                self.last_error = Some(e);
                                return Err(e);
                            }
                        }
                    }
                    if !completed {
                        self.stage = BtHwStage::HciReady;
                        self.last_error = Some(BtHwError::ControllerSilentTimeout);
                        return Err(BtHwError::ControllerSilentTimeout);
                    }
                }
            }
            Err(e) => {
                self.stage = BtHwStage::HciReady;
                self.last_error = Some(e);
                return Err(e);
            }
        }
        self.conn_handle = handle;
        self.connected_addr = Some(addr);
        self.stage = BtHwStage::Connected;
        Ok(())
    }

    pub fn disconnect_device(&mut self) -> Result<(), BtHwError> {
        if self.stage != BtHwStage::Connected {
            return Ok(());
        }
        let h = self.conn_handle.max(1).to_le_bytes();
        let _ = self.send_hci_cmd_no_wait(HCI_OP_DISCONNECT, &[h[0], h[1], 0x13]);
        self.conn_handle = 0;
        self.connected_addr = None;
        self.conn_nb_phase = BtConnNbPhase::Idle;
        self.l2cap_rx_head = 0;
        self.l2cap_rx_tail = 0;
        self.l2cap_rx_count = 0;
        self.acl_reasm_len = 0;
        self.acl_reasm_target = 0;
        self.stage = BtHwStage::HciReady;
        Ok(())
    }

    fn ingest_connected_acl_frag(&mut self, pb_flag: u8, total: usize) {
        let plen = total.saturating_sub(5);
        if pb_flag == crate::drivers::bt_obex::HCI_ACL_PB_FIRST_FLUSHABLE || pb_flag == 0x00 {
            self.acl_reasm_len = 0;
            self.acl_reasm_target = 0;
            if plen < 4 {
                self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                return;
            }
            let l2_len = u16::from_le_bytes([self.rx_buf[5], self.rx_buf[6]]) as usize;
            let expected = 4 + l2_len;
            if expected > self.acl_reasm_buf.len() || plen > expected {
                self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                return;
            }
            self.acl_reasm_buf[..plen].copy_from_slice(&self.rx_buf[5..total]);
            self.acl_reasm_len = plen;
            self.acl_reasm_target = expected;
        } else if pb_flag == crate::drivers::bt_obex::HCI_ACL_PB_CONTINUING && self.acl_reasm_target > 0 {
            let next = self.acl_reasm_len.saturating_add(plen);
            if next > self.acl_reasm_target || next > self.acl_reasm_buf.len() {
                self.acl_reasm_len = 0;
                self.acl_reasm_target = 0;
                self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
                return;
            }
            self.acl_reasm_buf[self.acl_reasm_len..next].copy_from_slice(&self.rx_buf[5..total]);
            self.acl_reasm_len = next;
        } else {
            self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
            return;
        }

        if self.acl_reasm_target > 0 && self.acl_reasm_len >= self.acl_reasm_target {
            let pdu_len = self.acl_reasm_target;
            if (self.l2cap_rx_count as usize) < self.l2cap_rx_pdus.len() {
                let idx = self.l2cap_rx_tail as usize;
                self.l2cap_rx_pdus[idx][..pdu_len].copy_from_slice(&self.acl_reasm_buf[..pdu_len]);
                self.l2cap_rx_lens[idx] = pdu_len as u16;
                self.l2cap_rx_tail = ((self.l2cap_rx_tail + 1) as usize % self.l2cap_rx_pdus.len()) as u8;
                self.l2cap_rx_count += 1;
                self.acl_rx_pdus = self.acl_rx_pdus.saturating_add(1);
            } else {
                self.acl_rx_discarded = self.acl_rx_discarded.saturating_add(1);
            }
            self.acl_reasm_len = 0;
            self.acl_reasm_target = 0;
        }
    }

    /// Transmits a complete L2CAP PDU over H4_ACL, segmenting across `HCI_ACL_MAX_FRAG_BYTES` (`251B`).
    pub fn send_acl_l2cap(&mut self, l2cap_pdu: &[u8]) -> Result<(), BtHwError> {
        if !self.transport.is_uart_ready() {
            return Err(BtHwError::UartNotReady);
        }
        if self.stage != BtHwStage::Connected || self.conn_handle == 0 {
            return Err(BtHwError::UartNotReady);
        }
        if l2cap_pdu.is_empty() || l2cap_pdu.len() > crate::drivers::bt_obex::L2CAP_MAX_PDU {
            return Err(BtHwError::InvalidEvent);
        }
        let h_lo = (self.conn_handle & 0xFF) as u8;
        let h_hi_base = ((self.conn_handle >> 8) & 0x0F) as u8;
        let mut offset = 0usize;
        let mut first = true;
        let mut pkt = [0u8; 5 + crate::drivers::bt_obex::HCI_ACL_MAX_FRAG_BYTES];
        while offset < l2cap_pdu.len() {
            let chunk = (l2cap_pdu.len() - offset).min(crate::drivers::bt_obex::HCI_ACL_MAX_FRAG_BYTES);
            let pb = if first {
                crate::drivers::bt_obex::HCI_ACL_PB_FIRST_FLUSHABLE
            } else {
                crate::drivers::bt_obex::HCI_ACL_PB_CONTINUING
            };
            pkt[0] = H4_ACL;
            pkt[1] = h_lo;
            pkt[2] = h_hi_base | (pb << 4);
            pkt[3..5].copy_from_slice(&(chunk as u16).to_le_bytes());
            pkt[5..5 + chunk].copy_from_slice(&l2cap_pdu[offset..offset + chunk]);
            self.send_ibs_wake()?;
            self.transport.tx_bytes(&pkt[..5 + chunk])?;
            self.acl_tx_packets = self.acl_tx_packets.saturating_add(1);
            offset += chunk;
            first = false;
        }
        Ok(())
    }

    pub fn pop_rx_l2cap_pdu(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.l2cap_rx_count == 0 {
            return None;
        }
        let idx = self.l2cap_rx_head as usize;
        let len = self.l2cap_rx_lens[idx] as usize;
        if out.len() < len {
            return None;
        }
        out[..len].copy_from_slice(&self.l2cap_rx_pdus[idx][..len]);
        self.l2cap_rx_head = ((self.l2cap_rx_head + 1) as usize % self.l2cap_rx_pdus.len()) as u8;
        self.l2cap_rx_count -= 1;
        Some(len)
    }

    pub fn pump_connected_rx_nb(&mut self, max_steps: usize) -> Result<usize, BtHwError> {
        let mut evt = [0u8; 260];
        let mut drained = 0usize;
        for _ in 0..max_steps {
            match self.poll_next_h4_event_nb(&mut evt) {
                Ok(Some(_)) => drained += 1,
                Ok(None) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(drained)
    }

    pub fn set_discoverable_scan_enable(&mut self, discoverable: bool) -> Result<(), BtHwError> {
        if !matches!(self.stage, BtHwStage::HciReady | BtHwStage::Connected) {
            return Err(BtHwError::UartNotReady);
        }
        // 0x03 = Inquiry Scan + Page Scan enabled, 0x02 = Page Scan enabled only
        let mode = if discoverable { 0x03 } else { 0x02 };
        self.send_hci_cmd_no_wait(HCI_OP_WRITE_SCAN_ENABLE, &[mode])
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

    #[test]
    fn wcn3990_power_gate_tlv_firmware_and_full_hci_init() {
        let mut off_bt = Wcn3990BtController::new(MockBtUart::new(true));
        assert_eq!(
            off_bt.probe_full_with_firmware(false, None, None, None),
            Err(BtHwError::PowerRailOff)
        );
        assert_eq!(off_bt.stage, BtHwStage::DtbValidated);

        let mut uart = MockBtUart::new(true);
        // 1. EDL GetVer
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 8, 1, 0x00, 0xFC, 0x00, 0x20, 0x01, 0x03, 0x00]);
        // 2. TLV fw chunk + nvm chunk CCs
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x00, 0xFC, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x00, 0xFC, 0x00]);
        // 3. HCI_RESET + READ_LOCAL_VERSION(HCI 10 / 5.1) + READ_BD_ADDR + SET_EVENT_MASK + LE_SET_EVENT_MASK
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x03, 0x0C, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 12, 1, 0x01, 0x10, 0x00, 10, 0x01, 0x00, 10, 0x1D, 0x00, 0x21, 0x39]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 10, 1, 0x09, 0x10, 0x00, 0xCC, 0xB2, 0xAA, 0x95, 0x58, 0xC8]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x01, 0x0C, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x01, 0x20, 0x00]);

        let mut bt = Wcn3990BtController::new(uart);
        let stage = bt
            .probe_full_with_firmware(true, None, Some(b"TLV_FW_CHUNK"), Some(b"NVM_CFG"))
            .expect("full init");
        assert_eq!(stage, BtHwStage::HciReady);
        assert_eq!(bt.fw_bytes_loaded, 12);
        assert_eq!(bt.nvm_bytes_loaded, 7);
        assert_eq!(bt.hci_version, 10);
        assert_eq!(bt.manufacturer, 0x001D);
        assert!(bt.has_bd_addr);
    }

    #[test]
    fn wcn3990_async_conn_complete_disconn_and_hw_error_ssr_recovery() {
        let mut uart = MockBtUart::new(true);
        // Boot init (EDL + Reset + BD_ADDR)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 8, 1, 0x00, 0xFC, 0x00, 0x20, 0x01, 0x03, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x03, 0x0C, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 10, 1, 0x09, 0x10, 0x00, 0xCC, 0xB2, 0xAA, 0x95, 0x58, 0xC8]);
        // LE_CREATE_CONN -> COMMAND_STATUS(0x0F, op=0x200D) then LE_META(0x3E, sub=0x01, status=0)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x0D, 0x20]);
        uart.push(&[H4_EVT, HCI_EVT_LE_META, 6, HCI_LE_SUBEVT_CONN_COMPLETE, 0x00, 0x01, 0x00, 0x00, 0x00]);
        // Async DISCONN_COMPLETE(0x05, status=0, handle=1, reason=0x13)
        uart.push(&[H4_EVT, HCI_EVT_DISCONN_COMPLETE, 4, 0x00, 0x01, 0x00, 0x13]);
        // Async HARDWARE_ERROR(0x10, code=0x2A)
        uart.push(&[H4_EVT, HCI_EVT_HARDWARE_ERROR, 1, 0x2A]);

        let mut bt = Wcn3990BtController::new(uart);
        assert_eq!(bt.probe_and_initialize(None), Ok(BtHwStage::HciReady));

        let target = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        assert_eq!(bt.le_connect_device(target, 0), Ok(()));
        assert_eq!(bt.stage, BtHwStage::Connected);
        assert_eq!(bt.connected_addr, Some(target));

        // First async event is DISCONN_COMPLETE -> returns Ok(1) then HARDWARE_ERROR -> Err(HciCommandFailed(0x2A))
        let res = bt.poll_async_events(4);
        assert_eq!(res, Err(BtHwError::HciCommandFailed(0x2A)));
        assert_eq!(bt.ssr_reset_count, 1);
        assert_eq!(bt.stage, BtHwStage::UartReadyControllerSilent);
        assert_eq!(bt.connected_addr, None);
    }

    #[test]
    fn wcn3990_edl_command_status_and_vendor_event_tlv_upload() {
        let mut uart = MockBtUart::new(true);
        // 1. EDL_PATCH_GETVER_REQ -> COMMAND_STATUS(0x0F, op=0xFC00, status=0) + HCI_EVT_VENDOR(0xFF, EDL_PATCH_VER_RES_EVT=0x02)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x00, 0xFC]);
        uart.push(&[
            H4_EVT, HCI_EVT_VENDOR, 13, EDL_PATCH_VER_RES_EVT,
            0x08, 0x00, 0x00, 0x00, // prod_id
            0x32, 0x00,             // patch_ver
            0x02, 0x03,             // rom_ver
            0x44, 0x01, 0x00, 0x40, // soc_id = 0x4000_0144
        ]);
        // 2. TLV fw chunk -> COMMAND_STATUS + HCI_EVT_VENDOR(0xFF, EDL_CMD_REQ_RES_EVT=0x00, seq/sub=0, status=0)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x00, 0xFC]);
        uart.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x1E, 0x00]);
        // 3. TLV nvm chunk -> direct HCI_EVT_VENDOR(0xFF, EDL_CMD_REQ_RES_EVT=0x00, sub=0x1E, status=0)
        uart.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x1E, 0x00]);
        // 4. HCI_RESET + READ_LOCAL_VERSION + READ_BD_ADDR + SET_EVENT_MASK + LE_SET_EVENT_MASK
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x03, 0x0C, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 12, 1, 0x01, 0x10, 0x00, 10, 0x01, 0x00, 10, 0x1D, 0x00, 0x21, 0x39]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 10, 1, 0x09, 0x10, 0x00, 0xCC, 0xB2, 0xAA, 0x95, 0x58, 0xC8]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x01, 0x0C, 0x00]);
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x01, 0x20, 0x00]);

        let mut bt = Wcn3990BtController::new(uart);
        let stage = bt
            .probe_full_with_firmware(true, None, Some(b"QCA_TLV_FW"), Some(b"QCA_NVM"))
            .expect("VSE EDL init");
        assert_eq!(stage, BtHwStage::HciReady);
        assert_eq!(bt.edl_soc_id, 0x4000_0144);
        assert_eq!(bt.fw_bytes_loaded, 10);
        assert_eq!(bt.nvm_bytes_loaded, 7);
    }

    #[test]
    fn wcn3990_skip_evt_vse_cc_multi_chunk_patch_and_nvm_upload() {
        let mut uart = MockBtUart::new(true);
        // Build a valid 300-byte QCA `TLV_TYPE_PATCH` container (`type_len` = (296 << 8) | 1, `download_mode` at [14] = 3 = QCA_SKIP_EVT_VSE_CC)
        let mut tlv = [0xAAu8; 300];
        let tl = ((296u32) << 8) | 0x01;
        tlv[0..4].copy_from_slice(&tl.to_le_bytes());
        tlv[14] = 3; // QCA_SKIP_EVT_VSE_CC
        assert_eq!(parse_qca_tlv_download_mode(&tlv), Some(3));

        // Only 1 CommandStatus + VendorEvent pushed for the final chunk (chunk 1 of 2 skips ACKs cleanly!)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x00, 0xFC]);
        uart.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x1E, 0x00]);

        let mut bt = Wcn3990BtController::new(uart);
        let chunks = bt.upload_tlv_patch(&tlv).expect("multi-chunk skip_evt_vse_cc patch");
        assert_eq!(chunks, 2);
        assert_eq!(bt.tlv_dnld_mode, 3);
        assert_eq!(bt.stage, BtHwStage::NvmPatchApplied);

        // Also verify mode 2 (QCA_SKIP_EVT_CC) consumes per-chunk VSE events without CommandStatus
        let mut uart2 = MockBtUart::new(true);
        tlv[14] = 2;
        uart2.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x1E, 0x00]);
        uart2.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x1E, 0x00]);
        let mut bt2 = Wcn3990BtController::new(uart2);
        assert_eq!(bt2.upload_tlv_patch(&tlv).unwrap(), 2);
        assert_eq!(bt2.edl_rom_tag(), 0);
        // Verify ROM tag calculation (0x0201 -> 0x21 for crbtfw21.tlv / crnv21.bin)
        bt2.edl_rom_ver = 0x0201;
        assert_eq!(bt2.edl_rom_tag(), 0x21);
    }

    #[test]
    fn wcn3990_nonblocking_h4_ibs_partial_frame_and_edl_rsp() {
        let uart = MockBtUart::new(true);
        let mut bt = Wcn3990BtController::new(uart);
        bt.start_edl_version_probe_nb().expect("edl tx");
        assert_eq!(bt.poll_edl_version_rsp_nb().unwrap(), None);

        // Push partial Command Status + IBS wake/sleep interleaved + split vendor event
        bt.transport.push(&[IBS_WAKE_IND, H4_EVT, HCI_EVT_COMMAND_STATUS]);
        assert_eq!(bt.poll_edl_version_rsp_nb().unwrap(), None);
        assert_eq!(bt.ibs_rx_wake_acks, 1);

        bt.transport.push(&[4, 0x00, 1, 0x00, 0xFC, IBS_SLEEP_IND, H4_EVT, HCI_EVT_VENDOR, 13]);
        assert_eq!(bt.poll_edl_version_rsp_nb().unwrap(), None);
        assert_eq!(bt.ibs_sleep_inds, 1);

        bt.transport.push(&[
            EDL_PATCH_VER_RES_EVT,
            0x08, 0x00, 0x00, 0x00,
            0x32, 0x00,
            0x02, 0x03,
            0x44, 0x01, 0x00, 0x40,
        ]);
        let soc = bt.poll_edl_version_rsp_nb().unwrap().expect("edl done");
        assert_eq!(soc, 0x4000_0144);
        assert_eq!(bt.stage, BtHwStage::EdlVersionVerified);
    }

    #[test]
    fn wcn3990_nonblocking_post_nvm_hci_scan_and_connect() {
        let mut uart = MockBtUart::new(true);
        // Step 1..9 post-NVM HCI CommandComplete responses (no seeded bd_addr -> steps 1..=9)
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x03, 0x0C, 0x00]); // Reset
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 12, 1, 0x01, 0x10, 0x00, 10, 0x01, 0x00, 10, 0x1D, 0x00, 0x21, 0x39]); // LocalVer
        uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 10, 1, 0x09, 0x10, 0x00, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]); // ReadBdAddr
        for op in [HCI_OP_SET_EVENT_MASK, HCI_OP_LE_SET_EVENT_MASK, HCI_OP_WRITE_SIMPLE_PAIRING_MODE, HCI_OP_WRITE_SCAN_ENABLE, HCI_OP_WRITE_CLASS_OF_DEV, HCI_OP_WRITE_LOCAL_NAME] {
            let b = op.to_le_bytes();
            uart.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, b[0], b[1], 0x00]);
        }

        let mut bt = Wcn3990BtController::new(uart);
        bt.start_hci_post_nvm_nb(None, false, true);
        let mut ready = false;
        let mut t = 100u64;
        for _ in 0..32 {
            t += 20;
            if bt.poll_hci_post_nvm_step_nb(t).unwrap() {
                ready = true;
                break;
            }
        }
        assert!(ready);
        assert_eq!(bt.stage, BtHwStage::HciReady);
        assert_eq!(bt.local_bd_addr, [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);

        // Async LE scan -> 1 LE Adv Report -> Disable LE -> Inquiry timeout/complete
        bt.start_scan_ble_classic_nb(t).unwrap();
        let sp = HCI_OP_LE_SET_SCAN_PARAMS.to_le_bytes();
        let se = HCI_OP_LE_SET_SCAN_ENABLE.to_le_bytes();
        bt.transport.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, sp[0], sp[1], 0x00]);
        assert_eq!(bt.poll_scan_step_nb(t + 20).unwrap(), None);
        bt.transport.push(&[
            H4_EVT, HCI_EVT_LE_META, 18, HCI_LE_SUBEVT_ADV_REPORT, 1, 0x00, 0x01,
            0x11, 0x22, 0x33, 0x44, 0x55, 0x66,
            6, 5, 0x09, b'I', b'n', b'd', b'B', (-48i8) as u8,
        ]);
        assert_eq!(bt.poll_scan_step_nb(t + 1600).unwrap(), None); // finishes LE phase and sends disable
        bt.transport.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, se[0], se[1], 0x00]);
        assert_eq!(bt.poll_scan_step_nb(t + 1620).unwrap(), None); // starts Classic Inquiry
        bt.transport.push(&[H4_EVT, HCI_EVT_INQUIRY_COMPLETE, 1, 0x00]);
        let cnt = bt.poll_scan_step_nb(t + 1640).unwrap().expect("scan finished");
        assert_eq!(cnt, 1);
        assert_eq!(bt.discovered[0].name_str(), "IndB");

        // Async LE connect
        bt.start_connect_nb([0x11, 0x22, 0x33, 0x44, 0x55, 0x66], true, 0x01, t + 1700).unwrap();
        assert_eq!(bt.poll_connect_step_nb(t + 1720).unwrap(), None);
        bt.transport.push(&[H4_EVT, HCI_EVT_LE_META, 5, HCI_LE_SUBEVT_CONN_COMPLETE, 0x00, 0x22, 0x00, 0x00]);
        assert_eq!(bt.poll_connect_step_nb(t + 1740).unwrap(), Some(()));
        assert_eq!(bt.stage, BtHwStage::Connected);
        assert_eq!(bt.conn_handle, 0x0022);
    }

    #[test]
    fn wcn3990_real_17b_edl_getver_with_edl_event_hdr_succeeds() {
        // Exact Moto G60 SM7150 capture: `EV:FF0E000A` -> `[0x04, 0xFF, 0x0E, cresp=0x00, rtype=0x02, prod_id0=0x0A, ...]`
        let real_rsp: [u8; 17] = [
            H4_EVT, HCI_EVT_VENDOR, 0x0E,
            EDL_CMD_REQ_RES_EVT, EDL_PATCH_VER_RES_EVT,
            0x0A, 0x00, 0x00, 0x00,
            0x32, 0x00,
            0x02, 0x03,
            0x44, 0x01, 0x00, 0x40,
        ];

        let mut bt_nb = Wcn3990BtController::new(MockBtUart::new(true));
        bt_nb.start_edl_version_probe_nb().unwrap();
        bt_nb.transport.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x00, 0xFC]);
        bt_nb.transport.push(&real_rsp);
        let soc = bt_nb.poll_edl_version_rsp_nb().unwrap().expect("async real getver");
        assert_eq!(soc, 0x4000_0144);
        assert_eq!(bt_nb.last_error, None);
        assert_eq!(bt_nb.stage, BtHwStage::EdlVersionVerified);

        let mut bt_sync = Wcn3990BtController::new(MockBtUart::new(true));
        bt_sync.transport.push(&real_rsp);
        assert_eq!(bt_sync.edl_query_version(8).unwrap(), 0x4000_0144);

        let mut bt_err = Wcn3990BtController::new(MockBtUart::new(true));
        bt_err.start_edl_version_probe_nb().unwrap();
        bt_err.transport.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, EDL_PATCH_TLV_REQ, 0x0A]);
        assert_eq!(bt_err.poll_edl_version_rsp_nb(), Err(BtHwError::HciCommandFailed(0x0A)));
    }

    #[test]
    fn wcn3990_acl_and_ibs_ack_preserve_h4_event_stream_sync() {
        let mut uart = MockBtUart::new(true);
        // Interleaved H4_ACL (5B hdr + 4B L2CAP) + IBS_WAKE_ACK + valid H4 Event
        uart.push(&[H4_ACL, 0x22, 0x00, 0x04, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, IBS_WAKE_ACK]);
        uart.push(&[H4_EVT, HCI_EVT_INQUIRY_COMPLETE, 1, 0x00]);
        let mut bt = Wcn3990BtController::new(uart);
        bt.ibs_enabled = true;
        bt.send_ibs_wake().unwrap();
        let mut evt = [0u8; 260];
        let n = bt.poll_next_h4_event_nb(&mut evt).unwrap().expect("evt after ACL+IBS");
        assert_eq!(n, 4);
        assert_eq!(evt[1], HCI_EVT_INQUIRY_COMPLETE);
        assert_eq!(bt.acl_rx_discarded, 1);
        assert!(bt.ibs_tx_awake && bt.ibs_tx_wake_acks_rx == 1);

        // Blocking path also drains H4_ACL before returning H4_EVT
        bt.transport.push(&[H4_SCO, 0x11, 0x00, 0x02, 0xAA, 0xBB, H4_EVT, HCI_EVT_DISCONN_COMPLETE, 4, 0x00, 0x22, 0x00, 0x13]);
        let n2 = bt.read_next_h4_event(&mut evt, 4).unwrap();
        assert_eq!(n2, 7);
        assert_eq!(evt[1], HCI_EVT_DISCONN_COMPLETE);
        assert_eq!(bt.acl_rx_discarded, 2);
    }

    #[test]
    fn wcn3990_patch_config_and_mode3_intermediate_error_detection() {
        let mut bt = Wcn3990BtController::new(MockBtUart::new(true));
        // 1. Patch config CommandComplete(0x0E) -> Ok(Some(true))
        bt.start_edl_patch_config_nb().unwrap();
        bt.transport.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x00, 0xFC, 0x00]);
        assert_eq!(bt.poll_edl_patch_config_rsp_nb(), Ok(Some(true)));

        // 2. Patch config CommandStatus + VSE(cresp=0x00, rtype=0x28) -> Ok(Some(true))
        bt.start_edl_patch_config_nb().unwrap();
        bt.transport.push(&[H4_EVT, HCI_EVT_COMMAND_STATUS, 4, 0x00, 1, 0x00, 0xFC]);
        bt.transport.push(&[H4_EVT, HCI_EVT_VENDOR, 2, EDL_CMD_REQ_RES_EVT, EDL_PATCH_CONFIG_CMD]);
        assert_eq!(bt.poll_edl_patch_config_rsp_nb(), Ok(Some(true)));

        // 3. Patch config unsupported (status=0x01) -> Ok(Some(false)) cleanly
        bt.start_edl_patch_config_nb().unwrap();
        bt.transport.push(&[H4_EVT, HCI_EVT_COMMAND_COMPLETE, 4, 1, 0x00, 0xFC, 0x01]);
        assert_eq!(bt.poll_edl_patch_config_rsp_nb(), Ok(Some(false)));

        // 4. Intermediate error VSE during QCA_SKIP_EVT_VSE_CC (mode 3) detected on first chunk
        let mut uart2 = MockBtUart::new(true);
        uart2.push(&[H4_EVT, HCI_EVT_VENDOR, 3, EDL_CMD_REQ_RES_EVT, 0x04, 0x03]);
        let mut tlv = [0xAAu8; 300];
        let tl = ((296u32) << 8) | 0x01;
        tlv[0..4].copy_from_slice(&tl.to_le_bytes());
        tlv[14] = 3;
        let mut bt2 = Wcn3990BtController::new(uart2);
        let mut off = 0usize;
        assert_eq!(
            bt2.upload_tlv_batch(&tlv, &mut off, 1),
            Err(BtHwError::HciCommandFailed(0x03))
        );
    }
}

/// Extracts QCA `tlv_type_patch.download_mode` (`0=NONE, 1=SKIP_VSE, 2=SKIP_CC, 3=SKIP_VSE_CC`) from a `.tlv` patch container.
pub fn parse_qca_tlv_download_mode(tlv_blob: &[u8]) -> Option<u8> {
    if tlv_blob.len() < 28 {
        return None;
    }
    let type_len = u32::from_le_bytes([tlv_blob[0], tlv_blob[1], tlv_blob[2], tlv_blob[3]]);
    let tlv_type = (type_len & 0xFF) as u8;
    let payload_len = ((type_len >> 8) & 0x00FF_FFFF) as usize;
    if tlv_type == 1 && 4usize.saturating_add(payload_len) == tlv_blob.len() {
        Some(tlv_blob[14])
    } else if tlv_type == 4 && tlv_blob.len() >= 32 {
        let inner = u32::from_le_bytes([tlv_blob[4], tlv_blob[5], tlv_blob[6], tlv_blob[7]]);
        if (inner & 0xFF) == 1 {
            Some(tlv_blob[18])
        } else {
            None
        }
    } else {
        None
    }
}

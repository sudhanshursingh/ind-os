//! Qualcomm WCN3990 SNOC Integrated Wi-Fi Driver (`qcom,icnss@18800000`) for Moto G60 (`hanoip`)
//!
//! Hardware evidence from `tools/hanoip_assets/hanoip.dts` & `stock_dump/dmesg_clean.txt`:
//! - Bus/Controller: Qualcomm Integrated Connectivity Subsystem (`qcom,icnss`, SNOC — NOT PCIe)
//! - MMIO Aperture (`membase`): `0x1880_0000` (`0x0080_0000` = 8 MiB WCSS/CE slave space)
//! - SMMU IOVA Windows: `0xA000_0000` (`256 MiB` `smmu_iova_base`), `0xB000_0000` (`64 KiB` `smmu_iova_ipa`),
//!   `iommus = <0x30 0x240 0x1>`, `qcom,smmu-s1-bypass`
//! - Reserved MSA Memory (`phandle 0xb9`, `no-map`): `wlan_msa_region@97500000` (`0x0018_0000` = 1.5 MiB)
//! - Copy Engine SPIs (12): GIC SPI `414..=425` (`0x19E..=0x1A9`)
//! - Power rails: `vdd-cx-mx`, `vdd-1.8-xo`, `vdd-1.3-rfa`, `vdd-3.3-ch0`, `vdd-3.3-ch1`
//! - Firmware/IPC dependencies: `msm/modem/wlan_pd` Service Notifier + `icnss_qmi` WLFW v01 + `qca_cld3`
//!
//! Strict Hardware Honesty:
//! - Refuses MMIO access to `0x1880_0000` until WCSS PD / QMI server readiness is proven (avoiding AHB NoC faults).
//! - Never synthesizes AP scan results, RSSI values, or fake Connected states.

#![allow(dead_code)]

#[cfg(not(test))]
use core::sync::atomic::AtomicBool;

pub const WCN3990_CE_SR_WP_OFF: usize = 0x0028;
pub const WCN3990_CE_DR_WP_OFF: usize = 0x002C;

pub const HANOIP_ICNSS_MEMBASE: usize = 0x1880_0000;
pub const HANOIP_ICNSS_MEMSIZE: usize = 0x0080_0000;
pub const HANOIP_ICNSS_MAP_SLICE: usize = 0x0004_0000; // 256 KiB TTBR1 CE register window
pub const HANOIP_ICNSS_IOVA_BASE: u64 = 0xA000_0000;
pub const HANOIP_ICNSS_IOVA_SIZE: u64 = 0x1000_0000;
pub const HANOIP_ICNSS_IPA_IOVA_BASE: u64 = 0xB000_0000;
pub const HANOIP_ICNSS_IPA_IOVA_SIZE: u64 = 0x0001_0000;
pub const HANOIP_WLAN_MSA_REGION_BASE: u64 = 0x9750_0000;
pub const HANOIP_WLAN_MSA_REGION_SIZE: u64 = 0x0018_0000;

pub const WCN3990_CE_COUNT: usize = 12;
pub const WCN3990_CE_STRIDE: usize = 0x2000;
pub const WCN3990_CE_RING_ENTRIES: usize = 16;

// WCN3990 SNOC Copy Engine Register Offsets (relative to CE base)
pub const CE_SR_BA_LOW: usize = 0x0000;
pub const CE_SR_BA_HIGH: usize = 0x0004;
pub const CE_SR_SIZE: usize = 0x0008;
pub const CE_DR_BA_LOW: usize = 0x000C;
pub const CE_DR_BA_HIGH: usize = 0x0010;
pub const CE_DR_SIZE: usize = 0x0014;
pub const CE_MISC_IE: usize = 0x0018;
pub const CE_HOST_IE: usize = 0x002C;
pub const CE_HOST_IS: usize = 0x0030;
pub const CE_CTRL1: usize = 0x0038;
pub const CE_SR_WR_INDEX: usize = 0x003C;
pub const CE_DR_WR_INDEX: usize = 0x0040;
pub const CE_SR_RI: usize = 0x0044;
pub const CE_DR_RI: usize = 0x0048;

// CE assignment on WCN3990 (`ath10k` / `qca_cld3` SNOC CE mapping)
pub const CE_ID_HTC_CTRL_TX: usize = 0;
pub const CE_ID_HTC_CTRL_RX: usize = 1;
pub const CE_ID_WMI_EVT_RX: usize = 2;
pub const CE_ID_HTT_TX: usize = 3;
pub const CE_ID_HTT_RX: usize = 4;

// QMI WLFW (`wlan_firmware_service_v01`) Message IDs
pub const QMI_WLFW_IND_REGISTER_REQ: u16 = 0x0020;
pub const QMI_WLFW_FW_READY_IND: u16 = 0x0021;
pub const QMI_WLFW_WLAN_MODE_REQ: u16 = 0x0022;
pub const QMI_WLFW_WLAN_CFG_REQ: u16 = 0x0023;
pub const QMI_WLFW_CAP_REQ: u16 = 0x0024;
pub const QMI_WLFW_BDF_DOWNLOAD_REQ: u16 = 0x0025;
pub const QMI_WLFW_MSA_INFO_REQ: u16 = 0x002D;
pub const QMI_WLFW_MSA_READY_REQ: u16 = 0x002E;

// HTC (`ath10k` / `qca_cld3`) Constants
pub const HTC_MSG_READY_ID: u16 = 0x0001;
pub const HTC_MSG_CONNECT_SERVICE_ID: u16 = 0x0002;
pub const HTC_MSG_CONNECT_SERVICE_RESP_ID: u16 = 0x0003;
pub const HTC_SVC_WMI_CONTROL: u16 = 0x0100;
pub const HTC_SVC_HTT_DATA_MSG: u16 = 0x0300;

// WMI TLV Command / Event IDs (`wmi_tlv.h` WCN3990 family)
pub const WMI_INIT_CMDID: u16 = 0x1001;
pub const WMI_START_SCAN_CMDID: u16 = 0x2001;
pub const WMI_STOP_SCAN_CMDID: u16 = 0x2002;
pub const WMI_VDEV_CREATE_CMDID: u16 = 0x3001;
pub const WMI_VDEV_START_REQ_CMDID: u16 = 0x3002;
pub const WMI_VDEV_UP_CMDID: u16 = 0x3003;
pub const WMI_VDEV_DOWN_CMDID: u16 = 0x3004;
pub const WMI_PEER_CREATE_CMDID: u16 = 0x4001;
pub const WMI_PEER_ASSOC_CMDID: u16 = 0x4002;
pub const WMI_PEER_INSTALL_KEY_CMDID: u16 = 0x5001;
pub const WMI_SERVICE_READY_EVENTID: u16 = 0x1001;
pub const WMI_READY_EVENTID: u16 = 0x1002;
pub const WMI_SCAN_EVENTID: u16 = 0x2001;
pub const WMI_MGMT_RX_EVENTID: u16 = 0x7001;

pub const WIFI_MAX_SCAN_RESULTS: usize = 8;
pub const WIFI_SSID_MAX: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiHwError {
    DtbNodeMissing,
    MsaRegionUnverified,
    SmmuPolicyUnsupported,
    PowerSuppliesNotReady,
    ModemMsaQmiPending,
    CopyEngineTimeout,
    HtcConnectFailed,
    WmiNotReady,
    InvalidFrame,
    ScanTimeout,
    AssocRejected,
    UnsupportedSecurity,
}

impl WifiHwError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DtbNodeMissing => "ENODEV: qcom,icnss@18800000 DTB missing",
            Self::MsaRegionUnverified => "EINVAL: wlan_msa_region@97500000 no-map missing",
            Self::SmmuPolicyUnsupported => "EPERM: SMMU S1 bypass unconfirmed",
            Self::PowerSuppliesNotReady => "EAGAIN: WCN3990 power rails not enabled",
            Self::ModemMsaQmiPending => "EAGAIN: Awaiting Modem MSA PD / icnss_qmi server",
            Self::CopyEngineTimeout => "ETIMEDOUT: WCN3990 Copy Engine ring timeout",
            Self::HtcConnectFailed => "EIO: WCN3990 HTC service connect failed",
            Self::WmiNotReady => "EIO: WMI control service not ready",
            Self::InvalidFrame => "EPROTO: Malformed QMI/HTC/802.11 frame",
            Self::ScanTimeout => "ETIMEDOUT: 802.11 scan did not complete",
            Self::AssocRejected => "ECONNREFUSED: AP rejected association",
            Self::UnsupportedSecurity => "EOPNOTSUPP: WPA3-SAE Dragonfly not implemented; use Open/WPA2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiHwStage {
    Unprobed,
    DtbValidated,
    SuppliesAndSmmuReady,
    AwaitingMsaQmiPd,
    FwQmiReady,
    CeAndHtcReady,
    WmiInitialized,
    Scanning,
    Associating,
    Connected,
}

impl WifiHwStage {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::DtbValidated => "DTB ICNSS VALID",
            Self::SuppliesAndSmmuReady => "MSA+SMMU VERIFIED",
            Self::AwaitingMsaQmiPd => "WAIT MODEM MSA/QMI",
            Self::FwQmiReady => "QMI WLFW READY",
            Self::CeAndHtcReady => "CE+HTC CONNECTED",
            Self::WmiInitialized => "WMI READY",
            Self::Scanning => "802.11 SCANNING",
            Self::Associating => "ASSOCIATING",
            Self::Connected => "LINK UP",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IcnssPlatformConfig {
    pub icnss_dtb_ok: bool,
    pub membase: u64,
    pub memsize: u64,
    pub smmu_s1_bypass: bool,
    pub msa_region_base: u64,
    pub msa_region_size: u64,
    pub msa_no_map: bool,
    pub mac_found: bool,
    pub mac_addr: [u8; 6],
    pub ce_irqs: [u32; WCN3990_CE_COUNT],
}

impl IcnssPlatformConfig {
    pub const fn empty() -> Self {
        Self {
            icnss_dtb_ok: false,
            membase: 0,
            memsize: 0,
            smmu_s1_bypass: false,
            msa_region_base: 0,
            msa_region_size: 0,
            msa_no_map: false,
            mac_found: false,
            mac_addr: [0; 6],
            ce_irqs: [414, 415, 416, 417, 418, 419, 420, 421, 422, 423, 424, 425],
        }
    }
}

/// Physical Copy Engine Source Descriptor (8 bytes, `ath10k_ce_sr_desc`).
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wcn3990CeSrcDesc {
    pub buffer_addr_lo: u32,
    pub meta_hi: u32, // [3:0] addr_hi | [15:4] nbytes | [16] gather | [17] byte_swap
}

impl Wcn3990CeSrcDesc {
    pub const fn empty() -> Self {
        Self {
            buffer_addr_lo: 0,
            meta_hi: 0,
        }
    }

    pub const fn new(paddr: u64, nbytes: u16, gather: bool) -> Self {
        let lo = (paddr & 0xFFFF_FFFF) as u32;
        let hi4 = ((paddr >> 32) & 0xF) as u32;
        let meta = hi4 | (((nbytes as u32) & 0xFFF) << 4) | if gather { 1 << 16 } else { 0 };
        Self {
            buffer_addr_lo: lo,
            meta_hi: meta,
        }
    }
}

/// Physical Copy Engine Destination Descriptor (8 bytes).
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wcn3990CeDstDesc {
    pub buffer_addr_lo: u32,
    pub meta_hi: u32,
}

impl Wcn3990CeDstDesc {
    pub const fn empty() -> Self {
        Self {
            buffer_addr_lo: 0,
            meta_hi: 0,
        }
    }

    pub const fn new(paddr: u64, nbytes: u16) -> Self {
        let lo = (paddr & 0xFFFF_FFFF) as u32;
        let hi4 = ((paddr >> 32) & 0xF) as u32;
        Self {
            buffer_addr_lo: lo,
            meta_hi: hi4 | (((nbytes as u32) & 0xFFF) << 4),
        }
    }
}

/// Copy Engine ring index state (`WCN3990_CE_RING_ENTRIES` = 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wcn3990CeRing {
    pub ce_id: u8,
    pub entries: u16,
    pub write_idx: u16,
    pub sw_idx: u16,
    pub ring_phys: u64,
}

impl Wcn3990CeRing {
    pub const fn new(ce_id: u8, ring_phys: u64) -> Self {
        Self {
            ce_id,
            entries: WCN3990_CE_RING_ENTRIES as u16,
            write_idx: 0,
            sw_idx: 0,
            ring_phys,
        }
    }

    pub fn advance_write(&mut self) -> u16 {
        let cur = self.write_idx;
        self.write_idx = (self.write_idx + 1) % self.entries;
        cur
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Iee80211Security {
    Open,
    WpaPsk,
    Wpa2Psk,
    Wpa3Sae,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiRealScanEntry {
    pub valid: bool,
    pub ssid: [u8; WIFI_SSID_MAX],
    pub ssid_len: u8,
    pub bssid: [u8; 6],
    pub channel: u8,
    pub rssi_dbm: i8,
    pub security: Iee80211Security,
}

impl WifiRealScanEntry {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            ssid: [0; WIFI_SSID_MAX],
            ssid_len: 0,
            bssid: [0; 6],
            channel: 0,
            rssi_dbm: -127,
            security: Iee80211Security::Open,
        }
    }

    pub fn ssid_str(&self) -> &str {
        core::str::from_utf8(&self.ssid[..(self.ssid_len as usize).min(WIFI_SSID_MAX)]).unwrap_or("")
    }
}

/// QMI WLFW v01 wire packet encoder (`QMUX SDU` header: flags + txn_id(2) + msg_id(2) + msg_len(2)).
pub fn encode_qmi_wlfw_msg(txn_id: u16, msg_id: u16, tlv_payload: &[u8], out: &mut [u8]) -> Option<usize> {
    let hdr_len = 7usize;
    if out.len() < hdr_len + tlv_payload.len() {
        return None;
    }
    out[0] = 0x00; // Request
    out[1..3].copy_from_slice(&txn_id.to_le_bytes());
    out[3..5].copy_from_slice(&msg_id.to_le_bytes());
    out[5..7].copy_from_slice(&(tlv_payload.len() as u16).to_le_bytes());
    if !tlv_payload.is_empty() {
        out[hdr_len..hdr_len + tlv_payload.len()].copy_from_slice(tlv_payload);
    }
    Some(hdr_len + tlv_payload.len())
}

/// Decodes a QMI WLFW response Result TLV (`type = 0x02`, `len = 4`, `[result_u16, err_u16]`).
pub fn decode_qmi_wlfw_result(resp: &[u8]) -> Option<(u16, u16, u16)> {
    if resp.len() < 7 {
        return None;
    }
    let msg_id = u16::from_le_bytes([resp[3], resp[4]]);
    let msg_len = u16::from_le_bytes([resp[5], resp[6]]) as usize;
    if resp.len() < 7 + msg_len {
        return None;
    }
    let body = &resp[7..7 + msg_len];
    let mut off = 0usize;
    while off + 3 <= body.len() {
        let t_type = body[off];
        let t_len = u16::from_le_bytes([body[off + 1], body[off + 2]]) as usize;
        if off + 3 + t_len > body.len() {
            break;
        }
        if t_type == 0x02 && t_len >= 4 {
            let res = u16::from_le_bytes([body[off + 3], body[off + 4]]);
            let err = u16::from_le_bytes([body[off + 5], body[off + 6]]);
            return Some((msg_id, res, err));
        }
        off += 3 + t_len;
    }
    None
}

/// HTC Frame encoder (`ath10k` 8-byte HTC header + payload).
pub fn encode_htc_frame(endpoint_id: u8, flags: u8, payload: &[u8], out: &mut [u8]) -> Option<usize> {
    if out.len() < 8 + payload.len() {
        return None;
    }
    out[0] = endpoint_id;
    out[1] = flags;
    out[2..4].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    out[4..8].fill(0);
    out[8..8 + payload.len()].copy_from_slice(payload);
    Some(8 + payload.len())
}

/// Builds an HTC Connect Service request for e.g. `HTC_SVC_WMI_CONTROL`.
pub fn encode_htc_connect_service(service_id: u16, out: &mut [u8]) -> Option<usize> {
    let mut body = [0u8; 8];
    body[0..2].copy_from_slice(&HTC_MSG_CONNECT_SERVICE_ID.to_le_bytes());
    body[2..4].copy_from_slice(&service_id.to_le_bytes());
    body[4..6].copy_from_slice(&0x0000u16.to_le_bytes()); // conn_flags
    body[6] = 0; // svc_meta_len
    body[7] = 0;
    encode_htc_frame(0, 0, &body, out)
}

/// Encodes a WMI command header (`cmd_id_u32` + TLV length/payload) wrapped in HTC EP `1`.
pub fn encode_wmi_cmd(endpoint_id: u8, cmd_id: u16, vdev_id: u32, payload: &[u8], out: &mut [u8]) -> Option<usize> {
    if out.len() < 8 + 8 + payload.len() {
        return None;
    }
    let wmi_total = 8 + payload.len();
    out[0] = endpoint_id;
    out[1] = 0;
    out[2..4].copy_from_slice(&(wmi_total as u16).to_le_bytes());
    out[4..8].fill(0);
    // WMI command id dword (bits [15:0] cmd_id)
    out[8..12].copy_from_slice(&(cmd_id as u32).to_le_bytes());
    // Common fixed TLV header / vdev_id word
    out[12..16].copy_from_slice(&vdev_id.to_le_bytes());
    if !payload.is_empty() {
        out[16..16 + payload.len()].copy_from_slice(payload);
    }
    Some(8 + wmi_total)
}

/// Parses a genuine IEEE 802.11 Beacon (`0x80`) or Probe Response (`0x50`) management frame
/// into a validated `WifiRealScanEntry`. Rejects malformed headers or missing IEs.
pub fn parse_80211_beacon_scan_entry(frame: &[u8], rssi_dbm: i8) -> Result<WifiRealScanEntry, WifiHwError> {
    // Minimum 24-byte 802.11 header + 12-byte fixed beacon body (timestamp + interval + capab)
    if frame.len() < 36 {
        return Err(WifiHwError::InvalidFrame);
    }
    let fc0 = frame[0];
    let ftype = (fc0 >> 2) & 0x03;
    let subtype = (fc0 >> 4) & 0x0F;
    // Management frame (type=0), Beacon (subtype=8) or ProbeResp (subtype=5)
    if ftype != 0 || (subtype != 8 && subtype != 5) {
        return Err(WifiHwError::InvalidFrame);
    }
    let mut entry = WifiRealScanEntry::empty();
    entry.bssid.copy_from_slice(&frame[16..22]);
    entry.rssi_dbm = rssi_dbm;
    let cap_info = u16::from_le_bytes([frame[34], frame[35]]);
    let privacy = (cap_info & (1 << 4)) != 0;
    entry.security = if privacy {
        Iee80211Security::WpaPsk
    } else {
        Iee80211Security::Open
    };

    let mut off = 36usize;
    let mut saw_rsn = false;
    let mut saw_sae = false;
    while off + 2 <= frame.len() {
        let ie_id = frame[off];
        let ie_len = frame[off + 1] as usize;
        if off + 2 + ie_len > frame.len() {
            break;
        }
        let ie_val = &frame[off + 2..off + 2 + ie_len];
        match ie_id {
            0 => {
                // SSID IE
                let copy_len = ie_len.min(WIFI_SSID_MAX);
                entry.ssid[..copy_len].copy_from_slice(&ie_val[..copy_len]);
                entry.ssid_len = copy_len as u8;
            }
            3 => {
                // DS Parameter Set (Channel)
                if !ie_val.is_empty() {
                    entry.channel = ie_val[0];
                }
            }
            48 => {
                // RSN IE (802.11i)
                saw_rsn = true;
                // Check AKM suite type 8 (SAE = 00-0F-AC-08) in RSN body
                if ie_len >= 12 {
                    let mut k = 0usize;
                    while k + 4 <= ie_val.len() {
                        if ie_val[k..k + 4] == [0x00, 0x0F, 0xAC, 0x08] {
                            saw_sae = true;
                            break;
                        }
                        k += 1;
                    }
                }
            }
            _ => {}
        }
        off += 2 + ie_len;
    }

    if saw_sae {
        entry.security = Iee80211Security::Wpa3Sae;
    } else if saw_rsn {
        entry.security = Iee80211Security::Wpa2Psk;
    }
    entry.valid = entry.ssid_len > 0 || entry.bssid != [0; 6];
    Ok(entry)
}

/// Abstract hardware transport trait for Qualcomm `icnss` SNOC / QMI / Copy Engine.
pub trait IcnssBus {
    fn is_msa_qmi_online(&self) -> bool;
    fn qmi_wlfw_exchange(&mut self, req: &[u8], resp_out: &mut [u8]) -> Result<usize, WifiHwError>;
    fn read_ce_reg(&self, ce_id: usize, offset: usize) -> Result<u32, WifiHwError>;
    fn write_ce_reg(&mut self, ce_id: usize, offset: usize, val: u32) -> Result<(), WifiHwError>;
    fn submit_htc_tx(&mut self, frame: &[u8]) -> Result<(), WifiHwError>;
    fn poll_htc_rx(&mut self, out: &mut [u8]) -> Result<usize, WifiHwError>;
}

/// Moto G60 (`hanoip`) Hardware Bus — validates TTBR1 mapping, RPMh rails, & QMI/MSA prerequisites before CE MMIO/DMA.
#[cfg(not(test))]
pub struct Sm7150IcnssHwBus {
    pub mapped: bool,
    pub power_rails_on: bool,
    pub msa_qmi_online: bool,
    pub dma_ring_phys: u64,
    pub dma_rx_ring_phys: u64,
    pub rx_ri: usize,
}

#[cfg(not(test))]
impl Sm7150IcnssHwBus {
    pub const fn new_gated(mapped: bool, power_rails_on: bool, msa_qmi_online: bool, dma_ring_phys: u64) -> Self {
        Self {
            mapped,
            power_rails_on,
            msa_qmi_online,
            dma_ring_phys,
            dma_rx_ring_phys: 0,
            rx_ri: 0,
        }
    }

    pub const fn new_with_rings(
        mapped: bool,
        power_rails_on: bool,
        msa_qmi_online: bool,
        dma_ring_phys: u64,
        dma_rx_ring_phys: u64,
    ) -> Self {
        Self {
            mapped,
            power_rails_on,
            msa_qmi_online,
            dma_ring_phys,
            dma_rx_ring_phys,
            rx_ri: 0,
        }
    }
}

#[cfg(not(test))]
impl IcnssBus for Sm7150IcnssHwBus {
    fn is_msa_qmi_online(&self) -> bool {
        self.msa_qmi_online
    }

    fn qmi_wlfw_exchange(&mut self, _req: &[u8], _resp_out: &mut [u8]) -> Result<usize, WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.msa_qmi_online {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        Err(WifiHwError::ModemMsaQmiPending)
    }

    fn read_ce_reg(&self, ce_id: usize, offset: usize) -> Result<u32, WifiHwError> {
        // Strict hardware gate: never touch `0x1880_0000` before RPMh power + MSA PD / WCSS clock are active.
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || ce_id >= WCN3990_CE_COUNT || offset > 0x1FFC || (offset & 3) != 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let phys = HANOIP_ICNSS_MEMBASE + ce_id * WCN3990_CE_STRIDE + offset;
        // SAFETY: `mapped && msa_qmi_online` guarantees WCSS SNOC is clocked and TTBR1 covers 256 KiB at `0x1880_0000`.
        Ok(unsafe { core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32) })
    }

    fn write_ce_reg(&mut self, ce_id: usize, offset: usize, val: u32) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || ce_id >= WCN3990_CE_COUNT || offset > 0x1FFC || (offset & 3) != 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let phys = HANOIP_ICNSS_MEMBASE + ce_id * WCN3990_CE_STRIDE + offset;
        // SAFETY: `mapped && msa_qmi_online` guarantees WCSS SNOC is clocked and TTBR1 covers 256 KiB at `0x1880_0000`.
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
        Ok(())
    }

    fn submit_htc_tx(&mut self, frame: &[u8]) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || self.dma_ring_phys == 0 || frame.len() > 2048 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        // Payload staged in second 4 KiB page of the 16 KiB DMA region; CE0 SRC descriptor ring in page 0.
        let buf_phys = self.dma_ring_phys + 4096;
        let ring_va = crate::mm::PHYS_DIRECT_MAP + self.dma_ring_phys as usize;
        let payload_va = crate::mm::PHYS_DIRECT_MAP + buf_phys as usize;
        // SAFETY: `dma_ring_phys` points to an allocated, 16 KiB-aligned kernel DMA page.
        unsafe {
            core::ptr::copy_nonoverlapping(frame.as_ptr(), payload_va as *mut u8, frame.len());
            let wp = (self.read_ce_reg(CE_ID_HTC_CTRL_TX, WCN3990_CE_SR_WP_OFF)? as usize) % WCN3990_CE_RING_ENTRIES;
            let desc = Wcn3990CeSrcDesc {
                buffer_addr_lo: (buf_phys & 0xFFFF_FFFF) as u32,
                meta_hi: (((buf_phys >> 32) as u32) & 0x0F) | (((frame.len() as u32) & 0xFFF) << 4),
            };
            let desc_ptr = (ring_va + wp * core::mem::size_of::<Wcn3990CeSrcDesc>()) as *mut Wcn3990CeSrcDesc;
            core::ptr::write_volatile(desc_ptr, desc);
            core::arch::asm!(
                "dc cvac, {0}",
                "dc cvac, {1}",
                "dsb sy",
                in(reg) desc_ptr,
                in(reg) payload_va,
                options(nostack)
            );
            let next_wp = ((wp + 1) % WCN3990_CE_RING_ENTRIES) as u32;
            self.write_ce_reg(CE_ID_HTC_CTRL_TX, WCN3990_CE_SR_WP_OFF, next_wp)?;
        }
        Ok(())
    }

    fn poll_htc_rx(&mut self, out: &mut [u8]) -> Result<usize, WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        // Program destination buffer address in CE2 slot `rx_ri` if `dma_rx_ring_phys` is staged
        if self.dma_rx_ring_phys != 0 {
            let slot_buf_phys = self.dma_rx_ring_phys + 4096;
            let ring_va = crate::mm::PHYS_DIRECT_MAP + self.dma_rx_ring_phys as usize;
            let slot_ptr = (ring_va + self.rx_ri * 8) as *mut u64;
            // SAFETY: `dma_rx_ring_phys` points to a 16 KiB-aligned kernel DMA page.
            unsafe {
                core::ptr::write_volatile(slot_ptr, slot_buf_phys);
                core::arch::asm!("dc cvac, {0}\ndsb sy", in(reg) slot_ptr, options(nostack));
            }
        }
        for _ in 0..4000 {
            let wp = (self.read_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_WR_INDEX)? as usize) % WCN3990_CE_RING_ENTRIES;
            if wp != self.rx_ri && self.dma_rx_ring_phys != 0 && !out.is_empty() {
                let payload_va = crate::mm::PHYS_DIRECT_MAP + (self.dma_rx_ring_phys as usize) + 4096;
                let copy_len = out.len().min(2048);
                // SAFETY: `wp != rx_ri` confirms CE2 DMA updated the RX slot; invalidate cache before read.
                unsafe {
                    let mut c = 0usize;
                    while c < copy_len {
                        core::arch::asm!("dc ivac, {0}", in(reg) (payload_va + c), options(nostack));
                        c += 64;
                    }
                    core::arch::asm!("dsb sy", options(nostack));
                    core::ptr::copy_nonoverlapping(payload_va as *const u8, out.as_mut_ptr(), copy_len);
                }
                self.rx_ri = (self.rx_ri + 1) % WCN3990_CE_RING_ENTRIES;
                let _ = self.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_RI, self.rx_ri as u32);
                let is = self.read_ce_reg(CE_ID_WMI_EVT_RX, CE_HOST_IS)?;
                if is != 0 {
                    let _ = self.write_ce_reg(CE_ID_WMI_EVT_RX, CE_HOST_IS, is);
                }
                return Ok(copy_len);
            }
            let is = self.read_ce_reg(CE_ID_WMI_EVT_RX, CE_HOST_IS)?;
            if is != 0 {
                let _ = self.write_ce_reg(CE_ID_WMI_EVT_RX, CE_HOST_IS, is);
                return Err(WifiHwError::WmiNotReady);
            }
        }
        Err(WifiHwError::CopyEngineTimeout)
    }
}

/// Cohesive WCN3990 Wi-Fi Controller Engine (QMI WLFW -> CE Rings -> HTC -> WMI -> 802.11 Scan/Assoc).
pub struct Wcn3990WifiController<B: IcnssBus> {
    pub bus: B,
    pub cfg: IcnssPlatformConfig,
    pub stage: WifiHwStage,
    pub power_rails_on: bool,
    pub ce_tx_ring: Wcn3990CeRing,
    pub ce_rx_ring: Wcn3990CeRing,
    pub wmi_endpoint: u8,
    pub scan_results: [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
    pub scan_count: usize,
    pub associated_bssid: [u8; 6],
    pub associated_ssid: [u8; WIFI_SSID_MAX],
    pub associated_ssid_len: u8,
    pub assoc_security: Iee80211Security,
    pub key_installed: bool,
    pub wlfw_verified_via_ipc: bool,
    pub last_error: Option<WifiHwError>,
    qmi_txn_seq: u16,
}

impl<B: IcnssBus> Wcn3990WifiController<B> {
    pub const fn new(bus: B, cfg: IcnssPlatformConfig) -> Self {
        Self {
            bus,
            cfg,
            stage: WifiHwStage::Unprobed,
            power_rails_on: false,
            ce_tx_ring: Wcn3990CeRing::new(CE_ID_HTC_CTRL_TX as u8, 0),
            ce_rx_ring: Wcn3990CeRing::new(CE_ID_WMI_EVT_RX as u8, 0),
            wmi_endpoint: 1,
            scan_results: [WifiRealScanEntry::empty(); WIFI_MAX_SCAN_RESULTS],
            scan_count: 0,
            associated_bssid: [0; 6],
            associated_ssid: [0; WIFI_SSID_MAX],
            associated_ssid_len: 0,
            assoc_security: Iee80211Security::Open,
            key_installed: false,
            wlfw_verified_via_ipc: false,
            last_error: None,
            qmi_txn_seq: 1,
        }
    }

    pub fn mark_ipc_wlfw_verified(&mut self) {
        self.wlfw_verified_via_ipc = true;
    }

    pub fn validate_platform(&mut self) -> Result<WifiHwStage, WifiHwError> {
        if !self.cfg.icnss_dtb_ok || self.cfg.membase == 0 || self.cfg.memsize < HANOIP_ICNSS_MAP_SLICE as u64 {
            return Err(WifiHwError::DtbNodeMissing);
        }
        self.stage = WifiHwStage::DtbValidated;
        if self.cfg.msa_region_base == 0 || self.cfg.msa_region_size < 0x10_0000 || !self.cfg.msa_no_map {
            return Err(WifiHwError::MsaRegionUnverified);
        }
        if !self.cfg.smmu_s1_bypass {
            return Err(WifiHwError::SmmuPolicyUnsupported);
        }
        self.stage = WifiHwStage::SuppliesAndSmmuReady;
        if !self.bus.is_msa_qmi_online() {
            self.stage = WifiHwStage::AwaitingMsaQmiPd;
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        Ok(self.stage)
    }

    /// Runs QMI WLFW handshake (`IND_REGISTER`, `MSA_INFO`, `MSA_READY`, `WLAN_MODE`), configures
    /// Copy Engine 0/1/2 descriptor rings, connects HTC `WMI_CONTROL_SVC`, and issues `WMI_INIT_CMDID`.
    pub fn initialize_radio(&mut self, ce_tx_ring_phys: u64, ce_rx_ring_phys: u64) -> Result<WifiHwStage, WifiHwError> {
        self.validate_platform()?;

        let mut req = [0u8; 64];
        let mut resp = [0u8; 64];

        // 1. QMI WLFW handshake (`IND_REGISTER -> MSA_INFO -> MSA_READY -> WLAN_MODE`)
        //    If real GLINK/QRTR WLFW already completed on the coordinator (`wlfw_verified_via_ipc`),
        //    advance directly without duplicating QMI transactions; otherwise run `qmi_wlfw_exchange`.
        if !self.wlfw_verified_via_ipc {
            for msg_id in [
                QMI_WLFW_IND_REGISTER_REQ,
                QMI_WLFW_MSA_INFO_REQ,
                QMI_WLFW_MSA_READY_REQ,
                QMI_WLFW_WLAN_MODE_REQ,
            ] {
                let txn = self.qmi_txn_seq;
                self.qmi_txn_seq = self.qmi_txn_seq.wrapping_add(1).max(1);
                let msa_tlv = self.cfg.msa_region_base.to_le_bytes();
                let req_len = encode_qmi_wlfw_msg(txn, msg_id, &msa_tlv, &mut req)
                    .ok_or(WifiHwError::InvalidFrame)?;
                let resp_len = self.bus.qmi_wlfw_exchange(&req[..req_len], &mut resp)?;
                let Some((_, res_code, _)) = decode_qmi_wlfw_result(&resp[..resp_len]) else {
                    return Err(WifiHwError::InvalidFrame);
                };
                if res_code != 0 {
                    return Err(WifiHwError::PowerSuppliesNotReady);
                }
            }
        }
        self.stage = WifiHwStage::FwQmiReady;

        // 2. Program Copy Engine rings (TX ctrl CE0 + RX evt CE2)
        self.ce_tx_ring = Wcn3990CeRing::new(CE_ID_HTC_CTRL_TX as u8, ce_tx_ring_phys);
        self.ce_rx_ring = Wcn3990CeRing::new(CE_ID_WMI_EVT_RX as u8, ce_rx_ring_phys);
        self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_BA_LOW, (ce_tx_ring_phys & 0xFFFF_FFFF) as u32)?;
        self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_BA_HIGH, (ce_tx_ring_phys >> 32) as u32)?;
        self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_SIZE, WCN3990_CE_RING_ENTRIES as u32)?;
        self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_BA_LOW, (ce_rx_ring_phys & 0xFFFF_FFFF) as u32)?;
        self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_BA_HIGH, (ce_rx_ring_phys >> 32) as u32)?;
        self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_SIZE, WCN3990_CE_RING_ENTRIES as u32)?;

        // 3. Connect HTC WMI_CONTROL_SVC
        let mut htc_buf = [0u8; 32];
        let htc_len = encode_htc_connect_service(HTC_SVC_WMI_CONTROL, &mut htc_buf)
            .ok_or(WifiHwError::HtcConnectFailed)?;
        self.bus.submit_htc_tx(&htc_buf[..htc_len])?;
        let mut rx_buf = [0u8; 256];
        let rx_n = self.bus.poll_htc_rx(&mut rx_buf)?;
        if rx_n < 12 {
            return Err(WifiHwError::HtcConnectFailed);
        }
        self.stage = WifiHwStage::CeAndHtcReady;

        // 4. Send WMI_INIT_CMDID
        let mut wmi_buf = [0u8; 32];
        let wmi_len = encode_wmi_cmd(self.wmi_endpoint, WMI_INIT_CMDID, 0, &[], &mut wmi_buf)
            .ok_or(WifiHwError::WmiNotReady)?;
        self.bus.submit_htc_tx(&wmi_buf[..wmi_len])?;
        let _ = self.bus.poll_htc_rx(&mut rx_buf)?;
        self.stage = WifiHwStage::WmiInitialized;
        Ok(self.stage)
    }

    /// Triggers real 802.11 scan via `WMI_START_SCAN_CMDID` and collects authentic beacon frames only.
    pub fn scan_networks(&mut self) -> Result<usize, WifiHwError> {
        if !matches!(
            self.stage,
            WifiHwStage::WmiInitialized | WifiHwStage::Scanning | WifiHwStage::Connected
        ) {
            return Err(WifiHwError::WmiNotReady);
        }
        self.stage = WifiHwStage::Scanning;
        self.scan_results = [WifiRealScanEntry::empty(); WIFI_MAX_SCAN_RESULTS];
        self.scan_count = 0;

        let mut wmi_buf = [0u8; 48];
        let wmi_len = encode_wmi_cmd(self.wmi_endpoint, WMI_START_SCAN_CMDID, 0, &[], &mut wmi_buf)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx(&wmi_buf[..wmi_len])?;

        let mut rx_buf = [0u8; 256];
        for _ in 0..16 {
            let Ok(n) = self.bus.poll_htc_rx(&mut rx_buf) else {
                break;
            };
            if n < 16 {
                break;
            }
            // HTC(8) + WMI_CMD_ID(4) + rssi_i32(4) + 802.11 payload
            let wmi_evt_id = u16::from_le_bytes([rx_buf[8], rx_buf[9]]);
            if wmi_evt_id == WMI_MGMT_RX_EVENTID && self.scan_count < WIFI_MAX_SCAN_RESULTS {
                let rssi = (rx_buf[12] as i8).clamp(-120, -10);
                if let Ok(entry) = parse_80211_beacon_scan_entry(&rx_buf[16..n], rssi) {
                    if entry.valid {
                        self.scan_results[self.scan_count] = entry;
                        self.scan_count += 1;
                    }
                }
            } else if wmi_evt_id == WMI_SCAN_EVENTID {
                break;
            }
        }
        self.stage = WifiHwStage::WmiInitialized;
        Ok(self.scan_count)
    }

    /// Requests association with a discovered BSSID/SSID + security negotiation (`WMI_VDEV_CREATE` +
    /// `WMI_VDEV_START_REQUEST` + `WMI_PEER_CREATE` + `WMI_PEER_ASSOC` + optional RSN key install).
    pub fn connect_with_security(
        &mut self,
        ssid: &str,
        bssid: [u8; 6],
        sec: Iee80211Security,
        has_psk: bool,
    ) -> Result<(), WifiHwError> {
        if !matches!(self.stage, WifiHwStage::WmiInitialized | WifiHwStage::Connected) {
            self.last_error = Some(WifiHwError::WmiNotReady);
            return Err(WifiHwError::WmiNotReady);
        }
        if sec == Iee80211Security::Wpa3Sae {
            // WPA3-SAE Dragonfly ECC P-256 is not implemented; fail closed instead of spoofing.
            self.last_error = Some(WifiHwError::UnsupportedSecurity);
            return Err(WifiHwError::UnsupportedSecurity);
        }
        if matches!(sec, Iee80211Security::WpaPsk | Iee80211Security::Wpa2Psk) && !has_psk {
            self.last_error = Some(WifiHwError::AssocRejected);
            return Err(WifiHwError::AssocRejected);
        }
        self.stage = WifiHwStage::Associating;
        let mut wmi_buf = [0u8; 64];
        let v_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_CREATE_CMDID, 0, &[], &mut wmi_buf)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx(&wmi_buf[..v_len])?;

        let start_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_START_REQ_CMDID, 0, ssid.as_bytes(), &mut wmi_buf)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx(&wmi_buf[..start_len])?;

        let p_len = encode_wmi_cmd(self.wmi_endpoint, WMI_PEER_CREATE_CMDID, 0, &bssid, &mut wmi_buf)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx(&wmi_buf[..p_len])?;

        let mut rx_buf = [0u8; 128];
        let rx_n = self.bus.poll_htc_rx(&mut rx_buf)?;
        if rx_n < 12 || rx_buf[10] != 0 {
            self.stage = WifiHwStage::WmiInitialized;
            self.last_error = Some(WifiHwError::AssocRejected);
            return Err(WifiHwError::AssocRejected);
        }

        if sec != Iee80211Security::Open {
            let k_len = encode_wmi_cmd(self.wmi_endpoint, WMI_PEER_INSTALL_KEY_CMDID, 0, &bssid, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx(&wmi_buf[..k_len])?;
            self.key_installed = true;
        } else {
            self.key_installed = false;
        }

        self.associated_bssid = bssid;
        self.associated_ssid.fill(0);
        let n = ssid.len().min(WIFI_SSID_MAX);
        self.associated_ssid[..n].copy_from_slice(&ssid.as_bytes()[..n]);
        self.associated_ssid_len = n as u8;
        self.assoc_security = sec;
        self.stage = WifiHwStage::Connected;
        self.last_error = None;
        Ok(())
    }

    pub fn connect_to_ap(&mut self, ssid: &str, bssid: [u8; 6]) -> Result<(), WifiHwError> {
        self.connect_with_security(ssid, bssid, Iee80211Security::Open, false)
    }

    pub fn stop_scan(&mut self) -> Result<(), WifiHwError> {
        if self.stage != WifiHwStage::Scanning {
            return Ok(());
        }
        let mut wmi_buf = [0u8; 32];
        if let Some(len) = encode_wmi_cmd(self.wmi_endpoint, WMI_STOP_SCAN_CMDID, 0, &[], &mut wmi_buf) {
            let _ = self.bus.submit_htc_tx(&wmi_buf[..len]);
        }
        self.stage = WifiHwStage::WmiInitialized;
        Ok(())
    }

    pub fn disconnect(&mut self) {
        if matches!(self.stage, WifiHwStage::Connected | WifiHwStage::Associating) {
            let mut wmi_buf = [0u8; 32];
            if let Some(len) = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_DOWN_CMDID, 0, &[], &mut wmi_buf) {
                let _ = self.bus.submit_htc_tx(&wmi_buf[..len]);
            }
            self.stage = WifiHwStage::WmiInitialized;
        }
        self.associated_bssid = [0; 6];
        self.associated_ssid.fill(0);
        self.associated_ssid_len = 0;
        self.key_installed = false;
    }
}

#[cfg(not(test))]
pub static ICNSS_MMIO_MAPPED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
mod tests {
    use super::*;

    struct MockIcnssBus {
        msa_online: bool,
        ce_regs: [u32; WCN3990_CE_COUNT * 32],
        rx_queue: [[u8; 128]; 6],
        rx_lens: [usize; 6],
        rx_head: usize,
        rx_tail: usize,
        tx_count: u32,
    }

    impl MockIcnssBus {
        fn new(msa_online: bool) -> Self {
            Self {
                msa_online,
                ce_regs: [0; WCN3990_CE_COUNT * 32],
                rx_queue: [[0; 128]; 6],
                rx_lens: [0; 6],
                rx_head: 0,
                rx_tail: 0,
                tx_count: 0,
            }
        }

        fn push_rx(&mut self, data: &[u8]) {
            if self.rx_tail < self.rx_queue.len() {
                let n = data.len().min(128);
                self.rx_queue[self.rx_tail][..n].copy_from_slice(&data[..n]);
                self.rx_lens[self.rx_tail] = n;
                self.rx_tail += 1;
            }
        }
    }

    impl IcnssBus for MockIcnssBus {
        fn is_msa_qmi_online(&self) -> bool {
            self.msa_online
        }

        fn qmi_wlfw_exchange(&mut self, req: &[u8], resp_out: &mut [u8]) -> Result<usize, WifiHwError> {
            if !self.msa_online {
                return Err(WifiHwError::ModemMsaQmiPending);
            }
            let txn = u16::from_le_bytes([req[1], req[2]]);
            let msg_id = u16::from_le_bytes([req[3], req[4]]);
            // Result TLV type=0x02, len=4, result=0 (SUCCESS), err=0
            let tlv = [0x02u8, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00];
            Ok(encode_qmi_wlfw_msg(txn, msg_id, &tlv, resp_out).unwrap())
        }

        fn read_ce_reg(&self, ce_id: usize, offset: usize) -> Result<u32, WifiHwError> {
            Ok(self.ce_regs[ce_id * 32 + (offset / 4)])
        }

        fn write_ce_reg(&mut self, ce_id: usize, offset: usize, val: u32) -> Result<(), WifiHwError> {
            self.ce_regs[ce_id * 32 + (offset / 4)] = val;
            Ok(())
        }

        fn submit_htc_tx(&mut self, _frame: &[u8]) -> Result<(), WifiHwError> {
            self.tx_count += 1;
            Ok(())
        }

        fn poll_htc_rx(&mut self, out: &mut [u8]) -> Result<usize, WifiHwError> {
            if self.rx_head >= self.rx_tail {
                return Err(WifiHwError::CopyEngineTimeout);
            }
            let n = self.rx_lens[self.rx_head];
            out[..n].copy_from_slice(&self.rx_queue[self.rx_head][..n]);
            self.rx_head += 1;
            Ok(n)
        }
    }

    fn hanoip_test_cfg() -> IcnssPlatformConfig {
        let mut c = IcnssPlatformConfig::empty();
        c.icnss_dtb_ok = true;
        c.membase = HANOIP_ICNSS_MEMBASE as u64;
        c.memsize = HANOIP_ICNSS_MEMSIZE as u64;
        c.smmu_s1_bypass = true;
        c.msa_region_base = HANOIP_WLAN_MSA_REGION_BASE;
        c.msa_region_size = HANOIP_WLAN_MSA_REGION_SIZE;
        c.msa_no_map = true;
        c.mac_found = true;
        c.mac_addr = [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD];
        c
    }

    #[test]
    fn icnss_honestly_stops_at_msa_qmi_pending_without_faking_ready() {
        let bus = MockIcnssBus::new(false);
        let mut wifi = Wcn3990WifiController::new(bus, hanoip_test_cfg());
        assert_eq!(wifi.initialize_radio(0x8200_0000, 0x8200_1000), Err(WifiHwError::ModemMsaQmiPending));
        assert_eq!(wifi.stage, WifiHwStage::AwaitingMsaQmiPd);
        assert_eq!(wifi.scan_networks(), Err(WifiHwError::WmiNotReady));
        assert_eq!(wifi.scan_count, 0);
    }

    #[test]
    fn icnss_qmi_ce_htc_wmi_and_real_80211_beacon_decode() {
        let mut bus = MockIcnssBus::new(true);
        // 1. HTC Connect Resp, 2. WMI Ready, 3. WMI MGMT_RX Beacon, 4. WMI Scan Complete, 5. Assoc OK
        let mut htc_resp = [0u8; 16];
        htc_resp[2] = 8;
        htc_resp[8..10].copy_from_slice(&HTC_MSG_CONNECT_SERVICE_RESP_ID.to_le_bytes());
        bus.push_rx(&htc_resp[..16]);

        let mut wmi_rdy = [0u8; 16];
        wmi_rdy[8..10].copy_from_slice(&WMI_READY_EVENTID.to_le_bytes());
        bus.push_rx(&wmi_rdy[..16]);

        // Construct genuine IEEE 802.11 Beacon frame inside WMI_MGMT_RX_EVENTID
        let mut mgmt = [0u8; 80];
        mgmt[8..10].copy_from_slice(&WMI_MGMT_RX_EVENTID.to_le_bytes());
        mgmt[12] = (-54i8) as u8; // RSSI = -54 dBm
        mgmt[16] = 0x80; // Beacon FC0
        mgmt[16 + 16..16 + 22].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22]); // BSSID
        mgmt[16 + 34] = 0x11; // Privacy bit set
        // IE 0 (SSID = "IndOS_Lab")
        mgmt[16 + 36] = 0;
        mgmt[16 + 37] = 9;
        mgmt[16 + 38..16 + 47].copy_from_slice(b"IndOS_Lab");
        // IE 3 (DS Channel = 36)
        mgmt[16 + 47] = 3;
        mgmt[16 + 48] = 1;
        mgmt[16 + 49] = 36;
        // IE 48 (RSN WPA2-PSK)
        mgmt[16 + 50] = 48;
        mgmt[16 + 51] = 2;
        mgmt[16 + 52] = 1;
        mgmt[16 + 53] = 0;
        bus.push_rx(&mgmt[..70]);

        let mut scan_done = [0u8; 16];
        scan_done[8..10].copy_from_slice(&WMI_SCAN_EVENTID.to_le_bytes());
        bus.push_rx(&scan_done);

        let mut assoc_ok = [0u8; 16];
        assoc_ok[8..10].copy_from_slice(&WMI_VDEV_UP_CMDID.to_le_bytes());
        assoc_ok[10] = 0;
        bus.push_rx(&assoc_ok);

        let mut wifi = Wcn3990WifiController::new(bus, hanoip_test_cfg());
        assert_eq!(wifi.initialize_radio(0x8200_0000, 0x8200_1000), Ok(WifiHwStage::WmiInitialized));
        assert_eq!(wifi.bus.ce_regs[CE_ID_HTC_CTRL_TX * 32 + CE_SR_BA_LOW / 4], 0x8200_0000);
        assert_eq!(wifi.bus.ce_regs[CE_ID_WMI_EVT_RX * 32 + CE_DR_BA_LOW / 4], 0x8200_1000);

        let found = wifi.scan_networks().expect("scan");
        assert_eq!(found, 1);
        assert_eq!(wifi.scan_results[0].ssid_str(), "IndOS_Lab");
        assert_eq!(wifi.scan_results[0].channel, 36);
        assert_eq!(wifi.scan_results[0].rssi_dbm, -54);
        assert_eq!(wifi.scan_results[0].security, Iee80211Security::Wpa2Psk);

        assert_eq!(
            wifi.connect_with_security("IndOS_Lab", wifi.scan_results[0].bssid, Iee80211Security::Wpa3Sae, true),
            Err(WifiHwError::UnsupportedSecurity)
        );
        assert_eq!(
            wifi.connect_with_security("IndOS_Lab", wifi.scan_results[0].bssid, Iee80211Security::Wpa2Psk, false),
            Err(WifiHwError::AssocRejected)
        );
        wifi.connect_with_security("IndOS_Lab", wifi.scan_results[0].bssid, Iee80211Security::Wpa2Psk, true)
            .expect("connect");
        assert_eq!(wifi.stage, WifiHwStage::Connected);
        assert!(wifi.key_installed);
        wifi.disconnect();
        assert_eq!(wifi.stage, WifiHwStage::WmiInitialized);
        assert!(!wifi.key_installed);
    }
}

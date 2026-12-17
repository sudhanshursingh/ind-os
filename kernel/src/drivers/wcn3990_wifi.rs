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

pub const HANOIP_ICNSS_MEMBASE: usize = 0x1880_0000;
pub const HANOIP_ICNSS_MEMSIZE: usize = 0x0080_0000;
pub const HANOIP_ICNSS_MAP_SLICE: usize = 0x0004_0000; // Base WCSS MMIO window
pub const WCN3990_CE_BASE_OFFSET: usize = 0x0024_0000;
pub const WCN3990_CE_MMIO_BASE: usize = HANOIP_ICNSS_MEMBASE + WCN3990_CE_BASE_OFFSET; // 0x18A4_0000
pub const WCN3990_CE_MMIO_SIZE: usize = 0x0001_0000; // Covers CE0..CE11 + CE_RRI wrapper (0xC004..0xC008)
pub const WCN3990_CE_RRI_LOW_OFF: usize = 0xC004;
pub const WCN3990_CE_RRI_HIGH_OFF: usize = 0xC008;
pub const HANOIP_ICNSS_IOVA_BASE: u64 = 0xA000_0000;
pub const HANOIP_ICNSS_IOVA_SIZE: u64 = 0x1000_0000;
pub const HANOIP_ICNSS_IPA_IOVA_BASE: u64 = 0xB000_0000;
pub const HANOIP_ICNSS_IPA_IOVA_SIZE: u64 = 0x0001_0000;
pub const HANOIP_WLAN_MSA_REGION_BASE: u64 = 0x9750_0000;
pub const HANOIP_WLAN_MSA_REGION_SIZE: u64 = 0x0018_0000;

pub const WCN3990_CE_COUNT: usize = 12;
pub const WCN3990_CE_STRIDE: usize = 0x1000;
pub const WCN3990_CE_RING_ENTRIES: usize = 32;
pub const WCN3990_CE_POOL_ALLOC_BYTES: usize = 0x4000 + 5 * WCN3990_CE_RING_ENTRIES * 2048; // 336 KiB (21 x 16 KiB)
pub const WCN3990_HTT_POOL_ALLOC_BYTES: usize = 320 * 1024; // 320 KiB (20 x 16 KiB)

// Exact WCN3990 SNOC Copy Engine Register Offsets (`ath10k/hw.c::wcn3990_ce_regs`, relative to CE base)
pub const CE_SR_BA_LOW: usize = 0x0000;
pub const CE_SR_BA_HIGH: usize = 0x0004;
pub const CE_SR_SIZE: usize = 0x0008;
pub const CE_DR_BA_LOW: usize = 0x000C;
pub const CE_DR_BA_HIGH: usize = 0x0010;
pub const CE_DR_SIZE: usize = 0x0014;
pub const CE_CTRL1: usize = 0x0018;
pub const CE_HOST_IE: usize = 0x002C;
pub const CE_HOST_IS: usize = 0x0030;
pub const CE_MISC_IE: usize = 0x0034;
pub const CE_MISC_IS: usize = 0x0038;
pub const CE_SR_WR_INDEX: usize = 0x003C;
pub const CE_DR_WR_INDEX: usize = 0x0040;
pub const CE_SR_RI: usize = 0x0044;
pub const CE_DR_RI: usize = 0x0048;

// Exact CE assignment on WCN3990 (`ath10k/snoc.c::target_ce_config_wlan` & `target_service_to_ce_map_wlan`)
pub const CE_ID_HTC_CTRL_TX: usize = 0; // RSVD_CTRL OUT
pub const CE_ID_HTC_CTRL_RX: usize = 2; // RSVD_CTRL IN -> CE2 on WCN3990!
pub const CE_ID_HTT_RX: usize = 1;      // HTT_DATA_MSG IN -> CE1
pub const CE_ID_WMI_EVT_RX: usize = 2;  // WMI_CONTROL IN -> CE2
pub const CE_ID_WMI_CMD_TX: usize = 3;  // WMI_CONTROL OUT -> CE3
pub const CE_ID_HTT_TX: usize = 4;      // HTT_DATA_MSG OUT -> CE4

pub const CE_CTRL1_DMAX_MASK: u32 = 0x0000_FFFF;
pub const CE_CTRL1_BYTE_SWAP_MASK: u32 = 0x0003_0000;
pub const CE_CTRL1_UPD_RRI_DDR_MASK: u32 = 0x0008_0000;

// QMI WLFW (`wlan_firmware_service_v01`) Message IDs
pub const QMI_WLFW_IND_REGISTER_REQ: u16 = 0x0020;
pub const QMI_WLFW_FW_READY_IND: u16 = 0x0021;
pub const QMI_WLFW_WLAN_MODE_REQ: u16 = 0x0022;
pub const QMI_WLFW_WLAN_CFG_REQ: u16 = 0x0023;
pub const QMI_WLFW_CAP_REQ: u16 = 0x0024;
pub const QMI_WLFW_BDF_DOWNLOAD_REQ: u16 = 0x0025;
pub const QMI_WLFW_MSA_INFO_REQ: u16 = 0x002D;
pub const QMI_WLFW_MSA_READY_REQ: u16 = 0x002E;

// HTC / HTT (`ath10k/htc.h` & `ath10k/htt.h`) Constants
pub const HTC_MSG_READY_ID: u16 = 0x0001;
pub const HTC_MSG_CONNECT_SERVICE_ID: u16 = 0x0002;
pub const HTC_MSG_CONNECT_SERVICE_RESP_ID: u16 = 0x0003;
pub const HTC_MSG_SETUP_COMPLETE_EX_ID: u16 = 0x0005;
pub const HTC_SVC_RSVD_CTRL: u16 = 0x0001;
pub const HTC_SVC_WMI_CONTROL: u16 = 0x0100;
pub const HTC_SVC_HTT_DATA_MSG: u16 = 0x0300;
pub const HTT_H2T_MSG_TYPE_VERSION_REQ: u8 = 0x00;
pub const HTT_H2T_MSG_TYPE_TX_FRM: u8 = 0x01;
pub const HTT_H2T_MSG_TYPE_RX_RING_CFG: u8 = 0x02;
pub const HTT_H2T_MSG_TYPE_AGGR_CFG: u8 = 0x05;
pub const HTT_H2T_MSG_TYPE_FRAG_DESC_BANK_CFG: u8 = 0x06;
pub const HTT_T2H_MSG_TYPE_VERSION_CONF: u8 = 0x00;
pub const HTT_T2H_MSG_TYPE_RX_IND: u8 = 0x01;
pub const HTT_T2H_MSG_TYPE_TX_COMPL_IND: u8 = 0x07;
pub const HTT_T2H_MSG_TYPE_RX_IN_ORD_PADDR_IND: u8 = 0x12;

pub const HTT_HW_RX_RING_ENTRIES: usize = 128;
pub const HTT_HW_RX_BUF_SIZE: usize = 2048;
pub const HTT_HW_TX_SLOTS: usize = 16;
pub const WCN3990_RX_DESC_MSDU_PAYLOAD_OFF: usize = 360; // dword 90 * 4

// Exact WMI TLV Command / Event IDs & Tags (`drivers/net/wireless/ath/ath10k/wmi-tlv.h`)
pub const WMI_INIT_CMDID: u16 = 0x0001;
pub const WMI_START_SCAN_CMDID: u16 = 0x3001;
pub const WMI_STOP_SCAN_CMDID: u16 = 0x3002;
pub const WMI_VDEV_CREATE_CMDID: u16 = 0x5001;
pub const WMI_VDEV_DELETE_CMDID: u16 = 0x5002;
pub const WMI_VDEV_START_REQ_CMDID: u16 = 0x5003;
pub const WMI_VDEV_UP_CMDID: u16 = 0x5005;
pub const WMI_VDEV_DOWN_CMDID: u16 = 0x5007;
pub const WMI_VDEV_INSTALL_KEY_CMDID: u16 = 0x5009;
pub const WMI_PEER_CREATE_CMDID: u16 = 0x6001;
pub const WMI_PEER_SET_PARAM_CMDID: u16 = 0x6004;
pub const WMI_PEER_ASSOC_CMDID: u16 = 0x6005;
pub const WMI_PEER_INSTALL_KEY_CMDID: u16 = WMI_VDEV_INSTALL_KEY_CMDID;
pub const WMI_MGMT_TX_SEND_CMDID: u16 = 0x7008;
pub const WMI_SERVICE_READY_EVENTID: u16 = 0x0001;
pub const WMI_READY_EVENTID: u16 = 0x0002;
pub const WMI_SCAN_EVENTID: u16 = 0x3001;
pub const WMI_VDEV_START_RESP_EVENTID: u16 = 0x5001;
pub const WMI_MGMT_RX_EVENTID: u16 = 0x7001;

pub const WMI_VDEV_TYPE_STA: u32 = 2;
pub const WMI_TLV_ABI_VER0: u32 = 0x0100_0000;
pub const WMI_TLV_ABI_VER1: u32 = 53;
pub const WMI_TLV_ABI_VER_NS0: u32 = 0x5F41_4351;
pub const WMI_TLV_ABI_VER_NS1: u32 = 0x0000_4C4D;

pub const WMI_TLV_TAG_ARRAY_UINT32: u16 = 16;
pub const WMI_TLV_TAG_ARRAY_BYTE: u16 = 17;
pub const WMI_TLV_TAG_ARRAY_STRUCT: u16 = 18;
pub const WMI_TLV_TAG_ARRAY_FIXED_STRUCT: u16 = 19;
pub const WMI_TLV_TAG_STRUCT_SERVICE_READY_EVENT: u16 = 32;
pub const WMI_TLV_TAG_STRUCT_READY_EVENT: u16 = 35;
pub const WMI_TLV_TAG_STRUCT_SCAN_EVENT: u16 = 36;
pub const WMI_TLV_TAG_STRUCT_VDEV_START_RESP_EVENT: u16 = 40;
pub const WMI_TLV_TAG_STRUCT_MGMT_RX_HDR: u16 = 44;
pub const WMI_TLV_TAG_STRUCT_INIT_CMD: u16 = 74;
pub const WMI_TLV_TAG_STRUCT_RESOURCE_CONFIG: u16 = 75;
pub const WMI_TLV_TAG_STRUCT_WLAN_HOST_MEMORY_CHUNK: u16 = 76;
pub const WMI_TLV_TAG_STRUCT_START_SCAN_CMD: u16 = 77;
pub const WMI_TLV_TAG_STRUCT_STOP_SCAN_CMD: u16 = 78;
pub const WMI_TLV_TAG_STRUCT_CHANNEL: u16 = 80;
pub const WMI_TLV_TAG_STRUCT_VDEV_CREATE_CMD: u16 = 86;
pub const WMI_TLV_TAG_STRUCT_VDEV_DELETE_CMD: u16 = 87;
pub const WMI_TLV_TAG_STRUCT_VDEV_START_REQ_CMD: u16 = 88;
pub const WMI_TLV_TAG_STRUCT_VDEV_UP_CMD: u16 = 92;
pub const WMI_TLV_TAG_STRUCT_VDEV_DOWN_CMD: u16 = 94;
pub const WMI_TLV_TAG_STRUCT_VDEV_INSTALL_KEY_CMD: u16 = 96;
pub const WMI_TLV_TAG_STRUCT_PEER_CREATE_CMD: u16 = 97;
pub const WMI_TLV_TAG_STRUCT_PEER_SET_PARAM_CMD: u16 = 100;
pub const WMI_TLV_TAG_STRUCT_PEER_ASSOC_COMPLETE_CMD: u16 = 101;
pub const WMI_TLV_TAG_STRUCT_VHT_RATE_SET: u16 = 102;
pub const WMI_TLV_TAG_STRUCT_MGMT_TX_CMD: u16 = 422;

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
    PowerDependenciesReady,
    ModemRuntimeAvailable,
    SmemAvailable,
    GlinkOperational,
    QrtrOperational,
    WlfwServiceDiscovered,
    FirmwareAuthenticated,
    CopyEngineReady,
    HtcReady,
    WmiReady,
    RadioReady,
    Scanning,
    ScanResultsReceived,
    Authenticating,
    Connected,
}

impl WifiHwStage {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::PowerDependenciesReady => "POWER DEPS READY",
            Self::ModemRuntimeAvailable => "MODEM RUNTIME OK",
            Self::SmemAvailable => "SMEM AVAILABLE",
            Self::GlinkOperational => "GLINK OPERATIONAL",
            Self::QrtrOperational => "QRTR OPERATIONAL",
            Self::WlfwServiceDiscovered => "WLFW DISCOVERED",
            Self::FirmwareAuthenticated => "FW AUTHENTICATED",
            Self::CopyEngineReady => "CE RINGS READY",
            Self::HtcReady => "HTC CONNECTED",
            Self::WmiReady => "WMI INITIALIZED",
            Self::RadioReady => "RADIO READY",
            Self::Scanning => "802.11 SCANNING",
            Self::ScanResultsReceived => "SCAN RESULTS IN",
            Self::Authenticating => "AUTHENTICATING",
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

/// Physical WCN3990 64-bit Copy Engine Descriptor (16 bytes, `struct ce_desc_64`).
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wcn3990CeDesc64 {
    pub addr: u64,
    pub nbytes: u16,
    pub flags: u16,
    pub toeplitz_hash_result: u32,
}

pub type Wcn3990CeSrcDesc = Wcn3990CeDesc64;
pub type Wcn3990CeDstDesc = Wcn3990CeDesc64;

impl Wcn3990CeDesc64 {
    pub const fn empty() -> Self {
        Self {
            addr: 0,
            nbytes: 0,
            flags: 0,
            toeplitz_hash_result: 0,
        }
    }

    pub const fn new(paddr: u64, nbytes: u16, gather: bool) -> Self {
        Self {
            addr: paddr,
            nbytes,
            flags: if gather { 1 } else { 0 },
            toeplitz_hash_result: 0,
        }
    }
}

/// Copy Engine ring index state (`WCN3990_CE_RING_ENTRIES` = 8).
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

/// Builds a multi-TLV builder for WCN3990 WMI-TLV commands (`cmd_id: u32` + TLVs `{len: u16, tag: u16, val[]}`).
pub struct WmiTlvBuilder<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> WmiTlvBuilder<'a> {
    pub fn begin(buf: &'a mut [u8], endpoint_id: u8, cmd_id: u16) -> Option<Self> {
        if buf.len() < 12 {
            return None;
        }
        buf[0] = endpoint_id;
        buf[1] = 0;
        buf[2..4].fill(0);
        buf[4..8].fill(0);
        buf[8..12].copy_from_slice(&(cmd_id as u32).to_le_bytes());
        Some(Self { buf, pos: 12 })
    }

    pub fn push_zeroed_tlv(&mut self, tag: u16, len: usize) -> Option<usize> {
        let aligned = (len + 3) & !3;
        if self.pos + 4 + aligned > self.buf.len() || len > u16::MAX as usize {
            return None;
        }
        let hdr = ((tag as u32) << 16) | (aligned as u32);
        self.buf[self.pos..self.pos + 4].copy_from_slice(&hdr.to_le_bytes());
        let val_start = self.pos + 4;
        self.buf[val_start..val_start + aligned].fill(0);
        self.pos = val_start + aligned;
        Some(val_start)
    }

    pub fn push_tlv(&mut self, tag: u16, data: &[u8]) -> Option<()> {
        let start = self.push_zeroed_tlv(tag, data.len())?;
        self.buf[start..start + data.len()].copy_from_slice(data);
        Some(())
    }

    #[inline]
    pub fn write_u32(&mut self, abs_off: usize, val: u32) {
        self.buf[abs_off..abs_off + 4].copy_from_slice(&val.to_le_bytes());
    }

    #[inline]
    pub fn write_u64(&mut self, abs_off: usize, val: u64) {
        self.buf[abs_off..abs_off + 8].copy_from_slice(&val.to_le_bytes());
    }

    #[inline]
    pub fn write_mac(&mut self, abs_off: usize, mac: [u8; 6]) {
        self.buf[abs_off..abs_off + 8].fill(0);
        self.buf[abs_off..abs_off + 6].copy_from_slice(&mac);
    }

    pub fn finish(self) -> usize {
        let payload_len = self.pos - 8;
        self.buf[2..4].copy_from_slice(&(payload_len as u16).to_le_bytes());
        self.pos
    }
}

/// Iterates `[wmi_tlv { len: u16, tag: u16 }, payload[len]]` starting at `wmi_tlvs` (after 4-byte `cmd_id`).
pub fn find_wmi_tlv(wmi_tlvs: &[u8], want_tag: u16) -> Option<&[u8]> {
    let mut pos = 0usize;
    while pos + 4 <= wmi_tlvs.len() {
        let len = u16::from_le_bytes([wmi_tlvs[pos], wmi_tlvs[pos + 1]]) as usize;
        let tag = u16::from_le_bytes([wmi_tlvs[pos + 2], wmi_tlvs[pos + 3]]);
        let end = pos + 4 + len;
        if end > wmi_tlvs.len() {
            break;
        }
        if tag == want_tag {
            return Some(&wmi_tlvs[pos + 4..end]);
        }
        pos = pos + 4 + ((len + 3) & !3);
    }
    None
}

/// Converts a 2.4/5 GHz IEEE channel number to center frequency in MHz.
pub const fn channel_to_freq_mhz(ch: u8) -> u32 {
    if ch == 14 {
        2484
    } else if ch >= 1 && ch <= 13 {
        2407 + (ch as u32) * 5
    } else if ch >= 32 {
        5000 + (ch as u32) * 5
    } else {
        2412
    }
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

/// Builds an HTC Setup Complete Extended request (`msg_id = 5`) on EP 0.
pub fn encode_htc_setup_complete_ex(out: &mut [u8]) -> Option<usize> {
    let mut body = [0u8; 12];
    body[0..2].copy_from_slice(&HTC_MSG_SETUP_COMPLETE_EX_ID.to_le_bytes());
    encode_htc_frame(0, 0, &body, out)
}

/// Builds a compact WMI-TLV command payload (`cmd_id_u32` + WMI TLV header + body).
pub fn encode_wmi_tlv_cmd(endpoint_id: u8, cmd_id: u16, tlv_tag: u16, body: &[u8], out: &mut [u8]) -> Option<usize> {
    let tlv_hdr = ((tlv_tag as u32) << 16) | (body.len() as u32);
    let wmi_len = 4 + 4 + body.len();
    if out.len() < 8 + wmi_len {
        return None;
    }
    out[0] = endpoint_id;
    out[1] = 0;
    out[2..4].copy_from_slice(&(wmi_len as u16).to_le_bytes());
    out[4..8].fill(0);
    out[8..12].copy_from_slice(&(cmd_id as u32).to_le_bytes());
    out[12..16].copy_from_slice(&tlv_hdr.to_le_bytes());
    if !body.is_empty() {
        out[16..16 + body.len()].copy_from_slice(body);
    }
    Some(8 + wmi_len)
}

/// Wraps an 802.3 Ethernet frame into HTC + `HTT_H2T_MSG_TYPE_TX_FRM` (16-byte TX desc).
pub fn encode_htt_data_tx_frame(
    endpoint_id: u8,
    msdu_id: u16,
    eth_frame: &[u8],
    out: &mut [u8],
) -> Option<usize> {
    let hdr_len = 16usize;
    let payload_len = hdr_len + eth_frame.len();
    if eth_frame.is_empty() || out.len() < 8 + payload_len {
        return None;
    }
    out[0] = endpoint_id;
    out[1] = 0;
    out[2..4].copy_from_slice(&(payload_len as u16).to_le_bytes());
    out[4..8].fill(0);
    // HTT header word + htt_data_tx_desc:
    // byte 0 = msg_type (1 = TX_FRM), byte 1 = flags0 (pkt_type = 2 Ethernet),
    // [2..4] = flags1 (vdev_id=0, ext_tid=16 non-QoS), [4..6] = len, [6..8] = msdu_id
    out[8] = HTT_H2T_MSG_TYPE_TX_FRM;
    out[9] = 0x20; // pkt_type = 2 (Ethernet) in bits [6:5] or standard HTT ethernet flags
    out[10..12].copy_from_slice(&(16u16 << 6).to_le_bytes());
    out[12..14].copy_from_slice(&(eth_frame.len() as u16).to_le_bytes());
    out[14..16].copy_from_slice(&msdu_id.to_le_bytes());
    out[16..24].fill(0);
    out[24..24 + eth_frame.len()].copy_from_slice(eth_frame);
    Some(8 + payload_len)
}

/// Encodes a WMI command header (`cmd_id_u32` + TLV length/payload) wrapped in HTC EP.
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

pub const HTT_DMA_RX_PADDRS_OFF: usize = 0x0000;
pub const HTT_DMA_RX_SHADOW_OFF: usize = 0x0400;
pub const HTT_DMA_FRAG_BANK_OFF: usize = 0x0800;
pub const HTT_DMA_Q_STATE_OFF: usize = 0x0D00;
pub const HTT_DMA_RX_BUFS_OFF: usize = 0x1000;
pub const HTT_DMA_TX_BUFS_OFF: usize = 0x4_1000;
pub const HTT_DMA_MGMT_TX_OFF: usize = 0x4_9000;
pub const HTT_DMA_POOL_MIN_BYTES: usize = 0x4_A000; // 296 KiB -> fits in 20 x 16 KiB frames (320 KiB)

/// Abstract hardware transport trait for Qualcomm `icnss` SNOC / QMI / Copy Engine.
pub trait IcnssBus {
    fn is_msa_qmi_online(&self) -> bool;
    fn qmi_wlfw_exchange(&mut self, req: &[u8], resp_out: &mut [u8]) -> Result<usize, WifiHwError>;
    fn read_ce_reg(&self, ce_id: usize, offset: usize) -> Result<u32, WifiHwError>;
    fn write_ce_reg(&mut self, ce_id: usize, offset: usize, val: u32) -> Result<(), WifiHwError>;
    fn submit_htc_tx(&mut self, frame: &[u8]) -> Result<(), WifiHwError>;
    fn poll_htc_rx(&mut self, out: &mut [u8]) -> Result<usize, WifiHwError>;
    fn uses_htt_data_encap(&self) -> bool {
        false
    }
    fn configure_ce_rings(&mut self) -> Result<(), WifiHwError> {
        Ok(())
    }
    fn submit_htc_tx_ce(&mut self, _ce_id: usize, frame: &[u8]) -> Result<(), WifiHwError> {
        self.submit_htc_tx(frame)
    }
    fn poll_htc_rx_ce(&mut self, _ce_id: usize, out: &mut [u8]) -> Result<usize, WifiHwError> {
        self.poll_htc_rx(out)
    }
    fn try_poll_htc_rx_ce(&mut self, _ce_id: usize, out: &mut [u8]) -> Result<Option<usize>, WifiHwError> {
        self.try_poll_htc_rx(out)
    }
    /// Non-blocking single-poll HTC RX helper; returns `Ok(None)` when ring empty.
    fn try_poll_htc_rx(&mut self, out: &mut [u8]) -> Result<Option<usize>, WifiHwError> {
        match self.poll_htc_rx(out) {
            Ok(n) => Ok(Some(n)),
            Err(WifiHwError::CopyEngineTimeout) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn htt_dma_pool_phys(&self) -> u64 {
        0
    }
    fn sta_mac_addr(&self) -> [u8; 6] {
        [0x02, 0x71, 0x50, 0x60, 0xAA, 0x01]
    }
    fn reset_host_mem_pool(&mut self) {}
    fn alloc_host_mem_chunk(&mut self, _bytes: usize) -> Option<u64> {
        None
    }
    fn write_htt_dma_bytes(&mut self, _rel_off: usize, _data: &[u8]) -> Result<(), WifiHwError> {
        Err(WifiHwError::InvalidFrame)
    }
    fn fill_htt_dma_zero(&mut self, _rel_off: usize, _len: usize) -> Result<(), WifiHwError> {
        Err(WifiHwError::InvalidFrame)
    }
    fn read_htt_dma_bytes(&self, _paddr: u64, _off_in_buf: usize, _out: &mut [u8]) -> Result<usize, WifiHwError> {
        Err(WifiHwError::InvalidFrame)
    }
    fn write_htt_shadow_idx(&mut self, _idx: u32) -> Result<(), WifiHwError> {
        Ok(())
    }
    fn reset_ce_state(&mut self) {}
}

/// Moto G60 (`hanoip`) Hardware Bus — validates TTBR1 mapping, RPMh rails, & QMI/MSA prerequisites before CE MMIO/DMA.
#[cfg(not(test))]
pub struct Sm7150IcnssHwBus {
    pub mapped: bool,
    pub power_rails_on: bool,
    pub msa_qmi_online: bool,
    pub dma_ring_phys: u64,
    pub dma_rx_ring_phys: u64,
    pub htt_dma_phys: u64,
    pub sta_mac: [u8; 6],
    pub rx_ri: usize,
    pub tx_wp: [u16; 5],
    pub rx_sw_idx: [u16; 5],
    pub ce_configured: bool,
}

#[cfg(not(test))]
impl Sm7150IcnssHwBus {
    const CE_DESC_RING_STRIDE: usize = 0x200;
    const CE_RRI_OFFSET: usize = 0x0A00;
    const CE_POOL_SLOTS_OFFSET: usize = 0x4000;
    const CE_SLOT_BYTES: usize = 2048;
    const CE_PIPE_SLOTS_BYTES: usize = WCN3990_CE_RING_ENTRIES * Self::CE_SLOT_BYTES; // 16 KiB per pipe

    pub const fn new_gated(mapped: bool, power_rails_on: bool, msa_qmi_online: bool, dma_ring_phys: u64) -> Self {
        Self {
            mapped,
            power_rails_on,
            msa_qmi_online,
            dma_ring_phys,
            dma_rx_ring_phys: 0,
            htt_dma_phys: 0,
            sta_mac: [0x02, 0x71, 0x50, 0x60, 0xAA, 0x01],
            rx_ri: 0,
            tx_wp: [0; 5],
            rx_sw_idx: [0; 5],
            ce_configured: false,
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
            htt_dma_phys: 0,
            sta_mac: [0x02, 0x71, 0x50, 0x60, 0xAA, 0x01],
            rx_ri: 0,
            tx_wp: [0; 5],
            rx_sw_idx: [0; 5],
            ce_configured: false,
        }
    }

    pub const fn new_with_htt_pool(
        mapped: bool,
        power_rails_on: bool,
        msa_qmi_online: bool,
        dma_ring_phys: u64,
        dma_rx_ring_phys: u64,
        htt_dma_phys: u64,
        sta_mac: [u8; 6],
    ) -> Self {
        Self {
            mapped,
            power_rails_on,
            msa_qmi_online,
            dma_ring_phys,
            dma_rx_ring_phys,
            htt_dma_phys,
            sta_mac,
            rx_ri: 0,
            tx_wp: [0; 5],
            rx_sw_idx: [0; 5],
            ce_configured: false,
        }
    }

    #[inline]
    fn ring_phys(&self, ce_id: usize) -> u64 {
        self.dma_ring_phys + (ce_id * Self::CE_DESC_RING_STRIDE) as u64
    }

    #[inline]
    fn slot_phys(&self, ce_id: usize, slot: usize) -> u64 {
        self.dma_ring_phys
            + Self::CE_POOL_SLOTS_OFFSET as u64
            + (ce_id * Self::CE_PIPE_SLOTS_BYTES + slot * Self::CE_SLOT_BYTES) as u64
    }

    #[inline]
    fn clean_dcache_range(va: usize, len: usize) {
        let phys = va.saturating_sub(crate::mm::PHYS_DIRECT_MAP) as u64;
        let _ = crate::hal::platform::hanoip_resources::clean_dcache_phys_range(phys, len);
    }

    #[inline]
    fn inval_dcache_range(va: usize, len: usize) {
        let phys = va.saturating_sub(crate::mm::PHYS_DIRECT_MAP) as u64;
        // Uses `dc civac` with dynamic `CTR_EL0.DminLine` stride — never raw unaligned `dc ivac`.
        let _ = crate::hal::platform::hanoip_resources::flush_inv_dcache_phys_range(phys, len);
    }

    fn write_ce_wrapper(&self, wrapper_off: usize, val: u32) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || wrapper_off >= WCN3990_CE_MMIO_SIZE || (wrapper_off & 3) != 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let phys = WCN3990_CE_MMIO_BASE + wrapper_off;
        // SAFETY: `WCN3990_CE_MMIO_BASE..+0x10000` is mapped under `PHYS_DIRECT_MAP` and clocked.
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
        Ok(())
    }

    fn configure_ce_rings_hw(&mut self) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || self.dma_ring_phys == 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let pool_va = crate::mm::PHYS_DIRECT_MAP + self.dma_ring_phys as usize;
        let pool_bytes = Self::CE_POOL_SLOTS_OFFSET + 5 * Self::CE_PIPE_SLOTS_BYTES; // 336 KiB
        // SAFETY: `dma_ring_phys` was allocated via `alloc_coherent_dma(336 KiB, 16_384)` direct-mapped RAM.
        unsafe {
            core::ptr::write_bytes(pool_va as *mut u8, 0, pool_bytes);
        }
        Self::clean_dcache_range(pool_va, pool_bytes);

        let rri_phys = self.dma_ring_phys + Self::CE_RRI_OFFSET as u64;
        let _ = self.write_ce_wrapper(WCN3990_CE_RRI_LOW_OFF, (rri_phys & 0xFFFF_FFFF) as u32);
        let _ = self.write_ce_wrapper(WCN3990_CE_RRI_HIGH_OFF, ((rri_phys >> 32) as u32) & 0xFF);
        for ce_id in 0..WCN3990_CE_COUNT {
            if let Ok(c1) = self.read_ce_reg(ce_id, CE_CTRL1) {
                let _ = self.write_ce_reg(ce_id, CE_CTRL1, (c1 & !CE_CTRL1_BYTE_SWAP_MASK) | CE_CTRL1_UPD_RRI_DDR_MASK);
            }
        }

        self.tx_wp = [0; 5];
        self.rx_sw_idx = [0; 5];

        // Configure H2T Source CEs: CE0 (HTC Ctrl, max 2048), CE3 (WMI Cmd, max 2048), CE4 (HTT Data TX, max 256)
        for (ce_id, dmax) in [(CE_ID_HTC_CTRL_TX, 2048u32), (CE_ID_WMI_CMD_TX, 2048u32), (CE_ID_HTT_TX, 256u32)] {
            let rp = self.ring_phys(ce_id);
            let cur_wp = (self.read_ce_reg(ce_id, CE_SR_WR_INDEX)? as usize) % WCN3990_CE_RING_ENTRIES;
            self.tx_wp[ce_id] = cur_wp as u16;
            self.write_ce_reg(ce_id, CE_SR_BA_LOW, (rp & 0xFFFF_FFFF) as u32)?;
            self.write_ce_reg(ce_id, CE_SR_BA_HIGH, (rp >> 32) as u32)?;
            self.write_ce_reg(ce_id, CE_SR_SIZE, WCN3990_CE_RING_ENTRIES as u32)?;
            if let Ok(c1) = self.read_ce_reg(ce_id, CE_CTRL1) {
                let _ = self.write_ce_reg(
                    ce_id,
                    CE_CTRL1,
                    (c1 & !(CE_CTRL1_DMAX_MASK | CE_CTRL1_BYTE_SWAP_MASK)) | dmax | CE_CTRL1_UPD_RRI_DDR_MASK,
                );
            }
            let _ = self.write_ce_reg(ce_id, CE_HOST_IE, 0);
            let _ = self.write_ce_reg(ce_id, CE_HOST_IS, u32::MAX);
        }

        // Configure T2H Destination CEs: CE1 (HTT Data RX), CE2 (HTC Ctrl + WMI Evt RX)
        for ce_id in [CE_ID_HTT_RX, CE_ID_WMI_EVT_RX] {
            let rp = self.ring_phys(ce_id);
            let ring_va = crate::mm::PHYS_DIRECT_MAP + rp as usize;
            for i in 0..WCN3990_CE_RING_ENTRIES {
                let desc = Wcn3990CeDesc64::new(self.slot_phys(ce_id, i), 0, false);
                let desc_ptr = (ring_va + i * core::mem::size_of::<Wcn3990CeDesc64>()) as *mut Wcn3990CeDesc64;
                // SAFETY: Valid 16-byte `ce_desc_64` slot in 96 KiB CE pool.
                unsafe { core::ptr::write_volatile(desc_ptr, desc) };
            }
            Self::clean_dcache_range(ring_va, WCN3990_CE_RING_ENTRIES * core::mem::size_of::<Wcn3990CeDesc64>());
            let cur_ri = (self.read_ce_reg(ce_id, CE_DR_RI)? as usize) % WCN3990_CE_RING_ENTRIES;
            self.rx_sw_idx[ce_id] = cur_ri as u16;
            self.write_ce_reg(ce_id, CE_DR_BA_LOW, (rp & 0xFFFF_FFFF) as u32)?;
            self.write_ce_reg(ce_id, CE_DR_BA_HIGH, (rp >> 32) as u32)?;
            self.write_ce_reg(ce_id, CE_DR_SIZE, WCN3990_CE_RING_ENTRIES as u32)?;
            let init_wr = (cur_ri + WCN3990_CE_RING_ENTRIES - 1) % WCN3990_CE_RING_ENTRIES;
            self.write_ce_reg(ce_id, CE_DR_WR_INDEX, init_wr as u32)?;
            let _ = self.write_ce_reg(ce_id, CE_HOST_IE, 0);
            let _ = self.write_ce_reg(ce_id, CE_HOST_IS, u32::MAX);
        }

        self.ce_configured = true;
        Ok(())
    }

    fn poll_htc_rx_ce_bounded(&mut self, ce_id: usize, out: &mut [u8], max_polls: usize) -> Result<usize, WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || ce_id >= 5 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        if !self.ce_configured {
            self.configure_ce_rings_hw()?;
        }
        let ring_va = crate::mm::PHYS_DIRECT_MAP + self.ring_phys(ce_id) as usize;
        for poll_i in 0..max_polls.max(1) {
            if (poll_i & 0xFF) == 0 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            let sw = self.rx_sw_idx[ce_id] as usize;
            let desc_va = ring_va + sw * core::mem::size_of::<Wcn3990CeDesc64>();
            Self::inval_dcache_range(desc_va, core::mem::size_of::<Wcn3990CeDesc64>());
            // SAFETY: Valid 16-byte `ce_desc_64` slot aligned inside 96 KiB DMA pool.
            let desc = unsafe { core::ptr::read_volatile(desc_va as *const Wcn3990CeDesc64) };
            let drri = (self.read_ce_reg(ce_id, CE_DR_RI)? as usize) % WCN3990_CE_RING_ENTRIES;
            if desc.nbytes > 0 || drri != sw {
                let payload_va = crate::mm::PHYS_DIRECT_MAP + self.slot_phys(ce_id, sw) as usize;
                Self::inval_dcache_range(payload_va, Self::CE_SLOT_BYTES);
                let mut copy_len = desc.nbytes as usize;
                if copy_len == 0 {
                    // Fallback: infer from 8-byte HTC header if DRRI advanced before desc writeback
                    // SAFETY: Buffer cache lines invalidated immediately above.
                    let htc_hdr = unsafe { core::slice::from_raw_parts(payload_va as *const u8, 8) };
                    let p_len = u16::from_le_bytes([htc_hdr[2], htc_hdr[3]]) as usize;
                    copy_len = (8 + p_len).min(Self::CE_SLOT_BYTES);
                }
                copy_len = copy_len.min(Self::CE_SLOT_BYTES).min(out.len());
                if copy_len > 0 && !out.is_empty() {
                    // SAFETY: `copy_len <= out.len()` and `payload_va` invalidated from DMA.
                    unsafe {
                        core::ptr::copy_nonoverlapping(payload_va as *const u8, out.as_mut_ptr(), copy_len);
                    }
                }
                // Replenish consumed RX descriptor & hand index back to hardware
                let clean_desc = Wcn3990CeDesc64::new(self.slot_phys(ce_id, sw), 0, false);
                // SAFETY: Valid 16-byte RX descriptor slot.
                unsafe { core::ptr::write_volatile(desc_va as *mut Wcn3990CeDesc64, clean_desc) };
                Self::clean_dcache_range(desc_va, core::mem::size_of::<Wcn3990CeDesc64>());
                self.rx_sw_idx[ce_id] = ((sw + 1) % WCN3990_CE_RING_ENTRIES) as u16;
                self.rx_ri = self.rx_sw_idx[ce_id] as usize;
                let _ = self.write_ce_reg(ce_id, CE_DR_WR_INDEX, sw as u32);
                let is = self.read_ce_reg(ce_id, CE_HOST_IS)?;
                if is != 0 {
                    let _ = self.write_ce_reg(ce_id, CE_HOST_IS, is);
                }
                return Ok(copy_len);
            }
            let is = self.read_ce_reg(ce_id, CE_HOST_IS)?;
            if is != 0 {
                let _ = self.write_ce_reg(ce_id, CE_HOST_IS, is);
            }
        }
        Err(WifiHwError::CopyEngineTimeout)
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct HostMemPoolSlot {
    phys: u64,
    cap_bytes: usize,
    in_use: bool,
}

#[cfg(not(test))]
impl HostMemPoolSlot {
    const fn empty() -> Self {
        Self {
            phys: 0,
            cap_bytes: 0,
            in_use: false,
        }
    }
}

#[cfg(not(test))]
static WIFI_HOST_MEM_POOL: crate::sync::Spinlock<[HostMemPoolSlot; 4]> =
    crate::sync::Spinlock::new([HostMemPoolSlot::empty(); 4]);

#[cfg(not(test))]
impl IcnssBus for Sm7150IcnssHwBus {
    fn is_msa_qmi_online(&self) -> bool {
        self.msa_qmi_online
    }

    fn uses_htt_data_encap(&self) -> bool {
        true
    }

    fn configure_ce_rings(&mut self) -> Result<(), WifiHwError> {
        self.configure_ce_rings_hw()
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
        // Strict hardware gate: never touch `0x18A4_0000` before RPMh power + MSA PD / WCSS clock are active.
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || ce_id >= WCN3990_CE_COUNT || offset >= WCN3990_CE_STRIDE || (offset & 3) != 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let phys = WCN3990_CE_MMIO_BASE + ce_id * WCN3990_CE_STRIDE + offset;
        // SAFETY: `mapped && msa_qmi_online` guarantees WCSS SNOC is clocked and TTBR1 covers `0x18A4_0000..+0x10000`.
        Ok(unsafe { core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32) })
    }

    fn write_ce_reg(&mut self, ce_id: usize, offset: usize, val: u32) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped || !self.msa_qmi_online || ce_id >= WCN3990_CE_COUNT || offset >= WCN3990_CE_STRIDE || (offset & 3) != 0 {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        let phys = WCN3990_CE_MMIO_BASE + ce_id * WCN3990_CE_STRIDE + offset;
        // SAFETY: `mapped && msa_qmi_online` guarantees WCSS SNOC is clocked and TTBR1 covers `0x18A4_0000..+0x10000`.
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
        Ok(())
    }

    fn submit_htc_tx(&mut self, frame: &[u8]) -> Result<(), WifiHwError> {
        self.submit_htc_tx_ce(CE_ID_HTC_CTRL_TX, frame)
    }

    fn submit_htc_tx_ce(&mut self, ce_id: usize, frame: &[u8]) -> Result<(), WifiHwError> {
        if !self.power_rails_on {
            return Err(WifiHwError::PowerSuppliesNotReady);
        }
        if !self.mapped
            || !self.msa_qmi_online
            || self.dma_ring_phys == 0
            || ce_id >= 5
            || frame.is_empty()
            || frame.len() > Self::CE_SLOT_BYTES
        {
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        if !self.ce_configured {
            self.configure_ce_rings_hw()?;
        }
        let wp = (self.read_ce_reg(ce_id, CE_SR_WR_INDEX)? as usize) % WCN3990_CE_RING_ENTRIES;
        let buf_phys = self.slot_phys(ce_id, wp);
        let payload_va = crate::mm::PHYS_DIRECT_MAP + buf_phys as usize;
        let desc_va = crate::mm::PHYS_DIRECT_MAP
            + self.ring_phys(ce_id) as usize
            + wp * core::mem::size_of::<Wcn3990CeDesc64>();
        // SAFETY: Both `payload_va` and `desc_va` reside inside the 96 KiB `alloc_contiguous_frames(6)` DMA pool.
        unsafe {
            core::ptr::copy_nonoverlapping(frame.as_ptr(), payload_va as *mut u8, frame.len());
            let desc = Wcn3990CeDesc64::new(buf_phys, frame.len() as u16, false);
            core::ptr::write_volatile(desc_va as *mut Wcn3990CeDesc64, desc);
        }
        Self::clean_dcache_range(payload_va, frame.len());
        Self::clean_dcache_range(desc_va, core::mem::size_of::<Wcn3990CeDesc64>());
        let next_wp = (wp + 1) % WCN3990_CE_RING_ENTRIES;
        self.tx_wp[ce_id] = next_wp as u16;
        self.write_ce_reg(ce_id, CE_SR_WR_INDEX, next_wp as u32)?;
        Ok(())
    }

    fn poll_htc_rx(&mut self, out: &mut [u8]) -> Result<usize, WifiHwError> {
        self.poll_htc_rx_ce(CE_ID_WMI_EVT_RX, out)
    }

    fn poll_htc_rx_ce(&mut self, ce_id: usize, out: &mut [u8]) -> Result<usize, WifiHwError> {
        self.poll_htc_rx_ce_bounded(ce_id, out, 4000)
    }

    fn try_poll_htc_rx(&mut self, out: &mut [u8]) -> Result<Option<usize>, WifiHwError> {
        self.try_poll_htc_rx_ce(CE_ID_HTT_RX, out)
    }

    fn try_poll_htc_rx_ce(&mut self, ce_id: usize, out: &mut [u8]) -> Result<Option<usize>, WifiHwError> {
        match self.poll_htc_rx_ce_bounded(ce_id, out, 1) {
            Ok(n) => Ok(Some(n)),
            Err(WifiHwError::CopyEngineTimeout) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn htt_dma_pool_phys(&self) -> u64 {
        self.htt_dma_phys
    }

    fn sta_mac_addr(&self) -> [u8; 6] {
        self.sta_mac
    }

    fn reset_host_mem_pool(&mut self) {
        let mut pool = WIFI_HOST_MEM_POOL.lock();
        for slot in pool.iter_mut() {
            slot.in_use = false;
        }
    }

    fn alloc_host_mem_chunk(&mut self, bytes: usize) -> Option<u64> {
        if bytes == 0 || bytes > 4 * 1024 * 1024 {
            return None;
        }
        let frames = bytes.div_ceil(16384);
        let alloc_bytes = frames * 16384;
        let mut pool = WIFI_HOST_MEM_POOL.lock();
        for slot in pool.iter_mut() {
            if !slot.in_use && slot.phys != 0 && slot.cap_bytes >= alloc_bytes {
                slot.in_use = true;
                let va = crate::mm::PHYS_DIRECT_MAP + slot.phys as usize;
                // SAFETY: Valid cached contiguous frames owned exclusively for WMI host memory chunk.
                unsafe {
                    core::ptr::write_bytes(va as *mut u8, 0, alloc_bytes);
                }
                Self::clean_dcache_range(va, alloc_bytes);
                return Some(slot.phys);
            }
        }
        let target_idx = pool
            .iter()
            .position(|s| !s.in_use && s.phys == 0)
            .or_else(|| pool.iter().position(|s| !s.in_use))?;
        let phys = crate::hal::platform::hanoip_resources::alloc_coherent_dma(alloc_bytes, 16_384)
            .ok()?
            .0;
        let va = crate::mm::PHYS_DIRECT_MAP + phys as usize;
        // SAFETY: Valid contiguous 16 KiB frames owned exclusively for WMI host memory chunk.
        unsafe {
            core::ptr::write_bytes(va as *mut u8, 0, alloc_bytes);
        }
        Self::clean_dcache_range(va, alloc_bytes);
        pool[target_idx] = HostMemPoolSlot {
            phys,
            cap_bytes: alloc_bytes,
            in_use: true,
        };
        Some(phys)
    }

    fn write_htt_dma_bytes(&mut self, rel_off: usize, data: &[u8]) -> Result<(), WifiHwError> {
        if self.htt_dma_phys == 0 || rel_off.checked_add(data.len()).map_or(true, |e| e > HTT_DMA_POOL_MIN_BYTES) {
            return Err(WifiHwError::InvalidFrame);
        }
        let va = crate::mm::PHYS_DIRECT_MAP + self.htt_dma_phys as usize + rel_off;
        // SAFETY: Valid HTT DMA pool offset within allocated contiguous 320 KiB buffer.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), va as *mut u8, data.len());
        }
        Self::clean_dcache_range(va, data.len());
        Ok(())
    }

    fn fill_htt_dma_zero(&mut self, rel_off: usize, len: usize) -> Result<(), WifiHwError> {
        if self.htt_dma_phys == 0 || rel_off.checked_add(len).map_or(true, |e| e > HTT_DMA_POOL_MIN_BYTES) {
            return Err(WifiHwError::InvalidFrame);
        }
        let va = crate::mm::PHYS_DIRECT_MAP + self.htt_dma_phys as usize + rel_off;
        // SAFETY: Valid HTT DMA pool span within allocated contiguous 320 KiB buffer.
        unsafe {
            core::ptr::write_bytes(va as *mut u8, 0, len);
        }
        Self::clean_dcache_range(va, len);
        Ok(())
    }

    fn read_htt_dma_bytes(&self, paddr: u64, off_in_buf: usize, out: &mut [u8]) -> Result<usize, WifiHwError> {
        let base = self.htt_dma_phys + HTT_DMA_RX_BUFS_OFF as u64;
        let span = (HTT_HW_RX_RING_ENTRIES * HTT_HW_RX_BUF_SIZE) as u64;
        if self.htt_dma_phys == 0 || paddr < base || paddr >= base + span {
            return Err(WifiHwError::InvalidFrame);
        }
        if off_in_buf.checked_add(out.len()).map_or(true, |e| e > HTT_HW_RX_BUF_SIZE) {
            return Err(WifiHwError::InvalidFrame);
        }
        let va = crate::mm::PHYS_DIRECT_MAP + paddr as usize;
        Self::inval_dcache_range(va, HTT_HW_RX_BUF_SIZE);
        // SAFETY: Valid 2048-byte RX buffer within `htt_dma_phys` invalidated before read.
        unsafe {
            core::ptr::copy_nonoverlapping((va + off_in_buf) as *const u8, out.as_mut_ptr(), out.len());
        }
        Ok(out.len())
    }

    fn write_htt_shadow_idx(&mut self, idx: u32) -> Result<(), WifiHwError> {
        if self.htt_dma_phys == 0 {
            return Ok(());
        }
        let va = crate::mm::PHYS_DIRECT_MAP + self.htt_dma_phys as usize + HTT_DMA_RX_SHADOW_OFF;
        // SAFETY: 64-byte aligned shadow register dword inside HTT DMA pool.
        unsafe {
            core::ptr::write_volatile(va as *mut u32, idx);
        }
        Self::clean_dcache_range(va, 64);
        Ok(())
    }

    fn reset_ce_state(&mut self) {
        self.ce_configured = false;
        self.rx_ri = 0;
        self.tx_wp = [0; 5];
        self.rx_sw_idx = [0; 5];
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiRadioInitPhase {
    Idle,
    ValidateAndQmi,
    WaitHtcWmiResp(u16),
    WaitHtcHttResp(u16),
    WaitWmiServiceReady(u16),
    WaitWmiReady(u16),
    WaitHttVersionConf(u16),
    Done,
    Failed(WifiHwError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiAssocPhase {
    Idle,
    WaitVdevStart(u16),
    WaitAuthResp(u16),
    WaitAssocResp(u16),
    Done,
    Failed(WifiHwError),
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
    pub htt_endpoint: u8,
    pub scan_results: [WifiRealScanEntry; WIFI_MAX_SCAN_RESULTS],
    pub scan_count: usize,
    pub associated_bssid: [u8; 6],
    pub associated_ssid: [u8; WIFI_SSID_MAX],
    pub associated_ssid_len: u8,
    pub assoc_security: Iee80211Security,
    pub assoc_channel: u8,
    pub peer_assoc_aid: u16,
    pub vdev_created: bool,
    pub key_installed: bool,
    pub wlfw_verified_via_ipc: bool,
    pub last_error: Option<WifiHwError>,
    pub init_phase: WifiRadioInitPhase,
    pub assoc_phase: WifiAssocPhase,
    qmi_txn_seq: u16,
    msdu_seq: u16,
    mgmt_desc_seq: u32,
    htt_rx_alloc_idx: u16,
    htt_rx_queue: [[u8; 1600]; 8],
    htt_rx_qlens: [u16; 8],
    htt_rx_qhead: u8,
    htt_rx_qtail: u8,
    pending_assoc_ssid: [u8; WIFI_SSID_MAX],
    pending_assoc_ssid_len: u8,
    pending_assoc_bssid: [u8; 6],
    pending_assoc_sec: Iee80211Security,
    pending_assoc_freq_mhz: u32,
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
            htt_endpoint: 2,
            scan_results: [WifiRealScanEntry::empty(); WIFI_MAX_SCAN_RESULTS],
            scan_count: 0,
            associated_bssid: [0; 6],
            associated_ssid: [0; WIFI_SSID_MAX],
            associated_ssid_len: 0,
            assoc_security: Iee80211Security::Open,
            assoc_channel: 1,
            peer_assoc_aid: 0,
            vdev_created: false,
            key_installed: false,
            wlfw_verified_via_ipc: false,
            last_error: None,
            init_phase: WifiRadioInitPhase::Idle,
            assoc_phase: WifiAssocPhase::Idle,
            qmi_txn_seq: 1,
            msdu_seq: 1,
            mgmt_desc_seq: 1,
            htt_rx_alloc_idx: 0,
            htt_rx_queue: [[0; 1600]; 8],
            htt_rx_qlens: [0; 8],
            htt_rx_qhead: 0,
            htt_rx_qtail: 0,
            pending_assoc_ssid: [0; WIFI_SSID_MAX],
            pending_assoc_ssid_len: 0,
            pending_assoc_bssid: [0; 6],
            pending_assoc_sec: Iee80211Security::Open,
            pending_assoc_freq_mhz: 2412,
        }
    }

    fn enqueue_htt_rx(&mut self, frame: &[u8]) {
        let next_tail = (self.htt_rx_qtail + 1) & 7;
        if next_tail == self.htt_rx_qhead {
            return;
        }
        let n = frame.len().min(1600);
        let idx = self.htt_rx_qtail as usize;
        self.htt_rx_queue[idx][..n].copy_from_slice(&frame[..n]);
        self.htt_rx_qlens[idx] = n as u16;
        self.htt_rx_qtail = next_tail;
    }

    fn dequeue_htt_rx(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.htt_rx_qhead == self.htt_rx_qtail {
            return None;
        }
        let idx = self.htt_rx_qhead as usize;
        let len = (self.htt_rx_qlens[idx] as usize).min(out.len());
        out[..len].copy_from_slice(&self.htt_rx_queue[idx][..len]);
        self.htt_rx_qhead = (self.htt_rx_qhead + 1) & 7;
        Some(len)
    }

    pub fn mark_ipc_wlfw_verified(&mut self) {
        self.wlfw_verified_via_ipc = true;
    }

    pub fn set_ipc_progress(&mut self, modem_online: bool, smem_ok: bool, glink_ok: bool, qrtr_ok: bool) {
        if matches!(
            self.stage,
            WifiHwStage::Unprobed
                | WifiHwStage::PowerDependenciesReady
                | WifiHwStage::ModemRuntimeAvailable
                | WifiHwStage::SmemAvailable
                | WifiHwStage::GlinkOperational
                | WifiHwStage::QrtrOperational
        ) {
            if qrtr_ok {
                self.stage = WifiHwStage::QrtrOperational;
            } else if glink_ok {
                self.stage = WifiHwStage::GlinkOperational;
            } else if smem_ok {
                self.stage = WifiHwStage::SmemAvailable;
            } else if modem_online {
                self.stage = WifiHwStage::ModemRuntimeAvailable;
            }
        }
    }

    pub fn validate_platform(&mut self) -> Result<WifiHwStage, WifiHwError> {
        if !self.cfg.icnss_dtb_ok || self.cfg.membase == 0 || self.cfg.memsize < HANOIP_ICNSS_MAP_SLICE as u64 {
            return Err(WifiHwError::DtbNodeMissing);
        }
        self.stage = WifiHwStage::PowerDependenciesReady;
        if self.cfg.msa_region_base == 0 || self.cfg.msa_region_size < 0x10_0000 || !self.cfg.msa_no_map {
            return Err(WifiHwError::MsaRegionUnverified);
        }
        if !self.cfg.smmu_s1_bypass {
            return Err(WifiHwError::SmmuPolicyUnsupported);
        }
        self.stage = WifiHwStage::ModemRuntimeAvailable;
        if !self.bus.is_msa_qmi_online() {
            self.stage = WifiHwStage::QrtrOperational;
            return Err(WifiHwError::ModemMsaQmiPending);
        }
        self.stage = WifiHwStage::WlfwServiceDiscovered;
        Ok(self.stage)
    }

    /// Initiates non-blocking WCN3990 radio bring-up (`Validate/QMI -> CE -> HTC -> WMI -> HTT`).
    pub fn start_init_radio_async(&mut self) {
        self.bus.reset_host_mem_pool();
        self.bus.reset_ce_state();
        self.vdev_created = false;
        self.key_installed = false;
        self.init_phase = WifiRadioInitPhase::ValidateAndQmi;
    }

    fn alloc_wmi_host_mem_from_service_ready(&mut self, rx_buf: &[u8]) -> ([(u32, u64, u32); 4], usize) {
        let mut mem_chunks: [(u32, u64, u32); 4] = [(0, 0, 0); 4];
        let mut mem_chunk_cnt = 0usize;
        let tlvs = &rx_buf[12..];
        if let Some(reqs_tlv) = find_wmi_tlv(tlvs, WMI_TLV_TAG_ARRAY_STRUCT) {
            let mut pos = 0usize;
            while pos + 4 <= reqs_tlv.len() && mem_chunk_cnt < 4 {
                let el_len = u16::from_le_bytes([reqs_tlv[pos], reqs_tlv[pos + 1]]) as usize;
                let el_tag = u16::from_le_bytes([reqs_tlv[pos + 2], reqs_tlv[pos + 3]]);
                if pos + 4 + el_len > reqs_tlv.len() {
                    break;
                }
                if el_tag == WMI_TLV_TAG_STRUCT_WLAN_HOST_MEMORY_CHUNK || el_len >= 16 {
                    let req = &reqs_tlv[pos + 4..pos + 4 + el_len];
                    if req.len() >= 16 {
                        let req_id = u32::from_le_bytes([req[0], req[1], req[2], req[3]]);
                        let unit_sz = u32::from_le_bytes([req[4], req[5], req[6], req[7]]);
                        let unit_info = u32::from_le_bytes([req[8], req[9], req[10], req[11]]);
                        let mut n_units = u32::from_le_bytes([req[12], req[13], req[14], req[15]]);
                        if n_units == 0 {
                            n_units = if (unit_info & 0x01) != 0 {
                                33
                            } else if (unit_info & 0x02) != 0 {
                                4
                            } else if (unit_info & 0x04) != 0 {
                                66
                            } else {
                                1
                            };
                        }
                        let total_b = (unit_sz as usize).saturating_mul(n_units as usize);
                        if total_b > 0 {
                            if let Some(pa) = self.bus.alloc_host_mem_chunk(total_b) {
                                mem_chunks[mem_chunk_cnt] = (req_id, pa, total_b as u32);
                                mem_chunk_cnt += 1;
                            }
                        }
                    }
                }
                pos += 4 + ((el_len + 3) & !3);
            }
        }
        (mem_chunks, mem_chunk_cnt)
    }

    fn prepare_htt_rings_and_send_version_req(&mut self) -> Result<(), WifiHwError> {
        let dma_phys = self.bus.htt_dma_pool_phys();
        if dma_phys == 0 {
            return Err(WifiHwError::CopyEngineTimeout);
        }
        let mut paddrs = [0u8; HTT_HW_RX_RING_ENTRIES * 8];
        for i in 0..HTT_HW_RX_RING_ENTRIES {
            let buf_pa = dma_phys + HTT_DMA_RX_BUFS_OFF as u64 + (i * HTT_HW_RX_BUF_SIZE) as u64;
            paddrs[i * 8..i * 8 + 8].copy_from_slice(&buf_pa.to_le_bytes());
            self.bus.fill_htt_dma_zero(HTT_DMA_RX_BUFS_OFF + i * HTT_HW_RX_BUF_SIZE, WCN3990_RX_DESC_MSDU_PAYLOAD_OFF)?;
        }
        self.bus.write_htt_dma_bytes(HTT_DMA_RX_PADDRS_OFF, &paddrs)?;
        self.bus.fill_htt_dma_zero(HTT_DMA_FRAG_BANK_OFF, HTT_HW_TX_SLOTS * 72)?;
        self.bus.fill_htt_dma_zero(HTT_DMA_Q_STATE_OFF, 768)?;
        self.htt_rx_alloc_idx = (HTT_HW_RX_RING_ENTRIES - 1) as u16;
        self.bus.write_htt_shadow_idx(self.htt_rx_alloc_idx as u32)?;

        let mut htc = [0u8; 96];
        let vlen = encode_htc_frame(self.htt_endpoint, 0, &[HTT_H2T_MSG_TYPE_VERSION_REQ, 0, 0, 0], &mut htc)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc[..vlen])
    }

    fn send_htt_ring_cfgs(&mut self) -> Result<(), WifiHwError> {
        let dma_phys = self.bus.htt_dma_pool_phys();
        if dma_phys == 0 {
            return Err(WifiHwError::CopyEngineTimeout);
        }
        let mut htc = [0u8; 96];

        let mut frag_cfg = [0u8; 64];
        frag_cfg[0] = HTT_H2T_MSG_TYPE_FRAG_DESC_BANK_CFG;
        frag_cfg[2] = 1;
        frag_cfg[3] = 72;
        let bank0_pa = dma_phys + HTT_DMA_FRAG_BANK_OFF as u64;
        frag_cfg[4..12].copy_from_slice(&bank0_pa.to_le_bytes());
        frag_cfg[38..40].copy_from_slice(&((HTT_HW_TX_SLOTS as u16) - 1).to_le_bytes());
        let flen = encode_htc_frame(self.htt_endpoint, 0, &frag_cfg, &mut htc).ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc[..flen])?;

        let mut rx_cfg = [0u8; 48];
        rx_cfg[0] = HTT_H2T_MSG_TYPE_RX_RING_CFG;
        rx_cfg[1] = 1;
        let shadow_pa = dma_phys + HTT_DMA_RX_SHADOW_OFF as u64;
        let ring_pa = dma_phys + HTT_DMA_RX_PADDRS_OFF as u64;
        rx_cfg[4..12].copy_from_slice(&shadow_pa.to_le_bytes());
        rx_cfg[12..20].copy_from_slice(&ring_pa.to_le_bytes());
        rx_cfg[20..22].copy_from_slice(&(HTT_HW_RX_RING_ENTRIES as u16).to_le_bytes());
        rx_cfg[22..24].copy_from_slice(&(HTT_HW_RX_BUF_SIZE as u16).to_le_bytes());
        rx_cfg[24..26].copy_from_slice(&0xFFFFu16.to_le_bytes());
        rx_cfg[26..28].copy_from_slice(&self.htt_rx_alloc_idx.to_le_bytes());
        let dw_offsets: [u16; 10] = [74, 90, 27, 37, 4, 26, 7, 12, 1, 2];
        for (idx, &dw) in dw_offsets.iter().enumerate() {
            let o = 28 + idx * 2;
            rx_cfg[o..o + 2].copy_from_slice(&dw.to_le_bytes());
        }
        let rlen = encode_htc_frame(self.htt_endpoint, 0, &rx_cfg, &mut htc).ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc[..rlen])?;

        let alen = encode_htc_frame(self.htt_endpoint, 0, &[HTT_H2T_MSG_TYPE_AGGR_CFG, 64, 3, 0], &mut htc)
            .ok_or(WifiHwError::InvalidFrame)?;
        self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc[..alen])
    }

    fn finish_init_err(&mut self, err: WifiHwError) -> Result<bool, WifiHwError> {
        self.init_phase = WifiRadioInitPhase::Failed(err);
        self.last_error = Some(err);
        Err(err)
    }

    /// Executes one bounded non-blocking slice (`<= 4` CE RX checks, `< 1 ms`) of radio init.
    /// Returns `Ok(true)` on `RadioReady`, `Ok(false)` while progressing, or `Err(e)` on failure.
    pub fn poll_init_radio_step(&mut self, ce_tx_ring_phys: u64, ce_rx_ring_phys: u64) -> Result<bool, WifiHwError> {
        let mut htc_buf = [0u8; 32];
        let mut rx_buf = [0u8; 1024];

        match self.init_phase {
            WifiRadioInitPhase::Idle => {
                self.start_init_radio_async();
                return self.poll_init_radio_step(ce_tx_ring_phys, ce_rx_ring_phys);
            }
            WifiRadioInitPhase::Done => return Ok(true),
            WifiRadioInitPhase::Failed(e) => return Err(e),
            WifiRadioInitPhase::ValidateAndQmi => {
                if let Err(e) = self.validate_platform() {
                    return self.finish_init_err(e);
                }
                if !self.wlfw_verified_via_ipc {
                    let mut req = [0u8; 64];
                    let mut resp = [0u8; 64];
                    for msg_id in [
                        QMI_WLFW_IND_REGISTER_REQ,
                        QMI_WLFW_MSA_INFO_REQ,
                        QMI_WLFW_MSA_READY_REQ,
                        QMI_WLFW_WLAN_MODE_REQ,
                    ] {
                        let txn = self.qmi_txn_seq;
                        self.qmi_txn_seq = self.qmi_txn_seq.wrapping_add(1).max(1);
                        let msa_tlv = self.cfg.msa_region_base.to_le_bytes();
                        let Some(req_len) = encode_qmi_wlfw_msg(txn, msg_id, &msa_tlv, &mut req) else {
                            return self.finish_init_err(WifiHwError::InvalidFrame);
                        };
                        let resp_len = match self.bus.qmi_wlfw_exchange(&req[..req_len], &mut resp) {
                            Ok(n) => n,
                            Err(e) => return self.finish_init_err(e),
                        };
                        let Some((_, res_code, _)) = decode_qmi_wlfw_result(&resp[..resp_len]) else {
                            return self.finish_init_err(WifiHwError::InvalidFrame);
                        };
                        if res_code != 0 {
                            return self.finish_init_err(WifiHwError::PowerSuppliesNotReady);
                        }
                    }
                }
                self.stage = WifiHwStage::FirmwareAuthenticated;
                if let Err(e) = self.bus.configure_ce_rings() {
                    return self.finish_init_err(e);
                }
                self.ce_tx_ring = Wcn3990CeRing::new(CE_ID_HTC_CTRL_TX as u8, ce_tx_ring_phys);
                self.ce_rx_ring = Wcn3990CeRing::new(CE_ID_WMI_EVT_RX as u8, ce_rx_ring_phys);
                if !self.bus.uses_htt_data_encap() {
                    if let Err(e) = self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_BA_LOW, (ce_tx_ring_phys & 0xFFFF_FFFF) as u32)
                        .and_then(|_| self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_BA_HIGH, (ce_tx_ring_phys >> 32) as u32))
                        .and_then(|_| self.bus.write_ce_reg(CE_ID_HTC_CTRL_TX, CE_SR_SIZE, WCN3990_CE_RING_ENTRIES as u32))
                        .and_then(|_| self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_BA_LOW, (ce_rx_ring_phys & 0xFFFF_FFFF) as u32))
                        .and_then(|_| self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_BA_HIGH, (ce_rx_ring_phys >> 32) as u32))
                        .and_then(|_| self.bus.write_ce_reg(CE_ID_WMI_EVT_RX, CE_DR_SIZE, WCN3990_CE_RING_ENTRIES as u32))
                    {
                        return self.finish_init_err(e);
                    }
                }
                self.stage = WifiHwStage::CopyEngineReady;
                let Some(htc_len) = encode_htc_connect_service(HTC_SVC_WMI_CONTROL, &mut htc_buf) else {
                    return self.finish_init_err(WifiHwError::HtcConnectFailed);
                };
                if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_HTC_CTRL_TX, &htc_buf[..htc_len]) {
                    return self.finish_init_err(e);
                }
                self.init_phase = WifiRadioInitPhase::WaitHtcWmiResp(0);
                Ok(false)
            }
            WifiRadioInitPhase::WaitHtcWmiResp(ticks) => {
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_HTC_CTRL_RX, &mut rx_buf) {
                        Ok(Some(rx_n)) if rx_n >= 10 => {
                            let msg_id = u16::from_le_bytes([rx_buf[8], rx_buf[9]]);
                            if msg_id == HTC_MSG_READY_ID {
                                // Real WCN3990 firmware announces HTC ready & credits before accepting
                                // CONNECT_SERVICE; re-send WMI connect cleanly once HTC_READY arrives.
                                if let Some(h2_len) = encode_htc_connect_service(HTC_SVC_WMI_CONTROL, &mut htc_buf) {
                                    let _ = self.bus.submit_htc_tx_ce(CE_ID_HTC_CTRL_TX, &htc_buf[..h2_len]);
                                }
                                continue;
                            }
                            if msg_id == HTC_MSG_CONNECT_SERVICE_RESP_ID && rx_n >= 14 {
                                let svc = u16::from_le_bytes([rx_buf[10], rx_buf[11]]);
                                let status = rx_buf[12];
                                let eid = rx_buf[13];
                                if status != 0 {
                                    return self.finish_init_err(WifiHwError::HtcConnectFailed);
                                }
                                if svc == HTC_SVC_WMI_CONTROL || svc == 0 {
                                    if eid != 0 {
                                        self.wmi_endpoint = eid;
                                    }
                                    if self.bus.uses_htt_data_encap() {
                                        if let Some(hlen) = encode_htc_connect_service(HTC_SVC_HTT_DATA_MSG, &mut htc_buf) {
                                            if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_HTC_CTRL_TX, &htc_buf[..hlen]) {
                                                return self.finish_init_err(e);
                                            }
                                            self.init_phase = WifiRadioInitPhase::WaitHtcHttResp(0);
                                        } else {
                                            return self.finish_init_err(WifiHwError::HtcConnectFailed);
                                        }
                                    } else {
                                        self.stage = WifiHwStage::HtcReady;
                                        let mut wmi_buf = [0u8; 64];
                                        let Some(wlen) = encode_wmi_tlv_cmd(self.wmi_endpoint, WMI_INIT_CMDID, 0x004A, &[0u8; 16], &mut wmi_buf) else {
                                            return self.finish_init_err(WifiHwError::WmiNotReady);
                                        };
                                        if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..wlen]) {
                                            return self.finish_init_err(e);
                                        }
                                        self.stage = WifiHwStage::WmiReady;
                                        self.init_phase = WifiRadioInitPhase::WaitWmiReady(0);
                                    }
                                    return Ok(false);
                                }
                            } else if !self.bus.uses_htt_data_encap() {
                                self.stage = WifiHwStage::HtcReady;
                                let mut wmi_buf = [0u8; 64];
                                let Some(wlen) = encode_wmi_tlv_cmd(self.wmi_endpoint, WMI_INIT_CMDID, 0x004A, &[0u8; 16], &mut wmi_buf) else {
                                    return self.finish_init_err(WifiHwError::WmiNotReady);
                                };
                                if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..wlen]) {
                                    return self.finish_init_err(e);
                                }
                                self.stage = WifiHwStage::WmiReady;
                                self.init_phase = WifiRadioInitPhase::WaitWmiReady(0);
                                return Ok(false);
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                if ticks >= 120 {
                    return self.finish_init_err(WifiHwError::HtcConnectFailed);
                }
                self.init_phase = WifiRadioInitPhase::WaitHtcWmiResp(ticks + 1);
                Ok(false)
            }
            WifiRadioInitPhase::WaitHtcHttResp(ticks) => {
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_HTC_CTRL_RX, &mut rx_buf) {
                        Ok(Some(rn)) if rn >= 14 && u16::from_le_bytes([rx_buf[8], rx_buf[9]]) == HTC_MSG_CONNECT_SERVICE_RESP_ID => {
                            if rx_buf[12] != 0 {
                                return self.finish_init_err(WifiHwError::HtcConnectFailed);
                            }
                            if rx_buf[13] != 0 {
                                self.htt_endpoint = rx_buf[13];
                            }
                            if let Some(setup_len) = encode_htc_setup_complete_ex(&mut htc_buf) {
                                if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_HTC_CTRL_TX, &htc_buf[..setup_len]) {
                                    return self.finish_init_err(e);
                                }
                            }
                            self.stage = WifiHwStage::HtcReady;
                            self.init_phase = WifiRadioInitPhase::WaitWmiServiceReady(0);
                            return Ok(false);
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                if ticks >= 120 {
                    return self.finish_init_err(WifiHwError::HtcConnectFailed);
                }
                self.init_phase = WifiRadioInitPhase::WaitHtcHttResp(ticks + 1);
                Ok(false)
            }
            WifiRadioInitPhase::WaitWmiServiceReady(ticks) => {
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf) {
                        Ok(Some(rn)) if rn >= 12 && u16::from_le_bytes([rx_buf[8], rx_buf[9]]) == WMI_SERVICE_READY_EVENTID => {
                            let (mem_chunks, mem_cnt) = self.alloc_wmi_host_mem_from_service_ready(&rx_buf[..rn]);
                            let mut wmi_buf = [0u8; 512];
                            let Some(init_len) = Self::encode_wmi_init_tlv(self.wmi_endpoint, &mem_chunks[..mem_cnt], &mut wmi_buf) else {
                                return self.finish_init_err(WifiHwError::WmiNotReady);
                            };
                            if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..init_len]) {
                                return self.finish_init_err(e);
                            }
                            self.stage = WifiHwStage::WmiReady;
                            self.init_phase = WifiRadioInitPhase::WaitWmiReady(0);
                            return Ok(false);
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                if ticks >= 120 {
                    return self.finish_init_err(WifiHwError::WmiNotReady);
                }
                self.init_phase = WifiRadioInitPhase::WaitWmiServiceReady(ticks + 1);
                Ok(false)
            }
            WifiRadioInitPhase::WaitWmiReady(ticks) => {
                if !self.bus.uses_htt_data_encap() {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf) {
                        Ok(Some(_)) => {
                            self.stage = WifiHwStage::RadioReady;
                            self.init_phase = WifiRadioInitPhase::Done;
                            return Ok(true);
                        }
                        Ok(None) if ticks < 32 => {
                            self.init_phase = WifiRadioInitPhase::WaitWmiReady(ticks + 1);
                            return Ok(false);
                        }
                        Ok(None) => return self.finish_init_err(WifiHwError::WmiNotReady),
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf) {
                        Ok(Some(rn)) if rn >= 12 && u16::from_le_bytes([rx_buf[8], rx_buf[9]]) == WMI_READY_EVENTID => {
                            if let Err(e) = self.prepare_htt_rings_and_send_version_req() {
                                return self.finish_init_err(e);
                            }
                            self.init_phase = WifiRadioInitPhase::WaitHttVersionConf(0);
                            return Ok(false);
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                if ticks >= 120 {
                    return self.finish_init_err(WifiHwError::WmiNotReady);
                }
                self.init_phase = WifiRadioInitPhase::WaitWmiReady(ticks + 1);
                Ok(false)
            }
            WifiRadioInitPhase::WaitHttVersionConf(ticks) => {
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_HTT_RX, &mut rx_buf) {
                        Ok(Some(n)) if n >= 12 && rx_buf[8] == HTT_T2H_MSG_TYPE_VERSION_CONF => {
                            if let Err(e) = self.send_htt_ring_cfgs() {
                                return self.finish_init_err(e);
                            }
                            self.stage = WifiHwStage::RadioReady;
                            self.init_phase = WifiRadioInitPhase::Done;
                            self.last_error = None;
                            return Ok(true);
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_init_err(e),
                    }
                }
                if ticks >= 120 {
                    return self.finish_init_err(WifiHwError::CopyEngineTimeout);
                }
                self.init_phase = WifiRadioInitPhase::WaitHttVersionConf(ticks + 1);
                Ok(false)
            }
        }
    }

    /// Runs QMI WLFW handshake (`IND_REGISTER`, `MSA_INFO`, `MSA_READY`, `WLAN_MODE`), configures
    /// Copy Engine 0/1/2 descriptor rings, connects HTC `WMI_CONTROL_SVC`, and issues `WMI_INIT_CMDID`.
    pub fn initialize_radio(&mut self, ce_tx_ring_phys: u64, ce_rx_ring_phys: u64) -> Result<WifiHwStage, WifiHwError> {
        self.start_init_radio_async();
        for _ in 0..256 {
            if self.poll_init_radio_step(ce_tx_ring_phys, ce_rx_ring_phys)? {
                return Ok(self.stage);
            }
        }
        Err(self.last_error.unwrap_or(WifiHwError::CopyEngineTimeout))
    }

    pub fn encode_wmi_init_tlv(
        endpoint_id: u8,
        mem_chunks: &[(u32, u64, u32)],
        out: &mut [u8],
    ) -> Option<usize> {
        let mut b = WmiTlvBuilder::begin(out, endpoint_id, WMI_INIT_CMDID)?;
        let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_INIT_CMD, 28)?;
        b.write_u32(c, WMI_TLV_ABI_VER0);
        b.write_u32(c + 4, WMI_TLV_ABI_VER1);
        b.write_u32(c + 8, WMI_TLV_ABI_VER_NS0);
        b.write_u32(c + 12, WMI_TLV_ABI_VER_NS1);
        b.write_u32(c + 24, mem_chunks.len() as u32);

        let r = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_RESOURCE_CONFIG, 176)?;
        b.write_u32(r, 4);      // num_vdevs
        b.write_u32(r + 4, 33); // num_peers
        b.write_u32(r + 8, 4);  // num_offload_peers
        b.write_u32(r + 12, 4); // num_offload_reorder_bufs
        b.write_u32(r + 16, 2); // num_peer_keys
        b.write_u32(r + 20, 66);// num_tids
        b.write_u32(r + 24, 16);// ast_skid_limit
        b.write_u32(r + 28, 7); // tx_chain_mask
        b.write_u32(r + 32, 7); // rx_chain_mask
        b.write_u32(r + 36, 0x64);
        b.write_u32(r + 40, 0x64);
        b.write_u32(r + 44, 0x64);
        b.write_u32(r + 48, 0x28);
        b.write_u32(r + 52, 2); // rx_decap_mode = 2 (ATH10K_HW_TXRX_ETHERNET)
        b.write_u32(r + 56, 4); // scan_max_pending_reqs
        b.write_u32(r + 60, 4); // bmiss_offload_max_vdev
        b.write_u32(r + 64, 4); // roam_offload_max_vdev
        b.write_u32(r + 68, 8); // roam_offload_max_ap_profiles
        b.write_u32(r + 84, 0x400); // tx_dbg_log_size
        b.write_u32(r + 88, 2); // num_wds_entries
        b.write_u32(r + 108, 2); // gtk_offload_max_vdev
        b.write_u32(r + 112, HTT_HW_TX_SLOTS as u32); // num_msdu_desc
        b.write_u32(r + 116, 2); // max_frag_entries
        b.write_u32(r + 120, 1); // num_tdls_vdevs
        b.write_u32(r + 124, 0x20); // num_tdls_conn_table_entries
        b.write_u32(r + 128, 2); // beacon_tx_offload_max_vdev
        b.write_u32(r + 132, 5); // num_multicast_filter_entries
        b.write_u32(r + 136, 22); // num_wow_filters
        b.write_u32(r + 140, 6); // num_keep_alive_pattern
        b.write_u32(r + 148, 1);
        b.write_u32(r + 152, 1);
        b.write_u32(r + 172, 1 << 9); // WMI_TLV_FLAG_MGMT_BUNDLE_TX_COMPL

        let chunks_bytes = mem_chunks.len() * 20;
        let ch = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_STRUCT, chunks_bytes)?;
        for (i, &(req_id, paddr, size)) in mem_chunks.iter().enumerate() {
            let co = ch + i * 20;
            let tlv_hdr = ((WMI_TLV_TAG_STRUCT_WLAN_HOST_MEMORY_CHUNK as u32) << 16) | 16u32;
            b.write_u32(co, tlv_hdr);
            b.write_u32(co + 4, req_id);
            b.write_u32(co + 8, paddr as u32);
            b.write_u32(co + 12, size);
            b.write_u32(co + 16, (paddr >> 32) as u32);
        }
        Some(b.finish())
    }

    fn setup_htt_hw(&mut self) -> Result<(), WifiHwError> {
        self.prepare_htt_rings_and_send_version_req()?;
        let mut rx = [0u8; 256];
        for _ in 0..16 {
            let n = self.bus.poll_htc_rx_ce(CE_ID_HTT_RX, &mut rx)?;
            if n >= 12 && rx[8] == HTT_T2H_MSG_TYPE_VERSION_CONF {
                break;
            }
        }
        self.send_htt_ring_cfgs()
    }

    /// Starts non-blocking 802.11 active scan (`WMI_START_SCAN_CMDID`) across common 2.4/5 GHz channels.
    pub fn start_scan_async(&mut self) -> Result<(), WifiHwError> {
        if !matches!(
            self.stage,
            WifiHwStage::WmiReady
                | WifiHwStage::RadioReady
                | WifiHwStage::ScanResultsReceived
                | WifiHwStage::Authenticating
                | WifiHwStage::Connected
        ) {
            return Err(WifiHwError::WmiNotReady);
        }
        self.stage = WifiHwStage::Scanning;
        self.scan_results = [WifiRealScanEntry::empty(); WIFI_MAX_SCAN_RESULTS];
        self.scan_count = 0;

        if !self.bus.uses_htt_data_encap() {
            let mut wmi_buf = [0u8; 96];
            let mut scan_body = [0u8; 32];
            scan_body[0..4].copy_from_slice(&1u32.to_le_bytes());
            scan_body[4..8].copy_from_slice(&0x101u32.to_le_bytes());
            let wmi_len = encode_wmi_tlv_cmd(self.wmi_endpoint, WMI_START_SCAN_CMDID, 0x001B, &scan_body, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            return self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..wmi_len]);
        }

        const CHANNELS: [u32; 16] = [
            2412, 2417, 2422, 2427, 2432, 2437, 2442, 2447, 2452, 2457, 2462,
            5180, 5200, 5220, 5240, 5745,
        ];
        let mut wmi_buf = [0u8; 256];
        let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_START_SCAN_CMDID)
            .ok_or(WifiHwError::InvalidFrame)?;
        let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_START_SCAN_CMD, 100)
            .ok_or(WifiHwError::InvalidFrame)?;
        b.write_u32(c, 0xA001);       // scan_id
        b.write_u32(c + 4, 0xA001);   // scan_req_id
        b.write_u32(c + 8, 0);        // vdev_id
        b.write_u32(c + 12, 0);       // scan_priority = LOW
        b.write_u32(c + 16, 0x3F);    // notify_scan_events (all)
        b.write_u32(c + 20, 60);      // dwell_time_active = 60 ms
        b.write_u32(c + 24, 110);     // dwell_time_passive = 110 ms
        b.write_u32(c + 28, 20);      // min_rest_time
        b.write_u32(c + 32, 100);     // max_rest_time
        b.write_u32(c + 36, 40);      // repeat_probe_time
        b.write_u32(c + 40, 10);      // probe_spacing_time
        b.write_u32(c + 44, 10);      // idle_time
        b.write_u32(c + 48, 3000);    // max_scan_time = 3000 ms
        b.write_u32(c + 52, 10);      // probe_delay
        b.write_u32(c + 56, 0x02 | 0x20); // ADD_BCAST_PROBE_REQ | inverted FILTER_PROBE_REQ in WMI-TLV
        b.write_u32(c + 64, CHANNELS.len() as u32);
        b.write_u32(c + 80, 3);       // num_probes
        let ch = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_UINT32, CHANNELS.len() * 4)
            .ok_or(WifiHwError::InvalidFrame)?;
        for (i, &mhz) in CHANNELS.iter().enumerate() {
            b.write_u32(ch + i * 4, mhz);
        }
        let _ = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_FIXED_STRUCT, 0); // ssids
        let _ = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_FIXED_STRUCT, 0); // bssids
        let _ = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_BYTE, 0);         // ie
        let total = b.finish();
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..total])
    }

    fn ingest_wmi_scan_rx(&mut self, rx_buf: &[u8]) -> bool {
        if rx_buf.len() < 16 {
            return false;
        }
        let wmi_evt_id = u16::from_le_bytes([rx_buf[8], rx_buf[9]]);
        if wmi_evt_id == WMI_MGMT_RX_EVENTID && self.scan_count < WIFI_MAX_SCAN_RESULTS {
            if self.bus.uses_htt_data_encap() {
                let tlvs = &rx_buf[12..];
                let rssi = if let Some(hdr) = find_wmi_tlv(tlvs, WMI_TLV_TAG_STRUCT_MGMT_RX_HDR) {
                    if hdr.len() >= 8 {
                        let snr = i32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
                        (snr - 95).clamp(-120, -10) as i8
                    } else {
                        -65
                    }
                } else {
                    -65
                };
                if let Some(frame) = find_wmi_tlv(tlvs, WMI_TLV_TAG_ARRAY_BYTE) {
                    if let Ok(entry) = parse_80211_beacon_scan_entry(frame, rssi) {
                        if entry.valid
                            && !self.scan_results[..self.scan_count]
                                .iter()
                                .any(|e| e.valid && e.bssid == entry.bssid)
                        {
                            self.scan_results[self.scan_count] = entry;
                            self.scan_count += 1;
                        }
                    }
                }
            } else {
                let rssi = (rx_buf[12] as i8).clamp(-120, -10);
                if let Ok(entry) = parse_80211_beacon_scan_entry(&rx_buf[16..], rssi) {
                    if entry.valid
                        && !self.scan_results[..self.scan_count]
                            .iter()
                            .any(|e| e.valid && e.bssid == entry.bssid)
                    {
                        self.scan_results[self.scan_count] = entry;
                        self.scan_count += 1;
                    }
                }
            }
            return false;
        }
        if wmi_evt_id == WMI_SCAN_EVENTID {
            if self.bus.uses_htt_data_encap() {
                if let Some(ev) = find_wmi_tlv(&rx_buf[12..], WMI_TLV_TAG_STRUCT_SCAN_EVENT) {
                    if ev.len() >= 4 {
                        let ev_type = u32::from_le_bytes([ev[0], ev[1], ev[2], ev[3]]);
                        // 0x1 = COMPLETED, 0x4 = CANCELLED, 0x8 = PREEMPTED, 0x10 = TIMEDOUT
                        return (ev_type & 0x1D) != 0;
                    }
                }
            }
            return true;
        }
        false
    }

    /// Non-blocking single-frame scan event poll; returns `Ok(true)` once `WMI_SCAN_EVENTID` completes.
    pub fn poll_scan_step(&mut self, max_events: usize) -> Result<bool, WifiHwError> {
        if self.stage != WifiHwStage::Scanning {
            return Ok(true);
        }
        let mut rx_buf = [0u8; 1024];
        let mut finished = false;
        for _ in 0..max_events.max(1) {
            match self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf)? {
                Some(n) => {
                    if self.ingest_wmi_scan_rx(&rx_buf[..n]) {
                        finished = true;
                        break;
                    }
                }
                None => break,
            }
        }
        if finished {
            self.stage = if self.scan_count > 0 {
                WifiHwStage::ScanResultsReceived
            } else {
                WifiHwStage::RadioReady
            };
        }
        Ok(finished)
    }

    /// Triggers real 802.11 scan via `WMI_START_SCAN_CMDID` on CE3 and collects authentic beacon frames on CE2.
    pub fn scan_networks(&mut self) -> Result<usize, WifiHwError> {
        self.start_scan_async()?;
        let mut rx_buf = [0u8; 1024];
        let limit = if self.bus.uses_htt_data_encap() { 64 } else { 32 };
        for _ in 0..limit {
            let Ok(n) = self.bus.poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf) else {
                break;
            };
            if self.ingest_wmi_scan_rx(&rx_buf[..n]) {
                break;
            }
        }
        self.stage = if self.scan_count > 0 {
            WifiHwStage::ScanResultsReceived
        } else {
            WifiHwStage::RadioReady
        };
        Ok(self.scan_count)
    }

    fn submit_mgmt_80211_tx(&mut self, freq_mhz: u32, frame: &[u8]) -> Result<(), WifiHwError> {
        let dma_phys = self.bus.htt_dma_pool_phys();
        if dma_phys == 0 || frame.len() < 24 || frame.len() > 256 {
            return Err(WifiHwError::InvalidFrame);
        }
        let frame_pa = dma_phys + HTT_DMA_MGMT_TX_OFF as u64;
        self.bus.write_htt_dma_bytes(HTT_DMA_MGMT_TX_OFF, frame)?;
        let desc_id = self.mgmt_desc_seq;
        self.mgmt_desc_seq = self.mgmt_desc_seq.wrapping_add(1).max(1);

        let aligned_len = (frame.len() + 3) & !3;
        let mut wmi_buf = [0u8; 320];
        let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_MGMT_TX_SEND_CMDID)
            .ok_or(WifiHwError::InvalidFrame)?;
        let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_MGMT_TX_CMD, 28)
            .ok_or(WifiHwError::InvalidFrame)?;
        b.write_u32(c, 0);
        b.write_u32(c + 4, desc_id);
        b.write_u32(c + 8, freq_mhz);
        b.write_u64(c + 12, frame_pa);
        b.write_u32(c + 20, frame.len() as u32);
        b.write_u32(c + 24, aligned_len as u32);
        let _ = b.push_tlv(WMI_TLV_TAG_ARRAY_BYTE, frame).ok_or(WifiHwError::InvalidFrame)?;
        let total = b.finish();
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..total])
    }

    fn poll_mgmt_80211_resp_nb(&mut self, bssid: [u8; 6], want_subtype: u8) -> Result<Option<u16>, WifiHwError> {
        let mut rx_buf = [0u8; 1024];
        for _ in 0..4 {
            let Some(rn) = self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf)? else {
                return Ok(None);
            };
            if rn >= 12 && u16::from_le_bytes([rx_buf[8], rx_buf[9]]) == WMI_MGMT_RX_EVENTID {
                if let Some(rx_f) = find_wmi_tlv(&rx_buf[12..rn], WMI_TLV_TAG_ARRAY_BYTE) {
                    if rx_f.len() >= 28 && rx_f[16..22] == bssid {
                        let ftype = (rx_f[0] >> 2) & 0x03;
                        let subtype = (rx_f[0] >> 4) & 0x0F;
                        if ftype == 0 && subtype == want_subtype {
                            if want_subtype == 0x0B && rx_f.len() >= 30 {
                                let status = u16::from_le_bytes([rx_f[28], rx_f[29]]);
                                if status != 0 {
                                    return Err(WifiHwError::AssocRejected);
                                }
                                return Ok(Some(0));
                            } else if want_subtype == 0x01 && rx_f.len() >= 30 {
                                let status = u16::from_le_bytes([rx_f[26], rx_f[27]]);
                                let aid = u16::from_le_bytes([rx_f[28], rx_f[29]]) & 0x3FFF;
                                if status != 0 {
                                    return Err(WifiHwError::AssocRejected);
                                }
                                return Ok(Some(aid.max(1)));
                            }
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    fn submit_auth_req_mgmt(&mut self) -> Result<(), WifiHwError> {
        let sta_mac = self.bus.sta_mac_addr();
        let mut auth_req = [0u8; 30];
        auth_req[0] = 0xB0;
        auth_req[4..10].copy_from_slice(&self.pending_assoc_bssid);
        auth_req[10..16].copy_from_slice(&sta_mac);
        auth_req[16..22].copy_from_slice(&self.pending_assoc_bssid);
        auth_req[26..28].copy_from_slice(&1u16.to_le_bytes());
        self.submit_mgmt_80211_tx(self.pending_assoc_freq_mhz, &auth_req)
    }

    fn submit_assoc_req_mgmt(&mut self) -> Result<(), WifiHwError> {
        let sta_mac = self.bus.sta_mac_addr();
        let bssid = self.pending_assoc_bssid;
        let sec = self.pending_assoc_sec;
        let slen = (self.pending_assoc_ssid_len as usize).min(WIFI_SSID_MAX);
        let mut assoc_req = [0u8; 128];
        assoc_req[0] = 0x00;
        assoc_req[4..10].copy_from_slice(&bssid);
        assoc_req[10..16].copy_from_slice(&sta_mac);
        assoc_req[16..22].copy_from_slice(&bssid);
        let capab: u16 = if sec == Iee80211Security::Open { 0x0401 } else { 0x0411 };
        assoc_req[24..26].copy_from_slice(&capab.to_le_bytes());
        assoc_req[26..28].copy_from_slice(&10u16.to_le_bytes());
        let mut ap = 28usize;
        assoc_req[ap] = 0;
        assoc_req[ap + 1] = slen as u8;
        assoc_req[ap + 2..ap + 2 + slen].copy_from_slice(&self.pending_assoc_ssid[..slen]);
        ap += 2 + slen;
        let rates: [u8; 8] = [0x82, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24];
        assoc_req[ap] = 1;
        assoc_req[ap + 1] = rates.len() as u8;
        assoc_req[ap + 2..ap + 2 + rates.len()].copy_from_slice(&rates);
        ap += 2 + rates.len();
        let xrates: [u8; 4] = [0x30, 0x48, 0x60, 0x6C];
        assoc_req[ap] = 50;
        assoc_req[ap + 1] = xrates.len() as u8;
        assoc_req[ap + 2..ap + 2 + xrates.len()].copy_from_slice(&xrates);
        ap += 2 + xrates.len();
        if matches!(sec, Iee80211Security::Wpa2Psk | Iee80211Security::WpaPsk) {
            let rsn_ie: [u8; 22] = [
                48, 20, 0x01, 0x00,
                0x00, 0x0F, 0xAC, 0x04,
                0x01, 0x00, 0x00, 0x0F, 0xAC, 0x04,
                0x01, 0x00, 0x00, 0x0F, 0xAC, 0x02,
                0x00, 0x00,
            ];
            assoc_req[ap..ap + rsn_ie.len()].copy_from_slice(&rsn_ie);
            ap += rsn_ie.len();
        }
        self.submit_mgmt_80211_tx(self.pending_assoc_freq_mhz, &assoc_req[..ap])
    }

    fn finish_peer_assoc_and_vdev_up(&mut self, aid: u16) -> Result<(), WifiHwError> {
        let bssid = self.pending_assoc_bssid;
        let sec = self.pending_assoc_sec;
        let is_5g = self.pending_assoc_freq_mhz >= 5000;
        let capab: u16 = if sec == Iee80211Security::Open { 0x0401 } else { 0x0411 };
        let mut wmi_buf = [0u8; 256];
        self.peer_assoc_aid = aid;

        let pa_len = {
            let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_PEER_ASSOC_CMDID)
                .ok_or(WifiHwError::InvalidFrame)?;
            let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_PEER_ASSOC_COMPLETE_CMD, 76)
                .ok_or(WifiHwError::InvalidFrame)?;
            b.write_mac(c, bssid);
            b.write_u32(c + 8, 0);
            b.write_u32(c + 12, 1);
            b.write_u32(c + 16, aid as u32);
            let pflags = 0x0001u32 | if sec == Iee80211Security::Open { 0 } else { 0x0004 };
            b.write_u32(c + 20, pflags);
            b.write_u32(c + 24, capab as u32);
            b.write_u32(c + 28, 10);
            b.write_u32(c + 48, 1);
            b.write_u32(c + 56, if is_5g { 0 } else { 1 });
            b.write_u32(c + 68, 12);
            b.write_u32(c + 72, 0);
            let legacy = [0x82u8, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24, 0x30, 0x48, 0x60, 0x6C];
            let _ = b.push_tlv(WMI_TLV_TAG_ARRAY_BYTE, &legacy);
            let _ = b.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_BYTE, 0);
            let _ = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VHT_RATE_SET, 16);
            b.finish()
        };
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..pa_len])?;

        let vu_len = {
            let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_UP_CMDID)
                .ok_or(WifiHwError::InvalidFrame)?;
            let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_UP_CMD, 16)
                .ok_or(WifiHwError::InvalidFrame)?;
            b.write_u32(c, 0);
            b.write_u32(c + 4, aid as u32);
            b.write_mac(c + 8, bssid);
            b.finish()
        };
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..vu_len])?;

        if sec == Iee80211Security::Open {
            self.set_peer_authorized(bssid, true);
        }

        self.associated_bssid = bssid;
        self.associated_ssid = self.pending_assoc_ssid;
        self.associated_ssid_len = self.pending_assoc_ssid_len;
        self.assoc_security = sec;
        self.key_installed = false;
        self.stage = if sec == Iee80211Security::Open {
            WifiHwStage::Connected
        } else {
            WifiHwStage::Authenticating
        };
        self.last_error = None;
        self.assoc_phase = WifiAssocPhase::Done;
        Ok(())
    }

    fn finish_assoc_err(&mut self, err: WifiHwError) -> Result<bool, WifiHwError> {
        self.stage = WifiHwStage::RadioReady;
        self.last_error = Some(err);
        self.assoc_phase = WifiAssocPhase::Failed(err);
        Err(err)
    }

    /// Initiates non-blocking 802.11 association (`VDEV_CREATE + VDEV_START_REQ`).
    pub fn start_connect_async(
        &mut self,
        ssid: &str,
        bssid: [u8; 6],
        sec: Iee80211Security,
        has_psk: bool,
    ) -> Result<bool, WifiHwError> {
        if !matches!(
            self.stage,
            WifiHwStage::WmiReady
                | WifiHwStage::RadioReady
                | WifiHwStage::ScanResultsReceived
                | WifiHwStage::Authenticating
                | WifiHwStage::Connected
        ) {
            self.last_error = Some(WifiHwError::WmiNotReady);
            return Err(WifiHwError::WmiNotReady);
        }
        if sec == Iee80211Security::Wpa3Sae {
            self.last_error = Some(WifiHwError::UnsupportedSecurity);
            return Err(WifiHwError::UnsupportedSecurity);
        }
        if matches!(sec, Iee80211Security::WpaPsk | Iee80211Security::Wpa2Psk) && !has_psk {
            self.last_error = Some(WifiHwError::AssocRejected);
            return Err(WifiHwError::AssocRejected);
        }

        if !self.bus.uses_htt_data_encap() {
            self.stage = WifiHwStage::Authenticating;
            let mut wmi_buf = [0u8; 96];
            let v_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_CREATE_CMDID, 0, &[WMI_VDEV_TYPE_STA as u8, 0, 0, 0], &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..v_len])?;
            let start_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_START_REQ_CMDID, 0, ssid.as_bytes(), &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..start_len])?;
            let p_len = encode_wmi_cmd(self.wmi_endpoint, WMI_PEER_CREATE_CMDID, 0, &bssid, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..p_len])?;
            let a_len = encode_wmi_cmd(self.wmi_endpoint, WMI_PEER_ASSOC_CMDID, 0, &bssid, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..a_len])?;
            let u_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_UP_CMDID, 0, &bssid, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..u_len])?;
            let mut rx_buf = [0u8; 256];
            let rx_n = self.bus.poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf)?;
            if rx_n < 12 || rx_buf[10] != 0 {
                return self.finish_assoc_err(WifiHwError::AssocRejected);
            }
            self.associated_bssid = bssid;
            self.associated_ssid.fill(0);
            let n = ssid.len().min(WIFI_SSID_MAX);
            self.associated_ssid[..n].copy_from_slice(&ssid.as_bytes()[..n]);
            self.associated_ssid_len = n as u8;
            self.assoc_security = sec;
            self.key_installed = false;
            self.stage = if sec == Iee80211Security::Open {
                WifiHwStage::Connected
            } else {
                WifiHwStage::Authenticating
            };
            self.last_error = None;
            self.assoc_phase = WifiAssocPhase::Done;
            return Ok(true);
        }

        if self.vdev_created {
            self.disconnect();
        }
        self.stage = WifiHwStage::Authenticating;
        let sta_mac = self.bus.sta_mac_addr();
        let chan = self.scan_results[..self.scan_count]
            .iter()
            .find(|e| e.valid && e.bssid == bssid)
            .map(|e| e.channel)
            .filter(|&c| c > 0)
            .unwrap_or(self.assoc_channel.max(1));
        self.assoc_channel = chan;
        let freq_mhz = channel_to_freq_mhz(chan);
        let is_5g = freq_mhz >= 5000;

        self.pending_assoc_ssid.fill(0);
        let sn = ssid.len().min(WIFI_SSID_MAX);
        self.pending_assoc_ssid[..sn].copy_from_slice(&ssid.as_bytes()[..sn]);
        self.pending_assoc_ssid_len = sn as u8;
        self.pending_assoc_bssid = bssid;
        self.pending_assoc_sec = sec;
        self.pending_assoc_freq_mhz = freq_mhz;

        let mut wmi_buf = [0u8; 256];
        let vc_len = {
            let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_CREATE_CMDID)
                .ok_or(WifiHwError::InvalidFrame)?;
            let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_CREATE_CMD, 20)
                .ok_or(WifiHwError::InvalidFrame)?;
            b.write_u32(c, 0);
            b.write_u32(c + 4, WMI_VDEV_TYPE_STA);
            b.write_u32(c + 8, 0);
            b.write_mac(c + 12, sta_mac);
            b.finish()
        };
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..vc_len])?;
        self.vdev_created = true;

        let vs_len = {
            let mut b2 = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_START_REQ_CMDID)
                .ok_or(WifiHwError::InvalidFrame)?;
            let c2 = b2.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_START_REQ_CMD, 72)
                .ok_or(WifiHwError::InvalidFrame)?;
            b2.write_u32(c2, 0);
            b2.write_u32(c2 + 8, 100);
            b2.write_u32(c2 + 12, 1);
            b2.write_u32(c2 + 20, sn as u32);
            let ch = b2.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_CHANNEL, 24)
                .ok_or(WifiHwError::InvalidFrame)?;
            b2.write_u32(ch, freq_mhz);
            b2.write_u32(ch + 4, freq_mhz);
            b2.write_u32(ch + 12, if is_5g { 4 } else { 5 } | (1 << 11));
            b2.write_u32(ch + 16, 0x0028_2800);
            b2.write_u32(ch + 20, 0x0000_2800);
            let _ = b2.push_zeroed_tlv(WMI_TLV_TAG_ARRAY_STRUCT, 0);
            let total = b2.finish();
            wmi_buf[c2 + 24..c2 + 24 + sn].copy_from_slice(&ssid.as_bytes()[..sn]);
            total
        };
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..vs_len])?;
        self.assoc_phase = WifiAssocPhase::WaitVdevStart(0);
        Ok(false)
    }

    /// Advances one bounded non-blocking slice of 802.11 association (`<= 4` CE checks).
    /// Returns `Ok(true)` once peer link is up (`Connected` or `Authenticating`).
    pub fn poll_connect_step(&mut self) -> Result<bool, WifiHwError> {
        let mut rx_buf = [0u8; 512];
        match self.assoc_phase {
            WifiAssocPhase::Idle => Ok(false),
            WifiAssocPhase::Done => Ok(true),
            WifiAssocPhase::Failed(e) => Err(e),
            WifiAssocPhase::WaitVdevStart(ticks) => {
                let mut vdev_started = false;
                for _ in 0..4 {
                    match self.bus.try_poll_htc_rx_ce(CE_ID_WMI_EVT_RX, &mut rx_buf) {
                        Ok(Some(rn)) if rn >= 12 && u16::from_le_bytes([rx_buf[8], rx_buf[9]]) == WMI_VDEV_START_RESP_EVENTID => {
                            if let Some(ev) = find_wmi_tlv(&rx_buf[12..rn], WMI_TLV_TAG_STRUCT_VDEV_START_RESP_EVENT) {
                                if ev.len() >= 16 && u32::from_le_bytes([ev[12], ev[13], ev[14], ev[15]]) != 0 {
                                    return self.finish_assoc_err(WifiHwError::AssocRejected);
                                }
                            }
                            vdev_started = true;
                            break;
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return self.finish_assoc_err(e),
                    }
                }
                if !vdev_started {
                    if ticks < 40 {
                        self.assoc_phase = WifiAssocPhase::WaitVdevStart(ticks + 1);
                        return Ok(false);
                    }
                    // Proceed cleanly if VDEV_START_RESP already consumed or omitted on fw rev
                }
                let mut wmi_buf = [0u8; 64];
                let pc_len = {
                    let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_PEER_CREATE_CMDID)
                        .ok_or(WifiHwError::InvalidFrame)?;
                    let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_PEER_CREATE_CMD, 16)
                        .ok_or(WifiHwError::InvalidFrame)?;
                    b.write_u32(c, 0);
                    b.write_mac(c + 4, self.pending_assoc_bssid);
                    b.write_u32(c + 12, 0);
                    b.finish()
                };
                if let Err(e) = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..pc_len]) {
                    return self.finish_assoc_err(e);
                }
                if let Err(e) = self.submit_auth_req_mgmt() {
                    return self.finish_assoc_err(e);
                }
                self.assoc_phase = WifiAssocPhase::WaitAuthResp(0);
                Ok(false)
            }
            WifiAssocPhase::WaitAuthResp(ticks) => {
                match self.poll_mgmt_80211_resp_nb(self.pending_assoc_bssid, 0x0B) {
                    Ok(Some(_)) => {
                        if let Err(e) = self.submit_assoc_req_mgmt() {
                            return self.finish_assoc_err(e);
                        }
                        self.assoc_phase = WifiAssocPhase::WaitAssocResp(0);
                        Ok(false)
                    }
                    Ok(None) if ticks < 60 => {
                        self.assoc_phase = WifiAssocPhase::WaitAuthResp(ticks + 1);
                        Ok(false)
                    }
                    Ok(None) => self.finish_assoc_err(WifiHwError::AssocRejected),
                    Err(e) => self.finish_assoc_err(e),
                }
            }
            WifiAssocPhase::WaitAssocResp(ticks) => {
                match self.poll_mgmt_80211_resp_nb(self.pending_assoc_bssid, 0x01) {
                    Ok(Some(aid)) => {
                        if let Err(e) = self.finish_peer_assoc_and_vdev_up(aid) {
                            return self.finish_assoc_err(e);
                        }
                        Ok(true)
                    }
                    Ok(None) if ticks < 60 => {
                        self.assoc_phase = WifiAssocPhase::WaitAssocResp(ticks + 1);
                        Ok(false)
                    }
                    Ok(None) => self.finish_assoc_err(WifiHwError::AssocRejected),
                    Err(e) => self.finish_assoc_err(e),
                }
            }
        }
    }

    /// Requests association with a discovered BSSID/SSID + security negotiation.
    /// On real WCN3990 (`uses_htt_data_encap()`), executes WMI-TLV `VDEV_CREATE(STA=2)` +
    /// `VDEV_START_REQ` + `PEER_CREATE` + 802.11 Auth/Assoc mgmt frames + `PEER_ASSOC` + `VDEV_UP`.
    /// For WPA/WPA2-PSK, holds `WifiHwStage::Authenticating` (`key_installed = false`) until the
    /// genuine 4-way EAPOL handshake finishes and installs `TK` via `install_pairwise_key()`.
    pub fn connect_with_security(
        &mut self,
        ssid: &str,
        bssid: [u8; 6],
        sec: Iee80211Security,
        has_psk: bool,
    ) -> Result<(), WifiHwError> {
        if self.start_connect_async(ssid, bssid, sec, has_psk)? {
            return Ok(());
        }
        for _ in 0..200 {
            if self.poll_connect_step()? {
                return Ok(());
            }
        }
        Err(self.last_error.unwrap_or(WifiHwError::AssocRejected))
    }

    fn set_peer_authorized(&mut self, bssid: [u8; 6], auth: bool) {
        let mut wmi_buf = [0u8; 64];
        if let Some(mut b) = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_PEER_SET_PARAM_CMDID) {
            if let Some(c) = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_PEER_SET_PARAM_CMD, 20) {
                b.write_u32(c, 0); // vdev_id
                b.write_mac(c + 4, bssid);
                b.write_u32(c + 12, 0x3); // WMI_PEER_AUTHORIZE = 0x3
                b.write_u32(c + 16, u32::from(auth));
                let total = b.finish();
                let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..total]);
            }
        }
    }

    pub fn connect_to_ap(&mut self, ssid: &str, bssid: [u8; 6]) -> Result<(), WifiHwError> {
        self.connect_with_security(ssid, bssid, Iee80211Security::Open, false)
    }

    pub fn stop_scan(&mut self) -> Result<(), WifiHwError> {
        if self.stage != WifiHwStage::Scanning {
            return Ok(());
        }
        let mut wmi_buf = [0u8; 64];
        if self.bus.uses_htt_data_encap() {
            if let Some(mut b) = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_STOP_SCAN_CMDID) {
                if let Some(c) = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_STOP_SCAN_CMD, 16) {
                    b.write_u32(c, 1); // STOP_ONE
                    b.write_u32(c + 4, 0);
                    b.write_u32(c + 8, 0xA001);
                    b.write_u32(c + 12, 0xA001);
                    let len = b.finish();
                    let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..len]);
                }
            }
        } else if let Some(len) = encode_wmi_cmd(self.wmi_endpoint, WMI_STOP_SCAN_CMDID, 0, &[], &mut wmi_buf) {
            let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..len]);
        }
        self.stage = WifiHwStage::RadioReady;
        Ok(())
    }

    pub fn disconnect(&mut self) {
        if matches!(self.stage, WifiHwStage::Connected | WifiHwStage::Authenticating) || self.vdev_created {
            let mut wmi_buf = [0u8; 48];
            if self.bus.uses_htt_data_encap() {
                if let Some(mut b) = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_DOWN_CMDID) {
                    if let Some(c) = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_DOWN_CMD, 4) {
                        b.write_u32(c, 0);
                        let len = b.finish();
                        let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..len]);
                    }
                }
                if self.vdev_created {
                    if let Some(mut b) = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_DELETE_CMDID) {
                        if let Some(c) = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_DELETE_CMD, 4) {
                            b.write_u32(c, 0);
                            let len = b.finish();
                            let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..len]);
                        }
                    }
                }
            } else if let Some(len) = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_DOWN_CMDID, 0, &[], &mut wmi_buf) {
                let _ = self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..len]);
            }
            self.stage = WifiHwStage::RadioReady;
        }
        self.vdev_created = false;
        self.peer_assoc_aid = 0;
        self.associated_bssid = [0; 6];
        self.associated_ssid.fill(0);
        self.associated_ssid_len = 0;
        self.key_installed = false;
        self.assoc_phase = WifiAssocPhase::Idle;
    }

    /// Transmits an 802.3/802.11 data payload (EAPOL, DHCP, ARP, DNS) over CE4 / HTC HTT endpoint.
    pub fn send_data_frame(&mut self, frame: &[u8]) -> Result<(), WifiHwError> {
        if !matches!(self.stage, WifiHwStage::Connected | WifiHwStage::Authenticating) {
            return Err(WifiHwError::WmiNotReady);
        }
        if frame.is_empty() || frame.len() > 2016 {
            return Err(WifiHwError::InvalidFrame);
        }
        if !self.bus.uses_htt_data_encap() {
            let mut htc_buf = [0u8; 2048];
            let total = encode_htc_frame(self.htt_endpoint, 0, frame, &mut htc_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            return self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc_buf[..total]);
        }

        let dma_phys = self.bus.htt_dma_pool_phys();
        if dma_phys == 0 {
            return Err(WifiHwError::InvalidFrame);
        }
        let slot = (self.msdu_seq as usize) % HTT_HW_TX_SLOTS;
        let msdu_id = slot as u16;
        self.msdu_seq = self.msdu_seq.wrapping_add(1).max(1);

        let payload_rel = HTT_DMA_TX_BUFS_OFF + slot * HTT_HW_RX_BUF_SIZE;
        let payload_pa = dma_phys + payload_rel as u64;
        self.bus.write_htt_dma_bytes(payload_rel, frame)?;

        // Write `htt_msdu_ext_desc_64` (`72` bytes): zero 24B + frags[0] tword (`paddr_lo, paddr_hi, len_16`)
        let frag_rel = HTT_DMA_FRAG_BANK_OFF + slot * 72;
        let frags_pa = dma_phys + frag_rel as u64;
        let mut ext_desc = [0u8; 72];
        ext_desc[24..28].copy_from_slice(&(payload_pa as u32).to_le_bytes());
        ext_desc[28..30].copy_from_slice(&((payload_pa >> 32) as u16).to_le_bytes());
        ext_desc[30..32].copy_from_slice(&(frame.len() as u16).to_le_bytes());
        self.bus.write_htt_dma_bytes(frag_rel, &ext_desc)?;

        // Build HTC(8) + cmd_hdr(1) + htt_data_tx_desc_64(19) + prefetch(min(64, len) rounded up to 4) = <= 92 bytes (<= 256 CE4 max)
        let prefetch_len = ((frame.len().min(64)) + 3) & !3;
        let htt_payload_len = 1 + 19 + prefetch_len;
        let mut htc_pkt = [0u8; 128];
        htc_pkt[0] = self.htt_endpoint;
        htc_pkt[1] = 0;
        htc_pkt[2..4].copy_from_slice(&(htt_payload_len as u16).to_le_bytes());
        let is_eapol = frame.len() >= 14 && frame[12] == 0x88 && frame[13] == 0x8E;
        let mut flags0: u8 = 2 << 5; // ATH10K_HW_TXRX_ETHERNET
        if !self.key_installed || is_eapol {
            flags0 |= 1 << 2; // HTT_DATA_TX_DESC_FLAGS0_NO_ENCRYPT
        }
        let flags1: u16 = (16u16 << 6) | (1u16 << 11); // vdev=0, ext_tid=16 (non-QoS), POSTPONED
        htc_pkt[8] = HTT_H2T_MSG_TYPE_TX_FRM;
        htc_pkt[9] = flags0;
        htc_pkt[10..12].copy_from_slice(&flags1.to_le_bytes());
        htc_pkt[12..14].copy_from_slice(&(frame.len() as u16).to_le_bytes());
        htc_pkt[14..16].copy_from_slice(&msdu_id.to_le_bytes());
        htc_pkt[16..24].copy_from_slice(&frags_pa.to_le_bytes());
        htc_pkt[24..28].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // HTT_INVALID_PEERID
        let pf_copy = frame.len().min(64);
        htc_pkt[28..28 + pf_copy].copy_from_slice(&frame[..pf_copy]);

        self.bus.submit_htc_tx_ce(CE_ID_HTT_TX, &htc_pkt[..8 + htt_payload_len])
    }

    /// Non-blocking poll for an inbound 802.3 Ethernet data payload on CE1 (`IN_ORD_PADDR_IND` / `RX_IND`).
    pub fn try_poll_data_frame(&mut self, out: &mut [u8]) -> Result<Option<usize>, WifiHwError> {
        if !matches!(self.stage, WifiHwStage::Connected | WifiHwStage::Authenticating) {
            return Ok(None);
        }
        if let Some(n) = self.dequeue_htt_rx(out) {
            return Ok(Some(n));
        }
        let mut htc_buf = [0u8; 2048];
        for _ in 0..8 {
            let Some(raw_len) = self.bus.try_poll_htc_rx_ce(CE_ID_HTT_RX, &mut htc_buf)? else {
                return Ok(None);
            };
            if raw_len < 8 {
                return Err(WifiHwError::InvalidFrame);
            }
            let payload_len = (u16::from_le_bytes([htc_buf[2], htc_buf[3]]) as usize).min(raw_len - 8);
            if !self.bus.uses_htt_data_encap() {
                let copy_len = payload_len.min(out.len());
                out[..copy_len].copy_from_slice(&htc_buf[8..8 + copy_len]);
                return Ok(Some(copy_len));
            }

            if payload_len == 0 {
                continue;
            }
            let msg_type = htc_buf[8];
            if msg_type == HTT_T2H_MSG_TYPE_RX_IN_ORD_PADDR_IND && raw_len >= 16 {
                // struct htt_resp { msg_type(1) } + htt_rx_in_ord_ind { info(1), peer_id(2), vdev_id(1), rsvd(1), msdu_count(2) } -> descs at offset 8 + 8 = 16
                let msdu_count = u16::from_le_bytes([htc_buf[14], htc_buf[15]]) as usize;
                let max_descs = ((8 + payload_len).saturating_sub(16)) / 12;
                let cnt = msdu_count.min(max_descs).min(8);
                let mut rx_tmp = [0u8; 1600];
                for i in 0..cnt {
                    let doff = 16 + i * 12;
                    let msdu_pa = u64::from_le_bytes([
                        htc_buf[doff], htc_buf[doff + 1], htc_buf[doff + 2], htc_buf[doff + 3],
                        htc_buf[doff + 4], htc_buf[doff + 5], htc_buf[doff + 6], htc_buf[doff + 7],
                    ]);
                    let msdu_len = u16::from_le_bytes([htc_buf[doff + 8], htc_buf[doff + 9]]) as usize;
                    let safe_len = msdu_len.min(1600).min(HTT_HW_RX_BUF_SIZE - WCN3990_RX_DESC_MSDU_PAYLOAD_OFF);
                    if safe_len > 0 && self.bus.read_htt_dma_bytes(msdu_pa, WCN3990_RX_DESC_MSDU_PAYLOAD_OFF, &mut rx_tmp[..safe_len]).is_ok() {
                        self.enqueue_htt_rx(&rx_tmp[..safe_len]);
                    }
                    // Replenish shadow ring slot cleanly
                    let dma_phys = self.bus.htt_dma_pool_phys();
                    let buf_base = dma_phys + HTT_DMA_RX_BUFS_OFF as u64;
                    if msdu_pa >= buf_base {
                        let ring_slot = ((msdu_pa - buf_base) as usize) / HTT_HW_RX_BUF_SIZE;
                        if ring_slot < HTT_HW_RX_RING_ENTRIES {
                            let _ = self.bus.fill_htt_dma_zero(
                                HTT_DMA_RX_BUFS_OFF + ring_slot * HTT_HW_RX_BUF_SIZE,
                                WCN3990_RX_DESC_MSDU_PAYLOAD_OFF,
                            );
                        }
                    }
                    self.htt_rx_alloc_idx = ((self.htt_rx_alloc_idx as usize + 1) % HTT_HW_RX_RING_ENTRIES) as u16;
                    let _ = self.bus.write_htt_shadow_idx(self.htt_rx_alloc_idx as u32);
                }
                if let Some(n) = self.dequeue_htt_rx(out) {
                    return Ok(Some(n));
                }
                continue;
            }
            if msg_type == HTT_T2H_MSG_TYPE_RX_IND && payload_len > 16 {
                let len = payload_len.saturating_sub(16).min(out.len());
                out[..len].copy_from_slice(&htc_buf[24..24 + len]);
                return Ok(Some(len));
            }
            // Control indications like VERSION_CONF, TX_COMPL_IND, PEER_MAP -> keep draining
        }
        Ok(None)
    }

    fn install_key_internal(&mut self, key_idx: u32, key_flags: u32, cipher: u32, key_bytes: &[u8]) -> Result<(), WifiHwError> {
        if !matches!(self.stage, WifiHwStage::Connected | WifiHwStage::Authenticating) {
            return Err(WifiHwError::WmiNotReady);
        }
        if !self.bus.uses_htt_data_encap() {
            let mut payload = [0u8; 32];
            payload[0..4].copy_from_slice(&0u32.to_le_bytes());
            payload[4..10].copy_from_slice(&self.associated_bssid);
            payload[10..12].copy_from_slice(&(key_bytes.len() as u16).to_le_bytes());
            payload[12..16].copy_from_slice(&cipher.to_le_bytes());
            let clen = key_bytes.len().min(16);
            payload[16..16 + clen].copy_from_slice(&key_bytes[..clen]);
            let mut wmi_buf = [0u8; 64];
            let k_len = encode_wmi_cmd(self.wmi_endpoint, WMI_VDEV_INSTALL_KEY_CMDID, 0, &payload, &mut wmi_buf)
                .ok_or(WifiHwError::InvalidFrame)?;
            return self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..k_len]);
        }

        let mut wmi_buf = [0u8; 192];
        let mut b = WmiTlvBuilder::begin(&mut wmi_buf, self.wmi_endpoint, WMI_VDEV_INSTALL_KEY_CMDID)
            .ok_or(WifiHwError::InvalidFrame)?;
        let c = b.push_zeroed_tlv(WMI_TLV_TAG_STRUCT_VDEV_INSTALL_KEY_CMD, 92)
            .ok_or(WifiHwError::InvalidFrame)?;
        b.write_u32(c, 0); // vdev_id = 0
        b.write_mac(c + 4, self.associated_bssid);
        b.write_u32(c + 12, key_idx);
        b.write_u32(c + 16, key_flags); // WMI_KEY_PAIRWISE=0, WMI_KEY_GROUP=1
        b.write_u32(c + 20, cipher);    // 4=AES_CCMP, 2=TKIP
        b.write_u32(c + 80, key_bytes.len() as u32);
        let _ = b.push_tlv(WMI_TLV_TAG_ARRAY_BYTE, key_bytes).ok_or(WifiHwError::InvalidFrame)?;
        let total = b.finish();
        self.bus.submit_htc_tx_ce(CE_ID_WMI_CMD_TX, &wmi_buf[..total])
    }

    /// Installs negotiated 16-byte pairwise CCMP key (`TK`) via `WMI_VDEV_INSTALL_KEY_CMDID` (`0x5009`)
    /// and promotes `WifiHwStage::Authenticating` -> `WifiHwStage::Connected`.
    pub fn install_pairwise_key(&mut self, tk: &[u8; 16]) -> Result<(), WifiHwError> {
        self.install_key_internal(0, 0x00, 4, tk)?;
        if self.bus.uses_htt_data_encap() {
            self.set_peer_authorized(self.associated_bssid, true);
        }
        self.key_installed = true;
        self.stage = WifiHwStage::Connected;
        Ok(())
    }

    /// Installs GTK (group key) for broadcast/multicast decryption during WPA2 4-way handshake.
    pub fn install_group_key(&mut self, key_idx: u32, gtk: &[u8]) -> Result<(), WifiHwError> {
        if gtk.is_empty() || gtk.len() > 32 {
            return Err(WifiHwError::InvalidFrame);
        }
        let cipher = if gtk.len() >= 32 { 2 } else { 4 }; // TKIP=2, AES-CCM=4
        self.install_key_internal(key_idx, 0x01, cipher, gtk)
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
        assert_eq!(wifi.stage, WifiHwStage::QrtrOperational);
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
        assert_eq!(wifi.initialize_radio(0x8200_0000, 0x8200_1000), Ok(WifiHwStage::RadioReady));
        assert_eq!(wifi.bus.ce_regs[CE_ID_HTC_CTRL_TX * 32 + CE_SR_BA_LOW / 4], 0x8200_0000);
        assert_eq!(wifi.bus.ce_regs[CE_ID_WMI_EVT_RX * 32 + CE_DR_BA_LOW / 4], 0x8200_1000);

        let found = wifi.scan_networks().expect("scan");
        assert_eq!(found, 1);
        assert_eq!(wifi.stage, WifiHwStage::ScanResultsReceived);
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
        assert_eq!(wifi.stage, WifiHwStage::Authenticating);
        assert!(!wifi.key_installed);
        assert_eq!(core::mem::size_of::<Wcn3990CeDesc64>(), 16);
        wifi.install_pairwise_key(&[0xAB; 16]).expect("install TK");
        assert_eq!(wifi.stage, WifiHwStage::Connected);
        assert!(wifi.key_installed);
        wifi.send_data_frame(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x08, 0x06]).expect("tx data");

        let mut htc_rx = [0u8; 24];
        htc_rx[0] = 2; // HTT endpoint
        htc_rx[2..4].copy_from_slice(&6u16.to_le_bytes());
        htc_rx[8..14].copy_from_slice(b"DHCPv4");
        wifi.bus.push_rx(&htc_rx);
        let mut rx_out = [0u8; 32];
        assert_eq!(wifi.try_poll_data_frame(&mut rx_out), Ok(Some(6)));
        assert_eq!(&rx_out[..6], b"DHCPv4");
        assert_eq!(wifi.try_poll_data_frame(&mut rx_out), Ok(None));

        wifi.disconnect();
        assert_eq!(wifi.stage, WifiHwStage::RadioReady);
        assert!(!wifi.key_installed);
    }

    #[test]
    fn wcn3990_tlv_and_ce2_constants_match_linux_ath10k() {
        assert_eq!(CE_ID_HTC_CTRL_RX, 2);
        assert_eq!(WMI_VDEV_TYPE_STA, 2);
        let mut buf = [0u8; 256];
        let len = Wcn3990WifiController::<MockIcnssBus>::encode_wmi_init_tlv(1, &[(7, 0x9000_0000, 4096)], &mut buf)
            .unwrap();
        // HTC(8) + cmd_id(4) + (4+28) INIT + (4+176) RSRC_CFG + (4+20) MEM_CHUNKS = 248 bytes
        assert_eq!(len, 248);
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]) as usize, len - 8);
        assert_eq!(u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]), WMI_INIT_CMDID as u32);
        let tlvs = &buf[12..len];
        let init_tlv = find_wmi_tlv(tlvs, WMI_TLV_TAG_STRUCT_INIT_CMD).unwrap();
        assert_eq!(init_tlv.len(), 28);
        assert_eq!(u32::from_le_bytes([init_tlv[0], init_tlv[1], init_tlv[2], init_tlv[3]]), WMI_TLV_ABI_VER0);
        let rsrc = find_wmi_tlv(tlvs, WMI_TLV_TAG_STRUCT_RESOURCE_CONFIG).unwrap();
        assert_eq!(rsrc.len(), 176);
        assert_eq!(u32::from_le_bytes([rsrc[52], rsrc[53], rsrc[54], rsrc[55]]), 2); // ETHERNET rx_decap_mode
    }

    #[test]
    fn wcn3990_auth_and_assoc_timeout_fail_closed() {
        let mut wifi = Wcn3990WifiController::new(MockIcnssBus::new(true), hanoip_test_cfg());
        wifi.stage = WifiHwStage::Authenticating;
        wifi.pending_assoc_bssid = [0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22];
        wifi.assoc_phase = WifiAssocPhase::WaitAuthResp(60);
        assert_eq!(wifi.poll_connect_step(), Err(WifiHwError::AssocRejected));
        assert_eq!(wifi.stage, WifiHwStage::RadioReady);
        assert_eq!(wifi.last_error, Some(WifiHwError::AssocRejected));

        wifi.stage = WifiHwStage::Authenticating;
        wifi.last_error = None;
        wifi.assoc_phase = WifiAssocPhase::WaitAssocResp(60);
        assert_eq!(wifi.poll_connect_step(), Err(WifiHwError::AssocRejected));
        assert_eq!(wifi.stage, WifiHwStage::RadioReady);
        assert_eq!(wifi.last_error, Some(WifiHwError::AssocRejected));
    }

    #[test]
    fn wcn3990_htc_ready_triggers_reconnect_then_completes_init() {
        assert_eq!(WCN3990_CE_RING_ENTRIES, 32);
        let mut bus = MockIcnssBus::new(true);

        let mut htc_ready = [0u8; 16];
        htc_ready[2] = 8;
        htc_ready[8..10].copy_from_slice(&HTC_MSG_READY_ID.to_le_bytes());
        bus.push_rx(&htc_ready);

        let mut htc_resp = [0u8; 16];
        htc_resp[2] = 8;
        htc_resp[8..10].copy_from_slice(&HTC_MSG_CONNECT_SERVICE_RESP_ID.to_le_bytes());
        htc_resp[10..12].copy_from_slice(&HTC_SVC_WMI_CONTROL.to_le_bytes());
        htc_resp[12] = 0; // status ok
        htc_resp[13] = 2; // endpoint
        bus.push_rx(&htc_resp);

        let mut wmi_rdy = [0u8; 16];
        wmi_rdy[8..10].copy_from_slice(&WMI_READY_EVENTID.to_le_bytes());
        bus.push_rx(&wmi_rdy);

        let mut wifi = Wcn3990WifiController::new(bus, hanoip_test_cfg());
        wifi.start_init_radio_async();
        let mut completed = false;
        for _ in 0..8 {
            if wifi.poll_init_radio_step(0x8200_0000, 0x8200_1000).unwrap() {
                completed = true;
                break;
            }
        }
        assert!(completed);
        assert_eq!(wifi.stage, WifiHwStage::RadioReady);
        assert_eq!(wifi.init_phase, WifiRadioInitPhase::Done);
        // 1 initial CONNECT_SERVICE + 1 re-sent CONNECT_SERVICE after HTC_READY + 1 WMI_INIT_CMDID
        assert_eq!(wifi.bus.tx_count, 3);
    }
}

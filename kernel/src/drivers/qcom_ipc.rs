//! Qualcomm SM7150 Shared Memory (`SMEM`), SMP2P, GLINK (`IPCRTR`), QRTR, QMI WLFW & TZ PAS PIL Client
//!
//! Hardware evidence grounded directly in:
//! - `tools/hanoip_assets/hanoip.dts`:
//!   - `qcom,smem` (`memory-region = smem@86000000`, `0x20_0000` `no-map`, `hwlocks = tcsr-mutex @ 0x1F40000[3]`)
//!   - `qcom,glink -> modem` (`remote-pid = 1`, `transport = "smem"`, `mboxes = <apcs_hmss 0xc>`, `IRQ 481`, `"IPCRTR"`)
//!   - `qcom,smp2p-modem` (`smem = <0x1bb 0x1ad>`, `qcom,smp2p-wlan-1-in` entry `"wlan"`)
//!   - `qcom,mss@4080000` (`qcom,pas-id = 4`, `qcom,firmware-name = "modem"`, `modem_region@8b000000` `0x840_0000` `no-map`)
//! - `stock_dump/dmesg_clean.txt`: `sysmon-qmi` -> `msm/modem/wlan_pd` -> `icnss_qmi: QMI Server Connected` -> `WLAN FW is ready`

#![allow(dead_code)]

#[cfg(not(test))]
use core::sync::atomic::AtomicBool;
#[cfg(not(test))]
use core::sync::atomic::Ordering;

pub const HANOIP_SMEM_PHYS_BASE: usize = 0x8600_0000;
pub const HANOIP_SMEM_PHYS_SIZE: usize = 0x0020_0000;
pub const HANOIP_TCSR_MUTEX_BASE: usize = 0x01F4_0000;
pub const HANOIP_TCSR_MUTEX_MAP_SIZE: usize = 0x4000;
pub const SMEM_HWLOCK_OFFSET: usize = 3 * 0x1000;

pub const HANOIP_APCS_IPC_BASE: usize = 0x17C0_0000;
pub const HANOIP_APCS_IPC_MAP_SIZE: usize = 0x4000;
pub const APCS_HMSS_IPC_REG_OFFSET: usize = 0x000C; // syscon@17c0000c
pub const APCS_GLINK_MODEM_BIT: u32 = 1 << 12;      // mboxes = <apcs 0xc>
pub const APCS_SMP2P_MODEM_BIT: u32 = 1 << 2;

pub const SMEM_TOC_MAGIC: u32 = 0x434F_5424; // "$TOC" little-endian
pub const SMEM_HOST_APPS: u16 = 0;
pub const SMEM_HOST_MODEM: u16 = 1;
pub const SMEM_ITEM_GLINK_TX_FIFO: u16 = 478;
pub const SMEM_ITEM_GLINK_RX_FIFO: u16 = 479;
pub const SMEM_ITEM_SMP2P_APPS_TO_MODEM: u16 = 435; // 0x1B3
pub const SMEM_ITEM_SMP2P_MODEM_TO_APPS: u16 = 429; // 0x1AD

// TZ PAS SCM Fastcall IDs (SIP_SVC=0x02, PAS_SVC=0x05)
pub const TZ_PAS_MODEM_ID: u64 = 4;
pub const SCM_SMC_PAS_INIT_IMAGE: u64 = 0x0200_0501;
pub const SCM_SMC_PAS_MEM_SETUP: u64 = 0x0200_0502;
pub const SCM_SMC_PAS_AUTH_AND_RESET: u64 = 0x0200_0505;
pub const SCM_SMC_PAS_IS_SUPPORTED: u64 = 0x0600_0507;

// QRTR v1 wire protocol (`net/qrtr/qrtr.c`)
pub const QRTR_PROTO_VER_1: u32 = 1;
pub const QRTR_PORT_CTRL: u32 = 0xFFFF_FFFE;
pub const QRTR_TYPE_DATA: u32 = 1;
pub const QRTR_TYPE_HELLO: u32 = 2;
pub const QRTR_TYPE_BYE: u32 = 3;
pub const QRTR_TYPE_NEW_SERVER: u32 = 4;
pub const QRTR_TYPE_DEL_SERVER: u32 = 5;
pub const QRTR_TYPE_NEW_LOOKUP: u32 = 7;

// QMI Services (`drivers/soc/qcom/icnss_qmi.h`, `service_locator`)
pub const QMI_WLFW_SERVICE_ID: u32 = 0x0045;
pub const QMI_SERVREG_SERVICE_ID: u32 = 0x0042;
pub const QMI_FLAG_REQUEST: u8 = 0x00;
pub const QMI_FLAG_RESPONSE: u8 = 0x02;
pub const QMI_FLAG_INDICATION: u8 = 0x04;

// GLINK command opcodes
pub const GLINK_CMD_VERSION: u16 = 0;
pub const GLINK_CMD_VERSION_ACK: u16 = 1;
pub const GLINK_CMD_OPEN: u16 = 2;
pub const GLINK_CMD_CLOSE: u16 = 3;
pub const GLINK_CMD_OPEN_ACK: u16 = 4;
pub const GLINK_CMD_RX_INTENT: u16 = 5;
pub const GLINK_CMD_RX_DONE: u16 = 6;
pub const GLINK_CMD_TX_DATA: u16 = 9;

#[cfg(not(test))]
pub static SMEM_SHMEM_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static APCS_IPC_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static TCSR_MUTEX_MAPPED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcError {
    RegionUnmapped,
    InvalidSmemHeader,
    PartitionNotFound,
    HwLockBusy,
    ModemNotBooted,
    GlinkNotOpen,
    QrtrServiceOffline,
    QmiDecodeFailed,
    TzSmcDenied(i64),
    InvalidFrame,
}

impl IpcError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegionUnmapped => "ENODEV: SMEM/APCS/TCSR region unmapped",
            Self::InvalidSmemHeader => "EPROTO: SMEM $TOC header missing/uninitialized",
            Self::PartitionNotFound => "ENOENT: SMEM APPS<->MODEM partition missing",
            Self::HwLockBusy => "EBUSY: TCSR SMEM hwlock busy",
            Self::ModemNotBooted => "EAGAIN: Modem ELF (modem_a) missing or TZ PAS not authenticated",
            Self::GlinkNotOpen => "EAGAIN: GLINK mpss/IPCRTR channel not open",
            Self::QrtrServiceOffline => "EAGAIN: QMI WLFW / wlan_pd not advertised over QRTR",
            Self::QmiDecodeFailed => "EPROTO: Malformed QMI/QRTR frame",
            Self::TzSmcDenied(_) => "EACCES: TZ PAS SMC rejected",
            Self::InvalidFrame => "EINVAL: Invalid IPC packet buffer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemTocSummary {
    pub valid: bool,
    pub num_entries: u32,
    pub modem_partition_found: bool,
    pub modem_part_offset: u32,
    pub modem_part_size: u32,
}

impl SmemTocSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            num_entries: 0,
            modem_partition_found: false,
            modem_part_offset: 0,
            modem_part_size: 0,
        }
    }
}

#[inline]
fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

#[inline]
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Parses SMEM master Table of Contents (`smem_ptable` at last 4 KB of SMEM region).
/// Layout (`drivers/soc/qcom/smem.c`): `u32 magic ("$TOC"), version, num_entries, reserved[5]`,
/// followed by 20-byte `smem_ptable_entry` records (`offset, size, flags, host0, host1, cacheline, reserved[7]`).
pub fn parse_smem_toc(toc_page: &[u8]) -> Result<SmemTocSummary, IpcError> {
    if toc_page.len() < 32 {
        return Err(IpcError::InvalidFrame);
    }
    let magic = le32(toc_page, 0);
    if magic != SMEM_TOC_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let num_entries = le32(toc_page, 8).min(64);
    let mut out = SmemTocSummary::empty();
    out.valid = true;
    out.num_entries = num_entries;

    for i in 0..num_entries as usize {
        let off = 32 + i * 20;
        if off + 20 > toc_page.len() {
            break;
        }
        let p_offset = le32(toc_page, off);
        let p_size = le32(toc_page, off + 4);
        let host0 = le16(toc_page, off + 12);
        let host1 = le16(toc_page, off + 14);
        if (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
            || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS)
        {
            out.modem_partition_found = p_offset > 0 && p_size > 0;
            out.modem_part_offset = p_offset;
            out.modem_part_size = p_size;
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrtrPacketHeader {
    pub version: u8,
    pub pkt_type: u8,
    pub src_node: u32,
    pub src_port: u32,
    pub size: u32,
    pub dst_node: u32,
    pub dst_port: u32,
}

impl QrtrPacketHeader {
    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        if out.len() < 32 {
            return None;
        }
        out[0..4].copy_from_slice(&(QRTR_PROTO_VER_1).to_le_bytes());
        out[4..8].copy_from_slice(&(self.pkt_type as u32).to_le_bytes());
        out[8..12].copy_from_slice(&self.src_node.to_le_bytes());
        out[12..16].copy_from_slice(&self.src_port.to_le_bytes());
        out[16..20].copy_from_slice(&0u32.to_le_bytes()); // confirm_rx=0
        out[20..24].copy_from_slice(&self.size.to_le_bytes());
        out[24..28].copy_from_slice(&self.dst_node.to_le_bytes());
        out[28..32].copy_from_slice(&self.dst_port.to_le_bytes());
        Some(32)
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() < 32 {
            return None;
        }
        let ver = le32(raw, 0);
        if ver != QRTR_PROTO_VER_1 {
            return None;
        }
        Some(Self {
            version: ver as u8,
            pkt_type: le32(raw, 4) as u8,
            src_node: le32(raw, 8),
            src_port: le32(raw, 12),
            size: le32(raw, 20),
            dst_node: le32(raw, 24),
            dst_port: le32(raw, 28),
        })
    }
}

/// Encodes a GLINK control message header (16 bytes: cmd, param1, param2_lo, param2_hi) for `IPCRTR`.
pub fn encode_glink_cmd(cmd: u16, param1: u16, param2: u32, param3: u64, out: &mut [u8]) -> Option<usize> {
    if out.len() < 16 {
        return None;
    }
    out[0..2].copy_from_slice(&cmd.to_le_bytes());
    out[2..4].copy_from_slice(&param1.to_le_bytes());
    out[4..8].copy_from_slice(&param2.to_le_bytes());
    out[8..16].copy_from_slice(&param3.to_le_bytes());
    Some(16)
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
        let hdr = QrtrPacketHeader::decode(pkt).ok_or(IpcError::QmiDecodeFailed)?;
        if pkt.len() < 32 + 16 {
            return Err(IpcError::QmiDecodeFailed);
        }
        let body = &pkt[32..];
        let cmd = le32(body, 0);
        if cmd == QRTR_TYPE_NEW_SERVER {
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

/// Probes live SMEM `$TOC` (`0x861F_F000`) read-only on `hanoip` when `SMEM_SHMEM_MAPPED` is true.
#[cfg(not(test))]
pub fn probe_live_smem_toc() -> Result<SmemTocSummary, IpcError> {
    if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
        return Err(IpcError::RegionUnmapped);
    }
    let toc_phys = HANOIP_SMEM_PHYS_BASE + HANOIP_SMEM_PHYS_SIZE - 0x1000;
    let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + toc_phys) as *const u8;
    // SAFETY: `SMEM_SHMEM_MAPPED` maps the 2 MiB `smem@86000000` `no-map` region including the trailing 4 KiB TOC page.
    let page = unsafe { core::slice::from_raw_parts(ptr, 4096) };
    parse_smem_toc(page)
}

/// Rings the SM7150 APCS HMSS -> Modem GLINK IPC doorbell (`0x17C0_000C` bit 12).
#[cfg(not(test))]
pub fn ring_apcs_modem_glink_doorbell() -> Result<(), IpcError> {
    if !APCS_IPC_MAPPED.load(Ordering::Acquire) {
        return Err(IpcError::RegionUnmapped);
    }
    // SAFETY: `APCS_IPC_MAPPED` ensures TTBR1 DEVICE_MMIO covers `0x17C0_0000..0x17C0_4000`.
    unsafe {
        core::ptr::write_volatile(
            (crate::mm::PHYS_DIRECT_MAP + HANOIP_APCS_IPC_BASE + APCS_HMSS_IPC_REG_OFFSET) as *mut u32,
            APCS_GLINK_MODEM_BIT,
        );
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
    Ok(())
}

/// Executes bounded read-only TZ PAS support query (`SCM_SMC_PAS_IS_SUPPORTED`, `pas_id = 4` for Modem).
#[cfg(not(test))]
pub fn query_tz_pas_modem_supported() -> bool {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let ret0: i64;
        let ret1: u64;
        // SAFETY: ARM SMCCC fastcall query-only (`IS_SUPPORTED` for `pas_id=4`) does not reset or modify subsystems.
        core::arch::asm!(
            "dsb sy",
            "smc #0",
            inout("x0") SCM_SMC_PAS_IS_SUPPORTED => ret0,
            inout("x1") 1u64 => ret1, // arginfo: 1 value arg
            in("x2") TZ_PAS_MODEM_ID,
            in("x3") 0u64,
            in("x4") 0u64,
            options(nomem, nostack)
        );
        ret0 == 0 && ret1 != 0
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smem_toc_and_qrtr_wlfw_discovery_flow() {
        let blank = [0u8; 4096];
        assert_eq!(parse_smem_toc(&blank), Err(IpcError::InvalidSmemHeader));

        let mut toc = [0u8; 4096];
        toc[0..4].copy_from_slice(&SMEM_TOC_MAGIC.to_le_bytes());
        toc[8..12].copy_from_slice(&1u32.to_le_bytes());
        // Entry 0: APPS(0) <-> MODEM(1), offset=0x1000, size=0x4_0000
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
}

//! Qualcomm SM7150 Shared Memory (`SMEM`), SMP2P, GLINK (`IPCRTR`), QRTR, QMI WLFW & TZ PAS PIL Client
//!
//! Hardware evidence grounded directly in:
//! - `tools/hanoip_assets/hanoip.dts`:
//!   - `qcom,smem` (`memory-region = smem@86000000`, `0x20_0000` `no-map`, `hwlocks = tcsr-mutex @ 0x1F40000[3]`)
//!   - `qcom,glink -> modem` (`remote-pid = 1`, `transport = "smem"`, `mboxes = <apcs_hmss 0xc>`, `IRQ 481`, `"IPCRTR"`)
//!   - `qcom,smp2p-modem` (`qcom,smem = <0x1b3 0x1ac>`, `slave-kernel`, `qcom,smp2p-wlan-1-in` entry `"wlan"`)
//!   - `qcom,mss@4080000` (`qcom,pas-id = 4`, `qcom,firmware-name = "modem"`, `modem_region@8b000000` `0x840_0000` `no-map`)
//! - `stock_dump/dmesg_clean.txt`: `sysmon-qmi` -> `msm/modem/wlan_pd` -> `icnss_qmi: QMI Server Connected` -> `WLAN FW is ready`

#![allow(dead_code)]

#[cfg(not(test))]
use core::sync::atomic::AtomicBool;

pub const HANOIP_SMEM_PHYS_BASE: usize = 0x8600_0000;
pub const HANOIP_SMEM_PHYS_SIZE: usize = 0x0020_0000;
pub const HANOIP_TCSR_MUTEX_BASE: usize = 0x01F4_0000;
pub const HANOIP_TCSR_MUTEX_MAP_SIZE: usize = 0x4000;
pub const SMEM_HWLOCK_OFFSET: usize = 3 * 0x1000;

pub const HANOIP_APCS_IPC_BASE: usize = 0x17C0_0000;
pub const HANOIP_APCS_IPC_MAP_SIZE: usize = 0x4000;
pub const APCS_HMSS_IPC_REG_OFFSET: usize = 0x000C; // syscon@17c0000c
pub const APCS_GLINK_MODEM_BIT: u32 = 1 << 12;      // mboxes = <apcs 0xc>
pub const APCS_SMP2P_MODEM_BIT: u32 = 1 << 14;      // smp2p-modem qcom,ipc = <0x99 0x0 0xe>

pub const SMEM_TOC_MAGIC: u32 = 0x434F_5424;  // "$TOC" little-endian
pub const SMEM_PART_MAGIC: u32 = 0x5452_5024; // "$PRT" little-endian
pub const SMEM_PRIVATE_CANARY: u16 = 0xA5A5;
pub const SMP2P_MAGIC: u32 = 0x504D_5324;     // "$PMS" little-endian

pub const SMEM_HOST_APPS: u16 = 0;
pub const SMEM_HOST_MODEM: u16 = 1;
pub const SMEM_HOST_GLOBAL: u16 = 0xFFFE;
pub const SMEM_HOST_INVALID: u16 = 0xFFFF;
pub const SMEM_ITEM_GLINK_XPRT_DESC: u16 = 478;
pub const SMEM_ITEM_GLINK_TX_FIFO: u16 = 479;
pub const SMEM_ITEM_GLINK_RX_FIFO: u16 = 480;
pub const SMEM_ITEM_SMP2P_APPS_TO_MODEM: u16 = 0x01B3; // 435 (`smem = <0x1b3 0x1ac>`)
pub const SMEM_ITEM_SMP2P_MODEM_TO_APPS: u16 = 0x01AC; // 428 (`slave-kernel` incoming)
pub const SMEM_GLOBAL_HDR_INITIALIZED_OFF: usize = 192; // `struct smem_header.initialized`
pub const SMEM_GLOBAL_HDR_FREE_OFF: usize = 196;
pub const SMEM_GLOBAL_HDR_AVAIL_OFF: usize = 200;
pub const SMEM_GLOBAL_TOC_OFF: usize = 208;
pub const SMEM_GLOBAL_ITEM_COUNT: usize = 512;
pub const SMEM_PTABLE_ENTRY_STRIDE: usize = 48; // 32B header + N*48B `smem_ptable_entry`
pub const SMEM_PART_HDR_SIZE: usize = 32;
pub const SMEM_PRIV_ENTRY_HDR_SIZE: usize = 16;

// GLINK native command opcodes (`drivers/rpmsg/qcom_glink_native.c`)
pub const GLINK_CMD_VERSION: u16 = 0;
pub const GLINK_CMD_VERSION_ACK: u16 = 1;
pub const GLINK_CMD_OPEN: u16 = 2;
pub const GLINK_CMD_CLOSE: u16 = 3;
pub const GLINK_CMD_OPEN_ACK: u16 = 4;
pub const GLINK_CMD_RX_INTENT: u16 = 5;
pub const GLINK_CMD_RX_DONE: u16 = 6;
pub const GLINK_CMD_RX_INTENT_REQ: u16 = 7;
pub const GLINK_CMD_RX_INTENT_REQ_ACK: u16 = 8;
pub const GLINK_CMD_TX_DATA: u16 = 9;
pub const GLINK_CMD_CLOSE_ACK: u16 = 11;
pub const GLINK_CMD_TX_DATA_CONT: u16 = 12;
pub const GLINK_CMD_READ_NOTIF: u16 = 13;
pub const GLINK_CMD_RX_DONE_W_REUSE: u16 = 14;
pub const GLINK_CMD_SIGNALS: u16 = 15;

pub const GLINK_SIG_DTR: u32 = 1 << 31;
pub const GLINK_SIG_CTS: u32 = 1 << 30;
pub const GLINK_SIG_CD: u32 = 1 << 29;
pub const GLINK_SIG_RI: u32 = 1 << 28;

pub const GLINK_PROTO_VERSION: u16 = 1;
pub const GLINK_DEFAULT_TX_FIFO_LEN: usize = 16 * 1024;
pub const GLINK_MAX_FRAME_BYTES: usize = 8192;
pub const GLINK_RX_INTENT_COUNT: usize = 8;

#[cfg(not(test))]
pub static SMEM_SHMEM_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static APCS_IPC_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static TCSR_MUTEX_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static MODEM_PIL_REGION_MAPPED: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub static WLAN_MSA_REGION_MAPPED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcError {
    RegionUnmapped,
    InvalidSmemHeader,
    PartitionNotFound,
    ItemNotFound,
    NoSpace,
    WouldBlock,
    HwLockBusy,
    ModemNotBooted,
    GlinkNotOpen,
    ChannelClosed,
    SsrRestart,
    QrtrServiceOffline,
    QmiDecodeFailed,
    TzSmcDenied(i64),
    MsaBoundsInvalid,
    FirmwareLoadFailed,
    InvalidFrame,
    SmemBoundsOverflow,
    GlinkTxRingFull,
    GlinkVersionMismatch,
    GlinkRemoteRestart,
    QrtrMalformedPacket,
    QrtrServiceLost,
    QmiTxnMismatch,
    QmiTimeout,
    ModemOwnershipUnknown,
}

impl IpcError {
    pub const fn err_code(self) -> u16 {
        match self {
            Self::RegionUnmapped => 1,
            Self::InvalidSmemHeader => 2,
            Self::PartitionNotFound => 3,
            Self::ItemNotFound => 4,
            Self::NoSpace => 5,
            Self::WouldBlock => 6,
            Self::HwLockBusy => 7,
            Self::ModemNotBooted => 8,
            Self::GlinkNotOpen => 9,
            Self::ChannelClosed => 10,
            Self::SsrRestart => 11,
            Self::QrtrServiceOffline => 12,
            Self::QmiDecodeFailed => 13,
            Self::TzSmcDenied(_) => 14,
            Self::MsaBoundsInvalid => 15,
            Self::FirmwareLoadFailed => 16,
            Self::InvalidFrame => 17,
            Self::SmemBoundsOverflow => 18,
            Self::GlinkTxRingFull => 19,
            Self::GlinkVersionMismatch => 20,
            Self::GlinkRemoteRestart => 21,
            Self::QrtrMalformedPacket => 22,
            Self::QrtrServiceLost => 23,
            Self::QmiTxnMismatch => 24,
            Self::QmiTimeout => 25,
            Self::ModemOwnershipUnknown => 26,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegionUnmapped => "ENODEV: SMEM/APCS/TCSR region unmapped",
            Self::InvalidSmemHeader => "EPROTO: SMEM $TOC/$PRT header missing or corrupt",
            Self::PartitionNotFound => "ENOENT: SMEM APPS<->MODEM partition missing",
            Self::ItemNotFound => "ENOENT: SMEM item missing",
            Self::NoSpace => "ENOSPC: SMEM partition full",
            Self::WouldBlock => "EAGAIN: GLINK RX/TX operation would block",
            Self::HwLockBusy => "EBUSY: TCSR SMEM hwlock busy",
            Self::ModemNotBooted => "EAGAIN: Modem ELF (modem_a) missing or TZ PAS not authenticated",
            Self::GlinkNotOpen => "EAGAIN: GLINK mpss/IPCRTR channel not open",
            Self::ChannelClosed => "ECONNRESET: GLINK mpss/IPCRTR closed",
            Self::SsrRestart => "ECONNABORTED: Modem SSR/BYE restart observed",
            Self::QrtrServiceOffline => "EAGAIN: QMI WLFW / wlan_pd not advertised over QRTR",
            Self::QmiDecodeFailed => "EPROTO: Malformed QMI/QRTR frame",
            Self::TzSmcDenied(_) => "EACCES: TZ PAS SMC rejected",
            Self::MsaBoundsInvalid => "EFAULT: Modem/MSA memory span violates carveout bounds",
            Self::FirmwareLoadFailed => "ENOENT: Failed to load modem/WLAN firmware segments",
            Self::InvalidFrame => "EINVAL: Invalid IPC packet or ring index",
            Self::SmemBoundsOverflow => "EFAULT: SMEM item offset+size overflows or overlaps partition",
            Self::GlinkTxRingFull => "ENOSPC: GLINK TX FIFO is full — remote not consuming",
            Self::GlinkVersionMismatch => "EPROTO: GLINK version negotiation mismatch",
            Self::GlinkRemoteRestart => "ECONNABORTED: GLINK remote subsystem restarted",
            Self::QrtrMalformedPacket => "EPROTO: QRTR packet header/length validation failed",
            Self::QrtrServiceLost => "ENOENT: QRTR service was withdrawn (DEL_SERVER/BYE)",
            Self::QmiTxnMismatch => "EPROTO: QMI response transaction ID mismatch",
            Self::QmiTimeout => "ETIMEDOUT: QMI WLFW request timed out after retries",
            Self::ModemOwnershipUnknown => "EAGAIN: Modem subsystem ownership cannot be determined",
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

#[inline]
const fn align8(n: usize) -> usize {
    (n + 7) & !7
}

#[path = "qcom_ipc/glink.rs"]
mod glink;
#[path = "qcom_ipc/pil_ssr.rs"]
mod pil_ssr;
#[path = "qcom_ipc/qmi_codecs.rs"]
mod qmi_codecs;
#[path = "qcom_ipc/qmi_wlfw.rs"]
mod qmi_wlfw;
#[path = "qcom_ipc/qrtr_router.rs"]
mod qrtr_router;
#[path = "qcom_ipc/smem.rs"]
mod smem;
#[path = "qcom_ipc/smp2p.rs"]
mod smp2p;

#[cfg(test)]
#[path = "qcom_ipc/tests.rs"]
mod tests;

pub use glink::*;
pub use pil_ssr::*;
pub use qmi_codecs::*;
pub use qmi_wlfw::*;
pub use qrtr_router::*;
pub use smem::*;
pub use smp2p::*;

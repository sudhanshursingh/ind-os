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
pub const APCS_SMP2P_MODEM_BIT: u32 = 1 << 14;      // smp2p-modem qcom,ipc = <0x99 0x0 0xe>

pub const SMEM_TOC_MAGIC: u32 = 0x434F_5424;  // "$TOC" little-endian
pub const SMEM_PART_MAGIC: u32 = 0x5452_5024; // "$PRT" little-endian
pub const SMEM_PRIVATE_CANARY: u16 = 0xA5A5;
pub const SMP2P_MAGIC: u32 = 0x504D_5324;     // "$PMS" little-endian

pub const SMEM_HOST_APPS: u16 = 0;
pub const SMEM_HOST_MODEM: u16 = 1;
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

// TZ PAS SCM Fastcall IDs (SIP_SVC=0x02, PAS_SVC=0x05)
pub const TZ_PAS_MODEM_ID: u64 = 4;
pub const SCM_SMC_PAS_INIT_IMAGE: u64 = 0x0200_0501;
pub const SCM_SMC_PAS_MEM_SETUP: u64 = 0x0200_0502;
pub const SCM_SMC_PAS_AUTH_AND_RESET: u64 = 0x0200_0505;
pub const SCM_SMC_PAS_IS_SUPPORTED: u64 = 0x0600_0507;
pub const SCM_ARGS_PAS_INIT_IMAGE: u64 = 0x82; // 2 args: VAL, RW
pub const SCM_ARGS_PAS_MEM_SETUP: u64 = 0x03;  // 3 args: VAL, VAL, VAL
pub const SCM_ARGS_PAS_AUTH_RESET: u64 = 0x01; // 1 arg:  VAL

pub const HANOIP_MODEM_REGION_PHYS_BASE: usize = 0x8B00_0000;
pub const HANOIP_MODEM_REGION_SIZE: usize = 0x0840_0000; // 132 MiB (`modem_region@8b000000`)
pub const HANOIP_WLAN_MSA_PHYS_BASE: usize = 0x9750_0000;
pub const HANOIP_WLAN_MSA_SIZE: usize = 0x0018_0000;     // 1.5 MiB (`wlan_msa_region@97500000`)

// QRTR v1 wire protocol (`net/qrtr/qrtr.c`)
pub const QRTR_PROTO_VER_1: u32 = 1;
pub const QRTR_PORT_CTRL: u32 = 0xFFFF_FFFE;
pub const QRTR_TYPE_DATA: u32 = 1;
pub const QRTR_TYPE_HELLO: u32 = 2;
pub const QRTR_TYPE_BYE: u32 = 3;
pub const QRTR_TYPE_NEW_SERVER: u32 = 4;
pub const QRTR_TYPE_DEL_SERVER: u32 = 5;
pub const QRTR_TYPE_DEL_CLIENT: u32 = 6;
pub const QRTR_TYPE_NEW_LOOKUP: u32 = 7;
pub const QRTR_TYPE_DEL_LOOKUP: u32 = 8;
pub const QRTR_TYPE_PING: u32 = 9;
pub const QRTR_TYPE_RESUME_TX: u32 = 10;

// QMI Services (`drivers/soc/qcom/icnss_qmi.h`, `service_locator`, `wlan_firmware_service_v01.h`)
pub const QMI_WLFW_SERVICE_ID: u32 = 0x0045;
pub const QMI_SERVREG_SERVICE_ID: u32 = 0x0042;
pub const QMI_FLAG_REQUEST: u8 = 0x00;
pub const QMI_FLAG_RESPONSE: u8 = 0x02;
pub const QMI_FLAG_INDICATION: u8 = 0x04;

pub const QMI_WLFW_IND_REGISTER_REQ_V01: u16 = 0x0020;
pub const QMI_WLFW_FW_READY_IND_V01: u16 = 0x0021;
pub const QMI_WLFW_WLAN_MODE_REQ_V01: u16 = 0x0022;
pub const QMI_WLFW_WLAN_CFG_REQ_V01: u16 = 0x0023;
pub const QMI_WLFW_CAP_REQ_V01: u16 = 0x0024;
pub const QMI_WLFW_BDF_DOWNLOAD_REQ_V01: u16 = 0x0025;
pub const QMI_WLFW_MSA_INFO_REQ_V01: u16 = 0x002D;
pub const QMI_WLFW_MSA_READY_REQ_V01: u16 = 0x002E;

pub const QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01: u16 = 0x0020;
pub const QMI_SERVREG_NOTIF_STATE_UPDATED_IND_V01: u16 = 0x0022;
pub const SERVREG_NOTIF_SERVICE_STATE_UP_V01: u32 = 0x1FFF_FFFF;

pub const QRTR_LOCAL_NODE_ID: u32 = 0;
pub const QRTR_MODEM_NODE_ID: u32 = 1;
pub const QRTR_WLFW_CLIENT_PORT: u32 = 0x4001;
pub const QRTR_SERVREG_CLIENT_PORT: u32 = 0x4002;

// GLINK native command opcodes (`drivers/rpmsg/qcom_glink_native.c`)
pub const GLINK_CMD_VERSION: u16 = 0;
pub const GLINK_CMD_VERSION_ACK: u16 = 1;
pub const GLINK_CMD_OPEN: u16 = 2;
pub const GLINK_CMD_CLOSE: u16 = 3;
pub const GLINK_CMD_OPEN_ACK: u16 = 4;
pub const GLINK_CMD_RX_INTENT: u16 = 5;
pub const GLINK_CMD_RX_DONE: u16 = 6;
pub const GLINK_CMD_RX_INTENT_REQ: u16 = 7;
pub const GLINK_CMD_RX_INTENT_REQ_ACK: u8 = 8;
pub const GLINK_CMD_TX_DATA: u16 = 9;
pub const GLINK_CMD_CLOSE_ACK: u16 = 11;
pub const GLINK_CMD_TX_DATA_CONT: u16 = 12;
pub const GLINK_CMD_READ_NOTIF: u16 = 13;
pub const GLINK_CMD_RX_DONE_W_REUSE: u16 = 14;
pub const GLINK_CMD_SIGNALS: u16 = 15;

pub const GLINK_PROTO_VERSION: u16 = 1;
pub const GLINK_DEFAULT_TX_FIFO_LEN: usize = 16 * 1024;
pub const GLINK_MAX_FRAME_BYTES: usize = 2048;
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
}

impl IpcError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegionUnmapped => "ENODEV: SMEM/APCS/TCSR region unmapped",
            Self::InvalidSmemHeader => "EPROTO: SMEM $TOC/$PRT header missing or corrupt",
            Self::PartitionNotFound => "ENOENT: SMEM APPS<->MODEM partition missing",
            Self::ItemNotFound => "ENOENT: SMEM item missing",
            Self::NoSpace => "ENOSPC: SMEM partition or GLINK TX ring full",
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

/// Hardware bus abstraction over SMEM `no-map` memory, TCSR hwspinlock, and APCS IPC doorbells.
/// Both silicon MMIO/shmem and deterministic host loopback fixtures run through this trait.
pub trait SmemHwBus {
    fn smem_len(&self) -> usize;
    fn read_u32(&self, offset: usize) -> Result<u32, IpcError>;
    fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), IpcError>;
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) -> Result<(), IpcError>;
    fn write_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), IpcError>;
    fn acquire_hwlock(&mut self) -> Result<(), IpcError>;
    fn release_hwlock(&mut self);
    fn ring_glink_doorbell(&mut self) -> Result<(), IpcError>;
    fn ring_smp2p_doorbell(&mut self) -> Result<(), IpcError>;
    fn dmb_read(&self);
    fn dmb_write(&self);
}

#[cfg(not(test))]
pub struct Sm7150SmemBus;

#[cfg(not(test))]
impl SmemHwBus for Sm7150SmemBus {
    fn smem_len(&self) -> usize {
        HANOIP_SMEM_PHYS_SIZE
    }

    fn read_u32(&self, offset: usize) -> Result<u32, IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(4).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset) as *const u32;
        // SAFETY: `SMEM_SHMEM_MAPPED` maps `0x8600_0000..0x8620_0000` under `NOMAP_SHMEM_VA_BASE`; bounds checked above.
        Ok(unsafe { core::ptr::read_volatile(ptr) }.to_le())
    }

    fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(4).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset) as *mut u32;
        // SAFETY: `SMEM_SHMEM_MAPPED` maps `0x8600_0000..0x8620_0000` under `NOMAP_SHMEM_VA_BASE`; bounds checked above.
        unsafe { core::ptr::write_volatile(ptr, val.to_le()) };
        Ok(())
    }

    fn read_bytes(&self, offset: usize, dst: &mut [u8]) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(dst.len()).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let base = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset;
        for (i, slot) in dst.iter_mut().enumerate() {
            // SAFETY: Bounds checked within mapped SMEM Normal-NC shmem region.
            *slot = unsafe { core::ptr::read_volatile((base + i) as *const u8) };
        }
        Ok(())
    }

    fn write_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(src.len()).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let base = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset;
        for (i, &b) in src.iter().enumerate() {
            // SAFETY: Bounds checked within mapped SMEM Normal-NC shmem region.
            unsafe { core::ptr::write_volatile((base + i) as *mut u8, b) };
        }
        Ok(())
    }

    fn acquire_hwlock(&mut self) -> Result<(), IpcError> {
        if !TCSR_MUTEX_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        let reg = (crate::mm::PHYS_DIRECT_MAP + HANOIP_TCSR_MUTEX_BASE + SMEM_HWLOCK_OFFSET) as *mut u32;
        const APPS_LOCK_ID: u32 = 1;
        for _ in 0..4096 {
            // SAFETY: `TCSR_MUTEX_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x01F4_0000..0x01F4_4000`.
            unsafe {
                core::ptr::write_volatile(reg, APPS_LOCK_ID);
                if core::ptr::read_volatile(reg) == APPS_LOCK_ID {
                    self.dmb_read();
                    return Ok(());
                }
            }
        }
        Err(IpcError::HwLockBusy)
    }

    fn release_hwlock(&mut self) {
        if !TCSR_MUTEX_MAPPED.load(Ordering::Acquire) {
            return;
        }
        self.dmb_write();
        let reg = (crate::mm::PHYS_DIRECT_MAP + HANOIP_TCSR_MUTEX_BASE + SMEM_HWLOCK_OFFSET) as *mut u32;
        // SAFETY: `TCSR_MUTEX_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x01F4_3000`.
        unsafe { core::ptr::write_volatile(reg, 0) };
    }

    fn ring_glink_doorbell(&mut self) -> Result<(), IpcError> {
        ring_apcs_doorbell_bit(APCS_GLINK_MODEM_BIT)
    }

    fn ring_smp2p_doorbell(&mut self) -> Result<(), IpcError> {
        ring_apcs_doorbell_bit(APCS_SMP2P_MODEM_BIT)
    }

    fn dmb_read(&self) {
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Architectural read barrier ordering SMEM FIFO head read before payload copy.
        unsafe { core::arch::asm!("dmb ishld", options(nostack, preserves_flags)) };
        #[cfg(not(target_arch = "aarch64"))]
        core::sync::atomic::fence(Ordering::Acquire);
    }

    fn dmb_write(&self) {
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Architectural write barrier ordering payload store before SMEM FIFO head update.
        unsafe { core::arch::asm!("dmb ishst", options(nostack, preserves_flags)) };
        #[cfg(not(target_arch = "aarch64"))]
        core::sync::atomic::fence(Ordering::Release);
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

/// Parses SMEM master Table of Contents (`smem_ptable` at last 4 KB of SMEM region).
/// Layout (`drivers/soc/qcom/smem.c`): `u32 magic ("$TOC"), version, num_entries, reserved[5]`,
/// followed by 48-byte `smem_ptable_entry` records (`offset, size, flags, host0, host1, cacheline, reserved[7]`).
pub fn parse_smem_toc(toc_page: &[u8]) -> Result<SmemTocSummary, IpcError> {
    if toc_page.len() < 32 {
        return Err(IpcError::InvalidFrame);
    }
    if le32(toc_page, 0) != SMEM_TOC_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let num_entries = le32(toc_page, 8).min(64);
    let mut out = SmemTocSummary::empty();
    out.valid = true;
    out.num_entries = num_entries;

    for i in 0..num_entries as usize {
        let off = 32 + i * SMEM_PTABLE_ENTRY_STRIDE;
        if off + SMEM_PTABLE_ENTRY_STRIDE > toc_page.len() {
            break;
        }
        let p_offset = le32(toc_page, off);
        let p_size = le32(toc_page, off + 4);
        let host0 = le16(toc_page, off + 12);
        let host1 = le16(toc_page, off + 14);
        if (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
            || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS)
        {
            let end = p_offset.checked_add(p_size).unwrap_or(u32::MAX);
            out.modem_partition_found =
                p_offset > 0 && p_size >= SMEM_PART_HDR_SIZE as u32 && (end as usize) <= HANOIP_SMEM_PHYS_SIZE;
            if out.modem_partition_found {
                out.modem_part_offset = p_offset;
                out.modem_part_size = p_size;
            }
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemGlobalHeaderStatus {
    pub initialized: bool,
    pub free_offset: u32,
    pub available: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemItemSpan {
    pub offset: usize,
    pub size: usize,
    pub cached: bool,
}

pub fn probe_smem_global_status<B: SmemHwBus>(bus: &B) -> Result<SmemGlobalHeaderStatus, IpcError> {
    if bus.smem_len() < SMEM_GLOBAL_TOC_OFF {
        return Err(IpcError::InvalidSmemHeader);
    }
    let init = bus.read_u32(SMEM_GLOBAL_HDR_INITIALIZED_OFF)?;
    let free_offset = bus.read_u32(SMEM_GLOBAL_HDR_FREE_OFF)?;
    let available = bus.read_u32(SMEM_GLOBAL_HDR_AVAIL_OFF)?;
    Ok(SmemGlobalHeaderStatus {
        initialized: init == 1,
        free_offset,
        available,
    })
}

pub fn probe_smem_toc_via_bus<B: SmemHwBus>(bus: &B) -> Result<SmemTocSummary, IpcError> {
    if bus.smem_len() < 0x1000 {
        return Err(IpcError::InvalidFrame);
    }
    let mut page = [0u8; 4096];
    bus.read_bytes(bus.smem_len() - 0x1000, &mut page)?;
    parse_smem_toc(&page)
}

pub fn find_global_smem_item<B: SmemHwBus>(bus: &B, item_id: u16) -> Result<SmemItemSpan, IpcError> {
    if (item_id as usize) >= SMEM_GLOBAL_ITEM_COUNT {
        return Err(IpcError::ItemNotFound);
    }
    let off = SMEM_GLOBAL_TOC_OFF + (item_id as usize) * 16;
    let allocated = bus.read_u32(off)?;
    if allocated != 1 {
        return Err(IpcError::ItemNotFound);
    }
    let item_off = bus.read_u32(off + 4)? as usize;
    let item_size = bus.read_u32(off + 8)? as usize;
    if item_size == 0 || item_off.checked_add(item_size).map_or(true, |end| end > bus.smem_len()) {
        return Err(IpcError::InvalidSmemHeader);
    }
    Ok(SmemItemSpan {
        offset: item_off,
        size: item_size,
        cached: false,
    })
}

fn validate_partition_header<B: SmemHwBus>(bus: &B, part_off: usize, part_size: usize) -> Result<(u32, u32), IpcError> {
    if part_size < SMEM_PART_HDR_SIZE || part_off.checked_add(part_size).map_or(true, |e| e > bus.smem_len()) {
        return Err(IpcError::PartitionNotFound);
    }
    let mut hdr = [0u8; SMEM_PART_HDR_SIZE];
    bus.read_bytes(part_off, &mut hdr)?;
    if le32(&hdr, 0) != SMEM_PART_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let host0 = le16(&hdr, 4);
    let host1 = le16(&hdr, 6);
    let valid_pair = (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
        || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS);
    if !valid_pair {
        return Err(IpcError::PartitionNotFound);
    }
    let size_field = le32(&hdr, 8) as usize;
    let free_uncached = le32(&hdr, 12);
    let free_cached = le32(&hdr, 16);
    if size_field > part_size
        || (free_uncached as usize) < SMEM_PART_HDR_SIZE
        || (free_uncached as usize) > free_cached as usize
        || (free_cached as usize) > part_size
    {
        return Err(IpcError::InvalidSmemHeader);
    }
    Ok((free_uncached, free_cached))
}

/// Scans an SMEM private partition (`APPS<->MODEM`) for `item_id` across uncached and cached zones.
pub fn find_private_smem_item<B: SmemHwBus>(
    bus: &B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
) -> Result<SmemItemSpan, IpcError> {
    let (free_uncached, free_cached) = validate_partition_header(bus, part_off, part_size)?;
    // 1. Scan uncached allocations growing upward from offset 32.
    let mut cur = SMEM_PART_HDR_SIZE;
    let limit = free_uncached as usize;
    for _ in 0..512 {
        if cur + SMEM_PRIV_ENTRY_HDR_SIZE > limit {
            break;
        }
        let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
        bus.read_bytes(part_off + cur, &mut ehdr)?;
        if le16(&ehdr, 0) != SMEM_PRIVATE_CANARY {
            return Err(IpcError::InvalidSmemHeader);
        }
        let item = le16(&ehdr, 2);
        let size = le32(&ehdr, 4) as usize;
        let padding_data = le16(&ehdr, 8) as usize;
        let padding_hdr = le16(&ehdr, 10) as usize;
        let data_off = cur
            .checked_add(SMEM_PRIV_ENTRY_HDR_SIZE)
            .and_then(|x| x.checked_add(padding_hdr))
            .ok_or(IpcError::InvalidSmemHeader)?;
        let next = data_off.checked_add(size).ok_or(IpcError::InvalidSmemHeader)?;
        if next > limit {
            return Err(IpcError::InvalidSmemHeader);
        }
        if item == item_id {
            let payload_len = size.saturating_sub(padding_data);
            return Ok(SmemItemSpan {
                offset: part_off + data_off,
                size: payload_len,
                cached: false,
            });
        }
        cur = next;
    }

    // 2. Scan cached allocations growing downward from `part_size` toward `free_cached`.
    let cached_floor = free_cached as usize;
    if cached_floor < part_size {
        let mut cpos = part_size;
        for _ in 0..512 {
            if cpos < cached_floor + SMEM_PRIV_ENTRY_HDR_SIZE {
                break;
            }
            let ehdr_off = cpos - SMEM_PRIV_ENTRY_HDR_SIZE;
            let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
            bus.read_bytes(part_off + ehdr_off, &mut ehdr)?;
            if le16(&ehdr, 0) != SMEM_PRIVATE_CANARY {
                break;
            }
            let item = le16(&ehdr, 2);
            let size = le32(&ehdr, 4) as usize;
            let padding_data = le16(&ehdr, 8) as usize;
            let entry_bottom = ehdr_off.checked_sub(size).ok_or(IpcError::InvalidSmemHeader)?;
            if entry_bottom < cached_floor {
                break;
            }
            if item == item_id {
                return Ok(SmemItemSpan {
                    offset: part_off + entry_bottom,
                    size: size.saturating_sub(padding_data),
                    cached: true,
                });
            }
            cpos = entry_bottom;
        }
    }

    Err(IpcError::ItemNotFound)
}

/// Allocates an uncached SMEM item in the `APPS<->MODEM` partition under TCSR hardware mutex.
/// Returns existing span unchanged if already allocated (matches `qcom_smem_alloc` idempotency).
pub fn alloc_private_smem_item<B: SmemHwBus>(
    bus: &mut B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
    byte_len: usize,
) -> Result<SmemItemSpan, IpcError> {
    if byte_len == 0 || byte_len > part_size {
        return Err(IpcError::InvalidFrame);
    }
    bus.acquire_hwlock()?;
    let res = alloc_private_smem_item_locked(bus, part_off, part_size, item_id, byte_len);
    bus.release_hwlock();
    res
}

fn alloc_private_smem_item_locked<B: SmemHwBus>(
    bus: &mut B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
    byte_len: usize,
) -> Result<SmemItemSpan, IpcError> {
    match find_private_smem_item(bus, part_off, part_size, item_id) {
        Ok(existing) => return Ok(existing),
        Err(IpcError::ItemNotFound) => {}
        Err(e) => return Err(e),
    }

    let (free_uncached, free_cached) = validate_partition_header(bus, part_off, part_size)?;
    let aligned = align8(byte_len);
    let pad_data = (aligned - byte_len) as u16;
    let total = SMEM_PRIV_ENTRY_HDR_SIZE + aligned;
    let cur = free_uncached as usize;
    if cur + total > free_cached as usize {
        return Err(IpcError::NoSpace);
    }

    let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
    ehdr[0..2].copy_from_slice(&SMEM_PRIVATE_CANARY.to_le_bytes());
    ehdr[2..4].copy_from_slice(&item_id.to_le_bytes());
    ehdr[4..8].copy_from_slice(&(aligned as u32).to_le_bytes());
    ehdr[8..10].copy_from_slice(&pad_data.to_le_bytes());
    ehdr[10..12].copy_from_slice(&0u16.to_le_bytes());
    ehdr[12..16].copy_from_slice(&0u32.to_le_bytes());
    bus.write_bytes(part_off + cur, &ehdr)?;

    let zeros = [0u8; 64];
    let mut rem = aligned;
    let mut zoff = part_off + cur + SMEM_PRIV_ENTRY_HDR_SIZE;
    while rem > 0 {
        let chunk = rem.min(zeros.len());
        bus.write_bytes(zoff, &zeros[..chunk])?;
        zoff += chunk;
        rem -= chunk;
    }

    bus.dmb_write();
    bus.write_u32(part_off + 12, (cur + total) as u32)?;
    bus.dmb_write();

    Ok(SmemItemSpan {
        offset: part_off + cur + SMEM_PRIV_ENTRY_HDR_SIZE,
        size: byte_len,
        cached: false,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Smp2pSummary {
    pub valid: bool,
    pub valid_entries: u16,
    pub slave_state: u32,
    pub wlan_state: u32,
}

impl Smp2pSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            valid_entries: 0,
            slave_state: 0,
            wlan_state: 0,
        }
    }

    pub const fn is_slave_fatal(&self) -> bool {
        self.valid && (self.slave_state & 0x1) != 0
    }

    pub const fn is_slave_ready(&self) -> bool {
        self.valid && (self.slave_state & 0x6) != 0
    }

    pub const fn is_wlan_fatal(&self) -> bool {
        self.valid && (self.wlan_state & 0x1) != 0
    }
}

pub fn parse_smp2p_item<B: SmemHwBus>(bus: &B, span: SmemItemSpan) -> Result<Smp2pSummary, IpcError> {
    if span.size < 20 {
        return Err(IpcError::InvalidFrame);
    }
    let mut hdr = [0u8; 20];
    bus.read_bytes(span.offset, &mut hdr)?;
    if le32(&hdr, 0) != SMP2P_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let total_entries = le16(&hdr, 12).min(16);
    let valid_entries = le16(&hdr, 14).min(total_entries);
    let mut out = Smp2pSummary {
        valid: true,
        valid_entries,
        slave_state: 0,
        wlan_state: 0,
    };

    for i in 0..valid_entries as usize {
        let eoff = 20 + i * 20;
        if eoff + 20 > span.size {
            break;
        }
        let mut entry = [0u8; 20];
        bus.read_bytes(span.offset + eoff, &mut entry)?;
        let val = le32(&entry, 16);
        let name = &entry[0..16];
        if name.starts_with(b"slave-kernel\0") {
            out.slave_state = val;
        } else if name.starts_with(b"wlan\0") {
            out.wlan_state = val;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemRuntimeState {
    Unprobed,
    SmemUnavailable,
    ModemOffline,
    ModemOnline,
    ModemCrashed(u32),
}

impl ModemRuntimeState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::SmemUnavailable => "SMEM UNAVAILABLE",
            Self::ModemOffline => "MODEM OFFLINE",
            Self::ModemOnline => "MODEM ONLINE",
            Self::ModemCrashed(_) => "MODEM CRASHED",
        }
    }
}

/// Inspects SMEM global header, `$TOC`, `APPS<->MODEM` partition, SMP2P (`0x1AC`), and GLINK items (`478..480`)
/// to determine whether ABL/earlier stage already booted the modem DSP or whether HLOS PIL boot is required.
pub fn detect_modem_runtime_state<B: SmemHwBus>(
    bus: &B,
) -> (ModemRuntimeState, SmemTocSummary, Smp2pSummary) {
    let global = match probe_smem_global_status(bus) {
        Ok(g) => g,
        Err(_) => return (ModemRuntimeState::SmemUnavailable, SmemTocSummary::empty(), Smp2pSummary::empty()),
    };
    let toc = match probe_smem_toc_via_bus(bus) {
        Ok(t) => t,
        Err(_) => return (ModemRuntimeState::SmemUnavailable, SmemTocSummary::empty(), Smp2pSummary::empty()),
    };
    if !global.initialized || !toc.modem_partition_found {
        return (ModemRuntimeState::SmemUnavailable, toc, Smp2pSummary::empty());
    }

    let part_off = toc.modem_part_offset as usize;
    let part_size = toc.modem_part_size as usize;

    let smp2p = match find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_SMP2P_MODEM_TO_APPS)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_SMP2P_MODEM_TO_APPS))
        .and_then(|span| parse_smp2p_item(bus, span))
    {
        Ok(s) => s,
        Err(_) => Smp2pSummary::empty(),
    };

    if smp2p.is_slave_fatal() {
        return (ModemRuntimeState::ModemCrashed(smp2p.slave_state), toc, smp2p);
    }

    let rx_fifo = find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_RX_FIFO)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_GLINK_RX_FIFO));
    let glink_desc = find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_XPRT_DESC)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_GLINK_XPRT_DESC));

    if smp2p.is_slave_ready() {
        return (ModemRuntimeState::ModemOnline, toc, smp2p);
    }
    if let (Ok(desc), Ok(rx)) = (glink_desc, rx_fifo) {
        if desc.size >= 16 && rx.size > 0 {
            let rx_head = bus.read_u32(desc.offset + 12).unwrap_or(0) as usize;
            if rx_head > 0 && rx_head < rx.size {
                return (ModemRuntimeState::ModemOnline, toc, smp2p);
            }
        }
    }

    (ModemRuntimeState::ModemOffline, toc, smp2p)
}

/// Circular SMEM RX/TX descriptor & FIFO pipe pair (`drivers/rpmsg/qcom_glink_smem.c`).
/// SMEM item 478 stores `[tx_tail, tx_head, rx_tail, rx_head]` as 4 little-endian `u32` words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlinkSmemPipePair {
    pub part_off: usize,
    pub part_size: usize,
    pub desc_off: usize,
    pub tx_fifo_off: usize,
    pub tx_fifo_len: usize,
    pub rx_fifo_off: Option<usize>,
    pub rx_fifo_len: usize,
}

impl GlinkSmemPipePair {
    pub fn attach_or_alloc<B: SmemHwBus>(
        bus: &mut B,
        part_off: usize,
        part_size: usize,
        tx_fifo_len: usize,
    ) -> Result<Self, IpcError> {
        let desc = alloc_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_XPRT_DESC, 16)?;
        if desc.size < 16 {
            return Err(IpcError::InvalidSmemHeader);
        }
        let tx = alloc_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_TX_FIFO, tx_fifo_len)?;
        let (rx_fifo_off, rx_fifo_len) =
            match find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_RX_FIFO) {
                Ok(span) if span.size >= 64 => (Some(span.offset), span.size),
                _ => (None, 0),
            };
        Ok(Self {
            part_off,
            part_size,
            desc_off: desc.offset,
            tx_fifo_off: tx.offset,
            tx_fifo_len: tx.size,
            rx_fifo_off,
            rx_fifo_len,
        })
    }

    pub fn resolve_rx_fifo<B: SmemHwBus>(&mut self, bus: &B) -> Result<usize, IpcError> {
        if let Some(_) = self.rx_fifo_off {
            return Ok(self.rx_fifo_len);
        }
        let span = find_private_smem_item(bus, self.part_off, self.part_size, SMEM_ITEM_GLINK_RX_FIFO)?;
        if span.size < 64 {
            return Err(IpcError::InvalidSmemHeader);
        }
        self.rx_fifo_off = Some(span.offset);
        self.rx_fifo_len = span.size;
        Ok(span.size)
    }

    pub fn tx_avail<B: SmemHwBus>(&self, bus: &B) -> Result<usize, IpcError> {
        let tail = bus.read_u32(self.desc_off)? as usize;
        let head = bus.read_u32(self.desc_off + 4)? as usize;
        bus.dmb_read();
        if tail >= self.tx_fifo_len || head >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let used = if head >= tail {
            head - tail
        } else {
            self.tx_fifo_len - tail + head
        };
        Ok(self.tx_fifo_len.saturating_sub(1).saturating_sub(used))
    }

    pub fn tx_write<B: SmemHwBus>(&mut self, bus: &mut B, data: &[u8]) -> Result<(), IpcError> {
        let aligned = align8(data.len());
        if aligned == 0 || aligned >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        if self.tx_avail(bus)? < aligned {
            return Err(IpcError::NoSpace);
        }
        let head = bus.read_u32(self.desc_off + 4)? as usize;
        if head >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let first = data.len().min(self.tx_fifo_len - head);
        bus.write_bytes(self.tx_fifo_off + head, &data[..first])?;
        if first < data.len() {
            bus.write_bytes(self.tx_fifo_off, &data[first..])?;
        }
        let pad = aligned - data.len();
        if pad > 0 {
            let zeros = [0u8; 8];
            let pad_pos = (head + data.len()) % self.tx_fifo_len;
            let pfirst = pad.min(self.tx_fifo_len - pad_pos);
            bus.write_bytes(self.tx_fifo_off + pad_pos, &zeros[..pfirst])?;
            if pfirst < pad {
                bus.write_bytes(self.tx_fifo_off, &zeros[..pad - pfirst])?;
            }
        }
        let new_head = (head + aligned) % self.tx_fifo_len;
        bus.dmb_write();
        bus.write_u32(self.desc_off + 4, new_head as u32)?;
        bus.dmb_write();
        bus.ring_glink_doorbell()
    }

    pub fn rx_avail<B: SmemHwBus>(&mut self, bus: &B) -> Result<usize, IpcError> {
        let len = match self.resolve_rx_fifo(bus) {
            Ok(l) => l,
            Err(IpcError::ItemNotFound) => return Ok(0),
            Err(e) => return Err(e),
        };
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= len || head >= len {
            return Err(IpcError::InvalidFrame);
        }
        if head >= tail {
            Ok(head - tail)
        } else {
            Ok(len - tail + head)
        }
    }

    pub fn rx_peek<B: SmemHwBus>(&self, bus: &B, offset: usize, dst: &mut [u8]) -> Result<(), IpcError> {
        let rx_base = self.rx_fifo_off.ok_or(IpcError::ItemNotFound)?;
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= self.rx_fifo_len || head >= self.rx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let avail = if head >= tail {
            head - tail
        } else {
            self.rx_fifo_len - tail + head
        };
        if offset.checked_add(dst.len()).map_or(true, |need| need > avail) {
            return Err(IpcError::WouldBlock);
        }
        let start = (tail + offset) % self.rx_fifo_len;
        let first = dst.len().min(self.rx_fifo_len - start);
        bus.read_bytes(rx_base + start, &mut dst[..first])?;
        if first < dst.len() {
            bus.read_bytes(rx_base, &mut dst[first..])?;
        }
        Ok(())
    }

    pub fn rx_advance<B: SmemHwBus>(&mut self, bus: &mut B, count: usize) -> Result<(), IpcError> {
        let _rx_base = self.rx_fifo_off.ok_or(IpcError::ItemNotFound)?;
        let aligned = align8(count);
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= self.rx_fifo_len || head >= self.rx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let avail = if head >= tail {
            head - tail
        } else {
            self.rx_fifo_len - tail + head
        };
        if aligned > avail {
            return Err(IpcError::InvalidFrame);
        }
        let new_tail = (tail + aligned) % self.rx_fifo_len;
        bus.dmb_write();
        bus.write_u32(self.desc_off + 8, new_tail as u32)?;
        bus.dmb_write();
        let _ = bus.ring_glink_doorbell();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlinkIntent {
    pub active: bool,
    pub id: u32,
    pub size: u32,
}

impl GlinkIntent {
    pub const fn empty() -> Self {
        Self {
            active: false,
            id: 0,
            size: 0,
        }
    }
}

/// GLINK native protocol client managing `"IPCRTR"` control & QRTR data channel over SMEM pipes.
#[derive(Debug, Clone)]
pub struct GlinkNativeClient {
    pub version_negotiated: bool,
    pub version_sent: bool,
    pub local_open: bool,
    pub local_open_ack: bool,
    pub remote_open: bool,
    pub remote_closed: bool,
    pub lcid: u16,
    pub rcid: u16,
    pub intents_advertised: bool,
    pub remote_intents: [GlinkIntent; 16],
    pub local_intents: [GlinkIntent; GLINK_RX_INTENT_COUNT],
    pub rx_assembly: [u8; GLINK_MAX_FRAME_BYTES],
    pub rx_assembly_len: usize,
    pub rx_assembly_expected: usize,
    pub rx_active_iid: u32,
    pub tx_frames: u32,
    pub rx_frames: u32,
}

impl GlinkNativeClient {
    pub const fn new() -> Self {
        Self {
            version_negotiated: false,
            version_sent: false,
            local_open: false,
            local_open_ack: false,
            remote_open: false,
            remote_closed: false,
            lcid: 1,
            rcid: 0,
            intents_advertised: false,
            remote_intents: [GlinkIntent::empty(); 16],
            local_intents: [GlinkIntent::empty(); GLINK_RX_INTENT_COUNT],
            rx_assembly: [0u8; GLINK_MAX_FRAME_BYTES],
            rx_assembly_len: 0,
            rx_assembly_expected: 0,
            rx_active_iid: 0,
            tx_frames: 0,
            rx_frames: 0,
        }
    }

    pub const fn is_channel_open(&self) -> bool {
        self.version_negotiated && self.local_open_ack && self.remote_open && !self.remote_closed
    }

    pub fn send_version<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        let mut msg = [0u8; 8];
        msg[0..2].copy_from_slice(&GLINK_CMD_VERSION.to_le_bytes());
        msg[2..4].copy_from_slice(&GLINK_PROTO_VERSION.to_le_bytes());
        msg[4..8].copy_from_slice(&0u32.to_le_bytes());
        pipe.tx_write(bus, &msg)?;
        self.version_sent = true;
        Ok(())
    }

    pub fn open_ipcrtr<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        let name = b"IPCRTR\0";
        let mut msg = [0u8; 16];
        msg[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&(name.len() as u32).to_le_bytes());
        msg[8..8 + name.len()].copy_from_slice(name);
        pipe.tx_write(bus, &msg)?;
        self.local_open = true;
        self.remote_closed = false;
        Ok(())
    }

    pub fn advertise_rx_intents<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        let mut buf = [0u8; 8 + GLINK_RX_INTENT_COUNT * 8];
        buf[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        buf[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        buf[4..8].copy_from_slice(&(GLINK_RX_INTENT_COUNT as u32).to_le_bytes());
        for (i, slot) in self.local_intents.iter_mut().enumerate() {
            let iid = (i + 1) as u32;
            *slot = GlinkIntent {
                active: true,
                id: iid,
                size: GLINK_MAX_FRAME_BYTES as u32,
            };
            let off = 8 + i * 8;
            buf[off..off + 4].copy_from_slice(&(GLINK_MAX_FRAME_BYTES as u32).to_le_bytes());
            buf[off + 4..off + 8].copy_from_slice(&iid.to_le_bytes());
        }
        pipe.tx_write(bus, &buf)?;
        self.intents_advertised = true;
        Ok(())
    }

    pub fn step_handshake<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        if !self.version_sent {
            self.send_version(bus, pipe)?;
        }
        if self.version_negotiated && !self.local_open {
            self.open_ipcrtr(bus, pipe)?;
        }
        if self.is_channel_open() && !self.intents_advertised {
            self.advertise_rx_intents(bus, pipe)?;
        }
        Ok(())
    }

    fn take_remote_intent(&mut self, needed: usize) -> Option<u32> {
        for slot in self.remote_intents.iter_mut() {
            if slot.active && (slot.size as usize) >= needed {
                slot.active = false;
                return Some(slot.id);
            }
        }
        None
    }

    /// Sends a single complete payload over `"IPCRTR"` using a remote TX intent (`GLINK_CMD_TX_DATA`).
    pub fn send_data<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        payload: &[u8],
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        if payload.is_empty() || payload.len() > GLINK_MAX_FRAME_BYTES {
            return Err(IpcError::InvalidFrame);
        }
        let riid = self.take_remote_intent(payload.len()).ok_or(IpcError::WouldBlock)?;
        let mut frame = [0u8; 16 + GLINK_MAX_FRAME_BYTES];
        frame[0..2].copy_from_slice(&GLINK_CMD_TX_DATA.to_le_bytes());
        frame[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        frame[4..8].copy_from_slice(&riid.to_le_bytes());
        frame[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        frame[12..16].copy_from_slice(&0u32.to_le_bytes()); // left_size = 0
        frame[16..16 + payload.len()].copy_from_slice(payload);
        pipe.tx_write(bus, &frame[..16 + payload.len()])?;
        self.tx_frames = self.tx_frames.wrapping_add(1);
        Ok(())
    }

    /// Polls up to `max_frames` incoming GLINK packets, advancing RX ring and delivering complete
    /// `"IPCRTR"` data payloads to `on_payload`. Sends `VERSION_ACK`, `OPEN_ACK`, `CLOSE_ACK`, and `RX_DONE`.
    pub fn poll_rx<B, F>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        max_frames: usize,
        mut on_payload: F,
    ) -> Result<usize, IpcError>
    where
        B: SmemHwBus,
        F: FnMut(&[u8]),
    {
        let mut processed = 0usize;
        for _ in 0..max_frames {
            let avail = pipe.rx_avail(bus)?;
            if avail < 8 {
                break;
            }
            let mut hdr = [0u8; 8];
            pipe.rx_peek(bus, 0, &mut hdr)?;
            let cmd = le16(&hdr, 0);
            let param1 = le16(&hdr, 2);
            let param2 = le32(&hdr, 4);

            match cmd {
                GLINK_CMD_VERSION => {
                    pipe.rx_advance(bus, 8)?;
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_VERSION_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.min(GLINK_PROTO_VERSION).to_le_bytes());
                    ack[4..8].copy_from_slice(&0u32.to_le_bytes());
                    pipe.tx_write(bus, &ack)?;
                    self.version_negotiated = true;
                }
                GLINK_CMD_VERSION_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    if param1 >= 1 {
                        self.version_negotiated = true;
                    }
                }
                GLINK_CMD_OPEN => {
                    let name_len = param2 as usize;
                    if name_len == 0 || name_len > 64 {
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 8 + align8(name_len);
                    if avail < frame_len {
                        break;
                    }
                    let mut name_buf = [0u8; 64];
                    pipe.rx_peek(bus, 8, &mut name_buf[..name_len])?;
                    pipe.rx_advance(bus, frame_len)?;
                    let is_ipcrtr = name_buf[..name_len].starts_with(b"IPCRTR");
                    if is_ipcrtr {
                        self.rcid = param1;
                        self.remote_open = true;
                        self.remote_closed = false;
                        let mut ack = [0u8; 8];
                        ack[0..2].copy_from_slice(&GLINK_CMD_OPEN_ACK.to_le_bytes());
                        ack[2..4].copy_from_slice(&self.rcid.to_le_bytes());
                        pipe.tx_write(bus, &ack)?;
                    }
                }
                GLINK_CMD_OPEN_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    if param1 == self.lcid {
                        self.local_open_ack = true;
                    }
                }
                GLINK_CMD_CLOSE => {
                    pipe.rx_advance(bus, 8)?;
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_CLOSE_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.to_le_bytes());
                    let _ = pipe.tx_write(bus, &ack);
                    if param1 == self.rcid {
                        self.remote_open = false;
                        self.remote_closed = true;
                        return Err(IpcError::ChannelClosed);
                    }
                }
                GLINK_CMD_CLOSE_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    self.local_open = false;
                    self.local_open_ack = false;
                }
                GLINK_CMD_RX_INTENT => {
                    let count = (param2 as usize).min(16);
                    let frame_len = 8 + count * 8;
                    if avail < frame_len {
                        break;
                    }
                    let mut entries = [0u8; 16 * 8];
                    pipe.rx_peek(bus, 8, &mut entries[..count * 8])?;
                    pipe.rx_advance(bus, frame_len)?;
                    for i in 0..count {
                        let size = le32(&entries, i * 8);
                        let iid = le32(&entries, i * 8 + 4);
                        if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                            *slot = GlinkIntent { active: true, id: iid, size };
                        }
                    }
                }
                GLINK_CMD_RX_DONE | GLINK_CMD_RX_DONE_W_REUSE => {
                    pipe.rx_advance(bus, 8)?;
                    if cmd == GLINK_CMD_RX_DONE_W_REUSE {
                        if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                            *slot = GlinkIntent {
                                active: true,
                                id: param2,
                                size: GLINK_MAX_FRAME_BYTES as u32,
                            };
                        }
                    }
                }
                GLINK_CMD_RX_INTENT_REQ => {
                    pipe.rx_advance(bus, 8)?;
                    let _ = self.advertise_rx_intents(bus, pipe);
                }
                GLINK_CMD_TX_DATA | GLINK_CMD_TX_DATA_CONT => {
                    if avail < 16 {
                        break;
                    }
                    let mut dhdr = [0u8; 8];
                    pipe.rx_peek(bus, 8, &mut dhdr)?;
                    let chunk_size = le32(&dhdr, 0) as usize;
                    let left_size = le32(&dhdr, 4) as usize;
                    if chunk_size > GLINK_MAX_FRAME_BYTES {
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 16 + align8(chunk_size);
                    if avail < frame_len {
                        break;
                    }
                    if cmd == GLINK_CMD_TX_DATA {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = chunk_size + left_size;
                        self.rx_active_iid = param2;
                    }
                    if self.rx_assembly_len + chunk_size > self.rx_assembly.len() {
                        self.rx_assembly_len = 0;
                        return Err(IpcError::InvalidFrame);
                    }
                    pipe.rx_peek(
                        bus,
                        16,
                        &mut self.rx_assembly[self.rx_assembly_len..self.rx_assembly_len + chunk_size],
                    )?;
                    pipe.rx_advance(bus, frame_len)?;
                    self.rx_assembly_len += chunk_size;
                    if left_size == 0 {
                        let done_len = self.rx_assembly_len;
                        let iid = self.rx_active_iid;
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        self.rx_frames = self.rx_frames.wrapping_add(1);
                        on_payload(&self.rx_assembly[..done_len]);
                        let mut done = [0u8; 8];
                        done[0..2].copy_from_slice(&GLINK_CMD_RX_DONE_W_REUSE.to_le_bytes());
                        done[2..4].copy_from_slice(&self.lcid.to_le_bytes());
                        done[4..8].copy_from_slice(&iid.to_le_bytes());
                        let _ = pipe.tx_write(bus, &done);
                    }
                }
                GLINK_CMD_READ_NOTIF => {
                    pipe.rx_advance(bus, 8)?;
                }
                GLINK_CMD_SIGNALS => {
                    if avail < 12 {
                        break;
                    }
                    pipe.rx_advance(bus, 12)?;
                }
                _ => {
                    pipe.rx_advance(bus, 8)?;
                    return Err(IpcError::InvalidFrame);
                }
            }
            processed += 1;
        }
        Ok(processed)
    }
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

/// Encodes a 16-byte GLINK header/payload helper (compat export).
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
        if pkt.len() < 32 + 4 {
            return Err(IpcError::QmiDecodeFailed);
        }
        let body = &pkt[32..];
        let cmd = le32(body, 0);
        if cmd == QRTR_TYPE_NEW_SERVER {
            if body.len() < 20 {
                return Err(IpcError::QmiDecodeFailed);
            }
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
        } else if cmd == QRTR_TYPE_DEL_SERVER {
            if body.len() < 20 {
                return Err(IpcError::QmiDecodeFailed);
            }
            let svc = le32(body, 4);
            if svc == QMI_WLFW_SERVICE_ID {
                self.wlfw_endpoint.online = false;
                self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
            }
        } else if cmd == QRTR_TYPE_BYE {
            self.wlfw_endpoint.online = false;
            self.servreg_wlan_pd_up = false;
            self.glink_ipcrtr_open = false;
            self.stage = ModemWlanStage::SmemTocValidModemOffline;
            return Err(IpcError::SsrRestart);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiHeader {
    pub ctl_flags: u8,
    pub txn_id: u16,
    pub msg_id: u16,
    pub msg_len: u16,
}

impl QmiHeader {
    pub const SIZE: usize = 7;

    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        if out.len() < Self::SIZE {
            return None;
        }
        out[0] = self.ctl_flags;
        out[1..3].copy_from_slice(&self.txn_id.to_le_bytes());
        out[3..5].copy_from_slice(&self.msg_id.to_le_bytes());
        out[5..7].copy_from_slice(&self.msg_len.to_le_bytes());
        Some(Self::SIZE)
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() < Self::SIZE {
            return None;
        }
        let msg_len = le16(raw, 5);
        if Self::SIZE + (msg_len as usize) > raw.len() {
            return None;
        }
        Some(Self {
            ctl_flags: raw[0],
            txn_id: le16(raw, 1),
            msg_id: le16(raw, 3),
            msg_len,
        })
    }
}

pub struct QmiTlvWriter {
    pub buf: [u8; 512],
    pub len: usize,
}

impl QmiTlvWriter {
    pub const fn new() -> Self {
        Self {
            buf: [0u8; 512],
            len: QmiHeader::SIZE,
        }
    }

    pub fn push_tlv(&mut self, tlv_type: u8, val: &[u8]) -> Result<(), IpcError> {
        let need = 3 + val.len();
        if self.len + need > self.buf.len() || val.len() > u16::MAX as usize {
            return Err(IpcError::InvalidFrame);
        }
        self.buf[self.len] = tlv_type;
        self.buf[self.len + 1..self.len + 3].copy_from_slice(&(val.len() as u16).to_le_bytes());
        self.buf[self.len + 3..self.len + 3 + val.len()].copy_from_slice(val);
        self.len += need;
        Ok(())
    }

    pub fn push_u8(&mut self, tlv_type: u8, val: u8) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &[val])
    }

    pub fn push_u32(&mut self, tlv_type: u8, val: u32) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &val.to_le_bytes())
    }

    pub fn push_u64(&mut self, tlv_type: u8, val: u64) -> Result<(), IpcError> {
        self.push_tlv(tlv_type, &val.to_le_bytes())
    }

    pub fn finish(&mut self, ctl_flags: u8, txn_id: u16, msg_id: u16) -> &[u8] {
        let body_len = (self.len - QmiHeader::SIZE) as u16;
        let hdr = QmiHeader {
            ctl_flags,
            txn_id,
            msg_id,
            msg_len: body_len,
        };
        let _ = hdr.encode(&mut self.buf);
        &self.buf[..self.len]
    }
}

pub struct QmiTlvReader<'a> {
    body: &'a [u8],
}

impl<'a> QmiTlvReader<'a> {
    pub fn from_qmi_packet(pkt: &'a [u8]) -> Result<(QmiHeader, Self), IpcError> {
        let hdr = QmiHeader::decode(pkt).ok_or(IpcError::QmiDecodeFailed)?;
        let body = &pkt[QmiHeader::SIZE..QmiHeader::SIZE + (hdr.msg_len as usize)];
        Ok((hdr, Self { body }))
    }

    pub fn find(&self, target_type: u8) -> Result<Option<&'a [u8]>, IpcError> {
        let mut pos = 0usize;
        while pos < self.body.len() {
            if pos + 3 > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            let ty = self.body[pos];
            let tlen = le16(self.body, pos + 1) as usize;
            let end = pos + 3 + tlen;
            if end > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            if ty == target_type {
                return Ok(Some(&self.body[pos + 3..end]));
            }
            pos = end;
        }
        Ok(None)
    }

    /// Reads mandatory QMI `qmi_response_type_v01` (TLV `0x02`: `[result: u16, error: u16]`).
    pub fn check_result_tlv(&self) -> Result<(), u16> {
        match self.find(0x02) {
            Ok(Some(v)) if v.len() >= 4 => {
                let res = le16(v, 0);
                let err = le16(v, 2);
                if res == 0 {
                    Ok(())
                } else {
                    Err(if err != 0 { err } else { res })
                }
            }
            Ok(Some(_)) | Err(_) => Err(0xFFFF),
            Ok(None) => Ok(()),
        }
    }
}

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
    CapSent,
    CapReceived,
    MsaInfoSent,
    MsaInfoAcked,
    MsaReadySent,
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
}

impl QmiServregClient {
    pub const fn new() -> Self {
        Self {
            subscribed: false,
            wlan_pd_up: false,
            pd_state_raw: 0,
            last_txn_id: 0,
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

    pub fn handle_qmi_rx(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if hdr.ctl_flags == QMI_FLAG_RESPONSE
            && hdr.msg_id == QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01
        {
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
        } else if hdr.ctl_flags == QMI_FLAG_INDICATION
            && hdr.msg_id == QMI_SERVREG_NOTIF_STATE_UPDATED_IND_V01
        {
            if let Ok(Some(st)) = reader.find(0x01) {
                if st.len() >= 4 {
                    self.pd_state_raw = le32(st, 0);
                    self.wlan_pd_up = self.pd_state_raw == SERVREG_NOTIF_SERVICE_STATE_UP_V01;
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
    pub fw_ready_ind_received: bool,
    pub last_qmi_error: u16,
}

impl QmiWlfwClient {
    pub const fn new(msa_addr: u64, msa_size: u32) -> Self {
        Self {
            stage: WlfwClientStage::WaitingService,
            caps: WlfwCapabilities::empty(),
            msa_addr,
            msa_size,
            next_txn_id: 1,
            pending_txn_id: 0,
            fw_ready_ind_received: false,
            last_qmi_error: 0,
        }
    }

    fn alloc_txn(&mut self) -> u16 {
        let id = self.next_txn_id.max(1);
        self.next_txn_id = self.next_txn_id.wrapping_add(1).max(1);
        self.pending_txn_id = id;
        id
    }

    pub fn build_ind_register_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x10, 1)?; // fw_ready_enable
        w.push_u8(0x11, 1)?; // msa_ready_enable
        w.push_u8(0x12, 1)?; // pin_connect_result_enable
        w.push_u8(0x13, 1)?; // cal_done_enable
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_IND_REGISTER_REQ_V01);
        self.stage = WlfwClientStage::IndRegisterSent;
        Ok(w)
    }

    pub fn build_cap_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_CAP_REQ_V01);
        self.stage = WlfwClientStage::CapSent;
        Ok(w)
    }

    pub fn build_msa_info_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        if self.msa_addr == 0 || self.msa_size == 0 {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        w.push_u64(0x01, self.msa_addr)?;
        w.push_u32(0x02, self.msa_size)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_INFO_REQ_V01);
        self.stage = WlfwClientStage::MsaInfoSent;
        Ok(w)
    }

    pub fn build_msa_ready_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_READY_REQ_V01);
        self.stage = WlfwClientStage::MsaReadySent;
        Ok(w)
    }

    pub fn build_wlan_cfg_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        // TLV 0x10: host_version ASCII string
        w.push_tlv(0x10, b"IndOS-0.1-hanoip\0")?;
        // TLV 0x11: CE target pipe count + 5 essential SNOC pipes (CE0..CE4)
        // Each pipe entry: [pipe_num: u32, pipe_dir: u32, nentries: u32, nbytes_max: u32, flags: u32]
        let ce_pipes: [(u32, u32, u32, u32, u32); 5] = [
            (0, 1, 16, 2048, 2),  // CE0 HTC Ctrl TX (H2T)
            (1, 2, 16, 2048, 2),  // CE1 HTC Ctrl RX (T2H)
            (2, 2, 16, 2048, 2),  // CE2 WMI Event RX (T2H)
            (3, 1, 32, 2048, 2),  // CE3 HTT TX (H2T)
            (4, 2, 32, 2048, 2),  // CE4 HTT RX (T2H)
        ];
        let mut tgt_cfg = [0u8; 1 + 5 * 20];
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
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_CFG_REQ_V01);
        self.stage = WlfwClientStage::WlanCfgSent;
        Ok(w)
    }

    pub fn build_wlan_mode_mission_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn();
        let mut w = QmiTlvWriter::new();
        w.push_u32(0x01, 0)?; // QMI_WLFW_MISSION_V01 = 0
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_MODE_REQ_V01);
        self.stage = WlfwClientStage::WlanModeSent;
        Ok(w)
    }

    pub fn handle_qmi_rx(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if hdr.ctl_flags == QMI_FLAG_INDICATION && hdr.msg_id == QMI_WLFW_FW_READY_IND_V01 {
            self.fw_ready_ind_received = true;
            if self.stage == WlfwClientStage::WaitingFwReadyInd {
                // Firmware ready indication unblocks WLAN_CFG / WLAN_MODE step
            }
            return Ok(());
        }
        if hdr.ctl_flags != QMI_FLAG_RESPONSE || hdr.txn_id != self.pending_txn_id {
            return Err(IpcError::QmiDecodeFailed);
        }
        if let Err(err_code) = reader.check_result_tlv() {
            self.last_qmi_error = err_code;
            self.stage = WlfwClientStage::Error(err_code);
            return Err(IpcError::QmiDecodeFailed);
        }
        match hdr.msg_id {
            QMI_WLFW_IND_REGISTER_REQ_V01 if self.stage == WlfwClientStage::IndRegisterSent => {
                self.stage = WlfwClientStage::IndRegistered;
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
            QMI_WLFW_MSA_INFO_REQ_V01 if self.stage == WlfwClientStage::MsaInfoSent => {
                self.stage = WlfwClientStage::MsaInfoAcked;
            }
            QMI_WLFW_MSA_READY_REQ_V01 if self.stage == WlfwClientStage::MsaReadySent => {
                self.stage = WlfwClientStage::WaitingFwReadyInd;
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

/// Complete QRTR control plane & QMI mux over GLINK SMEM `"IPCRTR"`.
#[derive(Debug, Clone)]
pub struct QrtrRouterClient {
    pub hello_sent: bool,
    pub hello_received: bool,
    pub lookups_sent: bool,
    pub ssr_count: u32,
    pub servreg_endpoint: QmiServiceEndpoint,
    pub wlfw: QmiWlfwClient,
    pub servreg: QmiServregClient,
}

impl QrtrRouterClient {
    pub const fn new(msa_addr: u64, msa_size: u32) -> Self {
        Self {
            hello_sent: false,
            hello_received: false,
            lookups_sent: false,
            ssr_count: 0,
            servreg_endpoint: QmiServiceEndpoint::offline(QMI_SERVREG_SERVICE_ID),
            wlfw: QmiWlfwClient::new(msa_addr, msa_size),
            servreg: QmiServregClient::new(),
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

    fn send_ctrl_cmd<B: SmemHwBus>(
        &self,
        bus: &mut B,
        glink: &mut GlinkNativeClient,
        pipe: &mut GlinkSmemPipePair,
        cmd: u32,
        svc: u32,
        inst: u32,
    ) -> Result<(), IpcError> {
        let mut body = [0u8; 20];
        body[0..4].copy_from_slice(&cmd.to_le_bytes());
        body[4..8].copy_from_slice(&svc.to_le_bytes());
        body[8..12].copy_from_slice(&inst.to_le_bytes());
        body[12..16].copy_from_slice(&QRTR_LOCAL_NODE_ID.to_le_bytes());
        body[16..20].copy_from_slice(&QRTR_PORT_CTRL.to_le_bytes());
        self.send_qrtr_packet(
            bus,
            glink,
            pipe,
            cmd as u8,
            QRTR_PORT_CTRL,
            QRTR_MODEM_NODE_ID,
            QRTR_PORT_CTRL,
            &body,
        )
    }

    pub fn ingest_packet(
        &mut self,
        pkt: &[u8],
        ipc_state: &mut ModemWlanIpcState,
    ) -> Result<(), IpcError> {
        let hdr = QrtrPacketHeader::decode(pkt).ok_or(IpcError::QmiDecodeFailed)?;
        if 32 + (hdr.size as usize) > pkt.len() {
            return Err(IpcError::QmiDecodeFailed);
        }
        let body = &pkt[32..32 + (hdr.size as usize)];
        match hdr.pkt_type as u32 {
            QRTR_TYPE_HELLO | QRTR_TYPE_NEW_SERVER | QRTR_TYPE_DEL_SERVER | QRTR_TYPE_BYE => {
                if hdr.pkt_type as u32 == QRTR_TYPE_HELLO {
                    self.hello_received = true;
                } else if hdr.pkt_type as u32 == QRTR_TYPE_BYE {
                    self.ssr_count = self.ssr_count.wrapping_add(1);
                    self.wlfw.stage = WlfwClientStage::WaitingService;
                    self.wlfw.fw_ready_ind_received = false;
                    self.servreg_endpoint.online = false;
                } else if hdr.pkt_type as u32 == QRTR_TYPE_NEW_SERVER && body.len() >= 20 {
                    let svc = le32(body, 4);
                    if svc == QMI_SERVREG_SERVICE_ID {
                        self.servreg_endpoint = QmiServiceEndpoint {
                            online: true,
                            service_id: svc,
                            version: le32(body, 8),
                            node: le32(body, 12),
                            port: le32(body, 16),
                        };
                    }
                }
                ipc_state.observe_qrtr_ctrl_packet(pkt)
            }
            QRTR_TYPE_DATA => {
                if hdr.dst_port == QRTR_WLFW_CLIENT_PORT {
                    self.wlfw.handle_qmi_rx(body)
                } else if hdr.dst_port == QRTR_SERVREG_CLIENT_PORT {
                    let res = self.servreg.handle_qmi_rx(body);
                    ipc_state.servreg_wlan_pd_up = self.servreg.wlan_pd_up;
                    res
                } else {
                    Ok(())
                }
            }
            QRTR_TYPE_PING | QRTR_TYPE_RESUME_TX => Ok(()),
            _ => Ok(()),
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
        glink.step_handshake(bus, pipe)?;
        if !glink.is_channel_open() {
            return Ok(());
        }
        if !self.hello_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_HELLO, 0, 0)?;
            self.hello_sent = true;
            return Ok(());
        }
        if !self.lookups_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_SERVREG_SERVICE_ID, 0)?;
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_WLFW_SERVICE_ID, 0)?;
            self.lookups_sent = true;
            return Ok(());
        }
        if self.servreg_endpoint.online && !self.servreg.subscribed && self.servreg.last_txn_id == 0 {
            let mut w = self.servreg.build_register_wlan_pd(1)?;
            let msg = &w.buf[..w.len];
            let ep = self.servreg_endpoint;
            self.send_qrtr_packet(
                bus,
                glink,
                pipe,
                QRTR_TYPE_DATA as u8,
                QRTR_SERVREG_CLIENT_PORT,
                ep.node,
                ep.port,
                msg,
            )?;
            let _ = w.finish(QMI_FLAG_REQUEST, 1, QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ_V01);
        }
        if !ipc_state.wlfw_endpoint.online {
            return Ok(());
        }
        let ep = ipc_state.wlfw_endpoint;
        let next_msg: Option<QmiTlvWriter> = match self.wlfw.stage {
            WlfwClientStage::WaitingService => Some(self.wlfw.build_ind_register_req()?),
            WlfwClientStage::IndRegistered => Some(self.wlfw.build_cap_req()?),
            WlfwClientStage::CapReceived => Some(self.wlfw.build_msa_info_req()?),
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
}

/// Modem Peripheral Image Loader (PIL) & TZ PAS execution abstraction (`qcom,mss@4080000`, `pas-id = 4`).
pub trait ModemPilBackend {
    fn region_size(&self) -> usize;
    fn query_pas_supported(&self, pas_id: u64) -> bool;
    fn stage_mdt_and_get_phys(&mut self, mdt_bytes: &[u8]) -> Result<u64, IpcError>;
    fn pas_init_image(&mut self, pas_id: u64, metadata_phys: u64) -> Result<(), IpcError>;
    fn pas_mem_setup(&mut self, pas_id: u64, phys_base: u64, size: u64) -> Result<(), IpcError>;
    fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError>;
    fn zero_segment_tail(&mut self, rel_off: usize, len: usize) -> Result<(), IpcError>;
    fn flush_segment_range(&self, rel_off: usize, len: usize);
    fn pas_auth_and_reset(&mut self, pas_id: u64) -> Result<(), IpcError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemBootAction {
    SkippedAlreadyOnline,
    SmemUnavailable,
    ModemCrashed(u32),
    BootedViaTzPas { segments_loaded: u16, bytes_loaded: usize },
}

/// Validates and maps an ELF32 `PT_LOAD` segment's physical placement strictly within `[0 .. region_size)`.
pub fn plan_modem_segment_placement(
    min_paddr: u32,
    p_paddr: u32,
    p_filesz: u32,
    p_memsz: u32,
    relocatable: bool,
    region_phys_base: u64,
    region_size: u64,
) -> Result<(usize, usize), IpcError> {
    if p_memsz == 0 || p_filesz > p_memsz {
        return Err(IpcError::MsaBoundsInvalid);
    }
    let anchor = if relocatable {
        min_paddr as u64
    } else {
        region_phys_base
    };
    let rel_off = (p_paddr as u64)
        .checked_sub(anchor)
        .ok_or(IpcError::MsaBoundsInvalid)?;
    let end = rel_off
        .checked_add(p_memsz as u64)
        .ok_or(IpcError::MsaBoundsInvalid)?;
    if end > region_size {
        return Err(IpcError::MsaBoundsInvalid);
    }
    Ok((rel_off as usize, p_memsz as usize))
}

/// Validates every loadable segment header before copying bytes or issuing TZ SMCs.
pub fn compute_min_loadable_paddr(phdrs: &[(u32, u32, u32, u32, u32)]) -> Option<(u32, bool)> {
    // Each tuple: (p_type, p_paddr, p_filesz, p_memsz, p_flags)
    const PT_LOAD: u32 = 1;
    const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
    const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
    const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

    let mut min_addr = u32::MAX;
    let mut reloc = false;
    let mut found = false;
    for &(ptype, ppaddr, pfilesz, pmemsz, pflags) in phdrs {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 && pfilesz <= pmemsz {
            found = true;
            if ppaddr < min_addr {
                min_addr = ppaddr;
            }
            if (pflags & QCOM_MDT_RELOCATABLE) != 0 {
                reloc = true;
            }
        }
    }
    if found { Some((min_addr, reloc)) } else { None }
}

/// Runs HLOS TZ PAS PIL boot for Moto G60 modem (`qcom,mss@4080000`, `pas-id = 4`) ONLY when
/// SMEM/SMP2P/GLINK probe confirms the modem DSP is offline (never resets an already-running modem).
pub fn execute_modem_pil_boot_if_offline<B, P, F>(
    smem_bus: &B,
    pil: &mut P,
    mdt_bytes: &[u8],
    segments: &[(u16, u32, u32, u32, u32, u32)], // (seg_idx, p_type, p_paddr, p_filesz, p_memsz, p_flags)
    mut stream_seg: F,
) -> Result<ModemBootAction, IpcError>
where
    B: SmemHwBus,
    P: ModemPilBackend,
    F: FnMut(u16, usize, &mut dyn FnMut(usize, &[u8]) -> Result<(), IpcError>) -> Result<usize, IpcError>,
{
    let (runtime_state, _, _) = detect_modem_runtime_state(smem_bus);
    match runtime_state {
        ModemRuntimeState::ModemOnline => return Ok(ModemBootAction::SkippedAlreadyOnline),
        ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
            return Ok(ModemBootAction::SmemUnavailable);
        }
        ModemRuntimeState::ModemCrashed(code) => return Ok(ModemBootAction::ModemCrashed(code)),
        ModemRuntimeState::ModemOffline => {}
    }

    if !pil.query_pas_supported(TZ_PAS_MODEM_ID) {
        return Err(IpcError::TzSmcDenied(-1));
    }

    // Extract PHDR summary tuples to compute min_paddr and validate all loadable segments upfront
    const PT_LOAD: u32 = 1;
    const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
    const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
    const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

    let mut min_paddr = u32::MAX;
    let mut reloc = false;
    let mut loadable_count = 0usize;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            if pfilesz > pmemsz {
                return Err(IpcError::MsaBoundsInvalid);
            }
            if ppaddr < min_paddr {
                min_paddr = ppaddr;
            }
            if (pflags & QCOM_MDT_RELOCATABLE) != 0 {
                reloc = true;
            }
            loadable_count += 1;
        }
    }
    if loadable_count == 0 || mdt_bytes.len() < 52 {
        return Err(IpcError::FirmwareLoadFailed);
    }

    let reg_size = pil.region_size() as u64;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            let _ = plan_modem_segment_placement(
                min_paddr,
                ppaddr,
                pfilesz,
                pmemsz,
                reloc,
                HANOIP_MODEM_REGION_PHYS_BASE as u64,
                reg_size,
            )?;
        }
    }

    // 1. TZ PAS INIT_IMAGE (`modem.mdt`) + MEM_SETUP (`0x8B00_0000`, `0x0840_0000`)
    let mdt_phys = pil.stage_mdt_and_get_phys(mdt_bytes)?;
    pil.pas_init_image(TZ_PAS_MODEM_ID, mdt_phys)?;
    pil.pas_mem_setup(
        TZ_PAS_MODEM_ID,
        HANOIP_MODEM_REGION_PHYS_BASE as u64,
        reg_size,
    )?;

    // 2. Copy validated ELF PT_LOAD `.bXX` segments + zero-fill BSS tails + flush cache
    let mut loaded_segs = 0u16;
    let mut loaded_bytes = 0usize;
    for &(seg_idx, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype != PT_LOAD || (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH || pmemsz == 0 {
            continue;
        }
        let (rel_off, memsz) = plan_modem_segment_placement(
            min_paddr,
            ppaddr,
            pfilesz,
            pmemsz,
            reloc,
            HANOIP_MODEM_REGION_PHYS_BASE as u64,
            reg_size,
        )?;
        let filesz = pfilesz as usize;
        if filesz > 0 {
            let mut copy_err: Option<IpcError> = None;
            let got = stream_seg(seg_idx, filesz, &mut |off_in_seg, chunk| {
                if off_in_seg + chunk.len() > filesz {
                    copy_err = Some(IpcError::MsaBoundsInvalid);
                    return Err(IpcError::MsaBoundsInvalid);
                }
                pil.write_segment_chunk(rel_off + off_in_seg, chunk)
            })?;
            if let Some(e) = copy_err {
                return Err(e);
            }
            if got < filesz {
                return Err(IpcError::FirmwareLoadFailed);
            }
            loaded_bytes += got;
        }
        if memsz > filesz {
            pil.zero_segment_tail(rel_off + filesz, memsz - filesz)?;
        }
        pil.flush_segment_range(rel_off, memsz);
        loaded_segs = loaded_segs.saturating_add(1);
    }

    // 3. TZ PAS AUTH_AND_RESET (`pas_id = 4`)
    pil.pas_auth_and_reset(TZ_PAS_MODEM_ID)?;
    Ok(ModemBootAction::BootedViaTzPas {
        segments_loaded: loaded_segs,
        bytes_loaded: loaded_bytes,
    })
}

/// Hardware TZ PAS + `modem_region@8b000000` PIL backend for Moto G60 (`hanoip`).
#[cfg(not(test))]
pub struct Sm7150ModemPilBackend;

#[cfg(not(test))]
#[repr(C, align(4096))]
struct AlignedMdtStage([u8; 65536]);

#[cfg(not(test))]
static mut MDT_STAGE_BUFFER: AlignedMdtStage = AlignedMdtStage([0u8; 65536]);

#[cfg(not(test))]
fn smc_call_raw(fid: u64, arginfo: u64, a0: u64, a1: u64, a2: u64) -> Result<u64, IpcError> {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let ret0: i64;
        let ret1: u64;
        // SAFETY: Caller prepares valid SMCCC Qualcomm SCM fastcall ID, arginfo, and physical buffers.
        core::arch::asm!(
            "dsb sy",
            "smc #0",
            inout("x0") fid => ret0,
            inout("x1") arginfo => ret1,
            in("x2") a0,
            in("x3") a1,
            in("x4") a2,
            options(nostack)
        );
        if ret0 == 0 {
            Ok(ret1)
        } else {
            Err(IpcError::TzSmcDenied(ret0))
        }
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (fid, arginfo, a0, a1, a2);
        Err(IpcError::TzSmcDenied(-38))
    }
}

#[cfg(not(test))]
fn translate_el1_va_to_pa(va: usize) -> Option<u64> {
    #[cfg(target_arch = "aarch64")]
    {
        crate::interrupts::without_interrupts(|| {
            let par: u64;
            // SAFETY: `at s1e1r` queries the current EL1 stage-1 translation table non-destructively.
            unsafe {
                core::arch::asm!(
                    "at s1e1r, {va}",
                    "isb",
                    "mrs {par}, par_el1",
                    va = in(reg) va,
                    par = out(reg) par,
                    options(nomem, nostack)
                );
            }
            if (par & 1) != 0 {
                None
            } else {
                Some((par & 0x0000_FFFF_FFFF_F000) | ((va as u64) & 0xFFF))
            }
        })
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = va;
        None
    }
}

#[cfg(not(test))]
impl ModemPilBackend for Sm7150ModemPilBackend {
    fn region_size(&self) -> usize {
        HANOIP_MODEM_REGION_SIZE
    }

    fn query_pas_supported(&self, pas_id: u64) -> bool {
        smc_call_raw(SCM_SMC_PAS_IS_SUPPORTED, 1, pas_id, 0, 0).is_ok_and(|v| v != 0)
    }

    fn stage_mdt_and_get_phys(&mut self, mdt_bytes: &[u8]) -> Result<u64, IpcError> {
        if mdt_bytes.len() > 65536 {
            return Err(IpcError::NoSpace);
        }
        // SAFETY: Single-threaded boot/wireless bring-up coordinator accesses static 64 KiB MDT stage.
        let va_base = unsafe { core::ptr::addr_of_mut!(MDT_STAGE_BUFFER.0) as *mut u8 };
        // SAFETY: Copy bounded `mdt_bytes.len() <= 65536` into `MDT_STAGE_BUFFER` and resolve physical pages.
        unsafe {
            core::ptr::copy_nonoverlapping(mdt_bytes.as_ptr(), va_base, mdt_bytes.len());
        }
        let va = va_base as usize;
        let p0 = translate_el1_va_to_pa(va).ok_or(IpcError::MsaBoundsInvalid)?;
        // Verify physical contiguity for any multi-16KB MDT metadata before passing PA to TZ!
        let mut off = crate::mm::PAGE_SIZE_16K;
        while off < mdt_bytes.len() {
            let pn = translate_el1_va_to_pa(va + off).ok_or(IpcError::MsaBoundsInvalid)?;
            if pn != p0 + off as u64 {
                return Err(IpcError::MsaBoundsInvalid);
            }
            off += crate::mm::PAGE_SIZE_16K;
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Clean D-cache lines covering `mdt_bytes` to PoC for TrustZone DMA coherency.
        unsafe {
            let mut c = 0usize;
            while c < mdt_bytes.len() {
                core::arch::asm!("dc cvac, {0}", in(reg) (va + c), options(nostack, preserves_flags));
                c += 64;
            }
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
        Ok(p0)
    }

    fn pas_init_image(&mut self, pas_id: u64, metadata_phys: u64) -> Result<(), IpcError> {
        smc_call_raw(SCM_SMC_PAS_INIT_IMAGE, SCM_ARGS_PAS_INIT_IMAGE, pas_id, metadata_phys, 0).map(|_| ())
    }

    fn pas_mem_setup(&mut self, pas_id: u64, phys_base: u64, size: u64) -> Result<(), IpcError> {
        smc_call_raw(SCM_SMC_PAS_MEM_SETUP, SCM_ARGS_PAS_MEM_SETUP, pas_id, phys_base, size).map(|_| ())
    }

    fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError> {
        if !MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if rel_off.checked_add(data.len()).map_or(true, |e| e > HANOIP_MODEM_REGION_SIZE) {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let dst = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
        for (i, &b) in data.iter().enumerate() {
            // SAFETY: `MODEM_PIL_REGION_MAPPED` maps `0x8B00_0000..0x9340_0000` under `NOMAP_SHMEM_VA_BASE`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, b) };
        }
        Ok(())
    }

    fn zero_segment_tail(&mut self, rel_off: usize, len: usize) -> Result<(), IpcError> {
        if !MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if rel_off.checked_add(len).map_or(true, |e| e > HANOIP_MODEM_REGION_SIZE) {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let dst = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
        for i in 0..len {
            // SAFETY: Bounds verified strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, 0) };
        }
        Ok(())
    }

    fn flush_segment_range(&self, rel_off: usize, len: usize) {
        #[cfg(target_arch = "aarch64")]
        if MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) && rel_off + len <= HANOIP_MODEM_REGION_SIZE {
            let va_start = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
            // SAFETY: Clean cache lines & synchronize memory before TZ signature verification.
            unsafe {
                let mut c = 0usize;
                while c < len {
                    core::arch::asm!("dc cvac, {0}", in(reg) (va_start + c), options(nostack, preserves_flags));
                    c += 64;
                }
                core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            }
        }
        #[cfg(not(target_arch = "aarch64"))]
        let _ = (rel_off, len);
    }

    fn pas_auth_and_reset(&mut self, pas_id: u64) -> Result<(), IpcError> {
        smc_call_raw(SCM_SMC_PAS_AUTH_AND_RESET, SCM_ARGS_PAS_AUTH_RESET, pas_id, 0, 0).map(|_| ())
    }
}

/// Probes live SMEM `$TOC` (`0x861F_F000`) read-only on `hanoip` when `SMEM_SHMEM_MAPPED` is true.
#[cfg(not(test))]
pub fn probe_live_smem_toc() -> Result<SmemTocSummary, IpcError> {
    probe_smem_toc_via_bus(&Sm7150SmemBus)
}

#[cfg(not(test))]
fn ring_apcs_doorbell_bit(bit: u32) -> Result<(), IpcError> {
    if !APCS_IPC_MAPPED.load(Ordering::Acquire) {
        return Err(IpcError::RegionUnmapped);
    }
    // SAFETY: `APCS_IPC_MAPPED` ensures TTBR1 DEVICE_MMIO covers `0x17C0_0000..0x17C0_4000`.
    unsafe {
        core::ptr::write_volatile(
            (crate::mm::PHYS_DIRECT_MAP + HANOIP_APCS_IPC_BASE + APCS_HMSS_IPC_REG_OFFSET) as *mut u32,
            bit,
        );
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
    Ok(())
}

/// Rings the SM7150 APCS HMSS -> Modem GLINK IPC doorbell (`0x17C0_000C` bit 12).
#[cfg(not(test))]
pub fn ring_apcs_modem_glink_doorbell() -> Result<(), IpcError> {
    ring_apcs_doorbell_bit(APCS_GLINK_MODEM_BIT)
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
            inout("x1") 1u64 => ret1,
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

        // Simulate Modem writing SMP2P `slave-kernel` bit 1 (ready) -> ModemOnline without touching reset
        let sp = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_SMP2P_MODEM_TO_APPS, 340).unwrap();
        bus.write_u32(sp.offset, SMP2P_MAGIC).unwrap();
        bus.write_u32(sp.offset + 12, 16u32 | (1u32 << 16)).unwrap(); // total=16, valid=1
        bus.write_bytes(sp.offset + 20, b"slave-kernel\0\0\0\0").unwrap();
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
        init_calls: u32,
        mem_setup_calls: u32,
        auth_reset_calls: u32,
    }

    impl MockPilBackend {
        fn new(size: usize, pas_supported: bool) -> Self {
            Self {
                region: vec![0u8; size],
                pas_supported,
                init_calls: 0,
                mem_setup_calls: 0,
                auth_reset_calls: 0,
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
            Ok(())
        }
    }

    #[test]
    fn pil_skips_reload_if_modem_online_and_validates_bounds_when_offline() {
        let mut bus = MockSmemBus::new_with_modem_part(0x4000, 0x2_0000);
        let mdt = [0xAAu8; 64];
        let seg_payload = [0x5Au8; 32];
        let good_segs = [
            (0u16, 1u32, 0x8B00_0000u32, 0u32, 128u32, 0x0200_0000u32), // HASH skipped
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
        assert_eq!((pil.init_calls, pil.mem_setup_calls, pil.auth_reset_calls), (1, 1, 1));
        assert_eq!(&pil.region[0x1000..0x1020], &seg_payload);
        assert_eq!(&pil.region[0x1020..0x1040], &[0u8; 32]);

        // 2. Out-of-bounds segment fails closed BEFORE issuing any TZ PAS SMCs!
        let bad_segs = [(1u16, 1u32, 0x8B02_0000u32, 32u32, 64u32, 0x0000_0007u32)];
        let mut pil_bad = MockPilBackend::new(0x1_0000, true);
        let err = execute_modem_pil_boot_if_offline(&bus, &mut pil_bad, &mdt, &bad_segs, |_, _, _| Ok(0));
        assert_eq!(err, Err(IpcError::MsaBoundsInvalid));
        assert_eq!((pil_bad.init_calls, pil_bad.auth_reset_calls), (0, 0));

        // 3. When SMEM/SMP2P already shows ModemOnline, PIL skips reset completely
        let sp = alloc_private_smem_item(&mut bus, 0x4000, 0x2_0000, SMEM_ITEM_SMP2P_MODEM_TO_APPS, 340).unwrap();
        bus.write_u32(sp.offset, SMP2P_MAGIC).unwrap();
        bus.write_u32(sp.offset + 12, 16u32 | (1u32 << 16)).unwrap();
        bus.write_bytes(sp.offset + 20, b"slave-kernel\0\0\0\0").unwrap();
        bus.write_u32(sp.offset + 36, 0x2).unwrap();

        let mut pil_online = MockPilBackend::new(0x1_0000, true);
        let skipped = execute_modem_pil_boot_if_offline(&bus, &mut pil_online, &mdt, &good_segs, |_, _, _| Ok(0)).unwrap();
        assert_eq!(skipped, ModemBootAction::SkippedAlreadyOnline);
        assert_eq!((pil_online.init_calls, pil_online.mem_setup_calls, pil_online.auth_reset_calls), (0, 0, 0));
    }
}

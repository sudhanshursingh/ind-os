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

use core::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, AtomicU8, Ordering};
#[cfg(not(test))]
use core::sync::atomic::AtomicBool;

pub static LAST_PIL_FAIL_STEP: AtomicU8 = AtomicU8::new(0);
pub static LAST_PIL_ACTIVE_STEP: AtomicU8 = AtomicU8::new(0);
pub static LAST_PIL_SMC_ERR: AtomicI64 = AtomicI64::new(0);
pub static LAST_PIL_IPC_ERR: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_MDT_PA: AtomicU64 = AtomicU64::new(0);
pub static LAST_PIL_SMC_FID: AtomicU64 = AtomicU64::new(0);
pub static LAST_PIL_META_LEN: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_HASH_W0: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_GCC_BEFORE: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_GCC_AFTER: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_CE1_CBCR: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_PRNG_CBCR: AtomicU32 = AtomicU32::new(0);
#[cfg(not(test))]
static STAGED_MDT_ALLOC: AtomicU64 = AtomicU64::new(0);
#[cfg(not(test))]
static PREFER_SMC64: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static ALLOW_MODEM_PAS_SMC: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static PIL_TRACE_HOOK: crate::sync::Spinlock<Option<fn(&'static str)>> =
    crate::sync::Spinlock::new(None);

pub fn set_allow_modem_pas_smc(allow: bool) {
    #[cfg(not(test))]
    ALLOW_MODEM_PAS_SMC.store(allow, Ordering::Release);
    #[cfg(test)]
    let _ = allow;
}

pub fn last_pil_gcc_diag() -> (u32, u32, u32, u32) {
    (
        LAST_PIL_GCC_BEFORE.load(Ordering::Acquire),
        LAST_PIL_GCC_AFTER.load(Ordering::Acquire),
        LAST_PIL_CE1_CBCR.load(Ordering::Acquire),
        LAST_PIL_PRNG_CBCR.load(Ordering::Acquire),
    )
}

#[cfg(not(test))]
pub fn set_pil_trace_hook(cb: Option<fn(&'static str)>) {
    *PIL_TRACE_HOOK.lock() = cb;
}

#[inline]
fn emit_pil_trace(label: &'static str) {
    #[cfg(not(test))]
    {
        if let Some(cb) = *PIL_TRACE_HOOK.lock() {
            cb(label);
        }
    }
    #[cfg(test)]
    let _ = label;
}

pub const PIL_STEP_PAS_UNSUP: u8 = 1;
pub const PIL_STEP_CARVEOUT_BOUNDS: u8 = 2;
pub const PIL_STEP_PHDR_BOUNDS: u8 = 3;
pub const PIL_STEP_STAGE_MDT: u8 = 4;
pub const PIL_STEP_INIT_IMAGE: u8 = 5;
pub const PIL_STEP_MEM_SETUP: u8 = 6;
pub const PIL_STEP_SEG_STREAM: u8 = 7;
pub const PIL_STEP_AUTH_RESET: u8 = 8;

pub fn last_pil_diag_tuple() -> (u8, i32, u32, u32) {
    (
        LAST_PIL_FAIL_STEP.load(Ordering::Acquire),
        LAST_PIL_SMC_ERR.load(Ordering::Acquire) as i32,
        LAST_PIL_MDT_PA.load(Ordering::Acquire) as u32,
        LAST_PIL_SMC_FID.load(Ordering::Acquire) as u32,
    )
}

pub fn last_pil_meta_diag() -> (u32, u32) {
    (
        LAST_PIL_META_LEN.load(Ordering::Acquire),
        LAST_PIL_HASH_W0.load(Ordering::Acquire),
    )
}

pub fn last_pil_ipc_diag() -> u32 {
    LAST_PIL_IPC_ERR.load(Ordering::Acquire)
}

pub fn modem_pil_failure_label() -> &'static str {
    let step = LAST_PIL_FAIL_STEP.load(Ordering::Acquire);
    let smc = LAST_PIL_SMC_ERR.load(Ordering::Acquire);
    match (step, smc) {
        (PIL_STEP_PAS_UNSUP, _) => "TZ PAS UNSUPPORTED",
        (PIL_STEP_CARVEOUT_BOUNDS, _) => "PIL CARVEOUT BOUNDS",
        (PIL_STEP_PHDR_BOUNDS, _) => "PIL PHDR SPAN BOUNDS",
        (PIL_STEP_STAGE_MDT, _) => "PIL STAGE MDT PA ERR",
        (PIL_STEP_INIT_IMAGE, -1) => "PAS INIT_IMG -1 ERR",
        (PIL_STEP_INIT_IMAGE, -2) => "PAS INIT_IMG -2 EINVAL",
        (PIL_STEP_INIT_IMAGE, -3) => "PAS INIT_IMG -3 EADDR",
        (PIL_STEP_INIT_IMAGE, -4) => "PAS INIT_IMG -4 UNSUP",
        (PIL_STEP_INIT_IMAGE, -5) => "PAS INIT_IMG -5 ENOMEM",
        (PIL_STEP_INIT_IMAGE, -6) => "PAS INIT_IMG -6 EBUSY",
        (PIL_STEP_INIT_IMAGE, -13) => "PAS INIT_IMG -13 EACCES",
        (PIL_STEP_INIT_IMAGE, -22) => "PAS INIT_IMG -22 EINVAL",
        (PIL_STEP_INIT_IMAGE, 1) => "PAS INIT_IMG +1 INTR",
        (PIL_STEP_INIT_IMAGE, _) => "PAS INIT_IMG ERR",
        (PIL_STEP_MEM_SETUP, -1) => "PAS MEM_SETUP -1 ERR",
        (PIL_STEP_MEM_SETUP, -3) => "PAS MEM_SETUP -3 EADDR",
        (PIL_STEP_MEM_SETUP, -22) => "PAS MEM_SETUP -22 EINVAL",
        (PIL_STEP_MEM_SETUP, _) => "PAS MEM_SETUP ERR",
        (PIL_STEP_SEG_STREAM, _) => "PIL SEG .bXX STREAM ERR",
        (PIL_STEP_AUTH_RESET, -1) => "PAS AUTH_RST -1 ERR",
        (PIL_STEP_AUTH_RESET, -3) => "PAS AUTH_RST -3 EADDR",
        (PIL_STEP_AUTH_RESET, -13) => "PAS AUTH_RST -13 EACCES",
        (PIL_STEP_AUTH_RESET, -22) => "PAS AUTH_RST -22 EINVAL",
        (PIL_STEP_AUTH_RESET, _) => "PAS AUTH_RST ERR",
        _ => "TZ PAS AUTH/RESET ERR",
    }
}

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

// TZ PAS SCM Fastcall IDs (ARM SMCCC FASTCALL | SMC32 | SIP_SVC=0x02, QCOM_SCM_SVC_PIL=0x02)
pub const TZ_PAS_ADSP_ID: u64 = 1;
pub const TZ_PAS_MODEM_ID: u64 = 4;
pub const TZ_PAS_CDSP_ID: u64 = 6;
pub const TZ_PAS_VENUS_ID: u64 = 9;
pub const SCM_SMC_PAS_INIT_IMAGE: u64 = 0x8200_0201;
pub const SCM_SMC_PAS_MEM_SETUP: u64 = 0x8200_0202;
pub const SCM_SMC_PAS_AUTH_AND_RESET: u64 = 0x8200_0205;
pub const SCM_SMC_PAS_SHUTDOWN: u64 = 0x8200_0206;
pub const SCM_SMC_PAS_IS_SUPPORTED: u64 = 0x8200_0207;
pub const SCM_SMC_INFO_IS_CALL_AVAIL: u64 = 0x8200_0601;
pub const SCM_ARGS_PAS_INIT_IMAGE: u64 = 0x82; // 2 args: VAL, RW
pub const SCM_ARGS_PAS_MEM_SETUP: u64 = 0x03;  // 3 args: VAL, VAL, VAL
pub const SCM_ARGS_PAS_AUTH_RESET: u64 = 0x01; // 1 arg:  VAL
pub const SCM_ARGS_PAS_SHUTDOWN: u64 = 0x01;   // 1 arg:  VAL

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

// QMI Services (`drivers/soc/qcom/icnss_qmi.h`, `service_locator`, `wlan_firmware_service_v01.h`, DMS/UIM/NAS)
pub const QMI_DMS_SERVICE_ID: u32 = 0x0002;
pub const QMI_NAS_SERVICE_ID: u32 = 0x0003;
pub const QMI_WMS_SERVICE_ID: u32 = 0x0005;
pub const QMI_VOICE_SERVICE_ID: u32 = 0x0009;
pub const QMI_UIM_SERVICE_ID: u32 = 0x000B;
pub const QMI_LOC_SERVICE_ID: u32 = 0x0010;
pub const QMI_WLFW_SERVICE_ID: u32 = 0x0045;
pub const QMI_SERVREG_SERVICE_ID: u32 = 0x0042;
pub const QMI_DMS_GET_DEVICE_REV_ID_REQ_V01: u16 = 0x0023;
pub const QMI_NAS_GET_SERVING_SYSTEM_REQ_V01: u16 = 0x0024;
pub const QMI_NAS_GET_SIGNAL_INFO_REQ_V01: u16 = 0x004F;
pub const QMI_WMS_RAW_SEND_REQ_V01: u16 = 0x0020;
pub const QMI_VOICE_DIAL_CALL_REQ_V02: u16 = 0x0020;
pub const QMI_VOICE_END_CALL_REQ_V02: u16 = 0x0021;
pub const QMI_UIM_GET_CARD_STATUS_REQ_V01: u16 = 0x002F;
pub const QMI_LOC_REG_EVENTS_REQ_V02: u16 = 0x0021;
pub const QMI_LOC_START_REQ_V02: u16 = 0x0022;
pub const QMI_LOC_STOP_REQ_V02: u16 = 0x0023;
pub const QMI_LOC_EVENT_POSITION_REPORT_IND_V02: u16 = 0x0024;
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

pub const QRTR_LOCAL_NODE_ID: u32 = 1;
pub const QRTR_MODEM_NODE_ID: u32 = 0;
pub const QRTR_NODE_BCAST: u32 = 0xFFFF_FFFF;
pub const QRTR_WLFW_CLIENT_PORT: u32 = 0x4001;
pub const QRTR_SERVREG_CLIENT_PORT: u32 = 0x4002;
pub const QRTR_DMS_CLIENT_PORT: u32 = 0x4003;
pub const QRTR_UIM_CLIENT_PORT: u32 = 0x4004;
pub const QRTR_LOC_CLIENT_PORT: u32 = 0x4005;
pub const QRTR_NAS_CLIENT_PORT: u32 = 0x4006;
pub const QRTR_VOICE_CLIENT_PORT: u32 = 0x4007;
pub const QRTR_WMS_CLIENT_PORT: u32 = 0x4008;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QmiLocFix {
    pub valid: bool,
    pub lat_e6: i32,
    pub lon_e6: i32,
    pub alt_m_tenths: i32,
    pub hor_unc_m: u16,
    pub satellites_used: u8,
    pub timestamp_sec: i64,
}

impl QmiLocFix {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            lat_e6: 0,
            lon_e6: 0,
            alt_m_tenths: 0,
            hor_unc_m: 0,
            satellites_used: 0,
            timestamp_sec: 0,
        }
    }
}

/// Converts IEEE-754 binary64 bits directly into signed scaled integers using integer arithmetic only (`no_std` safe).
pub fn ieee754_f64_bits_to_scaled_i64(bits: u64, scale: u64) -> Option<i64> {
    let sign = (bits >> 63) != 0;
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    if exp_bits == 0x7FF {
        return None;
    }
    if exp_bits == 0 && frac == 0 {
        return Some(0);
    }
    let (mant, exp) = if exp_bits == 0 {
        (frac, 1 - 1023)
    } else {
        ((1u64 << 52) | frac, exp_bits - 1023)
    };
    let prod = (mant as u128).checked_mul(scale as u128)?;
    let shift = exp - 52;
    let abs = if shift >= 0 {
        if shift >= 64 {
            return None;
        }
        prod.checked_shl(shift as u32)?
    } else {
        let rshift = (-shift) as u32;
        if rshift >= 127 {
            0
        } else if rshift == 0 {
            prod
        } else {
            (prod + (1u128 << (rshift - 1))) >> rshift
        }
    };
    if abs > i64::MAX as u128 {
        return None;
    }
    let v = abs as i64;
    Some(if sign { -v } else { v })
}

/// Converts IEEE-754 binary32 bits into signed scaled integers using integer arithmetic only.
pub fn ieee754_f32_bits_to_scaled_i32(bits: u32, scale: u64) -> Option<i32> {
    let sign = (bits >> 31) != 0;
    let exp_bits = ((bits >> 23) & 0xFF) as i32;
    let frac = bits & 0x7F_FFFF;
    if exp_bits == 0xFF {
        return None;
    }
    if exp_bits == 0 && frac == 0 {
        return Some(0);
    }
    let (mant, exp) = if exp_bits == 0 {
        (frac as u64, 1 - 127)
    } else {
        (((1u32 << 23) | frac) as u64, exp_bits - 127)
    };
    let prod = (mant as u128).checked_mul(scale as u128)?;
    let shift = exp - 23;
    let abs = if shift >= 0 {
        if shift >= 31 {
            return None;
        }
        prod.checked_shl(shift as u32)?
    } else {
        let rshift = (-shift) as u32;
        if rshift >= 127 {
            0
        } else {
            (prod + (1u128 << (rshift - 1))) >> rshift
        }
    };
    if abs > i32::MAX as u128 {
        return None;
    }
    let v = abs as i32;
    Some(if sign { -v } else { v })
}

/// Non-blocking Modem QMI telemetry probe state (`DMS`, `UIM`, & `LOC 0x0010` over QRTR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModemTelemetryQmiClient {
    pub lookups_sent: bool,
    pub dms_sent: bool,
    pub dms_ok: bool,
    pub dms_err: u16,
    pub dms_rev: [u8; 48],
    pub dms_rev_len: u8,
    pub uim_sent: bool,
    pub uim_ok: bool,
    pub uim_err: u16,
    pub sim_slots_present: u8,
    pub loc_reg_sent: bool,
    pub loc_reg_ok: bool,
    pub loc_start_sent: bool,
    pub loc_err: u16,
    pub loc_fix: QmiLocFix,
    pub nas_sent: bool,
    pub nas_sig_sent: bool,
    pub nas_ok: bool,
    pub nas_reg_state: u8,
    pub nas_rssi_dbm: Option<i16>,
    pub voice_last_call_id: u8,
    pub wms_last_msg_id: u16,
    pub txn_seq: u16,
}

impl ModemTelemetryQmiClient {
    pub const fn new() -> Self {
        Self {
            lookups_sent: false,
            dms_sent: false,
            dms_ok: false,
            dms_err: 0,
            dms_rev: [0; 48],
            dms_rev_len: 0,
            uim_sent: false,
            uim_ok: false,
            uim_err: 0,
            sim_slots_present: 0,
            loc_reg_sent: false,
            loc_reg_ok: false,
            loc_start_sent: false,
            loc_err: 0,
            loc_fix: QmiLocFix::empty(),
            nas_sent: false,
            nas_sig_sent: false,
            nas_ok: false,
            nas_reg_state: 0,
            nas_rssi_dbm: None,
            voice_last_call_id: 0,
            wms_last_msg_id: 0,
            txn_seq: 1,
        }
    }

    pub fn reset(&mut self) {
        self.lookups_sent = false;
        self.dms_sent = false;
        self.dms_ok = false;
        self.dms_err = 0;
        self.dms_rev = [0; 48];
        self.dms_rev_len = 0;
        self.uim_sent = false;
        self.uim_ok = false;
        self.uim_err = 0;
        self.sim_slots_present = 0;
        self.loc_reg_sent = false;
        self.loc_reg_ok = false;
        self.loc_start_sent = false;
        self.loc_err = 0;
        self.loc_fix = QmiLocFix::empty();
        self.nas_sent = false;
        self.nas_sig_sent = false;
        self.nas_ok = false;
        self.nas_reg_state = 0;
        self.nas_rssi_dbm = None;
        self.voice_last_call_id = 0;
        self.wms_last_msg_id = 0;
    }

    pub fn rev_str(&self) -> &str {
        core::str::from_utf8(&self.dms_rev[..(self.dms_rev_len as usize).min(self.dms_rev.len())]).unwrap_or("")
    }

    pub fn handle_qmi_rx(&mut self, dst_port: u32, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if dst_port == QRTR_LOC_CLIENT_PORT {
            if hdr.msg_id == QMI_LOC_REG_EVENTS_REQ_V02 {
                if let Err(code) = reader.check_result_tlv() {
                    self.loc_err = code;
                    self.loc_reg_ok = false;
                } else {
                    self.loc_err = 0;
                    self.loc_reg_ok = true;
                }
                return Ok(());
            }
            if hdr.msg_id == QMI_LOC_EVENT_POSITION_REPORT_IND_V02 {
                let status = reader
                    .find(0x01)?
                    .filter(|v| v.len() >= 4)
                    .map(|v| le32(v, 0))
                    .unwrap_or(1);
                if status == 0 {
                    let lat_bits = reader.find(0x03)?.filter(|v| v.len() >= 8).map(|v| {
                        u64::from_le_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]])
                    });
                    let lon_bits = reader.find(0x04)?.filter(|v| v.len() >= 8).map(|v| {
                        u64::from_le_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]])
                    });
                    if let (Some(lb), Some(ob)) = (lat_bits, lon_bits) {
                        if let (Some(lat), Some(lon)) = (
                            ieee754_f64_bits_to_scaled_i64(lb, 1_000_000),
                            ieee754_f64_bits_to_scaled_i64(ob, 1_000_000),
                        ) {
                            if lat.abs() <= 90_000_000 && lon.abs() <= 180_000_000 {
                                let mut fix = QmiLocFix::empty();
                                fix.valid = true;
                                fix.lat_e6 = lat as i32;
                                fix.lon_e6 = lon as i32;
                                if let Some(unc) = reader.find(0x05)?.filter(|v| v.len() >= 4) {
                                    let b = le32(unc, 0);
                                    if let Some(m) = ieee754_f32_bits_to_scaled_i32(b, 1) {
                                        fix.hor_unc_m = m.clamp(0, u16::MAX as i32) as u16;
                                    }
                                }
                                if let Some(alt) = reader.find(0x07)?.filter(|v| v.len() >= 4) {
                                    let b = le32(alt, 0);
                                    if let Some(at) = ieee754_f32_bits_to_scaled_i32(b, 10) {
                                        fix.alt_m_tenths = at;
                                    }
                                }
                                if let Some(ts) = reader.find(0x16)?.filter(|v| v.len() >= 8) {
                                    let ms = u64::from_le_bytes([ts[0], ts[1], ts[2], ts[3], ts[4], ts[5], ts[6], ts[7]]);
                                    fix.timestamp_sec = (ms / 1000) as i64;
                                }
                                self.loc_fix = fix;
                            }
                        }
                    }
                }
                return Ok(());
            }
            return Ok(());
        }
        if dst_port == QRTR_DMS_CLIENT_PORT && hdr.msg_id == QMI_DMS_GET_DEVICE_REV_ID_REQ_V01 {
            if let Err(code) = reader.check_result_tlv() {
                self.dms_err = code;
                self.dms_ok = false;
                return Ok(());
            }
            if let Some(rev) = reader.find(0x01)? {
                let n = rev.len().min(self.dms_rev.len());
                self.dms_rev[..n].copy_from_slice(&rev[..n]);
                self.dms_rev_len = n as u8;
            }
            self.dms_err = 0;
            self.dms_ok = true;
            return Ok(());
        }
        if dst_port == QRTR_UIM_CLIENT_PORT && hdr.msg_id == QMI_UIM_GET_CARD_STATUS_REQ_V01 {
            if let Err(code) = reader.check_result_tlv() {
                self.uim_err = code;
                self.uim_ok = false;
                return Ok(());
            }
            // QMI_UIM_GET_CARD_STATUS TLV 0x10: [index_gw_pri:u16][index_1x_pri:u16][index_gw_sec:u16][index_1x_sec:u16][num_slots:u8][card_info...]
            // Per slot entry begins with `card_state:u8` (`0 = ABSENT, 1 = PRESENT, 2 = ERROR`).
            // Note: on modern UIM v01, card_info entry begins with `card_state` at offset 9, then upin_state, ...
            if let Some(cs) = reader.find(0x10)? {
                if cs.len() >= 10 {
                    let num_slots = cs[8].min(2) as usize;
                    let mut mask = 0u8;
                    if num_slots >= 1 && cs.get(9).copied() == Some(1) {
                        mask |= 1 << 0;
                    }
                    // Each card_state entry varies by application count; conservatively flag if slot 1 present too
                    if num_slots >= 2 && cs[9..].iter().skip(4).any(|&b| b == 1) {
                        mask |= 1 << 1;
                    }
                    self.sim_slots_present = mask;
                }
            }
            self.uim_err = 0;
            self.uim_ok = true;
            return Ok(());
        }
        if dst_port == QRTR_NAS_CLIENT_PORT {
            if let Err(_) = reader.check_result_tlv() {
                self.nas_ok = false;
                return Ok(());
            }
            if hdr.msg_id == QMI_NAS_GET_SERVING_SYSTEM_REQ_V01 {
                if let Some(ss) = reader.find(0x01)? {
                    if !ss.is_empty() {
                        self.nas_reg_state = ss[0];
                    }
                }
                self.nas_ok = true;
            } else if hdr.msg_id == QMI_NAS_GET_SIGNAL_INFO_REQ_V01 {
                // LTE signal strength TLV 0x14 (`[rssi: i8, rsrq: i8, rsrp: i16, snr: i16]`)
                if let Some(lte) = reader.find(0x14)? {
                    if !lte.is_empty() {
                        self.nas_rssi_dbm = Some((lte[0] as i8) as i16);
                    }
                }
                self.nas_ok = true;
            }
            return Ok(());
        }
        if dst_port == QRTR_VOICE_CLIENT_PORT && hdr.msg_id == QMI_VOICE_DIAL_CALL_REQ_V02 {
            if reader.check_result_tlv().is_ok() {
                if let Some(cid) = reader.find(0x10)?.and_then(|v| v.first().copied()) {
                    self.voice_last_call_id = cid;
                }
            }
            return Ok(());
        }
        if dst_port == QRTR_WMS_CLIENT_PORT && hdr.msg_id == QMI_WMS_RAW_SEND_REQ_V01 {
            if reader.check_result_tlv().is_ok() {
                if let Some(mid) = reader.find(0x01)?.filter(|v| v.len() >= 2) {
                    self.wms_last_msg_id = le16(mid, 0);
                }
            }
            return Ok(());
        }
        Ok(())
    }
}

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
    let raw_entries = le32(toc_page, 8);
    if raw_entries == 0 || raw_entries > 64 {
        return Err(IpcError::InvalidSmemHeader);
    }
    let num_entries = raw_entries as usize;
    if 32 + num_entries * SMEM_PTABLE_ENTRY_STRIDE > toc_page.len() {
        return Err(IpcError::InvalidSmemHeader);
    }

    let mut out = SmemTocSummary::empty();
    out.valid = true;
    out.num_entries = raw_entries;

    let mut seen_spans = [(0usize, 0usize); 64];
    let mut seen_cnt = 0usize;
    let toc_guard_floor = HANOIP_SMEM_PHYS_SIZE.saturating_sub(0x1000);

    for i in 0..num_entries {
        let off = 32 + i * SMEM_PTABLE_ENTRY_STRIDE;
        let p_offset = le32(toc_page, off) as usize;
        let p_size = le32(toc_page, off + 4) as usize;
        let host0 = le16(toc_page, off + 12);
        let host1 = le16(toc_page, off + 14);

        if p_size == 0 || (host0 == SMEM_HOST_INVALID && host1 == SMEM_HOST_INVALID) {
            continue;
        }
        let is_global_or_legacy =
            host0 == SMEM_HOST_GLOBAL || host1 == SMEM_HOST_GLOBAL || (p_offset == 0 && host0 == host1);
        if is_global_or_legacy {
            if !validate_smem_item_bounds(p_offset, p_size, toc_guard_floor) {
                return Err(IpcError::SmemBoundsOverflow);
            }
            continue;
        }
        if !validate_smem_item_bounds(p_offset, p_size, toc_guard_floor) || p_offset < 512 {
            return Err(IpcError::SmemBoundsOverflow);
        }
        let cur_end = p_offset + p_size;
        for &(s0, e0) in &seen_spans[..seen_cnt] {
            if s0 < cur_end && p_offset < e0 {
                return Err(IpcError::SmemBoundsOverflow);
            }
        }
        seen_spans[seen_cnt] = (p_offset, cur_end);
        seen_cnt += 1;

        if (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
            || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS)
        {
            if p_size < SMEM_PART_HDR_SIZE {
                return Err(IpcError::InvalidSmemHeader);
            }
            out.modem_partition_found = true;
            out.modem_part_offset = p_offset as u32;
            out.modem_part_size = p_size as u32;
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

/// Returns `true` if `offset + size` is within `smem_size` without usize overflow.
/// Zero-size items are considered invalid.
pub fn validate_smem_item_bounds(offset: usize, size: usize, smem_size: usize) -> bool {
    size > 0 && offset.checked_add(size).map(|end| end <= smem_size).unwrap_or(false)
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
    if !validate_smem_item_bounds(item_off, item_size, bus.smem_len()) {
        return Err(IpcError::SmemBoundsOverflow);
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
        if padding_data > size {
            return Err(IpcError::InvalidSmemHeader);
        }
        let data_off = cur
            .checked_add(SMEM_PRIV_ENTRY_HDR_SIZE)
            .and_then(|x| x.checked_add(padding_hdr))
            .ok_or(IpcError::InvalidSmemHeader)?;
        let next = data_off.checked_add(size).ok_or(IpcError::InvalidSmemHeader)?;
        if next > limit || !validate_smem_item_bounds(part_off + data_off, size.max(1), bus.smem_len()) {
            return Err(IpcError::SmemBoundsOverflow);
        }
        if item == item_id {
            let payload_len = size - padding_data;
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
    PendingSubsystemStart,
}

impl ModemRuntimeState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::SmemUnavailable => "SMEM UNAVAILABLE",
            Self::ModemOffline => "MODEM OFFLINE",
            Self::ModemOnline => "MODEM ONLINE",
            Self::ModemCrashed(_) => "MODEM CRASHED",
            Self::PendingSubsystemStart => "PENDING SUBSYSTEM START",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemOwnership {
    AblPrebooted,
    IndosPilStarted,
    IndosPilRequired,
    SubsystemStarting,
    Indeterminate,
}

impl ModemOwnership {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AblPrebooted => "ABL PRE-BOOTED",
            Self::IndosPilStarted => "INDOS TZ PAS BOOTED",
            Self::IndosPilRequired => "INDOS PIL REQUIRED",
            Self::SubsystemStarting => "MODEM STARTING",
            Self::Indeterminate => "INDETERMINATE",
        }
    }
}

pub const fn resolve_modem_ownership(
    state: ModemRuntimeState,
    booted_by_indos: bool,
    fw_available: bool,
    pas_supported: bool,
) -> ModemOwnership {
    match state {
        ModemRuntimeState::ModemOnline => {
            if booted_by_indos {
                ModemOwnership::IndosPilStarted
            } else {
                ModemOwnership::AblPrebooted
            }
        }
        ModemRuntimeState::PendingSubsystemStart => ModemOwnership::SubsystemStarting,
        ModemRuntimeState::ModemOffline => {
            if fw_available && pas_supported {
                ModemOwnership::IndosPilRequired
            } else {
                ModemOwnership::Indeterminate
            }
        }
        ModemRuntimeState::Unprobed
        | ModemRuntimeState::SmemUnavailable
        | ModemRuntimeState::ModemCrashed(_) => ModemOwnership::Indeterminate,
    }
}

/// Inspects SMEM global header, `$TOC`, `APPS<->MODEM` partition, SMP2P (`0x1AC`), and GLINK items (`478..480`)
/// to determine whether ABL/earlier stage already booted the modem DSP, whether it is mid-startup, or offline.
pub fn diagnose_smem_state<B: SmemHwBus>(bus: &B) -> &'static str {
    let global = match probe_smem_global_status(bus) {
        Ok(g) => g,
        Err(IpcError::RegionUnmapped) => return "SMEM NOMAP UNMAPPED",
        Err(_) => return "SMEM GLBL HDR ERR",
    };
    let toc = match probe_smem_toc_via_bus(bus) {
        Ok(t) => t,
        Err(IpcError::RegionUnmapped) => return "SMEM NOMAP UNMAPPED",
        Err(IpcError::InvalidSmemHeader) => return "SMEM $TOC NO MAGIC/HDR",
        Err(IpcError::SmemBoundsOverflow) => return "SMEM $TOC BOUNDS/OVLP",
        Err(_) => return "SMEM $TOC READ ERR",
    };
    if !global.initialized && !toc.modem_partition_found {
        return "SMEM UNINIT (HDR!=1)";
    }
    if !toc.modem_partition_found {
        return "SMEM NO APPS<->MODEM";
    }
    if validate_partition_header(bus, toc.modem_part_offset as usize, toc.modem_part_size as usize).is_err() {
        return "SMEM $PRT HDR INVALID";
    }
    "SMEM $TOC OK"
}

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
    if (!global.initialized && !toc.modem_partition_found) || !toc.modem_partition_found {
        return (ModemRuntimeState::SmemUnavailable, toc, Smp2pSummary::empty());
    }

    let part_off = toc.modem_part_offset as usize;
    let part_size = toc.modem_part_size as usize;
    if validate_partition_header(bus, part_off, part_size).is_err() {
        return (ModemRuntimeState::SmemUnavailable, toc, Smp2pSummary::empty());
    }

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
    if let (Ok(desc), Ok(rx)) = (&glink_desc, &rx_fifo) {
        if desc.size >= 16 && rx.size > 0 {
            let rx_head = bus.read_u32(desc.offset + 12).unwrap_or(0) as usize;
            if rx_head > 0 && rx_head < rx.size {
                return (ModemRuntimeState::ModemOnline, toc, smp2p);
            }
        }
    }

    // Distinguish "modem still starting" (modem-side SMP2P or GLINK RX FIFO exists without
    // ready/active frames yet) from "genuinely offline" (valid empty APPS<->MODEM partition).
    if smp2p.valid || rx_fifo.is_ok() {
        return (ModemRuntimeState::PendingSubsystemStart, toc, smp2p);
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
        let desc = alloc_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_XPRT_DESC, 32)?;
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
        let reserve = if self.tx_fifo_len > 128 { 16 } else { 1 };
        Ok(self.tx_fifo_len.saturating_sub(reserve).saturating_sub(used))
    }

    pub fn tx_write<B: SmemHwBus>(&mut self, bus: &mut B, data: &[u8]) -> Result<(), IpcError> {
        let aligned = align8(data.len());
        if aligned == 0 || aligned >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        if self.tx_avail(bus)? < aligned {
            return Err(IpcError::GlinkTxRingFull);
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

    /// Resets stale APPS TX ring indices (`tx_tail=0, tx_head=0`) under TCSR hwlock after SSR/restart
    /// and clears cached RX FIFO attachment so the restarted subsystem can reallocate cleanly.
    pub fn recover_stale_pipes<B: SmemHwBus>(&mut self, bus: &mut B) -> Result<(), IpcError> {
        bus.acquire_hwlock()?;
        bus.dmb_write();
        let w1 = bus.write_u32(self.desc_off, 0);
        let w2 = bus.write_u32(self.desc_off + 4, 0);
        bus.dmb_write();
        bus.release_hwlock();
        w1?;
        w2?;
        self.rx_fifo_off = None;
        self.rx_fifo_len = 0;
        let _ = bus.ring_glink_doorbell();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlinkIntent {
    pub active: bool,
    pub cid: u16,
    pub id: u32,
    pub size: u32,
}

impl GlinkIntent {
    pub const fn empty() -> Self {
        Self {
            active: false,
            cid: 0,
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
    pub remote_signals: u32,
    pub handshake_ticks: u32,
    pub ssr_reset_count: u32,
    pub remote_intents: [GlinkIntent; 16],
    pub local_intents: [GlinkIntent; GLINK_RX_INTENT_COUNT],
    pub next_local_iid: u32,
    pub intent_req_pending: bool,
    pub rx_intent_reqs_handled: u32,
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
            remote_signals: 0,
            handshake_ticks: 0,
            ssr_reset_count: 0,
            remote_intents: [GlinkIntent::empty(); 16],
            local_intents: [GlinkIntent::empty(); GLINK_RX_INTENT_COUNT],
            next_local_iid: (GLINK_RX_INTENT_COUNT + 1) as u32,
            intent_req_pending: false,
            rx_intent_reqs_handled: 0,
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

    /// Resets channel state after remote subsystem restart (GLINK SSR/CLOSE) so handshake can restart cleanly.
    pub fn reset_after_remote_restart(&mut self) {
        self.version_negotiated = false;
        self.version_sent = false;
        self.local_open = false;
        self.local_open_ack = false;
        self.remote_open = false;
        self.remote_closed = true;
        self.rcid = 0;
        self.intents_advertised = false;
        self.remote_signals = 0;
        self.handshake_ticks = 0;
        self.remote_intents = [GlinkIntent::empty(); 16];
        self.local_intents = [GlinkIntent::empty(); GLINK_RX_INTENT_COUNT];
        self.next_local_iid = (GLINK_RX_INTENT_COUNT + 1) as u32;
        self.intent_req_pending = false;
        self.rx_assembly_len = 0;
        self.rx_assembly_expected = 0;
        self.rx_active_iid = 0;
        self.ssr_reset_count = self.ssr_reset_count.wrapping_add(1);
    }

    pub fn send_signals<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        signals: u32,
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        let mut msg = [0u8; 8];
        msg[0..2].copy_from_slice(&GLINK_CMD_SIGNALS.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&signals.to_le_bytes());
        pipe.tx_write(bus, &msg)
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
                cid: self.lcid,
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
        if !self.is_channel_open() {
            self.handshake_ticks = self.handshake_ticks.saturating_add(1);
        }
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

    fn take_remote_intent(&mut self, needed: usize) -> Option<(u32, usize)> {
        // Prefer an active intent matching `"IPCRTR"` (`cid == rcid` or legacy `cid == 0`) with `size >= needed`.
        let mut exact_idx = None;
        let mut best_idx = None;
        let mut best_sz = 0usize;
        for (i, slot) in self.remote_intents.iter().enumerate() {
            if slot.active && slot.size > 0 && (!self.remote_open || slot.cid == 0 || slot.cid == self.rcid) {
                let sz = slot.size as usize;
                if sz >= needed && exact_idx.is_none() {
                    exact_idx = Some(i);
                }
                if sz > best_sz {
                    best_sz = sz;
                    best_idx = Some(i);
                }
            }
        }
        let idx = exact_idx.or(best_idx)?;
        let slot = &mut self.remote_intents[idx];
        slot.active = false;
        Some((slot.id, slot.size as usize))
    }

    /// Respond to a remote `GLINK_CMD_RX_INTENT_REQ` with a freshly allocated `GLINK_CMD_RX_INTENT`
    /// of at least `req_size` bytes plus the required `GLINK_CMD_RX_INTENT_REQ_ACK (granted=1)`.
    pub fn respond_rx_intent_req<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        remote_cid: u16,
        req_size: u32,
    ) -> Result<(), IpcError> {
        let size = req_size.clamp(4096, GLINK_MAX_FRAME_BYTES as u32);
        let iid = self.next_local_iid.max((GLINK_RX_INTENT_COUNT + 1) as u32);
        self.next_local_iid = iid.saturating_add(1);
        if let Some(slot) = self.local_intents.iter_mut().find(|s| !s.active) {
            *slot = GlinkIntent { active: true, cid: self.lcid, id: iid, size };
        }
        let mut msg = [0u8; 16];
        msg[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&1u32.to_le_bytes());
        msg[8..12].copy_from_slice(&size.to_le_bytes());
        msg[12..16].copy_from_slice(&iid.to_le_bytes());
        pipe.tx_write(bus, &msg)?;

        let mut ack = [0u8; 8];
        ack[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT_REQ_ACK.to_le_bytes());
        ack[2..4].copy_from_slice(&remote_cid.to_le_bytes());
        ack[4..8].copy_from_slice(&1u32.to_le_bytes());
        pipe.tx_write(bus, &ack)?;
        self.rx_intent_reqs_handled = self.rx_intent_reqs_handled.saturating_add(1);
        Ok(())
    }

    /// Sends a payload over `"IPCRTR"` using a remote TX intent (`GLINK_CMD_TX_DATA` + `GLINK_CMD_TX_DATA_CONT`
    /// fragmentation if the intent capacity is smaller than `payload.len()`).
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
        let Some((riid, intent_cap)) = self.take_remote_intent(payload.len()) else {
            if !self.intent_req_pending {
                let mut req = [0u8; 8];
                req[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT_REQ.to_le_bytes());
                req[2..4].copy_from_slice(&self.lcid.to_le_bytes());
                req[4..8].copy_from_slice(&(payload.len().max(2048) as u32).to_le_bytes());
                let _ = pipe.tx_write(bus, &req);
                self.intent_req_pending = true;
            }
            return Err(IpcError::WouldBlock);
        };
        self.intent_req_pending = false;
        let mut sent = 0usize;
        let mut is_first = true;
        while sent < payload.len() {
            let chunk_cap = intent_cap.clamp(64, GLINK_MAX_FRAME_BYTES);
            let chunk = (payload.len() - sent).min(chunk_cap);
            let left = payload.len() - sent - chunk;
            let cmd = if is_first { GLINK_CMD_TX_DATA } else { GLINK_CMD_TX_DATA_CONT };
            let mut frame = [0u8; 16 + GLINK_MAX_FRAME_BYTES];
            frame[0..2].copy_from_slice(&cmd.to_le_bytes());
            frame[2..4].copy_from_slice(&self.lcid.to_le_bytes());
            frame[4..8].copy_from_slice(&riid.to_le_bytes());
            frame[8..12].copy_from_slice(&(chunk as u32).to_le_bytes());
            frame[12..16].copy_from_slice(&(left as u32).to_le_bytes());
            frame[16..16 + chunk].copy_from_slice(&payload[sent..sent + chunk]);
            pipe.tx_write(bus, &frame[..16 + chunk])?;
            sent += chunk;
            is_first = false;
        }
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
                    if param1 == 0 {
                        return Err(IpcError::GlinkVersionMismatch);
                    }
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_VERSION_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.min(GLINK_PROTO_VERSION).to_le_bytes());
                    ack[4..8].copy_from_slice(&0u32.to_le_bytes());
                    pipe.tx_write(bus, &ack)?;
                    self.version_negotiated = true;
                }
                GLINK_CMD_VERSION_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    if param1 < 1 || param1 > GLINK_PROTO_VERSION {
                        return Err(IpcError::GlinkVersionMismatch);
                    }
                    self.version_negotiated = true;
                }
                GLINK_CMD_OPEN => {
                    let name_len = param2 as usize;
                    if param1 == 0 || name_len == 0 || name_len > 64 {
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 8 + align8(name_len);
                    if avail < frame_len {
                        break;
                    }
                    let mut name_buf = [0u8; 64];
                    pipe.rx_peek(bus, 8, &mut name_buf[..name_len])?;
                    pipe.rx_advance(bus, frame_len)?;
                    let trimmed = name_buf[..name_len].split(|&b| b == 0).next().unwrap_or(&[]);
                    let is_ipcrtr = trimmed == b"IPCRTR";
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
                    if !self.local_open || param1 != self.lcid {
                        return Err(IpcError::InvalidFrame);
                    }
                    self.local_open_ack = true;
                }
                GLINK_CMD_CLOSE => {
                    pipe.rx_advance(bus, 8)?;
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_CLOSE_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.to_le_bytes());
                    let _ = pipe.tx_write(bus, &ack);
                    if param1 == self.rcid && self.remote_open {
                        self.reset_after_remote_restart();
                        return Err(IpcError::GlinkRemoteRestart);
                    }
                }
                GLINK_CMD_CLOSE_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    self.local_open = false;
                    self.local_open_ack = false;
                }
                GLINK_CMD_RX_INTENT => {
                    let raw_count = (param2 as usize).min(256);
                    let frame_len = 8 + raw_count * 8;
                    if avail < frame_len {
                        break;
                    }
                    let mut entry = [0u8; 8];
                    let accept_channel = !self.remote_open || param1 == self.rcid;
                    for i in 0..raw_count {
                        pipe.rx_peek(bus, 8 + i * 8, &mut entry)?;
                        if !accept_channel {
                            continue;
                        }
                        let size = le32(&entry, 0);
                        let iid = le32(&entry, 4);
                        if size > 0 && iid != 0 {
                            if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == iid && s.cid == param1) {
                                slot.active = true;
                                slot.size = size;
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active && s.id == 0) {
                                *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                                *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                            } else if self.remote_open && param1 == self.rcid {
                                // Evict stale pre-open intent from another GLINK channel so IPCRTR never starves.
                                if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.cid != self.rcid) {
                                    *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                                }
                            }
                        }
                    }
                    pipe.rx_advance(bus, frame_len)?;
                }
                GLINK_CMD_RX_DONE | GLINK_CMD_RX_DONE_W_REUSE => {
                    pipe.rx_advance(bus, 8)?;
                    if param2 != 0 && (!self.remote_open || param1 == self.rcid) {
                        if cmd == GLINK_CMD_RX_DONE_W_REUSE {
                            if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == param2 && (s.cid == 0 || s.cid == param1)) {
                                slot.active = true;
                                slot.cid = param1;
                                if slot.size == 0 {
                                    slot.size = GLINK_MAX_FRAME_BYTES as u32;
                                }
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active && s.id == 0) {
                                *slot = GlinkIntent {
                                    active: true,
                                    cid: param1,
                                    id: param2,
                                    size: GLINK_MAX_FRAME_BYTES as u32,
                                };
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                                *slot = GlinkIntent {
                                    active: true,
                                    cid: param1,
                                    id: param2,
                                    size: GLINK_MAX_FRAME_BYTES as u32,
                                };
                            }
                        } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == param2 && (s.cid == 0 || s.cid == param1)) {
                            *slot = GlinkIntent::empty();
                        }
                    }
                }
                GLINK_CMD_RX_INTENT_REQ => {
                    pipe.rx_advance(bus, 8)?;
                    if self.remote_open && param1 == self.rcid {
                        let _ = self.respond_rx_intent_req(bus, pipe, param1, param2);
                    }
                }
                GLINK_CMD_RX_INTENT_REQ_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    self.intent_req_pending = false;
                }
                GLINK_CMD_TX_DATA | GLINK_CMD_TX_DATA_CONT | 10 | 16 => {
                    if avail < 16 {
                        break;
                    }
                    let mut dhdr = [0u8; 8];
                    pipe.rx_peek(bus, 8, &mut dhdr)?;
                    let chunk_size = le32(&dhdr, 0) as usize;
                    let left_size = le32(&dhdr, 4) as usize;
                    let total_need = chunk_size.checked_add(left_size);
                    if chunk_size == 0 {
                        let _ = pipe.rx_advance(bus, 16);
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 16 + align8(chunk_size);
                    if chunk_size > GLINK_MAX_FRAME_BYTES || total_need.map_or(true, |t| t > GLINK_MAX_FRAME_BYTES) {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        if avail >= frame_len {
                            pipe.rx_advance(bus, frame_len)?;
                        }
                        return Err(IpcError::InvalidFrame);
                    }
                    if avail < frame_len {
                        break;
                    }
                    if cmd == 10 || cmd == 16 || !self.is_channel_open() || (self.remote_open && self.rcid != 0 && param1 != self.rcid) {
                        pipe.rx_advance(bus, frame_len)?;
                        processed += 1;
                        continue;
                    }
                    if cmd == GLINK_CMD_TX_DATA {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = chunk_size + left_size;
                        self.rx_active_iid = param2;
                    } else {
                        if self.rx_assembly_expected == 0
                            || param2 != self.rx_active_iid
                            || self.rx_assembly_len + chunk_size + left_size != self.rx_assembly_expected
                        {
                            self.rx_assembly_len = 0;
                            self.rx_assembly_expected = 0;
                            pipe.rx_advance(bus, frame_len)?;
                            return Err(IpcError::InvalidFrame);
                        }
                    }
                    if self.rx_assembly_len + chunk_size > self.rx_assembly.len() {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        pipe.rx_advance(bus, frame_len)?;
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
                    pipe.rx_advance(bus, 8)?;
                    if !self.remote_open || param1 == self.rcid {
                        self.remote_signals = param2;
                    }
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
        let pkt_type = le32(raw, 4);
        if ver != QRTR_PROTO_VER_1 || pkt_type == 0 || pkt_type > QRTR_TYPE_RESUME_TX {
            return None;
        }
        let hdr = Self {
            version: ver as u8,
            pkt_type: pkt_type as u8,
            src_node: le32(raw, 8),
            src_port: le32(raw, 12),
            size: le32(raw, 20),
            dst_node: le32(raw, 24),
            dst_port: le32(raw, 28),
        };
        if hdr.pkt_type as u32 == QRTR_TYPE_DATA && (hdr.src_port == 0 || hdr.dst_port == 0) {
            return None;
        }
        Some(hdr)
    }

    pub fn decode_checked(raw: &[u8]) -> Result<Self, IpcError> {
        let hdr = Self::decode(raw).ok_or(IpcError::QrtrMalformedPacket)?;
        let need = 32usize.checked_add(hdr.size as usize).ok_or(IpcError::QrtrMalformedPacket)?;
        if need > raw.len() || (hdr.size as usize) > GLINK_MAX_FRAME_BYTES {
            return Err(IpcError::QrtrMalformedPacket);
        }
        Ok(hdr)
    }

    pub fn packet_has_confirm_rx(raw: &[u8]) -> bool {
        raw.len() >= 20 && le32(raw, 16) != 0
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
        let hdr = QrtrPacketHeader::decode_checked(pkt)?;
        let body = &pkt[32..32 + (hdr.size as usize)];
        if body.len() < 4 {
            if hdr.pkt_type as u32 == QRTR_TYPE_HELLO && hdr.src_port == QRTR_PORT_CTRL {
                self.glink_ipcrtr_open = true;
                if matches!(
                    self.stage,
                    ModemWlanStage::ModemOnlineWaitingGlink | ModemWlanStage::SmemTocValidModemOffline
                ) {
                    self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
                }
                return Ok(());
            } else if hdr.pkt_type as u32 == QRTR_TYPE_BYE {
                self.wlfw_endpoint.online = false;
                self.servreg_wlan_pd_up = false;
                self.glink_ipcrtr_open = false;
                self.stage = ModemWlanStage::SmemTocValidModemOffline;
                return Err(IpcError::SsrRestart);
            }
            return Err(IpcError::QrtrMalformedPacket);
        }
        let cmd = le32(body, 0);
        if cmd == QRTR_TYPE_NEW_SERVER {
            if body.len() < 20 {
                return Err(IpcError::QrtrMalformedPacket);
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
                return Err(IpcError::QrtrMalformedPacket);
            }
            let svc = le32(body, 4);
            if svc == QMI_WLFW_SERVICE_ID {
                self.wlfw_endpoint.online = false;
                self.stage = ModemWlanStage::GlinkIpcrtrOpenWaitingWlfw;
                return Err(IpcError::QrtrServiceLost);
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
    pub buf: [u8; 1600],
    pub len: usize,
}

impl QmiTlvWriter {
    pub const fn new() -> Self {
        Self {
            buf: [0u8; 1600],
            len: QmiHeader::SIZE,
        }
    }

    pub fn push_var_u16_len_bytes(&mut self, tlv_type: u8, data: &[u8]) -> Result<(), IpcError> {
        let val_len = 2 + data.len();
        let need = 3 + val_len;
        if self.len + need > self.buf.len() || val_len > u16::MAX as usize {
            return Err(IpcError::InvalidFrame);
        }
        self.buf[self.len] = tlv_type;
        self.buf[self.len + 1..self.len + 3].copy_from_slice(&(val_len as u16).to_le_bytes());
        self.buf[self.len + 3..self.len + 5].copy_from_slice(&(data.len() as u16).to_le_bytes());
        self.buf[self.len + 5..self.len + 5 + data.len()].copy_from_slice(data);
        self.len += need;
        Ok(())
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
        let reader = Self { body };
        reader.validate_all()?;
        Ok((hdr, reader))
    }

    /// Walks the entire TLV stream to ensure zero truncated headers or overflowing lengths.
    pub fn validate_all(&self) -> Result<(), IpcError> {
        let mut pos = 0usize;
        while pos < self.body.len() {
            if pos + 3 > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            let tlen = le16(self.body, pos + 1) as usize;
            let end = pos.checked_add(3).and_then(|x| x.checked_add(tlen)).ok_or(IpcError::QmiDecodeFailed)?;
            if end > self.body.len() {
                return Err(IpcError::QmiDecodeFailed);
            }
            pos = end;
        }
        Ok(())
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

pub const QMI_WLFW_CAL_REPORT_REQ_V01: u16 = 0x0026;
pub const QMI_WLFW_CAL_DOWNLOAD_REQ_V01: u16 = 0x0027;
pub const QMI_WLFW_INITIATE_CAL_DOWNLOAD_IND_V01: u16 = 0x0028;
pub const QMI_WLFW_INITIATE_CAL_UPDATE_IND_V01: u16 = 0x002A;
pub const QMI_WLFW_MSA_READY_IND_V01: u16 = 0x002B;
pub const QMI_WLFW_PIN_CONNECT_RESULT_IND_V01: u16 = 0x002C;
pub const QMI_WLFW_INI_REQ_V01: u16 = 0x002F;
pub const QMI_WLFW_HOST_CAP_REQ_V01: u16 = 0x0034;
pub const QMI_WLFW_FW_INIT_DONE_IND_V01: u16 = 0x0038;
pub const QMI_WLFW_XO_CAL_IND_V01: u16 = 0x003D;

pub const QMI_ERR_MALFORMED_MSG_V01: u16 = 1;
pub const QMI_ERR_NOT_SUPPORTED_V01: u16 = 94;
pub const ATH10K_QMI_CLIENT_ID: u32 = 0x4b4e_454c;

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
    HostCapSent,
    HostCapDone,
    CapSent,
    CapReceived,
    BdfSent,
    BdfDone,
    CalReportSent,
    MsaInfoSent,
    MsaInfoAcked,
    MsaReadySent,
    MsaReadyAcked,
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
            if self.last_txn_id != 0 && hdr.txn_id != self.last_txn_id {
                return Err(IpcError::QmiTxnMismatch);
            }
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
    pub pending_msg_id: u16,
    pub poll_ticks: u16,
    pub retry_count: u8,
    pub fw_ready_ind_received: bool,
    pub msa_ready_ind_received: bool,
    pub msa_setup_done: bool,
    pub host_cap_done: bool,
    pub host_cap_8bit: bool,
    pub cal_report_done: bool,
    pub use_real_hw_seq: bool,
    pub msa_wait_ticks: u16,
    pub last_qmi_error: u16,
    pub bdf_offset: u32,
    pub bdf_last_offset: u32,
    pub bdf_seg_id: u32,
    pub bdf_total_len: u32,
}

impl QmiWlfwClient {
    pub const MAX_RETRIES: u8 = 3;
    pub const RETRY_POLL_THRESHOLD: u16 = 16;
    pub const BDF_CHUNK_BYTES: usize = 1024;
    pub const MSA_READY_IND_FALLBACK_TICKS: u16 = 48;

    pub const fn new(msa_addr: u64, msa_size: u32) -> Self {
        Self {
            stage: WlfwClientStage::WaitingService,
            caps: WlfwCapabilities::empty(),
            msa_addr,
            msa_size,
            next_txn_id: 1,
            pending_txn_id: 0,
            pending_msg_id: 0,
            poll_ticks: 0,
            retry_count: 0,
            fw_ready_ind_received: false,
            msa_ready_ind_received: false,
            msa_setup_done: false,
            host_cap_done: false,
            host_cap_8bit: false,
            cal_report_done: false,
            use_real_hw_seq: false,
            msa_wait_ticks: 0,
            last_qmi_error: 0,
            bdf_offset: 0,
            bdf_last_offset: 0,
            bdf_seg_id: 0,
            bdf_total_len: 0,
        }
    }

    fn alloc_txn(&mut self, msg_id: u16) -> u16 {
        let id = self.next_txn_id.max(1);
        self.next_txn_id = self.next_txn_id.wrapping_add(1).max(1);
        self.pending_txn_id = id;
        self.pending_msg_id = msg_id;
        self.poll_ticks = 0;
        id
    }

    /// Returns `Ok(true)` if caller should retry current stage request,
    /// `Ok(false)` if still within grace window, or `Err(QmiTimeout)` after `MAX_RETRIES`.
    pub fn tick_poll_timeout(&mut self) -> Result<bool, IpcError> {
        if self.stage == WlfwClientStage::CapReceived && self.use_real_hw_seq && !self.msa_ready_ind_received {
            self.msa_wait_ticks = self.msa_wait_ticks.saturating_add(1);
        }
        let awaiting_resp = matches!(
            self.stage,
            WlfwClientStage::IndRegisterSent
                | WlfwClientStage::HostCapSent
                | WlfwClientStage::CapSent
                | WlfwClientStage::BdfSent
                | WlfwClientStage::CalReportSent
                | WlfwClientStage::MsaInfoSent
                | WlfwClientStage::MsaReadySent
                | WlfwClientStage::WlanCfgSent
                | WlfwClientStage::WlanModeSent
        );
        if !awaiting_resp {
            return Ok(false);
        }
        self.poll_ticks = self.poll_ticks.saturating_add(1);
        if self.poll_ticks < Self::RETRY_POLL_THRESHOLD {
            return Ok(false);
        }
        self.poll_ticks = 0;
        if self.retry_count >= Self::MAX_RETRIES {
            self.stage = WlfwClientStage::Error(0xFFFE);
            return Err(IpcError::QmiTimeout);
        }
        self.retry_count += 1;
        // Rewind to pre-send state so step_tx retransmits the step with a fresh txn_id
        self.stage = match self.stage {
            WlfwClientStage::IndRegisterSent => WlfwClientStage::WaitingService,
            WlfwClientStage::HostCapSent => WlfwClientStage::IndRegistered,
            WlfwClientStage::CapSent => {
                if self.msa_setup_done {
                    WlfwClientStage::MsaReadyAcked
                } else {
                    WlfwClientStage::IndRegistered
                }
            }
            WlfwClientStage::BdfSent => {
                self.bdf_offset = self.bdf_last_offset;
                self.bdf_seg_id = self.bdf_seg_id.saturating_sub(1);
                WlfwClientStage::CapReceived
            }
            WlfwClientStage::CalReportSent => WlfwClientStage::BdfDone,
            WlfwClientStage::MsaInfoSent => {
                if self.host_cap_done {
                    WlfwClientStage::HostCapDone
                } else if self.bdf_total_len > 0 {
                    WlfwClientStage::BdfDone
                } else {
                    WlfwClientStage::CapReceived
                }
            }
            WlfwClientStage::MsaReadySent => WlfwClientStage::MsaInfoAcked,
            WlfwClientStage::WlanCfgSent => WlfwClientStage::WaitingFwReadyInd,
            WlfwClientStage::WlanModeSent => WlfwClientStage::WlanCfgAcked,
            other => other,
        };
        Ok(true)
    }

    /// Recovers from `WlfwClientStage::Error` after a QMI timeout or protocol error.
    /// Resets the client to `WaitingService` with fresh transaction state so
    /// `step_tx` can restart the WLFW service discovery sequence cleanly.
    /// Does not touch `next_txn_id` (monotonically increasing to avoid txn ID reuse).
    pub fn reset(&mut self) {
        self.stage = WlfwClientStage::WaitingService;
        self.pending_txn_id = 0;
        self.pending_msg_id = 0;
        self.poll_ticks = 0;
        self.retry_count = 0;
        self.fw_ready_ind_received = false;
        self.msa_ready_ind_received = false;
        self.msa_setup_done = false;
        self.host_cap_done = false;
        self.host_cap_8bit = false;
        self.cal_report_done = false;
        self.use_real_hw_seq = false;
        self.msa_wait_ticks = 0;
        self.last_qmi_error = 0;
        self.bdf_offset = 0;
        self.bdf_last_offset = 0;
        self.bdf_seg_id = 0;
        self.bdf_total_len = 0;
        self.caps = WlfwCapabilities::empty();
    }

    pub fn build_ind_register_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_IND_REGISTER_REQ_V01);
        let mut w = QmiTlvWriter::new();
        // Match Linux `wlfw_ind_register_req_msg_v01_ei` exact TLV IDs:
        // 0x10 fw_ready_enable, 0x11 cal_download, 0x12 cal_update, 0x13 msa_ready, 0x14 pin_connect_result, 0x15 client_id
        w.push_u8(0x10, 1)?;
        w.push_u8(0x11, 1)?;
        w.push_u8(0x12, 1)?;
        w.push_u8(0x13, 1)?;
        w.push_u8(0x14, 1)?;
        w.push_u32(0x15, ATH10K_QMI_CLIENT_ID)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_IND_REGISTER_REQ_V01);
        self.stage = WlfwClientStage::IndRegisterSent;
        Ok(w)
    }

    pub fn build_host_cap_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_HOST_CAP_REQ_V01);
        let mut w = QmiTlvWriter::new();
        if self.host_cap_8bit {
            w.push_u8(0x10, 0)?; // daemon_support = 0 (8-bit quirk)
        } else {
            w.push_u32(0x10, 0)?; // daemon_support = 0
        }
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_HOST_CAP_REQ_V01);
        self.stage = WlfwClientStage::HostCapSent;
        Ok(w)
    }

    pub fn build_cap_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_CAP_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_CAP_REQ_V01);
        self.stage = WlfwClientStage::CapSent;
        Ok(w)
    }

    pub fn build_bdf_download_req(&mut self, bdf: &[u8]) -> Result<QmiTlvWriter, IpcError> {
        let start = self.bdf_offset as usize;
        if start >= bdf.len() {
            return Err(IpcError::InvalidFrame);
        }
        let end_off = (start + Self::BDF_CHUNK_BYTES).min(bdf.len());
        let chunk = &bdf[start..end_off];
        let is_end = u8::from(end_off >= bdf.len());
        let is_elf = bdf.len() >= 4 && &bdf[0..4] == b"\x7FELF";

        let txn = self.alloc_txn(QMI_WLFW_BDF_DOWNLOAD_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 1)?; // valid = true
        w.push_u32(0x10, 0)?; // file_id = 0 (matches Linux ath10k_qmi_bdf_dnld_send_sync)
        w.push_u32(0x11, bdf.len() as u32)?; // total_size
        w.push_u32(0x12, self.bdf_seg_id)?; // seg_id
        w.push_var_u16_len_bytes(0x13, chunk)?; // data_len (u16) + data[]
        w.push_u8(0x14, is_end)?; // end flag
        w.push_u8(0x15, u8::from(is_elf))?; // bdf_type: 0=BIN, 1=ELF
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_BDF_DOWNLOAD_REQ_V01);

        self.bdf_total_len = bdf.len() as u32;
        self.bdf_last_offset = start as u32;
        self.bdf_offset = end_off as u32;
        self.bdf_seg_id = self.bdf_seg_id.saturating_add(1);
        self.stage = WlfwClientStage::BdfSent;
        Ok(w)
    }

    pub fn build_cal_report_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_CAL_REPORT_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u8(0x01, 0)?; // meta_data_len = 0 (no host-cached cal files)
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_CAL_REPORT_REQ_V01);
        self.stage = WlfwClientStage::CalReportSent;
        Ok(w)
    }

    pub fn build_msa_info_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        if self.msa_addr == 0 || self.msa_size == 0 {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let txn = self.alloc_txn(QMI_WLFW_MSA_INFO_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u64(0x01, self.msa_addr)?;
        w.push_u32(0x02, self.msa_size)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_INFO_REQ_V01);
        self.stage = WlfwClientStage::MsaInfoSent;
        Ok(w)
    }

    pub fn build_msa_ready_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_MSA_READY_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_MSA_READY_REQ_V01);
        self.stage = WlfwClientStage::MsaReadySent;
        Ok(w)
    }

    pub fn build_wlan_cfg_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_WLAN_CFG_REQ_V01);
        let mut w = QmiTlvWriter::new();
        // Matches Linux `drivers/net/wireless/ath/ath10k/snoc.c::target_ce_config_wlan`:
        // PIPEDIR_IN = 1 (target->host), PIPEDIR_OUT = 2 (host->target), PIPEDIR_INOUT = 3, CE_ATTR_DIS_INTR = 8
        let ce_pipes: [(u32, u32, u32, u32, u32); 12] = [
            (0, 2, 32, 2048, 0),    // CE0: HTC ctrl TX (PIPEDIR_OUT=2)
            (1, 1, 32, 2048, 0),    // CE1: HTT RX + HTC ctrl (PIPEDIR_IN=1)
            (2, 1, 64, 2048, 0),    // CE2: WMI Event + HTC Ready RX (PIPEDIR_IN=1)
            (3, 2, 32, 2048, 0),    // CE3: WMI Cmd TX (PIPEDIR_OUT=2)
            (4, 2, 256, 256, 8),    // CE4: HTT Data TX (PIPEDIR_OUT=2, DIS_INTR=8)
            (5, 2, 1024, 64, 8),    // CE5: HIF->HTT (PIPEDIR_OUT=2, DIS_INTR=8)
            (6, 3, 32, 16384, 0),   // CE6: Target hif_memcpy (PIPEDIR_INOUT=3)
            (7, 4, 0, 0, 8),        // CE7: Host-only (DIS_INTR=8)
            (8, 1, 32, 2048, 0),    // CE8: Target->uMC (PIPEDIR_IN=1)
            (9, 1, 32, 2048, 0),    // CE9: HTT RX (PIPEDIR_IN=1)
            (10, 1, 32, 2048, 0),   // CE10: HTT RX (PIPEDIR_IN=1)
            (11, 1, 32, 2048, 0),   // CE11: PKTLOG/qcache (PIPEDIR_IN=1)
        ];
        let mut tgt_cfg = [0u8; 1 + 12 * 20];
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
        // TLV 0x12: `target_service_to_ce_map_wlan` (Linux `snoc.c` exact table: PIPEDIR_IN=1, PIPEDIR_OUT=2)
        let svc_map: [(u32, u32, u32); 20] = [
            (0x0104, 2, 3), // WMI_DATA_VO OUT -> CE3
            (0x0104, 1, 2), // WMI_DATA_VO IN  -> CE2
            (0x0102, 2, 3), // WMI_DATA_BK OUT -> CE3
            (0x0102, 1, 2), // WMI_DATA_BK IN  -> CE2
            (0x0101, 2, 3), // WMI_DATA_BE OUT -> CE3
            (0x0101, 1, 2), // WMI_DATA_BE IN  -> CE2
            (0x0103, 2, 3), // WMI_DATA_VI OUT -> CE3
            (0x0103, 1, 2), // WMI_DATA_VI IN  -> CE2
            (0x0100, 2, 3), // WMI_CONTROL OUT -> CE3
            (0x0100, 1, 2), // WMI_CONTROL IN  -> CE2
            (0x0001, 2, 0), // RSVD_CTRL OUT   -> CE0
            (0x0001, 1, 2), // RSVD_CTRL IN    -> CE2
            (0xFE00, 2, 0), // TEST_RAW OUT    -> CE0
            (0xFE00, 1, 2), // TEST_RAW IN     -> CE2
            (0x0300, 2, 4), // HTT_DATA OUT    -> CE4
            (0x0300, 1, 1), // HTT_DATA IN     -> CE1
            (0xFE00, 2, 5), // TEST_RAW OUT    -> CE5
            (0x0301, 1, 9), // HTT_DATA2 IN    -> CE9
            (0x0302, 1, 10), // HTT_DATA3 IN   -> CE10
            (0x0600, 1, 11), // HTT_LOG IN     -> CE11
        ];
        let mut svc_cfg = [0u8; 1 + 20 * 12];
        svc_cfg[0] = svc_map.len() as u8;
        for (i, &(sid, dir, pipe)) in svc_map.iter().enumerate() {
            let off = 1 + i * 12;
            svc_cfg[off..off + 4].copy_from_slice(&sid.to_le_bytes());
            svc_cfg[off + 4..off + 8].copy_from_slice(&dir.to_le_bytes());
            svc_cfg[off + 8..off + 12].copy_from_slice(&pipe.to_le_bytes());
        }
        w.push_tlv(0x12, &svc_cfg)?;
        // TLV 0x13: `target_shadow_reg_cfg_map` (ce_id: u16, reg_offset: u16)
        let shadow_regs: [(u16, u16); 12] = [
            (0, 0x3C), (3, 0x3C), (4, 0x3C), (5, 0x3C), (7, 0x3C),
            (1, 0x40), (2, 0x40), (7, 0x40), (8, 0x40), (9, 0x40), (10, 0x40), (11, 0x40),
        ];
        let mut shadow_cfg = [0u8; 1 + 12 * 4];
        shadow_cfg[0] = shadow_regs.len() as u8;
        for (i, &(ce_id, reg_off)) in shadow_regs.iter().enumerate() {
            let off = 1 + i * 4;
            shadow_cfg[off..off + 2].copy_from_slice(&ce_id.to_le_bytes());
            shadow_cfg[off + 2..off + 4].copy_from_slice(&reg_off.to_le_bytes());
        }
        w.push_tlv(0x13, &shadow_cfg)?;
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_CFG_REQ_V01);
        self.stage = WlfwClientStage::WlanCfgSent;
        Ok(w)
    }

    pub fn build_wlan_mode_mission_req(&mut self) -> Result<QmiTlvWriter, IpcError> {
        let txn = self.alloc_txn(QMI_WLFW_WLAN_MODE_REQ_V01);
        let mut w = QmiTlvWriter::new();
        w.push_u32(0x01, 0)?; // QMI_WLFW_MISSION_V01 = 0
        w.finish(QMI_FLAG_REQUEST, txn, QMI_WLFW_WLAN_MODE_REQ_V01);
        self.stage = WlfwClientStage::WlanModeSent;
        Ok(w)
    }

    pub fn handle_qmi_rx(&mut self, pkt: &[u8]) -> Result<(), IpcError> {
        let (hdr, reader) = QmiTlvReader::from_qmi_packet(pkt)?;
        if hdr.ctl_flags == QMI_FLAG_INDICATION {
            match hdr.msg_id {
                QMI_WLFW_FW_READY_IND_V01 => {
                    self.fw_ready_ind_received = true;
                    self.poll_ticks = 0;
                    return Ok(());
                }
                QMI_WLFW_MSA_READY_IND_V01 => {
                    self.msa_ready_ind_received = true;
                    self.poll_ticks = 0;
                    return Ok(());
                }
                QMI_WLFW_PIN_CONNECT_RESULT_IND_V01
                | QMI_WLFW_INITIATE_CAL_DOWNLOAD_IND_V01
                | QMI_WLFW_INITIATE_CAL_UPDATE_IND_V01
                | QMI_WLFW_FW_INIT_DONE_IND_V01
                | QMI_WLFW_XO_CAL_IND_V01 => {
                    return Ok(());
                }
                _ => return Err(IpcError::QmiDecodeFailed),
            }
        }
        if hdr.ctl_flags != QMI_FLAG_RESPONSE {
            return Err(IpcError::QmiDecodeFailed);
        }
        if self.pending_txn_id == 0 || hdr.txn_id != self.pending_txn_id {
            return Err(IpcError::QmiTxnMismatch);
        }
        if hdr.msg_id != self.pending_msg_id {
            return Err(IpcError::QmiDecodeFailed);
        }
        self.poll_ticks = 0;
        self.retry_count = 0;
        if let Err(err_code) = reader.check_result_tlv() {
            if hdr.msg_id == QMI_WLFW_HOST_CAP_REQ_V01 && self.stage == WlfwClientStage::HostCapSent {
                if err_code == QMI_ERR_MALFORMED_MSG_V01 && !self.host_cap_8bit {
                    self.host_cap_8bit = true;
                    self.stage = WlfwClientStage::IndRegistered;
                    return Ok(());
                }
                if err_code == QMI_ERR_NOT_SUPPORTED_V01 {
                    self.host_cap_done = true;
                    self.stage = WlfwClientStage::HostCapDone;
                    return Ok(());
                }
            }
            if hdr.msg_id == QMI_WLFW_BDF_DOWNLOAD_REQ_V01
                && self.stage == WlfwClientStage::BdfSent
                && self.bdf_offset >= self.bdf_total_len
                && (err_code == QMI_ERR_MALFORMED_MSG_V01 || err_code == 71)
            {
                self.stage = WlfwClientStage::BdfDone;
                return Ok(());
            }
            self.last_qmi_error = err_code;
            self.stage = WlfwClientStage::Error(err_code);
            return Err(IpcError::QmiDecodeFailed);
        }
        match hdr.msg_id {
            QMI_WLFW_IND_REGISTER_REQ_V01 if self.stage == WlfwClientStage::IndRegisterSent => {
                if let Ok(Some(st)) = reader.find(0x10) {
                    if !st.is_empty() && (st[0] & 0x01) != 0 {
                        self.fw_ready_ind_received = true;
                    }
                }
                self.stage = WlfwClientStage::IndRegistered;
            }
            QMI_WLFW_HOST_CAP_REQ_V01 if self.stage == WlfwClientStage::HostCapSent => {
                self.host_cap_done = true;
                self.stage = WlfwClientStage::HostCapDone;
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
            QMI_WLFW_BDF_DOWNLOAD_REQ_V01 if self.stage == WlfwClientStage::BdfSent => {
                if self.bdf_offset < self.bdf_total_len {
                    self.stage = WlfwClientStage::CapReceived;
                } else {
                    self.stage = WlfwClientStage::BdfDone;
                }
            }
            QMI_WLFW_CAL_REPORT_REQ_V01 if self.stage == WlfwClientStage::CalReportSent => {
                self.cal_report_done = true;
                self.stage = WlfwClientStage::WaitingFwReadyInd;
            }
            QMI_WLFW_MSA_INFO_REQ_V01 if self.stage == WlfwClientStage::MsaInfoSent => {
                self.stage = WlfwClientStage::MsaInfoAcked;
            }
            QMI_WLFW_MSA_READY_REQ_V01 if self.stage == WlfwClientStage::MsaReadySent => {
                self.msa_setup_done = true;
                if self.use_real_hw_seq && !self.caps.valid {
                    self.stage = WlfwClientStage::MsaReadyAcked;
                } else {
                    self.stage = WlfwClientStage::WaitingFwReadyInd;
                }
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
    pub post_hello_sync_done: bool,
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
            lookups_sent: false,
            post_hello_sync_done: false,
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
                    self.post_hello_sync_done = false;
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
        if !self.lookups_sent {
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_SERVREG_SERVICE_ID, 0)?;
            self.send_ctrl_cmd(bus, glink, pipe, QRTR_TYPE_NEW_LOOKUP, QMI_WLFW_SERVICE_ID, 0)?;
            self.lookups_sent = true;
            return Ok(());
        }
        if self.hello_received && !self.post_hello_sync_done {
            self.post_hello_sync_done = true;
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_HELLO, 0, 0);
            let _ = self.send_ctrl_cmd_to(
                bus,
                glink,
                pipe,
                self.remote_node_id,
                QRTR_TYPE_NEW_LOOKUP,
                QMI_SERVREG_SERVICE_ID,
                0,
            );
            let _ = self.send_ctrl_cmd_to(
                bus,
                glink,
                pipe,
                self.remote_node_id,
                QRTR_TYPE_NEW_LOOKUP,
                QMI_WLFW_SERVICE_ID,
                0,
            );
            return Ok(());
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
        if !glink.is_channel_open() || !self.hello_sent {
            return Ok(());
        }
        if !self.modem_qmi.lookups_sent {
            self.modem_qmi.lookups_sent = true;
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_DMS_SERVICE_ID, 0);
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_UIM_SERVICE_ID, 0);
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_NAS_SERVICE_ID, 0);
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_LOC_SERVICE_ID, 0);
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_VOICE_SERVICE_ID, 0);
            let _ = self.send_ctrl_cmd_to(bus, glink, pipe, self.remote_node_id, QRTR_TYPE_NEW_LOOKUP, QMI_WMS_SERVICE_ID, 0);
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
    /// Tears down TZ PAS state ONLY if IndOS's own in-progress PIL boot fails after INIT_IMAGE.
    fn pas_shutdown_on_failure(&mut self, _pas_id: u64) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemBootAction {
    SkippedAlreadyOnline,
    DeferredStillStarting,
    SmemUnavailable,
    ModemCrashed(u32),
    BootedViaTzPas { segments_loaded: u16, bytes_loaded: usize },
}

/// Validates that the reserved modem carveout `[phys_base .. phys_base + size)` is page-aligned
/// and does not overlap kernel DRAM, SMEM, or WCN3990 WLAN MSA regions.
pub const fn validate_modem_carveout_bounds(phys_base: u64, size: u64) -> bool {
    if phys_base == 0 || size == 0 || (phys_base & 0xFFF) != 0 || (size & 0xFFF) != 0 {
        return false;
    }
    let Some(end) = phys_base.checked_add(size) else {
        return false;
    };
    if size > HANOIP_MODEM_REGION_SIZE as u64 {
        return false;
    }
    // Must stay inside reserved carveout [HANOIP_MODEM_REGION_PHYS_BASE .. +HANOIP_MODEM_REGION_SIZE)
    let allowed_base = HANOIP_MODEM_REGION_PHYS_BASE as u64;
    let allowed_end = allowed_base + HANOIP_MODEM_REGION_SIZE as u64;
    if phys_base < allowed_base || end > allowed_end {
        return false;
    }
    // Explicitly assert disjointness from SMEM and WLAN MSA
    let smem_base = HANOIP_SMEM_PHYS_BASE as u64;
    let smem_end = smem_base + HANOIP_SMEM_PHYS_SIZE as u64;
    let msa_base = HANOIP_WLAN_MSA_PHYS_BASE as u64;
    let msa_end = msa_base + HANOIP_WLAN_MSA_SIZE as u64;
    !(smem_base < end && phys_base < smem_end) && !(msa_base < end && phys_base < msa_end)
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
        (min_paddr as u64) & !0xFFF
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
        ModemRuntimeState::PendingSubsystemStart => return Ok(ModemBootAction::DeferredStillStarting),
        ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
            return Ok(ModemBootAction::SmemUnavailable);
        }
        ModemRuntimeState::ModemCrashed(code) => return Ok(ModemBootAction::ModemCrashed(code)),
        ModemRuntimeState::ModemOffline => {}
    }

    LAST_PIL_FAIL_STEP.store(0, Ordering::Release);
    LAST_PIL_SMC_ERR.store(0, Ordering::Release);
    let record_err = |step: u8, e: IpcError| -> IpcError {
        LAST_PIL_FAIL_STEP.store(step, Ordering::Release);
        if let IpcError::TzSmcDenied(code) = e {
            LAST_PIL_SMC_ERR.store(code, Ordering::Release);
        }
        e
    };

    if !pil.query_pas_supported(TZ_PAS_MODEM_ID) {
        return Err(record_err(PIL_STEP_PAS_UNSUP, IpcError::TzSmcDenied(-1)));
    }

    let reg_size = pil.region_size() as u64;
    if !validate_modem_carveout_bounds(HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
        return Err(record_err(PIL_STEP_CARVEOUT_BOUNDS, IpcError::MsaBoundsInvalid));
    }

    // Extract PHDR summary tuples to compute min_paddr, verify HASH segment presence,
    // and validate non-overlapping loadable segment bounds BEFORE issuing any TZ SMCs.
    const PT_LOAD: u32 = 1;
    const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
    const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
    const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

    let mut min_paddr = u32::MAX;
    let mut reloc = false;
    let mut loadable_count = 0usize;
    let mut has_hash_seg = false;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            has_hash_seg = true;
        }
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            if pfilesz > pmemsz {
                return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::MsaBoundsInvalid));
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
    if loadable_count == 0 || !has_hash_seg || mdt_bytes.len() < 52 {
        return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::FirmwareLoadFailed));
    }

    let mut placed_spans = [(0usize, 0usize); 64];
    let mut placed_cnt = 0usize;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            let (rel_off, memsz) = plan_modem_segment_placement(
                min_paddr,
                ppaddr,
                pfilesz,
                pmemsz,
                reloc,
                HANOIP_MODEM_REGION_PHYS_BASE as u64,
                reg_size,
            )
            .map_err(|e| record_err(PIL_STEP_PHDR_BOUNDS, e))?;
            let end = rel_off + memsz;
            for &(s0, e0) in &placed_spans[..placed_cnt] {
                if s0 < end && rel_off < e0 {
                    return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::MsaBoundsInvalid));
                }
            }
            if placed_cnt < placed_spans.len() {
                placed_spans[placed_cnt] = (rel_off, end);
                placed_cnt += 1;
            }
        }
    }

    // 1. TZ PAS INIT_IMAGE (`modem.mdt`) + MEM_SETUP (`0x8B00_0000`, `0x0840_0000`)
    let mdt_phys = pil
        .stage_mdt_and_get_phys(mdt_bytes)
        .map_err(|e| record_err(PIL_STEP_STAGE_MDT, e))?;
    pil.pas_init_image(TZ_PAS_MODEM_ID, mdt_phys)
        .map_err(|e| record_err(PIL_STEP_INIT_IMAGE, e))?;
    if let Err(e) = pil.pas_mem_setup(TZ_PAS_MODEM_ID, HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
        return Err(record_err(PIL_STEP_MEM_SETUP, e));
    }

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
        )
        .map_err(|e| record_err(PIL_STEP_SEG_STREAM, e))?;
        let filesz = pfilesz as usize;
        if filesz > 0 {
            let mut copy_err: Option<IpcError> = None;
            let got = match stream_seg(seg_idx, filesz, &mut |off_in_seg, chunk| {
                if off_in_seg + chunk.len() > filesz {
                    copy_err = Some(IpcError::MsaBoundsInvalid);
                    return Err(IpcError::MsaBoundsInvalid);
                }
                pil.write_segment_chunk(rel_off + off_in_seg, chunk)
            }) {
                Ok(n) => n,
                Err(e) => {
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    return Err(record_err(PIL_STEP_SEG_STREAM, e));
                }
            };
            if let Some(e) = copy_err {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, e));
            }
            if got < filesz {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, IpcError::FirmwareLoadFailed));
            }
            loaded_bytes += got;
        }
        if memsz > filesz {
            if let Err(e) = pil.zero_segment_tail(rel_off + filesz, memsz - filesz) {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, e));
            }
        }
        pil.flush_segment_range(rel_off, memsz);
        loaded_segs = loaded_segs.saturating_add(1);
    }

    // 3. TZ PAS AUTH_AND_RESET (`pas_id = 4`)
    if let Err(e) = pil.pas_auth_and_reset(TZ_PAS_MODEM_ID) {
        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
        return Err(record_err(PIL_STEP_AUTH_RESET, e));
    }
    Ok(ModemBootAction::BootedViaTzPas {
        segments_loaded: loaded_segs,
        bytes_loaded: loaded_bytes,
    })
}

/// Result of advancing a non-blocking incremental `ModemPilSession`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemPilStepResult {
    Continue { segments_loaded: u16, bytes_loaded: usize },
    Completed(ModemBootAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PilSessPhase {
    InitImage,
    MemSetup,
    LoadSegments,
    ZeroTailChunk,
    FlushRangeChunk,
    AuthAndReset,
    Done,
}

/// Incremental non-blocking TZ PAS Modem PIL loader that advances one tiny chunk or single SMC per tick
/// so UI touch polling never stalls during modem bring-up.
pub struct ModemPilSession {
    phase: PilSessPhase,
    min_paddr: u32,
    reloc: bool,
    segments: [(u16, u32, u32, u32, u32, u32); 64],
    seg_count: usize,
    cur_idx: usize,
    cur_rel_off: usize,
    cur_memsz: usize,
    cur_filesz: usize,
    seg_file_off: usize,
    chunk_off: usize,
    pub loaded_segs: u16,
    pub loaded_bytes: usize,
}

impl ModemPilSession {
    const SEG_CHUNK_BYTES: usize = 256 * 1024;
    const BSS_CHUNK_BYTES: usize = 1024 * 1024;
    const FLUSH_CHUNK_BYTES: usize = 2048 * 1024;

    pub fn new(segments: &[(u16, u32, u32, u32, u32, u32)]) -> Self {
        let mut copy = [(0u16, 0u32, 0u32, 0u32, 0u32, u32::default()); 64];
        let n = segments.len().min(64);
        copy[..n].copy_from_slice(&segments[..n]);
        Self {
            phase: PilSessPhase::InitImage,
            min_paddr: u32::MAX,
            reloc: false,
            segments: copy,
            seg_count: n,
            cur_idx: 0,
            cur_rel_off: 0,
            cur_memsz: 0,
            cur_filesz: 0,
            seg_file_off: 0,
            chunk_off: 0,
            loaded_segs: 0,
            loaded_bytes: 0,
        }
    }

    pub const fn is_done(&self) -> bool {
        matches!(self.phase, PilSessPhase::Done)
    }

    pub const fn active_segment_load(&self) -> Option<(u16, usize, usize)> {
        if !matches!(self.phase, PilSessPhase::LoadSegments) || self.cur_idx >= self.seg_count {
            return None;
        }
        let (seg_idx, ptype, _, pfilesz, pmemsz, pflags) = self.segments[self.cur_idx];
        const PT_LOAD: u32 = 1;
        const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
        const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
        if ptype == PT_LOAD
            && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH
            && pmemsz > 0
            && self.seg_file_off < (pfilesz as usize)
        {
            Some((seg_idx, self.seg_file_off, pfilesz as usize))
        } else {
            None
        }
    }

    pub const fn phase_diag_label(&self) -> &'static str {
        match self.phase {
            PilSessPhase::InitImage => "PIL: INIT_IMAGE SMC",
            PilSessPhase::MemSetup => "PIL: MEM_SETUP SMC",
            PilSessPhase::LoadSegments => "PIL: LOADING SEGMENTS",
            PilSessPhase::ZeroTailChunk => "PIL: ZEROING BSS TAIL",
            PilSessPhase::FlushRangeChunk => "PIL: FLUSHING CACHE",
            PilSessPhase::AuthAndReset => "PIL: AUTH_AND_RESET SMC",
            PilSessPhase::Done => "PIL: DONE",
        }
    }

    pub fn step<B, P, F>(
        &mut self,
        smem_bus: &B,
        pil: &mut P,
        mdt_bytes: &[u8],
        mut stream_seg: F,
    ) -> Result<ModemPilStepResult, IpcError>
    where
        B: SmemHwBus,
        P: ModemPilBackend,
        F: FnMut(u16, usize, usize, usize, &mut dyn FnMut(usize, &[u8]) -> Result<(), IpcError>) -> Result<usize, IpcError>,
    {
        const PT_LOAD: u32 = 1;
        const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
        const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
        const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

        let record_err = |step: u8, seg_idx: u16, e: IpcError| -> IpcError {
            LAST_PIL_FAIL_STEP.store(step, Ordering::Release);
            if let IpcError::TzSmcDenied(code) = e {
                LAST_PIL_SMC_ERR.store(code, Ordering::Release);
            }
            let packed = ((e.err_code() as u32) << 16) | (seg_idx as u32);
            LAST_PIL_IPC_ERR.store(packed, Ordering::Release);
            e
        };

        match self.phase {
            PilSessPhase::InitImage => {
                emit_pil_trace("PIL I0: DET+SUPP");
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_PAS_UNSUP, Ordering::Release);
                let (runtime_state, _, _) = detect_modem_runtime_state(smem_bus);
                match runtime_state {
                    ModemRuntimeState::ModemOnline => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::SkippedAlreadyOnline));
                    }
                    ModemRuntimeState::PendingSubsystemStart => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::DeferredStillStarting));
                    }
                    ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::SmemUnavailable));
                    }
                    ModemRuntimeState::ModemCrashed(code) => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::ModemCrashed(code)));
                    }
                    ModemRuntimeState::ModemOffline => {}
                }

                LAST_PIL_FAIL_STEP.store(0, Ordering::Release);
                LAST_PIL_SMC_ERR.store(0, Ordering::Release);
                LAST_PIL_IPC_ERR.store(0, Ordering::Release);

                if !pil.query_pas_supported(TZ_PAS_MODEM_ID) {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_PAS_UNSUP, 0, IpcError::TzSmcDenied(-1)));
                }
                emit_pil_trace("PIL I1: SCAN PHDRS");
                let reg_size = pil.region_size() as u64;
                if !validate_modem_carveout_bounds(HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_CARVEOUT_BOUNDS, 0, IpcError::MsaBoundsInvalid));
                }

                let mut min_paddr = u32::MAX;
                let mut reloc = false;
                let mut loadable_count = 0usize;
                let mut has_hash_seg = false;
                for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in &self.segments[..self.seg_count] {
                    if (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        has_hash_seg = true;
                    }
                    if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        if pfilesz > pmemsz {
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::MsaBoundsInvalid));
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
                if loadable_count == 0 || !has_hash_seg || mdt_bytes.len() < 52 {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::FirmwareLoadFailed));
                }
                let mut placed_spans = [(0usize, 0usize); 64];
                let mut placed_cnt = 0usize;
                for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in &self.segments[..self.seg_count] {
                    if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        let (rel_off, memsz) = plan_modem_segment_placement(
                            min_paddr,
                            ppaddr,
                            pfilesz,
                            pmemsz,
                            reloc,
                            HANOIP_MODEM_REGION_PHYS_BASE as u64,
                            reg_size,
                        )
                        .map_err(|e| {
                            self.phase = PilSessPhase::Done;
                            record_err(PIL_STEP_PHDR_BOUNDS, 0, e)
                        })?;
                        let end = rel_off + memsz;
                        for &(s0, e0) in &placed_spans[..placed_cnt] {
                            if s0 < end && rel_off < e0 {
                                self.phase = PilSessPhase::Done;
                                return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::MsaBoundsInvalid));
                            }
                        }
                        if placed_cnt < placed_spans.len() {
                            placed_spans[placed_cnt] = (rel_off, end);
                            placed_cnt += 1;
                        }
                    }
                }
                self.min_paddr = min_paddr;
                self.reloc = reloc;

                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_STAGE_MDT, Ordering::Release);
                let mdt_phys = pil.stage_mdt_and_get_phys(mdt_bytes).map_err(|e| {
                    self.phase = PilSessPhase::Done;
                    record_err(PIL_STEP_STAGE_MDT, 0, e)
                })?;
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_INIT_IMAGE, Ordering::Release);
                pil.pas_init_image(TZ_PAS_MODEM_ID, mdt_phys).map_err(|e| {
                    self.phase = PilSessPhase::Done;
                    record_err(PIL_STEP_INIT_IMAGE, 0, e)
                })?;
                self.phase = PilSessPhase::MemSetup;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::MemSetup => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_MEM_SETUP, Ordering::Release);
                let reg_size = pil.region_size() as u64;
                if let Err(e) = pil.pas_mem_setup(TZ_PAS_MODEM_ID, HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
                    let recorded = record_err(PIL_STEP_MEM_SETUP, 0, e);
                    let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                    self.phase = PilSessPhase::Done;
                    return Err(recorded);
                }
                self.phase = PilSessPhase::LoadSegments;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::LoadSegments => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_SEG_STREAM, Ordering::Release);
                let reg_size = pil.region_size() as u64;
                while self.cur_idx < self.seg_count {
                    let (seg_idx, ptype, ppaddr, pfilesz, pmemsz, pflags) = self.segments[self.cur_idx];
                    if ptype != PT_LOAD || (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH || pmemsz == 0 {
                        self.cur_idx += 1;
                        self.seg_file_off = 0;
                        continue;
                    }
                    let (rel_off, memsz) = plan_modem_segment_placement(
                        self.min_paddr,
                        ppaddr,
                        pfilesz,
                        pmemsz,
                        self.reloc,
                        HANOIP_MODEM_REGION_PHYS_BASE as u64,
                        reg_size,
                    )
                    .map_err(|e| {
                        self.phase = PilSessPhase::Done;
                        record_err(PIL_STEP_SEG_STREAM, seg_idx, e)
                    })?;
                    let filesz = pfilesz as usize;
                    if self.seg_file_off < filesz {
                        let start_off = self.seg_file_off;
                        let take = (filesz - start_off).min(Self::SEG_CHUNK_BYTES);
                        let mut copy_err: Option<IpcError> = None;
                        let got = match stream_seg(
                            seg_idx,
                            start_off,
                            take,
                            filesz,
                            &mut |off_in_seg, chunk| {
                                if off_in_seg < start_off || off_in_seg + chunk.len() > filesz {
                                    copy_err = Some(IpcError::MsaBoundsInvalid);
                                    return Err(IpcError::MsaBoundsInvalid);
                                }
                                if let Err(e) = pil.write_segment_chunk(rel_off + off_in_seg, chunk) {
                                    copy_err = Some(e);
                                    return Err(e);
                                }
                                Ok(())
                            },
                        ) {
                            Ok(n) => n,
                            Err(e) => {
                                let final_err = copy_err.unwrap_or(e);
                                let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                                LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                                self.phase = PilSessPhase::Done;
                                return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, final_err));
                            }
                        };
                        if let Some(e) = copy_err {
                            let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                            pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                            LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, e));
                        }
                        if got < take {
                            let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                            pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                            LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, IpcError::FirmwareLoadFailed));
                        }
                        self.seg_file_off += got;
                        self.loaded_bytes += got;
                        if self.seg_file_off < filesz {
                            return Ok(ModemPilStepResult::Continue {
                                segments_loaded: self.loaded_segs,
                                bytes_loaded: self.loaded_bytes,
                            });
                        }
                    }
                    self.cur_rel_off = rel_off;
                    self.cur_memsz = memsz;
                    self.cur_filesz = filesz;
                    self.chunk_off = 0;
                    self.seg_file_off = 0;
                    if memsz > filesz {
                        self.phase = PilSessPhase::ZeroTailChunk;
                    } else {
                        self.phase = PilSessPhase::FlushRangeChunk;
                    }
                    return Ok(ModemPilStepResult::Continue {
                        segments_loaded: self.loaded_segs,
                        bytes_loaded: self.loaded_bytes,
                    });
                }
                self.phase = PilSessPhase::AuthAndReset;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::ZeroTailChunk => {
                let tail_len = self.cur_memsz - self.cur_filesz;
                let step = (tail_len - self.chunk_off).min(Self::BSS_CHUNK_BYTES);
                if step > 0 {
                    if let Err(e) = pil.zero_segment_tail(self.cur_rel_off + self.cur_filesz + self.chunk_off, step) {
                        let seg_idx = self.segments[self.cur_idx].0;
                        let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                        LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                        self.phase = PilSessPhase::Done;
                        return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, e));
                    }
                    self.chunk_off += step;
                }
                if self.chunk_off >= tail_len {
                    self.chunk_off = 0;
                    self.phase = PilSessPhase::FlushRangeChunk;
                }
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::FlushRangeChunk => {
                let step = (self.cur_memsz - self.chunk_off).min(Self::FLUSH_CHUNK_BYTES);
                if step > 0 {
                    pil.flush_segment_range(self.cur_rel_off + self.chunk_off, step);
                    self.chunk_off += step;
                }
                if self.chunk_off >= self.cur_memsz {
                    self.loaded_segs = self.loaded_segs.saturating_add(1);
                    self.cur_idx += 1;
                    self.phase = if self.cur_idx < self.seg_count {
                        PilSessPhase::LoadSegments
                    } else {
                        PilSessPhase::AuthAndReset
                    };
                }
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::AuthAndReset => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_AUTH_RESET, Ordering::Release);
                if let Err(e) = pil.pas_auth_and_reset(TZ_PAS_MODEM_ID) {
                    let recorded = record_err(PIL_STEP_AUTH_RESET, 0, e);
                    let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                    self.phase = PilSessPhase::Done;
                    return Err(recorded);
                }
                self.phase = PilSessPhase::Done;
                Ok(ModemPilStepResult::Completed(ModemBootAction::BootedViaTzPas {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                }))
            }
            PilSessPhase::Done => Ok(ModemPilStepResult::Completed(ModemBootAction::BootedViaTzPas {
                segments_loaded: self.loaded_segs,
                bytes_loaded: self.loaded_bytes,
            })),
        }
    }
}

/// Hardware TZ PAS + `modem_region@8b000000` PIL backend for Moto G60 (`hanoip`).
#[cfg(not(test))]
pub struct Sm7150ModemPilBackend;

#[cfg(not(test))]
#[repr(C, align(16384))]
struct AlignedMdtStage([u8; 65536]);

#[cfg(not(test))]
static mut MDT_STAGE_BUFFER: AlignedMdtStage = AlignedMdtStage([0u8; 65536]);

#[cfg(not(test))]
#[inline(never)]
fn smc_call_raw(fid: u64, arginfo: u64, a0: u64, a1: u64, a2: u64) -> Result<u64, IpcError> {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut cur_fid = if PREFER_SMC64.load(Ordering::Acquire) {
            fid | 0x4000_0000
        } else {
            fid
        };
        let mut tried_alt_conv = false;
        let mut session_id: u64 = 0;
        let smc_freq: u64;
        let smc_t0: u64;
        core::arch::asm!(
            "mrs {f}, cntfrq_el0",
            "mrs {c}, cntpct_el0",
            f = out(reg) smc_freq,
            c = out(reg) smc_t0,
            options(nomem, nostack)
        );
        let max_wait_ticks = smc_freq.saturating_mul(3); // Up to 3 s for TZ RSA + MSS auth/reset retries
        for retry_idx in 0..65_536usize {
            LAST_PIL_SMC_FID.store(cur_fid, Ordering::Release);
            let ret0: i64;
            let ret1: u64;
            let x2_v = a0;
            let x3_v = a1;
            let x4_v = a2;
            let x5_v: u64 = 0;
            let x7_v: u64 = 0;
            // SAFETY: SMCCC QTI SCM requires `x0..x7` explicitly bound via `inout` so retries
            // after `QCOM_SCM_INTERRUPTED` (`ret0 == 1`) reload clobbered registers and preserve `x6` session_id;
            // `x8..x17` + flags must be marked clobbered per AAPCS64/SMCCC when entering QHEE/TZ.
            core::arch::asm!(
                "dsb sy",
                "smc #0",
                inout("x0") cur_fid => ret0,
                inout("x1") arginfo => ret1,
                inout("x2") x2_v => _,
                inout("x3") x3_v => _,
                inout("x4") x4_v => _,
                inout("x5") x5_v => _,
                inout("x6") session_id => session_id,
                inout("x7") x7_v => _,
                lateout("x8") _,
                lateout("x9") _,
                lateout("x10") _,
                lateout("x11") _,
                lateout("x12") _,
                lateout("x13") _,
                lateout("x14") _,
                lateout("x15") _,
                lateout("x16") _,
                lateout("x17") _,
                options(nostack)
            );
            if ret0 == 0 {
                return Ok(ret1);
            }
            if ret0 == 1 {
                if (retry_idx & 0x3F) == 0 {
                    crate::hal::platform::qcom_watchdog::pet();
                }
                if max_wait_ticks > 0 {
                    let now_c: u64;
                    core::arch::asm!("mrs {}, cntpct_el0", out(reg) now_c, options(nomem, nostack));
                    if now_c.wrapping_sub(smc_t0) >= max_wait_ticks {
                        return Err(IpcError::TzSmcDenied(1));
                    }
                }
                continue;
            }
            if !tried_alt_conv && (ret0 == -1 || ret0 == -3 || ret0 == -4 || ret0 == -5) {
                tried_alt_conv = true;
                cur_fid ^= 0x4000_0000;
                session_id = 0;
                continue;
            }
            return Err(IpcError::TzSmcDenied(ret0));
        }
        Err(IpcError::TzSmcDenied(1))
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

/// Reads and votes SM7150 GCC CE1 (`gcc_ce1_ahb/axi/clk`, bits 3/4/5) + Boot ROM (`bit 10`) +
/// PRNG (`gcc_prng_ahb_clk`, bit 13) in `GCC_APCS_CLOCK_BRANCH_ENA_VOTE` (`0x0015_2004`)
/// per `gcc-sm7150.c` before TZ PIL crypto verification (`PAS_INIT_IMAGE`).
#[cfg(not(test))]
pub fn ensure_sm7150_crypto_prng_clocks() -> (u32, u32, u32, u32) {
    const GCC_BASE: usize = 0x0010_0000;
    const GCC_APCS_VOTE_0: usize = GCC_BASE + 0x52004;
    const GCC_CE1_CBCR: usize = GCC_BASE + 0x41004;
    const GCC_CE1_AXI_CBCR: usize = GCC_BASE + 0x41008;
    const GCC_CE1_AHB_CBCR: usize = GCC_BASE + 0x4100C;
    const GCC_PRNG_AHB_CBCR: usize = GCC_BASE + 0x34004;
    const CLK_OFF: u32 = 1 << 31;
    const VOTE_MASK: u32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 10) | (1 << 13);

    if !APCS_IPC_MAPPED.load(Ordering::Acquire) {
        return (0, 0, 0, 0);
    }
    let dm = crate::mm::PHYS_DIRECT_MAP;
    // SAFETY: `0x0010_0000..0x0016_0000` is mapped DEVICE_MMIO in TTBR1 on `hanoip`.
    let (v_before, v_after, ce1, prng) = unsafe {
        let before = core::ptr::read_volatile((dm + GCC_APCS_VOTE_0) as *const u32);
        core::ptr::write_volatile((dm + GCC_APCS_VOTE_0) as *mut u32, before | VOTE_MASK);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        let mut c1 = core::ptr::read_volatile((dm + GCC_CE1_CBCR) as *const u32);
        let mut c_axi = core::ptr::read_volatile((dm + GCC_CE1_AXI_CBCR) as *const u32);
        let mut c_ahb = core::ptr::read_volatile((dm + GCC_CE1_AHB_CBCR) as *const u32);
        let mut p0 = core::ptr::read_volatile((dm + GCC_PRNG_AHB_CBCR) as *const u32);
        for _ in 0..1_000 {
            c1 = core::ptr::read_volatile((dm + GCC_CE1_CBCR) as *const u32);
            c_axi = core::ptr::read_volatile((dm + GCC_CE1_AXI_CBCR) as *const u32);
            c_ahb = core::ptr::read_volatile((dm + GCC_CE1_AHB_CBCR) as *const u32);
            p0 = core::ptr::read_volatile((dm + GCC_PRNG_AHB_CBCR) as *const u32);
            if ((c1 | c_axi | c_ahb | p0) & CLK_OFF) == 0 {
                break;
            }
            core::hint::spin_loop();
        }
        let after = core::ptr::read_volatile((dm + GCC_APCS_VOTE_0) as *const u32);
        let ce1_packed = (c1 & 0xFFFF_FFF8)
            | (if (c1 & CLK_OFF) == 0 { 1 } else { 0 })
            | (if (c_axi & CLK_OFF) == 0 { 2 } else { 0 })
            | (if (c_ahb & CLK_OFF) == 0 { 4 } else { 0 });
        (before, after, ce1_packed, p0)
    };
    LAST_PIL_GCC_BEFORE.store(v_before, Ordering::Release);
    LAST_PIL_GCC_AFTER.store(v_after, Ordering::Release);
    LAST_PIL_CE1_CBCR.store(ce1, Ordering::Release);
    LAST_PIL_PRNG_CBCR.store(prng, Ordering::Release);
    (v_before, v_after, ce1, prng)
}

#[cfg(not(test))]
impl ModemPilBackend for Sm7150ModemPilBackend {
    fn region_size(&self) -> usize {
        HANOIP_MODEM_REGION_SIZE
    }

    fn query_pas_supported(&self, pas_id: u64) -> bool {
        smc_call_raw(SCM_SMC_PAS_IS_SUPPORTED, 1, pas_id, 0, 0).is_ok_and(|v| v != 0)
            || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE, 0, 0)
                .is_ok_and(|v| v != 0)
    }

    fn stage_mdt_and_get_phys(&mut self, mdt_bytes: &[u8]) -> Result<u64, IpcError> {
        emit_pil_trace("PIL I2: STAGE ALLOC");
        if mdt_bytes.is_empty() || mdt_bytes.len() > 131_072 {
            return Err(IpcError::NoSpace);
        }
        LAST_PIL_META_LEN.store(mdt_bytes.len() as u32, Ordering::Release);
        let hash_w0 = if mdt_bytes.len() >= 52 {
            let phoff = u32::from_le_bytes([mdt_bytes[28], mdt_bytes[29], mdt_bytes[30], mdt_bytes[31]]) as usize;
            let phent = u16::from_le_bytes([mdt_bytes[42], mdt_bytes[43]]) as usize;
            let phnum = u16::from_le_bytes([mdt_bytes[44], mdt_bytes[45]]) as usize;
            let h_off = phoff.saturating_add(phnum.saturating_mul(phent));
            if h_off + 4 <= mdt_bytes.len() {
                u32::from_le_bytes([mdt_bytes[h_off], mdt_bytes[h_off + 1], mdt_bytes[h_off + 2], mdt_bytes[h_off + 3]])
            } else {
                0
            }
        } else {
            0
        };
        LAST_PIL_HASH_W0.store(hash_w0, Ordering::Release);

        // Allocate clean, zero-filled contiguous 16 KiB DMA frames from `FRAME_ALLOCATOR`
        // outside static kernel `.bss` (`0x801C_0000`), matching Linux `dma_alloc_coherent`.
        let pages_needed = mdt_bytes.len().div_ceil(16384);
        let staged_alloc = {
            let prev = STAGED_MDT_ALLOC.load(Ordering::Acquire);
            let prev_phys = (prev & 0x0000_FFFF_FFFF_FFFF) as usize;
            let prev_pages = (prev >> 48) as usize;
            if prev != 0 && prev_pages >= pages_needed {
                Some((prev_phys, prev_pages))
            } else {
                let mut alloc = crate::mm::FRAME_ALLOCATOR.lock_irqsave();
                if prev != 0 && prev_pages > 0 {
                    for p in 0..prev_pages {
                        let _ = alloc.free_frame(crate::mm::frame::PhysFrame::from_addr(prev_phys + p * 16384));
                    }
                    STAGED_MDT_ALLOC.store(0, Ordering::Release);
                }
                match alloc.alloc_contiguous_frames(pages_needed) {
                    Ok(frame) => {
                        let phys = frame.addr();
                        let packed = ((pages_needed as u64) << 48) | ((phys as u64) & 0x0000_FFFF_FFFF_FFFF);
                        STAGED_MDT_ALLOC.store(packed, Ordering::Release);
                        Some((phys, pages_needed))
                    }
                    Err(_) => None,
                }
            }
        };

        let (va_base, total_span) = if let Some((phys, pages)) = staged_alloc {
            (crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys), pages * 16384)
        } else {
            if mdt_bytes.len() > 65536 {
                return Err(IpcError::NoSpace);
            }
            // SAFETY: Single-threaded boot/wireless bring-up fallback when frame pool is not initialized.
            (unsafe { core::ptr::addr_of_mut!(MDT_STAGE_BUFFER.0) as *mut u8 }, 65536)
        };

        // SAFETY: Zero-fill full 16 KiB frame span and copy bounded `mdt_bytes.len() <= total_span`.
        emit_pil_trace("PIL I3: COPY+TRANSL");
        unsafe {
            core::ptr::write_bytes(va_base, 0, total_span);
            core::ptr::copy_nonoverlapping(mdt_bytes.as_ptr(), va_base, mdt_bytes.len());
        }
        let va = va_base as usize;
        let p0 = translate_el1_va_to_pa(va).ok_or(IpcError::MsaBoundsInvalid)?;
        if p0 < 0x4000_0000 {
            return Err(IpcError::MsaBoundsInvalid);
        }
        // Verify physical contiguity at 4 KiB page granularity across the entire zero-padded span before TZ SMC.
        let mut off = 4096usize;
        while off < total_span {
            let pn = translate_el1_va_to_pa(va + off).ok_or(IpcError::MsaBoundsInvalid)?;
            if pn != p0 + off as u64 {
                return Err(IpcError::MsaBoundsInvalid);
            }
            off += 4096;
        }
        LAST_PIL_MDT_PA.store(p0, Ordering::Release);
        emit_pil_trace("PIL I4: DC CIVAC");
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Clean + invalidate D-cache lines across full zero-padded span to PoC for TrustZone RW DMA coherency.
        unsafe {
            let mut c = 0usize;
            while c < total_span {
                core::arch::asm!("dc civac, {0}", in(reg) (va + c), options(nostack, preserves_flags));
                c += 64;
            }
            core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
        }
        Ok(p0)
    }

    fn pas_init_image(&mut self, pas_id: u64, metadata_phys: u64) -> Result<(), IpcError> {
        let fid = if PREFER_SMC64.load(Ordering::Acquire) {
            SCM_SMC_PAS_INIT_IMAGE | 0x4000_0000
        } else {
            SCM_SMC_PAS_INIT_IMAGE
        };
        LAST_PIL_SMC_FID.store(fid, Ordering::Release);
        let _ = ensure_sm7150_crypto_prng_clocks();
        if !ALLOW_MODEM_PAS_SMC.load(Ordering::Acquire) {
            return Err(IpcError::TzSmcDenied(-99));
        }
        emit_pil_trace("PIL I5: SMC PAS_INIT");
        let res = crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_INIT_IMAGE, SCM_ARGS_PAS_INIT_IMAGE, pas_id, metadata_phys, 0)
        })
        .map(|_| ());
        emit_pil_trace("PIL I6: SMC RETURNED");
        res
    }

    fn pas_mem_setup(&mut self, pas_id: u64, phys_base: u64, size: u64) -> Result<(), IpcError> {
        crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_MEM_SETUP, SCM_ARGS_PAS_MEM_SETUP, pas_id, phys_base, size)
        })
        .map(|_| ())
    }

    fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError> {
        if !MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if rel_off.checked_add(data.len()).map_or(true, |e| e > HANOIP_MODEM_REGION_SIZE) {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let dst = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
        let mut i = 0usize;
        let n = data.len();
        while i < n && ((dst + i) & 7) != 0 {
            // SAFETY: `MODEM_PIL_REGION_MAPPED` maps `0x8B00_0000..0x9340_0000` under `NOMAP_SHMEM_VA_BASE`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, data[i]) };
            i += 1;
        }
        while i + 8 <= n {
            if (i & 0xFFFF) < 8 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            let word = u64::from_le_bytes([
                data[i],
                data[i + 1],
                data[i + 2],
                data[i + 3],
                data[i + 4],
                data[i + 5],
                data[i + 6],
                data[i + 7],
            ]);
            // SAFETY: `(dst + i)` is 8-byte aligned and within `0x8B00_0000..0x9340_0000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u64, word) };
            i += 8;
        }
        while i < n {
            // SAFETY: Remaining tail byte within bounds.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, data[i]) };
            i += 1;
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
        let mut i = 0usize;
        while i < len && ((dst + i) & 7) != 0 {
            // SAFETY: Bounds verified strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, 0) };
            i += 1;
        }
        while i + 8 <= len {
            #[cfg(not(test))]
            if (i & 0xFFFF) < 8 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            // SAFETY: `(dst + i)` is 8-byte aligned and strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u64, 0) };
            i += 8;
        }
        while i < len {
            // SAFETY: Bounds verified strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, 0) };
            i += 1;
        }
        Ok(())
    }

    fn flush_segment_range(&self, rel_off: usize, len: usize) {
        #[cfg(target_arch = "aarch64")]
        if MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) && rel_off + len <= HANOIP_MODEM_REGION_SIZE {
            let va_start = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
            let start_line = va_start & !63usize;
            let end_line = (va_start + len + 63) & !63usize;
            // SAFETY: Clean + invalidate D-cache lines covering full range before TZ signature verification.
            unsafe {
                let mut c = start_line;
                while c < end_line {
                    #[cfg(not(test))]
                    if ((c - start_line) & 0xFFFF) == 0 {
                        crate::hal::platform::qcom_watchdog::pet();
                    }
                    core::arch::asm!("dc civac, {0}", in(reg) c, options(nostack, preserves_flags));
                    c += 64;
                }
                core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
            }
        }
        #[cfg(not(target_arch = "aarch64"))]
        let _ = (rel_off, len);
    }

    fn pas_auth_and_reset(&mut self, pas_id: u64) -> Result<(), IpcError> {
        let _ = ensure_sm7150_crypto_prng_clocks();
        crate::hal::platform::qcom_watchdog::pet();
        let res = crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_AUTH_AND_RESET, SCM_ARGS_PAS_AUTH_RESET, pas_id, 0, 0)
        })
        .map(|_| ());
        crate::hal::platform::qcom_watchdog::pet();
        res
    }

    fn pas_shutdown_on_failure(&mut self, pas_id: u64) {
        let _ = smc_call_raw(SCM_SMC_PAS_SHUTDOWN, SCM_ARGS_PAS_SHUTDOWN, pas_id, 0, 0);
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

/// Executes bounded read-only TZ PAS support query (`SCM_SMC_PAS_IS_SUPPORTED`) for any QTI `pas_id`
/// (e.g. `1` = ADSP, `4` = Modem, `6` = CDSP, `9` = Venus).
#[cfg(not(test))]
pub fn query_tz_pas_supported(pas_id: u64) -> bool {
    if smc_call_raw(
        SCM_SMC_INFO_IS_CALL_AVAIL | 0x4000_0000,
        1,
        SCM_SMC_PAS_INIT_IMAGE | 0x4000_0000,
        0,
        0,
    )
    .is_ok_and(|v| v != 0)
        || smc_call_raw(
            SCM_SMC_INFO_IS_CALL_AVAIL | 0x4000_0000,
            1,
            SCM_SMC_PAS_INIT_IMAGE & 0x0FFF_FFFF,
            0,
            0,
        )
        .is_ok_and(|v| v != 0)
    {
        PREFER_SMC64.store(true, Ordering::Release);
    }
    smc_call_raw(SCM_SMC_PAS_IS_SUPPORTED, 1, pas_id, 0, 0).is_ok_and(|v| v != 0)
        || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE, 0, 0)
            .is_ok_and(|v| v != 0)
        || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE & 0x0FFF_FFFF, 0, 0)
            .is_ok_and(|v| v != 0)
}

#[cfg(test)]
pub fn query_tz_pas_supported(_pas_id: u64) -> bool {
    false
}

/// Executes bounded read-only TZ PAS support query for Modem (`pas_id = 4`).
#[cfg(not(test))]
pub fn query_tz_pas_modem_supported() -> bool {
    query_tz_pas_supported(TZ_PAS_MODEM_ID)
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
        for _ in 0..80 {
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
}

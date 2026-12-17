//! Ilitek ILI7807S TDDI Capacitive Touchscreen Driver over QUPv3 SE6 SPI
//!
//! Implements genuine hardware detection, ICE mode register read/write,
//! MPEG-2 CRC32 verified IRAM host-download of `FW_ILITEK_TDDI_TM_BLOCKED.bin`,
//! AP protocol handshake, and live 10-finger 43-byte Demo-mode coordinate capture.

#![allow(dead_code)]

#[cfg(not(test))]
use super::geni_spi::{
    ack_touch_int_processed, compute_measured_kbps, compute_spi_sclk_khz, delay_ms,
    get_diagnostics, init_qupv3_se6_spi, peek_touch_int_pending_detailed,
    poll_touch_int_asserted, pulse_tp_hardware_reset, read_cntfrq_raw, read_cntpct_raw,
    read_touch_int_raw, read_tp_reset_out_raw, recover_se6_bus, register_touch_irq_handler,
    spi_transfer_fifo, SpiInitStatus,
};
use super::geni_spi::GeniSpiDiagnostics;
use super::touch_controller_core::{
    clamp_touch_to_panel, compute_panel_coord_12bit, KernelTouchAction, KernelTouchPoint,
    TouchContactSlot, MAX_TOUCH_CONTACTS,
};
use core::sync::atomic::{AtomicU32, Ordering};

// Embedded verified blocked TDDI firmware container built from stock FW_ILITEK_TDDI_TM.bin
static FW_ILITEK_BLOCKED: &[u8] =
    include_bytes!("../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");

// Ilitek SPI protocol wire commands (`ilitek_v3.h`, `ilitek_v3_spi.c`, `ilitek_v3_ic.c`)
pub const SPI_WRITE: u8 = 0x82;
pub const SPI_READ: u8 = 0x83;
pub const SPI_ACK: u8 = 0xA3;
pub const ICE_CMD_WRITE_REG: u8 = 0x25;

pub const WDT9_DUMMY2_ADDR: u32 = 0x05_1024;
pub const TDDI_PID_ADDR: u32 = 0x04_009C;
pub const TDDI_OTP_ID_ADDR: u32 = 0x04_00A0;
pub const TDDI_ANA_ID_ADDR: u32 = 0x04_00A4;
pub const TDDI_CODE_RESET_ADDR: u32 = 0x04_0040;
pub const TDDI_CODE_RESET_VAL: u32 = 0xAE;
pub const TDDI_PC_COUNTER_ADDR: u32 = 0x04_4008;
pub const TDDI_PC_LATCH_ADDR: u32 = 0x05_1010;
pub const TDDI_WDT_ADDR: u32 = 0x05_100C;

// ILI7807S Hardware DMA1 & CRC Engine registers (verified from stock fw_upgrade.asm::calc_hw_dma_crc)
pub const TDDI_DMA1_CH0_CTL_ADDR: u32 = 0x07_2100;
pub const TDDI_DMA1_SRC1_ADDR: u32 = 0x07_2104;
pub const TDDI_DMA1_SRC1_FMT_ADDR: u32 = 0x07_2108;
pub const TDDI_DMA1_DEST_ADDR: u32 = 0x07_2114;
pub const TDDI_DMA1_DEST_FMT_ADDR: u32 = 0x07_2118;
pub const TDDI_DMA1_BLK_LEN_ADDR: u32 = 0x07_211C;
pub const TDDI_FLASH_CRC_CTL_ADDR: u32 = 0x04_1016;
pub const TDDI_FLASH_CRC_MODE_ADDR: u32 = 0x04_1017;
pub const TDDI_FLASH_CRC_RES_ADDR: u32 = 0x04_101C;
pub const TDDI_FLASH_INT_FLAG_ADDR: u32 = 0x04_8006;

pub const P5_X_READ_DATA_CTRL: u8 = 0xF6;
pub const P5_X_CDC_BUSY_STATE: u8 = 0xF3;
pub const P5_X_GET_TP_INFO: u8 = 0x20;
pub const P5_X_GET_FW_VERSION: u8 = 0x21;
pub const P5_X_GET_PROTOCOL_VERSION: u8 = 0x22;
pub const P5_X_GET_CORE_VERSION: u8 = 0x23;
pub const P5_X_GET_CORE_VERSION_NEW: u8 = 0x24;
pub const P5_X_GET_PANEL_INFO: u8 = 0x29;
pub const P5_X_MODE_CONTROL: u8 = 0xF0;
pub const DATA_FORMAT_DEMO_CMD: u8 = 0x00;

pub const P5_X_DEMO_PACKET_ID: u8 = 0x5A;
pub const P5_X_DEMO_PACKET_LEN: usize = 43;
pub const MAX_TOUCH_FINGERS: usize = 10;
pub const TPD_COORD_MAX: u32 = 2048;

// 5-byte ICE write header (`[0x82, 0x25, a0, a1, a2]`) + 56-byte chunk (`SP-80B`/`SP-80C-3` proven baseline)
pub const IRAM_CHUNK_LEN: usize = 56;

/// Frozen Gate 1 initialization baseline (proven on silicon vs Variant 2):
/// Must execute `spi_ice_exit()` after `TDDI_CODE_RESET_ADDR = 0xAE`.
pub const VARIANT_EXIT_ICE_AFTER_CODE_RESET: bool = true;

/// Strict CRC enforcement: reject and halt bring-up if AP, DATA, or TUNING HW DMA/trailer CRC fails.
pub const PROCEED_PAST_CRC: bool = false;

/// Exact AP sub-stage reached during post-reset bring-up (§2).
pub const fn ap_stage_name(stage: u8) -> &'static str {
    match stage {
        1 => "1:RESET_DONE",
        2 => "2:WAIT_READY",
        3 => "3:0XF6_DUMMY",
        4 => "4:0X24_READ",
        5 => "5:0X22_READ",
        6 => "6:0X21_READ",
        _ => "0:PRE_RESET",
    }
}

/// Count how many 100 ms samples in the 3-second post-reset window saw physical INT9 LOW (asserted).
pub fn count_int9_low_samples(samples: &[u8; 30]) -> u8 {
    let mut n = 0u8;
    for &lvl in samples {
        if lvl == 0 {
            n = n.saturating_add(1);
        }
    }
    n
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchBringupStage {
    NotRun,
    SpiBlocked,
    DummyCheckFailed,
    ChipIdMismatch,
    FwContainerInvalid,
    IramUploadFailed,
    TrailerCrcMismatch,
    ApHandshakeTimeout,
    ReadyLiveTouch,
}

impl TouchBringupStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadyLiveTouch => "READY LIVE TOUCH",
            Self::SpiBlocked => "SPI BLOCKED",
            Self::DummyCheckFailed => "DUMMY FAIL",
            Self::ChipIdMismatch => "PID MISMATCH",
            Self::FwContainerInvalid => "FW INVALID",
            Self::IramUploadFailed => "IRAM XFER ERR",
            Self::TrailerCrcMismatch => "TRAILER CRC ERR",
            Self::ApHandshakeTimeout => "AP TIMEOUT",
            Self::NotRun => "PENDING INIT",
        }
    }
}

/// Granular hardware checkpoint along the Moto G60 touch bring-up & runtime path (M9 §3.B/§4).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchHwCheckpoint {
    NotRun = 0,
    ClkTimeout = 1,
    NonSpiProto = 2,
    ResetPinMismatch = 3,
    FwInvalid = 4,
    DummyCheckFailed = 5,
    ChipIdMismatch = 6,
    IramCrcFailed = 7,
    ApHandshakeFailed = 8,
    ReadyIdleNoIrq = 9,
    ReadyIrqActive = 10,
    ReadyPacketsFlowing = 11,
}

impl TouchHwCheckpoint {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::NotRun => "NOT_RUN",
            Self::ClkTimeout => "CLK_TMO",
            Self::NonSpiProto => "NO_SPI_FW",
            Self::ResetPinMismatch => "RST_FAIL",
            Self::FwInvalid => "FW_BAD",
            Self::DummyCheckFailed => "DUMMY_FAIL",
            Self::ChipIdMismatch => "PID_ERR",
            Self::IramCrcFailed => "IRAM_CRC",
            Self::ApHandshakeFailed => "AP_FAIL",
            Self::ReadyIdleNoIrq => "RDY_POLL",
            Self::ReadyIrqActive => "RDY_IRQ",
            Self::ReadyPacketsFlowing => "LIVE_PKTS",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FwBlockDesc {
    pub block_id: u32,
    pub target_addr: u32,
    pub length: u32,
    pub data_offset: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct IlitekBringupReport {
    pub stage: TouchBringupStage,
    pub checkpoint: TouchHwCheckpoint,
    pub rst_verify_ok: bool,
    pub spi_diag: GeniSpiDiagnostics,
    pub dummy_expected: u32,
    pub dummy_readback: u32,
    pub chip_pid: u32,
    pub chip_id: u16,
    pub otp_id: u8,
    pub ana_id: u8,
    pub fw_container_ok: bool,
    pub blocks_uploaded: u32,
    pub bytes_uploaded: u32,
    pub ap_trailer_crc: u32,
    pub data_trailer_crc: u32,
    pub tuning_trailer_crc: u32,
    pub iram_readback_crc: u32,
    pub crc_bypassed: bool,
    pub iram_diff_expected: [u8; 64],
    pub iram_diff_readback: [u8; 64],
    pub iram_match_64: u8,
    pub iram_mismatch_64: u8,
    pub iram_total_mismatch_b1: u32,
    pub iram_first_fail_off: i32,
    pub iram_first_fail_exp: u8,
    pub iram_first_fail_got: u8,
    pub iram_last_fail_off: i32,
    pub iram_fw_info_mism: u32,
    pub fw_13fe0_rb: u32,
    pub iram_word0_u32: u32,
    pub core_ver: u32,
    pub proto_ver: u32,
    pub fw_ver: u32,
    pub ap_ready: bool,
    pub variant_with_ice_exit: bool,
    pub ap_stage: u8,
    pub tx_exit_bytes: [u8; 4],
    pub tx_post_reset: [u8; 4],
    pub tx_xfer_before: u32,
    pub tx_xfer_after: u32,
    pub tx_fifo_wc_before: u32,
    pub tx_fifo_wc_after: u32,
    pub f6_inflight_trans_cfg: u32,
    pub f6_inflight_m_cmd0: u32,
    pub f6_inflight_status: u32,
    pub rx_24: [u8; 8],
    pub rx_22: [u8; 8],
    pub rx_21: [u8; 8],
    pub rx_21_tail: [u8; 4],
    pub rx_f3_busy: [u8; 4],
    pub fail_non_a3_head: [u8; 4],
    pub int9_samples: [u8; 30],
    pub iram_readback_ticks: u64,
    pub cfg_sclk_khz: u32,
    pub measured_kbps: u32,
    pub ap_raw_rx: [u8; 8],
    pub ap_gpio9_raw: u8,
    pub ap_attempts: u8,
    pub pc_diag: u32,
    pub pc_diag_t5: u32,
    pub latch_diag: u32,
    pub wdt_diag: u32,
    pub panel_w: u16,
    pub panel_h: u16,
    pub trans_xy: bool,
    pub irq_count: u32,
    pub pkt_ok_count: u32,
    pub pkt_err_count: u32,
    pub finger_count: u8,
    pub touch_down: bool,
    pub last_x: u32,
    pub last_y: u32,
    pub last_pkt_id: u8,
    pub ap_ack_seen: bool,
    pub ap_fw_live_matched: bool,
    pub ap_idle_gpio9_raw: u8,
    pub int9_touch_edges: u32,
    pub irq_touch_pkts: u32,
    pub poll_touch_pkts: u32,
    pub last_touch_ack: u8,
    pub last_touch_via_irq: bool,
    pub last_contact_id: u8,
    pub last_touch_raw16: [u8; 16],
    pub ack_rx_count: u32,
    pub last_ack_raw16: [u8; 16],
    pub last_ack_tail8: [u8; 8],
    pub last_ack_calc_sum: u8,
    pub note: &'static str,
}

impl IlitekBringupReport {
    pub const fn empty() -> Self {
        Self {
            stage: TouchBringupStage::NotRun,
            checkpoint: TouchHwCheckpoint::NotRun,
            rst_verify_ok: false,
            spi_diag: GeniSpiDiagnostics::empty(),
            dummy_expected: 0xA55A_5AA5,
            dummy_readback: 0,
            chip_pid: 0,
            chip_id: 0,
            otp_id: 0,
            ana_id: 0,
            fw_container_ok: false,
            blocks_uploaded: 0,
            bytes_uploaded: 0,
            ap_trailer_crc: 0,
            data_trailer_crc: 0,
            tuning_trailer_crc: 0,
            iram_readback_crc: 0,
            crc_bypassed: false,
            iram_diff_expected: [0; 64],
            iram_diff_readback: [0; 64],
            iram_match_64: 0,
            iram_mismatch_64: 0,
            iram_total_mismatch_b1: 0,
            iram_first_fail_off: -1,
            iram_first_fail_exp: 0,
            iram_first_fail_got: 0,
            iram_last_fail_off: -1,
            iram_fw_info_mism: 0,
            fw_13fe0_rb: 0,
            iram_word0_u32: 0,
            core_ver: 0,
            proto_ver: 0,
            fw_ver: 0,
            ap_ready: false,
            variant_with_ice_exit: VARIANT_EXIT_ICE_AFTER_CODE_RESET,
            ap_stage: 0,
            tx_exit_bytes: [0; 4],
            tx_post_reset: [0; 4],
            tx_xfer_before: 0,
            tx_xfer_after: 0,
            tx_fifo_wc_before: 0,
            tx_fifo_wc_after: 0,
            f6_inflight_trans_cfg: 0,
            f6_inflight_m_cmd0: 0,
            f6_inflight_status: 0,
            rx_24: [0; 8],
            rx_22: [0; 8],
            rx_21: [0; 8],
            rx_21_tail: [0; 4],
            rx_f3_busy: [0; 4],
            fail_non_a3_head: [0; 4],
            int9_samples: [1; 30],
            iram_readback_ticks: 0,
            cfg_sclk_khz: 0,
            measured_kbps: 0,
            ap_raw_rx: [0; 8],
            ap_gpio9_raw: 1,
            ap_attempts: 0,
            pc_diag: 0,
            pc_diag_t5: 0,
            latch_diag: 0,
            wdt_diag: 0,
            panel_w: 1080,
            panel_h: 2460,
            trans_xy: false,
            irq_count: 0,
            pkt_ok_count: 0,
            pkt_err_count: 0,
            finger_count: 0,
            touch_down: false,
            last_x: 0,
            last_y: 0,
            last_pkt_id: 0,
            ap_ack_seen: false,
            ap_fw_live_matched: false,
            ap_idle_gpio9_raw: 1,
            int9_touch_edges: 0,
            irq_touch_pkts: 0,
            poll_touch_pkts: 0,
            last_touch_ack: 0,
            last_touch_via_irq: false,
            last_contact_id: 0,
            last_touch_raw16: [0; 16],
            ack_rx_count: 0,
            last_ack_raw16: [0; 16],
            last_ack_tail8: [0; 8],
            last_ack_calc_sum: 0,
            note: "NOT INITIALIZED",
        }
    }
}

static mut TOUCH_REPORT: IlitekBringupReport = IlitekBringupReport::empty();
static mut LAST_AP_RAW_RX: [u8; 8] = [0; 8];
static mut LAST_AP_RAW_16: [u8; 16] = [0; 16];
static mut LAST_POLL_CNTPCT: u64 = 0;
static mut MULTI_TOUCH_TRACKER: MultiTouchTracker = MultiTouchTracker::new();
static CONSECUTIVE_SPI_ERRS: AtomicU32 = AtomicU32::new(0);
static RECOVERY_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline]
pub fn get_report() -> IlitekBringupReport {
    unsafe { TOUCH_REPORT }
}

#[inline]
pub fn is_touch_ready() -> bool {
    unsafe { TOUCH_REPORT.stage == TouchBringupStage::ReadyLiveTouch && TOUCH_REPORT.ap_ready }
}

#[inline]
pub fn consecutive_spi_error_count() -> u32 {
    CONSECUTIVE_SPI_ERRS.load(Ordering::Relaxed)
}

#[inline]
pub fn get_recovery_count() -> u32 {
    RECOVERY_COUNT.load(Ordering::Relaxed)
}

/// Streaming CRC-32/MPEG-2 update (Poly `0x04C11DB7`, MSB-first, no reflect/xor).
pub fn crc32_mpeg2_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// CRC-32/MPEG-2 (Poly `0x04C11DB7`, Init `0xFFFF_FFFF`, no reflect/xor).
pub fn crc32_mpeg2(data: &[u8]) -> u32 {
    crc32_mpeg2_update(0xFFFF_FFFFu32, data)
}

/// Ilitek two's complement packet checksum (`ilitek_v3_touch.c::ili_calc_packet_checksum`).
#[inline]
pub fn calc_packet_checksum(data: &[u8]) -> u8 {
    let mut sum = 0u32;
    for &b in data {
        sum = sum.wrapping_add(b as u32);
    }
    (0u32.wrapping_sub(sum) & 0xFF) as u8
}

/// Parse blocked firmware header + up to 4 descriptors (`convert_fw.rs` format).
pub fn parse_blocked_fw(raw: &[u8]) -> Option<(u32, u32, [FwBlockDesc; 4], usize)> {
    if raw.len() < 96 || &raw[0..8] != b"ILIFWBLK" {
        return None;
    }
    let version = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let total_payload = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]) as usize;
    let ap_crc = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
    let num_blocks = u32::from_le_bytes([raw[20], raw[21], raw[22], raw[23]]) as usize;
    if version != 1 || num_blocks == 0 || num_blocks > 4 || raw.len() < 96 + total_payload {
        return None;
    }

    let mut descs = [FwBlockDesc {
        block_id: 0,
        target_addr: 0,
        length: 0,
        data_offset: 0,
    }; 4];
    for i in 0..num_blocks {
        let base = 32 + i * 16;
        let id = u32::from_le_bytes([raw[base], raw[base + 1], raw[base + 2], raw[base + 3]]);
        let target = u32::from_le_bytes([raw[base + 4], raw[base + 5], raw[base + 6], raw[base + 7]]);
        let length = u32::from_le_bytes([raw[base + 8], raw[base + 9], raw[base + 10], raw[base + 11]]);
        let data_off = u32::from_le_bytes([raw[base + 12], raw[base + 13], raw[base + 14], raw[base + 15]]);
        if (data_off as usize).saturating_add(length as usize) > total_payload {
            return None;
        }
        descs[i] = FwBlockDesc {
            block_id: id,
            target_addr: target,
            length,
            data_offset: data_off,
        };
    }

    Some((ap_crc, total_payload as u32, descs, num_blocks))
}

/// Decoded contact summary from a validated 43-byte `0x5A` Ilitek Demo packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedDemoPacket {
    pub finger_count: u8,
    pub primary_id: u8,
    pub primary_x: u32,
    pub primary_y: u32,
}

/// Complete 10-finger decoded frame from a validated 43-byte `0x5A` Ilitek Demo packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedMultiTouchFrame {
    pub active_mask: u16,
    pub finger_count: u8,
    pub primary_id: u8,
    pub contacts: [TouchContactSlot; MAX_TOUCH_CONTACTS],
}

/// Emitted contact transition tagged with `is_primary_shell` for single-pointer UI routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackedTouchTransition {
    pub point: KernelTouchPoint,
    pub is_primary_shell: bool,
}

/// Stateful 10-contact tracker turning `DecodedMultiTouchFrame` snapshots into deterministic
/// `Down`/`Move`/`Up`/`Cancel` streams for both kernel UI and EL0 userspace.
pub struct MultiTouchTracker {
    slots: [TouchContactSlot; MAX_TOUCH_CONTACTS],
    shell_primary_id: Option<u8>,
}

impl MultiTouchTracker {
    pub const fn new() -> Self {
        Self {
            slots: [
                TouchContactSlot::empty(0),
                TouchContactSlot::empty(1),
                TouchContactSlot::empty(2),
                TouchContactSlot::empty(3),
                TouchContactSlot::empty(4),
                TouchContactSlot::empty(5),
                TouchContactSlot::empty(6),
                TouchContactSlot::empty(7),
                TouchContactSlot::empty(8),
                TouchContactSlot::empty(9),
            ],
            shell_primary_id: None,
        }
    }

    #[inline]
    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.active).count()
    }

    #[inline]
    pub fn primary_contact_id(&self) -> Option<u8> {
        self.shell_primary_id
    }

    #[inline]
    pub fn is_any_down(&self) -> bool {
        self.shell_primary_id.is_some()
    }

    pub fn last_primary_coords(&self) -> (u32, u32) {
        if let Some(pid) = self.shell_primary_id {
            let s = self.slots[pid as usize];
            return (s.x, s.y);
        }
        (0, 0)
    }

    /// Release all currently pressed contacts as `KernelTouchAction::Cancel` (e.g. during bus reset).
    pub fn cancel_all(&mut self, out: &mut [TrackedTouchTransition]) -> usize {
        let mut n = 0usize;
        let prev_primary = self.shell_primary_id;
        for i in 0..MAX_TOUCH_CONTACTS {
            if self.slots[i].active && n < out.len() {
                out[n] = TrackedTouchTransition {
                    point: KernelTouchPoint {
                        id: i as u32,
                        x: self.slots[i].x,
                        y: self.slots[i].y,
                        pressure: 0,
                        action: KernelTouchAction::Cancel,
                    },
                    is_primary_shell: prev_primary == Some(i as u8),
                };
                n += 1;
            }
            self.slots[i].active = false;
            self.slots[i].pressure = 0;
        }
        self.shell_primary_id = None;
        n
    }

    /// Reconcile a full decoded 10-contact snapshot into ordered `Down`/`Move`/`Up` events.
    pub fn process_frame(
        &mut self,
        frame: &DecodedMultiTouchFrame,
        out: &mut [TrackedTouchTransition],
    ) -> usize {
        let mut n = 0usize;

        let prev_primary = self.shell_primary_id;
        // Maintain primary pointer continuity if still down; otherwise promote lowest active finger,
        // or clear when all fingers lift (Wait: if primary lifted while another stays down, promote
        // smoothly via Move so single-pointer UI doesn't spuriously fire an Up click mid-pinch!).
        let next_primary = if let Some(pid) = prev_primary {
            if frame.contacts[pid as usize].active {
                Some(pid)
            } else if frame.finger_count > 0 {
                Some(frame.primary_id)
            } else {
                None
            }
        } else if frame.finger_count > 0 {
            Some(frame.primary_id)
        } else {
            None
        };

        // 1. Emit active contacts (`Down` if new, `Move` if moved or newly promoted primary)
        for i in 0..MAX_TOUCH_CONTACTS {
            let next_c = frame.contacts[i];
            let prev_c = self.slots[i];
            if next_c.active {
                let is_primary = next_primary == Some(i as u8);
                let action = if !prev_c.active {
                    KernelTouchAction::Down
                } else {
                    KernelTouchAction::Move
                };
                // Always emit Down, Move if coords changed, or primary Move/promotion
                if action == KernelTouchAction::Down
                    || next_c.x != prev_c.x
                    || next_c.y != prev_c.y
                    || (is_primary && prev_primary != Some(i as u8))
                {
                    if n < out.len() {
                        out[n] = TrackedTouchTransition {
                            point: KernelTouchPoint {
                                id: i as u32,
                                x: next_c.x,
                                y: next_c.y,
                                pressure: next_c.pressure,
                                action,
                            },
                            is_primary_shell: is_primary,
                        };
                        n += 1;
                    }
                }
                self.slots[i] = next_c;
            }
        }

        // 2. Emit released contacts (`Up`), routing single-pointer `Up` only on final finger lift
        // or when this released slot was primary and no secondary finger took over.
        for i in 0..MAX_TOUCH_CONTACTS {
            let next_c = frame.contacts[i];
            let prev_c = self.slots[i];
            if !next_c.active && prev_c.active {
                let shell_up = prev_primary == Some(i as u8) && next_primary.is_none();
                if n < out.len() {
                    out[n] = TrackedTouchTransition {
                        point: KernelTouchPoint {
                            id: i as u32,
                            x: prev_c.x,
                            y: prev_c.y,
                            pressure: 0,
                            action: KernelTouchAction::Up,
                        },
                        is_primary_shell: shell_up,
                    };
                    n += 1;
                }
                self.slots[i].active = false;
                self.slots[i].pressure = 0;
            }
        }

        self.shell_primary_id = next_primary;
        n
    }
}

/// Extract stock Moto G60 panel/version metadata from verified Block 1 `fw_info @ 0x13FB0`
/// (`ilitek_v3_ic.c` `info_from_hex = ENABLE` in stock SPI driver).
pub fn parse_hex_fw_info(b1_slice: &[u8]) -> Option<(u32, u32, u32, u16, u16)> {
    if b1_slice.len() < 0x14000 {
        return None;
    }
    let info = &b1_slice[0x13FB0..0x14000];
    let pw = u16::from_le_bytes([info[16], info[17]]);
    let ph = u16::from_le_bytes([info[18], info[19]]);
    let fw = u32::from_be_bytes([info[48], info[49], info[50], info[51]]);
    let core = u32::from_be_bytes([info[68], info[69], info[70], info[71]]);
    let proto = ((info[72] as u32) << 16) | ((info[73] as u32) << 8) | (info[74] as u32);
    Some((core, proto, fw, pw, ph))
}

/// Decode a validated 43-byte `0x5A` Ilitek Demo packet with all `0..10` contacts and
/// exact full-panel `0..=(panel_w-1)` x `0..=(panel_h-1)` mapping.
pub fn decode_demo_ap_frame_full(
    pkt: &[u8],
    panel_w: u32,
    panel_h: u32,
    trans_xy: bool,
) -> Option<DecodedMultiTouchFrame> {
    if pkt.len() < P5_X_DEMO_PACKET_LEN || pkt[0] != P5_X_DEMO_PACKET_ID {
        return None;
    }
    let expected_sum = calc_packet_checksum(&pkt[..P5_X_DEMO_PACKET_LEN - 1]);
    if expected_sum != pkt[P5_X_DEMO_PACKET_LEN - 1] {
        return None;
    }

    let eff_w = if panel_w == 0 { 1080 } else { panel_w };
    let eff_h = if panel_h == 0 { 2460 } else { panel_h };
    let max_x = eff_w.saturating_sub(1);
    let max_y = eff_h.saturating_sub(1);

    let mut contacts = [
        TouchContactSlot::empty(0),
        TouchContactSlot::empty(1),
        TouchContactSlot::empty(2),
        TouchContactSlot::empty(3),
        TouchContactSlot::empty(4),
        TouchContactSlot::empty(5),
        TouchContactSlot::empty(6),
        TouchContactSlot::empty(7),
        TouchContactSlot::empty(8),
        TouchContactSlot::empty(9),
    ];
    let mut active_mask = 0u16;
    let mut fingers = 0u8;
    let mut first_id = 0u8;

    for i in 0..MAX_TOUCH_FINGERS {
        let b1 = pkt[4 * i + 1];
        let b2 = pkt[4 * i + 2];
        let b3 = pkt[4 * i + 3];
        let b4 = pkt[4 * i + 4];
        if b1 == 0xFF && b2 == 0xFF && b3 == 0xFF {
            continue;
        }
        let xop = (((b1 & 0xF0) as u32) << 4) | (b2 as u32);
        let yop = (((b1 & 0x0F) as u32) << 8) | (b3 as u32);
        let (sx, sy) = if trans_xy {
            (xop, yop)
        } else {
            (
                compute_panel_coord_12bit(xop, max_x),
                compute_panel_coord_12bit(yop, max_y),
            )
        };
        let (cx, cy) = clamp_touch_to_panel(sx, sy);
        let pressure = if b4 == 0 || b4 == 0xFF { 128 } else { b4 as u32 };
        contacts[i] = TouchContactSlot {
            id: i as u8,
            active: true,
            x: cx,
            y: cy,
            pressure,
        };
        active_mask |= 1u16 << i;
        if fingers == 0 {
            first_id = i as u8;
        }
        fingers += 1;
    }

    Some(DecodedMultiTouchFrame {
        active_mask,
        finger_count: fingers,
        primary_id: first_id,
        contacts,
    })
}

/// Decode a validated 43-byte `0x5A` Ilitek Demo packet with primary contact ID (`0..9`).
pub fn decode_demo_ap_packet_with_id(
    pkt: &[u8],
    panel_w: u32,
    panel_h: u32,
    trans_xy: bool,
) -> Option<DecodedDemoPacket> {
    let full = decode_demo_ap_frame_full(pkt, panel_w, panel_h, trans_xy)?;
    let (primary_x, primary_y) = if full.finger_count > 0 {
        let c = full.contacts[full.primary_id as usize];
        (c.x, c.y)
    } else {
        (0, 0)
    };
    Some(DecodedDemoPacket {
        finger_count: full.finger_count,
        primary_id: full.primary_id,
        primary_x,
        primary_y,
    })
}

/// Decode a validated 43-byte `0x5A` Ilitek Demo packet. Returns `(finger_count, primary_x, primary_y)`.
pub fn decode_demo_ap_packet(
    pkt: &[u8],
    panel_w: u32,
    panel_h: u32,
    trans_xy: bool,
) -> Option<(u8, u32, u32)> {
    let d = decode_demo_ap_packet_with_id(pkt, panel_w, panel_h, trans_xy)?;
    Some((d.finger_count, d.primary_x, d.primary_y))
}

#[cfg(not(test))]
fn spi_ice_enter() -> Result<(), ()> {
    let tx = [SPI_WRITE, ICE_CMD_WRITE_REG, 0x62, 0x10, 0x18];
    spi_transfer_fifo(&tx, None).map_err(|_| ())
}

#[cfg(not(test))]
fn spi_ice_exit() -> Result<(), ()> {
    let tx = [SPI_WRITE, 0x1B, 0x62, 0x10, 0x18];
    spi_transfer_fifo(&tx, None).map_err(|_| ())
}

#[cfg(not(test))]
fn spi_ice_write_bytes(addr: u32, payload: &[u8]) -> Result<(), ()> {
    if payload.is_empty() || payload.len() > IRAM_CHUNK_LEN {
        return Err(());
    }
    let mut tx = [0u8; 5 + IRAM_CHUNK_LEN];
    tx[0] = SPI_WRITE;
    tx[1] = ICE_CMD_WRITE_REG;
    tx[2] = (addr & 0xFF) as u8;
    tx[3] = ((addr >> 8) & 0xFF) as u8;
    tx[4] = ((addr >> 16) & 0xFF) as u8;
    tx[5..5 + payload.len()].copy_from_slice(payload);
    spi_transfer_fifo(&tx[..5 + payload.len()], None).map_err(|_| ())
}

#[cfg(not(test))]
fn spi_ice_write_u32(addr: u32, val: u32, len: usize) -> Result<(), ()> {
    let b = val.to_le_bytes();
    let n = core::cmp::min(len, 4);
    spi_ice_write_bytes(addr, &b[..n])
}

/// Read 1..4 bytes in ICE mode (`ilitek_v3_ic.c` + `ilitek_v3_spi.c` `offset=0`, payload at `rx[1..]`).
#[cfg(not(test))]
fn spi_ice_read_u32(addr: u32, len: usize) -> Result<u32, ()> {
    if len == 0 || len > 4 {
        return Err(());
    }
    let set_addr = [
        SPI_WRITE,
        ICE_CMD_WRITE_REG,
        (addr & 0xFF) as u8,
        ((addr >> 8) & 0xFF) as u8,
        ((addr >> 16) & 0xFF) as u8,
    ];
    spi_transfer_fifo(&set_addr, None).map_err(|_| ())?;

    let mut tx = [0u8; 5];
    let mut rx = [0u8; 5];
    tx[0] = SPI_READ;
    let xlen = 1 + len;
    spi_transfer_fifo(&tx[..xlen], Some(&mut rx[..xlen])).map_err(|_| ())?;

    let mut val = 0u32;
    for i in 0..len {
        val |= (rx[1 + i] as u32) << (8 * i);
    }
    Ok(val)
}

/// Burst-read up to 32 bytes in ICE mode (`[0x82, 0x25, a0, a1, a2]` then `[0x83, 0..]`, payload at `rx[1..]`).
#[cfg(not(test))]
fn spi_ice_read_bytes(addr: u32, out: &mut [u8]) -> Result<(), ()> {
    if out.is_empty() || out.len() > 32 {
        return Err(());
    }
    let set_addr = [
        SPI_WRITE,
        ICE_CMD_WRITE_REG,
        (addr & 0xFF) as u8,
        ((addr >> 8) & 0xFF) as u8,
        ((addr >> 16) & 0xFF) as u8,
    ];
    spi_transfer_fifo(&set_addr, None).map_err(|_| ())?;

    let mut tx = [0u8; 36];
    let mut rx = [0u8; 36];
    tx[0] = SPI_READ;
    let xlen = 1 + out.len();
    spi_transfer_fifo(&tx[..xlen], Some(&mut rx[..xlen])).map_err(|_| ())?;
    out.copy_from_slice(&rx[1..1 + out.len()]);
    Ok(())
}

/// Compute hardware DMA1 CRC-32/MPEG-2 over controller IRAM/DLM region (`stock fw_upgrade.asm::calc_hw_dma_crc`).
#[cfg(not(test))]
fn spi_calc_hw_dma_crc(start_addr: u32, len_no_trailer: u32) -> Result<u32, ()> {
    spi_ice_write_u32(TDDI_DMA1_SRC1_ADDR, start_addr, 4)?;
    spi_ice_write_u32(TDDI_DMA1_SRC1_FMT_ADDR, 0x8000_0001, 4)?;
    spi_ice_write_u32(TDDI_DMA1_DEST_ADDR, 0x0002_725C, 4)?;
    spi_ice_write_u32(TDDI_DMA1_DEST_FMT_ADDR, 0x8000_0000, 4)?;
    spi_ice_write_u32(TDDI_DMA1_BLK_LEN_ADDR, len_no_trailer, 4)?;
    spi_ice_write_u32(TDDI_FLASH_CRC_CTL_ADDR, 0x00, 1)?;
    spi_ice_write_u32(TDDI_FLASH_CRC_MODE_ADDR, 0x03, 1)?;
    spi_ice_write_u32(TDDI_FLASH_CRC_CTL_ADDR, 0x01, 1)?;
    spi_ice_write_u32(TDDI_DMA1_CH0_CTL_ADDR, 0x0200_0000, 4)?;
    spi_ice_write_u32(TDDI_FLASH_INT_FLAG_ADDR, 0x02, 1)?;
    spi_ice_write_u32(TDDI_DMA1_CH0_CTL_ADDR, 0x0100_0000, 4)?;

    for _ in 0..50usize {
        if let Ok(st) = spi_ice_read_u32(TDDI_FLASH_INT_FLAG_ADDR, 1) {
            if (st & 0x02) != 0 {
                return spi_ice_read_u32(TDDI_FLASH_CRC_RES_ADDR, 4);
            }
        }
        delay_ms(1);
    }
    Err(())
}

/// Normal AP-mode write wrapper (`[0x82, len_hi, len_lo, payload...]`), preceded by `spi_ap_pll_clk_wakeup()`.
#[cfg(not(test))]
fn spi_ap_write(payload: &[u8]) -> Result<(), ()> {
    if payload.is_empty() || payload.len() > 28 {
        return Err(());
    }
    let _ = spi_ap_pll_clk_wakeup();
    delay_ms(1);
    let mut tx = [0u8; 32];
    tx[0] = SPI_WRITE;
    tx[1] = ((payload.len() >> 8) & 0xFF) as u8;
    tx[2] = (payload.len() & 0xFF) as u8;
    tx[3..3 + payload.len()].copy_from_slice(payload);
    spi_transfer_fifo(&tx[..3 + payload.len()], None).map_err(|_| ())
}

/// Normal AP-mode PLL clock wakeup (`ilitek_v3_spi.c::ili_spi_pll_clk_wakeup`).
#[cfg(not(test))]
fn spi_ap_pll_clk_wakeup() -> Result<(), ()> {
    let tx = [
        SPI_WRITE, 0x00, 0x09, SPI_ACK, SPI_ACK, SPI_ACK, SPI_ACK, SPI_ACK, SPI_ACK, SPI_ACK,
        SPI_ACK, SPI_ACK,
    ];
    spi_transfer_fifo(&tx, None).map_err(|_| ())
}

/// Normal AP-mode read wrapper returning both raw 16 wire bytes and validated payload (`rx[1] == 0xA3`).
#[cfg(not(test))]
fn spi_ap_read_raw16(out: &mut [u8], raw16: &mut [u8; 16], ack_out: &mut u8) -> Result<(), ()> {
    if out.is_empty() || out.len() > 64 {
        return Err(());
    }
    let total = 3 + out.len();
    let mut tx = [0u8; 68];
    let mut rx = [0u8; 68];
    tx[0] = SPI_READ;
    spi_transfer_fifo(&tx[..total], Some(&mut rx[..total])).map_err(|_| ())?;
    let copy16 = core::cmp::min(total, 16);
    *raw16 = [0; 16];
    raw16[..copy16].copy_from_slice(&rx[..copy16]);
    *ack_out = rx[1];
    unsafe {
        LAST_AP_RAW_16 = *raw16;
        let copy8 = core::cmp::min(total, 8);
        LAST_AP_RAW_RX = [0; 8];
        LAST_AP_RAW_RX[..copy8].copy_from_slice(&rx[..copy8]);
    }
    if rx[1] != SPI_ACK {
        return Err(());
    }
    out.copy_from_slice(&rx[3..3 + out.len()]);
    Ok(())
}

/// Normal AP-mode read wrapper (`[0x83, 0..]`, length = `3 + n_rx`, checks `rx[1] == 0xA3`, data at `rx[3..]`).
#[cfg(not(test))]
fn spi_ap_read(out: &mut [u8]) -> Result<(), ()> {
    let mut r16 = [0u8; 16];
    let mut ack = 0u8;
    spi_ap_read_raw16(out, &mut r16, &mut ack)
}

#[cfg(not(test))]
fn ap_query_precmd_stage(
    cmd_id: u8,
    read_stage: u8,
    out: &mut [u8],
    rep: &mut IlitekBringupReport,
    capture_tx: bool,
) -> (Result<(), ()>, [u8; 8]) {
    unsafe {
        LAST_AP_RAW_RX = [0; 8];
    }
    if spi_ap_write(&[P5_X_READ_DATA_CTRL, cmd_id]).is_err() {
        return (Err(()), [0; 8]);
    }
    if capture_tx {
        let d = get_diagnostics();
        rep.tx_post_reset = d.last_tx_bytes;
        rep.tx_xfer_after = d.xfer_count;
        rep.tx_fifo_wc_before = d.tx_fifo_status_before;
        rep.tx_fifo_wc_after = d.tx_fifo_status_after;
        rep.f6_inflight_trans_cfg = d.inflight_trans_cfg;
        rep.f6_inflight_m_cmd0 = d.inflight_m_cmd0;
        rep.f6_inflight_status = d.inflight_geni_status;
    }
    rep.ap_stage = 3; // 0xF6 pre-command completed
    delay_ms(1);
    if spi_ap_write(&[cmd_id]).is_err() {
        return (Err(()), [0; 8]);
    }
    // Poll INT up to 100 ms (`ilitek_v3_ic.c` AP command handshake)
    let mut got_int = false;
    for _ in 0..100 {
        if poll_touch_int_asserted() {
            got_int = true;
            break;
        }
        delay_ms(1);
    }
    if !got_int {
        delay_ms(5);
    }
    rep.ap_stage = read_stage;
    let res = spi_ap_read(out);
    let raw = unsafe { LAST_AP_RAW_RX };
    (res, raw)
}

/// Probe and bring up Moto G60's `ILI7807S` capacitive touchscreen over QUPv3 SE6 SPI (`0x00A8_0000`).
#[cfg(not(test))]
pub fn probe_and_init_touch() -> IlitekBringupReport {
    let mut rep = IlitekBringupReport::empty();

    let spi_diag = init_qupv3_se6_spi();
    rep.spi_diag = spi_diag;
    rep.cfg_sclk_khz = compute_spi_sclk_khz(
        spi_diag.dfsr_cmd,
        spi_diag.perf_dfsr_sel,
        spi_diag.cfg_rcgr,
        spi_diag.ser_m_clk_cfg,
    );
    if spi_diag.status != SpiInitStatus::Ready {
        rep.stage = TouchBringupStage::SpiBlocked;
        rep.checkpoint = match spi_diag.status {
            SpiInitStatus::ClockHaltTimeout => TouchHwCheckpoint::ClkTimeout,
            _ => TouchHwCheckpoint::NonSpiProto,
        };
        rep.note = spi_diag.note;
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }

    // 1. Verify embedded blocked FW container before touching IC memory
    let Some((expected_ap_crc, _total_len, descs, num_blocks)) = parse_blocked_fw(FW_ILITEK_BLOCKED) else {
        rep.stage = TouchBringupStage::FwContainerInvalid;
        rep.checkpoint = TouchHwCheckpoint::FwInvalid;
        rep.note = "EMBEDDED FW CONTAINER INVALID";
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    };
    let payload_base = &FW_ILITEK_BLOCKED[96..];
    // Verify Block 1 AP CRC-32/MPEG-2 locally first
    let b1 = &descs[0];
    let b1_slice = &payload_base[b1.data_offset as usize..(b1.data_offset as usize + b1.length as usize)];
    if b1_slice.len() < 0x14000 || crc32_mpeg2(&b1_slice[..0x13FFC]) != expected_ap_crc {
        rep.stage = TouchBringupStage::FwContainerInvalid;
        rep.checkpoint = TouchHwCheckpoint::FwInvalid;
        rep.note = "FW LOCAL AP CRC MISMATCH";
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }
    rep.fw_container_ok = true;

    // 2. Pulse hardware reset (`GPIO 8`) and verify reset pin readback HIGH before ICE entry
    pulse_tp_hardware_reset(55);
    rep.rst_verify_ok = read_tp_reset_out_raw() == 1;
    let _ = spi_ice_enter();
    delay_ms(2);

    // 3. ICE Dummy R/W check (`0x051024`) + PID/OTP/ANA identity check
    let mut dummy_ok = false;
    let mut last_dummy = 0u32;
    for attempt in 0..3 {
        if attempt > 0 {
            pulse_tp_hardware_reset(55);
            rep.rst_verify_ok = read_tp_reset_out_raw() == 1;
            let _ = spi_ice_enter();
            delay_ms(2);
        }
        if spi_ice_write_u32(WDT9_DUMMY2_ADDR, rep.dummy_expected, 4).is_ok() {
            if let Ok(rb) = spi_ice_read_u32(WDT9_DUMMY2_ADDR, 4) {
                last_dummy = rb;
                if rb == rep.dummy_expected {
                    dummy_ok = true;
                    break;
                }
            }
        }
    }
    rep.dummy_readback = last_dummy;
    if !dummy_ok {
        rep.stage = TouchBringupStage::DummyCheckFailed;
        rep.checkpoint = if !rep.rst_verify_ok {
            TouchHwCheckpoint::ResetPinMismatch
        } else {
            TouchHwCheckpoint::DummyCheckFailed
        };
        rep.note = "ICE DUMMY 0XA55A5AA5 MISMATCH (CHECK SPI/PWR)";
        let _ = spi_ice_exit();
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }

    let pid = spi_ice_read_u32(TDDI_PID_ADDR, 4).unwrap_or(0);
    let otp = spi_ice_read_u32(TDDI_OTP_ID_ADDR, 4).unwrap_or(0) & 0xFF;
    let ana = spi_ice_read_u32(TDDI_ANA_ID_ADDR, 4).unwrap_or(0) & 0xFF;
    rep.chip_pid = pid;
    rep.chip_id = (pid >> 16) as u16;
    rep.otp_id = otp as u8;
    rep.ana_id = ana as u8;

    if rep.chip_id != 0x7807 {
        rep.stage = TouchBringupStage::ChipIdMismatch;
        rep.checkpoint = TouchHwCheckpoint::ChipIdMismatch;
        rep.note = "UNEXPECTED ILITEK CHIP PID (EXPECTED 0X7807)";
        let _ = spi_ice_exit();
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }

    // 4. Stock-equivalent IRAM/DLM upload (`mode == 1`: Block 1 AP `0x000000`, Block 2 DATA `0x020870`,
    //    Block 3 TUNING `0x020670`; Block 5 MP excluded in AP mode). Verify each block via HW DMA1 CRC + trailer.
    let mut total_bytes = 0u32;
    let mut uploaded_blocks = 0u32;
    let mut expected_data_crc = 0u32;
    let mut expected_tuning_crc = 0u32;
    let mut data_trailer_addr = 0u32;
    let mut tuning_trailer_addr = 0u32;
    let mut hw_dma_all_ok = true;
    let mut failed_block_note: Option<&'static str> = None;

    for i in 0..num_blocks {
        let d = &descs[i];
        if d.block_id != 1 && d.block_id != 2 && d.block_id != 3 {
            continue;
        }
        if d.length <= 4 {
            continue;
        }
        let slice = &payload_base[d.data_offset as usize..(d.data_offset as usize + d.length as usize)];
        let mut off = 0usize;
        while off < slice.len() {
            let chunk_len = core::cmp::min(IRAM_CHUNK_LEN, slice.len() - off);
            if spi_ice_write_bytes(d.target_addr + off as u32, &slice[off..off + chunk_len]).is_err() {
                rep.blocks_uploaded = uploaded_blocks;
                rep.bytes_uploaded = total_bytes;
                rep.stage = TouchBringupStage::IramUploadFailed;
                rep.checkpoint = TouchHwCheckpoint::IramCrcFailed;
                rep.note = "SPI WRITE FAILED DURING IRAM/DLM DOWNLOAD";
                let _ = spi_ice_exit();
                unsafe { TOUCH_REPORT = rep; }
                return rep;
            }
            off += chunk_len;
            total_bytes += chunk_len as u32;
        }

        let calc_len = d.length - 4;
        let exp_crc = crc32_mpeg2(&slice[..calc_len as usize]);
        let trailer_addr = d.target_addr + calc_len;
        let dma_crc = spi_calc_hw_dma_crc(d.target_addr, calc_len).unwrap_or(0);
        if dma_crc != exp_crc {
            hw_dma_all_ok = false;
            failed_block_note = Some(match d.block_id {
                1 => "BLOCK 1 AP HW DMA CRC MISMATCH",
                2 => "BLOCK 2 DATA HW DMA CRC MISMATCH",
                _ => "BLOCK 3 TUNING HW DMA CRC MISMATCH",
            });
        }
        if d.block_id == 2 {
            expected_data_crc = exp_crc;
            data_trailer_addr = trailer_addr;
        } else if d.block_id == 3 {
            expected_tuning_crc = exp_crc;
            tuning_trailer_addr = trailer_addr;
        }
        uploaded_blocks += 1;
    }
    rep.blocks_uploaded = uploaded_blocks;
    rep.bytes_uploaded = total_bytes;

    // 5. Verify controller IRAM/DLM stored trailers at relocated addresses (big-endian in controller memory)
    let rb_ap_raw = spi_ice_read_u32(b1.target_addr + b1.length - 4, 4).unwrap_or(0);
    let rb_data_raw = if data_trailer_addr != 0 { spi_ice_read_u32(data_trailer_addr, 4).unwrap_or(0) } else { 0 };
    let rb_tun_raw = if tuning_trailer_addr != 0 { spi_ice_read_u32(tuning_trailer_addr, 4).unwrap_or(0) } else { 0 };
    rep.ap_trailer_crc = u32::from_be_bytes(rb_ap_raw.to_le_bytes());
    rep.data_trailer_crc = u32::from_be_bytes(rb_data_raw.to_le_bytes());
    rep.tuning_trailer_crc = u32::from_be_bytes(rb_tun_raw.to_le_bytes());

    if rep.ap_trailer_crc != expected_ap_crc
        || rep.data_trailer_crc != expected_data_crc
        || rep.tuning_trailer_crc != expected_tuning_crc
        || !hw_dma_all_ok
    {
        rep.stage = TouchBringupStage::TrailerCrcMismatch;
        rep.checkpoint = TouchHwCheckpoint::IramCrcFailed;
        rep.note = failed_block_note.unwrap_or("IRAM/DLM TRAILER CRC MISMATCH");
        let _ = spi_ice_exit();
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }

    // 5b. Read-only full Block 1 AP IRAM CRC-32/MPEG-2 check (`0x00_0000..0x01_3FFC`, matching stock `iram == hex`)
    // Plus ground-truth byte-for-byte comparison over all 81,916 bytes & full 64-byte head capture.
    rep.iram_diff_expected.copy_from_slice(&b1_slice[..64]);
    rep.iram_word0_u32 = spi_ice_read_u32(0x00_0000, 4).unwrap_or(0);
    let fw_be_raw = spi_ice_read_u32(0x01_3FE0, 4).unwrap_or(0);
    rep.fw_13fe0_rb = u32::from_be_bytes(fw_be_raw.to_le_bytes());

    let mut iram_crc = 0xFFFF_FFFFu32;
    let mut rd_off = 0usize;
    let mut rd_buf = [0u8; 32];
    let mut tot_mism = 0u32;
    let mut fw_info_mism = 0u32;
    let mut first_fail_off = -1i32;
    let mut last_fail_off = -1i32;
    let mut first_fail_exp = 0u8;
    let mut first_fail_got = 0u8;

    let t_iram_start = read_cntpct_raw();
    while rd_off < 0x13FFC {
        let take = core::cmp::min(32, 0x13FFC - rd_off);
        if spi_ice_read_bytes(rd_off as u32, &mut rd_buf[..take]).is_err() {
            rep.stage = TouchBringupStage::IramUploadFailed;
            rep.checkpoint = TouchHwCheckpoint::IramCrcFailed;
            rep.note = "IRAM READBACK SPI ERROR";
            rep.spi_diag = get_diagnostics();
            let _ = spi_ice_exit();
            unsafe { TOUCH_REPORT = rep; }
            return rep;
        }
        for j in 0..take {
            let abs_off = rd_off + j;
            let got = rd_buf[j];
            let exp = b1_slice[abs_off];
            if abs_off < 64 {
                rep.iram_diff_readback[abs_off] = got;
            }
            if got != exp {
                tot_mism = tot_mism.saturating_add(1);
                if abs_off >= 0x13FB0 {
                    fw_info_mism = fw_info_mism.saturating_add(1);
                }
                if first_fail_off < 0 {
                    first_fail_off = abs_off as i32;
                    first_fail_exp = exp;
                    first_fail_got = got;
                }
                last_fail_off = abs_off as i32;
            }
        }
        iram_crc = crc32_mpeg2_update(iram_crc, &rd_buf[..take]);
        rd_off += take;
    }
    let t_iram_end = read_cntpct_raw();
    rep.iram_readback_ticks = t_iram_end.wrapping_sub(t_iram_start);
    rep.measured_kbps = compute_measured_kbps(0x13FFC, rep.iram_readback_ticks, read_cntfrq_raw());
    rep.iram_readback_crc = iram_crc;
    rep.iram_total_mismatch_b1 = tot_mism;
    rep.iram_fw_info_mism = fw_info_mism;
    rep.iram_first_fail_off = first_fail_off;
    rep.iram_last_fail_off = last_fail_off;
    rep.iram_first_fail_exp = first_fail_exp;
    rep.iram_first_fail_got = first_fail_got;

    let mut m64 = 0u8;
    for i in 0..64 {
        if rep.iram_diff_readback[i] == rep.iram_diff_expected[i] {
            m64 = m64.saturating_add(1);
        }
    }
    rep.iram_match_64 = m64;
    rep.iram_mismatch_64 = 64u8.saturating_sub(m64);

    if rep.iram_readback_crc != expected_ap_crc {
        if PROCEED_PAST_CRC {
            rep.crc_bypassed = true;
        } else {
            rep.stage = TouchBringupStage::TrailerCrcMismatch;
            rep.checkpoint = TouchHwCheckpoint::IramCrcFailed;
            rep.note = "IRAM FULL CRC-32 READBACK MISMATCH";
            rep.spi_diag = get_diagnostics();
            let _ = spi_ice_exit();
            unsafe { TOUCH_REPORT = rep; }
            return rep;
        }
    }

    // 6. Execute IC Code Reset -> Explicitly test Variant 1 (WITH spi_ice_exit) vs Variant 2 (WITHOUT)
    rep.tx_xfer_before = get_diagnostics().xfer_count;
    if spi_ice_write_u32(TDDI_CODE_RESET_ADDR, TDDI_CODE_RESET_VAL, 1).is_err() {
        rep.stage = TouchBringupStage::ApHandshakeTimeout;
        rep.checkpoint = TouchHwCheckpoint::ApHandshakeFailed;
        rep.note = "FAILED CODE RESET WRITE";
        unsafe { TOUCH_REPORT = rep; }
        return rep;
    }
    rep.variant_with_ice_exit = VARIANT_EXIT_ICE_AFTER_CODE_RESET;
    if VARIANT_EXIT_ICE_AFTER_CODE_RESET {
        delay_ms(1);
        let _ = spi_ice_exit();
    }
    rep.tx_exit_bytes = get_diagnostics().last_tx_bytes;
    rep.ap_stage = 1; // 1 = RESET_DONE

    // SP-80C-3: Stock AP startup timing (50 ms settle) + 0xF3 CDC ready poll (up to 500 ms for 0x41)
    let _ = poll_touch_int_asserted();
    rep.ap_stage = 2; // 2 = WAIT_READY
    for idx in 0..5usize {
        super::qcom_watchdog::pet();
        rep.int9_samples[idx] = read_touch_int_raw();
        let _ = poll_touch_int_asserted();
        delay_ms(10);
    }
    for poll_idx in 0..25usize {
        super::qcom_watchdog::pet();
        let _ = spi_ap_write(&[P5_X_READ_DATA_CTRL, P5_X_CDC_BUSY_STATE]);
        delay_ms(1);
        let _ = spi_ap_write(&[P5_X_CDC_BUSY_STATE]);
        delay_ms(5);
        let mut busy_b = [0u8; 1];
        let mut b_r16 = [0u8; 16];
        let mut b_ack = 0u8;
        let _ = spi_ap_read_raw16(&mut busy_b, &mut b_r16, &mut b_ack);
        rep.rx_f3_busy.copy_from_slice(&b_r16[..4]);
        let s_idx = 5 + poll_idx;
        if s_idx < 30 {
            rep.int9_samples[s_idx] = read_touch_int_raw();
        }
        if b_ack == SPI_ACK && busy_b[0] == 0x41 {
            break;
        }
        delay_ms(20);
    }
    rep.ap_gpio9_raw = read_touch_int_raw();

    // 7. Single-pass version probe (with per-write PLL wakeup) + info_from_hex metadata fallback
    let mut vbuf = [0u8; 16];
    rep.ap_attempts = 1;
    let (r24, raw24) =
        ap_query_precmd_stage(P5_X_GET_CORE_VERSION_NEW, 4, &mut vbuf[..6], &mut rep, true);
    rep.rx_24 = raw24;
    if r24.is_ok() && vbuf[0] == P5_X_GET_CORE_VERSION_NEW {
        rep.core_ver = u32::from_be_bytes([vbuf[1], vbuf[2], vbuf[3], vbuf[4]]);
    }

    let (r22, raw22) =
        ap_query_precmd_stage(P5_X_GET_PROTOCOL_VERSION, 5, &mut vbuf[..4], &mut rep, false);
    rep.rx_22 = raw22;
    if r22.is_ok() && vbuf[0] == P5_X_GET_PROTOCOL_VERSION {
        rep.proto_ver = ((vbuf[1] as u32) << 16) | ((vbuf[2] as u32) << 8) | (vbuf[3] as u32);
    }

    let (r21, raw21) =
        ap_query_precmd_stage(P5_X_GET_FW_VERSION, 6, &mut vbuf[..9], &mut rep, false);
    rep.rx_21 = raw21;
    unsafe {
        rep.rx_21_tail.copy_from_slice(&LAST_AP_RAW_16[8..12]);
    }
    if r21.is_ok() && vbuf[0] == P5_X_GET_FW_VERSION {
        rep.fw_ver = u32::from_be_bytes([vbuf[1], vbuf[2], vbuf[3], vbuf[4]]);
    }
    rep.ap_raw_rx = unsafe { LAST_AP_RAW_RX };
    rep.ap_ack_seen =
        rep.rx_24[1] == SPI_ACK || rep.rx_22[1] == SPI_ACK || rep.rx_21[1] == SPI_ACK;

    let hex_info = parse_hex_fw_info(b1_slice);
    if let Some((_, _, exp_fw, pw, ph)) = hex_info {
        let fw_b = exp_fw.to_be_bytes();
        if rep.rx_21[1] == SPI_ACK && rep.rx_21[4..8] == fw_b {
            rep.ap_fw_live_matched = true;
            if rep.fw_ver == 0 {
                rep.fw_ver = exp_fw;
            }
        }
        if pw > 0 && ph > 0 {
            rep.panel_w = pw;
            rep.panel_h = ph;
        }
    }

    // Populate protocol/core metadata from verified Block 1 info_from_hex if SPI query returned non-standard cmd0
    if rep.ap_ack_seen && (rep.ap_fw_live_matched || rep.core_ver != 0 || rep.fw_ver != 0) {
        if let Some((hex_core, hex_proto, hex_fw, pw, ph)) = hex_info {
            if rep.core_ver == 0 {
                rep.core_ver = hex_core;
            }
            if rep.proto_ver == 0 {
                rep.proto_ver = hex_proto;
            }
            if rep.fw_ver == 0 {
                rep.fw_ver = hex_fw;
            }
            if pw > 0 && ph > 0 {
                rep.panel_w = pw;
                rep.panel_h = ph;
            }
        }
        rep.trans_xy = false;

        // Stock AP mode activation: plug out (`0x01 0x11 0x00`), sleep out (`0x01 0x02 0x01`), sense start (`0x01 0x01 0x01`), Demo (`0xF0 0x00`)
        let _ = spi_ap_write(&[0x01, 0x11, 0x00]);
        delay_ms(10);
        let _ = spi_ap_write(&[0x01, 0x02, 0x01]);
        delay_ms(10);
        let _ = spi_ap_write(&[0x01, 0x01, 0x01]);
        delay_ms(10);
        let _ = spi_ap_write(&[P5_X_MODE_CONTROL, DATA_FORMAT_DEMO_CMD]);
        delay_ms(15);
        let _ = poll_touch_int_asserted(); // clear init transition edge
        rep.ap_idle_gpio9_raw = read_touch_int_raw();

        // Capture initial Demo-mode SPI frame raw bytes for Gate 3 verification
        let mut d_pkt = [0u8; P5_X_DEMO_PACKET_LEN];
        let mut r16 = [0u8; 16];
        let mut ack = 0u8;
        let _ = spi_ap_read_raw16(&mut d_pkt, &mut r16, &mut ack);
        rep.last_touch_ack = ack;
        rep.last_touch_raw16 = r16;
        rep.last_pkt_id = d_pkt[0];
        rep.ap_ready = true;
    }

    if rep.ap_ready {
        rep.stage = TouchBringupStage::ReadyLiveTouch;
        let irq_ok = register_touch_irq_handler();
        rep.checkpoint = if irq_ok {
            TouchHwCheckpoint::ReadyIrqActive
        } else {
            TouchHwCheckpoint::ReadyIdleNoIrq
        };
        rep.note = "ILI7807S AP LIVE (DEMO 0X5A ACQ ARMED)";
        CONSECUTIVE_SPI_ERRS.store(0, Ordering::Release);
    } else {
        // Bounded fast failure diagnostic read (never stall Core 0 for 5 seconds during boot/recovery)
        if spi_ice_enter().is_ok() {
            delay_ms(1);
            rep.pc_diag = spi_ice_read_u32(TDDI_PC_COUNTER_ADDR, 4).unwrap_or(0);
            rep.latch_diag = spi_ice_read_u32(TDDI_PC_LATCH_ADDR, 4).unwrap_or(0);
            rep.wdt_diag = spi_ice_read_u32(TDDI_WDT_ADDR, 4).unwrap_or(0);
            let _ = spi_ice_exit();
        }
        delay_ms(20);
        if spi_ice_enter().is_ok() {
            delay_ms(1);
            rep.pc_diag_t5 = spi_ice_read_u32(TDDI_PC_COUNTER_ADDR, 4).unwrap_or(0);
            let _ = spi_ice_exit();
        }
        rep.stage = TouchBringupStage::ApHandshakeTimeout;
        rep.checkpoint = TouchHwCheckpoint::ApHandshakeFailed;
        rep.note = if rep.crc_bypassed {
            "AP TIMEOUT AFTER PROCEED_PAST_CRC"
        } else {
            "AP HANDSHAKE TIMEOUT (SPI_ACK / INT MISSING)"
        };
    }

    rep.spi_diag = get_diagnostics();
    unsafe {
        LAST_POLL_CNTPCT = read_cntpct_raw();
        MULTI_TOUCH_TRACKER = MultiTouchTracker::new();
        TOUCH_REPORT = rep;
    }
    rep
}

/// Recover GENI SE6 bus and re-initialize `ILI7807S` firmware/AP mode without leaving contacts stuck.
#[cfg(not(test))]
pub fn recover_touch_controller() -> IlitekBringupReport {
    RECOVERY_COUNT.fetch_add(1, Ordering::Relaxed);
    let _ = recover_se6_bus();
    probe_and_init_touch()
}

/// Acquire up to `out.len()` multi-touch transitions (`(KernelTouchPoint, via_irq, is_primary_shell)`)
/// from a single validated 43-byte `0x5A` SPI Demo packet (`GPIO 9` GICv3 IRQ / level-low first, plus
/// 24 ms polling fallback). Clears `GPIO 9` / `IRQ240` latches ONLY after the SPI transfer completes so
/// fast edges are never lost before a ready ACK (`0xA3`).
#[cfg(not(test))]
pub fn poll_capacitive_touch_events(out: &mut [(KernelTouchPoint, bool, bool)]) -> usize {
    unsafe {
        if TOUCH_REPORT.stage != TouchBringupStage::ReadyLiveTouch {
            return 0;
        }

        let (irq_latched, level_low, tlmm_edge) = peek_touch_int_pending_detailed();
        let irq_hit = irq_latched || level_low || tlmm_edge;
        let now = read_cntpct_raw();
        let poll_due = now.wrapping_sub(LAST_POLL_CNTPCT) >= (24 * 19_200);
        if !irq_hit && !poll_due {
            return 0;
        }
        LAST_POLL_CNTPCT = now;

        if irq_hit {
            TOUCH_REPORT.int9_touch_edges = TOUCH_REPORT.int9_touch_edges.wrapping_add(1);
            TOUCH_REPORT.irq_count = TOUCH_REPORT.irq_count.wrapping_add(1);
            if TOUCH_REPORT.checkpoint == TouchHwCheckpoint::ReadyIdleNoIrq {
                TOUCH_REPORT.checkpoint = TouchHwCheckpoint::ReadyIrqActive;
            }
        }

        let mut pkt = [0u8; P5_X_DEMO_PACKET_LEN];
        let mut raw16 = [0u8; 16];
        let mut ack = 0u8;
        let spi_res = spi_ap_read_raw16(&mut pkt, &mut raw16, &mut ack);
        if spi_res.is_ok() {
            // Clear edge latch only after controller answered with valid `0xA3` SPI ACK.
            ack_touch_int_processed();
        } else if !level_low {
            // Line is already high and transfer failed (likely no packet or bus glitch); ack stale edge latch.
            ack_touch_int_processed();
        }
        if spi_res.is_err() {
            if TOUCH_REPORT.fail_non_a3_head == [0; 4] || raw16[1] != 0 {
                TOUCH_REPORT.fail_non_a3_head.copy_from_slice(&raw16[..4]);
            }
            if irq_hit || TOUCH_REPORT.last_touch_raw16 == [0; 16] {
                TOUCH_REPORT.last_touch_ack = ack;
                TOUCH_REPORT.last_touch_raw16 = raw16;
            }
            if irq_hit {
                TOUCH_REPORT.pkt_err_count = TOUCH_REPORT.pkt_err_count.wrapping_add(1);
                CONSECUTIVE_SPI_ERRS.fetch_add(1, Ordering::Relaxed);
            }
            return 0;
        }

        TOUCH_REPORT.last_touch_ack = ack;
        TOUCH_REPORT.last_touch_raw16 = raw16;
        TOUCH_REPORT.last_touch_via_irq = irq_hit;
        TOUCH_REPORT.last_pkt_id = pkt[0];
        TOUCH_REPORT.ack_rx_count = TOUCH_REPORT.ack_rx_count.wrapping_add(1);
        if TOUCH_REPORT.last_ack_raw16 == [0; 16] || (pkt[0] != 0x00 && pkt[0] != 0xFF) {
            TOUCH_REPORT.last_ack_raw16 = raw16;
            TOUCH_REPORT.last_ack_tail8.copy_from_slice(&pkt[P5_X_DEMO_PACKET_LEN - 8..P5_X_DEMO_PACKET_LEN]);
            TOUCH_REPORT.last_ack_calc_sum = calc_packet_checksum(&pkt[..P5_X_DEMO_PACKET_LEN - 1]);
        }

        let panel_w = TOUCH_REPORT.panel_w as u32;
        let panel_h = TOUCH_REPORT.panel_h as u32;
        let trans_xy = TOUCH_REPORT.trans_xy;

        if let Some(frame) = decode_demo_ap_frame_full(&pkt, panel_w, panel_h, trans_xy) {
            CONSECUTIVE_SPI_ERRS.store(0, Ordering::Release);
            TOUCH_REPORT.pkt_ok_count = TOUCH_REPORT.pkt_ok_count.wrapping_add(1);
            TOUCH_REPORT.checkpoint = TouchHwCheckpoint::ReadyPacketsFlowing;
            if irq_hit {
                TOUCH_REPORT.irq_touch_pkts = TOUCH_REPORT.irq_touch_pkts.wrapping_add(1);
            } else {
                TOUCH_REPORT.poll_touch_pkts = TOUCH_REPORT.poll_touch_pkts.wrapping_add(1);
            }
            TOUCH_REPORT.finger_count = frame.finger_count;
            TOUCH_REPORT.last_contact_id = frame.primary_id;

            let mut transitions = [TrackedTouchTransition {
                point: KernelTouchPoint {
                    id: 0,
                    x: 0,
                    y: 0,
                    pressure: 0,
                    action: KernelTouchAction::Cancel,
                },
                is_primary_shell: false,
            }; 20];
            let cnt = MULTI_TOUCH_TRACKER.process_frame(&frame, &mut transitions);
            TOUCH_REPORT.touch_down = MULTI_TOUCH_TRACKER.is_any_down();
            if frame.finger_count > 0 {
                let pc = frame.contacts[MULTI_TOUCH_TRACKER.primary_contact_id().unwrap_or(frame.primary_id) as usize];
                TOUCH_REPORT.last_x = pc.x;
                TOUCH_REPORT.last_y = pc.y;
            }
            let emit_n = core::cmp::min(cnt, out.len());
            for i in 0..emit_n {
                out[i] = (transitions[i].point, irq_hit, transitions[i].is_primary_shell);
            }
            emit_n
        } else {
            if irq_hit || (pkt[0] != 0x00 && pkt[0] != 0xFF) {
                TOUCH_REPORT.pkt_err_count = TOUCH_REPORT.pkt_err_count.wrapping_add(1);
                CONSECUTIVE_SPI_ERRS.fetch_add(1, Ordering::Relaxed);
            }
            0
        }
    }
}

/// Backward-compatible single-event touch polling wrapper returning primary transitions.
#[cfg(not(test))]
pub fn poll_capacitive_touch() -> Option<(KernelTouchPoint, bool)> {
    let mut batch = [(
        KernelTouchPoint {
            id: 0,
            x: 0,
            y: 0,
            pressure: 0,
            action: KernelTouchAction::Cancel,
        },
        false,
        false,
    ); 20];
    let n = poll_capacitive_touch_events(&mut batch);
    for &(pt, via_irq, is_primary) in &batch[..n] {
        if is_primary {
            return Some((pt, via_irq));
        }
    }
    if n > 0 {
        let (pt, via_irq, _) = batch[0];
        return Some((pt, via_irq));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_real_blocked_firmware_and_crc32_mpeg2() {
        assert_eq!(crc32_mpeg2(b"123456789"), 0x0376_E6E7);
        let (ap_crc, total_len, descs, n) = parse_blocked_fw(FW_ILITEK_BLOCKED).unwrap();
        assert_eq!(ap_crc, 0xFEA9_BCBD);
        assert_eq!(total_len, 127_488);
        assert_eq!(n, 4);
        assert_eq!(descs[0].block_id, 1);
        assert_eq!(descs[0].target_addr, 0x0000_0000);
        assert_eq!(descs[0].length, 0x14000);
        assert_eq!(descs[1].block_id, 2);
        assert_eq!(descs[1].target_addr, 0x0002_0870);
        assert_eq!(descs[1].length, 0x2000);
        assert_eq!(descs[2].block_id, 3);
        assert_eq!(descs[2].target_addr, 0x0002_0670);
        assert_eq!(descs[2].length, 0x0200);
        assert_eq!(descs[3].block_id, 5);
        assert_eq!(descs[3].target_addr, 0x0001_4000);
        assert_eq!(descs[3].length, 0x9000);

        let payload = &FW_ILITEK_BLOCKED[96..];
        let b1 = &payload[descs[0].data_offset as usize..descs[0].data_offset as usize + descs[0].length as usize];
        let b2 = &payload[descs[1].data_offset as usize..descs[1].data_offset as usize + descs[1].length as usize];
        let b3 = &payload[descs[2].data_offset as usize..descs[2].data_offset as usize + descs[2].length as usize];
        let b5 = &payload[descs[3].data_offset as usize..descs[3].data_offset as usize + descs[3].length as usize];
        assert_eq!(crc32_mpeg2(&b1[..0x13FFC]), ap_crc);
        assert_eq!(crc32_mpeg2(&b2[..0x1FFC]), 0xCA3E_7527);
        assert_eq!(crc32_mpeg2(&b3[..0x01FC]), 0x94D9_C4DD);
        assert_eq!(crc32_mpeg2(&b5[..0x8FFC]), 0xE11B_809C);
        let mut streamed = 0xFFFF_FFFFu32;
        for chunk in b1[..0x13FFC].chunks(32) {
            streamed = crc32_mpeg2_update(streamed, chunk);
        }
        assert_eq!(streamed, ap_crc);
    }

    #[test]
    fn test_demo_ap_packet_checksum_and_coord_decoding() {
        let mut pkt = [0xFFu8; P5_X_DEMO_PACKET_LEN];
        pkt[0] = P5_X_DEMO_PACKET_ID;
        // Finger 0 at raw (1024, 1024) => center of 2048x2048 => (540, 1230) on 1080x2460
        // xop = 1024 = 0x400 -> (b1 >> 4)=0x4, b2=0x00
        // yop = 1024 = 0x400 -> (b1 & 0xF)=0x4, b3=0x00
        pkt[1] = 0x44;
        pkt[2] = 0x00;
        pkt[3] = 0x00;
        pkt[4] = 0x10; // extra byte
        pkt[P5_X_DEMO_PACKET_LEN - 1] = calc_packet_checksum(&pkt[..P5_X_DEMO_PACKET_LEN - 1]);

        let decoded = decode_demo_ap_packet(&pkt, 1080, 2460, false).unwrap();
        assert_eq!(decoded, (1, 540, 1230));
        let with_id = decode_demo_ap_packet_with_id(&pkt, 1080, 2460, false).unwrap();
        assert_eq!(with_id.primary_id, 0);

        // Parse embedded fw_info @ 0x13FB0
        let (_, _, descs, _) = parse_blocked_fw(FW_ILITEK_BLOCKED).unwrap();
        let payload = &FW_ILITEK_BLOCKED[96..];
        let b1 = &payload[descs[0].data_offset as usize..descs[0].data_offset as usize + descs[0].length as usize];
        let (core, proto, fw, pw, ph) = parse_hex_fw_info(b1).unwrap();
        assert_eq!(core, 0x0104_0608);
        assert_eq!(proto, 0x0506_00);
        assert_eq!(fw, 0x1000_0A00);
        assert_eq!((pw, ph), (1080, 2460));

        // Corrupt checksum must be rejected
        pkt[P5_X_DEMO_PACKET_LEN - 1] ^= 1;
        assert_eq!(decode_demo_ap_packet(&pkt, 1080, 2460, false), None);
    }

    #[test]
    fn test_ap_stage_and_int9_summary() {
        assert_eq!(ap_stage_name(1), "1:RESET_DONE");
        assert_eq!(ap_stage_name(4), "4:0X24_READ");
        let mut samples = [1u8; 30];
        samples[0] = 0;
        samples[5] = 0;
        assert_eq!(count_int9_low_samples(&samples), 2);
    }
}

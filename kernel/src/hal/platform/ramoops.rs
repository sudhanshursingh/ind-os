//! Ind OS Persistent DRAM Crash/Boot Log (`ramoops` / `pstore` equivalent) & `/proc` Telemetry Counters
//!
//! Operates strictly with static zero-heap buffers (`Rule N-01`) inside a safe tail carveout of the
//! bootloader-mapped `cont_splash_region` (`0x9c00_0000..0x9d70_0000`, Normal-NC DRAM) when verified
//! clear of active scanout, plus an in-RAM mirror for host/QEMU verification.
//!
//! Persists boot sequence, stage markers, and fatal panic backtrace across warm resets / watchdog
//! resets so physical failures leave actionable `last_kmsg` evidence instead of a blank screen.

#![allow(dead_code)]

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub const RAMOOPS_MAGIC: u64 = 0x494E_444B_524D_5031; // "INDKRMP1"
pub const RAMOOPS_FORMAT_VERSION: u32 = 1;
pub const RAMOOPS_CARVEOUT_SIZE: usize = 0x4_0000; // 256 KiB
pub const RAMOOPS_HEADER_BYTES: usize = 64;
pub const RAMOOPS_RING_BYTES: usize = 16_384;
pub const RAMOOPS_PREVIEW_BYTES: usize = 4_096;
const PANEL_FB_BYTES: usize = 1080 * 2460 * 4; // 10,627,200 B

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RamoopsRecordType {
    None = 0,
    BootLog = 1,
    Panic = 2,
    Exception = 3,
}

impl RamoopsRecordType {
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::BootLog,
            2 => Self::Panic,
            3 => Self::Exception,
            _ => Self::None,
        }
    }
}

/// Memory attribute & cache strategy documented per `page_table.rs` (`PTE_ATTR_NORMAL_NC`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RamoopsMappingMode {
    NormalNonCacheable = 0,
    NormalWriteBack = 1,
}

/// 64-byte torn-write-protected ramoops header (compatible with v0 zeroed trailing fields).
/// Ordering: payload writes -> `dsb st` (plus `dc cvac` if Normal-WB) -> header w/ matching `commit_seq` + `commit_seq_end` -> `dsb sy`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RamoopsHeader {
    pub magic: u64,            // +0..+8
    pub boot_seq: u32,         // +8..+12
    pub write_head: u32,       // +12..+16
    pub total_written: u32,    // +16..+20
    pub panic_recorded: u32,   // +20..+24
    pub crc32: u32,            // +24..+28
    pub version: u32,          // +28..+32 (`RAMOOPS_FORMAT_VERSION = 1`)
    pub commit_seq: u64,       // +32..+40 (pre-commit sequence)
    pub record_type: u32,      // +40..+44 (`RamoopsRecordType`)
    pub last_record_len: u32,  // +44..+48
    pub commit_seq_end: u64,   // +48..+56 (must equal `commit_seq` when commit is complete)
    pub _reserved: [u32; 2],   // +56..+64
}

impl RamoopsHeader {
    pub const fn empty() -> Self {
        Self {
            magic: 0,
            boot_seq: 0,
            write_head: 0,
            total_written: 0,
            panic_recorded: 0,
            crc32: 0,
            version: RAMOOPS_FORMAT_VERSION,
            commit_seq: 0,
            record_type: 0,
            last_record_len: 0,
            commit_seq_end: 0,
            _reserved: [0; 2],
        }
    }
}

/// Aligns `[addr .. addr + len)` to exact AArch64 `line_size` (`CTR_EL0.DminLine`) boundaries.
pub const fn align_dcache_line_range(addr: usize, len: usize, line_size: usize) -> (usize, usize) {
    if len == 0 || line_size == 0 || !line_size.is_power_of_two() {
        return (addr, 0);
    }
    let start = addr & !(line_size - 1);
    let end = match addr.checked_add(len) {
        Some(v) => match v.checked_add(line_size - 1) {
            Some(up) => up & !(line_size - 1),
            None => return (start, usize::MAX & !(line_size - 1)),
        },
        None => return (start, usize::MAX & !(line_size - 1)),
    };
    (start, end)
}

#[inline]
fn persist_ramoops_range(va_start: usize, len: usize, mode: RamoopsMappingMode) {
    if len == 0 || va_start == 0 {
        return;
    }
    #[cfg(all(not(test), target_arch = "aarch64"))]
    match mode {
        RamoopsMappingMode::NormalNonCacheable => {
            // `cont_splash_region` (`page_table.rs:145-148`) is mapped `PTE_ATTR_NORMAL_NC`:
            // stores bypass WB D-cache directly to PoC; enforce store ordering via `dsb sy`.
            let _ = va_start;
            unsafe {
                core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            }
        }
        RamoopsMappingMode::NormalWriteBack => {
            let line_size = crate::hal::platform::hanoip_resources::dcache_line_size();
            let (mut line, end) = align_dcache_line_range(va_start, len, line_size);
            while line < end {
                // SAFETY: Aligned VA inside mapped kernel Normal-WB ramoops range.
                unsafe {
                    core::arch::asm!("dc cvac, {}", in(reg) line, options(nostack, preserves_flags));
                }
                line = line.saturating_add(line_size);
            }
            unsafe {
                core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            }
        }
    }
    #[cfg(any(test, not(target_arch = "aarch64")))]
    let _ = (va_start, len, mode);
}

/// Simple deterministic FNV-1a/CRC-style 32-bit digest for ramoops integrity check (no LUT needed).
const fn digest_bytes(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

pub const BLOCK_TAG_NONE: u32 = 0;
pub const BLOCK_TAG_TOUCH_SPI: u32 = 1;
pub const BLOCK_TAG_SNAPSHOT: u32 = 2;
pub const BLOCK_TAG_PMIC_SPMI: u32 = 3;
pub const BLOCK_TAG_UI_RENDER: u32 = 4;
pub const BLOCK_TAG_SHADOW_FLUSH: u32 = 5;
pub const BLOCK_TAG_VBLANK_WAIT: u32 = 6;
pub const BLOCK_TAG_IDLE_SLICE: u32 = 7;
pub const BLOCK_TAG_BOOT_INIT: u32 = 8;

/// Pure-integer helper converting `CNTPCT_EL0` delta ticks to microseconds.
#[inline]
pub const fn ticks_to_us(delta_ticks: u64, cntfrq_hz: u64) -> u32 {
    if cntfrq_hz == 0 {
        return 0;
    }
    let us = (delta_ticks as u128).saturating_mul(1_000_000) / (cntfrq_hz as u128);
    if us > u32::MAX as u128 {
        u32::MAX
    } else {
        us as u32
    }
}

/// Pure-integer helper converting `CNTPCT_EL0` delta ticks to milliseconds.
#[inline]
pub const fn ticks_to_ms(delta_ticks: u64, cntfrq_hz: u64) -> u32 {
    if cntfrq_hz == 0 {
        return 0;
    }
    let ms = (delta_ticks as u128).saturating_mul(1_000) / (cntfrq_hz as u128);
    if ms > u32::MAX as u128 {
        u32::MAX
    } else {
        ms as u32
    }
}

/// Lock-free atomic `/proc`-style performance & subsystem counters for physical bring-up triage.
pub struct ProcPerfCounters {
    pub frame_count: AtomicU64,
    pub full_frames: AtomicU64,
    pub region_frames: AtomicU64,
    pub last_frame_us: AtomicU32,
    pub max_frame_us: AtomicU32,
    pub last_dirty_pct: AtomicU32,
    pub dirty_pct_accum: AtomicU64,
    pub vsync_wait_us: AtomicU32,
    pub vsync_timeouts: AtomicU32,
    pub double_buffered: AtomicBool,
    pub vsync_locked: AtomicBool,
    pub touch_irq_count: AtomicU32,
    pub touch_poll_count: AtomicU32,
    pub touch_rate_hz: AtomicU32,
    pub touch_irq_per_sec: AtomicU32,
    pub touch_report_per_sec: AtomicU32,
    pub touch_ui_consume_per_sec: AtomicU32,
    pub touch_last_spi_us: AtomicU32,
    pub touch_max_spi_us: AtomicU32,
    pub touch_queue_depth: AtomicU32,
    pub touch_queue_max_depth: AtomicU32,
    pub touch_queue_drops: AtomicU32,
    pub touch_moves_coalesced: AtomicU32,
    pub touch_input_to_render_us: AtomicU32,
    pub touch_max_input_to_render_us: AtomicU32,
    pub touch_cadence_us: AtomicU32,
    pub touch_edge_dropped: AtomicU32,
    pub touch_debug_overlay: AtomicBool,
    pub touch_dbg_hits: AtomicU32,
    pub touch_dbg_misses: AtomicU32,
    pub loop_last_us: AtomicU32,
    pub loop_max_us: AtomicU32,
    pub longest_block_us: AtomicU32,
    pub longest_block_tag: AtomicU32,
    pub last_bl_write_us: AtomicU32,
    pub bl_write_count: AtomicU32,
    pub battery_soc_pct: AtomicU32,
    pub battery_estimated: AtomicBool,
    pub panel_hw_hz: AtomicU32,
    pub target_refresh_hz: AtomicU32,
    pub disp_measured_vsync_us: AtomicU32,
    pub disp_render_fps: AtomicU32,
    pub disp_missed_frames: AtomicU32,
    pub disp_pacing_le8ms: AtomicU32,
    pub disp_pacing_8_12ms: AtomicU32,
    pub disp_pacing_12_20ms: AtomicU32,
    pub disp_pacing_gt20ms: AtomicU32,
    pub disp_dfps_switched: AtomicBool,
    pub wifi_state_code: AtomicU32,
    pub bt_state_code: AtomicU32,
    pub modem_stage_code: AtomicU32,
    pub audio_route_code: AtomicU32,
    pub camera_stage_code: AtomicU32,
    pub boot_to_home_ms: AtomicU32,
    pub boot_milestone_mask: AtomicU32,
    pub boot_m1_handoff_ms: AtomicU32,
    pub boot_m2_disp_ctrl_ms: AtomicU32,
    pub boot_m3_panel_bl_ms: AtomicU32,
    pub boot_m4_fb_map_ms: AtomicU32,
    pub boot_m5_splash_own_ms: AtomicU32,
    pub boot_m6_first_frame_ms: AtomicU32,
    pub boot_m7_dbl_buf_ms: AtomicU32,
    pub boot_m8_scanout_ms: AtomicU32,
    pub boot_touch_init_ms: AtomicU32,
    pub boot_persist_ms: AtomicU32,
    pub boot_bl_pct: AtomicU32,
    pub boot_theme_code: AtomicU32,
    pub boot_shadow_is_cached: AtomicBool,
    pub m5_core0_preflight_ok: AtomicBool,
    pub m5_gicv3_live_ok: AtomicBool,
    pub m5_timer_ppi: AtomicU32,
    pub m5_irq_ticks_boot_delta: AtomicU32,
    pub m5_el0_boot_verified: AtomicBool,
    pub m5_el0_last_exit: AtomicU32,
    pub m5_time_to_first_el0_ms: AtomicU32,
    pub m5_coexist_cycles: AtomicU64,
    pub m5_el0_reaped_total: AtomicU64,
    pub m5_idle_entries: AtomicU64,
    pub m5_idle_wakeups: AtomicU64,
    pub m5_cap_shm_leaks: AtomicU32,
    pub m6_smp_discovered_cpus: AtomicU32,
    pub m6_smp_online_cpus: AtomicU32,
    pub m6_smp_online_mask: AtomicU32,
    pub m6_smp_hw_ipi_verified: AtomicBool,
    pub m9_loop_hb: AtomicU64,
    pub m9_el0_stage: AtomicU32,
    pub m9_ux_pushes: AtomicU32,
}

impl ProcPerfCounters {
    pub const fn new() -> Self {
        Self {
            frame_count: AtomicU64::new(0),
            full_frames: AtomicU64::new(0),
            region_frames: AtomicU64::new(0),
            last_frame_us: AtomicU32::new(0),
            max_frame_us: AtomicU32::new(0),
            last_dirty_pct: AtomicU32::new(0),
            dirty_pct_accum: AtomicU64::new(0),
            vsync_wait_us: AtomicU32::new(0),
            vsync_timeouts: AtomicU32::new(0),
            double_buffered: AtomicBool::new(false),
            vsync_locked: AtomicBool::new(false),
            touch_irq_count: AtomicU32::new(0),
            touch_poll_count: AtomicU32::new(0),
            touch_rate_hz: AtomicU32::new(0),
            touch_irq_per_sec: AtomicU32::new(0),
            touch_report_per_sec: AtomicU32::new(0),
            touch_ui_consume_per_sec: AtomicU32::new(0),
            touch_last_spi_us: AtomicU32::new(0),
            touch_max_spi_us: AtomicU32::new(0),
            touch_queue_depth: AtomicU32::new(0),
            touch_queue_max_depth: AtomicU32::new(0),
            touch_queue_drops: AtomicU32::new(0),
            touch_moves_coalesced: AtomicU32::new(0),
            touch_input_to_render_us: AtomicU32::new(0),
            touch_max_input_to_render_us: AtomicU32::new(0),
            touch_cadence_us: AtomicU32::new(0),
            touch_edge_dropped: AtomicU32::new(0),
            touch_debug_overlay: AtomicBool::new(false),
            touch_dbg_hits: AtomicU32::new(0),
            touch_dbg_misses: AtomicU32::new(0),
            loop_last_us: AtomicU32::new(0),
            loop_max_us: AtomicU32::new(0),
            longest_block_us: AtomicU32::new(0),
            longest_block_tag: AtomicU32::new(BLOCK_TAG_NONE),
            last_bl_write_us: AtomicU32::new(0),
            bl_write_count: AtomicU32::new(0),
            battery_soc_pct: AtomicU32::new(u32::MAX),
            battery_estimated: AtomicBool::new(false),
            panel_hw_hz: AtomicU32::new(0),
            target_refresh_hz: AtomicU32::new(120),
            disp_measured_vsync_us: AtomicU32::new(0),
            disp_render_fps: AtomicU32::new(0),
            disp_missed_frames: AtomicU32::new(0),
            disp_pacing_le8ms: AtomicU32::new(0),
            disp_pacing_8_12ms: AtomicU32::new(0),
            disp_pacing_12_20ms: AtomicU32::new(0),
            disp_pacing_gt20ms: AtomicU32::new(0),
            disp_dfps_switched: AtomicBool::new(false),
            wifi_state_code: AtomicU32::new(0),
            bt_state_code: AtomicU32::new(0),
            modem_stage_code: AtomicU32::new(0),
            audio_route_code: AtomicU32::new(0),
            camera_stage_code: AtomicU32::new(0),
            boot_to_home_ms: AtomicU32::new(0),
            boot_milestone_mask: AtomicU32::new(0),
            boot_m1_handoff_ms: AtomicU32::new(0),
            boot_m2_disp_ctrl_ms: AtomicU32::new(0),
            boot_m3_panel_bl_ms: AtomicU32::new(0),
            boot_m4_fb_map_ms: AtomicU32::new(0),
            boot_m5_splash_own_ms: AtomicU32::new(0),
            boot_m6_first_frame_ms: AtomicU32::new(0),
            boot_m7_dbl_buf_ms: AtomicU32::new(0),
            boot_m8_scanout_ms: AtomicU32::new(0),
            boot_touch_init_ms: AtomicU32::new(0),
            boot_persist_ms: AtomicU32::new(0),
            boot_bl_pct: AtomicU32::new(0),
            boot_theme_code: AtomicU32::new(0),
            boot_shadow_is_cached: AtomicBool::new(false),
            m5_core0_preflight_ok: AtomicBool::new(false),
            m5_gicv3_live_ok: AtomicBool::new(false),
            m5_timer_ppi: AtomicU32::new(0),
            m5_irq_ticks_boot_delta: AtomicU32::new(0),
            m5_el0_boot_verified: AtomicBool::new(false),
            m5_el0_last_exit: AtomicU32::new(0),
            m5_time_to_first_el0_ms: AtomicU32::new(0),
            m5_coexist_cycles: AtomicU64::new(0),
            m5_el0_reaped_total: AtomicU64::new(0),
            m5_idle_entries: AtomicU64::new(0),
            m5_idle_wakeups: AtomicU64::new(0),
            m5_cap_shm_leaks: AtomicU32::new(0),
            m6_smp_discovered_cpus: AtomicU32::new(1),
            m6_smp_online_cpus: AtomicU32::new(1),
            m6_smp_online_mask: AtomicU32::new(1),
            m6_smp_hw_ipi_verified: AtomicBool::new(false),
            m9_loop_hb: AtomicU64::new(0),
            m9_el0_stage: AtomicU32::new(0),
            m9_ux_pushes: AtomicU32::new(0),
        }
    }

    pub fn record_boot_milestone(&self, idx: u8, ms_since_entry: u32) {
        if !(1..=8).contains(&idx) {
            return;
        }
        let bit = 1u32 << (idx - 1);
        let prev = self.boot_milestone_mask.fetch_or(bit, Ordering::Relaxed);
        if (prev & bit) != 0 {
            return;
        }
        match idx {
            1 => self.boot_m1_handoff_ms.store(ms_since_entry, Ordering::Relaxed),
            2 => self.boot_m2_disp_ctrl_ms.store(ms_since_entry, Ordering::Relaxed),
            3 => self.boot_m3_panel_bl_ms.store(ms_since_entry, Ordering::Relaxed),
            4 => self.boot_m4_fb_map_ms.store(ms_since_entry, Ordering::Relaxed),
            5 => self.boot_m5_splash_own_ms.store(ms_since_entry, Ordering::Relaxed),
            6 => self.boot_m6_first_frame_ms.store(ms_since_entry, Ordering::Relaxed),
            7 => self.boot_m7_dbl_buf_ms.store(ms_since_entry, Ordering::Relaxed),
            8 => {
                self.boot_m8_scanout_ms.store(ms_since_entry, Ordering::Relaxed);
                self.boot_to_home_ms.store(ms_since_entry, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    pub fn record_touch_spi(&self, spi_us: u32) {
        self.touch_last_spi_us.store(spi_us, Ordering::Relaxed);
        let prev = self.touch_max_spi_us.load(Ordering::Relaxed);
        if spi_us > prev {
            self.touch_max_spi_us.store(spi_us, Ordering::Relaxed);
        }
    }

    pub fn record_touch_queue_depth(&self, depth: u32) {
        self.touch_queue_depth.store(depth, Ordering::Relaxed);
        let prev = self.touch_queue_max_depth.load(Ordering::Relaxed);
        if depth > prev {
            self.touch_queue_max_depth.store(depth, Ordering::Relaxed);
        }
    }

    pub fn record_touch_render_latency(&self, latency_us: u32) {
        self.touch_input_to_render_us.store(latency_us, Ordering::Relaxed);
        let prev = self.touch_max_input_to_render_us.load(Ordering::Relaxed);
        if latency_us > prev {
            self.touch_max_input_to_render_us.store(latency_us, Ordering::Relaxed);
        }
    }

    pub fn record_loop_sample(&self, loop_us: u32, block_tag: u32, block_us: u32) {
        self.loop_last_us.store(loop_us, Ordering::Relaxed);
        let prev_loop = self.loop_max_us.load(Ordering::Relaxed);
        if loop_us > prev_loop {
            self.loop_max_us.store(loop_us, Ordering::Relaxed);
        }
        let prev_block = self.longest_block_us.load(Ordering::Relaxed);
        if block_us > prev_block {
            self.longest_block_us.store(block_us, Ordering::Relaxed);
            self.longest_block_tag.store(block_tag, Ordering::Relaxed);
        }
    }

    pub fn record_pacing_sample(&self, commit_delta_us: u32, active_hz: u32) {
        if commit_delta_us <= 8_500 {
            self.disp_pacing_le8ms.fetch_add(1, Ordering::Relaxed);
        } else if commit_delta_us <= 12_500 {
            self.disp_pacing_8_12ms.fetch_add(1, Ordering::Relaxed);
        } else if commit_delta_us <= 20_000 {
            self.disp_pacing_12_20ms.fetch_add(1, Ordering::Relaxed);
        } else {
            self.disp_pacing_gt20ms.fetch_add(1, Ordering::Relaxed);
        }
        let budget_us = if active_hz >= 100 { 8_333 } else { 16_667 };
        if commit_delta_us > budget_us + (budget_us / 2) {
            self.disp_missed_frames.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn record_frame(&self, is_full: bool, dirty_pct: u32, frame_us: u32, vsync_us: u32, vsync_ok: bool) {
        self.frame_count.fetch_add(1, Ordering::Relaxed);
        if is_full {
            self.full_frames.fetch_add(1, Ordering::Relaxed);
        } else {
            self.region_frames.fetch_add(1, Ordering::Relaxed);
        }
        let d = dirty_pct.min(100);
        self.last_dirty_pct.store(d, Ordering::Relaxed);
        self.dirty_pct_accum.fetch_add(d as u64, Ordering::Relaxed);
        self.last_frame_us.store(frame_us, Ordering::Relaxed);
        let prev_max = self.max_frame_us.load(Ordering::Relaxed);
        if frame_us > prev_max {
            self.max_frame_us.store(frame_us, Ordering::Relaxed);
        }
        self.vsync_wait_us.store(vsync_us, Ordering::Relaxed);
        if !vsync_ok {
            self.vsync_timeouts.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn avg_dirty_pct(&self) -> u32 {
        let frames = self.frame_count.load(Ordering::Relaxed);
        if frames == 0 {
            0
        } else {
            (self.dirty_pct_accum.load(Ordering::Relaxed) / frames) as u32
        }
    }

    pub fn record_m5_core0_preflight(
        &self,
        preflight_ok: bool,
        gicv3_live_ok: bool,
        timer_ppi: u32,
        ticks_delta: u32,
    ) {
        self.m5_core0_preflight_ok.store(preflight_ok, Ordering::Relaxed);
        self.m5_gicv3_live_ok.store(gicv3_live_ok, Ordering::Relaxed);
        self.m5_timer_ppi.store(timer_ppi, Ordering::Relaxed);
        self.m5_irq_ticks_boot_delta.store(ticks_delta, Ordering::Relaxed);
    }

    pub fn record_m5_el0_boot(
        &self,
        verified: bool,
        last_exit: u32,
        first_el0_ms: u32,
        reaped: u64,
        idle_entries: u64,
        idle_wakeups: u64,
        leaks: u32,
    ) {
        self.m5_el0_boot_verified.store(verified, Ordering::Relaxed);
        self.m5_el0_last_exit.store(last_exit, Ordering::Relaxed);
        if first_el0_ms > 0 {
            self.m5_time_to_first_el0_ms.store(first_el0_ms, Ordering::Relaxed);
        }
        self.m5_el0_reaped_total.store(reaped, Ordering::Relaxed);
        self.m5_idle_entries.store(idle_entries, Ordering::Relaxed);
        self.m5_idle_wakeups.store(idle_wakeups, Ordering::Relaxed);
        self.m5_cap_shm_leaks.store(leaks, Ordering::Relaxed);
    }

    pub fn record_m5_coexist_cycle(&self, reaped_delta: u64, leaks: u32) {
        self.m5_coexist_cycles.fetch_add(1, Ordering::Relaxed);
        self.m5_el0_reaped_total.fetch_add(reaped_delta, Ordering::Relaxed);
        if leaks > 0 {
            self.m5_cap_shm_leaks.fetch_add(leaks, Ordering::Relaxed);
        }
    }

    pub fn record_m6_smp_summary(
        &self,
        discovered: u32,
        online: u32,
        online_mask: u32,
        hw_ipi_verified: bool,
    ) {
        self.m6_smp_discovered_cpus.store(discovered, Ordering::Relaxed);
        self.m6_smp_online_cpus.store(online, Ordering::Relaxed);
        self.m6_smp_online_mask.store(online_mask, Ordering::Relaxed);
        self.m6_smp_hw_ipi_verified.store(hw_ipi_verified, Ordering::Relaxed);
    }
}

pub static PROC_COUNTERS: ProcPerfCounters = ProcPerfCounters::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamoopsStatusSnapshot {
    pub phys_backed: bool,
    pub phys_base: usize,
    pub mapping_mode: RamoopsMappingMode,
    pub boot_seq: u32,
    pub commit_seq: u64,
    pub record_type: RamoopsRecordType,
    pub prev_boot_seq: u32,
    pub prev_commit_seq: u64,
    pub prev_record_type: RamoopsRecordType,
    pub prev_panic: bool,
    pub prev_partial_recovery: bool,
    pub prev_len: u16,
    pub cur_len: u16,
    pub wrapped_bytes: u64,
    pub dropped_lines: u64,
}

struct RamoopsState {
    phys_va: usize,
    phys_pa: usize,
    mapping_mode: RamoopsMappingMode,
    boot_seq: u32,
    commit_seq: u64,
    record_type: RamoopsRecordType,
    last_record_len: u32,
    write_head: usize,
    total_written: usize,
    wrapped_bytes: u64,
    dropped_lines: u64,
    panic_recorded: bool,
    prev_boot_seq: u32,
    prev_commit_seq: u64,
    prev_record_type: RamoopsRecordType,
    prev_panic: bool,
    prev_partial_recovery: bool,
    prev_len: usize,
    prev_tail: [u8; RAMOOPS_PREVIEW_BYTES],
    cur_tail: [u8; RAMOOPS_RING_BYTES],
}

impl RamoopsState {
    const fn empty() -> Self {
        Self {
            phys_va: 0,
            phys_pa: 0,
            mapping_mode: RamoopsMappingMode::NormalNonCacheable,
            boot_seq: 1,
            commit_seq: 0,
            record_type: RamoopsRecordType::None,
            last_record_len: 0,
            write_head: 0,
            total_written: 0,
            wrapped_bytes: 0,
            dropped_lines: 0,
            panic_recorded: false,
            prev_boot_seq: 0,
            prev_commit_seq: 0,
            prev_record_type: RamoopsRecordType::None,
            prev_panic: false,
            prev_partial_recovery: false,
            prev_len: 0,
            prev_tail: [0; RAMOOPS_PREVIEW_BYTES],
            cur_tail: [0; RAMOOPS_RING_BYTES],
        }
    }

    fn snapshot(&self) -> RamoopsStatusSnapshot {
        RamoopsStatusSnapshot {
            phys_backed: self.phys_va != 0,
            phys_base: self.phys_pa,
            mapping_mode: self.mapping_mode,
            boot_seq: self.boot_seq,
            commit_seq: self.commit_seq,
            record_type: self.record_type,
            prev_boot_seq: self.prev_boot_seq,
            prev_commit_seq: self.prev_commit_seq,
            prev_record_type: self.prev_record_type,
            prev_panic: self.prev_panic,
            prev_partial_recovery: self.prev_partial_recovery,
            prev_len: self.prev_len as u16,
            cur_len: self.total_written.min(RAMOOPS_RING_BYTES) as u16,
            wrapped_bytes: self.wrapped_bytes,
            dropped_lines: RAMOOPS_DROPPED_LINES.load(Ordering::Relaxed),
        }
    }
}

const _: () = {
    assert!(core::mem::size_of::<RamoopsHeader>() == RAMOOPS_HEADER_BYTES);
};

static RAMOOPS: crate::sync::Spinlock<RamoopsState> = crate::sync::Spinlock::new(RamoopsState::empty());
static RAMOOPS_DROPPED_LINES: AtomicU64 = AtomicU64::new(0);

/// Computes a safe `256 KiB` DRAM carveout at the end of `cont_splash_region` (`fb_start..fb_end`)
/// ONLY when clear of active scanout `[scanout_fb..scanout_fb + PANEL_FB_BYTES)` + alignment margin.
pub const fn compute_safe_ramoops_phys(
    fb_start: usize,
    fb_end: usize,
    active_scanout_fb: usize,
) -> Option<usize> {
    if fb_end <= fb_start || fb_end.saturating_sub(fb_start) < PANEL_FB_BYTES + RAMOOPS_CARVEOUT_SIZE + 0x1_0000 {
        return None;
    }
    let cand = (fb_end - RAMOOPS_CARVEOUT_SIZE) & !0x3FFF;
    if cand < fb_start {
        return None;
    }
    let fb_limit = active_scanout_fb.saturating_add(PANEL_FB_BYTES);
    let cand_end = cand.saturating_add(RAMOOPS_CARVEOUT_SIZE);
    if cand < fb_limit && cand_end > active_scanout_fb {
        return None;
    }
    Some(cand)
}

#[cfg(not(test))]
pub fn init_hanoip(fb_start: usize, fb_end: usize, active_scanout_fb: usize) -> RamoopsStatusSnapshot {
    let mut phys_va = 0usize;
    let mut phys_pa = 0usize;
    if let Some(pa) = compute_safe_ramoops_phys(fb_start, fb_end, active_scanout_fb) {
        let va = crate::mm::PHYS_DIRECT_MAP + pa;
        phys_va = va;
        phys_pa = pa;
    }

    let mut st = RAMOOPS.lock();
    st.phys_va = phys_va;
    st.phys_pa = phys_pa;
    st.mapping_mode = RamoopsMappingMode::NormalNonCacheable;
    st.write_head = 0;
    st.total_written = 0;
    st.wrapped_bytes = 0;
    st.dropped_lines = 0;
    st.commit_seq = 0;
    st.record_type = RamoopsRecordType::None;
    st.last_record_len = 0;
    st.panic_recorded = false;
    st.prev_len = 0;
    st.prev_commit_seq = 0;
    st.prev_record_type = RamoopsRecordType::None;
    st.prev_panic = false;
    st.prev_partial_recovery = false;
    st.prev_boot_seq = 0;

    if phys_va != 0 {
        let mut backing = [0u8; RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
        // SAFETY: `phys_va` points into validated mapped Normal-NC `cont_splash_region` tail computed clear of scanout.
        unsafe {
            core::ptr::copy_nonoverlapping(phys_va as *const u8, backing.as_mut_ptr(), backing.len());
        }
        // Extract & validate ALL previous crash telemetry BEFORE resetting backing storage cleanly.
        parse_and_reset_backing(&mut st, &mut backing);
        // SAFETY: Persist reset current-boot header + cleared ring back into physical ramoops DRAM region.
        unsafe {
            core::ptr::copy_nonoverlapping(backing.as_ptr(), phys_va as *mut u8, backing.len());
        }
        persist_ramoops_range(phys_va, backing.len(), st.mapping_mode);
    }

    st.snapshot()
}

pub fn parse_and_reset_backing_for_test(backing: &mut [u8]) -> RamoopsStatusSnapshot {
    let mut st = RAMOOPS.lock();
    st.phys_va = 0;
    st.phys_pa = 0;
    st.mapping_mode = RamoopsMappingMode::NormalNonCacheable;
    st.write_head = 0;
    st.total_written = 0;
    st.wrapped_bytes = 0;
    st.dropped_lines = 0;
    st.commit_seq = 0;
    st.record_type = RamoopsRecordType::None;
    st.last_record_len = 0;
    st.panic_recorded = false;
    st.prev_len = 0;
    st.prev_commit_seq = 0;
    st.prev_record_type = RamoopsRecordType::None;
    st.prev_panic = false;
    st.prev_partial_recovery = false;
    st.prev_boot_seq = 0;
    if backing.len() >= RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES {
        parse_and_reset_backing(&mut st, backing);
    }
    st.snapshot()
}

fn read_u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn compute_backing_digest(hdr: &[u8], ring: &[u8]) -> u32 {
    digest_bytes(&hdr[0..24]) ^ digest_bytes(&hdr[28..RAMOOPS_HEADER_BYTES]) ^ digest_bytes(ring)
}

fn salvage_printable_log_tail(ring: &[u8], head: usize, out: &mut [u8; RAMOOPS_PREVIEW_BYTES]) -> usize {
    let mut count = 0usize;
    let mut has_printable_marker = false;
    for i in 0..RAMOOPS_RING_BYTES {
        let b = ring[(head + i) % RAMOOPS_RING_BYTES];
        if b == b'\n' || b == b'\r' || (0x20..=0x7E).contains(&b) {
            if b == b'[' || b == b'P' {
                has_printable_marker = true;
            }
            if count < RAMOOPS_PREVIEW_BYTES {
                out[count] = b;
                count += 1;
            } else {
                out.copy_within(1.., 0);
                out[RAMOOPS_PREVIEW_BYTES - 1] = b;
            }
        }
    }
    if has_printable_marker && count >= 4 {
        count
    } else {
        out.fill(0);
        0
    }
}

fn parse_and_reset_backing(st: &mut RamoopsState, backing: &mut [u8]) {
    if backing.len() < RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES {
        return;
    }
    let magic = read_u64_le(&backing[0..8]);
    let prev_boot = read_u32_le(&backing[8..12]);
    let prev_head = read_u32_le(&backing[12..16]) as usize;
    let prev_tot = read_u32_le(&backing[16..20]) as usize;
    let prev_panic = read_u32_le(&backing[20..24]) != 0;
    let stored_digest = read_u32_le(&backing[24..28]);
    let version = read_u32_le(&backing[28..32]);
    let commit_pre = read_u64_le(&backing[32..40]);
    let rec_type = RamoopsRecordType::from_u32(read_u32_le(&backing[40..44]));
    let commit_post = read_u64_le(&backing[48..56]);

    let ring = &backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
    let calc = compute_backing_digest(&backing[..RAMOOPS_HEADER_BYTES], ring);
    let legacy_calc = digest_bytes(&backing[0..24]) ^ digest_bytes(ring);
    let clean_commit = if version == RAMOOPS_FORMAT_VERSION {
        commit_pre == commit_post && calc == stored_digest
    } else if version == 0 {
        commit_pre == 0 && commit_post == 0 && (calc == stored_digest || legacy_calc == stored_digest)
    } else {
        false
    };

    if magic == RAMOOPS_MAGIC
        && version <= RAMOOPS_FORMAT_VERSION
        && clean_commit
        && prev_tot > 0
        && prev_head < RAMOOPS_RING_BYTES
    {
        st.prev_boot_seq = prev_boot;
        st.prev_commit_seq = commit_pre;
        st.prev_record_type = rec_type;
        st.prev_panic = prev_panic;
        st.prev_partial_recovery = false;
        let used = prev_tot.min(RAMOOPS_RING_BYTES);
        let take = used.min(RAMOOPS_PREVIEW_BYTES);
        let start = (prev_head + RAMOOPS_RING_BYTES - take) % RAMOOPS_RING_BYTES;
        for i in 0..take {
            st.prev_tail[i] = ring[(start + i) % RAMOOPS_RING_BYTES];
        }
        st.prev_len = take;
        st.boot_seq = prev_boot.saturating_add(1).max(1);
    } else if magic == RAMOOPS_MAGIC && version <= RAMOOPS_FORMAT_VERSION && prev_boot > 0 {
        // Torn or incomplete write (`commit_pre != commit_post` or digest mismatch):
        // salvage ONLY valid ASCII crash/log text (`prev_partial_recovery = true`), reject binary noise.
        let salvaged = salvage_printable_log_tail(ring, prev_head % RAMOOPS_RING_BYTES, &mut st.prev_tail);
        if salvaged > 0 {
            st.prev_boot_seq = prev_boot;
            st.prev_commit_seq = commit_pre.min(commit_post);
            st.prev_record_type = rec_type;
            st.prev_panic = prev_panic;
            st.prev_partial_recovery = true;
            st.prev_len = salvaged;
            st.boot_seq = prev_boot.saturating_add(1).max(1);
        } else {
            st.boot_seq = 1;
        }
    } else {
        st.boot_seq = 1;
    }

    backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES].fill(0);
    st.cur_tail.fill(0);
    write_header_to_slice(st, backing);
}

fn fill_header_bytes(st: &RamoopsState, ring: &[u8], hdr: &mut [u8; RAMOOPS_HEADER_BYTES]) {
    hdr.fill(0);
    hdr[0..8].copy_from_slice(&RAMOOPS_MAGIC.to_le_bytes());
    hdr[8..12].copy_from_slice(&st.boot_seq.to_le_bytes());
    hdr[12..16].copy_from_slice(&(st.write_head as u32).to_le_bytes());
    hdr[16..20].copy_from_slice(&(st.total_written as u32).to_le_bytes());
    hdr[20..24].copy_from_slice(&(if st.panic_recorded { 1u32 } else { 0u32 }).to_le_bytes());
    hdr[28..32].copy_from_slice(&RAMOOPS_FORMAT_VERSION.to_le_bytes());
    hdr[32..40].copy_from_slice(&st.commit_seq.to_le_bytes());
    hdr[40..44].copy_from_slice(&(st.record_type as u32).to_le_bytes());
    hdr[44..48].copy_from_slice(&st.last_record_len.to_le_bytes());
    hdr[48..56].copy_from_slice(&st.commit_seq.to_le_bytes());
    let calc = compute_backing_digest(hdr, ring);
    hdr[24..28].copy_from_slice(&calc.to_le_bytes());
}

fn write_header_to_slice(st: &RamoopsState, backing: &mut [u8]) {
    let mut hdr = [0u8; RAMOOPS_HEADER_BYTES];
    let ring = &backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
    fill_header_bytes(st, ring, &mut hdr);
    backing[..RAMOOPS_HEADER_BYTES].copy_from_slice(&hdr);
}

fn commit_record_bytes(st: &mut RamoopsState, rec_type: RamoopsRecordType, parts: &[&[u8]]) {
    let mut total_part_len = 0u32;
    for part in parts {
        total_part_len = total_part_len.saturating_add(part.len() as u32);
        for &b in *part {
            let pos = st.write_head % RAMOOPS_RING_BYTES;
            if st.total_written >= RAMOOPS_RING_BYTES {
                st.wrapped_bytes = st.wrapped_bytes.saturating_add(1);
            }
            st.cur_tail[pos] = b;
            if st.phys_va != 0 {
                // SAFETY: `phys_va + RAMOOPS_HEADER_BYTES + pos` is within mapped `RAMOOPS_CARVEOUT_SIZE`.
                unsafe {
                    core::ptr::write_volatile((st.phys_va + RAMOOPS_HEADER_BYTES + pos) as *mut u8, b);
                }
            }
            st.write_head = (pos + 1) % RAMOOPS_RING_BYTES;
            st.total_written = st.total_written.saturating_add(1);
        }
    }
    st.commit_seq = st.commit_seq.saturating_add(1);
    st.record_type = rec_type;
    st.last_record_len = total_part_len;

    if st.phys_va != 0 {
        // Phase 1: persist payload bytes cleanly before publishing header sequence & checksum.
        persist_ramoops_range(
            st.phys_va + RAMOOPS_HEADER_BYTES,
            RAMOOPS_RING_BYTES,
            st.mapping_mode,
        );
        let mut hdr = [0u8; RAMOOPS_HEADER_BYTES];
        fill_header_bytes(st, &st.cur_tail, &mut hdr);
        // SAFETY: Writing committed 64-byte header into mapped DRAM ramoops header.
        unsafe {
            core::ptr::copy_nonoverlapping(hdr.as_ptr(), st.phys_va as *mut u8, RAMOOPS_HEADER_BYTES);
        }
        // Phase 2: drain header write to PoC cleanly.
        persist_ramoops_range(st.phys_va, RAMOOPS_HEADER_BYTES, st.mapping_mode);
    }
}

pub fn record_line(tag: &str, msg: &str) {
    let Some(mut st) = RAMOOPS.try_lock() else {
        RAMOOPS_DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
        return;
    };
    commit_record_bytes(
        &mut st,
        RamoopsRecordType::BootLog,
        &[b"[", tag.as_bytes(), b"] ", msg.as_bytes(), b"\n"],
    );
}

pub fn record_panic(loc: &str, msg: &str) {
    record_panic_with_type(RamoopsRecordType::Panic, loc, msg);
}

pub fn record_panic_with_type(rec_type: RamoopsRecordType, loc: &str, msg: &str) {
    let Some(mut st) = RAMOOPS.try_lock() else {
        RAMOOPS_DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
        return;
    };
    st.panic_recorded = true;
    commit_record_bytes(
        &mut st,
        rec_type,
        &[b"PANIC ", loc.as_bytes(), b" | ", msg.as_bytes(), b"\n"],
    );
}

pub fn status() -> RamoopsStatusSnapshot {
    RAMOOPS.lock().snapshot()
}

/// Copies previous-boot `last_kmsg` bytes into `out`, falling back to current-boot log tail if clean.
pub fn copy_last_kmsg(out: &mut [u8]) -> (bool, usize) {
    let st = RAMOOPS.lock();
    if st.prev_len > 0 {
        let take = st.prev_len.min(out.len());
        out[..take].copy_from_slice(&st.prev_tail[..take]);
        return (true, take);
    }
    let used = st.total_written.min(RAMOOPS_RING_BYTES);
    let take = used.min(out.len());
    let start = (st.write_head + RAMOOPS_RING_BYTES - take) % RAMOOPS_RING_BYTES;
    for i in 0..take {
        out[i] = st.cur_tail[(start + i) % RAMOOPS_RING_BYTES];
    }
    (false, take)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramoops_persists_last_kmsg_and_panic_across_warm_boot() {
        assert_eq!(
            compute_safe_ramoops_phys(0x9c00_0000, 0x9d70_0000, 0x9c00_0000),
            Some(0x9d6c_0000)
        );
        // Reject tiny / overlapping region
        assert_eq!(compute_safe_ramoops_phys(0x9c00_0000, 0x9c90_0000, 0x9c00_0000), None);

        let mut dram = [0u8; RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
        let snap1 = parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(snap1.boot_seq, 1);
        assert!(!snap1.prev_panic);

        record_line("BOOT", "IndK starting");
        record_panic("display.rs:10", "test fault");
        {
            let st = RAMOOPS.lock();
            dram[RAMOOPS_HEADER_BYTES..].copy_from_slice(&st.cur_tail);
            write_header_to_slice(&st, &mut dram);
        }

        let snap2 = parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(snap2.prev_boot_seq, 1);
        assert_eq!(snap2.boot_seq, 2);
        assert!(snap2.prev_panic);
        assert!(snap2.prev_len > 0);
        let mut out = [0u8; 512];
        let (is_prev, len) = copy_last_kmsg(&mut out);
        assert!(is_prev);
        let s = core::str::from_utf8(&out[..len]).unwrap();
        assert!(s.contains("IndK starting") && s.contains("PANIC display.rs:10"));
    }

    #[test]
    fn proc_counters_track_frames_and_dirty_avg() {
        PROC_COUNTERS.record_frame(true, 100, 12_000, 1_500, true);
        PROC_COUNTERS.record_frame(false, 8, 2_000, 400, true);
        assert!(PROC_COUNTERS.frame_count.load(Ordering::Relaxed) >= 2);
        assert!(PROC_COUNTERS.avg_dirty_pct() <= 100);
    }

    #[test]
    fn proc_counters_record_boot_touch_loop_and_pacing() {
        let counters = ProcPerfCounters::new();
        counters.record_boot_milestone(1, 2);
        counters.record_boot_milestone(6, 85);
        counters.record_boot_milestone(6, 999);
        counters.record_boot_milestone(8, 110);
        assert_eq!(counters.boot_m1_handoff_ms.load(Ordering::Relaxed), 2);
        assert_eq!(counters.boot_m6_first_frame_ms.load(Ordering::Relaxed), 85);
        assert_eq!(counters.boot_m8_scanout_ms.load(Ordering::Relaxed), 110);
        assert_eq!(counters.boot_to_home_ms.load(Ordering::Relaxed), 110);
        counters.record_touch_spi(180);
        counters.record_touch_render_latency(2_400);
        counters.record_loop_sample(3_100, BLOCK_TAG_UI_RENDER, 1_900);
        counters.record_pacing_sample(8_200, 120);
        counters.record_pacing_sample(22_000, 120);
        assert_eq!(counters.touch_max_spi_us.load(Ordering::Relaxed), 180);
        assert_eq!(counters.touch_max_input_to_render_us.load(Ordering::Relaxed), 2_400);
        assert_eq!(counters.longest_block_tag.load(Ordering::Relaxed), BLOCK_TAG_UI_RENDER);
        assert_eq!(counters.disp_pacing_le8ms.load(Ordering::Relaxed), 1);
        assert_eq!(counters.disp_pacing_gt20ms.load(Ordering::Relaxed), 1);
        assert_eq!(counters.disp_missed_frames.load(Ordering::Relaxed), 1);
        assert_eq!(ticks_to_ms(19_200_000, 19_200_000), 1_000);
        assert_eq!(ticks_to_us(19_200, 19_200_000), 1_000);
    }

    #[test]
    fn m1b_commit_wrap_torn_and_cache_align_verification() {
        // 1. Exact cache-line range alignment (`CTR_EL0.DminLine` boundaries)
        assert_eq!(align_dcache_line_range(0x1005, 10, 64), (0x1000, 0x1040));
        assert_eq!(align_dcache_line_range(0x103F, 2, 64), (0x1000, 0x1080));
        assert_eq!(align_dcache_line_range(0x1040, 64, 64), (0x1040, 0x1080));
        assert_eq!(align_dcache_line_range(0x1000, 0, 64), (0x1000, 0));

        // 2. Wraparound + sequence continuity + warm-boot clean commit
        let mut dram = [0u8; RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
        let _ = parse_and_reset_backing_for_test(&mut dram);
        for i in 0..450 {
            record_line("SOAK", "0123456789abcdefghijklmnopqrstuvwxyz");
            let _ = i;
        }
        record_panic_with_type(RamoopsRecordType::Exception, "EXC", "VEC=0x10");
        let st_snap = status();
        assert!(st_snap.wrapped_bytes > 0);
        assert_eq!(st_snap.commit_seq, 451);
        assert_eq!(st_snap.record_type, RamoopsRecordType::Exception);
        {
            let st = RAMOOPS.lock();
            dram[RAMOOPS_HEADER_BYTES..].copy_from_slice(&st.cur_tail);
            write_header_to_slice(&st, &mut dram);
        }
        // Snapshot warm reboot preserves commit_seq & Exception type BEFORE resetting ring
        let rec = parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(rec.prev_commit_seq, 451);
        assert_eq!(rec.prev_record_type, RamoopsRecordType::Exception);
        assert!(rec.prev_panic);
        assert!(!rec.prev_partial_recovery);
        assert_eq!(rec.prev_len as usize, RAMOOPS_PREVIEW_BYTES);
        // Reset backing in dram now reflects boot_seq=2 with empty ring
        assert_eq!(read_u32_le(&dram[8..12]), 2);
        assert_eq!(read_u32_le(&dram[16..20]), 0);

        // 3. Torn commit sequence (`commit_pre != commit_post`) salvages ASCII log cleanly
        record_line("BOOT", "torn-test");
        {
            let st = RAMOOPS.lock();
            dram[RAMOOPS_HEADER_BYTES..].copy_from_slice(&st.cur_tail);
            write_header_to_slice(&st, &mut dram);
        }
        dram[48..56].copy_from_slice(&999u64.to_le_bytes()); // simulate torn commit_seq_end
        let torn = parse_and_reset_backing_for_test(&mut dram);
        assert!(torn.prev_partial_recovery);
        assert!(torn.prev_len > 0);

        // 4. Random binary corruption under valid magic must NOT pass as valid crash log
        dram.fill(0x99);
        dram[0..8].copy_from_slice(&RAMOOPS_MAGIC.to_le_bytes());
        dram[8..12].copy_from_slice(&3u32.to_le_bytes());
        dram[28..32].copy_from_slice(&RAMOOPS_FORMAT_VERSION.to_le_bytes());
        let garbage = parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(garbage.prev_len, 0);

        // 5. Unsupported future version rejected cleanly
        dram.fill(0);
        dram[0..8].copy_from_slice(&RAMOOPS_MAGIC.to_le_bytes());
        dram[8..12].copy_from_slice(&4u32.to_le_bytes());
        dram[28..32].copy_from_slice(&99u32.to_le_bytes());
        let future_ver = parse_and_reset_backing_for_test(&mut dram);
        assert_eq!(future_ver.prev_len, 0);
    }
}

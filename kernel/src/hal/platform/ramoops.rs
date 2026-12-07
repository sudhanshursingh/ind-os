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
pub const RAMOOPS_CARVEOUT_SIZE: usize = 0x4_0000; // 256 KiB
pub const RAMOOPS_HEADER_BYTES: usize = 64;
pub const RAMOOPS_RING_BYTES: usize = 16_384;
pub const RAMOOPS_PREVIEW_BYTES: usize = 4_096;
const PANEL_FB_BYTES: usize = 1080 * 2460 * 4; // 10,627,200 B

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RamoopsHeader {
    pub magic: u64,
    pub boot_seq: u32,
    pub write_head: u32,
    pub total_written: u32,
    pub panic_recorded: u32,
    pub crc32: u32,
    pub _reserved: [u32; 9],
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
            _reserved: [0; 9],
        }
    }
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
    pub touch_edge_dropped: AtomicU32,
    pub touch_debug_overlay: AtomicBool,
    pub touch_dbg_hits: AtomicU32,
    pub touch_dbg_misses: AtomicU32,
    pub last_bl_write_us: AtomicU32,
    pub bl_write_count: AtomicU32,
    pub battery_soc_pct: AtomicU32,
    pub battery_estimated: AtomicBool,
    pub wifi_state_code: AtomicU32,
    pub bt_state_code: AtomicU32,
    pub modem_stage_code: AtomicU32,
    pub audio_route_code: AtomicU32,
    pub camera_stage_code: AtomicU32,
    pub boot_to_home_ms: AtomicU32,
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
            touch_edge_dropped: AtomicU32::new(0),
            touch_debug_overlay: AtomicBool::new(false),
            touch_dbg_hits: AtomicU32::new(0),
            touch_dbg_misses: AtomicU32::new(0),
            last_bl_write_us: AtomicU32::new(0),
            bl_write_count: AtomicU32::new(0),
            battery_soc_pct: AtomicU32::new(u32::MAX),
            battery_estimated: AtomicBool::new(false),
            wifi_state_code: AtomicU32::new(0),
            bt_state_code: AtomicU32::new(0),
            modem_stage_code: AtomicU32::new(0),
            audio_route_code: AtomicU32::new(0),
            camera_stage_code: AtomicU32::new(0),
            boot_to_home_ms: AtomicU32::new(0),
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
}

pub static PROC_COUNTERS: ProcPerfCounters = ProcPerfCounters::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamoopsStatusSnapshot {
    pub phys_backed: bool,
    pub phys_base: usize,
    pub boot_seq: u32,
    pub prev_boot_seq: u32,
    pub prev_panic: bool,
    pub prev_len: u16,
    pub cur_len: u16,
}

struct RamoopsState {
    phys_va: usize,
    phys_pa: usize,
    boot_seq: u32,
    write_head: usize,
    total_written: usize,
    panic_recorded: bool,
    prev_boot_seq: u32,
    prev_panic: bool,
    prev_len: usize,
    prev_tail: [u8; RAMOOPS_PREVIEW_BYTES],
    cur_tail: [u8; RAMOOPS_RING_BYTES],
}

impl RamoopsState {
    const fn empty() -> Self {
        Self {
            phys_va: 0,
            phys_pa: 0,
            boot_seq: 1,
            write_head: 0,
            total_written: 0,
            panic_recorded: false,
            prev_boot_seq: 0,
            prev_panic: false,
            prev_len: 0,
            prev_tail: [0; RAMOOPS_PREVIEW_BYTES],
            cur_tail: [0; RAMOOPS_RING_BYTES],
        }
    }
}

static RAMOOPS: crate::sync::Spinlock<RamoopsState> = crate::sync::Spinlock::new(RamoopsState::empty());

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
    st.write_head = 0;
    st.total_written = 0;
    st.panic_recorded = false;
    st.prev_len = 0;
    st.prev_panic = false;
    st.prev_boot_seq = 0;

    if phys_va != 0 {
        let mut backing = [0u8; RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
        // SAFETY: `phys_va` points into validated mapped Normal-NC `cont_splash_region` tail computed clear of scanout.
        unsafe {
            core::ptr::copy_nonoverlapping(phys_va as *const u8, backing.as_mut_ptr(), backing.len());
        }
        parse_and_reset_backing(&mut st, &mut backing);
        // SAFETY: Persist reset current-boot header + cleared ring back into physical ramoops DRAM region.
        unsafe {
            core::ptr::copy_nonoverlapping(backing.as_ptr(), phys_va as *mut u8, backing.len());
        }
    }

    RamoopsStatusSnapshot {
        phys_backed: st.phys_va != 0,
        phys_base: st.phys_pa,
        boot_seq: st.boot_seq,
        prev_boot_seq: st.prev_boot_seq,
        prev_panic: st.prev_panic,
        prev_len: st.prev_len as u16,
        cur_len: st.total_written.min(RAMOOPS_RING_BYTES) as u16,
    }
}

pub fn parse_and_reset_backing_for_test(backing: &mut [u8]) -> RamoopsStatusSnapshot {
    let mut st = RAMOOPS.lock();
    st.phys_va = 0;
    st.phys_pa = 0;
    st.write_head = 0;
    st.total_written = 0;
    st.panic_recorded = false;
    st.prev_len = 0;
    st.prev_panic = false;
    st.prev_boot_seq = 0;
    if backing.len() >= RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES {
        parse_and_reset_backing(&mut st, backing);
    }
    RamoopsStatusSnapshot {
        phys_backed: false,
        phys_base: 0,
        boot_seq: st.boot_seq,
        prev_boot_seq: st.prev_boot_seq,
        prev_panic: st.prev_panic,
        prev_len: st.prev_len as u16,
        cur_len: st.total_written.min(RAMOOPS_RING_BYTES) as u16,
    }
}

fn read_u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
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

    let ring = &backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES];
    let calc = digest_bytes(&backing[0..24]) ^ digest_bytes(ring);
    if magic == RAMOOPS_MAGIC && calc == stored_digest && prev_tot > 0 && prev_head < RAMOOPS_RING_BYTES {
        st.prev_boot_seq = prev_boot;
        st.prev_panic = prev_panic;
        let used = prev_tot.min(RAMOOPS_RING_BYTES);
        let take = used.min(RAMOOPS_PREVIEW_BYTES);
        let start = (prev_head + RAMOOPS_RING_BYTES - take) % RAMOOPS_RING_BYTES;
        for i in 0..take {
            st.prev_tail[i] = ring[(start + i) % RAMOOPS_RING_BYTES];
        }
        st.prev_len = take;
        st.boot_seq = prev_boot.saturating_add(1).max(1);
    } else {
        st.boot_seq = 1;
    }

    backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES].fill(0);
    st.cur_tail.fill(0);
    write_header_to_slice(st, backing);
}

fn write_header_to_slice(st: &RamoopsState, backing: &mut [u8]) {
    backing[0..8].copy_from_slice(&RAMOOPS_MAGIC.to_le_bytes());
    backing[8..12].copy_from_slice(&st.boot_seq.to_le_bytes());
    backing[12..16].copy_from_slice(&(st.write_head as u32).to_le_bytes());
    backing[16..20].copy_from_slice(&(st.total_written as u32).to_le_bytes());
    backing[20..24].copy_from_slice(&(if st.panic_recorded { 1u32 } else { 0u32 }).to_le_bytes());
    backing[28..RAMOOPS_HEADER_BYTES].fill(0);
    let calc = digest_bytes(&backing[0..24])
        ^ digest_bytes(&backing[RAMOOPS_HEADER_BYTES..RAMOOPS_HEADER_BYTES + RAMOOPS_RING_BYTES]);
    backing[24..28].copy_from_slice(&calc.to_le_bytes());
}

fn append_bytes_locked(st: &mut RamoopsState, bytes: &[u8]) {
    for &b in bytes {
        let pos = st.write_head % RAMOOPS_RING_BYTES;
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
    if st.phys_va != 0 {
        let mut hdr_and_digest = [0u8; RAMOOPS_HEADER_BYTES];
        hdr_and_digest[0..8].copy_from_slice(&RAMOOPS_MAGIC.to_le_bytes());
        hdr_and_digest[8..12].copy_from_slice(&st.boot_seq.to_le_bytes());
        hdr_and_digest[12..16].copy_from_slice(&(st.write_head as u32).to_le_bytes());
        hdr_and_digest[16..20].copy_from_slice(&(st.total_written as u32).to_le_bytes());
        hdr_and_digest[20..24].copy_from_slice(&(if st.panic_recorded { 1u32 } else { 0u32 }).to_le_bytes());
        let calc = digest_bytes(&hdr_and_digest[0..24]) ^ digest_bytes(&st.cur_tail);
        hdr_and_digest[24..28].copy_from_slice(&calc.to_le_bytes());
        // SAFETY: Writing fixed 64-byte header into mapped Normal-NC DRAM ramoops header.
        unsafe {
            core::ptr::copy_nonoverlapping(hdr_and_digest.as_ptr(), st.phys_va as *mut u8, RAMOOPS_HEADER_BYTES);
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
}

pub fn record_line(tag: &str, msg: &str) {
    let mut st = RAMOOPS.lock();
    append_bytes_locked(&mut st, b"[");
    append_bytes_locked(&mut st, tag.as_bytes());
    append_bytes_locked(&mut st, b"] ");
    append_bytes_locked(&mut st, msg.as_bytes());
    append_bytes_locked(&mut st, b"\n");
}

pub fn record_panic(loc: &str, msg: &str) {
    let mut st = RAMOOPS.lock();
    st.panic_recorded = true;
    append_bytes_locked(&mut st, b"PANIC ");
    append_bytes_locked(&mut st, loc.as_bytes());
    append_bytes_locked(&mut st, b" | ");
    append_bytes_locked(&mut st, msg.as_bytes());
    append_bytes_locked(&mut st, b"\n");
}

pub fn status() -> RamoopsStatusSnapshot {
    let st = RAMOOPS.lock();
    RamoopsStatusSnapshot {
        phys_backed: st.phys_va != 0,
        phys_base: st.phys_pa,
        boot_seq: st.boot_seq,
        prev_boot_seq: st.prev_boot_seq,
        prev_panic: st.prev_panic,
        prev_len: st.prev_len as u16,
        cur_len: st.total_written.min(RAMOOPS_RING_BYTES) as u16,
    }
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
            let mut st = RAMOOPS.lock();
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
}

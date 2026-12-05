//! IndK System Wall-Clock Time Service (`SP-119`)
//!
//! Grounds real time strictly in verified hardware sources:
//! - QEMU `virt`: DTB `"arm,pl031"` (`0x0901_0000`) PrimeCell ID + `RTCCR`/`RTCDR` anchor
//! - Progression: Monotonic ARMv8 Generic Timer `CNTPCT_EL0` / `CNTFRQ_EL0`
//! - SM7150 (`hanoip`): `qcom,pm6150_rtc` (`qcom,qpnp-rtc`, SPMI SID=0 @ `0x6000/0x6100`)
//!   discovered read-only via DTB & SPMI Arbiter status without issuing unserialized SPMI
//!   bus writes; reports `WallClockSource::UnsetMonotonicOnly` until user sets time cleanly.

use crate::drivers::timer::{read_count_serialized, validate_cntfrq_hz};
use crate::mm::dtb::MmioCategory;
use crate::mm::page_table::PAGE_SIZE_16K;
use crate::mm::{PageTableManager16K, HARDWARE_INVENTORY, PHYS_DIRECT_MAP};
use crate::sync::Spinlock;
use crate::ui::clock::WallClockSource;

const PL031_RTCDR: usize = 0x000;
const PL031_RTCCR: usize = 0x00C;
const PL031_PERIPHID0: usize = 0xFE0;
const PL031_PCELLID0: usize = 0xFF0;
const PL031_PCELLID_EXPECTED: u32 = 0xB105_F00D;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemTimeSnapshot {
    pub source: WallClockSource,
    pub utc_epoch_sec: i64,
    pub subsec_ms: u32,
    pub monotonic_ms: u64,
    pub cntfrq_hz: u64,
    pub pl031_present: bool,
    pub pl031_base: usize,
    pub pm6150_rtc_dtb_present: bool,
    pub pm6150_rtc_status: &'static str,
}

impl SystemTimeSnapshot {
    pub const fn empty() -> Self {
        Self {
            source: WallClockSource::UnsetMonotonicOnly,
            utc_epoch_sec: 0,
            subsec_ms: 0,
            monotonic_ms: 0,
            cntfrq_hz: 0,
            pl031_present: false,
            pl031_base: 0,
            pm6150_rtc_dtb_present: false,
            pm6150_rtc_status: "UNPROBED",
        }
    }
}

#[derive(Clone, Copy)]
struct WallClockState {
    source: WallClockSource,
    anchor_utc_sec: i64,
    anchor_cntpct: u64,
    boot_cntpct: u64,
    cntfrq_hz: u64,
    pl031_base: usize,
    pl031_verified: bool,
    pm6150_rtc_dtb_present: bool,
    pm6150_rtc_status: &'static str,
    tz_offset_sec: i32,
    clock_24h: bool,
}

impl WallClockState {
    const fn new() -> Self {
        Self {
            source: WallClockSource::UnsetMonotonicOnly,
            anchor_utc_sec: 0,
            anchor_cntpct: 0,
            boot_cntpct: 0,
            cntfrq_hz: 0,
            pl031_base: 0,
            pl031_verified: false,
            pm6150_rtc_dtb_present: false,
            pm6150_rtc_status: "UNPROBED",
            tz_offset_sec: crate::ui::clock::TimezoneId::Ist.offset_sec(),
            clock_24h: true,
        }
    }
}

static WALL_CLOCK: Spinlock<WallClockState> = Spinlock::new(WallClockState::new());

/// Read-only PL031 PrimeCell register read; only valid after DTB + TTBR1 mapping checks.
#[inline]
unsafe fn read_pl031_reg(phys_base: usize, offset: usize) -> u32 {
    core::ptr::read_volatile((PHYS_DIRECT_MAP + phys_base + offset) as *const u32)
}

fn read_pl031_hardware_epoch(phys_base: usize) -> Option<i64> {
    // SAFETY: Caller verified DTB "arm,pl031" and mapped 16KB DEVICE_MMIO page in TTBR1.
    let (periph0, cid0, cid1, cid2, cid3, ctrl, dr) = unsafe {
        (
            read_pl031_reg(phys_base, PL031_PERIPHID0) & 0xFF,
            read_pl031_reg(phys_base, PL031_PCELLID0) & 0xFF,
            read_pl031_reg(phys_base, PL031_PCELLID0 + 0x04) & 0xFF,
            read_pl031_reg(phys_base, PL031_PCELLID0 + 0x08) & 0xFF,
            read_pl031_reg(phys_base, PL031_PCELLID0 + 0x0C) & 0xFF,
            read_pl031_reg(phys_base, PL031_RTCCR),
            read_pl031_reg(phys_base, PL031_RTCDR),
        )
    };
    let pcell_id = cid0 | (cid1 << 8) | (cid2 << 16) | (cid3 << 24);
    if periph0 != 0x31 || pcell_id != PL031_PCELLID_EXPECTED {
        return None;
    }
    if (ctrl & 1) == 0 || dr == 0 {
        return None;
    }
    Some(dr as i64)
}

/// Maps PL031 RTC MMIO page into kernel 16KB TTBR1 direct-map before MMU activation.
pub fn map_wall_clock_mmio(pt_mgr: &mut PageTableManager16K) -> Option<usize> {
    if env!("INDK_PLATFORM") == "hanoip" {
        return None;
    }
    let pl031_dtb_base = {
        let inv = HARDWARE_INVENTORY.lock();
        inv.dtb
            .find_by_category_and_compat(MmioCategory::Rtc, "arm,pl031")
            .filter(|d| d.status_ok && d.base != 0)
            .map(|d| d.base as usize)
    };
    if let Some(base) = pl031_dtb_base {
        let aligned = base & !(PAGE_SIZE_16K - 1);
        if pt_mgr.map_device_mmio_region(aligned, PAGE_SIZE_16K).is_ok() {
            return Some(base);
        }
    }
    None
}

/// Initializes system wall-clock anchoring AFTER TTBR1 higher-half MMU is active.
pub fn init_wall_clock() -> SystemTimeSnapshot {
    let (pl031_dtb_base, pmic_rtc_dtb, bootargs_pl031_hint) = {
        let inv = HARDWARE_INVENTORY.lock();
        let pl031 = inv
            .dtb
            .find_by_category_and_compat(MmioCategory::Rtc, "arm,pl031")
            .filter(|d| d.status_ok && d.base != 0)
            .map(|d| d.base as usize);
        let qpnp = inv
            .dtb
            .find_by_category_and_compat(MmioCategory::Rtc, "qcom,qpnp-rtc")
            .is_some();
        (pl031, qpnp, inv.dtb.bootargs_contains("sp119"))
    };
    let _ = bootargs_pl031_hint;

    let freq_hz = validate_cntfrq_hz().unwrap_or(0);
    let now_ticks = read_count_serialized();

    let mut pl031_verified = false;
    let mut pl031_base = 0usize;
    let mut rtc_epoch_opt: Option<i64> = None;

    if env!("INDK_PLATFORM") != "hanoip" {
        if let Some(base) = pl031_dtb_base {
            pl031_base = base;
            rtc_epoch_opt = read_pl031_hardware_epoch(base);
            pl031_verified = rtc_epoch_opt.is_some();
        }
    }

    let pmic_status_label = if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::platform::hanoip_probes::hanoip_probes_report()
            .pmic_rtc
            .status
            .as_label()
    } else if pmic_rtc_dtb {
        "DTB PRESENT (INACTIVE ON VIRT)"
    } else {
        "ABSENT ON QEMU VIRT"
    };

    let pmic_rtc_secs = if env!("INDK_PLATFORM") == "hanoip" {
        crate::drivers::spmi::spmi_read_pm6150_rtc_secs().ok()
    } else {
        None
    };

    {
        let mut wc = WALL_CLOCK.lock();
        wc.boot_cntpct = now_ticks;
        wc.anchor_cntpct = now_ticks;
        wc.cntfrq_hz = freq_hz;
        wc.pl031_base = pl031_base;
        wc.pl031_verified = pl031_verified;
        wc.pm6150_rtc_dtb_present = pmic_rtc_dtb;
        wc.pm6150_rtc_status = pmic_status_label;
        if let (Some(epoch), true) = (rtc_epoch_opt, freq_hz > 0) {
            wc.source = WallClockSource::QemuPl031Rtc;
            wc.anchor_utc_sec = epoch;
        } else if let (Some(pmic_sec), true) = (pmic_rtc_secs, freq_hz > 0) {
            wc.source = WallClockSource::Pm6150Rtc;
            wc.anchor_utc_sec = pmic_sec as i64;
        } else {
            wc.source = WallClockSource::UnsetMonotonicOnly;
            wc.anchor_utc_sec = 0;
        }
    }

    snapshot_now()
}

/// Samples current wall clock and monotonic `CNTPCT_EL0` elapsed time.
pub fn snapshot_now() -> SystemTimeSnapshot {
    let now_ticks = read_count_serialized();
    let wc = WALL_CLOCK.lock();
    let freq = if wc.cntfrq_hz > 0 {
        wc.cntfrq_hz
    } else {
        validate_cntfrq_hz().unwrap_or(1)
    };

    let boot_delta_ticks = now_ticks.saturating_sub(wc.boot_cntpct);
    let monotonic_ms = ((boot_delta_ticks as u128).saturating_mul(1000) / (freq as u128)) as u64;

    let (utc_epoch_sec, subsec_ms) = if wc.source.is_valid_wall_clock() {
        let elapsed_ticks = now_ticks.saturating_sub(wc.anchor_cntpct);
        let elapsed_ms = ((elapsed_ticks as u128).saturating_mul(1000) / (freq as u128)) as i64;
        let sec_add = elapsed_ms.div_euclid(1000);
        let rem_ms = elapsed_ms.rem_euclid(1000) as u32;
        (wc.anchor_utc_sec.saturating_add(sec_add), rem_ms)
    } else {
        (0, 0)
    };

    let pmic_status = if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::platform::hanoip_probes::hanoip_probes_report()
            .pmic_rtc
            .status
            .as_label()
    } else {
        wc.pm6150_rtc_status
    };

    SystemTimeSnapshot {
        source: wc.source,
        utc_epoch_sec,
        subsec_ms,
        monotonic_ms,
        cntfrq_hz: wc.cntfrq_hz,
        pl031_present: wc.pl031_verified,
        pl031_base: wc.pl031_base,
        pm6150_rtc_dtb_present: wc.pm6150_rtc_dtb_present,
        pm6150_rtc_status: pmic_status,
    }
}

/// Queries active OS timezone offset and 24-hour preference stored for EL0 `SYS_TIME_GET`.
pub fn current_tz_and_format() -> (i32, bool) {
    let wc = WALL_CLOCK.lock();
    (wc.tz_offset_sec, wc.clock_24h)
}

/// Syncs kernel timezone offset / 24h setting when changed from Settings/Clock UI.
pub fn set_tz_and_format(tz_offset_sec: i32, clock_24h: bool) {
    let mut wc = WALL_CLOCK.lock();
    wc.tz_offset_sec = tz_offset_sec;
    wc.clock_24h = clock_24h;
}

/// Sets explicit manual UTC epoch anchored to current `CNTPCT_EL0` (for hardware without active RTC).
pub fn set_manual_utc_epoch(utc_sec: i64) {
    let now_ticks = read_count_serialized();
    let mut wc = WALL_CLOCK.lock();
    wc.source = WallClockSource::UserConfigured;
    wc.anchor_utc_sec = utc_sec;
    wc.anchor_cntpct = now_ticks;
}

/// Re-syncs wall clock from PL031 hardware RTC if verified; returns `false` if unavailable.
pub fn resync_hardware_rtc() -> bool {
    let base = {
        let wc = WALL_CLOCK.lock();
        if !wc.pl031_verified || wc.pl031_base == 0 {
            return false;
        }
        wc.pl031_base
    };
    if let Some(epoch) = read_pl031_hardware_epoch(base) {
        let now_ticks = read_count_serialized();
        let mut wc = WALL_CLOCK.lock();
        wc.source = WallClockSource::QemuPl031Rtc;
        wc.anchor_utc_sec = epoch;
        wc.anchor_cntpct = now_ticks;
        true
    } else {
        false
    }
}

/// Returns whether boot DTB `/chosen/bootargs` contains `needle` (used for live QEMU visual dumps).
pub fn dtb_bootargs_contains(needle: &str) -> bool {
    HARDWARE_INVENTORY.lock().dtb.bootargs_contains(needle)
}

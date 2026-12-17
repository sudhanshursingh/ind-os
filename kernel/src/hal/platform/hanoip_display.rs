//! Ind OS Physical Hardware Display Engine for Motorola Moto G60 (hanoip / SM7150)
//!
//! Provides direct-to-framebuffer rendering on the 1080x2460 120Hz Tianma panel.
//! Zero fake demo strings, zero simulated apps, zero fake sensor values.
//! Displays 100% genuine hardware telemetry and memory statistics.

pub const HANOIP_SPLASH_FB_PRIMARY: usize = 0x9c00_0000;
pub const HANOIP_SPLASH_FB_SECONDARY: usize = 0x9d00_0000;
pub const HANOIP_PANEL_WIDTH: usize = 1080;
pub const HANOIP_PANEL_HEIGHT: usize = 2460;

// Color Tokens
pub const TOK_COLOR_BASE_0: u32 = 0xFF0E_0F14;        // Background
pub const TOK_COLOR_BASE_1: u32 = 0xFF16_181F;        // Raised Card Surface
pub const TOK_COLOR_GLASS_BG: u32 = 0xFF1B_1D28;      // Glass Panel Fill
pub const TOK_COLOR_GLASS_BORDER: u32 = 0xFF2E_3346;  // Glass Panel Border
pub const TOK_COLOR_ACCENT: u32 = 0xFF7C_6CFF;        // Indigo Accent (#7C6CFF)
pub const TOK_COLOR_ALERT: u32 = 0xFFFF_6B6B;         // Red Alert (#FF6B6B)
pub const TOK_COLOR_OK: u32 = 0xFF4C_D9A6;            // Green OK (#4CD9A6)
pub const TOK_COLOR_TEXT_0: u32 = 0xFFF2_F3F7;        // Primary White Text
pub const TOK_COLOR_TEXT_1: u32 = 0xFF9B_A0AE;        // Secondary Muted Text


#[cfg(test)]
use super::touch_controller_core::{get_simulated_input_count, record_simulated_touch_event, SIMULATED_TOUCH_ID};
#[cfg(not(test))]
use super::touch_controller_core::{record_capacitive_touch_event, KernelTouchControllerHarness};
use super::touch_controller_core::{
    focus_center, get_event_source_counts, get_key_levels, hit_test_target_index,
    screen_targets, AppScreen, KernelTouchAction, KernelTouchPoint, PointerEvent, PointerKind,
    PointerSource, UiTouchAction, CAPACITIVE_TOUCH_ID, K58_EVENT_LONG_TAP_ID,
    K58_EVENT_SHORT_NEXT_ID,
};
const CAPACITIVE_POLL_TAG_ID: u32 = 0x11;


#[cfg(not(test))]
fn telemetry_display_panel() -> (bool, &'static str) {
    let dr = super::display_panel::display_panel_report();
    (dr.verified, dr.dsi_mode.as_str())
}

#[cfg(test)]
fn telemetry_display_panel() -> (bool, &'static str) {
    (false, "UNAVAILABLE (HOST)")
}

#[cfg(not(test))]
fn telemetry_backlight() -> (&'static str, &'static str) {
    let dr = super::display_panel::display_panel_report();
    (dr.backlight_mode.as_str(), dr.backlight_hw_status.as_label())
}

#[cfg(test)]
fn telemetry_backlight() -> (&'static str, &'static str) {
    ("DTBO Pending", "Pref Saved (Host / No HW)")
}

#[cfg(not(test))]
#[inline(always)]
fn pet_watchdog() {
    crate::hal::platform::qcom_watchdog::pet();
}

#[cfg(test)]
#[inline(always)]
fn pet_watchdog() {}

#[cfg(not(test))]
fn telemetry_ufs_ready() -> bool {
    let ufs_rep = super::ufs_hanoip::ufs_report();
    ufs_rep.bootloader_left_ufs_initialized()
        && ufs_rep.status == super::ufs_hanoip::UfsProbeStatus::ReadOnlyVerified
}

#[cfg(test)]
fn telemetry_ufs_ready() -> bool {
    false
}

#[cfg(not(test))]
fn telemetry_ufs_u0() -> super::ufs_hanoip::UfsHanoipReport {
    super::ufs_hanoip::ufs_report()
}

#[cfg(not(test))]
fn telemetry_cntfrq_hz() -> u64 {
    super::hanoip::sp72_report().cntfrq_hz
}

#[cfg(test)]
fn telemetry_cntfrq_hz() -> u64 {
    19_200_000
}

#[cfg(not(test))]
fn telemetry_total_ram_mb() -> u64 {
    let inv = crate::mm::HARDWARE_INVENTORY.lock();
    inv.dtb.total_ram_bytes / (1024 * 1024)
}

#[cfg(test)]
fn telemetry_total_ram_mb() -> u64 {
    0
}

#[cfg(not(test))]
fn telemetry_irq_ticks_and_gic() -> (u64, bool) {
    (crate::interrupts::get_ticks(), crate::drivers::gicv3::is_irq_dispatch_ready())
}

#[cfg(test)]
fn telemetry_irq_ticks_and_gic() -> (u64, bool) {
    (0, false)
}

#[cfg(not(test))]
fn init_finalized_touch_subsystem(touch_harness: &mut KernelTouchControllerHarness) {
    // Hardened touchscreen boundary (`29e34ad` / `indos-touchscreen-operational`):
    // Initialize touch GPIO pins and ILI7807S controller unconditionally before storage or
    // wireless probes so touch never depends on UFS, RPMh, Modem, Wi-Fi, BT, or QMI state.
    touch_harness.init_hardware_pins();
    let rep = super::ilitek_tddi::probe_and_init_touch();
    if !rep.ap_ready {
        delay_ms(20);
        let _ = super::geni_spi::recover_se6_bus();
        touch_harness.init_hardware_pins();
        let _ = super::ilitek_tddi::probe_and_init_touch();
    }
}

#[cfg(not(test))]
fn reprobe_touch_ic_action() {
    let mut harness = KernelTouchControllerHarness::new();
    init_finalized_touch_subsystem(&mut harness);
}

#[cfg(test)]
fn reprobe_touch_ic_action() {
    // Host emulator tests keep hardware bring-up unmocked and truthful (never faking TOUCH OK).
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn read_cntfrq_safe() -> u64 {
    let freq: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
    }
    freq
}

#[cfg(not(target_arch = "aarch64"))]
#[inline(always)]
fn read_cntfrq_safe() -> u64 {
    0
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn read_cntpct_safe() -> u64 {
    let cnt: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) cnt, options(nomem, nostack));
    }
    cnt
}

#[cfg(not(target_arch = "aarch64"))]
#[inline(always)]
fn read_cntpct_safe() -> u64 {
    0
}

fn delay_ms_freq(ms: u32, timer_freq: u64) {
    let cnt_start = read_cntpct_safe();
    let ticks_per_ms = if timer_freq >= 1000 { timer_freq / 1000 } else { 0 };
    let target_ticks = (ms as u64).saturating_mul(ticks_per_ms);
    let max_spins = (ms as u64).saturating_mul(200_000);
    let mut spins = 0u64;

    while spins < max_spins {
        if target_ticks > 0 {
            let cnt_now = read_cntpct_safe();
            if cnt_now.wrapping_sub(cnt_start) >= target_ticks {
                break;
            }
        }
        spins += 1;
        pet_watchdog();
        core::hint::spin_loop();
    }
}

pub fn delay_ms(ms: u32) {
    delay_ms_freq(ms, read_cntfrq_safe());
}

fn format_dec_u64(mut val: u64, buf: &mut [u8; 20]) -> &str {
    if val == 0 {
        buf[19] = b'0';
        return core::str::from_utf8(&buf[19..]).unwrap_or("0");
    }
    let mut i = 20;
    while val > 0 && i > 0 {
        i -= 1;
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("0")
}

fn format_hex32(val: u64, buf: &mut [u8; 10]) -> &str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    buf[0] = b'0';
    buf[1] = b'X';
    for idx in 0..8 {
        let nibble = ((val >> ((7 - idx) * 4)) & 0xF) as usize;
        buf[2 + idx] = HEX[nibble];
    }
    core::str::from_utf8(buf).unwrap_or("0X00000000")
}

fn format_bytes_hex<'a>(bytes: &[u8], buf: &'a mut [u8; 24]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && pos < 24 {
            buf[pos] = b' ';
            pos += 1;
        }
        if pos + 2 <= 24 {
            buf[pos] = HEX[(b >> 4) as usize];
            buf[pos + 1] = HEX[(b & 0xF) as usize];
            pos += 2;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn format_16_bytes_hex<'a>(bytes: &[u8], buf: &'a mut [u8; 48]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = 0usize;
    let take = core::cmp::min(bytes.len(), 16);
    for (idx, &b) in bytes[..take].iter().enumerate() {
        if idx > 0 && pos < 48 {
            buf[pos] = b' ';
            pos += 1;
        }
        if pos + 2 <= 48 {
            buf[pos] = HEX[(b >> 4) as usize];
            buf[pos + 1] = HEX[(b & 0xF) as usize];
            pos += 2;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

#[path = "hanoip_display/boot_splash.rs"]
mod boot_splash;
#[path = "hanoip_display/event_loop.rs"]
mod event_loop;
#[path = "hanoip_display/legacy_shell.rs"]
mod legacy_shell;
#[path = "hanoip_display/loop_actions.rs"]
mod loop_actions;
#[path = "hanoip_display/painter.rs"]
mod painter;
#[path = "hanoip_display/snapshot.rs"]
mod snapshot;

pub use boot_splash::*;
pub use event_loop::*;
pub use legacy_shell::*;
pub use painter::*;
pub use snapshot::*;

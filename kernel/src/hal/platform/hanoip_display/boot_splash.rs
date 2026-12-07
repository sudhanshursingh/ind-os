//! Early dashboard render, Five-Act cold boot animation, and shadow-to-VRAM blitting.

use super::*;

#[cfg(not(test))]
pub unsafe fn render_dashboard(
    painter: &mut HardwareScreenPainter,
    _active_card: usize,
    uptime_sec: u32,
    _taps: u32,
    _k58_live: u32,
) {
    let mut ui = crate::ui::IndosShellState::with_security_hooks(
        crate::consent::KERNEL_UI_SECURITY_HOOKS,
    );
    ui.sync_security_baseline();
    let snap = collect_system_snapshot(uptime_sec, false);
    ui.sync_time_tick(&snap);
    crate::time::set_tz_and_format(
        ui.settings.timezone().offset_sec(),
        ui.settings.clock_24h(),
    );
    crate::ui::shell::render_shell_frame(painter, &ui, &snap);
}

/// Plays the Five-Act "From Zero to Infinity" cold-boot sequence (~4.8s at ~30 FPS)
/// before entering the interactive Ind OS shell, petting the watchdog on every frame.
#[cfg(not(test))]
pub(super) fn play_cold_boot_animation(timer_freq: u64, timer_live: bool) {
    let mut anim_primary = crate::ui::BootAnimationState::new();
    let mut anim_secondary = crate::ui::BootAnimationState::new();
    let start_cnt = read_cntpct_safe();
    let mut sim_elapsed_ms: u32 = 0;
    let mut frame_idx: u32 = 0;
    let mut use_cntpct = timer_live && timer_freq >= 1000;

    while frame_idx <= 200 {
        pet_watchdog();

        let elapsed_ms = if use_cntpct {
            let delta = read_cntpct_safe().wrapping_sub(start_cnt);
            let ms = delta.saturating_mul(1000) / timer_freq;
            ms.min(crate::ui::TOTAL_BOOT_ANIM_MS as u64) as u32
        } else {
            sim_elapsed_ms.min(crate::ui::TOTAL_BOOT_ANIM_MS)
        };

        let full_clear = frame_idx == 0;
        anim_primary.set_elapsed(elapsed_ms);
        anim_secondary.set_elapsed(elapsed_ms);

        for (fb_addr, st) in [
            (HANOIP_SPLASH_FB_PRIMARY, &mut anim_primary),
            (HANOIP_SPLASH_FB_SECONDARY, &mut anim_secondary),
        ] {
            pet_watchdog();
            let mut painter = HardwareScreenPainter::new(fb_addr);
            painter.set_clip(None);
            painter.set_viewport(100, 0, 0);
            crate::ui::render_boot_frame(&mut painter, st, full_clear);
        }

        if elapsed_ms >= crate::ui::TOTAL_BOOT_ANIM_MS {
            break;
        }

        frame_idx += 1;
        if use_cntpct {
            let next_target_ms = elapsed_ms
                .saturating_add(crate::ui::BOOT_FRAME_INTERVAL_MS)
                .min(crate::ui::TOTAL_BOOT_ANIM_MS);
            let target_ticks = ((next_target_ms as u64).saturating_mul(timer_freq)) / 1000;
            let mut spin = 0u32;
            while read_cntpct_safe().wrapping_sub(start_cnt) < target_ticks && spin < 2_500_000 {
                pet_watchdog();
                core::hint::spin_loop();
                spin += 1;
            }
            if spin >= 2_500_000 {
                use_cntpct = false;
                sim_elapsed_ms = next_target_ms;
            }
        } else {
            delay_ms_freq(crate::ui::BOOT_FRAME_INTERVAL_MS, timer_freq);
            sim_elapsed_ms = sim_elapsed_ms.saturating_add(crate::ui::BOOT_FRAME_INTERVAL_MS);
        }
    }
}

/// Copy finished pixels inside `[rx..rx+rw, ry..ry+rh)` from cached shadow RAM -> live VRAM.
/// Never clears VRAM first, eliminating live scanout flicker/tearing flashes.
#[cfg(not(test))]
pub(super) unsafe fn flush_shadow_rect_to_vram(
    shadow_ptr: *const u32,
    scanout_fb_phys: usize,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
) {
    if rw == 0 || rh == 0 || rx >= HANOIP_PANEL_WIDTH || ry >= HANOIP_PANEL_HEIGHT {
        return;
    }
    let x0 = rx;
    let y0 = ry;
    let x1 = core::cmp::min(rx.saturating_add(rw), HANOIP_PANEL_WIDTH);
    let y1 = core::cmp::min(ry.saturating_add(rh), HANOIP_PANEL_HEIGHT);
    let span = x1.saturating_sub(x0);
    if span == 0 || y0 >= y1 {
        return;
    }
    let dst_base = crate::mm::page_table::phys_to_kernel_ptr::<u32>(scanout_fb_phys);
    for row in y0..y1 {
        let off = row * HANOIP_PANEL_WIDTH + x0;
        core::ptr::copy_nonoverlapping(shadow_ptr.add(off), dst_base.add(off), span);
        if (row & 63) == 0 {
            pet_watchdog();
        }
    }
    #[cfg(target_arch = "aarch64")]
    core::arch::asm!("dsb sy", options(nostack, preserves_flags));
}

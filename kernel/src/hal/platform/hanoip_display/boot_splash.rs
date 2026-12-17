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
/// Retained for explicit animation diagnostics; normal boot uses immediate cached handoff.
#[cfg(not(test))]
#[allow(dead_code)]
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

        let active_fb = super::super::display_panel::detect_active_scanout_fb();
        pet_watchdog();
        let mut p1 = HardwareScreenPainter::new(HANOIP_SPLASH_FB_PRIMARY);
        p1.set_clip(None);
        p1.set_viewport(100, 0, 0);
        crate::ui::render_boot_frame(&mut p1, &mut anim_primary, full_clear);
        if active_fb == HANOIP_SPLASH_FB_SECONDARY {
            pet_watchdog();
            let mut p2 = HardwareScreenPainter::new(HANOIP_SPLASH_FB_SECONDARY);
            p2.set_clip(None);
            p2.set_viewport(100, 0, 0);
            crate::ui::render_boot_frame(&mut p2, &mut anim_secondary, full_clear);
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

/// Renders the crisp dark `#080D1A` + Ind OS origin mark inside cached Normal-WB shadow RAM
/// and commits once via VBlank-locked DMA flush so bootloader handoff is immediate & tear-free.
#[cfg(not(test))]
pub(super) unsafe fn paint_clean_shadow_handoff(
    shadow_ptr: *mut u32,
    scanout_fb_phys: usize,
) -> (u32, bool) {
    let mut painter = HardwareScreenPainter::from_raw_ptr(shadow_ptr);
    painter.set_clip(None);
    painter.set_viewport(100, 0, 0);
    crate::ui::render_early_zero_splash(&mut painter);
    flush_shadow_rect_to_vram(
        shadow_ptr,
        scanout_fb_phys,
        0,
        0,
        HANOIP_PANEL_WIDTH,
        HANOIP_PANEL_HEIGHT,
        true,
    )
}

#[cfg(not(test))]
#[inline(always)]
unsafe fn copy_u32_fast(mut src: *const u32, mut dst: *mut u32, mut count: usize) {
    // Align `dst` (Normal-NC VRAM) to 16 bytes so `u128` writes compile to aligned `STP` bursts.
    while count > 0 && ((dst as usize) & 15) != 0 {
        core::ptr::write(dst, *src);
        src = src.add(1);
        dst = dst.add(1);
        count -= 1;
    }
    let chunks16 = count / 4;
    if chunks16 > 0 {
        if ((src as usize) & 15) == 0 {
            let s128 = src as *const u128;
            let d128 = dst as *mut u128;
            for i in 0..chunks16 {
                core::ptr::write(d128.add(i), *s128.add(i));
            }
        } else {
            let d128 = dst as *mut u128;
            for i in 0..chunks16 {
                let s = src.add(i * 4);
                let lo = core::ptr::read_unaligned(s as *const u64) as u128;
                let hi = core::ptr::read_unaligned(s.add(2) as *const u64) as u128;
                core::ptr::write(d128.add(i), lo | (hi << 64));
            }
        }
        src = src.add(chunks16 * 4);
        dst = dst.add(chunks16 * 4);
        count &= 3;
    }
    if count >= 2 {
        let lo = *src as u64;
        let hi = *src.add(1) as u64;
        core::ptr::write(dst as *mut u64, lo | (hi << 32));
        src = src.add(2);
        dst = dst.add(2);
        count -= 2;
    }
    if count > 0 {
        core::ptr::write(dst, *src);
    }
}

/// Copy finished pixels inside `[rx..rx+rw, ry..ry+rh)` from cached shadow RAM -> live VRAM.
/// Synchronizes full/tall updates with MDSS VBlank (`wait_for_mdss_vblank`) when active, and
/// avoids unnecessary full-frame stalls on small partial updates when scanout beam is clear.
#[cfg(not(test))]
pub(super) unsafe fn flush_shadow_rect_to_vram(
    shadow_ptr: *const u32,
    scanout_fb_phys: usize,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
    is_full: bool,
) -> (u32, bool) {
    if rw == 0 || rh == 0 || rx >= HANOIP_PANEL_WIDTH || ry >= HANOIP_PANEL_HEIGHT {
        return (0, true);
    }
    let x0 = rx;
    let y0 = ry;
    let x1 = core::cmp::min(rx.saturating_add(rw), HANOIP_PANEL_WIDTH);
    let y1 = core::cmp::min(ry.saturating_add(rh), HANOIP_PANEL_HEIGHT);
    let span = x1.saturating_sub(x0);
    if span == 0 || y0 >= y1 {
        return (0, true);
    }
    let height = y1 - y0;
    let need_vblank_wait = if is_full || height >= 160 {
        true
    } else if let Some((line, v_start, v_end)) = super::super::display_panel::read_mdss_intf1_line_count() {
        let active_valid = v_end > v_start && v_end <= 4096;
        if active_valid {
            let panel_y0 = v_start.saturating_add(y0 as u32);
            let panel_y1 = v_start.saturating_add(y1 as u32);
            line >= panel_y0.saturating_sub(64) && line <= panel_y1.saturating_add(16)
        } else {
            true
        }
    } else {
        true
    };
    let (vsync_us, vsync_ok) = if need_vblank_wait {
        super::super::display_panel::wait_for_mdss_vblank(16_800)
    } else {
        (0, true)
    };
    let dst_stride_px = super::super::display_panel::active_scanout_stride_px();
    let dst_base = crate::mm::page_table::phys_to_kernel_ptr::<u32>(scanout_fb_phys);
    for row in y0..y1 {
        let src_off = row * HANOIP_PANEL_WIDTH + x0;
        let dst_off = row * dst_stride_px + x0;
        copy_u32_fast(shadow_ptr.add(src_off), dst_base.add(dst_off), span);
        if (row & 127) == 0 {
            pet_watchdog();
        }
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: Ensure Normal-NC framebuffer writes drain before MDSS DMA fetch.
    core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    (vsync_us, vsync_ok)
}

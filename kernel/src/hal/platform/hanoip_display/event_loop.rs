//! Interactive hardware display/touch/service loop for Moto G60 (`hanoip`).

use super::*;

const TOUCH_RING_CAP: usize = 64;

#[derive(Clone, Copy)]
struct TouchIngestSlot {
    ev: KernelTouchPoint,
    via_irq: bool,
    is_primary_shell: bool,
    sample_cnt: u64,
}

impl TouchIngestSlot {
    const fn empty() -> Self {
        Self {
            ev: KernelTouchPoint {
                id: 0,
                x: 0,
                y: 0,
                pressure: 0,
                action: KernelTouchAction::Cancel,
            },
            via_irq: false,
            is_primary_shell: true,
            sample_cnt: 0,
        }
    }
}

/// Fixed-size circular touch queue decoupling hardware SPI sampling from UI render pacing.
/// Preserves `Down`/`Up`/`Cancel` edges unconditionally and coalesces only redundant `Move`s
/// on overflow so controller reports are never dropped silently behind slow renders.
struct TouchIngestRing {
    slots: [TouchIngestSlot; TOUCH_RING_CAP],
    head: usize,
    len: usize,
    drops: u32,
    coalesced: u32,
}

impl TouchIngestRing {
    const fn new() -> Self {
        Self {
            slots: [TouchIngestSlot::empty(); TOUCH_RING_CAP],
            head: 0,
            len: 0,
            drops: 0,
            coalesced: 0,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[cfg(test)]
    fn push(&mut self, ev: KernelTouchPoint, via_irq: bool, sample_cnt: u64) {
        self.push_contact(ev, via_irq, true, sample_cnt);
    }

    fn push_contact(
        &mut self,
        ev: KernelTouchPoint,
        via_irq: bool,
        is_primary_shell: bool,
        sample_cnt: u64,
    ) {
        if self.len == TOUCH_RING_CAP {
            if ev.action == KernelTouchAction::Move {
                for rev in 0..self.len {
                    let idx = (self.head + self.len - 1 - rev) % TOUCH_RING_CAP;
                    if self.slots[idx].ev.action == KernelTouchAction::Move
                        && self.slots[idx].ev.id == ev.id
                    {
                        self.slots[idx] = TouchIngestSlot {
                            ev,
                            via_irq,
                            is_primary_shell,
                            sample_cnt,
                        };
                        self.coalesced = self.coalesced.saturating_add(1);
                        return;
                    }
                }
            }
            // Evict the oldest `Move` when a non-Move transition arrives to preserve Down/Up.
            if let Some(evict_rel) = (0..self.len).find(|&off| {
                self.slots[(self.head + off) % TOUCH_RING_CAP].ev.action == KernelTouchAction::Move
            }) {
                let cap = TOUCH_RING_CAP;
                for off in evict_rel..(self.len - 1) {
                    let dst = (self.head + off) % cap;
                    let src = (self.head + off + 1) % cap;
                    self.slots[dst] = self.slots[src];
                }
                self.len -= 1;
                self.drops = self.drops.saturating_add(1);
            } else {
                self.head = (self.head + 1) % TOUCH_RING_CAP;
                self.len -= 1;
                self.drops = self.drops.saturating_add(1);
            }
        }
        let tail = (self.head + self.len) % TOUCH_RING_CAP;
        self.slots[tail] = TouchIngestSlot {
            ev,
            via_irq,
            is_primary_shell,
            sample_cnt,
        };
        self.len += 1;
    }

    fn pop(&mut self) -> Option<TouchIngestSlot> {
        if self.len == 0 {
            return None;
        }
        let slot = self.slots[self.head];
        self.head = (self.head + 1) % TOUCH_RING_CAP;
        self.len -= 1;
        Some(slot)
    }
}

/// Separate controller IRQ/report cadence tracker vs UI consume & rendered frame rates.
struct TouchRateTracker {
    win_start_cnt: u64,
    prev_report_cnt: u64,
    irq_cnt: u32,
    report_cnt: u32,
    ui_consume_cnt: u32,
    render_fps_cnt: u32,
    last_cadence_us: u32,
    last_rates: Option<(u32, u32, u32, u32)>,
}

impl TouchRateTracker {
    const fn new(start_cnt: u64, _freq: u64) -> Self {
        Self {
            win_start_cnt: start_cnt,
            prev_report_cnt: 0,
            irq_cnt: 0,
            report_cnt: 0,
            ui_consume_cnt: 0,
            render_fps_cnt: 0,
            last_cadence_us: 0,
            last_rates: None,
        }
    }

    #[inline]
    fn ticks_to_us_local(delta_ticks: u64, cntfrq_hz: u64) -> u32 {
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

    fn record_hw_report(&mut self, sample_cnt: u64, via_irq: bool, freq: u64) -> (Option<u32>, Option<(u32, u32, u32, u32)>) {
        self.report_cnt = self.report_cnt.saturating_add(1);
        if via_irq {
            self.irq_cnt = self.irq_cnt.saturating_add(1);
        }
        let mut cadence_opt = None;
        if self.prev_report_cnt != 0 && freq > 0 {
            let dt_us = Self::ticks_to_us_local(sample_cnt.wrapping_sub(self.prev_report_cnt), freq);
            if dt_us > 0 && dt_us <= 250_000 {
                self.last_cadence_us = dt_us;
                cadence_opt = Some(dt_us);
            }
        }
        self.prev_report_cnt = sample_cnt;
        let rates_opt = self.maybe_flush_window(sample_cnt, freq);
        (cadence_opt, rates_opt)
    }

    #[inline]
    fn record_ui_consume(&mut self, now_cnt: u64, freq: u64) -> Option<(u32, u32, u32, u32)> {
        self.ui_consume_cnt = self.ui_consume_cnt.saturating_add(1);
        self.maybe_flush_window(now_cnt, freq)
    }

    #[inline]
    fn on_frame_committed(&mut self, now_cnt: u64, freq: u64) -> Option<(u32, u32, u32, u32)> {
        self.render_fps_cnt = self.render_fps_cnt.saturating_add(1);
        self.maybe_flush_window(now_cnt, freq)
    }

    fn maybe_flush_window(&mut self, now_cnt: u64, freq: u64) -> Option<(u32, u32, u32, u32)> {
        if freq == 0 {
            return None;
        }
        let elapsed_us = Self::ticks_to_us_local(now_cnt.wrapping_sub(self.win_start_cnt), freq);
        if elapsed_us < 1_000_000 {
            return None;
        }
        let scale = 1_000_000u64;
        let denom = elapsed_us.max(1) as u64;
        let irq_hz = ((self.irq_cnt as u64) * scale / denom) as u32;
        let rep_hz = ((self.report_cnt as u64) * scale / denom) as u32;
        let ui_hz = ((self.ui_consume_cnt as u64) * scale / denom) as u32;
        let fps = ((self.render_fps_cnt as u64) * scale / denom) as u32;

        self.win_start_cnt = now_cnt;
        self.irq_cnt = 0;
        self.report_cnt = 0;
        self.ui_consume_cnt = 0;
        self.render_fps_cnt = 0;
        let tuple = (irq_hz, rep_hz, ui_hz, fps);
        self.last_rates = Some(tuple);
        Some(tuple)
    }
}

#[cfg(not(test))]
#[inline]
fn publish_touch_rates(rates: Option<(u32, u32, u32, u32)>) {
    if let Some((irq_hz, rep_hz, ui_hz, fps)) = rates {
        let c = &super::super::ramoops::PROC_COUNTERS;
        c.touch_irq_per_sec
            .store(irq_hz, core::sync::atomic::Ordering::Relaxed);
        c.touch_report_per_sec
            .store(rep_hz, core::sync::atomic::Ordering::Relaxed);
        c.touch_ui_consume_per_sec
            .store(ui_hz, core::sync::atomic::Ordering::Relaxed);
        c.touch_rate_hz
            .store(rep_hz, core::sync::atomic::Ordering::Relaxed);
        c.disp_render_fps
            .store(fps, core::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(not(test))]
#[inline]
fn since_entry_ms(entry_cntpct: u64, timer_freq: u64) -> u32 {
    if entry_cntpct == 0 || timer_freq == 0 {
        return 0;
    }
    super::super::ramoops::ticks_to_ms(read_cntpct_safe().wrapping_sub(entry_cntpct), timer_freq)
}

#[cfg(not(test))]
static LAST_TOUCH_SPI_POLL_CNT: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

/// Normalize hardware coordinates directly onto native 1080x2460 panel bounds (`0..=1079`, `0..=2459`).
/// Exact 12-bit scaling is now performed inside `ilitek_tddi::decode_demo_ap_frame_full`.
#[cfg_attr(test, allow(dead_code))]
#[inline]
pub(super) const fn calibrate_hanoip_touch_point(mut pt: KernelTouchPoint) -> KernelTouchPoint {
    let max_x = (HANOIP_PANEL_WIDTH - 1) as u32;
    let max_y = (HANOIP_PANEL_HEIGHT - 1) as u32;
    pt.x = if pt.x > max_x { max_x } else { pt.x };
    pt.y = if pt.y > max_y { max_y } else { pt.y };
    pt
}

/// Encode action and contact ID (`0..9`) cleanly for `SYS_TOUCH_POLL` EL0 consumers while keeping
/// bit 0 (`pressed`) compatible with existing single-pointer EL0 checks (`flags & 1`).
#[cfg(not(test))]
#[inline]
fn encode_ux_touch_sample(ev: KernelTouchPoint) -> (crate::driver_framework::InputEventType, u8) {
    let slot_nibble = ((ev.id & 0x0F) as u8) << 4;
    match ev.action {
        KernelTouchAction::Down => (crate::driver_framework::InputEventType::MouseButton, slot_nibble | 0x01),
        KernelTouchAction::Move => (crate::driver_framework::InputEventType::MouseMove, slot_nibble | 0x01),
        KernelTouchAction::Up => (crate::driver_framework::InputEventType::MouseButton, slot_nibble),
        KernelTouchAction::Cancel => (crate::driver_framework::InputEventType::MouseButton, slot_nibble | 0x02),
    }
}

#[cfg(not(test))]
fn sample_touch_ring(
    ring: &mut TouchIngestRing,
    rates: &mut TouchRateTracker,
    timer_freq: u64,
    max_spi_us_this_tick: &mut u32,
) -> usize {
    let min_gap_ticks = if timer_freq >= 1_000_000 {
        (2_000u64.saturating_mul(timer_freq)) / 1_000_000
    } else {
        0
    };
    let spi_ran_ticks = if timer_freq >= 1_000_000 {
        (25u64.saturating_mul(timer_freq)) / 1_000_000
    } else {
        0
    };
    let mut fetched = 0usize;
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
    for _ in 0..8 {
        let t0 = read_cntpct_safe();
        if min_gap_ticks > 0 {
            let last = LAST_TOUCH_SPI_POLL_CNT.load(core::sync::atomic::Ordering::Relaxed);
            if last != 0 && t0.wrapping_sub(last) < min_gap_ticks {
                break;
            }
        }
        let n_events = super::super::ilitek_tddi::poll_capacitive_touch_events(&mut batch);
        if n_events == 0 {
            let t1 = read_cntpct_safe();
            if spi_ran_ticks > 0 && t1.wrapping_sub(t0) >= spi_ran_ticks {
                LAST_TOUCH_SPI_POLL_CNT.store(t1, core::sync::atomic::Ordering::Relaxed);
            }
            break;
        }
        let t1 = read_cntpct_safe();
        LAST_TOUCH_SPI_POLL_CNT.store(t1, core::sync::atomic::Ordering::Relaxed);
        let spi_us = super::super::ramoops::ticks_to_us(t1.wrapping_sub(t0), timer_freq);
        if spi_us > *max_spi_us_this_tick {
            *max_spi_us_this_tick = spi_us;
        }
        let c = &super::super::ramoops::PROC_COUNTERS;
        c.record_touch_spi(spi_us);
        let any_via_irq = batch[0].1;
        if any_via_irq {
            c.touch_irq_count
                .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        } else {
            c.touch_poll_count
                .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
        let (cad_opt, rates_opt) = rates.record_hw_report(t1, any_via_irq, timer_freq);
        if let Some(cad_us) = cad_opt {
            c.touch_cadence_us
                .store(cad_us, core::sync::atomic::Ordering::Relaxed);
        }
        publish_touch_rates(rates_opt);
        for &(raw_tp_ev, via_irq, is_primary_shell) in &batch[..n_events] {
            let tp_ev = calibrate_hanoip_touch_point(raw_tp_ev);
            ring.push_contact(tp_ev, via_irq, is_primary_shell, t1);
            fetched += 1;
        }
        if min_gap_ticks > 0 {
            break;
        }
    }
    let c = &super::super::ramoops::PROC_COUNTERS;
    c.record_touch_queue_depth(ring.len() as u32);
    c.touch_queue_drops
        .store(ring.drops, core::sync::atomic::Ordering::Relaxed);
    c.touch_moves_coalesced
        .store(ring.coalesced, core::sync::atomic::Ordering::Relaxed);
    fetched
}

#[cfg(not(test))]
fn drain_touch_ring_to_ui(
    ring: &mut TouchIngestRing,
    rates: &mut TouchRateTracker,
    ui_state: &mut crate::ui::IndosShellState,
    touch_permitted: bool,
    timer_freq: u64,
    pending_touch_sample_cnt: &mut Option<u64>,
) -> bool {
    let mut consumed_any = false;
    let mut pending_moves: [Option<TouchIngestSlot>; 4] = [None; 4];
    let mut move_run = 0usize;

    let flush_moves = |moves: &mut [Option<TouchIngestSlot>; 4],
                       run: &mut usize,
                       ui: &mut crate::ui::IndosShellState,
                       rates_ref: &mut TouchRateTracker,
                       pending_cnt: &mut Option<u64>,
                       consumed: &mut bool| {
        for slot_opt in moves.iter_mut().take(*run) {
            if let Some(mut s) = slot_opt.take() {
                let (ev_ty, buttons) = encode_ux_touch_sample(s.ev);
                if crate::syscall::push_ux_input_event(
                    ev_ty,
                    s.ev.x as u16,
                    s.ev.y as i32,
                    buttons,
                ) {
                    super::super::ramoops::PROC_COUNTERS
                        .m9_ux_pushes
                        .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
                if s.is_primary_shell {
                    s.ev.id = if s.via_irq {
                        CAPACITIVE_TOUCH_ID
                    } else {
                        CAPACITIVE_POLL_TAG_ID
                    };
                    if dispatch_shell_harness_event(ui, s.ev) {
                        *consumed = true;
                    }
                    publish_touch_rates(rates_ref.record_ui_consume(read_cntpct_safe(), timer_freq));
                }
                if pending_cnt.is_none() {
                    *pending_cnt = Some(s.sample_cnt);
                }
            }
        }
        *run = 0;
    };

    while let Some(mut slot) = ring.pop() {
        if !touch_permitted {
            continue;
        }
        if slot.ev.action == KernelTouchAction::Move && slot.is_primary_shell {
            if move_run < 4 {
                pending_moves[move_run] = Some(slot);
                move_run += 1;
            } else {
                // Keep latest smooth curve tail while coalescing older intermediate Move surplus.
                pending_moves[1] = pending_moves[2];
                pending_moves[2] = pending_moves[3];
                pending_moves[3] = Some(slot);
                ring.coalesced = ring.coalesced.saturating_add(1);
                super::super::ramoops::PROC_COUNTERS
                    .touch_moves_coalesced
                    .store(ring.coalesced, core::sync::atomic::Ordering::Relaxed);
            }
        } else {
            flush_moves(
                &mut pending_moves,
                &mut move_run,
                ui_state,
                rates,
                pending_touch_sample_cnt,
                &mut consumed_any,
            );
            let (ev_ty, buttons) = encode_ux_touch_sample(slot.ev);
            if crate::syscall::push_ux_input_event(
                ev_ty,
                slot.ev.x as u16,
                slot.ev.y as i32,
                buttons,
            ) {
                super::super::ramoops::PROC_COUNTERS
                    .m9_ux_pushes
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            if slot.is_primary_shell {
                if slot.ev.action == KernelTouchAction::Down {
                    record_capacitive_touch_event(slot.via_irq);
                }
                slot.ev.id = if slot.via_irq {
                    CAPACITIVE_TOUCH_ID
                } else {
                    CAPACITIVE_POLL_TAG_ID
                };
                if dispatch_shell_harness_event(ui_state, slot.ev) {
                    consumed_any = true;
                }
                publish_touch_rates(rates.record_ui_consume(read_cntpct_safe(), timer_freq));
            }
            if pending_touch_sample_cnt.is_none() {
                *pending_touch_sample_cnt = Some(slot.sample_cnt);
            }
        }
    }
    flush_moves(
        &mut pending_moves,
        &mut move_run,
        ui_state,
        rates,
        pending_touch_sample_cnt,
        &mut consumed_any,
    );
    consumed_any
}

#[cfg(not(test))]
fn wait_slice_polling_touch(
    wait_us: u32,
    timer_freq: u64,
    ring: &mut TouchIngestRing,
    rates: &mut TouchRateTracker,
    max_spi_us: &mut u32,
) {
    if wait_us == 0 || !ring.is_empty() {
        return;
    }
    let start = read_cntpct_safe();
    let total_ticks = if timer_freq >= 1_000_000 {
        (wait_us as u64).saturating_mul(timer_freq) / 1_000_000
    } else {
        return;
    };
    let slice_ticks = (150u64.saturating_mul(timer_freq)) / 1_000_000;
    while read_cntpct_safe().wrapping_sub(start) < total_ticks {
        pet_watchdog();
        if sample_touch_ring(ring, rates, timer_freq, max_spi_us) > 0 || !ring.is_empty() {
            break;
        }
        let s0 = read_cntpct_safe();
        while read_cntpct_safe().wrapping_sub(s0) < slice_ticks {
            if read_cntpct_safe().wrapping_sub(start) >= total_ticks {
                break;
            }
            core::hint::spin_loop();
        }
    }
}

#[cfg(not(test))]
pub fn run_interactive_display_loop() -> ! {
    let timer_freq = read_cntfrq_safe();
    let boot_cnt = read_cntpct_safe();
    let entry_cntpct = unsafe {
        // SAFETY: `INDK_ENTRY_CNTPCT_EL0` is written once at kernel entry in `boot.s`.
        crate::arch::aarch64::INDK_ENTRY_CNTPCT_EL0
    };

    // Non-blocking check that CNTPCT_EL0 advances
    let mut timer_live = false;
    if timer_freq >= 1000 {
        for _ in 0..4096 {
            core::hint::spin_loop();
        }
        if read_cntpct_safe() != boot_cnt {
            timer_live = true;
        }
    }

    super::super::ramoops::PROC_COUNTERS
        .record_boot_milestone(1, since_entry_ms(entry_cntpct, timer_freq));

    let mut last_second = 0u64;
    let mut last_wireless_slot_ms = 0u64;
    let mut wireless_next_is_bt = true;
    let mut last_ipc_poll_ms = 0u64;
    let mut last_modem_qmi_poll_ms = 0u64;
    let mut last_ipc_redraw_ms = 0u64;
    let mut prev_pil_label: &'static str = "";
    let mut prev_wlfw_label: &'static str = "";
    let mut last_bt_poll_ms = 0u64;
    let mut last_bt_redraw_ms = 0u64;
    let mut prev_bt_stage_label: &'static str = "";
    let mut last_wifi_net_poll_ms = 0u64;
    let mut last_persist_flush_ms = 0u64;
    let mut last_pmic_poll_ms = 0u64;
    let mut last_snap_ms = 0u64;
    let mut last_snap_sec = u64::MAX;
    let mut last_commit_cnt = 0u64;
    let mut pending_touch_sample_cnt: Option<u64> = None;
    let mut cached_snap: Option<crate::ui::SystemSnapshot> = None;
    let mut touch_ring = TouchIngestRing::new();
    let mut rate_tracker = TouchRateTracker::new(boot_cnt, timer_freq);
    let mut wifi_scan_active = false;
    let mut wifi_scan_started_ms = 0u64;
    let mut bt_scan_active = false;
    let mut bt_conn_active = false;
    let mut boot_wireless_kicked = false;
    let mut boot_wireless_armed_ms: Option<u64> = None;
    let mut wireless_kick_at_ms: Option<u64> = None;
    let mut boot_wireless_idle_frames: u16 = 0;
    let mut last_timer_live = timer_live;
    let mut last_keys = (1u32, 1u32, 1u32);
    let mut last_tp_sig = (0u32, 0u32, 0u32);
    let mut first_frame = true;
    let mut ui_state = crate::ui::IndosShellState::with_security_hooks_locked(
        crate::consent::KERNEL_UI_SECURITY_HOOKS,
    );
    ui_state.sync_security_baseline();

    // Probe active MDSS scanout geometry + measured VSync cadence first so M2 is accurate.
    let _ = super::super::display_panel::probe_display_panel();
    super::super::ramoops::PROC_COUNTERS
        .record_boot_milestone(2, since_entry_ms(entry_cntpct, timer_freq));

    // Allocate Cached Normal-WB Shadow Composition Buffer (`1080 * 2460 * 4` = 10.14 MiB)
    // WITHOUT triggering 166k unneeded `dc cvac` instructions (shadow buffer is CPU-only).
    // Track `shadow_is_cached` honestly (`true` ONLY when backed by Normal-WB RAM).
    let active_scanout_fb = super::super::display_panel::detect_active_scanout_fb();
    let fb_bytes = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT * 4;
    let mut shadow_is_cached = false;
    let shadow_fb_ptr: Option<*mut u32> = super::super::hanoip_resources::alloc_cpu_shadow_ram(
        fb_bytes,
        16_384,
    )
    .ok()
    .map(|(pa, _)| {
        shadow_is_cached = true;
        (crate::mm::PHYS_DIRECT_MAP + pa as usize) as *mut u32
    })
    .or_else(|| {
        let scanout_stride_b = super::super::display_panel::active_scanout_stride_px() * 4;
        let scanout_bytes = scanout_stride_b.saturating_mul(HANOIP_PANEL_HEIGHT);
        let next_after_primary = (active_scanout_fb.saturating_add(scanout_bytes) + 0x3FFF) & !0x3FFF;
        let fallback_pa = if active_scanout_fb < 0x9d00_0000 {
            next_after_primary.max(0x9ca4_0000)
        } else {
            super::HANOIP_SPLASH_FB_PRIMARY
        };
        if fallback_pa.saturating_add(fb_bytes) <= 0x9d6c_0000 {
            Some(crate::mm::page_table::phys_to_kernel_ptr::<u32>(fallback_pa))
        } else {
            None
        }
    });
    super::super::display_panel::set_shadow_buffer_active(shadow_fb_ptr.is_some(), active_scanout_fb);
    super::super::ramoops::PROC_COUNTERS
        .boot_shadow_is_cached
        .store(shadow_is_cached, core::sync::atomic::Ordering::Relaxed);
    super::super::ramoops::PROC_COUNTERS
        .double_buffered
        .store(shadow_fb_ptr.is_some(), core::sync::atomic::Ordering::Relaxed);
    super::super::ramoops::PROC_COUNTERS.vsync_locked.store(
        super::super::hanoip::hanoip_hw_flags().vsync_double_buf,
        core::sync::atomic::Ordering::Relaxed,
    );
    if shadow_is_cached {
        let m4_ms = since_entry_ms(entry_cntpct, timer_freq);
        super::super::ramoops::PROC_COUNTERS.record_boot_milestone(4, m4_ms);
        super::super::ramoops::PROC_COUNTERS.record_boot_milestone(7, m4_ms);
    }

    // Immediately claim visual ownership using crisp `#080D1A` + Zero mark through VSync-locked shadow
    // blit (or direct fallback) right after MMU + MDSS init rather than stalling 4.8s pre-UI.
    if let Some(s_ptr) = shadow_fb_ptr {
        unsafe {
            // SAFETY: `s_ptr` holds mapped 1080x2460 shadow FB and `active_scanout_fb` is scanout VRAM.
            let _ = paint_clean_shadow_handoff(s_ptr, active_scanout_fb);
        }
    } else {
        let mut p = HardwareScreenPainter::new(active_scanout_fb);
        p.set_clip(None);
        p.set_viewport(100, 0, 0);
        crate::ui::render_early_zero_splash(&mut p);
    }
    super::super::ramoops::PROC_COUNTERS
        .record_boot_milestone(5, since_entry_ms(entry_cntpct, timer_freq));
    let mut last_applied_brightness_pct: u8 = 0;
    let mut last_bl_hw_write_ms: u64 = 0;
    let mut last_synced_alarm_delta: Option<Option<u32>> = None;
    let mut prev_pmic_batt_sec: u64 = 0;
    let mut last_motion_render_ms: u64 = 0;
    let mut last_status_sig: (Option<u8>, bool, bool, bool, bool, bool, bool, Option<i16>) =
        (None, false, false, false, false, false, false, None);
    let mut subsys_probe_stage: u8 = 0;
    let mut last_minute_bucket: i64 = -1;
    let mut fastboot_chord_since_ms: Option<u64> = None;
    let mut prev_kpdpwr_pressed = false;
    let mut kpdpwr_down_since_ms: Option<u64> = None;
    let mut kpdpwr_long_fired = false;
    let mut kpdpwr_debounce_ms: u64 = 0;
    let mut prev_resin_pressed = false;
    let mut resin_next_repeat_ms: u64 = 0;
    let mut prev_vol_up_pressed = false;
    let mut vol_up_next_repeat_ms: u64 = 0;
    let mut prev_shot_chord_pressed = false;
    let mut last_usb_touch_dbg = false;

    let mut touch_harness = KernelTouchControllerHarness::new();
    let mut hw_initialized = false;
    let mut m5_el0_boot_ran = false;
    let mut loop_iter: u64 = 0;
    let mut last_m5_coexist_ms: u64 = 0;
    let mut last_touch_recover_ms: u64 = 0;
    let mut touch_recover_attempts: u8 = 0;

    loop {
        loop_iter = loop_iter.saturating_add(1);
        super::super::ramoops::PROC_COUNTERS
            .m9_loop_hb
            .store(loop_iter, core::sync::atomic::Ordering::Relaxed);
        pet_watchdog();

        let cntpct = read_cntpct_safe();
        if !timer_live && timer_freq >= 1000 && cntpct != boot_cnt {
            timer_live = true;
        }

        let current_second = if timer_live && timer_freq > 0 {
            cntpct.wrapping_sub(boot_cnt) / timer_freq
        } else {
            0
        };
        let loop_mono_ms = if timer_live && timer_freq > 0 {
            cntpct.wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
        } else {
            0
        };
        ui_state.last_mono_ms = loop_mono_ms;

        let iter_t0_cnt = read_cntpct_safe();
        let mut iter_max_block_tag = super::super::ramoops::BLOCK_TAG_NONE;
        let mut iter_max_block_us = 0u32;
        let mut max_spi_us = 0u32;
        let mut update_block = |tag: u32, start_cnt: u64| {
            let us = super::super::ramoops::ticks_to_us(
                read_cntpct_safe().wrapping_sub(start_cnt),
                timer_freq,
            );
            if us > iter_max_block_us {
                iter_max_block_us = us;
                iter_max_block_tag = tag;
            }
            us
        };
        let _ = &mut update_block;

        if !hw_initialized {
            hw_initialized = true;
            pet_watchdog();
            let _ = super::super::hanoip::verify_sp72_boot_chain(boot_cnt);
            let _ = super::super::hanoip::verify_sp73_kernel_core();

            // Initialize touchscreen hardware before issuing DSI0 DCS CABC/brightness commands
            // so TDDI hardware reset never restores default panel CABC or disrupts touch boot.
            pet_watchdog();
            let t_tp0 = read_cntpct_safe();
            init_finalized_touch_subsystem(&mut touch_harness);
            let tp_init_ms = super::super::ramoops::ticks_to_ms(
                read_cntpct_safe().wrapping_sub(t_tp0),
                timer_freq,
            );
            super::super::ramoops::PROC_COUNTERS
                .boot_touch_init_ms
                .store(tp_init_ms, core::sync::atomic::Ordering::Relaxed);

            // Probe SPMI + early read-only telemetry so WLED brightness & CABC disable take effect cleanly.
            pet_watchdog();
            let _ = super::super::hanoip_probes::probe_hanoip_silicon_ro();
            let early_bl = ui_state.settings.brightness_percent();
            let _ = super::super::display_panel::apply_display_brightness(early_bl);

            pet_watchdog();
            let t_p0 = read_cntpct_safe();
            let ts_boot = crate::time::snapshot_now();
            let pboot = crate::fs::mount_and_restore(&mut ui_state, ts_boot.utc_epoch_sec, loop_mono_ms);
            let persist_ms = super::super::ramoops::ticks_to_ms(
                read_cntpct_safe().wrapping_sub(t_p0),
                timer_freq,
            );
            super::super::ramoops::PROC_COUNTERS
                .boot_persist_ms
                .store(persist_ms, core::sync::atomic::Ordering::Relaxed);
            super::super::hanoip_resources::record_device_state(
                super::super::hanoip_resources::DeviceId::Ufshci,
                if pboot.disk_present && (pboot.mounted_existing || pboot.formatted_fresh) {
                    super::super::hanoip_resources::DeviceLifecycle::Operational
                } else {
                    super::super::hanoip_resources::DeviceLifecycle::Unavailable
                },
                pboot.boot_count as u32,
            );
            // Refresh PM6150 RTC anchor once SPMI is initialized
            if let Ok(rtc_secs) = crate::drivers::spmi::spmi_read_pm6150_rtc_secs() {
                if !crate::time::snapshot_now().source.is_valid_wall_clock() {
                    let _ = rtc_secs;
                    crate::time::init_wall_clock();
                }
            }
            // Apply restored (or safe default) display brightness & refresh target immediately
            let target_bl = ui_state.settings.brightness_percent();
            let _ = super::super::display_panel::apply_display_brightness(target_bl);
            super::super::ramoops::PROC_COUNTERS
                .record_boot_milestone(3, since_entry_ms(entry_cntpct, timer_freq));
            super::super::ramoops::PROC_COUNTERS
                .boot_bl_pct
                .store(target_bl as u32, core::sync::atomic::Ordering::Relaxed);
            let is_light_theme = matches!(
                ui_state.settings.theme(),
                crate::ui::tokens::ThemeId::DaylightCrisp
            );
            super::super::ramoops::PROC_COUNTERS
                .boot_theme_code
                .store(if is_light_theme { 1 } else { 0 }, core::sync::atomic::Ordering::Relaxed);
            let hw_hz = super::super::display_panel::display_panel_report().detected_hw_hz;
            let _ = super::super::display_panel::apply_display_refresh_rate(
                ui_state.settings.refresh_rate().effective_hz(hw_hz),
            );
            last_applied_brightness_pct = target_bl;
            pet_watchdog();
            let _ = super::super::hanoip_pmic::init(loop_mono_ms);
            last_pmic_poll_ms = loop_mono_ms;
            let _ = crate::services::battery::refresh_from_hardware();
            pet_watchdog();
            // USB DWC3 initialization is isolated/deferred by default because calling
            // `usb_dwc3::init()` on physical SM7150 causes a ~5s hang and white-screen reset.
            // Enable explicitly via `INDK_ENABLE_USB_DWC3_INIT=1` only for isolated debugging.
            let _ = if option_env!("INDK_ENABLE_USB_DWC3_INIT").is_some() {
                crate::drivers::usb_dwc3::init()
            } else {
                crate::drivers::usb_dwc3::mark_deferred("DEFERRED: USB DWC3 ISOLATED")
            };
            pet_watchdog();
            super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
            let ws_boot = super::super::hanoip_wireless::wireless_snapshot();
            ui_state.wifi_hw_ready = ws_boot.wifi_ready;
            ui_state.wifi_hw_initializing = ws_boot.wifi_initializing;
            ui_state.bt_hw_ready = ws_boot.bt_ready;
            ui_state.bt_hw_initializing = ws_boot.bt_initializing;
            ui_state.haptics_hw_ready = super::super::hanoip_pmic::report().vib_writable;
            prev_pil_label = ws_boot.modem_boot_action_label;
            prev_wlfw_label = ws_boot.wlfw_stage_label;
            prev_bt_stage_label = ws_boot.bt_stage_label;
            let post_init_ms = if timer_live && timer_freq > 0 {
                read_cntpct_safe().wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
            } else {
                loop_mono_ms
            };
            boot_wireless_armed_ms = Some(post_init_ms);
            if ws_boot.wifi_ready {
                ui_state.wifi.desired_enabled = true;
                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                ui_state.wifi.last_error = None;
                ui_state.wifi.last_notice = Some("Wi-Fi Ready");
            } else {
                if !ws_boot.wifi_initializing {
                    ui_state.wifi.desired_enabled = false;
                    ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Disabled;
                    ui_state.wifi.last_error = None;
                }
                ui_state.wifi.last_notice = Some(if ws_boot.wifi_detail_label.is_empty() {
                    "Tap toggle to enable Wi-Fi"
                } else {
                    ws_boot.wifi_detail_label
                });
            }
            if ws_boot.bt_ready {
                ui_state.bluetooth.desired_enabled = true;
                ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                ui_state.bluetooth.last_error = None;
                ui_state.bluetooth.last_notice = Some("Bluetooth Ready");
            } else {
                if !ws_boot.bt_initializing {
                    ui_state.bluetooth.desired_enabled = false;
                    ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Disabled;
                    ui_state.bluetooth.last_error = None;
                }
                ui_state.bluetooth.last_notice = Some(if ws_boot.bt_detail_label.is_empty() {
                    "Tap toggle to enable Bluetooth"
                } else {
                    ws_boot.bt_detail_label
                });
            }
            crate::hal::platform::qcom_watchdog::pet();
            ui_state.status_banner = if pboot.disk_present && (pboot.mounted_existing || pboot.formatted_fresh) {
                "IndFS UFS storage mounted"
            } else {
                "RAM-only fallback active"
            };
            ui_state.full_dirty = true;
        }

        let mut touch_event_this_tick = false;
        if hw_initialized {
            let pmic_interval_ms = if ui_state.pointer_down || !touch_ring.is_empty() {
                50
            } else {
                20
            };
            if loop_mono_ms.saturating_sub(last_pmic_poll_ms) >= pmic_interval_ms {
                last_pmic_poll_ms = loop_mono_ms;
                let t_pmic = read_cntpct_safe();
                let _ = super::super::hanoip_pmic::poll(loop_mono_ms, current_second);
                let _ = crate::drivers::usb_dwc3::poll();
                let pmic_us = super::super::ramoops::ticks_to_us(
                    read_cntpct_safe().wrapping_sub(t_pmic),
                    timer_freq,
                );
                if pmic_us > iter_max_block_us {
                    iter_max_block_us = pmic_us;
                    iter_max_block_tag = super::super::ramoops::BLOCK_TAG_PMIC_SPMI;
                }
            }
            if subsys_probe_stage < 5
                && !first_frame
                && !ui_state.pointer_down
                && boot_wireless_armed_ms
                    .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 4_500)
            {
                match subsys_probe_stage {
                    0 => {
                        super::super::ramoops::record_line("SUBSYS", "probing geni_i2c");
                        let _ = super::super::geni_i2c::probe_all_buses();
                    }
                    1 => {
                        super::super::ramoops::record_line("SUBSYS", "probing sdhci2");
                        let _ = super::super::sdhci_hanoip::probe_sdhci2();
                    }
                    2 => {
                        super::super::ramoops::record_line("SUBSYS", "probing subsystems_hw");
                        let _ = super::super::hanoip_subsystems_hw::probe_and_init(
                            super::super::hanoip_wireless::wireless_prefer_slot_b(),
                        );
                    }
                    3 => {
                        super::super::ramoops::record_line("SUBSYS", "probing camera/audio");
                        let _ = super::super::camera_hanoip::probe_and_init();
                        let _ = crate::services::audio::probe_hardware_and_sync(
                            ui_state.settings.sound_mode(),
                            ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Media),
                            ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Ring),
                            ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Alarm),
                            ui_state.settings.audio_route(),
                            ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
                        );
                    }
                    _ => {
                        let snap_pre = collect_system_snapshot(current_second as u32, timer_live);
                        let (wall_epoch, _, wall_src) = ui_state.resolve_wall_time(&snap_pre);
                        let delta_s = ui_state
                            .alarms
                            .next_alarm(
                                wall_epoch,
                                wall_src.is_valid_wall_clock(),
                                ui_state.settings.timezone().offset_sec(),
                            )
                            .map(|(_, t_utc, _, _)| t_utc.saturating_sub(wall_epoch).max(1) as u32);
                        let _ = crate::services::alarm::sync_rtc_alarm_hardware(delta_s);
                        last_synced_alarm_delta = Some(delta_s);
                        super::super::ramoops::record_line("SUBSYS", "probes complete");
                        ui_state.mark_region_dirty(crate::ui::shell::DirtyRect::STATUS_BAR);
                    }
                }
                subsys_probe_stage = subsys_probe_stage.saturating_add(1);
                crate::hal::platform::qcom_watchdog::pet();
            }
            if let Some(usb_bl) = crate::drivers::usb_dwc3::take_pending_brightness() {
                if ui_state.settings.set_brightness_percent(crate::ui::settings_store::STORE_ALL_CAPS, usb_bl).is_ok() {
                    ui_state.persist_dirty_flags |= crate::ui::shell::PERSIST_DIRTY_SETTINGS;
                    last_applied_brightness_pct = ui_state.settings.brightness_percent();
                    ui_state.full_dirty = true;
                }
            }
            if let Some(to_bootloader) = crate::drivers::usb_dwc3::take_pending_reboot() {
                if crate::fs::is_persistent_active() {
                    let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                }
                if to_bootloader {
                    super::super::hanoip::psci_reboot_bootloader();
                } else {
                    super::super::hanoip::psci_system_reset();
                }
            }
            let _ = touch_harness.poll_hardware(true, cntpct, ui_state.screen as usize);

            // Sync USB CDC `TOUCH_DBG` toggle with UI Touch Debug Overlay cleanly
            let usb_dbg_now = super::super::ramoops::PROC_COUNTERS
                .touch_debug_overlay
                .load(core::sync::atomic::Ordering::Relaxed);
            if usb_dbg_now != last_usb_touch_dbg {
                ui_state.touch_debug_overlay = usb_dbg_now;
                ui_state.full_dirty = true;
                last_usb_touch_dbg = usb_dbg_now;
            } else if ui_state.touch_debug_overlay != last_usb_touch_dbg {
                super::super::ramoops::PROC_COUNTERS
                    .touch_debug_overlay
                    .store(ui_state.touch_debug_overlay, core::sync::atomic::Ordering::Relaxed);
                last_usb_touch_dbg = ui_state.touch_debug_overlay;
            }

            // Bounded non-blocking touch self-recovery if boot probe failed or runtime SPI stalled
            let touch_needs_recovery = !super::super::ilitek_tddi::is_touch_ready()
                || super::super::ilitek_tddi::consecutive_spi_error_count() >= 16;
            if touch_needs_recovery
                && touch_recover_attempts < 4
                && !ui_state.pointer_down
                && loop_mono_ms.saturating_sub(last_touch_recover_ms) >= 2_500
            {
                last_touch_recover_ms = loop_mono_ms;
                touch_recover_attempts = touch_recover_attempts.saturating_add(1);
                let _ = super::super::ilitek_tddi::recover_touch_controller();
                if super::super::ilitek_tddi::is_touch_ready() {
                    touch_recover_attempts = 0;
                    ui_state.full_dirty = true;
                }
            }

            // Enforce TouchInput consent at hardware ingestion boundary (`HIGH-02`) while
            // keeping physical K58 accessibility button events flowing so user can re-enable.
            let touch_permitted = ui_state.is_scope_enforced(crate::ui::ConsentScope::TouchInput);
            if sample_touch_ring(&mut touch_ring, &mut rate_tracker, timer_freq, &mut max_spi_us) > 0 {
                touch_event_this_tick = true;
            }
            if max_spi_us > iter_max_block_us {
                iter_max_block_us = max_spi_us;
                iter_max_block_tag = super::super::ramoops::BLOCK_TAG_TOUCH_SPI;
            }
            if drain_touch_ring_to_ui(
                &mut touch_ring,
                &mut rate_tracker,
                &mut ui_state,
                touch_permitted,
                timer_freq,
                &mut pending_touch_sample_cnt,
            ) {
                touch_event_this_tick = true;
            }

            while let Some(ev) = touch_harness.pop_event() {
                touch_event_this_tick = true;
                if !touch_permitted
                    && (ev.id == CAPACITIVE_TOUCH_ID || ev.id == CAPACITIVE_POLL_TAG_ID)
                {
                    continue;
                }
                let _ = dispatch_shell_harness_event(&mut ui_state, ev);
            }
            crate::ui::tick_active_gesture(&mut ui_state, loop_mono_ms, &mut || {
                reprobe_touch_ic_action();
            });

            let tp_idle = !touch_event_this_tick
                && !ui_state.pointer_down
                && !super::super::ilitek_tddi::get_report().touch_down;
            if !boot_wireless_kicked && tp_idle {
                let settled = if timer_live && timer_freq > 0 {
                    boot_wireless_armed_ms
                        .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 3_000)
                } else {
                    boot_wireless_idle_frames >= 180
                };
                if !settled {
                    boot_wireless_idle_frames = boot_wireless_idle_frames.saturating_add(1);
                } else {
                    boot_wireless_kicked = true;
                    wireless_kick_at_ms = Some(loop_mono_ms);
                    last_wireless_slot_ms = loop_mono_ms;
                    super::super::hanoip_wireless::set_boot_trace_hook(None);
                    let ws_kick = super::super::hanoip_wireless::wireless_kick_nonblocking_boot();
                    super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                    ui_state.wifi_hw_ready = ws_kick.wifi_ready;
                    ui_state.wifi_hw_initializing = ws_kick.wifi_initializing;
                    ui_state.bt_hw_ready = ws_kick.bt_ready;
                    ui_state.bt_hw_initializing = ws_kick.bt_initializing;
                    if ws_kick.wifi_ready {
                        ui_state.wifi.desired_enabled = true;
                        ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some("Wi-Fi ready");
                    } else if ws_kick.wifi_initializing {
                        ui_state.wifi.desired_enabled = true;
                        ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                    } else {
                        ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                    }
                    if ws_kick.bt_ready {
                        ui_state.bluetooth.desired_enabled = true;
                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some("Bluetooth ready");
                    } else if ws_kick.bt_initializing {
                        ui_state.bluetooth.desired_enabled = true;
                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some("Starting Bluetooth");
                    } else {
                        ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                    }
                    last_ipc_redraw_ms = loop_mono_ms;
                    last_bt_redraw_ms = loop_mono_ms;
                    ui_state.full_dirty = true;
                }
            }

            if let Some(enable) = ui_state.pending_wifi_hw_toggle.take() {
                if !enable {
                    wifi_scan_active = false;
                }
                match super::super::hanoip_wireless::wifi_set_enabled(enable) {
                    Ok(ws) => {
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.wifi_hw_ready = ws.wifi_ready;
                        ui_state.wifi_hw_initializing = ws.wifi_initializing;
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                        ui_state.wifi.phase = if !enable {
                            crate::ui::connectivity::WifiRadioPhase::Disabled
                        } else if ws.wifi_dhcp_bound {
                            crate::ui::connectivity::WifiRadioPhase::Connected
                        } else if ws.wifi_ready {
                            crate::ui::connectivity::WifiRadioPhase::Ready
                        } else {
                            crate::ui::connectivity::WifiRadioPhase::Enabling
                        };
                        ui_state.wifi.last_error = None;
                        ui_state.wifi.last_notice = Some(if !enable {
                            "Wi-Fi off"
                        } else if ws.wifi_ready {
                            "Wi-Fi ready"
                        } else {
                            "Starting Wi-Fi"
                        });
                        ui_state.status_banner = ui_state.wifi.last_notice.unwrap_or("Wi-Fi updated");
                    }
                    Err(_msg) => {
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.wifi_hw_ready = false;
                        ui_state.wifi_hw_initializing = false;
                        if enable {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                        }
                        ui_state.status_banner = "Wi-Fi unavailable";
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_wifi_hw_disconnect {
                ui_state.pending_wifi_hw_disconnect = false;
                let _ = super::super::hanoip_probes::hanoip_wifi_disconnect();
                super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                let ws = super::super::hanoip_wireless::wireless_snapshot();
                ui_state.wifi_hw_ready = ws.wifi_ready;
                ui_state.wifi.phase = if ws.wifi_ready {
                    crate::ui::connectivity::WifiRadioPhase::Ready
                } else {
                    crate::ui::connectivity::WifiRadioPhase::Disabled
                };
                ui_state.wifi.last_error = None;
                ui_state.wifi.last_notice = Some("Disconnected from Wi-Fi network");
                ui_state.status_banner = "Disconnected Wi-Fi";
                ui_state.full_dirty = true;
            }

            if let Some(id) = ui_state.pending_wifi_hw_connect.take() {
                if let Some(prof) = ui_state.wifi.find_profile(id).copied() {
                    let sec = match prof.security {
                        crate::ui::connectivity::WifiSecurityKind::Open => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Open
                        }
                        crate::ui::connectivity::WifiSecurityKind::Wpa2Psk => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Wpa2Psk
                        }
                        crate::ui::connectivity::WifiSecurityKind::Wpa3Sae => {
                            crate::drivers::wcn3990_wifi::Iee80211Security::Wpa3Sae
                        }
                    };
                    let mut matched_bssid = [0u8; 6];
                    for sr in ui_state.wifi.scan_results.iter() {
                        if sr.active && sr.ssid_str() == prof.ssid_str() {
                            matched_bssid = sr.bssid;
                            break;
                        }
                    }
                    match super::super::hanoip_probes::hanoip_wifi_connect_passphrase(
                        prof.ssid_str(),
                        matched_bssid,
                        sec,
                        prof.psk_str().as_bytes(),
                    ) {
                        Ok(()) => {
                            ui_state.wifi.phase = if sec == crate::drivers::wcn3990_wifi::Iee80211Security::Open {
                                crate::ui::connectivity::WifiRadioPhase::DhcpWait
                            } else {
                                crate::ui::connectivity::WifiRadioPhase::Authenticating
                            };
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Connecting to Wi-Fi...");
                            ui_state.status_banner = "Connecting to Wi-Fi...";
                        }
                        Err(_msg) => {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi connection failed");
                            ui_state.status_banner = "Wi-Fi connection failed";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_wifi_hw_scan {
                ui_state.pending_wifi_hw_scan = false;
                if !ui_state.wifi_hw_ready && ui_state.wifi_hw_initializing {
                    ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                    ui_state.wifi.phase_since_ms = loop_mono_ms;
                    ui_state.wifi.last_error = None;
                    ui_state.wifi.last_notice = Some("Starting Wi-Fi...");
                    ui_state.status_banner = "Starting Wi-Fi...";
                } else {
                    match super::super::hanoip_probes::hanoip_wifi_start_scan_async() {
                        Ok(()) => {
                            wifi_scan_active = true;
                            wifi_scan_started_ms = loop_mono_ms;
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Scanning;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Scanning for Wi-Fi networks...");
                            ui_state.status_banner = "Scanning for Wi-Fi networks...";
                        }
                        Err(msg) => {
                            wifi_scan_active = false;
                            let ws = super::super::hanoip_wireless::wireless_snapshot();
                            ui_state.wifi_hw_ready = ws.wifi_ready;
                            ui_state.wifi_hw_initializing = ws.wifi_initializing;
                            if ws.wifi_initializing && !ws.wifi_ready {
                                ui_state.wifi.desired_enabled = true;
                                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                                ui_state.wifi.phase_since_ms = loop_mono_ms;
                                ui_state.wifi.last_error = None;
                                ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                                ui_state.status_banner = "Starting Wi-Fi...";
                            } else {
                                ui_state.wifi.fail_scan_with_hw_error("Unable to scan Wi-Fi right now");
                                let _ = msg;
                                ui_state.status_banner = "Unable to scan Wi-Fi right now";
                            }
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if let Some(enable) = ui_state.pending_bt_hw_toggle.take() {
                if !enable {
                    bt_scan_active = false;
                    bt_conn_active = false;
                }
                match super::super::hanoip_wireless::bt_set_enabled(enable) {
                    Ok(ws) => {
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;
                        ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                        ui_state.bluetooth.phase = if !enable {
                            crate::ui::connectivity::BtRadioPhase::Disabled
                        } else if ws.bt_ready {
                            crate::ui::connectivity::BtRadioPhase::Ready
                        } else {
                            crate::ui::connectivity::BtRadioPhase::HciResetting
                        };
                        ui_state.bluetooth.last_error = None;
                        ui_state.bluetooth.last_notice = Some(if !enable {
                            "Bluetooth off"
                        } else if ws.bt_ready {
                            "Bluetooth ready"
                        } else {
                            "Starting Bluetooth"
                        });
                        ui_state.status_banner =
                            ui_state.bluetooth.last_notice.unwrap_or("Bluetooth updated");
                    }
                    Err(_msg) => {
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.bt_hw_ready = false;
                        ui_state.bt_hw_initializing = false;
                        if enable {
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                        }
                        ui_state.status_banner = "Bluetooth unavailable";
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_hw_disconnect {
                ui_state.pending_bt_hw_disconnect = false;
                bt_conn_active = false;
                let _ = super::super::hanoip_probes::hanoip_bt_disconnect();
                let _ = super::super::hanoip_probes::hanoip_bt_opp_poll_step(&mut ui_state.bluetooth, loop_mono_ms);
                super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                let ws = super::super::hanoip_wireless::wireless_snapshot();
                ui_state.bt_hw_ready = ws.bt_ready;
                ui_state.bluetooth.phase = if ws.bt_ready {
                    crate::ui::connectivity::BtRadioPhase::Ready
                } else {
                    crate::ui::connectivity::BtRadioPhase::Disabled
                };
                ui_state.bluetooth.last_error = None;
                ui_state.bluetooth.last_notice = Some("Bluetooth disconnected cleanly");
                ui_state.status_banner = "Disconnected Bluetooth device";
                ui_state.full_dirty = true;
            }

            if let Some(disc) = ui_state.pending_bt_discoverable_sync.take() {
                let _ = super::super::hanoip_probes::hanoip_bt_set_discoverable(disc);
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_refresh_files {
                ui_state.pending_bt_refresh_files = false;
                let mut fbuf = [([0u8; 24], 0u8, 0u64); 16];
                let n = crate::fs::persist::list_active_files(&mut fbuf);
                if n > 0 {
                    ui_state.bluetooth.refresh_picker_files(&fbuf[..n]);
                    ui_state.full_dirty = true;
                }
            }

            if let Some((fname_b, fname_len, sz)) = ui_state.pending_bt_send_file.take() {
                let fname = core::str::from_utf8(&fname_b[..(fname_len as usize).min(24)]).unwrap_or("file.bin");
                match super::super::hanoip_probes::hanoip_bt_start_send_file(fname, sz, loop_mono_ms) {
                    Ok(()) => {
                        ui_state.status_banner = "Negotiating Bluetooth file share...";
                    }
                    Err(msg) => {
                        ui_state.bluetooth.finish_transfer_ui(
                            crate::ui::connectivity::BtTransferOutcome::Failed,
                            msg,
                        );
                        ui_state.status_banner = msg;
                    }
                }
                ui_state.full_dirty = true;
            }

            if let Some(accept) = ui_state.pending_bt_rx_decision.take() {
                super::super::hanoip_probes::hanoip_bt_decide_incoming(accept, loop_mono_ms);
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_transfer_cancel {
                ui_state.pending_bt_transfer_cancel = false;
                super::super::hanoip_probes::hanoip_bt_cancel_transfer(loop_mono_ms);
                ui_state.full_dirty = true;
            }

            if let Some(id) = ui_state.pending_bt_hw_connect.take() {
                if let Some(dev) = ui_state.bluetooth.find_device(id).copied() {
                    match super::super::hanoip_probes::hanoip_bt_start_connect_async(dev.addr, dev.is_ble, loop_mono_ms) {
                        Ok(()) => {
                            bt_conn_active = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Pairing;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Connecting Bluetooth link...");
                            ui_state.status_banner = "Connecting Bluetooth device...";
                        }
                        Err(_msg) => {
                            bt_conn_active = false;
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth connection failed");
                            ui_state.status_banner = "Bluetooth connection failed";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if ui_state.pending_bt_hw_scan {
                ui_state.pending_bt_hw_scan = false;
                if !ui_state.bt_hw_ready && ui_state.bt_hw_initializing {
                    ui_state.bluetooth.desired_enabled = true;
                    ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                    ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                    ui_state.bluetooth.last_error = None;
                    ui_state.bluetooth.last_notice = Some("Starting Bluetooth...");
                    ui_state.status_banner = "Starting Bluetooth...";
                } else {
                    match super::super::hanoip_probes::hanoip_bt_start_scan_async(loop_mono_ms) {
                        Ok(()) => {
                            bt_scan_active = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Scanning;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Scanning for nearby devices...");
                            ui_state.status_banner = "Scanning Bluetooth devices...";
                        }
                        Err(_msg) => {
                            bt_scan_active = false;
                            ui_state.bluetooth.fail_scan_with_hw_error("Unable to scan for Bluetooth devices");
                            ui_state.status_banner = "Unable to scan for Bluetooth devices";
                        }
                    }
                }
                ui_state.full_dirty = true;
            }

            if (ui_state.persist_dirty_flags & crate::ui::shell::PERSIST_DIRTY_ALARMS) != 0 {
                let snap_now = collect_system_snapshot(current_second as u32, timer_live);
                let (wall_epoch, _, wall_src) = ui_state.resolve_wall_time(&snap_now);
                let delta_s = ui_state
                    .alarms
                    .next_alarm(
                        wall_epoch,
                        wall_src.is_valid_wall_clock(),
                        ui_state.settings.timezone().offset_sec(),
                    )
                    .map(|(_, t_utc, _, _)| t_utc.saturating_sub(wall_epoch).max(1) as u32);
                if Some(delta_s) != last_synced_alarm_delta {
                    let _ = crate::services::alarm::sync_rtc_alarm_hardware(delta_s);
                    last_synced_alarm_delta = Some(delta_s);
                }
            }
            let tp_idle_for_flush = !ui_state.pointer_down && !super::super::ilitek_tddi::get_report().touch_down;
            if ui_state.persist_dirty_flags != 0
                && crate::fs::is_persistent_active()
                && tp_idle_for_flush
                && loop_mono_ms.saturating_sub(last_persist_flush_ms) >= 400
            {
                let _ = crate::fs::flush_if_persistent(&mut ui_state, false);
                last_persist_flush_ms = loop_mono_ms;
                ui_state.full_dirty = true;
            }

            if let Some(is_reboot) = ui_state.pending_power_action.take() {
                if crate::fs::is_persistent_active() {
                    let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                }
                if is_reboot {
                    super::super::hanoip::psci_system_reset();
                } else {
                    super::super::hanoip::psci_system_off();
                }
            }
        }

        let need_snap_refresh = cached_snap.is_none()
            || first_frame
            || current_second != last_snap_sec
            || loop_mono_ms.saturating_sub(last_snap_ms) >= 100
            || (touch_event_this_tick
                && matches!(
                    ui_state.screen,
                    crate::ui::ShellScreen::DisplayTest
                        | crate::ui::ShellScreen::TouchTest
                        | crate::ui::ShellScreen::HardwareDiagnostics
                )
                && loop_mono_ms.saturating_sub(last_snap_ms) >= 40);
        if need_snap_refresh {
            let t_snap = read_cntpct_safe();
            cached_snap = Some(collect_system_snapshot(current_second as u32, timer_live));
            last_snap_ms = loop_mono_ms;
            last_snap_sec = current_second;
            let snap_us = super::super::ramoops::ticks_to_us(
                read_cntpct_safe().wrapping_sub(t_snap),
                timer_freq,
            );
            if !first_frame && snap_us > iter_max_block_us {
                iter_max_block_us = snap_us;
                iter_max_block_tag = super::super::ramoops::BLOCK_TAG_SNAPSHOT;
            }
        }
        let mut snap = cached_snap.unwrap_or_else(crate::ui::SystemSnapshot::empty);
        let mut refresh_wireless_snap =
            current_second != last_second && ui_state.screen == crate::ui::ShellScreen::LockScreen;
        ui_state.sync_time_tick(&snap);
        crate::time::set_tz_and_format(
            ui_state.settings.timezone().offset_sec(),
            ui_state.settings.clock_24h(),
        );
        if hw_initialized {
            let before_cnt = ui_state.notifications.visible_count();
            ui_state.notifications.sync_real_system_state(
                snap.touch_ap_ready,
                snap.display_verified,
                snap.ufs_ro_guard,
                current_second as u32,
            );
            ui_state.runtime.sync_boot_causes(
                snap.touch_ap_ready,
                snap.ufs_ro_guard,
                current_second as u32,
            );
            if ui_state.notifications.visible_count() != before_cnt {
                ui_state.full_dirty = true;
            }
            let tp_poll_snap = super::super::ilitek_tddi::get_report();
            let touch_busy = touch_event_this_tick || ui_state.pointer_down || tp_poll_snap.touch_down;
            let bt_interval_ms = if ui_state.bt_hw_initializing { 10 } else { 20 };
            let bt_due = (ui_state.bt_hw_initializing
                || ui_state.bt_hw_ready
                || ui_state.bluetooth.desired_enabled
                || bt_scan_active
                || bt_conn_active)
                && loop_mono_ms.saturating_sub(last_bt_poll_ms) >= bt_interval_ms;
            let ipc_interval_ms = if ui_state.wifi_hw_initializing { 10 } else { 20 };
            let ipc_due = (ui_state.wifi.desired_enabled || ui_state.wifi_hw_initializing)
                && loop_mono_ms.saturating_sub(last_ipc_poll_ms) >= ipc_interval_ms;
            let modem_ipc_due = boot_wireless_kicked
                && !ipc_due
                && loop_mono_ms.saturating_sub(last_modem_qmi_poll_ms) >= 250;
            let scan_due = wifi_scan_active;
            let net_due = matches!(
                ui_state.wifi.phase,
                crate::ui::connectivity::WifiRadioPhase::Authenticating
                    | crate::ui::connectivity::WifiRadioPhase::DhcpWait
                    | crate::ui::connectivity::WifiRadioPhase::Connected
            ) && loop_mono_ms.saturating_sub(last_wifi_net_poll_ms) >= 20;

            let wireless_slot_gap_ms = if ui_state.bt_hw_initializing || ui_state.wifi_hw_initializing {
                10
            } else {
                20
            };
            let can_step_wireless = !touch_busy
                && !ui_state.full_dirty
                && loop_mono_ms.saturating_sub(last_wireless_slot_ms) >= wireless_slot_gap_ms
                && (bt_due || ipc_due || modem_ipc_due || scan_due || net_due);

            if can_step_wireless {
                if bt_due && (wireless_next_is_bt || !(ipc_due || modem_ipc_due || scan_due || net_due)) {
                    wireless_next_is_bt = false;
                    last_bt_poll_ms = loop_mono_ms;
                    let bt_changed = super::super::hanoip_wireless::poll_bt_async_step(loop_mono_ms);
                    if bt_changed {
                        refresh_wireless_snap = true;
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::super::hanoip_wireless::wireless_snapshot();
                        let prev_bt_ready = ui_state.bt_hw_ready;
                        let prev_bt_init = ui_state.bt_hw_initializing;
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;

                        if bt_scan_active {
                            let mut raw_bt = [crate::drivers::wcn3990_bt::BtDiscoveredDevice::empty();
                                crate::drivers::wcn3990_bt::BT_MAX_DISCOVERED];
                            if let Some(scan_res) = super::super::hanoip_probes::hanoip_bt_poll_scan_step(&mut raw_bt) {
                                bt_scan_active = false;
                                match scan_res {
                                    Ok(cnt) => {
                                        let mut mapped = [crate::ui::connectivity::BtScanResultEntry::empty();
                                            crate::ui::connectivity::MAX_BT_SCAN_RESULTS];
                                        let n = cnt.min(mapped.len());
                                        for i in 0..n {
                                            let src = raw_bt[i];
                                            mapped[i] = crate::ui::connectivity::BtScanResultEntry {
                                                active: src.valid,
                                                addr: src.bd_addr,
                                                name: src.name,
                                                name_len: src.name_len,
                                                rssi_dbm: src.rssi_dbm,
                                                is_ble: src.is_ble,
                                                class: crate::ui::connectivity::BtDeviceClass::Peripheral,
                                            };
                                        }
                                        ui_state.bluetooth.set_real_scan_results(&mapped[..n]);
                                        ui_state.status_banner =
                                            ui_state.bluetooth.last_notice.unwrap_or("Bluetooth scan complete");
                                    }
                                    Err(_msg) => {
                                        ui_state.bluetooth.fail_scan_with_hw_error("Unable to scan for Bluetooth devices");
                                        ui_state.status_banner = "Unable to scan for Bluetooth devices";
                                    }
                                }
                                ui_state.full_dirty = true;
                            }
                        }

                        if bt_conn_active {
                            if let Some(conn_res) = super::super::hanoip_probes::hanoip_bt_poll_connect_step() {
                                bt_conn_active = false;
                                match conn_res {
                                    Ok(()) => {
                                        ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Connected;
                                        ui_state.bluetooth.last_error = None;
                                        ui_state.bluetooth.last_notice = Some("Bluetooth connected");
                                        ui_state.status_banner = "Connected Bluetooth device";
                                    }
                                    Err(_msg) => {
                                        ui_state.bluetooth.fail_scan_with_hw_error("Connection failed");
                                        ui_state.status_banner = "Bluetooth connection failed";
                                    }
                                }
                                ui_state.full_dirty = true;
                            }
                        }

                        if ws.bt_ready
                            && matches!(
                                ui_state.bluetooth.phase,
                                crate::ui::connectivity::BtRadioPhase::Disabled
                                    | crate::ui::connectivity::BtRadioPhase::HardwareUnavailable
                                    | crate::ui::connectivity::BtRadioPhase::HciResetting
                                    | crate::ui::connectivity::BtRadioPhase::ErrorTimeout
                            )
                        {
                            ui_state.bluetooth.desired_enabled = true;
                            ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Ready;
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Bluetooth ready");
                        } else if ws.bt_initializing && ui_state.bluetooth.desired_enabled {
                            if ui_state.bluetooth.phase != crate::ui::connectivity::BtRadioPhase::HciResetting {
                                ui_state.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::HciResetting;
                            }
                            ui_state.bluetooth.phase_since_ms = loop_mono_ms;
                            ui_state.bluetooth.last_error = None;
                            ui_state.bluetooth.last_notice = Some("Starting Bluetooth");
                        } else if !ws.bt_ready && !ws.bt_initializing && ui_state.bluetooth.desired_enabled && !bt_scan_active && !bt_conn_active {
                            ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth unavailable");
                            ui_state.status_banner = "Bluetooth unavailable";
                        }
                        let discrete_change = ws.bt_ready != prev_bt_ready
                            || ws.bt_initializing != prev_bt_init
                            || ws.bt_stage_label != prev_bt_stage_label;
                        if discrete_change || loop_mono_ms.saturating_sub(last_bt_redraw_ms) >= 300 {
                            prev_bt_stage_label = ws.bt_stage_label;
                            last_bt_redraw_ms = loop_mono_ms;
                            ui_state.full_dirty = true;
                        }
                        if prev_bt_init && !ws.bt_initializing {
                            ui_state.status_banner = if ws.bt_ready {
                                "Bluetooth ready"
                            } else {
                                "Bluetooth unavailable"
                            };
                            ui_state.full_dirty = true;
                        }
                    }
                    if ui_state.bt_hw_ready
                        && super::super::hanoip_probes::hanoip_bt_opp_poll_step(
                            &mut ui_state.bluetooth,
                            loop_mono_ms,
                        )
                    {
                        ui_state.status_banner = ui_state.bluetooth.active_transfer.status_msg;
                        ui_state.full_dirty = true;
                    }
                } else if ipc_due {
                    wireless_next_is_bt = true;
                    last_ipc_poll_ms = loop_mono_ms;
                    let ipc_changed = super::super::hanoip_wireless::poll_wireless_ipc_step(loop_mono_ms);
                    if ipc_changed {
                        refresh_wireless_snap = true;
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::super::hanoip_wireless::wireless_snapshot();
                        let prev_wifi_ready = ui_state.wifi_hw_ready;
                        let prev_wifi_init = ui_state.wifi_hw_initializing;
                        ui_state.wifi_hw_ready = ws.wifi_ready;
                        ui_state.wifi_hw_initializing = ws.wifi_initializing;
                        ui_state.bt_hw_ready = ws.bt_ready;
                        ui_state.bt_hw_initializing = ws.bt_initializing;
                        if ws.wifi_ready
                            && matches!(
                                ui_state.wifi.phase,
                                crate::ui::connectivity::WifiRadioPhase::Disabled
                                    | crate::ui::connectivity::WifiRadioPhase::HardwareUnavailable
                                    | crate::ui::connectivity::WifiRadioPhase::Enabling
                                    | crate::ui::connectivity::WifiRadioPhase::ErrorTimeout
                            )
                        {
                            ui_state.wifi.desired_enabled = true;
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Ready;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Wi-Fi ready");
                        } else if ws.wifi_initializing && ui_state.wifi.desired_enabled {
                            if ui_state.wifi.phase != crate::ui::connectivity::WifiRadioPhase::Enabling {
                                ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Enabling;
                            }
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Starting Wi-Fi");
                        } else if !ws.wifi_ready && !ws.wifi_initializing && ui_state.wifi.desired_enabled {
                            ui_state.wifi.desired_enabled = false;
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi unavailable");
                            ui_state.status_banner = "Wi-Fi unavailable";
                        }
                        if !ws.wifi_initializing && !ws.bt_initializing {
                            super::super::hanoip_wireless::set_boot_trace_hook(None);
                            ui_state.full_dirty = true;
                        }
                        let discrete_change = ws.wifi_ready != prev_wifi_ready
                            || ws.wifi_initializing != prev_wifi_init
                            || ws.modem_boot_action_label != prev_pil_label
                            || ws.wlfw_stage_label != prev_wlfw_label;
                        if discrete_change || loop_mono_ms.saturating_sub(last_ipc_redraw_ms) >= 500 {
                            prev_pil_label = ws.modem_boot_action_label;
                            prev_wlfw_label = ws.wlfw_stage_label;
                            last_ipc_redraw_ms = loop_mono_ms;
                            ui_state.full_dirty = true;
                        }
                    }
                } else if scan_due {
                    wireless_next_is_bt = true;
                    if loop_mono_ms.saturating_sub(wifi_scan_started_ms) < 8_000 {
                        ui_state.wifi.phase_since_ms = loop_mono_ms;
                    }
                    let mut raw_wifi = [crate::drivers::wcn3990_wifi::WifiRealScanEntry::empty();
                        crate::drivers::wcn3990_wifi::WIFI_MAX_SCAN_RESULTS];
                    match super::super::hanoip_probes::hanoip_wifi_poll_scan_step(&mut raw_wifi) {
                        Some(Ok(cnt)) => {
                            refresh_wireless_snap = true;
                            wifi_scan_active = false;
                            let mut mapped = [crate::ui::connectivity::WifiScanResultEntry::empty();
                                crate::ui::connectivity::MAX_WIFI_SCAN_RESULTS];
                            let n = cnt.min(mapped.len());
                            for i in 0..n {
                                let src = raw_wifi[i];
                                mapped[i] = crate::ui::connectivity::WifiScanResultEntry {
                                    active: src.valid,
                                    ssid: src.ssid,
                                    ssid_len: src.ssid_len,
                                    bssid: src.bssid,
                                    rssi_dbm: src.rssi_dbm,
                                    channel: src.channel,
                                    security: match src.security {
                                        crate::drivers::wcn3990_wifi::Iee80211Security::Open => {
                                            crate::ui::connectivity::WifiSecurityKind::Open
                                        }
                                        crate::drivers::wcn3990_wifi::Iee80211Security::WpaPsk
                                        | crate::drivers::wcn3990_wifi::Iee80211Security::Wpa2Psk => {
                                            crate::ui::connectivity::WifiSecurityKind::Wpa2Psk
                                        }
                                        crate::drivers::wcn3990_wifi::Iee80211Security::Wpa3Sae => {
                                            crate::ui::connectivity::WifiSecurityKind::Wpa3Sae
                                        }
                                    },
                                };
                            }
                            ui_state.wifi.set_real_scan_results(&mapped[..n]);
                            ui_state.status_banner = ui_state.wifi.last_notice.unwrap_or("Scan complete");
                            ui_state.full_dirty = true;
                        }
                        Some(Err(_msg)) => {
                            refresh_wireless_snap = true;
                            wifi_scan_active = false;
                            ui_state.wifi.fail_scan_with_hw_error("Unable to scan Wi-Fi right now");
                            ui_state.status_banner = "Unable to scan Wi-Fi right now";
                            ui_state.full_dirty = true;
                        }
                        None => {}
                    }
                } else if net_due {
                    wireless_next_is_bt = true;
                    last_wifi_net_poll_ms = loop_mono_ms;
                    if super::super::hanoip_wireless::poll_wifi_net_step(loop_mono_ms) {
                        refresh_wireless_snap = true;
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        let ws = super::super::hanoip_wireless::wireless_snapshot();
                        if let Some(Err(_msg)) = super::super::hanoip_probes::hanoip_wifi_connect_poll_status() {
                            ui_state.wifi.fail_scan_with_hw_error("Wi-Fi connection failed");
                            ui_state.status_banner = "Wi-Fi connection failed";
                        } else if ws.wifi_dhcp_bound {
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Connected;
                            ui_state.wifi.last_error = None;
                            ui_state.wifi.last_notice = Some("Connected");
                            ui_state.status_banner = "Connected to Wi-Fi network";
                        } else if matches!(ws.wifi_stage, crate::drivers::wcn3990_wifi::WifiHwStage::Connected)
                            && ui_state.wifi.phase == crate::ui::connectivity::WifiRadioPhase::Authenticating
                        {
                            ui_state.wifi.phase = crate::ui::connectivity::WifiRadioPhase::DhcpWait;
                            ui_state.wifi.phase_since_ms = loop_mono_ms;
                            ui_state.wifi.last_notice = Some("Obtaining IP address...");
                        }
                        ui_state.full_dirty = true;
                    }
                } else if modem_ipc_due {
                    last_modem_qmi_poll_ms = loop_mono_ms;
                    if super::super::hanoip_wireless::poll_modem_background_qmi(loop_mono_ms) {
                        refresh_wireless_snap = true;
                        super::super::hanoip_probes::hanoip_sync_wireless_probe_report();
                        ui_state.full_dirty = true;
                    }
                }

                let post_cnt = read_cntpct_safe();
                last_wireless_slot_ms = if timer_live && timer_freq > 0 {
                    post_cnt.wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
                } else {
                    loop_mono_ms
                };
            }
        }


        // Sync touch debug & wireless readiness counters to `/proc` telemetry and cap wireless wait <= 12 s
        if hw_initialized {
            super::super::ramoops::PROC_COUNTERS
                .touch_dbg_hits
                .store(ui_state.touch_dbg_hits, core::sync::atomic::Ordering::Relaxed);
            super::super::ramoops::PROC_COUNTERS
                .touch_dbg_misses
                .store(ui_state.touch_dbg_total.saturating_sub(ui_state.touch_dbg_hits), core::sync::atomic::Ordering::Relaxed);
            super::super::ramoops::PROC_COUNTERS
                .touch_edge_dropped
                .store(ui_state.touch_dbg_deadband_rejects, core::sync::atomic::Ordering::Relaxed);

            if let Some(kicked_ms) = wireless_kick_at_ms {
                if loop_mono_ms.saturating_sub(kicked_ms) >= 48_000 {
                    if ui_state.wifi_hw_initializing && !ui_state.wifi_hw_ready {
                        ui_state.wifi_hw_initializing = false;
                        ui_state.wifi.fail_scan_with_hw_error("Wi-Fi timeout (tap retry)");
                        ui_state.full_dirty = true;
                    }
                    if ui_state.bt_hw_initializing && !ui_state.bt_hw_ready {
                        ui_state.bt_hw_initializing = false;
                        ui_state.bluetooth.fail_scan_with_hw_error("Bluetooth timeout (tap retry)");
                        ui_state.full_dirty = true;
                    }
                }
            }
            let wf_code = if ui_state.wifi.phase == crate::ui::connectivity::WifiRadioPhase::Connected {
                3u32
            } else if ui_state.wifi_hw_ready {
                2u32
            } else if ui_state.wifi_hw_initializing {
                1u32
            } else {
                0u32
            };
            let bt_code = if ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected {
                3u32
            } else if ui_state.bt_hw_ready {
                2u32
            } else if ui_state.bt_hw_initializing {
                1u32
            } else {
                0u32
            };
            super::super::ramoops::PROC_COUNTERS
                .wifi_state_code
                .store(wf_code, core::sync::atomic::Ordering::Relaxed);
            super::super::ramoops::PROC_COUNTERS
                .bt_state_code
                .store(bt_code, core::sync::atomic::Ordering::Relaxed);
        }

        loop_actions::process_service_and_media_actions(
            &mut ui_state,
            loop_mono_ms,
            current_second,
            hw_initialized,
            &mut last_applied_brightness_pct,
            &mut last_bl_hw_write_ms,
            &mut prev_pmic_batt_sec,
            &mut refresh_wireless_snap,
        );

        let tlmm_keys = unsafe { get_key_levels() };
        let pmic = super::super::hanoip_pmic::report();
        // Arm physical buttons strictly relative to `post_init_ms` so cold-boot animation (~4.8s)
        // never triggers immediate button/chord actions at Frame 0, and NEVER OR TLMM 88/89 (`TP_INT`)
        // into PMIC Vol-/Vol+ channels.
        let buttons_armed = boot_wireless_armed_ms
            .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 500);
        let vol_down_active = buttons_armed && pmic.resin_pressed;
        let vol_up_active = buttons_armed && pmic.vol_up_pressed;

        if hw_initialized && buttons_armed {
            let mut noop_reprobe = || {};
            if pmic.kpdpwr_pressed {
                if !prev_kpdpwr_pressed && loop_mono_ms.saturating_sub(kpdpwr_debounce_ms) >= 35 {
                    prev_kpdpwr_pressed = true;
                    kpdpwr_down_since_ms = Some(loop_mono_ms);
                    kpdpwr_long_fired = false;
                    kpdpwr_debounce_ms = loop_mono_ms;
                } else if prev_kpdpwr_pressed
                    && !kpdpwr_long_fired
                    && kpdpwr_down_since_ms.is_some_and(|t0| loop_mono_ms.saturating_sub(t0) >= 1_000)
                {
                    kpdpwr_long_fired = true;
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::OpenScreen(crate::ui::shell::ShellScreen::PowerOptions),
                        false,
                        &mut noop_reprobe,
                    );
                    let _ = super::super::hanoip_pmic::trigger_vibrator_pulse(35, loop_mono_ms);
                }
            } else if prev_kpdpwr_pressed && loop_mono_ms.saturating_sub(kpdpwr_debounce_ms) >= 35 {
                prev_kpdpwr_pressed = false;
                kpdpwr_debounce_ms = loop_mono_ms;
                kpdpwr_down_since_ms = None;
                if !kpdpwr_long_fired && !vol_down_active && !vol_up_active {
                    let act = if ui_state.locked {
                        crate::ui::shell::UiAction::UnlockDevice
                    } else {
                        crate::ui::shell::UiAction::LockDevice
                    };
                    crate::ui::shell::execute_ui_action(&mut ui_state, act, false, &mut noop_reprobe);
                }
                kpdpwr_long_fired = false;
            }

            if vol_down_active && !vol_up_active {
                if !prev_resin_pressed {
                    prev_resin_pressed = true;
                    resin_next_repeat_ms = loop_mono_ms.saturating_add(420);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(-10),
                        false,
                        &mut noop_reprobe,
                    );
                } else if loop_mono_ms >= resin_next_repeat_ms {
                    resin_next_repeat_ms = loop_mono_ms.saturating_add(220);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(-10),
                        false,
                        &mut noop_reprobe,
                    );
                }
            } else if !vol_down_active {
                prev_resin_pressed = false;
            }

            if vol_up_active && !vol_down_active {
                if !prev_vol_up_pressed {
                    prev_vol_up_pressed = true;
                    vol_up_next_repeat_ms = loop_mono_ms.saturating_add(420);
                    if ui_state.settings.silent_mode() {
                        crate::ui::shell::execute_ui_action(
                            &mut ui_state,
                            crate::ui::shell::UiAction::SetSoundMode(
                                crate::ui::settings_store::SoundMode::Sound,
                            ),
                            false,
                            &mut noop_reprobe,
                        );
                    }
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(10),
                        false,
                        &mut noop_reprobe,
                    );
                } else if loop_mono_ms >= vol_up_next_repeat_ms {
                    vol_up_next_repeat_ms = loop_mono_ms.saturating_add(220);
                    crate::ui::shell::execute_ui_action(
                        &mut ui_state,
                        crate::ui::shell::UiAction::StepVolume(10),
                        false,
                        &mut noop_reprobe,
                    );
                }
            } else if !vol_up_active {
                prev_vol_up_pressed = false;
            }
        }

        let keys = (
            if buttons_armed && pmic.kpdpwr_pressed { 0 } else { tlmm_keys.0 },
            if vol_down_active { 0 } else { 1 },
            if vol_up_active { 0 } else { 1 },
        );
        // Hardware safety chord: (Assistant K58 + Vol-) OR all 3 PMIC buttons (Power + Vol- + Vol+)
        // held >= 2500 ms -> flush IndFS & enter fastboot. Never trigger on two floating/idle pins.
        let shot_chord_held = buttons_armed && match ui_state.screenshots.shortcut {
            crate::ui::screenshot::ScreenshotShortcut::VolDownAndVolUp => {
                vol_down_active && vol_up_active && !pmic.kpdpwr_pressed && tlmm_keys.0 != 0
            }
            crate::ui::screenshot::ScreenshotShortcut::AssistantAndVolUp => {
                tlmm_keys.0 == 0 && vol_up_active && !vol_down_active && !pmic.kpdpwr_pressed
            }
            crate::ui::screenshot::ScreenshotShortcut::QuickPanelOnly => false,
        };
        if shot_chord_held && !prev_shot_chord_pressed {
            prev_shot_chord_pressed = true;
            let mut noop_reprobe = || {};
            crate::ui::shell::execute_ui_action(
                &mut ui_state,
                crate::ui::shell::UiAction::CaptureScreenshotNow,
                false,
                &mut noop_reprobe,
            );
        } else if !shot_chord_held {
            prev_shot_chord_pressed = false;
        }
        let fastboot_chord_held = buttons_armed
            && ((tlmm_keys.0 == 0 && pmic.resin_pressed)
                || (pmic.kpdpwr_pressed && pmic.resin_pressed && pmic.vol_up_pressed));
        if fastboot_chord_held {
            if let Some(t0) = fastboot_chord_since_ms {
                if loop_mono_ms.saturating_sub(t0) >= 2_500 {
                    if crate::fs::is_persistent_active() {
                        let _ = crate::fs::flush_if_persistent(&mut ui_state, true);
                    }
                    super::super::hanoip::psci_reboot_bootloader();
                }
            } else {
                fastboot_chord_since_ms = Some(loop_mono_ms);
            }
        } else {
            fastboot_chord_since_ms = None;
        }
        let tp_snap = super::super::ilitek_tddi::get_report();
        let tp_sig = (
            tp_snap.irq_touch_pkts,
            tp_snap.poll_touch_pkts,
            tp_snap.int9_touch_edges.wrapping_add(tp_snap.ack_rx_count),
        );
        let ts_loop = crate::time::snapshot_now();
        let minute_bucket = if ts_loop.source.is_valid_wall_clock() {
            ts_loop.utc_epoch_sec.div_euclid(60)
        } else {
            (current_second / 60) as i64
        };
        let second_changed = current_second != last_second;
        let minute_changed = minute_bucket != last_minute_bucket;
        let diag_changed = keys != last_keys || tp_sig != last_tp_sig;
        let shell_time_tick = minute_changed
            || (second_changed
                && matches!(
                    ui_state.screen,
                    crate::ui::ShellScreen::ClockApp | crate::ui::ShellScreen::LockScreen
                ))
            || (second_changed
                && ui_state.screen == crate::ui::ShellScreen::HardwareDiagnostics
                && diag_changed);

        if refresh_wireless_snap {
            let t_snap = read_cntpct_safe();
            snap = collect_system_snapshot(current_second as u32, timer_live);
            cached_snap = Some(snap);
            last_snap_ms = loop_mono_ms;
            last_snap_sec = current_second;
            let snap_us = super::super::ramoops::ticks_to_us(
                read_cntpct_safe().wrapping_sub(t_snap),
                timer_freq,
            );
            if snap_us > iter_max_block_us {
                iter_max_block_us = snap_us;
                iter_max_block_tag = super::super::ramoops::BLOCK_TAG_SNAPSHOT;
            }
        }

        let sb_now = crate::ui::shell::derive_status_bar_data(&ui_state, &snap);
        let status_sig = (
            snap.battery.soc_pct,
            sb_now.charging,
            sb_now.wifi_on || sb_now.wifi_connected,
            sb_now.bt_on || sb_now.bt_connected,
            sb_now.sim_present,
            sb_now.signal_bars > 0,
            ui_state.location.enabled,
            snap.modem_signal_dbm,
        );
        if status_sig != last_status_sig {
            last_status_sig = status_sig;
            if ui_state.screen == crate::ui::ShellScreen::PhoneApp
                || (ui_state.screen == crate::ui::ShellScreen::Settings
                    && matches!(
                        ui_state.settings_category,
                        crate::ui::settings_store::SettingsCategory::Battery
                            | crate::ui::settings_store::SettingsCategory::Network
                            | crate::ui::settings_store::SettingsCategory::Bluetooth
                    ))
            {
                ui_state.full_dirty = true;
            } else {
                ui_state.mark_region_dirty(crate::ui::shell::DirtyRect::STATUS_BAR);
            }
        }

        // Throttle pure non-touch animation frames to active target refresh rate (`8 ms` @ 120 Hz,
        // `11 ms` @ 90 Hz, `16 ms` @ 60 Hz) so springs remain silky without starving input.
        let active_frame_interval_ms = ui_state
            .settings
            .refresh_rate()
            .frame_interval_ms(snap.display_hw_hz);
        let throttle_motion_tick = !first_frame
            && !ui_state.full_dirty
            && ui_state.dirty_rect.is_none()
            && !touch_event_this_tick
            && (ui_state.motion.is_animating(loop_mono_ms) || ui_state.scroll_vel_y_q8 != 0)
            && loop_mono_ms.saturating_sub(last_motion_render_ms) < active_frame_interval_ms;

        let refresh = if throttle_motion_tick {
            crate::ui::ShellRefreshKind::None
        } else {
            crate::ui::shell::evaluate_shell_refresh(
                &mut ui_state,
                first_frame,
                timer_live != last_timer_live,
                shell_time_tick,
                diag_changed,
            )
        };

        let frame_t0_cnt = read_cntpct_safe();
        let eff_hw_hz = if snap.display_hw_hz != 0 {
            snap.display_hw_hz as u32
        } else {
            ui_state
                .settings
                .refresh_rate()
                .effective_hz(snap.display_hw_hz) as u32
        };
        let was_first_frame_iter = first_frame;
        match refresh {
            crate::ui::ShellRefreshKind::FullFrame => {
                let was_first_frame = first_frame;
                first_frame = false;
                last_motion_render_ms = loop_mono_ms;
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_timer_live = timer_live;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                let mut vsync_us = 0u32;
                let mut vsync_ok = false;
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` points to Cached Normal-WB RAM mapped for full panel.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    let t_rend0 = read_cntpct_safe();
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    let rend_us = super::super::ramoops::ticks_to_us(
                        read_cntpct_safe().wrapping_sub(t_rend0),
                        timer_freq,
                    );
                    if !was_first_frame && rend_us > iter_max_block_us {
                        iter_max_block_us = rend_us;
                        iter_max_block_tag = super::super::ramoops::BLOCK_TAG_UI_RENDER;
                    }
                    if was_first_frame {
                        super::super::ramoops::PROC_COUNTERS
                            .record_boot_milestone(6, since_entry_ms(entry_cntpct, timer_freq));
                    }
                    let t_flush0 = read_cntpct_safe();
                    unsafe {
                        // SAFETY: `s_ptr` holds finished shadow frame; `active_scanout_fb` is mapped scanout FB.
                        (vsync_us, vsync_ok) = flush_shadow_rect_to_vram(
                            s_ptr,
                            active_scanout_fb,
                            0,
                            0,
                            HANOIP_PANEL_WIDTH,
                            HANOIP_PANEL_HEIGHT,
                            true,
                        );
                    }
                    let flush_total_us = super::super::ramoops::ticks_to_us(
                        read_cntpct_safe().wrapping_sub(t_flush0),
                        timer_freq,
                    );
                    if !was_first_frame {
                        if vsync_us > iter_max_block_us {
                            iter_max_block_us = vsync_us;
                            iter_max_block_tag = super::super::ramoops::BLOCK_TAG_VBLANK_WAIT;
                        }
                        let copy_us = flush_total_us.saturating_sub(vsync_us);
                        if copy_us > iter_max_block_us {
                            iter_max_block_us = copy_us;
                            iter_max_block_tag = super::super::ramoops::BLOCK_TAG_SHADOW_FLUSH;
                        }
                    }
                } else {
                    pet_watchdog();
                    let mut painter = HardwareScreenPainter::new(active_scanout_fb);
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    if was_first_frame {
                        super::super::ramoops::PROC_COUNTERS
                            .record_boot_milestone(6, since_entry_ms(entry_cntpct, timer_freq));
                    }
                }
                let commit_cnt = read_cntpct_safe();
                if was_first_frame {
                    super::super::ramoops::PROC_COUNTERS
                        .record_boot_milestone(8, since_entry_ms(entry_cntpct, timer_freq));
                }
                publish_touch_rates(rate_tracker.on_frame_committed(commit_cnt, timer_freq));
                if last_commit_cnt != 0 {
                    let delta_us = super::super::ramoops::ticks_to_us(
                        commit_cnt.wrapping_sub(last_commit_cnt),
                        timer_freq,
                    );
                    super::super::ramoops::PROC_COUNTERS.record_pacing_sample(delta_us, eff_hw_hz);
                }
                last_commit_cnt = commit_cnt;
                if let Some(t_touch) = pending_touch_sample_cnt.take() {
                    let in_to_rend_us = super::super::ramoops::ticks_to_us(
                        commit_cnt.wrapping_sub(t_touch),
                        timer_freq,
                    );
                    super::super::ramoops::PROC_COUNTERS.record_touch_render_latency(in_to_rend_us);
                }
                let frame_us = if timer_live && timer_freq > 0 {
                    (commit_cnt.wrapping_sub(frame_t0_cnt).saturating_mul(1_000_000) / timer_freq) as u32
                } else {
                    0
                };
                super::super::ramoops::PROC_COUNTERS.record_frame(true, 100, frame_us, vsync_us, vsync_ok);
            }
            crate::ui::ShellRefreshKind::Region(r) => {
                last_motion_render_ms = loop_mono_ms;
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                let mut vsync_us = 0u32;
                let mut vsync_ok = true;
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` holds full previous shadow frame; only dirty rect `r` is repainted.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    let t_rend0 = read_cntpct_safe();
                    if r == crate::ui::shell::DirtyRect::STATUS_BAR && vp.zoom_percent <= 100 {
                        crate::ui::shell::render_status_only(&mut painter, &ui_state, &snap);
                    } else {
                        if vp.zoom_percent <= 100 {
                            painter.set_clip(Some((r.x, r.y, r.w, r.h)));
                        } else {
                            painter.set_clip(None);
                        }
                        crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    }
                    let rend_us = super::super::ramoops::ticks_to_us(
                        read_cntpct_safe().wrapping_sub(t_rend0),
                        timer_freq,
                    );
                    if rend_us > iter_max_block_us {
                        iter_max_block_us = rend_us;
                        iter_max_block_tag = super::super::ramoops::BLOCK_TAG_UI_RENDER;
                    }
                    let t_flush0 = read_cntpct_safe();
                    unsafe {
                        // SAFETY: Flushes bounded rect `r` from shadow RAM to live scanout FB.
                        (vsync_us, vsync_ok) = flush_shadow_rect_to_vram(
                            s_ptr,
                            active_scanout_fb,
                            r.x,
                            r.y,
                            r.w,
                            r.h,
                            false,
                        );
                    }
                    let flush_total_us = super::super::ramoops::ticks_to_us(
                        read_cntpct_safe().wrapping_sub(t_flush0),
                        timer_freq,
                    );
                    if vsync_us > iter_max_block_us {
                        iter_max_block_us = vsync_us;
                        iter_max_block_tag = super::super::ramoops::BLOCK_TAG_VBLANK_WAIT;
                    }
                    let copy_us = flush_total_us.saturating_sub(vsync_us);
                    if copy_us > iter_max_block_us {
                        iter_max_block_us = copy_us;
                        iter_max_block_tag = super::super::ramoops::BLOCK_TAG_SHADOW_FLUSH;
                    }
                } else {
                    pet_watchdog();
                    let mut painter = HardwareScreenPainter::new(active_scanout_fb);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    if r == crate::ui::shell::DirtyRect::STATUS_BAR && vp.zoom_percent <= 100 {
                        crate::ui::shell::render_status_only(&mut painter, &ui_state, &snap);
                    } else {
                        if vp.zoom_percent <= 100 {
                            painter.set_clip(Some((r.x, r.y, r.w, r.h)));
                        } else {
                            painter.set_clip(None);
                        }
                        crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    }
                }
                let commit_cnt = read_cntpct_safe();
                publish_touch_rates(rate_tracker.on_frame_committed(commit_cnt, timer_freq));
                if last_commit_cnt != 0 {
                    let delta_us = super::super::ramoops::ticks_to_us(
                        commit_cnt.wrapping_sub(last_commit_cnt),
                        timer_freq,
                    );
                    super::super::ramoops::PROC_COUNTERS.record_pacing_sample(delta_us, eff_hw_hz);
                }
                last_commit_cnt = commit_cnt;
                if let Some(t_touch) = pending_touch_sample_cnt.take() {
                    let in_to_rend_us = super::super::ramoops::ticks_to_us(
                        commit_cnt.wrapping_sub(t_touch),
                        timer_freq,
                    );
                    super::super::ramoops::PROC_COUNTERS.record_touch_render_latency(in_to_rend_us);
                }
                let area = r.w.saturating_mul(r.h);
                let total = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;
                let dirty_pct = ((area.saturating_mul(100) + total / 2) / total).clamp(1, 100) as u32;
                let frame_us = if timer_live && timer_freq > 0 {
                    (commit_cnt.wrapping_sub(frame_t0_cnt).saturating_mul(1_000_000) / timer_freq) as u32
                } else {
                    0
                };
                super::super::ramoops::PROC_COUNTERS.record_frame(false, dirty_pct, frame_us, vsync_us, vsync_ok);
            }
            crate::ui::ShellRefreshKind::None => {}
        }

        loop_actions::process_pending_screenshot_capture(
            &mut ui_state,
            loop_mono_ms,
            shadow_fb_ptr,
            active_scanout_fb,
        );

        let _ = sample_touch_ring(&mut touch_ring, &mut rate_tracker, timer_freq, &mut max_spi_us);
        let loop_us = super::super::ramoops::ticks_to_us(
            read_cntpct_safe().wrapping_sub(iter_t0_cnt),
            timer_freq,
        );
        if !was_first_frame_iter {
            super::super::ramoops::PROC_COUNTERS.record_loop_sample(
                loop_us,
                iter_max_block_tag,
                iter_max_block_us,
            );
        }

        if hw_initialized && !first_frame && !m5_el0_boot_ran && loop_iter >= 12 {
            m5_el0_boot_ran = true;
            pet_watchdog();
            let gic_live = super::super::ramoops::PROC_COUNTERS
                .m5_gicv3_live_ok
                .load(core::sync::atomic::Ordering::Relaxed);
            if gic_live {
                super::super::ramoops::PROC_COUNTERS
                    .m9_el0_stage
                    .store(1, core::sync::atomic::Ordering::Relaxed);
                super::super::ramoops::record_line(
                    "M5-EL0",
                    "launching autonomous M4 EL0 runtime on Core 0 + GICv3",
                );
                crate::userspace::launch_autonomous_runtime();
                last_m5_coexist_ms = loop_mono_ms;
                super::super::ramoops::PROC_COUNTERS
                    .m9_el0_stage
                    .store(2, core::sync::atomic::Ordering::Relaxed);
                super::super::ramoops::record_line(
                    "M5-EL0",
                    "autonomous M4 EL0 + Stage 162/163 verified; coexisting with display/touch",
                );
            } else {
                super::super::ramoops::PROC_COUNTERS
                    .m9_el0_stage
                    .store(3, core::sync::atomic::Ordering::Relaxed);
                super::super::ramoops::record_line(
                    "M5-EL0",
                    "BLOCKED: Core-0 GICv3 timer IRQs inactive; skipping preemptive EL0 spin",
                );
            }
            pet_watchdog();
        } else if m5_el0_boot_ran
            && super::super::ramoops::PROC_COUNTERS
                .m5_el0_boot_verified
                .load(core::sync::atomic::Ordering::Relaxed)
            && !ui_state.pointer_down
            && touch_ring.is_empty()
            && !ui_state.motion.is_animating(loop_mono_ms)
            && loop_mono_ms.saturating_sub(last_m5_coexist_ms) >= 2_000
        {
            last_m5_coexist_ms = loop_mono_ms;
            let _ = crate::userspace::run_m5_coexist_el0_cycle();
            pet_watchdog();
        }

        let pace_wait_us = if !touch_ring.is_empty() || ui_state.full_dirty || ui_state.dirty_rect.is_some() {
            0
        } else if ui_state.pointer_down {
            500
        } else if ui_state.motion.is_animating(loop_mono_ms) || ui_state.scroll_vel_y_q8 != 0 {
            if active_frame_interval_ms <= 11 { 500 } else { 1_500 }
        } else {
            4_000
        };
        wait_slice_polling_touch(
            pace_wait_us,
            timer_freq,
            &mut touch_ring,
            &mut rate_tracker,
            &mut max_spi_us,
        );
    }
}

#[cfg(test)]
mod event_loop_tests {
    use super::*;

    #[test]
    fn touch_ingest_ring_preserves_down_up_and_coalesces_moves_under_backpressure() {
        let mut ring = TouchIngestRing::new();
        ring.push(
            KernelTouchPoint { id: 1, x: 100, y: 200, pressure: 32, action: KernelTouchAction::Down },
            true,
            10,
        );
        for i in 0..80u32 {
            ring.push(
                KernelTouchPoint { id: 1, x: 100 + i, y: 200 + i, pressure: 32, action: KernelTouchAction::Move },
                true,
                20 + i as u64,
            );
        }
        ring.push(
            KernelTouchPoint { id: 1, x: 500, y: 600, pressure: 0, action: KernelTouchAction::Up },
            true,
            200,
        );
        assert_eq!(ring.len(), TOUCH_RING_CAP);
        assert!(ring.coalesced > 0 || ring.drops > 0);
        let first = ring.pop().expect("Down preserved");
        assert_eq!(first.ev.action, KernelTouchAction::Down);
        let mut saw_up = false;
        while let Some(s) = ring.pop() {
            if s.ev.action == KernelTouchAction::Up {
                saw_up = true;
            }
        }
        assert!(saw_up, "Up transition must survive overflow backpressure");
    }

    #[test]
    fn touch_rate_tracker_separates_controller_report_and_ui_consume_rates() {
        let mut rates = TouchRateTracker::new(0, 19_200_000);
        // Interleave chronologically: 100 controller reports (~100 Hz) while UI consumes 40 (~40 Hz)
        for i in 1..=99u64 {
            let t = i * 192_000;
            let _ = rates.record_hw_report(t, true, 19_200_000);
            if i % 5 < 2 {
                let _ = rates.record_ui_consume(t, 19_200_000);
            }
        }
        let _ = rates.record_hw_report(19_200_000, true, 19_200_000);
        let (_, rep_hz, ui_hz, fps) = rates
            .last_rates
            .expect("1s window populated");
        assert!(rep_hz >= 95, "expected ~100 Hz report rate, got {}", rep_hz);
        assert!((35..=45).contains(&ui_hz), "expected ~40 Hz UI rate, got {}", ui_hz);
        assert_eq!(fps, 0);
    }

    #[test]
    fn calibrate_hanoip_touch_point_covers_full_native_panel_bounds() {
        let mk = |x, y| KernelTouchPoint {
            id: 0,
            x,
            y,
            pressure: 32,
            action: KernelTouchAction::Down,
        };
        let top_left = calibrate_hanoip_touch_point(mk(0, 0));
        assert_eq!((top_left.x, top_left.y), (0, 0));

        let mid = calibrate_hanoip_touch_point(mk(540, 1230));
        assert_eq!((mid.x, mid.y), (540, 1230));

        let bottom_right = calibrate_hanoip_touch_point(mk(1079, 2459));
        assert_eq!((bottom_right.x, bottom_right.y), (1079, 2459));

        let overflow = calibrate_hanoip_touch_point(mk(2000, 3000));
        assert_eq!((overflow.x, overflow.y), (1079, 2459));
    }
}

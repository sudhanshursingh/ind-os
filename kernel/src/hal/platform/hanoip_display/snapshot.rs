//! Hardware/emulator `SystemSnapshot` collection and shared UX-01 harness dispatcher.

use super::*;

#[cfg(not(test))]
fn resolution_flags_mask(r: &crate::mm::dtb::DmaAddressResolution) -> u8 {
    crate::ui::shell::pack_dma_flags(
        r.aligned_1k,
        r.in_ram_bank,
        r.in_reserved,
        r.in_kernel_ttbr1_map,
        r.in_frame_allocator,
        r.unsafe_to_dereference,
        r.reserved.no_map,
        r.reserved.from_memreserve,
    )
}

#[cfg(not(test))]
pub fn collect_system_snapshot(uptime_sec: u32, timer_live: bool) -> crate::ui::SystemSnapshot {
    let tp = super::super::ilitek_tddi::get_report();
    let probes = super::super::hanoip_probes::hanoip_probes_report();
    let ws = super::super::hanoip_wireless::wireless_snapshot();
    let ufs_rep = telemetry_ufs_u0();
    let mut ufs_ram_banks = [(0u64, 0u64); 16];
    let n_banks = (ufs_rep.dtb_ram_bank_count as usize).min(16);
    for i in 0..n_banks {
        ufs_ram_banks[i] = (ufs_rep.dtb_ram_banks[i].base, ufs_rep.dtb_ram_banks[i].size);
    }
    let (disp_ok, dsi_mode) = telemetry_display_panel();
    let (backlight_mode_label, backlight_hw_label) = telemetry_backlight();
    let (irq_ticks, gic_live) = telemetry_irq_ticks_and_gic();
    let (k58_tlmm, _vol_down_tlmm, _vol_up_tlmm) = unsafe { get_key_levels() };
    let pmic = super::super::hanoip_pmic::report();
    let k58 = if pmic.kpdpwr_pressed { 0 } else { k58_tlmm };
    let vol_down = if pmic.resin_pressed { 0 } else { 1 };
    let vol_up = if pmic.vol_up_pressed { 0 } else { 1 };
    let (cap_irq, cap_poll, _k58_cnt, _) = unsafe { get_event_source_counts() };
    let low_samples = super::super::ilitek_tddi::count_int9_low_samples(&tp.int9_samples);
    let ts = crate::time::snapshot_now();

    crate::ui::SystemSnapshot {
        build_hash: option_env!("INDK_GIT_HASH").unwrap_or("29E34AD4"),
        fw_sha_short: "3C73387B",
        uptime_sec,
        timer_live,
        cntfrq_hz: telemetry_cntfrq_hz(),
        total_ram_mb: telemetry_total_ram_mb(),
        irq_ticks,
        gic_live,
        display_verified: disp_ok,
        dsi_mode,
        display_hw_hz: super::super::display_panel::display_panel_report().detected_hw_hz,
        display_vsync_us: super::super::display_panel::display_panel_report().measured_vsync_us,
        display_v_total: super::super::display_panel::display_panel_report().panel_v_total,
        display_dfps_capable: super::super::display_panel::display_panel_report().dfps_capable,
        ufs_probed_ok: telemetry_ufs_ready(),
        ufs_data_live: ufs_rep.status == super::super::ufs_hanoip::UfsProbeStatus::ReadOnlyVerified,
        ufs_ro_guard: !ufs_rep.persistent_rw_active,
        ufs_rw_persistent: ufs_rep.persistent_rw_active,
        ufs_ownership_label: ufs_rep.ownership_verdict.as_short_label(),
        ufs_persist_lun: ufs_rep.persistent_lun,
        ufs_persist_start_lba: ufs_rep.persistent_part_start_lba,
        ufs_persist_blocks: ufs_rep.persistent_part_blocks,
        ufs_persist_part_name: ufs_rep.persistent_part_name,
        ufs_persist_part_name_len: ufs_rep.persistent_part_name_len,
        ufs_persist_writes: ufs_rep.persistent_writes_issued,
        ufs_persist_syncs: ufs_rep.persistent_syncs_issued,
        ufs_blocked_writes: ufs_rep.blocked_write_attempts,
        ufs_persist_boot_count: crate::fs::persist::persisted_boot_count(),
        ufs_persist_note: ufs_rep.persistent_stage_note,
        persist_mounted: crate::fs::persist::is_persistent_active(),
        persist_restored_existing: crate::fs::persist::persistent_restored_existing(),
        touch_ap_ready: tp.ap_ready,
        touch_stage: super::super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        touch_note: tp.note,
        variant_ice_exit: tp.variant_with_ice_exit,
        crc_bypassed: tp.crc_bypassed,
        chip_pid: tp.chip_pid,
        core_ver: tp.core_ver,
        proto_ver: tp.proto_ver,
        fw_ver: tp.fw_ver,
        sclk_khz: tp.cfg_sclk_khz,
        measured_kbps: tp.measured_kbps,
        bytes_uploaded: tp.bytes_uploaded,
        blocks_uploaded: tp.blocks_uploaded,
        irq_pkts: tp.irq_touch_pkts,
        poll_pkts: tp.poll_touch_pkts,
        pkt_ok: tp.pkt_ok_count,
        pkt_err: tp.pkt_err_count,
        ack_rx_count: tp.ack_rx_count,
        last_ack_sum: tp.last_ack_calc_sum,
        int9_edges: tp.int9_touch_edges,
        int9_low_samples: low_samples,
        gpio9_raw: tp.ap_gpio9_raw,
        k58: k58 as u8,
        vol_down: vol_down as u8,
        vol_up: vol_up as u8,
        last_touch_x: tp.last_x,
        last_touch_y: tp.last_y,
        last_touch_down: tp.touch_down,
        cap_irq_events: cap_irq,
        cap_poll_events: cap_poll,
        sim_events: 0,
        rx_f3: tp.rx_f3_busy,
        rx_24: tp.rx_24,
        rx_22: tp.rx_22,
        rx_21: tp.rx_21,
        spmi_probed_ok: probes.spmi.status.is_ready(),
        spmi_status_label: probes.spmi.status.as_label(),
        spmi_arb_ver: probes.spmi.arb_version_raw,
        tsens_probed_ok: probes.tsens.status.is_ready(),
        tsens_status_label: probes.tsens.status.as_label(),
        tsens0_deci_c: super::super::hanoip_pmic::report().tsens0_deci_c.or(probes.tsens.tsens0.temp_deci_c),
        usb_dwc3_probed_ok: {
            let u = crate::drivers::usb_dwc3::report();
            if u.last_error == "DEFERRED: USB DWC3 ISOLATED" {
                false
            } else {
                probes.usb_dwc3.status.is_ready() || u.initialized
            }
        },
        usb_dwc3_status_label: {
            let u = crate::drivers::usb_dwc3::report();
            if u.configured {
                "USB CDC-ACM CONNECTED"
            } else if u.initialized {
                "USB DWC3 DEVICE ARMED"
            } else if u.last_error == "DEFERRED: USB DWC3 ISOLATED" {
                "USB DWC3 DEFERRED"
            } else {
                probes.usb_dwc3.status.as_label()
            }
        },
        usb_dwc3_id: {
            let u = crate::drivers::usb_dwc3::report();
            if u.gsnpsid != 0 { u.gsnpsid } else { probes.usb_dwc3.gsnpsid_raw }
        },
        usb_diag_tuple: {
            let u = crate::drivers::usb_dwc3::report();
            (u.dsts_raw, u.dctl_raw, u.qcfg_raw, u.hspy_raw)
        },
        usb_evt_irq_cnts: {
            let u = crate::drivers::usb_dwc3::report();
            (u.event_count, u.irq_count)
        },
        wall_epoch_sec: ts.utc_epoch_sec,
        wall_subsec_ms: ts.subsec_ms,
        wall_source: ts.source,
        monotonic_ms: ts.monotonic_ms,
        pm6150_rtc_status: ts.pm6150_rtc_status,
        backlight_mode_label,
        backlight_hw_label,
        ufs_handoff_label: ufs_rep.handoff_state.as_label(),
        ufs_dtbo_merged: ufs_rep.dt_runtime_dtbo_merged,
        ufs_gdsc_reg: ufs_rep.gdsc_reg,
        ufs_clk_mask: ufs_rep.ufs_clk_mask,
        ufs_tlmm_rst: ufs_rep.tlmm_reset_io,
        ufs_hce: ufs_rep.reg_hce,
        ufs_hcs: ufs_rep.reg_hcs,
        ufs_ver: ufs_rep.reg_ver,
        ufs_cap: ufs_rep.reg_cap,
        ufs_utrlba: ufs_rep.reg_utrlba,
        ufs_utrlrsr: ufs_rep.reg_utrlrsr,
        ufs_tlmm_rst_ctl: ufs_rep.tlmm_reset_ctl,
        ufs_utrlbau: ufs_rep.reg_utrlbau,
        ufs_utrldbr: ufs_rep.reg_utrldbr,
        ufs_utrlcnr_supported: ufs_rep.utrlcnr_supported,
        ufs_utrlcnr: ufs_rep.reg_utrlcnr,
        ufs_utmrlba: ufs_rep.reg_utmrlba,
        ufs_utmrlbau: ufs_rep.reg_utmrlbau,
        ufs_utmrlrsr: ufs_rep.reg_utmrlrsr,
        ufs_utmrldbr: ufs_rep.reg_utmrldbr,
        ufs_is: ufs_rep.reg_is,
        ufs_ie: ufs_rep.reg_ie,
        ufs_uecpa: ufs_rep.reg_uecpa,
        ufs_uecdl: ufs_rep.reg_uecdl,
        ufs_uecn: ufs_rep.reg_uecn,
        ufs_uect: ufs_rep.reg_uect,
        ufs_uecdme: ufs_rep.reg_uecdme,
        ufs_hcpid: ufs_rep.reg_hcpid,
        ufs_hcmid: ufs_rep.reg_hcmid,
        ufs_dt_iommus: ufs_rep.dt_iommus_present,
        ufs_queue_label: ufs_rep.queue_ownership.as_label(),
        ufs_utrl_class_label: ufs_rep.utrl_resolution.class.label(),
        ufs_utrl_flags_mask: resolution_flags_mask(&ufs_rep.utrl_resolution),
        ufs_utrl_ram_base: ufs_rep.utrl_resolution.ram_bank.base,
        ufs_utrl_ram_size: ufs_rep.utrl_resolution.ram_bank.size,
        ufs_utrl_rsv_base: ufs_rep.utrl_resolution.reserved.base,
        ufs_utrl_rsv_size: ufs_rep.utrl_resolution.reserved.size,
        ufs_utrl_rsv_label: ufs_rep.utrl_resolution.reserved.label,
        ufs_utrl_rsv_label_len: ufs_rep.utrl_resolution.reserved.label_len,
        ufs_utrl_prev_base: ufs_rep.utrl_resolution.prev_reserved.base,
        ufs_utrl_prev_size: ufs_rep.utrl_resolution.prev_reserved.size,
        ufs_utrl_prev_label: ufs_rep.utrl_resolution.prev_reserved.label,
        ufs_utrl_prev_label_len: ufs_rep.utrl_resolution.prev_reserved.label_len,
        ufs_utrl_next_base: ufs_rep.utrl_resolution.next_reserved.base,
        ufs_utrl_next_size: ufs_rep.utrl_resolution.next_reserved.size,
        ufs_utrl_next_label: ufs_rep.utrl_resolution.next_reserved.label,
        ufs_utrl_next_label_len: ufs_rep.utrl_resolution.next_reserved.label_len,
        ufs_utmrl_class_label: ufs_rep.utmrl_resolution.class.label(),
        ufs_utmrl_flags_mask: resolution_flags_mask(&ufs_rep.utmrl_resolution),
        ufs_utmrl_ram_base: ufs_rep.utmrl_resolution.ram_bank.base,
        ufs_utmrl_ram_size: ufs_rep.utmrl_resolution.ram_bank.size,
        ufs_utmrl_rsv_base: ufs_rep.utmrl_resolution.reserved.base,
        ufs_utmrl_rsv_size: ufs_rep.utmrl_resolution.reserved.size,
        ufs_utmrl_rsv_label: ufs_rep.utmrl_resolution.reserved.label,
        ufs_utmrl_rsv_label_len: ufs_rep.utmrl_resolution.reserved.label_len,
        ufs_alloc_base: ufs_rep.alloc_window_base,
        ufs_alloc_size: ufs_rep.alloc_window_size,
        ufs_safe_ceiling: ufs_rep.safe_ceiling,
        ufs_dtb_addr: ufs_rep.dtb_addr,
        ufs_dtb_size: ufs_rep.dtb_size,
        ufs_ram_bank_count: ufs_rep.dtb_ram_bank_count,
        ufs_reserved_count: ufs_rep.dtb_reserved_count,
        ufs_memreserve_count: ufs_rep.dtb_memreserve_count,
        ufs_ram_banks,
        wifi_dtb_present: probes.wifi.icnss_dtb,
        wifi_driver_ready: probes.wifi.status.is_ready(),
        wifi_hw_initializing: ws.wifi_initializing,
        wifi_icnss_base: probes.wifi.icnss_base,
        wifi_mac_valid: probes.wifi.mac_found,
        wifi_mac: probes.wifi.mac_addr,
        wifi_status_label: probes.wifi.status_label(),
        wifi_stage_detail: ws.wifi_detail_label,
        wifi_power_on: ws.wifi_power_rails_on,
        wifi_ipv4: ws.wifi_ipv4,
        wifi_dhcp_bound: ws.wifi_dhcp_bound,
        bt_dtb_present: probes.bt.wcn3990_dtb && probes.bt.hsuart_dtb,
        bt_driver_ready: probes.bt.status.is_ready(),
        bt_hw_initializing: ws.bt_initializing,
        bt_hsuart_base: probes.bt.hsuart_base,
        bt_mac_valid: probes.bt.mac_found,
        bt_mac: probes.bt.mac_addr,
        bt_status_label: probes.bt.status_label(),
        bt_stage_detail: ws.bt_detail_label,
        bt_power_on: ws.bt_power_rails_on,
        bt_fw_loaded: ws.bt_fw_bytes > 0,
        bt_connected: matches!(ws.bt_stage, crate::drivers::wcn3990_bt::BtHwStage::Connected),
        bt_edl_soc_id: ws.bt_edl_soc_id,
        bt_hci_version: ws.bt_hci_version,
        wireless_power_summary: if ws.executed_on_target {
            ws.rpmh_diag_label
        } else {
            "UNPROBED (HOST)"
        },
        rpmh_diag_tuple: ws.rpmh_diag_tuple,
        bt_diag_tuple: ws.bt_diag_tuple,
        pil_diag_tuple: ws.pil_diag_tuple,
        pil_meta_diag: ws.pil_meta_diag,
        pil_gcc_diag: ws.pil_gcc_diag,
        pil_ipc_diag: ws.pil_ipc_diag,
        w_ipc_diag_tuple: ws.w_ipc_diag_tuple,
        audio_dtb_present: probes.audio.lpass_dtb,
        audio_driver_ready: probes.audio.status.is_ready(),
        audio_status_label: probes.audio.audio_label(),
        audio_hw_path: {
            let asnap = crate::services::audio::snapshot();
            if asnap.hw_path != crate::ui::audio_service::AudioHardwarePath::Unavailable {
                asnap.hw_path
            } else if super::super::audio_hanoip::status().aw882xx_chip_id.is_some()
                || super::super::audio_hanoip::status().fsa4480_dev_id.is_some()
            {
                crate::ui::audio_service::AudioHardwarePath::CodecProbedAdspPending
            } else {
                crate::ui::audio_service::AudioHardwarePath::Unavailable
            }
        },
        audio_playback_state: crate::services::audio::snapshot().playback_state,
        audio_frames_mixed: crate::services::audio::snapshot()
            .pcm_frames_mixed
            .min(u32::MAX as u64) as u32,
        audio_spectrum_bands: crate::hal::platform::audio_hanoip::pcm_spectrum_bands(),
        aw882xx_chip_id: super::super::audio_hanoip::status().aw882xx_chip_id,
        wired_headset_present: super::super::audio_hanoip::status().wired_headset_present,
        battery: crate::services::battery::snapshot(),
        location_hw: crate::services::location::hardware_status(),
        camera_hw: crate::services::camera::snapshot(),
        modem_voice_online: crate::services::telephony::snapshot().voice_qmi_online,
        modem_wms_online: crate::services::messaging::snapshot().wms_qmi_online,
        modem_sim_ready: crate::services::telephony::snapshot().sim_status == crate::services::telephony::SimSlotStatus::Present,
        modem_signal_dbm: crate::services::telephony::snapshot().signal_dbm,
        modem_status_label: crate::services::telephony::snapshot().reg_status.label(),
        modem_rat_label: crate::services::telephony::snapshot().rat_label,
        modem_imei: crate::services::telephony::snapshot().imei,
        modem_imei_len: crate::services::telephony::snapshot().imei_len,
        alarm_wake_cap: crate::services::alarm::report().wake_capability,
        pm6150_alarm_ctl_raw: crate::services::alarm::report().pm6150_alarm_en_ctl,
        haptics_dtb_present: probes.audio.vibrator_dtb,
        haptics_driver_ready: super::super::hanoip_pmic::report().vib_writable || probes.audio.vibrator_write_ready,
        haptics_status_label: if super::super::hanoip_pmic::report().initialized {
            super::super::hanoip_pmic::report().vib_last_status
        } else {
            probes.audio.haptics_label()
        },
        disp_active_fb: super::super::display_panel::mdss_scanout_geometry().active_scanout_fb as u32,
        disp_shadow_active: super::super::display_panel::mdss_scanout_geometry().shadow_fb_active,
        disp_vig0_addr: super::super::display_panel::mdss_scanout_geometry().vig0_addr,
        disp_vig0_out: super::super::display_panel::mdss_scanout_geometry().vig0_out_size,
        disp_vig1_out: super::super::display_panel::mdss_scanout_geometry().vig1_out_size,
        disp_dma0_addr: super::super::display_panel::mdss_scanout_geometry().dma0_addr,
        disp_dma0_out: super::super::display_panel::mdss_scanout_geometry().dma0_out_size,
        disp_dma1_out: super::super::display_panel::mdss_scanout_geometry().dma1_out_size,
        disp_lm0_out: super::super::display_panel::mdss_scanout_geometry().lm0_out_size,
        disp_lm1_out: super::super::display_panel::mdss_scanout_geometry().lm1_out_size,
        disp_stride_bytes: super::super::display_panel::mdss_scanout_geometry().active_stride_bytes,
        disp_src_format: super::super::display_panel::mdss_scanout_geometry().active_src_format,
        free_ram_kib: ((crate::mm::FRAME_ALLOCATOR.lock().free_frames() * crate::mm::PAGE_SIZE) / 1024)
            .min(u32::MAX as usize) as u32,
        m9_loop_hb: super::super::ramoops::PROC_COUNTERS
            .m9_loop_hb
            .load(core::sync::atomic::Ordering::Relaxed),
        m9_smp_online: crate::smp::hw_online_cpu_count().min(u8::MAX as usize) as u8,
        m9_smp_discovered: crate::smp::hw_discovered_cpu_count().min(u8::MAX as usize) as u8,
        m9_el0_stage: super::super::ramoops::PROC_COUNTERS
            .m9_el0_stage
            .load(core::sync::atomic::Ordering::Relaxed)
            .min(u8::MAX as u32) as u8,
        m9_tp_tag: tp.checkpoint.tag(),
        m9_irq240_on: super::super::geni_spi::is_touch_irq_registered(),
        m9_irq240_masked: super::super::geni_spi::is_tlmm_summary_irq_masked(),
        m9_irq240_cnt: super::super::geni_spi::get_touch_irq_latch_count(),
        m9_bus_recov: super::super::geni_spi::get_touch_bus_recovery_count(),
        m9_ux_pushes: super::super::ramoops::PROC_COUNTERS
            .m9_ux_pushes
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_last_frame_us: super::super::ramoops::PROC_COUNTERS
            .last_frame_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_max_frame_us: super::super::ramoops::PROC_COUNTERS
            .max_frame_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_hz: super::super::ramoops::PROC_COUNTERS
            .touch_rate_hz
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_irq_hz: super::super::ramoops::PROC_COUNTERS
            .touch_irq_per_sec
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_report_hz: super::super::ramoops::PROC_COUNTERS
            .touch_report_per_sec
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_ui_hz: super::super::ramoops::PROC_COUNTERS
            .touch_ui_consume_per_sec
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_spi_us: super::super::ramoops::PROC_COUNTERS
            .touch_last_spi_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_max_spi_us: super::super::ramoops::PROC_COUNTERS
            .touch_max_spi_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_q_depth: super::super::ramoops::PROC_COUNTERS
            .touch_queue_depth
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_q_max: super::super::ramoops::PROC_COUNTERS
            .touch_queue_max_depth
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_q_drops: super::super::ramoops::PROC_COUNTERS
            .touch_queue_drops
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_coalesced: super::super::ramoops::PROC_COUNTERS
            .touch_moves_coalesced
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_in_to_render_us: super::super::ramoops::PROC_COUNTERS
            .touch_input_to_render_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_max_in_to_render_us: super::super::ramoops::PROC_COUNTERS
            .touch_max_input_to_render_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_touch_cadence_us: super::super::ramoops::PROC_COUNTERS
            .touch_cadence_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_loop_last_us: super::super::ramoops::PROC_COUNTERS
            .loop_last_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_loop_max_us: super::super::ramoops::PROC_COUNTERS
            .loop_max_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_longest_block_us: super::super::ramoops::PROC_COUNTERS
            .longest_block_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_longest_block_tag: super::super::ramoops::PROC_COUNTERS
            .longest_block_tag
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_render_fps: super::super::ramoops::PROC_COUNTERS
            .disp_render_fps
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_missed_frames: super::super::ramoops::PROC_COUNTERS
            .disp_missed_frames
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_vsync_period_us: super::super::ramoops::PROC_COUNTERS
            .disp_measured_vsync_us
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_pacing_buckets: [
            super::super::ramoops::PROC_COUNTERS
                .disp_pacing_le8ms
                .load(core::sync::atomic::Ordering::Relaxed),
            super::super::ramoops::PROC_COUNTERS
                .disp_pacing_8_12ms
                .load(core::sync::atomic::Ordering::Relaxed),
            super::super::ramoops::PROC_COUNTERS
                .disp_pacing_12_20ms
                .load(core::sync::atomic::Ordering::Relaxed),
            super::super::ramoops::PROC_COUNTERS
                .disp_pacing_gt20ms
                .load(core::sync::atomic::Ordering::Relaxed),
        ],
        perf_panel_hw_hz: super::super::ramoops::PROC_COUNTERS
            .panel_hw_hz
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_target_hz: super::super::ramoops::PROC_COUNTERS
            .target_refresh_hz
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_dfps_switched: super::super::ramoops::PROC_COUNTERS
            .disp_dfps_switched
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_vsync_timeouts: super::super::ramoops::PROC_COUNTERS
            .vsync_timeouts
            .load(core::sync::atomic::Ordering::Relaxed),
        perf_double_buf: super::super::ramoops::PROC_COUNTERS
            .double_buffered
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m1_handoff_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m1_handoff_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m2_disp_ctrl_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m2_disp_ctrl_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m3_panel_bl_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m3_panel_bl_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m4_fb_map_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m4_fb_map_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m5_splash_own_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m5_splash_own_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m6_first_frame_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m6_first_frame_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m7_dbl_buf_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m7_dbl_buf_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_m8_scanout_ms: super::super::ramoops::PROC_COUNTERS
            .boot_m8_scanout_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_touch_init_ms: super::super::ramoops::PROC_COUNTERS
            .boot_touch_init_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_persist_ms: super::super::ramoops::PROC_COUNTERS
            .boot_persist_ms
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_shadow_is_cached: super::super::ramoops::PROC_COUNTERS
            .boot_shadow_is_cached
            .load(core::sync::atomic::Ordering::Relaxed),
        boot_bl_pct: super::super::ramoops::PROC_COUNTERS
            .boot_bl_pct
            .load(core::sync::atomic::Ordering::Relaxed)
            .min(100) as u8,
        boot_theme_dark: super::super::ramoops::PROC_COUNTERS
            .boot_theme_code
            .load(core::sync::atomic::Ordering::Relaxed)
            == 0,
        ramoops_boot_seq: super::super::ramoops::status().boot_seq,
        ramoops_prev_panic: super::super::ramoops::status().prev_panic,
        ramoops_tail: {
            let mut raw = [0u8; 256];
            let (_, n) = super::super::ramoops::copy_last_kmsg(&mut raw);
            let mut out = [0u8; 64];
            let slice = &raw[..n];
            // Pick the last non-empty printable ASCII segment for the single-line Diagnostics strip.
            let mut end = slice.len();
            while end > 0 && (slice[end - 1] == b'\n' || slice[end - 1] == b'\r' || slice[end - 1] == 0) {
                end -= 1;
            }
            let mut start = end;
            while start > 0 && slice[start - 1] != b'\n' {
                start -= 1;
            }
            let mut k = 0usize;
            for &b in &slice[start..end] {
                if k >= out.len() {
                    break;
                }
                out[k] = if (0x20..=0x7E).contains(&b) { b } else { b' ' };
                k += 1;
            }
            out
        },
        ramoops_tail_len: {
            let mut raw = [0u8; 256];
            let (_, n) = super::super::ramoops::copy_last_kmsg(&mut raw);
            let slice = &raw[..n];
            let mut end = slice.len();
            while end > 0 && (slice[end - 1] == b'\n' || slice[end - 1] == b'\r' || slice[end - 1] == 0) {
                end -= 1;
            }
            let mut start = end;
            while start > 0 && slice[start - 1] != b'\n' {
                start -= 1;
            }
            end.saturating_sub(start).min(64) as u8
        },
    }
}

#[cfg(test)]
pub fn collect_system_snapshot(uptime_sec: u32, timer_live: bool) -> crate::ui::SystemSnapshot {
    let tp = super::super::ilitek_tddi::get_report();
    let (cap_irq, cap_poll, _k58_cnt, _) = unsafe { get_event_source_counts() };
    let (disp_ok, dsi_mode) = telemetry_display_panel();
    let (backlight_mode_label, backlight_hw_label) = telemetry_backlight();
    crate::ui::SystemSnapshot {
        build_hash: option_env!("INDK_GIT_HASH").unwrap_or("HOST-TEST"),
        fw_sha_short: "3C73387B",
        uptime_sec,
        timer_live,
        cntfrq_hz: telemetry_cntfrq_hz(),
        total_ram_mb: telemetry_total_ram_mb(),
        irq_ticks: 0,
        gic_live: false,
        display_verified: disp_ok,
        dsi_mode,
        ufs_probed_ok: false,
        ufs_ro_guard: true,
        touch_ap_ready: tp.ap_ready,
        touch_stage: super::super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        touch_note: tp.note,
        variant_ice_exit: tp.variant_with_ice_exit,
        crc_bypassed: tp.crc_bypassed,
        chip_pid: tp.chip_pid,
        core_ver: tp.core_ver,
        proto_ver: tp.proto_ver,
        fw_ver: tp.fw_ver,
        sclk_khz: tp.cfg_sclk_khz,
        measured_kbps: tp.measured_kbps,
        bytes_uploaded: tp.bytes_uploaded,
        blocks_uploaded: tp.blocks_uploaded,
        irq_pkts: tp.irq_touch_pkts,
        poll_pkts: tp.poll_touch_pkts,
        pkt_ok: tp.pkt_ok_count,
        pkt_err: tp.pkt_err_count,
        ack_rx_count: tp.ack_rx_count,
        last_ack_sum: tp.last_ack_calc_sum,
        int9_edges: tp.int9_touch_edges,
        int9_low_samples: 0,
        gpio9_raw: tp.ap_gpio9_raw,
        k58: 1,
        vol_down: 1,
        vol_up: 1,
        last_touch_x: tp.last_x,
        last_touch_y: tp.last_y,
        last_touch_down: tp.touch_down,
        cap_irq_events: cap_irq,
        cap_poll_events: cap_poll,
        sim_events: get_simulated_input_count(),
        rx_f3: tp.rx_f3_busy,
        rx_24: tp.rx_24,
        rx_22: tp.rx_22,
        rx_21: tp.rx_21,
        spmi_probed_ok: false,
        spmi_status_label: "UNPROBED (HOST)",
        spmi_arb_ver: 0,
        tsens_probed_ok: false,
        tsens_status_label: "UNPROBED (HOST)",
        tsens0_deci_c: None,
        usb_dwc3_probed_ok: false,
        usb_dwc3_status_label: "UNPROBED (HOST)",
        usb_dwc3_id: 0,
        wall_epoch_sec: 0,
        wall_subsec_ms: 0,
        wall_source: crate::ui::clock::WallClockSource::UnsetMonotonicOnly,
        monotonic_ms: (uptime_sec as u64).saturating_mul(1000),
        pm6150_rtc_status: "UNPROBED (HOST)",
        backlight_mode_label,
        backlight_hw_label,
        ufs_handoff_label: "UNPROBED (HOST)",
        ufs_dtbo_merged: false,
        ufs_gdsc_reg: 0,
        ufs_clk_mask: 0,
        ufs_tlmm_rst: 0,
        ufs_hce: 0,
        ufs_hcs: 0,
        ufs_ver: 0,
        ufs_cap: 0,
        ufs_utrlba: 0,
        ufs_utrlrsr: 0,
        m9_tp_tag: tp.checkpoint.tag(),
        ..crate::ui::SystemSnapshot::empty()
    }
}

/// Shared UX-01 harness event dispatcher used identically by hardware loop and host emulator tests.
pub fn dispatch_shell_harness_event(ui: &mut crate::ui::IndosShellState, ev: KernelTouchPoint) -> bool {
    let mut reprobe = || {
        reprobe_touch_ic_action();
    };
    match ev.id {
        CAPACITIVE_TOUCH_ID | CAPACITIVE_POLL_TAG_ID => {
            let kind = match ev.action {
                KernelTouchAction::Down => crate::ui::shell::PointerInputKind::Down,
                KernelTouchAction::Move => crate::ui::shell::PointerInputKind::Move,
                KernelTouchAction::Up => crate::ui::shell::PointerInputKind::Up,
                KernelTouchAction::Cancel => crate::ui::shell::PointerInputKind::Cancel,
            };
            let moved_enough = ev.x != ui.pointer_x || ev.y != ui.pointer_y;
            if kind != crate::ui::shell::PointerInputKind::Move || moved_enough {
                crate::ui::shell::handle_pointer_input(ui, ev.x, ev.y, kind, true, false, &mut reprobe);
                return true;
            }
            false
        }
        #[cfg(test)]
        SIMULATED_TOUCH_ID => {
            if ev.action == KernelTouchAction::Down {
                record_simulated_touch_event();
            }
            let kind = match ev.action {
                KernelTouchAction::Down => crate::ui::shell::PointerInputKind::Down,
                KernelTouchAction::Move => crate::ui::shell::PointerInputKind::Move,
                KernelTouchAction::Up => crate::ui::shell::PointerInputKind::Up,
                KernelTouchAction::Cancel => crate::ui::shell::PointerInputKind::Cancel,
            };
            let moved_enough = ev.x != ui.pointer_x || ev.y != ui.pointer_y;
            if kind != crate::ui::shell::PointerInputKind::Move || moved_enough {
                crate::ui::shell::handle_pointer_input(ui, ev.x, ev.y, kind, false, false, &mut reprobe);
                return true;
            }
            false
        }
        K58_EVENT_SHORT_NEXT_ID => {
            crate::ui::shell::handle_k58_step(ui);
            true
        }
        K58_EVENT_LONG_TAP_ID => {
            crate::ui::shell::handle_k58_activate(ui, &mut reprobe);
            true
        }
        _ => false,
    }
}

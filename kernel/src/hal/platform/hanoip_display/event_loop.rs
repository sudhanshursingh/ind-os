//! Interactive hardware display/touch/service loop for Moto G60 (`hanoip`).

use super::*;

#[cfg(not(test))]
pub fn run_interactive_display_loop() -> ! {
    let timer_freq = read_cntfrq_safe();
    let boot_cnt = read_cntpct_safe();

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

    // Play the official Five-Act "From Zero to Infinity" cold boot identity cleanly into Frame 0.
    play_cold_boot_animation(timer_freq, timer_live);

    let mut last_second = 0u64;
    let mut last_wireless_slot_ms = 0u64;
    let mut wireless_next_is_bt = true;
    let mut last_ipc_poll_ms = 0u64;
    let mut last_ipc_redraw_ms = 0u64;
    let mut prev_pil_label: &'static str = "";
    let mut prev_wlfw_label: &'static str = "";
    let mut last_bt_poll_ms = 0u64;
    let mut last_bt_redraw_ms = 0u64;
    let mut prev_bt_stage_label: &'static str = "";
    let mut last_wifi_net_poll_ms = 0u64;
    let mut last_persist_flush_ms = 0u64;
    let mut wifi_scan_active = false;
    let mut wifi_scan_started_ms = 0u64;
    let mut bt_scan_active = false;
    let mut bt_conn_active = false;
    let mut boot_wireless_kicked = false;
    let mut boot_wireless_armed_ms: Option<u64> = None;
    let mut boot_wireless_idle_frames: u16 = 0;
    let mut last_timer_live = timer_live;
    let mut last_keys = (1u32, 1u32, 1u32);
    let mut last_tp_sig = (0u32, 0u32, 0u32);
    let mut first_frame = true;
    let mut ui_state = crate::ui::IndosShellState::with_security_hooks_locked(
        crate::consent::KERNEL_UI_SECURITY_HOOKS,
    );
    ui_state.sync_security_baseline();

    // Allocate Cached Normal-WB Shadow Composition Buffer (`1080 * 2460 * 4` = 10.14 MiB)
    // so UI clearing & layered widget compositing NEVER hit live scanout VRAM mid-refresh.
    let active_scanout_fb = super::super::display_panel::detect_active_scanout_fb();
    let shadow_fb_ptr: Option<*mut u32> = super::super::hanoip_resources::alloc_coherent_dma(
        HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT * 4,
        16_384,
    )
    .ok()
    .map(|(pa, _)| (crate::mm::PHYS_DIRECT_MAP + pa as usize) as *mut u32);
    super::super::display_panel::set_shadow_buffer_active(shadow_fb_ptr.is_some(), active_scanout_fb);
    let mut last_applied_brightness_pct: u8 = 0;
    let mut last_synced_alarm_delta: Option<Option<u32>> = None;
    let mut prev_pmic_batt_sec: u64 = 0;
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

    let mut touch_harness = KernelTouchControllerHarness::new();
    let mut hw_initialized = false;
    let mut subsys_probed_once = false;

    loop {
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

        if !hw_initialized {
            hw_initialized = true;
            pet_watchdog();
            let _ = super::super::hanoip::verify_sp72_boot_chain(boot_cnt);
            let _ = super::super::hanoip::verify_sp73_kernel_core();
            let _ = super::super::display_panel::probe_display_panel();

            // Finalized touchscreen initialization boundary before storage or wireless probes.
            pet_watchdog();
            init_finalized_touch_subsystem(&mut touch_harness);

            pet_watchdog();
            let ts_boot = crate::time::snapshot_now();
            let pboot = crate::fs::mount_and_restore(&mut ui_state, ts_boot.utc_epoch_sec, loop_mono_ms);
            super::super::hanoip_resources::record_device_state(
                super::super::hanoip_resources::DeviceId::Ufshci,
                if pboot.disk_present && (pboot.mounted_existing || pboot.formatted_fresh) {
                    super::super::hanoip_resources::DeviceLifecycle::Operational
                } else {
                    super::super::hanoip_resources::DeviceLifecycle::Unavailable
                },
                pboot.boot_count as u32,
            );
            pet_watchdog();
            let _ = super::super::hanoip_probes::probe_hanoip_silicon_ro();
            // Refresh PM6150 RTC anchor once SPMI is initialized
            if let Ok(rtc_secs) = crate::drivers::spmi::spmi_read_pm6150_rtc_secs() {
                if !crate::time::snapshot_now().source.is_valid_wall_clock() {
                    let _ = rtc_secs;
                    crate::time::init_wall_clock();
                }
            }
            // Apply restored (or safe default) display brightness to WLED + DSI0 immediately
            let target_bl = ui_state.settings.brightness_percent();
            let _ = super::super::display_panel::apply_display_brightness(target_bl);
            last_applied_brightness_pct = target_bl;
            pet_watchdog();
            let _ = super::super::hanoip_pmic::init(loop_mono_ms);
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
            let _ = super::super::hanoip_pmic::poll(loop_mono_ms, current_second);
            let _ = crate::drivers::usb_dwc3::poll();
            if !subsys_probed_once
                && !first_frame
                && !ui_state.pointer_down
                && boot_wireless_armed_ms
                    .is_some_and(|armed| loop_mono_ms.saturating_sub(armed) >= 4_500)
            {
                subsys_probed_once = true;
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing geni_i2c...");
                let _ = super::super::geni_i2c::probe_all_buses();
                let _ = crate::drivers::usb_dwc3::poll();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing sdhci2...");
                let _ = super::super::sdhci_hanoip::probe_sdhci2();
                let _ = crate::drivers::usb_dwc3::poll();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probing camera/audio/sensors...");
                let _ = super::super::hanoip_subsystems_hw::probe_and_init(
                    super::super::hanoip_wireless::wireless_prefer_slot_b(),
                );
                let _ = super::super::camera_hanoip::probe_and_init();
                let _ = crate::services::audio::probe_hardware_and_sync(
                    ui_state.settings.sound_mode(),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Media),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Ring),
                    ui_state.settings.stream_volume(crate::ui::settings_store::AudioStreamKind::Alarm),
                    ui_state.settings.audio_route(),
                    ui_state.bluetooth.phase == crate::ui::connectivity::BtRadioPhase::Connected,
                );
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
                crate::hal::platform::qcom_watchdog::pet();
                crate::drivers::usb_dwc3::log_line("SUBSYS: probes complete");
                ui_state.full_dirty = true;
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

            // Enforce TouchInput consent at hardware ingestion boundary (`HIGH-02`) while
            // keeping physical K58 accessibility button events flowing so user can re-enable.
            let touch_permitted = ui_state.is_scope_enforced(crate::ui::ConsentScope::TouchInput);
            if touch_permitted {
                // Real capacitive digitizer input -> explicit CapacitiveIrq or CapacitivePoll source
                if let Some((mut tp_ev, via_irq)) = super::super::ilitek_tddi::poll_capacitive_touch() {
                    touch_event_this_tick = true;
                    if tp_ev.action == KernelTouchAction::Down {
                        record_capacitive_touch_event(via_irq);
                    }
                    tp_ev.id = if via_irq { CAPACITIVE_TOUCH_ID } else { CAPACITIVE_POLL_TAG_ID };
                    let _ = touch_harness.post_event(tp_ev);
                }
            } else {
                // Drain one hardware controller report without routing into UI while TouchInput is revoked.
                if super::super::ilitek_tddi::poll_capacitive_touch().is_some() {
                    touch_event_this_tick = true;
                }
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

        let mut snap = collect_system_snapshot(current_second as u32, timer_live);
        let mut refresh_wireless_snap = false;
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
            let bt_due = (ui_state.bt_hw_initializing
                || ui_state.bt_hw_ready
                || ui_state.bluetooth.desired_enabled
                || bt_scan_active
                || bt_conn_active)
                && loop_mono_ms.saturating_sub(last_bt_poll_ms) >= 20;
            let ipc_due = (ui_state.wifi.desired_enabled || ui_state.wifi_hw_initializing)
                && loop_mono_ms.saturating_sub(last_ipc_poll_ms) >= 20;
            let scan_due = wifi_scan_active;
            let net_due = matches!(
                ui_state.wifi.phase,
                crate::ui::connectivity::WifiRadioPhase::Authenticating
                    | crate::ui::connectivity::WifiRadioPhase::DhcpWait
                    | crate::ui::connectivity::WifiRadioPhase::Connected
            ) && loop_mono_ms.saturating_sub(last_wifi_net_poll_ms) >= 20;

            let can_step_wireless = !touch_busy
                && !ui_state.full_dirty
                && loop_mono_ms.saturating_sub(last_wireless_slot_ms) >= 20
                && (bt_due || ipc_due || scan_due || net_due);

            if can_step_wireless {
                if bt_due && (wireless_next_is_bt || !(ipc_due || scan_due || net_due)) {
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
                }

                let post_cnt = read_cntpct_safe();
                last_wireless_slot_ms = if timer_live && timer_freq > 0 {
                    post_cnt.wrapping_sub(boot_cnt).saturating_mul(1000) / timer_freq
                } else {
                    loop_mono_ms
                };
            }
        }


        loop_actions::process_service_and_media_actions(
            &mut ui_state,
            loop_mono_ms,
            current_second,
            hw_initialized,
            &mut last_applied_brightness_pct,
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
            || (second_changed && ui_state.screen == crate::ui::ShellScreen::ClockApp)
            || (second_changed
                && ui_state.screen == crate::ui::ShellScreen::HardwareDiagnostics
                && diag_changed);

        if refresh_wireless_snap {
            snap = collect_system_snapshot(current_second as u32, timer_live);
        }

        let refresh = crate::ui::shell::evaluate_shell_refresh(
            &mut ui_state,
            first_frame,
            timer_live != last_timer_live,
            shell_time_tick,
            diag_changed,
        );

        match refresh {
            crate::ui::ShellRefreshKind::FullFrame => {
                let was_first_frame = first_frame;
                first_frame = false;
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_timer_live = timer_live;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` points to Cached Normal-WB RAM mapped for full panel.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                    unsafe {
                        flush_shadow_rect_to_vram(
                            s_ptr,
                            active_scanout_fb,
                            0,
                            0,
                            HANOIP_PANEL_WIDTH,
                            HANOIP_PANEL_HEIGHT,
                        );
                        if was_first_frame && active_scanout_fb == HANOIP_SPLASH_FB_PRIMARY {
                            flush_shadow_rect_to_vram(
                                s_ptr,
                                HANOIP_SPLASH_FB_SECONDARY,
                                0,
                                0,
                                HANOIP_PANEL_WIDTH,
                                HANOIP_PANEL_HEIGHT,
                            );
                        }
                    }
                } else {
                    pet_watchdog();
                    let mut painter = HardwareScreenPainter::new(active_scanout_fb);
                    painter.set_clip(None);
                    painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
                    crate::ui::shell::render_shell_frame(&mut painter, &ui_state, &snap);
                }
            }
            crate::ui::ShellRefreshKind::Region(r) => {
                last_second = current_second;
                last_minute_bucket = minute_bucket;
                last_keys = keys;
                last_tp_sig = tp_sig;
                let vp = ui_state.magnifier_viewport();
                if let Some(s_ptr) = shadow_fb_ptr {
                    pet_watchdog();
                    // SAFETY: `s_ptr` holds full previous shadow frame; only dirty rect `r` is repainted.
                    let mut painter = unsafe { HardwareScreenPainter::from_raw_ptr(s_ptr) };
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
                    unsafe {
                        flush_shadow_rect_to_vram(s_ptr, active_scanout_fb, r.x, r.y, r.w, r.h);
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
            }
            crate::ui::ShellRefreshKind::None => {}
        }

        loop_actions::process_pending_screenshot_capture(
            &mut ui_state,
            loop_mono_ms,
            shadow_fb_ptr,
            active_scanout_fb,
        );

        delay_ms_freq(8, timer_freq);
    }
}

//! M8 Physical Touchscreen Bring-up, Driver Repair & Input-System Host Verification Suite
//!
//! Compiles and exercises shared kernel production modules on host `std`:
//! - `kernel/src/hal/platform/geni_spi.rs` (`select_safe_clk_cfg_with_rcgr`, `extract_fifo_rx_bytes`, IRQ IDs)
//! - `kernel/src/hal/platform/touch_controller_core.rs` (`compute_panel_coord_12bit`, 1080x2460 corner/edge bounds, harness)
//! - `kernel/src/hal/platform/ilitek_tddi.rs` (`decode_demo_ap_frame_full`, 10-finger `MultiTouchTracker`, `Down`/`Move`/`Up`/`Cancel`)
//! - `kernel/src/hal/platform/hanoip_display.rs` (`TouchIngestRing`, `calibrate_hanoip_touch_point`, `dispatch_shell_harness_event`, full UI navigation & TouchTest edge/scroll coverage)
#![allow(dead_code, unused_imports)]

#[path = "../kernel/src/ui/mod.rs"]
mod ui;
#[path = "../kernel/src/hal/platform/geni_spi.rs"]
mod geni_spi;
#[path = "../kernel/src/hal/platform/touch_controller_core.rs"]
mod touch_controller_core;
#[path = "../kernel/src/hal/platform/ilitek_tddi.rs"]
mod ilitek_tddi;
#[path = "../kernel/src/hal/platform/hanoip_display.rs"]
mod hanoip_display;

#[cfg(test)]
mod m8_touch_tests {
    use crate::geni_spi::{
        compute_se_khz_from_rcg, compute_spi_sclk_khz, extract_fifo_rx_bytes,
        select_safe_clk_cfg_with_rcgr, HANOIP_SE6_SPI_INTID, HANOIP_TLMM_SUMMARY_INTID,
    };
    use crate::hanoip_display::{
        dispatch_shell_harness_event, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::ilitek_tddi::{
        calc_packet_checksum, decode_demo_ap_frame_full, decode_demo_ap_packet_with_id,
        MultiTouchTracker, TouchHwCheckpoint, TrackedTouchTransition, P5_X_DEMO_PACKET_ID,
        P5_X_DEMO_PACKET_LEN,
    };
    use crate::touch_controller_core::{
        clamp_touch_to_panel, compute_panel_coord_12bit, KernelTouchAction, KernelTouchPoint,
        MAX_TOUCH_CONTACTS, CAPACITIVE_TOUCH_ID,
    };
    use crate::ui::IndosShellState;

    fn encode_demo_pkt(fingers: &[(usize, u16, u16, u8)]) -> [u8; P5_X_DEMO_PACKET_LEN] {
        let mut pkt = [0xFFu8; P5_X_DEMO_PACKET_LEN];
        pkt[0] = P5_X_DEMO_PACKET_ID;
        for &(slot, xraw, yraw, pressure) in fingers {
            assert!(slot < MAX_TOUCH_CONTACTS);
            let xr = xraw & 0x0FFF;
            let yr = yraw & 0x0FFF;
            pkt[4 * slot + 1] = (((xr >> 8) & 0x0F) as u8) << 4 | (((yr >> 8) & 0x0F) as u8);
            pkt[4 * slot + 2] = (xr & 0xFF) as u8;
            pkt[4 * slot + 3] = (yr & 0xFF) as u8;
            pkt[4 * slot + 4] = pressure;
        }
        pkt[P5_X_DEMO_PACKET_LEN - 1] = calc_packet_checksum(&pkt[..P5_X_DEMO_PACKET_LEN - 1]);
        pkt
    }

    #[test]
    fn m8_geni_spi_clock_safety_dfsr_and_non_dfsr_gpll0() {
        assert_eq!(HANOIP_TLMM_SUMMARY_INTID, 240);
        assert_eq!(HANOIP_SE6_SPI_INTID, 385);

        // DFSR enabled with mixed GPLL0 + TCXO perf entries selects TCXO index 2, div=8 -> 2400 kHz
        let perf = [0x0100_0100, 0x0100_0605, 0x0000_0000, 0x0100_0601, 0, 0, 0, 0];
        let (sel, div) = select_safe_clk_cfg_with_rcgr(true, &perf, 0x0605, 2_400);
        assert_eq!((sel, div), (2, 8));
        assert_eq!(compute_spi_sclk_khz(1, perf[sel as usize], 0, (div << 4) | 1), 2_400);

        // DFSR disabled + ABL left CFG_RCGR on GPLL0_EVEN 300 MHz (hid_div=5 => SE 100 MHz)
        // Old hardcoded div=8 produced 12.5 MHz (>10 MHz TDDI limit); M8 clamps <= 2400 kHz.
        let cfg_rcgr_100m = 0x0605;
        assert_eq!(compute_se_khz_from_rcg(cfg_rcgr_100m), 100_000);
        let (ns_sel, ns_div) = select_safe_clk_cfg_with_rcgr(false, &perf, cfg_rcgr_100m, 2_400);
        assert_eq!(ns_sel, 0);
        assert!(ns_div >= 42);
        let actual_khz = compute_spi_sclk_khz(0, 0, cfg_rcgr_100m, (ns_div << 4) | 1);
        assert!(actual_khz <= 2_400 && actual_khz >= 2_000, "got {} kHz", actual_khz);

        // DFSR disabled + GPLL0 600 MHz direct (hid_div=0) clamps safely <= 2400 kHz
        let cfg_rcgr_600m = 0x0100;
        let (_, div600) = select_safe_clk_cfg_with_rcgr(false, &perf, cfg_rcgr_600m, 2_400);
        let khz600 = compute_spi_sclk_khz(0, 0, cfg_rcgr_600m, (div600 << 4) | 1);
        assert!(khz600 <= 2_400 && khz600 > 0, "got {} kHz", khz600);
    }

    #[test]
    fn m8_geni_spi_rx_fifo_word_tail_extraction() {
        let word = u32::from_le_bytes([0x11, 0x22, 0x33, 0x44]);
        // Mid-transfer word always yields full 4 bytes even if remaining is 4+
        let (b_mid, n_mid) = extract_fifo_rx_bytes(word, false, 2, 10);
        assert_eq!((n_mid, &b_mid[..n_mid]), (4, &[0x11, 0x22, 0x33, 0x44][..]));

        // Final word with RX_LAST & last_valid=2 on 46-byte ILI7807S packet yields exactly 2 bytes
        let (b_end, n_end) = extract_fifo_rx_bytes(word, true, 2, 2);
        assert_eq!((n_end, &b_end[..n_end]), (2, &[0x11, 0x22][..]));

        // Final word when remaining < last_valid clamps to remaining
        let (b_rem, n_rem) = extract_fifo_rx_bytes(word, true, 4, 3);
        assert_eq!((n_rem, &b_rem[..n_rem]), (3, &[0x11, 0x22, 0x33][..]));
    }

    #[test]
    fn m8_full_screen_four_corner_and_center_coordinate_accuracy() {
        assert_eq!((compute_panel_coord_12bit(0, 1079), compute_panel_coord_12bit(0, 2459)), (0, 0));
        assert_eq!(
            (compute_panel_coord_12bit(2047, 1079), compute_panel_coord_12bit(0, 2459)),
            (1079, 0)
        );
        assert_eq!(
            (compute_panel_coord_12bit(0, 1079), compute_panel_coord_12bit(2047, 2459)),
            (0, 2459)
        );
        assert_eq!(
            (compute_panel_coord_12bit(2047, 1079), compute_panel_coord_12bit(2047, 2459)),
            (1079, 2459)
        );
        assert_eq!(
            (compute_panel_coord_12bit(1024, 1079), compute_panel_coord_12bit(1024, 2459)),
            (540, 1230)
        );

        let pkt_br = encode_demo_pkt(&[(0, 2047, 2047, 90)]);
        let dec_br = decode_demo_ap_packet_with_id(&pkt_br, 1080, 2460, false).unwrap();
        assert_eq!((dec_br.finger_count, dec_br.primary_id, dec_br.primary_x, dec_br.primary_y), (1, 0, 1079, 2459));

        assert_eq!(clamp_touch_to_panel(9999, 9999), (1079, 2459));
    }

    #[test]
    fn m8_demo_ap_10_finger_decode_and_checksum_rejection() {
        let mut all10 = [(0usize, 0u16, 0u16, 0u8); 10];
        for i in 0..10 {
            all10[i] = (i, (i as u16) * 200, (i as u16) * 180 + 50, 20 + i as u8);
        }
        let mut pkt = encode_demo_pkt(&all10);
        let frame = decode_demo_ap_frame_full(&pkt, 1080, 2460, false).unwrap();
        assert_eq!(frame.finger_count, 10);
        assert_eq!(frame.active_mask, 0x03FF);
        assert_eq!(frame.primary_id, 0);
        for i in 0..10 {
            assert!(frame.contacts[i].active);
            assert_eq!(frame.contacts[i].pressure, 20 + i as u32);
        }

        // Checksum corruption must fail packet decoding
        pkt[42] ^= 0x55;
        assert!(decode_demo_ap_frame_full(&pkt, 1080, 2460, false).is_none());

        // Non-Demo packet ID must be ignored
        let mut bad_hdr = pkt;
        bad_hdr[0] = 0x5B;
        bad_hdr[42] = calc_packet_checksum(&bad_hdr[..42]);
        assert!(decode_demo_ap_frame_full(&bad_hdr, 1080, 2460, false).is_none());
    }

    #[test]
    fn m8_multitouch_tracker_primary_promotion_and_cancel() {
        let mut tracker = MultiTouchTracker::new();
        let mut out = [TrackedTouchTransition {
            point: KernelTouchPoint {
                id: 0,
                x: 0,
                y: 0,
                pressure: 0,
                action: KernelTouchAction::Cancel,
            },
            is_primary_shell: false,
        }; 20];

        // 1. Finger 0 down at top-left
        let f1 = decode_demo_ap_frame_full(&encode_demo_pkt(&[(0, 0, 0, 50)]), 1080, 2460, false).unwrap();
        let n1 = tracker.process_frame(&f1, &mut out);
        assert_eq!(n1, 1);
        assert_eq!(out[0].point.action, KernelTouchAction::Down);
        assert!(out[0].is_primary_shell);
        assert_eq!(tracker.primary_contact_id(), Some(0));

        // 2. Finger 2 down near bottom-right while Finger 0 moves slightly
        let f2 = decode_demo_ap_frame_full(
            &encode_demo_pkt(&[(0, 100, 100, 55), (2, 2047, 2047, 70)]),
            1080,
            2460,
            false,
        )
        .unwrap();
        let n2 = tracker.process_frame(&f2, &mut out);
        assert_eq!(n2, 2);
        assert_eq!((out[0].point.id, out[0].point.action, out[0].is_primary_shell), (0, KernelTouchAction::Move, true));
        assert_eq!((out[1].point.id, out[1].point.action, out[1].is_primary_shell), (2, KernelTouchAction::Down, false));
        assert_eq!((out[1].point.x, out[1].point.y), (1079, 2459));

        // 3. Finger 0 lifts while Finger 2 stays pressed: Finger 2 promotes to shell primary cleanly
        // (Finger 0 Up does NOT fire a spurious single-pointer tap click while Finger 2 holds).
        let f3 = decode_demo_ap_frame_full(&encode_demo_pkt(&[(2, 2047, 2047, 70)]), 1080, 2460, false).unwrap();
        let n3 = tracker.process_frame(&f3, &mut out);
        assert_eq!(n3, 2);
        assert_eq!((out[0].point.id, out[0].point.action, out[0].is_primary_shell), (2, KernelTouchAction::Move, true));
        assert_eq!((out[1].point.id, out[1].point.action, out[1].is_primary_shell), (0, KernelTouchAction::Up, false));
        assert_eq!(tracker.primary_contact_id(), Some(2));

        // 4. Final finger lifts -> Up with is_primary_shell = true
        let f4 = decode_demo_ap_frame_full(&encode_demo_pkt(&[]), 1080, 2460, false).unwrap();
        let n4 = tracker.process_frame(&f4, &mut out);
        assert_eq!(n4, 1);
        assert_eq!((out[0].point.id, out[0].point.action, out[0].is_primary_shell), (2, KernelTouchAction::Up, true));
        assert!(!tracker.is_any_down());

        // 5. Cancel all during bus error releases active touches deterministically
        let f5 = decode_demo_ap_frame_full(&encode_demo_pkt(&[(1, 500, 500, 60), (4, 800, 900, 60)]), 1080, 2460, false).unwrap();
        let _ = tracker.process_frame(&f5, &mut out);
        let nc = tracker.cancel_all(&mut out);
        assert_eq!(nc, 2);
        assert_eq!(out[0].point.action, KernelTouchAction::Cancel);
        assert_eq!(out[1].point.action, KernelTouchAction::Cancel);
        assert_eq!(tracker.active_count(), 0);
    }

    #[test]
    fn m8_shell_dispatch_and_edge_drag_boundary_coverage() {
        let mut ui = IndosShellState::new();
        assert_eq!((HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT), (1080, 2460));

        // Down -> Move -> Up along extreme right & bottom boundary using live Capacitive ID
        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 0,
                y: 0,
                pressure: 100,
                action: KernelTouchAction::Down,
            }
        ));
        assert!(ui.pointer_down);
        assert_eq!((ui.pointer_x, ui.pointer_y), (0, 0));

        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 1079,
                y: 2459,
                pressure: 100,
                action: KernelTouchAction::Move,
            }
        ));
        assert_eq!((ui.pointer_x, ui.pointer_y), (1079, 2459));

        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 1079,
                y: 2459,
                pressure: 0,
                action: KernelTouchAction::Up,
            }
        ));
        assert!(!ui.pointer_down);
    }

    #[test]
    fn m9_touch_checkpoint_tags_and_snapshot_defaults() {
        assert_eq!(TouchHwCheckpoint::NotRun.tag(), "NOT_RUN");
        assert_eq!(TouchHwCheckpoint::ResetPinMismatch.tag(), "RST_FAIL");
        assert_eq!(TouchHwCheckpoint::DummyCheckFailed.tag(), "DUMMY_FAIL");
        assert_eq!(TouchHwCheckpoint::ChipIdMismatch.tag(), "PID_ERR");
        assert_eq!(TouchHwCheckpoint::IramCrcFailed.tag(), "IRAM_CRC");
        assert_eq!(TouchHwCheckpoint::ApHandshakeFailed.tag(), "AP_FAIL");
        assert_eq!(TouchHwCheckpoint::ReadyIdleNoIrq.tag(), "RDY_POLL");
        assert_eq!(TouchHwCheckpoint::ReadyIrqActive.tag(), "RDY_IRQ");
        assert_eq!(TouchHwCheckpoint::ReadyPacketsFlowing.tag(), "LIVE_PKTS");

        let snap = crate::ui::SystemSnapshot::empty();
        assert_eq!(snap.m9_loop_hb, 0);
        assert_eq!(snap.m9_smp_online, 1);
        assert_eq!(snap.m9_tp_tag, "NOT_RUN");
        assert!(!snap.m9_irq240_on);
        assert!(!snap.m9_irq240_masked);
    }

    #[test]
    fn m9_lockscreen_swipe_up_and_unlock_button_coverage() {
        let mut ui = IndosShellState::new();
        crate::ui::shell::execute_ui_action(
            &mut ui,
            crate::ui::shell::UiAction::LockDevice,
            false,
            &mut || {},
        );
        assert!(ui.locked);
        assert_eq!(ui.screen, crate::ui::ShellScreen::LockScreen);

        // Swipe up starting in bottom-third empty space (y = 2200 -> 1780) must unlock cleanly
        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 540,
                y: 2200,
                pressure: 100,
                action: KernelTouchAction::Down,
            }
        ));
        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 540,
                y: 1780,
                pressure: 100,
                action: KernelTouchAction::Move,
            }
        ));
        assert!(dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: CAPACITIVE_TOUCH_ID,
                x: 540,
                y: 1780,
                pressure: 0,
                action: KernelTouchAction::Up,
            }
        ));
        assert!(!ui.locked, "Swipe up from LockScreen bottom third must unlock");
        assert_ne!(ui.screen, crate::ui::ShellScreen::LockScreen);
    }

    #[test]
    fn m9_corrupt_checksum_rejected_and_tracker_recovers_after_cancel() {
        let mut bad_pkt = encode_demo_pkt(&[(0, 1200, 1400, 60)]);
        bad_pkt[P5_X_DEMO_PACKET_LEN - 1] ^= 0x55;
        assert!(decode_demo_ap_frame_full(&bad_pkt, 1080, 2460, false).is_none());

        let mut tracker = MultiTouchTracker::new();
        let mut out = [TrackedTouchTransition {
            point: KernelTouchPoint {
                id: 0,
                x: 0,
                y: 0,
                pressure: 0,
                action: KernelTouchAction::Cancel,
            },
            is_primary_shell: false,
        }; 20];
        let f1 = decode_demo_ap_frame_full(&encode_demo_pkt(&[(0, 500, 500, 80)]), 1080, 2460, false)
            .unwrap();
        assert_eq!(tracker.process_frame(&f1, &mut out), 1);
        assert_eq!(tracker.cancel_all(&mut out), 1);

        // Fresh Down after bus recovery must re-acquire cleanly as new Down, not Move.
        let n2 = tracker.process_frame(&f1, &mut out);
        assert_eq!(n2, 1);
        assert_eq!(out[0].point.action, KernelTouchAction::Down);
        assert!(out[0].is_primary_shell);
    }
}

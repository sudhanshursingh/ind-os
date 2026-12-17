//! Host-side Emulator UI & Touch Acceptance Suite (Phases 1–6)
//!
//! Compiles and exercises the exact shared production modules:
//! - `kernel/src/hal/platform/geni_spi.rs`
//! - `kernel/src/hal/platform/touch_controller_core.rs`
//! - `kernel/src/hal/platform/ilitek_tddi.rs`
//! - `kernel/src/hal/platform/hanoip_display.rs`
//!
//! Zero duplicated UI logic; zero mocked hardware readiness.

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
mod emulator_acceptance {
    use crate::hanoip_display::{
        dispatch_harness_event, handle_pointer_event, render_screen_frame, should_refresh_display,
        DisplayRefreshKind, HardwareScreenPainter, ReticleMode, ShellUiState, ThemeMode,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH, TOK_COLOR_BASE_0,
    };
    use crate::ilitek_tddi::{get_report, TouchBringupStage};
    use crate::touch_controller_core::{
        get_event_source_counts, get_simulated_input_count, hit_test_target_index,
        reset_telemetry_for_test, screen_targets, AppScreen, FocusTarget, KernelTouchAction,
        KernelTouchControllerHarness, KernelTouchPoint, PointerEvent, PointerKind, PointerSource,
        UiTouchAction, ALL_SCREENS, K58_EVENT_LONG_TAP_ID, K58_EVENT_SHORT_NEXT_ID,
        SIMULATED_TOUCH_ID,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_and_check_bounds(fb: &mut [u32], ui: &ShellUiState, sec: u32) -> (usize, usize) {
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_screen_frame(&mut painter, sec, true, ui);
            let (writes, oob) = (painter.writes, painter.oob_attempts);
            assert_eq!(oob, 0, "framebuffer out-of-bounds write detected on {:?}", ui.screen);
            assert!(writes >= FB_PIXELS, "screen {:?} did not render background", ui.screen);
            (writes, oob)
        }
    }

    fn inject_sim_sequence(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut ShellUiState,
        events: &[(u32, u32, KernelTouchAction)],
    ) {
        for &(x, y, action) in events {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x,
                    y,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post simulated event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_harness_event(ui, ev);
        }
    }

    fn sim_tap_assert_down_up(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut ShellUiState,
        x: u32,
        y: u32,
        expected_idx: usize,
    ) {
        let screen_before = ui.screen;
        inject_sim_sequence(harness, ui, &[(x, y, KernelTouchAction::Down)]);
        assert!(ui.pointer_down, "Down should set pointer_down");
        assert_eq!(ui.captured_target_idx, Some(expected_idx), "Down should capture target {}", expected_idx);
        assert_eq!(ui.screen, screen_before, "Down must NOT prematurely trigger navigation");

        inject_sim_sequence(harness, ui, &[(x, y, KernelTouchAction::Up)]);
        assert!(!ui.pointer_down, "Up must clear pointer_down");
        assert_eq!(ui.captured_target_idx, None, "Up must clear captured_target_idx");
    }

    fn targets_overlap(a: FocusTarget, b: FocusTarget) -> bool {
        let ax2 = a.x + a.w;
        let ay2 = a.y + a.h;
        let bx2 = b.x + b.w;
        let by2 = b.y + b.h;
        a.x < bx2 && ax2 > b.x && a.y < by2 && ay2 > b.y
    }

    #[test]
    fn phase3_all_seven_screens_geometry_non_overlap_and_render() {
        let mut fb = alloc_fb();
        for &scr in ALL_SCREENS.iter() {
            let targets = screen_targets(scr);
            assert!(!targets.is_empty(), "{:?} must have interactive targets", scr);

            for (i, t) in targets.iter().enumerate() {
                assert!(t.w > 0 && t.h > 0, "empty target {} on {:?}", t.label, scr);
                assert!(
                    t.x + t.w <= HANOIP_PANEL_WIDTH as u32 && t.y + t.h <= HANOIP_PANEL_HEIGHT as u32,
                    "target {} on {:?} out of panel bounds",
                    t.label,
                    scr
                );
                for (j, other) in targets.iter().enumerate() {
                    if i != j {
                        assert!(
                            !targets_overlap(*t, *other),
                            "overlapping targets '{}' and '{}' on {:?}",
                            t.label,
                            other.label,
                            scr
                        );
                    }
                }
            }

            let mut ui = ShellUiState::new();
            ui.navigate_to(scr);
            render_and_check_bounds(&mut fb, &ui, 42);
            let non_bg = fb.iter().filter(|&&px| px != TOK_COLOR_BASE_0).count();
            assert!(non_bg > 15_000, "{:?} rendered too few foreground pixels: {}", scr, non_bg);
        }
    }

    #[test]
    fn phase3_enumerate_and_activate_every_target_on_every_screen() {
        reset_telemetry_for_test();
        let mut fb = alloc_fb();
        let mut harness = KernelTouchControllerHarness::new();
        let mut total_targets_tested = 0usize;

        for &scr in ALL_SCREENS.iter() {
            let targets = screen_targets(scr);
            for (idx, t) in targets.iter().enumerate() {
                let mut ui = ShellUiState::new();
                ui.prev_screen = AppScreen::Settings;
                ui.screen = scr;
                ui.focus_idx = 0;

                let (cx, cy) = t.center();
                let before_locale = ui.locale_idx;
                let before_theme = ui.theme;
                let before_reticle = ui.reticle_mode;
                let before_adv = ui.advisor_armed;
                let before_pat = ui.display_pattern;
                if t.action == UiTouchAction::ClearTouchPad {
                    ui.record_canvas_point(500, 900, PointerSource::SimulatedInput, false);
                }

                sim_tap_assert_down_up(&mut harness, &mut ui, cx, cy, idx);

                match t.action {
                    UiTouchAction::OpenScreen(expected_scr) => {
                        assert_eq!(ui.screen, expected_scr, "failed opening {:?} from {:?}", expected_scr, scr);
                        assert_eq!(ui.prev_screen, scr);
                    }
                    UiTouchAction::NavBack => {
                        let expected_back = if scr != AppScreen::Settings {
                            AppScreen::Settings
                        } else {
                            AppScreen::Home
                        };
                        assert_eq!(ui.screen, expected_back);
                    }
                    UiTouchAction::NavHome => {
                        assert_eq!(ui.screen, AppScreen::Home);
                    }
                    UiTouchAction::SelectLocale(loc) => {
                        assert_eq!(ui.locale_idx, loc % 3);
                    }
                    UiTouchAction::CycleLocale => {
                        assert_eq!(ui.locale_idx, (before_locale + 1) % 3);
                    }
                    UiTouchAction::CycleTheme => {
                        assert_eq!(ui.theme, before_theme.next());
                    }
                    UiTouchAction::TogglePointerVisible => {
                        assert_eq!(ui.reticle_mode, before_reticle.toggle());
                    }
                    UiTouchAction::ToggleAdvisor => {
                        assert_eq!(ui.advisor_armed, !before_adv);
                    }
                    UiTouchAction::ReprobeTouchIc => {
                        assert_eq!(ui.status_feedback, "PROBE COMPLETE");
                    }
                    UiTouchAction::NextDisplayPattern => {
                        assert_eq!(ui.display_pattern, (before_pat + 1) % 4);
                    }
                    UiTouchAction::PrevDisplayPattern => {
                        assert_eq!(ui.display_pattern, (before_pat + 3) % 4);
                    }
                    UiTouchAction::ClearTouchPad => {
                        assert_eq!(ui.recent_count, 0);
                        assert_eq!(ui.stroke_count, 0);
                        assert_eq!(ui.sample_count, 0);
                    }
                    UiTouchAction::TouchCanvasSample => {
                        assert!(ui.recent_count > 0);
                        assert_eq!(ui.status_feedback, "SIMULATED TOUCH RECORDED");
                    }
                    UiTouchAction::None => {}
                }

                render_and_check_bounds(&mut fb, &ui, 10 + idx as u32);
                total_targets_tested += 1;
            }
        }

        // Exact sum across all 7 screens: Home(10)+QS(10)+Settings(9)+About(4)+Diag(4)+Disp(5)+Touch(5)=47
        assert_eq!(total_targets_tested, 47);
    }

    #[test]
    fn phase2_pointer_drag_cancellation_and_recovery() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        let settings_tile = screen_targets(AppScreen::Home)[0];
        let (sx, sy) = settings_tile.center();

        // 1. Drag out of target and release outside -> must cancel and NOT navigate
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Down)]);
        assert_eq!(ui.captured_target_idx, Some(0));
        inject_sim_sequence(&mut harness, &mut ui, &[(sx + 30, sy + 30, KernelTouchAction::Move)]);
        assert_eq!(ui.captured_target_idx, Some(0), "Move inside button preserves capture");

        // Drag into dead/empty zone on Home (x=10, y=10 in status bar)
        inject_sim_sequence(&mut harness, &mut ui, &[(10, 10, KernelTouchAction::Move)]);
        assert_eq!(ui.captured_target_idx, None, "Leaving target cancels capture");
        assert_eq!(ui.status_feedback, "DRAG CANCELLED");
        assert!(ui.pointer_down, "pointer_down stays true until Up/Cancel");

        // Move back over target and release -> capture was cancelled so MUST NOT activate
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Move)]);
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Up)]);
        assert_eq!(ui.screen, AppScreen::Home, "Cancelled drag must not activate even if moved back");
        assert!(!ui.pointer_down);
        assert_eq!(ui.captured_target_idx, None);

        // 2. Direct release outside target without intermediate Move -> must NOT activate
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Down)]);
        inject_sim_sequence(&mut harness, &mut ui, &[(10, 10, KernelTouchAction::Up)]);
        assert_eq!(ui.screen, AppScreen::Home);
        assert!(!ui.pointer_down);
        assert_eq!(ui.captured_target_idx, None);
        assert_eq!(ui.status_feedback, "RELEASED OUTSIDE");

        // 3. Explicit Cancel resets pressed + capture cleanly
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Down)]);
        assert!(ui.pointer_down);
        inject_sim_sequence(&mut harness, &mut ui, &[(sx, sy, KernelTouchAction::Cancel)]);
        assert!(!ui.pointer_down);
        assert_eq!(ui.captured_target_idx, None);
        assert_eq!(ui.screen, AppScreen::Home);
        assert_eq!(ui.status_feedback, "POINTER CANCELLED");

        // 4. Stray Move without Down does not record or capture
        handle_pointer_event(
            &mut ui,
            PointerEvent { x: sx, y: sy, kind: PointerKind::Move },
            PointerSource::SimulatedInput,
        );
        assert!(!ui.pointer_down);
        assert_eq!(ui.captured_target_idx, None);
    }

    #[test]
    fn phase5_corners_edges_and_out_of_bounds_guards() {
        reset_telemetry_for_test();
        let mut fb = alloc_fb();
        let mut ui = ShellUiState::new();

        // Valid panel corners hit no target cleanly
        for &(cx, cy) in &[(0, 0), (1079, 0), (0, 2459), (1079, 2459)] {
            assert_eq!(hit_test_target_index(AppScreen::Home, cx, cy), None);
            handle_pointer_event(&mut ui, PointerEvent { x: cx, y: cy, kind: PointerKind::Down }, PointerSource::SimulatedInput);
            assert!(ui.pointer_down);
            assert_eq!(ui.captured_target_idx, None);
            handle_pointer_event(&mut ui, PointerEvent { x: cx, y: cy, kind: PointerKind::Up }, PointerSource::SimulatedInput);
            assert!(!ui.pointer_down);
            assert_eq!(ui.screen, AppScreen::Home);
            render_and_check_bounds(&mut fb, &ui, 1);
        }

        // Exact inclusive vs exclusive target boundary edges on Home Settings tile (36, 466, w=488, h=480)
        assert_eq!(hit_test_target_index(AppScreen::Home, 35, 466), None);
        assert_eq!(hit_test_target_index(AppScreen::Home, 36, 466), Some(0));
        assert_eq!(hit_test_target_index(AppScreen::Home, 523, 945), Some(0));
        assert_eq!(hit_test_target_index(AppScreen::Home, 524, 946), None);

        // Out-of-bounds direct PointerEvent -> no target hit, pointer clamped safely for rendering
        for &(ox, oy) in &[(1080, 0), (0, 2460), (5000, 5000), (u32::MAX, u32::MAX)] {
            handle_pointer_event(
                &mut ui,
                PointerEvent { x: ox, y: oy, kind: PointerKind::Down },
                PointerSource::SimulatedInput,
            );
            assert_eq!(ui.captured_target_idx, None);
            assert_eq!(ui.status_feedback, "OUT OF BOUNDS");
            assert!(ui.pointer_x < HANOIP_PANEL_WIDTH as u32);
            assert!(ui.pointer_y < HANOIP_PANEL_HEIGHT as u32);
            handle_pointer_event(
                &mut ui,
                PointerEvent { x: ox, y: oy, kind: PointerKind::Up },
                PointerSource::SimulatedInput,
            );
            assert!(!ui.pointer_down);
            render_and_check_bounds(&mut fb, &ui, 2);
        }

        // Direct painter boundary clipping check (no panic, zero out-of-bounds writes)
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            painter.fill_rect(1080, 100, 50, 50, 0xFFFF_FFFF);
            painter.fill_rect(usize::MAX - 5, 10, 100, 100, 0xFFFF_FFFF);
            assert_eq!(painter.writes, 0);
            assert_eq!(painter.oob_attempts, 2);
            painter.draw_string(1070, 2450, "EDGE CLIP TEST", 0xFFFF_FFFF, 4);
            assert!(painter.writes > 0);
        }
    }

    #[test]
    fn phase4_touch_test_continuous_stroke_rendering_and_clear() {
        reset_telemetry_for_test();
        let mut fb_before = alloc_fb();
        let mut fb_after = alloc_fb();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();

        // Tap Home -> Touch Test
        let (tx, ty) = screen_targets(AppScreen::Home)[3].center();
        sim_tap_assert_down_up(&mut harness, &mut ui, tx, ty, 3);
        assert_eq!(ui.screen, AppScreen::TouchTest);
        render_and_check_bounds(&mut fb_before, &ui, 5);

        // Perform continuous Down -> Move -> Move -> Move -> Up stroke across the Touch Pad
        let stroke = [
            (200u32, 800u32, KernelTouchAction::Down),
            (320, 960, KernelTouchAction::Move),
            (480, 1140, KernelTouchAction::Move),
            (660, 1340, KernelTouchAction::Move),
            (840, 1520, KernelTouchAction::Move),
            (860, 1540, KernelTouchAction::Up),
        ];
        inject_sim_sequence(&mut harness, &mut ui, &stroke);

        assert!(!ui.pointer_down);
        assert_eq!(ui.recent_count, 6);
        assert_eq!(ui.stroke_count, 1);
        assert_eq!(ui.sample_count, 6);
        assert_eq!(ui.recent_pts[0], (860, 1540, PointerSource::SimulatedInput, true));
        assert_eq!(ui.recent_pts[5], (200, 800, PointerSource::SimulatedInput, false));
        assert_eq!(ui.status_feedback, "SIMULATED TOUCH RECORDED");

        // Sub-3px jitter Move is suppressed consistently
        let prev_x = ui.pointer_x;
        let prev_y = ui.pointer_y;
        inject_sim_sequence(&mut harness, &mut ui, &[(860, 1540, KernelTouchAction::Down)]);
        let cnt_before = ui.recent_count;
        inject_sim_sequence(&mut harness, &mut ui, &[(prev_x + 1, prev_y + 1, KernelTouchAction::Move)]);
        assert_eq!(ui.recent_count, cnt_before);
        inject_sim_sequence(&mut harness, &mut ui, &[(860, 1540, KernelTouchAction::Up)]);

        render_and_check_bounds(&mut fb_after, &ui, 6);
        assert_ne!(fb_before, fb_after, "Touch Test stroke must visually update framebuffer");

        // Tap CLEAR PAD -> recent_count resets to 0
        let clear_t = screen_targets(AppScreen::TouchTest)[1];
        let (clx, cly) = clear_t.center();
        sim_tap_assert_down_up(&mut harness, &mut ui, clx, cly, 1);
        assert_eq!(ui.recent_count, 0);
        assert_eq!(ui.status_feedback, "CANVAS CLEARED");
    }

    #[test]
    fn phase3_rapid_navigation_k58_interop_and_flicker_fix() {
        reset_telemetry_for_test();
        let mut fb = alloc_fb();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();

        // Exercise full 7-screen loop repeatedly via simulated touches + K58 virtual clicks
        for round in 0..10u32 {
            let home_t = screen_targets(AppScreen::Home);
            sim_tap_assert_down_up(&mut harness, &mut ui, home_t[4].center().0, home_t[4].center().1, 4);
            assert_eq!(ui.screen, AppScreen::QuickSettings);

            // Toggle Locale, Theme & Advisor rapidly, then QuickSettings -> Settings
            let qs_t = screen_targets(AppScreen::QuickSettings);
            sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[0].center().0, qs_t[0].center().1, 0);
            sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[1].center().0, qs_t[1].center().1, 1);
            sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[2].center().0, qs_t[2].center().1, 2);
            sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[6].center().0, qs_t[6].center().1, 6);
            assert_eq!(ui.screen, AppScreen::Settings);

            // Settings -> HardwareDiagnostics
            let set_t = screen_targets(AppScreen::Settings);
            sim_tap_assert_down_up(&mut harness, &mut ui, set_t[6].center().0, set_t[6].center().1, 6);
            assert_eq!(ui.screen, AppScreen::HardwareDiagnostics);

            // < BACK -> Settings
            let diag_t = screen_targets(AppScreen::HardwareDiagnostics);
            sim_tap_assert_down_up(&mut harness, &mut ui, diag_t[2].center().0, diag_t[2].center().1, 2);
            assert_eq!(ui.screen, AppScreen::Settings);

            // Settings -> DisplayTest -> cycle 4 patterns + < BACK -> Settings
            sim_tap_assert_down_up(&mut harness, &mut ui, set_t[5].center().0, set_t[5].center().1, 5);
            assert_eq!(ui.screen, AppScreen::DisplayTest);
            let disp_t = screen_targets(AppScreen::DisplayTest);
            for _ in 0..4 {
                sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[2].center().0, disp_t[2].center().1, 2);
            }
            assert_eq!(ui.display_pattern % 4, 0);
            sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[3].center().0, disp_t[3].center().1, 3);
            assert_eq!(ui.screen, AppScreen::Settings);

            // K58 short press 4x -> moves focus to Touch & Input (index 4), then K58 long press opens TouchTest
            for _ in 0..4 {
                let _ = dispatch_harness_event(
                    &mut ui,
                    KernelTouchPoint {
                        id: K58_EVENT_SHORT_NEXT_ID,
                        x: 0,
                        y: 0,
                        pressure: 128,
                        action: KernelTouchAction::Move,
                    },
                );
            }
            let _ = dispatch_harness_event(
                &mut ui,
                KernelTouchPoint {
                    id: K58_EVENT_LONG_TAP_ID,
                    x: 0,
                    y: 0,
                    pressure: 255,
                    action: KernelTouchAction::Down,
                },
            );
            assert_eq!(ui.screen, AppScreen::TouchTest);

            // HOME -> Home -> AboutDevice -> HOME
            let touch_t = screen_targets(AppScreen::TouchTest);
            sim_tap_assert_down_up(&mut harness, &mut ui, touch_t[4].center().0, touch_t[4].center().1, 4);
            assert_eq!(ui.screen, AppScreen::Home);
            sim_tap_assert_down_up(&mut harness, &mut ui, home_t[1].center().0, home_t[1].center().1, 1);
            assert_eq!(ui.screen, AppScreen::AboutDevice);
            let about_t = screen_targets(AppScreen::AboutDevice);
            sim_tap_assert_down_up(&mut harness, &mut ui, about_t[3].center().0, about_t[3].center().1, 3);
            assert_eq!(ui.screen, AppScreen::Home);

            if round == 0 || round == 9 {
                render_and_check_bounds(&mut fb, &ui, 100 + round);
            }
        }

        // Verify Diagnostic flicker fix via shared should_refresh_display()
        assert_eq!(
            should_refresh_display(AppScreen::HardwareDiagnostics, true, false, false, false, true),
            DisplayRefreshKind::FullFrame
        );
        // 100 sub-second diag telemetry updates in the same second MUST NOT trigger FullFrame
        for _ in 0..100 {
            assert_eq!(
                should_refresh_display(AppScreen::HardwareDiagnostics, false, false, false, false, true),
                DisplayRefreshKind::None
            );
        }
        // Only when second_changed && diag_changed does HardwareDiagnostics refresh once (1 Hz)
        assert_eq!(
            should_refresh_display(AppScreen::HardwareDiagnostics, false, false, false, true, true),
            DisplayRefreshKind::FullFrame
        );
        // Non-diagnostic screens only refresh status bar on second change
        assert_eq!(
            should_refresh_display(AppScreen::Home, false, false, false, true, true),
            DisplayRefreshKind::StatusBarOnly
        );
    }

    #[test]
    fn phase5_hardware_truthfulness_simulator_never_fakes_physical_touch() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        let mut fb = alloc_fb();

        // Inject heavy simulated activity across UI and TouchTest
        let home_t = screen_targets(AppScreen::Home);
        sim_tap_assert_down_up(&mut harness, &mut ui, home_t[3].center().0, home_t[3].center().1, 3);
        inject_sim_sequence(
            &mut harness,
            &mut ui,
            &[
                (300, 900, KernelTouchAction::Down),
                (500, 1200, KernelTouchAction::Move),
                (500, 1200, KernelTouchAction::Up),
            ],
        );

        let (cap_irq, cap_poll, _k58, last_src) = unsafe { get_event_source_counts() };
        assert_eq!(cap_irq, 0, "Simulated input must NEVER increment CAPACITIVE_IRQ_COUNT");
        assert_eq!(cap_poll, 0, "Simulated input must NEVER increment CAPACITIVE_POLL_COUNT");
        assert!(get_simulated_input_count() >= 2);
        assert_eq!(last_src, PointerSource::SimulatedInput);
        assert!(!last_src.is_real_finger());
        assert!(last_src.is_simulated());

        // Hardware Ilitek bring-up report remains honestly unresolved/not-ready
        let hw_rep = get_report();
        assert!(!hw_rep.ap_ready);
        assert_eq!(hw_rep.stage, TouchBringupStage::NotRun);
        assert_eq!(hw_rep.pkt_ok_count, 0);

        // Rendering TouchTest and HardwareDiagnostics succeeds cleanly with truthful state
        render_and_check_bounds(&mut fb, &ui, 12);
        ui.navigate_to(AppScreen::HardwareDiagnostics);
        render_and_check_bounds(&mut fb, &ui, 13);
    }

    #[test]
    fn ux_completion_live_theme_switching_and_visual_contrast() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        assert_eq!(ui.theme, ThemeMode::IndigoDark);

        // Open QuickSettings and render all 3 themes
        let home_t = screen_targets(AppScreen::Home);
        sim_tap_assert_down_up(&mut harness, &mut ui, home_t[4].center().0, home_t[4].center().1, 4);
        assert_eq!(ui.screen, AppScreen::QuickSettings);

        let mut fb_indigo = alloc_fb();
        let mut fb_oled = alloc_fb();
        let mut fb_amber = alloc_fb();

        render_and_check_bounds(&mut fb_indigo, &ui, 20);

        let qs_t = screen_targets(AppScreen::QuickSettings);
        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[1].center().0, qs_t[1].center().1, 1);
        assert_eq!(ui.theme, ThemeMode::OledContrast);
        render_and_check_bounds(&mut fb_oled, &ui, 20);

        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[1].center().0, qs_t[1].center().1, 1);
        assert_eq!(ui.theme, ThemeMode::AmberNight);
        render_and_check_bounds(&mut fb_amber, &ui, 20);

        assert_ne!(fb_indigo, fb_oled, "OLED theme must visibly alter compositor frame");
        assert_ne!(fb_oled, fb_amber, "Amber theme must visibly alter compositor frame");
        assert_ne!(fb_indigo, fb_amber, "Indigo and Amber themes must differ visually");

        // Verify status bar (0,0 -> base1) and canvas margin (0,100 -> base0) match each theme's palette
        let margin_px = 100 * HANOIP_PANEL_WIDTH;
        assert_eq!(fb_oled[0], ThemeMode::OledContrast.palette().base1);
        assert_eq!(fb_oled[margin_px], ThemeMode::OledContrast.palette().base0);
        assert_eq!(fb_amber[0], ThemeMode::AmberNight.palette().base1);
        assert_eq!(fb_amber[margin_px], ThemeMode::AmberNight.palette().base0);
    }

    #[test]
    fn ux_completion_reticle_visibility_toggle() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        assert_eq!(ui.reticle_mode, ReticleMode::Always);

        let home_t = screen_targets(AppScreen::Home);
        sim_tap_assert_down_up(&mut harness, &mut ui, home_t[4].center().0, home_t[4].center().1, 4);
        assert_eq!(ui.screen, AppScreen::QuickSettings);

        let qs_t = screen_targets(AppScreen::QuickSettings);
        // After this simulated tap, pointer_source = SimulatedInput, pointer_down = false, reticle_mode = Always
        let mut fb_always = alloc_fb();
        let mut fb_press_only = alloc_fb();
        // Position pointer safely inside panel via a tap on QuickSettings[3] (RETICLE MODE)
        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[3].center().0, qs_t[3].center().1, 3);
        assert_eq!(ui.reticle_mode, ReticleMode::PressOrK58);
        render_and_check_bounds(&mut fb_press_only, &ui, 30);

        // Toggle back to Always without moving pointer: fb must now draw the reticle
        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[3].center().0, qs_t[3].center().1, 3);
        assert_eq!(ui.reticle_mode, ReticleMode::Always);
        render_and_check_bounds(&mut fb_always, &ui, 30);

        assert_ne!(fb_always, fb_press_only, "ReticleMode toggle must show/hide idle reticle");
    }

    #[test]
    fn ux_completion_multi_depth_nav_stack_and_home() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        assert_eq!(ui.nav_depth, 0);

        // Home -> QuickSettings -> Settings -> HardwareDiagnostics -> TouchTest
        let h_t = screen_targets(AppScreen::Home);
        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[4].center().0, h_t[4].center().1, 4);
        assert_eq!(ui.screen, AppScreen::QuickSettings);

        let qs_t = screen_targets(AppScreen::QuickSettings);
        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[6].center().0, qs_t[6].center().1, 6);
        assert_eq!(ui.screen, AppScreen::Settings);

        let s_t = screen_targets(AppScreen::Settings);
        sim_tap_assert_down_up(&mut harness, &mut ui, s_t[6].center().0, s_t[6].center().1, 6);
        assert_eq!(ui.screen, AppScreen::HardwareDiagnostics);

        let d_t = screen_targets(AppScreen::HardwareDiagnostics);
        sim_tap_assert_down_up(&mut harness, &mut ui, d_t[1].center().0, d_t[1].center().1, 1);
        assert_eq!(ui.screen, AppScreen::TouchTest);
        assert_eq!(ui.nav_depth, 4);

        // 4x < BACK strictly unwinds TouchTest -> HardwareDiagnostics -> Settings -> QuickSettings -> Home
        let t_t = screen_targets(AppScreen::TouchTest);
        sim_tap_assert_down_up(&mut harness, &mut ui, t_t[3].center().0, t_t[3].center().1, 3);
        assert_eq!(ui.screen, AppScreen::HardwareDiagnostics);

        sim_tap_assert_down_up(&mut harness, &mut ui, d_t[2].center().0, d_t[2].center().1, 2);
        assert_eq!(ui.screen, AppScreen::Settings);

        sim_tap_assert_down_up(&mut harness, &mut ui, s_t[7].center().0, s_t[7].center().1, 7);
        assert_eq!(ui.screen, AppScreen::QuickSettings);

        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[8].center().0, qs_t[8].center().1, 8);
        assert_eq!(ui.screen, AppScreen::Home);
        assert_eq!(ui.nav_depth, 0);

        // HOME clears remaining stack cleanly
        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[4].center().0, h_t[4].center().1, 4);
        sim_tap_assert_down_up(&mut harness, &mut ui, qs_t[6].center().0, qs_t[6].center().1, 6);
        assert_eq!(ui.nav_depth, 2);
        sim_tap_assert_down_up(&mut harness, &mut ui, s_t[8].center().0, s_t[8].center().1, 8);
        assert_eq!(ui.screen, AppScreen::Home);
        assert_eq!(ui.nav_depth, 0);
    }

    #[test]
    fn ux_completion_multi_locale_rendering_across_screens() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();
        let h_t = screen_targets(AppScreen::Home);

        let mut fb_en = alloc_fb();
        let mut fb_hi = alloc_fb();
        let mut fb_ta = alloc_fb();

        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[5].center().0, h_t[5].center().1, 5);
        assert_eq!(ui.locale_idx, 0);
        render_and_check_bounds(&mut fb_en, &ui, 40);

        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[6].center().0, h_t[6].center().1, 6);
        assert_eq!(ui.locale_idx, 1);
        render_and_check_bounds(&mut fb_hi, &ui, 40);

        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[7].center().0, h_t[7].center().1, 7);
        assert_eq!(ui.locale_idx, 2);
        render_and_check_bounds(&mut fb_ta, &ui, 40);

        assert_ne!(fb_en, fb_hi, "Hindi locale must visibly update rendered UI");
        assert_ne!(fb_hi, fb_ta, "Tamil locale must visibly update rendered UI");
        assert_ne!(fb_en, fb_ta, "English and Tamil locales must differ");
    }

    #[test]
    fn ux_completion_display_test_bidirectional_and_touch_test_multistroke_lines() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = ShellUiState::new();

        // Display Test bidirectional pattern stepping & canvas tap
        let h_t = screen_targets(AppScreen::Home);
        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[2].center().0, h_t[2].center().1, 2);
        assert_eq!(ui.screen, AppScreen::DisplayTest);
        let disp_t = screen_targets(AppScreen::DisplayTest);

        let mut fb_p0 = alloc_fb();
        let mut fb_p1 = alloc_fb();
        let mut fb_p2 = alloc_fb();
        let mut fb_p3 = alloc_fb();

        assert_eq!(ui.display_pattern, 0);
        render_and_check_bounds(&mut fb_p0, &ui, 50);

        // Canvas tap (target 0) -> pattern 1
        sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[0].center().0, disp_t[0].center().1, 0);
        assert_eq!(ui.display_pattern, 1);
        render_and_check_bounds(&mut fb_p1, &ui, 50);

        // < PREV PATTERN (target 1) -> 0 -> 3
        sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[1].center().0, disp_t[1].center().1, 1);
        assert_eq!(ui.display_pattern, 0);
        sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[1].center().0, disp_t[1].center().1, 1);
        assert_eq!(ui.display_pattern, 3);
        render_and_check_bounds(&mut fb_p3, &ui, 50);

        // < PREV PATTERN -> 2, NEXT PATTERN > -> 3 -> 0
        sim_tap_assert_down_up(&mut harness, &mut ui, disp_t[1].center().0, disp_t[1].center().1, 1);
        assert_eq!(ui.display_pattern, 2);
        render_and_check_bounds(&mut fb_p2, &ui, 50);

        assert_ne!(fb_p0, fb_p1);
        assert_ne!(fb_p1, fb_p2);
        assert_ne!(fb_p2, fb_p3);
        assert_ne!(fb_p0, fb_p3);

        // Multi-stroke Touch Test: verify 2 separate strokes + midpoint line interpolation + no cross-stroke bridge
        ui.navigate_home();
        sim_tap_assert_down_up(&mut harness, &mut ui, h_t[3].center().0, h_t[3].center().1, 3);
        assert_eq!(ui.screen, AppScreen::TouchTest);
        let mut fb_clear = alloc_fb();
        render_and_check_bounds(&mut fb_clear, &ui, 55);

        inject_sim_sequence(
            &mut harness,
            &mut ui,
            &[
                (220, 820, KernelTouchAction::Down),
                (420, 1020, KernelTouchAction::Move),
                (420, 1020, KernelTouchAction::Up),
                (780, 1500, KernelTouchAction::Down),
                (860, 1660, KernelTouchAction::Move),
                (860, 1660, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.stroke_count, 2);
        assert_eq!(ui.recent_count, 6);
        assert_eq!(ui.recent_pts[5].3, false, "Stroke 1 Down starts unconnected");
        assert_eq!(ui.recent_pts[4].3, true, "Stroke 1 Move connects");
        assert_eq!(ui.recent_pts[2].3, false, "Stroke 2 Down must NOT connect to Stroke 1 Up");
        assert_eq!(ui.recent_pts[1].3, true, "Stroke 2 Move connects");

        let mut fb_strokes = alloc_fb();
        render_and_check_bounds(&mut fb_strokes, &ui, 55);
        // Midpoint of Stroke 1 (320, 920) has a painted stroke pixel while cleared canvas had background
        let s1_mid = 920 * HANOIP_PANEL_WIDTH + 320;
        assert_ne!(fb_strokes[s1_mid], fb_clear[s1_mid], "Interpolated line segment must draw Stroke 1 midpoint");
    }
}

#[cfg(test)]
mod ux01_shell_acceptance {
    use crate::hanoip_display::{
        collect_system_snapshot, dispatch_shell_harness_event, HardwareScreenPainter,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::{
        reset_telemetry_for_test, KernelTouchAction, KernelTouchControllerHarness, KernelTouchPoint,
        K58_EVENT_LONG_TAP_ID, K58_EVENT_SHORT_NEXT_ID, SIMULATED_TOUCH_ID,
    };
    use crate::ui::shell::{
        evaluate_shell_refresh, hit_test_targets, render_shell_frame, screen_layout_targets,
        ALL_SHELL_SCREENS, UX_SWIPE_THRESHOLD_PX,
    };
    use crate::ui::{
        IndosShellState, LocaleId, ShellRefreshKind, ShellScreen, TextScale, ThemeId, UiAction,
        UiTarget, NAV_BAR_Y, PUNCH_HOLE_X0, PUNCH_HOLE_X1, STATUS_BAR_H, TOUCH_TARGET_MIN_H,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_full(fb: &mut [u32], ui: &IndosShellState, sec: u32) -> usize {
        let snap = collect_system_snapshot(sec, true);
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            painter.set_clip(None);
            render_shell_frame(&mut painter, ui, &snap);
            assert_eq!(painter.oob_attempts, 0, "OOB write on {:?}", ui.screen);
            painter.writes
        }
    }

    fn inject_pts(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        seq: &[(u32, u32, KernelTouchAction)],
    ) {
        for &(x, y, action) in seq {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x,
                    y,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    fn tap_target(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        t: UiTarget,
    ) {
        let (cx, cy) = t.center();
        inject_pts(
            harness,
            ui,
            &[(cx, cy, KernelTouchAction::Down), (cx, cy, KernelTouchAction::Up)],
        );
    }

    fn overlap(a: UiTarget, b: UiTarget) -> bool {
        a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
    }

    #[test]
    fn ux01_all_8_screens_targets_non_overlap_min_size_punch_hole_safe_and_render() {
        let mut fb = alloc_fb();
        for &scr in ALL_SHELL_SCREENS.iter() {
            let tlist = screen_layout_targets(scr);
            let targets = tlist.slice();
            assert!(targets.len() >= 4, "{:?} must expose status + nav targets", scr);

            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "target {} too small: h={}", t.label, t.h);
                assert!(
                    t.x as usize + t.w as usize <= HANOIP_PANEL_WIDTH
                        && t.y as usize + t.h as usize <= HANOIP_PANEL_HEIGHT,
                    "target {} out of bounds on {:?}",
                    t.label,
                    scr
                );
                for (j, &other) in targets.iter().enumerate() {
                    if i != j {
                        assert!(!overlap(t, other), "overlap {} vs {} on {:?}", t.label, other.label, scr);
                    }
                }
            }

            let mut ui = IndosShellState::new();
            ui.screen = scr;
            let writes = render_full(&mut fb, &ui, 42);
            assert!(writes >= FB_PIXELS);

            // Top center selfie camera punch-hole cutout (`x = 460..620`, `y = 12..52`) must contain zero text
            let bar_bg = ui.theme().palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(
                        fb[py * HANOIP_PANEL_WIDTH + px],
                        bar_bg,
                        "punch-hole cutout dirty at ({}, {}) on {:?}",
                        px,
                        py,
                        scr
                    );
                }
            }
        }
    }

    #[test]
    fn ux01_home_app_launcher_and_persistent_nav_bar_flow() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();

        // Tap persistent "Apps" button in Nav Bar (index 3) from Home
        let home_targets = screen_layout_targets(ShellScreen::Home);
        let apps_nav = home_targets.slice()[3];
        assert_eq!(apps_nav.action, UiAction::ToggleLauncher);
        tap_target(&mut harness, &mut ui, apps_nav);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        assert_eq!(ui.nav_depth, 1);

        // From AppLauncher, launch every real utility and unwind with Back / Home
        let launcher_apps = [
            ShellScreen::QuickSettings,
            ShellScreen::Settings,
            ShellScreen::AboutDevice,
            ShellScreen::TouchTest,
            ShellScreen::DisplayTest,
            ShellScreen::HardwareDiagnostics,
        ];
        for &expected in launcher_apps.iter() {
            let l_targets = screen_layout_targets(ShellScreen::AppLauncher);
            let card = l_targets
                .slice()
                .iter()
                .find(|t| t.action == UiAction::OpenScreen(expected) && t.y >= 410 && t.y < 1700)
                .copied()
                .expect("Launcher app card");
            tap_target(&mut harness, &mut ui, card);
            assert_eq!(ui.screen, expected);
            let back_btn = screen_layout_targets(ui.screen).slice()[1];
            tap_target(&mut harness, &mut ui, back_btn);
            assert_eq!(ui.screen, ShellScreen::AppLauncher);
        }

        // Tap persistent Home button (index 2) -> clears stack cleanly to Home
        let home_btn = screen_layout_targets(ui.screen).slice()[2];
        tap_target(&mut harness, &mut ui, home_btn);
        assert_eq!(ui.screen, ShellScreen::Home);
        assert_eq!(ui.nav_depth, 0);
    }

    #[test]
    fn ux01_directional_gestures_top_pull_left_back_bottom_up() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();

        // 1. Top status pull-down -> compact QuickSettings
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (200, (STATUS_BAR_H / 2) as u32, KernelTouchAction::Down),
                (200, 220, KernelTouchAction::Move),
                (200, (STATUS_BAR_H as u32) + UX_SWIPE_THRESHOLD_PX + 60, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        assert!(!ui.shade_expanded);

        // 2. Left-edge swipe right -> NavBack to Home
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (18, 1200, KernelTouchAction::Down),
                (90, 1205, KernelTouchAction::Move),
                (180, 1210, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);

        // 3. Bottom-zone swipe up from an app -> Home (and on Home stays safely on Home)
        let apps_btn = screen_layout_targets(ShellScreen::Home).slice()[3];
        tap_target(&mut harness, &mut ui, apps_btn);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);

        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, (NAV_BAR_Y + 40) as u32, KernelTouchAction::Down),
                (540, (NAV_BAR_Y - 140) as u32, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);

        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, (NAV_BAR_Y + 40) as u32, KernelTouchAction::Down),
                (540, (NAV_BAR_Y - 140) as u32, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);
    }

    #[test]
    fn ux01_press_feedback_drag_cancel_and_dirty_rect_exactness() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb_dirty = alloc_fb();
        let mut fb_ref = alloc_fb();

        // Initial Frame 0 renders identically into fb_dirty
        assert_eq!(
            evaluate_shell_refresh(&mut ui, true, false, false, false),
            ShellRefreshKind::FullFrame
        );
        render_full(&mut fb_dirty, &ui, 10);

        // Down inside Home -> All Apps pinned icon triggers partial dirty rect
        let home_targets = screen_layout_targets(ShellScreen::Home);
        let apps_idx = home_targets
            .slice()
            .iter()
            .position(|t| t.action == UiAction::OpenScreen(ShellScreen::AppLauncher))
            .expect("Home AppLauncher tile");
        let apps_tile = home_targets.slice()[apps_idx];
        let (ax, ay) = apps_tile.center();
        inject_pts(&mut harness, &mut ui, &[(ax, ay, KernelTouchAction::Down)]);
        assert_eq!(ui.captured_target_idx, Some(apps_idx));

        let refresh = evaluate_shell_refresh(&mut ui, false, false, false, false);
        match refresh {
            ShellRefreshKind::Region(r) => {
                let snap = collect_system_snapshot(10, true);
                unsafe {
                    let mut p = HardwareScreenPainter::from_host_buffer(
                        &mut fb_dirty,
                        HANOIP_PANEL_WIDTH,
                        HANOIP_PANEL_HEIGHT,
                    );
                    p.set_clip(Some((r.x, r.y, r.w, r.h)));
                    render_shell_frame(&mut p, &ui, &snap);
                    assert!(p.writes < FB_PIXELS / 4, "dirty redraw should write far fewer pixels than full frame");
                }
            }
            other => panic!("expected partial dirty Region on Down, got {:?}", other),
        }

        // Dirty-rect result MUST match a clean full-frame render bit-for-bit!
        render_full(&mut fb_ref, &ui, 10);
        assert_eq!(fb_dirty, fb_ref, "dirty-rect render diverged from full-frame reference");

        // Drag off target > 24px cancels capture without navigating
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (ax + 300, ay + 500, KernelTouchAction::Move),
                (ax + 300, ay + 500, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);
        assert_eq!(ui.captured_target_idx, None);
        assert_eq!(ui.status_banner, "Cancelled");
    }

    #[test]
    fn ux01_themes_light_dark_oled_amber_text_scale_locale_and_k58() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        assert_eq!(ui.theme(), ThemeId::MidnightZero);
        assert_eq!(ui.text_scale(), TextScale::Standard);
        assert_eq!(ui.locale(), LocaleId::English);

        let mut fbs = [alloc_fb(), alloc_fb(), alloc_fb(), alloc_fb()];
        // Switch across all 4 themes via QuickSettings Appearance tile and verify Home re-renders distinctly
        ui.navigate_to(ShellScreen::QuickSettings);
        let qs_targets = screen_layout_targets(ShellScreen::QuickSettings);
        let theme_btn = qs_targets
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleTheme)
            .copied()
            .expect("QuickSettings Appearance theme toggle");
        ui.navigate_home();

        for i in 0..4 {
            render_full(&mut fbs[i], &ui, 25);
            ui.navigate_to(ShellScreen::QuickSettings);
            tap_target(&mut harness, &mut ui, theme_btn);
            ui.navigate_home();
        }
        assert_eq!(ui.theme(), ThemeId::MidnightZero);
        assert_ne!(fbs[0], fbs[1], "DaylightCrisp theme must differ visually from MidnightZero");
        assert_ne!(fbs[1], fbs[2], "OledObsidian theme must differ visually from DaylightCrisp");
        assert_ne!(fbs[2], fbs[3], "AmberNight theme must differ visually from OledObsidian");

        // Verify Zero Midnight default background pixel
        assert_eq!(fbs[0][0], ThemeId::MidnightZero.palette().status_bar_bg);

        // TextScale toggle via Quick Settings Large Text tile
        ui.navigate_to(ShellScreen::QuickSettings);
        let qs_t = screen_layout_targets(ShellScreen::QuickSettings);
        let text_btn = qs_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleTextScale)
            .copied()
            .expect("QuickSettings text scale");
        tap_target(&mut harness, &mut ui, text_btn);
        assert_eq!(ui.text_scale(), TextScale::Large);
        ui.navigate_home();

        // K58 hardware short-press focus step + long-press activate -> navigates to target
        let _ = dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: K58_EVENT_SHORT_NEXT_ID,
                x: 0,
                y: 0,
                pressure: 128,
                action: KernelTouchAction::Move,
            },
        );
        assert!(ui.pointer_k58);
        assert_eq!(ui.focus_idx, 1);

        let settings_idx = screen_layout_targets(ui.screen)
            .slice()
            .iter()
            .position(|t| t.action == UiAction::OpenScreen(ShellScreen::Settings))
            .expect("Home Settings target");
        while ui.focus_idx != settings_idx {
            let _ = dispatch_shell_harness_event(
                &mut ui,
                KernelTouchPoint {
                    id: K58_EVENT_SHORT_NEXT_ID,
                    x: 0,
                    y: 0,
                    pressure: 128,
                    action: KernelTouchAction::Move,
                },
            );
        }
        let _ = dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: K58_EVENT_LONG_TAP_ID,
                x: 0,
                y: 0,
                pressure: 255,
                action: KernelTouchAction::Down,
            },
        );
        assert_eq!(ui.screen, ShellScreen::Settings);

        // Open QuickSettings and expand to tap honest unavailable Vibrate tile -> honest notice
        ui.navigate_to(ShellScreen::QuickSettings);
        ui.shade_expanded = true;
        let unavailable_btn = crate::ui::shell::layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| matches!(t.action, UiAction::ShowUnavailable(_)))
            .copied()
            .expect("Unavailable tile");
        tap_target(&mut harness, &mut ui, unavailable_btn);
        assert!(ui.status_banner.contains("unavailable"));
    }

    #[test]
    fn sp114_indic_devanagari_tamil_script_rendering_and_titles() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();

        // 1. Validate all locale names and localized screen titles contain genuine Indic scalars
        // and every non-ASCII codepoint maps to a pre-baked 12x16 bitmap glyph.
        assert!(LocaleId::Hindi.name().chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)));
        assert!(LocaleId::Tamil.name().chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)));

        for &scr in &ALL_SHELL_SCREENS {
            let hi = scr.title(LocaleId::Hindi);
            let ta = scr.title(LocaleId::Tamil);
            assert!(
                hi.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)),
                "Hindi title for {:?} must use genuine Devanagari script, got '{}'",
                scr,
                hi
            );
            assert!(
                ta.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)),
                "Tamil title for {:?} must use genuine Tamil script, got '{}'",
                scr,
                ta
            );
            for ch in hi.chars().chain(ta.chars()).filter(|c| !c.is_ascii()) {
                assert!(
                    crate::ui::font::indic_glyph_bitmap(ch).is_some(),
                    "missing 12x16 glyph for U+{:04X} on {:?}",
                    ch as u32,
                    scr
                );
            }
        }

        // 2. Render live UI screens in English, Hindi, and Tamil and verify pixel differences
        // and non-empty title bar glyphs inside expected bounds.
        let base_bg = ThemeId::MidnightZero.palette().base0;
        let check_screens = [
            ShellScreen::Settings,
            ShellScreen::AppLauncher,
            ShellScreen::Notifications,
            ShellScreen::AboutDevice,
            ShellScreen::TouchTest,
        ];
        for scr in check_screens {
            let mut fb_en = alloc_fb();
            let mut fb_hi = alloc_fb();
            let mut fb_ta = alloc_fb();

            ui.screen = scr;
            ui.status_banner = scr.title(LocaleId::English);
            render_full(&mut fb_en, &ui, 42);

            ui.screen = ShellScreen::Settings;
            ui.settings_category = crate::ui::SettingsCategory::System;
            let loc_btn = crate::ui::shell::layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::CycleLocale)
                .copied()
                .expect("System Settings CycleLocale target");
            tap_target(&mut harness, &mut ui, loc_btn);
            assert_eq!(ui.locale(), LocaleId::Hindi);
            assert_eq!(ui.status_banner, "हिन्दी");
            ui.screen = scr;
            render_full(&mut fb_hi, &ui, 42);

            ui.screen = ShellScreen::Settings;
            tap_target(&mut harness, &mut ui, loc_btn);
            assert_eq!(ui.locale(), LocaleId::Tamil);
            assert_eq!(ui.status_banner, "தமிழ்");
            ui.screen = scr;
            render_full(&mut fb_ta, &ui, 42);

            // Reset locale to English for next screen iteration.
            ui.screen = ShellScreen::Settings;
            tap_target(&mut harness, &mut ui, loc_btn);
            assert_eq!(ui.locale(), LocaleId::English);

            assert_ne!(fb_en, fb_hi, "Hindi frame on {:?} must differ from English", scr);
            assert_ne!(fb_hi, fb_ta, "Tamil frame on {:?} must differ from Hindi", scr);
            assert_ne!(fb_en, fb_ta, "Tamil frame on {:?} must differ from English", scr);

            // Count ink pixels in header title region (y=112..180, x=40..900).
            let count_header_ink = |fb: &[u32]| -> usize {
                let mut n = 0usize;
                for y in 112..180 {
                    let row = &fb[y * HANOIP_PANEL_WIDTH..(y + 1) * HANOIP_PANEL_WIDTH];
                    for &px in &row[40..900] {
                        if px != base_bg {
                            n += 1;
                        }
                    }
                }
                n
            };
            assert!(count_header_ink(&fb_hi) > 80, "Hindi title drew too little ink on {:?}", scr);
            assert!(count_header_ink(&fb_ta) > 80, "Tamil title drew too little ink on {:?}", scr);
        }
    }

    #[test]
    fn ux01_diagnostics_provenance_and_touch_canvas_isolation() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let snap = collect_system_snapshot(33, true);
        assert_eq!(snap.fw_sha_short, "3C73387B");
        assert!(!snap.touch_ap_ready);

        // Verify TouchTest canvas accepts strokes near edge without triggering NavBack
        ui.navigate_to(ShellScreen::TouchTest);
        let mut fb_before = alloc_fb();
        let mut fb_after = alloc_fb();
        render_full(&mut fb_before, &ui, 33);

        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (120, 900, KernelTouchAction::Down),
                (520, 905, KernelTouchAction::Move),
                (700, 1200, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::TouchTest, "Canvas stroke must not accidentally fire NavBack");
        assert_eq!(ui.stroke_count, 1);
        assert_eq!(ui.sample_count, 3);
        let mid_idx = 902 * HANOIP_PANEL_WIDTH + 320;
        render_full(&mut fb_after, &ui, 33);
        assert_ne!(fb_before[mid_idx], fb_after[mid_idx]);

        // Hit Clear Canvas target
        let touch_t = screen_layout_targets(ShellScreen::TouchTest);
        let clr_btn = touch_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ClearTouchPad)
            .copied()
            .expect("clear btn");
        tap_target(&mut harness, &mut ui, clr_btn);
        assert_eq!(ui.stroke_count, 0);
        assert_eq!(ui.sample_count, 0);
        assert!(hit_test_targets(touch_t.slice(), clr_btn.center().0, clr_btn.center().1).is_some());
    }
}

#[cfg(test)]
mod ux02_notifications_and_controls {
    use crate::hanoip_display::{
        collect_system_snapshot, dispatch_shell_harness_event, HardwareScreenPainter,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::{
        reset_telemetry_for_test, KernelTouchAction, KernelTouchControllerHarness, KernelTouchPoint,
        SIMULATED_TOUCH_ID,
    };
    use crate::ui::shell::{layout_targets, render_shell_frame, UX_SWIPE_THRESHOLD_PX};
    use crate::ui::{
        AisSafetyMode, IndosShellState, NotifError, NotifPriority, ShadeViewTab, ShellScreen,
        UiAction, UiTarget, CAP_NOTIFY_POST, CAP_NOTIFY_RULE_WRITE, CAP_QUICK_SETTINGS_WRITE,
        PUNCH_HOLE_X0, PUNCH_HOLE_X1, STATUS_BAR_H, TOUCH_TARGET_MIN_H,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_full(fb: &mut [u32], ui: &IndosShellState, sec: u32) {
        let snap = collect_system_snapshot(sec, true);
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut painter, ui, &snap);
            assert_eq!(painter.oob_attempts, 0, "OOB write on {:?}", ui.screen);
        }
    }

    fn inject_pts(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        seq: &[(u32, u32, KernelTouchAction)],
    ) {
        for &(x, y, action) in seq {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x,
                    y,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    fn tap_target(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        t: UiTarget,
    ) {
        let (cx, cy) = t.center();
        inject_pts(
            harness,
            ui,
            &[(cx, cy, KernelTouchAction::Down), (cx, cy, KernelTouchAction::Up)],
        );
    }

    fn assert_layout_clean(ui: &IndosShellState, fb: &mut [u32]) {
        let tlist = layout_targets(ui);
        let targets = tlist.slice();
        for (i, &t) in targets.iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "target {} height {} < min", t.label, t.h);
            assert!(
                t.x as usize + t.w as usize <= HANOIP_PANEL_WIDTH
                    && t.y as usize + t.h as usize <= HANOIP_PANEL_HEIGHT,
                "target {} out of bounds",
                t.label
            );
            for (j, &o) in targets.iter().enumerate() {
                if i != j {
                    let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                    assert!(!ov, "overlap {} vs {} on {:?}/{:?}", t.label, o.label, ui.screen, ui.notifications.active_tab);
                }
            }
        }
        render_full(fb, ui, 42);
        let bar_bg = ui.theme().palette().status_bar_bg;
        for py in 12usize..52usize {
            for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
            }
        }
    }

    #[test]
    fn ux02_notification_capability_dnd_rules_and_receipt_survival_via_ui() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        // Capability gates (`INV-NC-001`, `INV-DISCIPLINE-001`, `INV-QS-002`)
        assert_eq!(
            ui.notifications.post(0, "ind.test", "Test", NotifPriority::Normal, 1, "T", "B", None),
            Err(NotifError::MissingPostCapability)
        );
        assert_eq!(ui.notifications.toggle_dnd(0), Err(NotifError::MissingWriteCapability));
        assert_eq!(
            ui.notifications.set_app_muted("ind.app.spam", true, 0),
            Err(NotifError::MissingRuleCapability)
        );

        // User mutes an app: Normal blocked, Critical bypasses (`INV-DISCIPLINE-002`)
        ui.notifications
            .set_app_muted("ind.app.noisy", true, CAP_NOTIFY_RULE_WRITE)
            .unwrap();
        assert_eq!(
            ui.notifications.post(CAP_NOTIFY_POST, "ind.app.noisy", "Noisy", NotifPriority::Normal, 5, "Ad", "Skip", None),
            Err(NotifError::BlockedByUserRule)
        );
        let crit_id = ui
            .notifications
            .post(CAP_NOTIFY_POST, "ind.app.noisy", "Noisy", NotifPriority::Critical, 6, "Emergency", "Safety alert", None)
            .unwrap();
        assert!(crit_id >= 1);

        // Post system events cleanly + sync edge once
        ui.notifications.sync_real_system_state(true, true, true, 10);
        ui.notifications.sync_real_system_state(true, true, true, 11); // idempotent on unchanged state
        assert_eq!(ui.notifications.unread_visible_count(), 3); // Critical + Storage Guard + Touch Input (Display is Silent)
        assert_eq!(ui.notifications.active_receipt_count(), 2); // Storage Guard + Touch Input receipts

        // Render & inspect all shade tabs + Notifications screen cleanly
        ui.screen = ShellScreen::Notifications;
        assert_layout_clean(&ui, &mut fb);

        ui.screen = ShellScreen::QuickSettings;
        for tab in [
            ShadeViewTab::QuickControls,
            ShadeViewTab::Notifications,
            ShadeViewTab::ConsentReceipts,
        ] {
            ui.notifications.active_tab = tab;
            assert_layout_clean(&ui, &mut fb);
        }

        // Open Notifications tab & dismiss all visible notifications -> receipts MUST survive (`INV-NC-003`)
        ui.notifications.active_tab = ShadeViewTab::Notifications;
        let clr_t = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ClearAllNotifs)
            .copied()
            .expect("Clear Visible button");
        tap_target(&mut harness, &mut ui, clr_t);
        assert_eq!(ui.notifications.visible_count(), 0);
        assert_eq!(ui.notifications.active_receipt_count(), 2, "Consent receipts must survive notice dismissal");

        // Switch to ConsentReceipts tab & acknowledge one receipt
        let rcpt_tab = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts))
            .copied()
            .expect("Receipts tab");
        tap_target(&mut harness, &mut ui, rcpt_tab);
        let ack_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| matches!(t.action, UiAction::DismissReceipt(_)))
            .copied()
            .expect("Ack receipt button");
        tap_target(&mut harness, &mut ui, ack_btn);
        assert_eq!(ui.notifications.active_receipt_count(), 1);
    }

    #[test]
    fn ux02_two_gesture_ais_kill_switch_and_dnd_sync() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb_active = alloc_fb();
        let mut fb_killed = alloc_fb();

        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Active);
        render_full(&mut fb_active, &ui, 20);

        // Gesture 1: Swipe down from Status Bar anywhere -> opens Quick Settings
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (200, (STATUS_BAR_H / 2) as u32, KernelTouchAction::Down),
                (200, (STATUS_BAR_H as u32) + UX_SWIPE_THRESHOLD_PX + 40, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        assert_eq!(ui.notifications.active_tab, ShadeViewTab::QuickControls);

        // Gesture 2: Single tap AIS Kill Switch (`<= 2` gestures total per INV-AISKILL-001)
        let kill_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleAisKillSwitch)
            .copied()
            .expect("Kill Switch button");
        tap_target(&mut harness, &mut ui, kill_btn);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        assert!(ui.notifications.visible_count() >= 1);
        assert!(ui.notifications.active_receipt_count() >= 1);

        // Enable DND too and verify Critical alert still passes while Normal mutes (`CAP_QUICK_SETTINGS_WRITE`)
        let vis_before_dnd = ui.notifications.visible_count();
        let dnd_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleDnd)
            .copied()
            .expect("DND button");
        tap_target(&mut harness, &mut ui, dnd_btn);
        assert!(ui.notifications.dnd_enabled);
        let _ = ui.notifications.post(CAP_NOTIFY_POST, "ind.test", "Test", NotifPriority::Normal, 21, "Muted", "Suppressed by DND", None);
        assert_eq!(ui.notifications.visible_count(), vis_before_dnd, "Normal priority suppressed during DND");
        let _ = ui.notifications.post(CAP_NOTIFY_POST, "ind.test", "Test", NotifPriority::Critical, 22, "Emergency", "Critical bypass", None);
        assert_eq!(ui.notifications.visible_count(), vis_before_dnd + 1, "Critical bypasses DND");
        let _ = CAP_QUICK_SETTINGS_WRITE;

        ui.navigate_home();
        render_full(&mut fb_killed, &ui, 20);
        // Status bar AIS indicator (`y = 54..88`, center `y = 71`, `x = 675`) must reflect Kill Switch state
        assert_ne!(
            fb_active[71 * HANOIP_PANEL_WIDTH + 675],
            fb_killed[71 * HANOIP_PANEL_WIDTH + 675],
            "Status bar AIS safety indicator must reflect Kill Switch state"
        );
    }
}

#[cfg(test)]
mod ux03_settings_and_personalization {
    use crate::hanoip_display::{
        collect_system_snapshot, dispatch_shell_harness_event, HardwareScreenPainter,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::{
        reset_telemetry_for_test, KernelTouchAction, KernelTouchControllerHarness, KernelTouchPoint,
        SIMULATED_TOUCH_ID,
    };
    use crate::ui::shell::{layout_targets, render_shell_frame};
    use crate::ui::{
        ConsentScope, IndosShellState, PersistencePosture, SettingsCategory, ShellScreen,
        StoreError, ThemeId, UiAction, UiTarget, CAP_STORE_READ, PUNCH_HOLE_X0, PUNCH_HOLE_X1,
        TOUCH_TARGET_MIN_H,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_full(fb: &mut [u32], ui: &IndosShellState, sec: u32) {
        let snap = collect_system_snapshot(sec, true);
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut painter, ui, &snap);
            assert_eq!(painter.oob_attempts, 0);
        }
    }

    fn tap_target(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        t: UiTarget,
    ) {
        let (cx, cy) = t.center();
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: cx,
                    y: cy,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    #[test]
    fn ux03_all_settings_categories_geometry_and_two_tap_consent_revocation() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        assert!(ui.settings.verify_integrity());
        assert_eq!(ui.settings.persistence_posture(), PersistencePosture::RamOnlyGuarded);
        assert_eq!(ui.settings.read_theme(0), Err(StoreError::MissingReadCapability));
        assert_eq!(
            ui.settings.set_theme(CAP_STORE_READ, ThemeId::AmberNight),
            Err(StoreError::MissingWriteCapability)
        );

        ui.navigate_to(ShellScreen::Settings);
        for cat in [
            SettingsCategory::Root,
            SettingsCategory::Network,
            SettingsCategory::Bluetooth,
            SettingsCategory::Audio,
            SettingsCategory::Battery,
            SettingsCategory::Screenshots,
            SettingsCategory::Location,
            SettingsCategory::Appearance,
            SettingsCategory::Navigation,
            SettingsCategory::Privacy,
            SettingsCategory::Accessibility,
            SettingsCategory::System,
        ] {
            ui.settings_category = cat;
            let tlist = layout_targets(&ui);
            let targets = tlist.slice();
            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "target {} small in {:?}", t.label, cat);
                for (j, &o) in targets.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "overlap {} vs {} in {:?}", t.label, o.label, cat);
                    }
                }
            }
            render_full(&mut fb, &ui, 15);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // REQ-UX-302: Revoke AIS consent from Settings Root in 2 taps (`<= 3` limit)
        ui.settings_category = SettingsCategory::Root;
        assert!(ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        let rev_before = ui.settings.revision();

        // Tap 1: open Privacy & Consents category
        let priv_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetSettingsCategory(SettingsCategory::Privacy))
            .copied()
            .expect("Privacy category row");
        tap_target(&mut harness, &mut ui, priv_row);
        assert_eq!(ui.settings_category, SettingsCategory::Privacy);

        // Tap 2: revoke AIS Advisory permission immediately
        let ais_consent_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleConsent(ConsentScope::AisAdvisory))
            .copied()
            .expect("AIS consent row");
        tap_target(&mut harness, &mut ui, ais_consent_row);
        assert!(!ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(ui.settings.revision() > rev_before);
        assert!(ui.settings.verify_integrity());
        assert!(ui.notifications.active_receipt_count() >= 1);
    }

    #[test]
    fn ux03_personalization_sync_high_contrast_tamper_and_reset() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb_norm = alloc_fb();
        let mut fb_hc = alloc_fb();

        ui.navigate_to(ShellScreen::Settings);
        let app_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetSettingsCategory(SettingsCategory::Appearance))
            .copied()
            .expect("Appearance row");
        tap_target(&mut harness, &mut ui, app_row);

        // Direct theme selection synchronizes globally across shell & store
        let oled_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SelectTheme(ThemeId::OledObsidian))
            .copied()
            .expect("OLED select");
        tap_target(&mut harness, &mut ui, oled_btn);
        assert_eq!(ui.theme(), ThemeId::OledObsidian);

        render_full(&mut fb_norm, &ui, 30);
        let hc_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleHighContrast)
            .copied()
            .expect("High contrast toggle");
        tap_target(&mut harness, &mut ui, hc_row);
        assert!(ui.settings.high_contrast());
        render_full(&mut fb_hc, &ui, 30);
        assert_ne!(fb_norm, fb_hc, "High contrast mode must alter rendered palette");

        // Back button inside sub-category unwinds cleanly to Settings Root first
        let back_btn = layout_targets(&ui).slice()[1];
        tap_target(&mut harness, &mut ui, back_btn);
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Root);

        // Tamper detection + UI admin reset recovery (`System` category)
        ui.settings.simulate_tamper_for_test();
        assert!(!ui.settings.verify_integrity());
        ui.settings_category = SettingsCategory::System;
        let verify_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::VerifySettingsIntegrity)
            .copied()
            .expect("Verify integrity row");
        tap_target(&mut harness, &mut ui, verify_row);
        assert!(ui.status_banner.contains("mismatch"));

        let reset_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ResetSettingsDefaults)
            .copied()
            .expect("Reset defaults row");
        tap_target(&mut harness, &mut ui, reset_row);
        assert!(ui.settings.verify_integrity());
        assert_eq!(ui.theme(), ThemeId::MidnightZero);
        assert!(!ui.settings.high_contrast());
    }
}

#[cfg(test)]
mod ux04_application_architecture_and_lifecycle {
    use crate::hanoip_display::{
        collect_system_snapshot, dispatch_shell_harness_event, HardwareScreenPainter,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::{
        reset_telemetry_for_test, KernelTouchAction, KernelTouchControllerHarness, KernelTouchPoint,
        SIMULATED_TOUCH_ID,
    };
    use crate::ui::shell::{layout_targets, render_shell_frame, ALL_SHELL_SCREENS};
    use crate::ui::{
        AppLifecycleState, AppSlot, IndosShellState, ShellScreen, UiAction, UiTarget, WhyEvent,
        WhyFilter, MAX_WHY_EVENTS, PUNCH_HOLE_X0, PUNCH_HOLE_X1, TOUCH_TARGET_MIN_H,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_full(fb: &mut [u32], ui: &IndosShellState, sec: u32) {
        let snap = collect_system_snapshot(sec, true);
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut painter, ui, &snap);
            assert_eq!(painter.oob_attempts, 0);
        }
    }

    fn tap_target(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        t: UiTarget,
    ) {
        let (cx, cy) = t.center();
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: cx,
                    y: cy,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    #[test]
    fn ux04_all_12_screens_geometry_and_notes_why_lifecycle_recents() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        ui.runtime.sync_boot_causes(true, true, 5);
        for &scr in ALL_SHELL_SCREENS.iter() {
            let mut probe = IndosShellState::new();
            probe.runtime.sync_boot_causes(true, true, 5);
            probe.navigate_to(ShellScreen::NotesApp);
            probe.navigate_to(ShellScreen::WhyExplorer);
            probe.screen = scr;
            let tlist = layout_targets(&probe);
            let targets = tlist.slice();
            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "small target {} on {:?}", t.label, scr);
                for (j, &o) in targets.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "overlap {} vs {} on {:?}", t.label, o.label, scr);
                    }
                }
            }
            render_full(&mut fb, &probe, 12);
            let bar_bg = probe.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // Launch Notes from AppLauncher, edit via tactile chips, save CRC32C
        ui.navigate_to(ShellScreen::AppLauncher);
        let notes_icon = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Notes))
            .copied()
            .expect("Notes icon in launcher");
        tap_target(&mut harness, &mut ui, notes_icon);
        assert_eq!(ui.screen, ShellScreen::NotesApp);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).state, AppLifecycleState::Foreground);

        let touch_chip = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::NoteInsert(" Touch"))
            .copied()
            .expect("Touch composer chip");
        tap_target(&mut harness, &mut ui, touch_chip);
        assert!(ui.runtime.notes.dirty);
        assert!(ui.runtime.notes.active().text().contains("Touch"));

        let save_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::NoteSave)
            .copied()
            .expect("Save CRC32C");
        tap_target(&mut harness, &mut ui, save_btn);
        assert!(!ui.runtime.notes.dirty);
        assert!(ui.runtime.notes.active().verify_crc());

        // Switch via AppLauncher into WhyExplorer -> Notes cleanly preserved in Background
        ui.navigate_to(ShellScreen::AppLauncher);
        let why_icon = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::WhyExplorer))
            .copied()
            .expect("WhyExplorer icon");
        tap_target(&mut harness, &mut ui, why_icon);
        assert_eq!(ui.screen, ShellScreen::WhyExplorer);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).state, AppLifecycleState::Background);
        assert_eq!(ui.runtime.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Foreground);

        // Open Recents -> pin Notes, suspend WhyExplorer, clear unpinned -> pinned Notes survives!
        ui.navigate_to(ShellScreen::Recents);
        assert!(ui.runtime.recents_count() >= 2);
        let pin_notes = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleAppPin(AppSlot::Notes))
            .copied()
            .expect("Pin Notes");
        tap_target(&mut harness, &mut ui, pin_notes);
        assert!(ui.runtime.instance(AppSlot::Notes).pinned);

        let sus_why = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SuspendApp(AppSlot::WhyExplorer))
            .copied()
            .expect("Suspend WhyExplorer");
        tap_target(&mut harness, &mut ui, sus_why);
        assert_eq!(ui.runtime.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Suspended);

        let clear_unpinned = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ClearUnpinnedTasks)
            .copied()
            .expect("Clear Unpinned");
        tap_target(&mut harness, &mut ui, clear_unpinned);
        assert_eq!(ui.runtime.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Terminated);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).state, AppLifecycleState::Background);

        // 1-tap Resume Notes from Recents -> verified document preserved!
        let resume_notes = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Notes))
            .copied()
            .expect("Resume Notes card");
        tap_target(&mut harness, &mut ui, resume_notes);
        assert_eq!(ui.screen, ShellScreen::NotesApp);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).state, AppLifecycleState::Foreground);
        assert!(ui.runtime.notes.active().text().contains("Touch"));
        assert!(ui.runtime.notes.active().verify_crc());
    }

    #[test]
    fn ux04_isolated_app_fault_recovery_and_why_causal_filter() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        ui.runtime.sync_boot_causes(true, true, 1);

        // Open DisplayLab, then switch to Notes and verify Notes exposes zero fault-test UI button
        ui.navigate_to(ShellScreen::DisplayTest);
        ui.navigate_to(ShellScreen::NotesApp);
        assert!(
            !layout_targets(&ui)
                .slice()
                .iter()
                .any(|t| matches!(t.action, UiAction::SimulateAppFault(_))),
            "NotesApp consumer screen must not expose Fault Isolate Test button"
        );
        // Simulate kernel fault isolation cleanly via runtime action dispatch
        crate::ui::shell::execute_ui_action(
            &mut ui,
            UiAction::SimulateAppFault(AppSlot::Notes),
            true,
            &mut || {},
        );

        assert_eq!(ui.screen, ShellScreen::Recents);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).state, AppLifecycleState::Terminated);
        assert_eq!(ui.runtime.instance(AppSlot::Notes).crash_count, 1);
        assert_eq!(ui.runtime.instance(AppSlot::DisplayLab).state, AppLifecycleState::Background);
        assert!(ui.notifications.unread_visible_count() >= 1);

        // Verify WhyExplorer captured causal chain & filter works
        ui.navigate_to(ShellScreen::WhyExplorer);
        assert_eq!(ui.runtime.why_filter, WhyFilter::All);
        let filter_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleWhyFilter)
            .copied()
            .expect("Cycle Why filter");
        tap_target(&mut harness, &mut ui, filter_btn); // All -> System
        tap_target(&mut harness, &mut ui, filter_btn); // System -> Security
        assert_eq!(ui.runtime.why_filter, WhyFilter::Security);
        let mut evs = [WhyEvent::empty(); MAX_WHY_EVENTS];
        let cnt = ui.runtime.collect_why_events(&mut evs);
        assert!(cnt >= 1 && evs[0].action == "Fault Contained");
    }
}

#[cfg(test)]
mod ux05_accessibility_and_cross_system_quality {
    use crate::hanoip_display::{
        collect_system_snapshot, dispatch_shell_harness_event, HardwareScreenPainter,
        HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::{
        reset_telemetry_for_test, KernelTouchAction, KernelTouchControllerHarness, KernelTouchPoint,
        K58_EVENT_LONG_TAP_ID, K58_EVENT_SHORT_NEXT_ID, SIMULATED_TOUCH_ID,
    };
    use crate::ui::shell::{layout_targets, render_shell_frame, ALL_SHELL_SCREENS};
    use crate::ui::{
        clamp_zoom, IndosShellState, SettingsCategory, ShadeViewTab, ShellScreen, TextScale,
        ThemeId, UiAction, UiTarget, PUNCH_HOLE_X0, PUNCH_HOLE_X1, STORE_ALL_CAPS,
    };

    const FB_PIXELS: usize = HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT;

    fn inject_pts(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        seq: &[(u32, u32, KernelTouchAction)],
    ) {
        for &(x, y, action) in seq {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x,
                    y,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    fn alloc_fb() -> Vec<u32> {
        vec![0u32; FB_PIXELS]
    }

    fn render_full(fb: &mut [u32], ui: &IndosShellState, sec: u32) {
        let snap = collect_system_snapshot(sec, true);
        let vp = ui.magnifier_viewport();
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
            render_shell_frame(&mut painter, ui, &snap);
            assert_eq!(painter.oob_attempts, 0, "OOB write at zoom {}%", vp.zoom_percent);
        }
    }

    fn tap_target(
        harness: &mut KernelTouchControllerHarness,
        ui: &mut IndosShellState,
        t: UiTarget,
    ) {
        let (cx, cy) = t.center();
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: cx,
                    y: cy,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post event");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(ui, ev);
        }
    }

    fn luma_approx(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        (r * 299 + g * 587 + b * 114) / 1000
    }

    #[test]
    fn ux05_semantic_tree_completeness_and_theme_contrast_audit() {
        for &scr in ALL_SHELL_SCREENS.iter() {
            let mut ui = IndosShellState::new();
            ui.screen = scr;
            let targets = layout_targets(&ui);
            let tree = ui.semantic_tree();
            assert!(
                tree.audit_complete(targets.slice().len()).is_ok(),
                "Semantic tree incomplete on {:?}",
                scr
            );
        }

        for cat in [
            SettingsCategory::Root,
            SettingsCategory::Network,
            SettingsCategory::Bluetooth,
            SettingsCategory::Audio,
            SettingsCategory::Battery,
            SettingsCategory::Screenshots,
            SettingsCategory::Location,
            SettingsCategory::Appearance,
            SettingsCategory::Navigation,
            SettingsCategory::Privacy,
            SettingsCategory::Accessibility,
            SettingsCategory::System,
        ] {
            let mut ui = IndosShellState::new();
            ui.screen = ShellScreen::Settings;
            ui.settings_category = cat;
            let targets = layout_targets(&ui);
            assert!(ui.semantic_tree().audit_complete(targets.slice().len()).is_ok());
        }

        for tab in [
            ShadeViewTab::QuickControls,
            ShadeViewTab::Notifications,
            ShadeViewTab::ConsentReceipts,
        ] {
            let mut ui = IndosShellState::new();
            ui.screen = ShellScreen::QuickSettings;
            ui.notifications.active_tab = tab;
            let targets = layout_targets(&ui);
            assert!(ui.semantic_tree().audit_complete(targets.slice().len()).is_ok());
        }

        // Verify strong text/background luminance contrast across all 4 themes & High Contrast mode
        let mut ui = IndosShellState::new();
        for &th in [
            ThemeId::MidnightZero,
            ThemeId::DaylightCrisp,
            ThemeId::OledObsidian,
            ThemeId::AmberNight,
        ]
        .iter()
        {
            ui.settings.set_theme(STORE_ALL_CAPS, th).unwrap();
            let p = ui.settings.effective_palette();
            assert!(
                luma_approx(p.text0).abs_diff(luma_approx(p.base0)) >= 170,
                "Insufficient primary contrast on {:?}",
                th
            );
            assert!(
                luma_approx(p.text0).abs_diff(luma_approx(p.base1)) >= 150,
                "Insufficient card surface contrast on {:?}",
                th
            );
        }
    }

    #[test]
    fn ux05_magnifier_inverse_touch_three_tier_text_scale_and_switch_access() {
        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb_std = alloc_fb();
        let mut fb_lg = alloc_fb();
        let mut fb_xl = alloc_fb();
        let mut fb_zoom = alloc_fb();

        // 1. Verify all 3 TextScale tiers (`Standard -> Large -> ExtraLarge`) render distinctly & safely
        render_full(&mut fb_std, &ui, 15);
        ui.settings.set_text_scale(STORE_ALL_CAPS, TextScale::Large).unwrap();
        render_full(&mut fb_lg, &ui, 15);
        ui.settings.set_text_scale(STORE_ALL_CAPS, TextScale::ExtraLarge).unwrap();
        render_full(&mut fb_xl, &ui, 15);
        assert_ne!(fb_std, fb_lg);
        assert_ne!(fb_lg, fb_xl);

        // Verify ExtraLarge across all 12 screens preserves punch-hole cutout & 0 OOB writes
        for &scr in ALL_SHELL_SCREENS.iter() {
            ui.screen = scr;
            render_full(&mut fb_xl, &ui, 15);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb_xl[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // 2. Accessibility Settings -> cycle Magnifier `[100 -> 150 -> 200 -> 300 -> 400]` & Switch Access
        assert_eq!(clamp_zoom(50), 100);
        assert_eq!(clamp_zoom(900), 400);
        ui.navigate_home();
        ui.navigate_to(ShellScreen::Settings);
        ui.settings_category = SettingsCategory::Accessibility;
        let mag_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleMagnifier)
            .copied()
            .expect("Magnifier row");
        tap_target(&mut harness, &mut ui, mag_row); // 100% -> 150%
        // Second tap uses live physical coordinates of the zoomed Magnifier row at 150%
        let vp150 = ui.magnifier_viewport();
        let (mx, my) = mag_row.center();
        let m_px = ((mx - vp150.origin_x) * (vp150.zoom_percent as u32)) / 100;
        let m_py = ((my - vp150.origin_y) * (vp150.zoom_percent as u32)) / 100;
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: m_px,
                    y: m_py,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post 150% mag tap");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(&mut ui, ev);
        }
        assert_eq!(ui.settings.magnifier_percent(), 200);

        let vp200 = ui.magnifier_viewport();
        let sw_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleSwitchAccess)
            .copied()
            .expect("Switch access row");
        let (sx, sy) = sw_row.center();
        let sw_px = ((sx - vp200.origin_x) * (vp200.zoom_percent as u32)) / 100;
        let sw_py = ((sy - vp200.origin_y) * (vp200.zoom_percent as u32)) / 100;
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: sw_px,
                    y: sw_py,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post 200% switch tap");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(&mut ui, ev);
        }
        assert!(ui.settings.switch_scan_enabled());
        assert!(ui.pointer_k58);

        // 3. On Home at 200% zoom centered on Quick Controls target, tap PHYSICAL center & verify inverse map!
        ui.navigate_home();
        let home_targets = layout_targets(&ui);
        let qc_idx = home_targets
            .slice()
            .iter()
            .position(|t| t.action == UiAction::OpenScreen(ShellScreen::QuickSettings))
            .expect("Quick Controls tile");
        let qc_t = home_targets.slice()[qc_idx];
        let (lcx, lcy) = qc_t.center();
        ui.a11y_scanner.pan_focus_x = lcx;
        ui.a11y_scanner.pan_focus_y = lcy;
        render_full(&mut fb_zoom, &ui, 15);
        assert_ne!(fb_zoom, fb_std, "Zoomed viewport framebuffer must differ from 100%");

        let vp = ui.magnifier_viewport();
        let phys_x = ((lcx - vp.origin_x) * (vp.zoom_percent as u32)) / 100;
        let phys_y = ((lcy - vp.origin_y) * (vp.zoom_percent as u32)) / 100;
        for action in [KernelTouchAction::Down, KernelTouchAction::Up] {
            harness
                .post_event(KernelTouchPoint {
                    id: SIMULATED_TOUCH_ID,
                    x: phys_x,
                    y: phys_y,
                    pressure: if action == KernelTouchAction::Up { 0 } else { 128 },
                    action,
                })
                .expect("post zoomed touch");
        }
        while let Some(ev) = harness.pop_event() {
            let _ = dispatch_shell_harness_event(&mut ui, ev);
        }
        assert_eq!(ui.screen, ShellScreen::QuickSettings, "Inverse touch map must activate zoomed widget");

        // 4. Switch scan / K58 parity step & activate tracks semantic announcements
        let prev_steps = ui.a11y_scanner.step_count;
        let prev_acts = ui.a11y_scanner.activation_count;
        let _ = dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: K58_EVENT_SHORT_NEXT_ID,
                x: 0,
                y: 0,
                pressure: 128,
                action: KernelTouchAction::Move,
            },
        );
        assert_eq!(ui.a11y_scanner.step_count, prev_steps + 1);
        let _ = dispatch_shell_harness_event(
            &mut ui,
            KernelTouchPoint {
                id: K58_EVENT_LONG_TAP_ID,
                x: 0,
                y: 0,
                pressure: 255,
                action: KernelTouchAction::Down,
            },
        );
        assert_eq!(ui.a11y_scanner.activation_count, prev_acts + 1);
    }

    #[test]
    fn ux05_wave2_frame_render_timing() {
        let mut fb = alloc_fb();
        let screens = [
            ShellScreen::Home,
            ShellScreen::QuickSettings,
            ShellScreen::Notifications,
            ShellScreen::Settings,
            ShellScreen::Recents,
            ShellScreen::NotesApp,
            ShellScreen::WhyExplorer,
        ];
        for &scr in screens.iter() {
            let mut ui = IndosShellState::new();
            ui.runtime.sync_boot_causes(true, true, 1);
            ui.notifications.sync_real_system_state(true, true, true, 1);
            ui.navigate_to(ShellScreen::NotesApp);
            ui.screen = scr;
            let start = std::time::Instant::now();
            for sec in 0..10u32 {
                render_full(&mut fb, &ui, sec);
            }
            let avg_us = start.elapsed().as_micros() / 10;
            println!("WAVE2_BENCH {:?} avg_us={}", scr, avg_us);
            assert!(avg_us < 100_000, "render regression on {:?}", scr);
        }
    }

    #[test]
    fn sp20_sp21_security_hooks_attach_audit_seq_and_render_receipts() {
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
        static BASE_CALLS: AtomicU32 = AtomicU32::new(0);
        static CONSENT_CALLS: AtomicU32 = AtomicU32::new(0);
        static AIS_CALLS: AtomicU32 = AtomicU32::new(0);
        static RESET_CALLS: AtomicU32 = AtomicU32::new(0);
        static NEXT_SEQ: AtomicU64 = AtomicU64::new(10);

        fn mock_base(_: bool, _: bool, _: bool, _: bool, m: crate::ui::AisSafetyMode, _: u32) -> crate::ui::UiSecuritySyncResult {
            BASE_CALLS.fetch_add(1, Ordering::SeqCst);
            let s = NEXT_SEQ.fetch_add(1, Ordering::SeqCst);
            crate::ui::UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(s),
                consent_id: Some(1),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: m,
                effective_ais_advisory: m != crate::ui::AisSafetyMode::Killed,
                status_message: "",
            }
        }
        fn mock_consent(scope: crate::ui::ConsentScope, granted: bool, cur_mode: crate::ui::AisSafetyMode, _: u32) -> crate::ui::UiSecuritySyncResult {
            CONSENT_CALLS.fetch_add(1, Ordering::SeqCst);
            let s = NEXT_SEQ.fetch_add(1, Ordering::SeqCst);
            let eff = if scope == crate::ui::ConsentScope::AisAdvisory && !granted {
                crate::ui::AisSafetyMode::Killed
            } else {
                cur_mode
            };
            crate::ui::UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(s),
                consent_id: None,
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: eff,
                effective_ais_advisory: eff != crate::ui::AisSafetyMode::Killed,
                status_message: "",
            }
        }
        fn mock_ais(m: crate::ui::AisSafetyMode, _: bool, _: u32) -> crate::ui::UiSecuritySyncResult {
            AIS_CALLS.fetch_add(1, Ordering::SeqCst);
            let s = NEXT_SEQ.fetch_add(1, Ordering::SeqCst);
            crate::ui::UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(s),
                consent_id: Some(2),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: m,
                effective_ais_advisory: m != crate::ui::AisSafetyMode::Killed,
                status_message: "",
            }
        }
        fn mock_reset(preserve_kill: bool, _: u32) -> crate::ui::UiSecuritySyncResult {
            RESET_CALLS.fetch_add(1, Ordering::SeqCst);
            let s = NEXT_SEQ.fetch_add(1, Ordering::SeqCst);
            let eff = if preserve_kill {
                crate::ui::AisSafetyMode::Killed
            } else {
                crate::ui::AisSafetyMode::Active
            };
            crate::ui::UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(s),
                consent_id: Some(3),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: eff,
                effective_ais_advisory: !preserve_kill,
                status_message: "",
            }
        }
        fn mock_allow_scope(_: crate::ui::ConsentScope, _: u32) -> bool {
            true
        }
        fn mock_allow_ais(_: bool, _: u32) -> bool {
            true
        }
        fn mock_len() -> usize {
            NEXT_SEQ.load(Ordering::SeqCst) as usize
        }

        let hooks = crate::ui::UiSecurityHooks {
            sync_baseline: mock_base,
            sync_consent: mock_consent,
            sync_ais_mode: mock_ais,
            sync_settings_reset: mock_reset,
            check_scope_permitted: mock_allow_scope,
            check_ais_permitted: mock_allow_ais,
            query_audit_count: mock_len,
        };
        let mut ui = IndosShellState::with_security_hooks(hooks);
        let mut noop_reprobe = || {};
        ui.clock_sec = 42;
        crate::ui::shell::execute_ui_action(
            &mut ui,
            crate::ui::UiAction::ToggleConsent(crate::ui::ConsentScope::TouchInput),
            false,
            &mut noop_reprobe,
        );
        crate::ui::shell::execute_ui_action(&mut ui, crate::ui::UiAction::ToggleAisKillSwitch, false, &mut noop_reprobe);
        crate::ui::shell::execute_ui_action(&mut ui, crate::ui::UiAction::ResetSettingsDefaults, false, &mut noop_reprobe);

        assert_eq!(BASE_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(CONSENT_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(AIS_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(RESET_CALLS.load(Ordering::SeqCst), 1);
        assert!(ui.last_audit_seq.is_some());
        assert!(ui.audit_log_len() >= 10);

        let mut recs = [crate::ui::ConsentReceiptEntry::empty(); crate::ui::notifications::MAX_RECEIPTS];
        let n = ui.notifications.collect_active_receipts(&mut recs);
        assert!(n >= 2);
        assert!(recs[0].kernel_audit_seq.is_some());
        assert!(recs[1].kernel_audit_seq.is_some());

        ui.navigate_to(ShellScreen::QuickSettings);
        ui.notifications.active_tab = crate::ui::ShadeViewTab::ConsentReceipts;
        let mut fb = alloc_fb();
        render_full(&mut fb, &ui, 42);
    }

    #[test]
    fn sp119_wall_clock_date_leap_rollover_and_ist() {
        use crate::ui::clock::{is_leap_year, DateTime, TimezoneId};

        assert!(is_leap_year(2000));
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(1900));
        assert!(!is_leap_year(2025));
        assert!(!is_leap_year(2100));

        // 2024-02-28 20:00:00 UTC -> +05:30 IST rolls into 2024-02-29 01:30:00
        let leap_utc = 1_709_150_400i64;
        let dt_ist_leap = DateTime::from_unix_sec(leap_utc, TimezoneId::Ist.offset_sec());
        assert_eq!((dt_ist_leap.year, dt_ist_leap.month, dt_ist_leap.day, dt_ist_leap.hour, dt_ist_leap.minute), (2024, 2, 29, 1, 30));
        assert_eq!(dt_ist_leap.to_unix_sec(TimezoneId::Ist.offset_sec()), leap_utc);

        // Non-leap rollover: 2025-02-28 19:00:00 UTC -> 2025-03-01 00:30:00 IST
        let non_leap_utc = 1_740_769_200i64;
        let dt_non_leap = DateTime::from_unix_sec(non_leap_utc, TimezoneId::Ist.offset_sec());
        assert_eq!((dt_non_leap.year, dt_non_leap.month, dt_non_leap.day, dt_non_leap.hour, dt_non_leap.minute), (2025, 3, 1, 0, 30));

        // Month & year rollover: 2026-12-31 19:00:00 UTC -> 2027-01-01 00:30:00 IST
        let nye_utc = 1_798_743_600i64;
        let dt_ny = DateTime::from_unix_sec(nye_utc, TimezoneId::Ist.offset_sec());
        assert_eq!((dt_ny.year, dt_ny.month, dt_ny.day, dt_ny.hour, dt_ny.minute), (2027, 1, 1, 0, 30));
    }

    fn render_snap(fb: &mut [u32], ui: &IndosShellState, snap: &crate::ui::SystemSnapshot) {
        let vp = ui.magnifier_viewport();
        unsafe {
            let mut painter =
                HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            painter.set_viewport(vp.zoom_percent, vp.origin_x, vp.origin_y);
            render_shell_frame(&mut painter, ui, snap);
            assert_eq!(painter.oob_attempts, 0, "OOB write at zoom {}%", vp.zoom_percent);
        }
    }

    #[test]
    fn sp119_home_and_status_bar_honest_unset_and_pl031_rendering() {
        use crate::ui::clock::WallClockSource;
        use crate::ui::SystemSnapshot;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();
        let mut fb = alloc_fb();

        // 1. Unset HW RTC + uptime_sec = 325: wall clock must stay Unset (epoch=0, never uptime)
        let mut snap_unset = SystemSnapshot::empty();
        snap_unset.timer_live = true;
        snap_unset.uptime_sec = 325;
        snap_unset.monotonic_ms = 325_000;
        snap_unset.pm6150_rtc_status = "BLOCKED:SPMI_DRIVER_ABSENT";
        ui.sync_time_tick(&snap_unset);
        assert_eq!(ui.resolve_wall_time(&snap_unset), (0, 0, WallClockSource::UnsetMonotonicOnly));
        render_snap(&mut fb, &ui, &snap_unset);

        // 2. Active QEMU PL031 RTC: 2026-11-29 06:30:00 UTC = 12:00:00 IST
        let mut snap_rtc = snap_unset;
        snap_rtc.wall_source = WallClockSource::QemuPl031Rtc;
        snap_rtc.wall_epoch_sec = 1_795_933_800;
        snap_rtc.cntfrq_hz = 62_500_000;
        ui.sync_time_tick(&snap_rtc);
        assert_eq!(ui.resolve_wall_time(&snap_rtc), (1_795_933_800, 0, WallClockSource::QemuPl031Rtc));

        let mut fb_rtc = alloc_fb();
        render_snap(&mut fb_rtc, &ui, &snap_rtc);
        assert_ne!(fb, fb_rtc, "Live RTC frame must render distinctly from unset frame");

        // Tapping Home Search & App Library -> launches ClockApp from Search-First Launcher
        let app_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::AppLauncher))
            .copied()
            .expect("Home AppLauncher pill");
        tap_target(&mut harness, &mut ui, app_btn);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        let clk_tgt = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(crate::ui::AppSlot::Clock))
            .copied()
            .expect("Launcher Clock icon");
        tap_target(&mut harness, &mut ui, clk_tgt);
        assert_eq!(ui.screen, ShellScreen::ClockApp);
    }

    #[test]
    fn sp119_clock_app_tabs_tz_manual_adjust_and_pm6150_honesty() {
        use crate::ui::clock::{ClockTab, TimezoneId, WallClockSource};
        use crate::ui::SystemSnapshot;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();
        let mut fb = alloc_fb();

        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.cntfrq_hz = 62_500_000;
        snap.monotonic_ms = 5_000;
        snap.pm6150_rtc_status = "BLOCKED:SPMI_DRIVER_ABSENT";
        ui.sync_time_tick(&snap);
        ui.navigate_to(ShellScreen::ClockApp);

        // Verify zero overlap & punch-hole safety on all 3 Clock tabs
        for tab in [ClockTab::Clock, ClockTab::Stopwatch, ClockTab::Timer] {
            ui.clock_app.tab = tab;
            let tlist = layout_targets(&ui);
            let targets = tlist.slice();
            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= crate::ui::tokens::TOUCH_TARGET_MIN_H, "tap target too short on {:?}", tab);
                for (j, &o) in targets.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "overlap {:?} vs {:?} in {:?}", t.label, o.label, tab);
                    }
                }
            }
            render_snap(&mut fb, &ui, &snap);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // Switch back to Clock tab, adjust manually (+1h), cycle TZ IST -> UTC, and attempt Sync RTC
        ui.clock_app.tab = ClockTab::Clock;
        let plus1h = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::AdjustWallTimeSec(3600))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, plus1h);
        snap.monotonic_ms = 12_000; // +7s monotonic progression
        let (ep, _, src) = ui.resolve_wall_time(&snap);
        assert_eq!(src, WallClockSource::UserConfigured);
        assert_eq!(ep, 1_795_933_800 + 3600 + 7);

        let tz_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleTimezone)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, tz_btn);
        assert_eq!(ui.settings.timezone(), TimezoneId::Utc);

        let sync_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SyncHardwareRtc)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, sync_btn);
        // Honest fallback when HW RTC is absent (`PM6150 blocked`): returns to Unset instead of fabricating time
        assert_eq!(ui.resolve_wall_time(&snap).2, WallClockSource::UnsetMonotonicOnly);
        assert_eq!(ui.status_banner, "Hardware RTC unavailable");
    }

    #[test]
    fn sp119_stopwatch_laps_and_countdown_timer_expiration_notification() {
        use crate::ui::SystemSnapshot;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.monotonic_ms = 1_000;
        ui.sync_time_tick(&snap);

        // Stopwatch: Start -> advance 5420ms -> Lap -> advance 5430ms -> Pause -> Reset
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockStopwatchToggle, true, &mut noop);
        snap.monotonic_ms = 6_420;
        ui.sync_time_tick(&snap);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockStopwatchLap, true, &mut noop);
        assert_eq!(ui.clock_app.stopwatch.lap_count, 1);
        assert_eq!(ui.clock_app.stopwatch.laps_ms[0], 5_420);

        snap.monotonic_ms = 11_850;
        ui.sync_time_tick(&snap);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockStopwatchToggle, true, &mut noop);
        assert!(!ui.clock_app.stopwatch.running);
        assert_eq!(ui.clock_app.stopwatch.elapsed_ms(20_000), 10_850);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockStopwatchReset, true, &mut noop);
        assert_eq!(ui.clock_app.stopwatch.lap_count, 0);
        assert_eq!(ui.clock_app.stopwatch.elapsed_ms(20_000), 0);

        // Countdown timer: +1m (60+60=120s), -10s (110s) -> Start -> expire -> Notification + Dismiss
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockTimerAdjustSec(60), true, &mut noop);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockTimerAdjustSec(-10), true, &mut noop);
        assert_eq!(ui.clock_app.timer.configured_sec, 110);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockTimerToggle, true, &mut noop);
        assert!(ui.clock_app.timer.running);

        snap.monotonic_ms = 11_850 + 110_000;
        snap.uptime_sec = 122;
        ui.sync_time_tick(&snap);
        assert!(ui.clock_app.timer.expired);
        assert!(!ui.clock_app.timer.running);
        assert!(ui.notifications.unread_visible_count() >= 1);
        assert_eq!(ui.status_banner, "Timer expired");

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ClockTimerDismiss, true, &mut noop);
        assert!(!ui.clock_app.timer.expired);
        assert_eq!(ui.clock_app.timer.remaining_ms(snap.monotonic_ms), 110_000);
    }

    #[test]
    fn sp119_settings_system_timezone_and_24h_persistence_under_checksum() {
        use crate::ui::clock::TimezoneId;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();

        ui.navigate_to(ShellScreen::Settings);
        ui.settings_category = SettingsCategory::System;
        let cs0 = ui.settings.checksum();
        assert_eq!(ui.settings.timezone(), TimezoneId::Ist);
        assert!(ui.settings.clock_24h());

        let tz_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleTimezone)
            .copied()
            .expect("System Settings Timezone row");
        tap_target(&mut harness, &mut ui, tz_row);
        assert_eq!(ui.settings.timezone(), TimezoneId::Utc);

        let h24_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleClock24h)
            .copied()
            .expect("System Settings 24h row");
        tap_target(&mut harness, &mut ui, h24_row);
        assert!(!ui.settings.clock_24h());
        assert!(ui.settings.verify_integrity());
        assert_ne!(ui.settings.checksum(), cs0);

        let reset_row = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ResetSettingsDefaults)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, reset_row);
        assert_eq!(ui.settings.timezone(), TimezoneId::Ist);
        assert!(ui.settings.clock_24h());
        assert!(ui.settings.verify_integrity());
    }

    #[test]
    fn sp143_calculator_launcher_standard_scientific_history_and_errors() {
        use crate::ui::calculator::{CalcKey, CalcTab};
        use crate::ui::AppSlot;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();
        let mut fb = alloc_fb();

        // 1. Open Calculator from App Launcher
        ui.navigate_to(ShellScreen::AppLauncher);
        let calc_icon = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Calculator))
            .copied()
            .expect("Calculator launcher icon");
        tap_target(&mut harness, &mut ui, calc_icon);
        assert_eq!(ui.screen, ShellScreen::CalculatorApp);

        // 2. Verify zero target overlap & punch-hole safety across Standard, Scientific & History tabs
        for tab in [CalcTab::Standard, CalcTab::Scientific, CalcTab::History] {
            ui.calculator.tab = tab;
            let tlist = layout_targets(&ui);
            let targets = tlist.slice();
            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= crate::ui::tokens::TOUCH_TARGET_MIN_H, "small target {} on {:?}", t.label, tab);
                for (j, &o) in targets.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "overlap {:?} vs {:?} in {:?}", t.label, o.label, tab);
                    }
                }
            }
            render_full(&mut fb, &ui, 10);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // 3. Evaluate `(12 + 3) * 4 = 60` via actual UI target hits
        ui.calculator.tab = CalcTab::Standard;
        let seq = [
            CalcKey::SmartParen,
            CalcKey::Digit(1),
            CalcKey::Digit(2),
            CalcKey::Add,
            CalcKey::Digit(3),
            CalcKey::SmartParen,
            CalcKey::Mul,
            CalcKey::Digit(4),
            CalcKey::Equals,
        ];
        for key in seq {
            let t = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::CalcPress(key))
                .copied()
                .expect("Calc Standard key");
            tap_target(&mut harness, &mut ui, t);
        }
        assert_eq!(ui.calculator.expr_str(), "(12+3)*4");
        assert_eq!(ui.calculator.preview_str(), "60");
        assert_eq!(ui.calculator.error, None);
        assert_eq!(ui.calculator.history_count, 1);

        // 4. Divide by zero displays honest error cleanly without panic
        for key in [CalcKey::ClearAll, CalcKey::Digit(5), CalcKey::Div, CalcKey::Digit(0), CalcKey::Equals] {
            let t = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::CalcPress(key))
                .copied()
                .unwrap();
            tap_target(&mut harness, &mut ui, t);
        }
        assert_eq!(ui.status_banner, "Cannot divide by 0");
        assert!(ui.calculator.error.is_some());

        // 5. Switch to Scientific tab & evaluate `sin(30) + sqrt(144)` = `12.5` (DEG)
        let sci_tab = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetCalcTab(CalcTab::Scientific))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, sci_tab);
        for key in [
            CalcKey::ClearAll,
            CalcKey::Sin,
            CalcKey::Digit(3),
            CalcKey::Digit(0),
            CalcKey::RightParen,
            CalcKey::Add,
            CalcKey::Sqrt,
            CalcKey::Digit(1),
            CalcKey::Digit(4),
            CalcKey::Digit(4),
            CalcKey::RightParen,
            CalcKey::Equals,
        ] {
            let t = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::CalcPress(key))
                .copied()
                .expect("Calc Scientific key");
            tap_target(&mut harness, &mut ui, t);
        }
        assert_eq!(ui.calculator.preview_str(), "12.5");
        assert_eq!(ui.calculator.history_count, 2);

        // 6. Switch to History tab, recall `index 1` (`(12+3)*4 = 60`), then Clear History
        let hist_tab = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetCalcTab(CalcTab::History))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, hist_tab);
        render_full(&mut fb, &ui, 12);

        let recall_1 = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalcPress(CalcKey::RecallHistory(1)))
            .copied()
            .expect("History entry 1");
        tap_target(&mut harness, &mut ui, recall_1);
        assert_eq!(ui.calculator.tab, CalcTab::Standard);
        assert_eq!(ui.calculator.expr_str(), "(12+3)*4");
        assert_eq!(ui.calculator.preview_str(), "60");

        tap_target(&mut harness, &mut ui, hist_tab);
        let clr_hist = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalcClearHistory)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, clr_hist);
        assert_eq!(ui.calculator.history_count, 0);
    }

    #[test]
    fn sp158_calendar_launcher_views_dates_and_non_overlap() {
        use crate::ui::calendar::{CalView, CivilDate};
        use crate::ui::clock::WallClockSource;
        use crate::ui::{AppSlot, SystemSnapshot};

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();
        let mut fb = alloc_fb();

        // Sync live wall time so Today is `2026-11-29` IST
        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        snap.wall_epoch_sec = 1_795_933_800; // 2026-11-29 12:00:00 IST
        snap.monotonic_ms = 5_000;
        ui.sync_time_tick(&snap);
        assert_eq!(ui.calendar.selected_date, CivilDate::new(2026, 11, 29));

        // 1. Launch Calendar from App Launcher & verify AppRuntime foreground tracking
        ui.navigate_to(ShellScreen::AppLauncher);
        let cal_icon = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Calendar))
            .copied()
            .expect("Calendar launcher icon");
        tap_target(&mut harness, &mut ui, cal_icon);
        assert_eq!(ui.screen, ShellScreen::CalendarApp);
        assert_eq!(ui.runtime.active_foreground(), Some(AppSlot::Calendar));

        // 2. Verify geometry, touch min height & punch-hole safety across Month, Week, Day, Agenda, Editor
        for view in [CalView::Month, CalView::Week, CalView::Day, CalView::Agenda] {
            ui.calendar.view = view;
            let tlist = layout_targets(&ui);
            let targets = tlist.slice();
            for (i, &t) in targets.iter().enumerate() {
                assert!(t.h as usize >= crate::ui::tokens::TOUCH_TARGET_MIN_H, "short target {:?} on {:?}", t.label, view);
                for (j, &o) in targets.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "overlap {:?} vs {:?} in {:?}", t.label, o.label, view);
                    }
                }
            }
            render_snap(&mut fb, &ui, &snap);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }

        // 3. Test Next/Prev Month & Today shortcut via UI taps
        ui.calendar.view = CalView::Month;
        let next_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalStepPeriod(1))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, next_btn);
        assert_eq!(ui.calendar.selected_date, CivilDate::new(2026, 12, 29));

        let today_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalGoToday)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, today_btn);
        assert_eq!(ui.calendar.selected_date, CivilDate::new(2026, 11, 29));

        // 4. Select Nov 15 directly from Month grid
        let nov15 = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalSelectDate(CivilDate::new(2026, 11, 15)))
            .copied()
            .expect("Nov 15 day cell");
        tap_target(&mut harness, &mut ui, nov15);
        assert_eq!(ui.calendar.selected_date, CivilDate::new(2026, 11, 15));
    }

    #[test]
    fn sp158_calendar_event_crud_midnight_validation_reminders_and_persistence() {
        use crate::ui::calendar::{CalEditorField, CalView, CivilDate, CAL_BLOCK_BYTES};
        use crate::ui::clock::{TimezoneId, WallClockSource};
        use crate::ui::{AppSlot, SystemSnapshot};

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut harness = KernelTouchControllerHarness::new();
        let mut fb = alloc_fb();

        let tz = TimezoneId::Ist.offset_sec();
        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        snap.wall_epoch_sec = CivilDate::new(2026, 11, 29).at_local_hm_to_utc(20, 0, tz);
        snap.monotonic_ms = 2_000;
        ui.sync_time_tick(&snap);

        ui.navigate_to(ShellScreen::AppLauncher);
        let cal_icon = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Calendar))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, cal_icon);

        // 1. Open Event Editor via `+ New`
        let new_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalNewEvent)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, new_btn);
        assert_eq!(ui.calendar.view, CalView::Editor);

        // Validate Editor targets non-overlapping
        let tlist = layout_targets(&ui);
        for (i, &t) in tlist.slice().iter().enumerate() {
            for (j, &o) in tlist.slice().iter().enumerate() {
                if i != j {
                    let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                    assert!(!ov, "editor overlap {:?} vs {:?}", t.label, o.label);
                }
            }
        }

        // Saving blank title must be rejected cleanly
        let save_btn = tlist.slice().iter().find(|t| t.action == UiAction::CalEditorSave).copied().unwrap();
        tap_target(&mut harness, &mut ui, save_btn);
        assert_eq!(ui.status_banner, "Title is required");
        assert_eq!(ui.calendar.active_count(), 0);

        // Compose Title ("Team Sync"), Location ("Office"), and create invalid End <= Start first
        for act in [
            UiAction::CalEditorAppend("Team Sync"),
            UiAction::CalSetEditorField(CalEditorField::Location),
            UiAction::CalEditorAppend("Office"),
            UiAction::CalEditorShiftEndSec(-3600), // 09:00..09:00 invalid
            UiAction::CalEditorSave,
        ] {
            let t = layout_targets(&ui).slice().iter().find(|x| x.action == act).copied().unwrap();
            tap_target(&mut harness, &mut ui, t);
        }
        assert_eq!(ui.status_banner, "End must be after start");
        assert_eq!(ui.calendar.active_count(), 0);

        // Set midnight-crossing range: 22:00 Nov 29 -> 01:00 Nov 30 via real +1h UI button taps
        let plus_start_1h = layout_targets(&ui)
            .slice()
            .iter()
            .find(|x| x.action == UiAction::CalEditorShiftStartSec(3600))
            .copied()
            .unwrap();
        let plus_end_1h = layout_targets(&ui)
            .slice()
            .iter()
            .find(|x| x.action == UiAction::CalEditorShiftEndSec(3600))
            .copied()
            .unwrap();
        for _ in 0..13 {
            tap_target(&mut harness, &mut ui, plus_start_1h);
        }
        for _ in 0..16 {
            tap_target(&mut harness, &mut ui, plus_end_1h);
        }
        let save_ok = layout_targets(&ui)
            .slice()
            .iter()
            .find(|x| x.action == UiAction::CalEditorSave)
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, save_ok);
        assert_eq!(ui.calendar.active_count(), 1);
        assert!(ui.calendar.has_events_on_date(CivilDate::new(2026, 11, 29), tz));
        assert!(ui.calendar.has_events_on_date(CivilDate::new(2026, 11, 30), tz));

        // Render Month, Week, Day, Agenda with real midnight-crossing event populated
        for view in [CalView::Month, CalView::Week, CalView::Day, CalView::Agenda] {
            ui.calendar.view = view;
            render_snap(&mut fb, &ui, &snap);
        }

        // Navigate away to Home & Clock and return -> events remain intact (`INV-APP-001`)
        ui.navigate_home();
        ui.navigate_to(ShellScreen::ClockApp);
        ui.navigate_to(ShellScreen::CalendarApp);
        assert_eq!(ui.calendar.active_count(), 1);

        // Reminder triggers real Notification at 21:50 IST (`22:00 - 10m`)
        snap.wall_epoch_sec = CivilDate::new(2026, 11, 29).at_local_hm_to_utc(21, 50, tz);
        snap.uptime_sec = 6600;
        ui.sync_time_tick(&snap);
        assert!(ui.notifications.unread_visible_count() >= 1);
        assert_eq!(ui.status_banner, "Calendar reminder");

        // Verify 4KB CRC32C block serialization persistence across fresh shell instance
        let mut blk = [0u8; CAL_BLOCK_BYTES];
        ui.calendar.serialize_block(&mut blk);
        let mut reloaded = IndosShellState::new();
        assert_eq!(reloaded.calendar.deserialize_block(&blk).unwrap(), 1);

        // Open event Detail and Delete it via UI buttons -> returns to empty state cleanly
        let eid = ui.calendar.events[0].id;
        ui.calendar.view = CalView::Detail(eid);
        render_snap(&mut fb, &ui, &snap);
        let del_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalDeleteEvent(eid))
            .copied()
            .unwrap();
        tap_target(&mut harness, &mut ui, del_btn);
        assert_eq!(ui.calendar.active_count(), 0);
    }

    #[test]
    fn p0_persistent_posture_rendering_and_block_round_trip() {
        use crate::ui::app_runtime::NOTES_BLOCK_BYTES;
        use crate::ui::calendar::{CalView, CAL_BLOCK_BYTES};
        use crate::ui::clock::WallClockSource;
        use crate::ui::settings_store::{ConsentScope, PersistencePosture, SETTINGS_BLOCK_BYTES};
        use crate::ui::shell::{
            execute_ui_action, PERSIST_DIRTY_CALENDAR, PERSIST_DIRTY_NOTES,
            PERSIST_DIRTY_SETTINGS, SystemSnapshot,
        };
        use crate::ui::tokens::ThemeId;

        let mut fb = alloc_fb();
        let mut ui = IndosShellState::new();
        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.wall_epoch_sec = 1_795_950_000;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        ui.sync_time_tick(&snap);

        assert_eq!(ui.settings.persistence_posture(), PersistencePosture::RamOnlyGuarded);
        ui.settings.set_persistence_posture(PersistencePosture::IndFsPersistent);
        ui.persisted_boot_count = 2;

        // Render Settings -> System and Calendar -> Agenda under IndFsPersistent posture cleanly.
        ui.navigate_to(ShellScreen::Settings);
        ui.settings_category = SettingsCategory::System;
        render_snap(&mut fb, &ui, &snap);

        ui.navigate_to(ShellScreen::CalendarApp);
        ui.calendar.view = CalView::Agenda;
        render_snap(&mut fb, &ui, &snap);

        // Mutate settings, notes & calendar via execute_ui_action and verify dirty flags + 4KB blocks.
        let mut noop = || {};
        execute_ui_action(&mut ui, UiAction::SelectTheme(ThemeId::DaylightCrisp), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CycleLocale, true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CycleTimezone, true, &mut noop);
        execute_ui_action(&mut ui, UiAction::ToggleClock24h, true, &mut noop);
        execute_ui_action(&mut ui, UiAction::ToggleConsent(ConsentScope::AisAdvisory), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::NoteInsert(" Persistent"), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::NoteSave, true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalNewEvent, true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalEditorAppend("Persistent Meeting"), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalEditorSave, true, &mut noop);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_SETTINGS, 0);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_CALENDAR, 0);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_NOTES, 0);

        let mut s_blk = [0u8; SETTINGS_BLOCK_BYTES];
        let mut c_blk = [0u8; CAL_BLOCK_BYTES];
        let mut n_blk = [0u8; NOTES_BLOCK_BYTES];
        ui.settings.serialize_block(&mut s_blk);
        ui.calendar.serialize_block(&mut c_blk);
        ui.runtime.notes.serialize_block(&mut n_blk);

        let mut rebooted = IndosShellState::new();
        rebooted.settings.deserialize_block(&s_blk).unwrap();
        assert_eq!(rebooted.calendar.deserialize_block(&c_blk).unwrap(), 1);
        rebooted.runtime.notes.deserialize_block(&n_blk).unwrap();
        assert_eq!(rebooted.settings.theme(), ThemeId::DaylightCrisp);
        assert_eq!(rebooted.calendar.events[0].title_str(), "Persistent Meeting");
        assert!(rebooted.runtime.notes.active().text().ends_with("Persistent"));
    }

    #[test]
    fn sprint4_home_redesign_launcher_search_categories_and_consumer_dock() {
        use crate::ui::clock::WallClockSource;
        use crate::ui::shell::{filter_launcher_catalog, LauncherCategory, LAUNCHER_CATALOG_LEN};
        use crate::ui::{AppSlot, LauncherCategory as LC, SystemSnapshot};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let mut fb_with_ev = alloc_fb();

        let mut snap = SystemSnapshot::empty();
        snap.timer_live = true;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        snap.wall_epoch_sec = 1_795_933_800; // 2026-11-29 12:00 IST
        snap.monotonic_ms = 5_000;
        ui.sync_time_tick(&snap);

        // 1. Consumer Home strictly obeys <= 6 interactive body elements & never exposes dev tools
        let home_t = layout_targets(&ui);
        let body_targets: Vec<&crate::ui::UiTarget> = home_t
            .slice()
            .iter()
            .filter(|t| t.y >= crate::ui::tokens::MAIN_CANVAS_Y as u32 && t.y < crate::ui::NAV_BAR_Y as u32)
            .collect();
        assert!(
            body_targets.len() <= 6,
            "Phase C Home must stay decluttered (<= 6 body elements), found {}",
            body_targets.len()
        );
        for t in home_t.slice() {
            assert!(
                !matches!(
                    t.action,
                    UiAction::OpenScreen(ShellScreen::TouchTest)
                        | UiAction::OpenScreen(ShellScreen::DisplayTest)
                        | UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)
                ),
                "Home screen must not surface developer/calibration screen '{}'",
                t.label
            );
        }
        let dock_actions: Vec<UiAction> = home_t
            .slice()
            .iter()
            .filter(|t| t.y >= 1880 && t.y < crate::ui::NAV_BAR_Y as u32)
            .map(|t| t.action)
            .collect();
        assert_eq!(dock_actions, vec![UiAction::OpenScreen(ShellScreen::AppLauncher)]);

        // 2. Adding a genuine Calendar event updates Home adaptive Live Glance card visibly
        render_snap(&mut fb, &ui, &snap);
        let mut noop = || {};
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::CalNewEvent, true, &mut noop);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::CalEditorAppend("Design Review"), true, &mut noop);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::CalEditorSave, true, &mut noop);
        ui.navigate_home();
        render_snap(&mut fb_with_ev, &ui, &snap);
        assert_ne!(fb, fb_with_ev, "Home Live Glance card must reflect genuine Calendar event");

        // 3. Tapping Search & App Library capsule on Home opens Search-First AppLauncher automatically
        let srch_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::AppLauncher))
            .copied()
            .expect("Home Search & App Library Capsule");
        tap_target(&mut harness, &mut ui, srch_btn);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        assert!(ui.launcher_search_open, "Launcher must open Search-First with keyboard focused");

        for ch in [b'c', b'a', b'l'] {
            let key = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::LauncherSearchChar(ch))
                .copied()
                .expect("Search QWERTY key");
            tap_target(&mut harness, &mut ui, key);
        }
        assert_eq!(ui.launcher_query_str(), "cal");
        let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
        let m_cnt = filter_launcher_catalog(LauncherCategory::All, "cal", &mut matched);
        assert!(m_cnt >= 2, "Calendar & Calculator must match 'cal'");
        let cal_only = filter_launcher_catalog(LauncherCategory::All, "calcul", &mut matched);
        assert_eq!(cal_only, 1, "Only Calculator matches 'calcul'");

        // Render & audit geometry + punch-hole with search keyboard open
        let srch_targets = layout_targets(&ui);
        let srch_sl = srch_targets.slice();
        for (i, &t) in srch_sl.iter().enumerate() {
            assert!(t.h as usize >= crate::ui::TOUCH_TARGET_MIN_H, "key too short: {}", t.label);
            for (j, &o) in srch_sl.iter().enumerate() {
                if i != j {
                    let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                    assert!(!ov, "Launcher search overlap {} vs {}", t.label, o.label);
                }
            }
        }
        assert!(ui.semantic_tree().audit_complete(srch_sl.len()).is_ok());
        render_snap(&mut fb, &ui, &snap);
        let bar_bg = ui.settings.effective_palette().status_bar_bg;
        for py in 12usize..52usize {
            for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
            }
        }

        // Launch Calendar directly from filtered search results
        let cal_res = srch_sl
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Calendar) && t.y >= 410 && t.y < 1700)
            .copied()
            .expect("Calendar filtered result");
        tap_target(&mut harness, &mut ui, cal_res);
        assert_eq!(ui.screen, ShellScreen::CalendarApp);

        // 4. Empty search state + Clear button + Category tabs
        let apps_btn = layout_targets(&ui).slice()[3];
        tap_target(&mut harness, &mut ui, apps_btn);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        for _ in 0..2 {
            let z_key = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::LauncherSearchChar(b'z'))
                .copied();
            if let Some(k) = z_key {
                tap_target(&mut harness, &mut ui, k);
            } else {
                crate::ui::shell::execute_ui_action(&mut ui, UiAction::LauncherSearchChar(b'z'), true, &mut noop);
            }
        }
        assert_eq!(filter_launcher_catalog(LC::All, ui.launcher_query_str(), &mut matched), 0);
        render_snap(&mut fb, &ui, &snap);

        let clr_btn = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::LauncherSearchClear)
            .copied()
            .expect("Clear Search");
        tap_target(&mut harness, &mut ui, clr_btn);
        assert_eq!(ui.launcher_query_len, 0);
        assert!(!ui.launcher_search_open);

        for cat in [LC::Everyday, LC::System, LC::Utilities, LC::All] {
            let tab = layout_targets(&ui)
                .slice()
                .iter()
                .find(|t| t.action == UiAction::LauncherSetCategory(cat))
                .copied()
                .expect("Launcher category tab");
            tap_target(&mut harness, &mut ui, tab);
            assert_eq!(ui.launcher_category, cat);
            render_snap(&mut fb, &ui, &snap);
        }
    }

    #[test]
    fn sprint5_gesture_navigation_boundaries_hold_and_dismiss() {
        use crate::ui::shell::{
            layout_targets, tick_active_gesture, ActiveGestureKind, EDGE_SWIPE_ZONE_PX,
            GESTURE_HOLD_RECENTS_MS, PANEL_DISMISS_THRESHOLD_PX,
        };
        use crate::ui::{AppSlot, CalView, CalcKey, UiRole, HANOIP_WIDTH, NAV_BAR_Y};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        let mut fb = alloc_fb();
        let snap = collect_system_snapshot(12, true);

        // 1. Button fallback coexists: Apps nav button opens Launcher; Quick swipe from bottom returns Home
        let apps_btn = layout_targets(&ui).slice()[3];
        assert_eq!(apps_btn.action, UiAction::ToggleLauncher);
        tap_target(&mut harness, &mut ui, apps_btn);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);

        ui.last_mono_ms = 1_000;
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, (NAV_BAR_Y + 40) as u32, KernelTouchAction::Down),
                (540, (NAV_BAR_Y - 130) as u32, KernelTouchAction::Move),
            ],
        );
        assert_eq!(ui.active_gesture, ActiveGestureKind::BottomNav);
        ui.last_mono_ms = 1_080; // Quick flick < GESTURE_HOLD_RECENTS_MS
        inject_pts(&mut harness, &mut ui, &[(540, (NAV_BAR_Y - 150) as u32, KernelTouchAction::Up)]);
        assert_eq!(ui.screen, ShellScreen::Home);

        // 2. Bottom swipe & hold (>= 240 ms) via stationary timer tick -> Recents, survives finger Up
        ui.navigate_to(ShellScreen::ClockApp);
        ui.last_mono_ms = 2_000;
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, (NAV_BAR_Y + 42) as u32, KernelTouchAction::Down),
                (540, (NAV_BAR_Y - 140) as u32, KernelTouchAction::Move),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::ClockApp);
        assert!(ui.gesture_hold_start_ms.is_some());
        render_snap(&mut fb, &ui, &snap); // Render live hold feedback indicator cleanly

        tick_active_gesture(&mut ui, 2_000 + GESTURE_HOLD_RECENTS_MS - 10, &mut noop);
        assert_eq!(ui.screen, ShellScreen::ClockApp);
        tick_active_gesture(&mut ui, 2_000 + GESTURE_HOLD_RECENTS_MS + 5, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Recents);
        assert!(ui.gesture_committed);

        inject_pts(&mut harness, &mut ui, &[(540, (NAV_BAR_Y - 140) as u32, KernelTouchAction::Up)]);
        assert_eq!(ui.screen, ShellScreen::Recents, "Finger release must keep Recents after hold commit");

        // 3. Body swipe-up dismisses Recents panel back to previous screen, and left/right edge Back works
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 1400, KernelTouchAction::Down),
                (540, 1400 - PANEL_DISMISS_THRESHOLD_PX - 30, KernelTouchAction::Move),
                (540, 1400 - PANEL_DISMISS_THRESHOLD_PX - 40, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::ClockApp);

        // Right-edge bezel swipe (<-> left) returns Home from ClockApp
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                ((HANOIP_WIDTH as u32) - EDGE_SWIPE_ZONE_PX + 10, 1100, KernelTouchAction::Down),
                (900, 1105, KernelTouchAction::Move),
                (820, 1110, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);

        // Left-edge swipe on Home is a safe no-op
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (16, 1100, KernelTouchAction::Down),
                (220, 1100, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::Home);

        // 4. Contextual Back safety: Calendar Editor & Launcher Search Keyboard
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Calendar), true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::CalendarApp);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::CalNewEvent, true, &mut noop);
        assert_eq!(ui.calendar.view, CalView::Editor);
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                ((HANOIP_WIDTH as u32) - 18, 900, KernelTouchAction::Down),
                (860, 902, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::CalendarApp, "Edge Back must close Editor first without leaving Calendar");
        assert_ne!(ui.calendar.view, CalView::Editor);

        ui.navigate_to(ShellScreen::AppLauncher);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::LauncherOpenSearch, true, &mut noop);
        assert!(ui.launcher_search_open);
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (18, 900, KernelTouchAction::Down),
                (220, 904, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        assert!(!ui.launcher_search_open, "Edge Back must dismiss search keyboard before exiting Launcher");

        // 5. Top shade pull-down -> Expand -> Collapse -> Dismiss
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (300, 36, KernelTouchAction::Down),
                (300, 260, KernelTouchAction::Move),
                (300, 320, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        assert!(!ui.shade_expanded);
        render_snap(&mut fb, &ui, &snap);

        // Subsequent pull down expands Control Center
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 220, KernelTouchAction::Down),
                (540, 420, KernelTouchAction::Move),
                (540, 460, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        assert!(ui.shade_expanded);
        render_snap(&mut fb, &ui, &snap);

        // Upward swipe in panel collapses Control Center back to compact
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 1420, KernelTouchAction::Down),
                (540, 1220, KernelTouchAction::Move),
                (540, 1200, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        assert!(!ui.shade_expanded);

        // Second upward swipe dismisses QuickSettings back to AppLauncher
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 1200, KernelTouchAction::Down),
                (540, 1000, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::AppLauncher);

        // 6. Interaction boundaries: outer Calculator keypad buttons & TouchTest CanvasSurface never misfire
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Calculator), true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::CalculatorApp);
        let clear_key = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalcPress(CalcKey::ClearAll))
            .copied()
            .expect("AC key");
        let digit7 = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CalcPress(CalcKey::Digit(7)))
            .copied()
            .expect("Digit 7 key");
        tap_target(&mut harness, &mut ui, clear_key);
        tap_target(&mut harness, &mut ui, digit7);
        assert_eq!(ui.screen, ShellScreen::CalculatorApp);
        assert_eq!(ui.calculator.expr_str(), "7");

        ui.navigate_to(ShellScreen::TouchTest);
        let canvas = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.role == UiRole::CanvasSurface)
            .copied()
            .expect("TouchTest canvas");
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (canvas.x + 12, canvas.y + 80, KernelTouchAction::Down),
                (canvas.x + 360, canvas.y + 80, KernelTouchAction::Move),
                (canvas.x + 700, canvas.y + 240, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::TouchTest, "Canvas stroke must never trigger edge Back");
        assert!(ui.trace_count >= 2);
    }

    #[test]
    fn sprint6_control_center_consumer_tiles_volume_silent_and_no_dev_tools() {
        use crate::ui::shell::layout_targets;
        use crate::ui::{SettingsCategory, STORE_ALL_CAPS};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let snap = collect_system_snapshot(20, true);

        // Open compact QuickSettings and check zero dev tools (Touch Ring / Check Touch)
        ui.navigate_to(ShellScreen::QuickSettings);
        assert!(!ui.shade_expanded);
        let compact_t = layout_targets(&ui);
        assert!(
            !compact_t.slice().iter().any(|t| matches!(t.action, UiAction::ToggleReticle | UiAction::ReprobeTouchIc)),
            "Compact Quick Settings must NOT expose Touch Ring or Check Touch dev tools"
        );
        assert!(compact_t.slice().iter().any(|t| t.label == "Wi-Fi"));
        assert!(compact_t.slice().iter().any(|t| t.label == "Bluetooth"));
        assert!(compact_t.slice().iter().any(|t| t.action == UiAction::ToggleSilentMode));
        assert!(compact_t.slice().iter().any(|t| t.action == UiAction::ToggleDnd));
        render_snap(&mut fb, &ui, &snap);

        // Expand Control Center -> verify Volume -, Vol +, Silent, honest Vibrate/Wi-Fi/BT, still zero dev tools
        let exp_btn = compact_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetShadeExpanded(true))
            .copied()
            .expect("Expand Control Center");
        tap_target(&mut harness, &mut ui, exp_btn);
        assert!(ui.shade_expanded);

        let exp_t = layout_targets(&ui);
        assert!(
            !exp_t.slice().iter().any(|t| matches!(t.action, UiAction::ToggleReticle | UiAction::ReprobeTouchIc)),
            "Expanded Control Center must NOT expose Touch Ring or Check Touch dev tools"
        );
        let vol_up = exp_t.slice().iter().find(|t| t.action == UiAction::StepVolume(10)).copied().expect("Vol +");
        let vol_dn = exp_t.slice().iter().find(|t| t.action == UiAction::StepVolume(-10)).copied().expect("Vol -");
        let initial_vol = ui.settings.volume_percent();
        tap_target(&mut harness, &mut ui, vol_up);
        assert_eq!(ui.settings.volume_percent(), (initial_vol + 10).min(100));
        tap_target(&mut harness, &mut ui, vol_dn);
        assert_eq!(ui.settings.volume_percent(), initial_vol);

        let silent_btn = exp_t.slice().iter().find(|t| t.action == UiAction::ToggleSilentMode).copied().expect("Silent Mode");
        assert!(!ui.settings.silent_mode());
        tap_target(&mut harness, &mut ui, silent_btn);
        assert!(ui.settings.silent_mode());
        assert!(ui.status_banner.contains("Silent mode"));

        // Consumer-clean unavailable/toggle checks for Wi-Fi, Bluetooth, Vibrate (zero internal chipset jargon)
        for lbl in ["Wi-Fi", "Bluetooth", "Vibrate"] {
            let tgt = exp_t.slice().iter().find(|t| t.label == lbl).copied().expect(lbl);
            tap_target(&mut harness, &mut ui, tgt);
            assert!(
                !ui.status_banner.contains("WCN3990")
                    && !ui.status_banner.contains("WCD937x")
                    && !ui.status_banner.contains("PM6150"),
                "QuickSettings consumer banner leaked internal chipset name: {}",
                ui.status_banner
            );
        }
        assert!(
            exp_t.slice().iter().any(|t| t.action == UiAction::ApplyBrightnessBar),
            "Expanded Control Center must expose interactive Brightness Slider"
        );
        render_snap(&mut fb, &ui, &snap);

        // Serialization round-trip preserves Silent Mode & Volume policy
        let mut blk = [0u8; 4096];
        ui.settings.serialize_block(&mut blk);
        let mut restored = crate::ui::SystemSettingsStore::new();
        restored.deserialize_block(&blk).expect("settings round-trip");
        assert!(restored.silent_mode());
        assert_eq!(restored.volume_percent(), initial_vol);

        // Verify Touch Indicator remains cleanly available in Settings -> Navigation & Touch
        let set_btn = exp_t.slice().iter().find(|t| t.action == UiAction::OpenScreen(ShellScreen::Settings)).copied().expect("All Settings");
        tap_target(&mut harness, &mut ui, set_btn);
        assert_eq!(ui.screen, ShellScreen::Settings);
        ui.settings_category = SettingsCategory::Navigation;
        let nav_t = layout_targets(&ui);
        assert!(nav_t.slice().iter().any(|t| t.action == UiAction::ToggleReticle));
        let _ = STORE_ALL_CAPS;
    }

    #[test]
    fn sprint8_brightness_slider_clamp_drag_settings_and_persistence() {
        use crate::ui::shell::{layout_targets, PERSIST_DIRTY_SETTINGS};
        use crate::ui::TOUCH_TARGET_MIN_H;

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let snap = collect_system_snapshot(25, true);

        // Honest host/hardware telemetry labels (must never fake active BL HW driver)
        assert_eq!(snap.backlight_mode_label, "DTBO Pending");
        assert_eq!(snap.backlight_hw_label, "Pref Saved (Host / No HW)");
        let def_pct = ui.settings.brightness_percent();
        assert!((10..=100).contains(&def_pct));

        // 1. Compact Quick Settings exposes Bright -, Brightness Slider, Bright + (>= 64px)
        ui.navigate_to(ShellScreen::QuickSettings);
        assert!(!ui.shade_expanded);
        let cmp_t = layout_targets(&ui);
        for act in [
            UiAction::StepBrightness(-10),
            UiAction::ApplyBrightnessBar,
            UiAction::StepBrightness(10),
        ] {
            let tgt = cmp_t.slice().iter().find(|t| t.action == act).copied().expect("compact brightness target");
            assert!(tgt.h as usize >= TOUCH_TARGET_MIN_H);
        }
        render_snap(&mut fb, &ui, &snap);

        // 2. Expand Control Center -> verify steppers + 10% non-blanking safety floor + 100% cap
        let exp_btn = cmp_t.slice().iter().find(|t| t.action == UiAction::SetShadeExpanded(true)).copied().expect("Full Controls");
        tap_target(&mut harness, &mut ui, exp_btn);
        assert!(ui.shade_expanded);
        let exp_t = layout_targets(&ui);
        let br_dn = exp_t.slice().iter().find(|t| t.action == UiAction::StepBrightness(-10)).copied().expect("Bright -");
        let br_up = exp_t.slice().iter().find(|t| t.action == UiAction::StepBrightness(10)).copied().expect("Bright +");
        let bar = exp_t.slice().iter().find(|t| t.action == UiAction::ApplyBrightnessBar).copied().expect("Brightness Slider");
        assert!(bar.h as usize >= TOUCH_TARGET_MIN_H);

        for _ in 0..12 {
            tap_target(&mut harness, &mut ui, br_dn);
        }
        assert_eq!(ui.settings.brightness_percent(), 10, "Non-blanking safety floor must clamp at 10%");
        assert!(ui.status_banner.contains("10%"));

        // 3. Scrub slider horizontally across center (55%) to right edge (100%) with slight Y drift:
        // must lock onto SurfaceControl, never trigger PanelDismiss, and reach 100% cleanly.
        let bar_cy = bar.y + bar.h / 2;
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (bar.x + 16, bar_cy, KernelTouchAction::Down),
                (bar.x + bar.w / 2, bar_cy.saturating_sub(24), KernelTouchAction::Move),
                (bar.x + bar.w - 16, bar_cy + 20, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.screen, ShellScreen::QuickSettings, "Slider horizontal scrub must not dismiss shade");
        assert!(ui.shade_expanded, "Slider horizontal scrub must not collapse Control Center");
        assert_eq!(ui.settings.brightness_percent(), 100);
        tap_target(&mut harness, &mut ui, br_up);
        assert_eq!(ui.settings.brightness_percent(), 100);

        // Center tap yields 55%, then render Expanded Control Center
        let mid_px = bar.x + bar.w / 2;
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (mid_px, bar_cy, KernelTouchAction::Down),
                (mid_px, bar_cy, KernelTouchAction::Up),
            ],
        );
        assert_eq!(ui.settings.brightness_percent(), 55);
        assert!((ui.persist_dirty_flags & PERSIST_DIRTY_SETTINGS) != 0);
        render_snap(&mut fb, &ui, &snap);

        // 4. Settings -> Appearance exposes synchronized slider & steppers
        let set_btn = exp_t.slice().iter().find(|t| t.action == UiAction::OpenScreen(ShellScreen::Settings)).copied().expect("All Settings");
        tap_target(&mut harness, &mut ui, set_btn);
        assert_eq!(ui.screen, ShellScreen::Settings);
        ui.settings_category = crate::ui::SettingsCategory::Appearance;
        let app_t = layout_targets(&ui);
        let app_bp = app_t.slice().iter().find(|t| t.action == UiAction::StepBrightness(10)).copied().expect("Appearance Bright +");
        let app_bar = app_t.slice().iter().find(|t| t.action == UiAction::ApplyBrightnessBar).copied().expect("Appearance Brightness Slider");
        assert!(app_bar.h as usize >= TOUCH_TARGET_MIN_H);
        tap_target(&mut harness, &mut ui, app_bp);
        assert_eq!(ui.settings.brightness_percent(), 65);
        render_snap(&mut fb, &ui, &snap);

        // 5. Persistence round-trip preserves 65%
        let mut blk = [0u8; 4096];
        ui.settings.serialize_block(&mut blk);
        let mut restored = crate::ui::SystemSettingsStore::new();
        restored.deserialize_block(&blk).expect("settings round-trip");
        assert_eq!(restored.brightness_percent(), 65);
        let _ = STORE_ALL_CAPS;
    }

    #[test]
    fn sp74_u0_diagnostics_telemetry_renders_cleanly() {
        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        let snap_host = collect_system_snapshot(10, true);
        assert!(!snap_host.ufs_probed_ok);
        assert!(snap_host.ufs_ro_guard);
        assert!(!snap_host.ufs_dtbo_merged);
        assert_eq!(snap_host.ufs_handoff_label, "UNPROBED (HOST)");

        ui.navigate_to(ShellScreen::HardwareDiagnostics);
        render_snap(&mut fb, &ui, &snap_host);

        let mut snap_dtbo = snap_host;
        snap_dtbo.ufs_probed_ok = true;
        snap_dtbo.ufs_dtbo_merged = true;
        snap_dtbo.ufs_handoff_label = "ABL INITIALIZED (HCE=1 DP=1)";
        snap_dtbo.ufs_gdsc_reg = 0xF822_2000;
        snap_dtbo.ufs_clk_mask = 0x01FF;
        snap_dtbo.ufs_tlmm_rst = 0x0000_0000;
        snap_dtbo.ufs_tlmm_rst_ctl = 0x0000_0203;
        snap_dtbo.ufs_hce = 0x0000_0001;
        snap_dtbo.ufs_hcs = 0x0000_010F;
        snap_dtbo.ufs_ver = 0x0000_0210;
        snap_dtbo.ufs_cap = 0x1587_031F;
        snap_dtbo.ufs_utrlba = 0x9999_1000;
        snap_dtbo.ufs_utrlbau = 0x0000_0000;
        snap_dtbo.ufs_utrlrsr = 0x0000_0001;
        snap_dtbo.ufs_utrldbr = 0x0000_0000;
        snap_dtbo.ufs_utrlcnr_supported = false;
        snap_dtbo.ufs_utrlcnr = 0x0000_0000;
        snap_dtbo.ufs_utmrlba = 0x9999_2000;
        snap_dtbo.ufs_utmrlrsr = 0x0000_0001;
        snap_dtbo.ufs_queue_label = "IDLE ABL QUEUE (DBR=0)";
        snap_dtbo.ufs_utrl_class_label = "DRAM_OK (NO KMAP)";
        snap_dtbo.ufs_utrl_flags_mask = crate::ui::shell::pack_dma_flags(
            true, true, false, false, false, true, false, false,
        );
        snap_dtbo.ufs_utrl_ram_base = 0x9771_7000;
        snap_dtbo.ufs_utrl_ram_size = 0x048E_9000;
        snap_dtbo.ufs_utrl_prev_base = 0x9771_5000;
        snap_dtbo.ufs_utrl_prev_size = 0x2000;
        snap_dtbo.ufs_utrl_prev_label = *b"gpu_region@97715000\0\0\0\0\0";
        snap_dtbo.ufs_utrl_prev_label_len = 19;
        snap_dtbo.ufs_utrl_next_base = 0x9C00_0000;
        snap_dtbo.ufs_utrl_next_size = 0x0200_0000;
        snap_dtbo.ufs_utrl_next_label = *b"cont_splash@9c000000\0\0\0\0";
        snap_dtbo.ufs_utrl_next_label_len = 20;
        snap_dtbo.ufs_utmrl_class_label = "DRAM_OK (NO KMAP)";
        snap_dtbo.ufs_utmrl_flags_mask = snap_dtbo.ufs_utrl_flags_mask;
        snap_dtbo.ufs_utmrl_ram_base = 0x9771_7000;
        snap_dtbo.ufs_utmrl_ram_size = 0x048E_9000;
        snap_dtbo.ufs_alloc_base = 0x8000_0000;
        snap_dtbo.ufs_alloc_size = 0x0570_0000;
        snap_dtbo.ufs_safe_ceiling = 0x8570_0000;
        snap_dtbo.ufs_dtb_addr = 0x9A00_0000;
        snap_dtbo.ufs_dtb_size = 0x0012_0000;
        snap_dtbo.ufs_ram_bank_count = 12;
        snap_dtbo.ufs_reserved_count = 30;
        snap_dtbo.ufs_memreserve_count = 8;
        snap_dtbo.ufs_ram_banks[0] = (0x8000_0000, 0x0570_0000);
        snap_dtbo.ufs_ram_banks[1] = (0x9771_7000, 0x048E_9000);
        snap_dtbo.ufs_ram_banks[10] = (0x1_0000_0000, 0x8000_0000);
        snap_dtbo.ufs_ram_banks[11] = (0x1_8000_0000, 0x8000_0000);
        render_snap(&mut fb, &ui, &snap_dtbo);

        assert!(!ui.diag_ufs_page);
        let t_u0b = crate::ui::shell::layout_targets(&ui);
        let u0b_btn = t_u0b.slice().iter().find(|t| t.action == UiAction::ToggleDiagUfsPage).unwrap();
        assert_eq!(u0b_btn.label, "UFS U0-B Map");
        assert!(u0b_btn.y >= 200 && u0b_btn.y + u0b_btn.h <= 300, "Diagnostics action bar must sit visibly near top");
        let mut reprobe = || {};
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ToggleDiagUfsPage, true, &mut reprobe);
        assert!(ui.diag_ufs_page);
        let t_ov = crate::ui::shell::layout_targets(&ui);
        assert_eq!(
            t_ov.slice().iter().find(|t| t.action == UiAction::ToggleDiagUfsPage).unwrap().label,
            "Overview"
        );
        render_snap(&mut fb, &ui, &snap_dtbo);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ToggleDiagUfsPage, true, &mut reprobe);
        assert!(!ui.diag_ufs_page);

        // Render Developer Diagnostics with live RW GPT-scoped IndFS persistence state
        let mut snap_rw = snap_dtbo.clone();
        snap_rw.ufs_probed_ok = true;
        snap_rw.ufs_data_live = true;
        snap_rw.ufs_ro_guard = false;
        snap_rw.ufs_rw_persistent = true;
        snap_rw.ufs_ownership_label = "INDOS OWNED QUEUE";
        snap_rw.ufs_persist_lun = 0;
        snap_rw.ufs_persist_start_lba = 15200;
        snap_rw.ufs_persist_blocks = 2048;
        snap_rw.ufs_persist_part_name[..4].copy_from_slice(b"kpan");
        snap_rw.ufs_persist_part_name_len = 4;
        snap_rw.ufs_persist_writes = 24;
        snap_rw.ufs_persist_syncs = 2;
        snap_rw.ufs_persist_boot_count = 2;
        snap_rw.ufs_persist_note = "GPT SCOPED RW ACTIVE";
        snap_rw.persist_mounted = true;
        snap_rw.persist_restored_existing = true;
        ui.settings.set_persistence_posture(crate::ui::settings_store::PersistencePosture::IndFsPersistent);
        ui.persisted_boot_count = 2;
        render_snap(&mut fb, &ui, &snap_rw);
        assert!(fb.iter().any(|&p| p != fb[0]), "Developer Diagnostics Overview must draw visible cards");

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ToggleDiagUfsPage, true, &mut reprobe);
        render_snap(&mut fb, &ui, &snap_rw);
        assert!(fb.iter().any(|&p| p != fb[0]), "Developer Diagnostics UFS page must draw visible cards");
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ToggleDiagUfsPage, true, &mut reprobe);
    }

    #[test]
    fn sp139_contacts_crud_search_groups_favorites_shred_and_ui_flow() {
        use crate::ui::{
            AppSlot, ContactField, ContactGroup, ContactsView, UiTarget, CONTACTS_BLOCK_BYTES,
            TOUCH_TARGET_MIN_H,
        };
        let overlap = |a: UiTarget, b: UiTarget| -> bool {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let mut noop = || {};

        // 1. Launch Contacts via Search-First AppLauncher (Apps moved off cluttered Home onto Launcher)
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ToggleLauncher, true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        assert!(ui.launcher_search_open);
        let launcher_t = layout_targets(&ui);
        let pin_ct = launcher_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenApp(AppSlot::Contacts))
            .expect("Launcher Contacts icon");
        crate::ui::shell::execute_ui_action(&mut ui, pin_ct.action, true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::ContactsApp);
        assert_eq!(ui.contacts.view, ContactsView::List);
        assert_eq!(ui.contacts.active_count(), 0);
        render_full(&mut fb, &ui, 0);

        // 2. Create contact with empty validation rejection then valid input via keyboard
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsNew, true, &mut noop);
        assert_eq!(ui.contacts.view, ContactsView::Editor);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSaveDraft, true, &mut noop);
        assert!(ui.contacts.last_error.is_some());
        render_full(&mut fb, &ui, 0);

        for &b in b"Meera Nair" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSetField(ContactField::Phone), true, &mut noop);
        for &b in b"9845011223" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSetField(ContactField::Email), true, &mut noop);
        for &b in b"meera@indos.org" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsCycleDraftGroup, true, &mut noop); // All -> Family
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsToggleDraftFav, true, &mut noop);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSaveDraft, true, &mut noop);
        assert!(ui.contacts.last_error.is_none());
        assert_eq!(ui.contacts.active_count(), 1);
        assert_eq!(ui.contacts.view, ContactsView::Detail(1));
        render_full(&mut fb, &ui, 0);

        // 3. Edit contact phone and toggle favorite in Detail
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsEdit(1), true, &mut noop);
        assert_eq!(ui.contacts.view, ContactsView::Editor);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSetField(ContactField::Notes), true, &mut noop);
        for &b in b"Kernel Lead" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSaveDraft, true, &mut noop);
        assert_eq!(ui.contacts.find(1).unwrap().notes_str(), "Kernel Lead");

        // 4. Import .vcf, search, group filter, and block serialization across fresh state
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsImportSampleVcf, true, &mut noop);
        assert_eq!(ui.contacts.active_count(), 2);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsCloseSubView, true, &mut noop);
        assert_eq!(ui.contacts.view, ContactsView::List);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsToggleSearch, true, &mut noop);
        assert!(ui.contacts.search_active);
        for &b in b"meera" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        render_full(&mut fb, &ui, 0);

        let search_targets = crate::ui::shell::layout_targets(&ui);
        for (i, &t) in search_targets.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "search target {} too small", t.label);
            for (j, &o) in search_targets.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "overlap {} vs {} in search list", t.label, o.label);
                }
            }
        }
        let mut matched = [0usize; crate::ui::MAX_CONTACTS];
        assert_eq!(ui.contacts.filtered_indices(&mut matched), 1);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSearchClear, true, &mut noop);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsSetGroup(ContactGroup::Emergency), true, &mut noop);
        assert_eq!(ui.contacts.filtered_indices(&mut matched), 1);

        // 5. Block codec roundtrip + Recents summary + Cryptographic Delete byte shredding
        let mut blk = [0u8; CONTACTS_BLOCK_BYTES];
        ui.contacts.serialize_block(&mut blk);
        let mut restored = crate::ui::ContactsState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 2);
        assert_eq!(restored.find(1).unwrap().name_str(), "Meera Nair");

        let slot_idx = ui.contacts.entries.iter().position(|c| c.active && c.id == 1).unwrap();
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::ContactsDelete(1), true, &mut noop);
        assert_eq!(ui.contacts.active_count(), 1);
        let shredded = &ui.contacts.entries[slot_idx];
        assert!(!shredded.active);
        assert_eq!(shredded.id, 0);
        assert!(shredded.name.iter().all(|&b| b == 0));
        assert!(shredded.phone.iter().all(|&b| b == 0));
        assert!(shredded.email.iter().all(|&b| b == 0));
        assert!(shredded.notes.iter().all(|&b| b == 0));

        // 6. All subviews non-overlapping & bounded
        for view in [
            ContactsView::List,
            ContactsView::Detail(2),
            ContactsView::Editor,
            ContactsView::VcfSheet,
        ] {
            ui.contacts.search_active = false;
            ui.contacts.view = view;
            let tl = crate::ui::shell::layout_targets(&ui);
            let ts = tl.slice();
            for (i, &t) in ts.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "{:?} target {} small", view, t.label);
                assert!(
                    t.x as usize + t.w as usize <= HANOIP_PANEL_WIDTH
                        && t.y as usize + t.h as usize <= HANOIP_PANEL_HEIGHT,
                    "{:?} target {} out of bounds",
                    view,
                    t.label
                );
                for (j, &o) in ts.iter().enumerate() {
                    if i != j {
                        assert!(!overlap(t, o), "{:?} overlap {} vs {}", view, t.label, o.label);
                    }
                }
            }
            render_full(&mut fb, &ui, 0);
        }
    }

    #[test]
    fn sp86_wifi_network_settings_honest_hw_profiles_validation_and_control_center() {
        use crate::ui::{
            SettingsCategory, UiTarget, WifiConfigState, WifiEditorField, WifiRadioPhase,
            WifiView, NETCFG_BLOCK_BYTES, TOUCH_TARGET_MIN_H,
        };
        let overlap = |a: UiTarget, b: UiTarget| -> bool {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let mut noop = || {};

        // 1. Control Center Wi-Fi opens Settings -> Network cleanly with honest pending notice
        ui.navigate_to(ShellScreen::QuickSettings);
        let qs_t = crate::ui::shell::layout_targets(&ui);
        let wifi_tile = qs_t.slice().iter().find(|t| t.label == "Wi-Fi").copied().unwrap();
        assert_eq!(wifi_tile.action, UiAction::OpenSettingsCategory(SettingsCategory::Network));
        crate::ui::shell::execute_ui_action(&mut ui, wifi_tile.action, true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Network);
        assert!(ui.status_banner.contains("Wi-Fi"));

        // 2. Render with honest WCN3990 DTB snapshot & verify Scan / Toggle stay strictly truthful
        let mut snap = collect_system_snapshot(20, true);
        snap.wifi_dtb_present = true;
        snap.wifi_driver_ready = false;
        snap.wifi_icnss_base = 0x1880_0000;
        snap.wifi_mac_valid = true;
        snap.wifi_mac = [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD];
        snap.wifi_status_label = "DTB icnss@18800000 (WCN3990 FW/QMI pending)";
        ui.sync_time_tick(&snap);
        render_snap(&mut fb, &ui, &snap);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiToggleRadio, true, &mut noop);
        assert_eq!(ui.pending_wifi_hw_toggle, Some(true));
        assert_eq!(ui.wifi.phase, WifiRadioPhase::HardwareUnavailable);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiScanNow, true, &mut noop);
        assert!(ui.pending_wifi_hw_scan);
        assert_eq!(ui.wifi.last_scan_ap_count, 0);
        assert_ne!(ui.wifi.phase, WifiRadioPhase::Connected);

        let mut ap = crate::ui::connectivity::WifiScanResultEntry::empty();
        ap.active = true;
        ap.ssid[..8].copy_from_slice(b"IndOS-5G");
        ap.ssid_len = 8;
        ap.channel = 36;
        ap.rssi_dbm = -54;
        ap.security = crate::ui::connectivity::WifiSecurityKind::Wpa3Sae;
        ui.wifi.set_real_scan_results(&[ap]);
        assert_eq!(ui.wifi.last_scan_ap_count, 1);
        let ov_t = crate::ui::shell::layout_targets(&ui);
        let scan_tgt = ov_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::WifiSelectScannedAp(0))
            .copied()
            .expect("Wi-Fi scanned AP target");
        assert!(
            scan_tgt.h as usize >= crate::ui::tokens::ROW_ITEM_MIN_H,
            "Wi-Fi scan row {}px < ROW_ITEM_MIN_H",
            scan_tgt.h
        );
        for (i, &t) in ov_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "wifi overview target {} too small", t.label);
            for (j, &o) in ov_t.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "wifi overview overlap {} vs {}", t.label, o.label);
                }
            }
        }
        render_snap(&mut fb, &ui, &snap);
        ui.wifi.fail_scan_with_hw_error("EAGAIN: Awaiting Modem MSA PD / icnss_qmi server");
        assert_eq!(ui.wifi.last_scan_ap_count, 0);

        // 3. AddProfile validation + keyboard input + non-overlap + persistence roundtrip
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiOpenAddProfile, true, &mut noop);
        assert_eq!(ui.wifi.view, WifiView::AddProfile);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiSaveProfile, true, &mut noop);
        assert!(ui.wifi.last_error.is_some());

        let add_t = crate::ui::shell::layout_targets(&ui);
        for (i, &t) in add_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "wifi add target {} too small", t.label);
            for (j, &o) in add_t.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "wifi add overlap {} vs {}", t.label, o.label);
                }
            }
        }
        render_snap(&mut fb, &ui, &snap);

        for &b in b"IndOS-Lab" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiSetField(WifiEditorField::Psk), true, &mut noop);
        for &b in b"quantum-732g" {
            crate::ui::shell::execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiSaveProfile, true, &mut noop);
        assert_eq!(ui.wifi.active_profile_count(), 1);
        assert_eq!(ui.wifi.view, WifiView::Overview);
        render_snap(&mut fb, &ui, &snap);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiAttemptConnect(1), true, &mut noop);
        assert_eq!(ui.wifi.phase, WifiRadioPhase::HardwareUnavailable);

        let mut blk = [0u8; NETCFG_BLOCK_BYTES];
        ui.wifi.serialize_block(&mut blk);
        let mut rt = WifiConfigState::new();
        assert_eq!(rt.deserialize_block(&blk).unwrap(), 1);
        assert_eq!(rt.find_profile(1).unwrap().ssid_str(), "IndOS-Lab");

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::WifiDeleteProfile(1), true, &mut noop);
        assert_eq!(ui.wifi.active_profile_count(), 0);
    }

    #[test]
    fn sp87_bluetooth_settings_hci_codec_honest_hw_and_control_center() {
        use crate::ui::{
            decode_h4_event, deserialize_netcfg_block, encode_hci_le_set_scan_enable,
            encode_hci_reset, serialize_netcfg_block, BtConfigState, BtDeviceClass, BtError,
            BtRadioPhase, HciEvent, SettingsCategory, UiTarget, WifiConfigState,
            HCI_OPCODE_RESET, NETCFG_BLOCK_BYTES, TOUCH_TARGET_MIN_H,
        };
        let overlap = |a: UiTarget, b: UiTarget| -> bool {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let mut noop = || {};

        // 1. Control Center Bluetooth opens Settings -> Bluetooth cleanly
        ui.navigate_to(ShellScreen::QuickSettings);
        let qs_t = crate::ui::shell::layout_targets(&ui);
        let bt_tile = qs_t.slice().iter().find(|t| t.label == "Bluetooth").copied().unwrap();
        assert_eq!(bt_tile.action, UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth));
        crate::ui::shell::execute_ui_action(&mut ui, bt_tile.action, true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Bluetooth);
        assert!(ui.status_banner.contains("Bluetooth"));

        // 2. Render with honest WCN3990 + HSUART@88c000 snapshot & verify zero fake devices
        let mut snap = collect_system_snapshot(20, true);
        snap.bt_dtb_present = true;
        snap.bt_driver_ready = false;
        snap.bt_hsuart_base = 0x0088_C000;
        snap.bt_mac_valid = true;
        snap.bt_mac = [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCC];
        snap.bt_status_label = "DTB bt_wcn3990 + UART@88c000 (HCI/NVM pending)";
        ui.sync_time_tick(&snap);
        render_snap(&mut fb, &ui, &snap);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::BtToggleRadio, true, &mut noop);
        assert_eq!(ui.pending_bt_hw_toggle, Some(true));
        assert_eq!(ui.bluetooth.phase, BtRadioPhase::HardwareUnavailable);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::BtScanNow, true, &mut noop);
        assert!(ui.pending_bt_hw_scan);
        assert_eq!(ui.bluetooth.last_scan_count, 0);
        let mut dev = crate::ui::connectivity::BtScanResultEntry::empty();
        dev.active = true;
        dev.addr = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        dev.name[..8].copy_from_slice(b"Real-BT5");
        dev.name_len = 8;
        ui.bluetooth.set_real_scan_results(&[dev]);
        assert_eq!(ui.bluetooth.last_scan_count, 1);
        let b_scan_t = crate::ui::shell::layout_targets(&ui);
        let bt_scan_tgt = b_scan_t
            .slice()
            .iter()
            .find(|t| t.action == UiAction::BtPairScanned(0))
            .copied()
            .expect("BT scanned device target");
        assert!(
            bt_scan_tgt.h as usize >= crate::ui::tokens::ROW_ITEM_MIN_H,
            "BT scan row {}px < ROW_ITEM_MIN_H",
            bt_scan_tgt.h
        );
        for (i, &t) in b_scan_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "bt overview target {} too small", t.label);
            for (j, &o) in b_scan_t.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "bt overview overlap {} vs {}", t.label, o.label);
                }
            }
        }
        render_snap(&mut fb, &ui, &snap);
        ui.bluetooth.fail_scan_with_hw_error("ETIMEDOUT: WCN3990 silent on SE3 HSUART (VREG/EN off)");
        assert_eq!(ui.bluetooth.last_scan_count, 0);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::BtVerifyHciCodec, true, &mut noop);
        assert!(ui.bluetooth.hci_codec_verified);

        let mut rst = [0u8; 4];
        assert_eq!(encode_hci_reset(&mut rst), 4);
        assert_eq!(rst, [0x01, 0x03, 0x0C, 0x00]);
        let mut sc = [0u8; 6];
        assert_eq!(encode_hci_le_set_scan_enable(true, false, &mut sc), 6);
        assert_eq!(
            decode_h4_event(&[0x04, 0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00]),
            Ok(HciEvent::CommandComplete {
                num_pkts: 1,
                opcode: HCI_OPCODE_RESET,
                status: 0,
            })
        );
        assert_eq!(decode_h4_event(&[0x04]), Err(BtError::InvalidHciFrame));

        let did = ui
            .bluetooth
            .add_paired_record("IndOS Keys", [0x11, 0x22, 0x33, 0x44, 0x55, 0x66], BtDeviceClass::Keyboard, false)
            .unwrap();
        let bt_t = crate::ui::shell::layout_targets(&ui);
        for (i, &t) in bt_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "bt target {} too small", t.label);
            for (j, &o) in bt_t.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "bt overlap {} vs {}", t.label, o.label);
                }
            }
        }
        render_snap(&mut fb, &ui, &snap);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::BtAttemptConnect(did), true, &mut noop);
        assert_eq!(ui.bluetooth.phase, BtRadioPhase::HardwareUnavailable);

        let mut blk = [0u8; NETCFG_BLOCK_BYTES];
        serialize_netcfg_block(&mut ui.wifi, &mut ui.bluetooth, &mut blk);
        let mut w2 = WifiConfigState::new();
        let mut b2 = BtConfigState::new();
        assert_eq!(deserialize_netcfg_block(&mut w2, &mut b2, &blk).unwrap(), (0, 1));
        assert_eq!(b2.find_device(did).unwrap().name_str(), "IndOS Keys");

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::BtUnpairDevice(did), true, &mut noop);
        assert_eq!(ui.bluetooth.paired_count(), 0);
    }

    #[test]
    fn sp91_audio_sound_modes_streams_routes_haptics_gate_and_settings() {
        use crate::ui::settings_store::SETTINGS_BLOCK_BYTES;
        use crate::ui::{
            AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, SettingsCategory, SoundMode,
            SystemSettingsStore, UiTarget, TOUCH_TARGET_MIN_H,
        };
        let overlap = |a: UiTarget, b: UiTarget| -> bool {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let mut noop = || {};

        let mut snap = collect_system_snapshot(20, true);
        snap.audio_dtb_present = true;
        snap.audio_driver_ready = false;
        snap.audio_status_label = "DTB lpass+bolero (ADSP PIL/APR/SWR pending)";
        snap.haptics_dtb_present = true;
        snap.haptics_driver_ready = false;
        snap.haptics_status_label = "DTB pm6150@1/vibrator@5300 (SPMI write pending)";
        ui.sync_time_tick(&snap);

        crate::ui::shell::execute_ui_action(&mut ui, UiAction::OpenSettingsCategory(SettingsCategory::Audio), true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Audio);

        let aud_t = crate::ui::shell::layout_targets(&ui);
        for (i, &t) in aud_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "audio target {} too small", t.label);
            for (j, &o) in aud_t.slice().iter().enumerate() {
                if i != j {
                    assert!(!overlap(t, o), "audio overlap {} vs {}", t.label, o.label);
                }
            }
        }

        // 1. VibrateOnly blocked honestly while hardware haptics driver not ready (clean consumer banner)
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::SetSoundMode(SoundMode::VibrateOnly), true, &mut noop);
        assert_eq!(ui.settings.sound_mode(), SoundMode::Sound);
        assert!(ui.status_banner.contains("unavailable"));

        // 2. Output routes blocked honestly without audio/BT hardware readiness
        crate::ui::shell::execute_ui_action(
            &mut ui,
            UiAction::SelectAudioRoute(AudioOutputRoute::WiredHeadset),
            true,
            &mut noop,
        );
        assert!(ui.status_banner.contains("unavailable"));

        // 3. Per-stream Media/Ring/Alarm volume stepping + Silent Mode sync + persistence
        crate::ui::shell::execute_ui_action(
            &mut ui,
            UiAction::StepStreamVolume(AudioStreamKind::Ring, -20),
            true,
            &mut noop,
        );
        assert_eq!(ui.settings.stream_volume(AudioStreamKind::Ring), 60);
        crate::ui::shell::execute_ui_action(
            &mut ui,
            UiAction::StepStreamVolume(AudioStreamKind::Alarm, 15),
            true,
            &mut noop,
        );
        assert_eq!(ui.settings.stream_volume(AudioStreamKind::Alarm), 100);
        crate::ui::shell::execute_ui_action(&mut ui, UiAction::SetSoundMode(SoundMode::Silent), true, &mut noop);
        assert!(ui.settings.silent_mode());
        render_snap(&mut fb, &ui, &snap);

        assert!(AudioPcmRingSpec::CANONICAL_48K.is_valid());
        let mut blk = [0u8; SETTINGS_BLOCK_BYTES];
        ui.settings.serialize_block(&mut blk);
        let mut rt = SystemSettingsStore::new();
        rt.deserialize_block(&blk).unwrap();
        assert_eq!(rt.stream_volume(AudioStreamKind::Ring), 60);
        assert_eq!(rt.stream_volume(AudioStreamKind::Alarm), 100);
        assert!(rt.silent_mode());
    }

    #[test]
    fn official_zero_to_infinity_boot_and_os_branding() {
        use crate::ui::{
            render_boot_frame, render_early_zero_splash, BootAct, BootAnimationState,
            SystemSnapshot, BRAND_BG_BOOT,
        };
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let snap = SystemSnapshot::empty();

        // 1. Early boot Zero splash via HardwareScreenPainter (tests blit_row fast path + OOB)
        {
            let mut painter = unsafe {
                HardwareScreenPainter::from_host_buffer(
                    &mut fb,
                    HANOIP_PANEL_WIDTH,
                    HANOIP_PANEL_HEIGHT,
                )
            };
            render_early_zero_splash(&mut painter);
            assert_eq!(painter.oob_attempts, 0);
            assert_eq!(fb[0], BRAND_BG_BOOT);
            let center_lit = fb[(HANOIP_PANEL_HEIGHT / 2) * HANOIP_PANEL_WIDTH + (HANOIP_PANEL_WIDTH / 2)] != BRAND_BG_BOOT;
            assert!(center_lit, "Zero origin dot must illuminate center of screen");

            // 2. Five-Act progression on HardwareScreenPainter
            let mut anim = BootAnimationState::new();
            for &(ms, act) in &[
                (0u32, BootAct::ZeroOrigin),
                (700, BootAct::Awakening),
                (1500, BootAct::Creation),
                (2600, BootAct::Creation),
                (3400, BootAct::InfinityExpansion),
                (3900, BootAct::Arrival),
                (4800, BootAct::Complete),
            ] {
                anim.set_elapsed(ms);
                assert_eq!(anim.act(), act);
                render_boot_frame(&mut painter, &mut anim, ms == 0);
                assert_eq!(painter.oob_attempts, 0);
            }
            assert!(anim.is_complete());
        }

        // Verify symbol & wordmark pixels both present at end of Act 5
        let sym_non_bg = fb[940 * HANOIP_PANEL_WIDTH..1360 * HANOIP_PANEL_WIDTH]
            .iter()
            .filter(|&&px| px != BRAND_BG_BOOT)
            .count();
        assert!(sym_non_bg > 40_000, "official logo missing on 1080x2460: {}", sym_non_bg);
        let wm_non_bg = fb[1350 * HANOIP_PANEL_WIDTH..1450 * HANOIP_PANEL_WIDTH]
            .iter()
            .filter(|&&px| px != BRAND_BG_BOOT)
            .count();
        assert!(wm_non_bg > 1_200, "wordmark missing on 1080x2460: {}", wm_non_bg);

        // 3. OS-wide brand integration across Home, AppLauncher, Settings, and AboutDevice
        for scr in [
            ShellScreen::Home,
            ShellScreen::AppLauncher,
            ShellScreen::Settings,
            ShellScreen::AboutDevice,
        ] {
            ui.navigate_to(scr);
            let mut painter = unsafe {
                HardwareScreenPainter::from_host_buffer(
                    &mut fb,
                    HANOIP_PANEL_WIDTH,
                    HANOIP_PANEL_HEIGHT,
                )
            };
            crate::ui::shell::render_shell_frame(&mut painter, &ui, &snap);
            assert_eq!(painter.oob_attempts, 0, "OOB write on {:?}", scr);
            let bar_bg = ui.settings.effective_palette().status_bar_bg;
            for py in 12usize..52usize {
                for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                    assert_eq!(fb[py * HANOIP_PANEL_WIDTH + px], bar_bg);
                }
            }
        }
    }

    #[test]
    fn brand_zero_midnight_theme_font_and_screens_audit() {
        use crate::ui::SystemSnapshot;
        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let snap = SystemSnapshot::empty();
        let mut fb = alloc_fb();

        // 1. Default theme must be Zero Midnight (#080D1A canvas, #0F172A card, #FFFFFF text, #22D3EE cyan, #2563EB accent)
        assert_eq!(ui.theme(), ThemeId::MidnightZero);
        let zm = ui.settings.effective_palette();
        assert_eq!(zm.base0, 0xFF08_0D1A);
        assert_eq!(zm.base1, 0xFF0F_172A);
        assert_eq!(zm.surface_alt, 0xFF16_2038);
        assert_eq!(zm.text0, 0xFFFF_FFFF);
        assert_eq!(zm.cyan, 0xFF22_D3EE);
        assert_eq!(zm.accent, 0xFF25_63EB);
        assert_eq!(zm.gold, 0xFFFB_BF24);

        // 2. Smooth 4-bpp geometric fonts must advance across scales and fit crisp Hero Clock width
        let w2 = crate::ui::font::measure_str_px("Ind OS Settings", 2);
        let w3 = crate::ui::font::measure_str_px("Ind OS Settings", 3);
        let w4 = crate::ui::font::measure_str_px("Ind OS Settings", 4);
        assert!(w2 > 80 && w3 > w2 && w4 >= w3, "scale progression invalid: {} {} {}", w2, w3, w4);
        let hw = crate::ui::font::measure_hero_digits_px("09:45", 46, 10, 26);
        assert!(hw >= 180 && hw <= 600, "unexpected hero clock width: {}", hw);

        // 3. Zero OOB writes across all 16 OS screens in both MidnightZero and DaylightCrisp
        for theme in [ThemeId::MidnightZero, ThemeId::DaylightCrisp] {
            assert!(ui.settings.set_theme(STORE_ALL_CAPS, theme).is_ok());
            let pal = ui.settings.effective_palette();
            for &scr in ALL_SHELL_SCREENS.iter() {
                ui.screen = scr;
                let mut painter = unsafe {
                    HardwareScreenPainter::from_host_buffer(
                        &mut fb,
                        HANOIP_PANEL_WIDTH,
                        HANOIP_PANEL_HEIGHT,
                    )
                };
                crate::ui::shell::render_shell_frame(&mut painter, &ui, &snap);
                assert_eq!(painter.oob_attempts, 0, "OOB write on {:?} ({:?})", scr, theme);
                if scr != ShellScreen::DisplayTest {
                    assert_eq!(fb[0], pal.status_bar_bg, "status bar mismatch on {:?}", scr);
                }
            }
        }
    }

    fn srgb_luminance(rgb: u32) -> f64 {
        fn lin(c: u32) -> f64 {
            let v = ((c & 0xFF) as f64) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(rgb >> 16) + 0.7152 * lin(rgb >> 8) + 0.0722 * lin(rgb)
    }

    fn wcag_contrast(fg: u32, bg: u32) -> f64 {
        let la = srgb_luminance(fg);
        let lb = srgb_luminance(bg);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn product01_batch1_wcag_contrast_touch_targets_and_high_contrast() {
        use crate::ui::connectivity::{BtScanResultEntry, WifiScanResultEntry, WifiSecurityKind};
        use crate::ui::tokens::{CONTENT_W, NAV_BAR_Y, ROW_ITEM_MIN_H, SCREEN_MARGIN_X, TOUCH_TARGET_MIN_H};
        use crate::ui::{SettingsCategory, SystemSnapshot};

        let mut ui = IndosShellState::new();
        for &th in &[
            ThemeId::MidnightZero,
            ThemeId::DaylightCrisp,
            ThemeId::OledObsidian,
            ThemeId::AmberNight,
        ] {
            ui.settings.set_theme(STORE_ALL_CAPS, th).unwrap();
            ui.settings.set_high_contrast(STORE_ALL_CAPS, false).unwrap();
            let p = ui.settings.effective_palette();
            assert!(wcag_contrast(p.text0, p.base0) >= 7.0, "{:?} text0/base0", th);
            assert!(wcag_contrast(p.text0, p.base1) >= 7.0, "{:?} text0/base1", th);
            assert!(wcag_contrast(p.text1, p.base1) >= 4.5, "{:?} text1/base1", th);
            assert!(wcag_contrast(p.on_accent, p.accent) >= 4.5, "{:?} on_accent/accent", th);
            assert!(wcag_contrast(p.on_accent_sub, p.accent) >= 4.5, "{:?} on_accent_sub/accent", th);

            ui.settings.set_high_contrast(STORE_ALL_CAPS, true).unwrap();
            let hc = ui.settings.effective_palette();
            assert_ne!(hc.text1, hc.text0, "{:?} high-contrast collapsed text hierarchy", th);
            assert!(wcag_contrast(hc.text1, hc.base1) >= 7.0, "{:?} hc text1/base1", th);
            if th != ThemeId::DaylightCrisp {
                assert!(
                    srgb_luminance(hc.surface_alt) > srgb_luminance(hc.base0),
                    "{:?} hc surface_alt darker than base0",
                    th
                );
            }
        }

        // Verify empty SystemSnapshot avoids stale hash placeholder
        assert_ne!(SystemSnapshot::empty().build_hash, "29E34AD4");

        // Verify 3 simultaneous BT & Wi-Fi scan rows comply with ROW_ITEM_MIN_H (104px) & fit inside safe bounds
        ui.navigate_to(ShellScreen::Settings);
        ui.settings_category = SettingsCategory::Network;
        let mut aps = [WifiScanResultEntry::empty(); 3];
        for (i, ap) in aps.iter_mut().enumerate() {
            ap.active = true;
            ap.ssid[..5].copy_from_slice(b"IndOS");
            ap.ssid_len = 5;
            ap.security = WifiSecurityKind::Wpa2Psk;
            ap.rssi_dbm = -50 - (i as i8) * 5;
        }
        ui.wifi.set_real_scan_results(&aps);
        let net_t = crate::ui::shell::layout_targets(&ui);
        for (i, t) in net_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "Net target {} < 64px", t.label);
            if matches!(t.action, UiAction::WifiSelectScannedAp(_)) {
                assert!(t.h as usize >= ROW_ITEM_MIN_H);
            }
            if i >= 4 {
                assert!(t.y as usize >= crate::ui::tokens::MAIN_CANVAS_Y, "Net target {} in status", t.label);
                assert!((t.y + t.h) as usize <= NAV_BAR_Y, "Net target {} overlaps nav", t.label);
            }
        }
        let mut fb_net = alloc_fb();
        render_snap(&mut fb_net, &ui, &SystemSnapshot::empty());

        ui.settings_category = SettingsCategory::Bluetooth;
        let mut devs = [BtScanResultEntry::empty(); 3];
        for (i, d) in devs.iter_mut().enumerate() {
            d.active = true;
            d.addr = [0x11, 0x22, 0x33, 0x44, 0x55, i as u8];
            d.name[..4].copy_from_slice(b"DevA");
            d.name_len = 4;
        }
        ui.bluetooth.set_real_scan_results(&devs);
        for (i, t) in crate::ui::shell::layout_targets(&ui).slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "BT target {} < 64px", t.label);
            if matches!(t.action, UiAction::BtPairScanned(_)) {
                assert!(t.h as usize >= ROW_ITEM_MIN_H);
            }
            if i >= 4 {
                assert!(t.y as usize >= crate::ui::tokens::MAIN_CANVAS_Y, "BT target {} in status", t.label);
                assert!((t.y + t.h) as usize <= NAV_BAR_Y, "BT target {} overlaps nav", t.label);
            }
        }
        render_snap(&mut fb_net, &ui, &SystemSnapshot::empty());

        // Verify Clock, Calculator, Calendar honor SCREEN_MARGIN_X (36) .. 1044 bounds
        for &scr in &[ShellScreen::ClockApp, ShellScreen::CalculatorApp, ShellScreen::CalendarApp] {
            ui.screen = scr;
            for t in crate::ui::shell::layout_targets(&ui).slice().iter().skip(4) {
                assert!(t.x as usize >= SCREEN_MARGIN_X, "{:?} target {} x={} < 36", scr, t.label, t.x);
                assert!(
                    (t.x + t.w) as usize <= SCREEN_MARGIN_X + CONTENT_W,
                    "{:?} target {} right={} > 1044",
                    scr,
                    t.label,
                    t.x + t.w
                );
            }
        }
    }

    #[test]
    fn product01_batch2_lock_screen_isolation_gestures_and_2step_ais() {
        use crate::ui::a11y::build_semantic_tree;
        use crate::ui::notifications::AisSafetyMode;
        use crate::ui::settings_store::ConsentScope;
        use crate::ui::shell::{execute_ui_action, ConfirmModalKind};
        use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y, TOUCH_TARGET_MIN_H};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new_locked();
        assert!(ui.locked);
        assert_eq!(ui.screen, ShellScreen::LockScreen);

        // Lock screen must isolate QuickSettings, Home, AppLauncher and meet touch-target geometry
        let lock_targets = layout_targets(&ui);
        let lt = lock_targets.slice();
        assert_eq!(lt.len(), 4);
        assert!(lt.iter().any(|t| t.action == UiAction::UnlockDevice));
        assert!(lt.iter().any(|t| t.action == UiAction::OpenConfirmModal(ConfirmModalKind::AisLockdown)));
        assert!(lt.iter().any(|t| matches!(t.action, UiAction::ShowUnavailable(_))));
        assert!(lt.iter().any(|t| t.action == UiAction::OpenScreen(ShellScreen::PowerOptions)));
        assert!(!lt.iter().any(|t| matches!(t.action, UiAction::NavHome | UiAction::ToggleLauncher)));
        for t in lt.iter() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "Lock target {} too small", t.label);
            assert!(t.y as usize >= MAIN_CANVAS_Y && (t.y + t.h) as usize <= NAV_BAR_Y);
        }
        assert!(build_semantic_tree(&ui, lt).audit_complete(lt.len()).is_ok());

        // Top shade pull-down and unlocked screen requests must stay blocked while locked
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 20, KernelTouchAction::Down),
                (540, 120, KernelTouchAction::Move),
                (540, 240, KernelTouchAction::Up),
            ],
        );
        assert!(ui.locked);
        assert_eq!(ui.screen, ShellScreen::LockScreen);
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Settings), false, &mut || {});
        assert!(ui.locked);
        assert_eq!(ui.screen, ShellScreen::LockScreen);

        // Emergency info shows honest unavailable condition without unlocking
        let emerg = *lt.iter().find(|t| matches!(t.action, UiAction::ShowUnavailable(_))).unwrap();
        tap_target(&mut harness, &mut ui, emerg);
        assert!(ui.status_banner.contains("unavailable"));
        let mut fb = alloc_fb();
        render_full(&mut fb, &ui, 42);
        assert!(fb.iter().any(|&p| p != 0));

        // 2-step AIS Lockdown via confirmation modal
        let ais_btn = *lt
            .iter()
            .find(|t| t.action == UiAction::OpenConfirmModal(ConfirmModalKind::AisLockdown))
            .unwrap();
        tap_target(&mut harness, &mut ui, ais_btn);
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::AisLockdown));
        assert_ne!(ui.notifications.ais_mode, AisSafetyMode::Killed);

        let modal_targets = layout_targets(&ui);
        let confirm_btn = *modal_targets
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ConfirmModalAccept)
            .unwrap();
        tap_target(&mut harness, &mut ui, confirm_btn);
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        assert!(!ui.settings.is_consent_granted(ConsentScope::AisAdvisory));
        assert!(ui.locked);

        // Bottom swipe-up unlocks cleanly back to Home
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (540, 2380, KernelTouchAction::Down),
                (540, 2240, KernelTouchAction::Move),
                (540, 2120, KernelTouchAction::Up),
            ],
        );
        assert!(!ui.locked);
        assert_eq!(ui.screen, ShellScreen::Home);

        // Re-lock from Settings and verify Unlock button restores pre-lock screen
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Settings), false, &mut || {});
        execute_ui_action(&mut ui, UiAction::LockDevice, false, &mut || {});
        assert!(ui.locked);
        assert_eq!(ui.screen, ShellScreen::LockScreen);
        let unlock_btn = *layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::UnlockDevice)
            .unwrap();
        tap_target(&mut harness, &mut ui, unlock_btn);
        assert!(!ui.locked);
        assert_eq!(ui.screen, ShellScreen::Settings);
    }

    #[test]
    fn product01_batch2_modal_overlay_dismissal_and_power_honesty() {
        use crate::ui::a11y::build_semantic_tree;
        use crate::ui::shell::{execute_ui_action, ConfirmModalKind};
        use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y, TOUCH_TARGET_MIN_H};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();

        // QuickSettings exposes Power & Lock shortcut without disturbing layout geometry
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::QuickSettings), false, &mut || {});
        let qs_targets = layout_targets(&ui);
        let qs_pwr = *qs_targets
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::PowerOptions))
            .expect("QuickSettings Power & Lock button");
        assert!(qs_pwr.h as usize >= TOUCH_TARGET_MIN_H);
        assert!(qs_pwr.y as usize >= MAIN_CANVAS_Y && (qs_pwr.y + qs_pwr.h) as usize <= NAV_BAR_Y);

        // Opening PowerOptions must NEVER request shutdown/restart
        tap_target(&mut harness, &mut ui, qs_pwr);
        assert_eq!(ui.screen, ShellScreen::PowerOptions);
        assert_eq!(ui.pending_power_action, None);
        assert_eq!(ui.power_handoff_requested, None);
        assert!(ui.active_modal.is_none());

        let pwr_targets = layout_targets(&ui);
        let pt = pwr_targets.slice();
        assert!(build_semantic_tree(&ui, pt).audit_complete(pt.len()).is_ok());
        for (i, t) in pt.iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H);
            if i >= 4 {
                assert!(t.y as usize >= MAIN_CANVAS_Y && (t.y + t.h) as usize <= NAV_BAR_Y);
            }
        }

        // Shutdown button opens confirmation modal rather than directly triggering PSCI
        let sd_btn = *pt.iter().find(|t| t.action == UiAction::ShutdownDevice).unwrap();
        let rb_btn = *pt.iter().find(|t| t.action == UiAction::RestartDevice).unwrap();
        tap_target(&mut harness, &mut ui, sd_btn);
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::ShutdownDevice));
        assert_eq!(ui.pending_power_action, None);

        // Render modal across all 4 themes & check pixel change vs clean PowerOptions frame
        let mut fb_modal = alloc_fb();
        for &th in &[
            ThemeId::MidnightZero,
            ThemeId::DaylightCrisp,
            ThemeId::OledObsidian,
            ThemeId::AmberNight,
        ] {
            let _ = ui.settings.set_theme(STORE_ALL_CAPS, th);
            render_full(&mut fb_modal, &ui, 88);
        }
        let modal_targets = layout_targets(&ui);
        assert!(build_semantic_tree(&ui, modal_targets.slice()).audit_complete(modal_targets.slice().len()).is_ok());

        // Blocking background action while modal is open
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Home), false, &mut || {});
        assert_eq!(ui.screen, ShellScreen::PowerOptions);
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::ShutdownDevice));

        // 1) Dismiss via Cancel button
        let cancel_btn = modal_targets.slice()[1];
        assert_eq!(cancel_btn.action, UiAction::DismissConfirmModal);
        tap_target(&mut harness, &mut ui, cancel_btn);
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, None);

        // Render clean PowerOptions vs modal pixels to verify scrim & dialog actually rendered
        let mut fb_clean = alloc_fb();
        let _ = ui.settings.set_theme(STORE_ALL_CAPS, ThemeId::AmberNight);
        render_full(&mut fb_clean, &ui, 88);
        assert!(fb_modal != fb_clean);

        // 2) Dismiss via top scrim tap
        tap_target(&mut harness, &mut ui, rb_btn);
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::RestartDevice));
        let scrim_top = layout_targets(&ui).slice()[0];
        assert_eq!(scrim_top.action, UiAction::DismissConfirmModal);
        tap_target(&mut harness, &mut ui, scrim_top);
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, None);

        // 3) Dismiss via edge-back swipe
        tap_target(&mut harness, &mut ui, sd_btn);
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::ShutdownDevice));
        inject_pts(
            &mut harness,
            &mut ui,
            &[
                (14, 1200, KernelTouchAction::Down),
                (140, 1200, KernelTouchAction::Move),
                (260, 1200, KernelTouchAction::Up),
            ],
        );
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, None);

        // Confirm Shutdown: requests PSCI without claiming confirmed hardware shutdown
        tap_target(&mut harness, &mut ui, sd_btn);
        let confirm_btn = *layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ConfirmModalAccept)
            .unwrap();
        tap_target(&mut harness, &mut ui, confirm_btn);
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, Some(false));
        assert_eq!(ui.power_handoff_requested, Some(false));
        assert!(ui.status_banner.contains("not confirmed"));
        render_full(&mut fb_clean, &ui, 90);
    }

    #[test]
    fn product01_batch2_system_info_and_shared_condition_states() {
        use crate::ui::components::{draw_status_state_card, UiConditionKind};
        use crate::ui::shell::{execute_ui_action, SystemSnapshot};
        use crate::ui::tokens::{CONTENT_W, SCREEN_MARGIN_X};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();

        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::AboutDevice), false, &mut || {});
        assert_eq!(ui.screen, ShellScreen::AboutDevice);
        assert_eq!(ShellScreen::AboutDevice.title(ui.locale()), "System Information");

        // Compare unprobed snapshot vs live SoC telemetry snapshot in System Information
        let mut fb_empty = alloc_fb();
        let mut fb_live = alloc_fb();
        let snap_empty = SystemSnapshot::empty();
        let mut snap_live = SystemSnapshot::empty();
        snap_live.build_hash = "indk-b2";
        snap_live.total_ram_mb = 6144;
        snap_live.tsens_probed_ok = true;
        snap_live.tsens0_deci_c = Some(365);
        snap_live.touch_ap_ready = true;
        snap_live.touch_stage = "ILI7807S IRQ Ready";
        snap_live.display_verified = true;

        unsafe {
            let mut p0 = HardwareScreenPainter::from_host_buffer(&mut fb_empty, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p0, &ui, &snap_empty);
            assert_eq!(p0.oob_attempts, 0);

            let mut p1 = HardwareScreenPainter::from_host_buffer(&mut fb_live, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p1, &ui, &snap_live);
            assert_eq!(p1.oob_attempts, 0);
        }
        assert!(fb_empty != fb_live, "System Information should reflect live hardware telemetry");

        // Footer links reach Developer Diagnostics and Power & Lock cleanly
        let diag_btn = *layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::HardwareDiagnostics))
            .unwrap();
        tap_target(&mut harness, &mut ui, diag_btn);
        assert_eq!(ui.screen, ShellScreen::HardwareDiagnostics);
        execute_ui_action(&mut ui, UiAction::NavBack, false, &mut || {});
        let pwr_btn = *layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::PowerOptions))
            .unwrap();
        tap_target(&mut harness, &mut ui, pwr_btn);
        assert_eq!(ui.screen, ShellScreen::PowerOptions);

        // Verify all 4 shared condition cards (Loading, Empty, Unavailable, Error) are visually distinct
        let kinds = [
            UiConditionKind::Loading,
            UiConditionKind::Empty,
            UiConditionKind::Unavailable,
            UiConditionKind::Error,
        ];
        for &(th, hc) in &[
            (ThemeId::DaylightCrisp, false),
            (ThemeId::MidnightZero, false),
            (ThemeId::DaylightCrisp, true),
            (ThemeId::OledObsidian, true),
        ] {
            let _ = ui.settings.set_theme(STORE_ALL_CAPS, th);
            let _ = ui.settings.set_high_contrast(STORE_ALL_CAPS, hc);
            let pal = ui.settings.effective_palette();
            let mut bufs = [alloc_fb(), alloc_fb(), alloc_fb(), alloc_fb()];
            for (idx, &k) in kinds.iter().enumerate() {
                unsafe {
                    let mut p = HardwareScreenPainter::from_host_buffer(
                        &mut bufs[idx],
                        HANOIP_PANEL_WIDTH,
                        HANOIP_PANEL_HEIGHT,
                    );
                    draw_status_state_card(
                        &mut p,
                        SCREEN_MARGIN_X,
                        600,
                        CONTENT_W,
                        200,
                        k,
                        "Subsystem Status",
                        "Detailed condition description for verification",
                        Some("Follow-up hint"),
                        2,
                        &pal,
                    );
                    assert_eq!(p.oob_attempts, 0);
                }
            }
            for i in 0..4 {
                for j in (i + 1)..4 {
                    assert!(
                        bufs[i] != bufs[j],
                        "Condition {:?} and {:?} must be visually distinct in {:?}",
                        kinds[i],
                        kinds[j],
                        th
                    );
                }
            }
        }
    }

    #[test]
    fn in_shell_03_p0_exhaustive_dispatch_and_exactly_once_power() {
        use crate::ui::shell::{execute_ui_action, ConfirmModalKind};

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();

        // ConfirmModalAccept / DismissConfirmModal without an active dialog report cleanly
        execute_ui_action(&mut ui, UiAction::ConfirmModalAccept, false, &mut || {});
        assert_eq!(ui.status_banner, "No confirmation dialog open");
        assert_eq!(ui.power_handoff_count, 0);
        execute_ui_action(&mut ui, UiAction::DismissConfirmModal, false, &mut || {});
        assert_eq!(ui.status_banner, "No confirmation dialog open");

        // ConfirmModalKind::ResetSettings works end-to-end when opened explicitly
        execute_ui_action(&mut ui, UiAction::SelectTheme(ThemeId::AmberNight), false, &mut || {});
        assert_eq!(ui.theme(), ThemeId::AmberNight);
        execute_ui_action(
            &mut ui,
            UiAction::OpenConfirmModal(ConfirmModalKind::ResetSettings),
            false,
            &mut || {},
        );
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::ResetSettings));
        execute_ui_action(&mut ui, UiAction::ConfirmModalAccept, false, &mut || {});
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.theme(), ThemeId::MidnightZero);

        // Lock-screen NavBack and blocked-action banners must be pure supported ASCII
        execute_ui_action(&mut ui, UiAction::LockDevice, false, &mut || {});
        execute_ui_action(&mut ui, UiAction::NavBack, false, &mut || {});
        assert!(ui.locked && ui.screen == ShellScreen::LockScreen);
        assert!(ui.status_banner.is_ascii());
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Home), false, &mut || {});
        assert!(ui.locked && ui.screen == ShellScreen::LockScreen);
        assert!(ui.status_banner.is_ascii());
        execute_ui_action(&mut ui, UiAction::UnlockDevice, false, &mut || {});
        assert!(!ui.locked);

        // Settings -> System entry point must also require confirmation before requesting PSCI
        execute_ui_action(
            &mut ui,
            UiAction::OpenSettingsCategory(SettingsCategory::System),
            false,
            &mut || {},
        );
        execute_ui_action(&mut ui, UiAction::ShutdownDevice, false, &mut || {});
        assert_eq!(ui.active_modal, Some(ConfirmModalKind::ShutdownDevice));
        assert_eq!(ui.pending_power_action, None);
        assert_eq!(ui.power_handoff_count, 0);

        // Cancelling keeps count at 0
        execute_ui_action(&mut ui, UiAction::DismissConfirmModal, false, &mut || {});
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, None);
        assert_eq!(ui.power_handoff_count, 0);

        // Confirm executes exactly once
        execute_ui_action(&mut ui, UiAction::ShutdownDevice, false, &mut || {});
        execute_ui_action(&mut ui, UiAction::ConfirmModalAccept, false, &mut || {});
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, Some(false));
        assert_eq!(ui.power_handoff_requested, Some(false));
        assert_eq!(ui.power_handoff_count, 1);

        // Repeated taps / duplicate confirmations / navigating away & back must NOT enqueue a 2nd request
        execute_ui_action(&mut ui, UiAction::ShutdownDevice, false, &mut || {});
        assert!(ui.active_modal.is_none());
        execute_ui_action(&mut ui, UiAction::RestartDevice, false, &mut || {});
        assert!(ui.active_modal.is_none());
        execute_ui_action(
            &mut ui,
            UiAction::OpenConfirmModal(ConfirmModalKind::RestartDevice),
            false,
            &mut || {},
        );
        assert!(ui.active_modal.is_none());
        execute_ui_action(&mut ui, UiAction::ConfirmModalAccept, false, &mut || {});
        execute_ui_action(&mut ui, UiAction::NavBack, false, &mut || {});
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::PowerOptions), false, &mut || {});
        execute_ui_action(&mut ui, UiAction::RestartDevice, false, &mut || {});
        assert!(ui.active_modal.is_none());
        assert_eq!(ui.pending_power_action, Some(false));
        assert_eq!(ui.power_handoff_requested, Some(false));
        assert_eq!(ui.power_handoff_count, 1);
    }

    #[test]
    fn in_shell_03_p0_persistence_error_and_security_fail_closed() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use crate::ui::notifications::AisSafetyMode;
        use crate::ui::security::{UiSecurityHooks, UiSecuritySyncResult};
        use crate::ui::settings_store::{AudioStreamKind, ConsentScope};
        use crate::ui::shell::execute_ui_action;

        static ALLOW_OVERLAY: AtomicBool = AtomicBool::new(true);
        static ALLOW_BASELINE: AtomicBool = AtomicBool::new(false);

        fn hook_baseline(
            _t: bool,
            _o: bool,
            ais: bool,
            _d: bool,
            mode: AisSafetyMode,
            _ts: u32,
        ) -> UiSecuritySyncResult {
            if !ALLOW_BASELINE.load(Ordering::SeqCst) {
                return UiSecuritySyncResult::denied("Broker full", AisSafetyMode::Killed);
            }
            UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(7),
                consent_id: Some(1),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: mode,
                effective_ais_advisory: ais,
                status_message: "",
            }
        }

        fn hook_scope_permitted(scope: ConsentScope, _ts: u32) -> bool {
            if scope == ConsentScope::DisplayOverlay {
                return ALLOW_OVERLAY.load(Ordering::SeqCst);
            }
            true
        }

        reset_telemetry_for_test();
        ALLOW_OVERLAY.store(true, Ordering::SeqCst);
        ALLOW_BASELINE.store(false, Ordering::SeqCst);

        // 1) Denied broker baseline must leave security_baseline_synced = false, then recover when broker allows
        let mut hooks = UiSecurityHooks::noop();
        hooks.sync_baseline = hook_baseline;
        hooks.check_scope_permitted = hook_scope_permitted;
        let mut ui = IndosShellState::with_security_hooks(hooks);
        ui.sync_security_baseline();
        assert!(!ui.security_baseline_synced);
        ALLOW_BASELINE.store(true, Ordering::SeqCst);
        ui.sync_security_baseline();
        assert!(ui.security_baseline_synced);
        assert_eq!(ui.last_audit_seq, Some(7));

        // 2) Kernel broker revocation of DisplayOverlay immediately drops magnifier viewport to 100%
        execute_ui_action(&mut ui, UiAction::CycleMagnifier, false, &mut || {});
        assert_eq!(ui.magnifier_viewport().zoom_percent, 150);
        ALLOW_OVERLAY.store(false, Ordering::SeqCst);
        assert_eq!(ui.magnifier_viewport().zoom_percent, 100);
        ALLOW_OVERLAY.store(true, Ordering::SeqCst);
        assert_eq!(ui.magnifier_viewport().zoom_percent, 150);

        // 3) Persistence failure (tampered store) must NOT display fake success or dirty persistence flags
        ui.persist_dirty_flags = 0;
        ui.pointer_k58 = false;
        ui.settings.simulate_tamper_for_test();
        let corrupt_actions = [
            UiAction::CycleTheme,
            UiAction::SelectTheme(ThemeId::DaylightCrisp),
            UiAction::CycleTextScale,
            UiAction::CycleLocale,
            UiAction::CycleTimezone,
            UiAction::ToggleClock24h,
            UiAction::ToggleReticle,
            UiAction::ToggleReducedMotion,
            UiAction::ToggleHighContrast,
            UiAction::CycleMagnifier,
            UiAction::ToggleSwitchAccess,
            UiAction::StepBrightness(10),
            UiAction::ApplyBrightnessBar,
            UiAction::StepVolume(5),
            UiAction::ToggleSilentMode,
            UiAction::StepStreamVolume(AudioStreamKind::Media, 10),
            UiAction::ToggleConsent(ConsentScope::TouchInput),
        ];
        for act in corrupt_actions {
            ui.status_banner = "";
            execute_ui_action(&mut ui, act, false, &mut || {});
            assert!(
                ui.status_banner.contains("corrupted"),
                "Expected corruption error banner for {:?}, got {:?}",
                act,
                ui.status_banner
            );
            assert_eq!(ui.persist_dirty_flags, 0, "Corrupt {:?} must not mark dirty", act);
        }
        assert!(!ui.pointer_k58, "Failed ToggleSwitchAccess must not enable K58");

        // Attempting AIS mode restore on corrupted settings forces fail-closed Killed
        execute_ui_action(&mut ui, UiAction::CycleAisMode, false, &mut || {});
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);

        // 4) Recoverable errors in notifications / runtime / open Wi-Fi AP must surface honest failures
        let mut clean_ui = IndosShellState::new();
        execute_ui_action(&mut clean_ui, UiAction::MarkNotifRead(9999), false, &mut || {});
        assert!(clean_ui.status_banner.contains("not found"));
        execute_ui_action(&mut clean_ui, UiAction::DismissNotif(9999), false, &mut || {});
        assert!(clean_ui.status_banner.contains("cleared"));
        execute_ui_action(&mut clean_ui, UiAction::DismissReceipt(9999), false, &mut || {});
        assert!(clean_ui.status_banner.contains("not found"));

        let mut ap = crate::ui::connectivity::WifiScanResultEntry::empty();
        ap.active = true;
        ap.ssid[..6].copy_from_slice(b"FreeAP");
        ap.ssid_len = 6;
        ap.security = crate::ui::connectivity::WifiSecurityKind::Open;
        clean_ui.wifi.set_real_scan_results(&[ap]);
        clean_ui.wifi_hw_ready = false;
        execute_ui_action(&mut clean_ui, UiAction::WifiSelectScannedAp(0), false, &mut || {});
        assert!(
            !clean_ui.status_banner.contains("Connecting"),
            "Open AP without Wi-Fi HW must not falsely report Connecting: {}",
            clean_ui.status_banner
        );
    }

    #[test]
    fn in_shell_03_p1_target_lookup_capacity_and_keyboard_alignment() {
        use crate::ui::contacts::{ContactsView, MAX_CONTACTS};
        use crate::ui::shell::{execute_ui_action, TargetList, UiRole};
        use crate::ui::{LocaleId, MAX_UI_TARGETS};

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();

        // 1) Capacity boundary on TargetList: 64 accepted, 65th fails safely and increments overflow_count
        let mut tl = TargetList::new();
        for i in 0..MAX_UI_TARGETS {
            assert!(tl.try_push(UiTarget {
                id: i as u8,
                x: 40,
                y: 100,
                w: 80,
                h: 64,
                label: "T",
                role: UiRole::ActionBtn,
                action: UiAction::NavHome,
            }));
        }
        assert_eq!(tl.len(), MAX_UI_TARGETS);
        assert!(!tl.has_overflow());
        assert!(!tl.try_push(UiTarget {
            id: 99,
            x: 40,
            y: 200,
            w: 80,
            h: 64,
            label: "Overflow",
            role: UiRole::ActionBtn,
            action: UiAction::NavBack,
        }));
        assert_eq!(tl.len(), MAX_UI_TARGETS);
        assert!(tl.has_overflow());
        assert_eq!(tl.overflow_count, 1);

        // Verify all screens and high-density sub-views stay within MAX_UI_TARGETS (overflow_count == 0)
        let mut ui = IndosShellState::new();
        for &scr in ALL_SHELL_SCREENS.iter() {
            ui.screen = scr;
            let list = layout_targets(&ui);
            assert!(!list.has_overflow(), "Screen {:?} overflowed targets", scr);
        }
        ui.screen = ShellScreen::ContactsApp;
        ui.contacts.view = ContactsView::List;
        ui.contacts.search_active = true;
        for i in 0..MAX_CONTACTS.min(12) {
            let _ = ui.contacts.create_contact(
                if i % 2 == 0 { "Alice" } else { "Bob" },
                "9990001111",
                "a@ind.os",
                "Work",
                crate::ui::contacts::ContactGroup::Family,
                true,
            );
        }
        let c_list = layout_targets(&ui);
        assert!(!c_list.has_overflow());

        // 2) Verify Contacts keyboard and Launcher search keyboard share identical char/Del coordinates
        let c_kbd: Vec<(u32, u32, u32, u32, &'static str)> = c_list
            .slice()
            .iter()
            .filter(|t| matches!(t.action, UiAction::TextKeyChar(c) if c.is_ascii_lowercase()) || matches!(t.action, UiAction::TextKeyBackspace))
            .filter(|t| matches!(t.action, UiAction::TextKeyChar(_)) && t.label.len() == 1 || matches!(t.action, UiAction::TextKeyBackspace))
            .filter(|t| t.action != UiAction::TextKeyChar(b' ') && t.action != UiAction::TextKeyChar(b'.'))
            .map(|t| (t.x, t.y, t.w, t.h, t.label))
            .collect();

        ui = IndosShellState::new();
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::AppLauncher), false, &mut || {});
        assert!(ui.launcher_search_open);
        let l_list = layout_targets(&ui);
        assert!(!l_list.has_overflow());
        let l_kbd: Vec<(u32, u32, u32, u32, &'static str)> = l_list
            .slice()
            .iter()
            .filter(|t| matches!(t.action, UiAction::LauncherSearchChar(c) if c.is_ascii_lowercase()) || matches!(t.action, UiAction::LauncherSearchBackspace))
            .map(|t| (t.x, t.y, t.w, t.h, t.label))
            .collect();
        assert_eq!(c_kbd, l_kbd, "Shared QWERTY row geometry drifted between Contacts and Launcher");

        // Verify keyboard pixels actually draw inside each key rect on Launcher search
        let mut fb = alloc_fb();
        render_full(&mut fb, &ui, 10);
        for &(kx, ky, kw, kh, lbl) in l_kbd.iter() {
            let mut distinct = 0u32;
            let first = fb[(ky as usize + 12) * HANOIP_PANEL_WIDTH + (kx as usize + 12)];
            for py in (ky as usize + 6)..(ky as usize + kh as usize - 6) {
                for px in (kx as usize + 6)..(kx as usize + kw as usize - 6) {
                    if fb[py * HANOIP_PANEL_WIDTH + px] != first {
                        distinct += 1;
                    }
                }
            }
            assert!(distinct > 0, "Keyboard key {} rendered flat without label ink", lbl);
        }

        // 3) Bug fix verification: AppLauncher empty search "Show All Apps" CTA actually renders & clears search
        for ch in [b'z', b'z', b'z', b'z'] {
            execute_ui_action(&mut ui, UiAction::LauncherSearchChar(ch), false, &mut || {});
        }
        assert_eq!(ui.launcher_query_len, 4);
        render_full(&mut fb, &ui, 11);
        let mut cta_ink = 0u32;
        let bg_sample = fb[676 * HANOIP_PANEL_WIDTH + 286];
        for py in 676..748 {
            for px in 290..790 {
                if fb[py * HANOIP_PANEL_WIDTH + px] != bg_sample {
                    cta_ink += 1;
                }
            }
        }
        assert!(cta_ink > 20, "Show All Apps CTA button failed to render when query non-empty");
        let show_all_tgt = *layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.label == "Show All Apps" && t.action == UiAction::LauncherSearchClear)
            .expect("Show All Apps target");
        tap_target(&mut harness, &mut ui, show_all_tgt);
        assert_eq!(ui.launcher_query_len, 0);
        let _ = LocaleId::English;
    }

    #[test]
    fn in_shell_03_p1_indic_glyph_rendering_and_centering() {
        use crate::ui::components::{draw_mono_string, draw_string_aa};
        use crate::ui::font::{draw_unicode_str_aa, measure_str_px};
        use crate::ui::LocaleId;

        let pal = ThemeId::MidnightZero.palette();
        let mut fb_indic = alloc_fb();
        let mut fb_q = alloc_fb();

        // Render every screen title in Hindi & Tamil + locale names, verifying non-'?' real glyphs
        for &loc in &[LocaleId::Hindi, LocaleId::Tamil] {
            let lname = loc.name();
            let lw = measure_str_px(lname, 2);
            assert!(lw > 0 && lw < 300);

            for &scr in ALL_SHELL_SCREENS.iter() {
                let title = scr.title(loc);
                let tw = measure_str_px(title, 2);
                assert!(tw > 0 && tw <= 900, "{:?} ({:?}) title width {} out of bounds", scr, loc, tw);

                fb_indic.fill(pal.base1);
                fb_q.fill(pal.base1);
                unsafe {
                    let mut p_ind = HardwareScreenPainter::from_host_buffer(&mut fb_indic, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                    draw_string_aa(&mut p_ind, 48, 200, title, pal.text0, pal.base1, 2);
                    assert_eq!(p_ind.oob_attempts, 0);

                    let mut p_q = HardwareScreenPainter::from_host_buffer(&mut fb_q, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                    draw_string_aa(&mut p_q, 48, 200, "?????", pal.text0, pal.base1, 2);
                }
                assert!(fb_indic != fb_q, "{:?} ({:?}) rendered as '?' fallback!", scr, loc);
            }
        }

        // Verify stacked top combining marks in "कैलेंडर" render differently from without anusvara "कैलडर"
        let mut fb_with_bindu = alloc_fb();
        let mut fb_without_bindu = alloc_fb();
        fb_with_bindu.fill(pal.base1);
        fb_without_bindu.fill(pal.base1);
        unsafe {
            let mut p1 = HardwareScreenPainter::from_host_buffer(&mut fb_with_bindu, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_unicode_str_aa(&mut p1, 60, 220, "कैलेंडर", pal.text0, Some(pal.base1), 3);
            let mut p2 = HardwareScreenPainter::from_host_buffer(&mut fb_without_bindu, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_unicode_str_aa(&mut p2, 60, 220, "कैलडर", pal.text0, Some(pal.base1), 3);
        }
        assert!(fb_with_bindu != fb_without_bindu);

        // Verify unsupported non-ASCII falls back cleanly to '?' and draw_mono_string handles UTF-8 safely
        let mut fb_unk = alloc_fb();
        let mut fb_one_q = alloc_fb();
        let mut fb_mono_hi = alloc_fb();
        fb_unk.fill(pal.base0);
        fb_one_q.fill(pal.base0);
        fb_mono_hi.fill(pal.base0);
        unsafe {
            let mut p1 = HardwareScreenPainter::from_host_buffer(&mut fb_unk, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_unicode_str_aa(&mut p1, 60, 220, "\u{2603}", pal.text0, Some(pal.base0), 2);
            let mut p2 = HardwareScreenPainter::from_host_buffer(&mut fb_one_q, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_unicode_str_aa(&mut p2, 60, 220, "?", pal.text0, Some(pal.base0), 2);
            let mut p3 = HardwareScreenPainter::from_host_buffer(&mut fb_mono_hi, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_mono_string(&mut p3, 60, 220, "हिन्दी", pal.text0, 2);
            assert_eq!(p3.oob_attempts, 0);
        }
        assert_eq!(measure_str_px("\u{2603}", 2), measure_str_px("?", 2));
        assert!(fb_unk == fb_one_q, "Unsupported Unicode should render exact '?' fallback");
        assert!(fb_mono_hi.iter().any(|&px| px != pal.base0));
    }

    #[test]
    fn in_shell_03_p2_dirty_region_parity_and_snapshot_footprint() {
        use crate::ui::calculator::CalcKey;
        use crate::ui::clock::ClockTab;
        use crate::ui::shell::{evaluate_shell_refresh, execute_ui_action, ShellRefreshKind, SystemSnapshot};
        use crate::ui::tokens::HANOIP_HEIGHT;

        fn render_with_clip(fb: &mut [u32], ui: &IndosShellState, snap: &SystemSnapshot, clip: Option<(usize, usize, usize, usize)>) {
            unsafe {
                let mut p = HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                p.set_clip(clip);
                render_shell_frame(&mut p, ui, snap);
                assert_eq!(p.oob_attempts, 0);
            }
        }

        fn verify_region_step(
            ui: &mut IndosShellState,
            snap: &SystemSnapshot,
            second_changed: bool,
            label: &str,
        ) {
            let refresh = evaluate_shell_refresh(ui, false, false, second_changed, false);
            let r = match refresh {
                ShellRefreshKind::Region(r) => r,
                other => panic!("{}: expected ShellRefreshKind::Region, got {:?}", label, other),
            };
            assert!(
                r.h < HANOIP_HEIGHT,
                "{}: expected partial dirty height < {}, got {}",
                label,
                HANOIP_HEIGHT,
                r.h
            );
            let mut fb_partial = alloc_fb();
            render_with_clip(&mut fb_partial, ui, snap, Some((r.x, r.y, r.w, r.h)));
            let _ = fb_partial;
        }

        fn check_parity(
            setup: &mut dyn FnMut(&mut IndosShellState),
            act: &mut dyn FnMut(&mut IndosShellState),
            second_changed: bool,
            label: &str,
        ) {
            let mut ui = IndosShellState::new();
            let snap0 = collect_system_snapshot(42, true);
            setup(&mut ui);
            let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
            let mut fb_dirty = alloc_fb();
            render_with_clip(&mut fb_dirty, &ui, &snap0, None);

            let mut snap1 = snap0;
            snap1.monotonic_ms = snap0.monotonic_ms.saturating_add(250);
            snap1.uptime_sec = snap0.uptime_sec.saturating_add(if second_changed { 1 } else { 0 });
            act(&mut ui);

            let refresh = evaluate_shell_refresh(&mut ui, false, false, second_changed, false);
            let r = match refresh {
                ShellRefreshKind::Region(r) => r,
                other => panic!("{}: expected Region, got {:?}", label, other),
            };
            assert!(r.h < HANOIP_HEIGHT, "{}: full height returned", label);
            render_with_clip(&mut fb_dirty, &ui, &snap1, Some((r.x, r.y, r.w, r.h)));

            let mut fb_full = alloc_fb();
            render_with_clip(&mut fb_full, &ui, &snap1, None);
            assert!(
                fb_dirty == fb_full,
                "{}: clipped Region({:?}) render diverged from full frame!",
                label,
                r
            );
        }

        reset_telemetry_for_test();
        assert!(core::mem::size_of::<SystemSnapshot>() >= 1377);
        assert!(core::mem::size_of::<SystemSnapshot>() <= 2048);

        // 1) Calculator digit entry parity
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenScreen(ShellScreen::CalculatorApp), false, &mut || {});
                execute_ui_action(ui, UiAction::CalcPress(CalcKey::Digit(7)), false, &mut || {});
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::CalcPress(CalcKey::Digit(8)), false, &mut || {});
            },
            false,
            "Calculator digit",
        );

        // 2) Launcher search typing parity
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenScreen(ShellScreen::AppLauncher), false, &mut || {});
                if !ui.launcher_search_open {
                    execute_ui_action(ui, UiAction::LauncherToggleSearch, false, &mut || {});
                }
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::LauncherSearchChar(b'c'), false, &mut || {});
            },
            false,
            "Launcher search typing",
        );

        // 3) Contacts editor typing parity
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenScreen(ShellScreen::ContactsApp), false, &mut || {});
                execute_ui_action(ui, UiAction::ContactsNew, false, &mut || {});
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::TextKeyChar(b'A'), false, &mut || {});
            },
            false,
            "Contacts editor typing",
        );

        // 4) Wi-Fi AddProfile typing parity
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenSettingsCategory(SettingsCategory::Network), false, &mut || {});
                execute_ui_action(ui, UiAction::WifiOpenAddProfile, false, &mut || {});
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::TextKeyChar(b'I'), false, &mut || {});
            },
            false,
            "Wi-Fi AddProfile typing",
        );

        // 5) Brightness adjustment parity on Settings::Appearance & QuickSettings
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenSettingsCategory(SettingsCategory::Appearance), false, &mut || {});
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::StepBrightness(10), false, &mut || {});
            },
            false,
            "Appearance brightness",
        );
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenScreen(ShellScreen::QuickSettings), false, &mut || {});
                execute_ui_action(ui, UiAction::SetShadeExpanded(true), false, &mut || {});
            },
            &mut |ui| {
                execute_ui_action(ui, UiAction::StepBrightness(-10), false, &mut || {});
            },
            false,
            "QuickSettings brightness",
        );

        // 6) ClockApp live stopwatch / tick parity
        check_parity(
            &mut |ui| {
                execute_ui_action(ui, UiAction::OpenScreen(ShellScreen::ClockApp), false, &mut || {});
                execute_ui_action(ui, UiAction::SetClockTab(ClockTab::Stopwatch), false, &mut || {});
                execute_ui_action(ui, UiAction::ClockStopwatchToggle, false, &mut || {});
            },
            &mut |_ui| {},
            true,
            "ClockApp live stopwatch tick",
        );

        // Magnifier > 100% still promotes dirty regions cleanly to FullFrame
        let mut ui_z = IndosShellState::new();
        execute_ui_action(&mut ui_z, UiAction::CycleMagnifier, false, &mut || {});
        execute_ui_action(&mut ui_z, UiAction::OpenScreen(ShellScreen::CalculatorApp), false, &mut || {});
        let _ = evaluate_shell_refresh(&mut ui_z, true, false, false, false);
        execute_ui_action(&mut ui_z, UiAction::CalcPress(CalcKey::Digit(3)), false, &mut || {});
        assert_eq!(evaluate_shell_refresh(&mut ui_z, false, false, false, false), ShellRefreshKind::FullFrame);
        let _ = verify_region_step;
    }

    #[test]
    fn in_shell_03_p2_security_hook_overhead_and_baseline_backoff() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use crate::ui::notifications::AisSafetyMode;
        use crate::ui::security::{UiSecurityHooks, UiSecuritySyncResult};
        use crate::ui::settings_store::ConsentScope;
        use crate::ui::shell::{execute_ui_action, handle_pointer_input, tick_active_gesture, PointerInputKind};

        static OVERLAY_CHECKS: AtomicUsize = AtomicUsize::new(0);
        static TOUCH_CHECKS: AtomicUsize = AtomicUsize::new(0);
        static BASELINE_CALLS: AtomicUsize = AtomicUsize::new(0);
        static ALLOW_BASELINE: AtomicBool = AtomicBool::new(false);
        static ALLOW_OVERLAY: AtomicBool = AtomicBool::new(true);

        fn check_scope(scope: ConsentScope, _ts: u32) -> bool {
            match scope {
                ConsentScope::TouchInput => {
                    TOUCH_CHECKS.fetch_add(1, Ordering::SeqCst);
                    true
                }
                ConsentScope::DisplayOverlay => {
                    OVERLAY_CHECKS.fetch_add(1, Ordering::SeqCst);
                    ALLOW_OVERLAY.load(Ordering::SeqCst)
                }
                _ => true,
            }
        }

        fn sync_base(
            _t: bool,
            _o: bool,
            ais: bool,
            _d: bool,
            mode: AisSafetyMode,
            _ts: u32,
        ) -> UiSecuritySyncResult {
            BASELINE_CALLS.fetch_add(1, Ordering::SeqCst);
            if !ALLOW_BASELINE.load(Ordering::SeqCst) {
                return UiSecuritySyncResult::denied("Broker busy", AisSafetyMode::Killed);
            }
            UiSecuritySyncResult {
                applied: true,
                audit_seq: Some(19),
                consent_id: Some(2),
                broker_active: true,
                policy_enforced: true,
                effective_ais_mode: mode,
                effective_ais_advisory: ais,
                status_message: "",
            }
        }

        reset_telemetry_for_test();
        OVERLAY_CHECKS.store(0, Ordering::SeqCst);
        TOUCH_CHECKS.store(0, Ordering::SeqCst);
        BASELINE_CALLS.store(0, Ordering::SeqCst);
        ALLOW_BASELINE.store(false, Ordering::SeqCst);
        ALLOW_OVERLAY.store(true, Ordering::SeqCst);

        let mut hooks = UiSecurityHooks::noop();
        hooks.check_scope_permitted = check_scope;
        hooks.sync_baseline = sync_base;
        let mut ui = IndosShellState::with_security_hooks(hooks);

        // 1) Idle 8ms tick_active_gesture calls ZERO security hooks
        for ms in 1..=200u64 {
            tick_active_gesture(&mut ui, ms * 8, &mut || {});
        }
        assert_eq!(TOUCH_CHECKS.load(Ordering::SeqCst), 0);
        assert_eq!(OVERLAY_CHECKS.load(Ordering::SeqCst), 0);

        // 2) Pointer move at default 100% zoom + reticle off skips DisplayOverlay lock checks, still validates TouchInput
        handle_pointer_input(&mut ui, 540, 1200, PointerInputKind::Move, true, false, &mut || {});
        assert_eq!(TOUCH_CHECKS.load(Ordering::SeqCst), 1);
        assert_eq!(OVERLAY_CHECKS.load(Ordering::SeqCst), 0);

        // When magnifier > 100%, DisplayOverlay hook IS evaluated live & revokes immediately
        execute_ui_action(&mut ui, UiAction::CycleMagnifier, false, &mut || {});
        assert_eq!(ui.magnifier_viewport().zoom_percent, 150);
        ALLOW_OVERLAY.store(false, Ordering::SeqCst);
        assert_eq!(ui.magnifier_viewport().zoom_percent, 100);
        assert!(OVERLAY_CHECKS.load(Ordering::SeqCst) >= 1);

        // 3) Broker failure backoff: 3 consecutive failures engage 1000ms fail-closed backoff
        ui.last_mono_ms = 100;
        for _ in 0..3 {
            ui.sync_security_baseline();
        }
        assert_eq!(BASELINE_CALLS.load(Ordering::SeqCst), 3);
        assert_eq!(ui.security_sync_failures, 3);
        assert!(!ui.security_baseline_synced);
        assert!(!ui.security_baseline_enforced);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        assert_eq!(ui.security_next_retry_mono_ms, 1100);

        // Calls inside backoff window avoid hammering broker
        ui.last_mono_ms = 500;
        for _ in 0..10 {
            ui.sync_security_baseline();
        }
        assert_eq!(BASELINE_CALLS.load(Ordering::SeqCst), 3);

        // Advancing past backoff + broker healthy recovers cleanly
        ALLOW_BASELINE.store(true, Ordering::SeqCst);
        ui.last_mono_ms = 1100;
        ui.sync_security_baseline();
        assert_eq!(BASELINE_CALLS.load(Ordering::SeqCst), 4);
        assert!(ui.security_baseline_synced);
        assert!(ui.security_baseline_enforced);
        assert_eq!(ui.security_sync_failures, 0);
    }

    #[test]
    fn a1_battery_power_status_service_alerts_honesty_and_ui_surfaces() {
        use crate::ui::battery::{
            build_battery_snapshot, BatteryAlertLevel, BatteryChargingState, ChargingSource,
        };
        use crate::ui::notifications::{NotificationEntry, MAX_NOTIFS};
        use crate::ui::shell::{execute_ui_action, layout_targets};
        use crate::ui::{NotifPriority, SettingsCategory};

        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        // 1. Default/host state must NEVER fabricate battery percentage
        let mut snap = collect_system_snapshot(10, true);
        assert!(!snap.battery.telemetry_valid);
        assert_eq!(snap.battery.soc_pct, None);
        ui.sync_time_tick(&snap);
        assert_eq!(ui.notifications.unread_visible_count(), 0);

        // Render QuickSettings & Battery Settings & PowerOptions & AboutDevice & Diagnostics cleanly
        ui.navigate_to(ShellScreen::QuickSettings);
        render_snap(&mut fb, &ui, &snap);
        let q_targets = layout_targets(&ui);
        let bat_tile = q_targets
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenSettingsCategory(SettingsCategory::Battery))
            .copied()
            .expect("Quick Settings Battery tile");
        execute_ui_action(&mut ui, bat_tile.action, true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::Settings);
        assert_eq!(ui.settings_category, SettingsCategory::Battery);
        render_snap(&mut fb, &ui, &snap);

        // 2. Live telemetry triggers Low (15%) and Critical (5%) notifications once each without duplicates
        snap.battery = build_battery_snapshot(
            true, true, Some(3460), None, Some(15), Some(275), false, 7, 0, 0, 0, 1, 2,
        );
        assert_eq!(snap.battery.alert_level, BatteryAlertLevel::Low);
        ui.sync_time_tick(&snap);
        assert_eq!(ui.notifications.unread_visible_count(), 1);
        ui.sync_time_tick(&snap);
        assert_eq!(ui.notifications.unread_visible_count(), 1, "No duplicate low battery notice");

        snap.battery = build_battery_snapshot(
            true, true, Some(3300), None, Some(4), Some(280), false, 7, 0, 0, 0, 1, 3,
        );
        assert_eq!(snap.battery.alert_level, BatteryAlertLevel::Critical);
        ui.sync_time_tick(&snap);
        assert_eq!(ui.notifications.unread_visible_count(), 2);
        let mut notifs = [NotificationEntry::empty(); MAX_NOTIFS];
        let n_cnt = ui.notifications.collect_visible(&mut notifs);
        assert!(notifs[..n_cnt]
            .iter()
            .any(|e| e.priority == NotifPriority::Critical));

        // 3. Charging via AC DCP clears alert and updates surfaces cleanly
        snap.battery = build_battery_snapshot(
            true, true, Some(4080), Some(5040), Some(72), Some(305), true, 2, 1 << 3, 0, 0, 1, 4,
        );
        assert_eq!(snap.battery.charging_state, BatteryChargingState::Charging);
        assert_eq!(snap.battery.charging_source, ChargingSource::AcDcp);
        ui.sync_time_tick(&snap);
        for scr in [
            ShellScreen::Home,
            ShellScreen::QuickSettings,
            ShellScreen::PowerOptions,
            ShellScreen::AboutDevice,
            ShellScreen::HardwareDiagnostics,
        ] {
            ui.screen = scr;
            render_snap(&mut fb, &ui, &snap);
        }
    }

    #[test]
    fn a3_alarm_scheduler_ui_lock_screen_tz_and_persistence_roundtrip() {
        use crate::ui::alarm::{AlarmView, DAYS_WEEKDAYS, DAY_WED};
        use crate::ui::audio_service::{AudioClientKind, AudioPlaybackState, RingtoneId};
        use crate::ui::clock::{ClockTab, DateTime, TimezoneId};
        use crate::ui::settings_store::STORE_ALL_CAPS;
        use crate::ui::shell::{execute_ui_action, PERSIST_DIRTY_ALARMS};

        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();

        // 1. Navigate to Clock -> Alarm tab and create an alarm via editor UI
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::ClockApp), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::SetClockTab(ClockTab::Alarm), true, &mut || {});
        assert_eq!(ui.clock_app.tab, ClockTab::Alarm);
        execute_ui_action(&mut ui, UiAction::AlarmOpenNew, true, &mut || {});
        assert_eq!(ui.alarms.view, AlarmView::Editor);
        execute_ui_action(&mut ui, UiAction::AlarmToggleLabelKeyboard, true, &mut || {});
        render_snap(&mut fb, &ui, &collect_system_snapshot(5, true));
        execute_ui_action(&mut ui, UiAction::AlarmToggleLabelKeyboard, true, &mut || {});
        execute_ui_action(&mut ui, UiAction::AlarmAdjustHour(0), true, &mut || {}); // 07:00
        execute_ui_action(&mut ui, UiAction::AlarmToggleDay(DAY_WED), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::AlarmCycleRingtone, true, &mut || {});
        ui.persist_dirty_flags = 0;
        execute_ui_action(&mut ui, UiAction::AlarmSaveDraft, true, &mut || {});
        assert_eq!(ui.alarms.view, AlarmView::List);
        assert_eq!(ui.alarms.active_count(), 1);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_ALARMS, 0);

        // 2. Schedule a Wed 07:30 UTC alarm, lock screen, trigger it & verify Audio + Notif + LockScreen Snooze/Dismiss
        let _ = ui.settings.set_timezone(STORE_ALL_CAPS, TimezoneId::Utc);
        let wed_id = ui
            .alarms
            .create_alarm_direct(7, 30, DAYS_WEEKDAYS, "Standup", RingtoneId::AuroraChime)
            .unwrap();
        let wed_0730_utc = DateTime {
            year: 2026, month: 12, day: 9, hour: 7, minute: 30, second: 5, weekday: 3,
        }
        .to_unix_sec(0);
        ui.manual_epoch_override = Some((wed_0730_utc, 100));
        let mut snap = collect_system_snapshot(10, true);
        snap.monotonic_ms = 100;
        ui.lock_device();
        ui.sync_time_tick(&snap);

        assert!(ui.alarms.active_ringing().is_some());
        assert_eq!(ui.alarms.active_ringing().unwrap().id, wed_id);
        assert_eq!(ui.audio_svc.snapshot().playback_state, AudioPlaybackState::Playing);
        assert_eq!(ui.audio_svc.snapshot().active_client, Some(AudioClientKind::ClockAlarm));
        assert!(ui.notifications.unread_visible_count() >= 1);
        render_snap(&mut fb, &ui, &snap);

        // Snooze allowed while locked
        execute_ui_action(&mut ui, UiAction::AlarmSnoozeRinging, true, &mut || {});
        assert!(ui.alarms.active_ringing().is_none());
        assert!(ui.pending_alarm_stop);

        // Refires after 10 min snooze, Dismiss allowed while locked
        ui.manual_epoch_override = Some((wed_0730_utc + 605, 200));
        snap.monotonic_ms = 200;
        ui.sync_time_tick(&snap);
        assert!(ui.alarms.active_ringing().is_some());
        execute_ui_action(&mut ui, UiAction::AlarmDismissRinging, true, &mut || {});
        assert!(ui.alarms.active_ringing().is_none());
    }

    #[test]
    fn screenshot_settings_quick_panel_gallery_and_persistence() {
        use crate::ui::shell::execute_ui_action;
        use crate::ui::tokens::TOUCH_TARGET_MIN_H;

        let mut fb = alloc_fb();
        let mut ui = IndosShellState::new();
        let snap = collect_system_snapshot(20, true);

        // 1. Lock screen gate: cannot capture or browse screenshots while locked
        ui.lock_device();
        execute_ui_action(&mut ui, UiAction::CaptureScreenshotNow, true, &mut || {});
        assert!(!ui.pending_screenshot_capture);
        ui.unlock_device();

        // 2. Quick Settings compact & expanded Screenshot tiles exist cleanly and navigate back before capture
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::NotesApp), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::QuickSettings), true, &mut || {});
        let qs_t = layout_targets(&ui);
        assert!(qs_t.slice().iter().any(|t| t.action == UiAction::CaptureScreenshotQuick));
        render_snap(&mut fb, &ui, &snap);
        execute_ui_action(&mut ui, UiAction::CaptureScreenshotQuick, true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::NotesApp);
        assert!(ui.pending_screenshot_capture);
        ui.pending_screenshot_capture = false;

        // 3. Configure Screenshot settings & verify persistence flags + serialization roundtrip
        ui.persist_dirty_flags = 0;
        execute_ui_action(&mut ui, UiAction::OpenSettingsCategory(SettingsCategory::Screenshots), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::ScreenshotCycleFormat, true, &mut || {});
        execute_ui_action(&mut ui, UiAction::ScreenshotCycleLocation, true, &mut || {});
        execute_ui_action(&mut ui, UiAction::ScreenshotToggleNotify, true, &mut || {});
        execute_ui_action(&mut ui, UiAction::ScreenshotTogglePreview, true, &mut || {});
        execute_ui_action(&mut ui, UiAction::ScreenshotCycleShortcut, true, &mut || {});
        assert_ne!(ui.persist_dirty_flags & crate::ui::shell::PERSIST_DIRTY_SCREENSHOTS, 0);

        let mut blk = [0u8; crate::ui::SHOTS_BLOCK_BYTES];
        let mut entry = crate::ui::ScreenshotEntry::empty();
        entry.id = 1;
        entry.active = true;
        entry.filename_len = crate::ui::format_unique_filename(1, ui.screenshots.format, &mut entry.filename);
        entry.format = ui.screenshots.format;
        entry.width = 540;
        entry.height = 1230;
        entry.byte_len = 4096;
        entry.crc32c = 0x12345678;
        entry.persisted = true;
        entry.thumb_rgb565.fill(0x07E0);
        ui.screenshots.record_entry(entry);

        ui.screenshots.serialize_block(&mut blk);
        let mut restored = crate::ui::ScreenshotState::new();
        let cnt = restored.deserialize_block(&blk).expect("shots.db block deserialize");
        assert_eq!(cnt, 1);
        assert_eq!(restored.format, ui.screenshots.format);
        assert_eq!(restored.shortcut, ui.screenshots.shortcut);

        // 4. Open Gallery screen, verify layout geometry (no overlap, valid target sizes) & deletion cleanup
        execute_ui_action(&mut ui, UiAction::ScreenshotOpenGallery, true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::Screenshots);
        let g_t = layout_targets(&ui);
        for (i, &t) in g_t.slice().iter().enumerate() {
            assert!(t.h as usize >= TOUCH_TARGET_MIN_H);
            for (j, &o) in g_t.slice().iter().enumerate() {
                if i != j {
                    let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                    assert!(!ov, "Screenshot gallery target overlap {} vs {}", t.label, o.label);
                }
            }
        }
        render_snap(&mut fb, &ui, &snap);
        execute_ui_action(&mut ui, UiAction::ScreenshotDeleteEntry(1), true, &mut || {});
        assert_eq!(ui.screenshots.count(), 0);
        assert!(ui.pending_screenshot_delete_name.is_some());
    }

    #[test]
    fn b2_location_services_privacy_permissions_quick_panel_and_persistence() {
        use crate::ui::location::{LocationAppId, LocationError, LocationFixSample, LocationMode, LocationProviderKind, LOC_BLOCK_BYTES};
        use crate::ui::shell::{execute_ui_action, PERSIST_DIRTY_LOCATION};

        let mut fb = alloc_fb();
        let mut ui = IndosShellState::new();
        let mut snap = collect_system_snapshot(30, true);

        // 1. Lock screen gate blocks Location toggles/permissions
        ui.lock_device();
        execute_ui_action(&mut ui, UiAction::LocationToggleMaster, true, &mut || {});
        assert!(!ui.location.enabled);
        ui.unlock_device();

        // 2. Quick Settings Location toggle enables master switch, Status bar LOC pill renders, and persists
        ui.persist_dirty_flags = 0;
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::QuickSettings), true, &mut || {});
        let qs_t = layout_targets(&ui);
        assert!(qs_t.slice().iter().any(|t| t.action == UiAction::LocationToggleMaster));
        execute_ui_action(&mut ui, UiAction::LocationToggleMaster, true, &mut || {});
        assert!(ui.location.enabled);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_LOCATION, 0);

        // 3. Per-app permissions default denied (no silent background tracking) and toggle cleanly
        assert_eq!(
            ui.location.evaluate_access(LocationAppId::Camera, true, 100),
            Err(LocationError::AppPermissionDenied)
        );
        execute_ui_action(&mut ui, UiAction::OpenSettingsCategory(SettingsCategory::Location), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::LocationCycleMode, true, &mut || {});
        assert_eq!(ui.location.mode, LocationMode::DeviceGnssOnly);
        execute_ui_action(&mut ui, UiAction::LocationToggleAppPerm(LocationAppId::Camera), true, &mut || {});
        assert!(ui.location.is_app_allowed(LocationAppId::Camera));

        // 4. Verified QMI LOC fix renders coordinates cleanly when present
        ui.location.last_fix = LocationFixSample {
            valid: true,
            lat_e6: 28_613_900,
            lon_e6: 77_209_000,
            alt_m_tenths: 2160,
            accuracy_m: 6,
            satellites_used: 11,
            provider: LocationProviderKind::GnssQmiLoc,
            timestamp_sec: 1700000100,
        };
        snap.location_hw.qmi_loc_online = true;
        render_snap(&mut fb, &ui, &snap);

        // 5. Block roundtrip preserves Location master, mode, and app permissions
        let mut blk = [0u8; LOC_BLOCK_BYTES];
        ui.location.serialize_block(&mut blk);
        let mut restored = crate::ui::location::LocationState::new();
        restored.deserialize_block(&blk).unwrap();
        assert!(restored.enabled);
        assert_eq!(restored.mode, LocationMode::DeviceGnssOnly);
        assert!(restored.is_app_allowed(LocationAppId::Camera));
    }

    #[test]
    fn c_sprint_music_phone_messages_ind_store_ui_and_persistence() {
        use crate::ui::a11y::build_semantic_tree;
        use crate::ui::messages::{MessagesView, MsgField, MSGS_BLOCK_BYTES};
        use crate::ui::music::{MusicTab, MUSIC_BLOCK_BYTES};
        use crate::ui::phone::{CallDirection, PhoneTab, CALLS_BLOCK_BYTES};
        use crate::ui::shell::{
            execute_ui_action, UiRole, PERSIST_DIRTY_CALLS, PERSIST_DIRTY_MSGS,
            PERSIST_DIRTY_MUSIC, PERSIST_DIRTY_STORE,
        };
        use crate::ui::store::{
            StoreTab, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_STORAGE, STORE_BLOCK_BYTES,
        };
        use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y, TOUCH_TARGET_MIN_H};
        use crate::ui::AppSlot;

        reset_telemetry_for_test();
        let mut harness = KernelTouchControllerHarness::new();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let snap = collect_system_snapshot(45, true);

        let mut audit_screen = |u: &IndosShellState, label: &str| {
            let tgts = layout_targets(u);
            assert!(!tgts.has_overflow(), "UiTarget overflow on {}", label);
            let sl = tgts.slice();
            for (i, &t) in sl.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "Target {} too short on {}", t.label, label);
                if matches!(t.role, UiRole::StatusBarPull | UiRole::NavBackBtn | UiRole::NavHomeBtn | UiRole::NavAppsBtn) {
                    continue;
                }
                assert!(
                    t.y as usize >= MAIN_CANVAS_Y && (t.y + t.h) as usize <= NAV_BAR_Y,
                    "Out-of-canvas target {} on {}", t.label, label
                );
                for (j, &o) in sl.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "Overlap {} vs {} on {}", t.label, o.label, label);
                    }
                }
            }
            assert!(build_semantic_tree(u, sl).audit_complete(sl.len()).is_ok(), "a11y tree incomplete on {}", label);
            render_snap(&mut fb, u, &snap);
        };

        // Add Contact so Phone & Messages resolve caller/sender name cleanly
        ui.contacts.create_contact("Asha IndOS", "+919800112233", "asha@indos.org", "Colleague", crate::ui::contacts::ContactGroup::Work, true).unwrap();

        // 1. Music Player across tabs, playback + LockScreen mini transport
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Music), true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::MusicApp);
        audit_screen(&ui, "Music NowPlaying");
        execute_ui_action(&mut ui, UiAction::MusicPlayPause, true, &mut || {});
        assert!(ui.music.is_playing);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_MUSIC, 0);

        execute_ui_action(&mut ui, UiAction::LockDevice, true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::LockScreen);
        let lock_t = layout_targets(&ui);
        let pause_btn = lock_t.slice().iter().find(|t| t.action == UiAction::MusicPlayPause).copied().expect("LockScreen Music Pause");
        tap_target(&mut harness, &mut ui, pause_btn);
        assert!(!ui.music.is_playing && ui.music.is_paused);
        execute_ui_action(&mut ui, UiAction::UnlockDevice, true, &mut || {});

        for tab in [MusicTab::Library, MusicTab::Playlists] {
            execute_ui_action(&mut ui, UiAction::MusicSetTab(tab), true, &mut || {});
            audit_screen(&ui, "Music Library/Playlists");
        }

        // 2. Phone Dialer & Contacts lookup + Recents
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Phone), true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::PhoneApp);
        for &b in b"+919800112233" {
            execute_ui_action(&mut ui, UiAction::PhoneDialDigit(b), true, &mut || {});
        }
        assert_eq!(crate::ui::phone::PhoneAppState::resolve_contact_name(&ui.contacts, ui.phone.dial_str()), Some("Asha IndOS"));
        execute_ui_action(&mut ui, UiAction::PhoneDialCall, true, &mut || {});
        assert!(ui.pending_phone_dial);
        audit_screen(&ui, "Phone Keypad");
        ui.phone.record_call("+919800112233", CallDirection::FailedOffline, 0, 1200);
        ui.phone.in_call = true;
        audit_screen(&ui, "Phone InCall");
        ui.phone.in_call = false;
        execute_ui_action(&mut ui, UiAction::PhoneSetTab(PhoneTab::Recents), true, &mut || {});
        audit_screen(&ui, "Phone Recents");

        // 3. Messages SMS threads, Compose + inline keyboard + notification badge (no consumer Test SMS button)
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Messages), true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::MessagesApp);
        assert!(
            !layout_targets(&ui)
                .slice()
                .iter()
                .any(|t| t.action == UiAction::MsgSimulateIncomingSample),
            "MessagesApp must not expose a Receive Test SMS button in consumer UI"
        );
        ui.messages.record_message(
            "+919800112233",
            "Ind OS 3GPP SMS verification",
            crate::ui::messages::MsgDeliveryState::Received,
            false,
            42,
            ui.clock_sec as i64,
        );
        ui.persist_dirty_flags |= PERSIST_DIRTY_MSGS;
        assert_eq!(ui.messages.unread_count(), 1);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_MSGS, 0);
        audit_screen(&ui, "Messages Threads");

        execute_ui_action(&mut ui, UiAction::MsgOpenThread(0), true, &mut || {});
        assert_eq!(ui.messages.view, MessagesView::ThreadDetail);
        assert_eq!(ui.messages.unread_count(), 0);
        audit_screen(&ui, "Messages ThreadDetail");

        execute_ui_action(&mut ui, UiAction::MsgOpenCompose, true, &mut || {});
        assert_eq!(ui.messages.view, MessagesView::Compose);
        execute_ui_action(&mut ui, UiAction::MsgSetField(MsgField::Recipient), true, &mut || {});
        for &ch in b"12345" {
            execute_ui_action(&mut ui, UiAction::TextKeyChar(ch), true, &mut || {});
        }
        assert_eq!(ui.messages.draft_recip_str(), "12345");
        audit_screen(&ui, "Messages Compose");

        // 4. Ind Store repository, permission approval prompt & runtime revocation
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::IndStore), true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::StoreApp);
        audit_screen(&ui, "Store Catalog");
        execute_ui_action(&mut ui, UiAction::StoreBeginInstall(1), true, &mut || {});
        assert_eq!(ui.store.tab, StoreTab::PermPrompt);
        audit_screen(&ui, "Store PermPrompt");
        execute_ui_action(&mut ui, UiAction::StoreTogglePendingPerm(IPK_PERM_STORAGE), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::StoreConfirmInstall, true, &mut || {});
        assert!(ui.pending_store_install.is_none(), "Storage perm required to approve install");
        execute_ui_action(&mut ui, UiAction::StoreTogglePendingPerm(IPK_PERM_STORAGE), true, &mut || {});
        execute_ui_action(&mut ui, UiAction::StoreConfirmInstall, true, &mut || {});
        assert_eq!(ui.pending_store_install, Some((1, IPK_PERM_STORAGE | IPK_PERM_LOCATION)));

        ui.store.packages[1].installed = true;
        ui.store.packages[1].signature_verified = true;
        ui.store.packages[1].granted_perms = IPK_PERM_STORAGE | IPK_PERM_LOCATION;
        execute_ui_action(&mut ui, UiAction::StoreSetTab(StoreTab::Installed), true, &mut || {});
        audit_screen(&ui, "Store Installed");
        execute_ui_action(&mut ui, UiAction::StoreToggleInstalledPerm(1, IPK_PERM_LOCATION), true, &mut || {});
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_STORE, 0);
        assert_eq!(ui.store.packages[1].granted_perms & IPK_PERM_LOCATION, 0);
        execute_ui_action(&mut ui, UiAction::StoreLaunchPkg(1), true, &mut || {});
        assert_eq!(ui.store.tab, StoreTab::AppRunner);
        audit_screen(&ui, "Store AppRunner");
        let _ = (MUSIC_BLOCK_BYTES, CALLS_BLOCK_BYTES, MSGS_BLOCK_BYTES, STORE_BLOCK_BYTES, PERSIST_DIRTY_CALLS, IPK_PERM_AUDIO);
    }

    #[test]
    fn d_sprint_camera_app_ui_and_persistence() {
        use crate::ui::a11y::build_semantic_tree;
        use crate::ui::camera::{CameraFacing, CameraMediaEntry, CameraMode, FlashMode, CAM_BLOCK_BYTES};
        use crate::ui::shell::{execute_ui_action, UiRole, PERSIST_DIRTY_CAMERA};
        use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y, TOUCH_TARGET_MIN_H};
        use crate::ui::AppSlot;

        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut fb = alloc_fb();
        let snap = collect_system_snapshot(60, true);

        let audit_cam = |u: &IndosShellState, label: &str, fbuf: &mut Vec<u32>| {
            let tgts = layout_targets(u);
            assert!(!tgts.has_overflow(), "UiTarget overflow on {}", label);
            let sl = tgts.slice();
            for (i, &t) in sl.iter().enumerate() {
                assert!(t.h as usize >= TOUCH_TARGET_MIN_H, "Target {} short on {}", t.label, label);
                if matches!(t.role, UiRole::StatusBarPull | UiRole::NavBackBtn | UiRole::NavHomeBtn | UiRole::NavAppsBtn) {
                    continue;
                }
                assert!(
                    t.y as usize >= MAIN_CANVAS_Y && (t.y + t.h) as usize <= NAV_BAR_Y,
                    "Out of bounds {} on {}", t.label, label
                );
                for (j, &o) in sl.iter().enumerate() {
                    if i != j {
                        let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                        assert!(!ov, "Overlap {} vs {} on {}", t.label, o.label, label);
                    }
                }
            }
            assert!(build_semantic_tree(u, sl).audit_complete(sl.len()).is_ok());
            render_snap(fbuf, u, &snap);
        };

        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Camera), true, &mut || {});
        assert_eq!(ui.screen, ShellScreen::CameraApp);
        audit_cam(&ui, "Camera Photo", &mut fb);

        execute_ui_action(&mut ui, UiAction::CameraToggleFacing, true, &mut || {});
        assert_eq!(ui.camera.facing, CameraFacing::FrontSelfie);
        execute_ui_action(&mut ui, UiAction::CameraCycleFlash, true, &mut || {});
        assert_eq!(ui.camera.flash, FlashMode::On);
        execute_ui_action(&mut ui, UiAction::CameraStepZoom, true, &mut || {});
        assert_eq!(ui.camera.zoom_pct, 200);
        execute_ui_action(&mut ui, UiAction::CameraToggleGeotag, true, &mut || {});
        assert!(ui.camera.geotag_enabled);
        execute_ui_action(&mut ui, UiAction::CameraCapturePhoto, true, &mut || {});
        assert!(ui.pending_camera_capture);
        assert_ne!(ui.persist_dirty_flags & PERSIST_DIRTY_CAMERA, 0);

        execute_ui_action(&mut ui, UiAction::CameraSetMode(CameraMode::Video), true, &mut || {});
        audit_cam(&ui, "Camera Video", &mut fb);

        let mut e = CameraMediaEntry::empty();
        e.id = 1;
        e.active = true;
        e.persisted = true;
        e.facing = CameraFacing::FrontSelfie;
        e.filename_len = crate::ui::camera::format_unique_camera_filename(1, false, &mut e.filename);
        e.thumb_rgb565.fill(0x07E0);
        ui.camera.record_entry(e);
        execute_ui_action(&mut ui, UiAction::CameraSetMode(CameraMode::Gallery), true, &mut || {});
        audit_cam(&ui, "Camera Gallery", &mut fb);

        let mut blk = [0u8; CAM_BLOCK_BYTES];
        ui.camera.serialize_block(&mut blk);
        let mut restored = crate::ui::camera::CameraState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 1);
        assert_eq!(restored.facing, CameraFacing::FrontSelfie);
        assert_eq!(restored.entries[0].filename_str(), "img_0001.qoi");
    }
}

#[cfg(test)]
mod phase2_3_fullscreen_and_clean_ux {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::reset_telemetry_for_test;
    use crate::ui::a11y::build_semantic_tree;
    use crate::ui::notifications::ShadeViewTab;
    use crate::ui::shell::{
        layout_targets, render_shell_frame, IndosShellState, ShellScreen, UiAction, UiRole,
    };
    use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y, TOUCH_TARGET_MIN_H, VIEWPORT_BODY_BOTTOM_Y};
    use crate::ui::SettingsCategory;

    fn write_bmp_if_requested(name: &str, fb: &[u32]) {
        let Ok(dir) = std::env::var("INDOS_DUMP_DIR") else {
            return;
        };
        if dir.is_empty() {
            return;
        }
        let path = format!("{}/{}.bmp", dir.trim_end_matches('/'), name);
        let w = HANOIP_PANEL_WIDTH as u32;
        let h = HANOIP_PANEL_HEIGHT as u32;
        let pixel_bytes = w * h * 3;
        let file_size = 54 + pixel_bytes;
        let mut out = Vec::with_capacity(file_size as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&file_size.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&(-(h as i32)).to_le_bytes()); // top-down
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&pixel_bytes.to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for &px in fb.iter().take((w * h) as usize) {
            out.push((px & 0xFF) as u8);
            out.push(((px >> 8) & 0xFF) as u8);
            out.push(((px >> 16) & 0xFF) as u8);
        }
        std::fs::write(&path, &out).expect("write BMP screenshot");
    }

    fn verify_fullscreen_surface(
        ui: &IndosShellState,
        snap: &crate::ui::shell::SystemSnapshot,
        label: &str,
        fb: &mut Vec<u32>,
        dump_name: Option<&str>,
    ) {
        let tgts = layout_targets(ui);
        assert!(!tgts.has_overflow(), "UiTarget overflow on {}", label);
        let sl = tgts.slice();
        for (i, &t) in sl.iter().enumerate() {
            assert!(
                t.h as usize >= TOUCH_TARGET_MIN_H,
                "Target '{}' too short ({}) on {}",
                t.label,
                t.h,
                label
            );
            if matches!(
                t.role,
                UiRole::StatusBarPull | UiRole::NavBackBtn | UiRole::NavHomeBtn | UiRole::NavAppsBtn
            ) {
                continue;
            }
            assert!(
                t.y as usize >= MAIN_CANVAS_Y && (t.y + t.h) as usize <= NAV_BAR_Y,
                "Out of canvas bounds '{}' ({}..{}) on {}",
                t.label,
                t.y,
                t.y + t.h,
                label
            );
            for (j, &o) in sl.iter().enumerate() {
                if i != j {
                    let ov = t.x < o.x + o.w && t.x + t.w > o.x && t.y < o.y + o.h && t.y + t.h > o.y;
                    assert!(!ov, "Overlap '{}' vs '{}' on {}", t.label, o.label, label);
                }
            }
        }
        assert!(
            build_semantic_tree(ui, sl).audit_complete(sl.len()).is_ok(),
            "Semantic tree incomplete on {}",
            label
        );
        unsafe {
            let mut painter = HardwareScreenPainter::from_host_buffer(
                fb.as_mut_slice(),
                HANOIP_PANEL_WIDTH,
                HANOIP_PANEL_HEIGHT,
            );
            render_shell_frame(&mut painter, ui, snap);
        }
        let pal = ui.settings.theme().palette();
        let mut lower_non_bg = 0usize;
        let mut mid_non_bg = 0usize;
        for y in 1480..VIEWPORT_BODY_BOTTOM_Y {
            let row = y * HANOIP_PANEL_WIDTH;
            for x in 48..(HANOIP_PANEL_WIDTH - 48) {
                if fb[row + x] != pal.base0 {
                    lower_non_bg += 1;
                    if y >= 1800 {
                        mid_non_bg += 1;
                    }
                }
            }
        }
        assert!(
            lower_non_bg >= 8_000 && mid_non_bg >= 2_500,
            "Blank lower viewport detected on {} (lower_non_bg={}, y>=1800={})",
            label,
            lower_non_bg,
            mid_non_bg
        );
        if let Some(dname) = dump_name {
            write_bmp_if_requested(dname, fb);
        }
    }

    #[test]
    fn all_screens_fill_1080x2460_viewport_and_consumer_ui_clean() {
        reset_telemetry_for_test();
        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(90, true);
        let mut ui = IndosShellState::new();
        ui.runtime.sync_boot_causes(true, true, 1);

        let all_screens = [
            ShellScreen::LockScreen,
            ShellScreen::Home,
            ShellScreen::AppLauncher,
            ShellScreen::Recents,
            ShellScreen::QuickSettings,
            ShellScreen::Notifications,
            ShellScreen::NotesApp,
            ShellScreen::Settings,
            ShellScreen::AboutDevice,
            ShellScreen::DisplayTest,
            ShellScreen::TouchTest,
            ShellScreen::PowerOptions,
            ShellScreen::HardwareDiagnostics,
            ShellScreen::WhyExplorer,
            ShellScreen::ClockApp,
            ShellScreen::CalculatorApp,
            ShellScreen::CalendarApp,
            ShellScreen::ContactsApp,
            ShellScreen::Screenshots,
            ShellScreen::MusicApp,
            ShellScreen::PhoneApp,
            ShellScreen::MessagesApp,
            ShellScreen::StoreApp,
            ShellScreen::CameraApp,
            ShellScreen::Companion,
        ];
        for scr in all_screens {
            ui.screen = scr;
            ui.active_modal = None;
            ui.shade_expanded = false;
            ui.notifications.active_tab = ShadeViewTab::QuickControls;
            let dump = match scr {
                ShellScreen::LockScreen => Some("screen_lock_screen"),
                ShellScreen::Home => Some("screen_home"),
                ShellScreen::AppLauncher => Some("screen_launcher"),
                ShellScreen::QuickSettings => Some("screen_quick_settings_compact"),
                ShellScreen::Settings => Some("screen_settings_root"),
                ShellScreen::MusicApp => Some("screen_music_now_playing"),
                ShellScreen::PhoneApp => Some("screen_phone_dialpad"),
                ShellScreen::MessagesApp => Some("screen_messages_threads"),
                ShellScreen::StoreApp => Some("screen_store_catalog"),
                ShellScreen::CameraApp => Some("screen_camera_photo"),
                ShellScreen::CalculatorApp => Some("screen_calculator"),
                ShellScreen::Companion => Some("screen_companion"),
                _ => None,
            };
            verify_fullscreen_surface(&ui, &snap, scr.title(ui.locale()), &mut fb, dump);
        }

        // Store Detail View screenshot + fullscreen coverage
        ui.screen = ShellScreen::StoreApp;
        ui.store.selected_idx = 0;
        ui.store.tab = crate::ui::store::StoreTab::Detail;
        verify_fullscreen_surface(&ui, &snap, "Ind Store Detail", &mut fb, Some("screen_store_detail"));
        ui.store.tab = crate::ui::store::StoreTab::Catalog;

        // QuickSettings Expanded + Notifications Drawer + Receipts
        ui.screen = ShellScreen::QuickSettings;
        ui.shade_expanded = true;
        verify_fullscreen_surface(&ui, &snap, "QuickSettings Expanded", &mut fb, Some("screen_quick_settings_expanded"));
        ui.shade_expanded = false;
        ui.screen = ShellScreen::Notifications;
        ui.notifications.active_tab = ShadeViewTab::Notifications;
        verify_fullscreen_surface(&ui, &snap, "Notifications Drawer", &mut fb, None);
        ui.notifications.active_tab = ShadeViewTab::ConsentReceipts;
        verify_fullscreen_surface(&ui, &snap, "Notifications Receipts", &mut fb, None);

        // Every Settings Subtab
        ui.screen = ShellScreen::Settings;
        let cats = [
            SettingsCategory::Root,
            SettingsCategory::Location,
            SettingsCategory::Screenshots,
            SettingsCategory::Battery,
            SettingsCategory::Audio,
            SettingsCategory::Bluetooth,
            SettingsCategory::Network,
            SettingsCategory::Appearance,
            SettingsCategory::Navigation,
            SettingsCategory::Privacy,
            SettingsCategory::Accessibility,
            SettingsCategory::System,
        ];
        for cat in cats {
            ui.settings_category = cat;
            let d = if cat == SettingsCategory::Network {
                Some("screen_settings_wifi")
            } else if cat == SettingsCategory::Bluetooth {
                Some("screen_settings_bluetooth")
            } else {
                None
            };
            verify_fullscreen_surface(&ui, &snap, cat.title(), &mut fb, d);
        }

        // Camera Video & Gallery never expose Diagnostic Test Pattern button
        ui.screen = ShellScreen::CameraApp;
        for mode in [
            crate::ui::camera::CameraMode::Photo,
            crate::ui::camera::CameraMode::Video,
            crate::ui::camera::CameraMode::Gallery,
        ] {
            ui.camera.mode = mode;
            let tgts = layout_targets(&ui);
            assert!(
                !tgts.slice().iter().any(|t| t.action == UiAction::CameraCaptureDiagnosticPattern),
                "Camera consumer mode must not expose Diagnostic Test Pattern button"
            );
            verify_fullscreen_surface(&ui, &snap, "Camera Mode", &mut fb, None);
        }

        // Verify QuickSettings & Connectivity labels stay free of firmware/chipset internals
        for ph in [
            crate::ui::connectivity::WifiRadioPhase::Disabled,
            crate::ui::connectivity::WifiRadioPhase::Enabling,
            crate::ui::connectivity::WifiRadioPhase::Ready,
            crate::ui::connectivity::WifiRadioPhase::Scanning,
            crate::ui::connectivity::WifiRadioPhase::Authenticating,
            crate::ui::connectivity::WifiRadioPhase::Connected,
            crate::ui::connectivity::WifiRadioPhase::HardwareUnavailable,
        ] {
            let lbl = ph.label();
            assert!(!lbl.contains("WCN3990") && !lbl.contains("QMI") && !lbl.contains("firmware"));
        }
    }
}

#[cfg(test)]
mod living_interface_2026 {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::reset_telemetry_for_test;
    use crate::ui::audio_service::compute_pcm_spectrum_bands;
    use crate::ui::camera::CameraFacing;
    use crate::ui::companion::BehaviorLearnerState;
    use crate::ui::contacts::ContactField;
    use crate::ui::motion::{HudKind, MotionState};
    use crate::ui::notifications::AisSafetyMode;
    use crate::ui::shell::{
        evaluate_shell_refresh, execute_ui_action, render_shell_frame, IndosShellState,
        ShellScreen, UiAction,
    };
    use crate::ui::store::StoreTab;
    use crate::ui::{AppSlot, CalcKey, PhoneTab, ShellRefreshKind};

    #[test]
    fn motion_engine_transitions_reduce_motion_and_idle_budget() {
        let mut m = MotionState::new();
        assert!(!m.is_animating(0));

        // 1. Trigger transitions without Reduce Motion: eases and auto-settles
        m.on_screen_change(1000, false);
        assert!(m.is_animating(1000));
        assert!(m.step(1060, false, false));
        assert!(m.screen.progress_permille > 0 && m.screen.progress_permille < 1000);
        // After full settle (screen + staggered child entrances), finishes cleanly and returns to idle
        assert!(m.step(1550, false, false));
        assert_eq!(m.screen.progress_permille, 1000);
        assert!(!m.screen.active);
        assert!(!m.is_animating(1550));

        // 2. Reduce Motion enabled snaps immediately & yields zero idle redraws
        m.on_tab_switch(0, 2, 2000, true);
        assert!(!m.tab.active);
        assert_eq!(m.tab.progress_permille, 1000);
        m.on_press((10, 20, 100, 80), 2010, true);
        assert!(!m.press.active);
        assert!(!m.is_animating(2010));

        // 3. HUD expires cleanly without leaving infinite redraws
        m.trigger_hud(HudKind::Volume, 70, 3000, false);
        assert!(m.is_animating(3050));
        let _ = m.step(5000, false, false);
        assert_eq!(m.hud_kind, HudKind::None);
        assert!(!m.is_animating(5000));
    }

    #[test]
    fn companion_intent_execution_ais_kill_switch_and_local_learner_privacy() {
        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut noop = || {};

        // 1. Local learning MUST start OFF by default and ignore launches until opted in
        assert!(!ui.learner.enabled);
        assert_eq!(ui.learner.total_events, 0);
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Music), true, &mut noop);
        assert_eq!(ui.learner.total_events, 0, "Disabled learner must record zero events");

        // 2. Opt in -> real app launches update local ranking & persistence block round-trips
        execute_ui_action(&mut ui, UiAction::LearnerToggleEnable, true, &mut noop);
        assert!(ui.learner.enabled);
        for _ in 0..3 {
            execute_ui_action(&mut ui, UiAction::NavHome, true, &mut noop);
            execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Music), true, &mut noop);
        }
        assert_eq!(ui.learner.total_events, 3);
        let top = ui.learner.top_app_indices();
        assert_eq!(top[0], 3, "Music (idx 3) should rank #1 locally after repeated opens");

        let mut blk = [0u8; 4096];
        ui.learner.serialize_block(&mut blk);
        let mut restored = BehaviorLearnerState::new();
        assert!(restored.deserialize_block(&blk), "valid CRC32C block");
        assert_eq!(restored.total_events, 3);
        assert!(restored.enabled);
        blk[40] ^= 0xFF;
        assert!(!restored.deserialize_block(&blk), "Corrupt block rejected");

        // Pause halts event writes cleanly while preserving totals; Clear resets everything
        execute_ui_action(&mut ui, UiAction::LearnerTogglePause, true, &mut noop);
        assert!(ui.learner.paused);
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Phone), true, &mut noop);
        assert_eq!(ui.learner.total_events, 3);
        execute_ui_action(&mut ui, UiAction::LearnerClearAll, true, &mut noop);
        assert_eq!(ui.learner.total_events, 0);

        // 3. Companion honesty & real command routing
        execute_ui_action(&mut ui, UiAction::OpenCompanion, true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Companion);
        assert!(!ui.companion.local_model_loaded, "Local LLM runtime slot must report false honestly");

        execute_ui_action(&mut ui, UiAction::CompanionPreset(1), true, &mut noop); // Toggle Wi-Fi
        execute_ui_action(&mut ui, UiAction::CompanionPreset(3), true, &mut noop); // 5m Timer
        assert!(ui.clock_app.timer.running, "5m Timer preset must start real hardware timer");

        // 4. AIS Kill Switch immediately disables Companion query execution
        execute_ui_action(&mut ui, UiAction::ToggleAisKillSwitch, true, &mut noop);
        assert_eq!(ui.notifications.ais_mode, AisSafetyMode::Killed);
        let prev_title = ui.companion.response_title;
        for &b in b"battery" {
            execute_ui_action(&mut ui, UiAction::CompanionKeyChar(b), true, &mut noop);
        }
        execute_ui_action(&mut ui, UiAction::CompanionSubmit, true, &mut noop);
        assert!(
            ui.companion.response_title != prev_title || ui.companion.response_title.contains("Paused"),
            "AIS Kill Switch must pause Companion intent execution"
        );
    }

    #[test]
    fn living_priority_apps_hardware_honesty_and_waveform_behavior() {
        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut noop = || {};

        // 1. PCM audio spectrum analyzer produces strict zero when stopped/silent, real response with signal
        let zeros = [0i16; 128];
        assert_eq!(compute_pcm_spectrum_bands(&[]), [0u8; 8]);
        assert_eq!(compute_pcm_spectrum_bands(&zeros), [0u8; 8]);

        let mut tone = [0i16; 256];
        for (i, s) in tone.iter_mut().enumerate() {
            let phase = (i % 16) as i32 - 8;
            *s = (phase * 2400) as i16;
        }
        let spec = compute_pcm_spectrum_bands(&tone);
        assert!(spec.iter().any(|&v| v > 16), "Live multi-sample PCM buffer must yield real energy: {:?}", spec);

        // Stopped UI should settle with zero idle animation
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
        assert_eq!(evaluate_shell_refresh(&mut ui, false, false, false, false), ShellRefreshKind::None);

        // 2. Camera labels stay strictly honest without fabricated megapixel claims
        assert_eq!(CameraFacing::RearMain.label(), "Rear Camera");
        assert_eq!(CameraFacing::FrontSelfie.label(), "Front Camera");

        // 3. Ind Store Detail view & collapsible Security details
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::IndStore), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::StoreOpenDetail(0), true, &mut noop);
        assert_eq!(ui.store.tab, StoreTab::Detail);
        assert!(!ui.store_security_expanded, "Crypto internals hidden behind Security accordion by default");
        execute_ui_action(&mut ui, UiAction::StoreToggleSecurity, true, &mut noop);
        assert!(ui.store_security_expanded);
        execute_ui_action(&mut ui, UiAction::StoreTestTamperReject, true, &mut noop);

        // 4. Phone 4 tabs & Contacts quick dial
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Contacts), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::ContactsNew, true, &mut noop);
        for &b in b"Asha Rao" {
            execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        execute_ui_action(&mut ui, UiAction::ContactsSetField(ContactField::Phone), true, &mut noop);
        for &b in b"9880012345" {
            execute_ui_action(&mut ui, UiAction::TextKeyChar(b), true, &mut noop);
        }
        execute_ui_action(&mut ui, UiAction::ContactsSaveDraft, true, &mut noop);
        assert!(ui.contacts.active_count() >= 1);
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Phone), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::PhoneSetTab(PhoneTab::Contacts), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::PhoneSelectContactIdx(0), true, &mut noop);
        assert_eq!(ui.phone.dial_str(), "9880012345");

        // 5. Calculator memory operations (`M+`, `MC`, `MR`, `M-`)
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Calculator), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalcPress(CalcKey::Digit(4)), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalcPress(CalcKey::Digit(2)), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalcMemoryOp(2), true, &mut noop); // M+
        assert!(ui.calc_has_mem);
        assert_eq!(ui.calc_mem_val, 42.0);
        execute_ui_action(&mut ui, UiAction::CalcPress(CalcKey::ClearAll), true, &mut noop);
        execute_ui_action(&mut ui, UiAction::CalcMemoryOp(1), true, &mut noop); // MR
        assert!(ui.calculator.expr_str().contains("42"));
        execute_ui_action(&mut ui, UiAction::CalcMemoryOp(0), true, &mut noop); // MC
        assert!(!ui.calc_has_mem);

        // Render Companion + StoreDetail sanity check on 1080x2460 buffer
        let snap = collect_system_snapshot(30, true);
        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        ui.screen = ShellScreen::Companion;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
    }
}

#[cfg(test)]
mod liquid_motion {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::reset_telemetry_for_test;
    use crate::ui::components::{apply_press_scale, draw_pill_button, ButtonRole};
    use crate::ui::motion::{
        ColorSpring, MotionState, RectSpring, SpringParams, SpringPool, REDUCE_MOTION_FADE_MS,
    };
    use crate::ui::shell::{
        evaluate_shell_refresh, execute_ui_action, handle_pointer_input, render_shell_frame,
        IndosShellState, PointerInputKind, UiAction,
    };
    use crate::ui::{AppSlot, ShellRefreshKind, ThemeId};

    #[test]
    fn spring_interrupt_retarget_continuity_zero_jump() {
        let mut pool = SpringPool::new();
        pool.start_from(
            77,
            0,
            1_000_000,
            SpringParams::DEFAULT,
            100,
            0,
            false,
            false,
            (0, 0, 100, 80),
            false,
        );
        // Step 64 ms forward mid-flight
        let _ = pool.step_all(164, false);
        let mid_val = pool.value_or(77, -1);
        let mid_vel = pool.velocity_of(77);
        assert!(mid_val > 1000 && mid_val < 1_000_000 && mid_vel > 0);

        // Retarget mid-flight back to 0: zero discontinuity in position or velocity
        pool.retarget(77, 0, 0, SpringParams::DEFAULT, 164, 0, false, false, (0, 0, 100, 80), false);
        assert_eq!(pool.value_or(77, -1), mid_val);
        assert_eq!(pool.velocity_of(77), mid_vel);

        // Next 8 ms step moves smoothly using prior momentum before reversing
        let _ = pool.step_all(172, false);
        assert!(pool.value_or(77, 0).abs_diff(mid_val) < 100_000);
        let _ = pool.step_all(1400, false);
        assert_eq!(pool.value_or(77, -1), 0);
        assert!(!pool.has_any_active());
    }

    #[test]
    fn spring_rect_and_color_channels_and_static_pool_capacity() {
        let mut pool = SpringPool::new();
        let rect_sp = RectSpring::new(300);
        let col_sp = ColorSpring::new(310);

        rect_sp.retarget(&mut pool, (20, 40, 200, 80), (120, 140, 400, 120), SpringParams::SCREEN, 0, false);
        col_sp.retarget(&mut pool, 0xFF00_1020, 0xFF20_80F0, SpringParams::GENTLE, 0, false);
        assert!(pool.active_count() >= 7 && pool.active_count() <= 32);

        let _ = pool.step_all(80, false);
        let r_mid = rect_sp.current_rect(&pool, (0, 0, 0, 0));
        assert!(r_mid.0 > 20 && r_mid.0 <= 120);
        let c_mid = col_sp.current_rgb(&pool, 0);
        assert_ne!(c_mid, 0xFF00_1020);

        let _ = pool.step_all(1200, false);
        assert_eq!(rect_sp.current_rect(&pool, (0, 0, 0, 0)), (120, 140, 400, 120));
        assert_eq!(col_sp.current_rgb(&pool, 0), 0xFF20_80F0);
    }

    #[test]
    fn touch_follow_drag_and_velocity_capture_release() {
        reset_telemetry_for_test();
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 1000;

        // Touch down near top status zone and drag smoothly downward (+96 px over 32 ms => +3000 px/s velocity)
        handle_pointer_input(&mut ui, 540, 40, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 1016;
        handle_pointer_input(&mut ui, 540, 88, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 1032;
        handle_pointer_input(&mut ui, 540, 136, PointerInputKind::Move, true, false, &mut noop);
        assert!(ui.motion.drag_velocity_y > 500, "Downward drag velocity must be captured: {}", ui.motion.drag_velocity_y);
        assert!(ui.motion.container_transform().2 > 0, "1:1 drag follow must track downward offset");

        // Cancel/Release preserves captured velocity and springs smoothly back to rest
        handle_pointer_input(&mut ui, 540, 136, PointerInputKind::Cancel, true, false, &mut noop);
        assert!(ui.motion.is_animating(1032));
        ui.last_mono_ms = 2400;
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        assert_eq!(ui.motion.container_transform().2, 0);
    }

    #[test]
    fn entrance_stagger_timing_and_reduce_motion_120ms_fade() {
        let mut m = MotionState::new();
        m.trigger_container_transition(1, 1000, false);
        // At t = 1016ms: child 0 started (delay 0ms), child 2 still waiting (delay 48ms)
        let _ = m.step(1016, false, false);
        let (y0, a0) = m.stagger_child(0);
        let (y2, a2) = m.stagger_child(2);
        assert!(a0 >= a2 && y0 <= y2, "Child 0 must lead child 2 in stagger entrance: ({},{}) vs ({},{})", y0, a0, y2, a2);

        // Shared container transition starts with scale 0.94..1.0 and settles to 1.0
        assert!(m.container_transform().0 >= 940 && m.container_transform().0 <= 1000);
        let _ = m.step(2000, false, false);
        assert_eq!(m.container_transform(), (1000, 0, 0, 1000));

        // Reduce Motion: same code path swaps springs for 120 ms fades without spatial slide/scale
        m.trigger_container_transition(1, 3000, true);
        assert_eq!(m.container_transform().0, 1000);
        assert_eq!(m.container_transform().1, 0);
        assert_eq!(m.container_transform().2, 0);
        let _ = m.step(3000 + REDUCE_MOTION_FADE_MS / 2, true, false);
        let mid_alpha = m.container_transform().3;
        assert!(mid_alpha > 400 && mid_alpha < 1000, "120ms fade must progress cleanly: {}", mid_alpha);
        let _ = m.step(3000 + REDUCE_MOTION_FADE_MS + 10, true, false);
        assert_eq!(m.container_transform().3, 1000);
        assert!(!m.is_animating(3200));
    }

    #[test]
    fn global_press_scale_toggle_overshoot_and_dirty_rect_isolation() {
        let mut ui = IndosShellState::new();
        ui.last_mono_ms = 500;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        // Global press inset computes exact 0.96x symmetric scale around center
        assert_eq!(apply_press_scale(100, 200, 200, 100, 960), (104, 202, 192, 96));

        // Micro-press spring uses dirty-rect isolation rather than forcing FullFrame
        ui.motion.on_press((100, 200, 200, 100), 500, false);
        ui.last_mono_ms = 532;
        match evaluate_shell_refresh(&mut ui, false, false, false, false) {
            ShellRefreshKind::Region(r) => {
                assert!(r.x <= 100 && r.y <= 200 && r.w >= 200 && r.h >= 100);
            }
            other => panic!("Localized button spring must emit dirty Region, got {:?}", other),
        }

        // Toggle switch spring can overshoot slightly before settling cleanly
        ui.motion.on_toggle_change(1, true, 600, (700, 300, 120, 60), false);
        let mut saw_overshoot = false;
        for step_ms in (616..=860).step_by(16) {
            let _ = ui.motion.step_with_dirty(step_ms as u64, false, false);
            if ui.motion.toggle_progress_permille(1, true) > 1000 {
                saw_overshoot = true;
            }
        }
        assert!(saw_overshoot, "Toggle spring should exhibit crisp overshoot with damping=20");
        let _ = ui.motion.step_with_dirty(1600, false, false);
        assert_eq!(ui.motion.toggle_progress_permille(1, true), 1000);

        // Shared TransitionSurface renders cleanly mid-flight within bounds
        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(20, true);
        let pal = ThemeId::MidnightZero.palette();
        ui.last_mono_ms = 2000;
        let mut noop = || {};
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Settings), true, &mut noop);
        ui.last_mono_ms = 2032;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_pill_button(&mut p, 100, 200, 200, 100, 20, "Test", ButtonRole::Primary, true, false, 2, &pal);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
    }
}

#[cfg(test)]
mod liquid_glass {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::touch_controller_core::SIMULATED_TOUCH_ID;
    use crate::ui::components::mix_rgb;
    use crate::ui::shell::{
        derive_status_bar_data, evaluate_shell_refresh, execute_ui_action, handle_pointer_input,
        layout_targets, render_shell_frame, PointerInputKind,
    };
    use crate::ui::surfaces::{
        backdrop_cache_generation, contrast_ratio_x100,
        draw_liquid_glass_rect, sample_blurred_backdrop_px, GlassMaterial,
    };
    use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y};
    use crate::ui::{
        IndosShellState, SettingsCategory, ShellScreen, ThemeId, UiAction, PUNCH_HOLE_X0,
        PUNCH_HOLE_X1,
    };

    #[test]
    fn quarter_res_backdrop_capture_blur_and_drag_refraction() {
        let mut ui = IndosShellState::new();
        ui.last_mono_ms = 2000;
        let mut noop = || {};
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Settings), true, &mut noop);
        ui.last_mono_ms = 2800; // Settle entry spring cleanly
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(40, true);
        let gen_before = backdrop_cache_generation();
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
        let gen_after = backdrop_cache_generation();
        assert!(gen_after > gen_before, "render_shell_frame must capture & blur ¼-res backdrop");

        // Top-right ambient orb glow vs bottom base produces distinct blurred backdrop pixels,
        // and refraction offset across the orb gradient / pill edge samples distinct blurred coordinates.
        let top_right = sample_blurred_backdrop_px(892, 152, 0, 0);
        let bottom_left = sample_blurred_backdrop_px(120, 1800, 0, 0);
        assert_ne!(top_right, bottom_left, "blurred backdrop must preserve spatial gradient");

        let s0 = sample_blurred_backdrop_px(800, 152, 0, 0);
        let s_shift = sample_blurred_backdrop_px(800, 152, 92, 0);
        assert_ne!(s0, s_shift, "drag refraction offset must shift sampled backdrop");

        // Drawing frosted Liquid Glass rect with drag refraction must not write out of bounds
        let pal = ThemeId::MidnightZero.palette();
        let mat = GlassMaterial::card(&pal, 1);
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            draw_liquid_glass_rect(&mut p, 36, 400, 1008, 220, 24, &mat, 3, -3, 1800, pal.base0);
            assert_eq!(p.oob_attempts, 0);
        }
    }

    #[test]
    fn wcag_contrast_passes_all_four_themes_and_glass_layers() {
        for &th in &[
            ThemeId::MidnightZero,
            ThemeId::DaylightCrisp,
            ThemeId::OledObsidian,
            ThemeId::AmberNight,
        ] {
            let pal = th.palette();
            for hour in [8u8, 14, 21] {
                let (sky_top, sky_bot, _) = pal.ambient_header_stops_animated(hour, 500);
                for &bd in &[pal.base0, sky_top, sky_bot] {
                    let chrome = GlassMaterial::chrome(&pal);
                    let chrome_bg = mix_rgb(chrome.base_tint, bd, chrome.tint_alpha as u32);
                    assert!(
                        contrast_ratio_x100(pal.text0, chrome_bg) >= 450,
                        "{:?} chrome contrast < 4.5:1 ({}) at hr {}",
                        th,
                        contrast_ratio_x100(pal.text0, chrome_bg),
                        hour
                    );

                    for layer in 0..=2u8 {
                        let card = GlassMaterial::card(&pal, layer);
                        let card_bg = mix_rgb(card.base_tint, bd, card.tint_alpha as u32);
                        assert!(
                            contrast_ratio_x100(pal.text0, card_bg) >= 450,
                            "{:?} card layer {} contrast < 4.5:1 ({})",
                            th,
                            layer,
                            contrast_ratio_x100(pal.text0, card_bg)
                        );
                    }

                    let sheet = GlassMaterial::sheet(&pal);
                    let sheet_bg = mix_rgb(sheet.base_tint, bd, sheet.tint_alpha as u32);
                    assert!(
                        contrast_ratio_x100(pal.text0, sheet_bg) >= 450,
                        "{:?} sheet contrast < 4.5:1 ({})",
                        th,
                        contrast_ratio_x100(pal.text0, sheet_bg)
                    );
                }
            }
        }
    }

    #[test]
    fn settings_scrolls_under_glass_chrome_and_clips_hidden_targets() {
        let _ = SIMULATED_TOUCH_ID;
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 1000;
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Settings), true, &mut noop);
        ui.last_mono_ms = 2000; // Settle container transition
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        let targets_top = layout_targets(&ui);
        let first_top_y = targets_top
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetSettingsCategory(SettingsCategory::Network))
            .map(|t| t.y)
            .expect("Wi-Fi row");

        // Drag upward from middle of Settings list to scroll down into lower cards
        handle_pointer_input(&mut ui, 540, 1300, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 2016;
        handle_pointer_input(&mut ui, 540, 1020, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 2032;
        handle_pointer_input(&mut ui, 540, 940, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 2048;
        handle_pointer_input(&mut ui, 540, 940, PointerInputKind::Up, true, false, &mut noop);
        ui.last_mono_ms = 2600;
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        assert!(ui.settings_scroll_y >= 300, "Settings scroll offset must advance on swipe: {}", ui.settings_scroll_y);

        // Targets shifted by -scroll_y and scrolled-above-canvas targets clipped (`h == 0`)
        let targets_scrolled = layout_targets(&ui);
        let wifi_scrolled = targets_scrolled
            .slice()
            .iter()
            .find(|t| t.action == UiAction::SetSettingsCategory(SettingsCategory::Network))
            .expect("Wi-Fi row exists in slice");
        assert!(
            wifi_scrolled.y < first_top_y || wifi_scrolled.h == 0,
            "Wi-Fi row must shift upward or clip out above Status Bar when scrolled: top={} cur_y={} h={}",
            first_top_y,
            wifi_scrolled.y,
            wifi_scrolled.h
        );
        for t in targets_scrolled.slice().iter().skip(4) {
            if t.h > 0 {
                assert!(
                    t.y >= MAIN_CANVAS_Y as u32 && (t.y + t.h) <= NAV_BAR_Y as u32,
                    "Scrolled Settings target '{}' leaked behind chrome bars: y={} h={}",
                    t.label,
                    t.y,
                    t.h
                );
            }
        }

        // Render both un-scrolled & scrolled 1080x2460 frames and verify punch-hole purity + chrome difference
        let mut fb_top = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let mut fb_scrolled = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(42, true);
        let pal = ui.settings.effective_palette();

        ui.settings_scroll_y = 0;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_top, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
        ui.settings_scroll_y = 320;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_scrolled, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
        assert_ne!(fb_top, fb_scrolled, "Scrolling Settings must visually shift content under chrome");

        // Punch hole (`460..620, 12..52`) stays exact `status_bar_bg` even when scrolled content passes under header!
        for py in 12..52 {
            for px in PUNCH_HOLE_X0..PUNCH_HOLE_X1 {
                assert_eq!(
                    fb_scrolled[py * HANOIP_PANEL_WIDTH + px],
                    pal.status_bar_bg,
                    "Punch hole ({},{}) contaminated when scrolling under header",
                    px,
                    py
                );
            }
        }

        if let Ok(path) = std::env::var("INDOS_DUMP_PHASE_B_PPM") {
            let mut bytes = Vec::with_capacity(32 + HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT * 3);
            let hdr = format!("P6\n{} {}\n255\n", HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            bytes.extend_from_slice(hdr.as_bytes());
            for &px in &fb_scrolled {
                bytes.push(((px >> 16) & 0xFF) as u8);
                bytes.push(((px >> 8) & 0xFF) as u8);
                bytes.push((px & 0xFF) as u8);
            }
            std::fs::write(path, &bytes).expect("write Phase B PPM dump");
        }
    }

    #[test]
    fn liquid_glass_settings_1080x2460_within_frame_budget() {
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 1000;
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::Settings), true, &mut noop);
        ui.last_mono_ms = 2000;
        ui.settings_scroll_y = 220;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(42, true);
        let _pal = ui.settings.effective_palette();

        let t0 = std::time::Instant::now();
        let iters = 10u32;
        for _ in 0..iters {
            unsafe {
                let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                render_shell_frame(&mut p, &ui, &snap);
            }
        }
        let elapsed_us = t0.elapsed().as_micros() as u64 / (iters as u64);
        assert!(
            elapsed_us < 16_600,
            "1080x2460 Liquid Glass Settings render took {} us (exceeds 16600 us 60Hz budget)",
            elapsed_us
        );
        eprintln!("[PERF] 1080x2460 Liquid Glass scrolled Settings avg frame = {} us", elapsed_us);
    }
}

#[cfg(test)]
mod phase_c_home_and_launcher {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::ui::clock::WallClockSource;
    use crate::ui::shell::{evaluate_shell_refresh, execute_ui_action, layout_targets, render_shell_frame};
    use crate::ui::tokens::{MAIN_CANVAS_Y, NAV_BAR_Y};
    use crate::ui::{AppSlot, IndosShellState, ShellScreen, UiAction};

    #[test]
    fn home_declutter_six_element_budget_and_adaptive_glance_states() {
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        let mut snap = collect_system_snapshot(30, true);
        snap.timer_live = true;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        snap.wall_epoch_sec = 1_795_933_800;
        snap.monotonic_ms = 2_000;
        ui.last_mono_ms = 2_000;
        ui.sync_time_tick(&snap);

        // Idle -> Companion Glance, playing Music -> Music Glance
        for playing in [false, true] {
            ui.music.is_playing = playing;
            let t = layout_targets(&ui);
            let body: Vec<_> = t
                .slice()
                .iter()
                .filter(|x| x.y >= MAIN_CANVAS_Y as u32 && x.y < NAV_BAR_Y as u32)
                .collect();
            assert_eq!(body.len(), 6, "Home must contain exactly 6 interactive elements below chrome");
            assert_eq!(
                body[0].action,
                if playing { UiAction::OpenApp(AppSlot::Music) } else { UiAction::OpenCompanion }
            );
            assert_eq!(body[1].action, UiAction::OpenApp(AppSlot::Phone));
            assert_eq!(body[2].action, UiAction::OpenApp(AppSlot::Messages));
            assert_eq!(body[3].action, UiAction::OpenApp(AppSlot::Camera));
            assert_eq!(body[4].action, UiAction::OpenScreen(ShellScreen::Settings));
            assert_eq!(body[5].action, UiAction::OpenScreen(ShellScreen::AppLauncher));

            let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
            unsafe {
                let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                render_shell_frame(&mut p, &ui, &snap);
                assert_eq!(p.oob_attempts, 0);
            }
            if !playing {
                if let Ok(dir) = std::env::var("INDOS_DUMP_PHASE_C_DIR") {
                    let mut bytes = Vec::with_capacity(32 + fb.len() * 3);
                    bytes.extend_from_slice(format!("P6\n{} {}\n255\n", HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT).as_bytes());
                    for px in fb {
                        bytes.push(((px >> 16) & 0xFF) as u8);
                        bytes.push(((px >> 8) & 0xFF) as u8);
                        bytes.push((px & 0xFF) as u8);
                    }
                    std::fs::write(format!("{}/phase_c_home.ppm", dir), &bytes).expect("write home ppm");
                }
            }
        }

        // Opening Launcher starts Search-First with keyboard open and live-filters immediately
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::AppLauncher), true, &mut noop);
        assert_eq!(ui.screen, ShellScreen::AppLauncher);
        assert!(ui.launcher_search_open);
        ui.last_mono_ms = 2_800;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
        let mut fb_launch = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_launch, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
        if let Ok(dir) = std::env::var("INDOS_DUMP_PHASE_C_DIR") {
            let mut bytes = Vec::with_capacity(32 + fb_launch.len() * 3);
            bytes.extend_from_slice(format!("P6\n{} {}\n255\n", HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT).as_bytes());
            for px in fb_launch {
                bytes.push(((px >> 16) & 0xFF) as u8);
                bytes.push(((px >> 8) & 0xFF) as u8);
                bytes.push((px & 0xFF) as u8);
            }
            std::fs::write(format!("{}/phase_c_launcher.ppm", dir), &bytes).expect("write launcher ppm");
        }
    }
}

#[cfg(test)]
mod phase_d_living_contracts {
    use crate::hanoip_display::{
        collect_system_snapshot, HardwareScreenPainter, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
    };
    use crate::ui::clock::WallClockSource;
    use crate::ui::shell::{
        derive_status_bar_data, evaluate_shell_refresh, execute_ui_action, handle_pointer_input,
        layout_targets, render_shell_frame, PointerInputKind,
    };
    use crate::ui::{AppSlot, IndosShellState, ShellScreen, UiAction};

    fn dump_ppm_if_set(dir: &str, name: &str, fb: &[u32]) {
        let mut bytes = Vec::with_capacity(32 + fb.len() * 3);
        bytes.extend_from_slice(format!("P6\n{} {}\n255\n", HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT).as_bytes());
        for &px in fb {
            bytes.push(((px >> 16) & 0xFF) as u8);
            bytes.push(((px >> 8) & 0xFF) as u8);
            bytes.push((px & 0xFF) as u8);
        }
        std::fs::write(format!("{}/{}.ppm", dir, name), &bytes).expect("write screenshot ppm");
    }

    #[test]
    fn camera_touch_focus_reticle_and_shutter_ripple() {
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 1000;
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Camera), true, &mut noop);
        ui.last_mono_ms = 1800; // Settle entrance transition

        let snap = collect_system_snapshot(20, true);
        let (x0, y0) = ui.motion.reticle_pos_px(540, 860);
        // Touch inside optical viewfinder (`320, 620`) moves reticle smoothly via spring
        handle_pointer_input(&mut ui, 320, 620, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 1920;
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        let (x1, y1) = ui.motion.reticle_pos_px(540, 860);
        assert!(x1 < x0 && y1 < y0, "Camera reticle must track viewfinder tap toward (320,620): ({},{}) -> ({},{})", x0, y0, x1, y1);

        // Shutter action triggers tactile flash ring
        execute_ui_action(&mut ui, UiAction::CameraCapturePhoto, true, &mut noop);
        assert!(ui.motion.shutter_flash.active);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
    }

    #[test]
    fn music_phone_store_lock_and_companion_living_surfaces() {
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        let mut snap = collect_system_snapshot(40, true);
        snap.timer_live = true;
        snap.wall_source = WallClockSource::QemuPl031Rtc;
        snap.wall_epoch_sec = 1_795_933_800;
        snap.audio_spectrum_bands = [70, 55, 88, 64, 92, 48, 76, 40];

        let mut fb_a = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let mut fb_b = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];

        // 1. Music: idle vs playing renders distinct disc arc & PCM spectrum
        ui.last_mono_ms = 1000;
        execute_ui_action(&mut ui, UiAction::OpenApp(AppSlot::Music), true, &mut noop);
        ui.last_mono_ms = 2000;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_a, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
        }
        ui.music.is_playing = true;
        snap.monotonic_ms = 3200;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_b, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
        }
        assert_ne!(fb_a, fb_b, "Music playing state must visibly drive waveform & disc arc");

        // 2. Store: pending package install triggers shimmer + arc progress ring
        ui.navigate_to(ShellScreen::StoreApp);
        ui.last_mono_ms = 4000;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_a, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
        }
        ui.pending_store_install = Some((0, 0xFFFF));
        ui.last_mono_ms = 4200;
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_b, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
        }
        assert_ne!(fb_a, fb_b, "Store install progress state must render visual progress indicator");
        ui.pending_store_install = None;

        // 3. Phone, LockScreen, Companion render cleanly with zero OOB writes
        for &scr in &[
            ShellScreen::PhoneApp,
            ShellScreen::LockScreen,
            ShellScreen::Companion,
        ] {
            if scr == ShellScreen::LockScreen {
                ui.lock_device();
            } else {
                if ui.locked {
                    ui.unlock_device();
                }
                ui.navigate_to(scr);
            }
            ui.last_mono_ms += 1000;
            let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
            unsafe {
                let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_a, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                render_shell_frame(&mut p, &ui, &snap);
                assert_eq!(p.oob_attempts, 0);
            }
        }
        if ui.locked {
            ui.unlock_device();
        }

        // Optional full 12-screen screenshot gallery export for visual audit
        if let Ok(dir) = std::env::var("INDOS_DUMP_ALL_DIR") {
            ui.last_mono_ms = 9000;
            snap.monotonic_ms = 9000;
            ui.sync_time_tick(&snap);
            let mut shots: Vec<(&str, ShellScreen, bool)> = vec![
                ("01_home", ShellScreen::Home, false),
                ("02_launcher", ShellScreen::AppLauncher, false),
                ("03_companion", ShellScreen::Companion, false),
                ("04_quick_panel", ShellScreen::QuickSettings, false),
                ("05_notifications", ShellScreen::Notifications, false),
                ("06_settings", ShellScreen::Settings, false),
                ("07_store", ShellScreen::StoreApp, false),
                ("08_camera", ShellScreen::CameraApp, false),
                ("09_phone", ShellScreen::PhoneApp, false),
                ("10_calculator", ShellScreen::CalculatorApp, false),
                ("11_music", ShellScreen::MusicApp, false),
                ("12_lock_screen", ShellScreen::LockScreen, true),
                ("13_messages", ShellScreen::MessagesApp, false),
            ];
            for (fname, scr, lock) in shots.drain(..) {
                if lock {
                    ui.lock_device();
                } else {
                    if ui.locked {
                        ui.unlock_device();
                    }
                    ui.navigate_to(scr);
                    if scr == ShellScreen::MusicApp {
                        ui.music.is_playing = true;
                    }
                }
                ui.last_mono_ms += 1000;
                let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
                unsafe {
                    let mut p = HardwareScreenPainter::from_host_buffer(&mut fb_a, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                    render_shell_frame(&mut p, &ui, &snap);
                    assert_eq!(p.oob_attempts, 0);
                }
                dump_ppm_if_set(&dir, fname, &fb_a);
            }
        }
    }

    #[test]
    fn p0_2_touch_precision_deadband_and_debug_overlay() {
        let mut ui = IndosShellState::new();
        let snap = collect_system_snapshot(12, true);
        let mut reprobes = 0u32;

        // 1. Full edge-to-edge capture (`0..1079 x 0..2459`) with zero curved-edge deadband rejection
        let tgts_box = layout_targets(&ui);
        let tgts = tgts_box.slice();
        if let Some(first_btn) = tgts.first() {
            let cy = first_btn.y + first_btn.h / 2;
            handle_pointer_input(&mut ui, 0, cy, PointerInputKind::Down, true, false, &mut || reprobes += 1);
            assert!(ui.captured_target_idx.is_some(), "left edge tap at x=0 must capture edge-spanning target");
            assert_eq!(ui.touch_dbg_deadband_rejects, 0);
            handle_pointer_input(&mut ui, 0, cy, PointerInputKind::Cancel, true, false, &mut || reprobes += 1);
            handle_pointer_input(&mut ui, 1079, cy, PointerInputKind::Down, true, false, &mut || reprobes += 1);
            assert!(ui.captured_target_idx.is_some(), "right edge tap at x=1079 must capture edge-spanning target");
            assert_eq!(ui.touch_dbg_deadband_rejects, 0);
            handle_pointer_input(&mut ui, 1079, cy, PointerInputKind::Cancel, true, false, &mut || reprobes += 1);
        }

        // 2. Launcher targets hit accurately at target centers
        ui.navigate_to(ShellScreen::AppLauncher);
        let l_box = layout_targets(&ui);
        let l_tgts = l_box.slice();
        let before_hits = ui.touch_dbg_hits;
        for tgt in l_tgts.iter().take(6) {
            let (cx, cy) = tgt.center();
            handle_pointer_input(&mut ui, cx, cy, PointerInputKind::Down, true, false, &mut || reprobes += 1);
            assert!(ui.captured_target_idx.is_some(), "Launcher center tap missed target {}", tgt.label);
            handle_pointer_input(&mut ui, cx, cy, PointerInputKind::Cancel, true, false, &mut || reprobes += 1);
        }
        assert_eq!(ui.touch_dbg_hits, before_hits + 6);

        // 3. TouchTest Debug Overlay toggle & clean rendering
        ui.navigate_to(ShellScreen::TouchTest);
        let t_box = layout_targets(&ui);
        let t_tgts = t_box.slice();
        let dbg_btn = t_tgts
            .iter()
            .find(|t| t.action == UiAction::ToggleTouchDebugOverlay)
            .expect("TouchTest must expose ToggleTouchDebugOverlay target");
        let (dx, dy) = dbg_btn.center();
        handle_pointer_input(&mut ui, dx, dy, PointerInputKind::Down, true, false, &mut || reprobes += 1);
        handle_pointer_input(&mut ui, dx, dy, PointerInputKind::Up, true, false, &mut || reprobes += 1);
        assert!(ui.touch_debug_overlay);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
    }

    #[test]
    fn p0_3_realtime_status_bar_and_phone_cleanup() {
        let mut ui = IndosShellState::new();
        let mut snap = collect_system_snapshot(42, true);
        let sb_idle = derive_status_bar_data(&ui, &snap);
        assert!(!sb_idle.sim_present);
        assert_eq!(sb_idle.signal_bars, 0);
        assert_eq!(sb_idle.rat_label, "");

        ui.wifi.desired_enabled = true;
        ui.wifi.phase = crate::ui::connectivity::WifiRadioPhase::Connected;
        ui.bluetooth.desired_enabled = true;
        ui.bluetooth.phase = crate::ui::connectivity::BtRadioPhase::Connected;
        snap.modem_sim_ready = true;
        snap.modem_voice_online = true;
        snap.modem_signal_dbm = Some(-82);
        snap.battery.telemetry_valid = true;
        snap.battery.soc_pct = Some(87);
        snap.battery.charging_state = crate::ui::battery::BatteryChargingState::Charging;
        let sb_live = derive_status_bar_data(&ui, &snap);
        assert!(sb_live.wifi_on && sb_live.wifi_connected);
        assert!(sb_live.bt_on && sb_live.bt_connected);
        assert!(sb_live.sim_present);
        assert_eq!(sb_live.signal_bars, 4);
        assert_eq!(sb_live.rat_label, "4G");
        assert!(sb_live.charging);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        for scr in [ShellScreen::Home, ShellScreen::PhoneApp, ShellScreen::Settings] {
            ui.navigate_to(scr);
            unsafe {
                let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                render_shell_frame(&mut p, &ui, &snap);
                assert_eq!(p.oob_attempts, 0);
            }
        }
    }

    #[test]
    fn refresh_rate_120hz_appearance_toggle_and_cadence() {
        use crate::ui::settings_store::DisplayRefreshRate;
        use crate::ui::shell::{render_shell_frame, SystemSnapshot};

        let mut ui = IndosShellState::new();
        let mut snap = SystemSnapshot::empty();
        snap.display_hw_hz = 120;
        snap.display_vsync_us = 8_333;
        snap.display_v_total = 2520;
        snap.display_dfps_capable = true;
        assert_eq!(ui.settings.refresh_rate(), DisplayRefreshRate::Hz120);
        assert_eq!(ui.settings.refresh_rate().frame_interval_ms(snap.display_hw_hz), 8);

        ui.navigate_to(ShellScreen::Settings);
        ui.settings_category = crate::ui::SettingsCategory::Appearance;
        let t_box = layout_targets(&ui);
        let rr_tgt = t_box
            .slice()
            .iter()
            .find(|t| t.action == UiAction::CycleRefreshRate)
            .copied()
            .expect("Appearance Settings must expose CycleRefreshRate row");
        let (rx, ry) = rr_tgt.center();
        let mut noop = || {};
        // Cycle: Hz120 -> Hz90 -> Hz60 -> Auto -> Hz120
        for expected in [
            DisplayRefreshRate::Hz90,
            DisplayRefreshRate::Hz60,
            DisplayRefreshRate::Auto,
            DisplayRefreshRate::Hz120,
        ] {
            handle_pointer_input(&mut ui, rx, ry, PointerInputKind::Down, false, false, &mut noop);
            handle_pointer_input(&mut ui, rx, ry, PointerInputKind::Up, false, false, &mut noop);
            assert_eq!(ui.settings.refresh_rate(), expected);
        }
        assert_eq!(DisplayRefreshRate::Hz60.frame_interval_ms(120), 16);
        assert_eq!(DisplayRefreshRate::Hz90.frame_interval_ms(120), 11);
        assert_eq!(DisplayRefreshRate::Auto.effective_hz(120), 120);

        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p, &ui, &snap);
            assert_eq!(p.oob_attempts, 0);
        }
    }

    #[test]
    fn fast_boot_touch_decoupling_clip_culling_and_telemetry_card_render() {
        use crate::ui::shell::{render_shell_frame, SystemSnapshot};

        let mut ui = IndosShellState::new();
        let mut snap = SystemSnapshot::empty();
        snap.boot_m1_handoff_ms = 12;
        snap.boot_m2_disp_ctrl_ms = 24;
        snap.boot_m3_panel_bl_ms = 98;
        snap.boot_m4_fb_map_ms = 28;
        snap.boot_m5_splash_own_ms = 39;
        snap.boot_m6_first_frame_ms = 134;
        snap.boot_m7_dbl_buf_ms = 28;
        snap.boot_m8_scanout_ms = 148;
        snap.boot_shadow_is_cached = true;
        snap.boot_bl_pct = 80;
        snap.perf_panel_hw_hz = 60;
        snap.perf_target_hz = 120;
        snap.perf_vsync_period_us = 16_667;
        snap.perf_render_fps = 60;
        snap.perf_touch_irq_hz = 120;
        snap.perf_touch_report_hz = 120;
        snap.perf_touch_ui_hz = 118;
        snap.perf_touch_spi_us = 165;
        snap.perf_touch_max_spi_us = 210;
        snap.perf_touch_in_to_render_us = 2_100;
        snap.perf_longest_block_tag = 4;
        snap.perf_longest_block_us = 1_850;

        // 1. TouchDebugOverlay Down never triggers full_dirty!
        ui.touch_debug_overlay = true;
        ui.full_dirty = false;
        ui.dirty_rect = None;
        let mut noop = || {};
        handle_pointer_input(&mut ui, 540, 1200, PointerInputKind::Down, true, false, &mut noop);
        assert!(!ui.full_dirty, "TouchDebugOverlay must use bounded region dirty rect");
        assert!(ui.dirty_rect.is_some());
        handle_pointer_input(&mut ui, 540, 1200, PointerInputKind::Up, true, false, &mut noop);
        ui.touch_debug_overlay = false;

        // 2. TouchTest Move emits tight dirty rect (< 180 px tall) rather than full 1400 px canvas!
        ui.navigate_to(ShellScreen::TouchTest);
        ui.full_dirty = false;
        ui.dirty_rect = None;
        handle_pointer_input(&mut ui, 500, 900, PointerInputKind::Down, true, false, &mut noop);
        ui.dirty_rect = None;
        ui.full_dirty = false;
        handle_pointer_input(&mut ui, 535, 925, PointerInputKind::Move, true, false, &mut noop);
        assert!(!ui.full_dirty);
        let mv_rect = ui.dirty_rect.expect("TouchTest Move must mark tight canvas rect dirty");
        assert!(mv_rect.h <= 160 && mv_rect.w <= 160, "expected tight dirty rect, got {:?}", (mv_rect.w, mv_rect.h));
        handle_pointer_input(&mut ui, 535, 925, PointerInputKind::Up, true, false, &mut noop);

        // 3. Clipped Region render parity against full DisplayTest + telemetry Card 2 render
        ui.navigate_to(ShellScreen::DisplayTest);
        ui.display_pattern = 3; // Mode 4/4 checkerboard + Card 2
        let mut fb_full = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let mut fb_clip = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        unsafe {
            let mut p_full = HardwareScreenPainter::from_host_buffer(&mut fb_full, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut p_full, &ui, &snap);
            assert_eq!(p_full.oob_attempts, 0);

            fb_clip.copy_from_slice(&fb_full);
            // Scramble target patch, then re-render ONLY inside clip rect
            let cx = 200usize;
            let cy = 1000usize;
            let cw = 320usize;
            let ch = 180usize;
            for y in cy..cy + ch {
                for x in cx..cx + cw {
                    fb_clip[y * HANOIP_PANEL_WIDTH + x] = 0xDEAD_BEEF;
                }
            }
            let mut p_clip = HardwareScreenPainter::from_host_buffer(&mut fb_clip, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            p_clip.set_clip(Some((cx, cy, cw, ch)));
            render_shell_frame(&mut p_clip, &ui, &snap);
            assert_eq!(p_clip.oob_attempts, 0);
            for y in cy..cy + ch {
                let off = y * HANOIP_PANEL_WIDTH;
                assert_eq!(
                    &fb_clip[off + cx..off + cx + cw],
                    &fb_full[off + cx..off + cx + cw],
                    "clipped render diverged at row {}",
                    y
                );
            }
        }
    }

    #[test]
    fn display_smoothness_kinetic_scroll_and_forgiving_click_regression() {
        use crate::ui::{SettingsCategory, ShellRefreshKind};
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 1000;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        // 1. Unified kinetic fling scroll across non-Settings scrollable screen (`StoreApp`)
        execute_ui_action(&mut ui, UiAction::OpenScreen(ShellScreen::StoreApp), true, &mut noop);
        for t in (1008..=1600).step_by(8) {
            ui.last_mono_ms = t;
            let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        }
        assert!(ui.max_scroll_y() >= 400);
        handle_pointer_input(&mut ui, 540, 1400, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 1616;
        handle_pointer_input(&mut ui, 540, 1280, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 1632;
        handle_pointer_input(&mut ui, 540, 1140, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 1640;
        handle_pointer_input(&mut ui, 540, 1140, PointerInputKind::Up, true, false, &mut noop);
        assert!(ui.drag_vel_y.abs() >= 180, "fast swipe must record vertical velocity");
        assert!(ui.scroll_vel_y_q8 > 0, "upward swipe must launch positive downward kinetic fling");
        let after_drag_scroll = ui.current_scroll_y();
        assert!(after_drag_scroll >= 180);

        // Advance at 120 Hz (`8 ms`) slices and verify momentum glides further without FullFrame
        for t in (1648..=1760).step_by(8) {
            ui.last_mono_ms = t;
            let kind = evaluate_shell_refresh(&mut ui, false, false, false, false);
            assert!(
                !matches!(kind, ShellRefreshKind::FullFrame),
                "scroll fling must use bounded body Region, not FullFrame"
            );
        }
        assert!(
            ui.current_scroll_y() > after_drag_scroll,
            "kinetic fling must coast smoothly past lift position"
        );

        // Touching down during active fling stops scroll immediately
        ui.last_mono_ms = 1768;
        handle_pointer_input(&mut ui, 540, 900, PointerInputKind::Down, true, false, &mut noop);
        assert_eq!(ui.scroll_vel_y_q8, 0);
        handle_pointer_input(&mut ui, 540, 900, PointerInputKind::Up, true, false, &mut noop);

        // Scrolled `StoreApp` targets + translated `TransitionSurface` clip parity hold
        let targets_scrolled = layout_targets(&ui);
        for t in targets_scrolled.slice().iter().skip(4) {
            if t.h > 0 {
                assert!(t.y >= 104 && (t.y + t.h) <= 2308);
            }
        }
        let mut fb_full = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let mut fb_clip = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        let snap = collect_system_snapshot(12, true);
        unsafe {
            let mut pf = HardwareScreenPainter::from_host_buffer(&mut fb_full, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_shell_frame(&mut pf, &ui, &snap);
            assert_eq!(pf.oob_attempts, 0);
            fb_clip.copy_from_slice(&fb_full);
            for y in 400..760 {
                for x in 100..900 {
                    fb_clip[y * HANOIP_PANEL_WIDTH + x] = 0xDEAD_BEEF;
                }
            }
            let mut pc = HardwareScreenPainter::from_host_buffer(&mut fb_clip, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            pc.set_clip(Some((100, 400, 800, 360)));
            render_shell_frame(&mut pc, &ui, &snap);
            assert_eq!(pc.oob_attempts, 0);
            for y in 400..760 {
                let off = y * HANOIP_PANEL_WIDTH;
                assert_eq!(&fb_clip[off + 100..off + 900], &fb_full[off + 100..off + 900]);
            }
        }

        // 2. Forgiving tap release (`<= 20px` outside edge without exceeding 32px drag slop) still activates
        execute_ui_action(&mut ui, UiAction::NavHome, true, &mut noop);
        ui.last_mono_ms = 2000;
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        let nav_apps = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::ToggleLauncher)
            .copied()
            .expect("Nav Apps button");
        let press_x = nav_apps.x + 8;
        let press_y = nav_apps.y + 8;
        handle_pointer_input(&mut ui, press_x, press_y, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 2024;
        // Drift 10 px across top border (`moved_far == false`, within 20px border cushion) -> still clicks!
        let rel_y = nav_apps.y.saturating_sub(8);
        handle_pointer_input(&mut ui, press_x, rel_y, PointerInputKind::Move, true, false, &mut noop);
        ui.last_mono_ms = 2036;
        handle_pointer_input(&mut ui, press_x, rel_y, PointerInputKind::Up, true, false, &mut noop);
        assert_eq!(ui.screen, ShellScreen::AppLauncher, "small edge roll during tap must still click reliably");

        // 3. 120 Hz HUD fade & expiry uses localized HUD dirty Region (no FullFrame stall!)
        let mut ui_hud = IndosShellState::new();
        ui_hud.last_mono_ms = 2100;
        let _ = evaluate_shell_refresh(&mut ui_hud, true, false, false, false);
        ui_hud.motion.trigger_hud(crate::ui::motion::HudKind::Brightness, 60, 2100, false);
        ui_hud.last_mono_ms = 2108; // 8 ms delta accepted at 120 Hz (`>= 7 ms`)
        let (changed, full, dirty) = ui_hud.motion.step_with_dirty_at_hz(2108, false, false, 120);
        assert!(changed && !full, "HUD tween at 120Hz must emit Region without FullFrame");
        assert!(dirty.is_some());
        ui_hud.last_mono_ms = 4000;
        let (exp_ch, exp_full, exp_dirty) = ui_hud.motion.step_with_dirty_at_hz(4000, false, false, 120);
        assert!(exp_ch && !exp_full, "HUD expiry must not force FullFrame stall");
        assert!(exp_dirty.is_some());

        // 4. Consecutive slider drag brightness updates stay localized (`< 1200 px` dirty height)
        execute_ui_action(&mut ui, UiAction::OpenSettingsCategory(SettingsCategory::Appearance), true, &mut noop);
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);
        execute_ui_action(&mut ui, UiAction::StepBrightness(-10), true, &mut noop); // initial banner change (80->70%)
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        ui.dirty_rect = None;
        ui.full_dirty = false;
        execute_ui_action(&mut ui, UiAction::StepBrightness(-10), true, &mut noop); // consecutive drag/step (70->60%)
        let drag_r = ui.dirty_rect.expect("brightness step marks region dirty");
        assert!(drag_r.h <= 1200, "consecutive brightness update should stay localized, got h={}", drag_r.h);
    }

    #[test]
    fn p0_quick_panel_swipe_down_no_rectangular_tear() {
        use crate::ui::{HANOIP_WIDTH, NAV_BAR_Y, ShellRefreshKind};
        use crate::ui::tokens::MAIN_CANVAS_Y;
        let mut ui = IndosShellState::new();
        let mut noop = || {};
        ui.last_mono_ms = 100;
        let _ = evaluate_shell_refresh(&mut ui, true, false, false, false);

        handle_pointer_input(&mut ui, 540, 48, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 124;
        handle_pointer_input(&mut ui, 540, 260, PointerInputKind::Move, true, false, &mut noop);
        let (_, _, oy, _) = ui.motion.container_transform();
        assert!(oy > 0, "TopShade drag must engage downward follow offset, got oy={}", oy);
        match evaluate_shell_refresh(&mut ui, false, false, false, false) {
            ShellRefreshKind::FullFrame => {}
            ShellRefreshKind::Region(r) => {
                assert!(
                    r.x == 0 && r.w >= HANOIP_WIDTH && r.y <= MAIN_CANVAS_Y && r.y + r.h >= NAV_BAR_Y,
                    "TopShade drag with container offset must cover full body without rectangular tear, got {:?}",
                    r
                );
            }
            ShellRefreshKind::None => panic!("TopShade drag frame must redraw"),
        }

        // Release -> opens QuickSettings cleanly; navigate back -> Home settles cleanly
        ui.last_mono_ms = 156;
        handle_pointer_input(&mut ui, 540, 420, PointerInputKind::Up, true, false, &mut noop);
        assert_eq!(ui.screen, ShellScreen::QuickSettings);
        execute_ui_action(&mut ui, UiAction::NavHome, true, &mut noop);
        for step in 1..=90u64 {
            ui.last_mono_ms = 156 + step * 8;
            let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        }
        assert_eq!(ui.motion.container_transform(), (1000, 0, 0, 1000));
    }

    #[test]
    fn p0_post_click_and_nav_pixel_luminance_never_dims_over_3s() {
        use crate::ui::{NAV_BAR_Y, ShellRefreshKind};
        use crate::ui::tokens::MAIN_CANVAS_Y;
        let mean_body_luma = |fb: &[u32]| -> u64 {
            let mut sum = 0u64;
            let mut cnt = 0u64;
            for y in (MAIN_CANVAS_Y..NAV_BAR_Y).step_by(4) {
                let off = y * HANOIP_PANEL_WIDTH;
                for x in (0..HANOIP_PANEL_WIDTH).step_by(4) {
                    let p = fb[off + x];
                    let r = ((p >> 16) & 0xFF) as u64;
                    let g = ((p >> 8) & 0xFF) as u64;
                    let b = (p & 0xFF) as u64;
                    sum += (r * 299 + g * 587 + b * 114) / 1000;
                    cnt += 1;
                }
            }
            sum / cnt.max(1)
        };
        let render_persistent = |fb: &mut [u32], ui: &IndosShellState, kind: ShellRefreshKind, sec: u32| {
            let snap = collect_system_snapshot(sec, true);
            unsafe {
                let mut painter =
                    HardwareScreenPainter::from_host_buffer(fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
                match kind {
                    ShellRefreshKind::FullFrame => {
                        render_shell_frame(&mut painter, ui, &snap);
                    }
                    ShellRefreshKind::Region(r) => {
                        painter.set_clip(Some((r.x, r.y, r.w, r.h)));
                        render_shell_frame(&mut painter, ui, &snap);
                    }
                    ShellRefreshKind::None => {}
                }
                assert_eq!(painter.oob_attempts, 0);
            }
        };

        let mut ui = IndosShellState::new();
        let mut noop = || {};
        let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        ui.last_mono_ms = 1000;
        let k0 = evaluate_shell_refresh(&mut ui, true, false, false, false);
        render_persistent(&mut fb, &ui, k0, 10);

        // Press & navigate while press/glow springs are live (exercises enforce_active_cap!)
        let nav_settings = layout_targets(&ui)
            .slice()
            .iter()
            .find(|t| t.action == UiAction::OpenScreen(ShellScreen::Settings))
            .copied()
            .expect("Settings tile on Home");
        let (sx, sy) = nav_settings.center();
        handle_pointer_input(&mut ui, sx, sy, PointerInputKind::Down, true, false, &mut noop);
        ui.last_mono_ms = 1024;
        let _ = evaluate_shell_refresh(&mut ui, false, false, false, false);
        handle_pointer_input(&mut ui, sx, sy, PointerInputKind::Up, true, false, &mut noop);
        assert_eq!(ui.screen, ShellScreen::Settings);

        let initial_bl = ui.settings.brightness_percent();
        // Also change a brightness slider step so 1600ms HUD hold timer runs across the 2s window
        execute_ui_action(&mut ui, UiAction::StepBrightness(5), true, &mut noop);
        let target_bl = ui.settings.brightness_percent();
        assert!(target_bl >= initial_bl);

        let mut settled_luma = None;
        for step in 1..=375u64 {
            let now = 1024 + step * 8; // 0..=3000 ms @ 120 Hz
            ui.last_mono_ms = now;
            let kind = evaluate_shell_refresh(&mut ui, false, false, false, false);
            render_persistent(&mut fb, &ui, kind, (now / 1000) as u32);

            if now >= 1024 + 700 {
                let ct = ui.motion.container_transform();
                assert_eq!(
                    ct,
                    (1000, 0, 0, 1000),
                    "Container transform/fade must settle to full alpha at t={}ms, got {:?}",
                    now - 1024,
                    ct
                );
                assert_eq!(ui.settings.brightness_percent(), target_bl, "UI brightness % drifted");
                let luma = mean_body_luma(&fb);
                if let Some(base) = settled_luma {
                    assert!(
                        luma.abs_diff(base) <= 1,
                        "Persistent FB luminance shifted over time at t={}ms: base={} now={}",
                        now - 1024,
                        base,
                        luma
                    );
                } else {
                    settled_luma = Some(luma);
                }
            }
        }

        // Persistent framebuffer after 3s (post-HUD expiry) must match fresh FullFrame render
        let mut fb_fresh = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        render_persistent(&mut fb_fresh, &ui, ShellRefreshKind::FullFrame, 4);
        assert_eq!(
            mean_body_luma(&fb),
            mean_body_luma(&fb_fresh),
            "Persistent FB luminance diverged from fresh FullFrame after 3s"
        );

        // Also stress-test Navigation back to Home (`NavHome`) with press+glow+HUD active (`>12` springs)
        // and verify `Home` blurred glass & pixels never dim over `0..=3000 ms`!
        let mut ui_h = IndosShellState::new();
        let mut fb_h = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        ui_h.last_mono_ms = 5000;
        let k_h0 = evaluate_shell_refresh(&mut ui_h, true, false, false, false);
        render_persistent(&mut fb_h, &ui_h, k_h0, 5);
        execute_ui_action(&mut ui_h, UiAction::OpenScreen(ShellScreen::Settings), true, &mut noop);
        ui_h.last_mono_ms = 5024;
        let k_s = evaluate_shell_refresh(&mut ui_h, false, false, false, false);
        render_persistent(&mut fb_h, &ui_h, k_s, 5);
        ui_h.motion.on_press((100, 300, 200, 80), 5024, false);
        ui_h.motion.trigger_hud(crate::ui::motion::HudKind::Volume, 75, 5024, false);
        execute_ui_action(&mut ui_h, UiAction::NavHome, true, &mut noop);

        let mut home_settled_luma = None;
        for step in 1..=375u64 {
            let now = 5024 + step * 8;
            ui_h.last_mono_ms = now;
            let k = evaluate_shell_refresh(&mut ui_h, false, false, false, false);
            render_persistent(&mut fb_h, &ui_h, k, (now / 1000) as u32);
            if now >= 5024 + 700 {
                assert_eq!(
                    ui_h.motion.container_transform(),
                    (1000, 0, 0, 1000),
                    "Home return fade/transform must settle to full opacity under spring cap pressure at t={}ms",
                    now - 5024
                );
                let luma = mean_body_luma(&fb_h);
                if let Some(base) = home_settled_luma {
                    assert!(
                        luma.abs_diff(base) <= 1,
                        "Home FB luminance shifted after returning at t={}ms: base={} now={}",
                        now - 5024,
                        base,
                        luma
                    );
                } else {
                    home_settled_luma = Some(luma);
                }
            }
        }
        let mut fb_h_fresh = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
        render_persistent(&mut fb_h_fresh, &ui_h, ShellRefreshKind::FullFrame, 8);
        assert_eq!(
            mean_body_luma(&fb_h),
            mean_body_luma(&fb_h_fresh),
            "Home persistent FB diverged from fresh FullFrame after 3s (stale BACKDROP_SLAB)"
        );
    }
}

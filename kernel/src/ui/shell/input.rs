//! Pointer capture, directional edge/nav gestures, K58 switch-access, and dirty-region refresh evaluation.

use super::actions::{apply_brightness_bar_x, execute_ui_action};
use super::layout::{hit_test_targets, layout_targets};
use super::state::IndosShellState;
use super::types::*;
use crate::ui::a11y::build_semantic_tree;
use crate::ui::notifications::ShadeViewTab;
use crate::ui::settings_store::{ConsentScope, ShellReticleMode};
use crate::ui::tokens::{
    CONTENT_W, HANOIP_HEIGHT, HANOIP_WIDTH, MAIN_CANVAS_Y, NAV_BAR_Y, SCREEN_MARGIN_X,
    STATUS_BAR_H,
};

fn target_dirty_rect(t: UiTarget) -> DirtyRect {
    DirtyRect {
        x: (t.x as usize).saturating_sub(4),
        y: (t.y as usize).saturating_sub(4),
        w: (t.w as usize).saturating_add(8),
        h: (t.h as usize).saturating_add(10),
    }
}

fn reticle_dirty_rect(px: u32, py: u32) -> DirtyRect {
    let x = px.saturating_sub(32) as usize;
    let y = py.saturating_sub(32) as usize;
    let w = (HANOIP_WIDTH - x).min(64);
    let h = (HANOIP_HEIGHT - y).min(64);
    DirtyRect { x, y, w, h }
}

fn gesture_drag_distance(ui: &IndosShellState) -> u32 {
    let dx = ui.pointer_x.abs_diff(ui.down_start_x);
    let dy = ui.pointer_y.abs_diff(ui.down_start_y);
    dx.max(dy)
}

pub(super) fn gesture_feedback_visible(ui: &IndosShellState) -> bool {
    ui.pointer_down
        && !matches!(
            ui.active_gesture,
            ActiveGestureKind::None | ActiveGestureKind::SurfaceControl
        )
        && (ui.gesture_committed || gesture_drag_distance(ui) > TAP_DRAG_SLOP_PX)
}

fn gesture_feedback_rect(kind: ActiveGestureKind, py: u32) -> DirtyRect {
    let cy = (py as usize).clamp(160, NAV_BAR_Y.saturating_sub(120));
    match kind {
        ActiveGestureKind::BottomNav | ActiveGestureKind::PanelDismiss => DirtyRect {
            x: 356,
            y: NAV_BAR_Y.saturating_sub(104),
            w: 368,
            h: 92,
        },
        ActiveGestureKind::EdgeBackLeft => DirtyRect {
            x: 0,
            y: cy.saturating_sub(68),
            w: 88,
            h: 136,
        },
        ActiveGestureKind::EdgeBackRight => DirtyRect {
            x: HANOIP_WIDTH.saturating_sub(88),
            y: cy.saturating_sub(68),
            w: 88,
            h: 136,
        },
        ActiveGestureKind::TopShade => DirtyRect {
            x: 356,
            y: 92,
            w: 368,
            h: 56,
        },
        ActiveGestureKind::None | ActiveGestureKind::SurfaceControl => DirtyRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        },
    }
}

fn classify_gesture_on_down(
    ui: &IndosShellState,
    px: u32,
    py: u32,
    cap_tgt: Option<UiTarget>,
) -> ActiveGestureKind {
    if ui.active_modal.is_some() {
        let in_content_y = py > (STATUS_BAR_H as u32) + 8 && py < NAV_BAR_Y as u32;
        if in_content_y && px < EDGE_SWIPE_ZONE_PX {
            return ActiveGestureKind::EdgeBackLeft;
        }
        if in_content_y && px >= (HANOIP_WIDTH as u32).saturating_sub(EDGE_SWIPE_ZONE_PX) {
            return ActiveGestureKind::EdgeBackRight;
        }
        return ActiveGestureKind::None;
    }
    let on_touch_canvas = ui.screen == ShellScreen::TouchTest
        && cap_tgt.map_or(false, |t| t.role == UiRole::CanvasSurface);
    let on_slider_bar = cap_tgt.map_or(false, |t| t.action == UiAction::ApplyBrightnessBar);
    let edge_w = if ui.screen == ShellScreen::TouchTest {
        24u32
    } else {
        EDGE_SWIPE_ZONE_PX
    };
    let in_top_zone = py <= (STATUS_BAR_H as u32) + 8;
    let in_content_y = py > (STATUS_BAR_H as u32) + 8 && py < NAV_BAR_Y as u32;
    let in_left_edge = in_content_y && px < edge_w;
    let in_right_edge = in_content_y && px >= (HANOIP_WIDTH as u32).saturating_sub(edge_w);
    let in_bottom_zone = py >= (NAV_BAR_Y as u32).saturating_sub(24);

    if (on_touch_canvas || on_slider_bar)
        && !in_left_edge
        && !in_right_edge
        && !in_bottom_zone
        && !in_top_zone
    {
        return ActiveGestureKind::SurfaceControl;
    }
    if in_top_zone && !ui.locked && ui.screen != ShellScreen::LockScreen {
        return ActiveGestureKind::TopShade;
    }
    if in_left_edge {
        return ActiveGestureKind::EdgeBackLeft;
    }
    if in_right_edge {
        return ActiveGestureKind::EdgeBackRight;
    }
    if in_bottom_zone {
        return ActiveGestureKind::BottomNav;
    }
    if ui.screen == ShellScreen::LockScreen
        && py >= 1640
        && cap_tgt.is_none_or(|t| t.action == UiAction::UnlockDevice)
    {
        return ActiveGestureKind::BottomNav;
    }
    if ui.screen == ShellScreen::QuickSettings && !ui.shade_expanded && py <= 480 {
        return ActiveGestureKind::TopShade;
    }
    if matches!(
        ui.screen,
        ShellScreen::QuickSettings | ShellScreen::Notifications | ShellScreen::Recents
    ) && py >= 480
        && py < (NAV_BAR_Y as u32).saturating_sub(24)
    {
        return ActiveGestureKind::PanelDismiss;
    }
    ActiveGestureKind::None
}

fn update_bottom_hold_state(
    ui: &mut IndosShellState,
    now_mono_ms: u64,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    if ui.locked
        || ui.screen == ShellScreen::LockScreen
        || ui.active_modal.is_some()
        || !ui.pointer_down
        || ui.active_gesture != ActiveGestureKind::BottomNav
        || ui.gesture_committed
    {
        return;
    }
    let dy_neg = ui.down_start_y.saturating_sub(ui.pointer_y);
    if dy_neg < UX_SWIPE_THRESHOLD_PX {
        ui.gesture_hold_start_ms = None;
        return;
    }
    match ui.gesture_hold_start_ms {
        None => {
            ui.gesture_hold_start_ms = Some(now_mono_ms);
            ui.gesture_hold_anchor_x = ui.pointer_x;
            ui.gesture_hold_anchor_y = ui.pointer_y;
            ui.mark_region_dirty(gesture_feedback_rect(ui.active_gesture, ui.pointer_y));
        }
        Some(t0) => {
            let drift = ui
                .pointer_x
                .abs_diff(ui.gesture_hold_anchor_x)
                .max(ui.pointer_y.abs_diff(ui.gesture_hold_anchor_y));
            if drift > TAP_DRAG_SLOP_PX {
                ui.gesture_hold_start_ms = Some(now_mono_ms);
                ui.gesture_hold_anchor_x = ui.pointer_x;
                ui.gesture_hold_anchor_y = ui.pointer_y;
            } else if now_mono_ms.saturating_sub(t0) >= GESTURE_HOLD_RECENTS_MS {
                ui.captured_target_idx = None;
                execute_ui_action(
                    ui,
                    UiAction::OpenScreen(ShellScreen::Recents),
                    ui.pointer_real_finger,
                    on_reprobe_touch,
                );
                // Preserve committed hold state until pointer Up so releasing does not navigate Home.
                ui.active_gesture = ActiveGestureKind::BottomNav;
                ui.gesture_committed = true;
                ui.status_banner = "Recents overview (release finger)";
                ui.full_dirty = true;
            }
        }
    }
}

/// Evaluates stationary hold gestures (e.g. bottom swipe-and-hold -> Recents) on wall/monotonic ticks.
pub fn tick_active_gesture(
    ui: &mut IndosShellState,
    now_mono_ms: u64,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    ui.last_mono_ms = now_mono_ms;
    // Fast-path skip before checking security hooks so idle 8ms ticks acquire 0 kernel locks.
    if ui.locked
        || ui.screen == ShellScreen::LockScreen
        || ui.active_modal.is_some()
        || !ui.pointer_down
        || ui.active_gesture != ActiveGestureKind::BottomNav
        || ui.gesture_committed
    {
        return;
    }
    if !ui.pointer_k58 && !ui.is_scope_enforced(ConsentScope::TouchInput) {
        return;
    }
    update_bottom_hold_state(ui, now_mono_ms, on_reprobe_touch);
}

pub fn handle_pointer_input(
    ui: &mut IndosShellState,
    raw_x: u32,
    raw_y: u32,
    kind: PointerInputKind,
    is_real_finger: bool,
    is_k58: bool,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    // Enforce TouchInput consent (`HIGH-02`): block capacitive/simulated touch when revoked,
    // while keeping physical K58 accessibility button functional so user is never locked out.
    if !is_k58 && !ui.is_scope_enforced(ConsentScope::TouchInput) {
        ui.pointer_down = false;
        ui.captured_target_idx = None;
        ui.active_stroke_open = false;
        ui.reset_active_gesture();
        ui.status_banner = "Touch blocked (consent revoked - use K58)";
        ui.full_dirty = true;
        return;
    }

    let vp = ui.magnifier_viewport();
    let (px, py) = vp.map_physical_to_logical(raw_x, raw_y);

    let prev_px = ui.pointer_x;
    let prev_py = ui.pointer_y;
    let was_feedback_visible = gesture_feedback_visible(ui);
    let prev_gesture_kind = ui.active_gesture;
    let reticle_visible = (prev_px != px || prev_py != py)
        && (ui.reticle_mode() == ShellReticleMode::Always || ui.pointer_down || is_k58)
        && ui.is_scope_enforced(ConsentScope::DisplayOverlay);
    if reticle_visible {
        ui.mark_region_dirty(reticle_dirty_rect(prev_px, prev_py).union(reticle_dirty_rect(px, py)));
    }

    ui.pointer_x = px;
    ui.pointer_y = py;
    ui.pointer_real_finger = is_real_finger;
    ui.pointer_k58 = is_k58;

    let targets = layout_targets(ui);
    let t_slice = targets.slice();

    match kind {
        PointerInputKind::Down => {
            ui.pointer_down = true;
            ui.down_start_x = px;
            ui.down_start_y = py;
            ui.drag_prev_x = px;
            ui.drag_prev_y = py;
            ui.drag_prev_ms = ui.last_mono_ms;
            ui.drag_vel_x = 0;
            ui.drag_vel_y = 0;
            ui.scroll_vel_y_q8 = 0;
            ui.drag_scrolling = false;
            ui.drag_scroll_start_y = ui.current_scroll_y();
            ui.gesture_down_ms = ui.last_mono_ms;
            ui.gesture_hold_start_ms = None;
            ui.gesture_hold_anchor_x = px;
            ui.gesture_hold_anchor_y = py;
            ui.gesture_committed = false;

            let in_edge_deadband = is_real_finger
                && !is_k58
                && super::types::CURVED_EDGE_DEADBAND_PX > 0
                && (px < super::types::CURVED_EDGE_DEADBAND_PX
                    || px >= (HANOIP_WIDTH as u32).saturating_sub(super::types::CURVED_EDGE_DEADBAND_PX));
            if in_edge_deadband {
                ui.captured_target_idx = None;
                ui.touch_dbg_deadband_rejects = ui.touch_dbg_deadband_rejects.saturating_add(1);
            } else {
                ui.captured_target_idx = hit_test_targets(t_slice, px, py);
            }
            ui.touch_dbg_last_x = px;
            ui.touch_dbg_last_y = py;
            ui.touch_dbg_total = ui.touch_dbg_total.saturating_add(1);
            ui.touch_dbg_last_hit = ui.captured_target_idx.is_some();
            if ui.touch_dbg_last_hit {
                ui.touch_dbg_hits = ui.touch_dbg_hits.saturating_add(1);
            }
            if ui.touch_debug_overlay {
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: 0,
                    w: HANOIP_WIDTH,
                    h: 170,
                });
            }

            let cap_tgt = ui.captured_target_idx.and_then(|i| t_slice.get(i).copied());
            ui.active_gesture = classify_gesture_on_down(ui, px, py, cap_tgt);

            if let Some(idx) = ui.captured_target_idx {
                if let Some(tgt) = t_slice.get(idx).copied() {
                    ui.focus_idx = idx;
                    ui.motion.on_press(
                        (tgt.x as usize, tgt.y as usize, tgt.w as usize, tgt.h as usize),
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                    ui.mark_region_dirty(target_dirty_rect(tgt));
                    if tgt.action == UiAction::ApplyBrightnessBar {
                        ui.active_stroke_open = false;
                        apply_brightness_bar_x(ui, tgt, px);
                    } else if ui.screen == ShellScreen::TouchTest && tgt.role == UiRole::CanvasSurface {
                        ui.active_stroke_open = true;
                        ui.record_trace_point(px, py, is_real_finger, false);
                        ui.mark_region_dirty(target_dirty_rect(tgt));
                    } else {
                        ui.active_stroke_open = false;
                    }
                } else {
                    ui.captured_target_idx = None;
                    ui.active_stroke_open = false;
                }
            } else {
                ui.active_stroke_open = false;
                if ui.screen == ShellScreen::CameraApp && px >= 16 && px <= 1064 && py >= 192 && py <= 1720 {
                    let (cx, cy) = ui.motion.reticle_pos_px(540, 860);
                    ui.motion.on_reticle_touch(
                        px as i32,
                        py as i32,
                        cx,
                        cy,
                        ui.last_mono_ms,
                        (16, 192, 1048, 1532),
                        ui.settings.reduced_motion(),
                    );
                    ui.mark_region_dirty(DirtyRect { x: 16, y: 192, w: 1048, h: 1532 });
                }
            }
            if ui.reticle_mode() == ShellReticleMode::PressOrKey {
                ui.mark_region_dirty(reticle_dirty_rect(px, py));
            }
        }
        PointerInputKind::Move => {
            if !ui.pointer_down {
                return;
            }
            if ui.screen == ShellScreen::TouchTest && ui.active_stroke_open {
                let canvas_tgt = t_slice.iter().find(|t| t.role == UiRole::CanvasSurface).copied();
                if let Some(c) = canvas_tgt {
                    if c.contains(px, py) {
                        let prev_pt = if ui.trace_count > 0 {
                            Some(ui.trace_pts[ui.trace_count - 1])
                        } else {
                            None
                        };
                        ui.record_trace_point(px, py, is_real_finger, true);
                        let (rx0, ry0, rx1, ry1) = if let Some(prev) = prev_pt {
                            (
                                prev.x.min(px).saturating_sub(18) as usize,
                                prev.y.min(py).saturating_sub(18) as usize,
                                prev.x.max(px).saturating_add(18) as usize,
                                prev.y.max(py).saturating_add(18) as usize,
                            )
                        } else {
                            (
                                px.saturating_sub(18) as usize,
                                py.saturating_sub(18) as usize,
                                px.saturating_add(18) as usize,
                                py.saturating_add(18) as usize,
                            )
                        };
                        let cx0 = rx0.max(c.x as usize);
                        let cy0 = ry0.max(c.y as usize);
                        let cx1 = rx1.min((c.x + c.w) as usize);
                        let cy1 = ry1.min((c.y + c.h) as usize);
                        if cx1 > cx0 && cy1 > cy0 {
                            ui.mark_region_dirty(DirtyRect {
                                x: cx0,
                                y: cy0,
                                w: cx1 - cx0,
                                h: cy1 - cy0,
                            });
                        }
                        return;
                    }
                }
            }
            let moved_far = gesture_drag_distance(ui) > TAP_DRAG_SLOP_PX;
            if let Some(cap_idx) = ui.captured_target_idx {
                if let Some(cap_tgt) = t_slice.get(cap_idx).copied() {
                    if cap_tgt.action == UiAction::ApplyBrightnessBar
                        && ui.active_gesture == ActiveGestureKind::SurfaceControl
                    {
                        apply_brightness_bar_x(ui, cap_tgt, px);
                        return;
                    }
                    let bottom_nav_swiping_up = ui.active_gesture == ActiveGestureKind::BottomNav
                        && ui.down_start_y.saturating_sub(py) >= UX_SWIPE_THRESHOLD_PX / 2;
                    let gesture_keeps_cap = matches!(
                        ui.active_gesture,
                        ActiveGestureKind::None | ActiveGestureKind::SurfaceControl
                    ) || (ui.active_gesture == ActiveGestureKind::BottomNav && !bottom_nav_swiping_up);
                    if moved_far && (!cap_tgt.contains_padded(px, py, 16) || !gesture_keeps_cap) {
                        ui.captured_target_idx = None;
                        if matches!(ui.active_gesture, ActiveGestureKind::None) {
                            ui.status_banner = "Cancelled";
                        }
                        ui.mark_region_dirty(target_dirty_rect(cap_tgt));
                    }
                } else {
                    ui.captured_target_idx = None;
                }
            }

            let now_ms = ui.last_mono_ms;
            let dt_ms = now_ms.saturating_sub(ui.drag_prev_ms).max(1) as i64;
            let inst_vx = (((px as i64 - ui.drag_prev_x as i64) * 1000) / dt_ms).clamp(-4000, 4000) as i32;
            let inst_vy = (((py as i64 - ui.drag_prev_y as i64) * 1000) / dt_ms).clamp(-4000, 4000) as i32;
            ui.drag_vel_x = (ui.drag_vel_x * 2 + inst_vx * 3) / 5;
            ui.drag_vel_y = (ui.drag_vel_y * 2 + inst_vy * 3) / 5;
            ui.drag_prev_x = px;
            ui.drag_prev_y = py;
            ui.drag_prev_ms = now_ms;

            if matches!(
                ui.active_gesture,
                ActiveGestureKind::TopShade
                    | ActiveGestureKind::PanelDismiss
                    | ActiveGestureKind::EdgeBackLeft
                    | ActiveGestureKind::EdgeBackRight
                    | ActiveGestureKind::BottomNav
            ) && moved_far
            {
                let off_x = match ui.active_gesture {
                    ActiveGestureKind::EdgeBackLeft => ((px as i32) - (ui.down_start_x as i32)).clamp(0, 260),
                    ActiveGestureKind::EdgeBackRight => ((px as i32) - (ui.down_start_x as i32)).clamp(-260, 0),
                    _ => 0,
                };
                let off_y = match ui.active_gesture {
                    ActiveGestureKind::TopShade => ((py as i32) - (ui.down_start_y as i32)).clamp(0, 280),
                    ActiveGestureKind::PanelDismiss | ActiveGestureKind::BottomNav => {
                        ((py as i32) - (ui.down_start_y as i32)).clamp(-280, 120)
                    }
                    _ => 0,
                };
                ui.motion
                    .set_drag_follow(off_x, off_y, ui.drag_vel_x, ui.drag_vel_y, now_ms);
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: MAIN_CANVAS_Y,
                    w: HANOIP_WIDTH,
                    h: NAV_BAR_Y - MAIN_CANVAS_Y,
                });
            } else if ui.max_scroll_y() > 0
                && ui.active_gesture == ActiveGestureKind::None
                && moved_far
                && py.abs_diff(ui.down_start_y) >= px.abs_diff(ui.down_start_x)
            {
                let raw_dy = ui.down_start_y as i32 - py as i32;
                let slop = TAP_DRAG_SLOP_PX as i32;
                let eff_dy = if raw_dy > slop {
                    raw_dy - slop
                } else if raw_dy < -slop {
                    raw_dy + slop
                } else {
                    0
                };
                let prev_scroll = ui.current_scroll_y();
                ui.set_current_scroll_y(ui.drag_scroll_start_y + eff_dy);
                let next_scroll = ui.current_scroll_y();
                ui.drag_scrolling = true;
                ui.captured_target_idx = None;
                ui.motion.on_press_release(now_ms, ui.settings.reduced_motion());
                let _ = next_scroll != prev_scroll;
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: MAIN_CANVAS_Y,
                    w: HANOIP_WIDTH,
                    h: NAV_BAR_Y - MAIN_CANVAS_Y,
                });
            }

            update_bottom_hold_state(ui, now_ms, on_reprobe_touch);

            let now_feedback_visible = gesture_feedback_visible(ui);
            if was_feedback_visible || now_feedback_visible {
                let r_prev = gesture_feedback_rect(prev_gesture_kind, prev_py);
                let r_cur = gesture_feedback_rect(ui.active_gesture, py);
                ui.mark_region_dirty(r_prev.union(r_cur));
            }
        }
        PointerInputKind::Cancel => {
            if let Some(cap_tgt) = ui.captured_target_idx.and_then(|i| t_slice.get(i).copied()) {
                ui.mark_region_dirty(target_dirty_rect(cap_tgt));
            }
            if was_feedback_visible {
                ui.mark_region_dirty(gesture_feedback_rect(prev_gesture_kind, prev_py));
            }
            ui.pointer_down = false;
            ui.captured_target_idx = None;
            ui.active_stroke_open = false;
            ui.scroll_vel_y_q8 = 0;
            ui.drag_scrolling = false;
            ui.motion.on_press_release(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.motion.release_drag_follow(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.reset_active_gesture();
            ui.status_banner = "Touch cancelled";
            ui.mark_region_dirty(reticle_dirty_rect(px, py));
        }
        PointerInputKind::Up => {
            let was_down = ui.pointer_down;
            let was_scrolling = ui.drag_scrolling;
            let gesture_kind = ui.active_gesture;
            let was_committed = ui.gesture_committed;
            let cap_opt = ui.captured_target_idx;

            if was_feedback_visible {
                ui.mark_region_dirty(gesture_feedback_rect(prev_gesture_kind, prev_py));
            }
            ui.pointer_down = false;
            ui.drag_scrolling = false;
            ui.captured_target_idx = None;
            ui.motion.on_press_release(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.motion.release_drag_follow(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.reset_active_gesture();

            if let Some(cap_tgt) = cap_opt.and_then(|i| t_slice.get(i).copied()) {
                ui.mark_region_dirty(target_dirty_rect(cap_tgt));
            }
            ui.mark_region_dirty(reticle_dirty_rect(px, py));

            if ui.screen == ShellScreen::TouchTest && ui.active_stroke_open {
                ui.active_stroke_open = false;
                let canvas_tgt = t_slice.iter().find(|t| t.role == UiRole::CanvasSurface).copied();
                if let Some(c) = canvas_tgt {
                    if c.contains(px, py) {
                        ui.record_trace_point(px, py, is_real_finger, true);
                        ui.status_banner = "Stroke captured";
                        let pill = DirtyRect {
                            x: crate::ui::tokens::SCREEN_MARGIN_X,
                            y: 248,
                            w: crate::ui::tokens::CONTENT_W,
                            h: 70,
                        };
                        ui.mark_region_dirty(target_dirty_rect(c).union(pill));
                        return;
                    }
                }
            }
            ui.active_stroke_open = false;

            if !was_down || was_committed {
                return;
            }

            let dx_pos = px.saturating_sub(ui.down_start_x);
            let dx_neg = ui.down_start_x.saturating_sub(px);
            let dy_pos = py.saturating_sub(ui.down_start_y);
            let dy_neg = ui.down_start_y.saturating_sub(py);
            let dx_abs = px.abs_diff(ui.down_start_x);
            let dy_abs = py.abs_diff(ui.down_start_y);

            match gesture_kind {
                ActiveGestureKind::TopShade => {
                    if dy_pos >= UX_SWIPE_THRESHOLD_PX && dy_pos >= dx_abs {
                        if ui.screen == ShellScreen::QuickSettings {
                            if !ui.shade_expanded {
                                execute_ui_action(
                                    ui,
                                    UiAction::SetShadeExpanded(true),
                                    is_real_finger,
                                    on_reprobe_touch,
                                );
                            } else if ui.notifications.active_tab != ShadeViewTab::QuickControls {
                                execute_ui_action(
                                    ui,
                                    UiAction::SetShadeTab(ShadeViewTab::QuickControls),
                                    is_real_finger,
                                    on_reprobe_touch,
                                );
                            }
                        } else {
                            execute_ui_action(
                                ui,
                                UiAction::OpenScreen(ShellScreen::QuickSettings),
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        }
                        return;
                    }
                }
                ActiveGestureKind::EdgeBackLeft => {
                    if dx_pos >= UX_SWIPE_THRESHOLD_PX && dy_abs < 180 {
                        execute_ui_action(ui, UiAction::NavBack, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::EdgeBackRight => {
                    if dx_neg >= UX_SWIPE_THRESHOLD_PX && dy_abs < 180 {
                        execute_ui_action(ui, UiAction::NavBack, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::BottomNav => {
                    if dy_neg >= UX_SWIPE_THRESHOLD_PX && dy_neg >= dx_abs {
                        let act = if ui.screen == ShellScreen::LockScreen {
                            UiAction::UnlockDevice
                        } else {
                            UiAction::NavHome
                        };
                        execute_ui_action(ui, act, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::PanelDismiss => {
                    if dy_neg >= PANEL_DISMISS_THRESHOLD_PX && dy_neg >= dx_abs {
                        if ui.screen == ShellScreen::QuickSettings && ui.shade_expanded {
                            execute_ui_action(
                                ui,
                                UiAction::SetShadeExpanded(false),
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        } else {
                            execute_ui_action(
                                ui,
                                UiAction::NavBack,
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        }
                        return;
                    }
                    if ui.screen == ShellScreen::QuickSettings
                        && !ui.shade_expanded
                        && dy_pos >= UX_SWIPE_THRESHOLD_PX
                        && dy_pos >= dx_abs
                    {
                        execute_ui_action(
                            ui,
                            UiAction::SetShadeExpanded(true),
                            is_real_finger,
                            on_reprobe_touch,
                        );
                        return;
                    }
                }
                ActiveGestureKind::SurfaceControl => {
                    if let Some(tgt) = cap_opt.and_then(|i| t_slice.get(i).copied()) {
                        if tgt.action == UiAction::ApplyBrightnessBar {
                            apply_brightness_bar_x(ui, tgt, px);
                        } else if tgt.role != UiRole::CanvasSurface && tgt.contains(px, py) {
                            execute_ui_action(ui, tgt.action, is_real_finger, on_reprobe_touch);
                        }
                    }
                    return;
                }
                ActiveGestureKind::None => {}
            }

            if was_scrolling {
                let stale = ui.last_mono_ms.saturating_sub(ui.drag_prev_ms) > 64;
                if !stale && !ui.settings.reduced_motion() && ui.drag_vel_y.abs() >= 180 {
                    ui.scroll_vel_y_q8 = ((-ui.drag_vel_y * 256) / 1000).clamp(-1536, 1536);
                    ui.scroll_last_tick_ms = ui.last_mono_ms;
                }
                return;
            }

            let moved_far = gesture_drag_distance(ui) > TAP_DRAG_SLOP_PX;
            if let Some(tgt) = cap_opt.and_then(|i| t_slice.get(i).copied()) {
                if tgt.contains(px, py) || (!moved_far && tgt.contains_padded(px, py, 20)) {
                    execute_ui_action(ui, tgt.action, is_real_finger, on_reprobe_touch);
                } else {
                    ui.status_banner = "Released outside";
                }
            }
        }
    }
}

pub fn handle_k58_step(ui: &mut IndosShellState) {
    let targets = layout_targets(ui);
    let t_slice = targets.slice();
    if t_slice.is_empty() {
        return;
    }
    let old_tgt = t_slice[ui.focus_idx % t_slice.len()];
    ui.focus_idx = (ui.focus_idx + 1) % t_slice.len();
    let new_tgt = t_slice[ui.focus_idx];
    let (cx, cy) = new_tgt.center();
    ui.pointer_x = cx;
    ui.pointer_y = cy;
    ui.pointer_k58 = true;
    ui.status_banner = new_tgt.label;
    let tree = build_semantic_tree(ui, t_slice);
    ui.a11y_scanner.step_count = ui.a11y_scanner.step_count.saturating_add(1);
    ui.a11y_scanner.update_announcement(&tree, ui.focus_idx);
    if ui.settings.magnifier_percent() > 100 {
        ui.full_dirty = true;
    } else {
        ui.mark_region_dirty(target_dirty_rect(old_tgt).union(target_dirty_rect(new_tgt)));
        ui.mark_region_dirty(reticle_dirty_rect(cx, cy));
    }
}

pub fn handle_k58_activate(ui: &mut IndosShellState, on_reprobe_touch: &mut dyn FnMut()) {
    let targets = layout_targets(ui);
    let t_slice = targets.slice();
    if t_slice.is_empty() {
        return;
    }
    let tgt = t_slice[ui.focus_idx % t_slice.len()];
    ui.pointer_k58 = true;
    ui.a11y_scanner.activation_count = ui.a11y_scanner.activation_count.saturating_add(1);
    execute_ui_action(ui, tgt.action, false, on_reprobe_touch);
}

pub fn evaluate_shell_refresh(
    ui: &mut IndosShellState,
    first_frame: bool,
    timer_changed: bool,
    second_changed: bool,
    diag_changed: bool,
) -> ShellRefreshKind {
    let active_music_viz = ui.music.is_playing
        && matches!(ui.screen, ShellScreen::MusicApp | ShellScreen::Home | ShellScreen::LockScreen);
    let target_hz = ui.settings.refresh_rate().effective_hz(120) as u32;
    let scroll_interval_ms = if target_hz >= 90 { 8 } else { 16 };
    if ui.tick_scroll_physics(ui.last_mono_ms, scroll_interval_ms) {
        ui.mark_region_dirty(DirtyRect {
            x: 0,
            y: crate::ui::tokens::MAIN_CANVAS_Y,
            w: HANOIP_WIDTH,
            h: crate::ui::tokens::NAV_BAR_Y - crate::ui::tokens::MAIN_CANVAS_Y,
        });
    }
    let (motion_any, motion_full, motion_dirty) = ui.motion.step_with_dirty_at_hz(
        ui.last_mono_ms,
        ui.settings.reduced_motion(),
        active_music_viz,
        target_hz,
    );
    if motion_full {
        ui.full_dirty = true;
    } else if motion_any {
        if let Some((mx, my, mw, mh)) = motion_dirty {
            ui.mark_region_dirty(DirtyRect { x: mx, y: my, w: mw, h: mh });
        }
    }
    let diag_live = ui.screen == ShellScreen::HardwareDiagnostics && second_changed && diag_changed;
    let clock_live = ui.screen == ShellScreen::ClockApp
        && (second_changed || ui.clock_app.stopwatch.running || ui.clock_app.timer.running);
    if clock_live {
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: 0,
            w: CONTENT_W,
            h: 788,
        });
    }
    let (tc_sc, tc_ox, tc_oy, tc_a) = ui.motion.container_transform();
    let tc_active = tc_sc != 1000 || tc_ox != 0 || tc_oy != 0 || tc_a < 995;
    if first_frame
        || ui.full_dirty
        || timer_changed
        || diag_live
        || (ui.settings.magnifier_percent() > 100 && ui.dirty_rect.is_some())
    {
        ui.full_dirty = false;
        ui.transition_frames = 0;
        ui.dirty_rect = None;
        return ShellRefreshKind::FullFrame;
    }
    if tc_active && ui.dirty_rect.is_some() {
        ui.mark_region_dirty(DirtyRect {
            x: 0,
            y: MAIN_CANVAS_Y,
            w: HANOIP_WIDTH,
            h: NAV_BAR_Y - MAIN_CANVAS_Y,
        });
    }
    if ui.transition_frames > 0 {
        ui.transition_frames = 0;
    }
    if second_changed && !clock_live {
        if ui.screen == ShellScreen::Home {
            // Update Home Hero Clock & Calendar Plaque band cleanly every second
            ui.mark_region_dirty(DirtyRect {
                x: SCREEN_MARGIN_X,
                y: 96,
                w: CONTENT_W,
                h: 256,
            });
        } else if ui.screen == ShellScreen::LockScreen {
            if ui.active_modal.is_some() {
                ui.mark_region_dirty(DirtyRect::STATUS_BAR);
            } else {
                ui.mark_region_dirty(DirtyRect {
                    x: SCREEN_MARGIN_X,
                    y: 0,
                    w: CONTENT_W,
                    h: 640,
                });
            }
        } else {
            ui.mark_region_dirty(DirtyRect::STATUS_BAR);
        }
    }
    if let Some(r) = ui.dirty_rect.take() {
        ShellRefreshKind::Region(r)
    } else {
        ShellRefreshKind::None
    }
}


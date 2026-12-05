//! Ind OS UX-01 System Shell — Consumer OS Composition & Visual Language
//!
//! Preserves exact interaction model (pointer capture, drag cancel, LIFO nav stack, K58 focus,
//! directional edge/bar swipes, dirty-rect partial redraws, and hardware truthfulness) while
//! composing cohesive shell submodules cleanly with zero heap allocation or `unsafe`.

use crate::ui::a11y::{build_semantic_tree, SemanticTree};
use crate::ui::components::{
    draw_confirm_modal, draw_navigation_bar, draw_pill_badge, draw_pointer_reticle,
    draw_rounded_ring, draw_status_bar, draw_string_centered_aa, fill_rounded_rect, ButtonRole,
    PixelSurface,
};
use crate::ui::font::{draw_icon, IconKind};
use crate::ui::settings_store::ConsentScope;
pub use crate::ui::settings_store::ShellReticleMode;
use crate::ui::tokens::{
    ThemePalette, HANOIP_HEIGHT, HANOIP_WIDTH, MAIN_CANVAS_Y, NAV_BAR_H, NAV_BAR_Y, RADIUS_M,
    SCREEN_MARGIN_X,
};

mod actions;
mod input;
mod layout;
mod render_apps;
mod render_home;
mod render_settings;
mod render_system;
mod state;
mod types;
mod widgets;

pub use actions::execute_ui_action;
pub use input::{
    evaluate_shell_refresh, handle_k58_activate, handle_k58_step, handle_pointer_input,
    tick_active_gesture,
};
pub use layout::{hit_test_targets, layout_targets, screen_layout_targets};
pub use state::*;
pub use types::*;

use input::gesture_feedback_visible;
use render_apps::{
    render_calculator_app, render_calendar_app, render_clock_app, render_contacts_app,
};
use render_home::{
    render_app_launcher, render_home_screen, render_notes_app, render_notifications_screen,
    render_quick_settings, render_recents, render_why_explorer,
};
use render_settings::render_settings;
use render_system::{
    render_about, render_diagnostics, render_display_test, render_lock_screen,
    render_power_options, render_touch_test,
};
use widgets::{find_target_by_action, find_target_by_action_and_label};

impl IndosShellState {
    pub fn semantic_tree(&self) -> SemanticTree {
        let targets = layout_targets(self);
        build_semantic_tree(self, targets.slice())
    }
}

fn render_gesture_feedback<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    if !gesture_feedback_visible(ui) {
        return;
    }
    let cy = (ui.pointer_y as usize).clamp(160, NAV_BAR_Y.saturating_sub(120));
    match ui.active_gesture {
        ActiveGestureKind::BottomNav => {
            let y_top = NAV_BAR_Y.saturating_sub(92);
            let lbl = if ui.gesture_committed {
                "Recents ready"
            } else if ui.gesture_hold_start_ms.is_some() {
                "Hold -> Recents"
            } else {
                "Swipe up -> Home"
            };
            fill_rounded_rect(surf, 372, y_top, 336, 56, 28, pal.accent);
            draw_string_centered_aa(surf, 384, y_top + 10, 312, 36, lbl, pal.on_accent, pal.accent, 2);
            fill_rounded_rect(surf, 460, NAV_BAR_Y.saturating_sub(26), 160, 8, 4, pal.accent);
        }
        ActiveGestureKind::PanelDismiss => {
            let y_top = NAV_BAR_Y.saturating_sub(92);
            let lbl = if ui.screen == ShellScreen::QuickSettings && ui.shade_expanded {
                "Swipe up -> Collapse"
            } else {
                "Swipe up -> Dismiss"
            };
            fill_rounded_rect(surf, 372, y_top, 336, 56, 28, pal.surface_alt);
            draw_rounded_ring(surf, 372, y_top, 336, 56, 28, 3, pal.accent);
            draw_string_centered_aa(surf, 384, y_top + 10, 312, 36, lbl, pal.accent, pal.surface_alt, 2);
        }
        ActiveGestureKind::EdgeBackLeft => {
            let y0 = cy.saturating_sub(56);
            fill_rounded_rect(surf, 0, y0, 68, 112, 28, pal.accent);
            draw_icon(surf, 16, cy.saturating_sub(17), 34, IconKind::BackChevron, pal.on_accent);
        }
        ActiveGestureKind::EdgeBackRight => {
            let y0 = cy.saturating_sub(56);
            fill_rounded_rect(surf, HANOIP_WIDTH.saturating_sub(68), y0, 68, 112, 28, pal.accent);
            draw_icon(
                surf,
                HANOIP_WIDTH.saturating_sub(52),
                cy.saturating_sub(17),
                34,
                IconKind::BackChevron,
                pal.on_accent,
            );
        }
        ActiveGestureKind::TopShade => {
            let lbl = if ui.screen == ShellScreen::QuickSettings {
                "Pull -> Expand Controls"
            } else {
                "Pull -> Quick Controls"
            };
            fill_rounded_rect(surf, 372, 98, 336, 44, 22, pal.accent);
            draw_string_centered_aa(surf, 384, 104, 312, 32, lbl, pal.on_accent, pal.accent, 2);
        }
        ActiveGestureKind::None | ActiveGestureKind::SurfaceControl => {}
    }
}

/// Renders active Ind OS Shell screen via pure `PixelSurface` (`zero unsafe`).
pub fn render_shell_frame<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    surf.fill_rect(0, 0, HANOIP_WIDTH, HANOIP_HEIGHT, pal.base0);

    render_status_only(surf, ui, snap);
    let targets = layout_targets(ui);
    let t_slice = targets.slice();

    match ui.screen {
        ShellScreen::Home => render_home_screen(surf, ui, snap, t_slice, &pal),
        ShellScreen::AppLauncher => render_app_launcher(surf, ui, t_slice, &pal),
        ShellScreen::QuickSettings => render_quick_settings(surf, ui, snap, t_slice, &pal),
        ShellScreen::Notifications => render_notifications_screen(surf, ui, t_slice, &pal),
        ShellScreen::Settings => render_settings(surf, ui, snap, t_slice, &pal),
        ShellScreen::Recents => render_recents(surf, ui, t_slice, &pal),
        ShellScreen::NotesApp => render_notes_app(surf, ui, t_slice, &pal),
        ShellScreen::WhyExplorer => render_why_explorer(surf, ui, t_slice, &pal),
        ShellScreen::AboutDevice => render_about(surf, ui, snap, t_slice, &pal),
        ShellScreen::HardwareDiagnostics => render_diagnostics(surf, ui, snap, t_slice, &pal),
        ShellScreen::DisplayTest => render_display_test(surf, ui, t_slice, &pal),
        ShellScreen::TouchTest => render_touch_test(surf, ui, t_slice, &pal),
        ShellScreen::ClockApp => render_clock_app(surf, ui, snap, t_slice, &pal),
        ShellScreen::CalculatorApp => render_calculator_app(surf, ui, t_slice, &pal),
        ShellScreen::CalendarApp => render_calendar_app(surf, ui, t_slice, &pal),
        ShellScreen::ContactsApp => render_contacts_app(surf, ui, t_slice, &pal),
        ShellScreen::LockScreen => render_lock_screen(surf, ui, snap, t_slice, &pal),
        ShellScreen::PowerOptions => render_power_options(surf, ui, t_slice, &pal),
    }

    if ui.screen == ShellScreen::LockScreen {
        surf.fill_rect(0, NAV_BAR_Y, HANOIP_WIDTH, NAV_BAR_H, pal.nav_bar_bg);
        fill_rounded_rect(surf, 390, NAV_BAR_Y + 26, 300, 10, 5, pal.text0);
        draw_icon(surf, SCREEN_MARGIN_X + 32, NAV_BAR_Y + 54, 28, IconKind::Lock, pal.text1);
        draw_string_centered_aa(
            surf,
            140,
            NAV_BAR_Y + 56,
            800,
            44,
            "Swipe up or tap Unlock",
            pal.text1,
            pal.nav_bar_bg,
            2,
        );
    } else {
        let captured_nav = match ui.captured_target_idx.and_then(|i| t_slice.get(i)).map(|t| t.action) {
            Some(UiAction::NavBack) => Some(0),
            Some(UiAction::NavHome) => Some(1),
            Some(UiAction::ToggleLauncher) => Some(2),
            _ => None,
        };
        draw_navigation_bar(
            surf,
            ui.nav_depth > 0 || ui.screen != ShellScreen::Home,
            ui.screen == ShellScreen::Home,
            ui.screen == ShellScreen::AppLauncher,
            captured_nav,
            &pal,
        );
    }

    render_gesture_feedback(surf, ui, &pal);

    if let Some(modal) = ui.active_modal {
        let (line1, line2) = modal.body_lines();
        let role = if modal.is_destructive() {
            ButtonRole::Destructive
        } else {
            ButtonRole::Primary
        };
        let cap = ui.captured_target_idx;
        let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
        let cancel_idx = find_target_by_action_and_label(t_slice, UiAction::DismissConfirmModal, "Cancel").map(|(i, _)| i);
        let confirm_idx = find_target_by_action(t_slice, UiAction::ConfirmModalAccept).map(|(i, _)| i);
        let scrim_focused = k_focus.map_or(false, |fi| {
            t_slice.get(fi).map_or(false, |t| t.action == UiAction::DismissConfirmModal)
                && cancel_idx != Some(fi)
        });
        draw_confirm_modal(
            surf,
            modal.badge(),
            modal.title(),
            line1,
            line2,
            "Cancel",
            modal.confirm_label(),
            role,
            cancel_idx.is_some() && cap == cancel_idx,
            cancel_idx.is_some() && k_focus == cancel_idx,
            confirm_idx.is_some() && cap == confirm_idx,
            confirm_idx.is_some() && k_focus == confirm_idx,
            scrim_focused,
            ui.text_scale().body_scale(),
            &pal,
        );
    }

    if targets.has_overflow() {
        draw_pill_badge(
            surf,
            SCREEN_MARGIN_X,
            MAIN_CANVAS_Y + 8,
            34,
            "TARGET CAP OVERFLOW",
            pal.alert,
            pal.on_accent,
            2,
        );
    }

    if ui.active_modal.is_none() && ui.pointer_k58 && !t_slice.is_empty() {
        let f = t_slice[ui.focus_idx % t_slice.len()];
        draw_rounded_ring(surf, f.x as usize, f.y as usize, f.w as usize, f.h as usize, RADIUS_M, 3, pal.border_focus);
    }

    if ui.is_scope_enforced(ConsentScope::DisplayOverlay)
        && (ui.reticle_mode() == ShellReticleMode::Always || ui.pointer_down || ui.pointer_k58)
    {
        draw_pointer_reticle(
            surf,
            ui.pointer_x as usize,
            ui.pointer_y as usize,
            ui.pointer_down,
            ui.pointer_real_finger,
            &pal,
        );
    }
}

pub fn render_status_only<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    draw_status_bar(
        surf,
        wall_epoch,
        wall_src.is_valid_wall_clock(),
        ui.settings.timezone(),
        ui.settings.clock_24h(),
        snap.touch_ap_ready,
        ui.screen == ShellScreen::Home,
        ui.theme().short_label(),
        ui.notifications.unread_visible_count(),
        ui.notifications.dnd_enabled,
        ui.notifications.ais_mode,
        &pal,
    );
}

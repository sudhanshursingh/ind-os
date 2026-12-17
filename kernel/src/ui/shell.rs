//! Ind OS UX-01 System Shell — Consumer OS Composition & Visual Language
//!
//! Preserves exact interaction model (pointer capture, drag cancel, LIFO nav stack, K58 focus,
//! directional edge/bar swipes, dirty-rect partial redraws, and hardware truthfulness) while
//! composing cohesive shell submodules cleanly with zero heap allocation or `unsafe`.

use crate::ui::a11y::{build_semantic_tree, SemanticTree};
use crate::ui::components::{
    draw_confirm_modal, draw_navigation_bar, draw_pill_badge, draw_pointer_reticle,
    draw_rounded_ring, draw_status_bar, draw_string_aa, draw_string_centered_aa,
    fill_rounded_rect, format_u64_buf, mix_rgb, ButtonRole, PixelSurface, StatusBarData,
};
use crate::ui::font::{draw_icon, IconKind};
use crate::ui::settings_store::ConsentScope;
pub use crate::ui::settings_store::ShellReticleMode;
use crate::ui::tokens::{
    ThemePalette, HANOIP_HEIGHT, HANOIP_WIDTH, MAIN_CANVAS_Y, NAV_BAR_H, NAV_BAR_Y, RADIUS_M,
    SCREEN_MARGIN_X, STATUS_BAR_H,
};

mod actions;
mod actions_apps;
mod actions_comms;
mod actions_connectivity;
mod actions_guards;
mod actions_media;
mod actions_system;
mod input;
mod layout;
mod render_apps;
mod render_apps_media;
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
pub use layout::{
    hit_test_targets, layout_targets, layout_targets_unscrolled, screen_layout_targets,
};
pub use state::*;
pub use types::*;

use input::gesture_feedback_visible;
use render_apps::{render_calculator_app, render_clock_app, render_screenshots};
use render_apps_media::{
    render_camera_app, render_messages_app, render_music_app, render_phone_app, render_store_app,
};
mod render_calendar_contacts;
use render_calendar_contacts::{render_calendar_app, render_contacts_app};
use render_home::{render_notes_app, render_recents, render_why_explorer};
mod layout_apps;
mod layout_apps_media;
mod layout_comms;
mod layout_core;
mod layout_settings;
mod layout_system;
mod render_companion;
mod render_diagnostics;
mod render_home_living;
use render_companion::render_companion_screen;
use render_diagnostics::render_diagnostics;
use render_home_living::{
    render_app_launcher, render_home_screen, render_notifications_screen, render_quick_settings,
};
use render_settings::render_settings;
use render_system::{
    render_about, render_display_test, render_lock_screen, render_power_options, render_touch_test,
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

struct TransitionSurface<'a, S: PixelSurface + ?Sized> {
    inner: &'a mut S,
    scale_permille: u32,
    off_x: i32,
    off_y: i32,
    alpha_permille: u32,
    bg: u32,
    is_identity: bool,
    is_translation: bool,
}

impl<'a, S: PixelSurface + ?Sized> TransitionSurface<'a, S> {
    fn new(inner: &'a mut S, ui: &IndosShellState, bg: u32) -> Self {
        let (mut scale_permille, mut off_x, mut off_y, alpha_permille) = ui.motion.container_transform();
        if ui.screen == ShellScreen::TouchTest {
            scale_permille = 1000;
            off_x = 0;
            off_y = 0;
        }
        let active_scroll = ui.current_scroll_y();
        if active_scroll != 0 {
            off_y = off_y.saturating_sub(active_scroll);
        }
        let is_translation = scale_permille == 1000 && alpha_permille >= 995;
        let is_identity = is_translation && off_x == 0 && off_y == 0;
        Self {
            inner,
            scale_permille,
            off_x,
            off_y,
            alpha_permille,
            bg,
            is_identity,
            is_translation,
        }
    }

    #[inline]
    fn map_rect(&self, x: usize, y: usize, w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
        let sc = self.scale_permille as i32;
        let cy = ((MAIN_CANVAS_Y + NAV_BAR_Y) / 2) as i32;
        let x0 = (HANOIP_WIDTH as i32 / 2) + (((x as i32 - (HANOIP_WIDTH as i32 / 2)) * sc) / 1000) + self.off_x;
        let y0 = cy + (((y as i32 - cy) * sc) / 1000) + self.off_y;
        let mw = (((w as i32) * sc) / 1000).max(if w > 0 { 1 } else { 0 });
        let mh = (((h as i32) * sc) / 1000).max(if h > 0 { 1 } else { 0 });
        let cx0 = x0.clamp(0, HANOIP_WIDTH as i32);
        let cy0 = y0.clamp(MAIN_CANVAS_Y as i32, NAV_BAR_Y as i32);
        let cx1 = (x0 + mw).clamp(0, HANOIP_WIDTH as i32);
        let cy1 = (y0 + mh).clamp(MAIN_CANVAS_Y as i32, NAV_BAR_Y as i32);
        if cx0 >= cx1 || cy0 >= cy1 {
            None
        } else {
            Some((cx0 as usize, cy0 as usize, (cx1 - cx0) as usize, (cy1 - cy0) as usize))
        }
    }

    #[inline]
    fn blend(&self, c: u32) -> u32 {
        if self.alpha_permille >= 995 {
            c
        } else {
            mix_rgb(c, self.bg, (self.alpha_permille * 255) / 1000)
        }
    }
}

impl<'a, S: PixelSurface + ?Sized> PixelSurface for TransitionSurface<'a, S> {
    fn width(&self) -> usize {
        self.inner.width()
    }

    fn height(&self) -> usize {
        self.inner.height()
    }

    fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        if self.is_identity {
            let x0 = x.min(HANOIP_WIDTH);
            let y0 = y.max(MAIN_CANVAS_Y).min(NAV_BAR_Y);
            let x1 = x.saturating_add(w).min(HANOIP_WIDTH);
            let y1 = y.saturating_add(h).min(NAV_BAR_Y);
            if x0 < x1 && y0 < y1 {
                self.inner.fill_rect(x0, y0, x1 - x0, y1 - y0, color);
            }
            return;
        }
        if self.is_translation {
            let x0 = x as i32 + self.off_x;
            let y0 = y as i32 + self.off_y;
            let cx0 = x0.clamp(0, HANOIP_WIDTH as i32);
            let cy0 = y0.clamp(MAIN_CANVAS_Y as i32, NAV_BAR_Y as i32);
            let cx1 = x0.saturating_add(w as i32).clamp(0, HANOIP_WIDTH as i32);
            let cy1 = y0.saturating_add(h as i32).clamp(MAIN_CANVAS_Y as i32, NAV_BAR_Y as i32);
            if cx0 < cx1 && cy0 < cy1 {
                self.inner.fill_rect(
                    cx0 as usize,
                    cy0 as usize,
                    (cx1 - cx0) as usize,
                    (cy1 - cy0) as usize,
                    color,
                );
            }
            return;
        }
        if let Some((mx, my, mw, mh)) = self.map_rect(x, y, w, h) {
            self.inner.fill_rect(mx, my, mw, mh, self.blend(color));
        }
    }

    fn draw_char(&mut self, x: usize, y: usize, c: u8, color: u32, scale: usize) {
        if self.is_identity {
            if x < HANOIP_WIDTH && y >= MAIN_CANVAS_Y && y.saturating_add(16 * scale) <= NAV_BAR_Y {
                self.inner.draw_char(x, y, c, color, scale);
            }
            return;
        }
        if self.is_translation {
            let mx = x as i32 + self.off_x;
            let my = y as i32 + self.off_y;
            if mx >= 0 && my >= MAIN_CANVAS_Y as i32 && (my as usize) + 16 * scale <= NAV_BAR_Y {
                self.inner.draw_char(mx as usize, my as usize, c, color, scale);
            }
            return;
        }
        let sc = self.scale_permille as i32;
        let cy = ((MAIN_CANVAS_Y + NAV_BAR_Y) / 2) as i32;
        let mx = (HANOIP_WIDTH as i32 / 2) + (((x as i32 - (HANOIP_WIDTH as i32 / 2)) * sc) / 1000) + self.off_x;
        let my = cy + (((y as i32 - cy) * sc) / 1000) + self.off_y;
        if mx >= 0 && my >= MAIN_CANVAS_Y as i32 && (my as usize) + 16 * scale <= NAV_BAR_Y {
            self.inner.draw_char(mx as usize, my as usize, c, self.blend(color), scale);
        }
    }

    fn blit_row(&mut self, x: usize, y: usize, row: &[u32]) {
        if self.is_identity {
            if !row.is_empty() && y >= MAIN_CANVAS_Y && y < NAV_BAR_Y && x < HANOIP_WIDTH {
                let len = row.len().min(HANOIP_WIDTH - x);
                if len > 0 {
                    self.inner.blit_row(x, y, &row[..len]);
                }
            }
            return;
        }
        if row.is_empty() {
            return;
        }
        if self.is_translation {
            let my = y as i32 + self.off_y;
            if my < MAIN_CANVAS_Y as i32 || my >= NAV_BAR_Y as i32 {
                return;
            }
            let mx = x as i32 + self.off_x;
            let x_end = mx.saturating_add(row.len() as i32);
            if x_end <= 0 || mx >= HANOIP_WIDTH as i32 {
                return;
            }
            let start = if mx < 0 { (-mx) as usize } else { 0 };
            let dx = mx.max(0) as usize;
            let avail = HANOIP_WIDTH.saturating_sub(dx);
            let len = row.len().saturating_sub(start).min(avail);
            if len > 0 {
                self.inner.blit_row(dx, my as usize, &row[start..start + len]);
            }
            return;
        }
        let sc = self.scale_permille as i32;
        let cy = ((MAIN_CANVAS_Y + NAV_BAR_Y) / 2) as i32;
        let mx = (HANOIP_WIDTH as i32 / 2) + (((x as i32 - (HANOIP_WIDTH as i32 / 2)) * sc) / 1000) + self.off_x;
        let my = cy + (((y as i32 - cy) * sc) / 1000) + self.off_y;
        if my < MAIN_CANVAS_Y as i32 || my >= NAV_BAR_Y as i32 || mx >= HANOIP_WIDTH as i32 {
            return;
        }
        let mut out = [0u32; HANOIP_WIDTH];
        let mut min_x = HANOIP_WIDTH;
        let mut max_x = 0usize;
        let mut i = 0usize;
        while i < row.len() {
            let col = row[i];
            let st = i;
            i += 1;
            while i < row.len() && row[i] == col {
                i += 1;
            }
            let rx = mx + ((st as i32 * sc) / 1000);
            let rw = (((i - st) as i32 * sc) / 1000).max(1);
            let cx0 = rx.clamp(0, HANOIP_WIDTH as i32) as usize;
            let cx1 = (rx + rw).clamp(0, HANOIP_WIDTH as i32) as usize;
            if cx0 < cx1 {
                out[cx0..cx1].fill(self.blend(col));
                min_x = min_x.min(cx0);
                max_x = max_x.max(cx1);
            }
        }
        if min_x < max_x {
            self.inner.blit_row(min_x, my as usize, &out[min_x..max_x]);
        }
    }

    fn read_pixel(&self, x: usize, y: usize) -> Option<u32> {
        self.inner.read_pixel(x, y)
    }

    fn is_clipped(&self) -> bool {
        self.inner.is_clipped() || !self.is_identity
    }

    fn clip_rect(&self) -> Option<(usize, usize, usize, usize)> {
        if self.is_identity {
            self.inner.clip_rect()
        } else if self.is_translation {
            let (mut vx0, mut vy0, mut vx1, mut vy1) = match self.inner.clip_rect() {
                Some((cx, cy, cw, ch)) => (
                    cx,
                    cy.max(MAIN_CANVAS_Y),
                    cx.saturating_add(cw).min(HANOIP_WIDTH),
                    cy.saturating_add(ch).min(NAV_BAR_Y),
                ),
                None => (0, MAIN_CANVAS_Y, HANOIP_WIDTH, NAV_BAR_Y),
            };
            if vx0 >= vx1 || vy0 >= vy1 {
                return Some((0, 0, 0, 0));
            }
            let ux0 = (vx0 as i32 - self.off_x).max(0) as usize;
            let uy0 = (vy0 as i32 - self.off_y).max(0) as usize;
            let ux1 = (vx1 as i32 - self.off_x).max(0) as usize;
            let uy1 = (vy1 as i32 - self.off_y).max(0) as usize;
            let _ = (&mut vx0, &mut vy0, &mut vx1, &mut vy1);
            if ux0 >= ux1 || uy0 >= uy1 {
                Some((0, 0, 0, 0))
            } else {
                Some((ux0, uy0, ux1 - ux0, uy1 - uy0))
            }
        } else {
            match self.inner.clip_rect() {
                Some((cx, cy, cw, ch)) => {
                    let vx0 = cx as i32;
                    let vy0 = cy.max(MAIN_CANVAS_Y) as i32;
                    let vx1 = cx.saturating_add(cw).min(HANOIP_WIDTH) as i32;
                    let vy1 = cy.saturating_add(ch).min(NAV_BAR_Y) as i32;
                    if vx0 >= vx1 || vy0 >= vy1 {
                        return Some((0, 0, 0, 0));
                    }
                    let sc = (self.scale_permille as i32).max(1);
                    let cx_mid = (HANOIP_WIDTH / 2) as i32;
                    let cy_mid = ((MAIN_CANVAS_Y + NAV_BAR_Y) / 2) as i32;
                    let ux0 = (cx_mid + (((vx0 - self.off_x - cx_mid) * 1000) / sc) - 2).max(0) as usize;
                    let uy0 = (cy_mid + (((vy0 - self.off_y - cy_mid) * 1000) / sc) - 2).max(0) as usize;
                    let ux1 = (cx_mid + (((vx1 - self.off_x - cx_mid) * 1000 + sc - 1) / sc) + 2).max(0) as usize;
                    let uy1 = (cy_mid + (((vy1 - self.off_y - cy_mid) * 1000 + sc - 1) / sc) + 2).max(0) as usize;
                    if ux0 >= ux1 || uy0 >= uy1 {
                        Some((0, 0, 0, 0))
                    } else {
                        Some((ux0, uy0, ux1 - ux0, uy1 - uy0))
                    }
                }
                None => None,
            }
        }
    }
}

/// Renders active Ind OS Shell screen via pure `PixelSurface` (`zero unsafe`).
pub fn render_shell_frame<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    let clip = surf.clip_rect();
    if let Some((cx, cy, cw, ch)) = clip {
        surf.fill_rect(cx, cy, cw, ch, pal.base0);
    } else if ui.screen == ShellScreen::DisplayTest
        && ui.current_scroll_y() == 0
        && {
            let (sc, ox, oy, a) = ui.motion.container_transform();
            sc == 1000 && ox == 0 && oy == 0 && a >= 995
        }
    {
        surf.fill_rect(0, 0, HANOIP_WIDTH, MAIN_CANVAS_Y, pal.base0);
        surf.fill_rect(0, NAV_BAR_Y, HANOIP_WIDTH, HANOIP_HEIGHT.saturating_sub(NAV_BAR_Y), pal.base0);
    } else {
        surf.fill_rect(0, 0, HANOIP_WIDTH, HANOIP_HEIGHT, pal.base0);
    }

    if crate::ui::components::clip_overlaps(clip, 0, 0, HANOIP_WIDTH, MAIN_CANVAS_Y) {
        render_status_only(surf, ui, snap);
    }
    let targets = layout_targets(ui);
    let t_slice = targets.slice();
    let body_targets = if ui.current_scroll_y() != 0 {
        Some(layout_targets_unscrolled(ui))
    } else {
        None
    };
    let bt_slice = body_targets.as_ref().map_or(t_slice, |b| b.slice());

    let (tc_sc, tc_ox, tc_oy, tc_a) = ui.motion.container_transform();
    let tc_active = tc_sc != 1000 || tc_ox != 0 || tc_oy != 0 || tc_a < 995;
    if clip.is_none()
        && (!matches!(
            ui.screen,
            ShellScreen::Home | ShellScreen::AppLauncher | ShellScreen::Settings
        ) || tc_active)
    {
        crate::ui::surfaces::ensure_solid_backdrop(pal.base0);
    }

    {
        let mut csurf = TransitionSurface::new(surf, ui, pal.base0);
        match ui.screen {
            ShellScreen::Home => render_home_screen(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::AppLauncher => render_app_launcher(&mut csurf, ui, bt_slice, &pal),
            ShellScreen::QuickSettings => render_quick_settings(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::Notifications => render_notifications_screen(&mut csurf, ui, bt_slice, &pal),
            ShellScreen::Settings => render_settings(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::Recents => render_recents(&mut csurf, ui, t_slice, &pal),
            ShellScreen::NotesApp => render_notes_app(&mut csurf, ui, t_slice, &pal),
            ShellScreen::WhyExplorer => render_why_explorer(&mut csurf, ui, bt_slice, &pal),
            ShellScreen::AboutDevice => render_about(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::HardwareDiagnostics => render_diagnostics(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::DisplayTest => render_display_test(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::TouchTest => render_touch_test(&mut csurf, ui, t_slice, &pal),
            ShellScreen::ClockApp => render_clock_app(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::CalculatorApp => render_calculator_app(&mut csurf, ui, t_slice, &pal),
            ShellScreen::CalendarApp => render_calendar_app(&mut csurf, ui, t_slice, &pal),
            ShellScreen::ContactsApp => render_contacts_app(&mut csurf, ui, bt_slice, &pal),
            ShellScreen::Screenshots => render_screenshots(&mut csurf, ui, t_slice, &pal),
            ShellScreen::MusicApp => render_music_app(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::PhoneApp => render_phone_app(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::MessagesApp => render_messages_app(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::StoreApp => render_store_app(&mut csurf, ui, snap, bt_slice, &pal),
            ShellScreen::CameraApp => render_camera_app(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::LockScreen => render_lock_screen(&mut csurf, ui, snap, t_slice, &pal),
            ShellScreen::PowerOptions => render_power_options(&mut csurf, ui, t_slice, &pal),
            ShellScreen::Companion => render_companion_screen(&mut csurf, ui, snap, t_slice, &pal),
        }
    }

    if crate::ui::components::clip_overlaps(clip, 0, NAV_BAR_Y, HANOIP_WIDTH, NAV_BAR_H) {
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
    }

    if ui.screen == ShellScreen::DisplayTest {
        render_system::render_display_calibration_overlay(surf, ui, snap, &pal);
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

    render_motion_hud_overlay(surf, ui, &pal);

    if ui.touch_debug_overlay {
        render_touch_debug_overlay(surf, ui, t_slice, &pal);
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

pub fn derive_status_bar_data(ui: &IndosShellState, snap: &SystemSnapshot) -> StatusBarData {
    use crate::ui::battery::BatteryChargingState;
    use crate::ui::connectivity::{BtRadioPhase, WifiRadioPhase};
    let wifi_connected =
        matches!(ui.wifi.phase, WifiRadioPhase::Connected) || snap.wifi_dhcp_bound;
    let wifi_on = wifi_connected
        || ui.wifi.desired_enabled
        || snap.wifi_power_on
        || !matches!(
            ui.wifi.phase,
            WifiRadioPhase::Disabled | WifiRadioPhase::HardwareUnavailable | WifiRadioPhase::ErrorTimeout
        );
    let bt_connected = matches!(ui.bluetooth.phase, BtRadioPhase::Connected) || snap.bt_connected;
    let bt_on = bt_connected
        || ui.bluetooth.desired_enabled
        || snap.bt_power_on
        || !matches!(
            ui.bluetooth.phase,
            BtRadioPhase::Disabled | BtRadioPhase::HardwareUnavailable | BtRadioPhase::ErrorTimeout
        );
    let sim_present = snap.modem_sim_ready;
    let signal_bars = if !sim_present {
        0
    } else if let Some(dbm) = snap.modem_signal_dbm {
        if dbm > -85 {
            4
        } else if dbm > -95 {
            3
        } else if dbm > -105 {
            2
        } else {
            1
        }
    } else if snap.modem_voice_online {
        3
    } else {
        0
    };
    let rat_label = if !sim_present {
        ""
    } else if !snap.modem_rat_label.is_empty() {
        snap.modem_rat_label
    } else if snap.modem_voice_online {
        "4G"
    } else {
        ""
    };
    let charging = matches!(
        snap.battery.charging_state,
        BatteryChargingState::Charging | BatteryChargingState::Full
    ) || snap.battery.usb_present;
    StatusBarData {
        wifi_on,
        wifi_connected,
        bt_on,
        bt_connected,
        sim_present,
        signal_bars,
        rat_label,
        charging,
    }
}

pub fn render_status_only<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    let sb = derive_status_bar_data(ui, snap);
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
        &snap.battery,
        &sb,
        ui.location.enabled,
        &pal,
    );
}

/// Renders active non-blocking Brightness / Volume / Silent floating pill HUD & tactile press highlight.
fn render_motion_hud_overlay<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    if ui.motion.press.active && !ui.settings.reduced_motion() {
        let (rx, ry, rw, rh) = ui.motion.press_rect;
        if rw >= 24 && rh >= 24 && ui.motion.press.progress_permille < 920 {
            let glow = crate::ui::surfaces::lerp_color(
                pal.cyan,
                pal.border_focus,
                ui.motion.press.progress_permille,
            );
            draw_rounded_ring(surf, rx, ry, rw, rh, 22, 2, glow);
        }
    }

    let hud = ui.motion.hud_kind;
    if hud != crate::ui::motion::HudKind::None
        && ui.last_mono_ms <= ui.motion.hud_until_ms
        && !ui.locked
    {
        let slide = if ui.motion.hud_fade.active && !ui.settings.reduced_motion() {
            crate::ui::motion::lerp_usize(20, 0, ui.motion.hud_fade.progress_permille)
        } else {
            0
        };
        let pill_w = 520usize;
        let pill_h = 72usize;
        let pill_x = (HANOIP_WIDTH - pill_w) / 2;
        let pill_y = 116usize + slide;
        let bg = pal.surface_glass();
        fill_rounded_rect(surf, pill_x, pill_y, pill_w, pill_h, 36, bg);
        draw_rounded_ring(surf, pill_x, pill_y, pill_w, pill_h, 36, 1, pal.border_focus);
        let (title, fill_col) = match hud {
            crate::ui::motion::HudKind::Brightness => ("Brightness", pal.gold),
            crate::ui::motion::HudKind::Volume => ("Volume", pal.cyan),
            crate::ui::motion::HudKind::SilentMode => ("Sound", pal.saffron),
            crate::ui::motion::HudKind::None => ("", pal.accent),
        };
        draw_string_aa(surf, pill_x + 28, pill_y + 22, title, pal.text0, bg, 2);
        let pct_p = (ui.motion.hud_value_pct as u32) * 10;
        crate::ui::surfaces::draw_progress_bar(
            surf,
            pill_x + 178,
            pill_y + 28,
            228,
            16,
            pct_p,
            fill_col,
            pal.base1,
        );
        let mut pb = [0u8; 8];
        let v = ui.motion.hud_value_pct;
        let mut p = 0usize;
        if v >= 100 {
            pb[p] = b'1';
            pb[p + 1] = b'0';
            pb[p + 2] = b'0';
            p = 3;
        } else {
            if v >= 10 {
                pb[p] = b'0' + (v / 10);
                p += 1;
            }
            pb[p] = b'0' + (v % 10);
            p += 1;
        }
        pb[p] = b'%';
        p += 1;
        let pct_s = core::str::from_utf8(&pb[..p]).unwrap_or("");
        draw_string_aa(surf, pill_x + 424, pill_y + 22, pct_s, fill_col, bg, 2);
    }
}

/// P0-2 Touch Debug Overlay: renders 12px curved-edge deadbands, clickable target hit-boxes,
/// target centers, and live tap precision counters with zero heap allocation.
fn render_touch_debug_overlay<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let clip = surf.clip_rect();
    let db = super::shell::types::CURVED_EDGE_DEADBAND_PX as usize;
    if db > 0 && crate::ui::components::clip_overlaps(clip, 0, STATUS_BAR_H, db, HANOIP_HEIGHT - STATUS_BAR_H) {
        surf.fill_rect(0, STATUS_BAR_H, db, HANOIP_HEIGHT - STATUS_BAR_H, pal.alert);
    }
    if db > 0
        && crate::ui::components::clip_overlaps(
            clip,
            HANOIP_WIDTH - db,
            STATUS_BAR_H,
            db,
            HANOIP_HEIGHT - STATUS_BAR_H,
        )
    {
        surf.fill_rect(HANOIP_WIDTH - db, STATUS_BAR_H, db, HANOIP_HEIGHT - STATUS_BAR_H, pal.alert);
    }

    for tgt in targets {
        let tx = tgt.x as usize;
        let ty = tgt.y as usize;
        let tw = tgt.w as usize;
        let th = tgt.h as usize;
        if !crate::ui::components::clip_overlaps(clip, tx, ty, tw, th) {
            continue;
        }
        let col = if tgt.role == UiRole::CanvasSurface { pal.gold } else { pal.cyan };
        draw_rounded_ring(surf, tx, ty, tw, th, 8, 2, col);
        let cx = tx + tw / 2;
        let cy = ty + th / 2;
        if cx >= 6 && cx + 6 < HANOIP_WIDTH && cy >= 6 && cy + 6 < HANOIP_HEIGHT {
            surf.fill_rect(cx - 5, cy, 11, 2, col);
            surf.fill_rect(cx, cy - 5, 2, 11, col);
        }
    }

    if ui.touch_dbg_total > 0 {
        let lx = (ui.touch_dbg_last_x as usize).clamp(10, HANOIP_WIDTH - 11);
        let ly = (ui.touch_dbg_last_y as usize).clamp(10, HANOIP_HEIGHT - 11);
        if crate::ui::components::clip_overlaps(clip, lx - 10, ly - 10, 21, 21) {
            let mark_col = if ui.touch_dbg_last_hit { pal.ok } else { pal.alert };
            surf.fill_rect(lx - 10, ly - 1, 21, 3, mark_col);
            surf.fill_rect(lx - 1, ly - 10, 3, 21, mark_col);
        }
    }

    if !crate::ui::components::clip_overlaps(clip, 64, STATUS_BAR_H + 8, 952, 42) {
        return;
    }

    let bg = pal.base0;
    fill_rounded_rect(surf, 64, STATUS_BAR_H + 8, 952, 42, 14, bg);
    draw_rounded_ring(surf, 64, STATUS_BAR_H + 8, 952, 42, 14, 1, pal.cyan);
    let mut msg = [b' '; 64];
    let mut pos = 0usize;
    let push_s = |dst: &mut [u8], pos: &mut usize, s: &[u8]| {
        for &b in s {
            if *pos < dst.len() {
                dst[*pos] = b;
                *pos += 1;
            }
        }
    };
    let mut b1 = [0u8; 20];
    let mut b2 = [0u8; 20];
    let mut b3 = [0u8; 20];
    let mut b4 = [0u8; 20];
    let mut b5 = [0u8; 20];
    push_s(&mut msg, &mut pos, b"TDBG X:");
    push_s(&mut msg, &mut pos, format_u64_buf(ui.touch_dbg_last_x as u64, &mut b1).as_bytes());
    push_s(&mut msg, &mut pos, b" Y:");
    push_s(&mut msg, &mut pos, format_u64_buf(ui.touch_dbg_last_y as u64, &mut b2).as_bytes());
    push_s(&mut msg, &mut pos, b" HIT:");
    push_s(&mut msg, &mut pos, format_u64_buf(ui.touch_dbg_hits as u64, &mut b3).as_bytes());
    push_s(&mut msg, &mut pos, b"/");
    push_s(&mut msg, &mut pos, format_u64_buf(ui.touch_dbg_total as u64, &mut b4).as_bytes());
    push_s(&mut msg, &mut pos, b" DB:");
    push_s(&mut msg, &mut pos, format_u64_buf(ui.touch_dbg_deadband_rejects as u64, &mut b5).as_bytes());
    let txt = core::str::from_utf8(&msg[..pos]).unwrap_or("TDBG");
    draw_string_aa(surf, 84, STATUS_BAR_H + 17, txt, pal.cyan, bg, 2);
}

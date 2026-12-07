//! Legacy pre-compositor `ShellUiState` fallback renderer and target dispatcher.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    IndigoDark,
    OledContrast,
    AmberNight,
}

impl ThemeMode {
    pub const fn next(self) -> Self {
        match self {
            Self::IndigoDark => Self::OledContrast,
            Self::OledContrast => Self::AmberNight,
            Self::AmberNight => Self::IndigoDark,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::IndigoDark => "INDIGO DARK",
            Self::OledContrast => "OLED CONTRAST",
            Self::AmberNight => "AMBER NIGHT",
        }
    }

    pub const fn palette(self) -> ThemePalette {
        match self {
            Self::IndigoDark => ThemePalette {
                base0: TOK_COLOR_BASE_0,
                base1: TOK_COLOR_BASE_1,
                glass_bg: TOK_COLOR_GLASS_BG,
                glass_border: TOK_COLOR_GLASS_BORDER,
                accent: TOK_COLOR_ACCENT,
                ok: TOK_COLOR_OK,
                alert: TOK_COLOR_ALERT,
                text0: TOK_COLOR_TEXT_0,
                text1: TOK_COLOR_TEXT_1,
            },
            Self::OledContrast => ThemePalette {
                base0: 0xFF00_0000,
                base1: 0xFF0A_0C10,
                glass_bg: 0xFF10_131A,
                glass_border: 0xFF4A_5578,
                accent: 0xFF38_BDF8,
                ok: 0xFF22_E58A,
                alert: 0xFFFF_5252,
                text0: 0xFFFF_FFFF,
                text1: 0xFFB8_C2D8,
            },
            Self::AmberNight => ThemePalette {
                base0: 0xFF12_0D08,
                base1: 0xFF1C_140C,
                glass_bg: 0xFF24_1A10,
                glass_border: 0xFF4A_3520,
                accent: 0xFFFF_B020,
                ok: 0xFF6E_DF9A,
                alert: 0xFFFF_6448,
                text0: 0xFFFF_F3E0,
                text1: 0xFFC7_A882,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub base0: u32,
    pub base1: u32,
    pub glass_bg: u32,
    pub glass_border: u32,
    pub accent: u32,
    pub ok: u32,
    pub alert: u32,
    pub text0: u32,
    pub text1: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReticleMode {
    Always,
    PressOrK58,
}

impl ReticleMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Always => Self::PressOrK58,
            Self::PressOrK58 => Self::Always,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "ALWAYS VISIBLE",
            Self::PressOrK58 => "PRESS / K58 ONLY",
        }
    }
}

pub const fn locale_screen_title(scr: AppScreen, locale: usize) -> &'static str {
    match (locale % 3, scr) {
        (1, AppScreen::Home) => "MUKHYA / HOME",
        (1, AppScreen::QuickSettings) => "TVARIT VYAVASTHA",
        (1, AppScreen::Settings) => "VYAVASTHA / SETTINGS",
        (1, AppScreen::AboutDevice) => "KARUVI PARICHAY",
        (1, AppScreen::HardwareDiagnostics) => "YANTRA PARIKSHA",
        (1, AppScreen::DisplayTest) => "PRADARSHAN PARIKSHA",
        (1, AppScreen::TouchTest) => "SPARSH PARIKSHA",
        (2, AppScreen::Home) => "MUGAPPU / HOME",
        (2, AppScreen::QuickSettings) => "VIRAIVU AMAIPPU",
        (2, AppScreen::Settings) => "AMAIPPU / SETTINGS",
        (2, AppScreen::AboutDevice) => "KARUVI VIVARAM",
        (2, AppScreen::HardwareDiagnostics) => "VANKARUVI SODHANAI",
        (2, AppScreen::DisplayTest) => "THIRAI SODHANAI",
        (2, AppScreen::TouchTest) => "THODU SODHANAI",
        _ => scr.title(),
    }
}

const fn locale_back_label(locale: usize) -> &'static str {
    match locale % 3 {
        1 => "< PEECHE",
        2 => "< PIN",
        _ => "< BACK",
    }
}

const fn locale_home_label(locale: usize) -> &'static str {
    match locale % 3 {
        1 => "MUKHYA",
        2 => "MUGAPPU",
        _ => "HOME",
    }
}

pub const UI_NAV_STACK_CAP: usize = 8;
pub const TOUCH_TRAIL_CAP: usize = 32;

pub struct ShellUiState {
    pub screen: AppScreen,
    pub prev_screen: AppScreen,
    pub nav_stack: [AppScreen; UI_NAV_STACK_CAP],
    pub nav_depth: usize,
    pub focus_idx: usize,
    pub locale_idx: usize,
    pub theme: ThemeMode,
    pub reticle_mode: ReticleMode,
    pub advisor_armed: bool,
    pub display_pattern: usize,
    pub pointer_x: u32,
    pub pointer_y: u32,
    pub pointer_down: bool,
    pub captured_target_idx: Option<usize>,
    pub pointer_source: PointerSource,
    pub recent_pts: [(u32, u32, PointerSource, bool); TOUCH_TRAIL_CAP],
    pub recent_count: usize,
    pub stroke_count: u32,
    pub sample_count: u32,
    pub status_feedback: &'static str,
}

impl ShellUiState {
    pub fn new() -> Self {
        let (px, py) = focus_center(AppScreen::Home, 0);
        Self {
            screen: AppScreen::Home,
            prev_screen: AppScreen::Home,
            nav_stack: [AppScreen::Home; UI_NAV_STACK_CAP],
            nav_depth: 0,
            focus_idx: 0,
            locale_idx: 0,
            theme: ThemeMode::IndigoDark,
            reticle_mode: ReticleMode::Always,
            advisor_armed: true,
            display_pattern: 0,
            pointer_x: px,
            pointer_y: py,
            pointer_down: false,
            captured_target_idx: None,
            pointer_source: PointerSource::K58Virtual,
            recent_pts: [(0, 0, PointerSource::None, false); TOUCH_TRAIL_CAP],
            recent_count: 0,
            stroke_count: 0,
            sample_count: 0,
            status_feedback: "READY",
        }
    }

    pub const fn palette(&self) -> ThemePalette {
        self.theme.palette()
    }

    pub fn navigate_to(&mut self, next: AppScreen) {
        if self.screen != next {
            self.prev_screen = self.screen;
            if self.nav_depth < UI_NAV_STACK_CAP {
                self.nav_stack[self.nav_depth] = self.screen;
                self.nav_depth += 1;
            } else {
                for i in 1..UI_NAV_STACK_CAP {
                    self.nav_stack[i - 1] = self.nav_stack[i];
                }
                self.nav_stack[UI_NAV_STACK_CAP - 1] = self.screen;
            }
            self.screen = next;
        }
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn navigate_back(&mut self) {
        let target = if self.nav_depth > 0 {
            self.nav_depth -= 1;
            self.nav_stack[self.nav_depth]
        } else if self.prev_screen != self.screen {
            let p = self.prev_screen;
            self.prev_screen = AppScreen::Home;
            p
        } else {
            AppScreen::Home
        };
        if self.screen != target {
            self.prev_screen = if self.nav_depth > 0 {
                self.nav_stack[self.nav_depth - 1]
            } else {
                AppScreen::Home
            };
            self.screen = target;
        }
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn navigate_home(&mut self) {
        self.nav_depth = 0;
        self.prev_screen = AppScreen::Home;
        self.screen = AppScreen::Home;
        self.focus_idx = 0;
        self.pointer_down = false;
        self.captured_target_idx = None;
        let (nx, ny) = focus_center(self.screen, self.focus_idx);
        self.pointer_x = nx;
        self.pointer_y = ny;
    }

    pub fn cancel_pointer(&mut self) {
        self.pointer_down = false;
        self.captured_target_idx = None;
        self.status_feedback = "POINTER CANCELLED";
    }

    pub fn record_canvas_point(&mut self, x: u32, y: u32, src: PointerSource, connected: bool) {
        for i in (1..TOUCH_TRAIL_CAP).rev() {
            self.recent_pts[i] = self.recent_pts[i - 1];
        }
        self.recent_pts[0] = (x, y, src, connected);
        if self.recent_count < TOUCH_TRAIL_CAP {
            self.recent_count += 1;
        }
        self.sample_count = self.sample_count.saturating_add(1);
        if !connected {
            self.stroke_count = self.stroke_count.saturating_add(1);
        }
    }
}

fn execute_ui_action(ui: &mut ShellUiState, action: UiTouchAction, src: PointerSource) {
    match action {
        UiTouchAction::OpenScreen(scr) => {
            ui.navigate_to(scr);
            ui.status_feedback = locale_screen_title(scr, ui.locale_idx);
        }
        UiTouchAction::NavBack => {
            ui.navigate_back();
            ui.status_feedback = "BACK";
        }
        UiTouchAction::NavHome => {
            ui.navigate_home();
            ui.status_feedback = "HOME";
        }
        UiTouchAction::SelectLocale(loc) => {
            ui.locale_idx = loc % 3;
            ui.status_feedback = match ui.locale_idx {
                1 => "LANGUAGE: HINDI",
                2 => "LANGUAGE: TAMIL",
                _ => "LANGUAGE: ENGLISH",
            };
        }
        UiTouchAction::CycleLocale => {
            ui.locale_idx = (ui.locale_idx + 1) % 3;
            ui.status_feedback = match ui.locale_idx {
                1 => "LANGUAGE: HINDI",
                2 => "LANGUAGE: TAMIL",
                _ => "LANGUAGE: ENGLISH",
            };
        }
        UiTouchAction::CycleTheme => {
            ui.theme = ui.theme.next();
            ui.status_feedback = ui.theme.label();
        }
        UiTouchAction::TogglePointerVisible => {
            ui.reticle_mode = ui.reticle_mode.toggle();
            ui.status_feedback = ui.reticle_mode.label();
        }
        UiTouchAction::ToggleAdvisor => {
            ui.advisor_armed = !ui.advisor_armed;
            ui.status_feedback = if ui.advisor_armed {
                "ADVISOR: ARMED"
            } else {
                "ADVISOR: PAUSED"
            };
        }
        UiTouchAction::ReprobeTouchIc => {
            reprobe_touch_ic_action();
            ui.status_feedback = "PROBE COMPLETE";
        }
        UiTouchAction::NextDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 1) % 4;
            ui.status_feedback = "PATTERN NEXT";
        }
        UiTouchAction::PrevDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 3) % 4;
            ui.status_feedback = "PATTERN PREV";
        }
        UiTouchAction::ClearTouchPad => {
            ui.recent_count = 0;
            ui.recent_pts = [(0, 0, PointerSource::None, false); TOUCH_TRAIL_CAP];
            ui.stroke_count = 0;
            ui.sample_count = 0;
            ui.status_feedback = "CANVAS CLEARED";
        }
        UiTouchAction::TouchCanvasSample => {
            if src == PointerSource::K58Virtual {
                ui.status_feedback = "K58 POINTER CLICK";
            } else if src.is_simulated() {
                ui.status_feedback = "SIMULATED TOUCH RECORDED";
            } else if src.is_real_finger() {
                ui.status_feedback = "FINGER TOUCH RECORDED";
            }
        }
        UiTouchAction::None => {}
    }
}

/// Shell's sole input handler: every pointer movement, capture, cancellation, and release activation flows through here.
pub fn handle_pointer_event(ui: &mut ShellUiState, ev: PointerEvent, src: PointerSource) {
    let clamped_x = ev.x.min((HANOIP_PANEL_WIDTH - 1) as u32);
    let clamped_y = ev.y.min((HANOIP_PANEL_HEIGHT - 1) as u32);
    ui.pointer_x = clamped_x;
    ui.pointer_y = clamped_y;
    ui.pointer_source = src;

    let targets = screen_targets(ui.screen);

    match ev.kind {
        PointerKind::Cancel => {
            ui.cancel_pointer();
        }
        PointerKind::Move => {
            if src == PointerSource::K58Virtual {
                ui.pointer_down = false;
                ui.captured_target_idx = None;
                return;
            }
            if !ui.pointer_down {
                return;
            }
            if ui.screen == AppScreen::TouchTest
                && src.is_stroke_source()
                && ui.captured_target_idx == Some(0)
                && targets[0].contains(clamped_x, clamped_y)
            {
                ui.record_canvas_point(clamped_x, clamped_y, src, true);
                ui.status_feedback = if src.is_simulated() {
                    "SIMULATED MOVING"
                } else {
                    "FINGER MOVING"
                };
            }
            if let Some(cap_idx) = ui.captured_target_idx {
                if cap_idx < targets.len()
                    && targets[cap_idx].action != UiTouchAction::TouchCanvasSample
                    && !targets[cap_idx].contains(ev.x, ev.y)
                {
                    ui.captured_target_idx = None;
                    ui.status_feedback = "DRAG CANCELLED";
                }
            }
        }
        PointerKind::Down => {
            ui.pointer_down = true;
            let hit = hit_test_target_index(ui.screen, ev.x, ev.y);
            ui.captured_target_idx = hit;
            if let Some(idx) = hit {
                ui.focus_idx = idx;
                if targets[idx].action == UiTouchAction::TouchCanvasSample && src.is_stroke_source() {
                    ui.record_canvas_point(clamped_x, clamped_y, src, false);
                    ui.status_feedback = if src.is_simulated() {
                        "SIMULATED DOWN"
                    } else {
                        "FINGER DOWN"
                    };
                } else {
                    ui.status_feedback = "PRESSED";
                }
            } else {
                ui.status_feedback = if ev.x >= HANOIP_PANEL_WIDTH as u32 || ev.y >= HANOIP_PANEL_HEIGHT as u32 {
                    "OUT OF BOUNDS"
                } else {
                    "NO TARGET"
                };
            }
        }
        PointerKind::Up => {
            ui.pointer_down = false;
            let cap = ui.captured_target_idx.take();
            if let Some(cap_idx) = cap {
                if cap_idx < targets.len() && targets[cap_idx].contains(ev.x, ev.y) {
                    let action = targets[cap_idx].action;
                    if action == UiTouchAction::TouchCanvasSample && src.is_stroke_source() {
                        ui.record_canvas_point(clamped_x, clamped_y, src, true);
                    }
                    execute_ui_action(ui, action, src);
                } else {
                    ui.status_feedback = "RELEASED OUTSIDE";
                }
            } else {
                ui.status_feedback = if src.is_simulated() {
                    "SIMULATED UP"
                } else if src.is_real_finger() {
                    "FINGER UP"
                } else {
                    "RELEASED"
                };
            }
        }
    }
}

pub unsafe fn render_status_bar(
    painter: &mut HardwareScreenPainter,
    uptime_sec: u32,
    timer_live: bool,
    ui: &ShellUiState,
) {
    let pal = ui.palette();
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, 64, pal.base1);
    painter.fill_rect(0, 63, HANOIP_PANEL_WIDTH, 1, pal.glass_border);

    // Keep center x=470..605 clear for top punch-hole camera cutout
    painter.draw_string(24, 16, "IND OS", pal.ok, 2);
    let loc = match ui.locale_idx {
        1 => "[HI]",
        2 => "[TA]",
        _ => "[EN]",
    };
    painter.draw_string(154, 16, loc, pal.accent, 2);
    if timer_live {
        draw_labeled_u64_line(painter, 248, 16, "UP ", uptime_sec as u64, "S", pal.text0);
    } else {
        painter.draw_string(248, 16, "TIMER WAIT", pal.text1, 2);
    }

    let tp_rep = super::super::ilitek_tddi::get_report();
    let ptr_lbl = if tp_rep.ap_ready { "TOUCH OK" } else { "K58 PTR" };
    painter.draw_string(620, 16, ptr_lbl, if tp_rep.ap_ready { pal.ok } else { pal.accent }, 2);
    let adv_lbl = if ui.advisor_armed { "SAFE" } else { "PAUSED" };
    painter.draw_string(880, 16, adv_lbl, if ui.advisor_armed { pal.ok } else { pal.alert }, 2);
}

unsafe fn render_page_header(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(ui.screen);
    let total = targets.len();
    let cur = (ui.focus_idx % total) + 1;

    painter.draw_glass_card(36, 74, 1008, 72, pal.base1, pal.glass_border);
    painter.draw_string(60, 94, locale_screen_title(ui.screen, ui.locale_idx), pal.text0, 2);

    let mut b1 = [0u8; 20];
    let mut b2 = [0u8; 20];
    let s1 = format_dec_u64(cur as u64, &mut b1);
    let s2 = format_dec_u64(total as u64, &mut b2);
    painter.draw_string(740, 94, "FOCUS ", pal.text1, 2);
    painter.draw_string(848, 94, s1, pal.ok, 2);
    painter.draw_string(884, 94, "/", pal.text1, 2);
    painter.draw_string(906, 94, s2, pal.ok, 2);
}

unsafe fn render_focus_outline(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(ui.screen);
    if targets.is_empty() {
        return;
    }
    let idx = if ui.pointer_down {
        ui.captured_target_idx.unwrap_or(ui.focus_idx) % targets.len()
    } else {
        ui.focus_idx % targets.len()
    };
    let t = targets[idx];
    let color = if ui.pointer_down && ui.captured_target_idx.is_some() {
        pal.text0
    } else {
        pal.ok
    };
    painter.draw_border(t.x as usize, t.y as usize, t.w as usize, t.h as usize, 4, color);
}

unsafe fn render_bottom_nav(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::AboutDevice); // universal bottom targets sit at last 2 items
    let back = targets[targets.len() - 2];
    let home = targets[targets.len() - 1];

    painter.draw_glass_card(
        back.x as usize,
        back.y as usize,
        back.w as usize,
        back.h as usize,
        pal.base1,
        pal.glass_border,
    );
    painter.draw_centered_string(
        back.x as usize,
        back.y as usize,
        back.w as usize,
        back.h as usize,
        locale_back_label(ui.locale_idx),
        pal.text0,
        3,
    );

    painter.draw_glass_card(
        home.x as usize,
        home.y as usize,
        home.w as usize,
        home.h as usize,
        pal.base1,
        pal.glass_border,
    );
    painter.draw_centered_string(
        home.x as usize,
        home.y as usize,
        home.w as usize,
        home.h as usize,
        locale_home_label(ui.locale_idx),
        pal.accent,
        3,
    );
}

unsafe fn draw_virtual_pointer(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    if ui.reticle_mode == ReticleMode::PressOrK58
        && !ui.pointer_down
        && ui.pointer_source != PointerSource::K58Virtual
    {
        return;
    }
    let pal = ui.palette();
    let cx = core::cmp::min(ui.pointer_x as usize, HANOIP_PANEL_WIDTH.saturating_sub(28)).max(28);
    let cy = core::cmp::min(ui.pointer_y as usize, HANOIP_PANEL_HEIGHT.saturating_sub(28)).max(28);
    let ring = if ui.pointer_down { pal.ok } else { pal.accent };

    // Hollow corner reticle + tiny center dot so underlying button text stays readable
    painter.draw_border(cx - 20, cy - 20, 40, 40, 3, ring);
    painter.fill_rect(cx - 24, cy - 1, 10, 2, pal.text0);
    painter.fill_rect(cx + 14, cy - 1, 10, 2, pal.text0);
    painter.fill_rect(cx - 1, cy - 24, 2, 10, pal.text0);
    painter.fill_rect(cx - 1, cy + 14, 2, 10, pal.text0);
    painter.fill_rect(cx - 3, cy - 3, 6, 6, ring);
}

unsafe fn render_home_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    // Card A: Clean Consumer Hero + Quick Settings Pill + Language Chips
    painter.draw_glass_card(36, 158, 1008, 276, pal.glass_bg, pal.glass_border);
    let hero_title = match ui.locale_idx {
        1 => "NAMASTE IND OS",
        2 => "VANAKKAM IND OS",
        _ => "IND SURFACE V2",
    };
    let hero_sub = match ui.locale_idx {
        1 => "SWADESHI MOBILE SHELL / HANOIP",
        2 => "IND OS MOBILE SHELL / HANOIP",
        _ => "SOVEREIGN MOBILE SHELL / HANOIP",
    };
    painter.draw_string(64, 184, hero_title, pal.text0, 3);
    painter.draw_string(64, 250, hero_sub, pal.text1, 2);

    let targets = screen_targets(AppScreen::Home);
    let qs = targets[4];
    painter.draw_glass_card(qs.x as usize, qs.y as usize, qs.w as usize, qs.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(qs.x as usize, qs.y as usize, qs.w as usize, qs.h as usize, "QUICK SETTINGS", pal.accent, 2);

    let langs = ["ENGLISH", "HINDI", "TAMIL"];
    for i in 0..3usize {
        let chip = targets[5 + i];
        let active = ui.locale_idx == i;
        let bg = if active { pal.accent } else { pal.base1 };
        let fg = if active { pal.base0 } else { pal.text0 };
        painter.draw_glass_card(chip.x as usize, chip.y as usize, chip.w as usize, chip.h as usize, bg, pal.glass_border);
        painter.draw_centered_string(chip.x as usize, chip.y as usize, chip.w as usize, chip.h as usize, langs[i], fg, 2);
    }

    // Card B: Balanced 2x2 App Tiles (`Settings`, `About Device`, `Display Test`, `Touch Test`)
    let tile_subs = match ui.locale_idx {
        1 => [
            ("SYSTEM", "VYAVASTHA", "BHASHA, THEME, DIAG", "SETTINGS CONTROLS"),
            ("DEVICE", "PARICHAY", "MOTO G60 HANOIP", "HARDWARE SPECS"),
            ("DISPLAY", "PARIKSHA", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "SPARSH PAD", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
        2 => [
            ("SYSTEM", "AMAIPPU", "MOZHI, THEME, DIAG", "SETTINGS CONTROLS"),
            ("DEVICE", "VIVARAM", "MOTO G60 HANOIP", "HARDWARE SPECS"),
            ("DISPLAY", "SODHANAI", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "THODU PAD", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
        _ => [
            ("SYSTEM", "SETTINGS", "LANGUAGE, THEME,", "ADVISOR + DIAG"),
            ("ABOUT", "DEVICE", "MOTO G60 HANOIP", "SPECS + STATUS"),
            ("DISPLAY", "TEST", "1080X2460 120HZ", "COLOR + GEOMETRY"),
            ("TOUCH", "TEST", "INTERACTIVE PAD", "SOURCE COUNTERS"),
        ],
    };
    let open_lbl = match ui.locale_idx {
        1 => "KHOLEIN ->",
        2 => "THIRA ->",
        _ => "OPEN TILE ->",
    };
    for i in 0..4usize {
        let t = targets[i];
        let x = t.x as usize;
        let y = t.y as usize;
        let w = t.w as usize;
        let h = t.h as usize;
        painter.draw_glass_card(x, y, w, h, pal.base1, pal.glass_border);
        painter.fill_rect(x + 2, y + 2, w - 4, 8, pal.accent);
        painter.draw_string(x + 32, y + 48, tile_subs[i].0, pal.text0, 3);
        painter.draw_string(x + 32, y + 104, tile_subs[i].1, pal.text0, 3);
        painter.draw_string(x + 32, y + 220, tile_subs[i].2, pal.text1, 2);
        painter.draw_string(x + 32, y + 266, tile_subs[i].3, pal.text1, 2);
        painter.draw_string(x + 32, y + h - 72, open_lbl, pal.ok, 2);
    }

    // Card C: Truthful System Overview & Pointer State
    let cy = 1494usize;
    painter.draw_glass_card(36, cy, 1008, 750, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, cy + 28, "SYSTEM OVERVIEW", pal.accent, 2);

    let tp_rep = super::super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();
    let (disp_ok, disp_mode) = telemetry_display_panel();
    draw_kv_str(
        painter,
        64,
        cy + 92,
        "DISPLAY   : ",
        if disp_ok { disp_mode } else { "1080X2460 (HW UNVERIFIED)" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.text0 },
    );
    draw_kv_str(
        painter,
        64,
        cy + 144,
        "TOUCH     : ",
        if tp_rep.ap_ready { "CAPACITIVE ACTIVE" } else { "UNRESOLVED / K58 PTR" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        cy + 196,
        "ADVISOR   : ",
        if ui.advisor_armed { "ARMED AND SAFE" } else { "PAUSED BY USER" },
        pal.text1,
        if ui.advisor_armed { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        cy + 248,
        "STORAGE   : ",
        if ufs_ready { "UFS READY (RO)" } else { "UNAVAILABLE / STANDBY" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    );
    draw_kv_str(painter, 64, cy + 300, "THEME     : ", ui.theme.label(), pal.text1, pal.accent);

    painter.fill_rect(64, cy + 362, 952, 2, pal.glass_border);
    painter.draw_string(64, cy + 394, "POINTER + K58 NAVIGATION", pal.ok, 2);
    painter.draw_string(64, cy + 448, "TAP OR K58 SHORT: FOCUS NEXT  / LONG: ACTIVATE", pal.text0, 2);
    let focused_lbl = targets[ui.focus_idx % targets.len()].label;
    draw_kv_str(painter, 64, cy + 516, "SELECTED  : ", focused_lbl, pal.text1, pal.ok);
    draw_kv_str(painter, 64, cy + 572, "LAST EVENT: ", ui.status_feedback, pal.text1, pal.accent);
    draw_labeled_u64_line(painter, 64, cy + 628, "NAV DEPTH : ", ui.nav_depth as u64, " SCREEN(S) IN STACK", pal.text1);
}

unsafe fn render_quick_settings_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::QuickSettings);
    let tp_rep = super::super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();

    let lang_v = match ui.locale_idx {
        1 => "HINDI (TAP CYCLE)",
        2 => "TAMIL (TAP CYCLE)",
        _ => "ENGLISH (TAP CYCLE)",
    };
    let adv_v = if ui.advisor_armed { "ARMED (SAFE)" } else { "PAUSED (OFF)" };
    let cards = [
        ("LANGUAGE", lang_v, pal.text0),
        ("THEME", ui.theme.label(), pal.accent),
        ("ADVISOR", adv_v, if ui.advisor_armed { pal.ok } else { pal.alert }),
        ("RETICLE", ui.reticle_mode.label(), pal.text0),
        ("DISPLAY TEST", "120HZ PATTERNS ->", pal.accent),
        ("TOUCH TEST", if tp_rep.ap_ready { "CAPACITIVE ->" } else { "TRACE PAD ->" }, pal.ok),
        ("ALL SETTINGS", "FULL PREFS ->", pal.text0),
        ("DIAGNOSTICS", "SPI / INT9 ->", pal.accent),
    ];

    for i in 0..8usize {
        let t = targets[i];
        let bd = if i == 2 && !ui.advisor_armed { pal.alert } else if i == 1 { pal.accent } else { pal.glass_border };
        painter.draw_glass_card(t.x as usize, t.y as usize, t.w as usize, t.h as usize, pal.base1, bd);
        painter.draw_string(t.x as usize + 26, t.y as usize + 34, cards[i].0, pal.text0, 3);
        painter.draw_string(t.x as usize + 26, t.y as usize + 120, cards[i].1, cards[i].2, 2);
    }

    painter.draw_glass_card(36, 1116, 1008, 1124, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, 1152, "QUICK CONTROL CENTER + DEVICE STATUS", pal.accent, 2);
    draw_kv_str(painter, 64, 1226, "DISPLAY PANEL : ", "1080 X 2460 120HZ", pal.text1, pal.ok);
    draw_kv_str(
        painter,
        64,
        1292,
        "TOUCH INPUT   : ",
        if tp_rep.ap_ready { "CAPACITIVE LIVE" } else { "UNRESOLVED (K58 FALLBACK)" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    );
    draw_kv_str(
        painter,
        64,
        1358,
        "STORAGE (UFS) : ",
        if ufs_ready { "PROBED READY (NO RW FS)" } else { "UNAVAILABLE" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    );
    draw_kv_str(painter, 64, 1424, "WIFI / BT     : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1);
    draw_kv_str(painter, 64, 1490, "AUDIO / MODEM : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1);
    painter.fill_rect(64, 1564, 952, 2, pal.glass_border);
    draw_kv_str(painter, 64, 1608, "ACTIVE THEME  : ", ui.theme.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 64, 1674, "RETICLE MODE  : ", ui.reticle_mode.label(), pal.text1, pal.ok);
    draw_kv_str(painter, 64, 1740, "LAST SOURCE   : ", ui.pointer_source.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 64, 1806, "LAST ACTION   : ", ui.status_feedback, pal.text1, pal.text0);
}

unsafe fn render_settings_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let targets = screen_targets(AppScreen::Settings);
    let lang_str = match ui.locale_idx {
        1 => "ACTIVE: HINDI (TAP TO CYCLE EN/HI/TA)",
        2 => "ACTIVE: TAMIL (TAP TO CYCLE EN/HI/TA)",
        _ => "ACTIVE: ENGLISH (TAP TO CYCLE EN/HI/TA)",
    };
    let adv_str = if ui.advisor_armed {
        "STATE: ARMED SAFE GUARD (TAP TO PAUSE)"
    } else {
        "STATE: PAUSED BY USER (TAP TO ARM)"
    };
    let rows = [
        ("1. SYSTEM LANGUAGE", lang_str, pal.text0),
        ("2. SURFACE THEME", ui.theme.label(), pal.accent),
        ("3. ADVISOR GUARD", adv_str, if ui.advisor_armed { pal.ok } else { pal.alert }),
        ("4. POINTER RETICLE", ui.reticle_mode.label(), pal.text0),
        ("5. TOUCH AND INPUT", "INTERACTIVE TRACE PAD + COUNTERS ->", pal.ok),
        ("6. DISPLAY TEST", "CALIBRATION SLIDES + MDSS STATUS ->", pal.accent),
        ("7. HW DIAGNOSTICS", "RAW SPI, INT9, CLK, IRAM AUDIT ->", pal.accent),
    ];

    for i in 0..7usize {
        let t = targets[i];
        let border = if i == 1 || i == 6 { pal.accent } else { pal.glass_border };
        painter.draw_glass_card(t.x as usize, t.y as usize, t.w as usize, t.h as usize, pal.base1, border);
        painter.draw_string(t.x as usize + 32, t.y as usize + 32, rows[i].0, pal.text0, 3);
        painter.draw_string(t.x as usize + 32, t.y as usize + 108, rows[i].1, rows[i].2, 2);
    }

    painter.draw_glass_card(36, 1510, 1008, 730, pal.glass_bg, pal.glass_border);
    painter.draw_string(68, 1548, "PREFERENCES + SYSTEM INTEGRITY", pal.accent, 2);
    draw_kv_str(painter, 68, 1618, "LOCALE   : ", match ui.locale_idx { 1 => "HINDI", 2 => "TAMIL", _ => "ENGLISH" }, pal.text1, pal.ok);
    draw_kv_str(painter, 68, 1676, "THEME    : ", ui.theme.label(), pal.text1, pal.accent);
    draw_kv_str(painter, 68, 1734, "ADVISOR  : ", if ui.advisor_armed { "ARMED" } else { "PAUSED" }, pal.text1, if ui.advisor_armed { pal.ok } else { pal.alert });
    draw_kv_str(painter, 68, 1792, "RETICLE  : ", ui.reticle_mode.label(), pal.text1, pal.text0);
    painter.fill_rect(68, 1858, 944, 2, pal.glass_border);
    painter.draw_string(68, 1898, "ALL CONTROLS ACTIVATE ON POINTER UP RELEASE.", pal.text0, 2);
    painter.draw_string(68, 1954, "DRAG OUTSIDE TARGET CANCELS ACTIVATION SAFELY.", pal.text1, 2);
    draw_labeled_u64_line(painter, 68, 2022, "BACK STACK DEPTH: ", ui.nav_depth as u64, " PAGE(S)", pal.ok);
}

unsafe fn render_about_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState, uptime_sec: u32) {
    let pal = ui.palette();
    let cntfrq_hz = telemetry_cntfrq_hz();
    let tp_rep = super::super::ilitek_tddi::get_report();
    let ufs_ready = telemetry_ufs_ready();
    let total_ram_mb = telemetry_total_ram_mb();
    let (disp_ok, disp_mode) = telemetry_display_panel();

    painter.draw_glass_card(36, 168, 1008, 1660, pal.glass_bg, pal.glass_border);
    painter.draw_string(64, 206, "MOTOROLA MOTO G60", pal.text0, 4);
    painter.draw_string(64, 290, "POWERED BY IND OS SURFACE V2", pal.accent, 2);
    painter.fill_rect(64, 356, 952, 2, pal.glass_border);

    let mut b_ram = [0u8; 20];
    let mut b_up = [0u8; 20];
    let mut b_ev = [0u8; 20];
    let ram_str = format_dec_u64(total_ram_mb, &mut b_ram);
    let up_str = format_dec_u64(uptime_sec as u64, &mut b_up);
    let (cap_irq, cap_poll, k58_c, _) = get_event_source_counts();
    let cap_c = cap_irq.saturating_add(cap_poll);
    let k58_str = format_dec_u64(k58_c as u64, &mut b_ev);

    let mut y = 398usize;
    let step = 76usize;
    draw_kv_str(painter, 64, y, "MODEL         : ", "MOTO G60 (HANOIP)", pal.text1, pal.text0); y += step;
    draw_kv_str(painter, 64, y, "PROCESSOR     : ", "QUALCOMM SM7150 ARM64", pal.text1, pal.text0); y += step;
    if total_ram_mb > 0 {
        draw_kv_str(painter, 64, y, "MEMORY        : ", ram_str, pal.text1, pal.ok);
        painter.draw_string(64 + (16 + ram_str.len()) * 18, y, " MB DISCOVERED", pal.text0, 2);
    } else {
        draw_kv_str(painter, 64, y, "MEMORY        : ", "UNAVAILABLE (HOST TEST)", pal.text1, pal.text1);
    }
    y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "DISPLAY PANEL : ",
        if disp_ok { disp_mode } else { "1080X2460 (HOST / UNPROBED)" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.text0 },
    ); y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "TOUCH HW      : ",
        if tp_rep.ap_ready { "ILI7807S LIVE" } else { "UNRESOLVED (SPI AP 9B REPEAT)" },
        pal.text1,
        if tp_rep.ap_ready { pal.ok } else { pal.alert },
    ); y += step;
    draw_kv_str(
        painter,
        64,
        y,
        "STORAGE BUS   : ",
        if ufs_ready { "UFS PROBED (READ-ONLY)" } else { "UNAVAILABLE / STANDBY" },
        pal.text1,
        if ufs_ready { pal.ok } else { pal.text1 },
    ); y += step;
    draw_labeled_u64_line(painter, 64, y, "KERNEL TIMER  : ", cntfrq_hz, " HZ", pal.text0); y += step;
    draw_kv_str(painter, 64, y, "SESSION UP    : ", up_str, pal.text1, pal.ok);
    painter.draw_string(64 + (16 + up_str.len()) * 18, y, " SECONDS", pal.text0, 2); y += step;
    draw_kv_str(painter, 64, y, "K58 POINTERS  : ", k58_str, pal.text1, pal.accent); y += step;
    draw_labeled_u64_line(painter, 64, y, "CAP TOUCH CNT : ", cap_c as u64, " PKTS", pal.text1); y += step;
    draw_kv_str(painter, 64, y, "LOCALE MODE   : ", match ui.locale_idx { 1 => "HINDI", 2 => "TAMIL", _ => "ENGLISH" }, pal.text1, pal.ok); y += step;
    draw_kv_str(painter, 64, y, "SURFACE THEME : ", ui.theme.label(), pal.text1, pal.accent); y += step;
    draw_kv_str(painter, 64, y, "NETWORK / BT  : ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1); y += step;
    draw_kv_str(painter, 64, y, "AUDIO / CAMERA: ", "UNAVAILABLE (NO DRIVER)", pal.text1, pal.text1); y += step;
    draw_kv_str(painter, 64, y, "BOOT CONTRACT : ", "RAM BOOT (RULE N-06 SAFE)", pal.text1, pal.ok);

    let targets = screen_targets(AppScreen::AboutDevice);
    let b_set = targets[0];
    let b_diag = targets[1];
    painter.draw_glass_card(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, "OPEN SETTINGS", pal.text0, 2);

    painter.draw_glass_card(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, "DIAGNOSTICS", pal.accent, 2);
}

unsafe fn render_hardware_diagnostics_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let tp = super::super::ilitek_tddi::get_report();
    let d = tp.spi_diag;
    let (ticks, gic_live) = telemetry_irq_ticks_and_gic();
    let (k58, k88, k89) = get_key_levels();

    // Header Card: Variant + Gate Mode + AP Stage + Block Count Reconciliation
    painter.draw_glass_card(36, 156, 1008, 144, pal.base1, pal.accent);
    let var_str = if tp.variant_with_ice_exit {
        if tp.crc_bypassed {
            "VAR: V1 (+ICE_EXIT)  CRC_BYPASS: YES"
        } else {
            "VAR: V1 (+ICE_EXIT)  CRC_BYPASS: NO"
        }
    } else if tp.crc_bypassed {
        "VAR: V2 (-ICE_EXIT)  CRC_BYPASS: YES"
    } else {
        "VAR: V2 (-ICE_EXIT)  CRC_BYPASS: NO"
    };
    painter.draw_string(54, 170, var_str, pal.accent, 2);
    draw_kv_str(
        painter,
        54,
        210,
        "STAGE: ",
        super::super::ilitek_tddi::ap_stage_name(tp.ap_stage),
        pal.text1,
        if tp.ap_ready { pal.ok } else { pal.alert },
    );
    draw_labeled_u64_line(painter, 500, 210, "ATT:", tp.ap_attempts as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 680, 210, "ERR:", d.xfer_errors as u64, "", if d.xfer_errors == 0 { pal.ok } else { pal.alert });
    painter.draw_string(
        830,
        210,
        if gic_live { "GIC:OK" } else { "GIC:WT" },
        if gic_live { pal.ok } else { pal.alert },
        2,
    );
    draw_labeled_u64_line(painter, 54, 250, "UPLOAD: ", tp.bytes_uploaded as u64, "B/", pal.ok);
    draw_labeled_u64_line(painter, 324, 250, "", tp.blocks_uploaded as u64, "BLK  AP:81920B  FW:3C73387B", pal.text1);

    // Card 1: 64-Byte IRAM Readback Diff + Full 81,916-Byte CRC Audit (Requirement #1)
    painter.draw_glass_card(36, 308, 1008, 488, pal.glass_bg, pal.glass_border);
    painter.draw_string(54, 322, "IRAM 64B BYTE DIFF (SOURCE VS READBACK)", pal.accent, 2);

    let mut b_exp = [0u8; 10];
    let mut b_crc = [0u8; 10];
    let mut b_w0 = [0u8; 10];
    let mut b_off = [0u8; 10];
    let mut hx_e = [0u8; 48];
    let mut hx_g = [0u8; 48];

    draw_kv_str(painter, 54, 360, "EXP CRC:", format_hex32(tp.ap_trailer_crc as u64, &mut b_exp), pal.text1, pal.ok);
    draw_kv_str(painter, 450, 360, "GOT CRC:", format_hex32(tp.iram_readback_crc as u64, &mut b_crc), pal.text1, if tp.iram_readback_crc == tp.ap_trailer_crc { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 54, 398, "MATCH64:", tp.iram_match_64 as u64, "/64", if tp.iram_match_64 == 64 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 310, 398, "MISM64:", tp.iram_mismatch_64 as u64, "/64", if tp.iram_mismatch_64 == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 540, 398, "TOT_B1:", tp.iram_total_mismatch_b1 as u64, "/81916", if tp.iram_total_mismatch_b1 == 0 { pal.ok } else { pal.alert });

    if tp.iram_first_fail_off >= 0 {
        draw_kv_str(painter, 54, 436, "1ST@", format_hex32(tp.iram_first_fail_off as u64, &mut b_off), pal.text1, pal.alert);
        let mut fe = [0u8; 24];
        let mut fg = [0u8; 24];
        draw_kv_str(painter, 330, 436, "E:", format_bytes_hex(&[tp.iram_first_fail_exp], &mut fe), pal.text1, pal.ok);
        draw_kv_str(painter, 430, 436, "G:", format_bytes_hex(&[tp.iram_first_fail_got], &mut fg), pal.text1, pal.alert);
    } else {
        painter.draw_string(54, 436, "1ST FAIL: NONE (ALL 81916B MATCH)", pal.ok, 2);
    }
    draw_kv_str(painter, 540, 436, "RD4_W0:", format_hex32(tp.iram_word0_u32 as u64, &mut b_w0), pal.text1, pal.text0);

    let row_y = [476usize, 514, 554, 592, 632, 670, 710, 748];
    let elabels = ["E00:", "E16:", "E32:", "E48:"];
    let glabels = ["G00:", "G16:", "G32:", "G48:"];
    for blk in 0..4usize {
        let lo = blk * 16;
        let hi = lo + 16;
        let eq = tp.iram_diff_expected[lo..hi] == tp.iram_diff_readback[lo..hi];
        draw_kv_str(painter, 54, row_y[blk * 2], elabels[blk], format_16_bytes_hex(&tp.iram_diff_expected[lo..hi], &mut hx_e), pal.text1, pal.text0);
        draw_kv_str(painter, 54, row_y[blk * 2 + 1], glabels[blk], format_16_bytes_hex(&tp.iram_diff_readback[lo..hi], &mut hx_g), pal.text1, if eq { pal.ok } else { pal.alert });
    }

    // Card 2: Post-Reset TX/RX + Mid-Transfer 0xF6 Hardware Sampling (overlaps resolved)
    painter.draw_glass_card(36, 804, 1008, 412, pal.base1, pal.glass_border);
    painter.draw_string(54, 818, "POST-RESET TX / RX + 0XF6 MID-XFER SAMPLING", pal.accent, 2);

    let mut hb_exit = [0u8; 24];
    let mut hb_post = [0u8; 24];
    let mut hb_r24 = [0u8; 24];
    let mut hb_r22 = [0u8; 24];
    let mut hb_r21 = [0u8; 24];
    let mut b_ftcfg = [0u8; 10];
    let mut b_fcmd0 = [0u8; 10];
    let mut b_fst = [0u8; 10];
    let mut b_wcb = [0u8; 10];
    let mut b_wca = [0u8; 10];

    draw_kv_str(painter, 54, 856, "TX EXIT:", format_bytes_hex(&tp.tx_exit_bytes, &mut hb_exit), pal.text1, pal.text0);
    draw_kv_str(painter, 520, 856, "TX POST:", format_bytes_hex(&tp.tx_post_reset, &mut hb_post), pal.text1, pal.ok);

    draw_labeled_u64_line(painter, 54, 894, "XFER B:", tp.tx_xfer_before as u64, "", pal.text1);
    draw_labeled_u64_line(painter, 270, 894, "A:", tp.tx_xfer_after as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 450, 894, "NOW:", d.xfer_count as u64, "", pal.ok);
    draw_kv_str(painter, 650, 894, "WC B:", format_hex32(tp.tx_fifo_wc_before as u64, &mut b_wcb), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 934, "F6 TCFG:", format_hex32(tp.f6_inflight_trans_cfg as u64, &mut b_ftcfg), pal.text1, pal.text0);
    draw_kv_str(painter, 412, 934, "CMD0:", format_hex32(tp.f6_inflight_m_cmd0 as u64, &mut b_fcmd0), pal.text1, pal.text0);
    draw_kv_str(painter, 720, 934, "ST:", format_hex32(tp.f6_inflight_status as u64, &mut b_fst), pal.text1, pal.ok);

    let f6_cs_tog = (tp.f6_inflight_trans_cfg >> 1) & 1;
    let f6_frag = (tp.f6_inflight_m_cmd0 >> 2) & 1;
    let f6_act = tp.f6_inflight_status & 1;
    draw_labeled_u64_line(painter, 54, 972, "MID-XFER CS_TOGGLE=", f6_cs_tog as u64, "", if f6_cs_tog == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 440, 972, "FRAG=", f6_frag as u64, "", if f6_frag == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 610, 972, "M_ACTIVE=", f6_act as u64, "", if f6_act == 1 { pal.ok } else { pal.text1 });

    let mut b_lst = [0u8; 10];
    let mut b_fe0 = [0u8; 10];
    let mut hb_r21t = [0u8; 24];
    draw_kv_str(painter, 54, 1012, "RX24: ", format_bytes_hex(&tp.rx_24, &mut hb_r24), pal.text1, pal.text0);
    if tp.iram_last_fail_off >= 0 {
        draw_kv_str(painter, 596, 1012, "LST:", format_hex32(tp.iram_last_fail_off as u64, &mut b_lst), pal.text1, pal.alert);
    } else {
        painter.draw_string(596, 1012, "LST:NONE", pal.ok, 2);
    }
    draw_labeled_u64_line(painter, 864, 1012, "FWM:", tp.iram_fw_info_mism as u64, "", if tp.iram_fw_info_mism == 0 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1050, "RX22: ", format_bytes_hex(&tp.rx_22, &mut hb_r22), pal.text1, pal.text0);
    draw_kv_str(painter, 596, 1050, "FE0:", format_hex32(tp.fw_13fe0_rb as u64, &mut b_fe0), pal.text1, if tp.fw_13fe0_rb == 0x1000_0A00 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1088, "RX21: ", format_bytes_hex(&tp.rx_21, &mut hb_r21), pal.text1, pal.text0);
    draw_kv_str(painter, 596, 1088, "21T:", format_bytes_hex(&tp.rx_21_tail, &mut hb_r21t), pal.text1, pal.accent);
    draw_kv_str(painter, 54, 1130, "AP RESULT: ", tp.note, pal.text1, if tp.ap_ready { pal.ok } else { pal.alert });
    draw_kv_str(painter, 54, 1170, "WC_AFTER: ", format_hex32(tp.tx_fifo_wc_after as u64, &mut b_wca), pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 490, 1170, "IRQ TICKS:", ticks, "", pal.ok);

    // Card 3: Physical INT9 + Live SCLK + Throughput (overlaps resolved)
    painter.draw_glass_card(36, 1224, 1008, 250, pal.glass_bg, pal.glass_border);
    painter.draw_string(54, 1238, "INT9 GPIO 9 (30 X 20MS = 600MS) + CLK", pal.accent, 2);

    let mut s_line1 = [b' '; 15];
    let mut s_line2 = [b' '; 15];
    for i in 0..15 {
        s_line1[i] = if tp.int9_samples[i] == 0 { b'0' } else { b'1' };
        s_line2[i] = if tp.int9_samples[15 + i] == 0 { b'0' } else { b'1' };
    }
    let st1 = core::str::from_utf8(&s_line1).unwrap_or("111111111111111");
    let st2 = core::str::from_utf8(&s_line2).unwrap_or("111111111111111");
    let low_cnt = super::super::ilitek_tddi::count_int9_low_samples(&tp.int9_samples);

    draw_kv_str(painter, 54, 1280, "T00-14:", st1, pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 480, 1280, "LOW:", low_cnt as u64, "/30", if low_cnt > 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 680, 1280, "G9:", tp.ap_gpio9_raw as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 780, 1280, "K58:", k58 as u64, "", pal.text0);

    draw_kv_str(painter, 54, 1322, "T15-29:", st2, pal.text1, pal.text0);
    draw_labeled_u64_line(painter, 480, 1322, "V-:", k88 as u64, "", pal.text1);
    draw_labeled_u64_line(painter, 580, 1322, "V+:", k89 as u64, "", pal.text1);

    let mut b_dfsr = [0u8; 10];
    let mut b_perf = [0u8; 10];
    let mut b_ser = [0u8; 10];
    let mut b_mirq = [0u8; 10];
    draw_labeled_u64_line(painter, 54, 1366, "SCLK:", tp.cfg_sclk_khz as u64, "K", pal.ok);
    draw_labeled_u64_line(painter, 310, 1366, "MEAS:", tp.measured_kbps as u64, "KBPS", pal.ok);
    draw_kv_str(painter, 660, 1366, "M_IRQ:", format_hex32(d.last_m_irq as u64, &mut b_mirq), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 1410, "DFSR:", format_hex32(d.dfsr_cmd as u64, &mut b_dfsr), pal.text1, pal.text0);
    draw_kv_str(painter, 360, 1410, "PERF:", format_hex32(d.perf_dfsr_sel as u64, &mut b_perf), pal.text1, pal.text0);
    draw_kv_str(painter, 680, 1410, "SER:", format_hex32(d.ser_m_clk_cfg as u64, &mut b_ser), pal.text1, pal.text0);

    // Card 4: ICE + MCU PC + Touch Acquisition Raw 0xA3 Payload (overlaps resolved)
    painter.draw_glass_card(36, 1482, 1008, 578, pal.base1, pal.glass_border);
    painter.draw_string(54, 1498, "ICE + MCU PC (T0 VS T5 +5S) + TOUCH ACQ", pal.accent, 2);

    let mut b_dum = [0u8; 10];
    let mut b_pid = [0u8; 10];
    let mut b_pc0 = [0u8; 10];
    let mut b_pc5 = [0u8; 10];
    let mut b_lat = [0u8; 10];
    let mut b_wdt = [0u8; 10];
    let mut b_cor = [0u8; 10];
    let mut b_prt = [0u8; 10];
    let mut b_fw = [0u8; 10];

    draw_kv_str(painter, 54, 1544, "ICE DUM :", format_hex32(tp.dummy_readback as u64, &mut b_dum), pal.text1, if tp.dummy_readback == tp.dummy_expected { pal.ok } else { pal.alert });
    draw_kv_str(painter, 480, 1544, "CHIP PID:", format_hex32(tp.chip_pid as u64, &mut b_pid), pal.text1, if tp.chip_pid != 0 { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1592, "MCU_PC_T0:", format_hex32(tp.pc_diag as u64, &mut b_pc0), pal.text1, pal.ok);
    draw_kv_str(painter, 480, 1592, "MCU_PC_T5:", format_hex32(tp.pc_diag_t5 as u64, &mut b_pc5), pal.text1, if tp.pc_diag_t5 != tp.pc_diag { pal.ok } else { pal.alert });

    draw_kv_str(painter, 54, 1640, "LATCH    :", format_hex32(tp.latch_diag as u64, &mut b_lat), pal.text1, pal.text0);
    draw_kv_str(painter, 480, 1640, "MCU_WDT  :", format_hex32(tp.wdt_diag as u64, &mut b_wdt), pal.text1, pal.text0);

    draw_kv_str(painter, 54, 1688, "CORE:", format_hex32(tp.core_ver as u64, &mut b_cor), pal.text1, pal.text0);
    draw_kv_str(painter, 370, 1688, "PRT:", format_hex32(tp.proto_ver as u64, &mut b_prt), pal.text1, pal.text0);
    draw_kv_str(painter, 680, 1688, "FW:", format_hex32(tp.fw_ver as u64, &mut b_fw), pal.text1, pal.text0);

    painter.fill_rect(54, 1742, 972, 2, pal.glass_border);
    painter.draw_string(54, 1756, "PROV: FW_ILITEK_TDDI_TM 358761B (BLK 127584B)", pal.text1, 2);
    draw_labeled_u64_line(painter, 54, 1796, "TOUCH ACQ IDLE_G9:", tp.ap_idle_gpio9_raw as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 410, 1796, "EDGES:", tp.int9_touch_edges as u64, "", if tp.int9_touch_edges > 0 { pal.ok } else { pal.text1 });
    draw_labeled_u64_line(painter, 640, 1796, "IRQ_P:", tp.irq_touch_pkts as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 820, 1796, "POLL_P:", tp.poll_touch_pkts as u64, "", pal.accent);
    draw_labeled_u64_line(painter, 54, 1836, "PKT_OK:", tp.pkt_ok_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 270, 1836, "ERR:", tp.pkt_err_count as u64, "", if tp.pkt_err_count == 0 { pal.ok } else { pal.alert });
    draw_labeled_u64_line(painter, 470, 1836, "A3:", tp.ack_rx_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 680, 1836, "SUM:", tp.last_ack_calc_sum as u64, "", pal.accent);
    draw_labeled_u64_line(painter, 830, 1836, "ACK:", tp.last_touch_ack as u64, "", pal.text0);

    let mut tr1 = [0u8; 24];
    let mut tr2 = [0u8; 24];
    let mut tr3 = [0u8; 24];
    let mut tr_f3 = [0u8; 24];
    let mut tr_er = [0u8; 24];
    draw_kv_str(painter, 54, 1880, "A3_RAW0..7 : ", format_bytes_hex(&tp.last_ack_raw16[..8], &mut tr1), pal.text1, pal.ok);
    draw_kv_str(painter, 54, 1924, "A3_RAW8..15: ", format_bytes_hex(&tp.last_ack_raw16[8..16], &mut tr2), pal.text1, pal.ok);
    draw_kv_str(painter, 714, 1924, "F3:", format_bytes_hex(&tp.rx_f3_busy, &mut tr_f3), pal.text1, pal.accent);
    draw_kv_str(painter, 54, 1968, "A3_TAIL35..: ", format_bytes_hex(&tp.last_ack_tail8, &mut tr3), pal.text1, pal.accent);
    draw_kv_str(painter, 714, 1968, "ER:", format_bytes_hex(&tp.fail_non_a3_head, &mut tr_er), pal.text1, pal.alert);
    draw_labeled_u64_line(painter, 54, 2012, "LAST XY: X=", tp.last_x as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 350, 2012, "Y=", tp.last_y as u64, "", pal.text0);
    painter.draw_string(580, 2012, if tp.touch_down { "STATE: DOWN" } else { "STATE: UP" }, if tp.touch_down { pal.ok } else { pal.text1 }, 2);

    let targets = screen_targets(AppScreen::HardwareDiagnostics);
    let b_re = targets[0];
    let b_set = targets[1];
    painter.draw_glass_card(b_re.x as usize, b_re.y as usize, b_re.w as usize, b_re.h as usize, pal.base1, pal.ok);
    painter.draw_centered_string(b_re.x as usize, b_re.y as usize, b_re.w as usize, b_re.h as usize, "RE-RUN PROBE", pal.ok, 2);
    painter.draw_glass_card(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_set.x as usize, b_set.y as usize, b_set.w as usize, b_set.h as usize, "TOUCH TEST", pal.accent, 2);
}

unsafe fn render_display_test_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let (disp_ok, disp_mode) = telemetry_display_panel();
    painter.draw_glass_card(36, 166, 1008, 220, pal.base1, pal.glass_border);
    draw_kv_str(
        painter,
        64,
        192,
        "PANEL HW: ",
        if disp_ok { disp_mode } else { "MDSS/DSI0 HOST UNAVAILABLE" },
        pal.text1,
        if disp_ok { pal.ok } else { pal.accent },
    );
    draw_labeled_u64_line(painter, 64, 248, "ACTIVE PATTERN: ", (ui.display_pattern + 1) as u64, " / 4  (1080X2460 120HZ)", pal.ok);
    painter.draw_string(64, 304, "TAP CANVAS OR PREV / NEXT TO STEP SLIDES", pal.text1, 2);

    let targets = screen_targets(AppScreen::DisplayTest);
    let canvas = targets[0];
    let bx = canvas.x as usize;
    let by = canvas.y as usize;
    let bw = canvas.w as usize;
    let bh = canvas.h as usize;
    painter.draw_glass_card(bx, by, bw, bh, pal.base0, pal.accent);

    match ui.display_pattern % 4 {
        0 => {
            // Color Swatches with WCAG-high-contrast text
            let colors = [
                ("ACCENT PRIMARY", pal.accent, 0xFFFF_FFFFu32),
                ("SUCCESS MINT", pal.ok, 0xFF0E_0F14u32),
                ("ALERT CORAL", pal.alert, 0xFF0E_0F14u32),
                ("PURE WHITE", 0xFFFF_FFFF, 0xFF0E_0F14u32),
                ("PURE RED", 0xFFFF_0000, 0xFFFF_FFFFu32),
                ("PURE GREEN", 0xFF00_FF00, 0xFF0E_0F14u32),
                ("PURE BLUE", 0xFF00_00FF, 0xFFFF_FFFFu32),
            ];
            let sh = bh / colors.len();
            for (i, &(name, col, fg)) in colors.iter().enumerate() {
                let sy = by + 10 + i * sh;
                painter.fill_rect(bx + 20, sy, bw - 40, sh - 16, col);
                painter.draw_string(bx + 44, sy + 20, name, fg, 3);
            }
        }
        1 => {
            // Contrast Checkerboard
            let cell = 84usize;
            let cols = (bw - 24) / cell;
            let rows = (bh - 24) / cell;
            for r in 0..rows {
                for c in 0..cols {
                    let col = if (r + c) % 2 == 0 { pal.text0 } else { pal.base1 };
                    painter.fill_rect(bx + 12 + c * cell, by + 12 + r * cell, cell - 2, cell - 2, col);
                }
            }
        }
        2 => {
            // Concentric Alignment Frames + Crosshair
            for step in 0..8usize {
                let off = 24 + step * 48;
                let col = if step % 2 == 0 { pal.ok } else { pal.accent };
                painter.draw_border(bx + off, by + off, bw - off * 2, bh - off * 2, 4, col);
            }
            painter.fill_rect(bx + 20, by + bh / 2 - 2, bw - 40, 4, pal.text0);
            painter.fill_rect(bx + bw / 2 - 2, by + 20, 4, bh - 40, pal.text0);
        }
        _ => {
            // Luminance Ramp Bars
            for i in 0..16u32 {
                let shade = i * 17;
                let argb = 0xFF00_0000 | (shade << 16) | (shade << 8) | shade;
                let rh = (bh - 24) / 16;
                painter.fill_rect(bx + 12, by + 12 + (i as usize) * rh, bw - 24, rh - 2, argb);
            }
        }
    }

    let b_prev = targets[1];
    let b_next = targets[2];
    painter.draw_glass_card(b_prev.x as usize, b_prev.y as usize, b_prev.w as usize, b_prev.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_prev.x as usize, b_prev.y as usize, b_prev.w as usize, b_prev.h as usize, "< PREV PATTERN", pal.text0, 2);
    painter.draw_glass_card(b_next.x as usize, b_next.y as usize, b_next.w as usize, b_next.h as usize, pal.base1, pal.ok);
    painter.draw_centered_string(b_next.x as usize, b_next.y as usize, b_next.w as usize, b_next.h as usize, "NEXT PATTERN >", pal.ok, 2);
}

unsafe fn render_touch_test_screen(painter: &mut HardwareScreenPainter, ui: &ShellUiState) {
    let pal = ui.palette();
    let (cap_irq_cnt, cap_poll_cnt, k58_cnt, _last_src) = get_event_source_counts();
    #[cfg(not(test))]
    let tp_rep = super::super::ilitek_tddi::get_report();

    // Source-Separated Real Touch Counters Card (ZERO synthetic events in production)
    painter.draw_glass_card(36, 166, 1008, 434, pal.base1, pal.glass_border);
    #[cfg(test)]
    {
        if ui.pointer_source.is_simulated() || get_simulated_input_count() > 0 {
            painter.draw_string(64, 192, "SIMULATOR INPUT (HOST TEST - NOT HW)", pal.accent, 2);
        } else {
            painter.draw_string(64, 192, "CAPACITIVE TOUCH + K58 POINTER TEST", pal.accent, 2);
        }
    }
    #[cfg(not(test))]
    painter.draw_string(
        64,
        192,
        if tp_rep.ap_ready { "CAPACITIVE TOUCH + K58 POINTER TEST" } else { "TOUCH HW UNRESOLVED (K58 POINTER ONLY)" },
        if tp_rep.ap_ready { pal.accent } else { pal.alert },
        2,
    );

    draw_labeled_u64_line(
        painter,
        64,
        246,
        "CAPACITIVE IRQ : ",
        cap_irq_cnt as u64,
        " (GPIO9 EDGE PKTS)",
        if cap_irq_cnt > 0 { pal.ok } else { pal.text1 },
    );
    draw_labeled_u64_line(
        painter,
        64,
        294,
        "CAPACITIVE POLL: ",
        cap_poll_cnt as u64,
        " (SPI 0X83 POLLS)",
        if cap_poll_cnt > 0 { pal.ok } else { pal.text1 },
    );
    draw_labeled_u64_line(painter, 64, 342, "K58 VIRTUAL    : ", k58_cnt as u64, " (FALLBACK KEY)", pal.accent);
    draw_kv_str(painter, 64, 392, "LAST SOURCE    : ", ui.pointer_source.label(), pal.text1, pal.ok);
    draw_labeled_u64_line(painter, 64, 440, "X=", ui.pointer_x as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 220, 440, "Y=", ui.pointer_y as u64, "", pal.text0);
    draw_labeled_u64_line(painter, 380, 440, "STROKES:", ui.stroke_count as u64, "", pal.ok);
    draw_labeled_u64_line(painter, 640, 440, "PTS:", ui.sample_count as u64, "", pal.text0);
    draw_kv_str(painter, 860, 440, "", if ui.pointer_down { "DOWN" } else { "UP" }, pal.text1, if ui.pointer_down { pal.ok } else { pal.accent });
    draw_kv_str(painter, 64, 496, "STATUS         : ", ui.status_feedback, pal.text1, pal.ok);
    #[cfg(test)]
    draw_labeled_u64_line(painter, 64, 544, "SIM EVENTS(TST): ", get_simulated_input_count() as u64, " (NEVER HW)", pal.accent);

    // Interactive Canvas Area (`(36, 620, 1008, 1360)`)
    let targets = screen_targets(AppScreen::TouchTest);
    let pad = targets[0];
    painter.draw_glass_card(
        pad.x as usize,
        pad.y as usize,
        pad.w as usize,
        pad.h as usize,
        pal.base0,
        pal.accent,
    );
    painter.fill_rect(pad.x as usize + 20, (pad.y + pad.h / 2) as usize, pad.w as usize - 40, 1, pal.glass_border);
    painter.fill_rect((pad.x + pad.w / 2) as usize, pad.y as usize + 20, 1, pad.h as usize - 40, pal.glass_border);
    painter.draw_string(pad.x as usize + 32, pad.y as usize + 28, "INTERACTIVE STROKE PAD (36..1044 X 620..1980)", pal.text1, 2);

    if ui.recent_count == 0 {
        painter.draw_string(pad.x as usize + 120, pad.y as usize + 620, "TOUCH OR SIMULATE STROKE TO DRAW", pal.text0, 2);
        painter.draw_string(pad.x as usize + 120, pad.y as usize + 670, "ZERO SYNTHETIC DATA IN PRODUCTION", pal.ok, 2);
    } else {
        for i in 0..ui.recent_count {
            let (px, py, src, connected) = ui.recent_pts[i];
            let clamped_x = core::cmp::min(px as usize, HANOIP_PANEL_WIDTH - 48).max(52);
            let clamped_y = core::cmp::min(py as usize, (pad.y + pad.h - 40) as usize).max((pad.y + 160) as usize);
            let col = if src == PointerSource::CapacitiveIrq { pal.ok } else { pal.accent };
            if connected && i + 1 < ui.recent_count {
                let (nx, ny, _, _) = ui.recent_pts[i + 1];
                let ncx = core::cmp::min(nx as usize, HANOIP_PANEL_WIDTH - 48).max(52);
                let ncy = core::cmp::min(ny as usize, (pad.y + pad.h - 40) as usize).max((pad.y + 160) as usize);
                painter.draw_line_segment(clamped_x, clamped_y, ncx, ncy, 8, col);
            }
            let sz = if i == 0 { 26 } else { 12 };
            painter.fill_rect(clamped_x - sz / 2, clamped_y - sz / 2, sz, sz, col);
        }
        let (lx, ly, lsrc, _) = ui.recent_pts[0];
        let hdr_lbl = if lsrc.is_simulated() { "LAST SIM SRC   : " } else { "LAST FINGER SRC: " };
        draw_kv_str(painter, pad.x as usize + 32, pad.y as usize + 74, hdr_lbl, lsrc.label(), pal.text1, if lsrc.is_simulated() { pal.accent } else { pal.ok });
        draw_labeled_u64_line(painter, pad.x as usize + 32, pad.y as usize + 114, "LAST X=", lx as u64, "", pal.text0);
        draw_labeled_u64_line(painter, pad.x as usize + 280, pad.y as usize + 114, "LAST Y=", ly as u64, "", pal.text0);
    }

    let b_clr = targets[1];
    let b_diag = targets[2];
    painter.draw_glass_card(b_clr.x as usize, b_clr.y as usize, b_clr.w as usize, b_clr.h as usize, pal.base1, pal.glass_border);
    painter.draw_centered_string(b_clr.x as usize, b_clr.y as usize, b_clr.w as usize, b_clr.h as usize, "CLEAR PAD", pal.text0, 2);
    painter.draw_glass_card(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, pal.base1, pal.accent);
    painter.draw_centered_string(b_diag.x as usize, b_diag.y as usize, b_diag.w as usize, b_diag.h as usize, "DIAGNOSTICS", pal.accent, 2);
}

pub unsafe fn render_screen_frame(
    painter: &mut HardwareScreenPainter,
    uptime_sec: u32,
    timer_live: bool,
    ui: &ShellUiState,
) {
    let pal = ui.palette();
    painter.fill_rect(0, 0, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT, pal.base0);
    render_status_bar(painter, uptime_sec, timer_live, ui);
    render_page_header(painter, ui);

    match ui.screen {
        AppScreen::Home => render_home_screen(painter, ui),
        AppScreen::QuickSettings => render_quick_settings_screen(painter, ui),
        AppScreen::Settings => render_settings_screen(painter, ui),
        AppScreen::AboutDevice => render_about_screen(painter, ui, uptime_sec),
        AppScreen::HardwareDiagnostics => render_hardware_diagnostics_screen(painter, ui),
        AppScreen::DisplayTest => render_display_test_screen(painter, ui),
        AppScreen::TouchTest => render_touch_test_screen(painter, ui),
    }

    render_bottom_nav(painter, ui);
    render_focus_outline(painter, ui);
    draw_virtual_pointer(painter, ui);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRefreshKind {
    None,
    StatusBarOnly,
    FullFrame,
}

pub fn should_refresh_display(
    screen: AppScreen,
    first_frame: bool,
    ui_dirty: bool,
    timer_changed: bool,
    second_changed: bool,
    diag_changed: bool,
) -> DisplayRefreshKind {
    let diag_refresh = screen == AppScreen::HardwareDiagnostics && second_changed && diag_changed;
    if first_frame || ui_dirty || timer_changed || diag_refresh {
        DisplayRefreshKind::FullFrame
    } else if second_changed {
        DisplayRefreshKind::StatusBarOnly
    } else {
        DisplayRefreshKind::None
    }
}

/// Shared harness event dispatcher used identically by hardware loop and host emulator tests.
pub fn dispatch_harness_event(ui: &mut ShellUiState, ev: KernelTouchPoint) -> bool {
    match ev.id {
        CAPACITIVE_TOUCH_ID | CAPACITIVE_POLL_TAG_ID => {
            let src = if ev.id == CAPACITIVE_TOUCH_ID {
                PointerSource::CapacitiveIrq
            } else {
                PointerSource::CapacitivePoll
            };
            let kind = match ev.action {
                KernelTouchAction::Down => PointerKind::Down,
                KernelTouchAction::Move => PointerKind::Move,
                KernelTouchAction::Up => PointerKind::Up,
                KernelTouchAction::Cancel => PointerKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != PointerKind::Move || moved_enough {
                handle_pointer_event(ui, PointerEvent { x: ev.x, y: ev.y, kind }, src);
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
                KernelTouchAction::Down => PointerKind::Down,
                KernelTouchAction::Move => PointerKind::Move,
                KernelTouchAction::Up => PointerKind::Up,
                KernelTouchAction::Cancel => PointerKind::Cancel,
            };
            let moved_enough = ev.x.abs_diff(ui.pointer_x) >= 3 || ev.y.abs_diff(ui.pointer_y) >= 3;
            if kind != PointerKind::Move || moved_enough {
                handle_pointer_event(
                    ui,
                    PointerEvent { x: ev.x, y: ev.y, kind },
                    PointerSource::SimulatedInput,
                );
                return true;
            }
            false
        }
        K58_EVENT_SHORT_NEXT_ID => {
            let targets = screen_targets(ui.screen);
            if !targets.is_empty() {
                ui.focus_idx = (ui.focus_idx + 1) % targets.len();
                let (nx, ny) = focus_center(ui.screen, ui.focus_idx);
                ui.status_feedback = targets[ui.focus_idx].label;
                handle_pointer_event(
                    ui,
                    PointerEvent { x: nx, y: ny, kind: PointerKind::Move },
                    PointerSource::K58Virtual,
                );
                return true;
            }
            false
        }
        K58_EVENT_LONG_TAP_ID => {
            let (px, py) = (ui.pointer_x, ui.pointer_y);
            handle_pointer_event(
                ui,
                PointerEvent { x: px, y: py, kind: PointerKind::Down },
                PointerSource::K58Virtual,
            );
            handle_pointer_event(
                ui,
                PointerEvent { x: px, y: py, kind: PointerKind::Up },
                PointerSource::K58Virtual,
            );
            true
        }
        _ => false,
    }
}

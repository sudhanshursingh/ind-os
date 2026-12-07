#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    find_target_by_action, render_screen_title, render_text_keyboard, render_viewport_footer,
};
use crate::ui::companion::LEARN_APP_LABELS;
use crate::ui::components::{
    draw_elevated_card, draw_pill_badge, draw_pill_button, draw_rounded_ring, draw_string_aa,
    fill_rounded_rect, ButtonRole, PixelSurface,
};
use crate::ui::font::{measure_str_px, prop_cell_height_px};
use crate::ui::notifications::AisSafetyMode;
use crate::ui::surfaces::{
    draw_ambient_orb, draw_capsule_switch, draw_companion_orb, draw_progress_bar,
    draw_search_input, draw_text_clipped_aa, fill_rounded_gradient_v, lerp_color,
};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, RADIUS_L, RADIUS_M, SCREEN_MARGIN_X,
};

fn format_u32_buf<'a>(val: u32, prefix: &'a str, suffix: &str, buf: &'a mut [u8; 48]) -> &'a str {
    let mut p = 0usize;
    for &b in prefix.as_bytes() {
        if p < buf.len() {
            buf[p] = b;
            p += 1;
        }
    }
    let mut tmp = [0u8; 12];
    let mut tlen = 0usize;
    let mut n = val;
    if n == 0 {
        tmp[0] = b'0';
        tlen = 1;
    } else {
        while n > 0 && tlen < tmp.len() {
            tmp[tlen] = b'0' + (n % 10) as u8;
            tlen += 1;
            n /= 10;
        }
    }
    while tlen > 0 && p < buf.len() {
        tlen -= 1;
        buf[p] = tmp[tlen];
        p += 1;
    }
    for &b in suffix.as_bytes() {
        if p < buf.len() {
            buf[p] = b;
            p += 1;
        }
    }
    core::str::from_utf8(&buf[..p]).unwrap_or(prefix)
}

pub(super) fn render_companion_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    _snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().caption_scale().max(2);
    let ais_killed = ui.notifications.ais_mode == AisSafetyMode::Killed;

    // Subtle upper ambient wash behind Companion hero (`y = 104..384`, clears Status Bar)
    let (top_wash, _, orb_col) = pal.ambient_header_stops(ui.current_local_hour());
    super::super::surfaces::fill_gradient_v(surf, 0, crate::ui::tokens::MAIN_CANVAS_Y, HANOIP_WIDTH, 280, top_wash, pal.base0);
    draw_ambient_orb(surf, 890, 230, 126, orb_col, top_wash, 14);

    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("On-device actions & local privacy intelligence"),
        ui,
        pal,
    );

    if let Some((idx, t)) = find_target_by_action(
        targets,
        UiAction::OpenApp(crate::ui::app_runtime::AppSlot::WhyExplorer),
    ) {
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            "Privacy Log",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    // Companion Identity & Runtime Card in Liquid Glass (y = 200..308)
    let c_glass = crate::ui::surfaces::GlassMaterial::card(pal, 1);
    let hero_top = lerp_color(crate::ui::components::mix_rgb(c_glass.base_tint, pal.base0, c_glass.tint_alpha as u32), pal.accent_soft, 280);
    crate::ui::surfaces::draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 200, CONTENT_W, 108, RADIUS_L, &c_glass, 0, 0, if ui.motion.tab.active { 700 } else { 0 }, pal.base0);
    let pulse = if ui.motion.tab.active {
        920
    } else if ui.motion.is_animating(ui.last_mono_ms) {
        600
    } else {
        260
    };
    draw_companion_orb(surf, SCREEN_MARGIN_X + 58, 254, 30, pulse, !ais_killed, pal);

    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 108,
        220,
        540,
        if ais_killed { "AIS Paused by Kill Switch" } else { "Ind OS Intent Engine Active" },
        pal.text0,
        Some(hero_top),
        3,
    );
    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 108,
        262,
        620,
        if ui.companion.local_model_loaded {
            "On-device neural runtime mounted"
        } else {
            "System actions ready  |  Local model slot open"
        },
        pal.text1,
        Some(hero_top),
        2,
    );
    let mode_lbl = if ais_killed { "Paused" } else { "Local" };
    let mode_bg = if ais_killed { pal.alert_soft() } else { pal.success_soft() };
    let mode_fg = if ais_killed { pal.alert } else { pal.ok };
    draw_pill_badge(surf, 896, 232, 42, mode_lbl, mode_bg, mode_fg, 2);

    // Prompt Input Row (y = 324..408)
    if let Some((_, qt)) = find_target_by_action(targets, UiAction::CompanionToggleKeyboard) {
        let q = ui.companion.query_str();
        draw_search_input(
            surf,
            qt.x as usize,
            qt.y as usize,
            qt.w as usize,
            qt.h as usize,
            q,
            "Type or tap a quick command below...",
            ui.companion.keyboard_open,
            pal,
        );
    }
    if let Some((idx, ask_t)) = find_target_by_action(targets, UiAction::CompanionSubmit) {
        draw_pill_button(
            surf,
            ask_t.x as usize,
            ask_t.y as usize,
            ask_t.w as usize,
            ask_t.h as usize,
            RADIUS_M,
            "Run",
            ButtonRole::Primary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, clr_t)) = find_target_by_action(targets, UiAction::CompanionClear) {
        draw_pill_button(
            surf,
            clr_t.x as usize,
            clr_t.y as usize,
            clr_t.w as usize,
            clr_t.h as usize,
            RADIUS_M,
            "Clear",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }

    // Liquid Glass Companion Response Bubble (y = 428..678) with typing-dot feedback on submit
    let resp_glass = crate::ui::surfaces::GlassMaterial::card(pal, 0);
    let resp_top = crate::ui::components::mix_rgb(resp_glass.base_tint, pal.base0, resp_glass.tint_alpha as u32);
    crate::ui::surfaces::draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 428, CONTENT_W, 248, RADIUS_L, &resp_glass, 0, 0, 0, pal.base0);
    draw_rounded_ring(surf, SCREEN_MARGIN_X, 428, CONTENT_W, 248, RADIUS_L, 1, pal.border_subtle);
    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 28,
        452,
        CONTENT_W - 180,
        ui.companion.response_title,
        pal.cyan,
        Some(resp_top),
        3,
    );
    if ui.motion.tab.active && !ui.settings.reduced_motion() {
        let dot_phase = (ui.motion.tab.progress_permille / 250) as usize;
        for di in 0..3usize {
            let active_dot = di == (dot_phase % 3);
            fill_rounded_rect(
                surf,
                SCREEN_MARGIN_X + CONTENT_W - 92 + di * 22,
                464,
                12,
                12,
                6,
                if active_dot { pal.cyan } else { pal.border_subtle },
            );
        }
    }
    let detail = ui.companion.response_detail_str();
    let split = if detail.len() <= 54 {
        detail.len()
    } else {
        detail.as_bytes()[..54]
            .iter()
            .rposition(|&b| b == b' ')
            .filter(|&pos| pos >= 20)
            .unwrap_or(54)
    };
    draw_text_clipped_aa(
        surf,
        SCREEN_MARGIN_X + 28,
        504,
        CONTENT_W - 56,
        &detail[..split],
        pal.text0,
        Some(resp_top),
        2,
    );
    if detail.len() > split {
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            538,
            CONTENT_W - 56,
            detail[split..].trim_start(),
            pal.text1,
            Some(resp_top),
            2,
        );
    }
    if let Some((idx, ft)) = find_target_by_action(targets, UiAction::CompanionRunFollowUp) {
        let follow_lbl = ui
            .companion
            .follow_up_app_idx
            .and_then(|ai| LEARN_APP_LABELS.get(ai).copied())
            .unwrap_or("Open");
        let mut fbuf = [0u8; 40];
        let mut p = 0usize;
        for chunk in [b"Open ".as_slice(), follow_lbl.as_bytes()] {
            let n = chunk.len().min(fbuf.len() - p);
            fbuf[p..p + n].copy_from_slice(&chunk[..n]);
            p += n;
        }
        let f_s = core::str::from_utf8(&fbuf[..p]).unwrap_or("Open");
        draw_pill_button(
            surf,
            ft.x as usize,
            ft.y as usize,
            ft.w as usize,
            ft.h as usize,
            RADIUS_M,
            f_s,
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    // Quick Action Command Chips (y = 700..892)
    draw_string_aa(surf, SCREEN_MARGIN_X, 696, "Quick System Actions", pal.text1, pal.base0, 2);
    for (idx, &t) in targets.iter().enumerate() {
        if matches!(t.action, UiAction::CompanionPreset(_)) {
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                RADIUS_M,
                t.label,
                ButtonRole::Secondary,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    if ui.companion.keyboard_open {
        // Compact Learning summary strip while keyboard is open
        draw_elevated_card(surf, SCREEN_MARGIN_X, 944, CONTENT_W, 132, RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 24,
            966,
            "On-Device Learning",
            pal.text0,
            pal.base1,
            2,
        );
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 24,
            1004,
            ui.learner.last_event_summary,
            pal.text1,
            pal.base1,
            2,
        );
        render_text_keyboard(surf, ui, targets, pal);
    } else {
        // Full Privacy-First Local Behavior Learning Dashboard (y = 944..1830)
        draw_elevated_card(
            surf,
            SCREEN_MARGIN_X,
            944,
            CONTENT_W,
            664,
            RADIUS_L,
            pal.base1,
            false,
            false,
            pal,
        );
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            972,
            "Personal Learning (Local Only)",
            pal.text0,
            pal.base1,
            3,
        );
        draw_text_clipped_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1018,
            640,
            "Adapts frequent apps on device. Never inspects messages or uploads data.",
            pal.text1,
            Some(pal.base1),
            2,
        );
        if let Some((idx, tog)) = find_target_by_action(targets, UiAction::LearnerToggleEnable) {
            let knob = if ui.learner.enabled { 1000 } else { 0 };
            let _ = (idx, cap, k_focus);
            draw_capsule_switch(
                surf,
                tog.x as usize + tog.w as usize - 136,
                tog.y as usize + 8,
                116,
                56,
                ui.learner.enabled,
                knob,
                pal,
            );
            let lbl = if ui.learner.enabled { "On" } else { "Opt In" };
            let lw = measure_str_px(lbl, 2);
            let th = prop_cell_height_px(2);
            draw_string_aa(
                surf,
                tog.x as usize + tog.w as usize - 150 - lw,
                tog.y as usize + tog.h as usize / 2 - th / 2,
                lbl,
                if ui.learner.enabled { pal.ok } else { pal.text1 },
                pal.base1,
                2,
            );
        }

        if let Some((idx, pt)) = find_target_by_action(targets, UiAction::LearnerTogglePause) {
            draw_pill_button(
                surf,
                pt.x as usize,
                pt.y as usize,
                pt.w as usize,
                pt.h as usize,
                RADIUS_M,
                if ui.learner.paused { "Resume Learning" } else { "Pause Learning" },
                ButtonRole::Secondary,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
        if let Some((idx, ct)) = find_target_by_action(targets, UiAction::LearnerClearAll) {
            draw_pill_button(
                surf,
                ct.x as usize,
                ct.y as usize,
                ct.w as usize,
                ct.h as usize,
                RADIUS_M,
                "Clear Learned Data",
                ButtonRole::Destructive,
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }

        // Inspectable counts & top apps bars
        let mut eb = [0u8; 48];
        let ev_s = format_u32_buf(ui.learner.total_events, "Recorded local events: ", "", &mut eb);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1184, ev_s, pal.text0, pal.base1, 2);
        let dom_lbl = if ui.learner.total_events > 0 {
            ui.learner.dominant_period().label()
        } else {
            "Not sampled yet"
        };
        let mut pb = [0u8; 48];
        let mut pp = 0usize;
        for chunk in [b"Most active period: ".as_slice(), dom_lbl.as_bytes()] {
            let n = chunk.len().min(pb.len() - pp);
            pb[pp..pp + n].copy_from_slice(&chunk[..n]);
            pp += n;
        }
        draw_string_aa(
            surf,
            560,
            1184,
            core::str::from_utf8(&pb[..pp]).unwrap_or(""),
            pal.text1,
            pal.base1,
            2,
        );

        let top4 = ui.learner.top_app_indices();
        let max_c = ui.learner.app_opens[top4[0]].max(1) as u32;
        for (row, &app_i) in top4.iter().enumerate() {
            let ry = 1236 + row * 82;
            let name = LEARN_APP_LABELS[app_i];
            let cnt = ui.learner.app_opens[app_i];
            let mut cb = [0u8; 48];
            let cnt_s = format_u32_buf(cnt as u32, "", " opens", &mut cb);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, ry, CONTENT_W - 56, 66, 16, pal.surface_alt);
            draw_string_aa(surf, SCREEN_MARGIN_X + 48, ry + 16, name, pal.text0, pal.surface_alt, 2);
            let cw = measure_str_px(cnt_s, 2);
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + CONTENT_W - 76 - cw,
                ry + 16,
                cnt_s,
                pal.cyan,
                pal.surface_alt,
                2,
            );
            let pct_p = if ui.learner.total_events > 0 {
                ((cnt as u32 * 1000) / max_c).clamp(40, 1000)
            } else {
                0
            };
            draw_progress_bar(surf, SCREEN_MARGIN_X + 280, ry + 26, 420, 12, pct_p, pal.accent, pal.base1);
        }

        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            1564,
            ui.learner.last_event_summary,
            pal.text1,
            pal.base1,
            2,
        );

        // Lower Companion Privacy & On-Device Runtime Card (`y = 1632..2188`)
        let priv_top = pal.surface_elevated();
        fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1632, CONTENT_W, 556, RADIUS_L, priv_top, pal.base1);
        draw_rounded_ring(surf, SCREEN_MARGIN_X, 1632, CONTENT_W, 556, RADIUS_L, 1, pal.hairline());
        draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 1666, 36, "PRIVACY", pal.success_soft(), pal.ok, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 184, 1666, "Companion Runtime Guarantees", pal.text0, priv_top, 3);
        let bullets = [
            "1. All intents map directly to real Ind OS apps and system settings.",
            "2. Local behavior learning is opt-in and never reads message text or keys.",
            "3. Engaging AIS Kill Switch immediately pauses Companion & revokes AI scope.",
            if ui.companion.local_model_loaded {
                "4. On-device model mounted; offline responses remain deterministic."
            } else {
                "4. System commands active now; on-device model runtime slot stays open."
            },
        ];
        for (bi, &b_txt) in bullets.iter().enumerate() {
            let by = 1748 + bi * 84;
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, by, CONTENT_W - 56, 66, 16, pal.surface_alt);
            draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 48, by + 18, CONTENT_W - 96, b_txt, pal.text1, Some(pal.surface_alt), 2);
        }
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            2116,
            "Learned counts stay on device and can be paused or wiped at any time.",
            pal.cyan,
            pal.base1,
            2,
        );
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

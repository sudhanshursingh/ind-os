#![forbid(unsafe_code)]

use super::layout_apps_media::store_pkg_matches;
use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    find_target_by_action, find_target_by_action_and_label, render_screen_title,
    render_text_keyboard, render_viewport_footer,
};
use crate::ui::app_runtime::AppSlot;
use crate::ui::camera::{CameraMode, CAM_THUMB_H, CAM_THUMB_W};
use crate::ui::components::{
    apply_press_scale, draw_elevated_card, draw_line_segment, draw_pill_badge, draw_pill_button,
    draw_rounded_ring, draw_string_aa, draw_string_centered_aa, fill_rounded_rect, mix_rgb,
    ButtonRole, PixelSurface,
};
use crate::ui::font::{draw_app_icon, measure_str_px, AppIconKind};
use crate::ui::messages::{MessagesView, MsgDeliveryState, MsgField, MAX_MESSAGES};
use crate::ui::music::{MusicPlaylistFilter, MusicTab};
use crate::ui::phone::{PhoneAppState, PhoneTab};
use crate::ui::store::{
    StoreCategory, StoreTab, IPK_PERM_AUDIO, IPK_PERM_CAMERA, IPK_PERM_LOCATION, IPK_PERM_NETWORK,
    IPK_PERM_STORAGE, MAX_STORE_PACKAGES,
};
use crate::ui::surfaces::{
    draw_ambient_orb, draw_arc_ring, draw_camera_aperture_art, draw_circle_ring,
    draw_editorial_empty_state, draw_liquid_glass_rect, draw_liquid_slider, draw_loading_skeleton,
    draw_search_input, draw_store_package_artwork, draw_text_clipped_aa, draw_waveform_bars,
    fill_circle, fill_rounded_gradient_v, lerp_color, EmptyEmblemKind, GlassMaterial,
};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, RADIUS_L, RADIUS_M, SCREEN_MARGIN_X,
};

fn fmt_mmss_u16(sec: u16, buf: &mut [u8; 8]) -> &str {
    let m = (sec / 60).min(99);
    let s = sec % 60;
    buf[0] = b'0' + (m / 10) as u8;
    buf[1] = b'0' + (m % 10) as u8;
    buf[2] = b':';
    buf[3] = b'0' + (s / 10) as u8;
    buf[4] = b'0' + (s % 10) as u8;
    core::str::from_utf8(&buf[..5]).unwrap_or("00:00")
}

#[allow(dead_code)]
fn fmt_i16_dbm(val: i16, buf: &mut [u8; 16]) -> &str {
    let mut pos = 0usize;
    let mut n = if val < 0 {
        buf[0] = b'-';
        pos = 1;
        (-val) as u16
    } else {
        val as u16
    };
    let mut d = [0u8; 6];
    let mut dl = 0usize;
    if n == 0 {
        d[0] = b'0';
        dl = 1;
    } else {
        while n > 0 && dl < d.len() {
            d[dl] = b'0' + (n % 10) as u8;
            dl += 1;
            n /= 10;
        }
    }
    while dl > 0 && pos < buf.len() {
        dl -= 1;
        buf[pos] = d[dl];
        pos += 1;
    }
    for &b in b" dBm" {
        if pos < buf.len() {
            buf[pos] = b;
            pos += 1;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

pub(super) fn perm_bit_label(bit: u16) -> &'static str {
    match bit {
        IPK_PERM_STORAGE => "Storage Access (Read/Write Packages)",
        IPK_PERM_AUDIO => "Audio Output Access",
        IPK_PERM_LOCATION => "Approximate Location",
        IPK_PERM_NETWORK => "Local Network & Sockets",
        IPK_PERM_CAMERA => "Camera Sensor Frame Read",
        _ => "Unknown Permission",
    }
}

pub(super) fn perm_bit_short(bit: u16) -> &'static str {
    match bit {
        IPK_PERM_STORAGE => "Storage",
        IPK_PERM_AUDIO => "Audio",
        IPK_PERM_LOCATION => "Location",
        IPK_PERM_NETWORK => "Network",
        IPK_PERM_CAMERA => "Camera",
        _ => "Perm",
    }
}

fn cam_rgb565_to_rgb888(c: u16) -> u32 {
    let r = (((c >> 11) & 0x1F) as u32 * 255) / 31;
    let g = (((c >> 5) & 0x3F) as u32 * 255) / 63;
    let b = ((c & 0x1F) as u32 * 255) / 31;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

fn draw_initials_avatar<S: PixelSurface + ?Sized>(
    surf: &mut S,
    cx: usize,
    cy: usize,
    r: usize,
    name: &str,
    accent: u32,
    pal: &ThemePalette,
) {
    let bg = lerp_color(pal.base1, accent, 420);
    fill_circle(surf, cx, cy, r, bg);
    draw_circle_ring(surf, cx, cy, r, 2, lerp_color(bg, accent, 600));
    let mut ib = [0u8; 2];
    let b0 = name.as_bytes().first().copied().unwrap_or(b'?').to_ascii_uppercase();
    ib[0] = if b0.is_ascii_alphanumeric() { b0 } else { b'#' };
    let init_s = core::str::from_utf8(&ib[..1]).unwrap_or("?");
    let iw = measure_str_px(init_s, 3);
    draw_string_aa(surf, cx.saturating_sub(iw / 2), cy.saturating_sub(18), init_s, pal.text0, bg, 3);
}

/// Transformed Music Player with real PCM ring spectrum visualizer & expressive artwork.
pub(super) fn render_music_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().body_scale().min(3);

    let route_sub = if snap.audio_hw_path.is_pcm_ready() || ui.audio_svc.hw_path == crate::ui::audio_service::AudioHardwarePath::Unavailable {
        if snap.wired_headset_present {
            "Wired Headphones"
        } else {
            ui.audio_svc.hw_path.consumer_label()
        }
    } else {
        ui.audio_svc.hw_path.consumer_label()
    };
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some(route_sub),
        ui,
        pal,
    );

    // Tabs (`Now Playing`, `Library`, `Playlists`, `Queue`)
    for (lbl, tab) in [
        ("Now Playing", MusicTab::NowPlaying),
        ("Library", MusicTab::Library),
        ("Playlists", MusicTab::Playlists),
        ("Queue", MusicTab::Queue),
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::MusicSetTab(tab)) {
            let active = ui.music.tab == tab;
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                34,
                lbl,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    match ui.music.tab {
        MusicTab::NowPlaying => {
            let cur = ui.music.current_track();
            let art_glass = GlassMaterial::card(pal, 1);
            let art_bg = mix_rgb(art_glass.base_tint, pal.base0, art_glass.tint_alpha as u32);
            draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 636, RADIUS_L, &art_glass, 0, 0, if ui.music.is_playing { 1200 } else { 0 }, pal.base0);
            if ui.music.is_playing {
                draw_rounded_ring(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 636, RADIUS_L, 2, pal.cyan);
            }

            // Living Vinyl Disc Artwork Canvas (`cx = 540, cy = 468`)
            let art_cx = HANOIP_WIDTH / 2;
            let art_cy = 468usize;
            let art_tint = match cur.map(|t| t.id % 3) {
                Some(1) => pal.saffron,
                Some(2) => pal.ok,
                _ => pal.cyan,
            };
            draw_ambient_orb(surf, art_cx, art_cy, 152, art_tint, art_bg, 12);
            let disc_bg = lerp_color(pal.base0, art_tint, 180);
            fill_circle(surf, art_cx, art_cy, 112, disc_bg);
            let spin_arc = if ui.music.is_playing {
                320 + (((snap.monotonic_ms / 16) % 600) as u32)
            } else {
                260
            };
            draw_arc_ring(surf, art_cx, art_cy, 112, 4, spin_arc, art_tint, disc_bg);
            draw_circle_ring(surf, art_cx, art_cy, 74, 2, pal.border_subtle);
            fill_circle(surf, art_cx, art_cy, 24, if ui.music.is_playing { art_tint } else { pal.text1 });

            // Status / Format Pill top-left of card
            let fmt_lbl = cur.map(|t| t.format.label()).unwrap_or("Built-in Audio");
            draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 322, 34, fmt_lbl, pal.surface_alt, pal.cyan, 2);
            if let Some(tr) = cur {
                if tr.favorite {
                    draw_pill_badge(surf, 854, 322, 34, "Favorite", pal.saffron_soft, pal.saffron, 2);
                }
            }

            // Track Metadata
            let title = cur.map(|t| t.title_str()).unwrap_or("No Track Selected");
            let artist = cur.map(|t| t.artist_str()).unwrap_or("Ind OS Audio");
            draw_string_centered_aa(surf, 64, 600, 952, 46, title, pal.text0, art_bg, 4);
            draw_string_centered_aa(surf, 64, 654, 952, 32, artist, pal.text1, art_bg, 2);

            // Real-time 8-band stereo audio visualizer fed from `snap.audio_spectrum_bands`
            draw_waveform_bars(
                surf,
                140,
                716,
                800,
                168,
                &snap.audio_spectrum_bands,
                pal.cyan,
                art_tint,
                ui.music.is_playing,
                pal,
            );
            let st_txt = if let Some(err) = ui.music.last_error {
                err
            } else if ui.music.is_playing {
                "Playing live audio output"
            } else if ui.music.is_paused {
                "Paused | Tap Play to resume"
            } else {
                "Audio idle | Tap Play or pick a track"
            };
            draw_string_centered_aa(surf, 64, 892, 952, 28, st_txt, if ui.music.last_error.is_some() { pal.warn } else { pal.text1 }, art_bg, 2);

            // Interactive Liquid Slider & Seek Row (`y = 948..1056`)
            let pos_s = ui.music.position_sec;
            let dur_s = cur.map(|t| t.duration_sec.max(1)).unwrap_or(1);
            let mut pb = [0u8; 8];
            let mut db = [0u8; 8];
            let pct_val = ((pos_s as u32 * 100) / (dur_s as u32)).min(100) as u8;
            draw_string_aa(surf, 216, 952, fmt_mmss_u16(pos_s, &mut pb), pal.text1, pal.base0, 2);
            let ds = fmt_mmss_u16(dur_s, &mut db);
            let dw = measure_str_px(ds, 2);
            draw_string_aa(surf, 864 - dw, 952, ds, pal.text1, pal.base0, 2);
            draw_liquid_slider(surf, 216, 992, 648, 36, pct_val, "", "", ui.music.is_playing, pal);

            for (act, lbl) in [(UiAction::MusicSeekDelta(-10), "-10s"), (UiAction::MusicSeekDelta(10), "+10s")] {
                if let Some((idx, st)) = find_target_by_action(targets, act) {
                    draw_pill_button(surf, st.x as usize, st.y as usize, st.w as usize, st.h as usize, 34, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // Sculpted Transport Controls (`y = 1084..1228`)
            for (act, lbl, role) in [
                (UiAction::MusicPrev, "Prev", ButtonRole::Secondary),
                (UiAction::MusicPlayPause, if ui.music.is_playing { "Pause" } else { "Play" }, ButtonRole::Primary),
                (UiAction::MusicNext, "Next", ButtonRole::Secondary),
                (UiAction::MusicStop, "Stop", ButtonRole::Destructive),
            ] {
                if let Some((idx, bt)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf,
                        bt.x as usize,
                        bt.y as usize,
                        bt.w as usize,
                        bt.h as usize,
                        36,
                        lbl,
                        role,
                        cap == Some(idx),
                        k_focus == Some(idx),
                        if act == UiAction::MusicPlayPause { 3 } else { 2 },
                        pal,
                    );
                }
            }

            // Mode Chips & Tools (`y = 1260..1492`)
            let fav_on = cur.map(|t| t.favorite).unwrap_or(false);
            for (act, lbl, on) in [
                (UiAction::MusicToggleFavorite, if fav_on { "Favorited" } else { "Favorite" }, fav_on),
                (UiAction::MusicCycleRepeat, ui.music.repeat.label(), ui.music.repeat != crate::ui::music::RepeatMode::Off),
                (UiAction::MusicToggleShuffle, if ui.music.shuffle { "Shuffle: On" } else { "Shuffle: Off" }, ui.music.shuffle),
            ] {
                if let Some((idx, mt)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf,
                        mt.x as usize,
                        mt.y as usize,
                        mt.w as usize,
                        mt.h as usize,
                        RADIUS_M,
                        lbl,
                        if on { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }
            for (act, lbl) in [
                (UiAction::MusicScanMedia, "Scan Local Audio"),
                (UiAction::OpenSettingsCategory(crate::ui::settings_store::SettingsCategory::Audio), "Audio Settings"),
            ] {
                if let Some((idx, ut)) = find_target_by_action(targets, act) {
                    draw_pill_button(surf, ut.x as usize, ut.y as usize, ut.w as usize, ut.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // Up Next Queue & Hardware Audio Output Summary (`y = 1528..2192`)
            let q_glass = GlassMaterial::card(pal, 0);
            let q_top = mix_rgb(q_glass.base_tint, pal.base0, q_glass.tint_alpha as u32);
            draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 1528, CONTENT_W, 664, RADIUS_L, &q_glass, 0, 0, 0, pal.base0);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 1560, 34, "OUTPUT", pal.accent_soft, pal.cyan, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 168, 1560, snap.audio_hw_path.consumer_label(), pal.text0, q_top, 2);
            surf.fill_rect(SCREEN_MARGIN_X + 28, 1618, CONTENT_W - 56, 1, pal.border_subtle);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1640, "Up Next in Library", pal.text0, pal.base1, sc);
            let cur_id = cur.map(|t| t.id).unwrap_or(0);
            let mut shown_q = 0usize;
            for tr in ui.music.tracks.iter() {
                if !tr.active || tr.id == cur_id || shown_q >= 3 {
                    continue;
                }
                let qy = 1704 + shown_q * 116;
                fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, qy, CONTENT_W - 56, 98, 20, pal.surface_alt);
                draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 52, qy + 18, 640, tr.title_str(), pal.text0, Some(pal.surface_alt), 2);
                draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 52, qy + 54, 640, tr.artist_str(), pal.text1, Some(pal.surface_alt), 2);
                let mut qb = [0u8; 8];
                let qd = fmt_mmss_u16(tr.duration_sec, &mut qb);
                let qdw = measure_str_px(qd, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + CONTENT_W - 60 - qdw, qy + 34, qd, pal.cyan, pal.surface_alt, 2);
                shown_q += 1;
            }
            if shown_q == 0 {
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1732, "Tap Library or Queue tab to browse and queue audio tracks.", pal.text1, pal.base1, 2);
            }
            draw_text_clipped_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                2112,
                CONTENT_W - 56,
                if ui.music.is_playing {
                    "Live stereo spectrum driven directly from mixed PCM samples."
                } else {
                    "Spectrum stays at zero idle when playback is stopped."
                },
                pal.cyan,
                Some(pal.base1),
                2,
            );
        }
        MusicTab::Library | MusicTab::Playlists | MusicTab::Queue => {
            if let Some((idx, st)) = find_target_by_action(targets, UiAction::MusicScanMedia) {
                draw_pill_button(surf, st.x as usize, st.y as usize, st.w as usize, st.h as usize, RADIUS_M, "Scan Local Audio", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if ui.music.tab == MusicTab::Playlists {
                if let Some((idx, pf)) = find_target_by_action(targets, UiAction::MusicCyclePlaylist) {
                    draw_pill_button(surf, pf.x as usize, pf.y as usize, pf.w as usize, pf.h as usize, RADIUS_M, ui.music.playlist_filter.label(), ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            } else if let Some((idx, np)) = find_target_by_action(targets, UiAction::MusicSetTab(MusicTab::NowPlaying)) {
                draw_pill_button(surf, np.x as usize, np.y as usize, np.w as usize, np.h as usize, RADIUS_M, "Now Playing", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            let cur_id = ui.music.current_track().map(|t| t.id).unwrap_or(0);
            let mut rendered = 0usize;
            for tr in ui.music.tracks.iter() {
                if !tr.active {
                    continue;
                }
                if ui.music.tab == MusicTab::Playlists {
                    let ok = match ui.music.playlist_filter {
                        MusicPlaylistFilter::AllTracks => true,
                        MusicPlaylistFilter::Favorites => tr.favorite,
                        MusicPlaylistFilter::IndFsMedia => tr.from_indfs,
                    };
                    if !ok {
                        continue;
                    }
                }
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::MusicSelectTrack(tr.id)) {
                    let is_sel = tr.id == cur_id;
                    let bg = if is_sel { pal.accent_soft } else { pal.base1 };
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, bg, cap == Some(idx), k_focus == Some(idx) || is_sel, pal);
                    draw_app_icon(surf, t.x as usize + 22, t.y as usize + 32, 88, AppIconKind::Music, pal);
                    draw_text_clipped_aa(surf, t.x as usize + 132, t.y as usize + 28, 600, tr.title_str(), pal.text0, Some(bg), sc);
                    let mut mbuf = [0u8; 8];
                    draw_text_clipped_aa(surf, t.x as usize + 132, t.y as usize + 78, 420, tr.artist_str(), pal.text1, Some(bg), 2);
                    draw_string_aa(surf, 916, t.y as usize + 36, fmt_mmss_u16(tr.duration_sec, &mut mbuf), pal.cyan, bg, 2);
                    if tr.favorite {
                        draw_pill_badge(surf, 760, t.y as usize + 34, 34, "Fav", pal.saffron_soft, pal.saffron, 2);
                    }
                    rendered += 1;
                }
            }
            if rendered == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    416,
                    CONTENT_W,
                    500,
                    EmptyEmblemKind::Music,
                    "No tracks in filter",
                    "Mark tracks as Favorite or scan local IndFS media",
                    pal,
                );
            }
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

/// Transformed Phone App with Favorites, Recents, Contacts, T9 Keypad & In-Call Experience.
pub(super) fn render_phone_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().body_scale().min(3);

    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some(if ui.phone.in_call { "Call in progress" } else { "Calls, favorites & directory" }),
        ui,
        pal,
    );

    // 4 Navigation Tabs (`Favorites`, `Recents`, `Contacts`, `Keypad`)
    for (lbl, tab) in [
        ("Favorites", PhoneTab::Favorites),
        ("Recents", PhoneTab::Recents),
        ("Contacts", PhoneTab::Contacts),
        ("Keypad", PhoneTab::Keypad),
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::PhoneSetTab(tab)) {
            let active = ui.phone.tab == tab;
            draw_pill_button(
                surf,
                t.x as usize,
                t.y as usize,
                t.w as usize,
                t.h as usize,
                34,
                lbl,
                if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx),
                k_focus == Some(idx),
                2,
                pal,
            );
        }
    }

    match ui.phone.tab {
        PhoneTab::Keypad => {
            if ui.phone.in_call {
                let call_glass = GlassMaterial::card(pal, 1);
                let c_bg = mix_rgb(call_glass.base_tint, pal.base0, call_glass.tint_alpha as u32);
                draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 748, RADIUS_L, &call_glass, 0, 0, 600, pal.base0);
                draw_rounded_ring(surf, SCREEN_MARGIN_X, 296, CONTENT_W, 748, RADIUS_L, 2, pal.ok);

                let num = ui.phone.dial_str();
                let caller = PhoneAppState::resolve_contact_name(&ui.contacts, num).unwrap_or(num);
                draw_initials_avatar(surf, HANOIP_WIDTH / 2, 470, 96, caller, pal.ok, pal);
                draw_string_centered_aa(surf, 64, 610, 952, 52, caller, pal.text0, c_bg, 4);
                if caller != num {
                    draw_string_centered_aa(surf, 64, 676, 952, 34, num, pal.text1, c_bg, 2);
                }

                let mut cbuf = [0u8; 8];
                let dur = fmt_mmss_u16(ui.phone.call_elapsed_sec, &mut cbuf);
                draw_string_centered_aa(surf, 64, 744, 952, 50, dur, pal.ok, c_bg, 4);

                let sig_lbl = if snap.modem_voice_online { "Voice Active" } else { "Local Audio Loop" };
                draw_pill_badge(surf, 404, 830, 38, sig_lbl, pal.surface_alt, pal.cyan, 2);
                draw_waveform_bars(
                    surf,
                    360,
                    904,
                    360,
                    92,
                    &snap.audio_spectrum_bands,
                    pal.ok,
                    pal.cyan,
                    true,
                    pal,
                );

                for (act, lbl, active) in [
                    (UiAction::PhoneToggleMute, if ui.phone.call_muted { "Muted" } else { "Mute" }, ui.phone.call_muted),
                    (UiAction::PhoneToggleSpeaker, if ui.phone.speaker_on { "Speaker On" } else { "Speaker" }, ui.phone.speaker_on),
                    (UiAction::PhoneEndCall, "End Call", false),
                ] {
                    if let Some((idx, bt)) = find_target_by_action(targets, act) {
                        let role = if act == UiAction::PhoneEndCall {
                            ButtonRole::Destructive
                        } else if active {
                            ButtonRole::Primary
                        } else {
                            ButtonRole::Secondary
                        };
                        draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 36, lbl, role, cap == Some(idx), k_focus == Some(idx), sc, pal);
                    }
                }
            } else {
                // Clean call-readiness capsule (`y = 288..354`); SIM & signal belong exclusively in StatusBar.
                let sig_glass = GlassMaterial::card(pal, 0);
                let sig_bg = mix_rgb(sig_glass.base_tint, pal.base0, sig_glass.tint_alpha as u32);
                draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 288, CONTENT_W, 64, 32, &sig_glass, 0, 0, 0, pal.base0);
                let sig_txt = if snap.modem_voice_online {
                    "Modem Voice Ready | Enter number or pick contact"
                } else {
                    "Modem Offline | Stage local call or open Contacts"
                };
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    306,
                    CONTENT_W - 56,
                    sig_txt,
                    if snap.modem_voice_online { pal.ok } else { pal.text1 },
                    Some(sig_bg),
                    2,
                );

                // Frosted Dial Number Readout Card (`y = 376..608`)
                let dial_glass = GlassMaterial::card(pal, 1);
                let d_bg = mix_rgb(dial_glass.base_tint, pal.base0, dial_glass.tint_alpha as u32);
                draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 376, CONTENT_W, 232, RADIUS_L, &dial_glass, 0, 0, 0, pal.base0);
                let num = ui.phone.dial_str();
                if num.is_empty() {
                    draw_string_centered_aa(surf, 64, 444, 770, 56, "Enter number", pal.text1, d_bg, 3);
                } else {
                    draw_string_centered_aa(surf, 64, 434, 770, 64, num, pal.text0, d_bg, 4);
                    let match_s = PhoneAppState::resolve_contact_name(&ui.contacts, num)
                        .unwrap_or("Unsaved number");
                    draw_string_centered_aa(surf, 64, 526, 770, 34, match_s, pal.cyan, d_bg, 2);
                }
                if let Some((idx, cl)) = find_target_by_action(targets, UiAction::PhoneDialClear) {
                    draw_pill_button(surf, cl.x as usize, cl.y as usize, cl.w as usize, cl.h as usize, RADIUS_M, "Clear", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }

                // Luminous Sculpted T9 Liquid Glass Keypad (`4 rows x 3 cols`) with Press Scale & Glow
                const T9_SUB: [&str; 12] = ["", "ABC", "DEF", "GHI", "JKL", "MNO", "PQRS", "TUV", "WXYZ", "", "+", ""];
                let key_glass = GlassMaterial::card(pal, 0);
                let k_bg = mix_rgb(key_glass.base_tint, pal.base0, key_glass.tint_alpha as u32);
                let mut key_i = 0usize;
                for (idx, &t) in targets.iter().enumerate() {
                    if let UiAction::PhoneDialDigit(ch) = t.action {
                        if t.y < 1600 {
                            let pressed = cap == Some(idx);
                            let p_sc = if pressed { ui.motion.press_scale_permille() } else { 1000 };
                            let (rx, ry, rw, rh) = apply_press_scale(t.x as usize, t.y as usize, t.w as usize, t.h as usize, p_sc);
                            draw_liquid_glass_rect(surf, rx, ry, rw, rh, 36, &key_glass, 0, 0, if pressed { 900 } else { 0 }, pal.base0);
                            if pressed {
                                draw_rounded_ring(surf, rx, ry, rw, rh, 36, 2, pal.cyan);
                            } else if k_focus == Some(idx) {
                                draw_rounded_ring(surf, rx, ry, rw, rh, 36, 2, pal.border_focus);
                            }
                            let k_char = match ch {
                                b'*' => "*",
                                b'#' => "#",
                                b'0' => "0", b'1' => "1", b'2' => "2", b'3' => "3", b'4' => "4",
                                b'5' => "5", b'6' => "6", b'7' => "7", b'8' => "8", _ => "9",
                            };
                            draw_string_centered_aa(surf, rx, ry + 42, rw, 64, k_char, pal.text0, k_bg, 4);
                            let sub = T9_SUB.get(key_i).copied().unwrap_or("");
                            if !sub.is_empty() {
                                draw_string_centered_aa(surf, rx, ry + 122, rw, 30, sub, pal.text1, k_bg, 2);
                            }
                            key_i += 1;
                        } else {
                            draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, "+", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal);
                        }
                    }
                }

                // Action Row: Contacts | Dial | Backspace + Manage Contacts
                for (act, lbl, role) in [
                    (UiAction::PhoneSetTab(PhoneTab::Contacts), "Contacts", ButtonRole::Secondary),
                    (UiAction::PhoneDialCall, "Call", ButtonRole::Primary),
                    (UiAction::PhoneDialBackspace, "Del", ButtonRole::Secondary),
                    (UiAction::OpenApp(AppSlot::Contacts), "Open Full Directory", ButtonRole::Secondary),
                ] {
                    if let Some((idx, bt)) = find_target_by_action(targets, act) {
                        let fill_c = if act == UiAction::PhoneDialCall && snap.modem_voice_online {
                            pal.ok
                        } else {
                            pal.accent
                        };
                        if act == UiAction::PhoneDialCall {
                            let bg = if cap == Some(idx) { pal.accent_soft } else { fill_c };
                            fill_rounded_rect(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 44, bg);
                            draw_string_centered_aa(surf, bt.x as usize, bt.y as usize + 42, bt.w as usize, 48, lbl, pal.on_accent, bg, 3);
                        } else {
                            draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, RADIUS_M, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                        }
                    }
                }
            }
        }
        PhoneTab::Recents => {
            draw_string_aa(surf, SCREEN_MARGIN_X, 314, "Recent Calls", pal.text0, pal.base0, sc);
            if let Some((idx, cl)) = find_target_by_action(targets, UiAction::PhoneClearLog) {
                draw_pill_button(surf, cl.x as usize, cl.y as usize, cl.w as usize, cl.h as usize, RADIUS_M, "Clear Log", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            let mut count = 0usize;
            for (idx, &t) in targets.iter().enumerate() {
                if let UiAction::PhoneCallLogIdx(slot_idx) = t.action {
                    if let Some(l) = ui.phone.logs.get(slot_idx) {
                        if !l.active {
                            continue;
                        }
                        let bg = pal.base1;
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, bg, cap == Some(idx), k_focus == Some(idx), pal);
                        let num = l.number_str();
                        let name = PhoneAppState::resolve_contact_name(&ui.contacts, num).unwrap_or(num);
                        draw_initials_avatar(surf, t.x as usize + 56, t.y as usize + 74, 34, name, pal.cyan, pal);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 28, 560, name, pal.text0, Some(bg), sc);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 78, 560, num, pal.text1, Some(bg), 2);
                        draw_pill_badge(surf, 796, t.y as usize + 48, 42, l.direction.label(), pal.surface_alt, pal.text1, 2);
                        count += 1;
                    }
                }
            }
            if count == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    416,
                    CONTENT_W,
                    540,
                    EmptyEmblemKind::Recents,
                    "No recent calls",
                    "Calls dialed or received will appear cleanly here",
                    pal,
                );
            }
        }
        PhoneTab::Favorites | PhoneTab::Contacts => {
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X,
                314,
                if ui.phone.tab == PhoneTab::Favorites { "Starred Contacts" } else { "All Contacts" },
                pal.text0,
                pal.base0,
                sc,
            );
            if let Some((idx, oc)) = find_target_by_action(targets, UiAction::OpenApp(AppSlot::Contacts)) {
                draw_pill_button(surf, oc.x as usize, oc.y as usize, oc.w as usize, oc.h as usize, RADIUS_M, "Edit Directory", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            let mut count = 0usize;
            for (idx, &t) in targets.iter().enumerate() {
                if let UiAction::PhoneSelectContactIdx(slot_idx) = t.action {
                    if let Some(c) = ui.contacts.entries.get(slot_idx).filter(|c| c.active) {
                        let bg = pal.base1;
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, bg, cap == Some(idx), k_focus == Some(idx), pal);
                        draw_initials_avatar(surf, t.x as usize + 56, t.y as usize + 74, 34, c.name_str(), if c.favorite { pal.saffron } else { pal.accent }, pal);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 28, 600, c.name_str(), pal.text0, Some(bg), sc);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 78, 580, c.phone_str(), pal.text1, Some(bg), 2);
                        draw_pill_badge(surf, 844, t.y as usize + 48, 42, "Call", pal.accent_soft, pal.cyan, 2);
                        count += 1;
                    }
                }
            }
            if count == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    416,
                    CONTENT_W,
                    540,
                    EmptyEmblemKind::Bookmarks,
                    if ui.phone.tab == PhoneTab::Favorites { "No favorites starred" } else { "Directory empty" },
                    "Add or star contacts in the Contacts directory",
                    pal,
                );
            }
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

/// Transformed Messages App with Editorial Empty State & Chat Bubble Layout.
pub(super) fn render_messages_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().body_scale().min(3);

    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some(match ui.messages.view {
            MessagesView::Threads => "Conversations",
            MessagesView::ThreadDetail => ui.messages.selected_addr_str(),
            MessagesView::Compose => "New message",
        }),
        ui,
        pal,
    );

    match ui.messages.view {
        MessagesView::Threads => {
            if let Some((idx, ct)) = find_target_by_action(targets, UiAction::MsgOpenCompose) {
                draw_pill_button(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, RADIUS_M, "+ New Message", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
            if let Some((idx, dt)) = find_target_by_action(targets, UiAction::OpenApp(AppSlot::Contacts)) {
                draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, RADIUS_M, "Contacts", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
            let mut u_indices = [0usize; MAX_MESSAGES];
            let cnt = ui.messages.collect_unique_threads(&mut u_indices);
            if cnt == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    340,
                    CONTENT_W,
                    1100,
                    EmptyEmblemKind::Inbox,
                    "Inbox is quiet",
                    "Tap + New Message above to compose or reply via SMS",
                    pal,
                );
                let msg_top = pal.surface_elevated();
                fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 1472, CONTENT_W, 720, RADIUS_L, msg_top, pal.base1);
                draw_rounded_ring(surf, SCREEN_MARGIN_X, 1472, CONTENT_W, 720, RADIUS_L, 1, pal.hairline());
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1512, "Messaging & Offline Drafts", pal.text0, msg_top, sc);
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1572,
                    CONTENT_W - 56,
                    if snap.modem_wms_online {
                        "SMS delivery active on device"
                    } else {
                        "Carrier SMS radio standby  |  Messages saved locally offline"
                    },
                    pal.cyan,
                    Some(pal.base1),
                    2,
                );
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1880,
                    CONTENT_W - 56,
                    "Message content stays private on your phone and is never inspected.",
                    pal.text1,
                    Some(pal.base1),
                    2,
                );
            } else {
                for i in 0..cnt {
                    let msg = &ui.messages.messages[u_indices[i]];
                    if let Some((idx, t)) = find_target_by_action(targets, UiAction::MsgOpenThread(u_indices[i])) {
                        let bg = pal.base1;
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, bg, cap == Some(idx), k_focus == Some(idx), pal);
                        draw_initials_avatar(surf, t.x as usize + 56, t.y as usize + 80, 34, msg.addr_str(), pal.cyan, pal);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 28, 660, msg.addr_str(), pal.text0, Some(bg), sc);
                        draw_text_clipped_aa(surf, t.x as usize + 114, t.y as usize + 84, 800, msg.body_str(), pal.text1, Some(bg), 2);
                        if !msg.read {
                            fill_circle(surf, t.x as usize + t.w as usize - 36, t.y as usize + 44, 8, pal.cyan);
                        }
                    }
                }
            }
        }
        MessagesView::ThreadDetail => {
            if let Some((idx, bt)) = find_target_by_action(targets, UiAction::MsgBackToThreads) {
                draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, RADIUS_M, "< Inbox", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, dt)) = find_target_by_action(targets, UiAction::MsgDeleteThread) {
                draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, RADIUS_M, "Delete Thread", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            let target_addr = ui.messages.selected_addr_str();
            let mut ry = 316usize;
            for m in ui.messages.messages.iter() {
                if !m.active || m.addr_str() != target_addr || ry + 132 > 1340 {
                    continue;
                }
                let is_out = !matches!(m.state, MsgDeliveryState::Received);
                let bw = 720usize;
                let bx = if is_out { (SCREEN_MARGIN_X + CONTENT_W) - bw } else { SCREEN_MARGIN_X };
                let bg = if is_out { pal.accent_soft } else { pal.surface_elevated() };
                fill_rounded_rect(surf, bx, ry, bw, 112, 26, bg);
                draw_rounded_ring(surf, bx, ry, bw, 112, 26, 1, if is_out { pal.cyan } else { pal.hairline() });
                draw_text_clipped_aa(surf, bx + 24, ry + 20, bw - 48, m.body_str(), pal.text0, Some(bg), 2);
                let st_lbl = match m.state {
                    MsgDeliveryState::Received => "Received",
                    MsgDeliveryState::Sent => "Sent",
                    MsgDeliveryState::QueuedOffline => "Queued (Offline)",
                    MsgDeliveryState::Failed => "Not Delivered",
                };
                draw_string_aa(surf, bx + 24, ry + 64, st_lbl, pal.text1, bg, 2);
                ry += 128;
            }

            if let Some((idx, bf)) = find_target_by_action(targets, UiAction::MsgSetField(MsgField::Body)) {
                let bbg = pal.surface_elevated();
                fill_rounded_rect(surf, bf.x as usize, bf.y as usize, bf.w as usize, bf.h as usize, RADIUS_M, bbg);
                draw_rounded_ring(surf, bf.x as usize, bf.y as usize, bf.w as usize, bf.h as usize, RADIUS_M, 2, pal.border_focus);
                let val = if ui.messages.draft_body_str().is_empty() {
                    "Tap keyboard to reply..."
                } else {
                    ui.messages.draft_body_str()
                };
                draw_text_clipped_aa(surf, bf.x as usize + 22, bf.y as usize + 38, bf.w as usize - 44, val, pal.text0, Some(bbg), 2);
                let _ = idx;
            }
            if let Some((idx, sd)) = find_target_by_action(targets, UiAction::MsgSendDraft) {
                draw_pill_button(surf, sd.x as usize, sd.y as usize, sd.w as usize, sd.h as usize, RADIUS_M, "Send", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
            render_text_keyboard(surf, ui, targets, pal);
        }
        MessagesView::Compose => {
            if let Some((idx, bt)) = find_target_by_action(targets, UiAction::MsgBackToThreads) {
                draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, RADIUS_M, "Cancel", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, sd)) = find_target_by_action(targets, UiAction::MsgSendDraft) {
                draw_pill_button(surf, sd.x as usize, sd.y as usize, sd.w as usize, sd.h as usize, RADIUS_M, "Send", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
            for (field, label, val) in [
                (MsgField::Recipient, "To:", ui.messages.draft_recip_str()),
                (MsgField::Body, "Message:", ui.messages.draft_body_str()),
            ] {
                if let Some((idx, ft)) = find_target_by_action(targets, UiAction::MsgSetField(field)) {
                    let active = ui.messages.active_field == field;
                    draw_elevated_card(surf, ft.x as usize, ft.y as usize, ft.w as usize, ft.h as usize, RADIUS_L, pal.base1, cap == Some(idx), active || k_focus == Some(idx), pal);
                    draw_string_aa(surf, ft.x as usize + 24, ft.y as usize + 24, label, pal.cyan, pal.base1, 2);
                    let show = if val.is_empty() { "Tap keys below..." } else { val };
                    draw_text_clipped_aa(surf, ft.x as usize + 24, ft.y as usize + 72, ft.w as usize - 48, show, if val.is_empty() { pal.text1 } else { pal.text0 }, Some(pal.base1), sc);
                }
            }
            render_text_keyboard(surf, ui, targets, pal);
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

/// Transformed Ind Store Marketplace: Featured Hero, Vector App Artwork, Detail Screen & Hidden Technical Cryptographic Inspection.
pub(super) fn render_store_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    _snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().body_scale().min(3);

    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Verified applications for Ind OS"),
        ui,
        pal,
    );

    if ui.store.tab == StoreTab::Detail {
        if let Some((idx, bt)) = targets.iter().enumerate().find(|(_, t)| t.label == "Back" && t.y < 300) {
            draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 34, "< Back", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
        }
    }
    for (lbl, act, active) in [
        ("Catalog", UiAction::StoreSetTab(StoreTab::Catalog), ui.store.tab == StoreTab::Catalog),
        ("Installed", UiAction::StoreSetTab(StoreTab::Installed), ui.store.tab == StoreTab::Installed),
        ("Search", UiAction::StoreToggleSearch, ui.store_search_open),
    ] {
        if let Some((idx, tt)) = find_target_by_action_and_label(targets, act, lbl) {
            draw_pill_button(surf, tt.x as usize, tt.y as usize, tt.w as usize, tt.h as usize, 34, lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
        }
    }

    match ui.store.tab {
        StoreTab::Catalog => {
            if let Some(st) = targets.iter().find(|t| t.action == UiAction::StoreToggleSearch && t.y >= 270) {
                draw_search_input(surf, st.x as usize, st.y as usize, st.w as usize, st.h as usize, ui.store_search_str(), "Search apps & categories...", ui.store_search_open, pal);
            }
            if ui.store_search_len > 0 {
                if let Some((idx, ct)) = find_target_by_action(targets, UiAction::StoreSearchClear) {
                    draw_pill_button(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, 34, "Clear", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }
            for &cat in StoreCategory::ALL.iter() {
                if let Some((idx, ct)) = find_target_by_action(targets, UiAction::StoreSetCategory(cat)) {
                    let act = ui.store_category == cat;
                    draw_pill_button(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, 32, cat.label(), if act { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            let q = ui.store_search_str();
            let mut matched = [0usize; MAX_STORE_PACKAGES];
            let mut mcnt = 0usize;
            for (i, pkg) in ui.store.packages.iter().enumerate() {
                if store_pkg_matches(pkg, ui.store_category, q) {
                    matched[mcnt] = i;
                    mcnt += 1;
                }
            }

            if mcnt == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    480,
                    CONTENT_W,
                    500,
                    EmptyEmblemKind::Search,
                    "No matching apps",
                    "Try clearing search or picking All categories",
                    pal,
                );
            } else if !ui.store_search_open {
                let pending_idx = ui.pending_store_install.map(|(pi, _)| pi);
                let shimmer = ((ui.last_mono_ms / 16) % 1000) as u32;
                // Featured Hero App (`matched[0]`) in Liquid Glass layer 1
                let hi = matched[0];
                let hpkg = ui.store.packages[hi];
                let h_glass = GlassMaterial::card(pal, 1);
                let h_top = mix_rgb(h_glass.base_tint, pal.base0, h_glass.tint_alpha as u32);
                draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, 464, CONTENT_W, 304, RADIUS_L, &h_glass, 0, 0, 0, pal.base0);
                draw_rounded_ring(surf, SCREEN_MARGIN_X, 464, CONTENT_W, 304, RADIUS_L, 1, pal.border_focus);
                draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, 492, 224, 248, hpkg.pkg_id, true, pal);
                if pending_idx == Some(hi) {
                    draw_arc_ring(surf, SCREEN_MARGIN_X + 136, 616, 86, 6, 360 + (shimmer / 2), pal.cyan, h_top);
                }
                draw_pill_badge(surf, 288, 492, 32, "FEATURED", pal.accent, pal.on_accent, 2);
                draw_pill_badge(surf, 434, 492, 32, hpkg.category, pal.surface_alt, pal.cyan, 2);
                draw_string_aa(surf, 288, 536, hpkg.title, pal.text0, h_top, 4);
                draw_text_clipped_aa(surf, 288, 592, 720, hpkg.description, pal.text1, Some(h_top), 2);
                let mut vbuf = [0u8; 40];
                let mut vp = 0usize;
                let st_str = if pending_idx == Some(hi) {
                    b"  |  Installing...".as_slice()
                } else if hpkg.installed {
                    b"  |  Installed".as_slice()
                } else {
                    b"  |  Available".as_slice()
                };
                for chunk in [b"v".as_slice(), hpkg.version.as_bytes(), st_str] {
                    let n = chunk.len().min(vbuf.len() - vp);
                    vbuf[vp..vp + n].copy_from_slice(&chunk[..n]);
                    vp += n;
                }
                draw_string_aa(surf, 288, 636, core::str::from_utf8(&vbuf[..vp]).unwrap_or(""), pal.cyan, h_top, 2);

                if let Some((idx, dt)) = find_target_by_action(targets, UiAction::StoreOpenDetail(hi)) {
                    draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, 32, "Details", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                let h_act = if hpkg.installed { UiAction::StoreLaunchPkg(hi) } else { UiAction::StoreBeginInstall(hi) };
                if let Some((idx, bt)) = find_target_by_action(targets, h_act) {
                    draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 32, if hpkg.installed { "Open" } else if pending_idx == Some(hi) { "Installing" } else { "Install" }, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }

                // Curated Editorial Rows (`matched[1..]`) in Liquid Glass layer 0
                let row_glass = GlassMaterial::card(pal, 0);
                let r_bg = mix_rgb(row_glass.base_tint, pal.base0, row_glass.tint_alpha as u32);
                for r in 1..mcnt {
                    let i = matched[r];
                    let pkg = ui.store.packages[i];
                    let cy = 792 + (r - 1) * 256;
                    if pending_idx == Some(i) {
                        draw_loading_skeleton(surf, SCREEN_MARGIN_X, cy, CONTENT_W, 236, shimmer, pal);
                    } else {
                        draw_liquid_glass_rect(surf, SCREEN_MARGIN_X, cy, CONTENT_W, 236, RADIUS_L, &row_glass, 0, 0, 0, pal.base0);
                    }
                    draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, cy + 28, 176, 176, pkg.pkg_id, false, pal);
                    if pending_idx == Some(i) {
                        draw_arc_ring(surf, SCREEN_MARGIN_X + 112, cy + 116, 68, 5, 360 + (shimmer / 2), pal.cyan, r_bg);
                    }
                    draw_pill_badge(surf, 260, cy + 28, 30, pkg.category, pal.surface_alt, pal.cyan, 2);
                    draw_string_aa(surf, 260, cy + 68, pkg.title, pal.text0, r_bg, 3);
                    draw_text_clipped_aa(surf, 260, cy + 114, 720, pkg.description, pal.text1, Some(r_bg), 2);
                    draw_string_aa(surf, 260, cy + 160, pkg.version, pal.text1, r_bg, 2);
                    if let Some((idx, dt)) = find_target_by_action(targets, UiAction::StoreOpenDetail(i)) {
                        draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, 32, "Details", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    let act = if pkg.installed { UiAction::StoreLaunchPkg(i) } else { UiAction::StoreBeginInstall(i) };
                    if let Some((idx, bt)) = find_target_by_action(targets, act) {
                        draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 32, if pkg.installed { "Open" } else { "Install" }, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                }

                // Store Summary, Recently Installed Count & Verified Security Notice aligned to `max_scroll_y = 400`
                let tail_y = if mcnt <= 1 { 792usize } else { 792 + (mcnt - 1) * 256 };
                let card_end = crate::ui::tokens::VIEWPORT_BODY_BOTTOM_Y + 400;
                if tail_y + 220 <= card_end {
                    let card_h = card_end.saturating_sub(tail_y);
                    let sum_top = pal.surface_elevated();
                    fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, tail_y, CONTENT_W, card_h, RADIUS_L, sum_top, pal.base1);
                    draw_rounded_ring(surf, SCREEN_MARGIN_X, tail_y, CONTENT_W, card_h, RADIUS_L, 1, pal.hairline());
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, tail_y + 28, 34, "CURATED", pal.success_soft(), pal.ok, 2);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 178, tail_y + 28, "Verified Native Ind OS Catalog", pal.text0, sum_top, sc);
                    let mut ib = [0u8; 40];
                    let mut ip = 0usize;
                    let inst_cnt = ui.store.installed_count();
                    let digit = b'0' + (inst_cnt.min(9) as u8);
                    for chunk in [b"Installed apps: ".as_slice(), &[digit], b" of 4 available offline".as_slice()] {
                        let n = chunk.len().min(ib.len() - ip);
                        ib[ip..ip + n].copy_from_slice(&chunk[..n]);
                        ip += n;
                    }
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, tail_y + 84, core::str::from_utf8(&ib[..ip]).unwrap_or(""), pal.cyan, pal.base1, 2);
                    draw_text_clipped_aa(
                        surf,
                        SCREEN_MARGIN_X + 28,
                        tail_y + 132,
                        CONTENT_W - 56,
                        "Tap Details on any app for full capabilities, publisher info, and signature verification.",
                        pal.text1,
                        Some(pal.base1),
                        2,
                    );
                    if tail_y + 420 <= card_end {
                        let note_y = card_end - 130;
                        fill_rounded_rect(surf, SCREEN_MARGIN_X + 28, note_y, CONTENT_W - 56, 86, 20, pal.surface_alt);
                        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 40, note_y + 22, CONTENT_W - 80, 42, "Sandboxed packages  |  Explicit permissions before install", pal.text0, pal.surface_alt, 2);
                    }
                }
            } else {
                // Search Results + Keyboard
                for r in 0..mcnt.min(3) {
                    let i = matched[r];
                    let pkg = ui.store.packages[i];
                    let cy = 464 + r * 224;
                    fill_rounded_rect(surf, SCREEN_MARGIN_X, cy, CONTENT_W, 208, RADIUS_L, pal.base1);
                    draw_rounded_ring(surf, SCREEN_MARGIN_X, cy, CONTENT_W, 208, RADIUS_L, 1, pal.hairline());
                    draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, cy + 32, 144, 144, pkg.pkg_id, false, pal);
                    draw_string_aa(surf, 232, cy + 34, pkg.title, pal.text0, pal.base1, 3);
                    draw_text_clipped_aa(surf, 232, cy + 80, 740, pkg.description, pal.text1, Some(pal.base1), 2);
                    if let Some((idx, dt)) = find_target_by_action(targets, UiAction::StoreOpenDetail(i)) {
                        draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, 32, "Details", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    let act = if pkg.installed { UiAction::StoreLaunchPkg(i) } else { UiAction::StoreBeginInstall(i) };
                    if let Some((idx, bt)) = find_target_by_action(targets, act) {
                        draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 32, if pkg.installed { "Open" } else { "Install" }, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                }
                render_text_keyboard(surf, ui, targets, pal);
            }
        }
        StoreTab::Detail => {
            let idx = ui.store.selected_idx.min(MAX_STORE_PACKAGES - 1);
            let pkg = ui.store.packages[idx];
            fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 288, CONTENT_W, 224, RADIUS_L, pal.surface_elevated(), pal.base1);
            draw_rounded_ring(surf, SCREEN_MARGIN_X, 288, CONTENT_W, 224, RADIUS_L, 1, pal.hairline());
            draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, 316, 168, 168, pkg.pkg_id, false, pal);
            draw_string_aa(surf, 252, 316, pkg.title, pal.text0, pal.surface_elevated(), 4);
            draw_string_aa(surf, 252, 376, pkg.category, pal.cyan, pal.base1, 2);
            draw_string_aa(surf, 252, 416, pkg.version, pal.text1, pal.base1, 2);

            let primary_act = if pkg.installed { UiAction::StoreLaunchPkg(idx) } else { UiAction::StoreBeginInstall(idx) };
            if let Some((ti, bt)) = find_target_by_action(targets, primary_act) {
                draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 34, if pkg.installed { "Open App" } else { "Install App" }, ButtonRole::Primary, cap == Some(ti), k_focus == Some(ti), sc, pal);
            }
            if pkg.installed {
                if let Some((ti, ut)) = find_target_by_action(targets, UiAction::StoreUninstallPkg(idx)) {
                    draw_pill_button(surf, ut.x as usize, ut.y as usize, ut.w as usize, ut.h as usize, 34, "Uninstall", ButtonRole::Destructive, cap == Some(ti), k_focus == Some(ti), 2, pal);
                }
            }

            // Editorial Visual Preview Card
            draw_store_package_artwork(surf, SCREEN_MARGIN_X, 536, CONTENT_W, 300, pkg.pkg_id, true, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 860, "About this app", pal.text0, pal.base0, sc);
            draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 28, 912, CONTENT_W - 56, pkg.description, pal.text1, Some(pal.base0), 2);

            // Permissions Summary
            draw_elevated_card(surf, SCREEN_MARGIN_X, 980, CONTENT_W, 308, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1006, "Capabilities & Permissions", pal.text0, pal.base1, sc);
            let mut pr = 0usize;
            for bit in [IPK_PERM_STORAGE, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_CAMERA] {
                if (pkg.declared_perms & bit) != 0 && pr < 4 {
                    draw_string_aa(surf, SCREEN_MARGIN_X + 36, 1066 + pr * 48, perm_bit_label(bit), pal.text1, pal.base1, 2);
                    pr += 1;
                }
            }

            // Security Accordion (Technical cryptography neatly tucked behind expandable section!)
            if let Some((ti, st)) = find_target_by_action(targets, UiAction::StoreToggleSecurity) {
                draw_pill_button(
                    surf,
                    st.x as usize,
                    st.y as usize,
                    st.w as usize,
                    st.h as usize,
                    RADIUS_M,
                    if ui.store_security_expanded {
                        "Hide Security & Signature Details"
                    } else {
                        "Package Security & Signature Details"
                    },
                    ButtonRole::Secondary,
                    cap == Some(ti),
                    k_focus == Some(ti),
                    2,
                    pal,
                );
            }
            if ui.store_security_expanded {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 1424, CONTENT_W, 256, RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1450, pkg.indfs_blob_name, pal.cyan, pal.surface_alt, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1496, if pkg.signature_verified { "SHA-256 & HMAC Publisher Verified" } else { "SHA-256 & HMAC enforced on install" }, pal.text1, pal.surface_alt, 2);
                if let Some((ti, vt)) = find_target_by_action(targets, UiAction::StoreTestTamperReject) {
                    draw_pill_button(surf, vt.x as usize, vt.y as usize, vt.w as usize, vt.h as usize, RADIUS_M, "Verify Signature Guard", ButtonRole::Secondary, cap == Some(ti), k_focus == Some(ti), 2, pal);
                }
            }
            let sum_y = if ui.store_security_expanded { 1704usize } else { 1428usize };
            let sum_h = 2200usize.saturating_sub(sum_y);
            draw_elevated_card(surf, SCREEN_MARGIN_X, sum_y, CONTENT_W, sum_h, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, sum_y + 32, "Developer & Package Storage", pal.text0, pal.base1, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, sum_y + 92, "Publisher: Ind OS Native Package Registry", pal.text1, pal.base1, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, sum_y + 140, pkg.indfs_blob_name, pal.cyan, pal.base1, 2);
            draw_text_clipped_aa(
                surf,
                SCREEN_MARGIN_X + 28,
                sum_y + 196,
                CONTENT_W - 56,
                "All installed packages run sandboxed with per-permission consent checks.",
                pal.text1,
                Some(pal.base1),
                2,
            );
        }
        StoreTab::Installed => {
            let mut count = 0usize;
            for (i, pkg) in ui.store.packages.iter().enumerate() {
                if !pkg.installed {
                    continue;
                }
                let cy = 304 + count * 380;
                draw_elevated_card(surf, SCREEN_MARGIN_X, cy, CONTENT_W, 356, RADIUS_L, pal.base1, false, false, pal);
                draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, cy + 28, 128, 128, pkg.pkg_id, false, pal);
                draw_string_aa(surf, 212, cy + 36, pkg.title, pal.text0, pal.base1, sc);
                draw_string_aa(surf, 212, cy + 84, pkg.version, pal.cyan, pal.base1, 2);
                if let Some((idx, lt)) = find_target_by_action(targets, UiAction::StoreLaunchPkg(i)) {
                    draw_pill_button(surf, lt.x as usize, lt.y as usize, lt.w as usize, lt.h as usize, RADIUS_M, "Open", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                if let Some((idx, ut)) = find_target_by_action(targets, UiAction::StoreUninstallPkg(i)) {
                    draw_pill_button(surf, ut.x as usize, ut.y as usize, ut.w as usize, ut.h as usize, RADIUS_M, "Uninstall", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                for bit in [IPK_PERM_STORAGE, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_CAMERA] {
                    if let Some((idx, pt)) = find_target_by_action(targets, UiAction::StoreToggleInstalledPerm(i, bit)) {
                        let on = (pkg.granted_perms & bit) != 0;
                        draw_pill_button(surf, pt.x as usize, pt.y as usize, pt.w as usize, pt.h as usize, 20, perm_bit_short(bit), if on { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                }
                count += 1;
            }
            if count == 0 {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    340,
                    CONTENT_W,
                    1100,
                    EmptyEmblemKind::Bookmarks,
                    "No installed apps yet",
                    "Install an application from the Store Catalog",
                    pal,
                );
                draw_elevated_card(surf, SCREEN_MARGIN_X, 1472, CONTENT_W, 720, RADIUS_L, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1516, "Verified Package Management", pal.text0, pal.surface_alt, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1576, "Browse Catalog to install lightweight native Ind OS packages.", pal.text1, pal.surface_alt, 2);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1880, "Manage per-app Storage, Audio, Network, Location & Camera permissions here.", pal.cyan, pal.surface_alt, 2);
            }
        }
        StoreTab::PermPrompt => {
            let pkg = ui.store.packages[ui.store.selected_idx.min(MAX_STORE_PACKAGES - 1)];
            draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 272, RADIUS_L, pal.base1, false, false, pal);
            draw_store_package_artwork(surf, SCREEN_MARGIN_X + 24, 336, 128, 128, pkg.pkg_id, false, pal);
            draw_string_aa(surf, 212, 340, "Review App Permissions", pal.text0, pal.base1, sc);
            draw_string_aa(surf, 212, 394, pkg.title, pal.cyan, pal.base1, sc);
            draw_text_clipped_aa(surf, SCREEN_MARGIN_X + 24, 496, CONTENT_W - 48, "Grant only capabilities you want enabled on install.", pal.text1, Some(pal.base1), 2);
            for bit in [IPK_PERM_STORAGE, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_CAMERA] {
                if let Some((idx, pt)) = find_target_by_action(targets, UiAction::StoreTogglePendingPerm(bit)) {
                    let on = (ui.store.pending_perm_mask & bit) != 0;
                    draw_pill_button(surf, pt.x as usize, pt.y as usize, pt.w as usize, pt.h as usize, RADIUS_M, perm_bit_label(bit), if on { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }
            for (act, lbl, role) in [
                (UiAction::StoreCancelPrompt, "Cancel", ButtonRole::Secondary),
                (UiAction::StoreConfirmInstall, "Approve & Install", ButtonRole::Primary),
            ] {
                if let Some((idx, bt)) = find_target_by_action(targets, act) {
                    draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, RADIUS_M, lbl, role, cap == Some(idx), k_focus == Some(idx), sc, pal);
                }
            }
        }
        StoreTab::AppRunner => {
            let pkg_i = ui.store.running_idx.unwrap_or(0).min(MAX_STORE_PACKAGES - 1);
            let pkg = ui.store.packages[pkg_i];
            fill_rounded_gradient_v(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 1740, RADIUS_L, pal.surface_elevated(), pal.base1);
            draw_rounded_ring(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 1740, RADIUS_L, 2, pal.cyan);
            draw_store_package_artwork(surf, SCREEN_MARGIN_X + 28, 336, 120, 120, pkg.pkg_id, false, pal);
            draw_string_aa(surf, 204, 344, pkg.title, pal.text0, pal.surface_elevated(), 4);
            draw_string_aa(surf, 204, 404, "Sandboxed Runtime Session Active", pal.ok, pal.surface_elevated(), 2);
            if let Some((idx, ct)) = find_target_by_action(targets, UiAction::StoreSetTab(StoreTab::Installed)) {
                draw_pill_button(surf, ct.x as usize, ct.y as usize, ct.w as usize, ct.h as usize, RADIUS_M, "Close App", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal);
            }
        }
    }

    render_viewport_footer(surf, ui.status_banner, pal);
}

/// Transformed Immersive Camera Viewfinder & Gallery (`Zero forged resolution labels`).
pub(super) fn render_camera_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let sc = ui.text_scale().body_scale().min(3);

    match ui.camera.mode {
        CameraMode::Photo | CameraMode::Video => {
            // Deep obsidian photography canvas (clears Zone 1 Status Bar 0..104)
            let vf_bg = 0xFF05_0812;
            surf.fill_rect(0, 104, HANOIP_WIDTH, 2228, vf_bg);

            // Top Floating Translucent Control Pill Row (`y = 112..180`)
            for (act, lbl, active) in [
                (UiAction::CameraCycleFlash, ui.camera.flash.label(), ui.camera.flash != crate::ui::camera::FlashMode::Off),
                (UiAction::CameraToggleGrid, if ui.camera.grid_enabled { "Grid: On" } else { "Grid: Off" }, ui.camera.grid_enabled),
                (UiAction::CameraToggleGeotag, if ui.camera.geotag_enabled { "Geo: On" } else { "Geo: Off" }, ui.camera.geotag_enabled),
                (UiAction::CameraProbeHardware, "Refresh", false),
            ] {
                if let Some((idx, bt)) = find_target_by_action(targets, act) {
                    draw_pill_button(surf, bt.x as usize, bt.y as usize, bt.w as usize, bt.h as usize, 32, lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // Full-Bleed Viewfinder Area (`x = 16, y = 192, w = 1048, h = 1532`)
            let vf_x = 16usize;
            let vf_y = 192usize;
            let vf_w = 1048usize;
            let vf_h = 1532usize;
            let streaming = snap.camera_hw.sensor_streaming;
            let frame_bg = if streaming { 0xFF0B_1524 } else { 0xFF08_0C17 };
            fill_rounded_rect(surf, vf_x, vf_y, vf_w, vf_h, 32, frame_bg);
            let flash_border = if ui.motion.shutter_flash.active && !ui.settings.reduced_motion() {
                0xFFFF_FFFF
            } else {
                0xFF1F_2C46
            };
            draw_rounded_ring(surf, vf_x, vf_y, vf_w, vf_h, 32, 2, flash_border);

            // Rule-of-Thirds Grid overlay when enabled
            if ui.camera.grid_enabled {
                surf.fill_rect(vf_x + vf_w / 3, vf_y + 24, 1, vf_h - 48, 0xFF28_3856);
                surf.fill_rect(vf_x + (vf_w * 2) / 3, vf_y + 24, 1, vf_h - 48, 0xFF28_3856);
                surf.fill_rect(vf_x + 24, vf_y + vf_h / 3, vf_w - 48, 1, 0xFF28_3856);
                surf.fill_rect(vf_x + 24, vf_y + (vf_h * 2) / 3, vf_w - 48, 1, 0xFF28_3856);
            }

            // Viewfinder Corner Reticle Brackets
            for &(bx, by, dx, dy) in [
                (vf_x + 28, vf_y + 28, 36i32, 36i32),
                (vf_x + vf_w - 28, vf_y + 28, -36, 36),
                (vf_x + 28, vf_y + vf_h - 28, 36, -36),
                (vf_x + vf_w - 28, vf_y + vf_h - 28, -36, -36),
            ]
            .iter()
            {
                let x2 = (bx as i32 + dx) as usize;
                let y2 = (by as i32 + dy) as usize;
                draw_line_segment(surf, bx, by, x2, by, 3, pal.cyan);
                draw_line_segment(surf, bx, by, bx, y2, 3, pal.cyan);
            }

            // Honest Camera Lens Pill & Stage Chip (`Rear Camera` / `CALIBRATING` / `STAGE 1` - zero Standby walls)
            draw_pill_badge(surf, 324, vf_y + 24, 38, ui.camera.facing.label(), 0xFF14_1E33, pal.cyan, 2);
            let cam_chip = if streaming {
                "LIVE"
            } else if snap.camera_hw.cci0_hw_version != 0 {
                "CALIBRATING"
            } else {
                "STAGE 1"
            };
            draw_pill_badge(
                surf,
                564,
                vf_y + 24,
                38,
                cam_chip,
                if streaming { pal.success_soft() } else { pal.saffron_soft },
                if streaming { pal.ok } else { pal.saffron },
                2,
            );

            // Interactive Touch-Following Optical Focus Reticle (`ui.motion.reticle_pos_px`)
            let (raw_fx, raw_fy) = ui.motion.reticle_pos_px(HANOIP_WIDTH as i32 / 2, (vf_y + vf_h / 2 - 40) as i32);
            let fx = (raw_fx as usize).clamp(vf_x + 72, vf_x + vf_w - 72);
            let fy = (raw_fy as usize).clamp(vf_y + 112, vf_y + vf_h - 140);
            let focus_moving = ui.motion.is_animating(ui.last_mono_ms);
            let ret_col = if streaming || focus_moving { pal.cyan } else { pal.saffron };
            draw_circle_ring(surf, fx, fy, if focus_moving { 44 } else { 36 }, 2, ret_col);
            draw_line_segment(surf, fx - 12, fy, fx + 12, fy, 2, ret_col);
            draw_line_segment(surf, fx, fy - 12, fx, fy + 12, 2, ret_col);

            if streaming {
                draw_camera_aperture_art(surf, HANOIP_WIDTH / 2, vf_y + vf_h / 2 - 40, 88, true, pal);
                draw_string_centered_aa(surf, 80, vf_y + vf_h / 2 + 76, 920, 44, "Live Sensor Stream Ready", pal.text0, frame_bg, 3);
                if ui.camera.is_recording {
                    let mut rb = [0u8; 8];
                    draw_pill_badge(surf, 446, vf_y + 84, 38, fmt_mmss_u16(ui.camera.record_elapsed_sec, &mut rb), pal.alert, 0xFFFF_FFFF, 2);
                }
            } else {
                // Optical idle animation: gentle horizon scan beam + pulsing lens emblem + actionable hint
                let scan_y = vf_y + 120 + (((ui.last_mono_ms as usize / 6) % (vf_h.saturating_sub(360))).min(vf_h.saturating_sub(360)));
                surf.fill_rect(vf_x + 48, scan_y, vf_w - 96, 2, 0xFF1A_334D);
                draw_camera_aperture_art(surf, HANOIP_WIDTH / 2, vf_y + vf_h / 2 - 60, 96, false, pal);
                let (cam_title, cam_stage_txt) = if snap.camera_hw.cci0_hw_version != 0 {
                    ("Sensor detected - calibrating", "Tap shutter for test-pattern snap | Refresh to probe")
                } else if snap.camera_hw.stage.label() == "Unavailable" {
                    ("Optical Pipeline Ready", "Camera sensor unprobed | Tap Refresh to probe CCI0")
                } else {
                    ("Optical Pipeline Ready", snap.camera_hw.stage.label())
                };
                draw_string_centered_aa(surf, 80, vf_y + vf_h / 2 + 68, 920, 46, cam_title, pal.text0, frame_bg, 3);
                draw_string_centered_aa(surf, 80, vf_y + vf_h / 2 + 124, 920, 36, cam_stage_txt, pal.saffron, frame_bg, 2);
                draw_string_centered_aa(surf, 80, vf_y + vf_h / 2 + 168, 920, 34, "Tap frame to focus  |  Tap Refresh to probe sensor", pal.cyan, frame_bg, 2);
            }

            // Zoom Preset Bar inside Viewfinder (`y = 1628`)
            for &(z_pct, lbl) in &[(100u16, "1x"), (200, "2x"), (400, "4x")] {
                if let Some((idx, zt)) = find_target_by_action(targets, UiAction::CameraSetZoom(z_pct)) {
                    let active = (ui.camera.zoom_pct == z_pct) || (z_pct == 400 && ui.camera.zoom_pct > 200);
                    draw_pill_button(surf, zt.x as usize, zt.y as usize, zt.w as usize, zt.h as usize, 32, lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // Mode Bar (`Photo | Video | Gallery` at `y = 1756`)
            for (mode, lbl) in [(CameraMode::Photo, "Photo"), (CameraMode::Video, "Video"), (CameraMode::Gallery, "Gallery")] {
                if let Some((idx, mt)) = find_target_by_action(targets, UiAction::CameraSetMode(mode)) {
                    let active = ui.camera.mode == mode;
                    draw_pill_button(surf, mt.x as usize, mt.y as usize, mt.w as usize, mt.h as usize, 36, lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }

            // Bottom Capture Dock: Gallery Thumb | Circular Dual-Ring Shutter | Lens Flip
            if let Some((idx, gt)) = targets
                .iter()
                .enumerate()
                .find(|(_, t)| t.action == UiAction::CameraSetMode(CameraMode::Gallery) && t.y >= 1860)
            {
                    fill_rounded_rect(surf, gt.x as usize, gt.y as usize, gt.w as usize, gt.h as usize, 28, 0xFF14_1E33);
                    draw_rounded_ring(surf, gt.x as usize, gt.y as usize, gt.w as usize, gt.h as usize, 28, 2, if k_focus == Some(idx) { pal.border_focus } else { 0xFF2B_3E60 });
                    if let Some(last_entry) = ui.camera.entries.iter().rev().find(|e| e.active) {
                        let px_sz = 4usize;
                        let ox = gt.x as usize + (gt.w as usize).saturating_sub(CAM_THUMB_W * px_sz) / 2;
                        let oy = gt.y as usize + (gt.h as usize).saturating_sub(CAM_THUMB_H * px_sz) / 2;
                        for r in 0..CAM_THUMB_H {
                            for c in 0..CAM_THUMB_W {
                                let col = cam_rgb565_to_rgb888(last_entry.thumb_rgb565[r * CAM_THUMB_W + c]);
                                surf.fill_rect(ox + c * px_sz, oy + r * px_sz, px_sz, px_sz, col);
                            }
                        }
                    } else {
                        draw_string_centered_aa(surf, gt.x as usize, gt.y as usize + 56, gt.w as usize, 32, "Gallery", pal.text1, 0xFF14_1E33, 2);
                    }
            }

            let shutter_act = if ui.camera.mode == CameraMode::Photo {
                UiAction::CameraCapturePhoto
            } else {
                UiAction::CameraToggleRecordVideo
            };
            if let Some((idx, st)) = find_target_by_action(targets, shutter_act) {
                let cx = st.x as usize + st.w as usize / 2;
                let cy = st.y as usize + st.h as usize / 2;
                let r = (st.w as usize / 2).saturating_sub(6);
                let ring_col = if !streaming {
                    0xFF3E_4C66
                } else if ui.camera.mode == CameraMode::Video && ui.camera.is_recording {
                    pal.alert
                } else {
                    0xFFFF_FFFF
                };
                draw_circle_ring(surf, cx, cy, r, 6, ring_col);
                let inner_col = if !streaming {
                    0xFF21_2B3E
                } else if ui.camera.mode == CameraMode::Video {
                    pal.alert
                } else if cap == Some(idx) {
                    pal.cyan
                } else {
                    0xFFFF_FFFF
                };
                fill_circle(surf, cx, cy, r - 14, inner_col);
                if ui.motion.shutter_flash.active && !ui.settings.reduced_motion() {
                    let rp_r = r + ((ui.motion.shutter_flash.progress_permille as usize * 18) / 1000);
                    draw_circle_ring(surf, cx, cy, rp_r, 3, pal.cyan);
                }
                if k_focus == Some(idx) {
                    draw_circle_ring(surf, cx, cy, r + 4, 3, pal.border_focus);
                }
            }

            if let Some((idx, ft)) = find_target_by_action(targets, UiAction::CameraToggleFacing) {
                draw_pill_button(surf, ft.x as usize, ft.y as usize, ft.w as usize, ft.h as usize, 36, "Flip Lens", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            // Bottom subtle banner cleanly above nav bar
            draw_string_centered_aa(surf, 36, 2248, 1008, 34, ui.camera.last_error.unwrap_or(ui.status_banner), if ui.camera.last_error.is_some() { pal.warn } else { pal.text1 }, vf_bg, 2);
        }
        CameraMode::Gallery => {
            render_screen_title(surf, "Camera Gallery", Some(ui.camera.last_error.unwrap_or(ui.status_banner)), ui, pal);
            for (mode, lbl) in [(CameraMode::Photo, "Photo"), (CameraMode::Video, "Video"), (CameraMode::Gallery, "Gallery")] {
                if let Some((idx, mt)) = find_target_by_action(targets, UiAction::CameraSetMode(mode)) {
                    let active = ui.camera.mode == mode;
                    draw_pill_button(surf, mt.x as usize, mt.y as usize, mt.w as usize, mt.h as usize, 34, lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary }, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
            }
            if let Some(sel) = ui
                .camera
                .selected_id
                .and_then(|id| ui.camera.find(id))
                .or_else(|| ui.camera.entries.iter().rev().find(|e| e.active))
            {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 660, RADIUS_L, pal.base1, false, false, pal);
                let px_sz = 18usize;
                let tw = CAM_THUMB_W * px_sz;
                let _th = CAM_THUMB_H * px_sz;
                let ox = (HANOIP_WIDTH - tw) / 2;
                let oy = 340usize;
                for r in 0..CAM_THUMB_H {
                    for c in 0..CAM_THUMB_W {
                        let col = cam_rgb565_to_rgb888(sel.thumb_rgb565[r * CAM_THUMB_W + c]);
                        surf.fill_rect(ox + c * px_sz, oy + r * px_sz, px_sz, px_sz, col);
                    }
                }
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 720, sel.filename_str(), pal.text0, pal.base1, sc);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 772, sel.facing.label(), pal.cyan, pal.base1, 2);
                if let Some((idx, dt)) = find_target_by_action(targets, UiAction::CameraDeleteEntry(sel.id)) {
                    draw_pill_button(surf, dt.x as usize, dt.y as usize, dt.w as usize, dt.h as usize, RADIUS_M, "Delete", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                }
                for (idx, &t) in targets.iter().enumerate() {
                    if let UiAction::CameraSelectEntry(eid) = t.action {
                        if let Some(e) = ui.camera.find(eid) {
                            draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, cap == Some(idx), k_focus == Some(idx), pal);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 32, e.filename_str(), pal.text0, pal.base1, sc);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 84, e.facing.label(), pal.text1, pal.base1, 2);
                        }
                    } else if let UiAction::CameraDeleteEntry(_) = t.action {
                        if t.y >= 1000 {
                            draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 20, "Delete", ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                        }
                    }
                }
            } else {
                draw_editorial_empty_state(
                    surf,
                    SCREEN_MARGIN_X,
                    340,
                    CONTENT_W,
                    1100,
                    EmptyEmblemKind::CameraOffline,
                    "No photos or videos captured yet",
                    "Captures appear here once saved by an active camera sensor",
                    pal,
                );
                draw_elevated_card(surf, SCREEN_MARGIN_X, 1472, CONTENT_W, 720, RADIUS_L, pal.base1, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1516, "Local Photo & Video Storage", pal.text0, pal.base1, sc);
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1576,
                    CONTENT_W - 56,
                    "Photos and recordings are saved privately on device without cloud sync.",
                    pal.text1,
                    Some(pal.base1),
                    2,
                );
                draw_text_clipped_aa(
                    surf,
                    SCREEN_MARGIN_X + 28,
                    1880,
                    CONTENT_W - 56,
                    snap.camera_hw.stage.label(),
                    pal.cyan,
                    Some(pal.base1),
                    2,
                );
            }
            render_viewport_footer(surf, ui.status_banner, pal);
        }
    }
}

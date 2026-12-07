#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::push_text_keyboard_targets;
use crate::ui::app_runtime::AppSlot;
use crate::ui::camera::CameraMode;
use crate::ui::music::{MusicPlaylistFilter, MusicTab, MAX_MUSIC_TRACKS};
use crate::ui::phone::PhoneTab;
use crate::ui::settings_store::SettingsCategory;
use crate::ui::store::{
    StoreCategory, StorePackageEntry, StoreTab, IPK_PERM_AUDIO, IPK_PERM_CAMERA, IPK_PERM_LOCATION,
    IPK_PERM_NETWORK, IPK_PERM_STORAGE, MAX_STORE_PACKAGES,
};
use crate::ui::tokens::{CONTENT_W, SCREEN_MARGIN_X};

#[inline]
fn add_tgt(
    t: &mut TargetList,
    next_id: &mut u8,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    label: &'static str,
    action: UiAction,
    role: UiRole,
) {
    let id = *next_id;
    *next_id = next_id.saturating_add(1);
    t.push(UiTarget {
        id,
        x,
        y,
        w,
        h,
        label,
        action,
        role,
    });
}

pub(super) fn store_pkg_matches(
    pkg: &StorePackageEntry,
    cat: StoreCategory,
    query: &str,
) -> bool {
    let cat_ok = match cat {
        StoreCategory::All => true,
        StoreCategory::Utilities => pkg.category == "Utilities",
        StoreCategory::Navigation => pkg.category == "Navigation",
        StoreCategory::Audio => pkg.category == "Audio",
        StoreCategory::Productivity => pkg.category == "Productivity",
    };
    if !cat_ok {
        return false;
    }
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let mut tb = [0u8; 64];
    let mut tl = 0usize;
    for &b in pkg.title.as_bytes() {
        if tl < tb.len() {
            tb[tl] = b.to_ascii_lowercase();
            tl += 1;
        }
    }
    let title_lo = core::str::from_utf8(&tb[..tl]).unwrap_or("");
    let mut db = [0u8; 96];
    let mut dl = 0usize;
    for &b in pkg.description.as_bytes() {
        if dl < db.len() {
            db[dl] = b.to_ascii_lowercase();
            dl += 1;
        }
    }
    let desc_lo = core::str::from_utf8(&db[..dl]).unwrap_or("");
    title_lo.contains(q) || desc_lo.contains(q)
}

/// Interactive targets for Music Player (`NowPlaying`, `Library`, `Playlists`, `Queue`).
pub(super) fn push_music_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    let tabs = [
        ("Now Playing", MusicTab::NowPlaying),
        ("Library", MusicTab::Library),
        ("Playlists", MusicTab::Playlists),
        ("Queue", MusicTab::Queue),
    ];
    for (i, &(lbl, tab)) in tabs.iter().enumerate() {
        add_tgt(
            t,
            next_id,
            36 + (i as u32) * 256,
            200,
            240,
            68,
            lbl,
            UiAction::MusicSetTab(tab),
            UiRole::SecondaryCard,
        );
    }

    match ui.music.tab {
        MusicTab::NowPlaying => {
            add_tgt(t, next_id, 36, 972, 160, 68, "-10s", UiAction::MusicSeekDelta(-10), UiRole::ActionBtn);
            add_tgt(t, next_id, 884, 972, 160, 68, "+10s", UiAction::MusicSeekDelta(10), UiRole::ActionBtn);

            add_tgt(t, next_id, 36, 1084, 216, 144, "Prev", UiAction::MusicPrev, UiRole::ActionBtn);
            add_tgt(
                t,
                next_id,
                276,
                1084,
                324,
                144,
                if ui.music.is_playing { "Pause" } else { "Play" },
                UiAction::MusicPlayPause,
                UiRole::PrimaryCard,
            );
            add_tgt(t, next_id, 624, 1084, 216, 144, "Next", UiAction::MusicNext, UiRole::ActionBtn);
            add_tgt(t, next_id, 864, 1084, 180, 144, "Stop", UiAction::MusicStop, UiRole::ActionBtn);

            add_tgt(t, next_id, 36, 1260, 320, 100, "Favorite", UiAction::MusicToggleFavorite, UiRole::ActionBtn);
            add_tgt(t, next_id, 380, 1260, 320, 100, "Repeat", UiAction::MusicCycleRepeat, UiRole::ActionBtn);
            add_tgt(t, next_id, 724, 1260, 320, 100, "Shuffle", UiAction::MusicToggleShuffle, UiRole::ActionBtn);

            add_tgt(t, next_id, 36, 1388, 492, 104, "Scan Local Audio", UiAction::MusicScanMedia, UiRole::ActionBtn);
            add_tgt(
                t,
                next_id,
                552,
                1388,
                492,
                104,
                "Audio Settings",
                UiAction::OpenSettingsCategory(SettingsCategory::Audio),
                UiRole::SecondaryCard,
            );
        }
        MusicTab::Library | MusicTab::Playlists | MusicTab::Queue => {
            add_tgt(t, next_id, 36, 296, 492, 80, "Scan Local Audio", UiAction::MusicScanMedia, UiRole::ActionBtn);
            if ui.music.tab == MusicTab::Playlists {
                add_tgt(
                    t,
                    next_id,
                    552,
                    296,
                    492,
                    80,
                    ui.music.playlist_filter.label(),
                    UiAction::MusicCyclePlaylist,
                    UiRole::SecondaryCard,
                );
            } else {
                add_tgt(
                    t,
                    next_id,
                    552,
                    296,
                    492,
                    80,
                    "Now Playing",
                    UiAction::MusicSetTab(MusicTab::NowPlaying),
                    UiRole::PrimaryCard,
                );
            }

            let mut row = 0u32;
            for tr in ui.music.tracks.iter() {
                if !tr.active || row as usize >= MAX_MUSIC_TRACKS {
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
                add_tgt(
                    t,
                    next_id,
                    SCREEN_MARGIN_X as u32,
                    400 + row * 172,
                    CONTENT_W as u32,
                    152,
                    "Select Track",
                    UiAction::MusicSelectTrack(tr.id),
                    UiRole::SecondaryCard,
                );
                row += 1;
            }
        }
    }
}

/// Interactive targets for Phone (`Favorites`, `Recents`, `Contacts`, `Keypad`, and active call UI).
pub(super) fn push_phone_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    let tabs = [
        ("Favorites", PhoneTab::Favorites),
        ("Recents", PhoneTab::Recents),
        ("Contacts", PhoneTab::Contacts),
        ("Keypad", PhoneTab::Keypad),
    ];
    for (i, &(lbl, tab)) in tabs.iter().enumerate() {
        add_tgt(
            t,
            next_id,
            36 + (i as u32) * 256,
            200,
            240,
            68,
            lbl,
            UiAction::PhoneSetTab(tab),
            UiRole::SecondaryCard,
        );
    }

    match ui.phone.tab {
        PhoneTab::Keypad => {
            if ui.phone.in_call {
                add_tgt(t, next_id, 112, 1100, 416, 136, "Mute", UiAction::PhoneToggleMute, UiRole::ActionBtn);
                add_tgt(t, next_id, 552, 1100, 416, 136, "Speaker", UiAction::PhoneToggleSpeaker, UiRole::ActionBtn);
                add_tgt(t, next_id, 220, 1284, 640, 144, "End Call", UiAction::PhoneEndCall, UiRole::PrimaryCard);
            } else {
                add_tgt(t, next_id, 856, 432, 160, 76, "Clear", UiAction::PhoneDialClear, UiRole::ActionBtn);
                const KEYS: [(&str, u8); 12] = [
                    ("1", b'1'), ("2", b'2'), ("3", b'3'),
                    ("4", b'4'), ("5", b'5'), ("6", b'6'),
                    ("7", b'7'), ("8", b'8'), ("9", b'9'),
                    ("*", b'*'), ("0", b'0'), ("#", b'#'),
                ];
                for (idx, &(lbl, ch)) in KEYS.iter().enumerate() {
                    let r = (idx / 3) as u32;
                    let c = (idx % 3) as u32;
                    add_tgt(
                        t,
                        next_id,
                        84 + c * 316,
                        636 + r * 228,
                        276,
                        204,
                        lbl,
                        UiAction::PhoneDialDigit(ch),
                        UiRole::ActionBtn,
                    );
                }
                add_tgt(t, next_id, 84, 1564, 276, 136, "Contacts", UiAction::PhoneSetTab(PhoneTab::Contacts), UiRole::SecondaryCard);
                add_tgt(t, next_id, 400, 1564, 276, 136, "Dial", UiAction::PhoneDialCall, UiRole::PrimaryCard);
                add_tgt(t, next_id, 716, 1564, 276, 136, "Del", UiAction::PhoneDialBackspace, UiRole::ActionBtn);

                add_tgt(t, next_id, 84, 1724, 276, 92, "+", UiAction::PhoneDialDigit(b'+'), UiRole::ActionBtn);
                add_tgt(
                    t,
                    next_id,
                    400,
                    1724,
                    592,
                    92,
                    "Manage Contacts",
                    UiAction::OpenApp(AppSlot::Contacts),
                    UiRole::SecondaryCard,
                );
            }
        }
        PhoneTab::Recents => {
            add_tgt(t, next_id, 744, 296, 300, 76, "Clear Log", UiAction::PhoneClearLog, UiRole::ActionBtn);
            let mut row = 0u32;
            for (slot_idx, l) in ui.phone.logs.iter().enumerate().rev() {
                if !l.active || row >= 9 {
                    continue;
                }
                add_tgt(
                    t,
                    next_id,
                    SCREEN_MARGIN_X as u32,
                    396 + row * 168,
                    CONTENT_W as u32,
                    148,
                    "Call Recents Entry",
                    UiAction::PhoneCallLogIdx(slot_idx),
                    UiRole::SecondaryCard,
                );
                row += 1;
            }
        }
        PhoneTab::Favorites | PhoneTab::Contacts => {
            add_tgt(
                t,
                next_id,
                704,
                296,
                340,
                76,
                "All Contacts App",
                UiAction::OpenApp(AppSlot::Contacts),
                UiRole::SecondaryCard,
            );
            let fav_only = ui.phone.tab == PhoneTab::Favorites;
            let mut row = 0u32;
            for (slot_idx, c) in ui.contacts.entries.iter().enumerate() {
                if !c.active || row >= 8 {
                    continue;
                }
                if fav_only && !c.favorite {
                    continue;
                }
                add_tgt(
                    t,
                    next_id,
                    SCREEN_MARGIN_X as u32,
                    396 + row * 168,
                    CONTENT_W as u32,
                    148,
                    "Call Contact",
                    UiAction::PhoneSelectContactIdx(slot_idx),
                    UiRole::SecondaryCard,
                );
                row += 1;
            }
        }
    }
}

/// Interactive targets for Ind Store (`Catalog`, `Installed`, `Detail`, `PermPrompt`, `AppRunner`).
pub(super) fn push_store_targets(t: &mut TargetList, next_id: &mut u8, ui: &IndosShellState) {
    if ui.store.tab == StoreTab::Detail {
        add_tgt(
            t,
            next_id,
            36,
            200,
            264,
            68,
            "Back",
            UiAction::StoreSetTab(ui.store_detail_return_tab),
            UiRole::SecondaryCard,
        );
        add_tgt(
            t,
            next_id,
            380,
            200,
            316,
            68,
            "Catalog",
            UiAction::StoreSetTab(StoreTab::Catalog),
            UiRole::SecondaryCard,
        );
        add_tgt(
            t,
            next_id,
            712,
            200,
            332,
            68,
            "Installed",
            UiAction::StoreSetTab(StoreTab::Installed),
            UiRole::SecondaryCard,
        );
    } else {
        add_tgt(t, next_id, 36, 200, 340, 68, "Catalog", UiAction::StoreSetTab(StoreTab::Catalog), UiRole::SecondaryCard);
        add_tgt(t, next_id, 392, 200, 340, 68, "Installed", UiAction::StoreSetTab(StoreTab::Installed), UiRole::SecondaryCard);
        add_tgt(t, next_id, 748, 200, 296, 68, "Search", UiAction::StoreToggleSearch, UiRole::ActionBtn);
    }

    match ui.store.tab {
        StoreTab::Catalog => {
            let has_q = ui.store_search_len > 0;
            add_tgt(
                t,
                next_id,
                36,
                288,
                if has_q { 840 } else { 1008 },
                76,
                "Search Store",
                UiAction::StoreToggleSearch,
                UiRole::SecondaryCard,
            );
            if has_q {
                add_tgt(t, next_id, 892, 288, 152, 76, "Clear", UiAction::StoreSearchClear, UiRole::ActionBtn);
            }

            for (ci, &cat) in StoreCategory::ALL.iter().enumerate() {
                add_tgt(
                    t,
                    next_id,
                    36 + (ci as u32) * 205,
                    380,
                    188,
                    64,
                    cat.label(),
                    UiAction::StoreSetCategory(cat),
                    UiRole::SecondaryCard,
                );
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

            if ui.store_search_open {
                let show = mcnt.min(3);
                for r in 0..show {
                    let i = matched[r];
                    let cy = 464 + (r as u32) * 224;
                    add_tgt(t, next_id, 584, cy + 124, 208, 72, "Details", UiAction::StoreOpenDetail(i), UiRole::SecondaryCard);
                    if ui.store.packages[i].installed {
                        add_tgt(t, next_id, 808, cy + 124, 216, 72, "Launch", UiAction::StoreLaunchPkg(i), UiRole::PrimaryCard);
                    } else {
                        add_tgt(t, next_id, 808, cy + 124, 216, 72, "Install", UiAction::StoreBeginInstall(i), UiRole::PrimaryCard);
                    }
                }
                push_text_keyboard_targets(t, next_id, ui.kbd_symbols);
            } else if mcnt > 0 {
                // Hero Featured Package (y = 464..768)
                let hi = matched[0];
                add_tgt(t, next_id, 584, 676, 208, 72, "Details", UiAction::StoreOpenDetail(hi), UiRole::SecondaryCard);
                if ui.store.packages[hi].installed {
                    add_tgt(t, next_id, 808, 676, 216, 72, "Launch", UiAction::StoreLaunchPkg(hi), UiRole::PrimaryCard);
                } else {
                    add_tgt(t, next_id, 808, 676, 216, 72, "Install", UiAction::StoreBeginInstall(hi), UiRole::PrimaryCard);
                }

                // Curated Compact Package Cards (y = 792..1720)
                for r in 1..mcnt {
                    let i = matched[r];
                    let cy = 792 + ((r - 1) as u32) * 256;
                    add_tgt(t, next_id, 584, cy + 140, 208, 72, "Details", UiAction::StoreOpenDetail(i), UiRole::SecondaryCard);
                    if ui.store.packages[i].installed {
                        add_tgt(t, next_id, 808, cy + 140, 216, 72, "Launch", UiAction::StoreLaunchPkg(i), UiRole::PrimaryCard);
                    } else {
                        add_tgt(t, next_id, 808, cy + 140, 216, 72, "Install", UiAction::StoreBeginInstall(i), UiRole::PrimaryCard);
                    }
                }
            }
        }
        StoreTab::Detail => {
            let idx = ui.store.selected_idx.min(MAX_STORE_PACKAGES - 1);
            let pkg = ui.store.packages[idx];
            if pkg.installed {
                add_tgt(t, next_id, 580, 312, 440, 84, "Open App", UiAction::StoreLaunchPkg(idx), UiRole::PrimaryCard);
                add_tgt(t, next_id, 580, 412, 440, 72, "Uninstall", UiAction::StoreUninstallPkg(idx), UiRole::ActionBtn);
            } else {
                add_tgt(t, next_id, 580, 312, 440, 88, "Install App", UiAction::StoreBeginInstall(idx), UiRole::PrimaryCard);
            }
            add_tgt(
                t,
                next_id,
                36,
                1320,
                1008,
                84,
                "Package Security & Signature Details",
                UiAction::StoreToggleSecurity,
                UiRole::SecondaryCard,
            );
            if ui.store_security_expanded {
                add_tgt(
                    t,
                    next_id,
                    64,
                    1568,
                    460,
                    84,
                    "Verify Signature Guard",
                    UiAction::StoreTestTamperReject,
                    UiRole::ActionBtn,
                );
            }
        }
        StoreTab::Installed => {
            let mut row = 0u32;
            for (i, pkg) in ui.store.packages.iter().enumerate() {
                if !pkg.installed {
                    continue;
                }
                let cy = 304 + row * 380;
                add_tgt(t, next_id, 556, cy + 28, 216, 80, "Launch", UiAction::StoreLaunchPkg(i), UiRole::PrimaryCard);
                add_tgt(t, next_id, 792, cy + 28, 224, 80, "Uninstall", UiAction::StoreUninstallPkg(i), UiRole::ActionBtn);
                let mut pcol = 0u32;
                for bit in [IPK_PERM_STORAGE, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_CAMERA] {
                    if (pkg.declared_perms & bit) != 0 && pcol < 3 {
                        add_tgt(
                            t,
                            next_id,
                            64 + pcol * 316,
                            cy + 220,
                            296,
                            76,
                            "Toggle Perm",
                            UiAction::StoreToggleInstalledPerm(i, bit),
                            UiRole::ActionBtn,
                        );
                        pcol += 1;
                    }
                }
                row += 1;
            }
        }
        StoreTab::PermPrompt => {
            let pkg = ui.store.packages[ui.store.selected_idx.min(MAX_STORE_PACKAGES - 1)];
            let mut p_row = 0u32;
            for bit in [IPK_PERM_STORAGE, IPK_PERM_AUDIO, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_CAMERA] {
                if (pkg.declared_perms & bit) != 0 {
                    add_tgt(
                        t,
                        next_id,
                        36,
                        604 + p_row * 132,
                        CONTENT_W as u32,
                        112,
                        "Toggle Approval",
                        UiAction::StoreTogglePendingPerm(bit),
                        UiRole::ActionBtn,
                    );
                    p_row += 1;
                }
            }
            add_tgt(t, next_id, 36, 1368, 492, 120, "Cancel", UiAction::StoreCancelPrompt, UiRole::SecondaryCard);
            add_tgt(t, next_id, 552, 1368, 492, 120, "Approve & Install", UiAction::StoreConfirmInstall, UiRole::PrimaryCard);
        }
        StoreTab::AppRunner => {
            add_tgt(t, next_id, 36, 2112, 1008, 116, "Close App", UiAction::StoreSetTab(StoreTab::Installed), UiRole::PrimaryCard);
        }
    }
}

/// Interactive targets for Camera (`Photo`, `Video`, `Gallery`) edge-to-edge viewfinder.
pub(super) fn push_camera_targets(
    t: &mut TargetList,
    next_id: &mut u8,
    ui: &IndosShellState,
) {
    match ui.camera.mode {
        CameraMode::Photo | CameraMode::Video => {
            // Compact Floating Top Pill Bar (y = 112..180)
            add_tgt(t, next_id, 36, 112, 232, 68, "Flash", UiAction::CameraCycleFlash, UiRole::ActionBtn);
            add_tgt(t, next_id, 284, 112, 232, 68, "Grid", UiAction::CameraToggleGrid, UiRole::ActionBtn);
            add_tgt(t, next_id, 532, 112, 244, 68, "Geotag", UiAction::CameraToggleGeotag, UiRole::ActionBtn);
            add_tgt(t, next_id, 792, 112, 252, 68, "Refresh", UiAction::CameraProbeHardware, UiRole::ActionBtn);

            // Zoom Preset Pills inside lower viewfinder (`y = 1628..1692`)
            add_tgt(t, next_id, 336, 1628, 124, 64, "1x", UiAction::CameraSetZoom(100), UiRole::ActionBtn);
            add_tgt(t, next_id, 478, 1628, 124, 64, "2x", UiAction::CameraSetZoom(200), UiRole::ActionBtn);
            add_tgt(t, next_id, 620, 1628, 124, 64, "4x", UiAction::CameraSetZoom(400), UiRole::ActionBtn);

            // Mode Bar (`y = 1756..1828`)
            add_tgt(t, next_id, 144, 1756, 252, 72, "Photo", UiAction::CameraSetMode(CameraMode::Photo), UiRole::SecondaryCard);
            add_tgt(t, next_id, 414, 1756, 252, 72, "Video", UiAction::CameraSetMode(CameraMode::Video), UiRole::SecondaryCard);
            add_tgt(t, next_id, 684, 1756, 252, 72, "Gallery", UiAction::CameraSetMode(CameraMode::Gallery), UiRole::SecondaryCard);

            // Bottom Capture Dock (`y = 1892..2080`): Thumbnail | Shutter | Flip Camera
            add_tgt(t, next_id, 76, 1916, 144, 144, "Recent Photo", UiAction::CameraSetMode(CameraMode::Gallery), UiRole::SecondaryCard);
            let (shutter_lbl, shutter_act) = if ui.camera.mode == CameraMode::Photo {
                ("Capture Photo", UiAction::CameraCapturePhoto)
            } else if ui.camera.is_recording {
                ("Stop Recording", UiAction::CameraToggleRecordVideo)
            } else {
                ("Record Video", UiAction::CameraToggleRecordVideo)
            };
            add_tgt(t, next_id, 446, 1892, 188, 188, shutter_lbl, shutter_act, UiRole::PrimaryCard);
            add_tgt(t, next_id, 812, 1916, 192, 144, "Flip", UiAction::CameraToggleFacing, UiRole::ActionBtn);
        }
        CameraMode::Gallery => {
            add_tgt(t, next_id, 36, 200, 324, 68, "Photo", UiAction::CameraSetMode(CameraMode::Photo), UiRole::SecondaryCard);
            add_tgt(t, next_id, 378, 200, 324, 68, "Video", UiAction::CameraSetMode(CameraMode::Video), UiRole::SecondaryCard);
            add_tgt(t, next_id, 720, 200, 324, 68, "Gallery", UiAction::CameraSetMode(CameraMode::Gallery), UiRole::SecondaryCard);
            if let Some(sel) = ui
                .camera
                .selected_id
                .and_then(|id| ui.camera.find(id))
                .or_else(|| ui.camera.entries.iter().rev().find(|e| e.active))
            {
                add_tgt(t, next_id, 436, 840, 360, 88, "Delete Photo", UiAction::CameraDeleteEntry(sel.id), UiRole::ActionBtn);
            }
            let mut row = 0u32;
            for e in ui.camera.entries.iter().rev() {
                if !e.active || row >= 6 {
                    continue;
                }
                let ry = 1004 + row * 184;
                add_tgt(t, next_id, 36, ry, 804, 160, "Select Photo", UiAction::CameraSelectEntry(e.id), UiRole::SecondaryCard);
                add_tgt(t, next_id, 856, ry + 26, 188, 108, "Delete", UiAction::CameraDeleteEntry(e.id), UiRole::ActionBtn);
                row += 1;
            }
        }
    }
}

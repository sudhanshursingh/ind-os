//! Interactive target layout computation for Contacts, Screenshots, and Messages.

#![forbid(unsafe_code)]
#![forbid(unsafe_code)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::push_text_keyboard_targets;
use crate::ui::app_runtime::AppSlot;
use crate::ui::contacts::{ContactField, ContactGroup, ContactsView, MAX_CONTACTS};
use crate::ui::settings_store::SettingsCategory;
use crate::ui::tokens::{CARD_GAP_PX, CONTENT_W, SCREEN_MARGIN_X};

/// Targets for Contacts app.
pub(super) fn push_contacts_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        match ui.contacts.view {
            ContactsView::List => {
                t.push(UiTarget {
                    id: next_id,
                    x: 616,
                    y: 104,
                    w: 188,
                    h: 80,
                    label: "vCard",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ContactsOpenVcf,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 820,
                    y: 104,
                    w: 224,
                    h: 80,
                    label: "+ New",
                    role: UiRole::PrimaryCard,
                    action: UiAction::ContactsNew,
                });
                next_id += 1;

                let has_q = ui.contacts.search_len > 0;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 228,
                    w: if has_q { 820 } else { cw },
                    h: 96,
                    label: "Search Contacts",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ContactsToggleSearch,
                });
                next_id += 1;
                if has_q {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 836,
                        y: 228,
                        w: 172,
                        h: 96,
                        label: "Clear",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsSearchClear,
                    });
                    next_id += 1;
                }

                for (i, &grp) in ContactGroup::ALL.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + (i as u32) * 204,
                        y: 340,
                        w: 192,
                        h: 68,
                        label: grp.filter_label(),
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsSetGroup(grp),
                    });
                    next_id += 1;
                }

                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 420,
                    w: 292,
                    h: 68,
                    label: "Favorites Only",
                    role: UiRole::ActionBtn,
                    action: UiAction::ContactsToggleFavFilter,
                });
                next_id += 1;

                let mut matched = [0usize; MAX_CONTACTS];
                let cnt = ui.contacts.filtered_indices(&mut matched);
                let per_page = if ui.contacts.search_active { 7 } else { 10 };
                let start = (ui.contacts.list_page * per_page).min(cnt);
                if start > 0 {
                    t.push(UiTarget {
                        id: next_id,
                        x: 760,
                        y: 420,
                        w: 132,
                        h: 68,
                        label: "Prev",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsStepPage(-1),
                    });
                    next_id += 1;
                }
                if start + per_page < cnt {
                    t.push(UiTarget {
                        id: next_id,
                        x: 912,
                        y: 420,
                        w: 132,
                        h: 68,
                        label: "Next",
                        role: UiRole::ActionBtn,
                        action: UiAction::ContactsStepPage(1),
                    });
                    next_id += 1;
                }

                if cnt == 0 {
                    t.push(UiTarget {
                        id: next_id,
                        x: 84,
                        y: 776,
                        w: 444,
                        h: 96,
                        label: "+ New Contact",
                        role: UiRole::PrimaryCard,
                        action: UiAction::ContactsNew,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 552,
                        y: 776,
                        w: 444,
                        h: 96,
                        label: "Import .vcf",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsOpenVcf,
                    });
                    next_id += 1;
                } else {
                    let show_end = (start + per_page).min(cnt);
                    for (row, &idx) in matched[start..show_end].iter().enumerate() {
                        let c = ui.contacts.entries[idx];
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 508 + (row as u32) * 144,
                            w: cw,
                            h: 132,
                            label: "Open Contact",
                            role: UiRole::SecondaryCard,
                            action: UiAction::ContactsOpenDetail(c.id),
                        });
                        next_id += 1;
                    }
                }

                if ui.contacts.search_active {
                    push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
                }
            }
            ContactsView::Detail(id) => {
                for (i, &(x, y, lbl, act)) in [
                    (mx, 768u32, "Edit Contact", UiAction::ContactsEdit(id)),
                    (col2_x, 768, "Toggle Star", UiAction::ContactsToggleFavorite(id)),
                    (mx, 896, "Export .vcf", UiAction::ContactsExportSingleVcf(id)),
                    (col2_x, 896, "Delete Contact", UiAction::ContactsDelete(id)),
                ]
                .iter()
                .enumerate()
                {
                    t.push(UiTarget {
                        id: next_id,
                        x,
                        y,
                        w: col_w,
                        h: 112,
                        label: lbl,
                        role: if i == 0 { UiRole::PrimaryCard } else { UiRole::ActionBtn },
                        action: act,
                    });
                    next_id += 1;
                }
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 1044,
                    w: cw,
                    h: 104,
                    label: "Back to All Contacts",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ContactsCloseSubView,
                });
                next_id += 1;
            }
            ContactsView::Editor => {
                t.push(UiTarget {
                    id: next_id,
                    x: 588,
                    y: 104,
                    w: 212,
                    h: 80,
                    label: "Cancel",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ContactsCancelEdit,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 816,
                    y: 104,
                    w: 228,
                    h: 80,
                    label: "Save",
                    role: UiRole::PrimaryCard,
                    action: UiAction::ContactsSaveDraft,
                });
                next_id += 1;
                for (i, &(field, y)) in [
                    (ContactField::Name, 232u32),
                    (ContactField::Phone, 358),
                    (ContactField::Email, 484),
                    (ContactField::Notes, 610),
                ]
                .iter()
                .enumerate()
                {
                    let _ = i;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y,
                        w: cw,
                        h: 112,
                        label: field.label(),
                        role: UiRole::SecondaryCard,
                        action: UiAction::ContactsSetField(field),
                    });
                    next_id += 1;
                }
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 744,
                    w: col_w,
                    h: 96,
                    label: "Cycle Group",
                    role: UiRole::ActionBtn,
                    action: UiAction::ContactsCycleDraftGroup,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: col2_x,
                    y: 744,
                    w: col_w,
                    h: 96,
                    label: "Toggle Star",
                    role: UiRole::ActionBtn,
                    action: UiAction::ContactsToggleDraftFav,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 880,
                    w: col_w,
                    h: 100,
                    label: "Cancel",
                    role: UiRole::SecondaryCard,
                    action: UiAction::ContactsCancelEdit,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: col2_x,
                    y: 880,
                    w: col_w,
                    h: 100,
                    label: "Save Contact",
                    role: UiRole::PrimaryCard,
                    action: UiAction::ContactsSaveDraft,
                });
                next_id += 1;
                push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
            }
            ContactsView::VcfSheet => {
                for &(y, lbl, act) in &[
                    (988u32, "Export All Contacts (.vcf)", UiAction::ContactsExportAllVcf),
                    (1112, "Verify .vcf Roundtrip", UiAction::ContactsRoundtripVcf),
                    (1236, "Import Sample vCard", UiAction::ContactsImportSampleVcf),
                    (1360, "Back to Contacts", UiAction::ContactsCloseSubView),
                ] {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y,
                        w: cw,
                        h: 108,
                        label: lbl,
                        role: if y == 988 { UiRole::PrimaryCard } else { UiRole::SecondaryCard },
                        action: act,
                    });
                    next_id += 1;
                }
            }
        }
        let _ = next_id;
    *next_id_out = next_id;
}

/// Targets for Screenshots gallery.
pub(super) fn push_screenshots_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        t.push(UiTarget {
            id: next_id,
            x: mx,
            y: 208,
            w: col_w,
            h: 72,
            label: "< Settings",
            role: UiRole::SecondaryCard,
            action: UiAction::OpenSettingsCategory(SettingsCategory::Screenshots),
        });
        next_id += 1;
        t.push(UiTarget {
            id: next_id,
            x: col2_x,
            y: 208,
            w: col_w,
            h: 72,
            label: "Capture New",
            role: UiRole::PrimaryCard,
            action: UiAction::CaptureScreenshotNow,
        });
        next_id += 1;
        if let Some(sel) = ui
            .screenshots
            .selected_id
            .and_then(|id| ui.screenshots.find(id))
            .or_else(|| ui.screenshots.entries.iter().rev().find(|e| e.active))
        {
            t.push(UiTarget {
                id: next_id,
                x: mx + 360,
                y: 904,
                w: 320,
                h: 88,
                label: "Delete Shot",
                role: UiRole::ActionBtn,
                action: UiAction::ScreenshotDeleteEntry(sel.id),
            });
            next_id += 1;
        }
        let mut row = 0u32;
        for e in ui.screenshots.entries.iter().rev() {
            if !e.active || row >= 4 {
                continue;
            }
            let ry = 1068 + row * 176;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: ry,
                w: 804,
                h: 152,
                label: "Select Shot",
                role: UiRole::SecondaryCard,
                action: UiAction::ScreenshotSelectEntry(e.id),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + 820,
                y: ry + 24,
                w: 188,
                h: 104,
                label: "Delete",
                role: UiRole::ActionBtn,
                action: UiAction::ScreenshotDeleteEntry(e.id),
            });
            next_id += 1;
            row += 1;
        }
        let _ = next_id;
    *next_id_out = next_id;
}

/// Targets for Messages app.
pub(super) fn push_messages_targets(t: &mut TargetList, next_id_out: &mut u8, ui: &IndosShellState) {
    let mut next_id = *next_id_out;
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;
    let _ = (cw, mx, col_w, col2_x);
        use crate::ui::messages::{MessagesView, MsgField, MAX_MESSAGES};
        match ui.messages.view {
            MessagesView::Threads => {
                t.push(UiTarget {
                    id: next_id, x: mx, y: 208, w: 636, h: 84,
                    label: "New Message", role: UiRole::PrimaryCard, action: UiAction::MsgOpenCompose,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx + 656, y: 208, w: 352, h: 84,
                    label: "Contacts", role: UiRole::SecondaryCard, action: UiAction::OpenApp(AppSlot::Contacts),
                });
                next_id += 1;
                let mut threads = [0usize; MAX_MESSAGES];
                let cnt = ui.messages.collect_unique_threads(&mut threads).min(9);
                for i in 0..cnt {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 320 + (i as u32) * 192,
                        w: cw,
                        h: 172,
                        label: "Open SMS Thread",
                        role: UiRole::SecondaryCard,
                        action: UiAction::MsgOpenThread(threads[i]),
                    });
                    next_id += 1;
                }
            }
            MessagesView::ThreadDetail => {
                t.push(UiTarget {
                    id: next_id, x: mx, y: 208, w: 320, h: 76,
                    label: "Threads", role: UiRole::SecondaryCard, action: UiAction::MsgBackToThreads,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx + 688, y: 208, w: 320, h: 76,
                    label: "Delete Thread", role: UiRole::ActionBtn, action: UiAction::MsgDeleteThread,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx + 736, y: 1548, w: 272, h: 140,
                    label: "Send", role: UiRole::PrimaryCard, action: UiAction::MsgSendDraft,
                });
                next_id += 1;
                push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
            }
            MessagesView::Compose => {
                t.push(UiTarget {
                    id: next_id, x: mx, y: 208, w: 320, h: 76,
                    label: "Cancel", role: UiRole::SecondaryCard, action: UiAction::MsgBackToThreads,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx + 688, y: 208, w: 320, h: 76,
                    label: "Send SMS", role: UiRole::PrimaryCard, action: UiAction::MsgSendDraft,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx, y: 312, w: cw, h: 180,
                    label: "Recipient", role: UiRole::SecondaryCard, action: UiAction::MsgSetField(MsgField::Recipient),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id, x: mx, y: 516, w: cw, h: 460,
                    label: "SMS Body", role: UiRole::SecondaryCard, action: UiAction::MsgSetField(MsgField::Body),
                });
                next_id += 1;
                push_text_keyboard_targets(t, &mut next_id, ui.kbd_symbols);
            }
        }
        let _ = next_id;
    *next_id_out = next_id;
}


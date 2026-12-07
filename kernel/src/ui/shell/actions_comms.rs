//! Communications & input action handlers: Contacts, Phone, Messages & shared soft keyboard.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::actions_guards::*;
use super::actions_media::execute_companion_query;
use super::actions_system::{apply_brightness_bar_x, record_brightness_update, set_brightness_pref, sync_audio_policy_state};
use super::state::IndosShellState;
use super::types::*;
use crate::ui::a11y::next_zoom_preset;
use crate::ui::app_runtime::{APP_ALL_CAPS, CAP_APP_NOTES_WRITE};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{CalEditorField, CalView, CalendarEvent, CivilDate};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactsView};
use crate::ui::connectivity::{format_mac_colon, WifiEditorField, WifiView};
use crate::ui::notifications::{AisSafetyMode, NotifPriority, ShadeViewTab, CAP_NOTIFY_POST, CAP_QUICK_SETTINGS_WRITE};
use crate::ui::settings_store::{AudioOutputRoute, ConsentScope, SettingsCategory, SoundMode, StoreError, STORE_ALL_CAPS};
use crate::ui::tokens::{CONTENT_W, HANOIP_WIDTH, SCREEN_MARGIN_X};

pub(super) fn handle_comms_action(ui: &mut IndosShellState, action: UiAction) {
    match action {
        UiAction::TextKeyChar(ch) => {
            if ui.screen == ShellScreen::ContactsApp {
                match ui.contacts.view {
                    ContactsView::Editor => {
                        ui.contacts.draft_push_byte(ch);
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 224, w: HANOIP_WIDTH, h: 836 });
                        return;
                    }
                    ContactsView::List => {
                        ui.contacts.search_push_byte(ch);
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 212, w: HANOIP_WIDTH, h: 1496 });
                        return;
                    }
                    _ => {}
                }
            } else if ui.screen == ShellScreen::ClockApp
                && ui.clock_app.tab == ClockTab::Alarm
                && ui.alarms.view == crate::ui::alarm::AlarmView::Editor
                && ui.alarms.draft_editing_label
            {
                ui.alarms.push_draft_label_char(ch);
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_push_byte(ch);
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
                return;
            } else if ui.screen == ShellScreen::MessagesApp
                && matches!(
                    ui.messages.view,
                    crate::ui::messages::MessagesView::Compose
                        | crate::ui::messages::MessagesView::ThreadDetail
                )
            {
                ui.messages.push_char(ch);
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Companion && ui.companion.keyboard_open {
                ui.companion.push_char(ch);
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::StoreApp && ui.store_search_open {
                if ui.store_search_len < ui.store_search_query.len() {
                    ui.store_search_query[ui.store_search_len] = ch.to_ascii_lowercase();
                    ui.store_search_len += 1;
                }
                ui.full_dirty = true;
                return;
            }
            ui.full_dirty = true;
        }
        UiAction::TextKeyBackspace => {
            if ui.screen == ShellScreen::ContactsApp {
                match ui.contacts.view {
                    ContactsView::Editor => {
                        ui.contacts.draft_backspace();
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 224, w: HANOIP_WIDTH, h: 836 });
                        return;
                    }
                    ContactsView::List => {
                        ui.contacts.search_backspace();
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 212, w: HANOIP_WIDTH, h: 1496 });
                        return;
                    }
                    _ => {}
                }
            } else if ui.screen == ShellScreen::ClockApp
                && ui.clock_app.tab == ClockTab::Alarm
                && ui.alarms.view == crate::ui::alarm::AlarmView::Editor
                && ui.alarms.draft_editing_label
            {
                ui.alarms.pop_draft_label_char();
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_backspace();
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
                return;
            } else if ui.screen == ShellScreen::MessagesApp
                && matches!(
                    ui.messages.view,
                    crate::ui::messages::MessagesView::Compose
                        | crate::ui::messages::MessagesView::ThreadDetail
                )
            {
                ui.messages.pop_char();
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Companion && ui.companion.keyboard_open {
                ui.companion.pop_char();
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::StoreApp && ui.store_search_open {
                if ui.store_search_len > 0 {
                    ui.store_search_len -= 1;
                    ui.store_search_query[ui.store_search_len] = 0;
                }
                ui.full_dirty = true;
                return;
            }
            ui.full_dirty = true;
        }
        UiAction::TextKeyClear => {
            if ui.screen == ShellScreen::ContactsApp {
                match ui.contacts.view {
                    ContactsView::Editor => {
                        ui.contacts.draft_clear_field();
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 224, w: HANOIP_WIDTH, h: 836 });
                        return;
                    }
                    ContactsView::List => {
                        ui.contacts.search_clear();
                        ui.mark_region_dirty(DirtyRect { x: 0, y: 212, w: HANOIP_WIDTH, h: 1496 });
                        return;
                    }
                    _ => {}
                }
            } else if ui.screen == ShellScreen::ClockApp
                && ui.clock_app.tab == ClockTab::Alarm
                && ui.alarms.view == crate::ui::alarm::AlarmView::Editor
                && ui.alarms.draft_editing_label
            {
                ui.alarms.set_draft_label("");
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_clear_field();
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
                return;
            } else if ui.screen == ShellScreen::MessagesApp
                && matches!(
                    ui.messages.view,
                    crate::ui::messages::MessagesView::Compose
                        | crate::ui::messages::MessagesView::ThreadDetail
                )
            {
                ui.messages.clear_field();
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::Companion && ui.companion.keyboard_open {
                ui.companion.clear_query();
                ui.full_dirty = true;
                return;
            } else if ui.screen == ShellScreen::StoreApp && ui.store_search_open {
                ui.store_search_query = [0u8; 24];
                ui.store_search_len = 0;
                ui.full_dirty = true;
                return;
            }
            ui.full_dirty = true;
        }
        UiAction::TextKeyToggleSymbols => {
            ui.kbd_symbols = !ui.kbd_symbols;
            ui.full_dirty = true;
        }
        UiAction::TextKeyDone => {
            if ui.screen == ShellScreen::ContactsApp {
                if matches!(ui.contacts.view, ContactsView::Editor) {
                    if let Err(e) = ui.contacts.commit_draft() {
                        ui.contacts.last_error = Some(e.label());
                        ui.status_banner = e.label();
                    } else {
                        ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                        ui.status_banner = "Contact saved";
                    }
                } else {
                    ui.contacts.search_active = false;
                }
            } else if ui.screen == ShellScreen::ClockApp
                && ui.clock_app.tab == ClockTab::Alarm
                && ui.alarms.view == crate::ui::alarm::AlarmView::Editor
                && ui.alarms.draft_editing_label
            {
                ui.alarms.draft_editing_label = false;
                ui.status_banner = "Alarm label updated";
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                match ui.wifi.commit_draft() {
                    Ok(_) => {
                        ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                        ui.status_banner = "Saved Wi-Fi network to IndFS";
                    }
                    Err(e) => ui.status_banner = e.label(),
                }
            } else if ui.screen == ShellScreen::Companion && ui.companion.keyboard_open {
                ui.companion.keyboard_open = false;
                execute_companion_query(ui);
                return;
            } else if ui.screen == ShellScreen::StoreApp && ui.store_search_open {
                ui.store_search_open = false;
                ui.status_banner = "Search applied";
            } else if ui.screen == ShellScreen::MessagesApp {
                if ui.messages.draft_recip_str().trim().is_empty()
                    || ui.messages.draft_body_str().trim().is_empty()
                {
                    ui.messages.last_error = Some("Recipient and SMS message body required");
                    ui.status_banner = "Recipient and SMS message body required";
                } else {
                    ui.pending_msg_send = true;
                    ui.status_banner = "Preparing message...";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsToggleSearch => {
            ui.contacts.search_active = !ui.contacts.search_active;
            ui.status_banner = if ui.contacts.search_active {
                "Search contacts"
            } else {
                "Contacts"
            };
            ui.full_dirty = true;
        }
        UiAction::ContactsSearchClear => {
            ui.contacts.search_clear();
            ui.status_banner = "Search cleared";
            ui.full_dirty = true;
        }
        UiAction::ContactsSetGroup(grp) => {
            ui.contacts.filter_group = grp;
            ui.contacts.list_page = 0;
            ui.status_banner = grp.label();
            ui.full_dirty = true;
        }
        UiAction::ContactsToggleFavFilter => {
            ui.contacts.favorites_only = !ui.contacts.favorites_only;
            ui.contacts.list_page = 0;
            ui.status_banner = if ui.contacts.favorites_only {
                "Favorites only"
            } else {
                "All contacts"
            };
            ui.full_dirty = true;
        }
        UiAction::ContactsStepPage(delta) => {
            if delta < 0 && ui.contacts.list_page > 0 {
                ui.contacts.list_page -= 1;
            } else if delta > 0 {
                ui.contacts.list_page += 1;
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsNew => {
            ui.contacts.begin_new_draft();
            ui.kbd_symbols = false;
            ui.status_banner = "New contact";
            ui.full_dirty = true;
        }
        UiAction::ContactsOpenDetail(id) => {
            ui.contacts.view = ContactsView::Detail(id);
            ui.contacts.last_error = None;
            ui.status_banner = "Contact details";
            ui.full_dirty = true;
        }
        UiAction::ContactsEdit(id) => {
            if ui.contacts.begin_edit_draft(id).is_ok() {
                ui.kbd_symbols = false;
                ui.status_banner = "Edit contact";
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsDelete(id) => {
            if ui.contacts.delete_contact(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                ui.status_banner = "Contact shredded & deleted";
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsToggleFavorite(id) => {
            if let Ok(fav) = ui.contacts.toggle_favorite(id) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                ui.status_banner = if fav { "Starred contact" } else { "Unstarred contact" };
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsSetField(f) => {
            ui.contacts.active_field = f;
            ui.kbd_symbols = matches!(f, ContactField::Phone);
            ui.status_banner = f.label();
            ui.full_dirty = true;
        }
        UiAction::ContactsCycleDraftGroup => {
            ui.contacts.draft_group = ui.contacts.draft_group.next();
            ui.status_banner = ui.contacts.draft_group.label();
            ui.full_dirty = true;
        }
        UiAction::ContactsToggleDraftFav => {
            ui.contacts.draft_favorite = !ui.contacts.draft_favorite;
            ui.full_dirty = true;
        }
        UiAction::ContactsSaveDraft => {
            match ui.contacts.commit_draft() {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                    ui.status_banner = "Contact saved";
                }
                Err(e) => {
                    ui.contacts.last_error = Some(e.label());
                    ui.status_banner = e.label();
                }
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsCancelEdit | UiAction::ContactsCloseSubView => {
            ui.contacts.view = match ui.contacts.view {
                ContactsView::Editor => ui.contacts.return_view,
                _ => ContactsView::List,
            };
            ui.contacts.last_error = None;
            ui.status_banner = "Contacts";
            ui.full_dirty = true;
        }
        UiAction::ContactsOpenVcf => {
            let mut tmp = [0u8; 2048];
            let _ = ui.contacts.export_all_vcf(&mut tmp);
            ui.contacts.view = ContactsView::VcfSheet;
            ui.status_banner = "vCard (.vcf) utility";
            ui.full_dirty = true;
        }
        UiAction::ContactsExportSingleVcf(id) => {
            let mut tmp = [0u8; 512];
            match ui.contacts.export_contact_vcf(id, &mut tmp) {
                Ok(_) => {
                    ui.contacts.view = ContactsView::VcfSheet;
                    ui.status_banner = "Exported contact .vcf";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsExportAllVcf => {
            let mut tmp = [0u8; 2048];
            let n = ui.contacts.export_all_vcf(&mut tmp);
            ui.status_banner = if n == 0 {
                "No contacts to export"
            } else {
                "Exported all contacts to .vcf"
            };
            ui.full_dirty = true;
        }
        UiAction::ContactsImportSampleVcf => {
            const SAMPLE_VCF: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Emergency Desk\r\nTEL;TYPE=CELL:112\r\nEMAIL;TYPE=WORK:help@indos.local\r\nCATEGORIES:Emergency\r\nNOTE:24x7 dispatch\r\nEND:VCARD\r\n";
            match ui.contacts.import_vcf(SAMPLE_VCF) {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                    ui.status_banner = "Imported vCard contact";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::ContactsRoundtripVcf => {
            let mut tmp = [0u8; 2048];
            let n = ui.contacts.export_all_vcf(&mut tmp);
            if n == 0 {
                ui.status_banner = "Add a contact before .vcf roundtrip";
            } else if let Ok(s) = core::str::from_utf8(&tmp[..n]) {
                let mut verify_buf = [0u8; 2048];
                verify_buf[..n].copy_from_slice(s.as_bytes());
                let s_ref = core::str::from_utf8(&verify_buf[..n]).unwrap_or("");
                match ui.contacts.import_vcf(s_ref) {
                    Ok(_) => {
                        ui.persist_dirty_flags |= PERSIST_DIRTY_CONTACTS;
                        ui.status_banner = "vCard 3.0 export/import verified";
                    }
                    Err(e) => ui.status_banner = e.label(),
                }
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneSetTab(tab) => {
            ui.phone.tab = tab;
            ui.phone.last_error = None;
            ui.status_banner = if tab == crate::ui::phone::PhoneTab::Keypad {
                "Phone Keypad"
            } else {
                "Recent Call Log"
            };
            ui.full_dirty = true;
        }
        UiAction::PhoneDialDigit(ch) => {
            ui.phone.push_dial_char(ch);
            ui.status_banner = "Dialing";
            ui.full_dirty = true;
        }
        UiAction::PhoneDialBackspace => {
            ui.phone.pop_dial_char();
            ui.full_dirty = true;
        }
        UiAction::PhoneDialClear => {
            ui.phone.dial_buf.fill(0);
            ui.phone.dial_len = 0;
            ui.phone.last_error = None;
            ui.full_dirty = true;
        }
        UiAction::PhoneToggleMute => {
            if ui.phone.in_call {
                ui.phone.call_muted = !ui.phone.call_muted;
                ui.status_banner = if ui.phone.call_muted { "Microphone muted" } else { "Microphone active" };
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneToggleSpeaker => {
            if ui.phone.in_call {
                ui.phone.speaker_on = !ui.phone.speaker_on;
                ui.status_banner = if ui.phone.speaker_on { "Speakerphone enabled" } else { "Earpiece audio route" };
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneClearLog => {
            ui.phone.clear_log();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CALLS;
            ui.status_banner = "Call log cleared in IndFS";
            ui.full_dirty = true;
        }
        UiAction::MsgOpenCompose => {
            ui.messages.begin_compose(None);
            ui.status_banner = "Compose 3GPP SMS";
            ui.full_dirty = true;
        }
        UiAction::MsgOpenThread(msg_idx) => {
            if let Some(m) = ui.messages.messages.get(msg_idx).copied() {
                if m.active {
                    ui.messages.open_thread(m.addr_str());
                    ui.persist_dirty_flags |= PERSIST_DIRTY_MSGS;
                    ui.status_banner = "Opened SMS conversation";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::MsgBackToThreads => {
            ui.messages.view = crate::ui::messages::MessagesView::Threads;
            ui.status_banner = "Messages";
            ui.full_dirty = true;
        }
        UiAction::MsgSetField(f) => {
            ui.messages.active_field = f;
            ui.full_dirty = true;
        }
        UiAction::MsgSendDraft => {
            if ui.messages.draft_recip_str().trim().is_empty()
                || ui.messages.draft_body_str().trim().is_empty()
            {
                ui.messages.last_error = Some("Recipient and message text required");
                ui.status_banner = "Recipient and message text required";
            } else {
                ui.pending_msg_send = true;
                ui.status_banner = "Preparing message...";
            }
            ui.full_dirty = true;
        }
        UiAction::MsgSimulateIncomingSample => {
            ui.messages.record_message(
                "+919800112233",
                "Ind OS 3GPP SMS verification ping",
                crate::ui::messages::MsgDeliveryState::Received,
                false,
                42,
                ui.clock_sec as i64,
            );
            let _ = ui.notifications.post(
                CAP_NOTIFY_POST,
                "indos.messages",
                "Messages",
                NotifPriority::High,
                ui.clock_sec,
                "New SMS (+919800112233)",
                "Ind OS 3GPP SMS verification ping",
                None,
            );
            ui.persist_dirty_flags |= PERSIST_DIRTY_MSGS;
            ui.status_banner = "Received sample SMS & posted notification";
            ui.full_dirty = true;
        }
        UiAction::MsgDeleteThread => {
            let mut abuf = [0u8; crate::ui::messages::MSG_ADDR_CAP];
            let alen = (ui.messages.selected_addr_len as usize).min(abuf.len());
            abuf[..alen].copy_from_slice(&ui.messages.selected_addr[..alen]);
            let addr = core::str::from_utf8(&abuf[..alen]).unwrap_or("");
            ui.messages.delete_thread(addr);
            ui.persist_dirty_flags |= PERSIST_DIRTY_MSGS;
            ui.status_banner = "SMS thread deleted";
            ui.full_dirty = true;
        }
        UiAction::PhoneSelectContactIdx(idx) => {
            if let Some(c) = ui.contacts.entries.get(idx).filter(|c| c.active) {
                let mut nbuf = [0u8; 20];
                let nb = c.phone_str().as_bytes();
                let nlen = nb.len().min(nbuf.len());
                nbuf[..nlen].copy_from_slice(&nb[..nlen]);
                let num_s = core::str::from_utf8(&nbuf[..nlen]).unwrap_or("");
                ui.phone.set_dial_number(num_s);
                ui.phone.tab = crate::ui::phone::PhoneTab::Keypad;
                ui.pending_phone_dial = true;
                ui.phone.last_error = None;
                ui.status_banner = "Dialing contact...";
            } else {
                ui.status_banner = "Contact not found";
            }
            ui.full_dirty = true;
        }
        _ => {}
    }
}

//! Exhaustive `UiAction` dispatcher, power/lock/modal guards, and persisted state mutations.

use super::state::IndosShellState;
use super::types::*;
use crate::ui::a11y::next_zoom_preset;
use crate::ui::app_runtime::{APP_ALL_CAPS, CAP_APP_NOTES_WRITE};
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{CalEditorField, CalView, CalendarEvent, CivilDate};
use crate::ui::clock::ClockTab;
use crate::ui::contacts::{ContactField, ContactsView};
use crate::ui::connectivity::{format_mac_colon, WifiEditorField, WifiView};
use crate::ui::notifications::{AisSafetyMode, ShadeViewTab, CAP_QUICK_SETTINGS_WRITE};
use crate::ui::settings_store::{
    AudioOutputRoute, ConsentScope, SettingsCategory, SoundMode, StoreError, STORE_ALL_CAPS,
};
use crate::ui::tokens::{CONTENT_W, HANOIP_WIDTH, SCREEN_MARGIN_X};

fn store_err_banner(err: StoreError) -> &'static str {
    match err {
        StoreError::IntegrityCorrupted => "Settings store integrity corrupted",
        StoreError::HardwareDriverPending => "Hardware driver pending",
        StoreError::MissingReadCapability
        | StoreError::MissingWriteCapability
        | StoreError::MissingAdminCapability
        | StoreError::MissingConsentCapability => "Settings permission denied",
    }
}

fn runtime_err_banner(err: crate::ui::app_runtime::AppRuntimeError) -> &'static str {
    match err {
        crate::ui::app_runtime::AppRuntimeError::CorruptData => "Note CRC32C data corrupted",
        crate::ui::app_runtime::AppRuntimeError::MissingCapability => "App permission denied",
        crate::ui::app_runtime::AppRuntimeError::InvalidStateTransition => {
            "Action unavailable in current state"
        }
        crate::ui::app_runtime::AppRuntimeError::NetworkPrivilegeDenied => "Network access denied",
    }
}

#[inline]
fn power_handoff_already_pending(ui: &IndosShellState) -> bool {
    ui.power_handoff_requested.is_some() || ui.pending_power_action.is_some()
}

fn request_power_confirmation(ui: &mut IndosShellState, kind: ConfirmModalKind) {
    if power_handoff_already_pending(ui) {
        ui.status_banner = "Power handoff already requested (waiting for PSCI)";
        ui.full_dirty = true;
        return;
    }
    ui.open_confirm_modal(kind);
}

fn apply_settings_persist_result(
    ui: &mut IndosShellState,
    res: Result<(), StoreError>,
    ok_banner: &'static str,
) {
    match res {
        Ok(()) => {
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = ok_banner;
        }
        Err(e) => ui.status_banner = store_err_banner(e),
    }
    ui.full_dirty = true;
}

fn perform_settings_reset(ui: &mut IndosShellState) {
    ui.sync_security_baseline();
    let preserve_ais_kill = ui.notifications.ais_mode == AisSafetyMode::Killed
        || !ui.settings.is_consent_granted(ConsentScope::AisAdvisory);
    let mut candidate = ui.settings;
    match candidate.restore_defaults_preserving_ais_kill(
        STORE_ALL_CAPS,
        preserve_ais_kill,
        ui.clock_sec,
    ) {
        Ok(_) => {
            let sec = (ui.security_hooks.sync_settings_reset)(preserve_ais_kill, ui.clock_sec);
            if sec.broker_active && !sec.applied {
                ui.status_banner = if sec.status_message.is_empty() {
                    "Reset rejected (audit/broker full)"
                } else {
                    sec.status_message
                };
                ui.full_dirty = true;
                return;
            }
            if sec.broker_active {
                if let Err(e) = candidate.set_consent(
                    STORE_ALL_CAPS,
                    ConsentScope::AisAdvisory,
                    sec.effective_ais_advisory,
                    ui.clock_sec,
                ) {
                    ui.notifications.ais_mode = AisSafetyMode::Killed;
                    ui.status_banner = store_err_banner(e);
                    ui.full_dirty = true;
                    return;
                }
                ui.notifications.ais_mode = sec.effective_ais_mode;
            } else {
                ui.notifications.ais_mode = if preserve_ais_kill {
                    AisSafetyMode::Killed
                } else {
                    AisSafetyMode::Active
                };
            }
            ui.settings = candidate;
            if sec.audit_seq.is_some() {
                ui.last_audit_seq = sec.audit_seq;
            }
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = if ui.notifications.ais_mode == AisSafetyMode::Killed {
                "Defaults restored (AIS Kill Switch kept)"
            } else {
                "Settings restored to defaults"
            };
        }
        Err(e) => {
            ui.status_banner = store_err_banner(e);
        }
    }
    ui.full_dirty = true;
}

fn apply_ais_mode_change(
    ui: &mut IndosShellState,
    target_mode: AisSafetyMode,
    is_kill_switch: bool,
    fail_default: &'static str,
    active_msg: &'static str,
    restricted_msg: &'static str,
    killed_msg: &'static str,
    why_title: &'static str,
    why_detail: &'static str,
) {
    ui.sync_security_baseline();
    // Fail-closed if local settings store is corrupted when trying to enable AIS
    if !ui.settings.verify_integrity() && target_mode != AisSafetyMode::Killed {
        ui.notifications.ais_mode = AisSafetyMode::Killed;
        ui.status_banner = "Settings corrupted: AIS locked down";
        ui.full_dirty = true;
        return;
    }
    let sec = (ui.security_hooks.sync_ais_mode)(target_mode, is_kill_switch, ui.clock_sec);
    if sec.broker_active && !sec.applied {
        ui.status_banner = if sec.status_message.is_empty() {
            fail_default
        } else {
            sec.status_message
        };
        ui.full_dirty = true;
        return;
    }
    let commit_mode = if sec.broker_active {
        sec.effective_ais_mode
    } else {
        target_mode
    };
    let mut cand_settings = ui.settings;
    let consent_res = cand_settings.set_consent(
        STORE_ALL_CAPS,
        ConsentScope::AisAdvisory,
        commit_mode != AisSafetyMode::Killed,
        ui.clock_sec,
    );
    match consent_res {
        Ok(_) => {
            if ui
                .notifications
                .set_ais_mode_with_audit(
                    commit_mode,
                    is_kill_switch,
                    ui.clock_sec,
                    CAP_QUICK_SETTINGS_WRITE,
                    sec.audit_seq,
                )
                .is_err()
            {
                ui.notifications.ais_mode = AisSafetyMode::Killed;
                ui.status_banner = "AIS safety sync error: locked down";
                ui.full_dirty = true;
                return;
            }
            ui.settings = cand_settings;
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
        }
        Err(_) if commit_mode == AisSafetyMode::Killed => {
            // Emergency lockdown must remain fail-closed even if settings integrity is compromised.
            let _ = ui.notifications.set_ais_mode_with_audit(
                AisSafetyMode::Killed,
                is_kill_switch,
                ui.clock_sec,
                CAP_QUICK_SETTINGS_WRITE,
                sec.audit_seq,
            );
            ui.notifications.ais_mode = AisSafetyMode::Killed;
            ui.status_banner = "AIS locked down (settings integrity degraded)";
            ui.full_dirty = true;
            return;
        }
        Err(_) => {
            ui.notifications.ais_mode = AisSafetyMode::Killed;
            ui.status_banner = "AIS safety sync error: locked down";
            ui.full_dirty = true;
            return;
        }
    }
    if sec.audit_seq.is_some() {
        ui.last_audit_seq = sec.audit_seq;
    }
    ui.status_banner = match ui.notifications.ais_mode {
        AisSafetyMode::Active => active_msg,
        AisSafetyMode::Restricted => restricted_msg,
        AisSafetyMode::Killed => killed_msg,
    };
    ui.runtime.record_why(
        ui.clock_sec,
        crate::ui::app_runtime::WhyCategory::Security,
        why_title,
        ui.status_banner,
        why_detail,
    );
    ui.full_dirty = true;
}

fn apply_confirm_modal_accept(ui: &mut IndosShellState, modal: ConfirmModalKind) {
    ui.active_modal = None;
    ui.focus_idx = 0;
    ui.captured_target_idx = None;
    match modal {
        ConfirmModalKind::RestartDevice | ConfirmModalKind::ShutdownDevice => {
            if power_handoff_already_pending(ui) {
                ui.status_banner = "Power handoff already requested (waiting for PSCI)";
                ui.full_dirty = true;
                return;
            }
            let is_reboot = modal == ConfirmModalKind::RestartDevice;
            ui.power_handoff_requested = Some(is_reboot);
            ui.pending_power_action = Some(is_reboot);
            ui.power_handoff_count = ui.power_handoff_count.saturating_add(1);
            ui.screen = ShellScreen::PowerOptions;
            ui.status_banner = if is_reboot {
                "PSCI restart requested (firmware handoff pending)"
            } else {
                "PSCI power-off requested (HW shutdown not confirmed)"
            };
            ui.full_dirty = true;
        }
        ConfirmModalKind::AisLockdown => {
            apply_ais_mode_change(
                ui,
                AisSafetyMode::Killed,
                true,
                "AIS kill toggle failed (audit/broker full)",
                "AIS restored to Active",
                "AIS policy: Restricted",
                "AIS kill switch active",
                "AIS Kill Switch",
                "Confirmed from Lock Screen",
            );
        }
        ConfirmModalKind::ResetSettings => {
            perform_settings_reset(ui);
        }
    }
}

fn dispatch_modal_action(ui: &mut IndosShellState, modal: ConfirmModalKind, action: UiAction) {
    match action {
        UiAction::DismissConfirmModal | UiAction::NavBack => {
            ui.dismiss_confirm_modal();
            ui.status_banner = "Action cancelled";
        }
        UiAction::ConfirmModalAccept => apply_confirm_modal_accept(ui, modal),
        // Intentionally blocked while modal overlay is active: zero background pass-through.
        UiAction::OpenScreen(_)
        | UiAction::OpenApp(_)
        | UiAction::NavHome
        | UiAction::ToggleLauncher
        | UiAction::CycleTheme
        | UiAction::SelectTheme(_)
        | UiAction::CycleTextScale
        | UiAction::CycleLocale
        | UiAction::ToggleReticle
        | UiAction::ToggleReducedMotion
        | UiAction::SetSettingsCategory(_)
        | UiAction::ToggleHighContrast
        | UiAction::CycleMagnifier
        | UiAction::ToggleSwitchAccess
        | UiAction::ToggleConsent(_)
        | UiAction::VerifySettingsIntegrity
        | UiAction::ResetSettingsDefaults
        | UiAction::RestartDevice
        | UiAction::ShutdownDevice
        | UiAction::SetShadeTab(_)
        | UiAction::ToggleDnd
        | UiAction::ToggleNotifGrouping
        | UiAction::CycleAisMode
        | UiAction::ToggleAisKillSwitch
        | UiAction::MarkNotifRead(_)
        | UiAction::DismissNotif(_)
        | UiAction::ClearAllNotifs
        | UiAction::DismissReceipt(_)
        | UiAction::ToggleAppPin(_)
        | UiAction::SuspendApp(_)
        | UiAction::CloseRecentsTask(_)
        | UiAction::ClearUnpinnedTasks
        | UiAction::SimulateAppFault(_)
        | UiAction::NoteInsert(_)
        | UiAction::NoteBackspace
        | UiAction::NoteClear
        | UiAction::NoteSave
        | UiAction::NoteNextDoc
        | UiAction::CycleWhyFilter
        | UiAction::ReprobeTouchIc
        | UiAction::NextDisplayPattern
        | UiAction::PrevDisplayPattern
        | UiAction::ClearTouchPad
        | UiAction::TouchCanvasSample
        | UiAction::CycleTimezone
        | UiAction::ToggleClock24h
        | UiAction::SetClockTab(_)
        | UiAction::AdjustWallTimeSec(_)
        | UiAction::SyncHardwareRtc
        | UiAction::ClockStopwatchToggle
        | UiAction::ClockStopwatchLap
        | UiAction::ClockStopwatchReset
        | UiAction::ClockTimerAdjustSec(_)
        | UiAction::ClockTimerToggle
        | UiAction::ClockTimerReset
        | UiAction::ClockTimerDismiss
        | UiAction::SetCalcTab(_)
        | UiAction::CalcPress(_)
        | UiAction::CalcClearHistory
        | UiAction::SetCalView(_)
        | UiAction::CalStepPeriod(_)
        | UiAction::CalSelectDate(_)
        | UiAction::CalGoToday
        | UiAction::CalNewEvent
        | UiAction::CalOpenDetail(_)
        | UiAction::CalEditEvent(_)
        | UiAction::CalDeleteEvent(_)
        | UiAction::CalSetEditorField(_)
        | UiAction::CalEditorAppend(_)
        | UiAction::CalEditorBackspace
        | UiAction::CalEditorClearField
        | UiAction::CalEditorShiftStartSec(_)
        | UiAction::CalEditorShiftEndSec(_)
        | UiAction::CalEditorCycleReminder
        | UiAction::CalEditorSave
        | UiAction::CalEditorCancel
        | UiAction::LauncherOpenSearch
        | UiAction::LauncherToggleSearch
        | UiAction::LauncherSetCategory(_)
        | UiAction::LauncherSearchChar(_)
        | UiAction::LauncherSearchBackspace
        | UiAction::LauncherSearchClear
        | UiAction::TextKeyChar(_)
        | UiAction::TextKeyBackspace
        | UiAction::TextKeyClear
        | UiAction::TextKeyToggleSymbols
        | UiAction::TextKeyDone
        | UiAction::ContactsToggleSearch
        | UiAction::ContactsSearchClear
        | UiAction::ContactsSetGroup(_)
        | UiAction::ContactsToggleFavFilter
        | UiAction::ContactsStepPage(_)
        | UiAction::ContactsNew
        | UiAction::ContactsOpenDetail(_)
        | UiAction::ContactsEdit(_)
        | UiAction::ContactsDelete(_)
        | UiAction::ContactsToggleFavorite(_)
        | UiAction::ContactsSetField(_)
        | UiAction::ContactsCycleDraftGroup
        | UiAction::ContactsToggleDraftFav
        | UiAction::ContactsSaveDraft
        | UiAction::ContactsCancelEdit
        | UiAction::ContactsCloseSubView
        | UiAction::ContactsOpenVcf
        | UiAction::ContactsExportSingleVcf(_)
        | UiAction::ContactsExportAllVcf
        | UiAction::ContactsImportSampleVcf
        | UiAction::ContactsRoundtripVcf
        | UiAction::SetShadeExpanded(_)
        | UiAction::ToggleSilentMode
        | UiAction::StepVolume(_)
        | UiAction::StepBrightness(_)
        | UiAction::ApplyBrightnessBar
        | UiAction::ToggleDiagUfsPage
        | UiAction::OpenSettingsCategory(_)
        | UiAction::WifiToggleRadio
        | UiAction::WifiScanNow
        | UiAction::WifiOpenAddProfile
        | UiAction::WifiCancelAddProfile
        | UiAction::WifiSetField(_)
        | UiAction::WifiCycleSecurity
        | UiAction::WifiToggleAutoConnect
        | UiAction::WifiSaveProfile
        | UiAction::WifiAttemptConnect(_)
        | UiAction::WifiDisconnect(_)
        | UiAction::WifiSelectScannedAp(_)
        | UiAction::WifiDeleteProfile(_)
        | UiAction::BtToggleRadio
        | UiAction::BtScanNow
        | UiAction::BtToggleDiscoverable
        | UiAction::BtVerifyHciCodec
        | UiAction::BtAttemptConnect(_)
        | UiAction::BtDisconnect(_)
        | UiAction::BtPairScanned(_)
        | UiAction::BtUnpairDevice(_)
        | UiAction::StepStreamVolume(_, _)
        | UiAction::SetSoundMode(_)
        | UiAction::SelectAudioRoute(_)
        | UiAction::ShowUnavailable(_)
        | UiAction::LockDevice
        | UiAction::UnlockDevice
        | UiAction::OpenConfirmModal(_) => {
            ui.status_banner = "Dismiss or confirm dialog first";
            ui.full_dirty = true;
        }
    }
}

const fn is_action_allowed_while_locked(action: UiAction) -> bool {
    match action {
        UiAction::UnlockDevice
        | UiAction::LockDevice
        | UiAction::NavBack
        | UiAction::OpenScreen(ShellScreen::LockScreen | ShellScreen::PowerOptions)
        | UiAction::RestartDevice
        | UiAction::ShutdownDevice
        | UiAction::OpenConfirmModal(
            ConfirmModalKind::RestartDevice
                | ConfirmModalKind::ShutdownDevice
                | ConfirmModalKind::AisLockdown,
        )
        | UiAction::ShowUnavailable(_) => true,
        // All unlocked shell, app, privacy, and settings actions remain gated while locked.
        UiAction::OpenScreen(_)
        | UiAction::OpenApp(_)
        | UiAction::NavHome
        | UiAction::ToggleLauncher
        | UiAction::CycleTheme
        | UiAction::SelectTheme(_)
        | UiAction::CycleTextScale
        | UiAction::CycleLocale
        | UiAction::ToggleReticle
        | UiAction::ToggleReducedMotion
        | UiAction::SetSettingsCategory(_)
        | UiAction::ToggleHighContrast
        | UiAction::CycleMagnifier
        | UiAction::ToggleSwitchAccess
        | UiAction::ToggleConsent(_)
        | UiAction::VerifySettingsIntegrity
        | UiAction::ResetSettingsDefaults
        | UiAction::OpenConfirmModal(ConfirmModalKind::ResetSettings)
        | UiAction::ConfirmModalAccept
        | UiAction::DismissConfirmModal
        | UiAction::SetShadeTab(_)
        | UiAction::ToggleDnd
        | UiAction::ToggleNotifGrouping
        | UiAction::CycleAisMode
        | UiAction::ToggleAisKillSwitch
        | UiAction::MarkNotifRead(_)
        | UiAction::DismissNotif(_)
        | UiAction::ClearAllNotifs
        | UiAction::DismissReceipt(_)
        | UiAction::ToggleAppPin(_)
        | UiAction::SuspendApp(_)
        | UiAction::CloseRecentsTask(_)
        | UiAction::ClearUnpinnedTasks
        | UiAction::SimulateAppFault(_)
        | UiAction::NoteInsert(_)
        | UiAction::NoteBackspace
        | UiAction::NoteClear
        | UiAction::NoteSave
        | UiAction::NoteNextDoc
        | UiAction::CycleWhyFilter
        | UiAction::ReprobeTouchIc
        | UiAction::NextDisplayPattern
        | UiAction::PrevDisplayPattern
        | UiAction::ClearTouchPad
        | UiAction::TouchCanvasSample
        | UiAction::CycleTimezone
        | UiAction::ToggleClock24h
        | UiAction::SetClockTab(_)
        | UiAction::AdjustWallTimeSec(_)
        | UiAction::SyncHardwareRtc
        | UiAction::ClockStopwatchToggle
        | UiAction::ClockStopwatchLap
        | UiAction::ClockStopwatchReset
        | UiAction::ClockTimerAdjustSec(_)
        | UiAction::ClockTimerToggle
        | UiAction::ClockTimerReset
        | UiAction::ClockTimerDismiss
        | UiAction::SetCalcTab(_)
        | UiAction::CalcPress(_)
        | UiAction::CalcClearHistory
        | UiAction::SetCalView(_)
        | UiAction::CalStepPeriod(_)
        | UiAction::CalSelectDate(_)
        | UiAction::CalGoToday
        | UiAction::CalNewEvent
        | UiAction::CalOpenDetail(_)
        | UiAction::CalEditEvent(_)
        | UiAction::CalDeleteEvent(_)
        | UiAction::CalSetEditorField(_)
        | UiAction::CalEditorAppend(_)
        | UiAction::CalEditorBackspace
        | UiAction::CalEditorClearField
        | UiAction::CalEditorShiftStartSec(_)
        | UiAction::CalEditorShiftEndSec(_)
        | UiAction::CalEditorCycleReminder
        | UiAction::CalEditorSave
        | UiAction::CalEditorCancel
        | UiAction::LauncherOpenSearch
        | UiAction::LauncherToggleSearch
        | UiAction::LauncherSetCategory(_)
        | UiAction::LauncherSearchChar(_)
        | UiAction::LauncherSearchBackspace
        | UiAction::LauncherSearchClear
        | UiAction::TextKeyChar(_)
        | UiAction::TextKeyBackspace
        | UiAction::TextKeyClear
        | UiAction::TextKeyToggleSymbols
        | UiAction::TextKeyDone
        | UiAction::ContactsToggleSearch
        | UiAction::ContactsSearchClear
        | UiAction::ContactsSetGroup(_)
        | UiAction::ContactsToggleFavFilter
        | UiAction::ContactsStepPage(_)
        | UiAction::ContactsNew
        | UiAction::ContactsOpenDetail(_)
        | UiAction::ContactsEdit(_)
        | UiAction::ContactsDelete(_)
        | UiAction::ContactsToggleFavorite(_)
        | UiAction::ContactsSetField(_)
        | UiAction::ContactsCycleDraftGroup
        | UiAction::ContactsToggleDraftFav
        | UiAction::ContactsSaveDraft
        | UiAction::ContactsCancelEdit
        | UiAction::ContactsCloseSubView
        | UiAction::ContactsOpenVcf
        | UiAction::ContactsExportSingleVcf(_)
        | UiAction::ContactsExportAllVcf
        | UiAction::ContactsImportSampleVcf
        | UiAction::ContactsRoundtripVcf
        | UiAction::SetShadeExpanded(_)
        | UiAction::ToggleSilentMode
        | UiAction::StepVolume(_)
        | UiAction::StepBrightness(_)
        | UiAction::ApplyBrightnessBar
        | UiAction::ToggleDiagUfsPage
        | UiAction::OpenSettingsCategory(_)
        | UiAction::WifiToggleRadio
        | UiAction::WifiScanNow
        | UiAction::WifiOpenAddProfile
        | UiAction::WifiCancelAddProfile
        | UiAction::WifiSetField(_)
        | UiAction::WifiCycleSecurity
        | UiAction::WifiToggleAutoConnect
        | UiAction::WifiSaveProfile
        | UiAction::WifiAttemptConnect(_)
        | UiAction::WifiDisconnect(_)
        | UiAction::WifiSelectScannedAp(_)
        | UiAction::WifiDeleteProfile(_)
        | UiAction::BtToggleRadio
        | UiAction::BtScanNow
        | UiAction::BtToggleDiscoverable
        | UiAction::BtVerifyHciCodec
        | UiAction::BtAttemptConnect(_)
        | UiAction::BtDisconnect(_)
        | UiAction::BtPairScanned(_)
        | UiAction::BtUnpairDevice(_)
        | UiAction::StepStreamVolume(_, _)
        | UiAction::SetSoundMode(_)
        | UiAction::SelectAudioRoute(_) => false,
    }
}

pub fn execute_ui_action(
    ui: &mut IndosShellState,
    action: UiAction,
    is_real_finger: bool,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    ui.action_ticks = ui.action_ticks.saturating_add(1);
    if let Some(modal) = ui.active_modal {
        dispatch_modal_action(ui, modal, action);
        return;
    }
    if ui.locked && !is_action_allowed_while_locked(action) {
        ui.status_banner = "Locked - unlock Ind OS first";
        ui.full_dirty = true;
        return;
    }
    match action {
        UiAction::OpenScreen(next) => {
            if next == ShellScreen::HardwareDiagnostics
                && !ui.is_scope_enforced(ConsentScope::DevDiagnostics)
            {
                ui.status_banner = "Diagnostics blocked (consent revoked)";
                ui.runtime.record_why(
                    ui.clock_sec,
                    crate::ui::app_runtime::WhyCategory::Security,
                    "Privacy Gate",
                    "Blocked Diagnostics View",
                    "DevDiagnostics consent revoked",
                );
                ui.full_dirty = true;
            } else if next == ShellScreen::LockScreen {
                ui.lock_device();
                ui.status_banner = next.title(ui.locale());
            } else if next == ui.screen {
                ui.status_banner = next.short_code();
                ui.mark_region_dirty(DirtyRect::STATUS_BAR);
            } else {
                ui.navigate_to(next);
                ui.status_banner = next.title(ui.locale());
            }
        }
        UiAction::NavBack => ui.navigate_back(),
        UiAction::NavHome => ui.navigate_home(),
        UiAction::ToggleLauncher => {
            if ui.screen == ShellScreen::AppLauncher {
                ui.navigate_home();
            } else {
                ui.navigate_to(ShellScreen::AppLauncher);
                ui.status_banner = "All applications";
            }
        }
        UiAction::CycleTheme => {
            let next_t = ui.theme().next();
            let res = ui.settings.set_theme(STORE_ALL_CAPS, next_t);
            let lbl = next_t.label();
            apply_settings_persist_result(ui, res, lbl);
        }
        UiAction::SelectTheme(t) => {
            let res = ui.settings.set_theme(STORE_ALL_CAPS, t);
            let lbl = t.label();
            apply_settings_persist_result(ui, res, lbl);
        }
        UiAction::CycleTextScale => {
            let next_s = ui.text_scale().toggle();
            let res = ui.settings.set_text_scale(STORE_ALL_CAPS, next_s);
            let lbl = next_s.label();
            apply_settings_persist_result(ui, res, lbl);
        }
        UiAction::CycleLocale => {
            let next_l = ui.locale().next();
            let res = ui.settings.set_locale(STORE_ALL_CAPS, next_l);
            let lbl = next_l.name();
            apply_settings_persist_result(ui, res, lbl);
        }
        UiAction::CycleTimezone => {
            let next_tz = ui.settings.timezone().next();
            let res = ui.settings.set_timezone(STORE_ALL_CAPS, next_tz);
            apply_settings_persist_result(ui, res, next_tz.label());
        }
        UiAction::ToggleClock24h => {
            let next_24h = !ui.settings.clock_24h();
            let res = ui.settings.set_clock_24h(STORE_ALL_CAPS, next_24h);
            apply_settings_persist_result(
                ui,
                res,
                if next_24h { "24-hour clock" } else { "12-hour clock" },
            );
        }
        UiAction::SetClockTab(tab) => {
            ui.clock_app.tab = tab;
            ui.status_banner = match tab {
                ClockTab::Clock => "World & System Clock",
                ClockTab::Stopwatch => "Monotonic Stopwatch",
                ClockTab::Timer => "Countdown Timer",
            };
            ui.full_dirty = true;
        }
        UiAction::AdjustWallTimeSec(delta) => {
            let cur_utc = if let Some((base_utc, base_mono_ms)) = ui.manual_epoch_override {
                base_utc.saturating_add((ui.last_mono_ms.saturating_sub(base_mono_ms) / 1000) as i64)
            } else if ui.last_hw_valid {
                ui.last_hw_epoch_sec
            } else {
                // Honest explicit user manual entry anchor (`2026-11-29 06:30:00 UTC` = `12:00:00 IST`)
                1_795_933_800
            };
            ui.manual_epoch_override = Some((cur_utc.saturating_add(delta), ui.last_mono_ms));
            ui.persist_dirty_flags |= PERSIST_DIRTY_CLOCK;
            ui.status_banner = "Manual wall clock adjusted";
            ui.full_dirty = true;
        }
        UiAction::SyncHardwareRtc => {
            ui.manual_epoch_override = None;
            ui.persist_dirty_flags |= PERSIST_DIRTY_CLOCK;
            ui.status_banner = if ui.last_hw_valid {
                "Synced to hardware RTC"
            } else {
                "Hardware RTC unavailable"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchToggle => {
            ui.clock_app.stopwatch.start_or_pause(ui.last_mono_ms);
            ui.status_banner = if ui.clock_app.stopwatch.running {
                "Stopwatch running"
            } else {
                "Stopwatch paused"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchLap => {
            ui.clock_app.stopwatch.record_lap(ui.last_mono_ms);
            ui.status_banner = "Stopwatch lap recorded";
            ui.full_dirty = true;
        }
        UiAction::ClockStopwatchReset => {
            ui.clock_app.stopwatch.reset();
            ui.status_banner = "Stopwatch reset";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerAdjustSec(delta) => {
            ui.clock_app.timer.adjust_sec(delta);
            ui.status_banner = "Timer preset updated";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerToggle => {
            ui.clock_app.timer.start_or_pause(ui.last_mono_ms);
            ui.status_banner = if ui.clock_app.timer.running {
                "Timer running"
            } else {
                "Timer paused"
            };
            ui.full_dirty = true;
        }
        UiAction::ClockTimerReset => {
            ui.clock_app.timer.reset();
            ui.status_banner = "Timer reset";
            ui.full_dirty = true;
        }
        UiAction::ClockTimerDismiss => {
            ui.clock_app.timer.dismiss();
            ui.status_banner = "Timer alert dismissed";
            ui.full_dirty = true;
        }
        UiAction::SetCalcTab(tab) => {
            ui.calculator.tab = tab;
            ui.status_banner = match tab {
                CalcTab::Standard => "Standard Calculator",
                CalcTab::Scientific => "Scientific Mode",
                CalcTab::History => "Calculation History",
            };
            ui.full_dirty = true;
        }
        UiAction::CalcPress(key) => {
            ui.calculator.press(key);
            ui.status_banner = if let Some(err) = ui.calculator.error {
                err.label()
            } else if matches!(key, CalcKey::ToggleAngleMode) {
                if ui.calculator.deg_mode { "Angle mode: DEG" } else { "Angle mode: RAD" }
            } else if matches!(key, CalcKey::Equals) {
                "Calculated"
            } else if matches!(key, CalcKey::ClearAll) {
                "Cleared"
            } else if matches!(key, CalcKey::RecallHistory(_)) {
                "Recalled from history"
            } else {
                "Calculator"
            };
            if ui.screen == ShellScreen::CalculatorApp
                && matches!(ui.calculator.tab, CalcTab::Standard | CalcTab::Scientific)
                && !matches!(key, CalcKey::ToggleAngleMode | CalcKey::RecallHistory(_))
            {
                ui.mark_region_dirty(DirtyRect {
                    x: SCREEN_MARGIN_X,
                    y: 324,
                    w: CONTENT_W,
                    h: 276,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::CalcClearHistory => {
            ui.calculator.clear_history();
            ui.status_banner = "History cleared";
            ui.full_dirty = true;
        }
        UiAction::SetCalView(v) => {
            if !matches!(v, CalView::Detail(_) | CalView::Editor) {
                ui.calendar.return_view = v;
            }
            ui.calendar.view = v;
            ui.status_banner = match v {
                CalView::Month => "Month view",
                CalView::Week => "Week view",
                CalView::Day => "Day view",
                CalView::Agenda => "Agenda view",
                CalView::Detail(_) => "Event details",
                CalView::Editor => "Edit event",
            };
            ui.full_dirty = true;
        }
        UiAction::CalStepPeriod(delta) => {
            let sel = ui.calendar.selected_date;
            ui.calendar.selected_date = match ui.calendar.view {
                CalView::Month => sel.add_months(delta),
                CalView::Week => sel.add_days(delta * 7),
                _ => sel.add_days(delta),
            };
            ui.status_banner = if delta < 0 { "Previous period" } else { "Next period" };
            ui.full_dirty = true;
        }
        UiAction::CalSelectDate(d) => {
            ui.calendar.selected_date = d;
            ui.status_banner = "Date selected";
            ui.full_dirty = true;
        }
        UiAction::CalGoToday => {
            if ui.today_valid {
                let tz_off = ui.settings.timezone().offset_sec();
                ui.calendar.selected_date = CivilDate::from_utc_epoch(ui.today_utc_sec, tz_off);
                ui.status_banner = "Jumped to today";
            } else {
                ui.status_banner = "Wall clock unset - set Clock to anchor Today";
            }
            ui.full_dirty = true;
        }
        UiAction::CalNewEvent => {
            let tz_off = ui.settings.timezone().offset_sec();
            ui.calendar.open_new_draft(tz_off);
            ui.status_banner = "New calendar event";
            ui.full_dirty = true;
        }
        UiAction::CalOpenDetail(eid) => {
            if !matches!(ui.calendar.view, CalView::Detail(_) | CalView::Editor) {
                ui.calendar.return_view = ui.calendar.view;
            }
            ui.calendar.view = CalView::Detail(eid);
            ui.status_banner = "Event details";
            ui.full_dirty = true;
        }
        UiAction::CalEditEvent(eid) => {
            if ui.calendar.open_edit_draft(eid).is_ok() {
                ui.status_banner = "Editing event";
            } else {
                ui.status_banner = "Event not found";
            }
            ui.full_dirty = true;
        }
        UiAction::CalDeleteEvent(eid) => {
            if ui.calendar.delete_event(eid).is_ok() {
                ui.calendar.view = ui.calendar.return_view;
                ui.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                ui.status_banner = "Event deleted";
            } else {
                ui.status_banner = "Event not found";
            }
            ui.full_dirty = true;
        }
        UiAction::CalSetEditorField(f) => {
            ui.calendar.draft.active_field = f;
            ui.status_banner = match f {
                CalEditorField::Title => "Editing title",
                CalEditorField::Location => "Editing location",
                CalEditorField::Notes => "Editing notes",
            };
            ui.full_dirty = true;
        }
        UiAction::CalEditorAppend(txt) => {
            ui.calendar.draft.append_active_text(txt);
            ui.status_banner = txt;
            ui.full_dirty = true;
        }
        UiAction::CalEditorBackspace => {
            ui.calendar.draft.backspace_active();
            ui.status_banner = "Character removed";
            ui.full_dirty = true;
        }
        UiAction::CalEditorClearField => {
            ui.calendar.draft.clear_active();
            ui.status_banner = "Field cleared";
            ui.full_dirty = true;
        }
        UiAction::CalEditorShiftStartSec(delta) => {
            ui.calendar.draft.error = None;
            ui.calendar.draft.start_utc_sec = ui.calendar.draft.start_utc_sec.saturating_add(delta);
            ui.status_banner = "Start time updated";
            ui.full_dirty = true;
        }
        UiAction::CalEditorShiftEndSec(delta) => {
            ui.calendar.draft.error = None;
            ui.calendar.draft.end_utc_sec = ui.calendar.draft.end_utc_sec.saturating_add(delta);
            ui.status_banner = "End time updated";
            ui.full_dirty = true;
        }
        UiAction::CalEditorCycleReminder => {
            ui.calendar.draft.reminder_mins = CalendarEvent::next_reminder_preset(ui.calendar.draft.reminder_mins);
            ui.status_banner = CalendarEvent::reminder_label(ui.calendar.draft.reminder_mins);
            ui.full_dirty = true;
        }
        UiAction::CalEditorSave => {
            let tz_off = ui.settings.timezone().offset_sec();
            match ui.calendar.save_draft() {
                Ok(_) => {
                    ui.calendar.selected_date = CivilDate::from_utc_epoch(ui.calendar.draft.start_utc_sec, tz_off);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                    ui.status_banner = "Event saved cleanly";
                }
                Err(e) => {
                    ui.status_banner = e.label();
                }
            }
            ui.full_dirty = true;
        }
        UiAction::CalEditorCancel => {
            ui.calendar.view = ui.calendar.return_view;
            ui.status_banner = "Cancelled";
            ui.full_dirty = true;
        }
        UiAction::ToggleReticle => {
            if !ui.is_scope_enforced(ConsentScope::DisplayOverlay) {
                ui.status_banner = "Overlay reticle blocked (consent revoked)";
                ui.full_dirty = true;
            } else {
                let next_r = ui.reticle_mode().toggle();
                let res = ui.settings.set_reticle_mode(STORE_ALL_CAPS, next_r);
                apply_settings_persist_result(ui, res, next_r.label());
            }
        }
        UiAction::ToggleReducedMotion => {
            let next_m = !ui.reduced_motion();
            let res = ui.settings.set_reduced_motion(STORE_ALL_CAPS, next_m);
            apply_settings_persist_result(
                ui,
                res,
                if next_m { "Reduced motion enabled" } else { "Standard 220ms animations" },
            );
        }
        UiAction::SetSettingsCategory(cat) => {
            ui.settings_category = cat;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = cat.title();
            ui.full_dirty = true;
        }
        UiAction::ToggleHighContrast => {
            let next_hc = !ui.settings.high_contrast();
            let res = ui.settings.set_high_contrast(STORE_ALL_CAPS, next_hc);
            apply_settings_persist_result(
                ui,
                res,
                if next_hc { "High contrast enabled" } else { "Standard palette contrast" },
            );
        }
        UiAction::CycleMagnifier => {
            if !ui.is_scope_enforced(ConsentScope::DisplayOverlay) {
                ui.status_banner = "Magnifier blocked (overlay consent revoked)";
                ui.full_dirty = true;
            } else {
                let next_z = next_zoom_preset(ui.settings.magnifier_percent());
                match ui.settings.set_magnifier_percent(STORE_ALL_CAPS, next_z) {
                    Ok(z) => {
                        ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                        ui.a11y_scanner.pan_focus_x = ui.pointer_x;
                        ui.a11y_scanner.pan_focus_y = ui.pointer_y;
                        ui.status_banner = match z {
                            100 => "Magnifier 100% (Off)",
                            150 => "Magnifier 150%",
                            200 => "Magnifier 200%",
                            300 => "Magnifier 300%",
                            _ => "Magnifier 400%",
                        };
                        ui.runtime.record_why(
                            ui.clock_sec,
                            crate::ui::app_runtime::WhyCategory::System,
                            "Accessibility",
                            ui.status_banner,
                            "Viewport zoom changed",
                        );
                    }
                    Err(e) => ui.status_banner = store_err_banner(e),
                }
                ui.full_dirty = true;
            }
        }
        UiAction::ToggleSwitchAccess => {
            let next_sw = !ui.settings.switch_scan_enabled();
            match ui.settings.set_switch_scan(STORE_ALL_CAPS, next_sw) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    if next_sw {
                        ui.pointer_k58 = true;
                    }
                    ui.status_banner = if next_sw {
                        "Switch access scanning active"
                    } else {
                        "Switch access paused"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::ToggleConsent(scope) => {
            ui.sync_security_baseline();
            let mut candidate = ui.settings;
            match candidate.toggle_consent(STORE_ALL_CAPS, scope, ui.clock_sec) {
                Ok(granted) => {
                    let sec = (ui.security_hooks.sync_consent)(
                        scope,
                        granted,
                        ui.notifications.ais_mode,
                        ui.clock_sec,
                    );
                    if sec.broker_active && !sec.applied {
                        // Fail-closed: discard candidate so UI and ConsentBroker never split-brain (`HIGH-01`, `HIGH-02`).
                        ui.status_banner = if sec.status_message.is_empty() {
                            "Consent change rejected (audit/broker full)"
                        } else {
                            sec.status_message
                        };
                        ui.full_dirty = true;
                        return;
                    }
                    ui.settings = candidate;
                    if scope == ConsentScope::AisAdvisory {
                        ui.notifications.ais_mode = sec.effective_ais_mode;
                    }
                    if sec.audit_seq.is_some() {
                        ui.last_audit_seq = sec.audit_seq;
                    }
                    let summary = if granted { "Consent granted" } else { "Consent revoked" };
                    // Advisory shade notice is non-fatal when privacy change and kernel audit already committed.
                    let _ = ui.notifications.post_with_audit(
                        crate::ui::notifications::CAP_NOTIFY_POST,
                        "ind.sys.privacy",
                        "Privacy",
                        crate::ui::notifications::NotifPriority::Normal,
                        ui.clock_sec,
                        scope.label(),
                        summary,
                        Some(summary),
                        sec.audit_seq,
                    );
                    ui.runtime.record_why(
                        ui.clock_sec,
                        crate::ui::app_runtime::WhyCategory::Security,
                        "Privacy Settings",
                        summary,
                        scope.label(),
                    );
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = summary;
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::VerifySettingsIntegrity => {
            ui.status_banner = if ui.settings.verify_integrity() {
                "Store checksum verified (FNV-1a OK)"
            } else {
                "Store checksum mismatch detected"
            };
            ui.full_dirty = true;
        }
        UiAction::ResetSettingsDefaults => perform_settings_reset(ui),
        UiAction::RestartDevice => request_power_confirmation(ui, ConfirmModalKind::RestartDevice),
        UiAction::ShutdownDevice => request_power_confirmation(ui, ConfirmModalKind::ShutdownDevice),
        UiAction::SetShadeTab(tab) => {
            ui.notifications.active_tab = tab;
            if ui.screen != ShellScreen::QuickSettings {
                ui.navigate_to(ShellScreen::QuickSettings);
            }
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = match tab {
                ShadeViewTab::QuickControls => "Quick Controls",
                ShadeViewTab::Notifications => "Notifications",
                ShadeViewTab::ConsentReceipts => "Consent Receipts",
            };
            ui.full_dirty = true;
        }
        UiAction::ToggleDnd => {
            match ui.notifications.toggle_dnd(CAP_QUICK_SETTINGS_WRITE) {
                Ok(true) => ui.status_banner = "Do Not Disturb enabled",
                Ok(false) => ui.status_banner = "Do Not Disturb off",
                Err(_) => ui.status_banner = "DND toggle permission denied",
            }
            ui.full_dirty = true;
        }
        UiAction::ToggleNotifGrouping => {
            ui.notifications.group_by_app = !ui.notifications.group_by_app;
            ui.status_banner = if ui.notifications.group_by_app {
                "Grouped by application"
            } else {
                "Chronological order"
            };
            ui.full_dirty = true;
        }
        UiAction::CycleAisMode => {
            let target_mode = ui.notifications.ais_mode.next();
            apply_ais_mode_change(
                ui,
                target_mode,
                false,
                "AIS policy unchanged (audit/broker full)",
                "AIS policy: Active",
                "AIS policy: Restricted",
                "AIS kill switch engaged",
                "AIS Policy",
                "Updated from Quick Controls",
            );
        }
        UiAction::ToggleAisKillSwitch => {
            let target_mode = if ui.notifications.ais_mode == AisSafetyMode::Killed {
                AisSafetyMode::Active
            } else {
                AisSafetyMode::Killed
            };
            apply_ais_mode_change(
                ui,
                target_mode,
                true,
                "AIS kill toggle failed (audit/broker full)",
                "AIS restored to Active",
                "AIS policy: Restricted",
                "AIS kill switch active",
                "AIS Kill Switch",
                "Manual hardware/shade kill switch",
            );
        }
        UiAction::MarkNotifRead(id) => {
            ui.status_banner = match ui.notifications.mark_read(id) {
                Ok(()) => "Notification marked read",
                Err(_) => "Notification not found",
            };
            ui.full_dirty = true;
        }
        UiAction::DismissNotif(id) => {
            ui.status_banner = match ui.notifications.dismiss(id) {
                Ok(()) => "Notification dismissed",
                Err(_) => "Notification already cleared",
            };
            ui.full_dirty = true;
        }
        UiAction::ClearAllNotifs => {
            let cleared = ui.notifications.dismiss_all_visible();
            ui.status_banner = if cleared > 0 {
                "Visible notifications cleared"
            } else {
                "No visible notifications"
            };
            ui.full_dirty = true;
        }
        UiAction::DismissReceipt(rid) => {
            ui.status_banner = match ui.notifications.dismiss_receipt(rid) {
                Ok(()) => "Consent receipt acknowledged",
                Err(_) => "Consent receipt not found",
            };
            ui.full_dirty = true;
        }
        UiAction::OpenApp(slot) => {
            let scr = app_slot_to_screen(slot);
            if scr == ShellScreen::HardwareDiagnostics
                && !ui.is_scope_enforced(ConsentScope::DevDiagnostics)
            {
                ui.status_banner = "Diagnostics blocked (consent revoked)";
                ui.full_dirty = true;
            } else {
                ui.navigate_to(scr);
                ui.status_banner = scr.title(ui.locale());
            }
        }
        UiAction::ToggleAppPin(slot) => {
            match ui.runtime.toggle_pin(APP_ALL_CAPS, slot) {
                Ok(pinned) => {
                    ui.status_banner = if pinned { "App pinned in Recents" } else { "App unpinned" };
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SuspendApp(slot) => {
            ui.status_banner = match ui.runtime.suspend_app(APP_ALL_CAPS, slot, ui.clock_sec) {
                Ok(()) => "App suspended cleanly",
                Err(e) => runtime_err_banner(e),
            };
            ui.full_dirty = true;
        }
        UiAction::CloseRecentsTask(slot) => {
            match ui.runtime.terminate_app(APP_ALL_CAPS, slot, ui.clock_sec) {
                Ok(()) => {
                    ui.focus_idx = 0;
                    ui.captured_target_idx = None;
                    ui.status_banner = "Task closed";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::ClearUnpinnedTasks => {
            let closed = ui.runtime.clear_all_unpinned(APP_ALL_CAPS, ui.clock_sec).unwrap_or(0);
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = if closed > 0 {
                "Cleared unpinned tasks"
            } else {
                "Pinned tasks retained"
            };
            ui.full_dirty = true;
        }
        UiAction::SimulateAppFault(slot) => {
            let title = ui.runtime.contain_app_fault(slot, ui.clock_sec, "Isolated runtime exception");
            let _ = ui.notifications.post(
                crate::ui::notifications::CAP_NOTIFY_POST,
                "ind.sys.runtime",
                title,
                crate::ui::notifications::NotifPriority::High,
                ui.clock_sec,
                "App stopped safely",
                "Fault contained; sibling apps unaffected",
                Some("Crash containment isolated task"),
            );
            ui.screen = ShellScreen::Recents;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = "App fault contained";
            ui.full_dirty = true;
        }
        UiAction::NoteInsert(txt) => {
            match ui.runtime.notes.append_str(CAP_APP_NOTES_WRITE, txt) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Edited note";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteBackspace => {
            match ui.runtime.notes.backspace(CAP_APP_NOTES_WRITE) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Character removed";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteClear => {
            match ui.runtime.notes.clear_active(CAP_APP_NOTES_WRITE) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Note cleared";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteSave => {
            match ui.runtime.notes.save_active(CAP_APP_NOTES_WRITE) {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
                    ui.status_banner = "Saved with CRC32C";
                }
                Err(e) => ui.status_banner = runtime_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::NoteNextDoc => {
            ui.runtime.notes.next_doc();
            ui.status_banner = ui.runtime.notes.active().title;
            ui.full_dirty = true;
        }
        UiAction::CycleWhyFilter => {
            ui.runtime.why_filter = ui.runtime.why_filter.next();
            ui.status_banner = ui.runtime.why_filter.label();
            ui.full_dirty = true;
        }
        UiAction::ReprobeTouchIc => {
            if !ui.is_scope_enforced(ConsentScope::DevDiagnostics) {
                ui.status_banner = "HW probe blocked (diagnostics consent revoked)";
                ui.runtime.record_why(
                    ui.clock_sec,
                    crate::ui::app_runtime::WhyCategory::Security,
                    "Privacy Gate",
                    "Blocked HW Reprobe",
                    "DevDiagnostics consent revoked",
                );
                ui.full_dirty = true;
            } else {
                on_reprobe_touch();
                ui.status_banner = "Touch controller checked";
                ui.full_dirty = true;
            }
        }
        UiAction::NextDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 1) % 4;
            ui.status_banner = "Pattern updated";
            ui.full_dirty = true;
        }
        UiAction::PrevDisplayPattern => {
            ui.display_pattern = (ui.display_pattern + 3) % 4;
            ui.status_banner = "Pattern updated";
            ui.full_dirty = true;
        }
        UiAction::ClearTouchPad => ui.clear_trace(),
        UiAction::TouchCanvasSample => {
            ui.record_trace_point(ui.pointer_x, ui.pointer_y, is_real_finger, false);
            ui.status_banner = "Point sampled";
            ui.full_dirty = true;
        }
        UiAction::LauncherOpenSearch => {
            ui.launcher_category = LauncherCategory::All;
            ui.launcher_search_open = true;
            if ui.screen != ShellScreen::AppLauncher {
                ui.navigate_to(ShellScreen::AppLauncher);
            }
            ui.status_banner = "Search applications";
            ui.full_dirty = true;
        }
        UiAction::LauncherToggleSearch => {
            ui.launcher_search_open = !ui.launcher_search_open;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = if ui.launcher_search_open {
                "Search keyboard active"
            } else {
                "Search keyboard closed"
            };
            ui.full_dirty = true;
        }
        UiAction::LauncherSetCategory(cat) => {
            ui.launcher_category = cat;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = cat.label();
            ui.full_dirty = true;
        }
        UiAction::LauncherSearchChar(ch) => {
            ui.launcher_push_char(ch);
            ui.status_banner = "Search updated";
            if ui.screen == ShellScreen::AppLauncher && ui.launcher_search_open {
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: 196,
                    w: HANOIP_WIDTH,
                    h: 1516,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::LauncherSearchBackspace => {
            ui.launcher_pop_char();
            ui.status_banner = "Search updated";
            if ui.screen == ShellScreen::AppLauncher && ui.launcher_search_open {
                ui.mark_region_dirty(DirtyRect {
                    x: 0,
                    y: 196,
                    w: HANOIP_WIDTH,
                    h: 1516,
                });
            } else {
                ui.full_dirty = true;
            }
        }
        UiAction::LauncherSearchClear => {
            ui.launcher_clear_search();
            ui.launcher_category = LauncherCategory::All;
            ui.launcher_search_open = false;
            ui.status_banner = "Search cleared";
            ui.full_dirty = true;
        }
        UiAction::SetShadeExpanded(expanded) => {
            ui.shade_expanded = expanded;
            if expanded && ui.notifications.active_tab == ShadeViewTab::QuickControls {
                ui.status_banner = "Control Center expanded";
            } else if expanded {
                ui.notifications.active_tab = ShadeViewTab::QuickControls;
                ui.status_banner = "Control Center expanded";
            } else {
                ui.status_banner = "Quick Controls compact";
            }
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.full_dirty = true;
        }
        UiAction::ToggleSilentMode => {
            match ui.settings.toggle_silent_mode(STORE_ALL_CAPS) {
                Ok(silent) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = if silent {
                        "Silent mode active (policy saved; WCD937x codec pending)"
                    } else {
                        "Ring policy active (WCD937x codec pending)"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::StepVolume(delta) => {
            match ui.settings.adjust_volume_percent(STORE_ALL_CAPS, delta as i16) {
                Ok(pct) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = if pct == 0 {
                        "Volume 0% (Silent policy; audio driver pending)"
                    } else {
                        "Volume policy updated (WCD937x codec pending)"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::StepBrightness(delta) => {
            match ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta as i16) {
                Ok(pct) => record_brightness_update(ui, pct),
                Err(e) => {
                    ui.status_banner = store_err_banner(e);
                    ui.full_dirty = true;
                }
            }
        }
        UiAction::ApplyBrightnessBar => {
            let cur = ui.settings.brightness_percent();
            let next = if cur >= 100 { 10 } else { cur.saturating_add(10).min(100) };
            set_brightness_pref(ui, next);
        }
        UiAction::ToggleDiagUfsPage => {
            ui.diag_ufs_page = !ui.diag_ufs_page;
            ui.status_banner = if ui.diag_ufs_page {
                "UFS U0-B DMA & memory map"
            } else {
                "Diagnostics overview"
            };
            ui.full_dirty = true;
        }
        UiAction::ShowUnavailable(msg) => {
            ui.status_banner = msg;
            ui.full_dirty = true;
        }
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
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_push_byte(ch);
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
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
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_backspace();
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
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
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_clear_field();
                ui.mark_region_dirty(DirtyRect { x: 0, y: 296, w: HANOIP_WIDTH, h: 612 });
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
        UiAction::OpenSettingsCategory(cat) => {
            ui.navigate_to(ShellScreen::Settings);
            ui.settings_category = cat;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = match cat {
                SettingsCategory::Network => {
                    if ui.wifi_hw_ready {
                        "Wi-Fi & Network (WCN3990 WMI ready)"
                    } else if ui.wifi_hw_initializing {
                        "Wi-Fi & Network (WCN3990 initializing...)"
                    } else {
                        "Wi-Fi & Network (WCN3990 ICNSS driver; QMI pending)"
                    }
                }
                SettingsCategory::Bluetooth => {
                    if ui.bt_hw_ready {
                        "Bluetooth (WCN3990 H4/HCI ready)"
                    } else if ui.bt_hw_initializing {
                        "Bluetooth (WCN3990 initializing...)"
                    } else {
                        "Bluetooth (WCN3990 SE3 driver; NVM pending)"
                    }
                }
                SettingsCategory::Audio => "Sound & Audio (LPASS/WCD937x codec pending)",
                _ => cat.title(),
            };
            ui.full_dirty = true;
        }
        UiAction::WifiToggleRadio => {
            ui.wifi.request_toggle(
                ui.wifi_hw_ready || ui.wifi_hw_initializing,
                ui.last_mono_ms,
            );
            ui.pending_wifi_hw_toggle = Some(ui.wifi.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = ui.wifi.last_error.or(ui.wifi.last_notice).unwrap_or("Wi-Fi updated");
            ui.full_dirty = true;
        }
        UiAction::WifiScanNow => {
            ui.pending_wifi_hw_scan = true;
            match ui.wifi.trigger_scan(ui.wifi_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Scanning 2.4/5 GHz networks...",
                Err(_) => {
                    ui.status_banner = ui
                        .wifi
                        .last_error
                        .unwrap_or("Scan failed: WCN3990 QMI/MSA PD offline");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiOpenAddProfile => {
            ui.wifi.begin_add_profile();
            ui.kbd_symbols = false;
            ui.status_banner = "Add Wi-Fi network profile";
            ui.full_dirty = true;
        }
        UiAction::WifiCancelAddProfile => {
            ui.wifi.view = WifiView::Overview;
            ui.wifi.last_error = None;
            ui.status_banner = "Wi-Fi & Network";
            ui.full_dirty = true;
        }
        UiAction::WifiSetField(f) => {
            ui.wifi.active_field = f;
            ui.kbd_symbols = false;
            ui.status_banner = f.label();
            ui.full_dirty = true;
        }
        UiAction::WifiCycleSecurity => {
            ui.wifi.draft_security = ui.wifi.draft_security.next();
            if !ui.wifi.draft_security.requires_psk() {
                ui.wifi.active_field = WifiEditorField::Ssid;
            }
            ui.status_banner = ui.wifi.draft_security.label();
            ui.full_dirty = true;
        }
        UiAction::WifiToggleAutoConnect => {
            ui.wifi.draft_auto_connect = !ui.wifi.draft_auto_connect;
            ui.full_dirty = true;
        }
        UiAction::WifiSaveProfile => {
            match ui.wifi.commit_draft() {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                    ui.status_banner = "Saved Wi-Fi network profile";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::WifiAttemptConnect(id) => {
            ui.pending_wifi_hw_connect = Some(id);
            match ui.wifi.attempt_connect(id, ui.wifi_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Authenticating with network...",
                Err(_) => {
                    ui.status_banner = ui
                        .wifi
                        .last_error
                        .unwrap_or("Connect failed: WCN3990 driver pending");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiDisconnect(_id) => {
            ui.pending_wifi_hw_disconnect = true;
            ui.wifi.phase = if ui.wifi_hw_ready {
                crate::ui::connectivity::WifiRadioPhase::Ready
            } else {
                crate::ui::connectivity::WifiRadioPhase::Disabled
            };
            ui.wifi.last_error = None;
            ui.wifi.last_notice = Some("Disconnecting Wi-Fi...");
            ui.status_banner = "Disconnecting Wi-Fi...";
            ui.full_dirty = true;
        }
        UiAction::WifiSelectScannedAp(idx) => {
            if let Some(ap) = ui.wifi.scan_results.get(idx).copied().filter(|a| a.active && a.ssid_len > 0) {
                let mut ssid_buf = [0u8; 32];
                let slen = (ap.ssid_len as usize).min(ap.ssid.len()).min(32);
                ssid_buf[..slen].copy_from_slice(&ap.ssid[..slen]);
                if let Ok(ssid_str) = core::str::from_utf8(&ssid_buf[..slen]) {
                    if ap.security == crate::ui::connectivity::WifiSecurityKind::Open {
                        match ui.wifi.save_profile(ssid_str, "", ap.security, false) {
                            Ok(id) => {
                                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                                ui.pending_wifi_hw_connect = Some(id);
                                match ui.wifi.attempt_connect(id, ui.wifi_hw_ready, ui.last_mono_ms) {
                                    Ok(_) => ui.status_banner = "Connecting to open Wi-Fi network...",
                                    Err(_) => {
                                        ui.status_banner = ui
                                            .wifi
                                            .last_error
                                            .unwrap_or("Connect failed: WCN3990 driver pending");
                                    }
                                }
                            }
                            Err(e) => ui.status_banner = e.label(),
                        }
                    } else {
                        ui.wifi.begin_add_profile_with(ssid_str, ap.security);
                        ui.kbd_symbols = false;
                        ui.status_banner = "Enter passphrase & Save profile";
                    }
                }
            }
            ui.full_dirty = true;
        }
        UiAction::WifiDeleteProfile(id) => {
            if ui.wifi.delete_profile(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Forgot Wi-Fi profile & zeroed PSK";
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleRadio => {
            ui.bluetooth.request_toggle(
                ui.bt_hw_ready || ui.bt_hw_initializing,
                ui.last_mono_ms,
            );
            ui.pending_bt_hw_toggle = Some(ui.bluetooth.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = ui
                .bluetooth
                .last_error
                .or(ui.bluetooth.last_notice)
                .unwrap_or("Bluetooth updated");
            ui.full_dirty = true;
        }
        UiAction::BtScanNow => {
            ui.pending_bt_hw_scan = true;
            match ui.bluetooth.trigger_scan(ui.bt_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Scanning BLE + Classic BT devices...",
                Err(_) => {
                    ui.status_banner = ui
                        .bluetooth
                        .last_error
                        .unwrap_or("Scan failed: WCN3990 silent / no NVM patch");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleDiscoverable => {
            ui.bluetooth.discoverable = !ui.bluetooth.discoverable;
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = if ui.bluetooth.discoverable {
                "Discoverable pref On (HCI page/inq scan pending)"
            } else {
                "Discoverable Off"
            };
            ui.full_dirty = true;
        }
        UiAction::BtVerifyHciCodec => {
            ui.bluetooth.run_hci_codec_self_test();
            ui.status_banner = ui.bluetooth.last_notice.unwrap_or("HCI codec tested");
            ui.full_dirty = true;
        }
        UiAction::BtAttemptConnect(id) => {
            ui.pending_bt_hw_connect = Some(id);
            match ui.bluetooth.attempt_connect(id, ui.bt_hw_ready, ui.last_mono_ms) {
                Ok(_) => ui.status_banner = "Opening L2CAP ACL link...",
                Err(_) => {
                    ui.status_banner = ui
                        .bluetooth
                        .last_error
                        .unwrap_or("Connect failed: WCN3990 HCI pending");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtDisconnect(_id) => {
            ui.pending_bt_hw_disconnect = true;
            ui.bluetooth.phase = if ui.bt_hw_ready {
                crate::ui::connectivity::BtRadioPhase::Ready
            } else {
                crate::ui::connectivity::BtRadioPhase::Disabled
            };
            ui.bluetooth.last_error = None;
            ui.bluetooth.last_notice = Some("Disconnecting Bluetooth link...");
            ui.status_banner = "Disconnecting Bluetooth device...";
            ui.full_dirty = true;
        }
        UiAction::BtPairScanned(idx) => {
            if let Some(scanned) = ui.bluetooth.scan_results.get(idx).copied().filter(|d| d.active) {
                let mut mac_buf = [0u8; 17];
                let mac_str = format_mac_colon(&scanned.addr, &mut mac_buf);
                let mut name_buf = [0u8; 32];
                let name_s = if scanned.name_len > 0 {
                    let sl = (scanned.name_len as usize).min(scanned.name.len()).min(32);
                    name_buf[..sl].copy_from_slice(&scanned.name[..sl]);
                    core::str::from_utf8(&name_buf[..sl]).unwrap_or(mac_str)
                } else {
                    mac_str
                };
                if let Ok(id) = ui.bluetooth.add_paired_record_with_type(
                    name_s,
                    scanned.addr,
                    scanned.class,
                    false,
                    scanned.is_ble,
                ) {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                    ui.pending_bt_hw_connect = Some(id);
                    match ui.bluetooth.attempt_connect(id, ui.bt_hw_ready, ui.last_mono_ms) {
                        Ok(_) => ui.status_banner = "Connecting to Bluetooth device...",
                        Err(_) => {
                            ui.status_banner = ui
                                .bluetooth
                                .last_error
                                .unwrap_or("Connect failed: WCN3990 HCI pending");
                        }
                    }
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtUnpairDevice(id) => {
            if ui.bluetooth.unpair_device(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Unpaired Bluetooth device";
            }
            ui.full_dirty = true;
        }
        UiAction::StepStreamVolume(kind, delta) => {
            match ui.settings.adjust_stream_volume(STORE_ALL_CAPS, kind, delta as i16) {
                Ok(pct) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = if pct == 0 {
                        "Stream volume 0% (LPASS/WCD codec pending)"
                    } else {
                        "Stream volume saved (LPASS/WCD codec pending)"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SetSoundMode(mode) => {
            match ui.settings.set_sound_mode(STORE_ALL_CAPS, mode, ui.haptics_hw_ready) {
                Ok(SoundMode::Silent) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = "Silent mode saved (LPASS/WCD codec pending)";
                }
                Ok(SoundMode::Sound) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = "Sound mode active (LPASS/WCD codec pending)";
                }
                Ok(SoundMode::VibrateOnly) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    if ui.haptics_hw_ready {
                        ui.pending_haptic_pulse = true;
                    }
                    ui.status_banner = "Vibrate mode active (PM6150L @0x5300)";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = "Vibrate unavailable: PM6150L @5300 SPMI driver pending";
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::SelectAudioRoute(route) => {
            match ui.settings.select_audio_route(
                STORE_ALL_CAPS,
                route,
                ui.audio_hw_ready,
                ui.bt_hw_ready,
            ) {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    ui.status_banner = "Audio output route updated";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = if route == AudioOutputRoute::BluetoothA2dp {
                        "BT Audio unavailable: LPASS & WCN3990 BT A2DP pending"
                    } else {
                        "Route unavailable: LPASS/WCD937x codec driver pending"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::LockDevice => {
            ui.lock_device();
            ui.status_banner = "Ind OS Locked";
        }
        UiAction::UnlockDevice => {
            ui.unlock_device();
            ui.status_banner = "Ind OS Unlocked";
        }
        UiAction::OpenConfirmModal(kind) => {
            if matches!(kind, ConfirmModalKind::RestartDevice | ConfirmModalKind::ShutdownDevice) {
                request_power_confirmation(ui, kind);
            } else {
                ui.open_confirm_modal(kind);
            }
        }
        UiAction::ConfirmModalAccept => {
            ui.status_banner = "No confirmation dialog open";
            ui.full_dirty = true;
        }
        UiAction::DismissConfirmModal => {
            ui.dismiss_confirm_modal();
            ui.status_banner = "No confirmation dialog open";
        }
    }
}

fn record_brightness_update(ui: &mut IndosShellState, pct: u8) {
    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
    ui.status_banner = if pct <= 10 {
        "Brightness at 10% safety floor"
    } else if pct >= 100 {
        "Brightness at 100% max"
    } else {
        "Brightness updated (10-100%)"
    };
    if ui.screen == ShellScreen::Settings && ui.settings_category == SettingsCategory::Appearance {
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: 932,
            w: CONTENT_W,
            h: 396,
        });
    } else if ui.screen == ShellScreen::QuickSettings {
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: 108,
            w: CONTENT_W,
            h: 1036,
        });
    } else {
        ui.full_dirty = true;
    }
}

fn set_brightness_pref(ui: &mut IndosShellState, target_pct: u8) {
    match ui.settings.set_brightness_percent(STORE_ALL_CAPS, target_pct) {
        Ok(pct) => record_brightness_update(ui, pct),
        Err(e) => {
            ui.status_banner = store_err_banner(e);
            ui.full_dirty = true;
        }
    }
}

pub(super) fn apply_brightness_bar_x(ui: &mut IndosShellState, tgt: UiTarget, px: u32) {
    let pad = 16u32;
    let x0 = tgt.x.saturating_add(pad);
    let span = tgt.w.saturating_sub(pad.saturating_mul(2)).max(1);
    let rel = px.clamp(x0, x0.saturating_add(span)).saturating_sub(x0);
    let pct = 10u8 + (((rel * 90) + (span / 2)) / span) as u8;
    set_brightness_pref(ui, pct);
}


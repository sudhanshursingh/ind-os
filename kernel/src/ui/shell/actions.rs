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
use crate::ui::notifications::{
    AisSafetyMode, NotifPriority, ShadeViewTab, CAP_NOTIFY_POST, CAP_QUICK_SETTINGS_WRITE,
};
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
        | UiAction::TestAudioChime
        | UiAction::RefreshBatteryStatus
        | UiAction::AlarmOpenNew
        | UiAction::AlarmOpenEdit(_)
        | UiAction::AlarmToggleEnabled(_)
        | UiAction::AlarmDelete(_)
        | UiAction::AlarmStepPage(_)
        | UiAction::AlarmAdjustHour(_)
        | UiAction::AlarmAdjustMin(_)
        | UiAction::AlarmToggleDay(_)
        | UiAction::AlarmCycleLabel
        | UiAction::AlarmToggleLabelKeyboard
        | UiAction::AlarmCycleRingtone
        | UiAction::AlarmCycleSnooze
        | UiAction::AlarmSaveDraft
        | UiAction::AlarmCancelEdit
        | UiAction::AlarmSnoozeRinging
        | UiAction::AlarmDismissRinging
        | UiAction::CaptureScreenshotQuick
        | UiAction::CaptureScreenshotNow
        | UiAction::ScreenshotCycleFormat
        | UiAction::ScreenshotCycleLocation
        | UiAction::ScreenshotToggleNotify
        | UiAction::ScreenshotTogglePreview
        | UiAction::ScreenshotCycleShortcut
        | UiAction::ScreenshotOpenGallery
        | UiAction::ScreenshotSelectEntry(_)
        | UiAction::ScreenshotDeleteEntry(_)
        | UiAction::LocationToggleMaster
        | UiAction::LocationCycleMode
        | UiAction::LocationToggleAppPerm(_)
        | UiAction::LocationRequestProbeFix
        | UiAction::MusicSetTab(_)
        | UiAction::MusicPlayPause
        | UiAction::MusicStop
        | UiAction::MusicNext
        | UiAction::MusicPrev
        | UiAction::MusicSelectTrack(_)
        | UiAction::MusicToggleFavorite
        | UiAction::MusicCycleRepeat
        | UiAction::MusicToggleShuffle
        | UiAction::MusicCyclePlaylist
        | UiAction::MusicScanMedia
        | UiAction::PhoneSetTab(_)
        | UiAction::PhoneDialDigit(_)
        | UiAction::PhoneDialBackspace
        | UiAction::PhoneDialClear
        | UiAction::PhoneDialCall
        | UiAction::PhoneCallLogIdx(_)
        | UiAction::PhoneEndCall
        | UiAction::PhoneToggleMute
        | UiAction::PhoneToggleSpeaker
        | UiAction::PhoneClearLog
        | UiAction::MsgOpenCompose
        | UiAction::MsgOpenThread(_)
        | UiAction::MsgBackToThreads
        | UiAction::MsgSetField(_)
        | UiAction::MsgSendDraft
        | UiAction::MsgSimulateIncomingSample
        | UiAction::MsgDeleteThread
        | UiAction::StoreSetTab(_)
        | UiAction::StoreSelectPkg(_)
        | UiAction::StoreBeginInstall(_)
        | UiAction::StoreTogglePendingPerm(_)
        | UiAction::StoreConfirmInstall
        | UiAction::StoreCancelPrompt
        | UiAction::StoreUninstallPkg(_)
        | UiAction::StoreLaunchPkg(_)
        | UiAction::StoreToggleInstalledPerm(_, _)
        | UiAction::StoreTestTamperReject
        | UiAction::CameraSetMode(_)
        | UiAction::CameraToggleFacing
        | UiAction::CameraCycleFlash
        | UiAction::CameraStepZoom
        | UiAction::CameraToggleGrid
        | UiAction::CameraToggleGeotag
        | UiAction::CameraCapturePhoto
        | UiAction::CameraToggleRecordVideo
        | UiAction::CameraCaptureDiagnosticPattern
        | UiAction::CameraSelectEntry(_)
        | UiAction::CameraDeleteEntry(_)
        | UiAction::CameraProbeHardware
        | UiAction::CameraSetZoom(_)
        | UiAction::OpenCompanion
        | UiAction::CompanionPreset(_)
        | UiAction::CompanionToggleKeyboard
        | UiAction::CompanionKeyChar(_)
        | UiAction::CompanionBackspace
        | UiAction::CompanionSubmit
        | UiAction::CompanionClear
        | UiAction::CompanionRunFollowUp
        | UiAction::LearnerToggleEnable
        | UiAction::LearnerTogglePause
        | UiAction::LearnerClearAll
        | UiAction::CalcMemoryOp(_)
        | UiAction::MusicSeekDelta(_)
        | UiAction::StoreOpenDetail(_)
        | UiAction::StoreSetCategory(_)
        | UiAction::StoreToggleSecurity
        | UiAction::StoreToggleSearch
        | UiAction::StoreSearchChar(_)
        | UiAction::StoreSearchBackspace
        | UiAction::StoreSearchClear
        | UiAction::PhoneSelectContactIdx(_)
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
        | UiAction::AlarmSnoozeRinging
        | UiAction::AlarmDismissRinging
        | UiAction::MusicPlayPause
        | UiAction::MusicNext
        | UiAction::MusicPrev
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
        | UiAction::SelectAudioRoute(_)
        | UiAction::TestAudioChime
        | UiAction::RefreshBatteryStatus
        | UiAction::AlarmOpenNew
        | UiAction::AlarmOpenEdit(_)
        | UiAction::AlarmToggleEnabled(_)
        | UiAction::AlarmDelete(_)
        | UiAction::AlarmStepPage(_)
        | UiAction::AlarmAdjustHour(_)
        | UiAction::AlarmAdjustMin(_)
        | UiAction::AlarmToggleDay(_)
        | UiAction::AlarmCycleLabel
        | UiAction::AlarmToggleLabelKeyboard
        | UiAction::AlarmCycleRingtone
        | UiAction::AlarmCycleSnooze
        | UiAction::AlarmSaveDraft
        | UiAction::AlarmCancelEdit
        | UiAction::CaptureScreenshotQuick
        | UiAction::CaptureScreenshotNow
        | UiAction::ScreenshotCycleFormat
        | UiAction::ScreenshotCycleLocation
        | UiAction::ScreenshotToggleNotify
        | UiAction::ScreenshotTogglePreview
        | UiAction::ScreenshotCycleShortcut
        | UiAction::ScreenshotOpenGallery
        | UiAction::ScreenshotSelectEntry(_)
        | UiAction::ScreenshotDeleteEntry(_)
        | UiAction::LocationToggleMaster
        | UiAction::LocationCycleMode
        | UiAction::LocationToggleAppPerm(_)
        | UiAction::LocationRequestProbeFix
        | UiAction::MusicSetTab(_)
        | UiAction::MusicStop
        | UiAction::MusicSelectTrack(_)
        | UiAction::MusicToggleFavorite
        | UiAction::MusicCycleRepeat
        | UiAction::MusicToggleShuffle
        | UiAction::MusicCyclePlaylist
        | UiAction::MusicScanMedia
        | UiAction::PhoneSetTab(_)
        | UiAction::PhoneDialDigit(_)
        | UiAction::PhoneDialBackspace
        | UiAction::PhoneDialClear
        | UiAction::PhoneDialCall
        | UiAction::PhoneCallLogIdx(_)
        | UiAction::PhoneEndCall
        | UiAction::PhoneToggleMute
        | UiAction::PhoneToggleSpeaker
        | UiAction::PhoneClearLog
        | UiAction::MsgOpenCompose
        | UiAction::MsgOpenThread(_)
        | UiAction::MsgBackToThreads
        | UiAction::MsgSetField(_)
        | UiAction::MsgSendDraft
        | UiAction::MsgSimulateIncomingSample
        | UiAction::MsgDeleteThread
        | UiAction::StoreSetTab(_)
        | UiAction::StoreSelectPkg(_)
        | UiAction::StoreBeginInstall(_)
        | UiAction::StoreTogglePendingPerm(_)
        | UiAction::StoreConfirmInstall
        | UiAction::StoreCancelPrompt
        | UiAction::StoreUninstallPkg(_)
        | UiAction::StoreLaunchPkg(_)
        | UiAction::StoreToggleInstalledPerm(_, _)
        | UiAction::StoreTestTamperReject
        | UiAction::CameraSetMode(_)
        | UiAction::CameraToggleFacing
        | UiAction::CameraCycleFlash
        | UiAction::CameraStepZoom
        | UiAction::CameraToggleGrid
        | UiAction::CameraToggleGeotag
        | UiAction::CameraCapturePhoto
        | UiAction::CameraToggleRecordVideo
        | UiAction::CameraCaptureDiagnosticPattern
        | UiAction::CameraSelectEntry(_)
        | UiAction::CameraDeleteEntry(_)
        | UiAction::CameraProbeHardware
        | UiAction::CameraSetZoom(_)
        | UiAction::OpenCompanion
        | UiAction::CompanionPreset(_)
        | UiAction::CompanionToggleKeyboard
        | UiAction::CompanionKeyChar(_)
        | UiAction::CompanionBackspace
        | UiAction::CompanionSubmit
        | UiAction::CompanionClear
        | UiAction::CompanionRunFollowUp
        | UiAction::LearnerToggleEnable
        | UiAction::LearnerTogglePause
        | UiAction::LearnerClearAll
        | UiAction::CalcMemoryOp(_)
        | UiAction::MusicSeekDelta(_)
        | UiAction::StoreOpenDetail(_)
        | UiAction::StoreSetCategory(_)
        | UiAction::StoreToggleSecurity
        | UiAction::StoreToggleSearch
        | UiAction::StoreSearchChar(_)
        | UiAction::StoreSearchBackspace
        | UiAction::StoreSearchClear
        | UiAction::PhoneSelectContactIdx(_) => false,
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
            let hr = ui.current_local_hour();
            ui.learner.record_theme_change(hr);
            apply_settings_persist_result(ui, res, lbl);
        }
        UiAction::SelectTheme(t) => {
            let res = ui.settings.set_theme(STORE_ALL_CAPS, t);
            let lbl = t.label();
            let hr = ui.current_local_hour();
            ui.learner.record_theme_change(hr);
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
            let wall_utc = ui.today_utc_sec;
            ui.alarms.reconcile_clock_or_tz_change(wall_utc, next_tz.offset_sec());
            apply_settings_persist_result(ui, res, next_tz.label());
        }
        UiAction::ToggleClock24h => {
            let next_24h = !ui.settings.clock_24h();
            let res = ui.settings.set_clock_24h(STORE_ALL_CAPS, next_24h);
            ui.motion.on_toggle_change(4, next_24h, ui.last_mono_ms, (36, 424, 1008, 108), ui.settings.reduced_motion());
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
                ClockTab::Alarm => "Alarm Scheduler (Active OS)",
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
            let new_utc = cur_utc.saturating_add(delta);
            ui.manual_epoch_override = Some((new_utc, ui.last_mono_ms));
            ui.alarms
                .reconcile_clock_or_tz_change(new_utc, ui.settings.timezone().offset_sec());
            ui.persist_dirty_flags |= PERSIST_DIRTY_CLOCK;
            ui.status_banner = "Manual wall clock adjusted";
            ui.full_dirty = true;
        }
        UiAction::SyncHardwareRtc => {
            ui.manual_epoch_override = None;
            if ui.last_hw_valid {
                ui.alarms.reconcile_clock_or_tz_change(
                    ui.last_hw_epoch_sec,
                    ui.settings.timezone().offset_sec(),
                );
            }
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
                    y: 288,
                    w: CONTENT_W,
                    h: 348,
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
                ui.motion.on_toggle_change(5, next_r == crate::ui::settings_store::ShellReticleMode::Always, ui.last_mono_ms, (36, 432, 1008, 116), ui.settings.reduced_motion());
                apply_settings_persist_result(ui, res, next_r.label());
            }
        }
        UiAction::ToggleReducedMotion => {
            let next_m = !ui.reduced_motion();
            let res = ui.settings.set_reduced_motion(STORE_ALL_CAPS, next_m);
            ui.motion.on_toggle_change(2, next_m, ui.last_mono_ms, (36, 316, 1008, 116), next_m);
            apply_settings_persist_result(
                ui,
                res,
                if next_m { "Reduced motion enabled" } else { "Standard 220ms animations" },
            );
        }
        UiAction::SetSettingsCategory(cat) => {
            ui.settings_category = cat;
            ui.settings_scroll_y = 0;
            ui.motion.on_screen_push(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = cat.title();
            ui.full_dirty = true;
        }
        UiAction::ToggleHighContrast => {
            let next_hc = !ui.settings.high_contrast();
            let res = ui.settings.set_high_contrast(STORE_ALL_CAPS, next_hc);
            ui.motion.on_toggle_change(1, next_hc, ui.last_mono_ms, (36, 316, 1008, 116), ui.settings.reduced_motion());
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
                    ui.motion.on_toggle_change(3, next_sw, ui.last_mono_ms, (36, 664, 1008, 116), ui.settings.reduced_motion());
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
                    ui.motion.on_toggle_change(10 + (scope as u32), granted, ui.last_mono_ms, (36, 432, 1008, 600), ui.settings.reduced_motion());
                    ui.status_banner = summary;
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::VerifySettingsIntegrity => {
            ui.status_banner = if ui.settings.verify_integrity() {
                "Settings integrity verified"
            } else {
                "Settings checksum mismatch detected"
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
                    h: 2128,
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
                    h: 2128,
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
                    sync_audio_policy_state(ui);
                    let hr = ui.current_local_hour();
                    ui.learner.record_shortcut_tap(hr);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::SilentMode,
                        if silent { 0 } else { ui.settings.volume_percent() },
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                    ui.status_banner = if silent {
                        "Silent mode enabled"
                    } else {
                        "Ring mode active"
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
                    sync_audio_policy_state(ui);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::Volume,
                        pct,
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                    ui.status_banner = if pct == 0 {
                        "Volume muted (0%)"
                    } else {
                        "Volume updated"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::StepBrightness(delta) => {
            match ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta as i16) {
                Ok(pct) => {
                    record_brightness_update(ui, pct);
                    ui.motion.trigger_hud(
                        crate::ui::motion::HudKind::Brightness,
                        pct,
                        ui.last_mono_ms,
                        ui.settings.reduced_motion(),
                    );
                }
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
            ui.motion.trigger_hud(
                crate::ui::motion::HudKind::Brightness,
                ui.settings.brightness_percent(),
                ui.last_mono_ms,
                ui.settings.reduced_motion(),
            );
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
        UiAction::OpenSettingsCategory(cat) => {
            ui.navigate_to(ShellScreen::Settings);
            ui.settings_category = cat;
            ui.settings_scroll_y = 0;
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = match cat {
                SettingsCategory::Network => {
                    if ui.wifi_hw_ready {
                        "Wi-Fi & Network: Ready"
                    } else if ui.wifi_hw_initializing {
                        "Wi-Fi & Network: Starting"
                    } else if ui.wifi.desired_enabled {
                        "Wi-Fi & Network: Disconnected"
                    } else {
                        "Wi-Fi & Network: Off"
                    }
                }
                SettingsCategory::Bluetooth => {
                    if ui.bt_hw_ready {
                        "Bluetooth: Ready"
                    } else if ui.bt_hw_initializing {
                        "Bluetooth: Starting"
                    } else if ui.bluetooth.desired_enabled {
                        "Bluetooth: Disconnected"
                    } else {
                        "Bluetooth: Off"
                    }
                }
                SettingsCategory::Audio => "Sound & Audio",
                SettingsCategory::Battery => ui.battery.status_summary,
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
                        .unwrap_or("Unable to scan Wi-Fi right now");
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
                        .unwrap_or("Unable to connect right now");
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
                                            .unwrap_or("Unable to connect right now");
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
                        .unwrap_or("Unable to scan for Bluetooth devices");
                }
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleDiscoverable => {
            ui.bluetooth.discoverable = !ui.bluetooth.discoverable;
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.status_banner = if ui.bluetooth.discoverable {
                "Discoverable On"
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
                        .unwrap_or("Unable to connect right now");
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
                                .unwrap_or("Unable to connect right now");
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
                    sync_audio_policy_state(ui);
                    ui.status_banner = if pct == 0 {
                        "Stream volume muted"
                    } else {
                        "Stream volume updated"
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
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Silent mode enabled";
                }
                Ok(SoundMode::Sound) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Sound mode enabled";
                }
                Ok(SoundMode::VibrateOnly) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                    sync_audio_policy_state(ui);
                    if ui.haptics_hw_ready {
                        ui.pending_haptic_pulse = true;
                    }
                    ui.status_banner = "Vibrate mode enabled";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = "Vibrate unavailable";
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
                    sync_audio_policy_state(ui);
                    ui.status_banner = "Audio output route updated";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = if route == AudioOutputRoute::BluetoothA2dp {
                        "Bluetooth audio unavailable"
                    } else {
                        "Audio output route unavailable"
                    };
                }
                Err(e) => ui.status_banner = store_err_banner(e),
            }
            ui.full_dirty = true;
        }
        UiAction::TestAudioChime => {
            sync_audio_policy_state(ui);
            ui.pending_audio_test_chime = true;
            let res = ui.audio_svc.request_playback(
                crate::ui::audio_service::AudioClientKind::SystemTest,
                crate::ui::AudioStreamKind::Media,
                Some(crate::ui::audio_service::RingtoneId::AuroraChime),
                ui.last_mono_ms,
                600,
            );
            ui.status_banner = match res {
                Ok(_) => {
                    if ui.audio_hw_ready {
                        "Playing Aurora Chime via shared AudioService"
                    } else {
                        "Audio queued (output hardware initializing)"
                    }
                }
                Err(e) => e.label(),
            };
            ui.full_dirty = true;
        }
        UiAction::RefreshBatteryStatus => {
            ui.pending_battery_refresh = true;
            ui.status_banner = ui.battery.status_summary;
            ui.full_dirty = true;
        }
        UiAction::AlarmOpenNew => {
            ui.clock_app.tab = ClockTab::Alarm;
            ui.alarms.open_new_editor();
            ui.status_banner = "Create new alarm";
            ui.full_dirty = true;
        }
        UiAction::AlarmOpenEdit(id) => {
            ui.clock_app.tab = ClockTab::Alarm;
            match ui.alarms.open_edit_editor(id) {
                Ok(()) => ui.status_banner = "Edit alarm schedule",
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleEnabled(id) => {
            match ui.alarms.toggle_alarm(id) {
                Ok(on) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = if on { "Alarm enabled (saved)" } else { "Alarm disabled (saved)" };
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmDelete(id) => {
            match ui.alarms.delete_alarm(id) {
                Ok(()) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm deleted";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmStepPage(delta) => {
            let total = ui.alarms.active_count();
            let pages = ((total + 2) / 3).max(1);
            if delta < 0 && ui.alarms.page > 0 {
                ui.alarms.page -= 1;
            } else if delta > 0 && ui.alarms.page + 1 < pages {
                ui.alarms.page += 1;
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmAdjustHour(dh) => {
            ui.alarms.adjust_draft_time(dh, 0);
            ui.full_dirty = true;
        }
        UiAction::AlarmAdjustMin(dm) => {
            ui.alarms.adjust_draft_time(0, dm);
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleDay(bit) => {
            ui.alarms.toggle_draft_day(bit);
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleLabel => {
            ui.alarms.cycle_draft_label();
            ui.status_banner = "Alarm label preset cycled";
            ui.full_dirty = true;
        }
        UiAction::AlarmToggleLabelKeyboard => {
            ui.alarms.draft_editing_label = !ui.alarms.draft_editing_label;
            ui.status_banner = if ui.alarms.draft_editing_label {
                "Type custom alarm label"
            } else {
                "Label keyboard hidden"
            };
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleRingtone => {
            ui.alarms.cycle_draft_ringtone();
            ui.status_banner = ui.alarms.draft_ringtone.label();
            ui.full_dirty = true;
        }
        UiAction::AlarmCycleSnooze => {
            ui.alarms.cycle_draft_snooze();
            ui.status_banner = "Snooze duration updated";
            ui.full_dirty = true;
        }
        UiAction::AlarmSaveDraft => {
            match ui.alarms.save_draft() {
                Ok(_) => {
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm saved to IndFS";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmCancelEdit => {
            ui.alarms.editing_id = None;
            ui.alarms.draft_editing_label = false;
            ui.alarms.view = crate::ui::alarm::AlarmView::List;
            ui.status_banner = "Alarm edit canceled";
            ui.full_dirty = true;
        }
        UiAction::AlarmSnoozeRinging => {
            let now_utc = if ui.today_valid { ui.today_utc_sec } else { 0 };
            match ui.alarms.snooze_ringing(now_utc) {
                Ok((_, _mins)) => {
                    ui.pending_alarm_stop = true;
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::ClockAlarm);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm snoozed";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::AlarmDismissRinging => {
            match ui.alarms.dismiss_ringing() {
                Ok(_) => {
                    ui.pending_alarm_stop = true;
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::ClockAlarm);
                    ui.persist_dirty_flags |= PERSIST_DIRTY_ALARMS;
                    ui.status_banner = "Alarm dismissed";
                }
                Err(e) => ui.status_banner = e.label(),
            }
            ui.full_dirty = true;
        }
        UiAction::CaptureScreenshotQuick => {
            if ui.screen == ShellScreen::QuickSettings {
                ui.navigate_back();
            }
            ui.pending_screenshot_capture = true;
            ui.screenshots.last_error = None;
            ui.status_banner = "Capturing displayed screen...";
            ui.full_dirty = true;
        }
        UiAction::CaptureScreenshotNow => {
            ui.pending_screenshot_capture = true;
            ui.screenshots.last_error = None;
            ui.status_banner = "Capturing current screen...";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleFormat => {
            ui.screenshots.format = ui.screenshots.format.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.format.label();
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleLocation => {
            ui.screenshots.save_location = ui.screenshots.save_location.toggle();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.save_location.label();
            ui.full_dirty = true;
        }
        UiAction::ScreenshotToggleNotify => {
            ui.screenshots.notify_enabled = !ui.screenshots.notify_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = if ui.screenshots.notify_enabled {
                "Screenshot notifications enabled"
            } else {
                "Screenshot notifications muted"
            };
            ui.full_dirty = true;
        }
        UiAction::ScreenshotTogglePreview => {
            ui.screenshots.preview_enabled = !ui.screenshots.preview_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = if ui.screenshots.preview_enabled {
                "Auto-open preview after capture"
            } else {
                "Silent capture preview off"
            };
            ui.full_dirty = true;
        }
        UiAction::ScreenshotCycleShortcut => {
            ui.screenshots.shortcut = ui.screenshots.shortcut.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
            ui.status_banner = ui.screenshots.shortcut.label();
            ui.full_dirty = true;
        }
        UiAction::ScreenshotOpenGallery => {
            ui.navigate_to(ShellScreen::Screenshots);
            ui.status_banner = "Screenshots Gallery";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotSelectEntry(id) => {
            ui.screenshots.selected_id = Some(id);
            ui.status_banner = "Selected screenshot";
            ui.full_dirty = true;
        }
        UiAction::ScreenshotDeleteEntry(id) => {
            let mut del_name = None;
            for e in ui.screenshots.entries.iter() {
                if e.active && e.id == id {
                    del_name = Some((e.filename, e.filename_len));
                    break;
                }
            }
            if ui.screenshots.delete_entry(id).is_ok() {
                if del_name.is_some() {
                    ui.pending_screenshot_delete_name = del_name;
                }
                ui.persist_dirty_flags |= PERSIST_DIRTY_SCREENSHOTS;
                ui.status_banner = "Screenshot deleted";
            } else {
                ui.status_banner = "Screenshot not found";
            }
            ui.full_dirty = true;
        }
        UiAction::LocationToggleMaster => {
            let enabled = ui.location.toggle_master();
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = if enabled {
                "Location Services enabled"
            } else {
                "Location Services off"
            };
            ui.full_dirty = true;
        }
        UiAction::LocationCycleMode => {
            ui.location.cycle_mode();
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = ui.location.mode.label();
            ui.full_dirty = true;
        }
        UiAction::LocationToggleAppPerm(app) => {
            let next = !ui.location.is_app_allowed(app);
            ui.location.set_app_permission(app, next);
            ui.persist_dirty_flags |= PERSIST_DIRTY_LOCATION;
            ui.status_banner = if next {
                "App location permission granted"
            } else {
                "App location permission revoked"
            };
            ui.full_dirty = true;
        }
        UiAction::LocationRequestProbeFix => {
            match ui.location.evaluate_access(
                crate::ui::location::LocationAppId::Diagnostics,
                true,
                ui.clock_sec as i64,
            ) {
                Ok(()) => {
                    ui.pending_location_probe = true;
                    ui.status_banner = "Requesting location update...";
                }
                Err(e) => {
                    ui.pending_location_probe = false;
                    ui.status_banner = e.label();
                }
            }
            ui.full_dirty = true;
        }
        UiAction::MusicSetTab(tab) => {
            ui.music.tab = tab;
            ui.status_banner = "Music";
            ui.full_dirty = true;
        }
        UiAction::MusicPlayPause => {
            match ui.music.toggle_play_pause(ui.settings.silent_mode()) {
                Ok(true) => {
                    let _ = ui.audio_svc.request_playback(
                        crate::ui::audio_service::AudioClientKind::MusicPlayer,
                        crate::ui::settings_store::AudioStreamKind::Media,
                        None,
                        ui.last_mono_ms,
                        20_000,
                    );
                    ui.status_banner = "Playing via shared AudioService";
                }
                Ok(false) => {
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
                    ui.status_banner = "Music paused";
                }
                Err(e) => {
                    ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
                    ui.status_banner = e;
                }
            }
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.full_dirty = true;
        }
        UiAction::MusicStop => {
            ui.music.stop();
            ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::MusicPlayer);
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Music stopped";
            ui.full_dirty = true;
        }
        UiAction::MusicNext => {
            ui.music.step_track(true);
            ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Skipped to next track";
            ui.full_dirty = true;
        }
        UiAction::MusicPrev => {
            ui.music.step_track(false);
            ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = "Skipped to previous track";
            ui.full_dirty = true;
        }
        UiAction::MusicSelectTrack(id) => {
            if ui.music.select_track_by_id(id) {
                ui.music.tab = crate::ui::music::MusicTab::NowPlaying;
                ui.motion.on_media_track_change(ui.last_mono_ms, ui.settings.reduced_motion());
                ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
                ui.status_banner = "Track selected";
            }
            ui.full_dirty = true;
        }
        UiAction::MusicToggleFavorite => {
            let fav = ui.music.toggle_favorite_current();
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = if fav { "Added to Favorites playlist" } else { "Removed from Favorites" };
            ui.full_dirty = true;
        }
        UiAction::MusicCycleRepeat => {
            ui.music.repeat = ui.music.repeat.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = ui.music.repeat.label();
            ui.full_dirty = true;
        }
        UiAction::MusicToggleShuffle => {
            ui.music.shuffle = !ui.music.shuffle;
            ui.persist_dirty_flags |= PERSIST_DIRTY_MUSIC;
            ui.status_banner = if ui.music.shuffle { "Shuffle enabled" } else { "Shuffle off" };
            ui.full_dirty = true;
        }
        UiAction::MusicCyclePlaylist => {
            ui.music.playlist_filter = ui.music.playlist_filter.next();
            ui.status_banner = ui.music.playlist_filter.label();
            ui.full_dirty = true;
        }
        UiAction::MusicScanMedia => {
            ui.pending_music_scan = true;
            ui.status_banner = "Scanning IndFS WAV/FLAC media...";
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
        UiAction::PhoneDialCall => {
            let trimmed = ui.phone.dial_str().trim();
            if trimmed.is_empty() {
                ui.phone.last_error = Some("Enter a phone number to dial");
                ui.status_banner = "Enter a phone number to dial";
            } else {
                ui.pending_phone_dial = true;
                ui.status_banner = "Checking cellular network...";
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneCallLogIdx(idx) => {
            if let Some(l) = ui.phone.logs.get(idx).copied() {
                if l.active {
                    ui.phone.set_dial_number(l.number_str());
                    ui.phone.tab = crate::ui::phone::PhoneTab::Keypad;
                    ui.status_banner = "Loaded number from call log";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::PhoneEndCall => {
            ui.phone.in_call = false;
            ui.phone.call_elapsed_sec = 0;
            ui.phone.call_muted = false;
            ui.pending_phone_end = true;
            ui.audio_svc.stop_client(crate::ui::audio_service::AudioClientKind::PhoneCall);
            ui.status_banner = "Call ended";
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
        UiAction::StoreSetTab(tab) => {
            ui.store.tab = tab;
            ui.store.last_error = None;
            ui.full_dirty = true;
        }
        UiAction::StoreSelectPkg(idx) => {
            if idx < crate::ui::store::MAX_STORE_PACKAGES {
                ui.store.selected_idx = idx;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreBeginInstall(idx) => {
            ui.store.open_install_prompt(idx);
            ui.status_banner = "Approve capabilities to verify & install .ipk";
            ui.full_dirty = true;
        }
        UiAction::StoreTogglePendingPerm(bit) => {
            ui.store.toggle_pending_perm(bit);
            ui.full_dirty = true;
        }
        UiAction::StoreConfirmInstall => {
            if (ui.store.pending_perm_mask & crate::ui::store::IPK_PERM_STORAGE) == 0 {
                let msg = crate::ui::store::InstallVerifyError::PermissionDeniedByUser.label();
                ui.store.last_error = Some(msg);
                ui.status_banner = msg;
            } else {
                ui.pending_store_install = Some((ui.store.selected_idx, ui.store.pending_perm_mask));
                ui.status_banner = "Verifying .ipk SHA-256 & HMAC signature...";
            }
            ui.full_dirty = true;
        }
        UiAction::StoreCancelPrompt => {
            ui.store.tab = crate::ui::store::StoreTab::Catalog;
            ui.store.last_error = None;
            ui.status_banner = "Install canceled";
            ui.full_dirty = true;
        }
        UiAction::StoreUninstallPkg(idx) => {
            ui.pending_store_uninstall = Some(idx);
            ui.status_banner = "Removing verified package from IndFS...";
            ui.full_dirty = true;
        }
        UiAction::StoreLaunchPkg(idx) => {
            if let Some(pkg) = ui.store.packages.get(idx) {
                if pkg.installed && pkg.signature_verified {
                    ui.store.running_idx = Some(idx);
                    ui.store.runner_ticks = ui.store.runner_ticks.saturating_add(1);
                    ui.store.tab = crate::ui::store::StoreTab::AppRunner;
                    ui.status_banner = pkg.title;
                } else {
                    ui.store.last_error = Some("Package signature not verified");
                    ui.status_banner = "Refused launch: unverified package";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::StoreToggleInstalledPerm(idx, bit) => {
            ui.store.toggle_installed_perm(idx, bit);
            ui.persist_dirty_flags |= PERSIST_DIRTY_STORE;
            ui.status_banner = "Updated app runtime permission grant";
            ui.full_dirty = true;
        }
        UiAction::StoreTestTamperReject => {
            ui.pending_store_tamper_test = true;
            ui.status_banner = "Running SHA-256 / HMAC / protected-path rejection self-test...";
            ui.full_dirty = true;
        }
        UiAction::CameraSetMode(mode) => {
            ui.camera.mode = mode;
            ui.camera.last_error = None;
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = mode.label();
            ui.full_dirty = true;
        }
        UiAction::CameraToggleFacing => {
            ui.camera.facing = ui.camera.facing.toggle();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.facing.label();
            ui.full_dirty = true;
        }
        UiAction::CameraCycleFlash => {
            ui.camera.flash = ui.camera.flash.next();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.flash.label();
            ui.full_dirty = true;
        }
        UiAction::CameraStepZoom => {
            ui.camera.step_zoom();
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = match ui.camera.zoom_pct {
                200 => "Zoom: 2.0x",
                400 => "Zoom: 4.0x",
                _ => "Zoom: 1.0x",
            };
            ui.full_dirty = true;
        }
        UiAction::CameraToggleGrid => {
            ui.camera.grid_enabled = !ui.camera.grid_enabled;
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = if ui.camera.grid_enabled { "Composition grid on" } else { "Composition grid off" };
            ui.full_dirty = true;
        }
        UiAction::CameraToggleGeotag => {
            ui.camera.geotag_enabled = !ui.camera.geotag_enabled;
            ui.camera.last_geotag_note = if ui.camera.geotag_enabled {
                if ui.location.is_app_allowed(crate::ui::location::LocationAppId::Camera) {
                    "Geotagging active (Location granted)"
                } else {
                    "Geotag enabled - grant Location perm in Settings"
                }
            } else {
                "Geotagging disabled"
            };
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = ui.camera.last_geotag_note;
            ui.full_dirty = true;
        }
        UiAction::CameraCapturePhoto => {
            ui.pending_camera_capture = true;
            ui.motion.on_camera_capture(ui.last_mono_ms, ui.settings.reduced_motion());
            ui.status_banner = "Checking camera sensor...";
            ui.full_dirty = true;
        }
        UiAction::CameraToggleRecordVideo => {
            if !ui.camera.is_recording {
                // Recording starts only if sensor stream active; otherwise surface honest hardware check
                ui.pending_camera_capture = true;
                ui.status_banner = "Checking video camera...";
            } else {
                ui.camera.is_recording = false;
                ui.camera.record_elapsed_sec = 0;
                ui.status_banner = "Video recording stopped";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraCaptureDiagnosticPattern => {
            ui.pending_camera_diag_capture = true;
            ui.status_banner = "Saving captured image to Gallery...";
            ui.full_dirty = true;
        }
        UiAction::CameraSelectEntry(id) => {
            if ui.camera.find(id).is_some() {
                ui.camera.selected_id = Some(id);
                ui.status_banner = "Selected gallery image";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraDeleteEntry(id) => {
            if let Ok(fname) = ui.camera.delete_entry(id) {
                let flen = fname.iter().position(|&b| b == 0).unwrap_or(24) as u8;
                if flen > 0 {
                    ui.pending_camera_delete_name = Some((fname, flen));
                }
                ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
                ui.status_banner = "Deleted camera media from IndFS";
            }
            ui.full_dirty = true;
        }
        UiAction::CameraProbeHardware => {
            ui.pending_camera_probe = true;
            ui.status_banner = "Checking camera sensor...";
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
        UiAction::CameraSetZoom(zoom_pct) => {
            ui.camera.zoom_pct = zoom_pct.clamp(100, 400);
            ui.persist_dirty_flags |= PERSIST_DIRTY_CAMERA;
            ui.status_banner = match ui.camera.zoom_pct {
                100 => "Camera 1.0x",
                200 => "Camera 2.0x",
                _ => "Camera 4.0x",
            };
            ui.full_dirty = true;
        }
        UiAction::OpenCompanion => {
            ui.navigate_to(ShellScreen::Companion);
            ui.status_banner = "Ind Companion";
        }
        UiAction::CompanionPreset(idx) => {
            let prompt = match idx {
                0 => "Check battery",
                1 => "Toggle Wi-Fi",
                2 => "Brightness up",
                3 => "Set 5 min timer",
                4 => "Privacy and AIS status",
                _ => "Open Camera",
            };
            ui.companion.set_query_preset(prompt);
            execute_companion_query(ui);
        }
        UiAction::CompanionToggleKeyboard => {
            ui.companion.keyboard_open = !ui.companion.keyboard_open;
            ui.status_banner = if ui.companion.keyboard_open {
                "Companion keyboard open"
            } else {
                "Companion keyboard hidden"
            };
            ui.full_dirty = true;
        }
        UiAction::CompanionKeyChar(ch) => {
            ui.companion.push_char(ch);
            ui.full_dirty = true;
        }
        UiAction::CompanionBackspace => {
            ui.companion.pop_char();
            ui.full_dirty = true;
        }
        UiAction::CompanionClear => {
            ui.companion.clear_query();
            ui.companion.set_response_text(
                "Ready on this device",
                "Ask for settings, battery, alarms, apps, or local privacy controls.",
                None,
            );
            ui.status_banner = "Companion cleared";
            ui.full_dirty = true;
        }
        UiAction::CompanionSubmit => {
            execute_companion_query(ui);
            ui.motion.tab.trigger(ui.last_mono_ms, 320, ui.settings.reduced_motion());
        }
        UiAction::CompanionRunFollowUp => {
            if let Some(app_idx) = ui.companion.follow_up_app_idx {
                let target = IndosShellState::learn_idx_to_screen(app_idx);
                ui.navigate_to(target);
                ui.status_banner = "Opened suggested app";
            } else {
                ui.status_banner = "No follow-up action selected";
                ui.full_dirty = true;
            }
        }
        UiAction::LearnerToggleEnable => {
            let next = !ui.learner.enabled;
            ui.learner.set_enabled(next);
            ui.motion.on_toggle_change(6, next, ui.last_mono_ms, (36, 1024, 1008, 432), ui.settings.reduced_motion());
            ui.status_banner = if next {
                "On-device learning enabled (local only)"
            } else {
                "On-device learning disabled"
            };
            ui.full_dirty = true;
        }
        UiAction::LearnerTogglePause => {
            ui.learner.toggle_paused();
            ui.status_banner = if ui.learner.paused {
                "On-device learning paused"
            } else {
                "On-device learning active"
            };
            ui.full_dirty = true;
        }
        UiAction::LearnerClearAll => {
            ui.learner.clear_all();
            ui.status_banner = "Cleared learned local preferences";
            ui.full_dirty = true;
        }
        UiAction::CalcMemoryOp(op) => {
            let cur_val = if !ui.calculator.expr_str().is_empty() {
                crate::ui::calculator::evaluate_bytes(
                    ui.calculator.expr_str().as_bytes(),
                    ui.calculator.deg_mode,
                )
                .ok()
            } else {
                None
            };
            match op {
                0 => {
                    ui.calc_mem_val = 0.0;
                    ui.calc_has_mem = false;
                    ui.status_banner = "Calculator memory cleared";
                }
                1 => {
                    if ui.calc_has_mem {
                        let mut buf = [0u8; crate::ui::calculator::CALC_RESULT_CAP];
                        let mem_s = crate::ui::calculator::format_calc_f64(ui.calc_mem_val, &mut buf);
                        ui.calculator.press(CalcKey::ClearAll);
                        for &b in mem_s.as_bytes() {
                            match b {
                                b'0'..=b'9' => ui.calculator.press(CalcKey::Digit(b - b'0')),
                                b'.' => ui.calculator.press(CalcKey::Dot),
                                b'-' => ui.calculator.press(CalcKey::Sub),
                                _ => {}
                            }
                        }
                        ui.status_banner = "Recalled M";
                    } else {
                        ui.status_banner = "Memory empty";
                    }
                }
                2 => {
                    if let Some(v) = cur_val {
                        ui.calc_mem_val = if ui.calc_has_mem { ui.calc_mem_val + v } else { v };
                        ui.calc_has_mem = true;
                        ui.status_banner = "Added to M";
                    } else {
                        ui.status_banner = "Nothing to store in M";
                    }
                }
                3 => {
                    if let Some(v) = cur_val {
                        ui.calc_mem_val = if ui.calc_has_mem { ui.calc_mem_val - v } else { -v };
                        ui.calc_has_mem = true;
                        ui.status_banner = "Subtracted from M";
                    } else {
                        ui.status_banner = "Nothing to subtract from M";
                    }
                }
                _ => {
                    ui.calc_copied_until_ms = ui.last_mono_ms.saturating_add(1800);
                    ui.status_banner = "Result ready to copy";
                }
            }
            ui.full_dirty = true;
        }
        UiAction::MusicSeekDelta(delta) => {
            ui.music.seek_delta_sec(delta);
            ui.status_banner = if delta < 0 { "Rewound 10s" } else { "Skipped 10s" };
            ui.full_dirty = true;
        }
        UiAction::StoreOpenDetail(idx) => {
            ui.store.selected_idx = idx;
            ui.store_detail_return_tab = ui.store.tab;
            ui.store.tab = crate::ui::store::StoreTab::Detail;
            ui.store_security_expanded = false;
            ui.store_search_open = false;
            ui.status_banner = "App details";
            ui.full_dirty = true;
        }
        UiAction::StoreSetCategory(cat) => {
            ui.store_category = cat;
            ui.status_banner = cat.label();
            ui.full_dirty = true;
        }
        UiAction::StoreToggleSecurity => {
            ui.store_security_expanded = !ui.store_security_expanded;
            ui.status_banner = if ui.store_security_expanded {
                "Package verification details shown"
            } else {
                "Package verification details collapsed"
            };
            ui.full_dirty = true;
        }
        UiAction::StoreToggleSearch => {
            ui.store_search_open = !ui.store_search_open;
            ui.status_banner = if ui.store_search_open {
                "Search Ind Store"
            } else {
                "Ind Store"
            };
            ui.full_dirty = true;
        }
        UiAction::StoreSearchChar(ch) => {
            if ui.store_search_len < ui.store_search_query.len() {
                ui.store_search_query[ui.store_search_len] = ch.to_ascii_lowercase();
                ui.store_search_len += 1;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreSearchBackspace => {
            if ui.store_search_len > 0 {
                ui.store_search_len -= 1;
                ui.store_search_query[ui.store_search_len] = 0;
            }
            ui.full_dirty = true;
        }
        UiAction::StoreSearchClear => {
            ui.store_search_query = [0u8; 24];
            ui.store_search_len = 0;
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
    ui.motion.trigger_hud(
        crate::ui::motion::HudKind::Brightness,
        pct,
        ui.last_mono_ms,
        ui.settings.reduced_motion(),
    );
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
            y: 108,
            w: CONTENT_W,
            h: 2210,
        });
    } else if ui.screen == ShellScreen::QuickSettings {
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: 108,
            w: CONTENT_W,
            h: 2210,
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

fn sync_audio_policy_state(ui: &mut IndosShellState) {
    ui.pending_audio_policy_sync = true;
    ui.audio_svc.sync_policy(
        ui.settings.sound_mode(),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Media),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Ring),
        ui.settings.stream_volume(crate::ui::AudioStreamKind::Alarm),
        ui.settings.audio_route(),
    );
}

fn execute_companion_query(ui: &mut IndosShellState) {
    use crate::ui::companion::CompanionIntent;
    use crate::ui::notifications::AisSafetyMode;

    if ui.notifications.ais_mode == AisSafetyMode::Killed {
        ui.companion.set_response_text(
            "Companion paused by Kill Switch",
            "AIS Kill Switch is active. Restore AIS in Privacy Settings to resume assistant actions.",
            Some(10),
        );
        ui.status_banner = "AIS Kill Switch active";
        ui.full_dirty = true;
        return;
    }

    let intent = crate::ui::companion::CompanionState::classify_query(ui.companion.query_str());
    ui.companion.last_intent = intent;
    match intent {
        CompanionIntent::BatteryStatus => {
            if let (true, Some(pct)) = (ui.battery.telemetry_valid, ui.battery.soc_pct) {
                let mut msg = [0u8; 96];
                let state_s = if ui.battery.charging_state.is_charging() { "charging" } else { "discharging" };
                let s = format_companion_u8_msg("Battery at ", pct, "% (", state_s, ")", &mut msg);
                ui.companion.set_response_text("Battery Status", s, Some(10));
            } else {
                ui.companion.set_response_text(
                    "Battery Telemetry",
                    "Battery gauge is awaiting hardware probe on this boot; Power & Battery settings open cleanly.",
                    Some(10),
                );
            }
            ui.status_banner = "Companion checked battery";
        }
        CompanionIntent::ConnectivityStatus => {
            let wifi_s = if ui.wifi.desired_enabled { "Wi-Fi on" } else { "Wi-Fi off" };
            let bt_s = if ui.bluetooth.desired_enabled { "Bluetooth on" } else { "Bluetooth off" };
            let mut buf = [0u8; 96];
            let s = join_two_parts(wifi_s, "  |  ", bt_s, &mut buf);
            ui.companion.set_response_text("Connectivity", s, Some(10));
            ui.status_banner = "Companion checked connectivity";
        }
        CompanionIntent::ToggleWifi => {
            let next_on = !ui.wifi.desired_enabled;
            ui.wifi.request_toggle(ui.wifi_hw_ready || ui.wifi_hw_initializing, ui.last_mono_ms);
            ui.pending_wifi_hw_toggle = Some(ui.wifi.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.companion.set_response_text(
                "Wi-Fi Updated",
                if next_on { "Requested Wi-Fi radio activation." } else { "Turned Wi-Fi radio off." },
                Some(10),
            );
            ui.status_banner = "Companion toggled Wi-Fi";
        }
        CompanionIntent::ToggleBluetooth => {
            let next_on = !ui.bluetooth.desired_enabled;
            ui.bluetooth.request_toggle(ui.bt_hw_ready || ui.bt_hw_initializing, ui.last_mono_ms);
            ui.pending_bt_hw_toggle = Some(ui.bluetooth.desired_enabled);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
            ui.companion.set_response_text(
                "Bluetooth Updated",
                if next_on { "Requested Bluetooth radio activation." } else { "Turned Bluetooth off." },
                None,
            );
            ui.status_banner = "Companion toggled Bluetooth";
        }
        CompanionIntent::BrightnessUp | CompanionIntent::BrightnessDown => {
            let delta = if intent == CompanionIntent::BrightnessUp { 15 } else { -15 };
            if let Ok(pct) = ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta) {
                record_brightness_update(ui, pct);
                let mut msg = [0u8; 96];
                let s = format_companion_u8_msg("Screen brightness set to ", pct, "%", "", "", &mut msg);
                ui.companion.set_response_text("Display Brightness", s, Some(10));
            } else {
                ui.companion.set_response_text("Display Brightness", "Could not adjust brightness.", None);
            }
        }
        CompanionIntent::ToggleSilent => {
            if let Ok(silent) = ui.settings.toggle_silent_mode(STORE_ALL_CAPS) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                sync_audio_policy_state(ui);
                ui.companion.set_response_text(
                    "Sound Profile",
                    if silent { "Device switched to Silent mode." } else { "Device restored to Ring mode." },
                    None,
                );
                ui.status_banner = "Companion updated sound";
            }
        }
        CompanionIntent::StartTimer5m => {
            ui.clock_app.timer.reset();
            ui.clock_app.timer.set_duration_sec(300);
            ui.clock_app.timer.start_or_pause(ui.last_mono_ms);
            ui.clock_app.tab = crate::ui::clock::ClockTab::Timer;
            ui.companion.set_response_text(
                "5-Minute Timer Running",
                "Started a 5:00 countdown in Clock. Tap below to inspect timer.",
                Some(6),
            );
            ui.status_banner = "Started 5m timer";
        }
        CompanionIntent::OpenCamera => {
            ui.companion.set_response_text("Camera Ready", "Opening Camera viewfinder.", Some(2));
            ui.navigate_to(ShellScreen::CameraApp);
            return;
        }
        CompanionIntent::OpenMusic => {
            ui.companion.set_response_text("Music Ready", "Opening Music Player.", Some(3));
            ui.navigate_to(ShellScreen::MusicApp);
            return;
        }
        CompanionIntent::OpenStore => {
            ui.companion.set_response_text("Ind Store Ready", "Opening Ind Store marketplace.", Some(4));
            ui.navigate_to(ShellScreen::StoreApp);
            return;
        }
        CompanionIntent::OpenPhone => {
            ui.companion.set_response_text("Phone Ready", "Opening Phone & Contacts.", Some(0));
            ui.navigate_to(ShellScreen::PhoneApp);
            return;
        }
        CompanionIntent::OpenCalculator => {
            ui.companion.set_response_text("Calculator Ready", "Opening Calculator.", Some(5));
            ui.navigate_to(ShellScreen::CalculatorApp);
            return;
        }
        CompanionIntent::OpenAlarms => {
            ui.clock_app.tab = crate::ui::clock::ClockTab::Alarm;
            ui.companion.set_response_text("Alarms & Clock", "Opening Clock alarms.", Some(6));
            ui.navigate_to(ShellScreen::ClockApp);
            return;
        }
        CompanionIntent::OpenMessages => {
            ui.companion.set_response_text("Messages Ready", "Opening Messages inbox.", Some(1));
            ui.navigate_to(ShellScreen::MessagesApp);
            return;
        }
        CompanionIntent::OpenActivityLog => {
            ui.companion.set_response_text("Why Explorer", "Opening on-device transparency log.", Some(11));
            ui.navigate_to(ShellScreen::WhyExplorer);
            return;
        }
        CompanionIntent::OpenSettings => {
            ui.companion.set_response_text("Settings", "Opening Settings.", Some(10));
            ui.navigate_to(ShellScreen::Settings);
            return;
        }
        CompanionIntent::PrivacyReport => {
            let msg = if ui.learner.is_collecting() {
                "Local learning active on device only. No cloud upload; inspect or clear counts below."
            } else {
                "On-device learning is paused/off. AIS action engine runs locally without network telemetry."
            };
            ui.companion.set_response_text("Privacy & AI Runtime", msg, Some(11));
            ui.status_banner = "Companion privacy summary";
        }
        CompanionIntent::HelpCapabilities | CompanionIntent::None => {
            ui.companion.set_response_text(
                "Supported On-Device Actions",
                "Try: battery status, toggle Wi-Fi, brightness up, set 5m timer, open Camera/Music/Store.",
                Some(4),
            );
            ui.status_banner = "Companion help";
        }
    }
    ui.runtime.record_why(
        ui.clock_sec as u32,
        crate::ui::app_runtime::WhyCategory::System,
        "Companion",
        ui.companion.response_title,
        "On-device assistant action",
    );
    ui.full_dirty = true;
}

fn format_companion_u8_msg<'a>(
    prefix: &'a str,
    val: u8,
    mid: &str,
    suffix: &str,
    tail: &str,
    buf: &'a mut [u8; 96],
) -> &'a str {
    let mut p = 0usize;
    for chunk in [prefix.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    let d100 = val / 100;
    let d10 = (val / 10) % 10;
    let d1 = val % 10;
    if d100 > 0 && p < buf.len() {
        buf[p] = b'0' + d100;
        p += 1;
    }
    if (d100 > 0 || d10 > 0) && p < buf.len() {
        buf[p] = b'0' + d10;
        p += 1;
    }
    if p < buf.len() {
        buf[p] = b'0' + d1;
        p += 1;
    }
    for chunk in [mid.as_bytes(), suffix.as_bytes(), tail.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    core::str::from_utf8(&buf[..p]).unwrap_or(prefix)
}

fn join_two_parts<'a>(a: &'a str, sep: &str, b: &str, buf: &'a mut [u8; 96]) -> &'a str {
    let mut p = 0usize;
    for chunk in [a.as_bytes(), sep.as_bytes(), b.as_bytes()] {
        let n = chunk.len().min(buf.len() - p);
        buf[p..p + n].copy_from_slice(&chunk[..n]);
        p += n;
    }
    core::str::from_utf8(&buf[..p]).unwrap_or(a)
}


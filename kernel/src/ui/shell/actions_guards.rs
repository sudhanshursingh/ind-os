//! Action preflight guards: lockscreen allowlist, confirmation modals, settings reset & AIS safety transitions.

#![forbid(unsafe_code)]
#![allow(unused_imports)]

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

pub(super) fn store_err_banner(err: StoreError) -> &'static str {
    match err {
        StoreError::IntegrityCorrupted => "Settings store integrity corrupted",
        StoreError::HardwareDriverPending => "Hardware driver pending",
        StoreError::MissingReadCapability
        | StoreError::MissingWriteCapability
        | StoreError::MissingAdminCapability
        | StoreError::MissingConsentCapability => "Settings permission denied",
    }
}

pub(super) fn runtime_err_banner(err: crate::ui::app_runtime::AppRuntimeError) -> &'static str {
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
pub(super) fn power_handoff_already_pending(ui: &IndosShellState) -> bool {
    ui.power_handoff_requested.is_some() || ui.pending_power_action.is_some()
}

pub(super) fn request_power_confirmation(ui: &mut IndosShellState, kind: ConfirmModalKind) {
    if power_handoff_already_pending(ui) {
        ui.status_banner = "Power handoff already requested (waiting for PSCI)";
        ui.full_dirty = true;
        return;
    }
    ui.open_confirm_modal(kind);
}

pub(super) fn apply_settings_persist_result(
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

pub(super) fn perform_settings_reset(ui: &mut IndosShellState) {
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

pub(super) fn apply_ais_mode_change(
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

pub(super) fn dispatch_modal_action(ui: &mut IndosShellState, modal: ConfirmModalKind, action: UiAction) {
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
        | UiAction::CycleRefreshRate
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
        | UiAction::ToggleTouchDebugOverlay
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
        | UiAction::BtSetView(_)
        | UiAction::BtOpenSendPicker
        | UiAction::BtSendPickedFile(_)
        | UiAction::BtAcceptIncomingTransfer
        | UiAction::BtDeclineIncomingTransfer
        | UiAction::BtCancelTransfer
        | UiAction::BtDismissTransferBanner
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

pub(super) const fn is_action_allowed_while_locked(action: UiAction) -> bool {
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
        | UiAction::CycleRefreshRate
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
        | UiAction::ToggleTouchDebugOverlay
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
        | UiAction::BtSetView(_)
        | UiAction::BtOpenSendPicker
        | UiAction::BtSendPickedFile(_)
        | UiAction::BtAcceptIncomingTransfer
        | UiAction::BtDeclineIncomingTransfer
        | UiAction::BtCancelTransfer
        | UiAction::BtDismissTransferBanner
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

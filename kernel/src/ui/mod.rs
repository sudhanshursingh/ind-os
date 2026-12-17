//! Ind OS Non-Driver System Shell & UX Subsystem (`UX-01 Visual Refinement`)
//!
//! Architectural Guarantees:
//! - Zero `unsafe` code (`#[forbid(unsafe_code)]`)
//! - Zero heap allocations (`INV-COMP-002`)
//! - Zero HAL/MMIO/SPI dependencies
//! - Official Zero Midnight default (`#080D1A`), 4-bpp geometric sans-serif typography,
//!   tonal surface layering, unified squircle app icons, and complete isolation of engineering diagnostics.

#![forbid(unsafe_code)]

pub mod a11y;
pub mod alarm;
pub mod app_runtime;
pub mod audio_service;
pub mod battery;
pub mod boot_animation;
pub mod calculator;
pub mod calendar;
pub mod camera;
pub mod clock;
pub mod companion;
pub mod components;
pub mod connectivity;
pub mod contacts;
pub mod font;
pub mod font_data;
pub mod location;
pub mod logo;
pub mod logo_data;
pub mod messages;
pub mod motion;
pub mod music;
pub mod notifications;
pub mod phone;
pub mod screenshot;
pub mod security;
pub mod settings_store;
pub mod shell;
pub mod store;
pub mod surfaces;
pub mod tokens;

pub use alarm::{
    AlarmEntry, AlarmError, AlarmFireEvent, AlarmSchedulerState, AlarmView, AlarmWakeCapability,
    ALARMS_BLOCK_BYTES, DAYS_EVERY_DAY, DAYS_WEEKDAYS, DAYS_WEEKENDS, DAY_FRI, DAY_MON, DAY_SAT,
    DAY_SUN, DAY_THU, DAY_TUE, DAY_WED, MAX_ALARMS,
};
pub use a11y::{
    build_semantic_tree, clamp_zoom, next_zoom_preset, MagnifierViewport, SemanticNode,
    SemanticRole, SemanticTree, SwitchScannerState, MAGNIFIER_MAX_PCT, MAGNIFIER_MIN_PCT,
    MAX_SEMANTIC_NODES,
};

pub use app_runtime::{
    AppClass, AppInstance, AppLifecycleState, AppManifest, AppRuntimeEngine, AppRuntimeError,
    AppSlot, NoteDocument, NotesAppState, WhyCategory, WhyEvent, WhyFilter, APP_ALL_CAPS,
    CAP_APP_LAUNCH, CAP_APP_NOTES_WRITE, CAP_APP_RECENTS, CAP_APP_SUSPEND, CAP_APP_TERMINATE,
    CAP_APP_WHY_READ, MAX_APPS, MAX_WHY_EVENTS,
};
pub use calculator::{CalcError, CalcHistoryEntry, CalcKey, CalcTab, CalculatorState};
pub use calendar::{CalEditorField, CalView, CalendarEditorDraft, CalendarError, CalendarEvent, CalendarState, CivilDate};
pub use clock::{ClockAppState, ClockTab, DateTime, TimezoneId, WallClockSource};
pub use contacts::{
    ContactEntry, ContactField, ContactGroup, ContactsError, ContactsState, ContactsView,
    CONTACTS_BLOCK_BYTES, MAX_CONTACTS,
};
pub use connectivity::{
    decode_h4_event, deserialize_netcfg_block, encode_hci_command, encode_hci_le_set_scan_enable,
    encode_hci_reset, format_mac_colon, serialize_netcfg_block, BtConfigState, BtDeviceClass,
    BtError, BtPairedDevice, BtRadioPhase, HciEvent, WifiConfigState, WifiEditorField, WifiError,
    WifiProfile, WifiRadioPhase, WifiSecurityKind, WifiView, H4_PKT_CMD, H4_PKT_EVT,
    HCI_OPCODE_LE_SET_SCAN_ENABLE, HCI_OPCODE_READ_BD_ADDR, HCI_OPCODE_RESET, MAX_BT_PAIRED,
    MAX_WIFI_PROFILES, NETCFG_BLOCK_BYTES,
};

pub use components::{PixelSurface, StatusBarData, UiConditionKind};
pub use font::{measure_str_px, AppIconKind, IconKind};
pub use notifications::{
    AisSafetyMode, ConsentReceiptEntry, NotifError, NotifPriority, NotificationEntry,
    NotificationManager, ShadeViewTab, CAP_NOTIFY_POST, CAP_NOTIFY_READ, CAP_NOTIFY_RULE_WRITE,
    CAP_QUICK_SETTINGS_WRITE,
};
pub use security::{UiSecurityHooks, UiSecuritySyncResult};
pub use settings_store::{
    AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, ConsentRecord, ConsentScope,
    DisplayRefreshRate, PersistencePosture, SettingsCategory, ShellReticleMode, SoundMode,
    StoreError, SystemSettingsStore, CAP_CONSENT_ADMIN, CAP_STORE_ADMIN, CAP_STORE_READ,
    CAP_STORE_WRITE, STORE_ALL_CAPS,
};
pub use shell::{
    tick_active_gesture, ActiveGestureKind, ConfirmModalKind, IndosShellState, LauncherCategory,
    ShellRefreshKind, ShellScreen, SystemSnapshot, UiAction, UiRole, UiTarget, EDGE_SWIPE_ZONE_PX,
    GESTURE_HOLD_RECENTS_MS, MAX_UI_TARGETS, PANEL_DISMISS_THRESHOLD_PX,
};
pub use audio_service::{
    synthesize_tone_frame_s16_le, AudioClientKind, AudioCompletionEvent, AudioError,
    AudioFocusPriority, AudioHardwarePath, AudioPlaybackState, AudioServiceSnapshot,
    AudioServiceState, AudioSession, RingtoneId, AUDIO_RING_PCM_SAMPLES,
};
pub use battery::{
    build_battery_snapshot, format_battery_badge, BatteryAlertLevel, BatteryChargingState,
    BatteryHealth, BatteryStatusSnapshot, ChargingSource, BATTERY_CRITICAL_PCT, BATTERY_LOW_PCT,
};
pub use camera::{
    format_unique_camera_filename, CameraError, CameraFacing, CameraHwSnapshot, CameraMediaEntry,
    CameraMode, CameraStage, CameraState, CAM_BLOCK_BYTES, CAM_THUMB_H, CAM_THUMB_LEN, CAM_THUMB_W,
    FlashMode, MAX_CAMERA_ENTRIES,
};
pub use location::{
    format_microdeg, LocationAppId, LocationAuditEntry, LocationError, LocationFixSample,
    LocationFixState, LocationHardwareStatus, LocationMode, LocationProviderKind, LocationState,
    LOC_BLOCK_BYTES,
};
pub use messages::{
    MessagesAppState, MessagesView, MsgDeliveryState, MsgField, SmsMessageRecord, MAX_MESSAGES,
    MSGS_BLOCK_BYTES,
};
pub use music::{
    MusicPlayerState, MusicPlaylistFilter, MusicTab, MusicTrack, RepeatMode, TrackFormat,
    MAX_MUSIC_TRACKS, MUSIC_BLOCK_BYTES,
};
pub use phone::{
    CallDirection, CallLogEntry, PhoneAppState, PhoneTab, CALLS_BLOCK_BYTES, MAX_CALL_LOG,
};
pub use screenshot::{
    encode_bmp24_from_reader, encode_qoi_from_reader, format_unique_filename,
    sample_thumbnail_rgb565, ScreenshotEntry, ScreenshotError, ScreenshotFormat,
    ScreenshotSaveLocation, ScreenshotShortcut, ScreenshotState, MAX_SCREENSHOTS, SHOTS_BLOCK_BYTES,
    THUMB_H, THUMB_LEN, THUMB_W,
};
pub use store::{
    IndStoreState, InstallVerifyError, StorePackageEntry, StoreTab, IPK_PERM_AUDIO,
    IPK_PERM_CAMERA, IPK_PERM_LOCATION, IPK_PERM_NETWORK, IPK_PERM_STORAGE, MAX_STORE_PACKAGES,
    STORE_BLOCK_BYTES,
};
pub use boot_animation::{
    render_boot_frame, render_early_zero_splash, BootAct, BootAnimationState,
    ACT1_ZERO_END_MS, ACT2_AWAKENING_END_MS, ACT3_CREATION_END_MS, ACT4_INFINITY_END_MS,
    ACT5_ARRIVAL_END_MS, BOOT_FRAME_INTERVAL_MS, TOTAL_BOOT_ANIM_MS,
};
pub use logo::{
    draw_indos_logo_native, draw_indos_logo_scaled, draw_indos_wordmark, BRAND_BG_BOOT,
    BRAND_BLUE, BRAND_CYAN, BRAND_GOLD, BRAND_ORANGE, BRAND_TEAL, BRAND_WORDMARK_WHITE,
};
pub use tokens::{
    LocaleId, TextScale, ThemeId, ThemePalette, HANOIP_HEIGHT, HANOIP_WIDTH, NAV_BAR_H,
    NAV_BAR_Y, PUNCH_HOLE_X0, PUNCH_HOLE_X1, STATUS_BAR_H, TOK_MOTION_DURATION_MS,
    TOUCH_TARGET_MIN_H,
};

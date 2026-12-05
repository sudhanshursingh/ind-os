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
pub mod app_runtime;
pub mod boot_animation;
pub mod calculator;
pub mod calendar;
pub mod clock;
pub mod components;
pub mod connectivity;
pub mod contacts;
pub mod font;
pub mod font_data;
pub mod logo;
pub mod logo_data;
pub mod notifications;
pub mod security;
pub mod settings_store;
pub mod shell;
pub mod tokens;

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

pub use components::{PixelSurface, UiConditionKind};
pub use font::{measure_str_px, AppIconKind, IconKind};
pub use notifications::{
    AisSafetyMode, ConsentReceiptEntry, NotifError, NotifPriority, NotificationEntry,
    NotificationManager, ShadeViewTab, CAP_NOTIFY_POST, CAP_NOTIFY_READ, CAP_NOTIFY_RULE_WRITE,
    CAP_QUICK_SETTINGS_WRITE,
};
pub use security::{UiSecurityHooks, UiSecuritySyncResult};
pub use settings_store::{
    AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, ConsentRecord, ConsentScope,
    PersistencePosture, SettingsCategory, ShellReticleMode, SoundMode, StoreError,
    SystemSettingsStore, CAP_CONSENT_ADMIN, CAP_STORE_ADMIN, CAP_STORE_READ, CAP_STORE_WRITE,
    STORE_ALL_CAPS,
};
pub use shell::{
    tick_active_gesture, ActiveGestureKind, ConfirmModalKind, IndosShellState, LauncherCategory,
    ShellRefreshKind, ShellScreen, SystemSnapshot, UiAction, UiRole, UiTarget, EDGE_SWIPE_ZONE_PX,
    GESTURE_HOLD_RECENTS_MS, MAX_UI_TARGETS, PANEL_DISMISS_THRESHOLD_PX,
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

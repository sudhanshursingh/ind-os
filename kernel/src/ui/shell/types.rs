//! Shared constants, enums, snapshot telemetry, and action types for the Ind OS System Shell.

use crate::ui::app_runtime::AppSlot;
use crate::ui::calculator::{CalcKey, CalcTab};
use crate::ui::calendar::{CalEditorField, CalView, CivilDate};
use crate::ui::clock::{ClockTab, WallClockSource};
use crate::ui::contacts::{ContactField, ContactGroup};
use crate::ui::connectivity::WifiEditorField;
use crate::ui::font::AppIconKind;
use crate::ui::notifications::ShadeViewTab;
use crate::ui::settings_store::{
    AudioOutputRoute, AudioStreamKind, ConsentScope, SettingsCategory, SoundMode,
};
use crate::ui::tokens::{
    LocaleId, ThemeId, HANOIP_HEIGHT, HANOIP_WIDTH, STATUS_BAR_H,
};

pub const MAX_UI_TARGETS: usize = 80;
pub const LAUNCHER_QUERY_CAP: usize = 20;
pub const NAV_STACK_DEPTH: usize = 16;
pub const TOUCH_TRACE_CAP: usize = 48;
pub const UX_SWIPE_THRESHOLD_PX: u32 = 96;
pub const PANEL_DISMISS_THRESHOLD_PX: u32 = 112;
pub const EDGE_SWIPE_ZONE_PX: u32 = 36;
pub const CURVED_EDGE_DEADBAND_PX: u32 = 0;
pub const GESTURE_HOLD_RECENTS_MS: u64 = 240;
pub const TAP_DRAG_SLOP_PX: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveGestureKind {
    None,
    BottomNav,
    EdgeBackLeft,
    EdgeBackRight,
    TopShade,
    PanelDismiss,
    SurfaceControl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellScreen {
    Home,
    AppLauncher,
    QuickSettings,
    Notifications,
    Settings,
    Recents,
    NotesApp,
    WhyExplorer,
    AboutDevice,
    HardwareDiagnostics,
    DisplayTest,
    TouchTest,
    ClockApp,
    CalculatorApp,
    CalendarApp,
    ContactsApp,
    MusicApp,
    PhoneApp,
    MessagesApp,
    StoreApp,
    CameraApp,
    Screenshots,
    LockScreen,
    PowerOptions,
    Companion,
}

impl ShellScreen {
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::AppLauncher => "Apps",
            Self::QuickSettings => "Controls",
            Self::Notifications => "Notifs",
            Self::Settings => "Settings",
            Self::Recents => "Recents",
            Self::NotesApp => "Notes",
            Self::WhyExplorer => "Why",
            Self::AboutDevice => "Sys Info",
            Self::HardwareDiagnostics => "Diagnostics",
            Self::DisplayTest => "Display",
            Self::TouchTest => "Touch",
            Self::ClockApp => "Clock",
            Self::CalculatorApp => "Calc",
            Self::CalendarApp => "Cal",
            Self::ContactsApp => "Contacts",
            Self::MusicApp => "Music",
            Self::PhoneApp => "Phone",
            Self::MessagesApp => "Messages",
            Self::StoreApp => "Ind Store",
            Self::CameraApp => "Camera",
            Self::Screenshots => "Shots",
            Self::LockScreen => "Lock",
            Self::PowerOptions => "Power",
            Self::Companion => "Companion",
        }
    }

    pub const fn title(self, locale: LocaleId) -> &'static str {
        match (locale, self) {
            (LocaleId::Hindi, Self::Home) => "मुख्य",
            (LocaleId::Hindi, Self::AppLauncher) => "अनुप्रयोग",
            (LocaleId::Hindi, Self::QuickSettings) => "त्वरित",
            (LocaleId::Hindi, Self::Notifications) => "सूचना",
            (LocaleId::Hindi, Self::Settings) => "व्यवस्था",
            (LocaleId::Hindi, Self::Recents) => "हाल ही",
            (LocaleId::Hindi, Self::NotesApp) => "टिप्पणी",
            (LocaleId::Hindi, Self::WhyExplorer) => "क्यों विवरण",
            (LocaleId::Hindi, Self::AboutDevice) => "सिस्टम जानकारी",
            (LocaleId::Hindi, Self::HardwareDiagnostics) => "डेवलपर निदान",
            (LocaleId::Hindi, Self::DisplayTest) => "डिस्प्ले लैब",
            (LocaleId::Hindi, Self::TouchTest) => "स्पर्श कैनवास",
            (LocaleId::Hindi, Self::ClockApp) => "घड़ी",
            (LocaleId::Hindi, Self::CalculatorApp) => "कैलकुलेटर",
            (LocaleId::Hindi, Self::CalendarApp) => "कैलेंडर",
            (LocaleId::Hindi, Self::ContactsApp) => "संपर्क",
            (LocaleId::Hindi, Self::MusicApp) => "संगीत",
            (LocaleId::Hindi, Self::PhoneApp) => "फ़ोन",
            (LocaleId::Hindi, Self::MessagesApp) => "संदेश",
            (LocaleId::Hindi, Self::StoreApp) => "इंड स्टोर",
            (LocaleId::Hindi, Self::CameraApp) => "कैमरा",
            (LocaleId::Hindi, Self::Screenshots) => "स्क्रीनशॉट",
            (LocaleId::Hindi, Self::LockScreen) => "लॉक स्क्रीन",
            (LocaleId::Hindi, Self::PowerOptions) => "पावर विकल्प",
            (LocaleId::Hindi, Self::Companion) => "साथी",
            (LocaleId::Tamil, Self::Home) => "முகப்பு",
            (LocaleId::Tamil, Self::AppLauncher) => "செயலிகள்",
            (LocaleId::Tamil, Self::QuickSettings) => "விரைவு",
            (LocaleId::Tamil, Self::Notifications) => "அறிவிப்புகள்",
            (LocaleId::Tamil, Self::Settings) => "அமைப்பு",
            (LocaleId::Tamil, Self::Recents) => "சமீபம்",
            (LocaleId::Tamil, Self::NotesApp) => "குறிப்புகள்",
            (LocaleId::Tamil, Self::WhyExplorer) => "ஏன் விளக்கம்",
            (LocaleId::Tamil, Self::AboutDevice) => "கணினி தகவல்",
            (LocaleId::Tamil, Self::HardwareDiagnostics) => "வளர்ப்பாளர் ஆய்வு",
            (LocaleId::Tamil, Self::DisplayTest) => "திரை சோதனை",
            (LocaleId::Tamil, Self::TouchTest) => "தொடு களம்",
            (LocaleId::Tamil, Self::ClockApp) => "கடிகாரம்",
            (LocaleId::Tamil, Self::CalculatorApp) => "கணிப்பான்",
            (LocaleId::Tamil, Self::CalendarApp) => "நாட்காட்டி",
            (LocaleId::Tamil, Self::ContactsApp) => "தொடர்புகள்",
            (LocaleId::Tamil, Self::MusicApp) => "இசை",
            (LocaleId::Tamil, Self::PhoneApp) => "தொலைபேசி",
            (LocaleId::Tamil, Self::MessagesApp) => "செய்திகள்",
            (LocaleId::Tamil, Self::StoreApp) => "இந்த் ஸ்டோர்",
            (LocaleId::Tamil, Self::CameraApp) => "கேமரா",
            (LocaleId::Tamil, Self::Screenshots) => "திரைப்படம்",
            (LocaleId::Tamil, Self::LockScreen) => "பூட்டு திரை",
            (LocaleId::Tamil, Self::PowerOptions) => "சக்தி நிலை",
            (LocaleId::Tamil, Self::Companion) => "துணைவர்",
            (_, Self::Home) => "Ind OS",
            (_, Self::AppLauncher) => "Applications",
            (_, Self::QuickSettings) => "Quick Settings",
            (_, Self::Notifications) => "Notifications",
            (_, Self::Settings) => "Settings",
            (_, Self::Recents) => "Recent Apps",
            (_, Self::NotesApp) => "Notes",
            (_, Self::WhyExplorer) => "Why Explorer",
            (_, Self::AboutDevice) => "System Information",
            (_, Self::HardwareDiagnostics) => "Developer Diagnostics",
            (_, Self::DisplayTest) => "Display Lab",
            (_, Self::TouchTest) => "Touch Canvas",
            (_, Self::ClockApp) => "Clock",
            (_, Self::CalculatorApp) => "Calculator",
            (_, Self::CalendarApp) => "Calendar",
            (_, Self::ContactsApp) => "Contacts",
            (_, Self::MusicApp) => "Music",
            (_, Self::PhoneApp) => "Phone",
            (_, Self::MessagesApp) => "Messages",
            (_, Self::StoreApp) => "Ind Store",
            (_, Self::CameraApp) => "Camera",
            (_, Self::Screenshots) => "Screenshots",
            (_, Self::LockScreen) => "Lock Screen",
            (_, Self::PowerOptions) => "Power & Restart",
            (_, Self::Companion) => "Ind Companion",
        }
    }
}

pub const ALL_SHELL_SCREENS: [ShellScreen; 25] = [
    ShellScreen::Home,
    ShellScreen::AppLauncher,
    ShellScreen::QuickSettings,
    ShellScreen::Notifications,
    ShellScreen::Settings,
    ShellScreen::Recents,
    ShellScreen::NotesApp,
    ShellScreen::WhyExplorer,
    ShellScreen::AboutDevice,
    ShellScreen::HardwareDiagnostics,
    ShellScreen::DisplayTest,
    ShellScreen::TouchTest,
    ShellScreen::ClockApp,
    ShellScreen::CalculatorApp,
    ShellScreen::CalendarApp,
    ShellScreen::ContactsApp,
    ShellScreen::MusicApp,
    ShellScreen::PhoneApp,
    ShellScreen::MessagesApp,
    ShellScreen::StoreApp,
    ShellScreen::CameraApp,
    ShellScreen::Screenshots,
    ShellScreen::LockScreen,
    ShellScreen::PowerOptions,
    ShellScreen::Companion,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmModalKind {
    RestartDevice,
    ShutdownDevice,
    AisLockdown,
    ResetSettings,
}

impl ConfirmModalKind {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::RestartDevice => "Restart Confirmation",
            Self::ShutdownDevice => "Shutdown Confirmation",
            Self::AisLockdown => "AIS Safety Confirmation",
            Self::ResetSettings => "Factory Defaults Confirmation",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::RestartDevice => "Restart Ind OS?",
            Self::ShutdownDevice => "Shut Down Ind OS?",
            Self::AisLockdown => "Engage AIS Kill Switch?",
            Self::ResetSettings => "Restore Default Settings?",
        }
    }

    pub const fn body_lines(self) -> (&'static str, &'static str) {
        match self {
            Self::RestartDevice => (
                "Flushes IndFS WAL if active, then hands off to PSCI warm reset.",
                "RAM-only session edits will be cleared when power drops.",
            ),
            Self::ShutdownDevice => (
                "Flushes IndFS WAL if active, then requests PSCI system power-off.",
                "Physical power-off completes only when firmware PSCI executes.",
            ),
            Self::AisLockdown => (
                "Disables all advisory AI execution and revokes AIS consent.",
                "You can restore AIS later in Quick Settings or Privacy.",
            ),
            Self::ResetSettings => (
                "Restores default appearance, time, and audio preferences.",
                "Existing AIS Kill Switch safety posture stays preserved.",
            ),
        }
    }

    pub const fn confirm_label(self) -> &'static str {
        match self {
            Self::RestartDevice => "Confirm Restart",
            Self::ShutdownDevice => "Confirm Power Off",
            Self::AisLockdown => "Engage Kill Switch",
            Self::ResetSettings => "Restore Defaults",
        }
    }

    pub const fn is_destructive(self) -> bool {
        matches!(self, Self::ShutdownDevice | Self::AisLockdown | Self::ResetSettings)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    OpenScreen(ShellScreen),
    OpenApp(AppSlot),
    NavBack,
    NavHome,
    ToggleLauncher,
    CycleTheme,
    SelectTheme(ThemeId),
    CycleTextScale,
    CycleRefreshRate,
    CycleLocale,
    ToggleReticle,
    ToggleReducedMotion,
    SetSettingsCategory(SettingsCategory),
    ToggleHighContrast,
    CycleMagnifier,
    ToggleSwitchAccess,
    ToggleConsent(ConsentScope),
    VerifySettingsIntegrity,
    ResetSettingsDefaults,
    RestartDevice,
    ShutdownDevice,
    SetShadeTab(ShadeViewTab),
    ToggleDnd,
    ToggleNotifGrouping,
    CycleAisMode,
    ToggleAisKillSwitch,
    MarkNotifRead(u32),
    DismissNotif(u32),
    ClearAllNotifs,
    DismissReceipt(u32),
    ToggleAppPin(AppSlot),
    SuspendApp(AppSlot),
    CloseRecentsTask(AppSlot),
    ClearUnpinnedTasks,
    SimulateAppFault(AppSlot),
    NoteInsert(&'static str),
    NoteBackspace,
    NoteClear,
    NoteSave,
    NoteNextDoc,
    CycleWhyFilter,
    ReprobeTouchIc,
    NextDisplayPattern,
    PrevDisplayPattern,
    ClearTouchPad,
    ToggleTouchDebugOverlay,
    TouchCanvasSample,
    CycleTimezone,
    ToggleClock24h,
    SetClockTab(ClockTab),
    AdjustWallTimeSec(i64),
    SyncHardwareRtc,
    ClockStopwatchToggle,
    ClockStopwatchLap,
    ClockStopwatchReset,
    ClockTimerAdjustSec(i32),
    ClockTimerToggle,
    ClockTimerReset,
    ClockTimerDismiss,
    SetCalcTab(CalcTab),
    CalcPress(CalcKey),
    CalcClearHistory,
    SetCalView(CalView),
    CalStepPeriod(i32),
    CalSelectDate(CivilDate),
    CalGoToday,
    CalNewEvent,
    CalOpenDetail(u32),
    CalEditEvent(u32),
    CalDeleteEvent(u32),
    CalSetEditorField(CalEditorField),
    CalEditorAppend(&'static str),
    CalEditorBackspace,
    CalEditorClearField,
    CalEditorShiftStartSec(i64),
    CalEditorShiftEndSec(i64),
    CalEditorCycleReminder,
    CalEditorSave,
    CalEditorCancel,
    LauncherOpenSearch,
    LauncherToggleSearch,
    LauncherSetCategory(LauncherCategory),
    LauncherSearchChar(u8),
    LauncherSearchBackspace,
    LauncherSearchClear,
    TextKeyChar(u8),
    TextKeyBackspace,
    TextKeyClear,
    TextKeyToggleSymbols,
    TextKeyDone,
    ContactsToggleSearch,
    ContactsSearchClear,
    ContactsSetGroup(ContactGroup),
    ContactsToggleFavFilter,
    ContactsStepPage(i8),
    ContactsNew,
    ContactsOpenDetail(u32),
    ContactsEdit(u32),
    ContactsDelete(u32),
    ContactsToggleFavorite(u32),
    ContactsSetField(ContactField),
    ContactsCycleDraftGroup,
    ContactsToggleDraftFav,
    ContactsSaveDraft,
    ContactsCancelEdit,
    ContactsCloseSubView,
    ContactsOpenVcf,
    ContactsExportSingleVcf(u32),
    ContactsExportAllVcf,
    ContactsImportSampleVcf,
    ContactsRoundtripVcf,
    SetShadeExpanded(bool),
    ToggleSilentMode,
    StepVolume(i8),
    StepBrightness(i8),
    ApplyBrightnessBar,
    ToggleDiagUfsPage,
    OpenSettingsCategory(SettingsCategory),
    WifiToggleRadio,
    WifiScanNow,
    WifiOpenAddProfile,
    WifiCancelAddProfile,
    WifiSetField(WifiEditorField),
    WifiCycleSecurity,
    WifiToggleAutoConnect,
    WifiSaveProfile,
    WifiAttemptConnect(u32),
    WifiDisconnect(u32),
    WifiSelectScannedAp(usize),
    WifiDeleteProfile(u32),
    BtToggleRadio,
    BtScanNow,
    BtToggleDiscoverable,
    BtVerifyHciCodec,
    BtAttemptConnect(u32),
    BtDisconnect(u32),
    BtPairScanned(usize),
    BtUnpairDevice(u32),
    BtSetView(crate::ui::connectivity::BtSettingsView),
    BtOpenSendPicker,
    BtSendPickedFile(usize),
    BtAcceptIncomingTransfer,
    BtDeclineIncomingTransfer,
    BtCancelTransfer,
    BtDismissTransferBanner,
    StepStreamVolume(AudioStreamKind, i8),
    SetSoundMode(SoundMode),
    SelectAudioRoute(AudioOutputRoute),
    TestAudioChime,
    RefreshBatteryStatus,
    AlarmOpenNew,
    AlarmOpenEdit(u32),
    AlarmToggleEnabled(u32),
    AlarmDelete(u32),
    AlarmStepPage(i8),
    AlarmAdjustHour(i8),
    AlarmAdjustMin(i8),
    AlarmToggleDay(u8),
    AlarmCycleLabel,
    AlarmToggleLabelKeyboard,
    AlarmCycleRingtone,
    AlarmCycleSnooze,
    AlarmSaveDraft,
    AlarmCancelEdit,
    AlarmSnoozeRinging,
    AlarmDismissRinging,
    CaptureScreenshotQuick,
    CaptureScreenshotNow,
    ScreenshotCycleFormat,
    ScreenshotCycleLocation,
    ScreenshotToggleNotify,
    ScreenshotTogglePreview,
    ScreenshotCycleShortcut,
    ScreenshotOpenGallery,
    ScreenshotSelectEntry(u32),
    ScreenshotDeleteEntry(u32),
    LocationToggleMaster,
    LocationCycleMode,
    LocationToggleAppPerm(crate::ui::location::LocationAppId),
    LocationRequestProbeFix,
    MusicSetTab(crate::ui::music::MusicTab),
    MusicPlayPause,
    MusicStop,
    MusicNext,
    MusicPrev,
    MusicSelectTrack(u32),
    MusicToggleFavorite,
    MusicCycleRepeat,
    MusicToggleShuffle,
    MusicCyclePlaylist,
    MusicScanMedia,
    PhoneSetTab(crate::ui::phone::PhoneTab),
    PhoneDialDigit(u8),
    PhoneDialBackspace,
    PhoneDialClear,
    PhoneDialCall,
    PhoneCallLogIdx(usize),
    PhoneEndCall,
    PhoneToggleMute,
    PhoneToggleSpeaker,
    PhoneClearLog,
    MsgOpenCompose,
    MsgOpenThread(usize),
    MsgBackToThreads,
    MsgSetField(crate::ui::messages::MsgField),
    MsgSendDraft,
    MsgSimulateIncomingSample,
    MsgDeleteThread,
    StoreSetTab(crate::ui::store::StoreTab),
    StoreSelectPkg(usize),
    StoreBeginInstall(usize),
    StoreTogglePendingPerm(u16),
    StoreConfirmInstall,
    StoreCancelPrompt,
    StoreUninstallPkg(usize),
    StoreLaunchPkg(usize),
    StoreToggleInstalledPerm(usize, u16),
    StoreTestTamperReject,
    CameraSetMode(crate::ui::camera::CameraMode),
    CameraToggleFacing,
    CameraCycleFlash,
    CameraStepZoom,
    CameraToggleGrid,
    CameraToggleGeotag,
    CameraCapturePhoto,
    CameraToggleRecordVideo,
    CameraCaptureDiagnosticPattern,
    CameraSelectEntry(u32),
    CameraDeleteEntry(u32),
    CameraProbeHardware,
    CameraSetZoom(u16),
    OpenCompanion,
    CompanionPreset(usize),
    CompanionToggleKeyboard,
    CompanionKeyChar(u8),
    CompanionBackspace,
    CompanionSubmit,
    CompanionClear,
    CompanionRunFollowUp,
    LearnerToggleEnable,
    LearnerTogglePause,
    LearnerClearAll,
    CalcMemoryOp(u8),
    MusicSeekDelta(i32),
    StoreOpenDetail(usize),
    StoreSetCategory(crate::ui::store::StoreCategory),
    StoreToggleSecurity,
    StoreToggleSearch,
    StoreSearchChar(u8),
    StoreSearchBackspace,
    StoreSearchClear,
    PhoneSelectContactIdx(usize),
    ShowUnavailable(&'static str),
    LockDevice,
    UnlockDevice,
    OpenConfirmModal(ConfirmModalKind),
    ConfirmModalAccept,
    DismissConfirmModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherCategory {
    All,
    Everyday,
    System,
    Utilities,
}

impl LauncherCategory {
    pub const ALL: [Self; 4] = [Self::All, Self::Everyday, Self::System, Self::Utilities];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Everyday => "Everyday",
            Self::System => "System",
            Self::Utilities => "Utilities",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LauncherAppEntry {
    pub title: &'static str,
    pub short_label: &'static str,
    pub subtitle: &'static str,
    pub keywords: &'static str,
    pub category: LauncherCategory,
    pub icon: AppIconKind,
    pub action: UiAction,
    pub badge_slot: Option<AppSlot>,
}

pub const LAUNCHER_CATALOG_LEN: usize = 19;
pub const LAUNCHER_CATALOG: [LauncherAppEntry; LAUNCHER_CATALOG_LEN] = [
    LauncherAppEntry {
        title: "Clock",
        short_label: "Clock",
        subtitle: "Time, stopwatch & countdown timer",
        keywords: "clock time alarm timer stopwatch world",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Clock,
        action: UiAction::OpenApp(AppSlot::Clock),
        badge_slot: Some(AppSlot::Clock),
    },
    LauncherAppEntry {
        title: "Calendar",
        short_label: "Calendar",
        subtitle: "Events, agenda & schedule reminders",
        keywords: "calendar event date schedule month week agenda",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Calendar,
        action: UiAction::OpenApp(AppSlot::Calendar),
        badge_slot: Some(AppSlot::Calendar),
    },
    LauncherAppEntry {
        title: "Calculator",
        short_label: "Calculator",
        subtitle: "Standard, scientific & rolling history",
        keywords: "calculator math scientific sin cos log numbers",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Calculator,
        action: UiAction::OpenApp(AppSlot::Calculator),
        badge_slot: Some(AppSlot::Calculator),
    },
    LauncherAppEntry {
        title: "Contacts",
        short_label: "Contacts",
        subtitle: "People, groups & .vcf address book",
        keywords: "contacts phone people email address vcf card groups",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Contacts,
        action: UiAction::OpenApp(AppSlot::Contacts),
        badge_slot: Some(AppSlot::Contacts),
    },
    LauncherAppEntry {
        title: "Notes",
        short_label: "Notes",
        subtitle: "Personal scratchpad & saved memos",
        keywords: "notes memo write text checklist scratchpad",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Notes,
        action: UiAction::OpenApp(AppSlot::Notes),
        badge_slot: Some(AppSlot::Notes),
    },
    LauncherAppEntry {
        title: "Music",
        short_label: "Music",
        subtitle: "Native WAV/FLAC audio & playlists",
        keywords: "music audio song player wav flac playlist",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Music,
        action: UiAction::OpenApp(AppSlot::Music),
        badge_slot: Some(AppSlot::Music),
    },
    LauncherAppEntry {
        title: "Phone",
        short_label: "Phone",
        subtitle: "Dialer keypad, call log & voice",
        keywords: "phone dialer call voice sim modem keypad",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Phone,
        action: UiAction::OpenApp(AppSlot::Phone),
        badge_slot: Some(AppSlot::Phone),
    },
    LauncherAppEntry {
        title: "Messages",
        short_label: "Messages",
        subtitle: "SMS threads & messaging",
        keywords: "messages sms text chat inbox compose thread",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Messages,
        action: UiAction::OpenApp(AppSlot::Messages),
        badge_slot: Some(AppSlot::Messages),
    },
    LauncherAppEntry {
        title: "Ind Store",
        short_label: "Ind Store",
        subtitle: "Signed native apps & permission control",
        keywords: "ind store apps packages install ipk market",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::IndStore,
        action: UiAction::OpenApp(AppSlot::IndStore),
        badge_slot: Some(AppSlot::IndStore),
    },
    LauncherAppEntry {
        title: "Camera",
        short_label: "Camera",
        subtitle: "Photo, video, flash & gallery",
        keywords: "camera photo video flash shutter lens gallery",
        category: LauncherCategory::Everyday,
        icon: AppIconKind::Camera,
        action: UiAction::OpenApp(AppSlot::Camera),
        badge_slot: Some(AppSlot::Camera),
    },
    LauncherAppEntry {
        title: "Settings",
        short_label: "Settings",
        subtitle: "Appearance, privacy, time & storage",
        keywords: "settings theme privacy timezone language storage",
        category: LauncherCategory::System,
        icon: AppIconKind::Settings,
        action: UiAction::OpenScreen(ShellScreen::Settings),
        badge_slot: Some(AppSlot::Settings),
    },
    LauncherAppEntry {
        title: "Quick Controls",
        short_label: "Controls",
        subtitle: "Theme, alerts, text size & AI toggle",
        keywords: "quick controls settings dnd theme ais safety",
        category: LauncherCategory::System,
        icon: AppIconKind::QuickSettings,
        action: UiAction::OpenScreen(ShellScreen::QuickSettings),
        badge_slot: None,
    },
    LauncherAppEntry {
        title: "Notifications",
        short_label: "Notifications",
        subtitle: "Inbox alerts & active reminders",
        keywords: "notifications alerts inbox reminders dnd",
        category: LauncherCategory::System,
        icon: AppIconKind::Notifications,
        action: UiAction::OpenScreen(ShellScreen::Notifications),
        badge_slot: Some(AppSlot::Notifications),
    },
    LauncherAppEntry {
        title: "Why Explorer",
        short_label: "Why Explorer",
        subtitle: "System decisions & permission timeline",
        keywords: "why explorer audit privacy transparency activity",
        category: LauncherCategory::System,
        icon: AppIconKind::WhyExplorer,
        action: UiAction::OpenApp(AppSlot::WhyExplorer),
        badge_slot: Some(AppSlot::WhyExplorer),
    },
    LauncherAppEntry {
        title: "Recent Apps",
        short_label: "Recent Apps",
        subtitle: "Switch, pin or close open tasks",
        keywords: "recents recent apps tasks switcher background",
        category: LauncherCategory::System,
        icon: AppIconKind::Recents,
        action: UiAction::OpenScreen(ShellScreen::Recents),
        badge_slot: None,
    },
    LauncherAppEntry {
        title: "System Information",
        short_label: "System Info",
        subtitle: "Device telemetry, storage & build info",
        keywords: "about indos device system info moto g60 build telemetry",
        category: LauncherCategory::System,
        icon: AppIconKind::AboutIndOs,
        action: UiAction::OpenScreen(ShellScreen::AboutDevice),
        badge_slot: Some(AppSlot::AboutDevice),
    },
    LauncherAppEntry {
        title: "Display Lab",
        short_label: "Display Lab",
        subtitle: "Panel calibration & test patterns",
        keywords: "display lab screen pattern calibration color",
        category: LauncherCategory::Utilities,
        icon: AppIconKind::DisplayLab,
        action: UiAction::OpenScreen(ShellScreen::DisplayTest),
        badge_slot: Some(AppSlot::DisplayLab),
    },
    LauncherAppEntry {
        title: "Touch Canvas",
        short_label: "Touch",
        subtitle: "Capacitive touch response pad",
        keywords: "touch canvas digitizer trace probe calibration",
        category: LauncherCategory::Utilities,
        icon: AppIconKind::TouchLab,
        action: UiAction::OpenScreen(ShellScreen::TouchTest),
        badge_slot: Some(AppSlot::TouchStudio),
    },
    LauncherAppEntry {
        title: "Developer Diagnostics",
        short_label: "Diagnostics",
        subtitle: "Hardware state & bus summary",
        keywords: "diagnostics developer hardware probes telemetry",
        category: LauncherCategory::Utilities,
        icon: AppIconKind::Diagnostics,
        action: UiAction::OpenScreen(ShellScreen::HardwareDiagnostics),
        badge_slot: Some(AppSlot::Diagnostics),
    },
];

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.len() > hb.len() {
        return false;
    }
    let mut i = 0usize;
    while i + nb.len() <= hb.len() {
        let mut j = 0usize;
        while j < nb.len() {
            let a = hb[i + j].to_ascii_lowercase();
            let b = nb[j].to_ascii_lowercase();
            if a != b {
                break;
            }
            j += 1;
        }
        if j == nb.len() {
            return true;
        }
        i += 1;
    }
    false
}

pub fn filter_launcher_catalog(
    category: LauncherCategory,
    query: &str,
    out_indices: &mut [usize; LAUNCHER_CATALOG_LEN],
) -> usize {
    let q = query.trim();
    let mut cnt = 0usize;
    for (idx, entry) in LAUNCHER_CATALOG.iter().enumerate() {
        if category != LauncherCategory::All && entry.category != category {
            continue;
        }
        if !q.is_empty()
            && !contains_ignore_ascii_case(entry.title, q)
            && !contains_ignore_ascii_case(entry.short_label, q)
            && !contains_ignore_ascii_case(entry.keywords, q)
        {
            continue;
        }
        out_indices[cnt] = idx;
        cnt += 1;
    }
    cnt
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiRole {
    StatusBarPull,
    NavBackBtn,
    NavHomeBtn,
    NavAppsBtn,
    PrimaryCard,
    SecondaryCard,
    ActionBtn,
    UnavailableBtn,
    CanvasSurface,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiTarget {
    pub id: u8,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub label: &'static str,
    pub role: UiRole,
    pub action: UiAction,
}

impl UiTarget {
    pub const fn contains(self, px: u32, py: u32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub const fn contains_padded(self, px: u32, py: u32, pad: u32) -> bool {
        px >= self.x.saturating_sub(pad)
            && px < self.x.saturating_add(self.w).saturating_add(pad)
            && py >= self.y.saturating_sub(pad)
            && py < self.y.saturating_add(self.h).saturating_add(pad)
    }

    pub const fn center(self) -> (u32, u32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerInputKind {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl DirtyRect {
    pub const FULL: Self = Self {
        x: 0,
        y: 0,
        w: HANOIP_WIDTH,
        h: HANOIP_HEIGHT,
    };

    pub const STATUS_BAR: Self = Self {
        x: 0,
        y: 0,
        w: HANOIP_WIDTH,
        h: STATUS_BAR_H,
    };

    pub const fn union(self, other: Self) -> Self {
        let x0 = if self.x < other.x { self.x } else { other.x };
        let y0 = if self.y < other.y { self.y } else { other.y };
        let x1_a = self.x.saturating_add(self.w);
        let x1_b = other.x.saturating_add(other.w);
        let y1_a = self.y.saturating_add(self.h);
        let y1_b = other.y.saturating_add(other.h);
        let x1 = if x1_a > x1_b { x1_a } else { x1_b };
        let y1 = if y1_a > y1_b { y1_a } else { y1_b };
        Self {
            x: x0,
            y: y0,
            w: x1.saturating_sub(x0),
            h: y1.saturating_sub(y0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellRefreshKind {
    None,
    Region(DirtyRect),
    FullFrame,
}

/// Pure read-only hardware/system snapshot supplied by platform layer into UI.
#[derive(Debug, Clone, Copy)]
pub struct SystemSnapshot {
    pub build_hash: &'static str,
    pub fw_sha_short: &'static str,
    pub uptime_sec: u32,
    pub timer_live: bool,
    pub cntfrq_hz: u64,
    pub total_ram_mb: u64,
    pub irq_ticks: u64,
    pub gic_live: bool,
    pub display_verified: bool,
    pub dsi_mode: &'static str,
    pub display_hw_hz: u16,
    pub display_vsync_us: u32,
    pub display_v_total: u16,
    pub display_dfps_capable: bool,
    pub ufs_probed_ok: bool,
    pub ufs_data_live: bool,
    pub ufs_ro_guard: bool,
    pub ufs_rw_persistent: bool,
    pub ufs_ownership_label: &'static str,
    pub ufs_persist_lun: u8,
    pub ufs_persist_start_lba: u64,
    pub ufs_persist_blocks: u64,
    pub ufs_persist_part_name: [u8; 36],
    pub ufs_persist_part_name_len: usize,
    pub ufs_persist_writes: u32,
    pub ufs_persist_syncs: u32,
    pub ufs_blocked_writes: u32,
    pub ufs_persist_boot_count: u64,
    pub ufs_persist_note: &'static str,
    pub persist_mounted: bool,
    pub persist_restored_existing: bool,
    pub touch_ap_ready: bool,
    pub touch_stage: &'static str,
    pub touch_note: &'static str,
    pub variant_ice_exit: bool,
    pub crc_bypassed: bool,
    pub chip_pid: u32,
    pub core_ver: u32,
    pub proto_ver: u32,
    pub fw_ver: u32,
    pub sclk_khz: u32,
    pub measured_kbps: u32,
    pub bytes_uploaded: u32,
    pub blocks_uploaded: u32,
    pub irq_pkts: u32,
    pub poll_pkts: u32,
    pub pkt_ok: u32,
    pub pkt_err: u32,
    pub ack_rx_count: u32,
    pub last_ack_sum: u8,
    pub int9_edges: u32,
    pub int9_low_samples: u8,
    pub gpio9_raw: u8,
    pub k58: u8,
    pub vol_down: u8,
    pub vol_up: u8,
    pub last_touch_x: u32,
    pub last_touch_y: u32,
    pub last_touch_down: bool,
    pub cap_irq_events: u32,
    pub cap_poll_events: u32,
    pub sim_events: u32,
    pub rx_f3: [u8; 4],
    pub rx_24: [u8; 8],
    pub rx_22: [u8; 8],
    pub rx_21: [u8; 8],
    pub spmi_probed_ok: bool,
    pub spmi_status_label: &'static str,
    pub spmi_arb_ver: u32,
    pub tsens_probed_ok: bool,
    pub tsens_status_label: &'static str,
    pub tsens0_deci_c: Option<i32>,
    pub usb_dwc3_probed_ok: bool,
    pub usb_dwc3_status_label: &'static str,
    pub usb_dwc3_id: u32,
    pub wall_epoch_sec: i64,
    pub wall_subsec_ms: u32,
    pub wall_source: WallClockSource,
    pub monotonic_ms: u64,
    pub pm6150_rtc_status: &'static str,
    pub backlight_mode_label: &'static str,
    pub backlight_hw_label: &'static str,
    pub ufs_handoff_label: &'static str,
    pub ufs_dtbo_merged: bool,
    pub ufs_gdsc_reg: u32,
    pub ufs_clk_mask: u16,
    pub ufs_tlmm_rst: u32,
    pub ufs_hce: u32,
    pub ufs_hcs: u32,
    pub ufs_ver: u32,
    pub ufs_cap: u32,
    pub ufs_utrlba: u32,
    pub ufs_utrlrsr: u32,
    pub ufs_tlmm_rst_ctl: u32,
    pub ufs_utrlbau: u32,
    pub ufs_utrldbr: u32,
    pub ufs_utrlcnr_supported: bool,
    pub ufs_utrlcnr: u32,
    pub ufs_utmrlba: u32,
    pub ufs_utmrlbau: u32,
    pub ufs_utmrlrsr: u32,
    pub ufs_utmrldbr: u32,
    pub ufs_is: u32,
    pub ufs_ie: u32,
    pub ufs_uecpa: u32,
    pub ufs_uecdl: u32,
    pub ufs_uecn: u32,
    pub ufs_uect: u32,
    pub ufs_uecdme: u32,
    pub ufs_hcpid: u32,
    pub ufs_hcmid: u32,
    pub ufs_dt_iommus: bool,
    pub ufs_queue_label: &'static str,
    pub ufs_utrl_class_label: &'static str,
    pub ufs_utrl_flags_mask: u8,
    pub ufs_utrl_ram_base: u64,
    pub ufs_utrl_ram_size: u64,
    pub ufs_utrl_rsv_base: u64,
    pub ufs_utrl_rsv_size: u64,
    pub ufs_utrl_rsv_label: [u8; 24],
    pub ufs_utrl_rsv_label_len: u8,
    pub ufs_utrl_prev_base: u64,
    pub ufs_utrl_prev_size: u64,
    pub ufs_utrl_prev_label: [u8; 24],
    pub ufs_utrl_prev_label_len: u8,
    pub ufs_utrl_next_base: u64,
    pub ufs_utrl_next_size: u64,
    pub ufs_utrl_next_label: [u8; 24],
    pub ufs_utrl_next_label_len: u8,
    pub ufs_utmrl_class_label: &'static str,
    pub ufs_utmrl_flags_mask: u8,
    pub ufs_utmrl_ram_base: u64,
    pub ufs_utmrl_ram_size: u64,
    pub ufs_utmrl_rsv_base: u64,
    pub ufs_utmrl_rsv_size: u64,
    pub ufs_utmrl_rsv_label: [u8; 24],
    pub ufs_utmrl_rsv_label_len: u8,
    pub ufs_alloc_base: u64,
    pub ufs_alloc_size: u64,
    pub ufs_safe_ceiling: u64,
    pub ufs_dtb_addr: u64,
    pub ufs_dtb_size: u64,
    pub ufs_ram_bank_count: u8,
    pub ufs_reserved_count: u8,
    pub ufs_memreserve_count: u8,
    pub ufs_ram_banks: [(u64, u64); 16],
    pub wifi_dtb_present: bool,
    pub wifi_driver_ready: bool,
    pub wifi_hw_initializing: bool,
    pub wifi_icnss_base: u64,
    pub wifi_mac_valid: bool,
    pub wifi_mac: [u8; 6],
    pub wifi_status_label: &'static str,
    pub wifi_stage_detail: &'static str,
    pub wifi_power_on: bool,
    pub wifi_ipv4: [u8; 4],
    pub wifi_dhcp_bound: bool,
    pub bt_dtb_present: bool,
    pub bt_driver_ready: bool,
    pub bt_hw_initializing: bool,
    pub bt_hsuart_base: u64,
    pub bt_mac_valid: bool,
    pub bt_mac: [u8; 6],
    pub bt_status_label: &'static str,
    pub bt_stage_detail: &'static str,
    pub bt_power_on: bool,
    pub bt_fw_loaded: bool,
    pub bt_connected: bool,
    pub bt_edl_soc_id: u32,
    pub bt_hci_version: u8,
    pub wireless_power_summary: &'static str,
    pub rpmh_diag_tuple: (u32, u32, u32, u32),
    pub bt_diag_tuple: (u32, u32, u32, u32),
    pub pil_diag_tuple: (u8, i32, u32, u32),
    pub pil_meta_diag: (u32, u32),
    pub pil_gcc_diag: (u32, u32, u32, u32),
    pub pil_ipc_diag: u32,
    pub usb_diag_tuple: (u32, u32, u32, u32),
    pub usb_evt_irq_cnts: (u32, u32),
    pub w_ipc_diag_tuple: (u32, u32, u32, u32),
    pub audio_dtb_present: bool,
    pub audio_driver_ready: bool,
    pub audio_status_label: &'static str,
    pub audio_hw_path: crate::ui::audio_service::AudioHardwarePath,
    pub audio_playback_state: crate::ui::audio_service::AudioPlaybackState,
    pub audio_frames_mixed: u32,
    pub audio_spectrum_bands: [u8; 8],
    pub aw882xx_chip_id: Option<u16>,
    pub wired_headset_present: bool,
    pub battery: crate::ui::battery::BatteryStatusSnapshot,
    pub location_hw: crate::ui::location::LocationHardwareStatus,
    pub camera_hw: crate::ui::camera::CameraHwSnapshot,
    pub modem_voice_online: bool,
    pub modem_wms_online: bool,
    pub modem_sim_ready: bool,
    pub modem_signal_dbm: Option<i16>,
    pub modem_status_label: &'static str,
    pub modem_rat_label: &'static str,
    pub modem_imei: [u8; 20],
    pub modem_imei_len: u8,
    pub perf_last_frame_us: u32,
    pub perf_max_frame_us: u32,
    pub perf_touch_hz: u32,
    pub perf_touch_irq_hz: u32,
    pub perf_touch_report_hz: u32,
    pub perf_touch_ui_hz: u32,
    pub perf_touch_spi_us: u32,
    pub perf_touch_max_spi_us: u32,
    pub perf_touch_q_depth: u32,
    pub perf_touch_q_max: u32,
    pub perf_touch_q_drops: u32,
    pub perf_touch_coalesced: u32,
    pub perf_touch_in_to_render_us: u32,
    pub perf_touch_max_in_to_render_us: u32,
    pub perf_touch_cadence_us: u32,
    pub perf_loop_last_us: u32,
    pub perf_loop_max_us: u32,
    pub perf_longest_block_us: u32,
    pub perf_longest_block_tag: u32,
    pub perf_render_fps: u32,
    pub perf_missed_frames: u32,
    pub perf_vsync_period_us: u32,
    pub perf_pacing_buckets: [u32; 4],
    pub perf_panel_hw_hz: u32,
    pub perf_target_hz: u32,
    pub perf_dfps_switched: bool,
    pub perf_vsync_timeouts: u32,
    pub perf_double_buf: bool,
    pub boot_m1_handoff_ms: u32,
    pub boot_m2_disp_ctrl_ms: u32,
    pub boot_m3_panel_bl_ms: u32,
    pub boot_m4_fb_map_ms: u32,
    pub boot_m5_splash_own_ms: u32,
    pub boot_m6_first_frame_ms: u32,
    pub boot_m7_dbl_buf_ms: u32,
    pub boot_m8_scanout_ms: u32,
    pub boot_touch_init_ms: u32,
    pub boot_persist_ms: u32,
    pub boot_shadow_is_cached: bool,
    pub boot_bl_pct: u8,
    pub boot_theme_dark: bool,
    pub ramoops_boot_seq: u32,
    pub ramoops_prev_panic: bool,
    pub ramoops_tail: [u8; 64],
    pub ramoops_tail_len: u8,
    pub alarm_wake_cap: crate::ui::alarm::AlarmWakeCapability,
    pub pm6150_alarm_ctl_raw: u8,
    pub haptics_dtb_present: bool,
    pub haptics_driver_ready: bool,
    pub haptics_status_label: &'static str,
    pub disp_active_fb: u32,
    pub disp_shadow_active: bool,
    pub disp_vig0_addr: u32,
    pub disp_vig0_out: u32,
    pub disp_vig1_out: u32,
    pub disp_dma0_addr: u32,
    pub disp_dma0_out: u32,
    pub disp_dma1_out: u32,
    pub disp_lm0_out: u32,
    pub disp_lm1_out: u32,
    pub disp_stride_bytes: u16,
    pub disp_src_format: u32,
    pub free_ram_kib: u32,
    pub m9_loop_hb: u64,
    pub m9_smp_online: u8,
    pub m9_smp_discovered: u8,
    pub m9_el0_stage: u8,
    pub m9_tp_tag: &'static str,
    pub m9_irq240_on: bool,
    pub m9_irq240_masked: bool,
    pub m9_irq240_cnt: u32,
    pub m9_bus_recov: u32,
    pub m9_ux_pushes: u32,
}

pub const DMA_FLAG_ALIGNED_1K: u8 = 1 << 0;
pub const DMA_FLAG_IN_RAM: u8 = 1 << 1;
pub const DMA_FLAG_IN_RSV: u8 = 1 << 2;
pub const DMA_FLAG_IN_KMAP: u8 = 1 << 3;
pub const DMA_FLAG_IN_ALLOC: u8 = 1 << 4;
pub const DMA_FLAG_UNSAFE_DEREF: u8 = 1 << 5;
pub const DMA_FLAG_RSV_NOMAP: u8 = 1 << 6;
pub const DMA_FLAG_RSV_MEMRESERVE: u8 = 1 << 7;

pub const fn pack_dma_flags(
    aligned_1k: bool,
    in_ram: bool,
    in_rsv: bool,
    in_kmap: bool,
    in_alloc: bool,
    unsafe_deref: bool,
    no_map: bool,
    memreserve: bool,
) -> u8 {
    (if aligned_1k { DMA_FLAG_ALIGNED_1K } else { 0 })
        | (if in_ram { DMA_FLAG_IN_RAM } else { 0 })
        | (if in_rsv { DMA_FLAG_IN_RSV } else { 0 })
        | (if in_kmap { DMA_FLAG_IN_KMAP } else { 0 })
        | (if in_alloc { DMA_FLAG_IN_ALLOC } else { 0 })
        | (if unsafe_deref { DMA_FLAG_UNSAFE_DEREF } else { 0 })
        | (if no_map { DMA_FLAG_RSV_NOMAP } else { 0 })
        | (if memreserve { DMA_FLAG_RSV_MEMRESERVE } else { 0 })
}

pub const fn block_stage_label(tag: u32) -> &'static str {
    match tag {
        1 => "TouchSpi",
        2 => "Snapshot",
        3 => "PmicSpmi",
        4 => "UiRender",
        5 => "ShadowFlush",
        6 => "VblankWait",
        7 => "IdleSlice",
        8 => "BootInit",
        _ => "None",
    }
}

impl SystemSnapshot {
    pub const fn empty() -> Self {
        Self {
            build_hash: "UNSET (HOST)",
            fw_sha_short: "3C73387B",
            uptime_sec: 0,
            timer_live: false,
            cntfrq_hz: 19_200_000,
            total_ram_mb: 0,
            irq_ticks: 0,
            gic_live: false,
            display_verified: false,
            dsi_mode: "Unavailable",
            display_hw_hz: 0,
            display_vsync_us: 0,
            display_v_total: 0,
            display_dfps_capable: false,
            ufs_probed_ok: false,
            ufs_data_live: false,
            ufs_ro_guard: true,
            ufs_rw_persistent: false,
            ufs_ownership_label: "UNPROBED (HOST)",
            ufs_persist_lun: 0,
            ufs_persist_start_lba: 0,
            ufs_persist_blocks: 0,
            ufs_persist_part_name: [0; 36],
            ufs_persist_part_name_len: 0,
            ufs_persist_writes: 0,
            ufs_persist_syncs: 0,
            ufs_blocked_writes: 0,
            ufs_persist_boot_count: 0,
            ufs_persist_note: "UNPROBED",
            persist_mounted: false,
            persist_restored_existing: false,
            touch_ap_ready: false,
            touch_stage: "Not Run",
            touch_note: "Pending",
            variant_ice_exit: true,
            crc_bypassed: false,
            chip_pid: 0,
            core_ver: 0,
            proto_ver: 0,
            fw_ver: 0,
            sclk_khz: 0,
            measured_kbps: 0,
            bytes_uploaded: 0,
            blocks_uploaded: 0,
            irq_pkts: 0,
            poll_pkts: 0,
            pkt_ok: 0,
            pkt_err: 0,
            ack_rx_count: 0,
            last_ack_sum: 0,
            int9_edges: 0,
            int9_low_samples: 0,
            gpio9_raw: 1,
            k58: 1,
            vol_down: 1,
            vol_up: 1,
            last_touch_x: 0,
            last_touch_y: 0,
            last_touch_down: false,
            cap_irq_events: 0,
            cap_poll_events: 0,
            sim_events: 0,
            rx_f3: [0; 4],
            rx_24: [0; 8],
            rx_22: [0; 8],
            rx_21: [0; 8],
            spmi_probed_ok: false,
            spmi_status_label: "UNPROBED (HOST)",
            spmi_arb_ver: 0,
            tsens_probed_ok: false,
            tsens_status_label: "UNPROBED (HOST)",
            tsens0_deci_c: None,
            usb_dwc3_probed_ok: false,
            usb_dwc3_status_label: "UNPROBED (HOST)",
            usb_dwc3_id: 0,
            wall_epoch_sec: 0,
            wall_subsec_ms: 0,
            wall_source: WallClockSource::UnsetMonotonicOnly,
            monotonic_ms: 0,
            pm6150_rtc_status: "UNPROBED (HOST)",
            backlight_mode_label: "DTBO Pending",
            backlight_hw_label: "Pref Saved (Driver Pending)",
            ufs_handoff_label: "UNPROBED (HOST)",
            ufs_dtbo_merged: false,
            ufs_gdsc_reg: 0,
            ufs_clk_mask: 0,
            ufs_tlmm_rst: 0,
            ufs_hce: 0,
            ufs_hcs: 0,
            ufs_ver: 0,
            ufs_cap: 0,
            ufs_utrlba: 0,
            ufs_utrlrsr: 0,
            ufs_tlmm_rst_ctl: 0,
            ufs_utrlbau: 0,
            ufs_utrldbr: 0,
            ufs_utrlcnr_supported: false,
            ufs_utrlcnr: 0,
            ufs_utmrlba: 0,
            ufs_utmrlbau: 0,
            ufs_utmrlrsr: 0,
            ufs_utmrldbr: 0,
            ufs_is: 0,
            ufs_ie: 0,
            ufs_uecpa: 0,
            ufs_uecdl: 0,
            ufs_uecn: 0,
            ufs_uect: 0,
            ufs_uecdme: 0,
            ufs_hcpid: 0,
            ufs_hcmid: 0,
            ufs_dt_iommus: false,
            ufs_queue_label: "GATED / UNPROBED",
            ufs_utrl_class_label: "ZERO_UNSET",
            ufs_utrl_flags_mask: DMA_FLAG_UNSAFE_DEREF,
            ufs_utrl_ram_base: 0,
            ufs_utrl_ram_size: 0,
            ufs_utrl_rsv_base: 0,
            ufs_utrl_rsv_size: 0,
            ufs_utrl_rsv_label: [0; 24],
            ufs_utrl_rsv_label_len: 0,
            ufs_utrl_prev_base: 0,
            ufs_utrl_prev_size: 0,
            ufs_utrl_prev_label: [0; 24],
            ufs_utrl_prev_label_len: 0,
            ufs_utrl_next_base: 0,
            ufs_utrl_next_size: 0,
            ufs_utrl_next_label: [0; 24],
            ufs_utrl_next_label_len: 0,
            ufs_utmrl_class_label: "ZERO_UNSET",
            ufs_utmrl_flags_mask: DMA_FLAG_UNSAFE_DEREF,
            ufs_utmrl_ram_base: 0,
            ufs_utmrl_ram_size: 0,
            ufs_utmrl_rsv_base: 0,
            ufs_utmrl_rsv_size: 0,
            ufs_utmrl_rsv_label: [0; 24],
            ufs_utmrl_rsv_label_len: 0,
            ufs_alloc_base: 0,
            ufs_alloc_size: 0,
            ufs_safe_ceiling: 0,
            ufs_dtb_addr: 0,
            ufs_dtb_size: 0,
            ufs_ram_bank_count: 0,
            ufs_reserved_count: 0,
            ufs_memreserve_count: 0,
            ufs_ram_banks: [(0, 0); 16],
            wifi_dtb_present: false,
            wifi_driver_ready: false,
            wifi_hw_initializing: false,
            wifi_icnss_base: 0,
            wifi_mac_valid: false,
            wifi_mac: [0; 6],
            wifi_status_label: "UNPROBED (HOST)",
            wifi_stage_detail: "UNPROBED (HOST)",
            wifi_power_on: false,
            wifi_ipv4: [0; 4],
            wifi_dhcp_bound: false,
            bt_dtb_present: false,
            bt_driver_ready: false,
            bt_hw_initializing: false,
            bt_hsuart_base: 0,
            bt_mac_valid: false,
            bt_mac: [0; 6],
            bt_status_label: "UNPROBED (HOST)",
            bt_stage_detail: "UNPROBED (HOST)",
            bt_power_on: false,
            bt_fw_loaded: false,
            bt_connected: false,
            bt_edl_soc_id: 0,
            bt_hci_version: 0,
            wireless_power_summary: "RPMh unprobed (HOST)",
            rpmh_diag_tuple: (0, 0, 0, 0),
            bt_diag_tuple: (0, 0, 0, 0),
            pil_diag_tuple: (0, 0, 0, 0),
            pil_meta_diag: (0, 0),
            pil_gcc_diag: (0, 0, 0, 0),
            pil_ipc_diag: 0,
            usb_diag_tuple: (0, 0, 0, 0),
            usb_evt_irq_cnts: (0, 0),
            w_ipc_diag_tuple: (0, 0, 0, 0),
            audio_dtb_present: false,
            audio_driver_ready: false,
            audio_status_label: "UNPROBED (HOST)",
            audio_hw_path: crate::ui::audio_service::AudioHardwarePath::Unavailable,
            audio_playback_state: crate::ui::audio_service::AudioPlaybackState::Idle,
            audio_frames_mixed: 0,
            audio_spectrum_bands: [0; 8],
            aw882xx_chip_id: None,
            wired_headset_present: false,
            battery: crate::ui::battery::BatteryStatusSnapshot::unavailable(),
            location_hw: crate::ui::location::LocationHardwareStatus::unprobed(),
            camera_hw: crate::ui::camera::CameraHwSnapshot::unprobed(),
            modem_voice_online: false,
            modem_wms_online: false,
            modem_sim_ready: false,
            modem_signal_dbm: None,
            modem_status_label: "Modem Offline / No Carrier",
            modem_rat_label: "",
            modem_imei: [0; 20],
            modem_imei_len: 0,
            perf_last_frame_us: 0,
            perf_max_frame_us: 0,
            perf_touch_hz: 0,
            perf_touch_irq_hz: 0,
            perf_touch_report_hz: 0,
            perf_touch_ui_hz: 0,
            perf_touch_spi_us: 0,
            perf_touch_max_spi_us: 0,
            perf_touch_q_depth: 0,
            perf_touch_q_max: 0,
            perf_touch_q_drops: 0,
            perf_touch_coalesced: 0,
            perf_touch_in_to_render_us: 0,
            perf_touch_max_in_to_render_us: 0,
            perf_touch_cadence_us: 0,
            perf_loop_last_us: 0,
            perf_loop_max_us: 0,
            perf_longest_block_us: 0,
            perf_longest_block_tag: 0,
            perf_render_fps: 0,
            perf_missed_frames: 0,
            perf_vsync_period_us: 0,
            perf_pacing_buckets: [0; 4],
            perf_panel_hw_hz: 0,
            perf_target_hz: 120,
            perf_dfps_switched: false,
            perf_vsync_timeouts: 0,
            perf_double_buf: false,
            boot_m1_handoff_ms: 0,
            boot_m2_disp_ctrl_ms: 0,
            boot_m3_panel_bl_ms: 0,
            boot_m4_fb_map_ms: 0,
            boot_m5_splash_own_ms: 0,
            boot_m6_first_frame_ms: 0,
            boot_m7_dbl_buf_ms: 0,
            boot_m8_scanout_ms: 0,
            boot_touch_init_ms: 0,
            boot_persist_ms: 0,
            boot_shadow_is_cached: false,
            boot_bl_pct: 0,
            boot_theme_dark: true,
            ramoops_boot_seq: 0,
            ramoops_prev_panic: false,
            ramoops_tail: [0; 64],
            ramoops_tail_len: 0,
            alarm_wake_cap: crate::ui::alarm::AlarmWakeCapability::OsRunningOnly,
            pm6150_alarm_ctl_raw: 0,
            haptics_dtb_present: false,
            haptics_driver_ready: false,
            haptics_status_label: "UNPROBED (HOST)",
            disp_active_fb: 0x9c00_0000,
            disp_shadow_active: false,
            disp_vig0_addr: 0,
            disp_vig0_out: 0,
            disp_vig1_out: 0,
            disp_dma0_addr: 0,
            disp_dma0_out: 0,
            disp_dma1_out: 0,
            disp_lm0_out: 0,
            disp_lm1_out: 0,
            disp_stride_bytes: 4320,
            disp_src_format: 0,
            free_ram_kib: 0,
            m9_loop_hb: 0,
            m9_smp_online: 1,
            m9_smp_discovered: 1,
            m9_el0_stage: 0,
            m9_tp_tag: "NOT_RUN",
            m9_irq240_on: false,
            m9_irq240_masked: false,
            m9_irq240_cnt: 0,
            m9_bus_recov: 0,
            m9_ux_pushes: 0,
        }
    }
}

pub struct TargetList {
    pub items: [UiTarget; MAX_UI_TARGETS],
    pub count: usize,
    pub overflow_count: usize,
}

impl TargetList {
    const PLACEHOLDER: UiTarget = UiTarget {
        id: 0,
        x: 0,
        y: 0,
        w: 0,
        h: 0,
        label: "",
        role: UiRole::ActionBtn,
        action: UiAction::NavHome,
    };

    pub const fn new() -> Self {
        Self {
            items: [Self::PLACEHOLDER; MAX_UI_TARGETS],
            count: 0,
            overflow_count: 0,
        }
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub const fn has_overflow(&self) -> bool {
        self.overflow_count > 0
    }

    pub fn try_push(&mut self, t: UiTarget) -> bool {
        if self.count < MAX_UI_TARGETS {
            self.items[self.count] = t;
            self.count += 1;
            true
        } else {
            self.overflow_count = self.overflow_count.saturating_add(1);
            false
        }
    }

    pub fn push(&mut self, t: UiTarget) {
        let _ = self.try_push(t);
    }

    pub fn slice(&self) -> &[UiTarget] {
        &self.items[..self.count]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceSample {
    pub x: u32,
    pub y: u32,
    pub connected: bool,
    pub is_real_finger: bool,
}

pub const fn screen_to_app_slot(screen: ShellScreen) -> Option<AppSlot> {
    match screen {
        ShellScreen::NotesApp => Some(AppSlot::Notes),
        ShellScreen::WhyExplorer => Some(AppSlot::WhyExplorer),
        ShellScreen::TouchTest => Some(AppSlot::TouchStudio),
        ShellScreen::DisplayTest => Some(AppSlot::DisplayLab),
        ShellScreen::Notifications => Some(AppSlot::Notifications),
        ShellScreen::Settings => Some(AppSlot::Settings),
        ShellScreen::AboutDevice => Some(AppSlot::AboutDevice),
        ShellScreen::HardwareDiagnostics => Some(AppSlot::Diagnostics),
        ShellScreen::ClockApp => Some(AppSlot::Clock),
        ShellScreen::CalculatorApp => Some(AppSlot::Calculator),
        ShellScreen::CalendarApp => Some(AppSlot::Calendar),
        ShellScreen::ContactsApp => Some(AppSlot::Contacts),
        ShellScreen::MusicApp => Some(AppSlot::Music),
        ShellScreen::PhoneApp => Some(AppSlot::Phone),
        ShellScreen::MessagesApp => Some(AppSlot::Messages),
        ShellScreen::StoreApp => Some(AppSlot::IndStore),
        ShellScreen::CameraApp => Some(AppSlot::Camera),
        ShellScreen::Home
        | ShellScreen::AppLauncher
        | ShellScreen::QuickSettings
        | ShellScreen::Recents
        | ShellScreen::Screenshots
        | ShellScreen::LockScreen
        | ShellScreen::PowerOptions
        | ShellScreen::Companion => None,
    }
}

pub const fn app_slot_to_screen(slot: AppSlot) -> ShellScreen {
    match slot {
        AppSlot::Notes => ShellScreen::NotesApp,
        AppSlot::WhyExplorer => ShellScreen::WhyExplorer,
        AppSlot::TouchStudio => ShellScreen::TouchTest,
        AppSlot::DisplayLab => ShellScreen::DisplayTest,
        AppSlot::Notifications => ShellScreen::Notifications,
        AppSlot::Settings => ShellScreen::Settings,
        AppSlot::AboutDevice => ShellScreen::AboutDevice,
        AppSlot::Diagnostics => ShellScreen::HardwareDiagnostics,
        AppSlot::Clock => ShellScreen::ClockApp,
        AppSlot::Calculator => ShellScreen::CalculatorApp,
        AppSlot::Calendar => ShellScreen::CalendarApp,
        AppSlot::Contacts => ShellScreen::ContactsApp,
        AppSlot::Music => ShellScreen::MusicApp,
        AppSlot::Phone => ShellScreen::PhoneApp,
        AppSlot::Messages => ShellScreen::MessagesApp,
        AppSlot::IndStore => ShellScreen::StoreApp,
        AppSlot::Camera => ShellScreen::CameraApp,
    }
}

pub const PERSIST_DIRTY_SETTINGS: u16 = 1 << 0;
pub const PERSIST_DIRTY_CALENDAR: u16 = 1 << 1;
pub const PERSIST_DIRTY_NOTES: u16 = 1 << 2;
pub const PERSIST_DIRTY_CLOCK: u16 = 1 << 3;
pub const PERSIST_DIRTY_CONTACTS: u16 = 1 << 4;
pub const PERSIST_DIRTY_NETCFG: u16 = 1 << 5;
pub const PERSIST_DIRTY_ALARMS: u16 = 1 << 6;
pub const PERSIST_DIRTY_SCREENSHOTS: u16 = 1 << 7;
pub const PERSIST_DIRTY_LOCATION: u16 = 1 << 8;
pub const PERSIST_DIRTY_MUSIC: u16 = 1 << 9;
pub const PERSIST_DIRTY_CALLS: u16 = 1 << 10;
pub const PERSIST_DIRTY_MSGS: u16 = 1 << 11;
pub const PERSIST_DIRTY_STORE: u16 = 1 << 12;
pub const PERSIST_DIRTY_CAMERA: u16 = 1 << 13;
pub const PERSIST_DIRTY_ALL: u16 = PERSIST_DIRTY_SETTINGS
    | PERSIST_DIRTY_CALENDAR
    | PERSIST_DIRTY_NOTES
    | PERSIST_DIRTY_CLOCK
    | PERSIST_DIRTY_CONTACTS
    | PERSIST_DIRTY_NETCFG
    | PERSIST_DIRTY_ALARMS
    | PERSIST_DIRTY_SCREENSHOTS
    | PERSIST_DIRTY_LOCATION
    | PERSIST_DIRTY_MUSIC
    | PERSIST_DIRTY_CALLS
    | PERSIST_DIRTY_MSGS
    | PERSIST_DIRTY_STORE
    | PERSIST_DIRTY_CAMERA;

